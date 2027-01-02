use crate::*;
use alloc::{boxed::Box, ffi::CString, vec::Vec};
use core::{
    cell::UnsafeCell,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
};
const KRAM_MAX_FILES: u32 = 500000;
const KRAM_PATH_CAP: i32 = 4096;
const KRAM_MAX_VOLUMES: usize = 100_000;
const MULTI_HANDLE_SLOTS: usize = 8;

#[derive(Clone, Copy)]
struct MultiHandleSlot {
    vol: usize,
    handle: ReadHandle,
    in_use: u32,
    stamp: u64,
}

// Thread-safe virtual byte stream across multiple volume files. Keeps at most
// MULTI_HANDLE_SLOTS OS handles open while allowing concurrent overlapped reads.
pub(crate) struct KramMultiVol {
    pub(crate) paths: Vec<CString>,
    pub(crate) starts: Vec<u64>,
    pub(crate) lens: Vec<u64>,
    pub(crate) total: u64,
    pub(crate) io_error: AtomicBool,
    #[cfg(windows)]
    lock: UnsafeCell<_RTL_SRWLOCK>,
    #[cfg(target_os = "linux")]
    lock: UnsafeCell<pthread_mutex_t>,
    slots: UnsafeCell<[MultiHandleSlot; MULTI_HANDLE_SLOTS]>,
    clock: UnsafeCell<u64>,
}

impl KramMultiVol {
    pub(crate) fn new(paths: Vec<CString>, lens: Vec<u64>) -> Option<Box<Self>> {
        if paths.is_empty() || paths.len() != lens.len() || paths.len() > KRAM_MAX_VOLUMES {
            return None;
        }
        let mut starts = Vec::new();
        starts.try_reserve_exact(paths.len()).ok()?;
        let mut total = 0u64;
        for &len in &lens {
            starts.push(total);
            total = total.checked_add(len)?;
        }
        let empty = MultiHandleSlot {
            vol: usize::MAX,
            handle: INVALID_READ_HANDLE,
            in_use: 0,
            stamp: 0,
        };
        Some(Box::new(Self {
            paths,
            starts,
            lens,
            total,
            io_error: AtomicBool::new(false),
            #[cfg(windows)]
            lock: UnsafeCell::new(unsafe { core::mem::zeroed() }),
            #[cfg(target_os = "linux")]
            lock: UnsafeCell::new(libc::PTHREAD_MUTEX_INITIALIZER),
            slots: UnsafeCell::new([empty; MULTI_HANDLE_SLOTS]),
            clock: UnsafeCell::new(0),
        }))
    }

    #[inline]
    unsafe fn lock(&self) {
        #[cfg(windows)]
        AcquireSRWLockExclusive(self.lock.get());
        #[cfg(target_os = "linux")]
        pthread_mutex_lock(self.lock.get());
    }

    #[inline]
    unsafe fn unlock(&self) {
        #[cfg(windows)]
        ReleaseSRWLockExclusive(self.lock.get());
        #[cfg(target_os = "linux")]
        pthread_mutex_unlock(self.lock.get());
    }

    unsafe fn acquire(&self, vol: usize) -> Option<(Option<usize>, ReadHandle)> {
        self.lock();
        let slots = &mut *self.slots.get();
        *self.clock.get() += 1;
        let now = *self.clock.get();
        for (i, slot) in slots.iter_mut().enumerate() {
            if slot.vol == vol && valid_read_handle(slot.handle) {
                slot.in_use += 1;
                slot.stamp = now;
                let h = slot.handle;
                self.unlock();
                return Some((Some(i), h));
            }
        }
        self.unlock();

        let h = open_read_handle(self.paths[vol].as_ptr().cast_mut());
        if !valid_read_handle(h) {
            self.io_error.store(true, Relaxed);
            return None;
        }

        self.lock();
        let slots = &mut *self.slots.get();
        *self.clock.get() += 1;
        let now = *self.clock.get();
        for (i, slot) in slots.iter_mut().enumerate() {
            if slot.vol == vol && valid_read_handle(slot.handle) {
                slot.in_use += 1;
                slot.stamp = now;
                let existing = slot.handle;
                self.unlock();
                close_read_handle(h);
                return Some((Some(i), existing));
            }
        }
        let mut victim: Option<usize> = None;
        for (i, slot) in slots.iter().enumerate() {
            if slot.in_use != 0 {
                continue;
            }
            if !valid_read_handle(slot.handle) {
                victim = Some(i);
                break;
            }
            if victim.is_none_or(|v| slot.stamp < slots[v].stamp) {
                victim = Some(i);
            }
        }
        if let Some(i) = victim {
            let old = slots[i].handle;
            slots[i] = MultiHandleSlot {
                vol,
                handle: h,
                in_use: 1,
                stamp: now,
            };
            self.unlock();
            close_read_handle(old);
            Some((Some(i), h))
        } else {
            self.unlock();
            Some((None, h))
        }
    }

    unsafe fn release(&self, slot_idx: Option<usize>, h: ReadHandle) {
        if let Some(i) = slot_idx {
            self.lock();
            (*self.slots.get())[i].in_use -= 1;
            self.unlock();
        } else {
            close_read_handle(h);
        }
    }

    pub(crate) unsafe fn read(&self, offset: u64, mut dst: *mut u8, mut n: usize, stop: *const i32) -> bool {
        if offset > self.total || (n as u64) > self.total - offset {
            return false;
        }
        if n == 0 {
            return true;
        }
        let mut cur = offset;
        let mut vol = self.starts.partition_point(|&s| s <= cur).saturating_sub(1);
        while n > 0 {
            while vol < self.lens.len() && cur >= self.starts[vol] + self.lens[vol] {
                vol += 1;
            }
            if vol >= self.lens.len() {
                return false;
            }
            if kram_stopped(stop) {
                return false;
            }
            let vol_off = cur - self.starts[vol];
            let avail = self.lens[vol] - vol_off;
            let mut take = (n as u64).min(avail) as usize;
            if !stop.is_null() {
                take = take.min(1 << 20);
            }
            let Some((slot_idx, h)) = self.acquire(vol) else {
                return false;
            };
            let ok = read_at(h, vol_off, dst, take);
            self.release(slot_idx, h);
            if !ok {
                self.io_error.store(true, Relaxed);
                return false;
            }
            cur += take as u64;
            dst = dst.add(take);
            n -= take;
        }
        true
    }
}

impl Drop for KramMultiVol {
    fn drop(&mut self) {
        unsafe {
            for slot in &mut *self.slots.get() {
                close_read_handle(slot.handle);
                slot.handle = INVALID_READ_HANDLE;
            }
            #[cfg(target_os = "linux")]
            pthread_mutex_destroy(self.lock.get());
        }
    }
}

// Parse a raw split suffix like `.001`, `.002`, `.0001` (3+ trailing digits).
pub(crate) fn kram_split_parse(path: &[u8]) -> Option<(usize, usize)> {
    let file_start = path
        .iter()
        .rposition(|&b| b == b'/' || b == b'\\')
        .map_or(0, |i| i + 1);
    let dot = path[file_start..].iter().rposition(|&b| b == b'.')? + file_start;
    let digits = &path[dot + 1..];
    if digits.len() < 3 || !digits.iter().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((dot, digits.len()))
}

pub(crate) fn kram_split_part_name(prefix: &[u8], mut num: usize, min_width: usize) -> Vec<u8> {
    let mut rev = [0u8; 32];
    let mut len = 0usize;
    while num > 0 {
        rev[len] = b'0' + (num % 10) as u8;
        num /= 10;
        len += 1;
    }
    let width = len.max(min_width);
    let mut out = Vec::with_capacity(prefix.len() + 1 + width);
    out.extend_from_slice(prefix);
    out.push(b'.');
    for _ in len..width {
        out.push(b'0');
    }
    for i in (0..len).rev() {
        out.push(rev[i]);
    }
    out
}

pub(crate) enum SplitDiscovery {
    NotSplit,
    MissingFirst(CString),
    Found {
        paths: Vec<CString>,
        lens: Vec<u64>,
    },
}

pub(crate) unsafe fn kram_split_discover(path: &[u8]) -> SplitDiscovery {
    let Some((dot, width)) = kram_split_parse(path) else {
        return SplitDiscovery::NotSplit;
    };
    let prefix = &path[..dot];
    let first_bytes = kram_split_part_name(prefix, 1, width);
    let Ok(first_cs) = CString::new(first_bytes) else {
        return SplitDiscovery::NotSplit;
    };
    let Some(first_len) = kram_file_size(first_cs.as_ptr().cast_mut()) else {
        return SplitDiscovery::MissingFirst(first_cs);
    };
    let mut paths = Vec::new();
    let mut lens = Vec::new();
    paths.push(first_cs);
    lens.push(first_len);
    let mut num = 2usize;
    while paths.len() < KRAM_MAX_VOLUMES {
        let next_bytes = kram_split_part_name(prefix, num, width);
        let Ok(next_cs) = CString::new(next_bytes) else {
            break;
        };
        let Some(sz) = kram_file_size(next_cs.as_ptr().cast_mut()) else {
            break;
        };
        paths.push(next_cs);
        lens.push(sz);
        num += 1;
    }
    SplitDiscovery::Found { paths, lens }
}

// Sequential multi-volume byte writer for raw-split archives (.001, .002, ...).
// Writes directly to guarded KramOutput parts in one pass (1x disk space) and
// removes every created part if any write or post-pack verification fails.
pub(crate) struct KramSplitOut {
    prefix: Vec<u8>,
    width: usize,
    split_bytes: u64,
    vol_num: usize,
    vol_written: u64,
    cur: KramOutput,
    cur_path: Option<CString>,
    finished: Vec<CString>,
    pub(crate) total_written: u64,
}

impl KramSplitOut {
    pub(crate) unsafe fn open(
        base_path: *mut i8,
        expected_total: u64,
        split_bytes: u64,
    ) -> Option<Self> {
        let base = core::ffi::CStr::from_ptr(base_path).to_bytes();
        // If caller already typed foo.kram.001, strip .001 so we don't make .001.001.
        let prefix = match kram_split_parse(base) {
            Some((dot, _)) => base[..dot].to_vec(),
            None => base.to_vec(),
        };
        let est_parts = expected_total.div_ceil(split_bytes).max(2);
        let width = if est_parts >= 1000 { 4 } else { 3 };
        let mut s = Self {
            prefix,
            width,
            split_bytes,
            vol_num: 0,
            vol_written: 0,
            cur: core::mem::zeroed(),
            cur_path: None,
            finished: Vec::new(),
            total_written: 0,
        };
        if !s.open_next() {
            return None;
        }
        Some(s)
    }

    pub(crate) fn vol_count(&self) -> usize {
        self.finished.len() + usize::from(self.cur_path.is_some())
    }

    pub(crate) fn first_path(&self) -> Option<*mut i8> {
        self.finished
            .first()
            .or(self.cur_path.as_ref())
            .map(|p| p.as_ptr().cast_mut())
    }

    unsafe fn open_next(&mut self) -> bool {
        if self.vol_num >= KRAM_MAX_VOLUMES {
            return false;
        }
        self.vol_num += 1;
        let name = kram_split_part_name(&self.prefix, self.vol_num, self.width);
        let Ok(cs) = CString::new(name) else {
            return false;
        };
        if !kram_output_open(&raw mut self.cur, cs.as_ptr().cast_mut()) {
            return false;
        }
        self.cur_path = Some(cs);
        self.vol_written = 0;
        true
    }

    unsafe fn finish_current(&mut self) -> bool {
        let Some(cs) = self.cur_path.take() else {
            return true;
        };
        // kram_output_finish borrows (*out).path which points into `cs`.
        self.cur.path = cs.as_ptr().cast_mut();
        if !kram_output_finish(&raw mut self.cur, 0, 0) {
            return false;
        }
        self.finished.push(cs);
        true
    }

    pub(crate) unsafe fn write(&mut self, mut data: *const u8, mut len: usize) -> bool {
        while len > 0 {
            if self.vol_written >= self.split_bytes
                && (!self.finish_current() || !self.open_next())
            {
                return false;
            }
            let room = (self.split_bytes - self.vol_written).min(len as u64) as usize;
            if !kram_write_parts(self.cur.fp, data.cast_mut(), room) {
                return false;
            }
            data = data.add(room);
            len -= room;
            self.vol_written += room as u64;
            self.total_written += room as u64;
        }
        true
    }

    pub(crate) unsafe fn copy_from_file(&mut self, src: *mut _iobuf, mut len: usize) -> bool {
        let mut buf = Vec::<u8>::new();
        let cap = len.min(1 << 20);
        if buf.try_reserve_exact(cap).is_err() {
            return false;
        }
        while len > 0 {
            let n = len.min(cap);
            if fread(buf.as_mut_ptr().cast(), 1, n, src) != n || !self.write(buf.as_ptr(), n) {
                return false;
            }
            len -= n;
        }
        true
    }

    pub(crate) unsafe fn finish_verified(
        &mut self,
        expected_files: usize,
        expected_bytes: u64,
    ) -> bool {
        if !self.finish_current() {
            self.abort();
            return false;
        }
        if expected_files != 0 {
            if let Some(first) = self.first_path() {
                kram_progress_report(0.98, cstr!("Verifying archive..."));
                let mut stats: KramUnpackStats = core::mem::zeroed();
                let ok = kram_arc_unpack(first, ptr::null_mut(), &raw mut stats, true);
                let expected = OutputExpected {
                    files: expected_files,
                    bytes: expected_bytes,
                };
                if !output_matches(ok, &stats, &expected) {
                    self.abort();
                    return false;
                }
            }
        }
        true
    }

    pub(crate) unsafe fn abort(&mut self) {
        if !self.cur.fp.is_null() {
            if let Some(ref cs) = self.cur_path {
                self.cur.path = cs.as_ptr().cast_mut();
            }
            kram_output_abort(&raw mut self.cur);
        }
        self.cur_path = None;
        for p in self.finished.drain(..) {
            kram_delete_file(p.as_ptr().cast_mut());
        }
    }
}

pub(crate) unsafe fn kram_delete_paths(paths: &[CString]) {
    for p in paths {
        kram_delete_file(p.as_ptr().cast_mut());
    }
}

pub(crate) unsafe fn kram_verify_multi_archive(
    first_path: *mut i8,
    expected_files: usize,
    expected_bytes: u64,
) -> bool {
    kram_progress_report(0.98, cstr!("Verifying archive..."));
    let mut stats: KramUnpackStats = core::mem::zeroed();
    let ok = kram_arc_unpack(first_path, ptr::null_mut(), &raw mut stats, true);
    let expected = OutputExpected {
        files: expected_files,
        bytes: expected_bytes,
    };
    output_matches(ok, &stats, &expected)
}

pub(crate) unsafe fn kram_input_open_multi(
    input: *mut KramInput,
    paths: Vec<CString>,
    lens: Vec<u64>,
) -> bool {
    *input = core::mem::zeroed();
    let Some(multi) = KramMultiVol::new(paths, lens) else {
        return false;
    };
    let Ok(total) = usize::try_from(multi.total) else {
        return false;
    };
    if total == 0 {
        return false;
    }
    let cache = malloc(total.min(KRAM_HEADER_WINDOW as usize)).cast::<u8>();
    if cache.is_null() {
        return false;
    }
    (*input).len = total;
    (*input).cache = cache;
    (*input).multi = Box::into_raw(multi).cast::<c_void>();
    true
}

#[inline]
pub(crate) unsafe fn kram_input_multi(input: *const KramInput) -> *mut KramMultiVol {
    (*input).multi.cast::<KramMultiVol>()
}
// A thread that finds more folders than this on a share walks through them at
// once. The list of folders to look into later cannot grow without limit.
const MAX_WAITING_FOLDERS: usize = if cfg!(test) { 12 } else { 1 << 16 };

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct HuffNode {
    pub(crate) weight: u32,
    pub(crate) left: i16,
    pub(crate) right: i16,
    pub(crate) sym: i16,
}

pub(crate) unsafe fn kram_input_open(input: *mut KramInput, path: *mut i8) -> bool {
    kram_input_open_file(input, kram_open_read(path))
}

// Takes over the file and closes it on failure.
pub(crate) unsafe fn kram_input_open_file(input: *mut KramInput, file: *mut _iobuf) -> bool {
    *input = core::mem::zeroed();
    if file.is_null() {
        return false;
    }
    (*input).fp = file;
    if _fseeki64(file, 0, 2) == 0 {
        let size = _ftelli64(file);
        if size > 0 {
            (*input).len = size as usize;
            (*input).cache = malloc((size as usize).min(KRAM_HEADER_WINDOW as usize)).cast();
            if !(*input).cache.is_null() {
                return true;
            }
        }
    }
    kram_input_close(input);
    false
}

pub(crate) unsafe fn kram_input_close(input: *mut KramInput) {
    let old = input.replace(core::mem::zeroed());
    if !old.multi.is_null() {
        drop(Box::from_raw(old.multi.cast::<KramMultiVol>()));
    }
    #[cfg(windows)]
    if !old.offsets.is_null() {
        CloseHandle(old.offsets);
    }
    if !old.fp.is_null() {
        fclose(old.fp);
    }
    free(old.cache.cast());
}

// A failed read always ends on the stream, which keeps its error flag. Report
// it as such, because a lost share or a bad disk is not a damaged archive.
pub(crate) unsafe fn kram_input_report(
    input: *const KramInput,
    format: *mut i8,
    path: *mut i8,
) -> bool {
    let failed = if !(*input).multi.is_null() {
        (*kram_input_multi(input)).io_error.load(Relaxed)
    } else {
        !(*input).fp.is_null() && ferror((*input).fp) != 0
    };
    if failed {
        fprintf!(
            error_stream(),
            cstr!("Error: cannot read %s archive: %s\n"),
            format,
            path
        );
    }
    failed
}

// During worker batches the header window is immutable. Each reader has
// an independent file offset, with the locked stream as a fallback for
// handles that cannot be reopened for overlapped reads.
pub(crate) unsafe fn kram_input_read(
    input: *mut KramInput,
    offset: usize,
    dst: *mut c_void,
    n: usize,
) -> bool {
    let source = &*input;
    if offset > source.len || n > source.len - offset {
        return false;
    }
    if n == 0 {
        return true;
    }
    if offset >= source.first && offset + n <= source.end {
        ptr::copy_nonoverlapping(source.cache.add(offset - source.first), dst.cast(), n);
        return true;
    }
    if !source.multi.is_null() {
        return (*kram_input_multi(input)).read(offset as u64, dst.cast(), n, source.stop);
    }
    if !source.stop.is_null() {
        return read_unless_stopped(source, offset, dst.cast(), n);
    }
    #[cfg(windows)]
    if !source.offsets.is_null() && read_at(source.offsets, offset as u64, dst.cast(), n) {
        return true;
    }
    #[cfg(target_os = "linux")]
    if read_at(fileno(source.fp), offset as u64, dst.cast(), n) {
        return true;
    }
    _lock_file(source.fp);
    let ok = _fseeki64_nolock(source.fp, offset as i64, 0) == 0
        && _fread_nolock(dst, 1, n, source.fp) == n;
    _unlock_file(source.fp);
    ok
}

// The desktop sets this flag when nobody waits for a preview any more.
pub(crate) unsafe fn kram_stopped(stop: *const i32) -> bool {
    use core::sync::atomic::{AtomicI32, Ordering::Relaxed};
    !stop.is_null() && AtomicI32::from_ptr(stop.cast_mut()).load(Relaxed) != 0
}

// A slow share can need seconds for one large entry. Read it in steps, so
// that a preview can end between them.
unsafe fn read_unless_stopped(source: &KramInput, offset: usize, dst: *mut u8, n: usize) -> bool {
    if _fseeki64(source.fp, offset as i64, 0) != 0 {
        return false;
    }
    let mut done = 0;
    while done < n {
        let step = (n - done).min(1 << 20);
        if kram_stopped(source.stop) || fread(dst.add(done).cast(), 1, step, source.fp) != step {
            return false;
        }
        done += step;
    }
    true
}

pub(crate) unsafe fn kram_input_view(input: *mut KramInput, offset: usize, n: usize) -> *mut u8 {
    let cap = KRAM_HEADER_WINDOW as usize;
    if n > cap || offset > (*input).len || n > (*input).len - offset {
        return ptr::null_mut();
    }
    if offset < (*input).first || offset + n > (*input).end {
        let size = ((*input).len - offset).min(cap);
        if !kram_input_read(input, offset, (*input).cache.cast(), size) {
            return ptr::null_mut();
        }
        (*input).first = offset;
        (*input).end = offset + size;
    }
    (*input).cache.add(offset - (*input).first)
}

// Keep one range in memory with a single read. Views inside it then need
// no more I/O. The caller bounds the size. On failure nothing changes, and
// the smaller header window still works.
pub(crate) unsafe fn kram_input_hold(input: *mut KramInput, start: usize, end: usize) -> bool {
    if start >= (*input).first && end <= (*input).end {
        return true;
    }
    // A later view elsewhere refills this buffer with a header window.
    let size = end - start;
    let data = malloc(size.max(KRAM_HEADER_WINDOW as usize));
    if data.is_null() {
        return false;
    }
    if !kram_input_read(input, start, data, size) {
        free(data);
        return false;
    }
    free((*input).cache.cast());
    (*input).cache = data.cast();
    (*input).first = start;
    (*input).end = end;
    true
}

pub(crate) unsafe fn kram_input_prefetch(input: *mut KramInput, entries: usize) {
    let len = (*input).len;
    if (*input).first == 0 && (*input).end == len {
        return;
    }
    // Hundreds of tiny requests cost more than a single bounded read.
    if entries >= 64
        && len <= 8192 * entries
        && len <= 8 * 1024 * 1024
        && len <= (kram_format_budget(128) / 16) as usize
        && kram_input_hold(input, 0, len)
    {
        return;
    }
    #[cfg(windows)]
    if entries > 1 && (*input).offsets.is_null() && (*input).multi.is_null() && !(*input).fp.is_null() {
        let handle = reopen_for_offsets((*input).fp);
        if handle != -1isize as ReadHandle {
            (*input).offsets = handle;
        }
    }
}

pub(crate) unsafe fn arc_fmt_name(fmt: i32) -> *mut i8 {
    match fmt {
        ARC_FMT_KRM => {
            cstr!("KRAM (.kram/.krm)")
        }
        ARC_FMT_ZIP => {
            cstr!("ZIP (.zip)")
        }
        ARC_FMT_RAR => {
            cstr!("RAR (.rar)")
        }
        ARC_FMT_ARJ => {
            cstr!("ARJ (.arj)")
        }
        ARC_FMT_ISO => cstr!("ISO (.iso)"),
        _ => {
            cstr!("AUTO")
        }
    }
}

pub(crate) unsafe fn arc_fmt_parse(name: *mut i8) -> i32 {
    if name.is_null() || *name == 0 {
        return ARC_FMT_AUTO;
    }
    if _stricmp(name, cstr!("krm")) == 0 || _stricmp(name, cstr!("kram")) == 0 {
        return ARC_FMT_KRM;
    }
    if _stricmp(name, cstr!("zip")) == 0 {
        return ARC_FMT_ZIP;
    }
    if _stricmp(name, cstr!("rar")) == 0 || _stricmp(name, cstr!("rar5")) == 0 {
        return ARC_FMT_RAR;
    }
    if _stricmp(name, cstr!("arj")) == 0 {
        return ARC_FMT_ARJ;
    }
    if _stricmp(name, cstr!("iso")) == 0 {
        return ARC_FMT_ISO;
    }
    ARC_FMT_AUTO
}

fn arc_fmt_from_ext_bytes(ext: &[u8]) -> i32 {
    if ext.eq_ignore_ascii_case(b"iso") {
        return ARC_FMT_ISO;
    }
    if ext.eq_ignore_ascii_case(b"zip")
        || ext.eq_ignore_ascii_case(b"docx")
        || ext.eq_ignore_ascii_case(b"xlsx")
        || ext.eq_ignore_ascii_case(b"pptx")
        || ext.eq_ignore_ascii_case(b"jar")
        || ext.eq_ignore_ascii_case(b"epub")
        || (ext.len() >= 3
            && ext[0].eq_ignore_ascii_case(&b'z')
            && ext[1..].iter().all(|b| b.is_ascii_digit()))
    {
        return ARC_FMT_ZIP;
    }
    if ext.eq_ignore_ascii_case(b"rar")
        || (ext.len() == 3
            && matches!(ext[0].to_ascii_lowercase(), b'r'..=b'y')
            && ext[1].is_ascii_digit()
            && ext[2].is_ascii_digit())
    {
        return ARC_FMT_RAR;
    }
    if ext.eq_ignore_ascii_case(b"arj")
        || (ext.len() >= 3
            && ext[0].eq_ignore_ascii_case(&b'a')
            && ext[1..].iter().all(|b| b.is_ascii_digit()))
    {
        return ARC_FMT_ARJ;
    }
    ARC_FMT_KRM
}

pub(crate) unsafe fn arc_fmt_from_ext(path: *mut i8) -> i32 {
    if !path.is_null() {
        let bytes = core::ffi::CStr::from_ptr(path).to_bytes();
        if let Some((dot, _)) = kram_split_parse(bytes) {
            let inner = &bytes[..dot];
            let file_start = inner
                .iter()
                .rposition(|&b| b == b'/' || b == b'\\')
                .map_or(0, |i| i + 1);
            if let Some(d2) = inner[file_start..].iter().rposition(|&b| b == b'.') {
                return arc_fmt_from_ext_bytes(&inner[file_start + d2 + 1..]);
            }
        }
    }
    let ext: *mut i8 = kram_get_ext(path);
    arc_fmt_from_ext_bytes(core::ffi::CStr::from_ptr(ext).to_bytes())
}

pub(crate) unsafe fn arc_fmt_from_file(path: *mut i8) -> i32 {
    let fp = kram_open_read(path);
    let fmt = detect_format(path, fp);
    if !fp.is_null() {
        fclose(fp);
    }
    fmt
}

unsafe fn detect_magic(fp: *mut _iobuf) -> i32 {
    let mut hdr: [u8; 64] = [0; 64];
    let n: usize = fread(
        hdr.as_mut_ptr() as *mut c_void,
        1usize,
        size_of::<[u8; 64]>(),
        fp,
    );
    if n >= 6usize
        && memcmp(
            hdr.as_mut_ptr() as *mut c_void,
            cstr!("KRAM\x02\0") as *mut c_void,
            6usize,
        ) == 0
    {
        return ARC_FMT_KRM;
    }
    if n >= 7usize
        && memcmp(
            hdr.as_mut_ptr() as *mut c_void,
            cstr!("Rar!\x1a\x07") as *mut c_void,
            6usize,
        ) == 0
        && (hdr[6] == 0 || n >= 8usize && hdr[6] as i32 == 1 && hdr[7] == 0)
    {
        return ARC_FMT_RAR;
    }
    if n >= 4usize
        && hdr[0] as i32 == b'P' as i32
        && hdr[1] as i32 == b'K' as i32
        && (hdr[2] as i32 == 3 && hdr[3] as i32 == 4
            || hdr[2] as i32 == 5 && hdr[3] as i32 == 6
            || hdr[2] as i32 == 7 && hdr[3] as i32 == 8)
    {
        return ARC_FMT_ZIP;
    }
    if n >= 4usize && hdr[0] as i32 == 96 && hdr[1] as i32 == 234 {
        return ARC_FMT_ARJ;
    }
    // Disc images reserve the first 16 sectors for system and boot data.
    if n == hdr.len()
        && _fseeki64(fp, 16 * 2048, 0) == 0
        && fread(hdr.as_mut_ptr().cast(), 1, 7, fp) == 7
        && iso_signature(&hdr[..7])
    {
        return ARC_FMT_ISO;
    }
    ARC_FMT_AUTO
}

unsafe fn detect_format(path: *mut i8, fp: *mut _iobuf) -> i32 {
    if fp.is_null() {
        return ARC_FMT_AUTO;
    }
    // A later part can start with arbitrary file data. Identify the set by
    // its first part, including ISO descriptors beyond a small first volume.
    if !path.is_null() {
        let bytes = core::ffi::CStr::from_ptr(path).to_bytes();
        if let Some((dot, width)) = kram_split_parse(bytes) {
            let prefix = &bytes[..dot];
            let first = kram_split_part_name(prefix, 1, width);
            let first_file = if first == bytes {
                fp
            } else {
                CString::new(first)
                    .map_or(ptr::null_mut(), |p| kram_open_read(p.as_ptr().cast_mut()))
            };
            if !first_file.is_null() {
                let first_fmt = detect_magic(first_file);
                let small = _fseeki64(first_file, 0, 2) == 0 && _ftelli64(first_file) < 32775;
                if first_file != fp {
                    fclose(first_file);
                }
                if first_fmt != ARC_FMT_AUTO {
                    return first_fmt;
                }
                if arc_fmt_from_ext(path) == ARC_FMT_ISO
                    || small && iso_split_signature(prefix, width)
                {
                    return ARC_FMT_ISO;
                }
                if first_file == fp {
                    return arc_fmt_from_ext(path);
                }
            }
        }
    }
    let fmt = detect_magic(fp);
    if fmt != ARC_FMT_AUTO {
        return fmt;
    }
    // Fallback to extension if SFX/prefixed or later split volume
    arc_fmt_from_ext(path)
}

// Big files get a quick look before the slow compressors start on them, and
// ZIP packs them in pieces. Smaller files are done before that pays off.
pub(crate) const KRAM_BIG_FILE: u64 = 4 << 20;
// Compression has to save at least one byte in this many to be worth it.
pub(crate) const KRAM_WORTHWHILE: usize = 1000;

// Video, photos, installers and encrypted files are packed already. Trying
// to shrink them again used to take nearly all the time. A fast Zstandard
// pass finds repeats. Deflate on a small part of every MiB finds the short
// or uneven patterns that Zstandard skips. Both notice less than the full
// compressors do, so even a tiny saving here means that packing is worth it.
pub(crate) unsafe fn kram_looks_packed(data: &[u8], window_log: i32) -> bool {
    const PART: usize = 1 << 20;
    const SAMPLE: usize = 32 << 10;
    let enough = data.len() / KRAM_WORTHWHILE;
    let room = ZSTD_CStreamOutSize();
    let mut out = alloc::vec::Vec::<u8>::with_capacity(room);
    let zstd = ZSTD_createCCtx();
    if zstd.is_null() {
        return false;
    }
    ZSTD_CCtx_setParameter(zstd, ZSTD_c_compressionLevel, 1);
    ZSTD_CCtx_setParameter(zstd, ZSTD_c_windowLog, window_log);
    let block = (128 << 10).min(1 << window_log);
    let (mut seen, mut packed, mut saved) = (0, 0, 0);
    for part in data.chunks(block) {
        // Whole blocks come out at once. The rest has to be asked for. It
        // counts, because many packed files end with a plain list of names.
        let mode = if part.len() == block {
            ZSTD_e_continue
        } else {
            ZSTD_e_end
        };
        let mut input = ZSTD_inBuffer_s {
            src: part.as_ptr().cast_mut().cast(),
            size: part.len(),
            pos: 0,
        };
        while input.pos < part.len() {
            let mut output = ZSTD_outBuffer_s {
                dst: out.as_mut_ptr().cast(),
                size: room,
                pos: 0,
            };
            if ZSTD_isError(ZSTD_compressStream2(zstd, &mut output, &mut input, mode)) != 0 {
                ZSTD_freeCCtx(zstd);
                return false;
            }
            packed += output.pos;
        }
        seen += part.len();
        saved = seen.saturating_sub(packed);
        // Most files that do shrink get here with their first block.
        if saved >= enough {
            break;
        }
    }
    ZSTD_freeCCtx(zstd);
    if saved >= enough {
        return false;
    }
    let mut zs: z_stream_s = core::mem::zeroed();
    if deflateInit2_(
        &mut zs,
        1,
        8,
        -15,
        8,
        0,
        cstr!("1.4"),
        size_of::<z_stream_s>() as i32,
    ) != 0
    {
        return false;
    }
    for part in data.chunks(PART) {
        // The middle says more than the edges, which often hold a header.
        let n = part.len().min(SAMPLE);
        zs.next_in = part[(part.len() - n) / 2..].as_ptr().cast_mut();
        zs.avail_in = n as u32;
        // This always fits. A sample cannot grow to four times its size.
        zs.next_out = out.as_mut_ptr();
        zs.avail_out = room as u32;
        deflate(&mut zs, 2);
        saved += n.saturating_sub(room - zs.avail_out as usize) * (part.len() / n);
        if saved >= enough {
            break;
        }
    }
    deflateEnd(&mut zs);
    saved < enough
}

// One huge write is slower than several, so send big entries in parts.
pub(crate) unsafe fn kram_write_parts(fp: *mut _iobuf, data: *mut u8, len: usize) -> bool {
    let mut at = 0;
    while at < len {
        let n = (len - at).min(4 << 20);
        if fwrite(data.add(at).cast(), 1, n, fp) != n {
            return false;
        }
        at += n;
    }
    true
}

// ZIP, ARJ and RAR use the same reflected CRC-32 as XZ. Reuse its
// vectorized implementation, including its native size_t length.
#[inline]
pub(crate) unsafe fn kram_crc32(data: *mut u8, len: usize) -> u32 {
    kram_crc32_update(0, data, len)
}

#[inline]
pub(crate) unsafe fn kram_crc32_update(crc: u32, data: *mut u8, len: usize) -> u32 {
    if len == 0 {
        crc
    } else {
        lzma_crc32(data, len, crc)
    }
}

// Bytes that nothing can make smaller, different for every seed.
#[cfg(test)]
pub(crate) fn noise(seed: u64, len: usize) -> alloc::vec::Vec<u8> {
    let mut state = seed;
    let mut bytes = alloc::vec::Vec::with_capacity(len + 8);
    while bytes.len() < len {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = state;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        bytes.extend_from_slice(&(x ^ (x >> 31)).to_le_bytes());
    }
    bytes.truncate(len);
    bytes
}

#[cfg(test)]
mod quick_look_tests {
    use super::*;

    #[test]
    fn only_data_that_cannot_shrink_looks_packed() {
        let looks_packed = |bytes: &[u8]| unsafe { kram_looks_packed(bytes, 15) };
        let packed = noise(1, 5 << 20);
        assert!(looks_packed(&packed));
        assert!(looks_packed(&packed[..1 << 20]));
        assert!(looks_packed(&packed[..12345]));
        assert!(!looks_packed(&[]));

        let mut gap = packed.clone();
        gap[(3 << 20) + 9..][..20000].fill(b' ');
        assert!(!looks_packed(&gap));
        let mut names = packed[..100_000].to_vec();
        names.resize(120_000, b'n');
        assert!(!looks_packed(&names));
        assert!(unsafe { !kram_looks_packed(&names, 21) });

        // A few values are more common. Only Deflate notices that.
        let uneven: alloc::vec::Vec<_> = packed.iter().map(|byte| byte % 250).collect();
        assert!(!looks_packed(&uneven));

        // RAR can refer to bytes that are 1.5 MiB back. ZIP and ARJ cannot.
        let mut repeats = packed;
        repeats.copy_within((3 << 20) + 73..(3 << 20) + 73 + (512 << 10), (9 << 20) / 2);
        assert!(looks_packed(&repeats));
        assert!(unsafe { !kram_looks_packed(&repeats, 21) });
    }
}

// A file of a conversion that waits in the scratch file. Its checksum proves
// that these are still the bytes the unpacker checked.
pub(crate) unsafe fn read_held(file: &KramInFile, data: *mut u8) -> bool {
    let held = &*file.held;
    let n = file.size as usize;
    (n == 0 || read_at(held.scratch, held.at, data, n)) && kram_crc32(data, n) == held.crc32
}

pub(crate) unsafe fn read_input(file: &KramInFile, out: &mut KramBuf) -> bool {
    if file.held.is_null() {
        return read_input_file(file, out);
    }
    let len = file.size as usize;
    let data = malloc(len + 1).cast::<u8>();
    if data.is_null() || !read_held(file, data) {
        free(data.cast());
        return false;
    }
    *out = KramBuf {
        data,
        len,
        cap: len + 1,
    };
    true
}

#[cfg(test)]
mod walk_tests {
    use super::*;
    use std::{ffi::CString, fs, string::String, vec::Vec};

    // Everything the walk found, in the order of the finished list.
    unsafe fn walk(inputs: &[CString], remote: bool) -> Option<Vec<(String, String, u64, u32)>> {
        let paths: Vec<_> = inputs.iter().map(|p| p.as_ptr().cast_mut()).collect();
        let mut list: KramInList = core::mem::zeroed();
        let ok = if remote {
            collect_remote(&paths, &mut list)
        } else {
            kram_collect_inputs_multi(&paths, &mut list)
        };
        assert!(!list.remote && list.folders.is_null());
        let text = |p| String::from(core::ffi::CStr::from_ptr(p).to_str().unwrap());
        let files = (0..list.count).map(|i| {
            let file = &*list.items.add(i);
            let full = text(file.full_path);
            (text(file.rel_path), full, file.size, file.mtime_unix)
        });
        let mut files: Vec<_> = files.collect();
        kram_in_list_free(&mut list);
        files.sort();
        ok.then_some(files)
    }

    #[test]
    fn a_share_lists_the_same_files_as_a_local_folder() {
        let root = std::env::temp_dir().join(std::format!("kram-walk-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for i in 0..40 {
            let dir = root.join(std::format!("a{}/b{}/c", i % 7, i % 3));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(std::format!("{i}.txt")), &[7u8; 50][..i]).unwrap();
        }
        fs::create_dir(root.join("empty")).unwrap();
        fs::write(root.join("top.txt"), "top").unwrap();
        let input = |name: &str| CString::new(root.join(name).to_str().unwrap()).unwrap();
        unsafe {
            for inputs in [
                &[input("")][..],
                &[input("top.txt")],
                &[input("a1"), input("top.txt"), input("a2/b1"), input("a3")],
            ] {
                let local = walk(inputs, false).unwrap();
                assert!(!local.is_empty());
                assert_eq!(walk(inputs, true).unwrap(), local);
            }
            // A missing or an empty input fails as a whole on both ways.
            for bad in ["empty", "missing", "top.txt/x"] {
                for inputs in [&[input(bad)][..], &[input("a1"), input(bad), input("a2")]] {
                    assert!(walk(inputs, false).is_none());
                    assert!(walk(inputs, true).is_none());
                }
            }
        }
        fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(test)]
mod checksum_tests {
    use super::*;
    #[test]
    fn incremental_crc_matches_zlib() {
        let mut bytes = [0u8; 1040];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (127 * i + i / 9) as u8;
        }
        unsafe {
            assert_eq!(kram_crc32_update(37, ptr::null_mut(), 0), 37);
            for start in 0..16 {
                let p = bytes.as_mut_ptr().add(start);
                for len in 0..=1024 {
                    let split = len * 3 / 7;
                    let a = kram_crc32(p, split);
                    let b = kram_crc32_update(a, p.add(split), len - split);
                    assert_eq!(b, crc32(0, p, len as u32) as u32);
                }
            }
        }
    }
}

#[cfg(windows)]
pub(crate) unsafe fn filetime_to_unix(ft: *mut _FILETIME) -> u32 {
    let t: u64 = ((*ft).dwHighDateTime as u64) << 32 | (*ft).dwLowDateTime as u64;
    if t < 116444736000000000u64 {
        return 0u32;
    }
    ((t - 116444736000000000u64) / 10000000u64) as u32
}

#[cfg(windows)]
pub(crate) unsafe fn filetime_to_dos(ft: *mut _FILETIME) -> u32 {
    let mut lft: _FILETIME = unsafe { core::mem::zeroed() };
    let mut fdate: u16 = 0;
    let mut ftime: u16 = 0;
    if FileTimeToLocalFileTime(ft, &raw mut lft) != 0
        && FileTimeToDosDateTime(&raw mut lft, &raw mut fdate, &raw mut ftime) != 0
    {
        return (fdate as u32) << 16 | ftime as u32;
    }
    (((2026 - 1980) << 9 | 1 << 5 | 1) as u32) << 16
}

pub(crate) unsafe fn in_list_push_ts(
    fl: *mut KramInList,
    rel: *mut i8,
    full: *mut i8,
    size: u64,
    mtime_unix: u32,
    dos_time: u32,
) -> bool {
    let total = if (*fl).total.is_null() {
        (*fl).count
    } else {
        (*(*fl).total).fetch_add(1, Relaxed)
    };
    if total >= KRAM_MAX_FILES as usize {
        return false;
    }
    if (*fl).count == (*fl).cap {
        (*fl).cap = if (*fl).cap != 0 {
            (*fl).cap * 2usize
        } else {
            64usize
        };
        let items: *mut KramInFile = realloc(
            (*fl).items as *mut c_void,
            ((*fl).cap as u64 * size_of::<KramInFile>() as u64) as usize,
        )
        .cast::<KramInFile>();
        if items.is_null() {
            return false;
        }
        (*fl).items = items;
    }
    let it: *mut KramInFile = (*fl).items.wrapping_add({
        let before = (*fl).count;
        (*fl).count += 1;
        before
    });
    (*it).rel_path = _strdup(rel);
    (*it).full_path = _strdup(full);
    (*it).size = size;
    (*it).mtime_unix = mtime_unix;
    (*it).dos_time = dos_time;
    (*it).held = ptr::null_mut();
    !(*it).rel_path.is_null() && !(*it).full_path.is_null()
}

unsafe fn collect_child(
    dir: *mut i8,
    rel: *mut i8,
    name: *mut i8,
    fl: *mut KramInList,
    depth: u32,
    info: *mut KramInFile,
) -> bool {
    if strcmp(name, cstr!(".")) == 0 || strcmp(name, cstr!("..")) == 0 {
        return true;
    }
    let n: usize = strlen(name);
    let a: usize = (strlen(dir) as u64 + n as u64 + 2u64) as usize;
    let b: usize = (strlen(rel) as u64 + n as u64 + 2u64) as usize;
    if a > KRAM_PATH_CAP as usize || b > KRAM_PATH_CAP as usize {
        return false;
    }
    let path: *mut i8 = malloc(a + b).cast::<i8>();
    if path.is_null() {
        return false;
    }
    snprintf!(path, a, cstr!("%s/%s"), dir, name);
    snprintf!(
        path.wrapping_add(a),
        b,
        cstr!("%s%s%s"),
        rel,
        if *rel as i32 != 0 {
            cstr!("/")
        } else {
            cstr!("")
        },
        name
    );
    let ok: bool = (if !info.is_null() {
        (depth < 100u32
            && in_list_push_ts(
                fl,
                path.wrapping_add(a),
                path,
                (*info).size,
                (*info).mtime_unix,
                (*info).dos_time,
            )) as i32
    } else if !(*fl).folders.is_null()
        && (*(*(*fl).folders).total).load(Relaxed) < MAX_WAITING_FOLDERS
    {
        let depth = u64::from(depth + 1);
        in_list_push_ts((*fl).folders, path.wrapping_add(a), path, depth, 0, 0) as i32
    } else {
        collect_item(path, path.wrapping_add(a), fl, depth + 1u32) as i32
    }) != 0;
    if !ok {
        fprintf!(error_stream(), cstr!("Cannot include input: %s\n"), path);
    }
    free(path.cast::<c_void>());
    ok
}

#[cfg(windows)]
// Treat missing paths, directory read errors and links as failures. Never
// archive a partial tree after an error or follow a junction into a loop.
unsafe fn collect_item(full: *mut i8, rel: *mut i8, fl: *mut KramInList, depth: u32) -> bool {
    if depth > 100u32 || strlen(full) >= KRAM_PATH_CAP as usize {
        return false;
    }
    let mut ok: bool = true;
    let mut path: [u16; 1024] = [0; 1024];
    let mut st: _WIN32_FILE_ATTRIBUTE_DATA = unsafe { core::mem::zeroed() };
    if !kram_wpath(full, path.as_mut_ptr(), 1022usize)
        || GetFileAttributesExW(
            path.as_mut_ptr(),
            GetFileExInfoStandard,
            &raw mut st as *mut c_void,
        ) == 0
        || st.dwFileAttributes & 1024u32 != 0
    {
        return false;
    }
    if st.dwFileAttributes & 16u32 == 0 {
        let size: u64 = (st.nFileSizeHigh as u64) << 32 | st.nFileSizeLow as u64;
        return in_list_push_ts(
            fl,
            if *rel != 0 {
                rel
            } else {
                kram_get_basename(full)
            },
            full,
            size,
            filetime_to_unix(&raw mut st.ftLastWriteTime),
            filetime_to_dos(&raw mut st.ftLastWriteTime),
        );
    }
    wcscat(path.as_mut_ptr(), wide!("/*"));
    let mut fd: _WIN32_FIND_DATAW = unsafe { core::mem::zeroed() };
    let mut h: *mut c_void = FindFirstFileExW(
        path.as_mut_ptr(),
        FindExInfoBasic,
        &raw mut fd as *mut c_void,
        FindExSearchNameMatch,
        ptr::null_mut::<c_void>(),
        2u32,
    );
    if h == -1isize as *mut c_void && GetLastError() == 87u32 {
        h = FindFirstFileW(path.as_mut_ptr(), &raw mut fd);
    }
    if h == -1isize as *mut c_void {
        return GetLastError() == 2u32;
    }
    'cycle1: loop {
        // The directory query already supplied each file's attributes.
        if fd.dwFileAttributes & 1024u32 != 0 {
            ok = false;
            break 'cycle1;
        }
        let mut info: KramInFile = unsafe { core::mem::zeroed() };
        let file: bool = fd.dwFileAttributes & 16u32 == 0;
        if file {
            info.size = (fd.nFileSizeHigh as u64) << 32 | fd.nFileSizeLow as u64;
            info.mtime_unix = filetime_to_unix(&raw mut fd.ftLastWriteTime);
            info.dos_time = filetime_to_dos(&raw mut fd.ftLastWriteTime);
        }
        let mut name: [i8; 1024] = [0; 1024];
        if WideCharToMultiByte(
            65001u32,
            128u32,
            &raw mut fd.cFileName as *mut u16,
            -1,
            name.as_mut_ptr(),
            size_of::<[i8; 1024]>() as i32,
            ptr::null_mut::<i8>(),
            ptr::null_mut::<i32>(),
        ) == 0
            || !collect_child(
                full,
                rel,
                name.as_mut_ptr(),
                fl,
                depth,
                if file {
                    &raw mut info
                } else {
                    ptr::null_mut::<KramInFile>()
                },
            )
        {
            ok = false;
            break 'cycle1;
        }
        if FindNextFileW(h, &raw mut fd) == 0 {
            break;
        }
    }
    if GetLastError() != 18u32 {
        ok = false;
    }
    FindClose(h);
    ok
}

#[cfg(target_os = "linux")]
// Treat missing paths, directory read errors and links as failures. Never
// archive a partial tree after an error or follow a junction into a loop.
unsafe fn collect_item(full: *mut i8, rel: *mut i8, fl: *mut KramInList, depth: u32) -> bool {
    if depth > 100u32 || strlen(full) >= KRAM_PATH_CAP as usize {
        return false;
    }
    let mut ok: bool = true;
    let mut st: stat = unsafe { core::mem::zeroed() };
    if lstat(full, &raw mut st) != 0 {
        return false;
    }
    if st.st_mode & 61440u32 == 32768u32 {
        return in_list_push_ts(
            fl,
            if *rel != 0 {
                rel
            } else {
                kram_get_basename(full)
            },
            full,
            st.st_size as u64,
            st.st_mtime as u32,
            unix_to_dos(st.st_mtime),
        );
    }
    if st.st_mode & 61440u32 != 16384u32 {
        return false;
    }
    let d: *mut c_void = opendir(full);
    if d.is_null() {
        return false;
    }
    'cycle1: loop {
        *__errno_location() = 0;
        let ent: *mut dirent = readdir(d);
        if ent.is_null() {
            ok = *__errno_location() == 0;
            break 'cycle1;
        }
        if !collect_child(
            full,
            rel,
            &raw mut (*ent).d_name as *mut i8,
            fl,
            depth,
            ptr::null_mut::<KramInFile>(),
        ) {
            ok = false;
            break 'cycle1;
        }
    }
    closedir(d);
    ok
}

#[cfg(windows)]
unsafe extern "C" fn cmp_in_file(a: *mut c_void, b: *mut c_void) -> i32 {
    let left: *mut i8 = (*a.cast::<KramInFile>()).rel_path;
    let right: *mut i8 = (*b.cast::<KramInFile>()).rel_path;
    _stricmp(left, right)
}

#[cfg(target_os = "linux")]
unsafe extern "C" fn cmp_in_file(a: *mut c_void, b: *mut c_void) -> i32 {
    let left: *mut i8 = (*a.cast::<KramInFile>()).rel_path;
    let right: *mut i8 = (*b.cast::<KramInFile>()).rel_path;
    strcmp(left, right)
}

// One level of the walk below. A place is an input or a folder. It has its
// depth instead of a size, and the number of its input instead of a time.
struct Walk {
    places: *const KramInFile,
    found: *mut [KramInList; 2],
    files: AtomicUsize,
    folders: AtomicUsize,
    failed: AtomicUsize,
}

unsafe extern "C" fn walk_place(i: usize, arg: *mut c_void) {
    let walk = &*arg.cast::<Walk>();
    // Do not ask a lost server about all the other folders as well.
    if walk.failed.load(Relaxed) != usize::MAX {
        return;
    }
    let place = &*walk.places.add(i);
    let [files, folders] = &mut *walk.found.add(i);
    files.total = &raw const walk.files;
    folders.total = &raw const walk.folders;
    files.folders = folders;
    if !collect_item(place.full_path, place.rel_path, files, place.size as u32) {
        walk.failed.fetch_min(i, Relaxed);
    }
}

unsafe fn in_list_append(to: &mut KramInList, from: &mut KramInList) -> bool {
    if from.count == 0 {
        return true;
    }
    let count = to.count + from.count;
    if count > to.cap {
        let cap = count.max(to.cap * 2);
        let items = realloc(to.items.cast(), cap * size_of::<KramInFile>());
        if items.is_null() {
            return false;
        }
        to.items = items.cast();
        to.cap = cap;
    }
    ptr::copy_nonoverlapping(from.items, to.items.add(to.count), from.count);
    to.count = count;
    from.count = 0;
    true
}

// A share takes a while for each answer but can work on many at once. Look at
// all inputs side by side, then at all of their folders, and so on downwards.
// The finished list is sorted, so the order in which files turn up is free.
unsafe fn collect_remote(inputs: &[*mut i8], out: &mut KramInList) -> bool {
    let mut places: KramInList = core::mem::zeroed();
    let mut failed = None;
    for (i, &path) in inputs.iter().enumerate() {
        if path.is_null() || *path == 0 {
            kram_in_list_free(&raw mut places);
            return false;
        }
        let prefix = if inputs.len() == 1 {
            cstr!("")
        } else {
            kram_get_basename(path)
        };
        if !in_list_push_ts(&mut places, prefix, path, 0, i as u32, 0) {
            failed = Some(i);
            break;
        }
    }
    let mut files_in = alloc::vec![0; inputs.len()];
    while places.count != 0 && failed.is_none() {
        let mut found = alloc::vec![[core::mem::zeroed::<KramInList>(); 2]; places.count];
        let walk = Walk {
            places: places.items,
            found: found.as_mut_ptr(),
            files: AtomicUsize::new(out.count),
            folders: AtomicUsize::new(0),
            failed: AtomicUsize::new(usize::MAX),
        };
        kram_parallel_read(
            true,
            places.count,
            0,
            walk_place,
            (&raw const walk).cast_mut().cast(),
        );
        let mut bad = walk.failed.load(Relaxed);
        let mut next: KramInList = core::mem::zeroed();
        for (i, [files, folders]) in found.iter_mut().enumerate() {
            let input = (*places.items.add(i)).mtime_unix;
            files_in[input as usize] += files.count;
            for j in 0..folders.count {
                (*folders.items.add(j)).mtime_unix = input;
            }
            if !in_list_append(out, files) || !in_list_append(&mut next, folders) {
                bad = bad.min(i);
            }
            kram_in_list_free(files);
            kram_in_list_free(folders);
        }
        if bad != usize::MAX {
            let place = &*places.items.add(bad);
            if place.size != 0 {
                fprintf!(
                    error_stream(),
                    cstr!("Cannot include input: %s\n"),
                    place.full_path
                );
            }
            failed = Some(place.mtime_unix as usize);
        }
        kram_in_list_free(&raw mut places);
        places = next;
    }
    kram_in_list_free(&raw mut places);
    let Some(i) = failed.or_else(|| files_in.iter().position(|&n| n == 0)) else {
        return true;
    };
    fprintf!(
        error_stream(),
        cstr!("Cannot include input or no files found: %s\n"),
        inputs[i]
    );
    false
}

pub(crate) unsafe fn kram_collect_inputs(input_path: *mut i8, out: *mut KramInList) -> bool {
    kram_collect_inputs_multi(&[input_path], out)
}

pub(crate) unsafe fn kram_collect_inputs_multi(
    input_paths: &[*mut i8],
    out: *mut KramInList,
) -> bool {
    memset(out.cast::<c_void>(), 0, size_of::<KramInList>());
    'fail: {
        let remote = input_paths
            .iter()
            .any(|&path| !path.is_null() && on_network_drive(path));
        (*out).remote = remote;
        if remote && !collect_remote(input_paths, &mut *out) {
            break 'fail;
        }
        // Nothing is left to look for if that was a share.
        let input_paths: &[*mut i8] = if remote { &[] } else { input_paths };
        for &path in input_paths {
            if path.is_null() || *path == 0 {
                break 'fail;
            }
            let prefix: *mut i8 = if input_paths.len() == 1 {
                cstr!("")
            } else {
                kram_get_basename(path)
            };
            let before: usize = (*out).count;
            if !collect_item(path, prefix, out, 0u32) || before == (*out).count {
                fprintf!(
                    error_stream(),
                    cstr!("Cannot include input or no files found: %s\n"),
                    path
                );
                break 'fail;
            }
        }
        if (*out).count == 0 || !check_inputs(out) {
            break 'fail;
        }
        return true;
    }
    kram_in_list_free(out);
    false
}

// Sort the files by name, then refuse unsafe and repeated names.
unsafe fn check_inputs(out: *mut KramInList) -> bool {
    qsort(
        (*out).items as *mut c_void,
        (*out).count,
        size_of::<KramInFile>(),
        Some(cmp_in_file),
    );
    let mut i: usize = 0;
    while i < (*out).count {
        let mut check: [i8; 4096] = [0; 4096];
        if !kram_safe_out_path(
            cstr!("."),
            (*(*out).items.wrapping_add(i)).rel_path,
            check.as_mut_ptr(),
            size_of::<[i8; 4096]>(),
        ) || i != 0
            && cmp_in_file(
                (*out).items.wrapping_add(i - 1usize) as *mut c_void,
                (*out).items.wrapping_add(i) as *mut c_void,
            ) == 0
        {
            fprintf!(
                error_stream(),
                cstr!("Invalid or duplicate archive name: %s\n"),
                (*(*out).items.wrapping_add(i)).rel_path
            );
            return false;
        }
        i += 1usize;
    }
    true
}

pub(crate) unsafe fn kram_in_list_free(list: *mut KramInList) {
    if list.is_null() {
        return;
    }
    {
        let mut i: usize = 0;
        while i < (*list).count {
            free((*(*list).items.wrapping_add(i)).rel_path as *mut c_void);
            free((*(*list).items.wrapping_add(i)).full_path as *mut c_void);
            free((*(*list).items.wrapping_add(i)).held as *mut c_void);
            i += 1usize;
        }
    }
    free((*list).items as *mut c_void);
    memset(list.cast::<c_void>(), 0, size_of::<KramInList>());
}

// Check each component without building a destination during verification.
pub(crate) fn valid_entry_name(name: &[u8]) -> bool {
    if name.is_empty() {
        return false;
    }
    // An optional final separator is allowed for a directory entry.
    let mut path = name;
    while !path.is_empty() {
        let end = path
            .iter()
            .position(|&b| matches!(b, b'/' | b'\\'))
            .unwrap_or(path.len());
        let part = &path[..end];
        if part.is_empty() || part == b".." || part.contains(&b':') {
            return false;
        }
        #[cfg(windows)]
        if part != b"." && matches!(part.last(), Some(b'.' | b' ')) {
            return false;
        }
        path = path.get(end + 1..).unwrap_or_default();
    }
    true
}

#[test]
fn entry_name_components() {
    for name in ["", "/file", "\\file", "../x", "a\\..\\x", "x:y", "a//b"] {
        assert!(!valid_entry_name(name.as_bytes()), "{name}");
    }
    #[cfg(windows)]
    for name in ["a./b", "a /b", "a\\b..", "x\\.. "] {
        assert!(!valid_entry_name(name.as_bytes()), "{name}");
    }
    for name in ["./file", "dir/", "x\\y/z", ".config", "file..txt"] {
        assert!(valid_entry_name(name.as_bytes()), "{name}");
    }
}

pub(crate) unsafe fn kram_safe_out_path(
    out_dir: *mut i8,
    entry_name: *mut i8,
    dst: *mut i8,
    dst_cap: usize,
) -> bool {
    // Nothing can be written there anymore, so do not even decode it.
    if output_lost() {
        return false;
    }
    if out_dir.is_null() || *out_dir == 0 || entry_name.is_null() {
        return false;
    }
    let name = core::ffi::CStr::from_ptr(entry_name).to_bytes();
    let prefix = strlen(out_dir);
    let n = prefix + 1 + name.len();
    if n >= dst_cap || !valid_entry_name(name) {
        return false;
    }
    ptr::copy_nonoverlapping(out_dir, dst, prefix);
    *dst.add(prefix) = b'/' as i8;
    ptr::copy_nonoverlapping(entry_name, dst.add(prefix + 1), name.len() + 1);
    for c in core::slice::from_raw_parts_mut(dst, n) {
        if *c == b'\\' as i8 {
            *c = b'/' as i8;
        }
    }
    true
}

fn compute_depths(nodes: &[HuffNode], idx: i16, depth: u32, lens: &mut [u8]) {
    let n = nodes[idx as usize];
    if n.sym >= 0 {
        lens[n.sym as usize] = depth.min(255) as u8;
        return;
    }
    compute_depths(nodes, n.left, depth + 1, lens);
    compute_depths(nodes, n.right, depth + 1, lens);
}

fn huff_build_core(
    freqs: &[u32],
    max_bits: u32,
    lens_out: &mut [u8],
    force_two_syms: bool,
    active: &mut [core::mem::MaybeUninit<u16>],
    nodes: &mut [core::mem::MaybeUninit<HuffNode>],
    pool: &mut [core::mem::MaybeUninit<i16>],
) {
    let n = freqs.len();
    let cap = n.min(active.len());
    let mut k = 0usize;
    for i in 0..cap {
        if freqs[i] > 0 {
            active[k].write(i as u16);
            k += 1;
        }
    }
    // Safety: active[0..k] were initialized in the loop above.
    let active_init = unsafe { core::slice::from_raw_parts(active.as_ptr().cast::<u16>(), k) };
    if k == 0 {
        if force_two_syms && n >= 2 {
            lens_out[0] = 1;
            lens_out[1] = 1;
        }
        return;
    }
    if k == 1 {
        let s0 = active_init[0] as usize;
        lens_out[s0] = 1;
        if force_two_syms && n >= 2 {
            let other = if s0 == 0 { 1 } else { 0 };
            lens_out[other] = 1;
        }
        return;
    }
    // Build optimal Huffman tree using O(k^2) min-2 extraction (k <= 512).
    let mut pool_n = k;
    for i in 0..k {
        let s = active_init[i] as usize;
        nodes[i].write(HuffNode {
            weight: freqs[s],
            left: -1,
            right: -1,
            sym: s as i16,
        });
        pool[i].write(i as i16);
    }
    // Safety: pool[0..k] were initialized in the loop above.
    let pool_s = unsafe { core::slice::from_raw_parts_mut(pool.as_mut_ptr().cast::<i16>(), k) };
    let mut next_node = k as i16;
    while pool_n > 1 {
        let mut i1 = 0usize;
        let mut i2 = 1usize;
        // Safety: every index stored in pool_s[0..pool_n] is < next_node and initialized.
        let mut w1 = unsafe { nodes[pool_s[0] as usize].assume_init_ref().weight };
        let mut w2 = unsafe { nodes[pool_s[1] as usize].assume_init_ref().weight };
        if w2 < w1 {
            i1 = 1;
            i2 = 0;
            core::mem::swap(&mut w1, &mut w2);
        }
        for i in 2..pool_n {
            let w = unsafe { nodes[pool_s[i] as usize].assume_init_ref().weight };
            if w < w1 {
                i2 = i1;
                w2 = w1;
                i1 = i;
                w1 = w;
            } else if w < w2 {
                i2 = i;
                w2 = w;
            }
        }
        let n1 = pool_s[i1];
        let n2 = pool_s[i2];
        let parent = next_node;
        next_node += 1;
        nodes[parent as usize].write(HuffNode {
            weight: w1.saturating_add(w2),
            left: n1,
            right: n2,
            sym: -1,
        });
        pool_s[i1] = parent;
        pool_n -= 1;
        pool_s[i2] = pool_s[pool_n];
    }
    // Safety: nodes[0..next_node] hold all k leaves and k - 1 merged internal nodes.
    let nodes_init = unsafe {
        core::slice::from_raw_parts(nodes.as_ptr().cast::<HuffNode>(), next_node as usize)
    };
    compute_depths(nodes_init, pool_s[0], 0, lens_out);
    let mut overflow = false;
    for &s_u16 in active_init {
        let s = s_u16 as usize;
        if u32::from(lens_out[s]) > max_bits {
            lens_out[s] = max_bits as u8;
            overflow = true;
        }
    }
    if !overflow {
        return;
    }
    let target = 1u64 << max_bits;
    let mut kraft = 0u64;
    for &s_u16 in active_init {
        let s = s_u16 as usize;
        kraft += 1u64 << (max_bits - u32::from(lens_out[s]));
    }
    // Step B: reduce kraft <= target by incrementing deepest < max_bits (tiebreak: lowest freq)
    while kraft > target {
        let mut best = -1i32;
        let mut best_len = 0u8;
        let mut best_freq = 0u32;
        for &s_u16 in active_init {
            let s = s_u16 as usize;
            let sl = lens_out[s];
            if u32::from(sl) < max_bits {
                let sf = freqs[s];
                if best < 0 || sl > best_len || (sl == best_len && sf < best_freq) {
                    best = s as i32;
                    best_len = sl;
                    best_freq = sf;
                }
            }
        }
        if best < 0 {
            break;
        }
        let bs = best as usize;
        let nl = lens_out[bs] + 1;
        lens_out[bs] = nl;
        kraft -= 1u64 << (max_bits - u32::from(nl));
    }
    // Step C: fill slack up to exact target by decrementing highest-freq eligible symbol
    while kraft < target {
        let rem = target - kraft;
        let mut best = -1i32;
        let mut best_len = 0u8;
        let mut best_freq = 0u32;
        for &s_u16 in active_init {
            let s = s_u16 as usize;
            let sl = lens_out[s];
            if sl > 1 {
                let add = 1u64 << (max_bits - u32::from(sl));
                if add <= rem {
                    let sf = freqs[s];
                    if best < 0 || sf > best_freq || (sf == best_freq && sl > best_len) {
                        best = s as i32;
                        best_len = sl;
                        best_freq = sf;
                    }
                }
            }
        }
        if best < 0 {
            break;
        }
        let bs = best as usize;
        let old_l = lens_out[bs];
        kraft += 1u64 << (max_bits - u32::from(old_l));
        lens_out[bs] = old_l - 1;
    }
}

#[inline(never)]
fn huff_build_large(freqs: &[u32], max_bits: u32, lens_out: &mut [u8], force_two_syms: bool) {
    let mut active = [core::mem::MaybeUninit::<u16>::uninit(); 512];
    let mut nodes = [core::mem::MaybeUninit::<HuffNode>::uninit(); 1024];
    let mut pool = [core::mem::MaybeUninit::<i16>::uninit(); 512];
    huff_build_core(
        freqs,
        max_bits,
        lens_out,
        force_two_syms,
        &mut active,
        &mut nodes,
        &mut pool,
    );
}

#[inline(never)]
pub(crate) fn kram_huff_build_lengths(
    freqs: &[u32],
    max_bits: u32,
    lens_out: &mut [u8],
    force_two_syms: bool,
) {
    let n = freqs.len().min(lens_out.len());
    lens_out[..n].fill(0);
    if n == 0 {
        return;
    }
    if n <= 64 {
        let mut active = [core::mem::MaybeUninit::<u16>::uninit(); 64];
        let mut nodes = [core::mem::MaybeUninit::<HuffNode>::uninit(); 128];
        let mut pool = [core::mem::MaybeUninit::<i16>::uninit(); 64];
        huff_build_core(
            &freqs[..n],
            max_bits,
            &mut lens_out[..n],
            force_two_syms,
            &mut active,
            &mut nodes,
            &mut pool,
        );
    } else {
        huff_build_large(&freqs[..n], max_bits, &mut lens_out[..n], force_two_syms);
    }
}

#[inline(never)]
pub(crate) fn kram_huff_build_codes(lens: &[u8], max_bits: u32, codes_out: &mut [u32]) {
    let n = lens.len().min(codes_out.len());
    let mut bl_count = [0u32; 18];
    for i in 0..n {
        codes_out[i] = 0;
        let l = u32::from(lens[i]);
        if l > 0 && l <= max_bits {
            bl_count[l as usize] += 1;
        }
    }
    let mut next_code = [0u32; 18];
    let mut code = 0u32;
    for b in 1..=max_bits as usize {
        code = (code + bl_count[b - 1]) << 1;
        next_code[b] = code;
    }
    for i in 0..n {
        let l = u32::from(lens[i]);
        if l > 0 && l <= max_bits {
            let c = next_code[l as usize];
            codes_out[i] = c;
            next_code[l as usize] = c + 1;
        }
    }
}

// RAR and ARJ share canonical MSB-first codes. Main alphabets use a 10-bit
// fast table; compact alphabets (distances, repeats, bit-lengths) use an 8-bit
// table to keep decoder state inside L1 cache.
fn huff_dec_build_core(
    fast: &mut [u16],
    fast_bits: usize,
    first_code: &mut [i32; 18],
    max_code: &mut [i32; 18],
    sym_off: &mut [u16; 18],
    syms: &mut [u16],
    lens: &[u8],
    max_bits: usize,
) -> Option<(i32, u16, bool)> {
    if lens.len() > syms.len() || max_bits > 16 {
        return None;
    }
    let mut max_len = 0i32;
    let mut single_sym = 0u16;
    let mut count = [0u16; 18];
    let mut used = 0u32;
    for (symbol, &len) in lens.iter().enumerate() {
        if len == 0 {
            continue;
        }
        if usize::from(len) > max_bits {
            return None;
        }
        count[len as usize] += 1;
        max_len = max_len.max(i32::from(len));
        used += 1;
        single_sym = symbol as u16;
    }
    let is_single = used <= 1;
    if used == 0 {
        return Some((0, 0, true));
    }
    let mut next = [0u32; 18];
    let (mut code, mut offset) = (0u32, 0u16);
    for bits in 1..=max_bits {
        code = (code + u32::from(count[bits - 1])) << 1;
        let end = code + u32::from(count[bits]);
        if end > (1u32 << bits) {
            return None;
        }
        next[bits] = code;
        first_code[bits] = code as i32;
        max_code[bits] = end as i32;
        sym_off[bits] = offset;
        offset += count[bits];
    }
    let mut positions = *sym_off;
    for (symbol, &len) in lens.iter().enumerate() {
        if len == 0 {
            continue;
        }
        let bits = usize::from(len);
        syms[positions[bits] as usize] = symbol as u16;
        positions[bits] += 1;
        if bits <= fast_bits {
            let span = 1 << (fast_bits - bits);
            let start = next[bits] as usize * span;
            next[bits] += 1;
            fast[start..start + span].fill(((symbol << 5) | bits) as u16);
        }
    }
    Some((max_len, single_sym, is_single))
}

impl KramHuffDec {
    pub(crate) const EMPTY: Self = Self {
        fast: [0; 4096],
        first_code: [0; 18],
        max_code: [0; 18],
        sym_off: [0; 18],
        syms: [0; 512],
        max_len: 0,
        single_sym: 0,
        is_single: false,
    };

    fn build_zeroed(&mut self, lens: &[u8], max_bits: usize) -> bool {
        if let Some((max_len, single_sym, is_single)) = huff_dec_build_core(
            &mut self.fast,
            12,
            &mut self.first_code,
            &mut self.max_code,
            &mut self.sym_off,
            &mut self.syms,
            lens,
            max_bits,
        ) {
            self.max_len = max_len;
            self.single_sym = single_sym;
            self.is_single = is_single;
            true
        } else {
            self.max_len = 0;
            self.single_sym = 0;
            self.is_single = false;
            false
        }
    }

    pub(crate) fn build(&mut self, lens: &[u8], max_bits: usize) -> bool {
        self.fast.fill(0);
        self.build_zeroed(lens, max_bits)
    }

    pub(crate) fn build_uninit(
        slot: &mut core::mem::MaybeUninit<Self>,
        lens: &[u8],
        max_bits: usize,
    ) -> bool {
        let p = slot.as_mut_ptr();
        unsafe {
            ptr::write_bytes(p, 0, 1);
            (*p).build_zeroed(lens, max_bits)
        }
    }

    #[inline(always)]
    pub(crate) fn lookup(&self, prefix: u16) -> Option<(u16, u32)> {
        let entry = self.fast[usize::from(prefix >> 4)];
        if entry != 0 {
            return Some((entry >> 5, u32::from(entry & 31)));
        }
        self.lookup_slow(prefix)
    }

    #[cold]
    #[inline(never)]
    fn lookup_slow(&self, prefix: u16) -> Option<(u16, u32)> {
        for bits in 13..=self.max_len as usize {
            let code = i32::from(prefix >> (16 - bits));
            if code < self.max_code[bits] {
                let slot =
                    usize::from(self.sym_off[bits]) + (code - self.first_code[bits]) as usize;
                return Some((*self.syms.get(slot)?, bits as u32));
            }
        }
        None
    }
}

impl KramHuffDecSmall {
    pub(crate) const EMPTY: Self = Self {
        fast: [0; 256],
        first_code: [0; 18],
        max_code: [0; 18],
        sym_off: [0; 18],
        syms: [0; 64],
        max_len: 0,
        single_sym: 0,
        is_single: false,
    };

    fn build_zeroed(&mut self, lens: &[u8], max_bits: usize) -> bool {
        if let Some((max_len, single_sym, is_single)) = huff_dec_build_core(
            &mut self.fast,
            8,
            &mut self.first_code,
            &mut self.max_code,
            &mut self.sym_off,
            &mut self.syms,
            lens,
            max_bits,
        ) {
            self.max_len = max_len;
            self.single_sym = single_sym;
            self.is_single = is_single;
            true
        } else {
            self.max_len = 0;
            self.single_sym = 0;
            self.is_single = false;
            false
        }
    }

    pub(crate) fn build(&mut self, lens: &[u8], max_bits: usize) -> bool {
        self.fast.fill(0);
        self.build_zeroed(lens, max_bits)
    }

    pub(crate) fn build_uninit(
        slot: &mut core::mem::MaybeUninit<Self>,
        lens: &[u8],
        max_bits: usize,
    ) -> bool {
        let p = slot.as_mut_ptr();
        unsafe {
            ptr::write_bytes(p, 0, 1);
            (*p).build_zeroed(lens, max_bits)
        }
    }

    #[inline(always)]
    pub(crate) fn lookup(&self, prefix: u16) -> Option<(u16, u32)> {
        let entry = self.fast[usize::from(prefix >> 8)];
        if entry != 0 {
            return Some((entry >> 5, u32::from(entry & 31)));
        }
        self.lookup_slow(prefix)
    }

    #[cold]
    #[inline(never)]
    fn lookup_slow(&self, prefix: u16) -> Option<(u16, u32)> {
        for bits in 9..=self.max_len as usize {
            let code = i32::from(prefix >> (16 - bits));
            if code < self.max_code[bits] {
                let slot =
                    usize::from(self.sym_off[bits]) + (code - self.first_code[bits]) as usize;
                return Some((*self.syms.get(slot)?, bits as u32));
            }
        }
        None
    }
}

#[cfg(test)]
mod huffman_tests {
    use super::*;

    #[test]
    fn lookup_including_the_longest_code_and_reuse() {
        let mut table = KramHuffDec::EMPTY;
        let mut small = KramHuffDecSmall::EMPTY;
        let mut lens = [0u8; 17];
        for (i, len) in lens.iter_mut().enumerate() {
            *len = (i + 1).min(16) as u8;
        }
        assert!(table.build(&lens, 16));
        assert!(small.build(&lens, 16));
        for prefix in 0..=u16::MAX {
            let leading = prefix.leading_ones();
            let expected = Some((leading as u16, (leading + 1).min(16)));
            assert_eq!(table.lookup(prefix), expected);
            assert_eq!(small.lookup(prefix), expected);
        }
        assert!(!table.build(&[1, 1, 1], 16));
        assert!(!table.build(&[1, 16], 15));
        assert!(table.build(&[0, 1, 0], 15));
        assert_eq!(table.lookup(0), Some((1, 1)));
        assert_eq!(table.lookup(0xffff), None);
        assert!(table.is_single);
        assert_eq!(table.single_sym, 1);

        assert!(!small.build(&[1, 1, 1], 16));
        assert!(!small.build(&[1, 16], 15));
        assert!(!small.build(&[1; 65], 16));
        assert!(small.build(&[0, 1, 0], 15));
        assert_eq!(small.lookup(0), Some((1, 1)));
        assert_eq!(small.lookup(0xffff), None);
        assert!(small.is_single);
        assert_eq!(small.single_sym, 1);
    }

    #[test]
    fn builder_kraft_clamping_and_build_uninit() {
        let mut freqs = [0u32; 20];
        let mut lens = [0u8; 20];
        let mut codes = [0u32; 20];
        freqs[0] = 1;
        freqs[1] = 1;
        for i in 2..20 {
            freqs[i] = freqs[i - 1] + freqs[i - 2];
        }
        kram_huff_build_lengths(&freqs, 14, &mut lens, true);
        let mut kraft = 0u64;
        for &l in &lens {
            assert!((1..=14).contains(&l));
            kraft += 1u64 << (14 - u32::from(l));
        }
        assert_eq!(kraft, 1u64 << 14);
        kram_huff_build_codes(&lens, 14, &mut codes);

        let mut uninit_big = core::mem::MaybeUninit::<KramHuffDec>::uninit();
        let mut uninit_small = core::mem::MaybeUninit::<KramHuffDecSmall>::uninit();
        assert!(KramHuffDec::build_uninit(&mut uninit_big, &lens, 14));
        assert!(KramHuffDecSmall::build_uninit(&mut uninit_small, &lens, 14));
        let big = unsafe { uninit_big.assume_init_ref() };
        let small = unsafe { uninit_small.assume_init_ref() };
        for i in 0..20 {
            let l = u32::from(lens[i]);
            let prefix = (codes[i] << (16 - l)) as u16;
            assert_eq!(big.lookup(prefix), Some((i as u16, l)));
            assert_eq!(small.lookup(prefix), Some((i as u16, l)));
        }

        // Exercise the large (> 64) stack tier too.
        let mut big_freqs = [0u32; 306];
        for (i, f) in big_freqs.iter_mut().enumerate() {
            *f = ((i * 7) % 19) as u32 + 1;
        }
        let mut big_lens = [0u8; 306];
        let mut big_codes = [0u32; 306];
        kram_huff_build_lengths(&big_freqs, 15, &mut big_lens, true);
        let mut big_kraft = 0u64;
        for &l in &big_lens {
            assert!((1..=15).contains(&l));
            big_kraft += 1u64 << (15 - u32::from(l));
        }
        assert_eq!(big_kraft, 1u64 << 15);
        kram_huff_build_codes(&big_lens, 15, &mut big_codes);
        let mut dec = KramHuffDec::EMPTY;
        assert!(dec.build(&big_lens, 15));
        for i in 0..306 {
            let l = u32::from(big_lens[i]);
            let prefix = (big_codes[i] << (16 - l)) as u16;
            assert_eq!(dec.lookup(prefix), Some((i as u16, l)));
        }
    }
}

pub(crate) unsafe fn kram_arc_pack(
    input_path: *mut i8,
    output_path: *mut i8,
    mut fmt: i32,
    mode: i32,
    nopts: *mut KramNeuralOpts,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    if fmt == ARC_FMT_AUTO {
        fmt = arc_fmt_from_ext(output_path);
    }
    if fmt == ARC_FMT_ISO {
        return kram_arc_pack_multi(&[input_path], output_path, fmt, mode, nopts, stats, quiet);
    }
    kram_output_begin(output_path);
    kram_progress_report(0.0f64, cstr!("Scanning files..."));
    match fmt {
        ARC_FMT_KRM => kram_pack(input_path, output_path, mode, nopts, stats, quiet),
        ARC_FMT_ZIP => zip_arc_pack(input_path, output_path, mode, stats, quiet),
        ARC_FMT_RAR => rar_arc_pack(input_path, output_path, mode, stats, quiet),
        ARC_FMT_ARJ => arj_arc_pack(input_path, output_path, mode, stats, quiet),
        _ => kram_pack(input_path, output_path, mode, nopts, stats, quiet),
    }
}

pub(crate) unsafe fn kram_arc_unpack(
    archive_path: *mut i8,
    output_dir_or_null: *mut i8,
    stats: *mut KramUnpackStats,
    quiet: bool,
) -> bool {
    if !stats.is_null() {
        memset(stats.cast::<c_void>(), 0, size_of::<KramUnpackStats>());
    }
    if !output_dir_or_null.is_null() {
        kram_output_begin(output_dir_or_null);
    }
    let start = kram_now_sec();
    let fp = kram_open_read(archive_path);
    let fmt = detect_format(archive_path, fp);
    if fmt == ARC_FMT_KRM {
        // The KRAM reader takes ownership, rewinds and validates the header.
        return kram_unpack_file(archive_path, fp, output_dir_or_null, stats, quiet, start);
    }
    if !fp.is_null() {
        fclose(fp);
    }
    match fmt {
        ARC_FMT_ZIP => zip_arc_unpack(archive_path, output_dir_or_null, stats, quiet),
        ARC_FMT_RAR => rar_arc_unpack(archive_path, output_dir_or_null, stats, quiet),
        ARC_FMT_ARJ => arj_arc_unpack(archive_path, output_dir_or_null, stats, quiet),
        ARC_FMT_ISO => iso_arc_unpack(archive_path, output_dir_or_null, stats, quiet),
        // Every readable file gets a format, if only from its extension.
        _ => {
            fprintf!(
                error_stream(),
                cstr!("Error: cannot read archive: %s\n"),
                archive_path
            );
            false
        }
    }
}

pub(crate) unsafe fn kram_arc_info(archive_path: *mut i8) -> bool {
    // The C runtime buffers files and pipes, but sends a console one write
    // per line. A listing can have 500,000 lines. The stream keeps this
    // buffer until the program exits, so it has to be static.
    static mut SCREEN: [i8; 65536] = [0; 65536];
    let out = output_stream();
    if _isatty(_fileno(out)) != 0 {
        setvbuf(out, (&raw mut SCREEN).cast(), 0, 65536);
    }
    let fmt: i32 = arc_fmt_from_file(archive_path);
    let ok = match fmt {
        ARC_FMT_KRM => kram_info(archive_path),
        ARC_FMT_ZIP => zip_arc_info(archive_path),
        ARC_FMT_RAR => rar_arc_info(archive_path),
        ARC_FMT_ARJ => arj_arc_info(archive_path),
        ARC_FMT_ISO => iso_arc_info(archive_path),
        _ => {
            fprintf!(
                error_stream(),
                cstr!("Error: cannot read archive: %s\n"),
                archive_path
            );
            false
        }
    };
    // Show every line, after a failure too, before anything else is printed.
    fflush(out);
    ok
}

pub(crate) unsafe fn kram_arc_listing_free(lst: *mut KramArcListing) {
    if lst.is_null() {
        return;
    }
    if (*lst).paths.is_null() {
        let mut i: usize = 0;
        while i < (*lst).n_entries {
            free((*(*lst).entries.wrapping_add(i)).path as *mut c_void);
            i += 1usize;
        }
    } else {
        free((*lst).paths.cast());
    }
    free((*lst).entries as *mut c_void);
    free((*lst).buckets as *mut c_void);
    memset(lst.cast::<c_void>(), 0, size_of::<KramArcListing>());
}

pub(crate) unsafe fn kram_arc_list(archive_path: *mut i8, out: *mut KramArcListing) -> bool {
    memset(out.cast::<c_void>(), 0, size_of::<KramArcListing>());
    let fp = kram_open_read(archive_path);
    if fp.is_null() {
        return false;
    }
    let fmt: i32 = detect_format(archive_path, fp);
    // Identify the file before its directory is read. If it changes in the
    // meantime, no preview will trust the positions in this listing.
    let stamp = file_stamp(fp);
    fclose(fp);
    let ok = match fmt {
        ARC_FMT_KRM => kram_list_krm(archive_path, out),
        ARC_FMT_ZIP => zip_arc_list(archive_path, out),
        ARC_FMT_RAR => rar_arc_list(archive_path, out),
        ARC_FMT_ARJ => arj_arc_list(archive_path, out),
        ARC_FMT_ISO => iso_arc_list(archive_path, out),
        _ => false,
    };
    (*out).stamp = stamp.unwrap_or_default();
    ok
}

pub(crate) unsafe fn kram_arc_extract_one(
    archive_path: *mut i8,
    entry_path: *mut i8,
    out: *mut KramBuf,
) -> bool {
    buf_init(out);
    let fmt: i32 = arc_fmt_from_file(archive_path);
    match fmt {
        ARC_FMT_KRM => kram_extract_one_krm(archive_path, entry_path, out),
        ARC_FMT_ZIP => zip_arc_extract_one(archive_path, entry_path, out),
        ARC_FMT_RAR => rar_arc_extract_one(archive_path, entry_path, out),
        ARC_FMT_ARJ => arj_arc_extract_one(archive_path, entry_path, out),
        ARC_FMT_ISO => iso_arc_extract_one(archive_path, entry_path, ptr::null(), out),
        _ => false,
    }
}

pub(crate) unsafe fn kram_arc_pack_multi(
    input_paths: &[*mut i8],
    output_path: *mut i8,
    mut fmt: i32,
    mode: i32,
    nopts: *mut KramNeuralOpts,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    if fmt == ARC_FMT_AUTO {
        fmt = arc_fmt_from_ext(output_path);
    }
    kram_output_begin(output_path);
    kram_progress_report(0.0f64, cstr!("Scanning files..."));
    let mut fl: KramInList = unsafe { core::mem::zeroed() };
    if !kram_collect_inputs_multi(input_paths, &raw mut fl) {
        return false;
    }
    let ok = pack_inputs(&raw mut fl, output_path, fmt, mode, nopts, stats, quiet);
    kram_in_list_free(&raw mut fl);
    ok
}

unsafe fn pack_inputs(
    fl: *mut KramInList,
    output_path: *mut i8,
    fmt: i32,
    mode: i32,
    nopts: *mut KramNeuralOpts,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    kram_output_begin(output_path);
    match fmt {
        ARC_FMT_ZIP => zip_arc_pack_list(fl, output_path, mode, stats, quiet),
        ARC_FMT_RAR => rar_arc_pack_list(fl, output_path, mode, stats, quiet),
        ARC_FMT_ARJ => arj_arc_pack_list(fl, output_path, mode, stats, quiet),
        ARC_FMT_ISO => iso_arc_pack_list(fl, output_path, stats, quiet),
        _ => kram_pack_list(fl, output_path, mode, nopts, stats, quiet),
    }
}

#[cfg(windows)]
unsafe fn remove_temp_tree(path: *mut u16, len: usize, cap: usize) -> bool {
    if len + 3usize > cap {
        return false;
    }
    wcscpy(path.wrapping_add(len), wide!("\\*"));
    let mut fd: _WIN32_FIND_DATAW = unsafe { core::mem::zeroed() };
    let h: *mut c_void = FindFirstFileW(path, &raw mut fd);
    let mut ok: bool = true;
    if h != -1isize as *mut c_void {
        loop {
            'step1: {
                if wcscmp(&raw mut fd.cFileName as *mut u16, wide!(".")) == 0
                    || wcscmp(&raw mut fd.cFileName as *mut u16, wide!("..")) == 0
                {
                    break 'step1;
                }
                let n: usize = wcslen(&raw mut fd.cFileName as *mut u16);
                if len + n + 2usize > cap {
                    ok = false;
                    break 'step1;
                }
                wcscpy(
                    path.wrapping_add(len).wrapping_add(1),
                    &raw mut fd.cFileName as *mut u16,
                );
                if fd.dwFileAttributes & 16u32 == 0 {
                    if DeleteFileW(path) == 0 {
                        ok = false;
                    }
                } else if fd.dwFileAttributes & 1024u32 != 0 {
                    if RemoveDirectoryW(path) == 0 {
                        ok = false;
                    }
                } else if !remove_temp_tree(path, len + n + 1usize, cap) {
                    ok = false;
                }
            }
            if FindNextFileW(h, &raw mut fd) == 0 {
                break;
            }
        }
        FindClose(h);
    }
    *path.wrapping_add(len) = 0u16;
    RemoveDirectoryW(path) != 0 && ok
}

#[cfg(windows)]
unsafe fn remove_dir_rec(dir: *mut i8) -> bool {
    let mut path: [u16; 4096] = [0; 4096];
    kram_wpath(dir, &raw mut path as *mut u16, KRAM_PATH_CAP as usize)
        && remove_temp_tree(
            &raw mut path as *mut u16,
            wcslen(&raw mut path as *mut u16),
            KRAM_PATH_CAP as usize,
        )
}

#[cfg(target_os = "linux")]
unsafe fn remove_dir_rec(dir: *mut i8) -> bool {
    let d: *mut c_void = opendir(dir);
    if !d.is_null() {
        let mut ent: *mut dirent = ptr::null_mut::<dirent>();
        'cycle1: while !({
            ent = readdir(d);
            ent
        })
        .is_null()
        {
            if strcmp(&raw mut (*ent).d_name as *mut i8, cstr!(".")) == 0
                || strcmp(&raw mut (*ent).d_name as *mut i8, cstr!("..")) == 0
            {
                continue 'cycle1;
            }
            let mut sub: [i8; 4096] = [0; 4096];
            if snprintf!(
                &raw mut sub as *mut i8,
                size_of::<[i8; 4096]>(),
                cstr!("%s/%s"),
                dir,
                &raw mut (*ent).d_name as *mut i8
            ) as usize
                >= size_of::<[i8; 4096]>()
            {
                continue 'cycle1;
            }
            let mut st: stat = unsafe { core::mem::zeroed() };
            if lstat(sub.as_mut_ptr(), &raw mut st) == 0 && st.st_mode & 61440u32 == 16384u32 {
                remove_dir_rec(sub.as_mut_ptr());
            } else {
                unlink(sub.as_mut_ptr());
            }
        }
        closedir(d);
    }
    rmdir(dir) == 0
}

// Add the files that were unpacked to the folder to those already listed.
unsafe fn collect_converted(dir: *mut i8, files: *mut KramInList) -> bool {
    kram_progress_report(0.0f64, cstr!("Scanning files..."));
    if !collect_item(dir, cstr!(""), files, 0u32) || (*files).count == 0 {
        fprintf!(
            error_stream(),
            cstr!("Cannot include input or no files found: %s\n"),
            dir
        );
        return false;
    }
    check_inputs(files)
}

pub(crate) unsafe fn kram_arc_convert(
    in_archive: *mut i8,
    out_archive: *mut i8,
    mut out_fmt: i32,
    mode: i32,
    nopts: *mut KramNeuralOpts,
) -> bool {
    kram_output_begin(out_archive);
    // Say this now instead of after unpacking a large archive for nothing.
    if output_exists(out_archive) {
        tell_exists(out_archive);
        return false;
    }
    let mut tmp_dir: [i8; 4096] = [0; 4096];
    #[cfg(windows)]
    {
        let mut dir: [u16; 4096] = [0; 4096];
        let mut tmp_base: [i8; 4096] = [0; 4096];
        let n: u32 = GetTempPathW(KRAM_PATH_CAP as u32, dir.as_mut_ptr());
        if n == 0
            || n >= KRAM_PATH_CAP as u32
            || WideCharToMultiByte(
                65001u32,
                128u32,
                dir.as_mut_ptr(),
                -1,
                tmp_base.as_mut_ptr(),
                size_of::<[i8; 4096]>() as i32,
                ptr::null_mut::<i8>(),
                ptr::null_mut::<i32>(),
            ) == 0
        {
            return false;
        }
        let used: i32 = snprintf!(
            &raw mut tmp_dir as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%skram_conv_%lu_%llu"),
            &raw mut tmp_base as *mut i8,
            GetCurrentProcessId(),
            GetTickCount64()
        );
        if used < 0 || used as usize >= size_of::<[i8; 4096]>() {
            return false;
        }
        if !kram_wpath(
            tmp_dir.as_mut_ptr(),
            dir.as_mut_ptr(),
            KRAM_PATH_CAP as usize,
        ) || !noted(
            CreateDirectoryW(dir.as_mut_ptr(), ptr::null_mut::<_SECURITY_ATTRIBUTES>()) != 0,
        ) {
            tell_write_error(tmp_dir.as_mut_ptr());
            return false;
        }
    }
    #[cfg(target_os = "linux")]
    {
        let mut tmp_base: *mut i8 = getenv(cstr!("TMPDIR"));
        if tmp_base.is_null() || *tmp_base == 0 {
            tmp_base = cstr!("/tmp");
        }
        let used: i32 = snprintf!(
            &raw mut tmp_dir as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%s/kram_conv_%lu_%llu"),
            tmp_base,
            getpid() as u64,
            (kram_now_sec() * 1.0E+6f64) as u64
        );
        if used < 0 || used as usize >= size_of::<[i8; 4096]>() {
            return false;
        }
        if !noted(mkdir(tmp_dir.as_mut_ptr(), 448u32) == 0) {
            tell_write_error(tmp_dir.as_mut_ptr());
            return false;
        }
    }
    let in_fmt: i32 = arc_fmt_from_file(in_archive);
    if out_fmt == ARC_FMT_AUTO {
        out_fmt = arc_fmt_from_ext(out_archive);
    }
    printf!(
        cstr!("Converting %s [%s] -> %s [%s]...\n"),
        in_archive,
        arc_fmt_name(in_fmt),
        out_archive,
        arc_fmt_name(out_fmt)
    );
    let mut files: KramInList = core::mem::zeroed();
    let scratch = Scratch::new(tmp_dir.as_mut_ptr());
    scratch.start();
    let ok: bool = kram_arc_unpack(
        in_archive,
        tmp_dir.as_mut_ptr(),
        ptr::null_mut::<KramUnpackStats>(),
        false,
    ) && scratch.finish(&mut files)
        && collect_converted(tmp_dir.as_mut_ptr(), &raw mut files)
        && pack_inputs(
            &raw mut files,
            out_archive,
            out_fmt,
            mode,
            nopts,
            ptr::null_mut::<KramPackStats>(),
            false,
        );
    kram_in_list_free(&raw mut files);
    if !remove_dir_rec(tmp_dir.as_mut_ptr()) {
        fprintf!(
            error_stream(),
            cstr!("Could not fully clean temporary directory: %s\n"),
            &raw mut tmp_dir as *mut i8
        );
    }
    ok
}

#[cfg(target_os = "linux")]
unsafe fn unix_to_dos(mut t: i64) -> u32 {
    let mut lt: tm = unsafe { core::mem::zeroed() };
    if !localtime_r(&raw mut t, &raw mut lt).is_null() && lt.tm_year >= 80 {
        let yr: u32 = (lt.tm_year - 80) as u32;
        let fdate: u32 = yr << 9 | ((lt.tm_mon + 1) as u32) << 5 | lt.tm_mday as u32;
        let ftime: u32 =
            (lt.tm_hour as u32) << 11 | (lt.tm_min as u32) << 5 | lt.tm_sec as u32 >> 1;
        return fdate << 16 | ftime;
    }
    ((2026 - 1980 << 9 | 1 << 5 | 1) as u32) << 16
}

// Copy from the decoded prefix, repeating the pattern for overlapping
// matches. The caller has checked the distance and output capacity.
// An independent RAR member can refer to the zeroed initial dictionary.
// ARJ validates its distance against the prefix and never needs padding.
#[inline]
pub(crate) unsafe fn copy_match_raw(
    data: *mut u8,
    out_pos: usize,
    distance: usize,
    len: usize,
) {
    if len == 0 {
        return;
    }
    let mut dst = data.add(out_pos);
    let mut left = len;
    if distance > out_pos {
        let zeros = left.min(distance - out_pos);
        let mut z = 0usize;
        while z + 8 <= zeros {
            dst.add(z).cast::<u64>().write_unaligned(0);
            z += 8;
        }
        while z < zeros {
            *dst.add(z) = 0;
            z += 1;
        }
        dst = dst.add(zeros);
        left -= zeros;
        if left == 0 {
            return;
        }
    }
    let src = dst.sub(distance);
    if distance >= 8 {
        // Safe even when 8 <= distance < left because each 8-byte read stays
        // at least 8 bytes behind the write cursor.
        let mut i = 0usize;
        while i + 8 <= left {
            let w = src.add(i).cast::<u64>().read_unaligned();
            dst.add(i).cast::<u64>().write_unaligned(w);
            i += 8;
        }
        while i < left {
            *dst.add(i) = *src.add(i);
            i += 1;
        }
    } else if distance == 1 {
        let b = *src;
        let fill = u64::from(b).wrapping_mul(0x0101_0101_0101_0101);
        let mut i = 0usize;
        while i + 8 <= left {
            dst.add(i).cast::<u64>().write_unaligned(fill);
            i += 8;
        }
        while i < left {
            *dst.add(i) = b;
            i += 1;
        }
    } else if left <= 32 {
        for i in 0..left {
            *dst.add(i) = *src.add(i);
        }
    } else {
        let mut span = distance;
        while span < 8 && left > span {
            for i in 0..span {
                *dst.add(i) = *src.add(i);
            }
            dst = dst.add(span);
            left -= span;
            span *= 2;
        }
        while left > span {
            ptr::copy_nonoverlapping(src, dst, span);
            dst = dst.add(span);
            left -= span;
            span *= 2;
        }
        ptr::copy_nonoverlapping(src, dst, left);
    }
}

#[inline]
pub(crate) unsafe fn copy_match(out: &mut KramBuf, distance: usize, len: usize) {
    debug_assert!(distance != 0 && len <= out.cap - out.len);
    copy_match_raw(out.data, out.len, distance, len);
    out.len += len;
}

#[cfg(test)]
mod match_tests {
    use super::*;
    #[test]
    fn overlap_and_initial_window() {
        for prefix in 0..=40 {
            for distance in 1..=48 {
                for len in [1, 2, 3, 7, 8, 9, 16, 17, 31, 32, 33, 259, 2048] {
                    let mut buf = [0xcd; 2100];
                    let mut expected = buf;
                    for i in 0..prefix {
                        buf[i] = (i * 13) as u8;
                        expected[i] = buf[i];
                    }
                    for i in prefix..prefix + len {
                        expected[i] = if i < distance {
                            0
                        } else {
                            expected[i - distance]
                        };
                    }
                    let mut dest = KramBuf {
                        data: buf.as_mut_ptr(),
                        len: prefix,
                        cap: prefix + len,
                    };
                    unsafe {
                        copy_match(&mut dest, distance, len);
                    }
                    assert_eq!(dest.len, prefix + len);
                    assert_eq!(buf, expected);
                }
            }
        }
    }
}

// Stream stored ARJ and RAR payloads through one bounded buffer. The
// caller validates the resulting checksum before publishing the file.
pub(crate) unsafe fn read_stored(
    input: *mut KramInput,
    offset: usize,
    len: usize,
    file: *mut _iobuf,
    check: bool,
) -> Option<u32> {
    let mut scratch = alloc::vec::Vec::<u8>::new();
    let size = len.min(65536);
    scratch.try_reserve_exact(size).ok()?;
    let buf = scratch.as_mut_ptr();
    let mut crc = 0;
    let mut pos = 0;
    while pos < len {
        let n = (len - pos).min(size);
        if !kram_input_read(input, offset.checked_add(pos)?, buf.cast(), n) {
            return None;
        }
        if !file.is_null() && fwrite(buf.cast(), 1, n, file) != n {
            return None;
        }
        if check {
            crc = kram_crc32_update(crc, buf, n);
        }
        pos += n;
    }
    Some(crc)
}

#[cfg(test)]
mod split_create_tests {
    use super::*;
    use std::path::{Path, PathBuf};

    struct SplitGuard;
    impl Drop for SplitGuard {
        fn drop(&mut self) {
            unsafe {
                kram_split_set(0);
            }
        }
    }

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            static SEQ: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(std::format!(
                "kram-split-create-{}-{}-{}",
                tag,
                std::process::id(),
                SEQ.fetch_add(1, Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn cpath(p: &Path) -> CString {
        CString::new(p.to_str().unwrap()).unwrap()
    }

    fn make_payloads() -> Vec<(&'static str, Vec<u8>)> {
        // 1) Small text file
        let f1 = b"Hello multi-volume world!\nLine two of text.\n".to_vec();
        // 2) Compressible file (~36 KB)
        let mut f2 = Vec::with_capacity(36_000);
        for i in 0..900u32 {
            let line = std::format!("record-{i:04}: alpha beta gamma delta 0123456789\n");
            f2.extend_from_slice(line.as_bytes());
        }
        // 3) Incompressible pseudorandom file (~30 KB) so compressed output
        //    is guaranteed to span several 8 KiB volumes in every format.
        let mut f3 = Vec::with_capacity(30_000);
        let mut s = 0x1234_5678_9abc_def0u64;
        for _ in 0..30_000 {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            f3.push((s >> 32) as u8);
        }
        // 4) Nested subdirectory file
        let mut f4 = Vec::with_capacity(10_000);
        for i in 0..10_000usize {
            f4.push(((i * 73) ^ (i >> 3)) as u8);
        }
        alloc::vec![
            ("hello.txt", f1),
            ("compressible.log", f2),
            ("random.bin", f3),
            ("sub/nested.dat", f4),
        ]
    }

    fn write_inputs(root: &Path, files: &[(&str, Vec<u8>)]) {
        for (rel, data) in files {
            let p = root.join(rel);
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&p, data).unwrap();
        }
    }

    fn verify_and_roundtrip(
        arc_path: &Path,
        out_dir: &Path,
        files: &[(&str, Vec<u8>)],
        label: &str,
    ) {
        let arc_c = cpath(arc_path);
        unsafe {
            // List
            let mut lst: KramArcListing = core::mem::zeroed();
            assert!(
                kram_arc_list(arc_c.as_ptr().cast_mut(), &raw mut lst),
                "{label}: kram_arc_list failed on {}",
                arc_path.display()
            );
            let entries = core::slice::from_raw_parts(lst.entries, lst.n_entries);
            assert_eq!(
                entries.iter().filter(|e| !e.is_dir).count(),
                files.len(),
                "{label}: entry count mismatch"
            );
            kram_arc_listing_free(&raw mut lst);

            // Verify (in-memory)
            let mut vstats: KramUnpackStats = core::mem::zeroed();
            assert!(
                kram_arc_unpack(
                    arc_c.as_ptr().cast_mut(),
                    ptr::null_mut(),
                    &raw mut vstats,
                    true,
                ),
                "{label}: verify failed on {}",
                arc_path.display()
            );
            assert_eq!(vstats.verified_ok, files.len(), "{label}: verified_ok mismatch");

            // Extract single entry (preview path)
            for (rel, expected) in files {
                let rel_c = CString::new(*rel).unwrap();
                let mut buf: KramBuf = core::mem::zeroed();
                assert!(
                    kram_arc_extract_one(
                        arc_c.as_ptr().cast_mut(),
                        rel_c.as_ptr().cast_mut(),
                        &raw mut buf,
                    ),
                    "{label}: extract_one failed for {rel} on {}",
                    arc_path.display()
                );
                assert_eq!(buf.bytes(), expected.as_slice(), "{label}: extract_one bytes mismatch for {rel}");
                buf_free(&raw mut buf);
            }

            // Full unpack to disk
            let _ = std::fs::remove_dir_all(out_dir);
            let out_c = cpath(out_dir);
            let mut ustats: KramUnpackStats = core::mem::zeroed();
            assert!(
                kram_arc_unpack(
                    arc_c.as_ptr().cast_mut(),
                    out_c.as_ptr().cast_mut(),
                    &raw mut ustats,
                    true,
                ),
                "{label}: unpack failed on {}",
                arc_path.display()
            );
            assert_eq!(ustats.verified_ok, files.len(), "{label}: unpack count mismatch");
        }
        for (rel, expected) in files {
            let got = std::fs::read(out_dir.join(rel)).unwrap();
            assert_eq!(got, *expected, "{label}: unpacked bytes mismatch for {rel}");
        }
    }

    #[test]
    fn split_iso_detects_the_descriptor_across_volumes() {
        let _guard = SplitGuard;
        let tmp = TempDir::new("iso");
        let src = tmp.0.join("src");
        let files = make_payloads();
        write_inputs(&src, &files);
        for (name, limit) in [("image.iso", 4096), ("renamed", 32770)] {
            let base = cpath(&tmp.0.join(name));
            unsafe {
                kram_split_set(limit);
                assert!(kram_arc_pack(
                    cpath(&src).as_ptr().cast_mut(),
                    base.as_ptr().cast_mut(),
                    ARC_FMT_ISO,
                    MODE_BALANCED,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    true
                ));
                kram_split_set(0);
            }
            let part = tmp.0.join(std::format!("{name}.002"));
            verify_and_roundtrip(&part, &tmp.0.join("out"), &files, name);
            std::fs::remove_file(tmp.0.join(std::format!("{name}.003"))).unwrap();
            unsafe {
                assert!(!kram_arc_unpack(
                    cpath(&part).as_ptr().cast_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    true
                ));
            }
        }
    }

    #[test]
    fn split_pack_and_convert_roundtrip_all_formats() {
        let _guard = SplitGuard;
        let tmp = TempDir::new("all");
        let src_dir = tmp.0.join("src");
        let files = make_payloads();
        write_inputs(&src_dir, &files);
        let src_c = cpath(&src_dir);
        let split_size: u64 = 8192;

        // 1. KRAM split (.kram.001, .kram.002, ...)
        {
            let base = tmp.0.join("out.kram");
            let base_c = cpath(&base);
            unsafe {
                kram_split_set(split_size);
                let mut ps: KramPackStats = core::mem::zeroed();
                assert!(kram_arc_pack(
                    src_c.as_ptr().cast_mut(),
                    base_c.as_ptr().cast_mut(),
                    ARC_FMT_KRM,
                    MODE_BALANCED,
                    ptr::null_mut(),
                    &raw mut ps,
                    true,
                ));
                kram_split_set(0);
            }
            assert!(!base.exists(), "KRAM split should not leave unsplit base");
            let p1 = tmp.0.join("out.kram.001");
            let p2 = tmp.0.join("out.kram.002");
            let p3 = tmp.0.join("out.kram.003");
            assert!(p1.exists() && p2.exists() && p3.exists(), "KRAM should create >=3 volumes");
            assert!(std::fs::metadata(&p1).unwrap().len() <= split_size);
            assert!(std::fs::metadata(&p2).unwrap().len() <= split_size);
            verify_and_roundtrip(&p1, &tmp.0.join("u_krm_1"), &files, "kram-first");
            verify_and_roundtrip(&p2, &tmp.0.join("u_krm_2"), &files, "kram-second");
        }

        // 2. ZIP native PKWARE split (.z01, .z02, ..., .zip)
        {
            let base = tmp.0.join("out.zip");
            let base_c = cpath(&base);
            unsafe {
                kram_split_set(split_size);
                let mut ps: KramPackStats = core::mem::zeroed();
                assert!(kram_arc_pack(
                    src_c.as_ptr().cast_mut(),
                    base_c.as_ptr().cast_mut(),
                    ARC_FMT_ZIP,
                    MODE_BALANCED,
                    ptr::null_mut(),
                    &raw mut ps,
                    true,
                ));
                kram_split_set(0);
            }
            let z1 = tmp.0.join("out.z01");
            let z2 = tmp.0.join("out.z02");
            assert!(z1.exists() && z2.exists() && base.exists(), "ZIP should create .z01/.z02/.../.zip");
            let z1_bytes = std::fs::read(&z1).unwrap();
            assert_eq!(&z1_bytes[..4], b"PK\x07\x08", "ZIP .z01 must begin with PKWARE split signature");
            assert!(z1_bytes.len() as u64 <= split_size);
            assert!(std::fs::metadata(&z2).unwrap().len() <= split_size);
            verify_and_roundtrip(&base, &tmp.0.join("u_zip_last"), &files, "zip-last");
            verify_and_roundtrip(&z1, &tmp.0.join("u_zip_first"), &files, "zip-first");
        }

        // 3. RAR5 native multi-volume (.part01.rar, .part02.rar, ...)
        {
            let base = tmp.0.join("out.rar");
            let base_c = cpath(&base);
            unsafe {
                kram_split_set(split_size);
                let mut ps: KramPackStats = core::mem::zeroed();
                assert!(kram_arc_pack(
                    src_c.as_ptr().cast_mut(),
                    base_c.as_ptr().cast_mut(),
                    ARC_FMT_RAR,
                    MODE_BALANCED,
                    ptr::null_mut(),
                    &raw mut ps,
                    true,
                ));
                kram_split_set(0);
            }
            assert!(!base.exists(), "RAR5 split should not leave unsplit .rar");
            let r1 = tmp.0.join("out.part01.rar");
            let r2 = tmp.0.join("out.part02.rar");
            let r3 = tmp.0.join("out.part03.rar");
            assert!(r1.exists() && r2.exists() && r3.exists(), "RAR5 should create >=3 volumes");
            for p in [&r1, &r2, &r3] {
                let b = std::fs::read(p).unwrap();
                assert_eq!(&b[..8], b"Rar!\x1a\x07\x01\x00", "RAR5 volume signature missing");
                assert!(b.len() as u64 <= split_size, "RAR5 volume exceeded split_size");
            }
            verify_and_roundtrip(&r1, &tmp.0.join("u_rar_1"), &files, "rar-first");
            verify_and_roundtrip(&r2, &tmp.0.join("u_rar_2"), &files, "rar-second");
        }

        // 4. ARJ native multi-volume (.arj, .a01, .a02, ...)
        {
            let base = tmp.0.join("out.arj");
            let base_c = cpath(&base);
            unsafe {
                kram_split_set(split_size);
                let mut ps: KramPackStats = core::mem::zeroed();
                assert!(kram_arc_pack(
                    src_c.as_ptr().cast_mut(),
                    base_c.as_ptr().cast_mut(),
                    ARC_FMT_ARJ,
                    MODE_BALANCED,
                    ptr::null_mut(),
                    &raw mut ps,
                    true,
                ));
                kram_split_set(0);
            }
            let a1 = tmp.0.join("out.a01");
            let a2 = tmp.0.join("out.a02");
            assert!(base.exists() && a1.exists() && a2.exists(), "ARJ should create .arj/.a01/.a02");
            for p in [&base, &a1, &a2] {
                let b = std::fs::read(p).unwrap();
                assert_eq!(&b[..2], &[0x60, 0xea], "ARJ volume signature missing");
                assert!(b.len() as u64 <= split_size, "ARJ volume exceeded split_size");
            }
            verify_and_roundtrip(&base, &tmp.0.join("u_arj_1"), &files, "arj-first");
            verify_and_roundtrip(&a1, &tmp.0.join("u_arj_2"), &files, "arj-second");
        }

        // 5. Single-volume fallback when archive fits within split_size
        let huge_split: u64 = 10 * 1024 * 1024;
        for (ext, fmt, unexpected_part) in [
            ("kram", ARC_FMT_KRM, "single.kram.001"),
            ("zip", ARC_FMT_ZIP, "single.z01"),
            ("rar", ARC_FMT_RAR, "single.part01.rar"),
            ("arj", ARC_FMT_ARJ, "single.a01"),
        ] {
            let p = tmp.0.join(std::format!("single.{ext}"));
            let p_c = cpath(&p);
            unsafe {
                kram_split_set(huge_split);
                let mut ps: KramPackStats = core::mem::zeroed();
                assert!(
                    kram_arc_pack(
                        src_c.as_ptr().cast_mut(),
                        p_c.as_ptr().cast_mut(),
                        fmt,
                        MODE_FAST,
                        ptr::null_mut(),
                        &raw mut ps,
                        true,
                    ),
                    "single-volume fallback pack failed for {ext}"
                );
                kram_split_set(0);
            }
            assert!(p.exists(), "single-volume {ext} file missing");
            assert!(
                !tmp.0.join(unexpected_part).exists(),
                "single-volume {ext} should not create {unexpected_part}"
            );
            verify_and_roundtrip(
                &p,
                &tmp.0.join(std::format!("u_single_{ext}")),
                &files,
                ext,
            );
        }

        // 6. Convert with split: single.zip -> conv.part01.rar -> conv2.z01..conv2.zip
        {
            let in_zip = tmp.0.join("single.zip");
            let out_rar = tmp.0.join("conv.rar");
            let in_zip_c = cpath(&in_zip);
            let out_rar_c = cpath(&out_rar);
            unsafe {
                kram_split_set(split_size);
                assert!(kram_arc_convert(
                    in_zip_c.as_ptr().cast_mut(),
                    out_rar_c.as_ptr().cast_mut(),
                    ARC_FMT_RAR,
                    MODE_FAST,
                    ptr::null_mut(),
                ));
                kram_split_set(0);
            }
            let r1 = tmp.0.join("conv.part01.rar");
            let r2 = tmp.0.join("conv.part02.rar");
            assert!(r1.exists() && r2.exists(), "convert -> split RAR5 volumes missing");
            verify_and_roundtrip(&r1, &tmp.0.join("u_conv_rar"), &files, "conv-rar");

            let out_zip = tmp.0.join("conv2.zip");
            let r1_c = cpath(&r1);
            let out_zip_c = cpath(&out_zip);
            unsafe {
                kram_split_set(split_size);
                assert!(kram_arc_convert(
                    r1_c.as_ptr().cast_mut(),
                    out_zip_c.as_ptr().cast_mut(),
                    ARC_FMT_ZIP,
                    MODE_FAST,
                    ptr::null_mut(),
                ));
                kram_split_set(0);
            }
            assert!(tmp.0.join("conv2.z01").exists() && out_zip.exists());
            verify_and_roundtrip(&out_zip, &tmp.0.join("u_conv_zip"), &files, "conv-zip");
        }
    }
}
