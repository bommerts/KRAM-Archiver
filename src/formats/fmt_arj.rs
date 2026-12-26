use crate::*;
use alloc::vec::Vec;
const ARJ_DDICSIZ: usize = 26624;
const ARJ_M1_RING: usize = 32768;
const ARJ_M1_MASK: usize = 32767;
const ARJ_M1_BLK_CAP: usize = 16384;
const ARJ_M4_WIN: usize = 15872;
const ARJ_M4_RING: usize = 16384;
const ARJ_M4_MASK: usize = 16383;
const ARJ_HASH_BITS: i32 = 15;
const ARJ_MAXMATCH: usize = 256;
const KRAM_MAX_FILES: u32 = 500000;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ArjPackWork {
    pub(crate) comp: KramBuf,
    pub(crate) raw_size: u32,
    pub(crate) crc: u32,
    pub(crate) method: u8,
    pub(crate) ok: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ArjPackCtx {
    pub(crate) list: *mut KramInList,
    pub(crate) mode: i32,
    pub(crate) span: *mut KramProgSpan,
    pub(crate) fp: *mut _iobuf,
    pub(crate) hdr_buf: KramBuf,
    pub(crate) archive_size: u64,
    pub(crate) total_raw: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ArjEntry {
    pub(crate) name: *mut i8,
    pub(crate) method: u8,
    pub(crate) flags: u8,
    pub(crate) file_type: u8,
    pub(crate) comp_size: u32,
    pub(crate) orig_size: u32,
    pub(crate) crc32: u32,
    pub(crate) data_offset: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ArjReader {
    pub(crate) input: KramInput,
    pub(crate) entries: *mut ArjEntry,
    pub(crate) count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ArjUnpackCtx {
    pub(crate) input: *mut KramInput,
    pub(crate) entries: *mut ArjEntry,
    pub(crate) out_dir: *mut i8,
    pub(crate) ok: *mut bool,
}

// The largest offset encoded by the distance alphabet is 65,536.
// Keep that much history even for encoders using a wider search than
// the 26 KiB dictionary used by our own compressor.
const HISTORY: usize = 1 << 16;
const READ_SIZE: usize = 1 << 16;

struct ArjBits {
    input: *mut KramInput,
    offset: usize,
    left: usize,
    storage: Vec<u8>,
    ptr: *const u8,
    pos: usize,
    end: usize,
    bits: u64,
    count: u32,
    pad_bits: usize,
    overread: bool,
}

impl ArjBits {
    // Borrow the immutable prefetched archive slice when the whole entry
    // is already cached; otherwise stream through one uninitialized 64 KiB buffer.
    unsafe fn new(input: *mut KramInput, entry: &ArjEntry) -> Option<Self> {
        let offset = entry.data_offset;
        let left = entry.comp_size as usize;
        if left == 0 {
            return Some(Self {
                input,
                offset,
                left: 0,
                storage: Vec::new(),
                ptr: core::ptr::NonNull::<u8>::dangling().as_ptr().cast_const(),
                pos: 0,
                end: 0,
                bits: 0,
                count: 0,
                pad_bits: 0,
                overread: false,
            });
        }
        if !input.is_null() {
            let source = &*input;
            if offset >= source.first && left <= source.end.saturating_sub(offset) {
                return Some(Self {
                    input,
                    offset,
                    left: 0,
                    storage: Vec::new(),
                    ptr: source.cache.add(offset - source.first),
                    pos: 0,
                    end: left,
                    bits: 0,
                    count: 0,
                    pad_bits: 0,
                    overread: false,
                });
            }
        }
        let mut storage = Vec::new();
        storage.try_reserve_exact(left.min(READ_SIZE)).ok()?;
        Some(Self {
            input,
            offset,
            left,
            storage,
            ptr: core::ptr::NonNull::<u8>::dangling().as_ptr().cast_const(),
            pos: 0,
            end: 0,
            bits: 0,
            count: 0,
            pad_bits: 0,
            overread: false,
        })
    }

    #[cfg(test)]
    fn from_slice(src: &[u8]) -> Self {
        Self {
            input: ptr::null_mut(),
            offset: 0,
            left: 0,
            storage: Vec::new(),
            ptr: src.as_ptr(),
            pos: 0,
            end: src.len(),
            bits: 0,
            count: 0,
            pad_bits: 0,
            overread: false,
        }
    }

    #[cold]
    #[inline(never)]
    fn refill_slow(&mut self) -> Option<u32> {
        if self.pos == self.end && self.left > 0 {
            let n = self.left.min(READ_SIZE);
            let dst = self.storage.as_mut_ptr();
            if !unsafe { kram_input_read(self.input, self.offset, dst.cast(), n) } {
                self.overread = true;
                return None;
            }
            self.ptr = dst;
            self.pos = 0;
            self.end = n;
            self.offset += n;
            self.left -= n;
            if self.end >= 4 {
                let w = unsafe { rd_u32be(self.ptr) };
                self.pos = 4;
                self.bits = (self.bits << 32) | u64::from(w);
                self.count += 32;
                return Some((self.bits >> (self.count - 32)) as u32);
            }
        }
        if self.overread || self.pad_bits > self.count as usize {
            self.overread = true;
            return None;
        }
        let rem = self.end - self.pos;
        let mut w = 0u32;
        unsafe {
            if rem >= 1 {
                w |= u32::from(*self.ptr.add(self.pos)) << 24;
            }
            if rem >= 2 {
                w |= u32::from(*self.ptr.add(self.pos + 1)) << 16;
            }
            if rem >= 3 {
                w |= u32::from(*self.ptr.add(self.pos + 2)) << 8;
            }
        }
        self.pos = self.end;
        self.pad_bits += (4 - rem) * 8;
        self.bits = (self.bits << 32) | u64::from(w);
        self.count += 32;
        Some((self.bits >> (self.count - 32)) as u32)
    }

    #[inline]
    fn peek32(&mut self) -> Option<u32> {
        if self.count < 32 {
            if self.pos + 4 <= self.end {
                let w = unsafe { rd_u32be(self.ptr.add(self.pos)) };
                self.pos += 4;
                self.bits = (self.bits << 32) | u64::from(w);
                self.count += 32;
            } else {
                return self.refill_slow();
            }
        }
        Some((self.bits >> (self.count - 32)) as u32)
    }

    #[inline]
    fn get(&mut self, n: u32) -> Option<usize> {
        let value = self.peek32()? >> (32 - n);
        self.count -= n;
        Some(value as usize)
    }

    #[inline]
    fn eof_ok(&self) -> bool {
        !self.overread && (self.count as usize) >= self.pad_bits
    }

    // In Method 4 the leading one bits select the binary suffix
    // width. At the maximum width there is no zero terminator.
    #[inline]
    fn variable(&mut self, bits: u32, min: u32, max: u32) -> usize {
        let prefix = bits.leading_ones().min(max - min);
        let width = min + prefix;
        let used = (prefix + 1).min(max - min) + width;
        self.count -= used;
        let value = (bits >> (32 - used)) & ((1 << width) - 1);
        ((1u32 << width) - (1 << min) + value) as usize
    }
}

fn arj_table_header(
    constant: &mut Option<u16>,
    bits: &mut ArjBits,
    symbols: usize,
    width: u32,
) -> Option<usize> {
    let n = bits.get(width)?;
    *constant = None;
    if n == 0 {
        let symbol = bits.get(width)?;
        if symbol >= symbols {
            return None;
        }
        *constant = Some(symbol as u16);
    }
    (n <= symbols).then_some(n)
}

struct ArjSmallTable {
    tree: core::mem::MaybeUninit<KramHuffDecSmall>,
    constant: Option<u16>,
    init: bool,
}

impl ArjSmallTable {
    #[inline]
    fn new() -> Self {
        Self {
            tree: core::mem::MaybeUninit::uninit(),
            constant: None,
            init: false,
        }
    }

    #[inline]
    fn decode(&self, bits: &mut ArjBits) -> Option<usize> {
        if let Some(symbol) = self.constant {
            return Some(usize::from(symbol));
        }
        let prefix = (bits.peek32()? >> 16) as u16;
        let (symbol, width) = unsafe { self.tree.assume_init_ref() }.lookup(prefix)?;
        bits.count -= width;
        Some(usize::from(symbol))
    }

    fn read_lengths(&mut self, bits: &mut ArjBits, symbols: usize, special: bool) -> Option<()> {
        let n = arj_table_header(&mut self.constant, bits, symbols, 5)?;
        if n == 0 {
            return Some(());
        }
        let mut lengths = [0u8; 19];
        let mut i = 0;
        while i < n {
            let mut len = bits.get(3)?;
            if len == 7 {
                while bits.get(1)? != 0 {
                    len += 1;
                    if len > 16 {
                        return None;
                    }
                }
            }
            lengths[i] = len as u8;
            i += 1;
            if special && i == 3 {
                i += bits.get(2)?;
            }
        }
        let ok = if self.init {
            unsafe { self.tree.assume_init_mut() }.build(&lengths[..symbols], 16)
        } else {
            KramHuffDecSmall::build_uninit(&mut self.tree, &lengths[..symbols], 16)
        };
        if ok {
            self.init = true;
            Some(())
        } else {
            None
        }
    }
}

struct ArjTable {
    tree: core::mem::MaybeUninit<KramHuffDec>,
    constant: Option<u16>,
    init: bool,
}

impl ArjTable {
    #[inline]
    fn new() -> Self {
        Self {
            tree: core::mem::MaybeUninit::uninit(),
            constant: None,
            init: false,
        }
    }

    fn read_symbols(&mut self, bits: &mut ArjBits, pt: &ArjSmallTable) -> Option<()> {
        let n = arj_table_header(&mut self.constant, bits, 510, 9)?;
        if n == 0 {
            return Some(());
        }
        let mut lengths = [0u8; 510];
        let mut i = 0;
        while i < n {
            match pt.decode(bits)? {
                0 => i += 1,
                1 => i += bits.get(4)? + 3,
                2 => i += bits.get(9)? + 20,
                c => {
                    lengths[i] = (c - 2) as u8;
                    i += 1;
                }
            }
        }
        let ok = if self.init {
            unsafe { self.tree.assume_init_mut() }.build(&lengths, 16)
        } else {
            KramHuffDec::build_uninit(&mut self.tree, &lengths, 16)
        };
        if ok {
            self.init = true;
            Some(())
        } else {
            None
        }
    }
}

#[inline]
unsafe fn arj_copy_match(dst: *mut u8, out_pos: usize, dist: usize, length: usize) {
    let src = dst.add(out_pos - dist);
    let out = dst.add(out_pos);
    if dist >= 8 {
        // Safe even when 8 <= dist < length because each 8-byte read stays at
        // least 8 bytes behind the write cursor.
        let mut i = 0usize;
        while i + 8 <= length {
            let w = src.add(i).cast::<u64>().read_unaligned();
            out.add(i).cast::<u64>().write_unaligned(w);
            i += 8;
        }
        while i < length {
            *out.add(i) = *src.add(i);
            i += 1;
        }
    } else if dist == 1 {
        let b = *src;
        let fill = u64::from(b).wrapping_mul(0x0101_0101_0101_0101);
        let mut i = 0usize;
        while i + 8 <= length {
            out.add(i).cast::<u64>().write_unaligned(fill);
            i += 8;
        }
        while i < length {
            *out.add(i) = b;
            i += 1;
        }
    } else {
        for i in 0..length {
            *out.add(i) = *src.add(i);
        }
    }
}

// Decode directly into an exact-sized contiguous buffer (used for previews,
// Windows buffered small files, and entries <= 64 KiB that never wrap).
unsafe fn arj_decode_contiguous(
    input: &mut ArjBits,
    method: u8,
    size: usize,
) -> Option<(Vec<u8>, u32)> {
    if size == 0 {
        return Some((Vec::new(), 0));
    }
    let mut data = Vec::<u8>::new();
    data.try_reserve_exact(size).ok()?;
    let dst = data.as_mut_ptr();
    let mut out_pos = 0usize;
    if method == 4 {
        while out_pos < size {
            let bits = input.peek32()?;
            let rem = size - out_pos;
            // Each literal is a zero flag and eight data bits.
            // Three consecutive literals fit in one 32-bit peek.
            if bits & 0x8040_2000 == 0 && rem >= 3 {
                input.count -= 27;
                *dst.add(out_pos) = (bits >> 23) as u8;
                *dst.add(out_pos + 1) = (bits >> 14) as u8;
                *dst.add(out_pos + 2) = (bits >> 5) as u8;
                out_pos += 3;
            } else if bits >> 31 == 0 {
                input.count -= 9;
                *dst.add(out_pos) = (bits >> 23) as u8;
                out_pos += 1;
            } else {
                let n = input.variable(bits, 0, 7);
                let off_bits = input.peek32()?;
                let dist = input.variable(off_bits, 9, 13) + 1;
                let mlen = n + 2;
                if dist > out_pos || mlen > rem {
                    return None;
                }
                arj_copy_match(dst, out_pos, dist, mlen);
                out_pos += mlen;
            }
        }
    } else {
        let mut pt = ArjSmallTable::new();
        let mut c_tab = ArjTable::new();
        let mut p_tab = ArjSmallTable::new();
        let mut block = 0usize;
        while out_pos < size {
            if block == 0 {
                block = input.get(16)?;
                if block == 0 {
                    return None;
                }
                pt.read_lengths(input, 19, true)?;
                c_tab.read_symbols(input, &pt)?;
                p_tab.read_lengths(input, 17, false)?;
                if !input.eof_ok() {
                    return None;
                }
            }
            block -= 1;
            let rem = size - out_pos;
            // Both codes fit in a single 32-bit lookahead.
            let symbol = if let Some(value) = c_tab.constant {
                usize::from(value)
            } else {
                let tree = c_tab.tree.assume_init_ref();
                let bits = input.peek32()?;
                let (first, width) = tree.lookup((bits >> 16) as u16)?;
                input.count -= width;
                if first < 256 && rem >= 2 && block != 0 {
                    *dst.add(out_pos) = first as u8;
                    out_pos += 1;
                    block -= 1;
                    let (second, w2) = tree.lookup(((bits << width) >> 16) as u16)?;
                    input.count -= w2;
                    usize::from(second)
                } else {
                    usize::from(first)
                }
            };
            if symbol < 256 {
                *dst.add(out_pos) = symbol as u8;
                out_pos += 1;
            } else {
                // A distance needs at most 16 code bits and 15 extra bits.
                let bits = input.peek32()?;
                let (slot, width) = if let Some(sym) = p_tab.constant {
                    (sym, 0)
                } else {
                    p_tab.tree.assume_init_ref().lookup((bits >> 16) as u16)?
                };
                input.count -= width;
                let slot = usize::from(slot);
                let offset = if slot < 2 {
                    slot
                } else {
                    let eb = slot as u32 - 1;
                    input.count -= eb;
                    (1 << eb) + ((bits << width) >> (32 - eb)) as usize
                };
                let dist = offset + 1;
                let mlen = symbol - 253;
                if dist > out_pos || mlen > size - out_pos {
                    return None;
                }
                arj_copy_match(dst, out_pos, dist, mlen);
                out_pos += mlen;
            }
        }
    }
    if !input.eof_ok() {
        return None;
    }
    data.set_len(size);
    let crc = kram_crc32(data.as_mut_ptr(), data.len());
    Some((data, crc))
}

#[cold]
#[inline(never)]
unsafe fn arj_flush_ring(win: *mut u8, len: usize, crc: u32, file: *mut _iobuf) -> Option<u32> {
    let crc = kram_crc32_update(crc, win, len);
    if !file.is_null() && fwrite(win.cast(), 1, len, file) != len {
        return None;
    }
    Some(crc)
}

#[inline]
unsafe fn arj_ring_copy_match(
    win: *mut u8,
    wpos: &mut usize,
    total: &mut usize,
    dist: usize,
    mlen: usize,
    crc: &mut u32,
    file: *mut _iobuf,
) -> Option<()> {
    let wp = *wpos;
    let sp = wp.wrapping_sub(dist) & (HISTORY - 1);
    if wp + mlen <= HISTORY && sp + mlen <= HISTORY && (wp >= sp + 8 || sp >= wp + mlen) {
        let src = win.add(sp);
        let dst = win.add(wp);
        let mut i = 0usize;
        while i + 8 <= mlen {
            let w = src.add(i).cast::<u64>().read_unaligned();
            dst.add(i).cast::<u64>().write_unaligned(w);
            i += 8;
        }
        while i < mlen {
            *dst.add(i) = *src.add(i);
            i += 1;
        }
        let next_wp = wp + mlen;
        *total += mlen;
        if next_wp == HISTORY {
            *crc = arj_flush_ring(win, HISTORY, *crc, file)?;
            *wpos = 0;
        } else {
            *wpos = next_wp;
        }
        return Some(());
    }
    if dist == 1 && wp + mlen <= HISTORY {
        let b = *win.add(sp);
        let fill = u64::from(b).wrapping_mul(0x0101_0101_0101_0101);
        let dst = win.add(wp);
        let mut i = 0usize;
        while i + 8 <= mlen {
            dst.add(i).cast::<u64>().write_unaligned(fill);
            i += 8;
        }
        while i < mlen {
            *dst.add(i) = b;
            i += 1;
        }
        let next_wp = wp + mlen;
        *total += mlen;
        if next_wp == HISTORY {
            *crc = arj_flush_ring(win, HISTORY, *crc, file)?;
            *wpos = 0;
        } else {
            *wpos = next_wp;
        }
        return Some(());
    }
    let mut cur = wp;
    for _ in 0..mlen {
        *win.add(cur) = *win.add(cur.wrapping_sub(dist) & (HISTORY - 1));
        cur += 1;
        *total += 1;
        if cur == HISTORY {
            *crc = arj_flush_ring(win, HISTORY, *crc, file)?;
            cur = 0;
        }
    }
    *wpos = cur;
    Some(())
}

// Streaming 64 KiB circular ring decoder for large-file verify and extract.
// Zero memmove on wrap: flush CRC32 + optional fwrite when wpos hits 65536.
unsafe fn arj_decode_ring(
    input: &mut ArjBits,
    method: u8,
    size: usize,
    file: *mut _iobuf,
) -> Option<u32> {
    if size == 0 {
        return Some(0);
    }
    let mut win_buf = Vec::<u8>::new();
    win_buf.try_reserve_exact(HISTORY).ok()?;
    let win = win_buf.as_mut_ptr();
    let mut crc = 0u32;
    let mut total = 0usize;
    let mut wpos = 0usize;
    if method == 4 {
        while total < size {
            let bits = input.peek32()?;
            let rem = size - total;
            if bits & 0x8040_2000 == 0 && rem >= 3 && wpos + 3 <= HISTORY {
                input.count -= 27;
                *win.add(wpos) = (bits >> 23) as u8;
                *win.add(wpos + 1) = (bits >> 14) as u8;
                *win.add(wpos + 2) = (bits >> 5) as u8;
                wpos += 3;
                total += 3;
                if wpos == HISTORY {
                    crc = arj_flush_ring(win, HISTORY, crc, file)?;
                    wpos = 0;
                }
            } else if bits >> 31 == 0 {
                input.count -= 9;
                *win.add(wpos) = (bits >> 23) as u8;
                wpos += 1;
                total += 1;
                if wpos == HISTORY {
                    crc = arj_flush_ring(win, HISTORY, crc, file)?;
                    wpos = 0;
                }
            } else {
                let n = input.variable(bits, 0, 7);
                let off_bits = input.peek32()?;
                let dist = input.variable(off_bits, 9, 13) + 1;
                let mlen = n + 2;
                if dist > total || mlen > rem {
                    return None;
                }
                arj_ring_copy_match(win, &mut wpos, &mut total, dist, mlen, &mut crc, file)?;
            }
        }
    } else {
        let mut pt = ArjSmallTable::new();
        let mut c_tab = ArjTable::new();
        let mut p_tab = ArjSmallTable::new();
        let mut block = 0usize;
        while total < size {
            if block == 0 {
                block = input.get(16)?;
                if block == 0 {
                    return None;
                }
                pt.read_lengths(input, 19, true)?;
                c_tab.read_symbols(input, &pt)?;
                p_tab.read_lengths(input, 17, false)?;
                if !input.eof_ok() {
                    return None;
                }
            }
            block -= 1;
            let rem = size - total;
            let symbol = if let Some(value) = c_tab.constant {
                usize::from(value)
            } else {
                let tree = c_tab.tree.assume_init_ref();
                let bits = input.peek32()?;
                let (first, width) = tree.lookup((bits >> 16) as u16)?;
                input.count -= width;
                if first < 256 && rem >= 2 && block != 0 && wpos + 1 < HISTORY {
                    *win.add(wpos) = first as u8;
                    wpos += 1;
                    total += 1;
                    block -= 1;
                    let (second, w2) = tree.lookup(((bits << width) >> 16) as u16)?;
                    input.count -= w2;
                    usize::from(second)
                } else {
                    usize::from(first)
                }
            };
            if symbol < 256 {
                *win.add(wpos) = symbol as u8;
                wpos += 1;
                total += 1;
                if wpos == HISTORY {
                    crc = arj_flush_ring(win, HISTORY, crc, file)?;
                    wpos = 0;
                }
            } else {
                let bits = input.peek32()?;
                let (slot, width) = if let Some(sym) = p_tab.constant {
                    (sym, 0)
                } else {
                    p_tab.tree.assume_init_ref().lookup((bits >> 16) as u16)?
                };
                input.count -= width;
                let slot = usize::from(slot);
                let offset = if slot < 2 {
                    slot
                } else {
                    let eb = slot as u32 - 1;
                    input.count -= eb;
                    (1 << eb) + ((bits << width) >> (32 - eb)) as usize
                };
                let dist = offset + 1;
                let mlen = symbol - 253;
                if dist > total || mlen > size - total {
                    return None;
                }
                arj_ring_copy_match(win, &mut wpos, &mut total, dist, mlen, &mut crc, file)?;
            }
        }
    }
    if !input.eof_ok() {
        return None;
    }
    if wpos > 0 {
        crc = arj_flush_ring(win, wpos, crc, file)?;
    }
    Some(crc)
}

#[inline(always)]
unsafe fn arj_hash3(p: *mut u8) -> u32 {
    let v: u32 = u32::from(rd_u16le(p)) | (u32::from(*p.add(2)) << 16);
    (v.wrapping_mul(2_654_435_761) >> (32 - ARJ_HASH_BITS)) & ((1u32 << 15) - 1u32)
}

// ARJ Method 4 Encoder (Fastest LZSS, max window 15872, max match 256)
#[inline]
fn arj_m4_encode_len(bw: &mut BitWriter<'_>, val: u32) {
    // val in 1..=254; literals are written directly as 9 bits (0 + byte).
    let width = 31 - (val + 1).leading_zeros();
    let plus = (1u32 << width) - 1;
    let rem = val - plus;
    if width < 7 {
        let code = (plus << (width + 1)) | rem;
        bw.put(code, width * 2 + 1);
    } else {
        bw.put((127u32 << 7) | rem, 14);
    }
}

#[inline]
fn arj_m4_encode_ptr(bw: &mut BitWriter<'_>, offset: u32) {
    // offset in 0..=15871
    if offset < 512 {
        bw.put(offset, 10);
    } else if offset < 1536 {
        bw.put((2u32 << 10) | (offset - 512), 12);
    } else if offset < 3584 {
        bw.put((6u32 << 11) | (offset - 1536), 14);
    } else if offset < 7680 {
        bw.put((14u32 << 12) | (offset - 3584), 16);
    } else {
        bw.put((15u32 << 13) | (offset - 7680), 17);
    }
}

unsafe fn arj_compress_m4(
    src: *mut u8,
    len: usize,
    bytes: &mut Vec<u8>,
    span: *mut KramProgSpan,
) -> bool {
    let max_chain: i32 = 16;
    let prev_len = if len <= ARJ_M4_WIN {
        len
    } else {
        ARJ_M4_RING
    };
    // Each chain link is written before its position becomes a head.
    let head: *mut i32 =
        malloc(((1usize << 15) + prev_len) * size_of::<i32>()).cast::<i32>();
    if head.is_null() {
        return false;
    }
    let prev: *mut i32 = head.add(1usize << 15);
    for i in 0..(1usize << 15) {
        *head.add(i) = -1;
    }
    let mut bw = BitWriter::bounded(bytes, len);
    let mut pos: usize = 0;
    let mut last_rep: usize = 0;
    while pos < len {
        let mut best_len: usize = 0;
        let mut best_dist: usize = 0;
        if pos + 3usize <= len {
            let b = src.add(pos);
            let h = arj_hash3(b) as usize;
            let old_head = *head.add(h);
            let mut cur = old_head;
            let max_l = (len - pos).min(ARJ_MAXMATCH);
            let b01 = rd_u16le(b);
            let b2 = *b.add(2);
            let mut tail_b = *b;
            let mut steps = 0;
            while cur >= 0 && steps < max_chain {
                steps += 1;
                let cur_u = cur as usize;
                let dist = pos - cur_u;
                if dist > ARJ_M4_WIN {
                    break;
                }
                let a = src.add(cur_u);
                if *a.add(best_len) == tail_b && rd_u16le(a) == b01 && *a.add(2) == b2 {
                    let ml = kram_match_len(a, b, 3usize, max_l);
                    if ml > best_len {
                        best_len = ml;
                        best_dist = dist;
                        if ml == max_l {
                            break;
                        }
                        tail_b = *b.add(best_len);
                    }
                }
                cur = *prev.add(cur_u & ARJ_M4_MASK);
            }
            *prev.add(pos & ARJ_M4_MASK) = old_head;
            *head.add(h) = pos as i32;
        }
        if best_len >= 3usize {
            arj_m4_encode_len(&mut bw, (best_len - 2) as u32);
            arj_m4_encode_ptr(&mut bw, (best_dist - 1) as u32);
            let mut k: usize = 1;
            while k < best_len && pos + k + 3usize <= len {
                let pk = pos + k;
                let h = arj_hash3(src.add(pk)) as usize;
                *prev.add(pk & ARJ_M4_MASK) = *head.add(h);
                *head.add(h) = pk as i32;
                k += 1;
            }
            pos += best_len;
        } else {
            bw.put(u32::from(*src.add(pos)), 9);
            pos += 1usize;
        }
        if bw.full() {
            break;
        }
        if !span.is_null() && pos - last_rep >= 131072 {
            kram_prog_span_add(span, (pos - last_rep) as u64);
            last_rep = pos;
        }
    }
    if !span.is_null() && len > last_rep {
        kram_prog_span_add(span, (len - last_rep) as u64);
    }
    bw.finish();
    free(head.cast::<c_void>());
    true
}

#[inline]
fn arj_offset_psym(offset: u32) -> usize {
    if offset < 2 {
        offset as usize
    } else {
        (32 - offset.leading_zeros()) as usize
    }
}

fn arj_write_pt_len(
    bw: &mut BitWriter<'_>,
    lens: &[u8],
    nn: usize,
    nbit: u32,
    i_special: usize,
    const_sym: i32,
) {
    if const_sym >= 0 {
        bw.put(0, nbit);
        bw.put(const_sym as u32, nbit);
        return;
    }
    let mut n = nn;
    while n > 0 && lens[n - 1] == 0 {
        n -= 1;
    }
    bw.put(n as u32, nbit);
    let mut i = 0usize;
    while i < n {
        let c = u32::from(lens[i]);
        i += 1;
        if c < 7 {
            bw.put(c, 3);
        } else {
            let ones = c - 7;
            let code = ((1u32 << (ones + 3)) - 1) << 1;
            bw.put(code, ones + 4);
        }
        if i == i_special {
            let mut z = 0u32;
            while z < 3 && i < n && lens[i] == 0 {
                z += 1;
                i += 1;
            }
            bw.put(z, 2);
        }
    }
}

fn arj_emit_m1_block(bw: &mut BitWriter<'_>, toks: &[u32]) {
    let mut c_freq = [0u32; 510];
    let mut p_freq = [0u32; 17];
    for &tok in toks {
        let s = (tok & 0xffff) as usize;
        c_freq[s] += 1;
        if s >= 256 {
            let ps = arj_offset_psym(tok >> 16);
            p_freq[ps] += 1;
        }
    }
    let mut c_active = 0u32;
    let mut c_only = -1i32;
    for (i, &f) in c_freq.iter().enumerate() {
        if f != 0 {
            c_active += 1;
            c_only = i as i32;
        }
    }
    let mut p_active = 0u32;
    let mut p_only = -1i32;
    for (i, &f) in p_freq.iter().enumerate() {
        if f != 0 {
            p_active += 1;
            p_only = i as i32;
        }
    }
    let mut c_len = [0u8; 510];
    let mut c_code = [0u32; 510];
    let mut p_len = [0u8; 17];
    let mut p_code = [0u32; 17];
    let c_const = if c_active <= 1 { c_only.max(0) } else { -1 };
    let p_const = if p_active <= 1 { p_only.max(0) } else { -1 };
    if c_const < 0 {
        kram_huff_build_lengths(&c_freq, 16, &mut c_len, false);
        kram_huff_build_codes(&c_len, 16, &mut c_code);
    }
    if p_const < 0 {
        kram_huff_build_lengths(&p_freq, 16, &mut p_len, false);
        kram_huff_build_codes(&p_len, 16, &mut p_code);
    }
    // Block size (16 bits)
    bw.put(toks.len() as u32, 16);
    // Encode pt_len + c_len
    if c_const >= 0 {
        // Empty dummy pt_len (const 0) + const c_len
        arj_write_pt_len(bw, &[], 19, 5, 3, 0);
        bw.put(0, 9);
        bw.put(c_const as u32, 9);
    } else {
        let mut cn = 510usize;
        while cn > 0 && c_len[cn - 1] == 0 {
            cn -= 1;
        }
        // RLE-encode c_len[0..cn] into pt tokens
        let mut rle_sym = [0u8; 510];
        let mut rle_ex = [0u16; 510];
        let mut nrle = 0usize;
        let mut pt_freq = [0u32; 19];
        let mut i = 0usize;
        while i < cn {
            if c_len[i] == 0 {
                let mut z = 0usize;
                while i + z < cn && c_len[i + z] == 0 {
                    z += 1;
                }
                let mut rem = z;
                while rem > 0 {
                    if rem >= 20 {
                        let run = rem.min(531);
                        rle_sym[nrle] = 2;
                        rle_ex[nrle] = (run - 20) as u16;
                        nrle += 1;
                        pt_freq[2] += 1;
                        rem -= run;
                    } else if rem >= 3 {
                        let run = rem.min(18);
                        rle_sym[nrle] = 1;
                        rle_ex[nrle] = (run - 3) as u16;
                        nrle += 1;
                        pt_freq[1] += 1;
                        rem -= run;
                    } else {
                        rle_sym[nrle] = 0;
                        rle_ex[nrle] = 0;
                        nrle += 1;
                        pt_freq[0] += 1;
                        rem -= 1;
                    }
                }
                i += z;
            } else {
                let s = c_len[i] + 2;
                i += 1;
                rle_sym[nrle] = s;
                rle_ex[nrle] = 0;
                nrle += 1;
                pt_freq[usize::from(s)] += 1;
            }
        }
        let mut pt_active = 0u32;
        let mut pt_only = -1i32;
        for (k, &f) in pt_freq.iter().enumerate() {
            if f != 0 {
                pt_active += 1;
                pt_only = k as i32;
            }
        }
        let pt_const = if pt_active <= 1 { pt_only.max(0) } else { -1 };
        let mut pt_len = [0u8; 19];
        let mut pt_code = [0u32; 19];
        if pt_const < 0 {
            kram_huff_build_lengths(&pt_freq, 16, &mut pt_len, false);
            kram_huff_build_codes(&pt_len, 16, &mut pt_code);
        }
        arj_write_pt_len(bw, &pt_len, 19, 5, 3, pt_const);
        bw.put(cn as u32, 9);
        for k in 0..nrle {
            let s = usize::from(rle_sym[k]);
            if pt_const < 0 {
                bw.put(pt_code[s], u32::from(pt_len[s]));
            }
            if s == 1 {
                bw.put(u32::from(rle_ex[k]), 4);
            } else if s == 2 {
                bw.put(u32::from(rle_ex[k]), 9);
            }
        }
    }
    // Encode p_len
    arj_write_pt_len(bw, &p_len, 17, 5, usize::MAX, p_const);
    // Emit block tokens
    for &tok in toks {
        let s = (tok & 0xffff) as usize;
        if c_const < 0 {
            bw.put(c_code[s], u32::from(c_len[s]));
        }
        if s >= 256 {
            let off = tok >> 16;
            let ps = arj_offset_psym(off);
            if p_const < 0 {
                bw.put(p_code[ps], u32::from(p_len[ps]));
            }
            if ps >= 2 {
                let eb = (ps - 1) as u32;
                let ex = off - (1u32 << eb);
                bw.put(ex, eb);
            }
        }
    }
}

unsafe fn arj_compress_m1(
    src: *mut u8,
    len: usize,
    max_chain: i32,
    bytes: &mut Vec<u8>,
    span: *mut KramProgSpan,
) -> bool {
    let prev_len = if len <= ARJ_DDICSIZ { len } else { ARJ_M1_RING };
    let mut tok_cap = if len >= 131_072 {
        ARJ_M1_BLK_CAP
    } else {
        len.min(4096)
    };
    let head: *mut i32 =
        malloc(((1usize << 15) + prev_len) * size_of::<i32>()).cast::<i32>();
    let mut toks = Vec::<u32>::new();
    if head.is_null() || toks.try_reserve_exact(tok_cap).is_err() {
        free(head.cast::<c_void>());
        return false;
    }
    let prev: *mut i32 = head.add(1usize << 15);
    for i in 0..(1usize << 15) {
        *head.add(i) = -1;
    }
    let mut bw = BitWriter::bounded(bytes, len);
    let mut pos: usize = 0;
    let mut last_rep: usize = 0;
    while pos < len {
        let mut best_len: usize = 0;
        let mut best_dist: usize = 0;
        if pos + 3usize <= len {
            let b = src.add(pos);
            let h = arj_hash3(b) as usize;
            let old_head = *head.add(h);
            let mut cur = old_head;
            let max_l = (len - pos).min(ARJ_MAXMATCH);
            let b01 = rd_u16le(b);
            let b2 = *b.add(2);
            let mut tail_b = *b;
            let mut steps = 0;
            while cur >= 0 && steps < max_chain {
                steps += 1;
                let cur_u = cur as usize;
                let dist = pos - cur_u;
                if dist > ARJ_DDICSIZ {
                    break;
                }
                let a = src.add(cur_u);
                if *a.add(best_len) == tail_b && rd_u16le(a) == b01 && *a.add(2) == b2 {
                    let ml = kram_match_len(a, b, 3usize, max_l);
                    if ml > best_len {
                        best_len = ml;
                        best_dist = dist;
                        if ml == max_l {
                            break;
                        }
                        tail_b = *b.add(best_len);
                    }
                }
                cur = *prev.add(cur_u & ARJ_M1_MASK);
            }
            *prev.add(pos & ARJ_M1_MASK) = old_head;
            *head.add(h) = pos as i32;
        }
        if best_len >= 3usize {
            toks.push((((best_dist - 1) as u32) << 16) | ((best_len + 253) as u32));
            let mut k: usize = 1;
            while k < best_len && pos + k + 3usize <= len {
                let pk = pos + k;
                let h = arj_hash3(src.add(pk)) as usize;
                *prev.add(pk & ARJ_M1_MASK) = *head.add(h);
                *head.add(h) = pk as i32;
                k += 1;
            }
            pos += best_len;
        } else {
            toks.push(u32::from(*src.add(pos)));
            pos += 1usize;
        }
        if toks.len() == tok_cap {
            if tok_cap == ARJ_M1_BLK_CAP {
                arj_emit_m1_block(&mut bw, &toks);
                toks.clear();
                if bw.full() {
                    break;
                }
            } else if pos < len {
                let next_cap = (tok_cap * 2).min(ARJ_M1_BLK_CAP);
                if toks.try_reserve_exact(next_cap - toks.len()).is_err() {
                    free(head.cast::<c_void>());
                    return false;
                }
                tok_cap = next_cap;
            }
        }
        if !span.is_null() && pos - last_rep >= 131072usize {
            kram_prog_span_add(span, (pos - last_rep) as u64);
            last_rep = pos;
        }
    }
    if !toks.is_empty() && !bw.full() {
        arj_emit_m1_block(&mut bw, &toks);
    }
    if !span.is_null() && len > last_rep {
        kram_prog_span_add(span, (len - last_rep) as u64);
    }
    bw.finish();
    free(head.cast::<c_void>());
    true
}

unsafe fn arj_write_bytes(
    fp: *mut _iobuf,
    data: *mut c_void,
    len: usize,
    written: *mut u64,
) -> bool {
    if !kram_write_parts(fp, data.cast(), len) {
        return false;
    }
    *written += len as u64;
    true
}

// The main header has file type 2 and no payload. For a member, the
// compression method, lengths and checksum all come from the same job.
unsafe fn arj_write_header(
    out: &mut KramBuf,
    name: *const i8,
    dos_time: u32,
    member: Option<&ArjPackWork>,
) {
    let bytes = core::ffi::CStr::from_ptr(name).to_bytes_with_nul();
    let basename = bytes.iter().rposition(|&b| b == b'/').map_or(0, |i| i + 1) as u16;
    let (method, kind, packed, raw, crc) = match member {
        None => (0, 2, 0, 0, 0),
        Some(file) => (
            file.method,
            0,
            file.comp.len as u32,
            file.raw_size,
            file.crc,
        ),
    };
    let mut header = out.take_vec();
    header.clear();
    // Signature and header length, excluding these first four bytes.
    header.extend_from_slice(&[0x60, 0xea]);
    let len = (30 + bytes.len() + 1) as u16;
    header.extend_from_slice(&len.to_le_bytes());
    header.extend_from_slice(&[30, 11, 1, 2, 16, method, kind, 0]);
    for value in [dos_time, packed, raw, crc] {
        header.extend_from_slice(&value.to_le_bytes());
    }
    header.extend_from_slice(&basename.to_le_bytes());
    header.extend_from_slice(&[0; 4]); // mode and host data
    header.extend_from_slice(bytes);
    header.push(0); // empty comment
    let sum = kram_crc32(header.as_mut_ptr().add(4), header.len() - 4);
    header.extend_from_slice(&sum.to_le_bytes());
    header.extend_from_slice(&[0, 0]); // no extended headers
    *out = KramBuf::from_vec(header);
}

// The bytes stay in the slot until they are compressed.
unsafe extern "C" fn pipe_arj_read(i: usize, slot: *mut c_void, arg: *mut c_void) -> bool {
    let file = &*(*(*arg.cast::<ArjPackCtx>()).list).items.add(i);
    let raw = &mut (*slot.cast::<ArjPackWork>()).comp;
    if !read_input(file, raw) || raw.len > u32::MAX as usize {
        fprintf!(
            error_stream(),
            cstr!("Error compressing file for ARJ: %s\n"),
            file.full_path
        );
        return false;
    }
    true
}

unsafe extern "C" fn pipe_arj_compress(
    _i: usize,
    slot: *mut c_void,
    held_bytes: *mut u64,
    arg: *mut c_void,
) -> bool {
    let ctx: *mut ArjPackCtx = arg.cast::<ArjPackCtx>();
    let w: *mut ArjPackWork = slot.cast::<ArjPackWork>();
    let mut raw = (*w).comp;
    buf_init(&raw mut (*w).comp);
    (*w).raw_size = raw.len as u32;
    (*w).crc = kram_crc32(raw.data, raw.len);
    (*w).method = 0u8;
    if raw.len as u64 >= KRAM_BIG_FILE && kram_looks_packed(raw.bytes(), 15) {
        kram_prog_span_add((*ctx).span, raw.len as u64);
    } else if raw.len > 0usize {
        let initial = raw.len.div_ceil(8).max(64).min(raw.len);
        let mut c = Vec::with_capacity(initial);
        let fast = (*ctx).mode == MODE_FAST;
        let ok = if fast {
            arj_compress_m4(raw.data, raw.len, &mut c, (*ctx).span)
        } else {
            let chain = if (*ctx).mode == MODE_BALANCED {
                32
            } else {
                128
            };
            arj_compress_m1(raw.data, raw.len, chain, &mut c, (*ctx).span)
        };
        if !ok {
            buf_free(&raw mut raw);
            return false;
        }
        if c.len() < raw.len {
            (*w).comp = KramBuf::from_vec(c);
            (*w).method = if fast { 4 } else { 1 };
            buf_free(&raw mut raw);
            kram_prog_span_add((*ctx).span, 4096);
            *held_bytes = (*w).comp.cap as u64;
            (*w).ok = true;
            return true;
        }
    }
    kram_prog_span_add((*ctx).span, 4096u64);
    (*w).comp = raw;
    (*w).method = 0u8;
    *held_bytes = (*w).comp.cap as u64;
    (*w).ok = true;
    true
}

unsafe extern "C" fn pipe_arj_emit(i: usize, slot: *mut c_void, arg: *mut c_void) -> bool {
    let ctx: *mut ArjPackCtx = arg.cast::<ArjPackCtx>();
    let w: *mut ArjPackWork = slot.cast::<ArjPackWork>();
    let item: *mut KramInFile = (*(*ctx).list).items.wrapping_add(i);
    arj_write_header(
        &mut (*ctx).hdr_buf,
        (*item).rel_path,
        (*item).dos_time,
        Some(&*w),
    );
    if !arj_write_bytes(
        (*ctx).fp,
        (*ctx).hdr_buf.data as *mut c_void,
        (*ctx).hdr_buf.len,
        &raw mut (*ctx).archive_size,
    ) || !arj_write_bytes(
        (*ctx).fp,
        (*w).comp.data as *mut c_void,
        (*w).comp.len,
        &raw mut (*ctx).archive_size,
    ) {
        return false;
    }
    (*ctx).total_raw += (*w).raw_size as u64;
    true
}

unsafe extern "C" fn pipe_arj_free(slot: *mut c_void) {
    let w: *mut ArjPackWork = slot.cast::<ArjPackWork>();
    buf_free(&raw mut (*w).comp);
}

pub(crate) unsafe fn arj_arc_pack_list(
    fl_in: *mut KramInList,
    output_path: *mut i8,
    mode: i32,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    let t0: f64 = kram_now_sec();
    if fl_in.is_null() || (*fl_in).count == 0usize {
        return false;
    }
    let mut fl: KramInList = *fl_in;
    let mut out_file: KramOutput = unsafe { core::mem::zeroed() };
    if !kram_output_open(&raw mut out_file, output_path) {
        return false;
    }
    let costs: *mut u64 =
        malloc((fl.count as u64 * size_of::<u64>() as u64) as usize).cast::<u64>();
    if costs.is_null() {
        kram_output_abort(&raw mut out_file);
        return false;
    }
    let mut total_units: u64 = 0;
    {
        let mut i: usize = 0;
        while i < fl.count {
            let sz: u64 = (*fl.items.wrapping_add(i)).size;
            total_units += sz + 4096u64;
            *costs.wrapping_add(i) = sz + (sz >> 1) + (if sz != 0 { 524288u64 } else { 16384u64 });
            i += 1usize;
        }
    }
    let mut span: KramProgSpan = unsafe { core::mem::zeroed() };
    kram_prog_span_init(
        &raw mut span,
        0.02f64,
        0.94f64,
        total_units,
        cstr!("Compressing ARJ entries..."),
    );
    let mut ctx: ArjPackCtx = unsafe { core::mem::zeroed() };
    memset(&raw mut ctx as *mut c_void, 0, size_of::<ArjPackCtx>());
    ctx.list = &raw mut fl;
    ctx.mode = mode;
    ctx.span = &raw mut span;
    ctx.fp = out_file.fp;
    buf_init_cap(&raw mut ctx.hdr_buf, 256usize);
    // Main Archive Header (file_type = 2)
    arj_write_header(
        &mut ctx.hdr_buf,
        kram_get_basename(output_path),
        (*fl.items).dos_time,
        None,
    );
    'fail: {
        if !arj_write_bytes(
            out_file.fp,
            ctx.hdr_buf.data.cast::<c_void>(),
            ctx.hdr_buf.len,
            &raw mut ctx.archive_size,
        ) {
            free(costs.cast::<c_void>());
            break 'fail;
        }
        let ok: bool = kram_ordered_pipeline(
            fl.count,
            total_units,
            size_of::<ArjPackWork>(),
            costs,
            kram_format_budget(192u32),
            SlotOps {
                remote: fl.remote,
                read: pipe_arj_read,
                produce: pipe_arj_compress,
                emit: pipe_arj_emit,
                cleanup: pipe_arj_free,
            },
            &raw mut ctx as *mut c_void,
        );
        free(costs.cast::<c_void>());
        if !ok {
            break 'fail;
        }
        // ARJ End-of-Archive Marker: 0x60 0xEA 0x00 0x00
        let mut eoa: [u8; 4] = [96u8, 234u8, 0u8, 0u8];
        if !arj_write_bytes(
            out_file.fp,
            eoa.as_mut_ptr() as *mut c_void,
            size_of::<[u8; 4]>(),
            &raw mut ctx.archive_size,
        ) {
            break 'fail;
        }
        buf_free(&raw mut ctx.hdr_buf);
        let wrote: bool = kram_output_finish(&raw mut out_file, fl.count, ctx.total_raw);
        let elapsed: f64 = kram_now_sec() - t0;
        if !stats.is_null() {
            (*stats).file_count = fl.count;
            (*stats).total_raw_bytes = ctx.total_raw;
            (*stats).archive_bytes = ctx.archive_size;
            (*stats).dedup_saved_bytes = 0u64;
            (*stats).elapsed_sec = elapsed;
        }
        if wrote {
            kram_progress_report(1.0f64, cstr!("Done"));
        }
        if !quiet && wrote {
            let mb: f64 = ctx.total_raw as f64 / 1048576.0f64;
            let ratio: f64 = if ctx.total_raw != 0 {
                100.0f64 * ctx.archive_size as f64 / ctx.total_raw as f64
            } else {
                0.0f64
            };
            printf!(cstr!("Packed ARJ %zu files (%.2f MB -> %.2f MB, %.2f%%) in %.2fs (%.1f MB/s) -> %s\n"), fl.count, mb, ctx.archive_size as f64 / 1048576.0f64, ratio, elapsed, if elapsed > 0.0f64 { mb / elapsed } else { 0.0f64 }, output_path);
        }
        return wrote;
    }
    buf_free(&raw mut ctx.hdr_buf);
    kram_output_abort(&raw mut out_file);
    false
}

pub(crate) unsafe fn arj_arc_pack(
    input_path: *mut i8,
    output_path: *mut i8,
    mode: i32,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    let mut fl: KramInList = unsafe { core::mem::zeroed() };
    if !kram_collect_inputs(input_path, &raw mut fl) {
        return false;
    }
    let ok: bool = arj_arc_pack_list(&raw mut fl, output_path, mode, stats, quiet);
    kram_in_list_free(&raw mut fl);
    ok
}

unsafe fn arj_close(r: *mut ArjReader) {
    {
        let mut i: usize = 0;
        while i < (*r).count {
            free((*(*r).entries.wrapping_add(i)).name as *mut c_void);
            i += 1usize;
        }
    }
    free((*r).entries as *mut c_void);
    kram_input_close(&raw mut (*r).input);
}

unsafe fn arj_add_entry(
    r: *mut ArjReader,
    cap: *mut usize,
    h: *mut u8,
    name: *mut u8,
    len: usize,
) -> *mut ArjEntry {
    if (*r).count >= KRAM_MAX_FILES as usize {
        return ptr::null_mut::<ArjEntry>();
    }
    if (*r).count == *cap {
        *cap = if *cap != 0 { *cap * 2usize } else { 32usize };
        let more: *mut ArjEntry = realloc(
            (*r).entries as *mut c_void,
            (*cap as u64 * size_of::<ArjEntry>() as u64) as usize,
        )
        .cast::<ArjEntry>();
        if more.is_null() {
            return ptr::null_mut::<ArjEntry>();
        }
        (*r).entries = more;
    }
    let e: *mut ArjEntry = (*r).entries.wrapping_add({
        let before = (*r).count;
        (*r).count += 1;
        before
    });
    memset(e.cast::<c_void>(), 0, size_of::<ArjEntry>());
    (*e).name = malloc(len + 1usize).cast::<i8>();
    if (*e).name.is_null() {
        return ptr::null_mut::<ArjEntry>();
    }
    memcpy(
        (*e).name as *mut c_void,
        name.cast::<c_void>(),
        len + 1usize,
    );
    for k in 0..len {
        if *(*e).name.wrapping_add(k) as i32 == b'\\' as i32 {
            *(*e).name.wrapping_add(k) = b'/' as i32 as i8;
        }
    }
    (*e).file_type = *h.wrapping_add(6);
    if (*e).file_type as i32 != 3 {
        (*e).method = *h.wrapping_add(5);
        (*e).flags = *h.wrapping_add(4);
        (*e).comp_size = rd_u32le(h.wrapping_add(12));
        (*e).orig_size = rd_u32le(h.wrapping_add(16));
        (*e).crc32 = rd_u32le(h.wrapping_add(20));
    }
    e
}

unsafe fn arj_parse_archive(r: *mut ArjReader) -> bool {
    let r#in: *mut KramInput = &raw mut (*r).input;
    // Scan the self-extracting prefix. The candidate's header can extend
    // beyond the scan limit. Its CRC distinguishes it from a false signature.
    let limit: usize = if (*r#in).len > 65536usize {
        65536usize
    } else {
        (*r#in).len
    };
    if limit < 4usize {
        return false;
    }
    let mut prefix: *mut u8 = kram_input_view(r#in, 0usize, limit);
    if prefix.is_null() {
        return false;
    }
    let mut pos: usize = 0;
    'cycle1: while pos + 4usize <= limit {
        'step1: {
            if *prefix.wrapping_add(pos) as i32 != 96
                || *prefix.wrapping_add(pos + 1usize) as i32 != 234
            {
                break 'step1;
            }
            let len: usize = rd_u16le(prefix.wrapping_add(pos).wrapping_add(2)) as usize;
            if !(30usize..=2600usize).contains(&len) || len + 4usize > (*r#in).len - pos - 4usize {
                break 'step1;
            }
            let h: *mut u8 = kram_input_view(r#in, pos + 4usize, len + 4usize);
            if h.is_null() {
                return false;
            }
            if kram_crc32(h, len) == rd_u32le(h.wrapping_add(len)) {
                break 'cycle1;
            }
            prefix = kram_input_view(r#in, 0usize, limit);
            if prefix.is_null() {
                return false;
            }
        }
        pos += 1usize;
    }
    if pos + 4usize > limit {
        return false;
    }
    let mut cap: usize = 0;
    let mut seen_main: bool = false;
    loop {
        let id: *mut u8 = kram_input_view(r#in, pos, 4usize);
        if id.is_null() || *id as i32 != 96 || *id.wrapping_add(1) as i32 != 234 {
            return false;
        }
        let bsz: usize = rd_u16le(id.wrapping_add(2)) as usize;
        pos += 4usize;
        if bsz == 0usize {
            return seen_main;
        }
        if !(30usize..=2600usize).contains(&bsz) {
            return false;
        }
        let h: *mut u8 = kram_input_view(r#in, pos, bsz + 4usize);
        if h.is_null() {
            return false;
        }
        if kram_crc32(h, bsz) != rd_u32le(h.wrapping_add(bsz)) {
            fprintf!(error_stream(), cstr!("Error: ARJ header CRC32 mismatch\n"));
            return false;
        }
        let first_sz: u8 = *h;
        let flags: u8 = *h.wrapping_add(4);
        let file_type: u8 = *h.wrapping_add(6);
        if (first_sz as i32) < 30 || first_sz as usize > bsz {
            return false;
        }
        let name: *mut u8 = h.wrapping_offset(first_sz as i32 as isize);
        let end: *mut u8 = memchr(name.cast::<c_void>(), 0, bsz - first_sz as usize).cast::<u8>();
        if end.is_null() || seen_main && name == end {
            return false;
        }
        let mut payload: usize = 0;
        let mut e: *mut ArjEntry = ptr::null_mut::<ArjEntry>();
        if !seen_main {
            if file_type as i32 != 2 {
                return false;
            }
            seen_main = true;
        } else {
            if flags as i32 & 12 != 0 {
                return false;
            }
            // Incomplete or continued file.
            if (file_type as i32) <= 1 || file_type as i32 == 3 {
                // Copy the name before the next header view invalidates it.
                e = arj_add_entry(r, &raw mut cap, h, name, end.offset_from(name) as usize);
                if e.is_null() {
                    return false;
                }
                payload = (*e).comp_size as usize;
            } else {
                payload = rd_u32le(h.wrapping_add(12)) as usize;
            }
        }
        pos += bsz + 4usize;
        'cycle3: loop {
            let size: *mut u8 = kram_input_view(r#in, pos, 2usize);
            if size.is_null() {
                return false;
            }
            let esz: usize = rd_u16le(size) as usize;
            pos += 2usize;
            if esz == 0 {
                break 'cycle3;
            }
            let ext: *mut u8 = kram_input_view(r#in, pos, esz + 4usize);
            if ext.is_null() || kram_crc32(ext, esz) != rd_u32le(ext.wrapping_add(esz)) {
                return false;
            }
            pos += esz + 4usize;
        }
        if payload > (*r#in).len - pos {
            return false;
        }
        if !e.is_null() {
            (*e).data_offset = pos;
        }
        pos += payload;
    }
}

unsafe fn arj_open(r: *mut ArjReader, path: *mut i8) -> bool {
    memset(r.cast::<c_void>(), 0, size_of::<ArjReader>());
    if !kram_input_open(&raw mut (*r).input, path) {
        fprintf!(
            error_stream(),
            cstr!("Error: cannot read ARJ archive: %s\n"),
            path
        );
        return false;
    }
    if arj_parse_archive(r) {
        return true;
    }
    if !kram_input_report(&raw const (*r).input, cstr!("ARJ"), path) {
        fprintf!(
            error_stream(),
            cstr!("Error: invalid ARJ archive: %s\n"),
            path
        );
    }
    arj_close(r);
    false
}

unsafe fn arj_crc_matches(e: *mut ArjEntry, crc: u32) -> bool {
    if crc == (*e).crc32 {
        return true;
    }
    fprintf!(
        error_stream(),
        cstr!("Error: ARJ CRC32 mismatch on %s (got %08X, exp %08X)\n"),
        (*e).name,
        crc,
        (*e).crc32
    );
    false
}

// Stored entries can be verified and written in one pass, even when a
// single entry is larger than the memory budget for a whole batch.
unsafe fn arj_copy_stored(r#in: *mut KramInput, e: *mut ArjEntry, path: *mut i8) -> bool {
    let mut file: KramOutput = unsafe { core::mem::zeroed() };
    if !path.is_null() && !kram_output_open(&raw mut file, path) {
        return false;
    }
    'fail: {
        let fp = if path.is_null() {
            ptr::null_mut()
        } else {
            file.fp
        };
        let Some(crc) = read_stored(r#in, (*e).data_offset, (*e).orig_size as usize, fp, true)
        else {
            break 'fail;
        };
        if !arj_crc_matches(e, crc) {
            break 'fail;
        }
        return path.is_null() || kram_output_finish(&raw mut file, 0usize, 0u64);
    }
    if !path.is_null() {
        kram_output_abort(&raw mut file);
    }
    false
}

unsafe fn arj_read_entry(
    r#in: *mut KramInput,
    e: *mut ArjEntry,
    dir: *mut i8,
    preview: *mut KramBuf,
) -> bool {
    let mut dst: [i8; 4096] = [0; 4096];
    if !dir.is_null()
        && !kram_safe_out_path(dir, (*e).name, dst.as_mut_ptr(), size_of::<[i8; 4096]>())
    {
        return false;
    }
    if (*e).file_type as i32 == 3 {
        return make_entry_folder(dir, dst.as_mut_ptr());
    }
    if (*e).flags as i32 & 1 != 0 {
        fprintf!(
            error_stream(),
            cstr!("Error: encrypted ARJ entry unsupported: %s\n"),
            (*e).name
        );
        return false;
    }
    if (*e).method as i32 > 4 {
        fprintf!(
            error_stream(),
            cstr!("Error: unsupported ARJ method %u on %s\n"),
            (*e).method as i32,
            (*e).name
        );
        return false;
    }
    let buffered =
        cfg!(windows) && !dir.is_null() && u64::from((*e).orig_size) <= small_entry_limit(dir);
    if (*e).method == 0 {
        if (*e).comp_size != (*e).orig_size {
            return false;
        }
        if preview.is_null() && !buffered {
            return arj_copy_stored(
                r#in,
                e,
                if !dir.is_null() {
                    dst.as_mut_ptr()
                } else {
                    ptr::null_mut::<i8>()
                },
            );
        }
    }
    let size = (*e).orig_size as usize;
    if (*e).method == 0 {
        // Larger stored files are streamed by arj_copy_stored.
        let mut bytes = Vec::<u8>::new();
        if bytes.try_reserve_exact(size).is_err() {
            return false;
        }
        if !kram_input_read(r#in, (*e).data_offset, bytes.as_mut_ptr().cast(), size) {
            return false;
        }
        bytes.set_len(size);
        if !arj_crc_matches(e, kram_crc32(bytes.as_mut_ptr(), bytes.len())) {
            return false;
        }
        if buffered {
            return write_verified(dir, dst.as_mut_ptr(), &bytes);
        }
        *preview = KramBuf::from_vec(bytes);
        return true;
    }
    let mut file: KramOutput = core::mem::zeroed();
    if !dir.is_null() && !buffered && !kram_output_open(&mut file, dst.as_mut_ptr()) {
        return false;
    }
    let need_buf = buffered || !preview.is_null();
    let ok = if let Some(mut bits) = ArjBits::new(r#in, &*e) {
        if need_buf || size <= HISTORY {
            if let Some((data, crc)) = arj_decode_contiguous(&mut bits, (*e).method, size) {
                if arj_crc_matches(e, crc) {
                    if buffered {
                        return write_verified(dir, dst.as_mut_ptr(), &data);
                    } else if !preview.is_null() {
                        *preview = KramBuf::from_vec(data);
                        true
                    } else if !file.fp.is_null() {
                        data.is_empty()
                            || fwrite(data.as_ptr().cast(), 1, data.len(), file.fp) == data.len()
                    } else {
                        true
                    }
                } else {
                    false
                }
            } else {
                fprintf!(
                    error_stream(),
                    cstr!("Error: ARJ decompress failed (method %u) on %s\n"),
                    (*e).method as i32,
                    (*e).name
                );
                false
            }
        } else if let Some(crc) = arj_decode_ring(&mut bits, (*e).method, size, file.fp) {
            arj_crc_matches(e, crc)
        } else {
            // If a write failed, nothing is wrong with the archive.
            if file.fp.is_null() || ferror(file.fp) == 0 {
                fprintf!(
                    error_stream(),
                    cstr!("Error: ARJ decompress failed (method %u) on %s\n"),
                    (*e).method as i32,
                    (*e).name
                );
            }
            false
        }
    } else {
        false
    };
    if dir.is_null() || buffered {
        return ok;
    }
    if ok {
        return kram_output_finish(&mut file, 0, 0);
    }
    kram_output_abort(&mut file);
    false
}

unsafe extern "C" fn par_arj_unpack(i: usize, arg: *mut c_void) {
    let ctx: *mut ArjUnpackCtx = arg.cast::<ArjUnpackCtx>();
    *(*ctx).ok.wrapping_add(i) = arj_read_entry(
        (*ctx).input,
        (*ctx).entries.wrapping_add(i),
        (*ctx).out_dir,
        ptr::null_mut::<KramBuf>(),
    );
}

pub(crate) unsafe fn arj_arc_unpack(
    archive_path: *mut i8,
    output_dir_or_null: *mut i8,
    stats: *mut KramUnpackStats,
    quiet: bool,
) -> bool {
    let t0: f64 = kram_now_sec();
    let mut r: ArjReader = unsafe { core::mem::zeroed() };
    if !arj_open(&raw mut r, archive_path) {
        return false;
    }
    if !scratch_names(
        output_dir_or_null,
        &mut (0..r.count).map(|i| {
            let e = &*r.entries.add(i);
            (e.name, e.file_type == 3)
        }),
    ) {
        arj_close(&raw mut r);
        return false;
    }
    kram_input_prefetch(&raw mut r.input, r.count);
    let ok: *mut bool = (if r.count != 0 {
        calloc(r.count, size_of::<bool>())
    } else {
        ptr::null_mut::<c_void>()
    })
    .cast::<bool>();
    if r.count != 0 && ok.is_null() {
        arj_close(&raw mut r);
        return false;
    }
    // A reader holds at most 64 KiB of input, a 64 KiB ring buffer, and
    // ~4.8 KiB of Huffman tables. A large file no longer takes the whole budget.
    let limit = (kram_format_budget(8) / (256 * 1024)).clamp(1, 32) as i32;
    let lanes = limit.min(16).min(kram_cpu_count().max(1)) as usize;
    // Only verification can reorder these records in place. Stored files
    // need only a copy and CRC, so give compressed work priority.
    if output_dir_or_null.is_null() && r.count > lanes {
        let entries = core::slice::from_raw_parts_mut(r.entries, r.count);
        heavy_first(entries, lanes, |e| {
            if e.method == 0 {
                e.orig_size as usize / 16
            } else {
                e.comp_size as usize
            }
        });
    }
    let mut ctx = ArjUnpackCtx {
        input: &mut r.input,
        entries: r.entries,
        out_dir: output_dir_or_null,
        ok,
    };
    parallel_entries(
        r.count,
        lanes as i32,
        !output_dir_or_null.is_null(),
        par_arj_unpack,
        ptr::from_mut(&mut ctx).cast(),
    );
    let mut files_total: usize = 0;
    let mut files_ok: usize = 0;
    let mut total_raw: u64 = 0;
    let mut all_ok: bool = true;
    {
        let mut i: usize = 0;
        while i < r.count {
            if !*ok.wrapping_add(i) {
                all_ok = false;
            }
            if (*r.entries.wrapping_add(i)).file_type as i32 != 3 {
                files_total += 1usize;
                total_raw += (*r.entries.wrapping_add(i)).orig_size as u64;
                if *ok.wrapping_add(i) {
                    files_ok += 1usize;
                }
            }
            i += 1usize;
        }
    }
    free(ok.cast::<c_void>());
    if !all_ok {
        kram_input_report(&raw const r.input, cstr!("ARJ"), archive_path);
    }
    arj_close(&raw mut r);
    let elapsed: f64 = kram_now_sec() - t0;
    if !stats.is_null() {
        (*stats).file_count = files_total;
        (*stats).verified_ok = files_ok;
        (*stats).total_raw_bytes = total_raw;
        (*stats).elapsed_sec = elapsed;
    }
    if !quiet {
        let mb: f64 = total_raw as f64 / 1048576.0f64;
        printf!(
            cstr!("%s ARJ %zu/%zu files (%.2f MB) in %.2fs (%.1f MB/s)\n"),
            if !output_dir_or_null.is_null() {
                cstr!("Unpacked")
            } else {
                cstr!("Verified")
            },
            files_ok,
            files_total,
            mb,
            elapsed,
            if elapsed > 0.0f64 {
                mb / elapsed
            } else {
                0.0f64
            }
        );
    }
    all_ok
}

unsafe fn arj_method_name(method: u8, name: *mut i8, cap: usize) {
    if method == 0 {
        snprintf!(name, cap, cstr!("Store"));
    } else if (method as i32) <= 3 {
        snprintf!(name, cap, cstr!("M%u-Huff"), method as i32);
    } else if method as i32 == 4 {
        snprintf!(name, cap, cstr!("M4-Fast"));
    } else {
        snprintf!(name, cap, cstr!("M%u"), method as i32);
    }
}

pub(crate) unsafe fn arj_arc_info(archive_path: *mut i8) -> bool {
    let mut r: ArjReader = unsafe { core::mem::zeroed() };
    if !arj_open(&raw mut r, archive_path) {
        return false;
    }
    let mut total_raw: u64 = 0;
    let mut files: usize = 0;
    {
        let mut i: usize = 0;
        while i < r.count {
            if (*r.entries.wrapping_add(i)).file_type as i32 != 3 {
                files += 1usize;
                total_raw += (*r.entries.wrapping_add(i)).orig_size as u64;
            }
            i += 1usize;
        }
    }
    printf!(
        cstr!("ARJ Archive: %s (%zu files, %.2f MB raw -> %.2f MB archive, %.2f%%)\n"),
        archive_path,
        files,
        total_raw as f64 / 1048576.0f64,
        r.input.len as f64 / 1048576.0f64,
        if total_raw != 0 {
            100.0f64 * r.input.len as f64 / total_raw as f64
        } else {
            0.0f64
        }
    );
    printf!(
        cstr!("  %-8s %12s %12s %8s %8s  %s\n"),
        cstr!("Method"),
        cstr!("Raw Bytes"),
        cstr!("Comp Bytes"),
        cstr!("Ratio"),
        cstr!("CRC32"),
        cstr!("Name")
    );
    {
        let mut i: usize = 0;
        while i < r.count {
            'step2: {
                let e: *mut ArjEntry = r.entries.wrapping_add(i);
                if (*e).file_type as i32 == 3 {
                    break 'step2;
                }
                let mut method: [i8; 16] = [0; 16];
                arj_method_name((*e).method, method.as_mut_ptr(), size_of::<[i8; 16]>());
                printf!(
                    cstr!("  %-8s %12u %12u %7.2f%% %08X  %s\n"),
                    &raw mut method as *mut i8,
                    (*e).orig_size,
                    (*e).comp_size,
                    if (*e).orig_size != 0 {
                        100.0f64 * (*e).comp_size as f64 / (*e).orig_size as f64
                    } else {
                        0.0f64
                    },
                    (*e).crc32,
                    (*e).name
                );
            }
            i += 1usize;
        }
    }
    arj_close(&raw mut r);
    true
}

pub(crate) unsafe fn arj_arc_list(archive_path: *mut i8, out: *mut KramArcListing) -> bool {
    memset(out.cast::<c_void>(), 0, size_of::<KramArcListing>());
    let mut r: ArjReader = unsafe { core::mem::zeroed() };
    if !arj_open(&raw mut r, archive_path) {
        return false;
    }
    if r.count != 0 {
        (*out).entries = calloc(r.count, size_of::<KramListEntry>()).cast::<KramListEntry>();
        if (*out).entries.is_null() {
            arj_close(&raw mut r);
            return false;
        }
    }
    (*out).fmt = ARC_FMT_ARJ;
    snprintf!(
        &raw mut (*out).format_detail as *mut i8,
        size_of::<[i8; 32]>(),
        cstr!("ARJ")
    );
    (*out).archive_bytes = r.input.len as u64;
    (*out).n_entries = r.count;
    {
        let mut i: usize = 0;
        while i < r.count {
            let e: *mut ArjEntry = r.entries.wrapping_add(i);
            let item: *mut KramListEntry = (*out).entries.wrapping_add(i);
            (*item).path = (*e).name;
            (*e).name = ptr::null_mut::<i8>();
            // transfer ownership
            (*item).raw_size = (*e).orig_size as u64;
            (*item).packed_size = (*e).comp_size as u64;
            (*item).checksum = (*e).crc32;
            (*item).is_dir = (*e).file_type as i32 == 3;
            (*item).offset = (*e).data_offset as u64;
            (*item).how = u32::from((*e).method) | u32::from((*e).flags) << 8;
            arj_method_name(
                (*e).method,
                &raw mut (*item).method as *mut i8,
                size_of::<[i8; 24]>(),
            );
            if !(*item).is_dir {
                (*out).total_raw_bytes += (*e).orig_size as u64;
            }
            i += 1usize;
        }
    }
    arj_close(&raw mut r);
    true
}

// Read a listed file of up to 256 MiB without its header.
pub(crate) unsafe fn arj_read_listed(
    input: *mut KramInput,
    item: &KramListEntry,
    out: *mut KramBuf,
) -> bool {
    let mut e = ArjEntry {
        name: item.path,
        method: item.how as u8,
        flags: (item.how >> 8) as u8,
        file_type: 0,
        comp_size: item.packed_size as u32,
        orig_size: item.raw_size as u32,
        crc32: item.checksum,
        data_offset: item.offset as usize,
    };
    e.orig_size <= 256 << 20 && arj_read_entry(input, &raw mut e, ptr::null_mut(), out)
}

pub(crate) unsafe fn arj_arc_extract_one(
    archive_path: *mut i8,
    entry_path: *mut i8,
    out: *mut KramBuf,
) -> bool {
    buf_init(out);
    let mut r: ArjReader = unsafe { core::mem::zeroed() };
    if !arj_open(&raw mut r, archive_path) {
        return false;
    }
    let mut ok: bool = false;
    {
        let mut i: usize = 0;
        'cycle1: while i < r.count {
            'step1: {
                let e: *mut ArjEntry = r.entries.wrapping_add(i);
                if (*e).file_type as i32 == 3
                    || (*e).flags as i32 & 1 != 0
                    || _stricmp((*e).name, entry_path) != 0
                {
                    break 'step1;
                }
                if (*e).orig_size <= 256u32 * 1024u32 * 1024u32 {
                    ok = arj_read_entry(&raw mut r.input, e, ptr::null_mut::<i8>(), out);
                }
                break 'cycle1;
            }
            i += 1usize;
        }
    }
    arj_close(&raw mut r);
    if !ok {
        buf_free(out);
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[inline]
    fn tok(sym: u16, offset: u16) -> u32 {
        (u32::from(offset) << 16) | u32::from(sym)
    }

    // Assemble the reference output one byte at a time, independently of
    // the reader's combined lookups and 64 KiB circular ring buffer.
    fn block(bits: &mut BitWriter<'_>, tokens: &[u32], plain: &mut Vec<u8>) {
        for &token in tokens {
            let sym = (token & 0xffff) as u16;
            let offset = (token >> 16) as usize;
            if sym < 256 {
                plain.push(sym as u8);
            } else {
                for _ in 0..sym - 253 {
                    plain.push(plain[plain.len() - 1 - offset]);
                }
            }
        }
        arj_emit_m1_block(bits, tokens);
    }

    #[test]
    fn paired_symbols_cross_blocks_and_history_boundary() {
        let mut plain = Vec::new();
        let mut packed = Vec::new();
        let mut bits = BitWriter::new(&mut packed);
        let literals: Vec<u32> = (0..16384)
            .map(|i| tok(((i * 77) % 251) as u16, 0))
            .collect();
        for _ in 0..7 {
            block(&mut bits, &literals, &mut plain);
        }
        block(&mut bits, &literals[..16383], &mut plain);
        assert_eq!(plain.len(), 2 * HISTORY - 1);
        // Decode a literal and a maximum-length, maximum-distance match
        // together just as the ring buffer wraps across 65536.
        block(&mut bits, &[tok(97, 0), tok(509, 65535)], &mut plain);
        let mut matches = Vec::new();
        for bit in 0..=16u16 {
            for n in [3u16, 4, 17, 255, 256] {
                matches.push(tok(bit, 0));
                matches.push(tok(n + 253, ((1u32 << bit) - 1) as u16));
            }
        }
        block(&mut bits, &matches, &mut plain);
        block(&mut bits, &[tok(97, 0); 3], &mut plain);
        block(&mut bits, &literals[..9], &mut plain);
        bits.finish();
        let expected = unsafe { kram_crc32(plain.as_mut_ptr(), plain.len()) };

        let mut input = ArjBits::from_slice(&packed);
        let (decoded, crc) =
            unsafe { arj_decode_contiguous(&mut input, 1, plain.len()).unwrap() };
        assert_eq!(crc, expected);
        assert_eq!(decoded, plain);

        let mut ring_input = ArjBits::from_slice(&packed);
        let ring_crc =
            unsafe { arj_decode_ring(&mut ring_input, 1, plain.len(), ptr::null_mut()).unwrap() };
        assert_eq!(ring_crc, expected);

        // Truncation by 1 byte must be rejected cleanly by pad_bits tracking.
        let mut trunc_input = ArjBits::from_slice(&packed[..packed.len() - 1]);
        assert!(unsafe { arj_decode_ring(&mut trunc_input, 1, plain.len(), ptr::null_mut()) }.is_none());
    }

    #[test]
    fn m1_and_m4_roundtrip_across_window_and_ring_wrap() {
        let n = 75_000usize;
        let mut src = Vec::with_capacity(n);
        for i in 0..n {
            let b = if (i / 17) % 5 == 0 {
                65 + (i % 7)
            } else if i >= 26600 && i < 26700 {
                usize::from(src[i - 26600])
            } else {
                ((i * 31 + (i / 13) * 17) & 63) + 32
            };
            src.push(b as u8);
        }
        let expected = unsafe { kram_crc32(src.as_mut_ptr(), src.len()) };

        let mut m1 = Vec::new();
        assert!(unsafe { arj_compress_m1(src.as_mut_ptr(), src.len(), 32, &mut m1, ptr::null_mut()) });
        assert!(m1.len() < src.len());
        let mut b1 = ArjBits::from_slice(&m1);
        let (out1, crc1) = unsafe { arj_decode_contiguous(&mut b1, 1, src.len()).unwrap() };
        assert_eq!(crc1, expected);
        assert_eq!(out1, src);
        let mut r1 = ArjBits::from_slice(&m1);
        assert_eq!(
            unsafe { arj_decode_ring(&mut r1, 1, src.len(), ptr::null_mut()) },
            Some(expected)
        );

        let mut m4 = Vec::new();
        assert!(unsafe { arj_compress_m4(src.as_mut_ptr(), src.len(), &mut m4, ptr::null_mut()) });
        assert!(m4.len() < src.len());
        let mut b4 = ArjBits::from_slice(&m4);
        let (out4, crc4) = unsafe { arj_decode_contiguous(&mut b4, 4, src.len()).unwrap() };
        assert_eq!(crc4, expected);
        assert_eq!(out4, src);
        let mut r4 = ArjBits::from_slice(&m4);
        assert_eq!(
            unsafe { arj_decode_ring(&mut r4, 4, src.len(), ptr::null_mut()) },
            Some(expected)
        );
    }
}
