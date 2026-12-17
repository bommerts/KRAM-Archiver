use crate::*;
use alloc::{vec, vec::Vec};
const ARJ_DDICSIZ: u32 = 26624;
const ARJ_HASH_BITS: i32 = 15;
const ARJ_MAXMATCH: u32 = 256;
const KRAM_MAX_FILES: u32 = 500000;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ArjTok {
    pub(crate) sym: u16,
    pub(crate) offset: u16,
}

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
    words: Vec<u32>,
    next: usize,
    end: usize,
    bits: u64,
    count: u32,
}

impl ArjBits {
    // The reader borrows the already-open archive for one worker, which
    // joins before the archive is closed or the header window is reused.
    unsafe fn new(input: *mut KramInput, entry: &ArjEntry) -> Self {
        let left = entry.comp_size as usize;
        Self {
            input,
            offset: entry.data_offset,
            left,
            words: vec![0; left.min(READ_SIZE).div_ceil(4)],
            next: 0,
            end: 0,
            bits: 0,
            count: 0,
        }
    }

    #[inline(never)]
    fn refill(&mut self) -> Option<u32> {
        // A 16-bit lookup may need zero padding after the last code.
        if self.left == 0 {
            return Some(0);
        }
        let n = self.left.min(READ_SIZE);
        self.end = n.div_ceil(4);
        self.words[self.end - 1] = 0;
        if !unsafe { kram_input_read(self.input, self.offset, self.words.as_mut_ptr().cast(), n) } {
            return None;
        }
        self.next = 1;
        self.left -= n;
        self.offset += n;
        Some(self.words[0])
    }

    #[inline]
    fn peek32(&mut self) -> Option<u32> {
        if self.count < 32 {
            let word = if self.next < self.end {
                let word = self.words[self.next];
                self.next += 1;
                word
            } else {
                self.refill()?
            };
            self.bits = (self.bits << 32) | u64::from(u32::from_be(word));
            self.count += 32;
        }
        Some((self.bits >> (self.count - 32)) as u32)
    }

    #[inline]
    fn peek(&mut self) -> Option<u16> {
        Some((self.peek32()? >> 16) as u16)
    }
    #[inline]
    fn get(&mut self, n: u32) -> Option<usize> {
        let value = u32::from(self.peek()?) >> (16 - n);
        self.count -= n;
        Some(value as usize)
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

struct ArjTable {
    tree: KramHuffDec,
    constant: Option<u16>,
}

impl ArjTable {
    const EMPTY: Self = Self {
        tree: KramHuffDec::EMPTY,
        constant: None,
    };

    #[inline]
    fn decode(&self, bits: &mut ArjBits) -> Option<usize> {
        if let Some(symbol) = self.constant {
            return Some(usize::from(symbol));
        }
        let (symbol, width) = self.tree.lookup(bits.peek()?)?;
        bits.count -= width;
        Some(usize::from(symbol))
    }

    fn header(&mut self, bits: &mut ArjBits, symbols: usize, width: u32) -> Option<usize> {
        let n = bits.get(width)?;
        self.constant = None;
        if n == 0 {
            let symbol = bits.get(width)?;
            if symbol >= symbols {
                return None;
            }
            self.constant = Some(symbol as u16);
        }
        (n <= symbols).then_some(n)
    }

    fn read_lengths(&mut self, bits: &mut ArjBits, symbols: usize, special: bool) -> Option<()> {
        let n = self.header(bits, symbols, 5)?;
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
        self.tree.build(&lengths[..symbols], 16).then_some(())
    }

    fn read_symbols(&mut self, bits: &mut ArjBits, table: &Self) -> Option<()> {
        let n = self.header(bits, 510, 9)?;
        if n == 0 {
            return Some(());
        }
        let mut lengths = [0u8; 510];
        let mut i = 0;
        while i < n {
            match table.decode(bits)? {
                0 => i += 1,
                1 => i += bits.get(4)? + 3,
                2 => i += bits.get(9)? + 20,
                c => {
                    lengths[i] = (c - 2) as u8;
                    i += 1;
                }
            }
        }
        self.tree.build(&lengths, 16).then_some(())
    }
}

// A match may straddle a flush boundary. Reserve enough for the full
// match and move history only between tokens. Only an explicit preview
// needs to retain the whole result.
struct ArjOutput {
    data: Vec<u8>,
    first: usize,
    remaining: usize,
    crc: u32,
    file: *mut _iobuf,
    preview: bool,
}

impl ArjOutput {
    unsafe fn new(len: usize, file: *mut _iobuf, preview: bool) -> Option<Self> {
        let mut data = Vec::new();
        let limit = if preview {
            len
        } else {
            len.min(2 * HISTORY + ARJ_MAXMATCH as usize)
        };
        data.try_reserve_exact(limit).ok()?;
        Some(Self {
            data,
            first: 0,
            remaining: len,
            crc: 0,
            file,
            preview,
        })
    }

    fn write_pending(&mut self) -> Option<()> {
        let pending = &mut self.data[self.first..];
        if !pending.is_empty() {
            unsafe {
                self.crc = kram_crc32_update(self.crc, pending.as_mut_ptr(), pending.len());
                if !self.file.is_null()
                    && fwrite(
                        pending.as_ptr().cast_mut().cast(),
                        1,
                        pending.len(),
                        self.file,
                    ) != pending.len()
                {
                    return None;
                }
            }
        }
        Some(())
    }

    #[inline(never)]
    fn flush(&mut self) -> Option<()> {
        self.write_pending()?;
        let start = self.data.len() - HISTORY;
        self.data.copy_within(start.., 0);
        self.data.truncate(HISTORY);
        self.first = HISTORY;
        Some(())
    }

    #[inline]
    fn literal(&mut self, b: u8) {
        self.data.push(b);
        self.remaining -= 1;
    }

    #[inline]
    fn repeat(&mut self, distance: usize, n: usize) -> Option<()> {
        let pos = self.data.len();
        if distance > pos || n > self.remaining || distance == 0 {
            return None;
        }
        let start = pos - distance;
        if distance >= n {
            self.data.extend_from_within(start..start + n);
        } else if distance == 1 {
            self.data.resize(pos + n, self.data[start]);
        } else {
            // The newly copied bytes form the next part of the match.
            let mut left = n;
            while left != 0 {
                let width = left.min(self.data.len() - start);
                self.data.extend_from_within(start..start + width);
                left -= width;
            }
        }
        self.remaining -= n;
        Some(())
    }

    fn decode(&mut self, input: &mut ArjBits, method: u8) -> Option<u32> {
        let mut lengths = ArjTable::EMPTY;
        let mut symbols = ArjTable::EMPTY;
        let mut distances = ArjTable::EMPTY;
        let mut block = 0;
        while self.remaining > 0 {
            if !self.preview && self.data.len() >= 2 * HISTORY {
                self.flush()?;
            }
            if method == 4 {
                let bits = input.peek32()?;
                // Each literal is a zero flag and eight data bits.
                // Three consecutive literals fit in one 32-bit peek.
                if bits & 0x8040_2000 == 0 && self.remaining >= 3 {
                    input.count -= 27;
                    self.data.extend_from_slice(&[
                        (bits >> 23) as u8,
                        (bits >> 14) as u8,
                        (bits >> 5) as u8,
                    ]);
                    self.remaining -= 3;
                } else if bits >> 31 == 0 {
                    input.count -= 9;
                    self.literal((bits >> 23) as u8);
                } else {
                    let n = input.variable(bits, 0, 7);
                    let offset = input.peek32()?;
                    self.repeat(input.variable(offset, 9, 13) + 1, n + 2)?;
                }
            } else {
                if block == 0 {
                    block = input.get(16)?;
                    if block == 0 {
                        return None;
                    }
                    lengths.read_lengths(input, 19, true)?;
                    symbols.read_symbols(input, &lengths)?;
                    distances.read_lengths(input, 17, false)?;
                }
                block -= 1;
                // Both codes fit in a single 32-bit lookahead. Only
                // consume the second when there is a second token and room.
                // With the first literal at 2 * HISTORY - 1, even a full
                // second match fits in the extra ARJ_MAXMATCH bytes.
                let symbol = if let Some(value) = symbols.constant {
                    value as usize
                } else {
                    let bits = input.peek32()?;
                    let (first, width) = symbols.tree.lookup((bits >> 16) as u16)?;
                    input.count -= width;
                    if first < 256 && self.remaining >= 2 && block != 0 {
                        self.literal(first as u8);
                        block -= 1;
                        let (second, width) =
                            symbols.tree.lookup(((bits << width) >> 16) as u16)?;
                        input.count -= width;
                        second as usize
                    } else {
                        first as usize
                    }
                };
                if symbol < 256 {
                    self.literal(symbol as u8);
                } else {
                    // A distance needs at most 16 code bits and 15 extra bits.
                    let bits = input.peek32()?;
                    let (slot, width) = if let Some(symbol) = distances.constant {
                        (symbol, 0)
                    } else {
                        distances.tree.lookup((bits >> 16) as u16)?
                    };
                    input.count -= width;
                    let slot = slot as usize;
                    let offset = if slot < 2 {
                        slot
                    } else {
                        input.count -= slot as u32 - 1;
                        (1 << (slot - 1)) + ((bits << width) >> (33 - slot)) as usize
                    };
                    self.repeat(offset + 1, symbol - 253)?;
                }
            }
        }
        self.write_pending()?;
        Some(self.crc)
    }
}

unsafe fn arj_hash3(p: *mut u8) -> u32 {
    let v: u32 = *p as u32 | (*p.wrapping_add(1) as u32) << 8 | (*p.wrapping_add(2) as u32) << 16;
    (v.wrapping_mul(2_654_435_761) >> (32 - ARJ_HASH_BITS)) & ((1u32 << 15) - 1u32)
}

// ARJ Method 4 Encoder (Fastest LZSS, max window 15872, max match 256)
unsafe fn arj_m4_encode_len(bw: &mut BitWriter<'_>, val: u32) {
    // val in 0..254
    let mut plus: u32 = 0;
    let mut pwr: u32 = 1;
    for width in 0u32..7u32 {
        if val < plus + pwr {
            bw.write_code(1, 0u32);
            if width > 0u32 {
                bw.write_code(width as i32, val - plus);
            }
            return;
        }
        bw.write_code(1, 1u32);
        plus += pwr;
        pwr <<= 1u32;
    }
    // width == 7: no trailing 0 bit!
    bw.write_code(7, val - plus);
}

unsafe fn arj_m4_encode_ptr(bw: &mut BitWriter<'_>, offset: u32) {
    // offset in 0..15871
    let mut plus: u32 = 0;
    let mut pwr: u32 = 1u32 << 9;
    for width in 9u32..13u32 {
        if offset < plus + pwr {
            bw.write_code(1, 0u32);
            bw.write_code(width as i32, offset - plus);
            return;
        }
        bw.write_code(1, 1u32);
        plus += pwr;
        pwr <<= 1u32;
    }
    // width == 13: no trailing 0 bit!
    bw.write_code(13, offset - plus);
}

unsafe fn arj_compress_m4(
    src: *mut u8,
    len: usize,
    bytes: &mut Vec<u8>,
    span: *mut KramProgSpan,
) -> bool {
    let max_win: usize = 15872;
    let max_chain: i32 = 16;
    // Each chain link is written before its position becomes a head.
    let head: *mut i32 = malloc(
        (((1u32 << 15) as usize + (if len < max_win { len } else { max_win })) as u64
            * size_of::<i32>() as u64) as usize,
    )
    .cast::<i32>();
    if head.is_null() {
        return false;
    }
    let prev: *mut i32 = head.wrapping_add((1u32 << 15) as usize);
    {
        let mut i: usize = 0;
        while i < (1u32 << 15) as usize {
            *head.wrapping_add(i) = -1;
            i += 1usize;
        }
    }
    let mut bw = BitWriter::bounded(bytes, len);
    let mut pos: usize = 0;
    let mut last_rep: usize = 0;
    while pos < len {
        let mut best_len: usize = 0;
        let mut best_dist: usize = 0;
        if pos + 3usize <= len {
            let h: u32 = arj_hash3(src.wrapping_add(pos));
            let mut cur: i32 = *head.wrapping_add(h as usize);
            let mut max_l: usize = len - pos;
            if max_l > ARJ_MAXMATCH as usize {
                max_l = ARJ_MAXMATCH as usize;
            }
            let mut steps: i32 = 0;
            'cycle3: while cur >= 0
                && ({
                    let before = steps;
                    steps += 1;
                    before
                }) < max_chain
            {
                let dist: usize = pos - cur as usize;
                if dist > max_win {
                    break 'cycle3;
                }
                let a: *mut u8 = src.wrapping_offset(cur as isize);
                let b: *mut u8 = src.wrapping_add(pos);
                if *a.wrapping_add(best_len) as i32 == *b.wrapping_add(best_len) as i32
                    && *a as i32 == *b as i32
                    && *a.wrapping_add(1) as i32 == *b.wrapping_add(1) as i32
                    && *a.wrapping_add(2) as i32 == *b.wrapping_add(2) as i32
                {
                    let ml: usize = kram_match_len(a, b, 3usize, max_l);
                    if ml > best_len {
                        best_len = ml;
                        best_dist = dist;
                        if ml == max_l {
                            break 'cycle3;
                        }
                    }
                }
                cur = *prev.wrapping_add(cur as usize % max_win);
            }
            *prev.wrapping_add(pos % max_win) = *head.wrapping_add(h as usize);
            *head.wrapping_add(h as usize) = pos as i32;
        }
        if best_len >= 3usize {
            arj_m4_encode_len(&mut bw, (best_len - 3usize + 1usize) as u32);
            arj_m4_encode_ptr(&mut bw, (best_dist - 1usize) as u32);
            {
                let mut k: usize = 1;
                while k < best_len && pos + k + 3usize <= len {
                    let h: u32 = arj_hash3(src.wrapping_add(pos).wrapping_add(k));
                    *prev.wrapping_add((pos + k) % max_win) = *head.wrapping_add(h as usize);
                    *head.wrapping_add(h as usize) = (pos + k) as i32;
                    k += 1usize;
                }
            }
            pos += best_len;
        } else {
            arj_m4_encode_len(&mut bw, 0u32);
            bw.write_code(8, *src.wrapping_add(pos) as u32);
            pos += 1usize;
        }
        if pos - last_rep >= 131072 {
            if bw.full() {
                break;
            }
            if !span.is_null() {
                kram_prog_span_add(span, (pos - last_rep) as u64);
            }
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

unsafe fn arj_offset_to_psym(offset: u32, out_ebits: *mut i32, out_extra: *mut u32) -> i32 {
    if offset == 0u32 {
        *out_ebits = 0;
        *out_extra = 0u32;
        return 0;
    }
    if offset == 1u32 {
        *out_ebits = 0;
        *out_extra = 0u32;
        return 1;
    }
    let mut eb: i32 = 0;
    let mut v: u32 = offset;
    while ({
        v >>= 1;
        v
    }) != 0
    {
        eb += 1;
    }
    *out_ebits = eb;
    *out_extra = offset - (1u32 << eb);
    eb + 1
}

unsafe fn arj_write_pt_len(
    bw: &mut BitWriter<'_>,
    lens: *mut u8,
    nn: i32,
    nbit: i32,
    i_special: i32,
    const_sym: i32,
) {
    if const_sym >= 0 {
        bw.write_code(nbit, 0u32);
        bw.write_code(nbit, const_sym as u32);
        return;
    }
    let mut n: i32 = nn;
    while n > 0 && *lens.wrapping_offset((n - 1) as isize) == 0 {
        n -= 1;
    }
    bw.write_code(nbit, n as u32);
    let mut i: i32 = 0;
    while i < n {
        let c: i32 = *lens.wrapping_offset(
            ({
                let before = i;
                i += 1;
                before
            }) as isize,
        ) as i32;
        if c < 7 {
            bw.write_code(3, c as u32);
        } else {
            bw.write_code(3, 7u32);
            {
                let mut k: i32 = 0;
                while k < c - 7 {
                    bw.write_code(1, 1u32);
                    k += 1;
                }
            }
            bw.write_code(1, 0u32);
        }
        if i == i_special {
            let mut z: i32 = 0;
            while z < 3 && i < n && *lens.wrapping_offset(i as isize) == 0 {
                z += 1;
                i += 1;
            }
            bw.write_code(2, z as u32);
        }
    }
}

unsafe fn arj_emit_m1_block(bw: &mut BitWriter<'_>, toks: *mut ArjTok, ntoks: usize) {
    let mut c_freq: [u32; 510] = [0; 510];
    let mut p_freq: [u32; 17] = [0; 17];
    let mut c_active: i32 = 0;
    let mut c_only: i32 = -1;
    let mut p_active: i32 = 0;
    let mut p_only: i32 = -1;
    for i in 0..ntoks {
        *(c_freq.as_mut_ptr()).wrapping_add((*toks.wrapping_add(i)).sym as usize) += 1u32;
        if (*toks.wrapping_add(i)).sym as i32 >= 256 {
            let mut eb: i32 = 0;
            let mut ex: u32 = 0;
            let ps: i32 = arj_offset_to_psym(
                (*toks.wrapping_add(i)).offset as u32,
                &raw mut eb,
                &raw mut ex,
            );
            *(p_freq.as_mut_ptr()).wrapping_offset(ps as isize) += 1u32;
        }
    }
    for i in 0..510usize {
        if *(c_freq.as_mut_ptr()).wrapping_add(i) != 0 {
            c_active += 1;
            c_only = i as i32;
        }
    }
    for i in 0..17usize {
        if *(p_freq.as_mut_ptr()).wrapping_add(i) != 0 {
            p_active += 1;
            p_only = i as i32;
        }
    }
    let mut c_len: [u8; 510] = [0; 510];
    let mut c_code: [u32; 510] = [0; 510];
    let mut p_len: [u8; 17] = [0; 17];
    let mut p_code: [u32; 17] = [0; 17];
    memset(c_len.as_mut_ptr() as *mut c_void, 0, size_of::<[u8; 510]>());
    memset(
        c_code.as_mut_ptr() as *mut c_void,
        0,
        size_of::<[u32; 510]>(),
    );
    memset(p_len.as_mut_ptr() as *mut c_void, 0, size_of::<[u8; 17]>());
    memset(
        p_code.as_mut_ptr() as *mut c_void,
        0,
        size_of::<[u32; 17]>(),
    );
    let c_const: i32 = if c_active <= 1 {
        if c_only >= 0 {
            c_only
        } else {
            0
        }
    } else {
        -1
    };
    let p_const: i32 = if p_active <= 1 {
        if p_only >= 0 {
            p_only
        } else {
            0
        }
    } else {
        -1
    };
    if c_const < 0 {
        kram_huff_build_lengths(c_freq.as_mut_ptr(), 510usize, 16, c_len.as_mut_ptr(), false);
        kram_huff_build_codes(c_len.as_mut_ptr(), 510usize, 16, c_code.as_mut_ptr());
    }
    if p_const < 0 {
        kram_huff_build_lengths(p_freq.as_mut_ptr(), 17usize, 16, p_len.as_mut_ptr(), false);
        kram_huff_build_codes(p_len.as_mut_ptr(), 17usize, 16, p_code.as_mut_ptr());
    }
    // Block size (16 bits)
    bw.write_code(16, ntoks as u32);
    // Encode pt_len + c_len
    if c_const >= 0 {
        // Empty dummy pt_len (const 0) + const c_len
        arj_write_pt_len(bw, ptr::null_mut::<u8>(), 19, 5, 3, 0);
        bw.write_code(9, 0u32);
        bw.write_code(9, c_const as u32);
    } else {
        let mut cn: i32 = 510;
        while cn > 0 && *(&raw mut c_len as *mut u8).wrapping_offset((cn - 1) as isize) == 0 {
            cn -= 1;
        }
        // RLE-encode c_len[0..cn-1] into pt tokens
        let mut rle_sym: [u8; 510] = [0; 510];
        let mut rle_ex: [u16; 510] = [0; 510];
        let mut nrle: usize = 0;
        let mut pt_freq: [u32; 19] = [0; 19];
        let mut i: i32 = 0;
        while i < cn {
            if *(&raw mut c_len as *mut u8).wrapping_offset(i as isize) == 0 {
                let mut z: i32 = 0;
                while i + z < cn
                    && *(&raw mut c_len as *mut u8).wrapping_offset((i + z) as isize) == 0
                {
                    z += 1;
                }
                while z > 0 {
                    if z >= 20 {
                        let run: i32 = if z > 531 { 531 } else { z };
                        *(rle_sym.as_mut_ptr()).wrapping_add(nrle) = 2u8;
                        *(rle_ex.as_mut_ptr()).wrapping_add({
                            let before = nrle;
                            nrle += 1;
                            before
                        }) = (run - 20) as u16;
                        pt_freq[2] += 1u32;
                        z -= run;
                    } else if z >= 3 {
                        let run: i32 = if z > 18 { 18 } else { z };
                        *(rle_sym.as_mut_ptr()).wrapping_add(nrle) = 1u8;
                        *(rle_ex.as_mut_ptr()).wrapping_add({
                            let before = nrle;
                            nrle += 1;
                            before
                        }) = (run - 3) as u16;
                        pt_freq[1] += 1u32;
                        z -= run;
                    } else {
                        *(rle_sym.as_mut_ptr()).wrapping_add(nrle) = 0u8;
                        *(rle_ex.as_mut_ptr()).wrapping_add({
                            let before = nrle;
                            nrle += 1;
                            before
                        }) = 0u16;
                        pt_freq[0] += 1u32;
                        z -= 1;
                    }
                }
                while i < cn && *(&raw mut c_len as *mut u8).wrapping_offset(i as isize) == 0 {
                    i += 1;
                }
            } else {
                let s: u8 = (*(c_len.as_mut_ptr()).wrapping_offset(
                    ({
                        let before = i;
                        i += 1;
                        before
                    }) as isize,
                ) as i32
                    + 2) as u8;
                *(rle_sym.as_mut_ptr()).wrapping_add(nrle) = s;
                *(rle_ex.as_mut_ptr()).wrapping_add({
                    let before = nrle;
                    nrle += 1;
                    before
                }) = 0u16;
                *(pt_freq.as_mut_ptr()).wrapping_add(s as usize) += 1u32;
            }
        }
        let mut pt_active: i32 = 0;
        let mut pt_only: i32 = -1;
        for k in 0..19usize {
            if *(pt_freq.as_mut_ptr()).wrapping_add(k) != 0 {
                pt_active += 1;
                pt_only = k as i32;
            }
        }
        let pt_const: i32 = if pt_active <= 1 {
            if pt_only >= 0 {
                pt_only
            } else {
                0
            }
        } else {
            -1
        };
        let mut pt_len: [u8; 19] = [0; 19];
        let mut pt_code: [u32; 19] = [0; 19];
        memset(pt_len.as_mut_ptr() as *mut c_void, 0, size_of::<[u8; 19]>());
        memset(
            pt_code.as_mut_ptr() as *mut c_void,
            0,
            size_of::<[u32; 19]>(),
        );
        if pt_const < 0 {
            kram_huff_build_lengths(
                pt_freq.as_mut_ptr(),
                19usize,
                16,
                pt_len.as_mut_ptr(),
                false,
            );
            kram_huff_build_codes(pt_len.as_mut_ptr(), 19usize, 16, pt_code.as_mut_ptr());
        }
        arj_write_pt_len(bw, pt_len.as_mut_ptr(), 19, 5, 3, pt_const);
        bw.write_code(9, cn as u32);
        {
            let mut k: usize = 0;
            while k < nrle {
                let s: u8 = *(rle_sym.as_mut_ptr()).wrapping_add(k);
                if pt_const < 0 {
                    bw.write_code(
                        *(pt_len.as_mut_ptr()).wrapping_add(s as usize) as i32,
                        *(pt_code.as_mut_ptr()).wrapping_add(s as usize),
                    );
                }
                if s as i32 == 1 {
                    bw.write_code(4, *(rle_ex.as_mut_ptr()).wrapping_add(k) as u32);
                } else if s as i32 == 2 {
                    bw.write_code(9, *(rle_ex.as_mut_ptr()).wrapping_add(k) as u32);
                }
                k += 1usize;
            }
        }
    }
    // Encode p_len
    arj_write_pt_len(bw, p_len.as_mut_ptr(), 17, 5, -1, p_const);
    // Emit block tokens
    for i in 0..ntoks {
        let s: u16 = (*toks.wrapping_add(i)).sym;
        if c_const < 0 {
            bw.write_code(
                *(c_len.as_mut_ptr()).wrapping_add(s as usize) as i32,
                *(c_code.as_mut_ptr()).wrapping_add(s as usize),
            );
        }
        if s as i32 >= 256 {
            let mut eb: i32 = 0;
            let mut ex: u32 = 0;
            let ps: i32 = arj_offset_to_psym(
                (*toks.wrapping_add(i)).offset as u32,
                &raw mut eb,
                &raw mut ex,
            );
            if p_const < 0 {
                bw.write_code(
                    *(p_len.as_mut_ptr()).wrapping_offset(ps as isize) as i32,
                    *(p_code.as_mut_ptr()).wrapping_offset(ps as isize),
                );
            }
            if eb > 0 {
                bw.write_code(eb, ex);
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
    let max_win: usize = ARJ_DDICSIZ as usize;
    let blk_cap: usize = 16384;
    let head: *mut i32 = malloc(
        (((1u32 << 15) as usize + (if len < max_win { len } else { max_win })) as u64
            * size_of::<i32>() as u64) as usize,
    )
    .cast::<i32>();
    let toks: *mut ArjTok = malloc(
        ((if len < blk_cap { len } else { blk_cap }) as u64 * size_of::<ArjTok>() as u64) as usize,
    )
    .cast::<ArjTok>();
    if head.is_null() || toks.is_null() {
        free(head.cast::<c_void>());
        free(toks.cast::<c_void>());
        return false;
    }
    let prev: *mut i32 = head.wrapping_add((1u32 << 15) as usize);
    {
        let mut i: usize = 0;
        while i < (1u32 << 15) as usize {
            *head.wrapping_add(i) = -1;
            i += 1usize;
        }
    }
    let mut bw = BitWriter::bounded(bytes, len);
    let mut ntoks: usize = 0;
    let mut pos: usize = 0;
    let mut last_rep: usize = 0;
    while pos < len {
        let mut best_len: usize = 0;
        let mut best_dist: usize = 0;
        if pos + 3usize <= len {
            let h: u32 = arj_hash3(src.wrapping_add(pos));
            let mut cur: i32 = *head.wrapping_add(h as usize);
            let mut max_l: usize = len - pos;
            if max_l > ARJ_MAXMATCH as usize {
                max_l = ARJ_MAXMATCH as usize;
            }
            let mut steps: i32 = 0;
            'cycle3: while cur >= 0
                && ({
                    let before = steps;
                    steps += 1;
                    before
                }) < max_chain
            {
                let dist: usize = pos - cur as usize;
                if dist > max_win {
                    break 'cycle3;
                }
                let a: *mut u8 = src.wrapping_offset(cur as isize);
                let b: *mut u8 = src.wrapping_add(pos);
                if *a.wrapping_add(best_len) as i32 == *b.wrapping_add(best_len) as i32
                    && *a as i32 == *b as i32
                    && *a.wrapping_add(1) as i32 == *b.wrapping_add(1) as i32
                    && *a.wrapping_add(2) as i32 == *b.wrapping_add(2) as i32
                {
                    let ml: usize = kram_match_len(a, b, 3usize, max_l);
                    if ml > best_len {
                        best_len = ml;
                        best_dist = dist;
                        if ml == max_l {
                            break 'cycle3;
                        }
                    }
                }
                cur = *prev.wrapping_add(cur as usize % max_win);
            }
            *prev.wrapping_add(pos % max_win) = *head.wrapping_add(h as usize);
            *head.wrapping_add(h as usize) = pos as i32;
        }
        if best_len >= 3usize {
            (*toks.wrapping_add(ntoks)).sym = (best_len + (256u32 - 3u32) as usize) as u16;
            (*toks.wrapping_add(ntoks)).offset = (best_dist - 1usize) as u16;
            ntoks += 1usize;
            {
                let mut k: usize = 1;
                while k < best_len && pos + k + 3usize <= len {
                    let h: u32 = arj_hash3(src.wrapping_add(pos).wrapping_add(k));
                    *prev.wrapping_add((pos + k) % max_win) = *head.wrapping_add(h as usize);
                    *head.wrapping_add(h as usize) = (pos + k) as i32;
                    k += 1usize;
                }
            }
            pos += best_len;
        } else {
            (*toks.wrapping_add(ntoks)).sym = *src.wrapping_add(pos) as u16;
            (*toks.wrapping_add(ntoks)).offset = 0u16;
            ntoks += 1usize;
            pos += 1usize;
        }
        if ntoks == blk_cap {
            arj_emit_m1_block(&mut bw, toks, ntoks);
            ntoks = 0;
            if bw.full() {
                break;
            }
        }
        if !span.is_null() && pos - last_rep >= 131072usize {
            kram_prog_span_add(span, (pos - last_rep) as u64);
            last_rep = pos;
        }
    }
    if ntoks > 0usize {
        arj_emit_m1_block(&mut bw, toks, ntoks);
    }
    if !span.is_null() && len > last_rep {
        kram_prog_span_add(span, (len - last_rep) as u64);
    }
    bw.finish();
    free(toks.cast::<c_void>());
    free(head.cast::<c_void>());
    true
}

unsafe fn arj_write_bytes(
    fp: *mut _iobuf,
    data: *mut c_void,
    len: usize,
    written: *mut u64,
) -> bool {
    if len != 0 && fwrite(data, 1usize, len, fp) != len {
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

unsafe extern "C" fn pipe_arj_compress(
    i: usize,
    slot: *mut c_void,
    held_bytes: *mut u64,
    arg: *mut c_void,
) -> bool {
    let ctx: *mut ArjPackCtx = arg.cast::<ArjPackCtx>();
    let w: *mut ArjPackWork = slot.cast::<ArjPackWork>();
    buf_init(&raw mut (*w).comp);
    let mut raw: KramBuf = unsafe { core::mem::zeroed() };
    buf_init(&raw mut raw);
    if !kram_read_file(
        (*(*(*ctx).list).items.wrapping_add(i)).full_path,
        &raw mut raw,
    ) || raw.len != (*(*(*ctx).list).items.wrapping_add(i)).size as usize
        || raw.len > u32::MAX as usize
    {
        fprintf!(
            error_stream(),
            cstr!("Error compressing file for ARJ: %s\n"),
            (*(*(*ctx).list).items.wrapping_add(i)).full_path
        );
        buf_free(&raw mut raw);
        return false;
    }
    (*w).raw_size = raw.len as u32;
    (*w).crc = kram_crc32(raw.data, raw.len);
    (*w).method = 0u8;
    if raw.len > 0usize {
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
    setvbuf(out_file.fp, ptr::null_mut::<i8>(), 0, 262144usize);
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
    fprintf!(
        error_stream(),
        cstr!("Error: invalid ARJ archive: %s\n"),
        path
    );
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
        return dir.is_null()
            || kram_mkdirs_for_file(&raw mut dst as *mut i8)
                && kram_mkdir(&raw mut dst as *mut i8);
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
    if (*e).method == 0 {
        if (*e).comp_size != (*e).orig_size {
            return false;
        }
        if preview.is_null() {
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
        // Non-preview stores were already streamed by arj_copy_stored.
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
        *preview = KramBuf::from_vec(bytes);
        return true;
    }
    let mut file: KramOutput = core::mem::zeroed();
    if !dir.is_null() && !kram_output_open(&mut file, dst.as_mut_ptr()) {
        return false;
    }
    let mut bits = ArjBits::new(r#in, &*e);
    let result = ArjOutput::new(size, file.fp, !preview.is_null()).and_then(|mut buffer| {
        let crc = buffer.decode(&mut bits, (*e).method)?;
        Some((buffer.data, crc))
    });
    let ok = if let Some((data, crc)) = result {
        if arj_crc_matches(e, crc) {
            if !preview.is_null() {
                *preview = KramBuf::from_vec(data);
            }
            true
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
    };
    if dir.is_null() {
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
    // A reader holds at most 64 KiB of input, 128 KiB plus one
    // match of output, and three Huffman tables. A large file no longer
    // takes the entire worker budget.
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

    // Assemble the reference output one byte at a time, independently of
    // the reader's combined lookups and sliding history.
    fn block(bits: &mut BitWriter<'_>, tokens: &mut [ArjTok], plain: &mut Vec<u8>) {
        for token in &*tokens {
            if token.sym < 256 {
                plain.push(token.sym as u8);
            } else {
                for _ in 0..token.sym - 253 {
                    plain.push(plain[plain.len() - 1 - token.offset as usize]);
                }
            }
        }
        unsafe {
            arj_emit_m1_block(bits, tokens.as_mut_ptr(), tokens.len());
        }
    }

    #[test]
    fn paired_symbols_cross_blocks_and_history_boundary() {
        let mut plain = Vec::new();
        let mut packed = Vec::new();
        let mut bits = BitWriter::new(&mut packed);
        let mut literals: Vec<_> = (0..16384)
            .map(|i| ArjTok {
                sym: ((i * 77) % 251) as u16,
                offset: 0,
            })
            .collect();
        for _ in 0..7 {
            block(&mut bits, &mut literals, &mut plain);
        }
        block(&mut bits, &mut literals[..16383], &mut plain);
        assert_eq!(plain.len(), 2 * HISTORY - 1);
        // Decode a literal and a maximum-length, maximum-distance match
        // together just as the output becomes ready to flush.
        block(
            &mut bits,
            &mut [
                ArjTok { sym: 97, offset: 0 },
                ArjTok {
                    sym: 509,
                    offset: 65535,
                },
            ],
            &mut plain,
        );
        let mut matches = Vec::new();
        for bit in 0..=16 {
            for n in [3, 4, 17, 255, 256] {
                matches.push(ArjTok {
                    sym: bit,
                    offset: 0,
                });
                matches.push(ArjTok {
                    sym: n + 253,
                    offset: ((1u32 << bit) - 1) as u16,
                });
            }
        }
        block(&mut bits, &mut matches, &mut plain);
        block(
            &mut bits,
            &mut [ArjTok { sym: 97, offset: 0 }; 3],
            &mut plain,
        );
        block(&mut bits, &mut literals[..9], &mut plain);
        bits.finish();
        packed.resize(packed.len().next_multiple_of(4), 0);
        let expected = unsafe { kram_crc32(plain.as_mut_ptr(), plain.len()) };
        for preview in [false, true] {
            let mut input = ArjBits {
                input: ptr::null_mut(),
                offset: 0,
                left: 0,
                words: packed
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .copied()
                    .map(u32::from_ne_bytes)
                    .collect(),
                next: 0,
                end: packed.len() / 4,
                bits: 0,
                count: 0,
            };
            let mut out = unsafe { ArjOutput::new(plain.len(), ptr::null_mut(), preview).unwrap() };
            assert_eq!(out.decode(&mut input, 1), Some(expected));
            assert_eq!(out.data, plain[plain.len() - out.data.len()..]);
            if preview {
                assert_eq!(out.data.len(), plain.len());
            }
        }
    }
}
