use crate::*;
use core::sync::atomic::{
    AtomicBool, AtomicPtr, AtomicU32, AtomicU64,
    Ordering::{Relaxed, SeqCst},
};
const KRAM_PATH_CAP: i32 = 4096;
pub(crate) const KRAM_MIN_SPLIT: u64 = 4096;

#[cfg(not(test))]
static SPLIT_VOLUME_BYTES: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
std::thread_local! {
    static SPLIT_VOLUME_BYTES: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

pub(crate) unsafe fn kram_split_set(bytes: u64) {
    #[cfg(not(test))]
    SPLIT_VOLUME_BYTES.store(bytes, SeqCst);
    #[cfg(test)]
    SPLIT_VOLUME_BYTES.with(|c| c.set(bytes));
}

pub(crate) fn kram_split_bytes() -> u64 {
    #[cfg(not(test))]
    {
        SPLIT_VOLUME_BYTES.load(SeqCst)
    }
    #[cfg(test)]
    {
        SPLIT_VOLUME_BYTES.with(|c| c.get())
    }
}

// Parse a human-readable split volume size such as "100M", "2G", "4.7GB", "65536".
// Returns Some(0) for empty/"none"/"single"/"single file", None on invalid or < 4 KiB.
pub(crate) fn kram_parse_split_size(raw: &[u8]) -> Option<u64> {
    let mut start = 0usize;
    let mut end = raw.len();
    while start < end && raw[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && raw[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let s = &raw[start..end];
    if s.is_empty()
        || s == b"0"
        || s.eq_ignore_ascii_case(b"none")
        || s.eq_ignore_ascii_case(b"off")
        || s.eq_ignore_ascii_case(b"single")
        || s.eq_ignore_ascii_case(b"single file")
    {
        return Some(0);
    }
    let mut i = 0usize;
    let mut int_part: u128 = 0;
    let mut has_digit = false;
    while i < s.len() && s[i].is_ascii_digit() {
        has_digit = true;
        int_part = int_part
            .checked_mul(10)?
            .checked_add(u128::from(s[i] - b'0'))?;
        i += 1;
    }
    let mut frac_part: u128 = 0;
    let mut frac_scale: u128 = 1;
    if i < s.len() && s[i] == b'.' {
        i += 1;
        while i < s.len() && s[i].is_ascii_digit() {
            has_digit = true;
            if frac_scale < 1_000_000_000 {
                frac_part = frac_part * 10 + u128::from(s[i] - b'0');
                frac_scale *= 10;
            }
            i += 1;
        }
    }
    if !has_digit {
        return None;
    }
    while i < s.len() && s[i].is_ascii_whitespace() {
        i += 1;
    }
    let unit = &s[i..];
    let mult: u128 = if unit.is_empty() || unit.eq_ignore_ascii_case(b"b") {
        1
    } else if unit.eq_ignore_ascii_case(b"k")
        || unit.eq_ignore_ascii_case(b"kb")
        || unit.eq_ignore_ascii_case(b"kib")
    {
        1024
    } else if unit.eq_ignore_ascii_case(b"m")
        || unit.eq_ignore_ascii_case(b"mb")
        || unit.eq_ignore_ascii_case(b"mib")
    {
        1024 * 1024
    } else if unit.eq_ignore_ascii_case(b"g")
        || unit.eq_ignore_ascii_case(b"gb")
        || unit.eq_ignore_ascii_case(b"gib")
    {
        1024 * 1024 * 1024
    } else if unit.eq_ignore_ascii_case(b"t")
        || unit.eq_ignore_ascii_case(b"tb")
        || unit.eq_ignore_ascii_case(b"tib")
    {
        1024 * 1024 * 1024 * 1024
    } else {
        return None;
    };
    let bytes = int_part
        .checked_mul(mult)?
        .checked_add(frac_part.checked_mul(mult)? / frac_scale)?;
    if bytes == 0 {
        return Some(0);
    }
    if bytes < u128::from(KRAM_MIN_SPLIT) || bytes > u128::from(u64::MAX) {
        return None;
    }
    Some(bytes as u64)
}

#[cfg(test)]
mod split_size_tests {
    use super::*;

    #[test]
    fn parses_human_readable_split_sizes() {
        assert_eq!(kram_parse_split_size(b""), Some(0));
        assert_eq!(kram_parse_split_size(b"0"), Some(0));
        assert_eq!(kram_parse_split_size(b"none"), Some(0));
        assert_eq!(kram_parse_split_size(b"OFF"), Some(0));
        assert_eq!(kram_parse_split_size(b"Single file"), Some(0));
        assert_eq!(kram_parse_split_size(b"  single  "), Some(0));

        assert_eq!(kram_parse_split_size(b"4096"), Some(4096));
        assert_eq!(kram_parse_split_size(b"4K"), Some(4096));
        assert_eq!(kram_parse_split_size(b"4 KB"), Some(4096));
        assert_eq!(kram_parse_split_size(b"16kib"), Some(16 * 1024));
        assert_eq!(kram_parse_split_size(b"100M"), Some(100 * 1024 * 1024));
        assert_eq!(kram_parse_split_size(b"100 MB"), Some(100 * 1024 * 1024));
        assert_eq!(kram_parse_split_size(b"1.5G"), Some(1610612736));
        assert_eq!(
            kram_parse_split_size(b"2T"),
            Some(2 * 1024 * 1024 * 1024 * 1024)
        );

        assert_eq!(kram_parse_split_size(b"4095"), None);
        assert_eq!(kram_parse_split_size(b"1K"), None);
        assert_eq!(kram_parse_split_size(b"abc"), None);
        assert_eq!(kram_parse_split_size(b"10X"), None);
        assert_eq!(kram_parse_split_size(b"-5M"), None);
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct OutputExpected {
    pub(crate) files: usize,
    pub(crate) bytes: u64,
}

// Bounds-checked reader shared by the manifest, codecs and file transforms.
pub(crate) struct Decoder<'a> {
    input: &'a [u8],
    pos: usize,
}

impl<'a> Decoder<'a> {
    #[inline]
    pub(crate) fn read(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let part = self.input.get(self.pos..end)?;
        self.pos = end;
        Some(part)
    }

    #[inline]
    pub(crate) fn byte(&mut self) -> Option<i32> {
        let value = *self.input.get(self.pos)?;
        self.pos += 1;
        Some(i32::from(value))
    }

    #[inline]
    pub(crate) fn word(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.read(2)?.try_into().ok()?))
    }

    #[inline]
    pub(crate) fn varint(&mut self) -> Option<u64> {
        read_varint(self.input, &mut self.pos)
    }

    pub(crate) fn new(input: &'a [u8]) -> Self {
        Self { input, pos: 0 }
    }

    #[inline]
    pub(crate) fn remaining(&self) -> usize {
        self.input.len() - self.pos
    }

    #[inline]
    pub(crate) fn field(&mut self) -> Option<&'a [u8]> {
        let n = usize::try_from(self.varint()?).ok()?;
        self.read(n)
    }
}

// ZIP, RAR and ARJ keep the original file when encoding cannot shrink
// it. Avoid a final doubling of a nearly full output buffer on noisy data.
pub(crate) fn reserve_encoded(bytes: &mut alloc::vec::Vec<u8>, extra: usize, limit: usize) {
    let need = bytes.len().saturating_add(extra).min(limit);
    if need > bytes.capacity() {
        let target = bytes.capacity().saturating_mul(2).max(need).min(limit);
        bytes.reserve_exact(target - bytes.len());
    }
}

// The most recent bits are at the low end. A field is at most 32 bits,
// so draining four whole bytes at once always leaves room for the next.
pub(crate) struct BitWriter<'a> {
    bytes: &'a mut alloc::vec::Vec<u8>,
    word: u64,
    used: u32,
    limit: usize,
}

impl<'a> BitWriter<'a> {
    pub(crate) fn new(bytes: &'a mut alloc::vec::Vec<u8>) -> Self {
        Self::bounded(bytes, usize::MAX)
    }

    pub(crate) fn bounded(bytes: &'a mut alloc::vec::Vec<u8>, limit: usize) -> Self {
        debug_assert!(bytes.len() <= limit);
        Self {
            bytes,
            word: 0,
            used: 0,
            limit,
        }
    }

    pub(crate) fn full(&self) -> bool {
        self.bytes.len() >= self.limit
    }

    // Only a buffer that reaches the original file length can be clipped.
    // At that point the caller discards the entire trial and stores the file.
    #[inline]
    fn append(&mut self, b: &[u8]) {
        if b.len() <= self.bytes.capacity().min(self.limit) - self.bytes.len() {
            self.bytes.extend_from_slice(b);
        } else {
            self.grow_and_append(b);
        }
    }

    #[cold]
    fn grow_and_append(&mut self, b: &[u8]) {
        let n = b.len().min(self.limit - self.bytes.len());
        reserve_encoded(self.bytes, n, self.limit);
        self.bytes.extend_from_slice(&b[..n]);
    }

    #[inline]
    pub(crate) fn write_code(&mut self, n: i32, value: u32) {
        self.put(value, n as u32);
    }

    #[inline]
    pub(crate) fn put(&mut self, value: u32, n: u32) {
        debug_assert!(n <= 32);
        self.word = (self.word << n) | (u64::from(value) & ((1 << n) - 1));
        self.used += n;
        if self.used >= 32 {
            self.used -= 32;
            self.append(&((self.word >> self.used) as u32).to_be_bytes());
        }
    }

    /// Return the number of data bits in a partial final byte, or zero.
    pub(crate) fn finish(mut self) -> u32 {
        if self.used != 0 {
            let bytes = (self.word << (64 - self.used)).to_be_bytes();
            self.append(&bytes[..self.used.div_ceil(8) as usize]);
        }
        self.used & 7
    }
}

pub(crate) trait ByteWriter {
    fn put_size(&mut self, n: usize);
    fn put_field(&mut self, field: &[u8]);
}

impl ByteWriter for alloc::vec::Vec<u8> {
    #[inline]
    fn put_size(&mut self, mut n: usize) {
        while n >= 128 {
            self.push(n as u8 | 128);
            n >>= 7;
        }
        self.push(n as u8);
    }

    #[inline]
    fn put_field(&mut self, field: &[u8]) {
        self.put_size(field.len());
        self.extend_from_slice(field);
    }
}

impl KramBuf {
    // ProcessHeap and the native archive code use the same malloc and free
    // for byte allocations. The raw owner is now responsible for release.
    pub(crate) fn from_vec(bytes: alloc::vec::Vec<u8>) -> Self {
        if bytes.capacity() == 0 {
            return Self::EMPTY;
        }
        let mut bytes = core::mem::ManuallyDrop::new(bytes);
        Self {
            data: bytes.as_mut_ptr(),
            len: bytes.len(),
            cap: bytes.capacity(),
        }
    }

    /// Move an owned, writable allocation into a Rust vector. Do not call on
    /// read-only bucket views (their capacity is zero even with live bytes).
    pub(crate) unsafe fn take_vec(&mut self) -> alloc::vec::Vec<u8> {
        let old = core::mem::replace(self, Self::EMPTY);
        if old.data.is_null() {
            alloc::vec::Vec::new()
        } else {
            alloc::vec::Vec::from_raw_parts(old.data, old.len, old.cap)
        }
    }
}

// The same buffer descriptor also represents borrowed chunks in codec
// workers. Only the owner may resize or release its allocation.
impl KramBuf {
    pub const EMPTY: Self = Self {
        data: ptr::null_mut(),
        len: 0,
        cap: 0,
    };

    /// The caller holds the unique owner and requests writable tail space.
    #[inline]
    pub(crate) unsafe fn reserve(&mut self, extra: usize) {
        if extra <= self.cap.saturating_sub(self.len) {
            return;
        }
        self.grow(extra);
    }

    #[cold]
    unsafe fn grow(&mut self, extra: usize) {
        let Some(need) = self
            .len
            .checked_add(extra)
            .filter(|n| *n <= isize::MAX as usize)
        else {
            fprintf!(error_stream(), cstr!("Buffer size overflow\n"));
            exit(1);
        };
        let mut cap = if self.cap == 0 { 256 } else { self.cap };
        while cap < need {
            cap = if cap <= isize::MAX as usize / 2 {
                cap * 2
            } else {
                need
            };
        }
        let p = realloc(self.data.cast(), cap);
        if p.is_null() {
            allocation_failed(cap);
        }
        self.data = p.cast();
        self.cap = cap;
    }

    #[inline]
    pub(crate) unsafe fn bytes(&self) -> &[u8] {
        if self.len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(self.data, self.len)
        }
    }

    /// Return writable space for a streaming decoder. At the exact size limit,
    /// let it finish consuming a trailer. Any output to the sentinel is an
    /// overflow and must be rejected before advancing len.
    pub(crate) unsafe fn decode_window(
        &mut self,
        limit: usize,
        sentinel: &mut u8,
    ) -> (*mut u8, usize) {
        if self.len >= limit {
            return (sentinel, 1);
        }
        let remaining = limit - self.len;
        if self.cap == self.len {
            self.reserve(remaining.min(4096));
        }
        (
            self.data.add(self.len),
            (self.cap - self.len).min(remaining),
        )
    }

    #[inline]
    pub(crate) unsafe fn append(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.reserve(bytes.len());
            ptr::copy_nonoverlapping(bytes.as_ptr(), self.data.add(self.len), bytes.len());
            self.len += bytes.len();
        }
    }

    #[inline]
    pub(crate) unsafe fn push(&mut self, byte: u8) {
        if self.len == self.cap {
            self.grow(1);
        }
        *self.data.add(self.len) = byte;
        self.len += 1;
    }

    #[inline]
    pub(crate) unsafe fn write_varint(&mut self, mut value: u64) {
        if value < 128 {
            self.push(value as u8);
            return;
        }
        self.reserve(10);
        let mut n = self.len;
        while value >= 128 {
            *self.data.add(n) = (value as u8) | 128;
            n += 1;
            value >>= 7;
        }
        *self.data.add(n) = value as u8;
        self.len = n + 1;
    }
}

#[cold]
unsafe fn allocation_failed(n: usize) -> ! {
    fprintf!(error_stream(), cstr!("OOM allocating %zu bytes\n"), n);
    exit(1);
}

#[inline]
pub(crate) unsafe fn buf_init(b: *mut KramBuf) {
    b.write(KramBuf::EMPTY);
}

#[inline]
pub(crate) unsafe fn buf_init_cap(b: *mut KramBuf, cap: usize) {
    let data: *mut u8 = if cap == 0 {
        ptr::null_mut()
    } else {
        malloc(cap).cast()
    };
    if cap != 0 && data.is_null() {
        allocation_failed(cap);
    }
    b.write(KramBuf { data, len: 0, cap });
}

#[inline]
pub(crate) unsafe fn buf_free(b: *mut KramBuf) {
    let old = b.replace(KramBuf::EMPTY);
    free(old.data.cast());
}

#[inline]
pub(crate) unsafe fn buf_reserve(b: *mut KramBuf, n: usize) {
    (*b).reserve(n);
}

#[inline]
pub(crate) unsafe fn buf_push(b: *mut KramBuf, byte: u8) {
    (*b).push(byte);
}

#[inline]
pub(crate) unsafe fn buf_append(b: *mut KramBuf, src: *const c_void, n: usize) {
    if n == 0 {
        return;
    }
    let b = &mut *b;
    b.reserve(n);
    ptr::copy_nonoverlapping(src.cast::<u8>(), b.data.add(b.len), n);
    b.len += n;
}

#[inline]
pub(crate) unsafe fn buf_append_u16le(b: *mut KramBuf, v: u16) {
    (*b).append(&v.to_le_bytes());
}
#[inline]
pub(crate) unsafe fn buf_append_u32le(b: *mut KramBuf, v: u32) {
    (*b).append(&v.to_le_bytes());
}
#[inline]
pub(crate) unsafe fn buf_append_u64le(b: *mut KramBuf, v: u64) {
    (*b).append(&v.to_le_bytes());
}
#[inline]
pub(crate) unsafe fn buf_write_uvarint(b: *mut KramBuf, v: u64) {
    (*b).write_varint(v);
}
#[inline]
pub(crate) unsafe fn buf_write_ivarint(b: *mut KramBuf, v: i64) {
    (*b).write_varint(zigzag_enc(v));
}

/// Advance only over the bytes actually examined, including on a partial
/// or overflowing value. The tenth byte holds at most one data bit.
#[inline]
pub(crate) fn read_varint(bytes: &[u8], pos: &mut usize) -> Option<u64> {
    let first = *bytes.get(*pos)?;
    *pos += 1;
    if first < 128 {
        return Some(first as u64);
    }
    let mut value = (first & 127) as u64;
    for shift in (7..=63).step_by(7) {
        let byte = *bytes.get(*pos)?;
        *pos += 1;
        if shift == 63 && byte > 1 {
            return None;
        }
        value |= ((byte & 127) as u64) << shift;
        if byte < 128 {
            return Some(value);
        }
    }
    None
}

#[inline]
pub(crate) unsafe fn buf_read_uvarint(
    data: *const u8,
    len: usize,
    pos: *mut usize,
    out: *mut u64,
) -> bool {
    if len == 0 || len > isize::MAX as usize {
        return false;
    }
    let bytes = core::slice::from_raw_parts(data, len);
    let Some(value) = read_varint(bytes, &mut *pos) else {
        return false;
    };
    *out = value;
    true
}

#[inline]
pub(crate) unsafe fn buf_read_ivarint(
    data: *const u8,
    len: usize,
    pos: *mut usize,
    out: *mut i64,
) -> bool {
    let mut value = 0;
    if !buf_read_uvarint(data, len, pos, &mut value) {
        return false;
    }
    *out = zigzag_dec(value);
    true
}

pub(crate) fn sclass_name(class: i32) -> *mut i8 {
    const NAMES: [&core::ffi::CStr; SCLASS_COUNT as usize] = [
        c"TextProse",
        c"SourceCode",
        c"XmlMarkup",
        c"StructuredText",
        c"ColumnNumeric",
        c"ColumnSmallIds",
        c"ColumnBinary",
        c"PixelResiduals",
        c"AudioResiduals",
        c"FloatPlanes",
        c"ExecutableCode",
        c"ExecutableData",
        c"PreflateCorr",
        c"Skeleton",
        c"JpegCoded",
        c"RawBinary",
    ];
    NAMES
        .get(class as usize)
        .copied()
        .unwrap_or(c"Unknown")
        .as_ptr()
        .cast_mut()
}

pub(crate) fn tx_kind_name(kind: i32) -> *mut i8 {
    const NAMES: [&core::ffi::CStr; TX_COUNT as usize] = [
        c"Raw",
        c"ZipDeflate",
        c"GzipDeflate",
        c"PdfFlate",
        c"PngPixels",
        c"JpegDct",
        c"JsonCol",
        c"CsvCol",
        c"LogTemplate",
        c"XmlSplit",
        c"WavPcm",
        c"BmpPixels",
        c"FloatShuf",
        c"PeX64",
        c"DeltaRef",
    ];
    NAMES
        .get(kind as usize)
        .copied()
        .unwrap_or(c"Unknown")
        .as_ptr()
        .cast_mut()
}

pub(crate) fn codec_name(codec: i32) -> *mut i8 {
    match codec {
        CODEC_STORE => c"Store",
        CODEC_ZSTD => c"Zstd",
        CODEC_LZMA2 => c"Lzma2",
        CODEC_RANS_O0 => c"rANS-O0",
        CODEC_RANS_O1 => c"rANS-O1",
        CODEC_NEURAL_GPU => c"NeuralGPU",
        _ => c"Unknown",
    }
    .as_ptr()
    .cast_mut()
}

#[cfg(windows)]
// Timing, Hashing, File I/O
pub(crate) unsafe fn kram_now_sec() -> f64 {
    let mut freq: _LARGE_INTEGER = unsafe { core::mem::zeroed() };
    let mut now: _LARGE_INTEGER = unsafe { core::mem::zeroed() };
    QueryPerformanceFrequency(&raw mut freq);
    QueryPerformanceCounter(&raw mut now);
    now.QuadPart as f64 / freq.QuadPart as f64
}

#[cfg(target_os = "linux")]
// Timing, Hashing, File I/O
pub(crate) unsafe fn kram_now_sec() -> f64 {
    let mut ts: timespec = unsafe { core::mem::zeroed() };
    clock_gettime(1, &raw mut ts);
    ts.tv_sec as f64 + ts.tv_nsec as f64 * 1.0000000000000001E-9f64
}

pub(crate) unsafe fn kram_blake3(data: *mut u8, len: usize, out: *mut u8) {
    if len > 1024 {
        return kram_blake3_whole(data, len, out);
    }
    let mut h: blake3_hasher = unsafe { core::mem::zeroed() };
    blake3_hasher_init(&raw mut h);
    if len > 0usize {
        blake3_hasher_update(&raw mut h, data.cast::<c_void>(), len);
    }
    blake3_hasher_finalize(&raw mut h, out, 32usize);
}

#[test]
fn whole_hash_matches_streaming() {
    let mut input: alloc::vec::Vec<u8> = (0..=1_048_577u32)
        .map(|n| n.wrapping_mul(0x9e3779b9).rotate_left(n & 31) as u8)
        .collect();
    for len in [
        0, 1, 1023, 1024, 1025, 2047, 2048, 4097, 16383, 16384, 16385, 32769, 93017, 524289,
        1048577,
    ] {
        let mut expected = [0; 32];
        let mut digest = [0; 32];
        unsafe {
            let mut stream = core::mem::zeroed();
            blake3_hasher_init(&mut stream);
            for piece in input[..len].chunks(997) {
                blake3_hasher_update(&mut stream, piece.as_ptr().cast(), piece.len());
            }
            blake3_hasher_finalize(&mut stream, expected.as_mut_ptr(), 32);
            kram_blake3(input.as_mut_ptr(), len, digest.as_mut_ptr());
        }
        assert_eq!(digest, expected, "len={len}");
    }
}

#[cfg(windows)]
pub(crate) unsafe fn kram_wpath(path: *mut i8, wide: *mut u16, cap: usize) -> bool {
    MultiByteToWideChar(65001u32, 8u32, path, -1, wide, cap as i32) > 0
}

// A file server answers many requests at once as fast as one, so work on a
// share is planned differently. This looks only at the path and at the list of
// drives on this PC. It sends nothing and cannot hang on a lost server.
#[cfg(windows)]
pub(crate) unsafe fn on_network_drive(path: *mut i8) -> bool {
    const SEP: u16 = b'\\' as u16;
    const DRIVE_REMOTE: u32 = 4;
    let mut name = [0; KRAM_PATH_CAP as usize];
    let mut full = [0; KRAM_PATH_CAP as usize];
    if !kram_wpath(path, name.as_mut_ptr(), name.len()) {
        return false;
    }
    let cap = full.len() as u32;
    let n = GetFullPathNameW(name.as_mut_ptr(), cap, full.as_mut_ptr(), ptr::null_mut());
    if n < 3 || n >= cap {
        return false;
    }
    if full[..2] == [SEP, SEP] {
        // Names such as \\?\C:\ and \\.\C:\ keep the ordinary plan.
        return full[2] != b'?' as u16 && full[2] != b'.' as u16;
    }
    full[3] = 0; // only the root, such as C:\
    GetDriveTypeW(full.as_mut_ptr()) == DRIVE_REMOTE
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn on_network_drive(_path: *mut i8) -> bool {
    false
}

#[cfg(all(test, windows))]
#[test]
fn network_drives_are_recognized_by_name() {
    let remote = |path: &core::ffi::CStr| unsafe { on_network_drive(path.as_ptr().cast_mut()) };
    assert!(remote(c"\\\\server\\share\\folder\\file.txt"));
    assert!(remote(c"//server/share"));
    let system = std::format!("{}\\folder\0", std::env::var("SystemDrive").unwrap());
    for path in [
        core::ffi::CStr::from_bytes_with_nul(system.as_bytes()).unwrap(),
        c"\\\\?\\C:\\folder",
        c"\\\\.\\C:",
        c"",
    ] {
        assert!(!remote(path), "{path:?}");
    }
}

// Windows keeps a file on a share open for about 10 seconds after it was
// closed, and a server may limit how many files are open at once. Reading many
// small files can reach that limit. Give Windows time to let some of them go.
// If that did not help one file, the many others do not wait as well.
#[cfg(windows)]
unsafe fn wait_for_full_server(waited: &mut u32) -> bool {
    use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
    const TOO_MANY_OPEN_FILES: u32 = 4;
    const STEP: u32 = 250;
    const LONGEST: u32 = 80 * STEP;
    static NO_WAIT_UNTIL: AtomicU64 = AtomicU64::new(0);
    if GetLastError() != TOO_MANY_OPEN_FILES {
        return false;
    }
    let now = GetTickCount64();
    if *waited >= LONGEST {
        NO_WAIT_UNTIL.store(now + u64::from(LONGEST), Relaxed);
    }
    if now < NO_WAIT_UNTIL.load(Relaxed) {
        return false;
    }
    Sleep(STEP);
    *waited += STEP;
    true
}

#[cfg(target_os = "linux")]
unsafe fn wait_for_full_server(_waited: &mut u32) -> bool {
    false
}

// For the files that are packed. All others are opened without waiting for a
// full server, because the window also opens some and must not freeze.
pub(crate) unsafe fn kram_open_input(path: *mut i8) -> *mut _iobuf {
    let mut waited = 0;
    loop {
        let file = kram_open_read(path);
        if !file.is_null() || !wait_for_full_server(&mut waited) {
            return file;
        }
    }
}

#[cfg(all(test, windows))]
#[test]
fn only_a_full_server_is_asked_again() {
    unsafe {
        let mut waited = 0;
        // Not found, access denied, in use, no such server, connection lost.
        for other in [2, 5, 32, 53, 64] {
            SetLastError(other);
            assert!(!wait_for_full_server(&mut waited));
        }
        assert_eq!(waited, 0);
        SetLastError(4);
        assert!(wait_for_full_server(&mut waited));
        // It gives up in the end, also for the next file, and the reason stays.
        waited *= 80;
        SetLastError(4);
        assert!(!wait_for_full_server(&mut waited));
        assert!(!wait_for_full_server(&mut 0));
        assert_eq!(GetLastError(), 4);
    }
}

#[cfg(windows)]
pub(crate) unsafe fn kram_open_read(path: *mut i8) -> *mut _iobuf {
    const READ: u32 = 0x8000_0000;
    let mut wide: [u16; 4096] = [0; 4096];
    if !kram_wpath(path, &raw mut wide as *mut u16, KRAM_PATH_CAP as usize) {
        ptr::null_mut::<_iobuf>()
    } else if is_unfinished(path) {
        open_guarded(wide.as_mut_ptr(), READ, cstr!("rb"))
    } else {
        _wfopen(wide.as_mut_ptr(), wide!("rb"))
    }
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn kram_open_read(path: *mut i8) -> *mut _iobuf {
    fopen(path, cstr!("rb"))
}

// Windows errors that mean the server or the way to it is gone, rather than
// one file that cannot be read.
#[cfg(windows)]
fn connection_lost(error: u32) -> bool {
    matches!(
        error,
        53 // ERROR_BAD_NETPATH
            | 55 // ERROR_DEV_NOT_EXIST
            | 59 // ERROR_UNEXP_NET_ERR
            | 64 // ERROR_NETNAME_DELETED
            | 67 // ERROR_BAD_NET_NAME
            | 121 // ERROR_SEM_TIMEOUT
            | 1222 // ERROR_NO_NETWORK
            | 1225 // ERROR_CONNECTION_REFUSED
            | 1231 // ERROR_NETWORK_UNREACHABLE
            | 1232 // ERROR_HOST_UNREACHABLE
            | 1236 // ERROR_CONNECTION_ABORTED
            | 1256 // ERROR_HOST_DOWN
    )
}

// The first input that lost its server. Readers check this before they take
// another file, because Windows makes every open on a lost connection wait for
// its own timeout, up to minutes each. Any other error leaves it empty.
#[derive(Default)]
pub(crate) struct LostInput(AtomicPtr<KramInFile>);

impl LostInput {
    pub(crate) fn file(&self) -> Option<&KramInFile> {
        unsafe { self.0.load(Relaxed).as_ref() }
    }

    // Call right after a failed read, while the last error still belongs to it.
    #[cfg_attr(target_os = "linux", allow(unused_variables))]
    pub(crate) unsafe fn check(&self, file: *const KramInFile) {
        #[cfg(windows)]
        if connection_lost(GetLastError()) {
            let none = ptr::null_mut();
            _ = self.0.compare_exchange(none, file.cast_mut(), Relaxed, Relaxed);
        }
    }
}

// Why the first write of a job failed: the number of the system error, or 0.
// Whatever fails after that mostly follows from it.
static WRITE_ERROR: AtomicU32 = AtomicU32::new(0);
static WRITE_ERROR_TOLD: AtomicBool = AtomicBool::new(false);
const WRITE_ERROR_CAP: usize = KRAM_PATH_CAP as usize + 64;
static mut WRITE_ERROR_TEXT: [i8; WRITE_ERROR_CAP] = [0; WRITE_ERROR_CAP];

// Pass on how a write went. If it failed, this has to come right after it,
// while the system still knows why.
pub(crate) unsafe fn noted(ok: bool) -> bool {
    // "The system cannot write to the specified device." If no error is set.
    const WRITE_FAULT: u32 = 29;
    if !ok {
        #[cfg(windows)]
        let error = GetLastError();
        #[cfg(target_os = "linux")]
        let error = *__errno_location() as u32;
        let error = if error == 0 { WRITE_FAULT } else { error };
        _ = WRITE_ERROR.compare_exchange(0, error, Relaxed, Relaxed);
    }
    ok
}

// The same for a call that needs a path. Windows mostly says "path not found"
// about one that is too long.
#[cfg(windows)]
unsafe fn noted_path(ok: bool, path: *mut u16) -> bool {
    const PATH_NOT_FOUND: u32 = 3;
    const FILENAME_EXCED_RANGE: u32 = 206;
    const MAX_PATH: u32 = 260; // with the zero at the end
    if !ok {
        let error = GetLastError();
        let full = GetFullPathNameW(path, 0, ptr::null_mut(), ptr::null_mut());
        SetLastError(if error == PATH_NOT_FOUND && full > MAX_PATH {
            FILENAME_EXCED_RANGE
        } else {
            error
        });
    }
    noted(ok)
}

// Plain words for the errors that people can do something about.
fn write_error_reason(error: u32) -> *mut i8 {
    #[cfg(windows)]
    return match error {
        // ERROR_HANDLE_DISK_FULL, ERROR_DISK_FULL
        39 | 112 => cstr!("the disk is full"),
        // ERROR_WRITE_PROTECT
        19 => cstr!("the disk is write protected"),
        // ERROR_ACCESS_DENIED
        5 => cstr!("no permission to write"),
        // ERROR_FILENAME_EXCED_RANGE
        206 => cstr!("the path is too long"),
        // ERROR_DIRECTORY, ERROR_REPARSE_POINT_ENCOUNTERED
        267 | 4395 => cstr!("a folder on the way is a link or a file"),
        _ if connection_lost(error) => cstr!("the connection to the server was lost"),
        _ => cstr!("cannot write (Windows error %u)"),
    };
    #[cfg(target_os = "linux")]
    match error as i32 {
        libc::ENOSPC | libc::EDQUOT => cstr!("the disk is full"),
        libc::EROFS => cstr!("the disk is write protected"),
        libc::EACCES | libc::EPERM => cstr!("no permission to write"),
        libc::ENAMETOOLONG => cstr!("the path is too long"),
        _ => cstr!("cannot write (system error %u)"),
    }
}

// Is the server that gets the files gone? Windows makes everything that goes
// there by name wait for its own timeout, up to minutes each. So the first lost
// connection ends all writing until the next job.
pub(crate) fn output_lost() -> bool {
    #[cfg(windows)]
    return connection_lost(WRITE_ERROR.load(Relaxed));
    #[cfg(target_os = "linux")]
    false
}

// Did writing to this file fail? Then the archive may well be fine.
pub(crate) unsafe fn write_failed(file: *mut _iobuf) -> bool {
    !file.is_null() && (output_lost() || ferror(file) != 0)
}

// If a write of this job failed, say why, but only once. Returns false if there
// is nothing to say.
pub(crate) unsafe fn tell_write_error(path: *mut i8) -> bool {
    let error = WRITE_ERROR.load(Relaxed);
    if error != 0 && !WRITE_ERROR_TOLD.swap(true, Relaxed) {
        let text = kram_write_error();
        let n = snprintf!(text, WRITE_ERROR_CAP, write_error_reason(error), error) as usize;
        snprintf!(text.add(n), WRITE_ERROR_CAP - n, cstr!(": %s"), path);
        fprintf!(error_stream(), cstr!("Error: %s\n"), text);
    }
    error != 0
}

// What tell_write_error said about the last job, for the window. May be empty.
pub(crate) unsafe fn kram_write_error() -> *mut i8 {
    (&raw mut WRITE_ERROR_TEXT).cast()
}

pub(crate) unsafe fn tell_exists(path: *mut i8) {
    fprintf!(
        error_stream(),
        cstr!("Destination already exists, choose another path: %s\n"),
        path
    );
}

// Everything that goes into an output passes here.
pub(crate) unsafe fn fwrite(
    data: *const c_void,
    size: usize,
    count: usize,
    stream: *mut _iobuf,
) -> usize {
    if output_lost() {
        return 0;
    }
    let n = crt_fwrite(data, size, count, stream);
    noted(n == count);
    n
}

// The directory walk already supplied the expected length. A single
// synchronous read with one byte of headroom detects growth as well as
// truncation without a second size query or a per-file stdio buffer.
pub(crate) unsafe fn read_input_file(file: &KramInFile, out: &mut KramBuf) -> bool {
    #[cfg(windows)]
    if file.size <= 64 << 20 {
        const READ: u32 = 0x8000_0000;
        const SHARE_READ_WRITE: u32 = 3;
        const OPEN_EXISTING: u32 = 3;
        let mut path = [0; 4096];
        if !kram_wpath(file.full_path, path.as_mut_ptr(), path.len()) {
            return false;
        }
        let mut waited = 0;
        let handle = loop {
            let handle = CreateFileW(
                path.as_mut_ptr(),
                READ,
                SHARE_READ_WRITE,
                ptr::null_mut(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            );
            if handle != -1isize as *mut c_void || !wait_for_full_server(&mut waited) {
                break handle;
            }
        };
        if handle == -1isize as *mut c_void {
            return false;
        }
        let cap = file.size as usize + 1;
        let data = malloc(cap);
        let mut got = 0;
        let ok = !data.is_null()
            && ReadFile(handle, data, cap as u32, &mut got, ptr::null_mut()) != 0
            && u64::from(got) == file.size;
        CloseHandle(handle);
        if ok {
            *out = KramBuf {
                data: data.cast(),
                len: got as usize,
                cap,
            };
        } else {
            free(data);
        }
        return ok;
    }
    kram_read_file(file.full_path, out) && out.len as u64 == file.size
}

pub(crate) unsafe fn kram_read_file(path: *mut i8, out: *mut KramBuf) -> bool {
    buf_init(out);
    let f: *mut _iobuf = kram_open_read(path);
    if f.is_null() {
        return false;
    }
    let sz: i64 = if _fseeki64(f, 0i64, 2) != 0 {
        -1i64
    } else {
        _ftelli64(f)
    };
    if sz < 0 || _fseeki64(f, 0i64, 0) != 0 {
        fclose(f);
        return false;
    }
    (*out).data = if sz != 0 {
        malloc(sz as usize).cast::<u8>()
    } else {
        ptr::null_mut::<u8>()
    };
    if sz != 0 && (*out).data.is_null() {
        fclose(f);
        return false;
    }
    (*out).cap = sz as usize;
    if sz > 0i64 {
        let rd: usize = fread((*out).data as *mut c_void, 1usize, sz as usize, f);
        if rd != sz as usize {
            fclose(f);
            buf_free(out);
            return false;
        }
        (*out).len = sz as usize;
    }
    fclose(f);
    true
}

#[cfg(windows)]
pub(crate) unsafe fn kram_mkdir(path: *mut i8) -> bool {
    if path.is_null() || *path == 0 {
        return false;
    }
    let mut wide: [u16; 4096] = [0; 4096];
    if !kram_wpath(path, wide.as_mut_ptr(), KRAM_PATH_CAP as usize) {
        return false;
    }
    let ok = mkdir_wide(wide.as_mut_ptr());
    if !ok {
        tell_write_error(path);
    }
    ok
}

// Is something there? A server that is gone gives the same answer as a name that
// is free, and the next question would wait just as long.
#[cfg(windows)]
unsafe fn attributes(path: *mut u16) -> u32 {
    let attr = GetFileAttributesW(path);
    if attr == u32::MAX && connection_lost(GetLastError()) {
        noted(false);
    }
    attr
}

// Create a new file or folder without following a link anywhere on the way.
// Windows looks up the whole path in one step, so another program cannot put a
// link there in between. Null means that it was refused. None means that this
// drive or this version of Windows needs the other way, with a look at every
// folder first: shares have links that only the server sees, and a drive
// letter can stand for a folder.
#[cfg(windows)]
unsafe fn create_unlinked(
    path: *mut u16,
    folder: bool,
    access: u32,
    share: u32,
    delete_on_close: bool,
) -> Option<*mut c_void> {
    #[repr(C)]
    struct Name {
        bytes: u16,
        cap: u16,
        text: *mut u16,
    }
    #[repr(C)]
    struct Target {
        size: u32,
        root: *mut c_void,
        name: *mut Name,
        flags: u32,
        security: [*mut c_void; 2],
    }
    #[link(name = "ntdll", kind = "raw-dylib")]
    extern "system" {
        fn NtCreateFile(
            file: *mut *mut c_void,
            access: u32,
            target: *mut Target,
            status: *mut [usize; 2],
            size: *mut i64,
            attributes: u32,
            share: u32,
            disposition: u32,
            options: u32,
            extra: *mut c_void,
            extra_len: u32,
        ) -> i32;
        fn RtlNtStatusToDosError(status: i32) -> u32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const DELETE: u32 = 0x0001_0000;
    const READ_ATTRIBUTES: u32 = 0x80;
    const ATTRIBUTE_NORMAL: u32 = 0x80;
    const MUST_BE_NEW: u32 = 2;
    const FOLDER: u32 = 1;
    const WAIT_FOR_IO: u32 = 0x20;
    const NO_FOLDER: u32 = 0x40;
    const DELETE_ON_CLOSE: u32 = 0x1000;
    const IGNORE_CASE: u32 = 0x40;
    const REFUSE_LINKS: u32 = 0x1000; // OBJ_DONT_REPARSE
    const INVALID_PARAMETER: i32 = 0xc000_000d_u32 as i32;
    const LOCAL: &[u8] = b"\\Device\\HarddiskVolume";
    // The usual limits of Windows, with the zero at the end.
    let limit = if folder { 248 } else { 260 };
    let mut text = [0u16; 4 + 260];
    text[..4].copy_from_slice(&[b'\\', b'?', b'?', b'\\'].map(u16::from));
    let n = GetFullPathNameW(path, limit, text[4..].as_mut_ptr(), ptr::null_mut());
    if n == 0 || n >= limit || text[5] != u16::from(b':') {
        return None;
    }
    let mut drive = [text[4], text[5], 0];
    let mut device = [0u16; 260];
    if QueryDosDeviceW(drive.as_mut_ptr(), device.as_mut_ptr(), device.len() as u32) == 0
        || !device.iter().zip(LOCAL).all(|(&a, &b)| a == u16::from(b))
    {
        return None;
    }
    let bytes = (4 + n as u16) * 2;
    let mut name = Name {
        bytes,
        cap: bytes + 2,
        text: text.as_mut_ptr(),
    };
    let mut target = Target {
        size: size_of::<Target>() as u32,
        root: ptr::null_mut(),
        name: &mut name,
        flags: IGNORE_CASE | REFUSE_LINKS,
        security: [ptr::null_mut(); 2],
    };
    let mut file = ptr::null_mut();
    let result = NtCreateFile(
        &mut file,
        access | SYNCHRONIZE | READ_ATTRIBUTES | if delete_on_close { DELETE } else { 0 },
        &mut target,
        &mut [0; 2],
        ptr::null_mut(),
        ATTRIBUTE_NORMAL,
        share,
        MUST_BE_NEW,
        WAIT_FOR_IO
            | if folder { FOLDER } else { NO_FOLDER }
            | if delete_on_close { DELETE_ON_CLOSE } else { 0 },
        ptr::null_mut(),
        0,
    );
    if result == INVALID_PARAMETER {
        return None;
    }
    if result < 0 {
        SetLastError(RtlNtStatusToDosError(result));
        return Some(ptr::null_mut());
    }
    Some(file)
}

#[cfg(windows)]
unsafe fn create_folder(path: *mut u16) -> bool {
    const LIST: u32 = 1;
    match create_unlinked(path, true, LIST, 7, false) {
        Some(folder) => !folder.is_null() && CloseHandle(folder) != 0,
        None => CreateDirectoryW(path, ptr::null_mut()) != 0,
    }
}

#[cfg(windows)]
unsafe fn mkdir_wide(path: *mut u16) -> bool {
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const ERROR_DIRECTORY: u32 = 267;
    let mut attr = attributes(path);
    if attr == u32::MAX {
        if output_lost() {
            return false;
        }
        if create_folder(path) {
            return true;
        }
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return noted_path(false, path);
        }
        attr = GetFileAttributesW(path);
    }
    if attr != u32::MAX && attr & 16u32 != 0 && attr & 1024u32 == 0 {
        return true;
    }
    SetLastError(ERROR_DIRECTORY);
    noted(false)
}

// Create a new file and the folders it needs. Null if that is not possible. If
// it did not even come to the file, the path is empty after that.
#[cfg(windows)]
unsafe fn create_new(
    path: &mut [u16],
    access: u32,
    share: u32,
    delete_on_close: bool,
) -> *mut c_void {
    const ERROR_PATH_NOT_FOUND: u32 = 3;
    const CREATE_NEW: u32 = 1;
    const ATTRIBUTE_NORMAL: u32 = 0x80;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    let text = path.as_mut_ptr();
    let mut file = create_unlinked(text, false, access, share, delete_on_close);
    let missing = file == Some(ptr::null_mut()) && GetLastError() == ERROR_PATH_NOT_FOUND;
    if (missing || file.is_none()) && !make_folders(path) {
        path[0] = 0; // Nobody asked for the file yet.
        return ptr::null_mut();
    }
    if missing {
        file = create_unlinked(text, false, access, share, delete_on_close);
    }
    file.unwrap_or_else(|| {
        let flags = if delete_on_close {
            DELETE_ON_CLOSE
        } else {
            ATTRIBUTE_NORMAL
        };
        let none = ptr::null_mut();
        let file = CreateFileW(text, access, share, none, CREATE_NEW, flags, none.cast());
        if file == -1isize as *mut c_void {
            ptr::null_mut()
        } else {
            file
        }
    })
}

// Did the last create_new fail because there is something with this name?
#[cfg(windows)]
unsafe fn name_is_taken() -> bool {
    const ERROR_FILE_EXISTS: u32 = 80;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    matches!(GetLastError(), ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS)
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn kram_mkdir(path: *mut i8) -> bool {
    if path.is_null() || *path == 0 {
        return false;
    }
    let mut st: stat = unsafe { core::mem::zeroed() };
    if lstat(path, &raw mut st) == 0 {
        return st.st_mode & 61440u32 == 16384u32;
    }
    if *__errno_location() == 2 && mkdir(path, 493u32) == 0 {
        return true;
    }
    if *__errno_location() != 17 {
        noted(false);
        tell_write_error(path);
        return false;
    }
    lstat(path, &raw mut st) == 0 && st.st_mode & 61440u32 == 16384u32
}

#[cfg(windows)]
pub(crate) unsafe fn kram_mkdirs_for_file(filepath: *mut i8) -> bool {
    let mut wide = [0; KRAM_PATH_CAP as usize];
    let ok = output_path(filepath, &mut wide) && make_folders(&mut wide);
    if !ok {
        tell_write_error(filepath);
    }
    ok
}

#[cfg(windows)]
unsafe fn output_path(filepath: *mut i8, wide: &mut [u16]) -> bool {
    if *filepath == 0
        || strlen(filepath) >= KRAM_PATH_CAP as usize
        || output_lost()
        || !kram_wpath(filepath, wide.as_mut_ptr(), wide.len())
    {
        return false;
    }
    for c in wide.iter_mut().take_while(|c| **c != 0) {
        if *c == b'/' as u16 {
            *c = b'\\' as u16;
        }
    }
    true
}

// Look at every folder above this file, and make those that are missing.
#[cfg(windows)]
unsafe fn make_folders(wide: &mut [u16]) -> bool {
    const SEP: u16 = b'\\' as u16;
    let len = wcslen(wide.as_mut_ptr());
    let path = &mut wide[..len];
    let start = if path.starts_with(&[SEP, SEP]) {
        // Do not try to create the UNC server component.
        let Some(separator) = path[2..].iter().position(|&c| c == SEP) else {
            return false;
        };
        separator + 3
    } else if path.get(1) == Some(&(b':' as u16)) {
        3
    } else {
        1
    };
    for i in start..path.len() {
        if path[i] == SEP && path[i - 1] != SEP {
            path[i] = 0;
            if !mkdir_wide(path.as_mut_ptr()) {
                return false;
            }
            path[i] = SEP;
        }
    }
    true
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn kram_mkdirs_for_file(filepath: *mut i8) -> bool {
    let path = core::ffi::CStr::from_ptr(filepath).to_bytes();
    let mut tmp = [0u8; KRAM_PATH_CAP as usize];
    if path.is_empty() || path.len() >= tmp.len() {
        return false;
    }
    let n = path.len();
    tmp[..n].copy_from_slice(path);

    for i in 1..n {
        if tmp[i] == b'/' && tmp[i - 1] != b'/' {
            tmp[i] = 0;
            if !kram_mkdir(tmp.as_mut_ptr().cast()) {
                return false;
            }
            tmp[i] = b'/';
        }
    }
    true
}

// Create a folder that must be new, and any missing parents.
pub(crate) unsafe fn kram_mkdir_new(path: *mut i8) -> bool {
    kram_output_begin(path);
    #[cfg(windows)]
    let exists = {
        let mut wide = [0; KRAM_PATH_CAP as usize];
        output_path(path, &mut wide) && make_folders(&mut wide) && {
            if create_folder(wide.as_mut_ptr()) {
                return true;
            }
            name_is_taken() || noted_path(false, wide.as_mut_ptr())
        }
    };
    #[cfg(target_os = "linux")]
    let exists = kram_mkdirs_for_file(path) && {
        if mkdir(path, 493u32) == 0 {
            return true;
        }
        *__errno_location() == 17 || noted(false)
    };
    if !tell_write_error(path) {
        fprintf!(
            error_stream(),
            cstr!("Error: %s: %s\n"),
            if exists {
                cstr!("this folder already exists, and each archive needs a new one")
            } else {
                cstr!("cannot create folder")
            },
            path
        );
    }
    false
}

// The system refuses to remove a folder that still holds something.
pub(crate) unsafe fn kram_rmdir_empty(path: *mut i8) {
    #[cfg(windows)]
    {
        let mut wide = [0; KRAM_PATH_CAP as usize];
        if kram_wpath(path, wide.as_mut_ptr(), wide.len()) {
            RemoveDirectoryW(wide.as_mut_ptr());
        }
    }
    #[cfg(target_os = "linux")]
    rmdir(path);
}

#[cfg(windows)]
unsafe fn temporary_name(path: *mut i8, temp: &mut [i8; 4096]) -> bool {
    static mut SEQ: i32 = 0;
    let prefix = kram_get_basename(path).offset_from(path);
    let n = snprintf!(
        temp.as_mut_ptr(),
        temp.len(),
        cstr!("%.*s.kram-%lx-%lx.tmp"),
        prefix as i32,
        path,
        GetCurrentProcessId(),
        _InterlockedIncrement(&raw mut SEQ) as u32
    );
    n > 0 && (n as usize) < temp.len()
}

// Did temporary_name make this name, in this process?
#[cfg(windows)]
unsafe fn is_unfinished(path: *mut i8) -> bool {
    let mut start = [0; 32];
    let n = snprintf!(
        start.as_mut_ptr(),
        start.len(),
        cstr!(".kram-%lx-"),
        GetCurrentProcessId()
    );
    strncmp(kram_get_basename(path), start.as_mut_ptr(), n as usize) == 0
}

// Set when the drive cannot guard files, so that the rest of the job goes
// without right away. Every question costs time.
#[cfg(windows)]
static NO_GUARD: AtomicBool = AtomicBool::new(false);
// The same for the shortcut that write_verified_file takes.
#[cfg(windows)]
static NO_SHORTCUT: AtomicBool = AtomicBool::new(false);

// Comes before the first output of every job, because the last job may have
// failed or gone to another drive. File servers can do neither, so do not ask
// them.
#[cfg_attr(target_os = "linux", allow(unused_variables))]
pub(crate) unsafe fn kram_output_begin(path: *mut i8) {
    WRITE_ERROR.store(0, Relaxed);
    WRITE_ERROR_TOLD.store(false, Relaxed);
    *kram_write_error() = 0;
    #[cfg(windows)]
    {
        let remote = on_network_drive(path);
        NO_GUARD.store(remote, Relaxed);
        NO_SHORTCUT.store(remote, Relaxed);
    }
}

// Change whether closing this handle, opened with DELETE_ON_CLOSE, deletes the file.
#[cfg(windows)]
unsafe fn delete_on_close(file: *mut c_void, delete: bool) -> bool {
    const FILE_DISPOSITION_INFO_EX: i32 = 21;
    const FILE_DISPOSITION_ON_CLOSE: u32 = 8;
    let mut flags = FILE_DISPOSITION_ON_CLOSE | u32::from(delete);
    SetFileInformationByHandle(
        file,
        FILE_DISPOSITION_INFO_EX,
        (&raw mut flags).cast(),
        size_of::<u32>() as u32,
    ) != 0
}

// Can a file that was opened with DELETE_ON_CLOSE still be kept? NTFS on this
// PC can do that since Windows 10 version 1607, the first one that sets this
// flag. File servers do not set it. Other filesystems are not worth the risk.
// In case a drive only claims to be NTFS, see if it accepts the call that is
// needed at the end. Asking for the deletion again changes nothing.
#[cfg(windows)]
unsafe fn can_keep(file: *mut c_void) -> bool {
    const SUPPORTS_POSIX_UNLINK_RENAME: u32 = 0x400;
    let mut flags = 0;
    let mut name = [0u16; 8];
    GetVolumeInformationByHandleW(
        file,
        ptr::null_mut(),
        0,
        ptr::null_mut(),
        ptr::null_mut(),
        &mut flags,
        name.as_mut_ptr(),
        name.len() as u32,
    ) != 0
        && flags & SUPPORTS_POSIX_UNLINK_RENAME != 0
        && wcscmp(name.as_mut_ptr(), wide!("NTFS")) == 0
        && delete_on_close(file, true)
}

// Others may read, write and delete the file while such a handle is open.
#[cfg(windows)]
const SHARE_ALL: u32 = 7;

#[cfg(windows)]
unsafe fn as_stream(file: *mut c_void, mode: *mut i8) -> *mut _iobuf {
    const BINARY: i32 = 0x8000;
    if file.is_null() {
        return ptr::null_mut();
    }
    let fd = _open_osfhandle(file as isize, BINARY);
    if fd < 0 {
        CloseHandle(file);
        return ptr::null_mut();
    }
    let fp = _fdopen(fd, mode);
    if fp.is_null() {
        _close(fd);
    }
    fp
}

// _wfopen for a file that has a guard. Windows only opens such a file for those
// who do not mind that it may be deleted, and _wfopen always minds.
#[cfg(windows)]
unsafe fn open_guarded(path: *mut u16, access: u32, mode: *mut i8) -> *mut _iobuf {
    const OPEN_EXISTING: u32 = 3;
    const ATTRIBUTE_NORMAL: u32 = 128;
    let none = ptr::null_mut();
    let file = CreateFileW(
        path,
        access,
        SHARE_ALL,
        none,
        OPEN_EXISTING,
        ATTRIBUTE_NORMAL,
        none.cast(),
    );
    if file == -1isize as *mut c_void {
        return ptr::null_mut();
    }
    as_stream(file, mode)
}

// The file is created by a handle of its own, the guard. Windows deletes the
// file when that one closes, however the program ends. It comes first, so that
// a kill never finds the file without it.
#[cfg(windows)]
unsafe fn create_guarded(path: &mut [u16], guard: &mut *mut c_void) -> *mut _iobuf {
    const DELETE: u32 = 0x0001_0000;
    const READ_WRITE: u32 = 0xc000_0000;
    let first = create_new(path, DELETE, SHARE_ALL, true);
    if first.is_null() {
        return ptr::null_mut();
    }
    let path = path.as_mut_ptr();
    if can_keep(first) {
        // Something else, such as a virus scanner, can block this one file.
        let fp = open_guarded(path, READ_WRITE, cstr!("w+b"));
        if !fp.is_null() {
            *guard = first;
            return fp;
        }
    } else {
        NO_GUARD.store(true, Relaxed);
    }
    CloseHandle(first);
    // It is gone by now, unless the drive ignores DELETE_ON_CLOSE.
    DeleteFileW(path);
    SetLastError(0);
    ptr::null_mut()
}

// Small entries can be checked in memory before opening a destination.
// Oversized entries still use the streaming writer.
pub(crate) const BUFFERED_ENTRY_LIMIT: u64 = 64 << 10;

#[cfg(target_os = "linux")]
pub(crate) unsafe fn write_verified_file(path: *mut i8, bytes: &[u8]) -> bool {
    kram_write_file(path, bytes.as_ptr().cast_mut(), bytes.len())
}

// Create exclusively. Until the entire verified buffer is written, closing
// the handle (including on process exit) discards the file. Fall back to
// the temporary sibling writer if the filesystem cannot clear that flag.
#[cfg(windows)]
pub(crate) unsafe fn write_verified_file(path: *mut i8, bytes: &[u8]) -> bool {
    const FILE_DISPOSITION_INFO_EX: i32 = 21;
    const FILE_DISPOSITION_ON_CLOSE: u32 = 8;
    const WRITE_DELETE: u32 = 0x4001_0000;
    if bytes.len() > 2 << 20 || NO_SHORTCUT.load(Relaxed) {
        return kram_write_file(path, bytes.as_ptr().cast_mut(), bytes.len());
    }
    let mut wide = [0; KRAM_PATH_CAP as usize];
    if !output_path(path, &mut wide) {
        return false;
    }
    let file = create_new(&mut wide, WRITE_DELETE, 0, true);
    if !file.is_null() {
        let mut written = 0;
        let complete = bytes.is_empty()
            || noted(
                WriteFile(
                    file,
                    bytes.as_ptr().cast_mut().cast(),
                    bytes.len() as u32,
                    &mut written,
                    ptr::null_mut(),
                ) != 0
                    && written as usize == bytes.len(),
            );
        let mut keep = FILE_DISPOSITION_ON_CLOSE;
        let saved = complete
            && SetFileInformationByHandle(
                file,
                FILE_DISPOSITION_INFO_EX,
                (&raw mut keep).cast(),
                size_of::<u32>() as u32,
            ) != 0;
        if CloseHandle(file) == 0 || !complete {
            tell_write_error(path);
            return false;
        }
        if saved {
            // Some filesystems may not honor the on-close flag. Check the
            // final length before reporting success, including empty files.
            let mut attr: _WIN32_FILE_ATTRIBUTE_DATA = core::mem::zeroed();
            if GetFileAttributesExW(wide.as_mut_ptr(), 0, (&raw mut attr).cast()) != 0 {
                return attr.dwFileAttributes & (16 | 1024) == 0
                    && attr.nFileSizeHigh == 0
                    && attr.nFileSizeLow as usize == bytes.len();
            }
        }
        // This drive did not keep the file. Do not write the next ones twice.
        NO_SHORTCUT.store(true, Relaxed);
    }
    kram_write_file(path, bytes.as_ptr().cast_mut(), bytes.len())
}

// Lets a caller refuse before any work. kram_output_open still has the final say.
#[cfg(windows)]
pub(crate) unsafe fn kram_delete_file(path: *mut i8) {
    let mut wide = [0u16; KRAM_PATH_CAP as usize];
    if kram_wpath(path, wide.as_mut_ptr(), wide.len()) {
        DeleteFileW(wide.as_mut_ptr());
    }
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn kram_delete_file(path: *mut i8) {
    unlink(path);
}

#[cfg(windows)]
pub(crate) unsafe fn output_exists(path: *mut i8) -> bool {
    let mut wide = [0; KRAM_PATH_CAP as usize];
    kram_wpath(path, wide.as_mut_ptr(), wide.len())
        && GetFileAttributesW(wide.as_mut_ptr()) != u32::MAX
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn output_exists(path: *mut i8) -> bool {
    let mut st: stat = core::mem::zeroed();
    lstat(path, &raw mut st) == 0
}

#[cfg(windows)]
pub(crate) unsafe fn kram_output_open(out: *mut KramOutput, path: *mut i8) -> bool {
    output_open(out, path, false)
}

// For data on its way to the file at `path` that is read back once and thrown
// away. Windows deletes it when it closes, on every drive and on shares too.
#[cfg(windows)]
pub(crate) unsafe fn kram_spool_open(out: *mut KramOutput, path: *mut i8) -> bool {
    output_open(out, path, true)
}

// Several big files growing side by side would each end up in many pieces on
// the drive, so reserve the space for `size` bytes. A failure does no harm.
#[cfg(windows)]
pub(crate) unsafe fn kram_output_open_sized(
    out: *mut KramOutput,
    path: *mut i8,
    mut size: u64,
) -> bool {
    const FILE_ALLOCATION_INFO: i32 = 5;
    let opened = output_open(out, path, false);
    if opened && !(*out).guard.is_null() {
        SetFileInformationByHandle(
            _get_osfhandle(_fileno((*out).fp)) as *mut c_void,
            FILE_ALLOCATION_INFO,
            (&raw mut size).cast(),
            size_of::<u64>() as u32,
        );
    }
    opened
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn kram_spool_open(out: *mut KramOutput, path: *mut i8) -> bool {
    kram_output_open(out, path)
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn kram_output_open_sized(
    out: *mut KramOutput,
    path: *mut i8,
    _size: u64,
) -> bool {
    kram_output_open(out, path)
}

// Writing can take long enough for the program to be killed on the way. That
// must not leave a partial file behind, so the file gets a guard if possible.
#[cfg(windows)]
unsafe fn output_open(out: *mut KramOutput, path: *mut i8, spool: bool) -> bool {
    const WRITE: u32 = 0x4000_0000;
    const READ_WRITE: u32 = 0xc000_0000;
    const SHARE_READ_WRITE: u32 = 3;
    memset(out.cast::<c_void>(), 0, size_of::<KramOutput>());
    let mut wide = [0; KRAM_PATH_CAP as usize];
    if !output_path(path, &mut wide) {
        tell_write_error(path);
        return false;
    }
    (*out).path = path;
    let mut guarded = !spool && !NO_GUARD.load(Relaxed);
    'exists: {
        if attributes(wide.as_mut_ptr()) != u32::MAX {
            break 'exists;
        }
        'cycle1: for _ in 0..64 {
            (*out).temp[0] = 0;
            if output_lost() {
                break;
            }
            if !temporary_name(path, &mut (*out).temp)
                || !output_path((*out).temp.as_mut_ptr(), &mut wide)
            {
                return false;
            }
            (*out).fp = if guarded {
                create_guarded(&mut wide, &mut (*out).guard)
            } else if spool {
                let file = create_new(&mut wide, READ_WRITE, SHARE_ALL, true);
                as_stream(file, cstr!("w+b"))
            } else {
                // Not for reading as well. Windows would then collect what is
                // written to a share, send it later, and tell nobody if the
                // share was full.
                let file = create_new(&mut wide, WRITE, SHARE_READ_WRITE, false);
                as_stream(file, cstr!("wb"))
            };
            if !(*out).fp.is_null() {
                if !spool {
                    // Without that collecting, every write is a round trip.
                    let room = if guarded { 256 << 10 } else { 1 << 20 };
                    setvbuf((*out).fp, ptr::null_mut(), 0, room);
                }
                return true;
            }
            if !name_is_taken() {
                if !guarded {
                    break 'cycle1;
                }
                // Go on without a guard, under a new name.
                guarded = false;
            }
        }
        noted_path(false, wide.as_mut_ptr());
        tell_write_error(path);
        if output_lost() && (*out).temp[0] != 0 && wide[0] != 0 {
            // The server may have made the file just before.
            kram_output_abort(out);
        }
        return false;
    }
    tell_exists(path);
    false
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn kram_output_open(out: *mut KramOutput, path: *mut i8) -> bool {
    memset(out.cast::<c_void>(), 0, size_of::<KramOutput>());
    if !kram_mkdirs_for_file(path) {
        return false;
    }
    (*out).path = path;
    let prefix: usize = kram_get_basename(path).offset_from(path) as usize;
    let mut st: stat = unsafe { core::mem::zeroed() };
    'exists: {
        if lstat(path, &raw mut st) == 0 {
            break 'exists;
        }
        let n: i32 = snprintf!(
            &raw mut (*out).temp as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%.*s.kram-XXXXXX"),
            prefix as i32,
            path
        );
        if n < 0 || n as usize >= size_of::<[i8; 4096]>() {
            return false;
        }
        let fd: i32 = mkstemp(&raw mut (*out).temp as *mut i8);
        if fd >= 0 {
            (*out).fp = fdopen(fd, cstr!("w+b"));
            if !(*out).fp.is_null() {
                setvbuf((*out).fp, ptr::null_mut(), 0, 256 << 10);
                return true;
            }
            close(fd);
            unlink(&raw mut (*out).temp as *mut i8);
        }
        noted(false);
        tell_write_error(path);
        return false;
    }
    tell_exists(path);
    false
}

// Delete an unfinished file on a share. False means that the server is gone and
// the file may still be there. Windows can wait minutes for such a server, so a
// thread does it and the caller only gives it a moment. A stuck thread ends by
// itself in the end. Until then no more of them start.
#[cfg(windows)]
unsafe fn delete_remote(path: *mut u16) -> bool {
    const ERROR_SEM_TIMEOUT: u32 = 121;
    static STUCK: AtomicBool = AtomicBool::new(false);
    unsafe extern "C" fn delete(path: *mut c_void) -> u32 {
        let error = if DeleteFileW(path.cast()) != 0 {
            0
        } else {
            GetLastError()
        };
        free(path);
        STUCK.store(false, SeqCst);
        error
    }
    if STUCK.load(SeqCst) {
        // Maybe since the last job, which may have had another server.
        return !output_lost()
            && noted(DeleteFileW(path) != 0 || !connection_lost(GetLastError()));
    }
    let size = 2 * (wcslen(path) + 1);
    let copy = malloc(size);
    if copy.is_null() {
        return false;
    }
    memcpy(copy, path.cast(), size);
    let thread = CreateThread(ptr::null_mut(), 0, Some(delete), copy, 0, ptr::null_mut());
    if thread.is_null() {
        free(copy);
        return false;
    }
    // If the connection is lost already, only a server that is back right away
    // can still do it. If nobody knows, a busy server gets more time.
    let mut error = ERROR_SEM_TIMEOUT;
    let late = WaitForSingleObject(thread, if output_lost() { 250 } else { 10_000 }) != 0;
    if !late {
        GetExitCodeThread(thread, &mut error);
    }
    CloseHandle(thread);
    SetLastError(error);
    let ok = noted(!connection_lost(error));
    if late {
        STUCK.store(true, SeqCst);
    }
    ok
}

#[cfg(windows)]
pub(crate) unsafe fn kram_output_abort(out: *mut KramOutput) {
    tell_write_error((*out).path);
    if !(*out).fp.is_null() {
        fclose((*out).fp);
    }
    if !(*out).guard.is_null() {
        CloseHandle((*out).guard);
    }
    let mut wide: [u16; 4096] = [0; 4096];
    if kram_wpath(
        &raw mut (*out).temp as *mut i8,
        wide.as_mut_ptr(),
        KRAM_PATH_CAP as usize,
    ) {
        if !on_network_drive((*out).path) {
            DeleteFileW(wide.as_mut_ptr());
        } else if !delete_remote(wide.as_mut_ptr()) {
            // If only reading the new archive back failed, nobody said this yet.
            tell_write_error((*out).path);
            fprintf!(
                error_stream(),
                cstr!("An unfinished file may be left: %s\n"),
                (*out).temp.as_mut_ptr()
            );
        }
    }
    memset(out.cast::<c_void>(), 0, size_of::<KramOutput>());
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn kram_output_abort(out: *mut KramOutput) {
    tell_write_error((*out).path);
    if !(*out).fp.is_null() {
        fclose((*out).fp);
    }
    unlink(&raw mut (*out).temp as *mut i8);
    memset(out.cast::<c_void>(), 0, size_of::<KramOutput>());
}

// Rename the file while the guard can still delete it, then let go of it. A
// kill at any point leaves either nothing or the complete file. A name that is
// taken by now stays untouched.
#[cfg(windows)]
unsafe fn keep_guarded(guard: &mut *mut c_void, path: *mut i8) -> bool {
    const FILE_RENAME_INFO: i32 = 3;
    #[repr(C)]
    struct RenameInfo {
        replace: u32,
        root: *mut c_void,
        bytes: u32,
        name: [u16; KRAM_PATH_CAP as usize],
    }
    let mut info: RenameInfo = core::mem::zeroed();
    if !kram_wpath(path, info.name.as_mut_ptr(), info.name.len()) {
        return false;
    }
    info.bytes = 2 * wcslen(info.name.as_mut_ptr()) as u32;
    if SetFileInformationByHandle(
        *guard,
        FILE_RENAME_INFO,
        (&raw mut info).cast(),
        size_of::<RenameInfo>() as u32,
    ) == 0
        || !delete_on_close(*guard, false)
    {
        return false;
    }
    CloseHandle(core::mem::replace(guard, ptr::null_mut()));
    // Report success only if the file is really still there.
    GetFileAttributesW(info.name.as_mut_ptr()) != u32::MAX
}

#[cfg(windows)]
pub(crate) unsafe fn kram_output_finish_checked(
    out: *mut KramOutput,
    check: Option<unsafe extern "C" fn(*mut i8, *mut c_void) -> bool>,
    ctx: *mut c_void,
) -> bool {
    let mut ok: bool =
        !output_lost() && noted(fflush((*out).fp) == 0) && ferror((*out).fp) == 0;
    if !noted(fclose((*out).fp) == 0) {
        ok = false;
    }
    (*out).fp = ptr::null_mut::<_iobuf>();
    // The guard stays open during the check, which can take as long as the rest.
    if let Some(verify) = check.filter(|_| ok) {
        kram_progress_report(0.98, cstr!("Verifying archive..."));
        ok = verify((*out).temp.as_mut_ptr(), ctx);
    }
    if ok {
        let mut temp: [u16; 4096] = [0; 4096];
        let mut dest: [u16; 4096] = [0; 4096];
        ok = kram_wpath(
            &raw mut (*out).temp as *mut i8,
            &raw mut temp as *mut u16,
            KRAM_PATH_CAP as usize,
        ) && kram_wpath(
            (*out).path,
            &raw mut dest as *mut u16,
            KRAM_PATH_CAP as usize,
        ) && if (*out).guard.is_null() {
            MoveFileExW(temp.as_mut_ptr(), dest.as_mut_ptr(), 8u32) != 0
        } else {
            keep_guarded(&mut (*out).guard, (*out).path)
        };
        // ERROR_FILE_EXISTS, ERROR_ALREADY_EXISTS: the name was still free when
        // this file was opened.
        if !ok && matches!(GetLastError(), 80 | 183) {
            tell_exists((*out).path);
        } else {
            noted_path(ok, dest.as_mut_ptr());
        }
    }
    if !ok {
        kram_output_abort(out);
    }
    ok
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn kram_output_finish_checked(
    out: *mut KramOutput,
    check: Option<unsafe extern "C" fn(*mut i8, *mut c_void) -> bool>,
    ctx: *mut c_void,
) -> bool {
    let mut ok: bool = noted(fflush((*out).fp) == 0) && ferror((*out).fp) == 0;
    if !noted(fclose((*out).fp) == 0) {
        ok = false;
    }
    (*out).fp = ptr::null_mut::<_iobuf>();
    if let Some(verify) = check.filter(|_| ok) {
        kram_progress_report(0.98, cstr!("Verifying archive..."));
        ok = verify((*out).temp.as_mut_ptr(), ctx);
    }
    if ok && link(&raw mut (*out).temp as *mut i8, (*out).path) != 0 {
        ok = false;
        // EEXIST: the name was still free when this file was opened.
        if *__errno_location() == 17 {
            tell_exists((*out).path);
        } else {
            noted(false);
        }
    }
    unlink(&raw mut (*out).temp as *mut i8);
    if !ok {
        tell_write_error((*out).path);
    }
    ok
}

unsafe extern "C" fn check_archive(path: *mut i8, ctx: *mut c_void) -> bool {
    let mut stats: KramUnpackStats = unsafe { core::mem::zeroed() };
    let ok: bool = kram_arc_unpack(path, ptr::null_mut::<i8>(), &raw mut stats, true);
    output_matches(ok, &stats, &*ctx.cast::<OutputExpected>())
}

// Everything that went into the archive has to come back out of it.
pub(crate) unsafe fn output_matches(
    ok: bool,
    seen: &KramUnpackStats,
    expected: &OutputExpected,
) -> bool {
    let ok = ok
        && seen.file_count == expected.files
        && seen.verified_ok == expected.files
        && seen.total_raw_bytes == expected.bytes;
    if !ok {
        fprintf!(
            error_stream(),
            cstr!("Archive verification failed. Output discarded.\n")
        );
    }
    ok
}

pub(crate) unsafe fn kram_output_finish(
    out: *mut KramOutput,
    expected_files: usize,
    expected_bytes: u64,
) -> bool {
    let mut expected: OutputExpected = OutputExpected {
        files: expected_files,
        bytes: expected_bytes,
    };
    kram_output_finish_checked(
        out,
        if expected_files != 0 {
            Some(check_archive)
        } else {
            None
        },
        &raw mut expected as *mut c_void,
    )
}

pub(crate) unsafe fn kram_write_file(path: *mut i8, data: *mut u8, len: usize) -> bool {
    let mut out: KramOutput = unsafe { core::mem::zeroed() };
    let opened = if len > 2 << 20 {
        kram_output_open_sized(&raw mut out, path, len as u64)
    } else {
        kram_output_open(&raw mut out, path)
    };
    if !opened {
        return false;
    }
    if len != 0 && fwrite(data.cast::<c_void>(), 1usize, len, out.fp) != len {
        kram_output_abort(&raw mut out);
        return false;
    }
    kram_output_finish(&raw mut out, 0usize, 0u64)
}

#[cfg(windows)]
pub(crate) unsafe fn kram_cpu_count() -> i32 {
    let mut si: _SYSTEM_INFO = unsafe { core::mem::zeroed() };
    GetSystemInfo(&raw mut si);
    let n: i32 = si.dwNumberOfProcessors as i32;
    if n > 0 {
        n
    } else {
        4
    }
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn kram_cpu_count() -> i32 {
    let n: i64 = sysconf(_SC_NPROCESSORS_ONLN);
    return if n > 0i64 { n as i32 } else { 4 };
}

#[cfg(windows)]
unsafe fn available_memory() -> u64 {
    let mut mem: _MEMORYSTATUSEX = _MEMORYSTATUSEX {
        dwLength: size_of::<_MEMORYSTATUSEX>() as u32,
        ..unsafe { core::mem::zeroed() }
    };
    if GlobalMemoryStatusEx(&raw mut mem) != 0 {
        mem.ullAvailPhys.min(mem.ullAvailPageFile)
    } else {
        0
    }
}

// Linux counts recently read files as used memory, although it can take
// most of that back at once. The page count from sysconf leaves the file
// cache out, so a PC that had been busy for a while looked nearly full.
#[cfg(target_os = "linux")]
unsafe fn available_memory() -> u64 {
    let fp = kram_open_read(cstr!("/proc/meminfo"));
    if !fp.is_null() {
        // The value is in one of the first lines. Kernels before 3.14 lack it.
        let mut text = [0u8; 512];
        let n = fread(text.as_mut_ptr().cast(), 1, text.len(), fp);
        fclose(fp);
        if let Some(bytes) = mem_available(&text[..n]) {
            return bytes;
        }
    }
    let pages: i64 = sysconf(_SC_AVPHYS_PAGES);
    let size: i64 = sysconf(_SC_PAGESIZE);
    if pages > 0i64 && size > 0i64 {
        pages as u64 * size as u64
    } else {
        0
    }
}

#[cfg(any(test, target_os = "linux"))]
fn mem_available(meminfo: &[u8]) -> Option<u64> {
    let name = b"MemAvailable:";
    let start = meminfo.windows(name.len()).position(|w| w == name)? + name.len();
    let mut kib = None;
    for &c in meminfo[start..].iter().skip_while(|&&c| c == b' ') {
        if !c.is_ascii_digit() {
            return kib.map(|n: u64| n * 1024);
        }
        kib = Some(kib.unwrap_or(0) * 10 + u64::from(c - b'0'));
    }
    None
}

// Leave room for other programs, the filesystem cache, and any one entry
// larger than the target. Use a small fallback if the estimate is
// unavailable. A phase can request a lower limit.
fn memory_share_mib(available: u64, divisor: u64, cap_mib: u32) -> u32 {
    let share = (available / (divisor << 20)).max(32);
    share.min(u64::from(cap_mib)) as u32
}

// Sample at the start of each phase and use one eighth of available RAM.
pub(crate) unsafe fn kram_work_mib(cap_mib: u32) -> u32 {
    memory_share_mib(available_memory(), 8, cap_mib)
}

// An eighth of a small PC's free memory leaves most cores without work.
// Packing a .krm reads first and compresses after that. Both count the
// buffers they need, so each can use half of what is left once the data
// that has to stay in memory is loaded.
pub(crate) unsafe fn kram_half_mib(held: u64, cap_mib: u32) -> u32 {
    memory_share_mib(available_memory().saturating_sub(held), 2, cap_mib)
}

// Thread-Safe Real-Time Progress Reporting
type ProgressFn = unsafe extern "C" fn(f64, *mut i8, *mut c_void);

// Set once before starting a job and clear only after all workers join.
static mut s_prog_fn: Option<ProgressFn> = None;
static mut s_prog_ctx: *mut c_void = ptr::null_mut();

pub(crate) unsafe fn kram_progress_set(callback: Option<ProgressFn>, ctx: *mut c_void) {
    s_prog_ctx = ctx;
    s_prog_fn = callback;
}

pub(crate) unsafe fn kram_progress_active() -> bool {
    let callback = s_prog_fn;
    callback.is_some()
}

pub(crate) unsafe fn kram_progress_report(fraction: f64, stage: *mut i8) {
    if let Some(report) = s_prog_fn {
        report(fraction.clamp(0.0, 1.0), stage, s_prog_ctx);
    }
}

pub(crate) unsafe fn kram_prog_span_init(
    sp: *mut KramProgSpan,
    base_frac: f64,
    span_frac: f64,
    total_units: u64,
    stage: *mut i8,
) {
    if sp.is_null() {
        return;
    }
    (*sp).base_frac = base_frac;
    (*sp).span_frac = span_frac;
    (*sp).total_units = total_units;
    (*sp).done_units = 0i64;
    (*sp).stage = stage;
    kram_progress_report(base_frac, stage);
}

pub(crate) unsafe fn kram_prog_span_add(sp: *mut KramProgSpan, delta_units: u64) {
    if sp.is_null() || !kram_progress_active() || delta_units == 0u64 {
        return;
    }
    let done: i64 = _InterlockedExchangeAdd64(&raw mut (*sp).done_units, delta_units as i64)
        + delta_units as i64;
    let fraction = if (*sp).total_units > 0 {
        (done as f64 / (*sp).total_units as f64).clamp(0.0, 1.0)
    } else {
        1.0
    };
    kram_progress_report((*sp).base_frac + (*sp).span_frac * fraction, (*sp).stage);
}

pub(crate) unsafe fn kram_write_archive(
    path: *mut i8,
    data: *mut KramBuf,
    files: usize,
    bytes: u64,
) -> bool {
    let mut out: KramOutput = unsafe { core::mem::zeroed() };
    if !kram_output_open(&raw mut out, path) {
        return false;
    }
    let mut off: usize = 0;
    while off < (*data).len {
        let mut n: usize = (*data).len - off;
        if n > (4 * 1024 * 1024) as usize {
            n = (4 * 1024 * 1024) as usize;
        }
        if fwrite(
            (*data).data.wrapping_add(off) as *mut c_void,
            1usize,
            n,
            out.fp,
        ) != n
        {
            kram_output_abort(&raw mut out);
            return false;
        }
        off += n;
        kram_progress_report(
            0.95f64 + 0.03f64 * off as f64 / (*data).len as f64,
            cstr!("Writing archive..."),
        );
    }
    buf_free(data);
    kram_output_finish(&raw mut out, files, bytes)
}

#[cfg(windows)]
pub(crate) type ReadHandle = *mut c_void;
#[cfg(target_os = "linux")]
pub(crate) type ReadHandle = i32;

#[cfg(windows)]
pub(crate) const INVALID_READ_HANDLE: ReadHandle = -1isize as ReadHandle;
#[cfg(target_os = "linux")]
pub(crate) const INVALID_READ_HANDLE: ReadHandle = -1;

#[cfg(windows)]
#[inline]
pub(crate) fn valid_read_handle(h: ReadHandle) -> bool {
    !h.is_null() && h != INVALID_READ_HANDLE
}

#[cfg(target_os = "linux")]
#[inline]
pub(crate) fn valid_read_handle(h: ReadHandle) -> bool {
    h >= 0
}

#[cfg(windows)]
pub(crate) unsafe fn open_read_handle(path: *mut i8) -> ReadHandle {
    const READ: u32 = 0x8000_0000;
    const SHARE_ALL: u32 = 7;
    const OPEN_EXISTING: u32 = 3;
    const OVERLAPPED: u32 = 0x4000_0000;
    let mut wide: [u16; 4096] = [0; 4096];
    if !kram_wpath(path, &raw mut wide as *mut u16, KRAM_PATH_CAP as usize) {
        return INVALID_READ_HANDLE;
    }
    CreateFileW(
        wide.as_mut_ptr(),
        READ,
        SHARE_ALL,
        ptr::null_mut(),
        OPEN_EXISTING,
        OVERLAPPED,
        ptr::null_mut(),
    )
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn open_read_handle(path: *mut i8) -> ReadHandle {
    libc::open(path, libc::O_RDONLY)
}

#[cfg(windows)]
pub(crate) unsafe fn close_read_handle(h: ReadHandle) {
    if valid_read_handle(h) {
        CloseHandle(h);
    }
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn close_read_handle(h: ReadHandle) {
    if valid_read_handle(h) {
        close(h);
    }
}

pub(crate) unsafe fn kram_file_size(path: *mut i8) -> Option<u64> {
    let fp = kram_open_read(path);
    if fp.is_null() {
        return None;
    }
    let size = if _fseeki64(fp, 0, 2) == 0 {
        let pos = _ftelli64(fp);
        (pos >= 0).then_some(pos as u64)
    } else {
        None
    };
    fclose(fp);
    size
}

#[cfg(windows)]
pub(crate) unsafe fn reopen_for_offsets(fp: *mut _iobuf) -> ReadHandle {
    const READ: u32 = 0x8000_0000;
    const SHARE_ALL: u32 = 7;
    const OVERLAPPED: u32 = 0x4000_0000;
    let original = _get_osfhandle(_fileno(fp)) as *mut c_void;
    ReOpenFile(original, READ, SHARE_ALL, OVERLAPPED)
}

// Reads do not change the buffered file's seek position. Each
// OVERLAPPED has its own signal because other workers share this handle.
#[cfg(windows)]
pub(crate) unsafe fn read_at(handle: ReadHandle, at: u64, data: *mut u8, n: usize) -> bool {
    let Ok(count) = u32::try_from(n) else {
        return false;
    };
    let mut ov: _OVERLAPPED = core::mem::zeroed();
    ov.anon.anon.Offset = at as u32;
    ov.anon.anon.OffsetHigh = (at >> 32) as u32;
    ov.hEvent = CreateEventW(ptr::null_mut(), 1, 0, ptr::null_mut());
    if ov.hEvent.is_null() {
        return false;
    }
    let mut done = 0;
    const IO_PENDING: u32 = 997;
    let ok = (ReadFile(handle, data.cast(), count, ptr::null_mut(), &mut ov) != 0
        || GetLastError() == IO_PENDING)
        && GetOverlappedResult(handle, &mut ov, &mut done, 1) != 0
        && done == count;
    CloseHandle(ov.hEvent);
    ok
}

// The same for writing. Storing fewer bytes than asked is a failure too.
#[cfg(windows)]
pub(crate) unsafe fn write_at(handle: *mut c_void, at: u64, bytes: &[u8]) -> bool {
    let Ok(count) = u32::try_from(bytes.len()) else {
        return false;
    };
    let mut ov: _OVERLAPPED = core::mem::zeroed();
    ov.anon.anon.Offset = at as u32;
    ov.anon.anon.OffsetHigh = (at >> 32) as u32;
    ov.hEvent = CreateEventW(ptr::null_mut(), 1, 0, ptr::null_mut());
    if ov.hEvent.is_null() {
        return false;
    }
    let mut done = 0;
    const IO_PENDING: u32 = 997;
    let data = bytes.as_ptr().cast_mut().cast();
    let ok = noted(
        (WriteFile(handle, data, count, ptr::null_mut(), &mut ov) != 0
            || GetLastError() == IO_PENDING)
            && GetOverlappedResult(handle, &mut ov, &mut done, 1) != 0
            && done == count,
    );
    CloseHandle(ov.hEvent);
    ok
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn read_at(fd: ReadHandle, mut at: u64, mut data: *mut u8, mut n: usize) -> bool {
    while n != 0 {
        let got = pread(fd, data.cast(), n, at as i64);
        if got < 0 && *__errno_location() == libc::EINTR {
            continue;
        }
        if got <= 0 {
            return false;
        }
        at += got as u64;
        data = data.add(got as usize);
        n -= got as usize;
    }
    true
}

#[cfg(all(test, windows))]
mod new_file_tests {
    use super::*;
    use std::{ffi::CString, fs, os::windows::prelude::*, path::Path, path::PathBuf};

    // Three folders for each test: the destination, one that no file belongs in,
    // and one for what is in the way.
    fn folders(name: &str) -> [PathBuf; 3] {
        let top = std::env::temp_dir().join(format!("kram-new-{name}-{}", std::process::id()));
        ["out", "outside", "old"].map(|sub| {
            fs::create_dir_all(top.join(sub)).unwrap();
            top.join(sub)
        })
    }

    fn name(path: &Path) -> CString {
        CString::new(path.to_str().unwrap()).unwrap()
    }

    // Turns this empty folder into a junction, if it is still empty.
    fn link(folder: &Path, target: &Path) -> bool {
        extern "system" {
            fn DeviceIoControl(
                file: *mut c_void,
                code: u32,
                data: *const u16,
                size: u32,
                out: *mut c_void,
                cap: u32,
                got: *mut u32,
                overlapped: *mut c_void,
            ) -> i32;
        }
        const SET_REPARSE_POINT: u32 = 0x900A4;
        let target = format!("\\??\\{}", target.display());
        let target: Vec<u16> = target.encode_utf16().collect();
        let bytes = target.len() as u16 * 2;
        // The tag 0xA0000003, the length, a gap, then where the two names are.
        let mut data = vec![3, 0xA000, bytes + 12, 0, 0, bytes, bytes + 2, 0];
        data.extend(target);
        data.extend([0, 0]);
        let folder = fs::OpenOptions::new()
            .access_mode(0x100) // FILE_WRITE_ATTRIBUTES
            .custom_flags(0x0220_0000) // a folder, and not where it leads
            .open(folder);
        let none = ptr::null_mut();
        folder.is_ok_and(|folder| unsafe {
            DeviceIoControl(
                folder.as_raw_handle().cast(),
                SET_REPARSE_POINT,
                data.as_ptr(),
                data.len() as u32 * 2,
                none,
                0,
                &mut 0,
                none,
            ) != 0
        })
    }

    // Every way that KRAM makes a new file or folder.
    unsafe fn write(way: usize, path: &Path) -> bool {
        let path = name(path);
        let path = path.as_ptr().cast_mut();
        let mut out: KramOutput = core::mem::zeroed();
        match way {
            0 => write_verified_file(path, b"small"),
            1 => {
                kram_output_open(&mut out, path)
                    && fwrite(b"big".as_ptr().cast(), 1, 3, out.fp) == 3
                    && kram_output_finish(&mut out, 0, 0)
            }
            2 => kram_spool_open(&mut out, path) && fclose(out.fp) == 0,
            3 => {
                let mut wide = [0; KRAM_PATH_CAP as usize];
                assert!(output_path(path, &mut wide));
                let file = create_new(&mut wide, 0x4000_0000, 3, false);
                !file.is_null() && CloseHandle(file) != 0
            }
            _ => kram_mkdirs_for_file(path) && kram_mkdir(path),
        }
    }

    #[test]
    fn a_link_on_the_way_gets_no_files() {
        let [out, outside, old] = folders("link");
        fs::create_dir(out.join("link")).unwrap();
        assert!(link(&out.join("link"), &outside));
        for way in 0..5 {
            for (place, fine) in [
                ("", true),
                (&*format!("new{way}/"), true),
                (&*format!("new{way}/two/three/"), true),
                ("link/", false),
                ("link/new/", false),
            ] {
                let path = out.join(format!("{place}{way}"));
                assert_eq!(unsafe { write(way, &path) }, fine, "{place}{way}");
                assert_eq!(path.exists(), fine && way != 2, "{place}{way}");
            }
        }
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
        // A name that is taken keeps its file, and a file is no folder.
        fs::write(out.join("mine"), "mine").unwrap();
        for way in 0..4 {
            assert!(!unsafe { write(way, &out.join("mine")) });
            assert!(!unsafe { write(way, &out.join("mine/x")) });
        }
        assert_eq!(fs::read(out.join("mine")).unwrap(), b"mine");
        // This drive has to take the direct way. The limits stay as they were.
        let long = |n: usize| {
            let text = out.join("x".repeat(n - out.as_os_str().len() - 1));
            let mut wide: Vec<u16> = text.as_os_str().encode_wide().chain([0]).collect();
            let file = unsafe { create_unlinked(wide.as_mut_ptr(), false, 1, 7, true) };
            file.map(|file| !file.is_null() && unsafe { CloseHandle(file) != 0 })
        };
        assert_eq!([long(259), long(260)], [Some(true), None]);
        fs::remove_dir(out.join("link")).unwrap();
        fs::remove_dir_all(old.parent().unwrap()).unwrap();
    }

    // Another program turns the folder into a link and back, all the time.
    #[test]
    fn a_folder_that_becomes_a_link_gets_no_files() {
        let [out, outside, old] = folders("swap");
        let way = out.join("way");
        let done = AtomicBool::new(false);
        let written = std::thread::scope(|threads| {
            threads.spawn(|| {
                let mut linked = 0;
                for i in 0.. {
                    if done.load(Relaxed) {
                        break;
                    }
                    if fs::create_dir(&way).is_err() {
                        _ = fs::rename(&way, old.join(i.to_string()));
                    } else if link(&way, &outside) {
                        linked += 1;
                    }
                }
                assert!(linked > 0);
            });
            let start = std::time::Instant::now();
            let mut written = [0; 5];
            for i in 0.. {
                if start.elapsed().as_millis() >= 700 {
                    break;
                }
                let path = way.join(i.to_string());
                written[i % 5] += usize::from(unsafe { write(i % 5, &path) });
            }
            done.store(true, Relaxed);
            written
        });
        let found = fs::read_dir(&outside).unwrap().count();
        assert_eq!(found, 0, "files outside, {written:?} written");
        assert!(written.iter().all(|&n| n > 0), "{written:?}");
        _ = fs::remove_dir(&way);
        for i in fs::read_dir(&old).unwrap() {
            // A link that was moved here goes, but not what it leads to.
            _ = fs::remove_dir(i.unwrap().path());
        }
        fs::remove_dir_all(old.parent().unwrap()).unwrap();
    }
}

#[cfg(all(test, windows))]
#[test]
fn guarded_output_vanishes_unless_finished() {
    use std::ffi::CString;
    let dir = std::env::temp_dir().join(std::format!("kram-output-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("file.bin");
    let name = CString::new(path.to_str().unwrap()).unwrap();
    let count = || std::fs::read_dir(&dir).unwrap().count();
    // Every new archive is read back like this before it gets its name.
    unsafe extern "C" fn holds(path: *mut i8, text: *mut c_void) -> bool {
        let file = kram_open_read(path);
        assert!(!file.is_null());
        let mut seen = [0i8; 16];
        fread(seen.as_mut_ptr().cast(), 1, 15, file);
        fclose(file);
        strcmp(seen.as_mut_ptr(), text.cast()) == 0
    }
    let start = || unsafe {
        let mut out: KramOutput = core::mem::zeroed();
        let path_arg = name.as_ptr().cast_mut();
        assert!(kram_output_open(&mut out, path_arg));
        assert!(!out.guard.is_null(), "needs a local NTFS drive");
        assert_eq!(fwrite(b"content".as_ptr().cast(), 1, 7, out.fp), 7);
        assert!(!path.exists());
        out
    };
    unsafe {
        // All Windows does for a killed program is to close its handles.
        let out = start();
        assert_eq!(fclose(out.fp), 0);
        assert_eq!(count(), 1);
        assert_ne!(CloseHandle(out.guard), 0);
        assert_eq!(count(), 0);
        kram_output_abort(&mut start());
        assert_eq!(count(), 0);
        // A name that was taken in the meantime keeps its file.
        let mut out = start();
        std::fs::write(&path, "other").unwrap();
        assert!(!kram_output_finish(&mut out, 0, 0));
        assert_eq!(std::fs::read(&path).unwrap(), b"other");
        assert_eq!(count(), 1);
        std::fs::remove_file(&path).unwrap();
        let other = cstr!("other").cast();
        assert!(!kram_output_finish_checked(&mut start(), Some(holds), other));
        assert_eq!(count(), 0);
        let content = cstr!("content").cast();
        assert!(kram_output_finish_checked(&mut start(), Some(holds), content));
        assert_eq!(std::fs::read(&path).unwrap(), b"content");
        assert_eq!(count(), 1);
        std::fs::remove_file(&path).unwrap();
        // Nobody keeps a spool, so it needs no guard.
        let mut spool: KramOutput = core::mem::zeroed();
        assert!(kram_spool_open(&mut spool, name.as_ptr().cast_mut()));
        assert_eq!(count(), 1);
        assert_eq!(fclose(spool.fp), 0);
        assert_eq!(count(), 0);
    }
    std::fs::remove_dir(&dir).unwrap();
}

#[cfg(all(test, windows))]
#[test]
fn one_blocked_file_leaves_the_others_guarded() {
    use std::ffi::CString;
    #[link(name = "advapi32")]
    extern "system" {
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text: *const u16,
            revision: u32,
            descriptor: *mut *mut c_void,
            size: *mut u32,
        ) -> i32;
    }
    let dir = std::env::temp_dir().join(std::format!("kram-blocked-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let c_path = |name: &str| CString::new(dir.join(name).to_str().unwrap()).unwrap();
    unsafe {
        // Nobody can open a file in this folder for writing once it is there.
        let text = wide!("D:(D;OIIO;0x2;;;WD)(A;OICI;FA;;;WD)");
        // SECURITY_ATTRIBUTES: its size, the descriptor, and no inheritance.
        let mut rule = [24usize, 0, 0];
        let descriptor = (&raw mut rule[1]).cast();
        let made = ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text,
            1,
            descriptor,
            ptr::null_mut(),
        );
        assert_ne!(made, 0);
        let mut folder = [0; KRAM_PATH_CAP as usize];
        let name = c_path("blocked").into_raw();
        assert!(kram_wpath(name, folder.as_mut_ptr(), folder.len()));
        assert_ne!(CreateDirectoryW(folder.as_mut_ptr(), rule.as_mut_ptr().cast()), 0);
        drop(CString::from_raw(name));
        for (name, guarded) in [("blocked/file", false), ("file", true)] {
            let path = c_path(name);
            let mut out: KramOutput = core::mem::zeroed();
            assert!(kram_output_open(&mut out, path.as_ptr().cast_mut()));
            assert_eq!(!out.guard.is_null(), guarded, "{name}");
            // Without one it may be on a share. Windows only tells at once that
            // a share is full if the file cannot be read as well.
            let mut byte = 1u8;
            let data = (&raw mut byte).cast();
            assert_eq!(fwrite(data, 1, 1, out.fp), 1);
            assert_eq!(_fseeki64(out.fp, 0, 0), 0);
            assert!(guarded || fread(data, 1, 1, out.fp) == 0);
            kram_output_abort(&mut out);
        }
    }
    // Nothing else is left in either folder.
    std::fs::remove_dir(dir.join("blocked")).unwrap();
    std::fs::remove_dir(&dir).unwrap();
}

#[cfg(all(test, windows))]
#[test]
fn a_failed_write_has_a_plain_reason() {
    for (errors, words) in [
        (&[39, 112][..], "the disk is full"),
        (&[19], "the disk is write protected"),
        (&[5], "no permission to write"),
        (&[206], "the path is too long"),
        (&[267, 4395], "a folder on the way is a link or a file"),
        (&[59, 64, 121, 1231], "the connection to the server was lost"),
        (&[3, 32, 1117], "cannot write (Windows error %u)"),
    ] {
        for &error in errors {
            let reason = unsafe { core::ffi::CStr::from_ptr(write_error_reason(error)) };
            assert_eq!(reason.to_str(), Ok(words), "error {error}");
        }
    }
}

#[cfg(all(test, windows))]
#[test]
fn input_read_rejects_growth_and_truncation() {
    let bytes = include_bytes!("../Cargo.toml");
    let mut file = KramInFile {
        full_path: cstr!("Cargo.toml"),
        ..unsafe { core::mem::zeroed() }
    };
    for len in [0, bytes.len() - 1, bytes.len(), bytes.len() + 1] {
        file.size = len as u64;
        let mut out = KramBuf::EMPTY;
        unsafe {
            assert_eq!(read_input_file(&file, &mut out), len == bytes.len());
            if len == bytes.len() {
                assert_eq!(out.bytes(), bytes);
            } else {
                assert!(out.data.is_null());
            }
            buf_free(&mut out);
        }
    }
}

#[cfg(all(test, windows))]
#[test]
fn only_a_lost_connection_stops_the_queue() {
    let [first, second] = [cstr!("no such file"), cstr!("src")].map(|path| KramInFile {
        full_path: path,
        size: 1,
        ..unsafe { core::mem::zeroed() }
    });
    unsafe {
        // Not found, access denied, not ready, bad sector, in use, locked
        // range, disk error and unplugged drive. Other files may still work.
        let lost = LostInput::default();
        for local in [2, 3, 5, 21, 23, 32, 33, 1117, 1167] {
            SetLastError(local);
            lost.check(&first);
            assert!(lost.file().is_none(), "error {local}");
        }
        // Both ways of opening a file must leave the reason behind.
        for file in [&first, &second] {
            let mut out = KramBuf::EMPTY;
            SetLastError(0);
            assert!(!read_input(file, &mut out));
            assert!(matches!(GetLastError(), 2 | 5));
            SetLastError(0);
            assert!(kram_open_read(file.full_path).is_null());
            assert!(matches!(GetLastError(), 2 | 5));
        }
        for gone in [53, 55, 59, 64, 67, 121, 1222, 1225, 1231, 1232, 1236, 1256] {
            let lost = LostInput::default();
            for file in [&first, &second] {
                SetLastError(gone);
                lost.check(file);
                assert!(ptr::eq(lost.file().unwrap(), &first), "error {gone}");
            }
        }
    }
}

#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
#[inline(never)]
pub(crate) fn find_byte(haystack: &[u8], needle: u8) -> Option<usize> {
    use core::arch::x86_64::*;
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    unsafe {
        if len >= 32 {
            let v = _mm256_set1_epi8(needle as i8);
            let mut i = 0;
            while i + 32 <= len {
                let m = _mm256_movemask_epi8(_mm256_cmpeq_epi8(
                    _mm256_loadu_si256(ptr.add(i).cast()),
                    v,
                )) as u32;
                if m != 0 {
                    return Some(i + m.trailing_zeros() as usize);
                }
                i += 32;
            }
            if i < len {
                let tail = len - 32;
                let m = _mm256_movemask_epi8(_mm256_cmpeq_epi8(
                    _mm256_loadu_si256(ptr.add(tail).cast()),
                    v,
                )) as u32;
                if m != 0 {
                    return Some(tail + m.trailing_zeros() as usize);
                }
            }
            return None;
        }
        if len >= 16 {
            let v = _mm_set1_epi8(needle as i8);
            let m0 = _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_loadu_si128(ptr.cast()), v)) as u32;
            if m0 != 0 {
                return Some(m0.trailing_zeros() as usize);
            }
            let tail = len - 16;
            let m1 =
                _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_loadu_si128(ptr.add(tail).cast()), v)) as u32;
            if m1 != 0 {
                return Some(tail + m1.trailing_zeros() as usize);
            }
            return None;
        }
    }
    let mut i = 0;
    while i < len {
        if unsafe { *ptr.add(i) } == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
#[inline(never)]
pub(crate) fn find_byte(haystack: &[u8], needle: u8) -> Option<usize> {
    use core::arch::x86_64::*;
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    unsafe {
        if len >= 16 {
            let v = _mm_set1_epi8(needle as i8);
            let mut i = 0;
            while i + 16 <= len {
                let m = _mm_movemask_epi8(_mm_cmpeq_epi8(
                    _mm_loadu_si128(ptr.add(i).cast()),
                    v,
                )) as u32;
                if m != 0 {
                    return Some(i + m.trailing_zeros() as usize);
                }
                i += 16;
            }
            if i < len {
                let tail = len - 16;
                let m = _mm_movemask_epi8(_mm_cmpeq_epi8(
                    _mm_loadu_si128(ptr.add(tail).cast()),
                    v,
                )) as u32;
                if m != 0 {
                    return Some(tail + m.trailing_zeros() as usize);
                }
            }
            return None;
        }
    }
    let mut i = 0;
    while i < len {
        if unsafe { *ptr.add(i) } == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(not(target_arch = "x86_64"))]
#[inline]
pub(crate) fn find_byte(haystack: &[u8], needle: u8) -> Option<usize> {
    haystack.iter().position(|&b| b == needle)
}

#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
#[inline(never)]
pub(crate) fn find_byte2(haystack: &[u8], a: u8, b: u8) -> Option<usize> {
    use core::arch::x86_64::*;
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    unsafe {
        if len >= 32 {
            let va = _mm256_set1_epi8(a as i8);
            let vb = _mm256_set1_epi8(b as i8);
            let mut i = 0;
            while i + 32 <= len {
                let x = _mm256_loadu_si256(ptr.add(i).cast());
                let eq = _mm256_or_si256(_mm256_cmpeq_epi8(x, va), _mm256_cmpeq_epi8(x, vb));
                let m = _mm256_movemask_epi8(eq) as u32;
                if m != 0 {
                    return Some(i + m.trailing_zeros() as usize);
                }
                i += 32;
            }
            if i < len {
                let tail = len - 32;
                let x = _mm256_loadu_si256(ptr.add(tail).cast());
                let eq = _mm256_or_si256(_mm256_cmpeq_epi8(x, va), _mm256_cmpeq_epi8(x, vb));
                let m = _mm256_movemask_epi8(eq) as u32;
                if m != 0 {
                    return Some(tail + m.trailing_zeros() as usize);
                }
            }
            return None;
        }
        if len >= 16 {
            let va = _mm_set1_epi8(a as i8);
            let vb = _mm_set1_epi8(b as i8);
            let x0 = _mm_loadu_si128(ptr.cast());
            let m0 = _mm_movemask_epi8(_mm_or_si128(
                _mm_cmpeq_epi8(x0, va),
                _mm_cmpeq_epi8(x0, vb),
            )) as u32;
            if m0 != 0 {
                return Some(m0.trailing_zeros() as usize);
            }
            let tail = len - 16;
            let x1 = _mm_loadu_si128(ptr.add(tail).cast());
            let m1 = _mm_movemask_epi8(_mm_or_si128(
                _mm_cmpeq_epi8(x1, va),
                _mm_cmpeq_epi8(x1, vb),
            )) as u32;
            if m1 != 0 {
                return Some(tail + m1.trailing_zeros() as usize);
            }
            return None;
        }
    }
    let mut i = 0;
    while i < len {
        let ch = unsafe { *ptr.add(i) };
        if ch == a || ch == b {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
#[inline(never)]
pub(crate) fn find_byte2(haystack: &[u8], a: u8, b: u8) -> Option<usize> {
    use core::arch::x86_64::*;
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    unsafe {
        if len >= 16 {
            let va = _mm_set1_epi8(a as i8);
            let vb = _mm_set1_epi8(b as i8);
            let mut i = 0;
            while i + 16 <= len {
                let x = _mm_loadu_si128(ptr.add(i).cast());
                let m = _mm_movemask_epi8(_mm_or_si128(
                    _mm_cmpeq_epi8(x, va),
                    _mm_cmpeq_epi8(x, vb),
                )) as u32;
                if m != 0 {
                    return Some(i + m.trailing_zeros() as usize);
                }
                i += 16;
            }
            if i < len {
                let tail = len - 16;
                let x = _mm_loadu_si128(ptr.add(tail).cast());
                let m = _mm_movemask_epi8(_mm_or_si128(
                    _mm_cmpeq_epi8(x, va),
                    _mm_cmpeq_epi8(x, vb),
                )) as u32;
                if m != 0 {
                    return Some(tail + m.trailing_zeros() as usize);
                }
            }
            return None;
        }
    }
    let mut i = 0;
    while i < len {
        let ch = unsafe { *ptr.add(i) };
        if ch == a || ch == b {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(not(target_arch = "x86_64"))]
#[inline]
pub(crate) fn find_byte2(haystack: &[u8], a: u8, b: u8) -> Option<usize> {
    haystack.iter().position(|&ch| ch == a || ch == b)
}

#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
#[inline(never)]
pub(crate) fn find_byte3(haystack: &[u8], a: u8, b: u8, c: u8) -> Option<usize> {
    use core::arch::x86_64::*;
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    unsafe {
        if len >= 32 {
            let va = _mm256_set1_epi8(a as i8);
            let vb = _mm256_set1_epi8(b as i8);
            let vc = _mm256_set1_epi8(c as i8);
            let mut i = 0;
            while i + 32 <= len {
                let x = _mm256_loadu_si256(ptr.add(i).cast());
                let eq = _mm256_or_si256(
                    _mm256_or_si256(_mm256_cmpeq_epi8(x, va), _mm256_cmpeq_epi8(x, vb)),
                    _mm256_cmpeq_epi8(x, vc),
                );
                let m = _mm256_movemask_epi8(eq) as u32;
                if m != 0 {
                    return Some(i + m.trailing_zeros() as usize);
                }
                i += 32;
            }
            if i < len {
                let tail = len - 32;
                let x = _mm256_loadu_si256(ptr.add(tail).cast());
                let eq = _mm256_or_si256(
                    _mm256_or_si256(_mm256_cmpeq_epi8(x, va), _mm256_cmpeq_epi8(x, vb)),
                    _mm256_cmpeq_epi8(x, vc),
                );
                let m = _mm256_movemask_epi8(eq) as u32;
                if m != 0 {
                    return Some(tail + m.trailing_zeros() as usize);
                }
            }
            return None;
        }
        if len >= 16 {
            let va = _mm_set1_epi8(a as i8);
            let vb = _mm_set1_epi8(b as i8);
            let vc = _mm_set1_epi8(c as i8);
            let x0 = _mm_loadu_si128(ptr.cast());
            let m0 = _mm_movemask_epi8(_mm_or_si128(
                _mm_or_si128(_mm_cmpeq_epi8(x0, va), _mm_cmpeq_epi8(x0, vb)),
                _mm_cmpeq_epi8(x0, vc),
            )) as u32;
            if m0 != 0 {
                return Some(m0.trailing_zeros() as usize);
            }
            let tail = len - 16;
            let x1 = _mm_loadu_si128(ptr.add(tail).cast());
            let m1 = _mm_movemask_epi8(_mm_or_si128(
                _mm_or_si128(_mm_cmpeq_epi8(x1, va), _mm_cmpeq_epi8(x1, vb)),
                _mm_cmpeq_epi8(x1, vc),
            )) as u32;
            if m1 != 0 {
                return Some(tail + m1.trailing_zeros() as usize);
            }
            return None;
        }
    }
    let mut i = 0;
    while i < len {
        let ch = unsafe { *ptr.add(i) };
        if ch == a || ch == b || ch == c {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
#[inline(never)]
pub(crate) fn find_byte3(haystack: &[u8], a: u8, b: u8, c: u8) -> Option<usize> {
    use core::arch::x86_64::*;
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    unsafe {
        if len >= 16 {
            let va = _mm_set1_epi8(a as i8);
            let vb = _mm_set1_epi8(b as i8);
            let vc = _mm_set1_epi8(c as i8);
            let mut i = 0;
            while i + 16 <= len {
                let x = _mm_loadu_si128(ptr.add(i).cast());
                let m = _mm_movemask_epi8(_mm_or_si128(
                    _mm_or_si128(_mm_cmpeq_epi8(x, va), _mm_cmpeq_epi8(x, vb)),
                    _mm_cmpeq_epi8(x, vc),
                )) as u32;
                if m != 0 {
                    return Some(i + m.trailing_zeros() as usize);
                }
                i += 16;
            }
            if i < len {
                let tail = len - 16;
                let x = _mm_loadu_si128(ptr.add(tail).cast());
                let m = _mm_movemask_epi8(_mm_or_si128(
                    _mm_or_si128(_mm_cmpeq_epi8(x, va), _mm_cmpeq_epi8(x, vb)),
                    _mm_cmpeq_epi8(x, vc),
                )) as u32;
                if m != 0 {
                    return Some(tail + m.trailing_zeros() as usize);
                }
            }
            return None;
        }
    }
    let mut i = 0;
    while i < len {
        let ch = unsafe { *ptr.add(i) };
        if ch == a || ch == b || ch == c {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(not(target_arch = "x86_64"))]
#[inline]
pub(crate) fn find_byte3(haystack: &[u8], a: u8, b: u8, c: u8) -> Option<usize> {
    haystack.iter().position(|&ch| ch == a || ch == b || ch == c)
}

#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
#[inline(never)]
pub(crate) fn rfind_byte(haystack: &[u8], needle: u8) -> Option<usize> {
    use core::arch::x86_64::*;
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    unsafe {
        if len >= 32 {
            let v = _mm256_set1_epi8(needle as i8);
            let mut i = len;
            while i >= 32 {
                i -= 32;
                let m = _mm256_movemask_epi8(_mm256_cmpeq_epi8(
                    _mm256_loadu_si256(ptr.add(i).cast()),
                    v,
                )) as u32;
                if m != 0 {
                    return Some(i + (31 - m.leading_zeros() as usize));
                }
            }
            if i > 0 {
                let m = _mm256_movemask_epi8(_mm256_cmpeq_epi8(_mm256_loadu_si256(ptr.cast()), v))
                    as u32;
                if m != 0 {
                    return Some(31 - m.leading_zeros() as usize);
                }
            }
            return None;
        }
        if len >= 16 {
            let v = _mm_set1_epi8(needle as i8);
            let tail = len - 16;
            let m1 =
                _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_loadu_si128(ptr.add(tail).cast()), v)) as u32;
            if m1 != 0 {
                return Some(tail + (31 - m1.leading_zeros() as usize));
            }
            let m0 = _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_loadu_si128(ptr.cast()), v)) as u32;
            if m0 != 0 {
                return Some(31 - m0.leading_zeros() as usize);
            }
            return None;
        }
    }
    let mut i = len;
    while i > 0 {
        i -= 1;
        if unsafe { *ptr.add(i) } == needle {
            return Some(i);
        }
    }
    None
}

#[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
#[inline(never)]
pub(crate) fn rfind_byte(haystack: &[u8], needle: u8) -> Option<usize> {
    use core::arch::x86_64::*;
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    unsafe {
        if len >= 16 {
            let v = _mm_set1_epi8(needle as i8);
            let mut i = len;
            while i >= 16 {
                i -= 16;
                let m = _mm_movemask_epi8(_mm_cmpeq_epi8(
                    _mm_loadu_si128(ptr.add(i).cast()),
                    v,
                )) as u32;
                if m != 0 {
                    return Some(i + (31 - m.leading_zeros() as usize));
                }
            }
            if i > 0 {
                let m = _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_loadu_si128(ptr.cast()), v)) as u32;
                if m != 0 {
                    return Some(31 - m.leading_zeros() as usize);
                }
            }
            return None;
        }
    }
    let mut i = len;
    while i > 0 {
        i -= 1;
        if unsafe { *ptr.add(i) } == needle {
            return Some(i);
        }
    }
    None
}

#[cfg(not(target_arch = "x86_64"))]
#[inline]
pub(crate) fn rfind_byte(haystack: &[u8], needle: u8) -> Option<usize> {
    haystack.iter().rposition(|&b| b == needle)
}

#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
#[inline(never)]
pub(crate) fn count_byte(haystack: &[u8], needle: u8) -> usize {
    use core::arch::x86_64::*;
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    let mut total = 0usize;
    let mut i = 0usize;
    unsafe {
        if len >= 32 {
            let v = _mm256_set1_epi8(needle as i8);
            let zero = _mm256_setzero_si256();
            while i + 32 <= len {
                let mut acc = zero;
                let blocks = ((len - i) / 32).min(255);
                let stop = i + blocks * 32;
                while i + 128 <= stop {
                    let c0 = _mm256_cmpeq_epi8(_mm256_loadu_si256(ptr.add(i).cast()), v);
                    let c1 = _mm256_cmpeq_epi8(_mm256_loadu_si256(ptr.add(i + 32).cast()), v);
                    let c2 = _mm256_cmpeq_epi8(_mm256_loadu_si256(ptr.add(i + 64).cast()), v);
                    let c3 = _mm256_cmpeq_epi8(_mm256_loadu_si256(ptr.add(i + 96).cast()), v);
                    let s01 = _mm256_add_epi8(c0, c1);
                    let s23 = _mm256_add_epi8(c2, c3);
                    acc = _mm256_sub_epi8(acc, _mm256_add_epi8(s01, s23));
                    i += 128;
                }
                while i < stop {
                    let eq = _mm256_cmpeq_epi8(_mm256_loadu_si256(ptr.add(i).cast()), v);
                    acc = _mm256_sub_epi8(acc, eq);
                    i += 32;
                }
                let sad = _mm256_sad_epu8(acc, zero);
                let mut lanes = [0u64; 4];
                _mm256_storeu_si256(lanes.as_mut_ptr().cast(), sad);
                total += (lanes[0] + lanes[1] + lanes[2] + lanes[3]) as usize;
            }
        }
        if i + 16 <= len {
            let v = _mm_set1_epi8(needle as i8);
            let m = _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_loadu_si128(ptr.add(i).cast()), v)) as u32;
            total += m.count_ones() as usize;
            i += 16;
        }
    }
    while i < len {
        total += usize::from(unsafe { *ptr.add(i) } == needle);
        i += 1;
    }
    total
}

#[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
#[inline(never)]
pub(crate) fn count_byte(haystack: &[u8], needle: u8) -> usize {
    use core::arch::x86_64::*;
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    let mut total = 0usize;
    let mut i = 0usize;
    unsafe {
        if len >= 16 {
            let v = _mm_set1_epi8(needle as i8);
            let zero = _mm_setzero_si128();
            while i + 16 <= len {
                let mut acc = zero;
                let blocks = ((len - i) / 16).min(255);
                let stop = i + blocks * 16;
                while i < stop {
                    let eq = _mm_cmpeq_epi8(_mm_loadu_si128(ptr.add(i).cast()), v);
                    acc = _mm_sub_epi8(acc, eq);
                    i += 16;
                }
                let sad = _mm_sad_epu8(acc, zero);
                let mut lanes = [0u64; 2];
                _mm_storeu_si128(lanes.as_mut_ptr().cast(), sad);
                total += (lanes[0] + lanes[1]) as usize;
            }
        }
    }
    while i < len {
        total += usize::from(unsafe { *ptr.add(i) } == needle);
        i += 1;
    }
    total
}

#[cfg(not(target_arch = "x86_64"))]
#[inline]
pub(crate) fn count_byte(haystack: &[u8], needle: u8) -> usize {
    haystack.iter().filter(|&&b| b == needle).count()
}

#[inline]
pub(crate) fn common_prefix_len(a: &[u8], b: &[u8]) -> usize {
    let n = a.len().min(b.len());
    let pa = a.as_ptr();
    let pb = b.as_ptr();
    let mut i = 0usize;
    unsafe {
        #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
        {
            use core::arch::x86_64::*;
            while i + 32 <= n {
                let va = _mm256_loadu_si256(pa.add(i).cast());
                let vb = _mm256_loadu_si256(pb.add(i).cast());
                let m = _mm256_movemask_epi8(_mm256_cmpeq_epi8(va, vb)) as u32;
                if m != u32::MAX {
                    return i + (!m).trailing_zeros() as usize;
                }
                i += 32;
            }
        }
        #[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
        {
            use core::arch::x86_64::*;
            while i + 16 <= n {
                let va = _mm_loadu_si128(pa.add(i).cast());
                let vb = _mm_loadu_si128(pb.add(i).cast());
                let m = _mm_movemask_epi8(_mm_cmpeq_epi8(va, vb)) as u32;
                if m != 0xffff {
                    return i + (!m).trailing_zeros() as usize;
                }
                i += 16;
            }
        }
        kram_match_len(pa, pb, i, n)
    }
}

#[cfg(test)]
mod bit_tests {
    use super::*;
    #[test]
    fn simd_byte_helpers_match_scalar() {
        for len in [0, 1, 2, 7, 15, 16, 17, 31, 32, 33, 47, 48, 63, 64, 65, 95, 96, 129, 257] {
            let mut buf = alloc::vec![b'.'; len];
            assert_eq!(find_byte(&buf, b'\n'), None);
            assert_eq!(find_byte2(&buf, b'\n', b','), None);
            assert_eq!(find_byte3(&buf, b'\n', b',', b'"'), None);
            assert_eq!(rfind_byte(&buf, b'\n'), None);
            assert_eq!(count_byte(&buf, b'\n'), 0);
            for pos in [0, len / 3, len / 2, len.saturating_sub(1)] {
                if pos < len {
                    buf[pos] = b'\n';
                    assert_eq!(find_byte(&buf, b'\n'), buf.iter().position(|&b| b == b'\n'));
                    assert_eq!(
                        find_byte2(&buf, b',', b'\n'),
                        buf.iter().position(|&b| b == b',' || b == b'\n')
                    );
                    assert_eq!(
                        find_byte3(&buf, b'"', b',', b'\n'),
                        buf.iter().position(|&b| b == b'"' || b == b',' || b == b'\n')
                    );
                    assert_eq!(rfind_byte(&buf, b'\n'), buf.iter().rposition(|&b| b == b'\n'));
                    assert_eq!(count_byte(&buf, b'\n'), buf.iter().filter(|&&b| b == b'\n').count());
                    buf[pos] = b'.';
                }
            }
            if len >= 3 {
                buf[len - 1] = b'"';
                buf[len / 2] = b',';
                assert_eq!(find_byte3(&buf, b'\n', b',', b'"'), Some(len / 2));
                assert_eq!(find_byte2(&buf, b'\n', b'"'), Some(len - 1));
            }
            let mut other = buf.clone();
            assert_eq!(common_prefix_len(&buf, &other), len);
            if len > 0 {
                for diff_at in [0, 1, 7, 15, 16, 31, 32, len - 1] {
                    if diff_at < len {
                        other[diff_at] ^= 1;
                        assert_eq!(common_prefix_len(&buf, &other), diff_at);
                        other[diff_at] ^= 1;
                    }
                }
            }
        }
        // Cross the 255 * 32 = 8160-byte AVX2 batch boundary with all-matching bytes.
        for len in [8159, 8160, 8161, 8192, 17000] {
            let all = alloc::vec![b'\n'; len];
            assert_eq!(count_byte(&all, b'\n'), len);
            let mut sparse = alloc::vec![b'x'; len];
            for i in (0..len).step_by(37) {
                sparse[i] = b'\n';
            }
            assert_eq!(
                count_byte(&sparse, b'\n'),
                sparse.iter().filter(|&&b| b == b'\n').count()
            );
        }
    }

    #[test]
    fn memory_budgets_stay_within_what_is_free() {
        assert_eq!(memory_share_mib(1000 << 20, 2, 1024), 500);
        assert_eq!(memory_share_mib(1000 << 20, 8, 1024), 125);
        // A large PC reaches the same limit either way.
        assert_eq!(memory_share_mib(8 << 30, 2, 1024), 1024);
        assert_eq!(memory_share_mib(8 << 30, 8, 1024), 1024);
        assert_eq!(memory_share_mib(0, 2, 1024), 32);
        // Files that fill the free memory leave only the smallest budget.
        assert_eq!(unsafe { kram_half_mib(u64::MAX, 1024) }, 32);
    }

    #[test]
    fn linux_file_cache_counts_as_available_memory() {
        let text = b"MemTotal:       16259840 kB\nMemFree:          412340 kB\n\
            MemAvailable:   11873216 kB\nBuffers:          310404 kB\n";
        assert_eq!(mem_available(text), Some(11_873_216 * 1024));
        // Never trust a missing or incomplete value.
        assert_eq!(mem_available(&text[..56]), None);
        assert_eq!(mem_available(&text[..76]), None);
        assert_eq!(mem_available(b"MemAvailable:   kB\n"), None);
    }

    #[test]
    fn encoded_prefix_matches_at_each_capacity() {
        // Cross a word boundary at all offsets and finish on a partial byte.
        fn write(b: &mut alloc::vec::Vec<u8>, limit: usize) {
            let mut w = BitWriter::bounded(b, limit);
            for bits in 0..=32 {
                w.put(0x5feb_909a, bits);
            }
            w.put(0x15, 5);
            assert_eq!(w.finish(), 5);
        }
        let mut full = alloc::vec::Vec::new();
        write(&mut full, usize::MAX);
        assert_eq!(full.len(), 67);
        for limit in 0..=full.len() + 4 {
            for cap in [0, 1, 3, 8, 63, 80] {
                let mut b = alloc::vec::Vec::with_capacity(cap);
                write(&mut b, limit);
                assert_eq!(b, full[..limit.min(full.len())]);
                assert!(b.capacity() <= cap.max(limit));
            }
        }
    }
}
