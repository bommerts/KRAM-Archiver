//! Big files in ZIP archives.
//!
//! A big file is read in pieces of 1 MiB, which are compressed and checked on
//! all cores, so it never has to fit in memory. Every piece ends on a whole
//! byte and together they form one ordinary Deflate stream for any ZIP program.
use crate::*;
use alloc::{boxed::Box, vec::Vec};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

const PIECE: u64 = 1 << 20;
// Deflate can refer back this far. A piece starts with a look at the end of
// the one before it, so cutting up a file hardly changes its packed size.
const WINDOW: usize = 32 << 10;
// Every 16th piece does not look back. The check after packing can decode
// such a run of pieces without the data before it, so all runs side by side.
const RUN: u64 = 16;
// Deflate can also carry bytes as they are, in blocks of at most this size
// with 5 bytes in front.
const BLOCK: u64 = 65535;
// Working memory for one piece: its bytes, the packed copy, zlib's tables.
const PIECE_COST: u64 = 5 << 19;
// The first piece opens the file, and a virus scanner may read all of it
// before that succeeds. The most expensive jobs start first, so let it pass
// for one of the largest files that go in whole.
const FIRST_COST: u64 = KRAM_BIG_FILE + (KRAM_BIG_FILE >> 1) + 262144;

// One step for the workers: a whole file, or one piece of a big one.
#[derive(Clone, Copy)]
pub(crate) enum ZipJob {
    File(u32),
    Piece { big: u32, piece: u32 },
}

// The work to be done, in archive order. The writer adds the runs.
#[derive(Default)]
pub(crate) struct ZipPlan {
    pub(crate) jobs: Vec<ZipJob>,
    pub(crate) costs: Vec<u64>,
    pub(crate) runs: Vec<ZipRun>,
    bigs: Vec<Box<ZipBig>>,
}

struct Reads {
    // The first worker opens the file, the last one closes it.
    input: KramInput,
    left: u64,
    failed: bool,
}

struct ZipBig {
    item: *mut KramInFile,
    size: u64,
    reads: Gate<Reads>,
    // Set once packing pays off. A packed piece then replaces its original.
    shrinks: AtomicBool,
}

// The writer's notes on the big file it is adding.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ZipBigNow {
    header: u64,
    data: u64,
    saved: u64,
    first_run: usize,
    crc: u32,
    deflated: bool,
    too_big: bool,
}

// Consecutive pieces of one entry in the written archive.
pub(crate) struct ZipRun {
    at: u64,
    packed: u64,
    raw: u64,
    crc: u32,
    deflated: bool,
    last: bool,
    proven: bool,
}

unsafe fn combine(crc: u32, next: u32, next_len: u64) -> u32 {
    crc32_combine(crc.into(), next.into(), next_len as core::ffi::c_long) as u32
}

const fn wrapped(len: u64) -> u64 {
    len + 5 * len.div_ceil(BLOCK)
}

impl ZipPlan {
    pub(crate) unsafe fn add(&mut self, item: *mut KramInFile, index: usize) -> bool {
        let size = (*item).size;
        if size < KRAM_BIG_FILE {
            self.jobs.push(ZipJob::File(index as u32));
            self.costs
                .push(size + (size >> 1) + if size != 0 { 262144 } else { 16384 });
            return true;
        }
        let pieces = size.div_ceil(PIECE);
        let big = Box::new(ZipBig {
            item,
            size,
            reads: Gate::new(Reads {
                input: core::mem::zeroed(),
                left: pieces,
                failed: false,
            }),
            shrinks: AtomicBool::new(false),
        });
        if !big.reads.initialize() {
            core::mem::forget(big);
            return false;
        }
        for piece in 0..pieces as u32 {
            self.jobs.push(ZipJob::Piece {
                big: self.bigs.len() as u32,
                piece,
            });
            self.costs
                .push(if piece == 0 { FIRST_COST } else { PIECE_COST });
        }
        self.bigs.push(big);
        true
    }
}

impl Drop for ZipBig {
    fn drop(&mut self) {
        unsafe {
            // Still open only if packing stopped early.
            kram_input_close(&mut self.reads.lock().queue().input);
            self.reads.destroy();
        }
    }
}

impl ZipBig {
    // One worker at a time. That is as fast on a local disk, and if a server
    // is gone, only one of them has to wait until Windows gives up.
    unsafe fn read(&self, at: u64, data: *mut u8, n: usize) -> bool {
        let mut guard = self.reads.lock();
        let reads = guard.queue();
        let input = &raw mut reads.input;
        let ready = !reads.failed
            && (!(*input).fp.is_null()
                || kram_input_open(input, (*self.item).full_path)
                    && (*input).len as u64 == self.size);
        let ok = ready && kram_input_read(input, at as usize, data.cast(), n);
        reads.left -= 1;
        if reads.left == 0 {
            kram_input_close(input);
        }
        if !ok {
            self.fail(reads);
        }
        ok
    }

    // Several workers can run into the same problem. Report it once.
    unsafe fn fail(&self, reads: &mut Reads) {
        if !reads.failed {
            fprintf!(
                error_stream(),
                cstr!("Error compressing file for ZIP: %s\n"),
                (*self.item).full_path
            );
        }
        reads.failed = true;
    }
}

// Runs on the workers. Pack one piece, unless a quick look says that this
// will not make it smaller.
pub(crate) unsafe fn zip_piece(
    ctx: *mut ZipPackCtx,
    big: u32,
    piece: u32,
    w: *mut ZipPackWork,
    held_bytes: *mut u64,
) -> bool {
    let big = &(&(*(*ctx).plan).bigs)[big as usize];
    let piece = u64::from(piece);
    let at = piece * PIECE;
    let len = (big.size - at).min(PIECE) as usize;
    let last = at + len as u64 == big.size;
    let past = if piece % RUN == 0 { 0 } else { WINDOW };
    (*w).raw_size = len as u64;
    // The bytes before the piece always get the same room, used or not.
    // The slot owns the buffer, so it is also released after a failure.
    let raw = &mut (*w).raw;
    raw.cap = WINDOW + len;
    raw.data = malloc(raw.cap).cast();
    if raw.data.is_null() || !big.read(at - past as u64, raw.data.add(WINDOW - past), past + len) {
        return false;
    }
    let data = raw.data.add(WINDOW);
    (*w).crc = kram_crc32(data, len);
    if !kram_looks_packed(core::slice::from_raw_parts(data, len), 15) {
        (*w).comp = KramBuf::from_vec(zip_deflate_piece(data, len, past, (*ctx).level, last));
    }
    if (*w).comp.len != 0 && big.shrinks.load(Relaxed) {
        buf_free(raw);
    }
    *held_bytes = ((*w).comp.cap + raw.cap) as u64;
    kram_prog_span_add((*ctx).span, len as u64 + if last { 4096 } else { 0 });
    true
}

// The same settings as for a small file. Empty if the piece did not shrink.
unsafe fn zip_deflate_piece(
    data: *mut u8,
    len: usize,
    past: usize,
    level: i32,
    last: bool,
) -> Vec<u8> {
    let mut zs: z_stream_s = core::mem::zeroed();
    if deflateInit2_(
        &mut zs,
        level,
        8,
        -15,
        8,
        0,
        cstr!("1.4"),
        size_of::<z_stream_s>() as i32,
    ) != 0
    {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(len.div_ceil(4));
    let mut ok = past == 0 || deflateSetDictionary(&mut zs, data.sub(past), past as u32) == 0;
    zs.next_in = data;
    zs.avail_in = len as u32;
    while ok {
        if out.len() == out.capacity() {
            reserve_encoded(&mut out, 1, len);
        }
        let used = out.len();
        let room = out.capacity().min(len) - used;
        zs.next_out = out.as_mut_ptr().add(used);
        zs.avail_out = room as u32;
        // Finish the stream, or only move on to the next whole byte.
        let ret = deflate(&mut zs, if last { 4 } else { 2 });
        out.set_len(used + room - zs.avail_out as usize);
        ok = ret >= 0 && out.len() < len;
        if ret == 1 || !last && zs.avail_out != 0 {
            break;
        }
    }
    deflateEnd(&mut zs);
    if ok {
        out
    } else {
        Vec::new()
    }
}

unsafe fn seek(ctx: *mut ZipPackCtx, to: u64) -> bool {
    (*ctx).out_off = to;
    noted(fflush((*ctx).fp) == 0) && _fseeki64((*ctx).fp, to as i64, 0) == 0
}

unsafe fn put(ctx: *mut ZipPackCtx, data: *mut u8, len: u64) -> bool {
    let written = &raw mut (*ctx).out_off;
    zip_write_bytes((*ctx).fp, data.cast(), len as usize, written)
}

// Runs on the writer, piece by piece in file order. The data goes in as it
// is until packing pays off, so files that cannot shrink are simply stored.
pub(crate) unsafe fn zip_add_piece(
    ctx: *mut ZipPackCtx,
    big: u32,
    piece: u32,
    w: *mut ZipPackWork,
) -> bool {
    let big = &(&(*(*ctx).plan).bigs)[big as usize];
    let now = &raw mut (*ctx).now;
    let piece = u64::from(piece);
    if piece == 0 && !zip_start_big(ctx, big) {
        return false;
    }
    let len = (*w).raw_size;
    let packed = (*w).comp.len as u64;
    let done = piece * PIECE + len;
    (*now).crc = combine((*now).crc, (*w).crc, len);
    if packed != 0 {
        (*now).saved += len - packed;
        // All pieces before this one need block headers if the file changes
        // to Deflate now. See if that pays off when the rest is like this.
        let rest = (big.size - piece * PIECE) / len;
        if !(*now).deflated
            && (*now).saved * KRAM_WORTHWHILE as u64 >= done
            && rest * (len - packed) > piece * (wrapped(PIECE) - PIECE)
        {
            if !zip_wrap_stored(ctx, piece) {
                return false;
            }
            (*now).deflated = true;
            big.shrinks.store(true, Relaxed);
        }
    }
    let size = match (*now).deflated {
        false => len,
        true if packed != 0 => packed,
        true => wrapped(len),
    };
    // A packed file has to be smaller. Never write more than its own size,
    // so that storing it after all replaces everything that was written.
    if (*now).deflated && (*ctx).out_off + size >= (*now).data + big.size {
        (*now).too_big = true;
    }
    if !(*now).too_big {
        let raw = (*w).raw.data.wrapping_add(WINDOW);
        let ok = match (*now).deflated {
            false => put(ctx, raw, len),
            true if packed != 0 => put(ctx, (*w).comp.data, packed),
            true => zip_put_wrapped(ctx, raw, len, done == big.size),
        };
        if !ok {
            return false;
        }
        zip_add_run(ctx, piece, size, len, (*w).crc);
    }
    if done != big.size {
        return true;
    }
    (!(*now).too_big || zip_store_again(ctx, big)) && zip_finish_big(ctx, big)
}

unsafe fn zip_big_record(ctx: *mut ZipPackCtx, big: &ZipBig, packed: u64, central: bool) {
    let now = (*ctx).now;
    let out = if central {
        &mut (*ctx).cd
    } else {
        (*ctx).lfh.len = 0;
        &mut (*ctx).lfh
    };
    zip_append_record(
        out,
        core::ffi::CStr::from_ptr((*big.item).rel_path).to_bytes(),
        if now.deflated { 8 } else { 0 },
        (*big.item).dos_time,
        now.crc,
        packed,
        big.size,
        now.header,
        central,
    );
}

// The checksum and the packed size are known at the end. Keep room for them.
// The length of the header depends only on the original size.
unsafe fn zip_start_big(ctx: *mut ZipPackCtx, big: &ZipBig) -> bool {
    let name_len = strlen((*big.item).rel_path);
    if name_len == 0 || name_len > 65535 {
        return false;
    }
    (*ctx).now = ZipBigNow {
        header: (*ctx).out_off,
        first_run: (*(*ctx).plan).runs.len(),
        ..core::mem::zeroed()
    };
    zip_big_record(ctx, big, big.size, false);
    let ok = put(ctx, (*ctx).lfh.data, (*ctx).lfh.len as u64);
    (*ctx).now.data = (*ctx).out_off;
    ok
}

unsafe fn zip_finish_big(ctx: *mut ZipPackCtx, big: &ZipBig) -> bool {
    let end = (*ctx).out_off;
    let packed = end - (*ctx).now.data;
    let header = (*ctx).now.header;
    let runs = &mut (*(*ctx).plan).runs;
    if runs.len() == (*ctx).now.first_run + 1 {
        // The only run is the whole file. Check it along with the small ones.
        runs.pop();
    } else if let Some(run) = runs.last_mut() {
        run.last = true;
    }
    zip_big_record(ctx, big, packed, false);
    if !seek(ctx, header) || !put(ctx, (*ctx).lfh.data, (*ctx).lfh.len as u64) || !seek(ctx, end) {
        return false;
    }
    zip_big_record(ctx, big, packed, true);
    (*ctx).total_raw += big.size;
    (*ctx).need_zip64 |= big.size.max(header) >= u32::MAX as u64;
    true
}

unsafe fn zip_add_run(ctx: *mut ZipPackCtx, piece: u64, packed: u64, raw: u64, crc: u32) {
    let runs = &mut (*(*ctx).plan).runs;
    if piece % RUN == 0 {
        runs.push(ZipRun {
            at: (*ctx).out_off - packed,
            packed: 0,
            raw: 0,
            crc: 0,
            deflated: (*ctx).now.deflated,
            last: false,
            proven: false,
        });
    }
    if let Some(run) = runs.last_mut() {
        run.packed += packed;
        run.raw += raw;
        run.crc = combine(run.crc, crc, raw);
    }
}

// Carry bytes in a Deflate stream as they are.
unsafe fn zip_put_wrapped(ctx: *mut ZipPackCtx, data: *mut u8, len: u64, last: bool) -> bool {
    let mut at = 0;
    while at < len {
        let n = (len - at).min(BLOCK);
        let mut header = [0; 5];
        header[0] = (last && at + n == len) as u8;
        header[1..3].copy_from_slice(&(n as u16).to_le_bytes());
        header[3..].copy_from_slice(&(!n as u16).to_le_bytes());
        if !put(ctx, header.as_mut_ptr(), 5) || !put(ctx, data.add(at as usize), n) {
            return false;
        }
        at += n;
    }
    true
}

// The first pieces went in as they are, and now the file does shrink. Give
// them the block headers they need. Going from the last one to the first
// never overwrites bytes that still have to move.
unsafe fn zip_wrap_stored(ctx: *mut ZipPackCtx, pieces: u64) -> bool {
    if pieces == 0 {
        return true;
    }
    let start = (*ctx).now.data;
    let n = PIECE as usize;
    let mut data = Vec::<u8>::with_capacity(n);
    // An output can only be written, so a second stream reads it.
    let file = kram_open_read((*ctx).temp);
    let mut ok = !file.is_null() && noted(fflush((*ctx).fp) == 0);
    for i in (0..pieces).rev() {
        ok = ok
            && _fseeki64(file, (start + i * PIECE) as i64, 0) == 0
            && fread(data.as_mut_ptr().cast(), 1, n, file) == n
            && seek(ctx, start + i * wrapped(PIECE))
            && zip_put_wrapped(ctx, data.as_mut_ptr(), PIECE, false);
    }
    if !file.is_null() {
        fclose(file);
    }
    if !ok {
        return false;
    }
    let first_run = (*ctx).now.first_run;
    for (i, run) in (&mut (*(*ctx).plan).runs)[first_run..]
        .iter_mut()
        .enumerate()
    {
        run.at = start + i as u64 * RUN * wrapped(PIECE);
        run.packed = run.raw / PIECE * wrapped(PIECE);
        run.deflated = true;
    }
    seek(ctx, start + pieces * wrapped(PIECE))
}

// The file shrank at first, but all the block headers after that cost more.
unsafe fn zip_store_again(ctx: *mut ZipPackCtx, big: &ZipBig) -> bool {
    let now = &raw mut (*ctx).now;
    (*(*ctx).plan).runs.truncate((*now).first_run);
    (*now).deflated = false;
    (*now).crc = 0;
    let mut data = Vec::<u8>::with_capacity(PIECE as usize);
    let mut input: KramInput = core::mem::zeroed();
    let mut ok = seek(ctx, (*now).data)
        && kram_input_open(&mut input, (*big.item).full_path)
        && input.len as u64 == big.size;
    for piece in 0..big.size.div_ceil(PIECE) {
        let at = piece * PIECE;
        let len = (big.size - at).min(PIECE);
        let p = data.as_mut_ptr();
        ok = ok
            && kram_input_read(&mut input, at as usize, p.cast(), len as usize)
            && put(ctx, p, len);
        if !ok {
            break;
        }
        let crc = kram_crc32(p, len as usize);
        (*now).crc = combine((*now).crc, crc, len);
        zip_add_run(ctx, piece, len, len, crc);
    }
    kram_input_close(&mut input);
    if !ok {
        big.fail(big.reads.lock().queue());
    }
    ok
}

// Decode one run from the archive that was just written.
pub(crate) unsafe extern "C" fn par_zip_run(i: usize, arg: *mut c_void) {
    let ctx = arg.cast::<ZipRuns>();
    let run = (*ctx).runs.add(i);
    let mut e = ZipEntry {
        method: if (*run).deflated { 8 } else { 0 },
        crc32: (*run).crc,
        comp_size: (*run).packed,
        uncomp_size: (*run).raw,
        goes_on: !(*run).last,
        ..core::mem::zeroed()
    };
    (*run).proven = zip_stream(
        (*ctx).reader,
        &mut e,
        (*run).at as usize,
        ptr::null_mut(),
        ptr::null_mut(),
    );
}

// Decoding the whole entry in one go would give the same bytes if its runs
// are all fine, join up without a gap, fill exactly the space and size in
// the directory, and add up to its checksum.
pub(crate) unsafe fn zip_runs_prove(runs: &[ZipRun], e: &ZipEntry, at: usize) -> bool {
    let start = at as u64;
    let Ok(first) = runs.binary_search_by_key(&start, |run| run.at) else {
        return false;
    };
    let (mut end, mut raw, mut crc) = (start, 0, 0);
    for run in &runs[first..] {
        if !run.proven || run.at != end || run.deflated != (e.method == 8) {
            return false;
        }
        end += run.packed;
        raw += run.raw;
        crc = combine(crc, run.crc, run.raw);
        if run.last {
            return end - start == e.comp_size && raw == e.uncomp_size && crc == e.crc32;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ffi::CString, format, fs, path::PathBuf};

    const PIECE: usize = super::PIECE as usize;

    fn text(len: usize) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(len + 64);
        let mut line = 0u32;
        while bytes.len() < len {
            line += 1;
            let value = line.wrapping_mul(2_654_435_761) >> 20;
            bytes.extend_from_slice(format!("{line} read {value} bytes\n").as_bytes());
        }
        bytes.truncate(len);
        bytes
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("kram-zip-{name}-{}", std::process::id());
            let path = std::env::temp_dir().join(name);
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn path(&self, name: &str) -> CString {
            CString::new(self.0.join(name).to_str().unwrap()).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    // The preview decodes an entry in one go. It knows nothing about pieces.
    fn pack(folder: &Folder, data: &[u8]) -> Vec<u8> {
        fs::write(folder.0.join("big"), data).unwrap();
        let (input, output) = (folder.path("big"), folder.path("zip"));
        let (input, output) = (input.as_ptr().cast_mut(), output.as_ptr().cast_mut());
        unsafe {
            assert!(zip_arc_pack(
                input.cast(),
                output.cast(),
                MODE_FAST,
                ptr::null_mut(),
                true
            ));
            let mut out = KramBuf::EMPTY;
            assert!(zip_arc_extract_one(output.cast(), cstr!("big"), &mut out));
            assert!(out.bytes() == data);
            buf_free(&mut out);
        }
        let archive = fs::read(folder.0.join("zip")).unwrap();
        fs::remove_file(folder.0.join("zip")).unwrap();
        archive
    }

    const METHOD: usize = 8;
    const DATA: usize = 30 + "big".len();

    #[test]
    fn pieces_form_one_stream() {
        let folder = Folder::new("stream");
        for len in [4 * PIECE, 4 * PIECE + 1, 17 * PIECE - 1] {
            let archive = pack(&folder, &text(len));
            assert_eq!(archive[METHOD], 8);
            assert!(archive.len() < len / 2);
        }
    }

    #[test]
    fn packing_starts_late_and_pauses() {
        let folder = Folder::new("late");
        let mut data = noise(1, 17 * PIECE);
        data.extend(text(PIECE));
        data.extend(noise(2, 2 * PIECE));
        data.extend(text(PIECE));
        data.extend(noise(3, 1234));
        let archive = pack(&folder, &data);
        assert_eq!(archive[METHOD], 8);
        assert!(archive.len() < data.len() - PIECE);
    }

    #[test]
    fn files_that_do_not_shrink_are_stored() {
        let folder = Folder::new("stored");
        let mut barely = noise(4, 41 * PIECE);
        // This saves less than all the block headers after it cost.
        barely[..2000].fill(0);
        for data in [noise(5, 5 * PIECE + 7), barely] {
            let archive = pack(&folder, &data);
            assert_eq!(archive[METHOD], 0);
            assert!(archive[DATA..][..data.len()] == data);
            assert_eq!(archive.len(), DATA + data.len() + 46 + "big".len() + 22);
        }
    }

    #[test]
    fn a_file_of_another_size_is_refused() {
        let folder = Folder::new("size");
        let data = noise(6, 4 * PIECE + 1);
        fs::write(folder.0.join("big"), &data).unwrap();
        let (input, output) = (folder.path("big"), folder.path("zip"));
        for size in [data.len() - 1, data.len() + 1] {
            let mut item = KramInFile {
                rel_path: cstr!("big"),
                full_path: input.as_ptr().cast_mut().cast(),
                size: size as u64,
                ..unsafe { core::mem::zeroed() }
            };
            let mut list = KramInList {
                items: &mut item,
                count: 1,
                ..unsafe { core::mem::zeroed() }
            };
            let output = output.as_ptr().cast_mut().cast();
            unsafe {
                assert!(!zip_arc_pack_list(
                    &mut list,
                    output,
                    MODE_FAST,
                    ptr::null_mut(),
                    true
                ));
            }
            // Only the input is left, no part of an archive.
            assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
        }
    }

    #[test]
    fn the_final_header_fits_in_its_place() {
        for raw in [KRAM_BIG_FILE, u32::MAX as u64 - 1, u32::MAX as u64, 5 << 30] {
            let [first, last] = [raw, 1].map(|packed| unsafe {
                let mut out = KramBuf::EMPTY;
                zip_append_record(&mut out, b"big", 8, 0, 0, packed, raw, 9 << 30, false);
                buf_free(&mut out.clone());
                out.len
            });
            assert_eq!(first, last);
        }
    }

    // Check an archive with these runs. Return which of them were proven.
    fn check(folder: &Folder, archive: &[u8], runs: &mut [ZipRun]) -> (bool, Vec<bool>) {
        fs::write(folder.0.join("zip"), archive).unwrap();
        let path = folder.path("zip");
        let ok = unsafe {
            let path = path.as_ptr().cast_mut().cast();
            zip_unpack_runs(path, ptr::null_mut(), ptr::null_mut(), true, runs)
        };
        (ok, runs.iter().map(|run| run.proven).collect())
    }

    #[test]
    fn damaged_and_misplaced_runs_are_not_proven() {
        let folder = Folder::new("runs");
        let mut data = text(33 * PIECE);
        let mut archive = pack(&folder, &data);
        // Packing the same pieces again tells where they are.
        let runs = |data: &mut [u8]| {
            let mut runs = Vec::new();
            let mut at = DATA;
            for (i, raw) in data.chunks_mut(16 * PIECE).enumerate() {
                let start = at;
                for piece in 0..raw.len() / PIECE {
                    let past = if piece == 0 { 0 } else { WINDOW };
                    let bytes = unsafe { raw.as_mut_ptr().add(piece * PIECE) };
                    at += unsafe { zip_deflate_piece(bytes, PIECE, past, 1, i == 2).len() };
                }
                runs.push(ZipRun {
                    at: start as u64,
                    packed: (at - start) as u64,
                    raw: raw.len() as u64,
                    crc: unsafe { kram_crc32(raw.as_mut_ptr(), raw.len()) },
                    deflated: true,
                    last: i == 2,
                    proven: false,
                });
            }
            runs
        };
        let whole = runs(&mut data);
        let (second, third) = (whole[1].at as usize, whole[2].at as usize);
        let good = check(&folder, &archive, &mut runs(&mut data));
        assert_eq!(good, (true, [true; 3].to_vec()));

        // A wrong run proves nothing. The entry is then decoded in one go.
        let changes: [fn(&mut [ZipRun]); 5] = [
            |runs| runs[1].packed -= 1,
            |runs| runs[1].packed += 1,
            |runs| runs[1].at += 1,
            |runs| runs[1].last = true,
            |runs| runs[1].crc ^= 1,
        ];
        for change in changes {
            let mut runs = runs(&mut data);
            change(&mut runs);
            let seen = check(&folder, &archive, &mut runs);
            assert_eq!(seen, (true, [true, false, true].to_vec()));
        }
        let mut open = runs(&mut data);
        open[2].last = false;
        assert!(!check(&folder, &archive, &mut open).1[2]);

        // Damage is found by the run it is in, and refused.
        for at in [second, second + 5000, third - 1] {
            archive[at] ^= 0x10;
            let seen = check(&folder, &archive, &mut runs(&mut data));
            assert_eq!(seen, (false, [true, false, true].to_vec()));
            archive[at] ^= 0x10;
        }
    }

    #[test]
    fn runs_have_to_fill_the_entry() {
        let run = |at, raw, last| ZipRun {
            at,
            packed: 10,
            raw,
            crc: 0,
            deflated: true,
            last,
            proven: true,
        };
        let prove = |change: fn(&mut [ZipRun], &mut ZipEntry)| unsafe {
            let mut runs = [run(5, 9, true), run(40, 20, false), run(50, 30, true)];
            let mut e = ZipEntry {
                method: 8,
                comp_size: 20,
                uncomp_size: 50,
                ..core::mem::zeroed()
            };
            change(&mut runs, &mut e);
            zip_runs_prove(&runs, &e, 40)
        };
        assert!(prove(|_, _| ()));
        let changes: [fn(&mut [ZipRun], &mut ZipEntry); 10] = [
            |runs, _| runs[1].proven = false,
            |runs, _| runs[2].proven = false,
            |runs, _| runs[1].at = 41,
            |runs, _| runs[2].at = 51,
            |runs, _| runs[2].last = false,
            |runs, _| runs[2].deflated = false,
            |_, e| e.method = 0,
            |_, e| e.comp_size = 21,
            |_, e| e.uncomp_size = 49,
            |_, e| e.crc32 = 1,
        ];
        assert!(!changes.into_iter().any(prove));
    }
}
