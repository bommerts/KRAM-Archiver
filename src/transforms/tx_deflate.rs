//! Reverse the Deflate streams that Kram can reproduce exactly. Metadata
//! describes their positions and recipes. Unmatched data stays verbatim.
use crate::*;
use alloc::vec::Vec;
use core::ffi::CStr;

#[derive(Clone, Copy)]
struct DeflateRecipe {
    level: i32,
    mem_level: i32,
    strategy: i32,
}

// KRAM stores a three-byte recipe only after regenerating the exact input.
// Failed trials release all native state before the next recipe starts.
pub(crate) const MAX_PLAIN: usize = 64 << 20;
const PROBE_STEP: usize = 64;
const PROBE_COUNT: usize = 16;
const PROBE_BYTES: usize = 2048;
const Z_OK: i32 = 0;
const Z_STREAM_END: i32 = 1;
const Z_FINISH: i32 = 4;
const RAW_WINDOW: i32 = -15;
const Z_DEFLATED: i32 = 8;
const STREAM_SIZE: i32 = size_of::<z_stream_s>() as i32;

unsafe fn raw_inflate(input: &[u8], plain: &mut KramBuf, probe: &mut Probe, limit: usize) -> bool {
    let (comp, len) = (input.as_ptr().cast_mut(), input.len());
    // All nonzero recipes fill 16,383 or 32,767 symbol slots before
    // ending a non-final Huffman block. Every symbol emits at least one
    // byte. Level zero uses stored blocks and never takes this branch.
    let mut first_block = matches!(input[0] & 7, 2 | 4);
    const Z_BLOCK: i32 = 5;
    let mut zs: z_stream_s = core::mem::zeroed();
    if inflateInit2_(&mut zs, RAW_WINDOW, cstr!("1.4"), STREAM_SIZE) != Z_OK {
        return false;
    }
    let mut offset = 0;
    let mut sentinel = 0;
    let ok = loop {
        if zs.avail_in == 0 && offset < len {
            let n = (len - offset).min(u32::MAX as usize);
            zs.next_in = comp.add(offset);
            zs.avail_in = n as u32;
            offset += n;
        }
        let (data, space) = plain.decode_window(limit, &mut sentinel);
        zs.next_out = data;
        zs.avail_out = space as u32;
        let ret = inflate(&mut zs, if first_block { Z_BLOCK } else { 0 });
        let have = space - zs.avail_out as usize;
        if have > limit - plain.len {
            probe.needs_retry = limit < MAX_PLAIN;
            break false;
        }
        let before = plain.len;
        plain.len += have;
        if first_block {
            if plain.len >= 16383 {
                first_block = false;
            } else if zs.data_type & 128 != 0 {
                break false;
            }
        }
        if before < 65536 && plain.len >= 65536 && !probe.start(input, plain.bytes()) {
            break false;
        }
        if ret == Z_STREAM_END {
            break offset == len && zs.avail_in == 0;
        }
        if ret != Z_OK || (zs.avail_in == 0 && offset == len && have == 0) {
            break false;
        }
    };
    inflateEnd(&mut zs);
    ok
}

impl DeflateRecipe {
    const fn new(level: i32, mem_level: i32, strategy: i32) -> Self {
        Self {
            level,
            mem_level,
            strategy,
        }
    }

    unsafe fn encode(
        &self,
        plain: *mut u8,
        len: usize,
        dest: *mut KramBuf,
        expected: Option<&[u8]>,
    ) -> bool {
        let mut zs: z_stream_s = core::mem::zeroed();
        if deflateInit2_(
            &mut zs,
            self.level,
            Z_DEFLATED,
            RAW_WINDOW,
            self.mem_level,
            self.strategy,
            cstr!("1.4"),
            STREAM_SIZE,
        ) != Z_OK
        {
            return false;
        }
        // Stored blocks depend on avail_out, so level zero must keep 64 KiB.
        // Other levels can compare short slices without forcing a flush.
        let ok = if self.level == 0 {
            run_deflate::<65536>(&mut zs, plain, len, dest, expected)
        } else {
            run_deflate::<4096>(&mut zs, plain, len, dest, expected)
        };
        deflateEnd(&mut zs);
        ok
    }
}

// Keeping the two stack frames separate matters when a folder has many
// workers. zlib initializes exactly the bytes preceding its output cursor.
#[inline(never)]
unsafe fn run_deflate<const N: usize>(
    zs: &mut z_stream_s,
    plain: *mut u8,
    len: usize,
    dest: *mut KramBuf,
    expected: Option<&[u8]>,
) -> bool {
    let mut tmp = core::mem::MaybeUninit::<[u8; N]>::uninit();
    let mut offset = 0;
    let mut matched = 0;
    loop {
        if zs.avail_in == 0 && offset < len {
            let n = (len - offset).min(i32::MAX as usize);
            zs.next_in = plain.add(offset);
            zs.avail_in = n as u32;
            offset += n;
        }
        zs.next_out = tmp.as_mut_ptr().cast();
        zs.avail_out = N as u32;
        let status = deflate(zs, if offset == len { Z_FINISH } else { 0 });
        if status != Z_OK && status != Z_STREAM_END {
            return false;
        }
        let n = N - zs.avail_out as usize;
        let written = core::slice::from_raw_parts(tmp.as_ptr().cast::<u8>(), n);
        if let Some(original) = expected {
            if n > original.len() - matched || written != &original[matched..matched + n] {
                return false;
            }
            matched += n;
        } else {
            (*dest).append(written);
        }
        if status == Z_STREAM_END {
            return expected.is_none_or(|s| matched == s.len());
        }
    }
}

// Adding a nonzero recipe with memory level below 8 requires revisiting
// the minimum non-final Huffman block size in raw_inflate.
const RECIPES: [DeflateRecipe; 16] = {
    let mut table = [DeflateRecipe::new(6, 8, 0); 16];
    let levels = [6, 9, 1, 2, 3, 4, 5, 7, 8];
    let mut i = 0;
    while i < levels.len() {
        table[i].level = levels[i];
        i += 1;
    }
    table[9] = DeflateRecipe::new(6, 9, 0);
    table[10] = DeflateRecipe::new(9, 9, 0);
    table[11] = DeflateRecipe::new(6, 8, 1);
    table[12] = DeflateRecipe::new(9, 8, 1);
    table[13] = DeflateRecipe::new(6, 8, 3);
    table[14] = DeflateRecipe::new(6, 8, 2);
    table[15] = DeflateRecipe::new(0, 8, 0);
    table
};

unsafe fn match_positions(input: &[u8]) -> Option<[u16; PROBE_COUNT]> {
    let mut zs: z_stream_s = core::mem::zeroed();
    if input.is_empty()
        || input.len() > u32::MAX as usize
        || input[0] & 6 == 0
        || inflateInit2_(&mut zs, RAW_WINDOW, cstr!("1.4"), STREAM_SIZE) != Z_OK
    {
        return None;
    }
    zs.next_in = input.as_ptr().cast_mut();
    zs.avail_in = input.len() as u32;
    let mut scratch = [0; PROBE_STEP];
    let mut marks = [0; PROBE_COUNT];
    for mark in &mut marks {
        zs.next_out = scratch.as_mut_ptr();
        zs.avail_out = PROBE_STEP as u32;
        let ok = inflate(&mut zs, 0) == Z_OK && zs.avail_out == 0;
        let pos = if ok { inflateMark(&mut zs) } else { -1 };
        if pos < 0 {
            inflateEnd(&mut zs);
            return None;
        }
        *mark = pos as u16;
    }
    inflateEnd(&mut zs);
    Some(marks)
}

type Recipe = [u8; 3];

// Probe in order as soon as the first 64 KiB is available. If a match
// remains possible, continue inflating in the same zlib stream. Never
// skip a trial on the basis of an unsuccessful probe.
#[derive(Default)]
struct Probe {
    needs_retry: bool,
    marks: Option<[u16; PROBE_COUNT]>,
    first: usize,
    bytes: KramBuf,
}

impl Drop for Probe {
    fn drop(&mut self) {
        unsafe { buf_free(&mut self.bytes) }
    }
}

impl Probe {
    fn start(&mut self, input: &[u8], plain: &[u8]) -> bool {
        self.marks = unsafe { match_positions(input) };
        for (i, recipe) in RECIPES.iter().enumerate() {
            if self.possible(recipe, plain) {
                self.first = i;
                return true;
            }
        }
        false
    }

    fn possible(&mut self, recipe: &DeflateRecipe, plain: &[u8]) -> bool {
        let Some(expected) = self.marks else {
            return true;
        };
        if recipe.level == 0 {
            return false;
        }
        // A Huffman-only trial cannot encode a length-distance match.
        if recipe.strategy == 2 && expected.iter().any(|&p| p != 0) {
            return false;
        }
        self.bytes.len = 0;
        unsafe {
            !recipe.encode(
                plain.as_ptr().cast_mut(),
                PROBE_BYTES,
                &mut self.bytes,
                None,
            ) || match_positions(self.bytes.bytes()).is_none_or(|trial| trial == expected)
        }
    }
}

enum Trial {
    Accepted(Vec<u8>, Recipe),
    Declined,
    Retry,
}

fn try_stream(input: &[u8], limit: usize) -> Trial {
    if input.is_empty() {
        return Trial::Declined;
    }
    let mut raw = KramBuf::EMPTY;
    let mut probe = Probe::default();
    let plain = unsafe {
        let ok = raw_inflate(input, &mut raw, &mut probe, limit);
        let vec = raw.take_vec();
        if probe.needs_retry {
            return Trial::Retry;
        }
        if !ok {
            return Trial::Declined;
        }
        vec
    };
    for (i, recipe) in RECIPES.iter().enumerate().skip(probe.first) {
        if i != probe.first && !probe.possible(recipe, &plain) {
            continue;
        }
        if unsafe {
            recipe.encode(
                plain.as_ptr().cast_mut(),
                plain.len(),
                ptr::null_mut(),
                Some(input),
            )
        } {
            return Trial::Accepted(
                plain,
                [
                    1,
                    recipe.level as u8,
                    (recipe.mem_level << 4 | recipe.strategy) as u8,
                ],
            );
        }
    }
    Trial::Declined
}

pub(crate) fn unwrap_stream(input: &[u8]) -> Option<(Vec<u8>, Recipe)> {
    if let Trial::Accepted(plain, recipe) = try_stream(input, MAX_PLAIN) {
        Some((plain, recipe))
    } else {
        None
    }
}

pub(crate) fn recreate_stream(plain: &[u8], recipe: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let &[1, level, params] = recipe else {
        return None;
    };
    let config = DeflateRecipe::new(level.into(), (params >> 4).into(), (params & 15).into());
    let mut packed = KramBuf::from_vec(core::mem::take(out));
    unsafe {
        let ok = config.encode(plain.as_ptr().cast_mut(), plain.len(), &mut packed, None);
        *out = packed.take_vec();
        ok.then_some(())
    }
}

fn word(src: &[u8]) -> usize {
    u16::from_le_bytes([src[0], src[1]]) as usize
}

fn dword(src: &[u8]) -> usize {
    u32::from_le_bytes([src[0], src[1], src[2], src[3]]) as usize
}

struct ZipEntry<'a> {
    start: usize,
    end: usize,
    name: &'a [u8],
    index: usize,
    size_hint: usize,
}

fn zip_entries(data: &[u8]) -> Option<Vec<ZipEntry<'_>>> {
    if data.len() < 30 || !data.starts_with(b"PK\x03\x04") {
        return None;
    }
    let end = (data.len().saturating_sub(65557)..=data.len() - 22)
        .rev()
        .find(|&i| {
            data[i..].starts_with(b"PK\x05\x06") && i + 22 + word(&data[i + 20..]) == data.len()
        })?;
    let count = word(&data[end + 10..]);
    let size = dword(&data[end + 12..]);
    let offset = dword(&data[end + 16..]);
    let mut directory = data[..end].get(offset..offset + size)?;
    let mut spans = Vec::new();
    for index in 0..count {
        if directory.len() < 46 {
            break;
        }
        if !directory.starts_with(b"PK\x01\x02") {
            return None;
        }
        let method = word(&directory[10..]);
        let compressed = dword(&directory[20..]);
        let size_hint = dword(&directory[24..]);
        let name_len = word(&directory[28..]);
        let extra_len = word(&directory[30..]) + word(&directory[32..]);
        let local = dword(&directory[42..]);
        let name = directory.get(46..46 + name_len)?;
        directory = directory.get(46 + name_len + extra_len..)?;
        if method != 8
            || compressed == 0
            || compressed == u32::MAX as usize
            || local == u32::MAX as usize
        {
            continue;
        }
        let Some(hdr) = data.get(local..local + 30) else {
            continue;
        };
        if !hdr.starts_with(b"PK\x03\x04") {
            continue;
        }
        let start = local + 30 + word(&hdr[26..]) + word(&hdr[28..]);
        if start + compressed <= offset {
            spans.push(ZipEntry {
                start,
                end: start + compressed,
                name,
                index,
                size_hint,
            });
        }
    }
    // A central directory can list files in any order. Preserve directory
    // order at equal positions without a second array or insertion sort.
    if !spans.is_sorted_by_key(|s| s.start) {
        spans.sort_unstable_by_key(|s| (s.start, s.index));
    }
    (!spans.is_empty()).then_some(spans)
}

// Keep only the accepted spans. A ZIP child consumes the inflated buffer
// immediately. A PDF appends it to its text stream instead.
#[derive(Default)]
struct Parts {
    count: usize,
    cursor: usize,
    layout: Vec<u8>,
    skeleton: Vec<u8>,
    recipes: Vec<u8>,
    total: usize,
}

impl Parts {
    fn push(
        &mut self,
        data: &[u8],
        span: core::ops::Range<usize>,
        recipe: Recipe,
        plain_len: usize,
        pdf: bool,
    ) -> bool {
        if plain_len > MAX_PLAIN - self.total {
            return false;
        }
        self.total += plain_len;
        self.layout.put_size(span.start - self.cursor);
        if pdf {
            self.layout.put_size(plain_len);
        }
        self.layout.put_size(recipe.len());
        self.skeleton
            .extend_from_slice(&data[self.cursor..span.start]);
        self.recipes.extend_from_slice(&recipe);
        self.cursor = span.end;
        self.count += 1;
        true
    }

    unsafe fn finish(mut self, data: &[u8], text: Option<Vec<u8>>, out: *mut KramTxOut) {
        (*out).meta.put_size(self.count);
        (*out).meta.extend_from_slice(&self.layout);
        (*out).meta.put_size(data.len() - self.cursor);
        self.skeleton.extend_from_slice(&data[self.cursor..]);
        (*out).push(SCLASS_SKELETON, self.skeleton);
        if let Some(text) = text {
            (*out).push(SCLASS_TEXT_PROSE, text);
        }
        (*out).push(SCLASS_PREFLATE_CORR, self.recipes);
    }
}

unsafe fn add_child(out: *mut KramTxOut, name: &mut Vec<u8>, mut plain: Vec<u8>, depth: i32) {
    name.push(0);
    // An untouched entry may keep its input until the parent is ingested.
    // Avoid retaining a 4 KiB inflate buffer for every tiny ZIP member.
    if plain.capacity() > plain.len() + 1024 {
        plain.shrink_to_fit();
    }
    let mut child = KramTxOut::default();
    tx_forward(
        name.as_mut_ptr().cast(),
        &mut KramBuf::from_vec(plain),
        depth + 1,
        false,
        &mut child,
    );
    (*out).children.push(child);
}

// A single top-level document can make use of spare cores. Never wait
// for the slot, since the caller may itself be an archive worker.
use core::sync::atomic::{AtomicBool, Ordering};
static ZIP_BUSY: AtomicBool = AtomicBool::new(false);
const ZIP_WINDOW: usize = 8 << 20;

struct ZipWorkers(i32);

impl ZipWorkers {
    fn acquire(bytes: usize) -> Option<Self> {
        if !(1 << 20..=MAX_PLAIN).contains(&bytes) {
            return None;
        }
        let workers = unsafe { kram_cpu_count() }.min(8);
        if workers < 2 || unsafe { kram_work_mib(128) } < 128 {
            return None;
        }
        ZIP_BUSY
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()?;
        Some(Self(workers))
    }
}

impl Drop for ZipWorkers {
    fn drop(&mut self) {
        ZIP_BUSY.store(false, Ordering::Release);
    }
}

// Small members are charged at least one inflate page. For a member
// larger than the whole window we always use the original sequential path.
fn window_len<T>(items: &[T], size: impl Fn(&T) -> usize) -> usize {
    let mut left = ZIP_WINDOW;
    for (i, item) in items.iter().enumerate() {
        let bytes = size(item).max(4096);
        if bytes > left {
            return i.max(1);
        }
        left -= bytes;
    }
    items.len()
}

pub(crate) unsafe fn tx_zip_forward(
    data: *const u8,
    len: usize,
    depth: i32,
    out: *mut KramTxOut,
) -> bool {
    if len < 30 {
        return false;
    }
    let data = core::slice::from_raw_parts(data, len);
    let Some(entries) = zip_entries(data) else {
        return false;
    };
    let team =
        if depth == 0 && entries.len() >= 4 && entries.windows(2).all(|p| p[0].end <= p[1].start) {
            ZipWorkers::acquire(entries.iter().map(|e| e.size_hint).sum())
        } else {
            None
        };
    let mut parts = Parts::default();
    let mut name = Vec::new();
    let mut declined = None;
    let mut next = entries.as_slice();
    let mut prepared = Vec::new();
    'batches: while !next.is_empty() {
        let width = if team.is_some() {
            window_len(next, |e| e.size_hint)
        } else {
            1
        };
        let (batch, rest) = next.split_at(width);
        next = rest;
        if let Some(workers) = &team {
            if width > 1 {
                prepared.resize_with(width, || Trial::Retry);
                parallel_items(&mut prepared, workers.0, |i, result| {
                    let entry = &batch[i];
                    *result = try_stream(&data[entry.start..entry.end], entry.size_hint);
                });
            }
        }
        // Commit in offset order, retaining the sequential expansion cap.
        // The declared size only bounds a trial. If it was too small, free
        // the later results and use the normal full check from here.
        for (i, item) in batch.iter().enumerate() {
            let span = item.start..item.end;
            if item.start < parts.cursor || declined.as_ref() == Some(&span) {
                continue;
            }
            let trial = prepared
                .get_mut(i)
                .map(|p| core::mem::replace(p, Trial::Retry))
                .unwrap_or(Trial::Retry);
            let found = match trial {
                Trial::Accepted(plain, recipe) => Some((plain, recipe)),
                Trial::Declined => None,
                Trial::Retry => {
                    prepared.clear();
                    unwrap_stream(&data[span.clone()])
                }
            };
            let Some((plain, recipe)) = found else {
                declined = Some(span);
                continue;
            };
            if !parts.push(data, span, recipe, plain.len(), false) {
                break 'batches;
            }
            if parts.count == 1 {
                *out = KramTxOut::new(TX_ZIP_DEFLATE);
            }
            name.clear();
            name.extend_from_slice(item.name);
            add_child(out, &mut name, plain, depth);
        }
        prepared.clear();
    }
    if parts.count == 0 {
        return false;
    }
    parts.finish(data, None, out);
    true
}

fn gzip_header<'a>(data: &'a [u8], fallback: &'a [u8]) -> Option<(usize, &'a [u8])> {
    if data.len() < 18 || !data.starts_with(b"\x1f\x8b\x08") {
        return None;
    }
    let flags = data[3];
    let mut pos = 10;
    if flags & 4 != 0 {
        pos += 2 + word(&data[pos..]);
    }
    let mut name = None;
    if flags & 8 != 0 {
        let size = data.get(pos..)?.iter().position(|&v| v == 0)?;
        if (1..256).contains(&size) {
            name = Some(&data[pos..pos + size]);
        }
        pos += size + 1;
    }
    if flags & 16 != 0 {
        pos += data.get(pos..)?.iter().position(|&v| v == 0)? + 1;
    }
    if flags & 2 != 0 {
        pos += 2;
    }
    if pos + 8 >= data.len() {
        return None;
    }
    let name = name.unwrap_or_else(|| {
        let mut s = &fallback[..fallback.len().min(511)];
        if s.len() > 3 && s[s.len() - 3..].eq_ignore_ascii_case(b".gz") {
            s = &s[..s.len() - 3];
        }
        s
    });
    Some((pos, name))
}

pub(crate) unsafe fn tx_gzip_forward(
    path: *mut i8,
    data: *const u8,
    len: usize,
    depth: i32,
    out: *mut KramTxOut,
) -> bool {
    if len < 18 {
        return false;
    }
    let data = core::slice::from_raw_parts(data, len);
    let fallback = if path.is_null() {
        &b"inner"[..]
    } else {
        CStr::from_ptr(path).to_bytes()
    };
    let Some((pos, name)) = gzip_header(data, fallback) else {
        return false;
    };
    let Some((plain, recipe)) = unwrap_stream(&data[pos..len - 8]) else {
        return false;
    };
    *out = KramTxOut::new(TX_GZIP_DEFLATE);
    (*out).meta.put_size(pos);
    let mut skeleton = Vec::with_capacity(pos + 8);
    skeleton.extend_from_slice(&data[..pos]);
    skeleton.extend_from_slice(&data[len - 8..]);
    (*out).push(SCLASS_SKELETON, skeleton);
    (*out).push(SCLASS_PREFLATE_CORR, recipe.to_vec());
    add_child(out, &mut name.to_vec(), plain, depth);
    true
}

fn find_byte(bytes: &[u8], target: u8) -> Option<usize> {
    let ptr = unsafe { memchr(bytes.as_ptr().cast_mut().cast(), target.into(), bytes.len()) };
    (!ptr.is_null()).then(|| ptr as usize - bytes.as_ptr() as usize)
}

fn pdf_parts(data: &[u8]) -> Option<(Parts, Vec<u8>)> {
    if data.len() < 32 || !data.starts_with(b"%PDF-") {
        return None;
    }
    let mut parts = Parts::default();
    let mut text = Vec::new();
    let mut pos = 0;
    while pos + 16 < data.len() {
        let Some(jump) = find_byte(&data[pos..data.len() - 15], b's') else {
            break;
        };
        let p = pos + jump;
        pos = p + 1;
        if !data[p..].starts_with(b"stream") {
            continue;
        }
        pos = p + 6;
        if data[..p].ends_with(b"end") {
            continue;
        }
        let start = if data[pos..].starts_with(b"\r\n") {
            pos + 2
        } else if data[pos] == b'\n' {
            pos + 1
        } else {
            continue;
        };
        let mut end = start;
        while end + 9 <= data.len() {
            let Some(jump) = find_byte(&data[end..data.len() - 8], b'e') else {
                end = data.len();
                break;
            };
            end += jump;
            if data[end..].starts_with(b"endstream") {
                break;
            }
            end += 1;
        }
        if end + 9 > data.len() {
            break;
        }
        pos = end + 9;
        if end > start && data[end - 1] == b'\n' {
            end -= 1;
            if end > start && data[end - 1] == b'\r' {
                end -= 1;
            }
        }
        if end < start + 8 {
            continue;
        }
        let cmf = data[start];
        let flags = data[start + 1];
        if cmf & 15 != 8
            || cmf > 127
            || flags & 32 != 0
            || !u16::from_be_bytes([cmf, flags]).is_multiple_of(31)
        {
            continue;
        }
        let span = start + 2..end - 4;
        if let Some((plain, recipe)) = unwrap_stream(&data[span.clone()]) {
            if !parts.push(data, span, recipe, plain.len(), true) {
                break;
            }
            if text.is_empty() {
                text = plain;
            } else {
                text.extend_from_slice(&plain);
            }
        }
    }
    (parts.count != 0).then_some((parts, text))
}

pub(crate) unsafe fn tx_pdf_forward(data: *const u8, len: usize, out: *mut KramTxOut) -> bool {
    if len < 32 {
        return false;
    }
    let data = core::slice::from_raw_parts(data, len);
    let Some((parts, text)) = pdf_parts(data) else {
        return false;
    };
    *out = KramTxOut::new(TX_PDF_FLATE);
    parts.finish(data, Some(text), out);
    true
}

fn restore<'a>(
    mut header: Decoder<'_>,
    count: u64,
    skeleton: &[u8],
    recipes: &[u8],
    mut part: impl FnMut(&mut Decoder<'_>) -> Option<&'a [u8]>,
    out: &mut Vec<u8>,
) -> Option<()> {
    let mut literals = Decoder::new(skeleton);
    let mut codes = Decoder::new(recipes);
    for _ in 0..count {
        let gap = literals.read(usize::try_from(header.varint()?).ok()?)?;
        let data = part(&mut header)?;
        let correction = codes.read(usize::try_from(header.varint()?).ok()?)?;
        out.extend_from_slice(gap);
        recreate_stream(data, correction, out)?;
    }
    out.extend_from_slice(literals.read(usize::try_from(header.varint()?).ok()?)?);
    (literals.remaining() == 0 && codes.remaining() == 0).then_some(())
}

struct Member<'a> {
    data: &'a [u8],
    gap: &'a [u8],
    recipe: &'a [u8],
}

// Only use parallel reconstruction after checking the entire layout and
// every recipe. Otherwise the sequential reader handles it as usual.
unsafe fn restore_zip_parallel(
    header: &[u8],
    skeleton: &[u8],
    recipes: &[u8],
    files: &[KramBuf],
    result: &mut Vec<u8>,
) -> Option<bool> {
    if !(4..=65535).contains(&files.len()) || recipes.len() != 3 * files.len() {
        return None;
    }
    let bytes = files.iter().try_fold(0usize, |n, f| n.checked_add(f.len))?;
    let workers = ZipWorkers::acquire(bytes)?;
    let mut meta = Decoder::new(header);
    if meta.varint()? != files.len() as u64 {
        return None;
    }
    let mut literals = Decoder::new(skeleton);
    let mut members = Vec::with_capacity(files.len());
    for (file, recipe) in files.iter().zip(recipes.as_chunks::<3>().0) {
        let gap = literals.read(usize::try_from(meta.varint()?).ok()?)?;
        if meta.varint()? != 3
            || recipe[0] != 1
            || recipe[1] > 9
            || recipe[2] & 15 > 4
            || !(8..=9).contains(&(recipe[2] >> 4))
        {
            return None;
        }
        // Child storage stays pinned through the join, and the worker
        // receives just a shared slice, never the owning buffer.
        let data = unsafe { file.bytes() };
        members.push(Member { data, gap, recipe });
    }
    let tail = literals.read(usize::try_from(meta.varint()?).ok()?)?;
    if literals.remaining() != 0 || meta.remaining() != 0 {
        return None;
    }

    let mut parts = members.as_slice();
    let mut rebuilt = Vec::new();
    while !parts.is_empty() {
        let width = window_len(parts, |m| m.data.len());
        let (batch, rest) = parts.split_at(width);
        parts = rest;
        if let [one] = batch {
            result.extend_from_slice(one.gap);
            if recreate_stream(one.data, one.recipe, result).is_none() {
                return Some(false);
            }
            continue;
        }
        rebuilt.resize_with(width, || (Vec::new(), false));
        parallel_items(&mut rebuilt, workers.0, |i, (buf, ok)| {
            let entry = &batch[i];
            *ok = recreate_stream(entry.data, entry.recipe, buf).is_some();
        });
        for (item, (buf, ok)) in batch.iter().zip(rebuilt.drain(..)) {
            result.extend_from_slice(item.gap);
            if ok {
                result.extend_from_slice(&buf);
            } else if recreate_stream(item.data, item.recipe, result).is_none() {
                return Some(false);
            }
        }
    }
    result.extend_from_slice(tail);
    Some(true)
}

pub(crate) unsafe fn tx_zip_inverse(
    meta: *const u8,
    len: usize,
    streams: *const KramBuf,
    ns: usize,
    children: *const KramBuf,
    nc: usize,
    out: *mut KramBuf,
) -> bool {
    if ns != 2 || len == 0 {
        return false;
    }
    let meta = core::slice::from_raw_parts(meta, len);
    let mut header = Decoder::new(meta);
    if header.varint() != Some(nc as u64) {
        return false;
    }
    let mut result = (*out).take_vec();
    let skeleton = (*streams).bytes();
    let recipes = (*streams.add(1)).bytes();
    if nc >= 4 {
        if let Some(ok) = restore_zip_parallel(
            meta,
            skeleton,
            recipes,
            core::slice::from_raw_parts(children, nc),
            &mut result,
        ) {
            *out = KramBuf::from_vec(result);
            return ok;
        }
    }
    let mut i = 0;
    let ok = restore(
        header,
        nc as u64,
        skeleton,
        recipes,
        |_| {
            let plain = (*children.add(i)).bytes();
            i += 1;
            Some(plain)
        },
        &mut result,
    );
    *out = KramBuf::from_vec(result);
    ok.is_some()
}

pub(crate) unsafe fn tx_gzip_inverse(
    meta: *const u8,
    len: usize,
    streams: *const KramBuf,
    ns: usize,
    children: *const KramBuf,
    nc: usize,
    out: *mut KramBuf,
) -> bool {
    if ns != 2 || nc != 1 || len == 0 {
        return false;
    }
    let skeleton = (*streams).bytes();
    if skeleton.len() < 8 {
        return false;
    }
    let (header, tail) = skeleton.split_at(skeleton.len() - 8);
    let mut fields = Decoder::new(core::slice::from_raw_parts(meta, len));
    if fields.varint() != Some(header.len() as u64) {
        return false;
    }
    let mut result = (*out).take_vec();
    result.extend_from_slice(header);
    let ok = recreate_stream((*children).bytes(), (*streams.add(1)).bytes(), &mut result).is_some();
    if ok {
        result.extend_from_slice(tail);
    }
    *out = KramBuf::from_vec(result);
    ok
}

pub(crate) unsafe fn tx_pdf_inverse(
    meta: *const u8,
    len: usize,
    streams: *const KramBuf,
    ns: usize,
    out: *mut KramBuf,
) -> bool {
    if ns != 3 || len == 0 {
        return false;
    }
    let mut header = Decoder::new(core::slice::from_raw_parts(meta, len));
    let Some(count) = header.varint() else {
        return false;
    };
    let mut result = (*out).take_vec();
    let mut text = Decoder::new((*streams.add(1)).bytes());
    let ok = restore(
        header,
        count,
        (*streams).bytes(),
        (*streams.add(2)).bytes(),
        |fields| text.read(usize::try_from(fields.varint()?).ok()?),
        &mut result,
    );
    *out = KramBuf::from_vec(result);
    ok.is_some() && text.remaining() == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_recipes_reproduce_the_original_bytes() {
        let mut seed = 77u32;
        let data: Vec<u8> = (0..65537)
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                if i % 9 < 3 {
                    seed as u8
                } else {
                    (i % 43) as u8
                }
            })
            .collect();
        for config in RECIPES {
            let settings = [
                1,
                config.level as u8,
                (config.mem_level * 16 + config.strategy) as u8,
            ];
            let mut bytes = Vec::new();
            recreate_stream(&data, &settings, &mut bytes).unwrap();
            let (plain, recipe) = unwrap_stream(&bytes).unwrap();
            assert_eq!(plain, data);
            // Multiple recipes can produce the same bytes. Recreate with
            // the one chosen by the reader, which prefers the first match.
            let mut rebuilt = Vec::new();
            recreate_stream(&plain, &recipe, &mut rebuilt).unwrap();
            assert_eq!(rebuilt, bytes);
            bytes.push(0);
            assert!(unwrap_stream(&bytes).is_none());
        }
    }

    #[test]
    fn gzip_headers_are_bounded_and_names_are_preserved() {
        let stream = b"\x1f\x8b\x08\x1e\0\0\0\0\0\0\x03\0xyzinside.csv\0note\0ab0123456789";
        let (offset, name) = gzip_header(stream, b"fallback.gz").unwrap();
        assert_eq!(name, b"inside.csv");
        assert_eq!(&stream[offset..], b"0123456789");
        assert!(gzip_header(&stream[..offset + 8], b"other").is_none());
        let bare = b"\x1f\x8b\x08\0\0\0\0\0\0\0abcd12345678";
        assert_eq!(
            gzip_header(bare, b"table.tsv.GZ"),
            Some((10, &b"table.tsv"[..]))
        );
    }
}
