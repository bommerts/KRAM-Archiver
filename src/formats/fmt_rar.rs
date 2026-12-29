use crate::*;
use alloc::boxed::Box;
const KRAM_MAX_FILES: u32 = 500000;
const RAR5_BLOCK_TOKENS: u32 = 65536;
const RAR5_HASH_BITS: i32 = 16;
const RAR5_MAX_FILTERS: usize = 1024;
// Longest RAR5 match, with the three bytes added for far distances.
const RAR5_MAX_MATCH: usize = 4100;
// Decoded bytes that may wait for a filter. A filter block is 4 MiB at most,
// and the page it starts in waits as well.
const RAR5_MAX_HELD: usize = (4 << 20) + 4096;
// How much of a big entry is read, decoded and moved at a time.
const RAR5_READ: usize = 2 << 20;
const RAR5_STEP: usize = 512 << 10;
const RAR5_SLIDE: usize = 2 << 20;
const RAR4_WIN_SIZE: usize = 4_194_304;

// Fast 64-bit MSB-first register-buffered bit reader. Valid unread bits live
// in the top `avail` bits of `buf`; the low `(64 - avail)` bits are always
// zero so EOF zero-extension is free while `bit_pos > bit_limit` stays exact.
#[derive(Clone, Copy)]
pub(crate) struct RarBr {
    pub(crate) buf: u64,
    pub(crate) avail: u32,
    pub(crate) start: usize,
    pub(crate) end_pos: usize,
    pub(crate) bit_pos: usize,
    pub(crate) bit_limit: usize,
}

#[derive(Clone, Copy)]
struct Rar5Slot {
    slot: usize,
    bits: u32,
    extra: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Rar5Filter {
    pub(crate) block_start: u64,
    pub(crate) block_len: u32,
    pub(crate) r#type: u8,
    pub(crate) channels: u8,
}

pub(crate) struct Rar5DecState {
    pub(crate) win: *mut u8,
    pub(crate) win_size: usize,
    pub(crate) win_pos: usize,
    pub(crate) old_dist: [u32; 4],
    pub(crate) last_len: u32,
    pub(crate) ld: core::mem::MaybeUninit<KramHuffDec>,
    pub(crate) dd: core::mem::MaybeUninit<KramHuffDecSmall>,
    pub(crate) ldd: core::mem::MaybeUninit<KramHuffDecSmall>,
    pub(crate) rd: core::mem::MaybeUninit<KramHuffDecSmall>,
    pub(crate) bd: core::mem::MaybeUninit<KramHuffDecSmall>,
    pub(crate) tables_ready: bool,
    pub(crate) tables_init: bool,
}

impl Rar5DecState {
    #[inline]
    fn new() -> Self {
        Self {
            win: ptr::null_mut(),
            win_size: 0,
            win_pos: 0,
            old_dist: [0; 4],
            last_len: 0,
            ld: core::mem::MaybeUninit::uninit(),
            dd: core::mem::MaybeUninit::uninit(),
            ldd: core::mem::MaybeUninit::uninit(),
            rd: core::mem::MaybeUninit::uninit(),
            bd: core::mem::MaybeUninit::uninit(),
            tables_ready: false,
            tables_init: false,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Rar5Tok {
    pub(crate) lsym: u16,
    pub(crate) len: u16,
    pub(crate) dist: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RarPackWork {
    pub(crate) comp: KramBuf,
    pub(crate) raw_size: u64,
    pub(crate) crc: u32,
    pub(crate) method: u8,
    pub(crate) dict_bits: u8,
    pub(crate) ok: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RarPackCtx {
    pub(crate) list: *mut KramInList,
    pub(crate) mode: i32,
    pub(crate) span: *mut KramProgSpan,
    pub(crate) fp: *mut _iobuf,
    pub(crate) multi: *mut RarMultiOut,
    pub(crate) blk: KramBuf,
    pub(crate) fh: KramBuf,
    pub(crate) chain: i32,
    pub(crate) use_rows: bool,
    pub(crate) archive_size: u64,
    pub(crate) total_raw: u64,
}

pub(crate) struct Rar4DecState {
    pub(crate) win: *mut u8,
    pub(crate) win_pos: usize,
    pub(crate) old_dist: [u32; 4],
    pub(crate) last_len: u32,
    pub(crate) low_dist_rep: u32,
    pub(crate) prev_low_dist: u32,
    pub(crate) old_table: [u8; 404],
    pub(crate) ld: core::mem::MaybeUninit<KramHuffDec>,
    pub(crate) dd: core::mem::MaybeUninit<KramHuffDecSmall>,
    pub(crate) ldd: core::mem::MaybeUninit<KramHuffDecSmall>,
    pub(crate) rd: core::mem::MaybeUninit<KramHuffDecSmall>,
    pub(crate) bd: core::mem::MaybeUninit<KramHuffDecSmall>,
    pub(crate) tables_ready: bool,
    pub(crate) tables_init: bool,
}

impl Rar4DecState {
    #[inline]
    fn new() -> Self {
        Self {
            win: ptr::null_mut(),
            win_pos: 0,
            old_dist: [0; 4],
            last_len: 0,
            low_dist_rep: 0,
            prev_low_dist: 0,
            old_table: [0; 404],
            ld: core::mem::MaybeUninit::uninit(),
            dd: core::mem::MaybeUninit::uninit(),
            ldd: core::mem::MaybeUninit::uninit(),
            rd: core::mem::MaybeUninit::uninit(),
            bd: core::mem::MaybeUninit::uninit(),
            tables_ready: false,
            tables_init: false,
        }
    }
}

const RAR_MAX_VOLUMES: usize = 100_000;

#[derive(Clone, Copy)]
pub(crate) struct RarSpan {
    pub(crate) vol: u32,
    pub(crate) offset: u64,
    pub(crate) len: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RarEntry {
    pub(crate) name: *mut i8,
    pub(crate) comp_size: u64,
    pub(crate) unp_size: u64,
    pub(crate) crc32: u32,
    pub(crate) data_offset: usize,
    pub(crate) first_span: usize,
    pub(crate) span_count: u32,
    pub(crate) method: u8,
    pub(crate) unp_ver: u8,
    pub(crate) dict_size: usize,
    pub(crate) has_crc: bool,
    pub(crate) is_dir: bool,
    pub(crate) is_solid: bool,
    pub(crate) is_encrypted: bool,
}

pub(crate) struct RarReader {
    pub(crate) input: KramInput,
    pub(crate) entries: *mut RarEntry,
    pub(crate) count: usize,
    pub(crate) ver: i32,
    pub(crate) volumes: alloc::vec::Vec<alloc::ffi::CString>,
    pub(crate) spans: alloc::vec::Vec<RarSpan>,
    pub(crate) total_bytes: u64,
}

impl RarReader {
    fn new() -> Self {
        Self {
            input: unsafe { core::mem::zeroed() },
            entries: ptr::null_mut(),
            count: 0,
            ver: 0,
            volumes: alloc::vec::Vec::new(),
            spans: alloc::vec::Vec::new(),
            total_bytes: 0,
        }
    }

    #[inline]
    fn is_multi(&self) -> bool {
        self.volumes.len() > 1
    }

    #[inline]
    fn vol_count(&self) -> usize {
        if self.volumes.len() > 1 {
            self.volumes.len()
        } else if !self.input.multi.is_null() {
            unsafe { (*kram_input_multi(&raw const self.input)).paths.len() }
        } else {
            1
        }
    }

    #[inline]
    fn archive_bytes(&self) -> u64 {
        if self.total_bytes != 0 {
            self.total_bytes
        } else {
            self.input.len as u64
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RarUnpackCtx {
    pub(crate) reader: *mut RarReader,
    pub(crate) first: usize,
    pub(crate) out_dir: *mut i8,
    pub(crate) ok: *mut bool,
}
// RAR5 & RAR4 Archive Reader + Standard RAR5 Writer (.rar)
// - RAR5 Reader: Vint parser, Header/Data CRC32, Method 0 (Store) +
// Full RAR5 LZSS/Huffman (NC=306, DC=64, LDC=16, RC=44, BD=20, old_dist[4],
// solid archives, & all 4 built-in filters: Delta, E8, E8E9, ARM)
// - RAR4 Reader: Block CRC16 + Header parser, Method 0x30 (Store) +
// RAR29/RAR3/RAR4 LZSS/Huffman (299/60/17/28 tables, 4 MB window)
// - RAR5 Writer: Spec-compliant RAR5 archives (Method 0 Store + Method 3 full
// RAR5 LZSS+Huffman with LRU old_dist[4] and parallel per-file compression)
const RAR4_SIG: [u8; 7] = [82u8, 97u8, 114u8, 33u8, 26u8, 7u8, 0u8];
const RAR5_SIG: [u8; 8] = [82u8, 97u8, 114u8, 33u8, 26u8, 7u8, 1u8, 0u8];

impl RarBr {
    #[inline]
    fn new(src: &[u8], start: usize, len: usize, bit_limit: usize) -> Self {
        let mut br = Self {
            buf: 0,
            avail: 0,
            start,
            end_pos: (start + len).min(src.len()),
            bit_pos: 0,
            bit_limit,
        };
        br.refill(src);
        br
    }

    // Bit position at which to fetch more bytes if the block goes on after
    // the buffered ones. A symbol takes up to 12 bytes, a refill 8 more.
    fn pause(&self) -> usize {
        if self.start + self.bit_limit.div_ceil(8) <= self.end_pos {
            self.bit_limit
        } else {
            (self.end_pos - self.start - 32) * 8
        }
    }

    #[inline(always)]
    fn refill(&mut self, src: &[u8]) {
        let byte = self.start + (self.bit_pos >> 3);
        if byte + 8 <= self.end_pos {
            // Safety: end_pos <= src.len() by construction in RarBr::new.
            let w = unsafe {
                u64::from_be(src.as_ptr().add(byte).cast::<u64>().read_unaligned())
            };
            let shift = (self.bit_pos & 7) as u32;
            self.buf = w << shift;
            self.avail = 64 - shift;
        } else {
            self.refill_tail(src);
        }
    }

    #[cold]
    #[inline(never)]
    fn refill_tail(&mut self, src: &[u8]) {
        let mut byte = self.start + (self.bit_pos >> 3);
        let shift = (self.bit_pos & 7) as u32;
        let mut w = 0u64;
        let mut loaded = 0u32;
        while byte < self.end_pos && loaded < 64 {
            w |= u64::from(src[byte]) << (56 - loaded);
            byte += 1;
            loaded += 8;
        }
        if loaded > shift {
            self.buf = w << shift;
            self.avail = loaded - shift;
        } else {
            self.buf = 0;
            self.avail = 0;
        }
    }

    #[inline(always)]
    fn consume(&mut self, n: u32) {
        self.bit_pos += n as usize;
        if n < self.avail {
            self.buf <<= n;
            self.avail -= n;
        } else {
            self.buf = 0;
            self.avail = 0;
        }
    }

    #[inline]
    fn get(&mut self, src: &[u8], n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        if self.avail < n {
            self.refill(src);
        }
        let val = (self.buf >> (64 - n)) as u32;
        self.consume(n);
        val
    }

    #[inline]
    fn align_byte(&mut self) {
        let rem = (self.bit_pos & 7) as u32;
        if rem != 0 {
            self.consume(8 - rem);
        }
    }

    #[inline(always)]
    fn huff_decode(&mut self, src: &[u8], h: &KramHuffDec) -> i32 {
        if self.avail < 16 {
            self.refill(src);
        }
        let prefix = (self.buf >> 48) as u16;
        if let Some((symbol, width)) = h.lookup(prefix) {
            self.consume(width);
            i32::from(symbol)
        } else if h.is_single && h.max_len > 0 {
            self.consume(h.max_len as u32);
            i32::from(h.single_sym)
        } else {
            -1
        }
    }

    #[inline]
    fn huff_decode_small(&mut self, src: &[u8], h: &KramHuffDecSmall) -> i32 {
        if self.avail < 16 {
            self.refill(src);
        }
        let prefix = (self.buf >> 48) as u16;
        if let Some((symbol, width)) = h.lookup(prefix) {
            self.consume(width);
            i32::from(symbol)
        } else if h.is_single && h.max_len > 0 {
            self.consume(h.max_len as u32);
            i32::from(h.single_sym)
        } else {
            -1
        }
    }
}

// RAR5 Length/Distance Slot Conversions & Built-in Filters
#[inline]
fn rar5_slot_to_len(br: &mut RarBr, src: &[u8], slot: u32) -> u32 {
    if slot < 8 {
        return 2 + slot;
    }
    let lbits = (slot >> 2) - 1;
    let base = 2 + ((4 | (slot & 3)) << lbits);
    base + br.get(src, lbits)
}

#[inline]
fn rar5_len_to_slot(len: u32) -> Rar5Slot {
    if len < 10 {
        return Rar5Slot {
            slot: (len - 2) as usize,
            bits: 0,
            extra: 0,
        };
    }
    let v = len - 2;
    let lbits = v.ilog2() - 2;
    let top2 = (v >> lbits) & 3;
    let slot = (((lbits + 1) << 2) | top2) as usize;
    let extra = v & ((1u32 << lbits) - 1);
    Rar5Slot {
        slot,
        bits: lbits,
        extra,
    }
}

#[inline]
fn rar5_dist_to_slot(dist: u32) -> Rar5Slot {
    let d = dist - 1;
    if d < 4 {
        return Rar5Slot {
            slot: d as usize,
            bits: 0,
            extra: 0,
        };
    }
    let dbits = d.ilog2() - 1;
    let slot = (((dbits + 1) << 1) | ((d >> dbits) & 1)) as usize;
    let extra = d & ((1u32 << dbits) - 1);
    Rar5Slot {
        slot,
        bits: dbits,
        extra,
    }
}

// `buf` holds the bytes of the file from position `from` on.
unsafe fn rar5_apply_filter(f: &Rar5Filter, buf: *mut u8, from: usize, buf_len: usize) {
    let end: usize = from + buf_len;
    if f.block_start >= end as u64 || f.block_len == 0u32 {
        return;
    }
    let start: usize = f.block_start as usize;
    let mut flen: usize = f.block_len as usize;
    if start + flen > end {
        flen = end - start;
    }
    let data: *mut u8 = buf.wrapping_add(start - from);
    if f.r#type == 0 {
        // FILTER_DELTA
        let ch: usize = f.channels as usize;
        if ch == 0usize || ch > 32usize {
            return;
        }
        let tmp: *mut u8 = malloc(flen).cast::<u8>();
        if tmp.is_null() {
            return;
        }
        let mut src_pos: usize = 0;
        for c in 0..ch {
            let mut prev: u8 = 0;
            let mut dst: usize = c;
            while dst < flen {
                prev = prev.wrapping_sub(*data.add(src_pos));
                src_pos += 1;
                *tmp.add(dst) = prev;
                dst += ch;
            }
        }
        memcpy(data.cast::<c_void>(), tmp.cast::<c_void>(), flen);
        free(tmp.cast::<c_void>());
    } else if f.r#type == 1 || f.r#type == 2 {
        // FILTER_E8 / FILTER_E8E9
        let file_size: u32 = 16777216;
        let cmp2: u8 = if f.r#type == 2 { 233 } else { 232 };
        let mut cur: usize = 0;
        while cur + 4usize < flen {
            let b: u8 = *data.add(cur);
            cur += 1;
            if b == 232 || b == cmp2 {
                // Offsets start again at zero every 16 MiB.
                let offset: u32 = (start + cur) as u32 % file_size;
                let addr: u32 = rd_u32le(data.add(cur));
                if (addr as i32) < 0 {
                    if (addr.wrapping_add(offset) as i32) >= 0 {
                        wr_u32le(data.add(cur), addr.wrapping_add(file_size));
                    }
                } else if addr < file_size {
                    wr_u32le(data.add(cur), addr.wrapping_sub(offset));
                }
                cur += 4usize;
            }
        }
    } else if f.r#type == 3 {
        // FILTER_ARM (24-bit BL 0xEB)
        let mut cur: usize = 0;
        while cur + 4usize <= flen {
            if *data.add(cur + 3usize) == 235 {
                let mut offset: u32 = u32::from(*data.add(cur))
                    | (u32::from(*data.add(cur + 1usize)) << 8)
                    | (u32::from(*data.add(cur + 2usize)) << 16);
                offset = offset.wrapping_sub(((start + cur) / 4usize) as u32);
                *data.add(cur) = (offset & 255u32) as u8;
                *data.add(cur + 1usize) = ((offset >> 8) & 255u32) as u8;
                *data.add(cur + 2usize) = ((offset >> 16) & 255u32) as u8;
            }
            cur += 4usize;
        }
    }
}

unsafe fn rar5_dec_reset(st: &mut Rar5DecState, dict_size: usize) {
    if st.win_size < dict_size {
        free(st.win as *mut c_void);
        st.win = calloc(1usize, dict_size).cast::<u8>();
        st.win_size = dict_size;
    }
    st.win_pos = 0usize;
    st.old_dist = [0; 4];
    st.last_len = 0u32;
    st.tables_ready = false;
}

// RAR4 lengths are deltas from the preceding table. RAR5 starts at
// zero. Both formats use the same alphabet and bounded repeat codes.
fn read_table_lengths(
    br: &mut RarBr,
    src: &[u8],
    bd: &mut core::mem::MaybeUninit<KramHuffDecSmall>,
    table: &mut [u8],
) -> bool {
    let mut lengths = [0u8; 20];
    let mut pos = 0;
    while pos < lengths.len() {
        let len = br.get(src, 4);
        if len == 15 {
            let zeros = br.get(src, 4) as usize;
            if zeros != 0 {
                pos += zeros + 2;
                continue;
            }
        }
        lengths[pos] = len as u8;
        pos += 1;
    }
    if br.bit_pos > br.bit_limit {
        return false;
    }
    if !KramHuffDecSmall::build_uninit(bd, &lengths, 15) {
        return false;
    }
    let alphabet = unsafe { bd.assume_init_ref() };
    pos = 0;
    while pos < table.len() {
        let sym = br.huff_decode_small(src, alphabet);
        if br.bit_pos > br.bit_limit {
            return false;
        }
        match sym {
            0..=15 => {
                table[pos] = (table[pos] + sym as u8) & 15;
                pos += 1;
            }
            16..=19 => {
                let value = if sym >= 18 {
                    0
                } else if pos != 0 {
                    table[pos - 1]
                } else {
                    return false;
                };
                let count = if sym & 1 == 0 {
                    br.get(src, 3) + 3
                } else {
                    br.get(src, 7) + 11
                };
                if br.bit_pos > br.bit_limit {
                    return false;
                }
                let end = table.len().min(pos + count as usize);
                table[pos..end].fill(value);
                pos = end;
            }
            _ => return false,
        }
    }
    true
}

unsafe fn rar5_read_tables(br: &mut RarBr, src: &[u8], st: &mut Rar5DecState) -> bool {
    st.tables_ready = false;
    let mut table = [0u8; 430];
    if !read_table_lengths(br, src, &mut st.bd, &mut table) {
        return false;
    }
    let ok = if st.tables_init {
        st.ld.assume_init_mut().build(&table[0..306], 15)
            && st.dd.assume_init_mut().build(&table[306..370], 15)
            && st.ldd.assume_init_mut().build(&table[370..386], 15)
            && st.rd.assume_init_mut().build(&table[386..430], 15)
    } else {
        KramHuffDec::build_uninit(&mut st.ld, &table[0..306], 15)
            && KramHuffDecSmall::build_uninit(&mut st.dd, &table[306..370], 15)
            && KramHuffDecSmall::build_uninit(&mut st.ldd, &table[370..386], 15)
            && KramHuffDecSmall::build_uninit(&mut st.rd, &table[386..430], 15)
    };
    if !ok {
        return false;
    }
    st.tables_init = true;
    st.tables_ready = true;
    true
}

#[inline]
fn rar5_read_filter_val(br: &mut RarBr, src: &[u8]) -> u32 {
    let bc = br.get(src, 2) + 1;
    let mut v = 0u32;
    for i in 0..bc {
        v |= br.get(src, 8) << (i * 8);
    }
    v
}

// One reusable volume handle so multi-volume reads keep at most one open file
// per worker regardless of how many parts the archive has.
struct RarVolSlot {
    vol: u32,
    input: KramInput,
}

impl RarVolSlot {
    fn new() -> Self {
        Self {
            vol: u32::MAX,
            input: unsafe { core::mem::zeroed() },
        }
    }

    unsafe fn close(&mut self) {
        kram_input_close(&raw mut self.input);
        self.vol = u32::MAX;
    }
}

impl Drop for RarVolSlot {
    fn drop(&mut self) {
        unsafe { self.close() };
    }
}

// Sequential reader over one entry's packed bytes across one or more volumes.
struct RarSpanReader<'a> {
    single: *mut KramInput,
    volumes: &'a [alloc::ffi::CString],
    spans: &'a [RarSpan],
    slot: &'a mut RarVolSlot,
    span_idx: usize,
    span_pos: u64,
    stop: *const i32,
    io_error: bool,
}

impl<'a> RarSpanReader<'a> {
    fn from_single(
        input: *mut KramInput,
        spans: &'a [RarSpan],
        slot: &'a mut RarVolSlot,
    ) -> Self {
        Self {
            single: input,
            volumes: &[],
            spans,
            slot,
            span_idx: 0,
            span_pos: 0,
            stop: ptr::null(),
            io_error: false,
        }
    }

    fn from_multi(
        volumes: &'a [alloc::ffi::CString],
        spans: &'a [RarSpan],
        slot: &'a mut RarVolSlot,
        stop: *const i32,
    ) -> Self {
        Self {
            single: ptr::null_mut(),
            volumes,
            spans,
            slot,
            span_idx: 0,
            span_pos: 0,
            stop,
            io_error: false,
        }
    }

    unsafe fn read(&mut self, mut dst: *mut u8, mut n: usize) -> bool {
        while n > 0 {
            while self.span_idx < self.spans.len()
                && self.span_pos >= self.spans[self.span_idx].len
            {
                self.span_idx += 1;
                self.span_pos = 0;
            }
            if self.span_idx >= self.spans.len() {
                return false;
            }
            let s = self.spans[self.span_idx];
            let avail = s.len - self.span_pos;
            let take = (n as u64).min(avail) as usize;
            let Some(off) = s.offset.checked_add(self.span_pos) else {
                return false;
            };
            let Ok(off) = usize::try_from(off) else {
                return false;
            };
            if !self.single.is_null() {
                if !kram_input_read(self.single, off, dst.cast(), take) {
                    return false;
                }
            } else {
                if kram_stopped(self.stop) {
                    return false;
                }
                let Some(vpath) = self.volumes.get(s.vol as usize) else {
                    return false;
                };
                if self.slot.vol != s.vol || self.slot.input.fp.is_null() {
                    self.slot.close();
                    if !kram_input_open(&raw mut self.slot.input, vpath.as_ptr().cast_mut()) {
                        fprintf!(
                            error_stream(),
                            cstr!("Error: cannot read RAR archive: %s\n"),
                            vpath.as_ptr().cast_mut()
                        );
                        self.io_error = true;
                        return false;
                    }
                    self.slot.vol = s.vol;
                }
                self.slot.input.stop = self.stop;
                if !kram_input_read(&raw mut self.slot.input, off, dst.cast(), take) {
                    if kram_input_report(
                        &raw const self.slot.input,
                        cstr!("RAR"),
                        vpath.as_ptr().cast_mut(),
                    ) {
                        self.io_error = true;
                    }
                    return false;
                }
            }
            dst = dst.add(take);
            self.span_pos += take as u64;
            n -= take;
        }
        true
    }
}

// Stream stored RAR bytes across one or more volumes through one bounded buffer.
unsafe fn rar_read_stored(
    reader: &mut RarSpanReader,
    len: u64,
    file: *mut _iobuf,
    check: bool,
) -> Option<u32> {
    let mut scratch = alloc::vec::Vec::<u8>::new();
    let size = len.min(256 << 10) as usize;
    scratch.try_reserve_exact(size).ok()?;
    let buf = scratch.as_mut_ptr();
    let mut crc = 0u32;
    let mut pos = 0u64;
    while pos < len {
        let n = (len - pos).min(size as u64) as usize;
        if !reader.read(buf, n) {
            return None;
        }
        if !file.is_null() && fwrite(buf.cast(), 1, n, file) != n {
            return None;
        }
        if check {
            crc = kram_crc32_update(crc, buf, n);
        }
        pos += n as u64;
    }
    Some(crc)
}

// Packed bytes of one entry. A small entry is in memory as a whole. A big one
// passes through a fixed buffer, if need be in the middle of a block, because
// a single block can hold 16 MiB.
struct RarPacked<'a, 'b> {
    buf: KramBuf,
    reader: Option<&'a mut RarSpanReader<'b>>,
    left: u64, // bytes not read yet
}

impl RarPacked<'_, '_> {
    // Drop the bytes before `pos` and fill the buffer up again.
    #[cold]
    #[inline(never)]
    unsafe fn refill(&mut self, pos: usize) -> bool {
        let kept = self.buf.len - pos;
        let mut n = self.buf.cap - kept;
        // A file stream would read anything but whole pages in two parts.
        n = if self.left > n as u64 {
            n & !4095
        } else {
            self.left as usize
        };
        ptr::copy(self.buf.data.add(pos), self.buf.data, kept);
        let Some(reader) = self.reader.as_deref_mut() else {
            return false;
        };
        if !reader.read(self.buf.data.add(kept), n) {
            return false;
        }
        self.left -= n as u64;
        self.buf.len = kept + n;
        true
    }
}

#[cfg(windows)]
extern "system" {
    fn VirtualAlloc(addr: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
    fn VirtualFree(addr: *mut u8, size: usize, kind: u32) -> i32;
}

// Address space for the largest window an entry may need. It gets memory only
// as the window fills, so a header that claims a huge dictionary costs nothing.
struct RarSpace(*mut u8);

impl RarSpace {
    unsafe fn reserve(size: usize) -> Self {
        #[cfg(windows)]
        {
            const RESERVE: u32 = 0x2000;
            const READ_WRITE: u32 = 4;
            Self(VirtualAlloc(ptr::null_mut(), size, RESERVE, READ_WRITE))
        }
        // Linux adds the memory on first use.
        #[cfg(target_os = "linux")]
        Self(malloc(size).cast())
    }

    unsafe fn commit(&self, _from: usize, _to: usize) -> bool {
        if self.0.is_null() {
            return false;
        }
        #[cfg(windows)]
        {
            const COMMIT: u32 = 0x1000;
            const READ_WRITE: u32 = 4;
            !VirtualAlloc(self.0.add(_from), _to - _from, COMMIT, READ_WRITE).is_null()
        }
        #[cfg(target_os = "linux")]
        true
    }
}

impl Drop for RarSpace {
    fn drop(&mut self) {
        #[cfg(windows)]
        if !self.0.is_null() {
            const RELEASE: u32 = 0x8000;
            unsafe { VirtualFree(self.0, 0, RELEASE) };
        }
        #[cfg(target_os = "linux")]
        unsafe {
            free(self.0.cast());
        }
    }
}

// Where an entry is decoded to. Small entries, previews and solid archives
// have a buffer for the whole file. A big entry has a window that moves along
// the file: bytes are checked and written once they are final, and dropped
// once no match can copy from them any more.
struct Rar5Out {
    data: *mut u8,
    base: usize,  // where data starts in the file
    limit: usize, // where the file ends in data
    stop: usize,  // where decoding has to call advance
    filters: alloc::vec::Vec<Rar5Filter>,
    // Only windows use the rest.
    space: RarSpace,
    size: usize,  // bytes reserved
    cap: usize,   // bytes with memory
    saved: usize, // bytes checked and written
    dict: usize,
    copy: alloc::vec::Vec<u8>,
    crc: u32,
    fp: *mut _iobuf,
}

// Room for one dictionary and for new bytes behind it. Half a dictionary of
// those keeps the moving cheap.
fn rar5_window_size(entry: &RarEntry) -> usize {
    let kept = entry.dict_size + (entry.dict_size / 2).max(RAR5_SLIDE);
    (kept.max(RAR5_MAX_HELD) + RAR5_STEP + RAR5_MAX_MATCH).min(entry.unp_size as usize)
}

// The most memory one big entry can take: its window, the packed bytes, a
// copy of the bytes that waited for a filter, and what a delta filter adds.
fn rar5_big_cost(entry: &RarEntry) -> u64 {
    let filtering = 2 * (RAR5_MAX_HELD + RAR5_STEP + RAR5_MAX_MATCH);
    (rar5_window_size(entry) + RAR5_READ + filtering) as u64
}

impl Rar5Out {
    fn whole(data: *mut u8, size: usize) -> Self {
        Self {
            data,
            base: 0,
            limit: size,
            stop: size,
            filters: alloc::vec::Vec::new(),
            space: RarSpace(ptr::null_mut()),
            size: 0,
            cap: 0,
            saved: 0,
            dict: 0,
            copy: alloc::vec::Vec::new(),
            crc: 0,
            fp: ptr::null_mut(),
        }
    }

    unsafe fn window(entry: &RarEntry, fp: *mut _iobuf) -> Option<Self> {
        let size = rar5_window_size(entry);
        let space = RarSpace::reserve(size);
        let mut out = Self {
            space,
            size,
            dict: entry.dict_size,
            fp,
            ..Self::whole(ptr::null_mut(), entry.unp_size as usize)
        };
        out.data = out.space.0;
        out.advance(0)?;
        Some(out)
    }

    // Decoding got to `pos`. Check and write the bytes that are final.
    unsafe fn save(&mut self, pos: usize) -> bool {
        let mut end = pos;
        if pos != self.limit {
            // Whole pages keep the writes cheap.
            end -= (self.base + pos) % 4096;
            // A filter needs its whole block, and filters that overlap have
            // to run together.
            while let Some(f) = self.filters.iter().find(|f| {
                let start = f.block_start as usize - self.base;
                start < end && end < start + f.block_len as usize
            }) {
                end = f.block_start as usize - self.base;
            }
            if pos - end > RAR5_MAX_HELD {
                return false;
            }
        }
        let from = self.base + self.saved;
        let len = end - self.saved;
        let mut bytes = self.data.add(self.saved);
        if self.filters.iter().any(|f| f.block_start < (from + len) as u64) {
            // Later matches copy what was there before the filter.
            self.copy.clear();
            if self.copy.try_reserve_exact(len).is_err() {
                return false;
            }
            ptr::copy_nonoverlapping(bytes, self.copy.as_mut_ptr(), len);
            bytes = self.copy.as_mut_ptr();
            for f in &self.filters {
                rar5_apply_filter(f, bytes, from, len);
            }
            self.filters
                .retain(|f| f.block_start >= (from + len) as u64);
        }
        self.saved = end;
        self.crc = kram_crc32_update(self.crc, bytes, len);
        self.fp.is_null() || len == 0 || fwrite(bytes.cast(), 1, len, self.fp) == len
    }

    // Make room for the next step and return the position it starts at.
    #[cold]
    #[inline(never)]
    unsafe fn advance(&mut self, mut pos: usize) -> Option<usize> {
        const ROOM: usize = RAR5_STEP + RAR5_MAX_MATCH;
        if !self.save(pos) {
            return None;
        }
        // Matches reach back one dictionary at most. Drop older bytes when
        // there are enough of them to be worth the move, or no room is left.
        let old = self.saved.min(pos.saturating_sub(self.dict));
        if old >= (self.dict / 2).max(RAR5_SLIDE) || self.limit.min(pos + ROOM) > self.size {
            ptr::copy(self.data.add(old), self.data, pos - old);
            self.base += old;
            self.limit -= old;
            self.saved -= old;
            pos -= old;
        }
        let need = self.limit.min(pos + ROOM);
        if need > self.cap {
            if need > self.size || !self.space.commit(self.cap, need) {
                return None;
            }
            self.cap = need;
        }
        self.stop = self.limit.min(pos + RAR5_STEP);
        Some(pos)
    }
}

unsafe fn rar5_decompress(
    st: &mut Rar5DecState,
    packed: &KramBuf,
    entry: &RarEntry,
    keep_history: bool,
    out: *mut KramBuf,
) -> bool {
    let size = entry.unp_size as usize;
    buf_reserve(out, size);
    let mut packed = RarPacked {
        buf: *packed,
        reader: None,
        left: 0,
    };
    let mut whole = Rar5Out::whole((*out).data, size);
    if !rar5_decode(st, &mut packed, entry, keep_history, &mut whole) {
        return false;
    }
    for f in &whole.filters {
        rar5_apply_filter(f, (*out).data, 0, size);
    }
    (*out).len = size;
    true
}

// Decode a big entry through a window and return the checksum of the file.
unsafe fn rar5_decompress_big(
    st: &mut Rar5DecState,
    reader: &mut RarSpanReader,
    entry: &RarEntry,
    fp: *mut _iobuf,
) -> Option<u32> {
    if entry.unp_size > isize::MAX as u64 {
        return None;
    }
    let left = entry.comp_size;
    let cap = left.min(RAR5_READ as u64) as usize;
    let mut piece = alloc::vec::Vec::<u8>::new();
    piece.try_reserve_exact(cap).ok()?;
    let mut packed = RarPacked {
        buf: KramBuf {
            data: piece.as_mut_ptr(),
            len: 0,
            cap,
        },
        reader: Some(reader),
        left,
    };
    let mut out = Rar5Out::window(entry, fp)?;
    (rar5_decode(st, &mut packed, entry, false, &mut out) && out.save(out.limit)).then_some(out.crc)
}

unsafe fn rar5_decode(
    st: &mut Rar5DecState,
    packed: &mut RarPacked,
    entry: &RarEntry,
    keep_history: bool,
    out: &mut Rar5Out,
) -> bool {
    let (dict_size, solid) = (entry.dict_size, entry.is_solid);
    if dict_size == 0 {
        return false;
    }
    if keep_history {
        if !solid || st.win.is_null() || st.win_size < dict_size {
            rar5_dec_reset(st, dict_size);
        }
        if st.win.is_null() {
            return false;
        }
    } else {
        // Fresh state per independent entry. Filters run after match expansion.
        st.win_size = dict_size;
    }
    let win_size = st.win_size;
    let win_mask = win_size - 1;
    let mut src_slice = packed.buf.bytes();
    // Below `stop` there is room in `dst` for the longest match.
    let dst = out.data;
    let (mut limit, mut stop) = (out.limit, out.stop);
    let mut out_pos: usize = 0;
    let mut old_dist = if keep_history { st.old_dist } else { [0u32; 4] };
    let mut last_len = if keep_history { st.last_len } else { 0u32 };
    let mut win_pos = if keep_history { st.win_pos } else { 0usize };
    let mut pos: usize = 0;
    while out_pos < limit && (pos < src_slice.len() || packed.left != 0) {
        // The header and the tables of a block fit in 4 KiB.
        if packed.left != 0 && src_slice.len() - pos < 4096 {
            if !packed.refill(pos) {
                return false;
            }
            src_slice = packed.buf.bytes();
            pos = 0;
        }
        let src_len = src_slice.len();
        if pos + 2usize > src_len {
            return false;
        }
        let bflags = src_slice[pos];
        let bcksum = src_slice[pos + 1];
        let bit_size = usize::from(bflags & 7) + 1;
        let byte_cnt = usize::from((bflags >> 3) & 3) + 1;
        if byte_cnt > 3 || pos + 2 + byte_cnt > src_len {
            return false;
        }
        let mut bsize = 0usize;
        let mut check = 0x5au8 ^ bflags;
        for k in 0..byte_cnt {
            let b = src_slice[pos + 2 + k];
            bsize |= usize::from(b) << (k * 8);
            check ^= b;
        }
        if check != bcksum {
            fprintf!(
                error_stream(),
                cstr!("Error: RAR5 block checksum mismatch\n")
            );
            return false;
        }
        pos += 2 + byte_cnt;
        if bsize == 0 || bsize as u64 > (src_len - pos) as u64 + packed.left {
            return false;
        }
        let last_block = (bflags & 64) != 0;
        let has_table = (bflags & 128) != 0;
        let total_bits = (bsize - 1) * 8 + bit_size;
        let mut br = RarBr::new(src_slice, pos, bsize, total_bits);
        if has_table && !rar5_read_tables(&mut br, src_slice, st) {
            return false;
        }
        if !st.tables_ready {
            return false;
        }
        let ld = st.ld.assume_init_ref();
        let dd = st.dd.assume_init_ref();
        let ldd = st.ldd.assume_init_ref();
        let rd = st.rd.assume_init_ref();
        let win = st.win;
        let mut pause = br.pause();
        loop {
            if br.bit_pos >= pause || out_pos >= stop {
                if br.bit_pos >= br.bit_limit || out_pos >= limit {
                    break;
                }
                if out_pos >= stop {
                    let Some(moved) = out.advance(out_pos) else {
                        return false;
                    };
                    (out_pos, limit, stop) = (moved, out.limit, out.stop);
                }
                if br.bit_pos >= pause {
                    let (used, bits) = (br.bit_pos / 8, br.bit_pos % 8);
                    if !packed.refill(pos + used) {
                        return false;
                    }
                    src_slice = packed.buf.bytes();
                    pos = 0;
                    bsize -= used;
                    br = RarBr::new(src_slice, pos, bsize, br.bit_limit - used * 8);
                    br.consume(bits as u32);
                    pause = br.pause();
                }
            }
            let sym = br.huff_decode(src_slice, ld);
            if sym < 0 || br.bit_pos > br.bit_limit {
                return false;
            }
            if sym < 256 {
                let b = sym as u8;
                *dst.add(out_pos) = b;
                out_pos += 1;
                if keep_history {
                    *win.add(win_pos) = b;
                    win_pos = (win_pos + 1) & win_mask;
                }
            } else if sym == 256 {
                // Filter declaration
                let fstart = rar5_read_filter_val(&mut br, src_slice);
                let flen = rar5_read_filter_val(&mut br, src_slice);
                let ftype = br.get(src_slice, 3) as u8;
                let fch = if ftype == 0 {
                    (br.get(src_slice, 5) + 1) as u8
                } else {
                    0
                };
                if br.bit_pos > br.bit_limit || out.filters.len() >= RAR5_MAX_FILTERS {
                    return false;
                }
                out.filters.push(Rar5Filter {
                    block_start: (out.base + out_pos + fstart as usize) as u64,
                    block_len: flen,
                    r#type: ftype,
                    channels: fch,
                });
            } else {
                let mut mlen: u32;
                let dist: u32;
                if sym == 257 {
                    dist = old_dist[0];
                    mlen = last_len;
                    if mlen == 0 || dist == 0 {
                        return false;
                    }
                } else if sym < 262 {
                    let idx = (sym - 258) as usize;
                    dist = old_dist[idx];
                    for k in (1..=idx).rev() {
                        old_dist[k] = old_dist[k - 1];
                    }
                    old_dist[0] = dist;
                    let rslot = br.huff_decode_small(src_slice, rd);
                    if !(0..44).contains(&rslot) {
                        return false;
                    }
                    mlen = rar5_slot_to_len(&mut br, src_slice, rslot as u32);
                    if br.bit_pos > br.bit_limit {
                        return false;
                    }
                    last_len = mlen;
                } else {
                    if sym >= 306 {
                        return false;
                    }
                    mlen = rar5_slot_to_len(&mut br, src_slice, (sym - 262) as u32);
                    let dslot = br.huff_decode_small(src_slice, dd);
                    if !(0..64).contains(&dslot) {
                        return false;
                    }
                    let dist_u64: u64 = if dslot < 4 {
                        dslot as u64 + 1
                    } else {
                        let dbits = ((dslot as u32) >> 1) - 1;
                        let base = (2u64 | (dslot as u64 & 1)) << dbits;
                        if dbits < 4 {
                            base + u64::from(br.get(src_slice, dbits)) + 1
                        } else {
                            let hi = if dbits > 4 {
                                u64::from(br.get(src_slice, dbits - 4)) << 4
                            } else {
                                0
                            };
                            let lo = br.huff_decode_small(src_slice, ldd);
                            if !(0..16).contains(&lo) {
                                return false;
                            }
                            base + hi + lo as u64 + 1
                        }
                    };
                    if br.bit_pos > br.bit_limit || dist_u64 > u32::MAX as u64 {
                        return false;
                    }
                    dist = dist_u64 as u32;
                    if dist > 256 {
                        mlen += 1;
                        if dist > 8192 {
                            mlen += 1;
                            if dist > 262144 {
                                mlen += 1;
                            }
                        }
                    }
                    old_dist[3] = old_dist[2];
                    old_dist[2] = old_dist[1];
                    old_dist[1] = old_dist[0];
                    old_dist[0] = dist;
                    last_len = mlen;
                }
                if dist == 0 || dist as usize > win_size || mlen == 0 {
                    return false;
                }
                let length = (mlen as usize).min(limit - out_pos);
                if keep_history {
                    for _ in 0..length {
                        let byte = *win.add(win_pos.wrapping_sub(dist as usize) & win_mask);
                        *dst.add(out_pos) = byte;
                        out_pos += 1;
                        *win.add(win_pos) = byte;
                        win_pos = (win_pos + 1) & win_mask;
                    }
                } else {
                    copy_match_raw(dst, out_pos, dist as usize, length);
                    out_pos += length;
                }
            }
        }
        pos += bsize;
        if last_block {
            break;
        }
    }
    if keep_history {
        st.win_pos = win_pos;
        st.old_dist = old_dist;
        st.last_len = last_len;
    }
    out_pos == limit
}

#[inline(always)]
unsafe fn rar5_key(src: *mut u8, len: usize, pos: usize, tag_mask: i32) -> (u32, i32) {
    let p = src.add(pos);
    let v = if pos + 4 <= len {
        rd_u32le(p)
    } else {
        u32::from(rd_u16le(p)) | (u32::from(*p.add(2)) << 16)
    };
    let hash = (v & 0x00ff_ffff).wrapping_mul(2_654_435_761);
    let tag = ((hash << 16) ^ v) as i32 & tag_mask;
    (hash >> (32 - RAR5_HASH_BITS), pos as i32 | tag)
}

// A nonempty RAR5 block always produces a header and payload. Write directly
// into `out` starting at `base + 4` (the common 2-byte length header) and drop
// the trial immediately if these bytes would cancel all savings.
fn rar5_emit_block(
    out: &mut alloc::vec::Vec<u8>,
    limit: usize,
    toks: &[Rar5Tok],
    is_last: bool,
) -> bool {
    let base = out.len();
    if limit.saturating_sub(base) <= 4 {
        out.clear();
        return false;
    }
    let mut ld_f = [0u32; 306];
    let mut dd_f = [0u32; 64];
    let mut ldd_f = [0u32; 16];
    let mut rd_f = [0u32; 44];
    for &t in toks {
        let s = usize::from(t.lsym);
        ld_f[s] += 1;
        if (258..262).contains(&s) {
            let ls = rar5_len_to_slot(u32::from(t.len));
            rd_f[ls.slot] += 1;
        } else if s >= 262 {
            let ds = rar5_dist_to_slot(t.dist);
            dd_f[ds.slot] += 1;
            if ds.bits >= 4 {
                ldd_f[(ds.extra & 15) as usize] += 1;
            }
        }
    }
    let mut all_len = [0u8; 430];
    let mut ld_c = [0u32; 306];
    let mut dd_c = [0u32; 64];
    let mut ldd_c = [0u32; 16];
    let mut rd_c = [0u32; 44];
    // force_two_syms=true guarantees valid complete canonical trees even on unused tables.
    kram_huff_build_lengths(&ld_f, 15, &mut all_len[0..306], true);
    kram_huff_build_lengths(&dd_f, 15, &mut all_len[306..370], true);
    kram_huff_build_lengths(&ldd_f, 15, &mut all_len[370..386], true);
    kram_huff_build_lengths(&rd_f, 15, &mut all_len[386..430], true);
    kram_huff_build_codes(&all_len[0..306], 15, &mut ld_c);
    kram_huff_build_codes(&all_len[306..370], 15, &mut dd_c);
    kram_huff_build_codes(&all_len[370..386], 15, &mut ldd_c);
    kram_huff_build_codes(&all_len[386..430], 15, &mut rd_c);
    // RLE-encode all_len[0..430] into BD symbols (0..19)
    let mut rle_sym = [0u8; 430];
    let mut rle_ex = [0u8; 430];
    let mut nrle = 0usize;
    let mut bd_f = [0u32; 20];
    let mut i = 0usize;
    while i < 430 {
        if all_len[i] == 0 {
            let mut z = 0usize;
            while i + z < 430 && all_len[i + z] == 0 {
                z += 1;
            }
            let mut rem = z;
            while rem > 0 {
                if rem >= 11 {
                    let r = rem.min(138);
                    rle_sym[nrle] = 19;
                    rle_ex[nrle] = (r - 11) as u8;
                    nrle += 1;
                    bd_f[19] += 1;
                    rem -= r;
                } else if rem >= 3 {
                    let r = rem.min(10);
                    rle_sym[nrle] = 18;
                    rle_ex[nrle] = (r - 3) as u8;
                    nrle += 1;
                    bd_f[18] += 1;
                    rem -= r;
                } else {
                    rle_sym[nrle] = 0;
                    rle_ex[nrle] = 0;
                    nrle += 1;
                    bd_f[0] += 1;
                    rem -= 1;
                }
            }
            i += z;
        } else {
            let v = all_len[i];
            i += 1;
            rle_sym[nrle] = v;
            rle_ex[nrle] = 0;
            nrle += 1;
            bd_f[usize::from(v)] += 1;
            let mut rep = 0usize;
            while i + rep < 430 && all_len[i + rep] == v {
                rep += 1;
            }
            if rep >= 3 {
                let mut rem = rep;
                while rem >= 3 {
                    if rem >= 11 {
                        let r = rem.min(138);
                        rle_sym[nrle] = 17;
                        rle_ex[nrle] = (r - 11) as u8;
                        nrle += 1;
                        bd_f[17] += 1;
                        rem -= r;
                    } else {
                        let r = rem.min(10);
                        rle_sym[nrle] = 16;
                        rle_ex[nrle] = (r - 3) as u8;
                        nrle += 1;
                        bd_f[16] += 1;
                        rem -= r;
                    }
                }
                i += rep - rem;
            }
        }
    }
    // Limit BD code lengths to max_bits=14 so no BD length ever equals 15 (escape value).
    let mut bd_len = [0u8; 20];
    let mut bd_c = [0u32; 20];
    kram_huff_build_lengths(&bd_f, 14, &mut bd_len, true);
    kram_huff_build_codes(&bd_len, 14, &mut bd_c);

    // Reserve 4 bytes for the assumed 2-byte-length header and bound BitWriter
    // at limit + 1 so a byte_cnt == 1 block with final size == limit - 1 never
    // false-aborts before shifting left by 1 byte.
    let bw_limit = limit.saturating_add(1);
    let body_start = base + 4;
    reserve_encoded(out, 4 + toks.len() + 512, bw_limit);
    out.resize(body_start, 0);
    let mut bw = BitWriter::bounded(out, bw_limit);
    // Write BD bit-length table (20 x 4 bits, all <= 14)
    for &bl in &bd_len {
        bw.put(u32::from(bl), 4);
    }
    // Write RLE-coded 430 lengths
    for k in 0..nrle {
        let s = usize::from(rle_sym[k]);
        bw.put(bd_c[s], u32::from(bd_len[s]));
        if s == 16 || s == 18 {
            bw.put(u32::from(rle_ex[k]), 3);
        } else if s == 17 || s == 19 {
            bw.put(u32::from(rle_ex[k]), 7);
        }
    }
    if bw.full() {
        drop(bw);
        out.clear();
        return false;
    }
    let ld_l = &all_len[0..306];
    let dd_l = &all_len[306..370];
    let ldd_l = &all_len[370..386];
    let rd_l = &all_len[386..430];
    // Emit block tokens
    for &t in toks {
        let s = usize::from(t.lsym);
        bw.put(ld_c[s], u32::from(ld_l[s]));
        if s < 256 || s == 257 {
        } else if s < 262 {
            let ls = rar5_len_to_slot(u32::from(t.len));
            bw.put(rd_c[ls.slot], u32::from(rd_l[ls.slot]));
            if ls.bits > 0 {
                bw.put(ls.extra, ls.bits);
            }
        } else {
            let ls = rar5_len_to_slot(u32::from(t.len));
            if ls.bits > 0 {
                bw.put(ls.extra, ls.bits);
            }
            let ds = rar5_dist_to_slot(t.dist);
            bw.put(dd_c[ds.slot], u32::from(dd_l[ds.slot]));
            if ds.bits > 0 && ds.bits < 4 {
                bw.put(ds.extra, ds.bits);
            } else if ds.bits >= 4 {
                if ds.bits > 4 {
                    bw.put(ds.extra >> 4, ds.bits - 4);
                }
                let lo = (ds.extra & 15) as usize;
                bw.put(ldd_c[lo], u32::from(ldd_l[lo]));
            }
        }
        if bw.full() {
            drop(bw);
            out.clear();
            return false;
        }
    }
    let mut last_bits = bw.finish();
    let bsize = out.len() - body_start;
    if out.len() > limit || bsize == 0 || bsize > 0xff_ffff {
        out.clear();
        return false;
    }
    if last_bits == 0 {
        last_bits = 8;
    }
    let byte_cnt: usize = if bsize <= 255 {
        1
    } else if bsize <= 65535 {
        2
    } else {
        3
    };
    let size = bsize + 2 + byte_cnt;
    if size >= limit - base {
        out.clear();
        return false;
    }
    if byte_cnt == 1 {
        out.copy_within(body_start..body_start + bsize, base + 3);
        out.truncate(base + size);
    } else if byte_cnt == 3 {
        reserve_encoded(out, 1, limit);
        out.push(0);
        out.copy_within(body_start..body_start + bsize, base + 5);
    }
    let bflags = (((last_bits - 1) & 7)
        | (((byte_cnt as u32) - 1) << 3)
        | if is_last { 64 } else { 0 }
        | 128) as u8;
    let mut cksum = 0x5au8 ^ bflags;
    for k in 0..byte_cnt {
        let byte = ((bsize >> (k * 8)) & 255) as u8;
        cksum ^= byte;
        out[base + 2 + k] = byte;
    }
    out[base] = bflags;
    out[base + 1] = cksum;
    true
}

// Cache the newest positions for a hash in a small circular row. Once a
// search passes the row, continue along the ordinary dictionary links.
// This visits exactly the same candidates as a full row or links alone.
fn rar5_row_size(len: u64, chain: i32, use_rows: bool) -> i32 {
    if use_rows && len >= (1024 * 1024) as u64 && len <= 2147483647u64 {
        if chain == 32 {
            8
        } else {
            chain
        }
    } else {
        0
    }
}

#[inline(always)]
fn rar5_row_index(cursor: i32, row: i32) -> usize {
    (if cursor >= row { cursor - row } else { cursor }) as usize
}

#[inline(always)]
unsafe fn rar5_insert(
    head: *mut i32,
    prev: *mut i32,
    rows: *mut i32,
    h: u32,
    entry: i32,
    mask: usize,
    row: i32,
) {
    let slot = head.add(h as usize);
    let prior = *slot;
    if row != 0 {
        let cache = rows.add(h as usize * row as usize);
        let next = prior + 1;
        let cursor = if next == 2 * row { row } else { next };
        *slot = cursor;
        if rows != prev {
            *prev.add(entry as usize & mask) = if prior < 0 {
                -1
            } else {
                *cache.add(rar5_row_index(prior, row))
            };
        }
        *cache.add(rar5_row_index(cursor, row)) = entry;
    } else {
        *prev.add(entry as usize & mask) = prior;
        *slot = entry;
    }
}

unsafe fn rar5_compress(
    src: *mut u8,
    len: usize,
    dict_bits: u8,
    max_chain: i32,
    mut row: i32,
    out: &mut alloc::vec::Vec<u8>,
    span: *mut KramProgSpan,
) -> bool {
    let dict_size: usize = 131072usize << dict_bits as i32;
    // 128 KB << dict_bits
    let blk_cap: usize = RAR5_BLOCK_TOKENS as usize;
    let max_match: usize = 2048;
    // Only initialized links are reachable from the heads. A short file
    // cannot use more dictionary entries or tokens than it has bytes.
    let links: usize = if len < dict_size { len } else { dict_size };
    let entries = (1 << 16) * row as usize + if row == max_chain { 0 } else { links };
    let mut head: *mut i32 =
        malloc((((1u32 << 16) as usize + entries) as u64 * size_of::<i32>() as u64) as usize)
            .cast::<i32>();
    if head.is_null() && row != 0 {
        row = 0;
        head = malloc((((1u32 << 16) as usize + links) as u64 * size_of::<i32>() as u64) as usize)
            .cast::<i32>();
    }
    let mut tok_cap: usize = if len >= 262_144 {
        blk_cap
    } else {
        len.min(8192)
    };
    let mut toks = alloc::vec::Vec::<Rar5Tok>::new();
    if head.is_null() || toks.try_reserve_exact(tok_cap).is_err() {
        free(head.cast::<c_void>());
        return false;
    }
    let prev: *mut i32 = head.wrapping_add((1u32 << 16) as usize);
    let rows = if row == max_chain {
        prev
    } else {
        prev.add(links)
    };
    // For inputs up to 16 MiB, the unused bits below the sign bit hold
    // a four-byte fingerprint. Dictionary indices use only the low bits.
    let tag_mask = if row != 0 && len <= 1 << 24 {
        0x7f00_0000
    } else {
        0
    };
    {
        let mut i: usize = 0;
        while i < (1u32 << 16) as usize {
            *head.wrapping_add(i) = -1;
            i += 1usize;
        }
    }
    let mut old_dist: [u32; 4] = [0; 4];
    let mut last_len: u32 = 0;
    let mut pos: usize = 0;
    let mut last_rep: usize = 0;
    while pos < len {
        let mut best_len: usize = 0;
        let mut best_dist: usize = 0;
        let mut best_old: i32 = -1;
        let mut max_l: usize = len - pos;
        if max_l > max_match {
            max_l = max_match;
        }
        // 1. Check LRU old_dist[0..3] first for ultra-cheap repeat matches!
        if max_l >= 2usize {
            'cycle3: for oi in 0..4 {
                let d: u32 = *(old_dist.as_mut_ptr()).wrapping_offset(oi as isize);
                if d == 0u32 || d as usize > pos {
                    continue 'cycle3;
                }
                let a: *mut u8 = src.wrapping_add(pos).wrapping_sub(d as usize);
                let b: *mut u8 = src.wrapping_add(pos);
                if rd_u16le(a) == rd_u16le(b) {
                    let ml: usize = kram_match_len(a, b, 2usize, max_l);
                    if ml > best_len {
                        best_len = ml;
                        best_dist = d as usize;
                        best_old = oi;
                        if ml == max_l {
                            break 'cycle3;
                        }
                    }
                }
            }
        }
        // 2. Hash-chain LZSS search
        if pos + 3usize <= len {
            let (h, entry) = rar5_key(src, len, pos, tag_mask);
            let mut cursor: i32 = *head.wrapping_add(h as usize);
            let mut steps: i32 = 0;
            if best_len < 64usize {
                'cycle4: while cursor >= 0
                    && ({
                        let before = steps;
                        steps += 1;
                        before
                    }) < max_chain
                {
                    let candidate = if steps <= row {
                        *rows.add(h as usize * row as usize + rar5_row_index(cursor, row))
                    } else {
                        cursor
                    };
                    let cur = candidate & !tag_mask;
                    let dist: usize = pos - cur as usize;
                    if dist > dict_size {
                        break 'cycle4;
                    }
                    if steps < max_chain {
                        cursor = if steps < row {
                            cursor - 1
                        } else {
                            *prev.add(cur as usize & (dict_size - 1))
                        };
                    }
                    // Only distances of at most 256 can encode three bytes.
                    // Older candidates must agree on at least four bytes.
                    if dist > 256 && (candidate ^ entry) & tag_mask != 0 {
                        continue 'cycle4;
                    }
                    let a: *mut u8 = src.wrapping_offset(cur as isize);
                    let b: *mut u8 = src.wrapping_add(pos);
                    // A new distance must beat a recent one by two bytes.
                    // Reject candidates at the end of the required prefix
                    // before scanning long strings with a common start.
                    let minimum = 3
                        + usize::from(dist > 256)
                        + usize::from(dist > 8192)
                        + usize::from(dist > 262144);
                    let need = minimum.max(best_len + 1 + usize::from(best_old >= 0));
                    if need > max_l {
                        // Older candidates can only increase the distance.
                        break 'cycle4;
                    }
                    if need == 3 || rd_u32le(a.add(need - 4)) == rd_u32le(b.add(need - 4)) {
                        let ml = kram_match_len(a, b, 0, max_l);
                        if ml >= need {
                            best_len = ml;
                            best_dist = dist;
                            best_old = -1;
                            if ml == max_l {
                                break 'cycle4;
                            }
                        }
                    }
                }
            }
            rar5_insert(head, prev, rows, h, entry, dict_size - 1, row);
        }
        if best_len >= 2usize {
            // Check if match matches an LRU distance
            if best_old < 0 {
                'cycle5: for oi in 0..4 {
                    if old_dist[oi as usize] == best_dist as u32 {
                        best_old = oi;
                        break 'cycle5;
                    }
                }
            }
            if best_old == 0 && best_len as u32 == last_len && last_len > 0u32 {
                toks.push(Rar5Tok {
                    lsym: 257u16,
                    len: best_len as u16,
                    dist: best_dist as u32,
                });
            } else if best_old >= 0 {
                let idx = best_old as usize;
                let d = old_dist[idx];
                for k in (1..=idx).rev() {
                    old_dist[k] = old_dist[k - 1];
                }
                old_dist[0] = d;
                last_len = best_len as u32;
                toks.push(Rar5Tok {
                    lsym: (258 + idx) as u16,
                    len: best_len as u16,
                    dist: d,
                });
            } else {
                let bonus: u32 = u32::from(best_dist > 256)
                    + u32::from(best_dist > 8192)
                    + u32::from(best_dist > 262144);
                let adj_len: u32 = best_len as u32 - bonus;
                let ls = rar5_len_to_slot(adj_len);
                toks.push(Rar5Tok {
                    lsym: (262 + ls.slot) as u16,
                    len: adj_len as u16,
                    dist: best_dist as u32,
                });
                old_dist[3] = old_dist[2];
                old_dist[2] = old_dist[1];
                old_dist[1] = old_dist[0];
                old_dist[0] = best_dist as u32;
                last_len = best_len as u32;
            }
            // Insert skipped positions into hash table
            let ins_lim: usize = if best_len < 64usize {
                best_len
            } else {
                16usize
            };
            let mut k: usize = 1;
            while k < ins_lim && pos + k + 3usize <= len {
                let (h, entry) = rar5_key(src, len, pos + k, tag_mask);
                rar5_insert(head, prev, rows, h, entry, dict_size - 1, row);
                k += 1usize;
            }
            pos += best_len;
        } else {
            toks.push(Rar5Tok {
                lsym: u16::from(*src.add(pos)),
                len: 0u16,
                dist: 0u32,
            });
            pos += 1usize;
        }
        if toks.len() == tok_cap {
            if tok_cap == blk_cap {
                let keep = rar5_emit_block(out, len, &toks, pos >= len);
                toks.clear();
                if !keep {
                    break;
                }
            } else if pos < len {
                let next_cap = (tok_cap * 2).min(blk_cap);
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
    if !toks.is_empty() {
        rar5_emit_block(out, len, &toks, true);
    }
    if !span.is_null() && len > last_rep {
        kram_prog_span_add(span, (len - last_rep) as u64);
    }
    free(head.cast::<c_void>());
    true
}

// RAR5 Archive Writer (Pack)
unsafe fn rar5_append_block(arc: *mut KramBuf, body: *mut u8, body_len: usize) {
    let mut sz_vint: KramBuf = unsafe { core::mem::zeroed() };
    buf_init_cap(&raw mut sz_vint, 12usize);
    buf_write_uvarint(&raw mut sz_vint, body_len as u64);
    let mut crc: u32 = kram_crc32_update(0u32, sz_vint.data, sz_vint.len);
    crc = kram_crc32_update(crc, body, body_len);
    buf_append_u32le(arc, crc);
    buf_append(arc, sz_vint.data.cast::<c_void>(), sz_vint.len);
    buf_append(arc, body.cast::<c_void>(), body_len);
    buf_free(&raw mut sz_vint);
}

unsafe fn rar5_pick_dict_bits(mode: i32, size: u64) -> u8 {
    let mut db: u8 = 0;
    let max_db: u8 = (if mode == MODE_FAST {
        1
    } else {
        if mode == MODE_BALANCED {
            2
        } else {
            4
        }
    }) as u8;
    while (db as i32) < max_db as i32 && (131072u64 << db as i32) < size {
        db += 1u8;
    }
    db
}

unsafe fn rar_write_bytes(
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

// The bytes stay in the slot until they are compressed.
unsafe extern "C" fn pipe_rar5_read(i: usize, slot: *mut c_void, arg: *mut c_void) -> bool {
    let file = &*(*(*arg.cast::<RarPackCtx>()).list).items.add(i);
    let raw = &mut (*slot.cast::<RarPackWork>()).comp;
    if !read_input(file, raw) {
        fprintf!(
            error_stream(),
            cstr!("Error compressing file for RAR5: %s\n"),
            file.full_path
        );
        return false;
    }
    true
}

unsafe extern "C" fn pipe_rar5_compress(
    _i: usize,
    slot: *mut c_void,
    held_bytes: *mut u64,
    arg: *mut c_void,
) -> bool {
    let ctx: *mut RarPackCtx = arg.cast::<RarPackCtx>();
    let w: *mut RarPackWork = slot.cast::<RarPackWork>();
    let mut raw = (*w).comp;
    buf_init(&raw mut (*w).comp);
    (*w).raw_size = raw.len as u64;
    (*w).crc = kram_crc32(raw.data, raw.len);
    (*w).method = 0u8;
    (*w).dict_bits = 0u8;
    if raw.len > 0usize {
        // Choose dictionary power: 128 KB (0), 256 KB (1), 512 KB (2), 1 MB (3), 2 MB (4)
        let db: u8 = rar5_pick_dict_bits((*ctx).mode, raw.len as u64);
        let mut row = rar5_row_size(raw.len as u64, (*ctx).chain, (*ctx).use_rows);
        // Plain text has few distinct triples. Its short, nearby matches
        // work well with compact links instead of a full row for each hash.
        if row != 0 && raw.bytes()[raw.len / 2..][..8192].is_ascii() {
            row = 0;
        }
        let mut c = alloc::vec::Vec::new();
        if raw.len as u64 >= KRAM_BIG_FILE && kram_looks_packed(raw.bytes(), 17 + i32::from(db)) {
            kram_prog_span_add((*ctx).span, raw.len as u64);
        } else if !rar5_compress(
            raw.data,
            raw.len,
            db,
            (*ctx).chain,
            row,
            &mut c,
            (*ctx).span,
        ) {
            buf_free(&raw mut raw);
            return false;
        }
        // A discarded trial leaves an empty buffer. The original data
        // and its CRC are still available to the store path below.
        if !c.is_empty() {
            (*w).comp = KramBuf::from_vec(c);
            (*w).method = 3u8;
            (*w).dict_bits = db;
            buf_free(&raw mut raw);
            kram_prog_span_add((*ctx).span, 4096u64);
            *held_bytes = (*w).comp.cap as u64;
            (*w).ok = true;
            return true;
        }
    }
    kram_prog_span_add((*ctx).span, 4096u64);
    (*w).comp = raw;
    (*w).method = 0u8;
    (*w).dict_bits = 0u8;
    *held_bytes = (*w).comp.cap as u64;
    (*w).ok = true;
    true
}

fn rar5_split_stem_ext(path: &[u8]) -> (alloc::vec::Vec<u8>, alloc::vec::Vec<u8>) {
    let (file_start, ext_dot) = rar_path_split(path);
    let ext = if ext_dot < path.len() {
        path[ext_dot..].to_vec()
    } else {
        b".rar".to_vec()
    };
    let mut stem_end = ext_dot;
    // Strip an existing `.part<digits>` suffix so we don't produce `.part01.part01.rar`.
    let file_stem = &path[file_start..ext_dot];
    if let Some(pdot) = file_stem.iter().rposition(|&b| b == b'.') {
        let tail = &file_stem[pdot + 1..];
        if tail.len() > 4
            && tail[..4].eq_ignore_ascii_case(b"part")
            && tail[4..].iter().all(|b| b.is_ascii_digit())
        {
            stem_end = file_start + pdot;
        }
    }
    (path[..stem_end].to_vec(), ext)
}

fn rar5_part_name(stem: &[u8], ext: &[u8], num_1based: usize, min_width: usize) -> alloc::vec::Vec<u8> {
    let mut rev = [0u8; 32];
    let mut n = num_1based;
    let mut len = 0usize;
    while n > 0 {
        rev[len] = b'0' + (n % 10) as u8;
        n /= 10;
        len += 1;
    }
    let width = len.max(min_width);
    let mut out = alloc::vec::Vec::with_capacity(stem.len() + 5 + width + ext.len());
    out.extend_from_slice(stem);
    out.extend_from_slice(b".part");
    for _ in len..width {
        out.push(b'0');
    }
    for i in (0..len).rev() {
        out.push(rev[i]);
    }
    out.extend_from_slice(ext);
    out
}

unsafe fn rar5_build_main_block(blk: *mut KramBuf, is_vol: bool, vol_idx: u64) {
    let mut body: KramBuf = core::mem::zeroed();
    buf_init_cap(&raw mut body, 24);
    buf_write_uvarint(&raw mut body, 1); // Main header
    buf_write_uvarint(&raw mut body, 0); // common flags
    let aflags = if is_vol {
        1u64 | if vol_idx > 0 { 2 } else { 0 }
    } else {
        0
    };
    buf_write_uvarint(&raw mut body, aflags);
    if is_vol && vol_idx > 0 {
        buf_write_uvarint(&raw mut body, vol_idx);
    }
    (*blk).len = 0;
    rar5_append_block(blk, body.data, body.len);
    buf_free(&raw mut body);
}

unsafe fn rar5_build_end_block(blk: *mut KramBuf, next_vol: bool) {
    let mut end_body: [u8; 3] = [5u8, 0u8, u8::from(next_vol)];
    (*blk).len = 0;
    rar5_append_block(blk, end_body.as_mut_ptr(), 3);
}

unsafe fn rar5_build_file_block(
    fh: *mut KramBuf,
    blk: *mut KramBuf,
    name: *mut i8,
    nlen: usize,
    mtime_unix: u32,
    raw_size: u64,
    crc: u32,
    method: u8,
    dict_bits: u8,
    part_len: u64,
    split_before: bool,
    split_after: bool,
) {
    (*fh).len = 0;
    buf_write_uvarint(fh, 2); // File header
    let hflags = 2u64
        | if split_before { 8 } else { 0 }
        | if split_after { 16 } else { 0 };
    buf_write_uvarint(fh, hflags);
    buf_write_uvarint(fh, part_len);
    let fflags = 2u64 | if !split_after { 4 } else { 0 };
    buf_write_uvarint(fh, fflags);
    buf_write_uvarint(fh, raw_size);
    buf_write_uvarint(fh, 32); // normal file attributes
    buf_append_u32le(fh, mtime_unix);
    if !split_after {
        buf_append_u32le(fh, crc);
    }
    let comp_info: u64 = (method as u64) << 7 | (dict_bits as u64) << 10;
    buf_write_uvarint(fh, comp_info);
    buf_write_uvarint(fh, 0); // host_os = Windows
    buf_write_uvarint(fh, nlen as u64);
    buf_append(fh, name.cast::<c_void>(), nlen);
    (*blk).len = 0;
    rar5_append_block(blk, (*fh).data, (*fh).len);
}

// Single-pass native RAR5 multi-volume writer (.part01.rar, .part02.rar, ...).
pub(crate) struct RarMultiOut {
    output_path: alloc::ffi::CString,
    stem: alloc::vec::Vec<u8>,
    ext: alloc::vec::Vec<u8>,
    width: usize,
    split_bytes: u64,
    vol_idx: u64,
    vol_written: u64,
    vol_header_len: u64,
    cur: KramOutput,
    cur_path: Option<alloc::ffi::CString>,
    finished: alloc::vec::Vec<alloc::ffi::CString>,
}

impl RarMultiOut {
    const END_BLOCK_LEN: u64 = 8; // 4-byte CRC + 1-byte size(3) + 3-byte body

    unsafe fn open(output_path: *mut i8, total_raw: u64, split_bytes: u64) -> Option<Self> {
        let bytes = core::ffi::CStr::from_ptr(output_path).to_bytes();
        let out_cs = alloc::ffi::CString::new(bytes).ok()?;
        let (stem, ext) = rar5_split_stem_ext(bytes);
        let est_vols = total_raw.div_ceil(split_bytes).max(2);
        let width = if est_vols >= 1000 {
            4
        } else if est_vols >= 100 {
            3
        } else {
            2
        };
        if output_exists(output_path) {
            tell_exists(output_path);
            return None;
        }
        let mut m = Self {
            output_path: out_cs,
            stem,
            ext,
            width,
            split_bytes,
            vol_idx: 0,
            vol_written: 0,
            vol_header_len: 0,
            cur: core::mem::zeroed(),
            cur_path: None,
            finished: alloc::vec::Vec::new(),
        };
        if !m.open_volume(0) {
            return None;
        }
        Some(m)
    }

    unsafe fn open_volume(&mut self, vol_idx: u64) -> bool {
        if vol_idx as usize >= RAR_MAX_VOLUMES {
            return false;
        }
        let name = rar5_part_name(&self.stem, &self.ext, vol_idx as usize + 1, self.width);
        let Ok(cs) = alloc::ffi::CString::new(name) else {
            return false;
        };
        if !kram_output_open(&raw mut self.cur, cs.as_ptr().cast_mut()) {
            return false;
        }
        self.cur_path = Some(cs);
        self.vol_idx = vol_idx;
        self.vol_written = 0;

        let mut hdr: KramBuf = core::mem::zeroed();
        buf_init_cap(&raw mut hdr, 32);
        rar5_build_main_block(&raw mut hdr, true, vol_idx);
        let ok = kram_write_parts(self.cur.fp, RAR5_SIG.as_ptr().cast_mut(), RAR5_SIG.len())
            && kram_write_parts(self.cur.fp, hdr.data, hdr.len);
        let written = (RAR5_SIG.len() + hdr.len) as u64;
        buf_free(&raw mut hdr);
        if !ok {
            return false;
        }
        self.vol_written = written;
        self.vol_header_len = written;
        true
    }

    unsafe fn rollover(&mut self, archive_size: *mut u64) -> bool {
        let mut end_blk: KramBuf = core::mem::zeroed();
        buf_init_cap(&raw mut end_blk, 16);
        rar5_build_end_block(&raw mut end_blk, true);
        let ok = rar_write_bytes(self.cur.fp, end_blk.data.cast(), end_blk.len, archive_size);
        buf_free(&raw mut end_blk);
        if !ok {
            return false;
        }
        let Some(cs) = self.cur_path.take() else {
            return false;
        };
        self.cur.path = cs.as_ptr().cast_mut();
        if !kram_output_finish(&raw mut self.cur, 0, 0) {
            return false;
        }
        self.finished.push(cs);
        let next_idx = self.vol_idx + 1;
        if !self.open_volume(next_idx) {
            return false;
        }
        *archive_size += self.vol_header_len;
        true
    }

    unsafe fn emit_file(
        &mut self,
        fh: *mut KramBuf,
        blk: *mut KramBuf,
        name: *mut i8,
        nlen: usize,
        mtime_unix: u32,
        w: &RarPackWork,
        archive_size: *mut u64,
    ) -> bool {
        let total = w.comp.len;
        let mut sent = 0usize;
        loop {
            let rem = total - sent;
            let split_before = sent > 0;
            // Try emitting the remaining bytes as the final part first.
            rar5_build_file_block(
                fh,
                blk,
                name,
                nlen,
                mtime_unix,
                w.raw_size,
                w.crc,
                w.method,
                w.dict_bits,
                rem as u64,
                split_before,
                false,
            );
            let room = self
                .split_bytes
                .saturating_sub(self.vol_written + Self::END_BLOCK_LEN);
            if ((*blk).len as u64).saturating_add(rem as u64) <= room {
                if !rar_write_bytes(self.cur.fp, (*blk).data.cast(), (*blk).len, archive_size)
                    || (rem != 0
                        && !rar_write_bytes(
                            self.cur.fp,
                            w.comp.data.add(sent).cast(),
                            rem,
                            archive_size,
                        ))
                {
                    return false;
                }
                self.vol_written += (*blk).len as u64 + rem as u64;
                return true;
            }
            // Check how much room a split-after header needs.
            rar5_build_file_block(
                fh,
                blk,
                name,
                nlen,
                mtime_unix,
                w.raw_size,
                w.crc,
                w.method,
                w.dict_bits,
                rem as u64,
                split_before,
                true,
            );
            let need_min = (*blk).len as u64 + u64::from(rem != 0);
            if need_min > room && self.vol_written > self.vol_header_len {
                if !self.rollover(archive_size) {
                    return false;
                }
                continue;
            }
            // Compute the exact slice that fits in this volume.
            let mut take = if room > (*blk).len as u64 {
                (room - (*blk).len as u64).min(rem as u64) as usize
            } else if rem != 0 {
                // Pathological tiny split_bytes < filename length: still make progress.
                1
            } else {
                0
            };
            let split_after = take < rem;
            rar5_build_file_block(
                fh,
                blk,
                name,
                nlen,
                mtime_unix,
                w.raw_size,
                w.crc,
                w.method,
                w.dict_bits,
                take as u64,
                split_before,
                split_after,
            );
            // If the header grew (e.g. from CRC32 or varint width), trim `take` slightly.
            if split_after && ((*blk).len as u64 + take as u64) > room && take > 1 {
                let over = ((*blk).len as u64 + take as u64 - room) as usize;
                take = take.saturating_sub(over).max(1);
                rar5_build_file_block(
                    fh,
                    blk,
                    name,
                    nlen,
                    mtime_unix,
                    w.raw_size,
                    w.crc,
                    w.method,
                    w.dict_bits,
                    take as u64,
                    split_before,
                    true,
                );
            }
            if !rar_write_bytes(self.cur.fp, (*blk).data.cast(), (*blk).len, archive_size)
                || (take != 0
                    && !rar_write_bytes(
                        self.cur.fp,
                        w.comp.data.add(sent).cast(),
                        take,
                        archive_size,
                    ))
            {
                return false;
            }
            self.vol_written += (*blk).len as u64 + take as u64;
            sent += take;
            if !split_after {
                return true;
            }
            if !self.rollover(archive_size) {
                return false;
            }
        }
    }

    unsafe fn finish(
        &mut self,
        expected_files: usize,
        expected_bytes: u64,
        archive_size: *mut u64,
    ) -> Option<(usize, *mut i8)> {
        let mut end_blk: KramBuf = core::mem::zeroed();
        buf_init_cap(&raw mut end_blk, 16);
        rar5_build_end_block(&raw mut end_blk, false);
        let wrote_end = rar_write_bytes(self.cur.fp, end_blk.data.cast(), end_blk.len, archive_size);
        buf_free(&raw mut end_blk);
        if !wrote_end {
            self.abort();
            return None;
        }
        if self.vol_idx == 0 {
            // Everything fit in one volume: rewrite main header as single-volume and save to output_path.
            let mut main_blk: KramBuf = core::mem::zeroed();
            buf_init_cap(&raw mut main_blk, 16);
            rar5_build_main_block(&raw mut main_blk, false, 0);
            let patched = fflush(self.cur.fp) == 0
                && _fseeki64(self.cur.fp, RAR5_SIG.len() as i64, 0) == 0
                && fwrite(main_blk.data.cast(), 1, main_blk.len, self.cur.fp) == main_blk.len
                && _fseeki64(self.cur.fp, 0, 2) == 0;
            buf_free(&raw mut main_blk);
            if !patched {
                self.abort();
                return None;
            }
            self.cur_path = None;
            self.cur.path = self.output_path.as_ptr().cast_mut();
            if !kram_output_finish(&raw mut self.cur, expected_files, expected_bytes) {
                return None;
            }
            return Some((1, self.output_path.as_ptr().cast_mut()));
        }
        let Some(cs) = self.cur_path.take() else {
            self.abort();
            return None;
        };
        self.cur.path = cs.as_ptr().cast_mut();
        if !kram_output_finish(&raw mut self.cur, 0, 0) {
            self.abort();
            return None;
        }
        self.finished.push(cs);
        let first = self.finished[0].as_ptr().cast_mut();
        if !kram_verify_multi_archive(first, expected_files, expected_bytes) {
            self.abort();
            return None;
        }
        Some((self.finished.len(), first))
    }

    unsafe fn abort(&mut self) {
        if !self.cur.fp.is_null() {
            if let Some(ref cs) = self.cur_path {
                self.cur.path = cs.as_ptr().cast_mut();
            }
            kram_output_abort(&raw mut self.cur);
        }
        self.cur_path = None;
        kram_delete_paths(&self.finished);
        self.finished.clear();
    }
}

unsafe extern "C" fn pipe_rar5_emit(i: usize, slot: *mut c_void, arg: *mut c_void) -> bool {
    let ctx: *mut RarPackCtx = arg.cast::<RarPackCtx>();
    let w: *mut RarPackWork = slot.cast::<RarPackWork>();
    let item: *mut KramInFile = (*(*ctx).list).items.wrapping_add(i);
    let name: *mut i8 = (*item).rel_path;
    let nlen: usize = strlen(name);
    if !(*ctx).multi.is_null() {
        if !(*(*ctx).multi).emit_file(
            &raw mut (*ctx).fh,
            &raw mut (*ctx).blk,
            name,
            nlen,
            (*item).mtime_unix,
            &*w,
            &raw mut (*ctx).archive_size,
        ) {
            return false;
        }
        (*ctx).total_raw += (*w).raw_size;
        return true;
    }
    rar5_build_file_block(
        &raw mut (*ctx).fh,
        &raw mut (*ctx).blk,
        name,
        nlen,
        (*item).mtime_unix,
        (*w).raw_size,
        (*w).crc,
        (*w).method,
        (*w).dict_bits,
        (*w).comp.len as u64,
        false,
        false,
    );
    if !rar_write_bytes(
        (*ctx).fp,
        (*ctx).blk.data as *mut c_void,
        (*ctx).blk.len,
        &raw mut (*ctx).archive_size,
    ) || !rar_write_bytes(
        (*ctx).fp,
        (*w).comp.data as *mut c_void,
        (*w).comp.len,
        &raw mut (*ctx).archive_size,
    ) {
        return false;
    }
    (*ctx).total_raw += (*w).raw_size;
    true
}

unsafe extern "C" fn pipe_rar5_free(slot: *mut c_void) {
    let w: *mut RarPackWork = slot.cast::<RarPackWork>();
    buf_free(&raw mut (*w).comp);
}

pub(crate) unsafe fn rar_arc_pack_list(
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
    let split_bytes = kram_split_bytes();
    let mut out_file: KramOutput = unsafe { core::mem::zeroed() };
    let mut multi_out: Option<RarMultiOut> = None;
    let mut est_raw: u64 = 0;
    for i in 0..fl.count {
        est_raw = est_raw.saturating_add((*fl.items.wrapping_add(i)).size);
    }
    if split_bytes != 0 {
        multi_out = RarMultiOut::open(output_path, est_raw, split_bytes);
        if multi_out.is_none() {
            return false;
        }
    } else if !kram_output_open(&raw mut out_file, output_path) {
        return false;
    }
    let costs: *mut u64 =
        malloc((fl.count as u64 * size_of::<u64>() as u64) as usize).cast::<u64>();
    if costs.is_null() {
        if let Some(ref mut m) = multi_out {
            m.abort();
        } else {
            kram_output_abort(&raw mut out_file);
        }
        return false;
    }
    let chain: i32 = if mode == MODE_FAST {
        12
    } else {
        if mode == MODE_BALANCED {
            32
        } else {
            96
        }
    };
    let available = kram_format_budget(384);
    let use_rows = available >= 128 << 20;
    // Short searches benefit less from overlapping more dictionaries.
    let budget = available.min(match mode {
        MODE_FAST => 96 << 20,
        MODE_BALANCED => 160 << 20,
        _ => 384 << 20,
    });
    let mut total_units: u64 = 0;
    {
        let mut i: usize = 0;
        while i < fl.count {
            let sz: u64 = (*fl.items.wrapping_add(i)).size;
            let db: u8 = (if sz != 0 {
                rar5_pick_dict_bits(mode, sz) as i32
            } else {
                0
            }) as u8;
            total_units += sz + 4096u64;
            let row: i32 = rar5_row_size(sz, chain, use_rows);
            let dictionary = 131072u64 << db;
            let positions =
                (1u64 << 16) * row as u64 + if row == chain { 0 } else { dictionary.min(sz) };
            let tokens: u64 = if sz < RAR5_BLOCK_TOKENS as u64 {
                sz
            } else {
                RAR5_BLOCK_TOKENS as u64
            };
            let scratch: u64 = ((1u32 << 16) as u64 + positions) * size_of::<i32>() as u64
                + tokens * size_of::<Rar5Tok>() as u64;
            *costs.wrapping_add(i) = sz + (sz >> 1) + (if sz != 0 { scratch } else { 16384u64 });
            i += 1usize;
        }
    }
    let mut span: KramProgSpan = unsafe { core::mem::zeroed() };
    kram_prog_span_init(
        &raw mut span,
        0.02f64,
        0.94f64,
        total_units,
        cstr!("Compressing RAR5 entries..."),
    );
    let mut ctx: RarPackCtx = unsafe { core::mem::zeroed() };
    memset(&raw mut ctx as *mut c_void, 0, size_of::<RarPackCtx>());
    ctx.list = &raw mut fl;
    ctx.mode = mode;
    ctx.chain = chain;
    ctx.use_rows = use_rows;
    ctx.span = &raw mut span;
    ctx.fp = out_file.fp;
    ctx.multi = multi_out
        .as_mut()
        .map_or(ptr::null_mut(), |m| m as *mut RarMultiOut);
    buf_init_cap(&raw mut ctx.blk, 256usize);
    buf_init_cap(&raw mut ctx.fh, 256usize);
    'fail: {
        if let Some(ref m) = multi_out {
            ctx.archive_size = m.vol_header_len;
        } else {
            // 1. RAR5 Signature + 2. Main Archive Header (type=1, flags=0, archive_flags=0)
            let mut main_body: [u8; 3] = [1u8, 0u8, 0u8];
            buf_append(
                &raw mut ctx.blk,
                RAR5_SIG.as_ptr().cast::<c_void>(),
                RAR5_SIG.len(),
            );
            rar5_append_block(
                &raw mut ctx.blk,
                main_body.as_mut_ptr(),
                size_of::<[u8; 3]>(),
            );
            if !rar_write_bytes(
                out_file.fp,
                ctx.blk.data.cast::<c_void>(),
                ctx.blk.len,
                &raw mut ctx.archive_size,
            ) {
                free(costs.cast::<c_void>());
                break 'fail;
            }
        }
        let ok: bool = kram_ordered_pipeline(
            fl.count,
            total_units,
            size_of::<RarPackWork>(),
            costs,
            budget,
            SlotOps {
                remote: fl.remote,
                read: pipe_rar5_read,
                produce: pipe_rar5_compress,
                emit: pipe_rar5_emit,
                cleanup: pipe_rar5_free,
            },
            &raw mut ctx as *mut c_void,
        );
        free(costs.cast::<c_void>());
        if !ok {
            break 'fail;
        }
        let (wrote, vols, shown_path) = if let Some(ref mut m) = multi_out {
            match m.finish(fl.count, ctx.total_raw, &raw mut ctx.archive_size) {
                Some((v, p)) => (true, v, p),
                None => (false, 0, output_path),
            }
        } else {
            // 4. End-of-Archive Header (type=5, flags=0, end_flags=0)
            let mut end_body: [u8; 3] = [5u8, 0u8, 0u8];
            ctx.blk.len = 0usize;
            rar5_append_block(
                &raw mut ctx.blk,
                end_body.as_mut_ptr(),
                size_of::<[u8; 3]>(),
            );
            if !rar_write_bytes(
                out_file.fp,
                ctx.blk.data.cast::<c_void>(),
                ctx.blk.len,
                &raw mut ctx.archive_size,
            ) {
                break 'fail;
            }
            (
                kram_output_finish(&raw mut out_file, fl.count, ctx.total_raw),
                1,
                output_path,
            )
        };
        buf_free(&raw mut ctx.fh);
        buf_free(&raw mut ctx.blk);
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
            if vols > 1 {
                printf!(cstr!("Packed RAR5 %zu files into %zu volumes (%.2f MB -> %.2f MB, %.2f%%) in %.2fs (%.1f MB/s) -> %s\n"), fl.count, vols, mb, ctx.archive_size as f64 / 1048576.0f64, ratio, elapsed, if elapsed > 0.0f64 { mb / elapsed } else { 0.0f64 }, shown_path);
            } else {
                printf!(cstr!("Packed RAR5 %zu files (%.2f MB -> %.2f MB, %.2f%%) in %.2fs (%.1f MB/s) -> %s\n"), fl.count, mb, ctx.archive_size as f64 / 1048576.0f64, ratio, elapsed, if elapsed > 0.0f64 { mb / elapsed } else { 0.0f64 }, shown_path);
            }
        }
        return wrote;
    }
    buf_free(&raw mut ctx.fh);
    buf_free(&raw mut ctx.blk);
    if let Some(ref mut m) = multi_out {
        m.abort();
    } else {
        kram_output_abort(&raw mut out_file);
    }
    false
}

pub(crate) unsafe fn rar_arc_pack(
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
    let ok: bool = rar_arc_pack_list(&raw mut fl, output_path, mode, stats, quiet);
    kram_in_list_free(&raw mut fl);
    ok
}
// 404
const RAR4_LEN_DECODE: [u8; 28] = [
    0u8, 1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8, 8u8, 10u8, 12u8, 14u8, 16u8, 20u8, 24u8, 28u8, 32u8,
    40u8, 48u8, 56u8, 64u8, 80u8, 96u8, 112u8, 128u8, 160u8, 192u8, 224u8,
];
const RAR4_LEN_BITS: [u8; 28] = [
    0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 1u8, 1u8, 1u8, 1u8, 2u8, 2u8, 2u8, 2u8, 3u8, 3u8, 3u8,
    3u8, 4u8, 4u8, 4u8, 4u8, 5u8, 5u8, 5u8, 5u8,
];
const RAR4_SD_DECODE: [u8; 8] = [0u8, 4u8, 8u8, 16u8, 32u8, 64u8, 128u8, 192u8];
const RAR4_SD_BITS: [u8; 8] = [2u8, 2u8, 3u8, 4u8, 5u8, 6u8, 6u8, 6u8];

unsafe fn rar4_dec_reset(st: &mut Rar4DecState) {
    if st.win.is_null() {
        st.win = calloc(1usize, RAR4_WIN_SIZE).cast::<u8>();
    }
    // 4 MB
    st.win_pos = 0usize;
    st.old_dist = [0; 4];
    st.last_len = 0u32;
    st.low_dist_rep = 0u32;
    st.prev_low_dist = 0u32;
    st.old_table.fill(0);
    st.tables_ready = false;
}

unsafe fn rar4_read_tables(br: &mut RarBr, src: &[u8], st: &mut Rar4DecState) -> bool {
    st.tables_ready = false;
    // Align to byte boundary
    br.align_byte();
    if br.bit_pos + 2 > br.bit_limit {
        return false;
    }
    if br.get(src, 1) != 0u32 {
        fprintf!(
            error_stream(),
            cstr!("Error: RAR4 PPMd block unsupported\n")
        );
        return false;
    }
    if br.get(src, 1) == 0 {
        st.old_table.fill(0);
    }
    let mut table = st.old_table;
    if !read_table_lengths(br, src, &mut st.bd, &mut table) {
        return false;
    }
    st.old_table = table;
    let ok = if st.tables_init {
        st.ld.assume_init_mut().build(&table[0..299], 15)
            && st.dd.assume_init_mut().build(&table[299..359], 15)
            && st.ldd.assume_init_mut().build(&table[359..376], 15)
            && st.rd.assume_init_mut().build(&table[376..404], 15)
    } else {
        KramHuffDec::build_uninit(&mut st.ld, &table[0..299], 15)
            && KramHuffDecSmall::build_uninit(&mut st.dd, &table[299..359], 15)
            && KramHuffDecSmall::build_uninit(&mut st.ldd, &table[359..376], 15)
            && KramHuffDecSmall::build_uninit(&mut st.rd, &table[376..404], 15)
    };
    if !ok {
        return false;
    }
    st.low_dist_rep = 0u32;
    st.tables_init = true;
    st.tables_ready = true;
    true
}

unsafe fn rar4_decompress_v29(
    st: &mut Rar4DecState,
    src_ptr: *mut u8,
    src_len: usize,
    unp_size: usize,
    solid: bool,
    keep_history: bool,
    out: *mut KramBuf,
) -> bool {
    if keep_history {
        if !solid || st.win.is_null() {
            rar4_dec_reset(st);
        }
        if st.win.is_null() {
            return false;
        }
    }
    buf_reserve(out, unp_size);
    let win_mask = RAR4_WIN_SIZE - 1;
    let src_slice = if src_len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(src_ptr, src_len)
    };
    let dst = core::slice::from_raw_parts_mut(
        if unp_size == 0 {
            core::ptr::NonNull::<core::mem::MaybeUninit<u8>>::dangling().as_ptr()
        } else {
            (*out).data.cast::<core::mem::MaybeUninit<u8>>()
        },
        unp_size,
    );
    let mut br = RarBr::new(src_slice, 0, src_len, src_len * 8);
    if (!solid || !st.tables_ready) && !rar4_read_tables(&mut br, src_slice, st) {
        return false;
    }
    let mut out_pos: usize = 0;
    let mut old_dist = if keep_history { st.old_dist } else { [0u32; 4] };
    let mut last_len = if keep_history { st.last_len } else { 0u32 };
    let mut low_dist_rep = if keep_history { st.low_dist_rep } else { 0u32 };
    let mut prev_low_dist = if keep_history {
        st.prev_low_dist
    } else {
        0u32
    };
    let mut win_pos = if keep_history { st.win_pos } else { 0usize };
    let win = st.win;
    while out_pos < unp_size {
        let mut need_tables = false;
        {
            let ld = st.ld.assume_init_ref();
            let dd = st.dd.assume_init_ref();
            let ldd = st.ldd.assume_init_ref();
            let rd = st.rd.assume_init_ref();
            while out_pos < unp_size {
                let sym = br.huff_decode(src_slice, ld);
                if sym < 0 || br.bit_pos > br.bit_limit {
                    return false;
                }
                if sym < 256 {
                    let b = sym as u8;
                    dst[out_pos].write(b);
                    out_pos += 1;
                    if keep_history {
                        *win.add(win_pos) = b;
                        win_pos = (win_pos + 1) & win_mask;
                    }
                } else if sym == 256 {
                    // Only 1 starts a new table in this file. Both 00 and 01 would
                    // end the file before we reached its declared size.
                    if br.bit_pos >= br.bit_limit || br.get(src_slice, 1) == 0 {
                        return false;
                    }
                    need_tables = true;
                    break;
                } else if sym == 257 {
                    fprintf!(
                        error_stream(),
                        cstr!("Error: RAR4 VM filter block unsupported\n")
                    );
                    return false;
                } else {
                    let mut mlen: u32;
                    let mut dist: u32;
                    if sym == 258 {
                        dist = old_dist[0];
                        mlen = last_len;
                    } else if sym < 263 {
                        let idx = (sym - 259) as usize;
                        dist = old_dist[idx];
                        for k in (1..=idx).rev() {
                            old_dist[k] = old_dist[k - 1];
                        }
                        old_dist[0] = dist;
                        let rslot = br.huff_decode_small(src_slice, rd);
                        if !(0..28).contains(&rslot) {
                            return false;
                        }
                        let rs = rslot as usize;
                        mlen = u32::from(RAR4_LEN_DECODE[rs])
                            + 2
                            + br.get(src_slice, u32::from(RAR4_LEN_BITS[rs]));
                        if br.bit_pos > br.bit_limit {
                            return false;
                        }
                        last_len = mlen;
                    } else if sym < 271 {
                        let s = (sym - 263) as usize;
                        dist = u32::from(RAR4_SD_DECODE[s])
                            + br.get(src_slice, u32::from(RAR4_SD_BITS[s]))
                            + 1;
                        if br.bit_pos > br.bit_limit {
                            return false;
                        }
                        mlen = 2;
                        old_dist[3] = old_dist[2];
                        old_dist[2] = old_dist[1];
                        old_dist[1] = old_dist[0];
                        old_dist[0] = dist;
                        last_len = mlen;
                    } else {
                        let lslot = (sym - 271) as usize;
                        if lslot >= 28 {
                            return false;
                        }
                        mlen = u32::from(RAR4_LEN_DECODE[lslot])
                            + 3
                            + br.get(src_slice, u32::from(RAR4_LEN_BITS[lslot]));
                        let dslot = br.huff_decode_small(src_slice, dd);
                        if !(0..60).contains(&dslot) {
                            return false;
                        }
                        let ds = dslot as u32;
                        let bits = if ds < 4 { 0 } else { (ds - 2) >> 1 };
                        let base = if ds < 4 { ds } else { (2 | (ds & 1)) << bits };
                        dist = base + 1;
                        if bits > 0 {
                            if dslot > 9 {
                                if bits > 4 {
                                    dist += br.get(src_slice, bits - 4) << 4;
                                }
                                if low_dist_rep > 0 {
                                    low_dist_rep -= 1;
                                    dist += prev_low_dist;
                                } else {
                                    let ld_sym = br.huff_decode_small(src_slice, ldd);
                                    if !(0..17).contains(&ld_sym) {
                                        return false;
                                    }
                                    if ld_sym == 16 {
                                        low_dist_rep = 15;
                                        dist += prev_low_dist;
                                    } else {
                                        dist += ld_sym as u32;
                                        prev_low_dist = ld_sym as u32;
                                    }
                                }
                            } else {
                                dist += br.get(src_slice, bits);
                            }
                        }
                        if br.bit_pos > br.bit_limit {
                            return false;
                        }
                        if dist >= 8192 {
                            mlen += 1;
                            if dist >= 262144 {
                                mlen += 1;
                            }
                        }
                        old_dist[3] = old_dist[2];
                        old_dist[2] = old_dist[1];
                        old_dist[1] = old_dist[0];
                        old_dist[0] = dist;
                        last_len = mlen;
                    }
                    if dist == 0 || dist as usize > RAR4_WIN_SIZE || mlen == 0 {
                        return false;
                    }
                    let length = (mlen as usize).min(unp_size - out_pos);
                    if keep_history {
                        for _ in 0..length {
                            let byte = *win.add(win_pos.wrapping_sub(dist as usize) & win_mask);
                            dst[out_pos].write(byte);
                            out_pos += 1;
                            *win.add(win_pos) = byte;
                            win_pos = (win_pos + 1) & win_mask;
                        }
                    } else {
                        copy_match_raw(
                            dst.as_mut_ptr().cast::<u8>(),
                            out_pos,
                            dist as usize,
                            length,
                        );
                        out_pos += length;
                    }
                }
            }
        }
        if need_tables {
            if !rar4_read_tables(&mut br, src_slice, st) {
                return false;
            }
            low_dist_rep = 0;
        }
    }
    if keep_history {
        st.win_pos = win_pos;
        st.old_dist = old_dist;
        st.last_len = last_len;
        st.low_dist_rep = low_dist_rep;
        st.prev_low_dist = prev_low_dist;
    }
    (*out).len = out_pos;
    out_pos == unp_size
}

unsafe fn rar_close(r: *mut RarReader) {
    {
        let mut i: usize = 0;
        while i < (*r).count {
            free((*(*r).entries.wrapping_add(i)).name as *mut c_void);
            i += 1usize;
        }
    }
    free((*r).entries as *mut c_void);
    kram_input_close(&raw mut (*r).input);
    (*r).entries = ptr::null_mut();
    (*r).count = 0;
    (*r).ver = 0;
    (*r).volumes.clear();
    (*r).spans.clear();
    (*r).total_bytes = 0;
}

unsafe fn rar_add_entry(r: *mut RarReader, cap: *mut usize) -> *mut RarEntry {
    if (*r).count >= KRAM_MAX_FILES as usize {
        return ptr::null_mut::<RarEntry>();
    }
    if (*r).count == *cap {
        *cap = if *cap != 0 { *cap * 2usize } else { 32usize };
        let more: *mut RarEntry = realloc(
            (*r).entries as *mut c_void,
            (*cap as u64 * size_of::<RarEntry>() as u64) as usize,
        )
        .cast::<RarEntry>();
        if more.is_null() {
            return ptr::null_mut::<RarEntry>();
        }
        (*r).entries = more;
    }
    let e: *mut RarEntry = (*r).entries.wrapping_add({
        let before = (*r).count;
        (*r).count += 1;
        before
    });
    memset(e.cast::<c_void>(), 0, size_of::<RarEntry>());
    e
}

fn rar_path_split(path: &[u8]) -> (usize, usize) {
    let file_start = path
        .iter()
        .rposition(|&b| b == b'/' || b == b'\\')
        .map_or(0, |i| i + 1);
    let ext_dot = path[file_start..]
        .iter()
        .rposition(|&b| b == b'.')
        .map_or(path.len(), |i| file_start + i);
    (file_start, ext_dot)
}

fn rar_find_rightmost_digits(slice: &[u8]) -> Option<(usize, usize)> {
    let end = slice.iter().rposition(|b| b.is_ascii_digit())? + 1;
    let mut start = end;
    while start > 0 && slice[start - 1].is_ascii_digit() {
        start -= 1;
    }
    Some((start, end))
}

// Increment the rightmost decimal number before the extension:
// foo.part01.rar -> foo.part02.rar, foo.part99.rar -> foo.part100.rar,
// foo.part01.exe -> foo.part02.rar.
fn rar_next_new_name(path: &[u8]) -> Option<alloc::vec::Vec<u8>> {
    let (file_start, ext_dot) = rar_path_split(path);
    let stem = &path[file_start..ext_dot];
    let (rel_start, rel_end) = rar_find_rightmost_digits(stem)?;
    let d_start = file_start + rel_start;
    let d_end = file_start + rel_end;
    let mut digits = path[d_start..d_end].to_vec();
    let mut carry = true;
    for d in digits.iter_mut().rev() {
        if *d < b'9' {
            *d += 1;
            carry = false;
            break;
        }
        *d = b'0';
    }
    let ext = &path[ext_dot..];
    let new_ext: &[u8] = if ext.eq_ignore_ascii_case(b".exe") {
        if ext.get(1).is_some_and(|b| b.is_ascii_uppercase()) {
            b".RAR"
        } else {
            b".rar"
        }
    } else {
        ext
    };
    let mut out = alloc::vec::Vec::with_capacity(path.len() + usize::from(carry));
    out.extend_from_slice(&path[..d_start]);
    if carry {
        out.push(b'1');
    }
    out.extend_from_slice(&digits);
    out.extend_from_slice(&path[d_end..ext_dot]);
    out.extend_from_slice(new_ext);
    Some(out)
}

// Candidate first-volume names for new-style numbering (e.g. part100 -> part001, part01, part1).
fn rar_first_new_candidates(path: &[u8]) -> alloc::vec::Vec<alloc::vec::Vec<u8>> {
    let mut out = alloc::vec::Vec::new();
    let (file_start, ext_dot) = rar_path_split(path);
    let stem = &path[file_start..ext_dot];
    let Some((rel_start, rel_end)) = rar_find_rightmost_digits(stem) else {
        return out;
    };
    let d_start = file_start + rel_start;
    let d_end = file_start + rel_end;
    let width = d_end - d_start;
    let is_one = path[d_start..d_end - 1].iter().all(|&b| b == b'0') && path[d_end - 1] == b'1';
    if is_one {
        return out;
    }
    for w in (1..=width).rev() {
        let mut cand = alloc::vec::Vec::with_capacity(path.len());
        cand.extend_from_slice(&path[..d_start]);
        for _ in 1..w {
            cand.push(b'0');
        }
        cand.push(b'1');
        cand.extend_from_slice(&path[d_end..]);
        out.push(cand);
    }
    out
}

// Increment old-style RAR extensions: .rar/.exe -> .r00 -> .r01 -> ... -> .r99 -> .s00 -> .z99.
fn rar_next_old_name(path: &[u8]) -> Option<alloc::vec::Vec<u8>> {
    let (_, ext_dot) = rar_path_split(path);
    let ext = &path[ext_dot..];
    let mut out = alloc::vec::Vec::with_capacity(ext_dot + 4);
    out.extend_from_slice(&path[..ext_dot]);
    if ext.eq_ignore_ascii_case(b".rar") || ext.eq_ignore_ascii_case(b".exe") {
        let upper = ext.get(1).is_some_and(|b| b.is_ascii_uppercase());
        out.extend_from_slice(if upper { b".R00" } else { b".r00" });
        return Some(out);
    }
    if ext.len() == 4 && ext[0] == b'.' && ext[2].is_ascii_digit() && ext[3].is_ascii_digit() {
        let mut e = [ext[0], ext[1], ext[2], ext[3]];
        if e[1].is_ascii_alphabetic() {
            if e[3] < b'9' {
                e[3] += 1;
            } else {
                e[3] = b'0';
                if e[2] < b'9' {
                    e[2] += 1;
                } else {
                    e[2] = b'0';
                    if e[1] == b'z' || e[1] == b'Z' {
                        return None;
                    }
                    e[1] += 1;
                }
            }
            out.extend_from_slice(&e);
            return Some(out);
        }
        if e[1].is_ascii_digit() {
            if e[3] < b'9' {
                e[3] += 1;
            } else {
                e[3] = b'0';
                if e[2] < b'9' {
                    e[2] += 1;
                } else {
                    e[2] = b'0';
                    if e[1] == b'9' {
                        return None;
                    }
                    e[1] += 1;
                }
            }
            out.extend_from_slice(&e);
            return Some(out);
        }
    }
    None
}

fn rar_is_old_continuation_ext(path: &[u8]) -> bool {
    let (_, ext_dot) = rar_path_split(path);
    let ext = &path[ext_dot..];
    ext.len() == 4
        && ext[0] == b'.'
        && matches!(ext[1].to_ascii_lowercase(), b'r'..=b'z')
        && ext[2].is_ascii_digit()
        && ext[3].is_ascii_digit()
}

fn rar_first_old_candidates(path: &[u8]) -> alloc::vec::Vec<alloc::vec::Vec<u8>> {
    let mut out = alloc::vec::Vec::new();
    if !rar_is_old_continuation_ext(path) {
        return out;
    }
    let (_, ext_dot) = rar_path_split(path);
    let upper = path[ext_dot + 1].is_ascii_uppercase();
    let mut first = alloc::vec::Vec::with_capacity(ext_dot + 4);
    first.extend_from_slice(&path[..ext_dot]);
    first.extend_from_slice(if upper { b".RAR" } else { b".rar" });
    out.push(first);
    #[cfg(target_os = "linux")]
    {
        let mut alt = alloc::vec::Vec::with_capacity(ext_dot + 4);
        alt.extend_from_slice(&path[..ext_dot]);
        alt.extend_from_slice(if upper { b".rar" } else { b".RAR" });
        out.push(alt);
    }
    out
}

#[cfg(target_os = "linux")]
fn rar_case_alt_ext(path: &[u8]) -> Option<alloc::vec::Vec<u8>> {
    let (_, ext_dot) = rar_path_split(path);
    let ext = &path[ext_dot..];
    if ext.len() < 2 {
        return None;
    }
    let mut alt = path.to_vec();
    let mut changed = false;
    for b in &mut alt[ext_dot + 1..] {
        if b.is_ascii_lowercase() {
            *b = b.to_ascii_uppercase();
            changed = true;
        } else if b.is_ascii_uppercase() {
            *b = b.to_ascii_lowercase();
            changed = true;
        }
    }
    changed.then_some(alt)
}

unsafe fn rar_name_eq_norm(existing: *const i8, raw: *const u8, len: usize) -> bool {
    if existing.is_null() || strlen(existing) != len {
        return false;
    }
    for k in 0..len {
        let mut b = *raw.add(k);
        if b == b'\\' {
            b = b'/';
        }
        if *existing.add(k) as u8 != b {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy)]
struct RarVolProbe {
    is_volume: bool,
    is_non_first: bool,
    new_numbering: bool,
}

enum VolParse {
    Done,
    NextVolume { new_numbering: bool },
    Invalid,
    Reported,
}

struct RarParseState {
    cap: usize,
    is_volume: bool,
    new_numbering: bool,
    open_split: Option<usize>,
    quiet: bool,
}

unsafe fn rar_find_sig(input: *mut KramInput, scan_limit: usize) -> Option<(i32, usize)> {
    let scan = (*input).len.min(scan_limit);
    let view_len = (*input).len.min(scan_limit + 8);
    if view_len < 7 {
        return None;
    }
    let prefix = kram_input_view(input, 0, view_len);
    if prefix.is_null() {
        return None;
    }
    let mut p: usize = 0;
    while p + 7 <= scan {
        if p + 8 <= view_len
            && memcmp(
                prefix.wrapping_add(p).cast::<c_void>(),
                RAR5_SIG.as_ptr().cast::<c_void>(),
                8,
            ) == 0
        {
            return Some((5, p));
        }
        if memcmp(
            prefix.wrapping_add(p).cast::<c_void>(),
            RAR4_SIG.as_ptr().cast::<c_void>(),
            7,
        ) == 0
        {
            return Some((4, p));
        }
        p += 1;
    }
    None
}

unsafe fn rar_peek_vol_info(
    input: *mut KramInput,
    ver: i32,
    sig_pos: usize,
    path_bytes: &[u8],
) -> Option<RarVolProbe> {
    if ver == 5 {
        let pos = sig_pos + 8;
        if pos + 6 > (*input).len {
            return None;
        }
        let peek = ((*input).len - pos).min(14);
        let p = kram_input_view(input, pos, peek);
        if p.is_null() {
            return None;
        }
        let head_crc = rd_u32le(p);
        let mut vp = 4usize;
        let mut head_size = 0u64;
        if !buf_read_uvarint(p, peek, &raw mut vp, &raw mut head_size) {
            return None;
        }
        let vint_len = vp - 4;
        let body_start = pos + vp;
        if head_size > ((*input).len - body_start) as u64 || head_size > (2 << 20) as u64 {
            return None;
        }
        let total_hdr = vint_len + head_size as usize;
        if total_hdr > KRAM_HEADER_WINDOW as usize {
            return None;
        }
        let hdr = kram_input_view(input, pos + 4, total_hdr);
        if hdr.is_null() || kram_crc32(hdr, total_hdr) != head_crc {
            return None;
        }
        let mut bp = vint_len;
        let mut htype = 0u64;
        let mut hflags = 0u64;
        let mut extra_sz = 0u64;
        let mut data_sz = 0u64;
        let ok = buf_read_uvarint(hdr, total_hdr, &raw mut bp, &raw mut htype)
            && buf_read_uvarint(hdr, total_hdr, &raw mut bp, &raw mut hflags)
            && (hflags & 1 == 0 || buf_read_uvarint(hdr, total_hdr, &raw mut bp, &raw mut extra_sz))
            && (hflags & 2 == 0 || buf_read_uvarint(hdr, total_hdr, &raw mut bp, &raw mut data_sz));
        if !ok || htype != 1 {
            return None;
        }
        let mut flags = 0u64;
        if !buf_read_uvarint(hdr, total_hdr, &raw mut bp, &raw mut flags) {
            return None;
        }
        let is_volume = flags & 1 != 0;
        let mut is_non_first = false;
        if is_volume && flags & 2 != 0 {
            let mut vol_num = 0u64;
            if !buf_read_uvarint(hdr, total_hdr, &raw mut bp, &raw mut vol_num) {
                return None;
            }
            is_non_first = vol_num > 0;
        }
        Some(RarVolProbe {
            is_volume,
            is_non_first,
            new_numbering: true,
        })
    } else {
        let pos = sig_pos + 7;
        if pos + 7 > (*input).len {
            return None;
        }
        let base = kram_input_view(input, pos, 7);
        if base.is_null() {
            return None;
        }
        let hcrc = rd_u16le(base);
        let htype = *base.add(2);
        let hflags = rd_u16le(base.add(3));
        let hsize = rd_u16le(base.add(5));
        if htype != 115 || hsize < 13 || hsize as usize > (*input).len - pos {
            return None;
        }
        let h = kram_input_view(input, pos, hsize as usize);
        if h.is_null() {
            return None;
        }
        let calc = kram_crc32(h.add(2), hsize as usize - 2);
        if (calc & 0xffff) as u16 != hcrc {
            return None;
        }
        let is_volume = hflags & 1 != 0;
        let new_numbering = hflags & 0x0010 != 0;
        let mut is_non_first = false;
        if is_volume {
            if new_numbering {
                is_non_first = hflags & 0x0100 == 0;
            } else if rar_is_old_continuation_ext(path_bytes) {
                is_non_first = true;
            } else {
                // Check whether the first file header starts with LHD_SPLIT_BEFORE.
                let mut fpos = pos + hsize as usize;
                while fpos + 7 <= (*input).len {
                    let fb = kram_input_view(input, fpos, 7);
                    if fb.is_null() {
                        break;
                    }
                    let ft = *fb.add(2);
                    let ff = rd_u16le(fb.add(3));
                    let fs = rd_u16le(fb.add(5));
                    if fs < 7 || fs as usize > (*input).len - fpos {
                        break;
                    }
                    if ft == 116 {
                        is_non_first = ff & 1 != 0;
                        break;
                    }
                    if ft == 123 {
                        break;
                    }
                    let mut add = 0u64;
                    if ff & 0x8000 != 0 {
                        if fs < 11 {
                            break;
                        }
                        let fh = kram_input_view(input, fpos, fs as usize);
                        if fh.is_null() {
                            break;
                        }
                        add = rd_u32le(fh.add(7)) as u64;
                        if ft == 122 && ff & 0x0100 != 0 && fs >= 40 {
                            add |= (rd_u32le(fh.add(32)) as u64) << 32;
                        }
                    }
                    if add > ((*input).len - fpos - fs as usize) as u64 {
                        break;
                    }
                    fpos += fs as usize + add as usize;
                }
            }
        }
        Some(RarVolProbe {
            is_volume,
            is_non_first,
            new_numbering,
        })
    }
}

unsafe fn rar_parse_v5_vol(
    r: *mut RarReader,
    r#in: *mut KramInput,
    vol_idx: u32,
    sig_pos: usize,
    st: &mut RarParseState,
) -> VolParse {
    let mut pos: usize = sig_pos + RAR5_SIG.len();
    let mut main_seen: bool = false;
    while pos + 6usize <= (*r#in).len {
        let peek: usize = ((*r#in).len - pos).min(14usize);
        let p: *mut u8 = kram_input_view(r#in, pos, peek);
        if p.is_null() {
            return VolParse::Invalid;
        }
        let head_crc: u32 = rd_u32le(p);
        let mut vp: usize = 4;
        let mut head_size: u64 = 0;
        if !buf_read_uvarint(p, peek, &raw mut vp, &raw mut head_size) {
            return VolParse::Invalid;
        }
        let vint_len: usize = vp - 4usize;
        let crc_start: usize = pos + 4usize;
        let body_start: usize = pos + vp;
        if head_size > ((*r#in).len - body_start) as u64
            || head_size > (2u32 * 1024u32 * 1024u32) as u64
        {
            return VolParse::Invalid;
        }
        let total_hdr: usize = vint_len + head_size as usize;
        let mut heap_hdr: *mut u8 = ptr::null_mut::<u8>();
        let hdr: *mut u8 = if total_hdr <= KRAM_HEADER_WINDOW as usize {
            let h = kram_input_view(r#in, crc_start, total_hdr);
            if h.is_null() {
                return VolParse::Invalid;
            }
            h
        } else {
            heap_hdr = malloc(total_hdr).cast::<u8>();
            if heap_hdr.is_null()
                || !kram_input_read(r#in, crc_start, heap_hdr.cast::<c_void>(), total_hdr)
            {
                free(heap_hdr.cast::<c_void>());
                return VolParse::Invalid;
            }
            heap_hdr
        };
        let actual_crc: u32 = kram_crc32(hdr, total_hdr);
        if actual_crc != head_crc {
            if !st.quiet {
                fprintf!(error_stream(), cstr!("Error: RAR5 header CRC32 mismatch\n"));
            }
            free(heap_hdr.cast::<c_void>());
            return VolParse::Invalid;
        }
        let mut bp: usize = vint_len;
        let bend: usize = total_hdr;
        let mut htype: u64 = 0;
        let mut hflags: u64 = 0;
        let mut extra_sz: u64 = 0;
        let mut data_sz: u64 = 0;
        let ok: bool = buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut htype)
            && buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut hflags)
            && (hflags & 1u64 == 0 || buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut extra_sz))
            && (hflags & 2u64 == 0 || buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut data_sz));
        let data_off: usize = body_start + head_size as usize;
        let split_before: bool = hflags & 8u64 != 0;
        let split_after: bool = hflags & 16u64 != 0;
        if !ok
            || data_sz > ((*r#in).len - data_off) as u64
            || extra_sz > (bend - bp) as u64
        {
            free(heap_hdr.cast::<c_void>());
            return VolParse::Invalid;
        }
        if !main_seen && htype != 1u64 {
            free(heap_hdr.cast::<c_void>());
            return VolParse::Invalid;
        }
        if htype == 1u64 {
            let mut flags: u64 = 0;
            if main_seen || split_before || split_after || !buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut flags) {
                free(heap_hdr.cast::<c_void>());
                return VolParse::Invalid;
            }
            let is_vol = flags & 1u64 != 0;
            let has_volnum = flags & 2u64 != 0;
            let mut vol_num: u64 = 0;
            if has_volnum && !buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut vol_num) {
                free(heap_hdr.cast::<c_void>());
                return VolParse::Invalid;
            }
            if vol_idx == 0 {
                if has_volnum && vol_num != 0 {
                    free(heap_hdr.cast::<c_void>());
                    return VolParse::Invalid;
                }
                st.is_volume = is_vol;
                st.new_numbering = true;
            } else if !is_vol || !has_volnum || vol_num != u64::from(vol_idx) {
                free(heap_hdr.cast::<c_void>());
                return VolParse::Invalid;
            }
            main_seen = true;
        } else if htype == 4u64 {
            if !st.quiet {
                fprintf!(
                    error_stream(),
                    cstr!("Error: encrypted RAR5 archive header unsupported\n")
                );
            }
            free(heap_hdr.cast::<c_void>());
            return VolParse::Reported;
        } else if htype == 5u64 {
            let mut flags: u64 = 0;
            if data_sz != 0
                || split_before
                || split_after
                || !buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut flags)
            {
                free(heap_hdr.cast::<c_void>());
                return VolParse::Invalid;
            }
            let next_vol = flags & 1u64 != 0;
            free(heap_hdr.cast::<c_void>());
            if next_vol {
                if !st.is_volume {
                    return VolParse::Invalid;
                }
                return VolParse::NextVolume {
                    new_numbering: true,
                };
            }
            if st.open_split.is_some() {
                return VolParse::Invalid;
            }
            return VolParse::Done;
        } else if htype == 2u64 {
            if !st.is_volume && (split_before || split_after) {
                free(heap_hdr.cast::<c_void>());
                return VolParse::Invalid;
            }
            let mut fflags: u64 = 0;
            let mut unp_sz: u64 = 0;
            let mut attr: u64 = 0;
            let mut cinfo: u64 = 0;
            let mut hos: u64 = 0;
            let mut nlen: u64 = 0;
            let mut fcrc: u32 = 0;
            let mut fok: bool = buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut fflags)
                && buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut unp_sz)
                && buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut attr);
            if fok && fflags & 2u64 != 0 {
                if bp + 4usize > bend {
                    fok = false;
                } else {
                    bp += 4usize;
                }
            }
            if fok && fflags & 4u64 != 0 {
                if bp + 4usize > bend {
                    fok = false;
                } else {
                    fcrc = rd_u32le(hdr.wrapping_add(bp));
                    bp += 4usize;
                }
            }
            fok = fok
                && buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut cinfo)
                && buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut hos)
                && buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut nlen)
                && nlen != 0
                && nlen <= (bend - bp) as u64
                && extra_sz <= (bend - bp) as u64 - nlen
                && memchr(hdr.wrapping_add(bp).cast::<c_void>(), 0, nlen as usize).is_null();
            if !fok {
                free(heap_hdr.cast::<c_void>());
                return VolParse::Invalid;
            }
            let mut is_encrypted = false;
            // Inspect extra area for encryption record (type 0x01)
            if extra_sz > 0u64 && extra_sz <= (bend - (bp + nlen as usize)) as u64 {
                let mut ep: usize = bend - extra_sz as usize;
                while ep < bend {
                    let mut rsz: u64 = 0;
                    let mut rtype: u64 = 0;
                    if !buf_read_uvarint(hdr, bend, &raw mut ep, &raw mut rsz)
                        || rsz == 0
                        || rsz > (bend - ep) as u64
                    {
                        free(heap_hdr.cast::<c_void>());
                        return VolParse::Invalid;
                    }
                    let rnext: usize = ep + rsz as usize;
                    if buf_read_uvarint(hdr, rnext, &raw mut ep, &raw mut rtype) && rtype == 1u64 {
                        is_encrypted = true;
                    }
                    ep = rnext;
                }
            }
            let is_dir = fflags & 1u64 != 0u64;
            if split_before {
                let Some(idx) = st.open_split else {
                    free(heap_hdr.cast::<c_void>());
                    return VolParse::Invalid;
                };
                let e = (*r).entries.wrapping_add(idx);
                if is_dir
                    || (*e).is_dir
                    || !rar_name_eq_norm((*e).name, hdr.wrapping_add(bp), nlen as usize)
                    || (*e).span_count == u32::MAX
                {
                    free(heap_hdr.cast::<c_void>());
                    return VolParse::Invalid;
                }
                let Some(new_comp) = (*e).comp_size.checked_add(data_sz) else {
                    free(heap_hdr.cast::<c_void>());
                    return VolParse::Invalid;
                };
                (*e).comp_size = new_comp;
                (*e).span_count += 1;
                (*e).is_encrypted |= is_encrypted;
                (*r).spans.push(RarSpan {
                    vol: vol_idx,
                    offset: data_off as u64,
                    len: data_sz,
                });
                if fflags & 8u64 == 0 {
                    (*e).unp_size = unp_sz;
                }
                if !split_after {
                    (*e).has_crc = fflags & 4u64 != 0u64;
                    (*e).crc32 = fcrc;
                    st.open_split = None;
                }
            } else {
                if st.open_split.is_some() || (split_after && is_dir) {
                    free(heap_hdr.cast::<c_void>());
                    return VolParse::Invalid;
                }
                let idx = (*r).count;
                let e: *mut RarEntry = rar_add_entry(r, &raw mut st.cap);
                if e.is_null() {
                    free(heap_hdr.cast::<c_void>());
                    return VolParse::Invalid;
                }
                (*e).name = malloc(nlen as usize + 1usize).cast::<i8>();
                if (*e).name.is_null() {
                    free(heap_hdr.cast::<c_void>());
                    return VolParse::Invalid;
                }
                memcpy(
                    (*e).name as *mut c_void,
                    hdr.wrapping_add(bp).cast::<c_void>(),
                    nlen as usize,
                );
                *(*e).name.wrapping_add(nlen as usize) = 0i8;
                {
                    let mut k: usize = 0;
                    while k < nlen as usize {
                        if *(*e).name.wrapping_add(k) as i32 == b'\\' as i32 {
                            *(*e).name.wrapping_add(k) = b'/' as i32 as i8;
                        }
                        k += 1usize;
                    }
                }
                (*e).comp_size = data_sz;
                (*e).unp_size = unp_sz;
                (*e).crc32 = if split_after { 0 } else { fcrc };
                (*e).has_crc = !split_after && fflags & 4u64 != 0u64;
                (*e).is_dir = is_dir;
                (*e).is_solid = cinfo & 64u64 != 0u64;
                (*e).is_encrypted = is_encrypted;
                (*e).method = (cinfo >> 7 & 7u64) as u8;
                let dbits: u32 = (cinfo >> 10 & 15u64) as u32;
                (*e).dict_size = 131072usize << (if dbits > 14u32 { 14u32 } else { dbits });
                (*e).data_offset = data_off;
                (*e).first_span = (*r).spans.len();
                (*e).span_count = 1;
                (*r).spans.push(RarSpan {
                    vol: vol_idx,
                    offset: data_off as u64,
                    len: data_sz,
                });
                if split_after {
                    st.open_split = Some(idx);
                }
            }
        } else if !st.is_volume && (split_before || split_after) {
            free(heap_hdr.cast::<c_void>());
            return VolParse::Invalid;
        }
        free(heap_hdr.cast::<c_void>());
        pos = data_off + data_sz as usize;
    }
    let _ = main_seen;
    VolParse::Invalid
}

unsafe fn rar_parse_v4_vol(
    r: *mut RarReader,
    r#in: *mut KramInput,
    vol_idx: u32,
    sig_pos: usize,
    st: &mut RarParseState,
) -> VolParse {
    let mut pos: usize = sig_pos + RAR4_SIG.len();
    let mut main_seen: bool = false;
    while pos + 7usize <= (*r#in).len {
        let base: *mut u8 = kram_input_view(r#in, pos, 7usize);
        if base.is_null() {
            return VolParse::Invalid;
        }
        let hcrc: u16 = rd_u16le(base);
        let htype: u8 = *base.wrapping_add(2);
        let hflags: u16 = rd_u16le(base.wrapping_add(3));
        let hsize: u16 = rd_u16le(base.wrapping_add(5));
        if (hsize as i32) < 7 || hsize as usize > (*r#in).len - pos {
            return VolParse::Invalid;
        }
        let h: *mut u8 = kram_input_view(r#in, pos, hsize as usize);
        if h.is_null() {
            return VolParse::Invalid;
        }
        let calc: u32 = kram_crc32(h.wrapping_add(2), hsize as usize - 2usize);
        if (calc & 65535u32) as u16 as i32 != hcrc as i32 {
            return VolParse::Invalid;
        }
        let mut add_sz: u64 = 0;
        if hflags as u32 & 32768u32 != 0 || htype as i32 == 116 {
            if (hsize as i32) < 11 {
                return VolParse::Invalid;
            }
            add_sz = rd_u32le(h.wrapping_add(7)) as u64;
            if htype == 122 && hflags & 0x0100 != 0 && hsize >= 40 {
                add_sz |= (rd_u32le(h.wrapping_add(32)) as u64) << 32;
            }
        }
        if !main_seen && htype as i32 != 115 {
            return VolParse::Invalid;
        }
        if htype as i32 == 115 {
            if main_seen || (hsize as i32) < 13 {
                return VolParse::Invalid;
            }
            if hflags & 0x0080 != 0 {
                if !st.quiet {
                    fprintf!(
                        error_stream(),
                        cstr!("Error: encrypted RAR4 archive header unsupported\n")
                    );
                }
                return VolParse::Reported;
            }
            let is_vol = hflags & 1 != 0;
            if vol_idx == 0 {
                st.is_volume = is_vol;
                st.new_numbering = hflags & 0x0010 != 0;
            } else if !is_vol || hflags & 0x0100 != 0 {
                return VolParse::Invalid;
            }
            main_seen = true;
        }
        if htype as i32 == 123 {
            if add_sz != 0 {
                return VolParse::Invalid;
            }
            let next_vol = hflags & 1 != 0;
            if next_vol {
                if !st.is_volume {
                    return VolParse::Invalid;
                }
                return VolParse::NextVolume {
                    new_numbering: st.new_numbering,
                };
            }
            if st.open_split.is_some() {
                return VolParse::Invalid;
            }
            return VolParse::Done;
        }
        if htype as i32 == 116 {
            let split_before = hflags & 1 != 0;
            let split_after = hflags & 2 != 0;
            if (hsize as i32) < 32 || (!st.is_volume && (split_before || split_after)) {
                return VolParse::Invalid;
            }
            let mut pack_sz: u64 = rd_u32le(h.wrapping_add(7)) as u64;
            let mut unp_sz: u64 = rd_u32le(h.wrapping_add(11)) as u64;
            let fcrc: u32 = rd_u32le(h.wrapping_add(16));
            let unp_ver: u8 = *h.wrapping_add(24);
            let method: u8 = *h.wrapping_add(25);
            let nlen: u16 = rd_u16le(h.wrapping_add(26));
            let mut np: usize = 32;
            if hflags as u32 & 256u32 != 0 {
                if np + 8usize > hsize as usize {
                    return VolParse::Invalid;
                }
                pack_sz |= (rd_u32le(h.wrapping_add(np)) as u64) << 32;
                unp_sz |= (rd_u32le(h.wrapping_add(np).wrapping_add(4)) as u64) << 32;
                np += 8usize;
            }
            if nlen == 0 || np + nlen as usize > hsize as usize {
                return VolParse::Invalid;
            }
            add_sz = pack_sz;
            if add_sz > ((*r#in).len - pos - hsize as usize) as u64 {
                return VolParse::Invalid;
            }
            // Find actual ASCII/UTF-8 name length (before NUL if LHD_UNICODE 0x0200)
            let mut real_nlen: usize = 0;
            while real_nlen < nlen as usize && *h.wrapping_add(np + real_nlen) != 0 {
                real_nlen += 1usize;
            }
            let is_dir = hflags as u32 & 224u32 == 224u32;
            let is_encrypted = hflags as u32 & 4u32 != 0u32;
            if split_before {
                let Some(idx) = st.open_split else {
                    return VolParse::Invalid;
                };
                let e = (*r).entries.wrapping_add(idx);
                if is_dir
                    || (*e).is_dir
                    || (*e).unp_size != unp_sz
                    || !rar_name_eq_norm((*e).name, h.wrapping_add(np), real_nlen)
                    || (*e).span_count == u32::MAX
                {
                    return VolParse::Invalid;
                }
                let Some(new_comp) = (*e).comp_size.checked_add(pack_sz) else {
                    return VolParse::Invalid;
                };
                (*e).comp_size = new_comp;
                (*e).span_count += 1;
                (*e).is_encrypted |= is_encrypted;
                (*r).spans.push(RarSpan {
                    vol: vol_idx,
                    offset: (pos + hsize as usize) as u64,
                    len: pack_sz,
                });
                if !split_after {
                    (*e).crc32 = fcrc;
                    (*e).has_crc = true;
                    st.open_split = None;
                }
            } else {
                if st.open_split.is_some() || (split_after && is_dir) {
                    return VolParse::Invalid;
                }
                let idx = (*r).count;
                let e: *mut RarEntry = rar_add_entry(r, &raw mut st.cap);
                if e.is_null() {
                    return VolParse::Invalid;
                }
                (*e).name = malloc(real_nlen + 1usize).cast::<i8>();
                if (*e).name.is_null() {
                    return VolParse::Invalid;
                }
                memcpy(
                    (*e).name as *mut c_void,
                    h.wrapping_add(np).cast::<c_void>(),
                    real_nlen,
                );
                *(*e).name.wrapping_add(real_nlen) = 0i8;
                {
                    let mut k: usize = 0;
                    while k < real_nlen {
                        if *(*e).name.wrapping_add(k) as i32 == b'\\' as i32 {
                            *(*e).name.wrapping_add(k) = b'/' as i32 as i8;
                        }
                        k += 1usize;
                    }
                }
                (*e).comp_size = pack_sz;
                (*e).unp_size = unp_sz;
                (*e).crc32 = fcrc;
                (*e).has_crc = true;
                (*e).method = (if method as i32 >= 48 {
                    method as i32 - 48
                } else {
                    method as i32
                }) as u8;
                (*e).unp_ver = unp_ver;
                (*e).is_dir = is_dir;
                (*e).is_solid = hflags as u32 & 16u32 != 0u32;
                (*e).is_encrypted = is_encrypted;
                (*e).dict_size = 4194304usize;
                (*e).data_offset = pos + hsize as usize;
                (*e).first_span = (*r).spans.len();
                (*e).span_count = 1;
                (*r).spans.push(RarSpan {
                    vol: vol_idx,
                    offset: (pos + hsize as usize) as u64,
                    len: pack_sz,
                });
                if split_after {
                    st.open_split = Some(idx);
                }
            }
        }
        if add_sz > ((*r#in).len - pos - hsize as usize) as u64 {
            return VolParse::Invalid;
        }
        pos += hsize as usize + add_sz as usize;
    }
    // Older RAR 2.x multi-volume archives omit the 0x7B end header.
    if main_seen && st.is_volume && pos == (*r#in).len && st.open_split.is_some() {
        return VolParse::NextVolume {
            new_numbering: st.new_numbering,
        };
    }
    VolParse::Invalid
}

unsafe fn rar_open_candidate(
    bytes: &[u8],
    out_input: *mut KramInput,
) -> Option<alloc::ffi::CString> {
    let cs = alloc::ffi::CString::new(bytes).ok()?;
    if kram_input_open(out_input, cs.as_ptr().cast_mut()) {
        return Some(cs);
    }
    #[cfg(target_os = "linux")]
    if let Some(alt) = rar_case_alt_ext(bytes) {
        if let Ok(alt_cs) = alloc::ffi::CString::new(alt) {
            if kram_input_open(out_input, alt_cs.as_ptr().cast_mut()) {
                return Some(alt_cs);
            }
        }
    }
    None
}

unsafe fn rar_open_internal(r: *mut RarReader, path: *mut i8, quiet: bool) -> bool {
    *r = RarReader::new();
    let path_bytes = core::ffi::CStr::from_ptr(path).to_bytes();
    let Ok(mut cur_path) = alloc::ffi::CString::new(path_bytes) else {
        return false;
    };
    let mut cur_input: KramInput = core::mem::zeroed();
    match kram_split_discover(path_bytes) {
        SplitDiscovery::NotSplit => {
            if !kram_input_open(&raw mut cur_input, cur_path.as_ptr().cast_mut()) {
                if !quiet {
                    fprintf!(
                        error_stream(),
                        cstr!("Error: cannot read RAR archive: %s\n"),
                        path
                    );
                }
                return false;
            }
        }
        SplitDiscovery::MissingFirst(m) => {
            if !quiet {
                fprintf!(
                    error_stream(),
                    cstr!("Error: missing RAR volume: %s\n"),
                    m.as_ptr().cast_mut()
                );
            }
            return false;
        }
        SplitDiscovery::Found { paths, lens } => {
            if !kram_input_open_multi(&raw mut cur_input, paths, lens) {
                if !quiet {
                    fprintf!(
                        error_stream(),
                        cstr!("Error: cannot read RAR archive: %s\n"),
                        path
                    );
                }
                return false;
            }
        }
    }
    let Some((ver, mut sig_pos)) = rar_find_sig(&raw mut cur_input, 65536) else {
        if !quiet && !kram_input_report(&raw const cur_input, cstr!("RAR"), path) {
            fprintf!(
                error_stream(),
                cstr!("Error: invalid RAR archive: %s\n"),
                path
            );
        }
        kram_input_close(&raw mut cur_input);
        return false;
    };
    // If the caller opened a later part (e.g. .part02.rar or .r00), locate volume 1.
    if let Some(probe) = rar_peek_vol_info(&raw mut cur_input, ver, sig_pos, cur_path.as_bytes()) {
        if probe.is_non_first {
            let mut candidates = if probe.new_numbering {
                rar_first_new_candidates(cur_path.as_bytes())
            } else {
                let mut c = rar_first_old_candidates(cur_path.as_bytes());
                if c.is_empty() {
                    c = rar_first_new_candidates(cur_path.as_bytes());
                }
                c
            };
            let mut found = false;
            for cand in candidates.drain(..) {
                if cand.as_slice() == cur_path.as_bytes() {
                    continue;
                }
                let mut try_input: KramInput = core::mem::zeroed();
                if let Some(try_path) = rar_open_candidate(&cand, &raw mut try_input) {
                    if let Some((v1, s1)) = rar_find_sig(&raw mut try_input, 65536) {
                        if v1 == ver {
                            if let Some(p1) =
                                rar_peek_vol_info(&raw mut try_input, v1, s1, try_path.as_bytes())
                            {
                                if p1.is_volume && !p1.is_non_first {
                                    kram_input_close(&raw mut cur_input);
                                    cur_input = try_input;
                                    cur_path = try_path;
                                    sig_pos = s1;
                                    found = true;
                                    break;
                                }
                            }
                        }
                    }
                    kram_input_close(&raw mut try_input);
                }
            }
            if !found {
                if !quiet {
                    fprintf!(
                        error_stream(),
                        cstr!("Error: missing first RAR volume for: %s\n"),
                        path
                    );
                }
                kram_input_close(&raw mut cur_input);
                return false;
            }
        }
    }

    let mut st = RarParseState {
        cap: 0,
        is_volume: false,
        new_numbering: ver == 5,
        open_split: None,
        quiet,
    };
    let mut vol_idx: u32 = 0;
    loop {
        if (*r).volumes.len() >= RAR_MAX_VOLUMES {
            if !quiet {
                fprintf!(
                    error_stream(),
                    cstr!("Error: invalid RAR archive: %s\n"),
                    cur_path.as_ptr().cast_mut()
                );
            }
            kram_input_close(&raw mut cur_input);
            rar_close(r);
            return false;
        }
        (*r).total_bytes = (*r).total_bytes.saturating_add(cur_input.len as u64);
        let res = if ver == 5 {
            rar_parse_v5_vol(r, &raw mut cur_input, vol_idx, sig_pos, &mut st)
        } else {
            rar_parse_v4_vol(r, &raw mut cur_input, vol_idx, sig_pos, &mut st)
        };
        match res {
            VolParse::Done => {
                (*r).volumes.push(cur_path);
                (*r).ver = ver;
                if vol_idx == 0 {
                    // Single-volume fast path keeps the already-open stream.
                    (*r).input = cur_input;
                } else {
                    kram_input_close(&raw mut cur_input);
                }
                return true;
            }
            VolParse::NextVolume { new_numbering } => {
                kram_input_close(&raw mut cur_input);
                let primary = if new_numbering {
                    rar_next_new_name(cur_path.as_bytes())
                } else {
                    rar_next_old_name(cur_path.as_bytes())
                };
                let fallback = if !new_numbering {
                    rar_next_new_name(cur_path.as_bytes())
                } else {
                    None
                };
                let prev_bytes = cur_path.as_bytes().to_vec();
                (*r).volumes.push(cur_path);
                let mut next_opened: Option<alloc::ffi::CString> = None;
                let mut missing_name: Option<alloc::ffi::CString> = None;
                if let Some(ref p) = primary {
                    if p.as_slice() != prev_bytes.as_slice() {
                        next_opened = rar_open_candidate(p, &raw mut cur_input);
                        if next_opened.is_none() {
                            missing_name = alloc::ffi::CString::new(p.as_slice()).ok();
                        }
                    }
                }
                if next_opened.is_none() {
                    if let Some(ref f) = fallback {
                        if f.as_slice() != prev_bytes.as_slice() {
                            next_opened = rar_open_candidate(f, &raw mut cur_input);
                            if next_opened.is_none() && missing_name.is_none() {
                                missing_name = alloc::ffi::CString::new(f.as_slice()).ok();
                            }
                        }
                    }
                }
                let Some(next_path) = next_opened else {
                    if !quiet {
                        if let Some(m) = missing_name {
                            fprintf!(
                                error_stream(),
                                cstr!("Error: missing RAR volume: %s\n"),
                                m.as_ptr().cast_mut()
                            );
                        } else {
                            fprintf!(
                                error_stream(),
                                cstr!("Error: missing next RAR volume after: %s\n"),
                                (*r).volumes.last().unwrap().as_ptr().cast_mut()
                            );
                        }
                    }
                    rar_close(r);
                    return false;
                };
                cur_path = next_path;
                let Some((v_next, s_next)) = rar_find_sig(&raw mut cur_input, 8) else {
                    if !quiet
                        && !kram_input_report(
                            &raw const cur_input,
                            cstr!("RAR"),
                            cur_path.as_ptr().cast_mut(),
                        )
                    {
                        fprintf!(
                            error_stream(),
                            cstr!("Error: invalid RAR archive: %s\n"),
                            cur_path.as_ptr().cast_mut()
                        );
                    }
                    kram_input_close(&raw mut cur_input);
                    rar_close(r);
                    return false;
                };
                if v_next != ver {
                    if !quiet {
                        fprintf!(
                            error_stream(),
                            cstr!("Error: invalid RAR archive: %s\n"),
                            cur_path.as_ptr().cast_mut()
                        );
                    }
                    kram_input_close(&raw mut cur_input);
                    rar_close(r);
                    return false;
                }
                sig_pos = s_next;
                vol_idx += 1;
            }
            VolParse::Invalid => {
                if !quiet
                    && !kram_input_report(
                        &raw const cur_input,
                        cstr!("RAR"),
                        cur_path.as_ptr().cast_mut(),
                    )
                {
                    fprintf!(
                        error_stream(),
                        cstr!("Error: invalid RAR archive: %s\n"),
                        cur_path.as_ptr().cast_mut()
                    );
                }
                kram_input_close(&raw mut cur_input);
                rar_close(r);
                return false;
            }
            VolParse::Reported => {
                kram_input_close(&raw mut cur_input);
                rar_close(r);
                return false;
            }
        }
    }
}

unsafe fn rar_open(r: *mut RarReader, path: *mut i8) -> bool {
    rar_open_internal(r, path, false)
}

unsafe fn rar_read_headers(r: *mut RarReader) -> bool {
    let Some((ver, sig_pos)) = rar_find_sig(&raw mut (*r).input, 65536) else {
        return false;
    };
    let mut st = RarParseState {
        cap: 0,
        is_volume: false,
        new_numbering: ver == 5,
        open_split: None,
        quiet: false,
    };
    let input = &raw mut (*r).input;
    let res = if ver == 5 {
        rar_parse_v5_vol(r, input, 0, sig_pos, &mut st)
    } else {
        rar_parse_v4_vol(r, input, 0, sig_pos, &mut st)
    };
    if matches!(res, VolParse::Done) {
        (*r).ver = ver;
        (*r).total_bytes = (*r).input.len as u64;
        true
    } else {
        false
    }
}

unsafe fn rar_crc_matches(ver: i32, e: *mut RarEntry, crc: u32) -> bool {
    if !(*e).has_crc || crc == (*e).crc32 {
        return true;
    }
    fprintf!(
        error_stream(),
        cstr!("Error: RAR%d CRC32 mismatch on %s (got %08X, exp %08X)\n"),
        ver,
        (*e).name,
        crc,
        (*e).crc32
    );
    false
}

// An entry is big if a window takes less memory than the whole file would.
fn rar5_is_big(e: &RarEntry) -> bool {
    e.method != 0 && e.comp_size.saturating_add(e.unp_size) > rar5_big_cost(e)
}

// Write a stored entry, or a big compressed one, while reading it. The file
// gets its name only after the checksum matched.
unsafe fn rar_copy_entry(
    reader: &mut RarSpanReader,
    ver: i32,
    e: *mut RarEntry,
    big: Option<&mut Rar5DecState>,
    path: *mut i8,
) -> bool {
    if big.is_none() && (*e).comp_size != (*e).unp_size {
        return false;
    }
    if !(*e).has_crc && path.is_null() {
        fprintf!(
            error_stream(),
            cstr!("No supported checksum for %s\n"),
            (*e).name
        );
        return false;
    }
    // A header may claim any size. Believe it if the packed size fits.
    let plausible = (*e).unp_size / 1024 < (*e).comp_size;
    let size = if plausible { (*e).unp_size } else { 0 };
    let mut file: KramOutput = unsafe { core::mem::zeroed() };
    if !path.is_null() && !kram_output_open_sized(&raw mut file, path, size) {
        return false;
    }
    'fail: {
        let fp = if path.is_null() {
            ptr::null_mut()
        } else {
            file.fp
        };
        let crc = match big {
            Some(st) => rar5_decompress_big(st, reader, &*e, fp),
            None => rar_read_stored(reader, (*e).unp_size, fp, (*e).has_crc),
        };
        let Some(crc) = crc else {
            break 'fail;
        };
        if !rar_crc_matches(ver, e, crc) {
            break 'fail;
        }
        return path.is_null() || kram_output_finish(&raw mut file, 0usize, 0u64);
    }
    if !path.is_null() {
        kram_output_abort(&raw mut file);
    }
    false
}

// Only the selected RAR version owns a dictionary. Keep its state for
// adjacent solid entries, or use a fresh decoder for an independent file.
enum RarDecoder<'a> {
    V4(&'a mut Rar4DecState),
    V5(&'a mut Rar5DecState),
}

unsafe fn rar_read_entry_spans(
    reader: &mut RarSpanReader,
    e: *mut RarEntry,
    decoder: RarDecoder,
    keep_history: bool,
    dir: *mut i8,
    preview: *mut KramBuf,
) -> bool {
    let ver = match &decoder {
        RarDecoder::V4(_) => 4,
        RarDecoder::V5(_) => 5,
    };
    let mut dst: [i8; 4096] = [0; 4096];
    if !dir.is_null()
        && !kram_safe_out_path(dir, (*e).name, dst.as_mut_ptr(), size_of::<[i8; 4096]>())
    {
        return false;
    }
    if (*e).is_dir {
        return make_entry_folder(dir, dst.as_mut_ptr());
    }
    if (*e).is_encrypted {
        fprintf!(
            error_stream(),
            cstr!("Error: encrypted RAR entry unsupported: %s\n"),
            (*e).name
        );
        return false;
    }
    let buffered = cfg!(windows)
        && !dir.is_null()
        && (*e).unp_size <= small_entry_limit(dir)
        && (*e).unp_size == (*e).comp_size;
    // Solid entries need the history of the ones before them.
    let big = ver == 5 && !keep_history && rar5_is_big(&*e);
    if preview.is_null() && (big || (*e).method == 0 && !buffered) {
        return rar_copy_entry(
            reader,
            ver,
            e,
            match decoder {
                RarDecoder::V5(st5) if big => Some(st5),
                _ => None,
            },
            if !dir.is_null() {
                dst.as_mut_ptr()
            } else {
                ptr::null_mut::<i8>()
            },
        );
    }
    if !(*e).has_crc && dir.is_null() && preview.is_null() {
        fprintf!(
            error_stream(),
            cstr!("No supported checksum for %s\n"),
            (*e).name
        );
        return false;
    }
    if (*e).comp_size > isize::MAX as u64 || (*e).unp_size > isize::MAX as u64 {
        return false;
    }
    let mut packed: KramBuf = unsafe { core::mem::zeroed() };
    let mut out: KramBuf = unsafe { core::mem::zeroed() };
    packed.len = {
        packed.cap = (*e).comp_size as usize;
        packed.cap
    };
    packed.data = if packed.len != 0 {
        malloc(packed.len).cast::<u8>()
    } else {
        ptr::null_mut::<u8>()
    };
    let mut ok: bool =
        packed.len == 0 || !packed.data.is_null() && reader.read(packed.data, packed.len);
    if ok && (*e).method == 0 {
        if (*e).comp_size == (*e).unp_size {
            out = packed;
            buf_init(&raw mut packed);
        } else {
            ok = false;
        }
    } else if ok {
        out.data = if (*e).unp_size != 0 {
            malloc((*e).unp_size as usize).cast::<u8>()
        } else {
            ptr::null_mut::<u8>()
        };
        out.cap = (*e).unp_size as usize;
        if (*e).unp_size != 0 && out.data.is_null() {
            ok = false;
        } else {
            ok = match decoder {
                RarDecoder::V5(st5) => {
                    rar5_decompress(st5, &packed, &*e, keep_history, &raw mut out)
                }
                RarDecoder::V4(st4) if (*e).unp_ver == 29 => rar4_decompress_v29(
                    st4,
                    packed.data,
                    packed.len,
                    (*e).unp_size as usize,
                    (*e).is_solid,
                    keep_history,
                    &raw mut out,
                ),
                RarDecoder::V4(_) => {
                    fprintf!(
                        error_stream(),
                        cstr!("Error: unsupported RAR%d version %u method %u on %s\n"),
                        ver,
                        (*e).unp_ver as i32,
                        (*e).method as i32,
                        (*e).name
                    );
                    false
                }
            };
        }
    }
    buf_free(&raw mut packed);
    if ok && out.len != (*e).unp_size as usize {
        ok = false;
    }
    if ok && (*e).has_crc {
        ok = rar_crc_matches(ver, e, kram_crc32(out.data, out.len));
    }
    if ok && !dir.is_null() {
        ok = write_verified(dir, dst.as_mut_ptr(), out.bytes());
    }
    if ok && !preview.is_null() {
        *preview = out;
    } else {
        buf_free(&raw mut out);
    }
    ok
}

unsafe fn rar_read_entry_from(
    r: *mut RarReader,
    e: *mut RarEntry,
    slot: &mut RarVolSlot,
    stop: *const i32,
    decoder: RarDecoder,
    keep_history: bool,
    dir: *mut i8,
    preview: *mut KramBuf,
) -> bool {
    let single_span = [RarSpan {
        vol: 0,
        offset: (*e).data_offset as u64,
        len: (*e).comp_size,
    }];
    let spans = if (*e).span_count > 0 {
        let start = (*e).first_span;
        let end = start + (*e).span_count as usize;
        &(&(*r).spans)[start..end]
    } else {
        &single_span[..]
    };
    let mut reader = if (*r).is_multi() {
        RarSpanReader::from_multi(&(*r).volumes, spans, slot, stop)
    } else {
        RarSpanReader::from_single(&raw mut (*r).input, spans, slot)
    };
    rar_read_entry_spans(&mut reader, e, decoder, keep_history, dir, preview)
}

unsafe extern "C" fn par_rar_unpack(i: usize, arg: *mut c_void) {
    let ctx: *mut RarUnpackCtx = arg.cast::<RarUnpackCtx>();
    let r = (*ctx).reader;
    // Only initialize lightweight control fields; Huffman tables remain
    // uninitialized until built on the first compressed block.
    let entry = (*r).entries.add((*ctx).first + i);
    let mut slot = RarVolSlot::new();
    let rc = if (*r).ver == 5 {
        let mut state = Rar5DecState::new();
        rar_read_entry_from(
            r,
            entry,
            &mut slot,
            ptr::null(),
            RarDecoder::V5(&mut state),
            false,
            (*ctx).out_dir,
            ptr::null_mut(),
        )
    } else {
        let mut state = Rar4DecState::new();
        rar_read_entry_from(
            r,
            entry,
            &mut slot,
            ptr::null(),
            RarDecoder::V4(&mut state),
            false,
            (*ctx).out_dir,
            ptr::null_mut(),
        )
    };
    *(*ctx).ok.add(i) = rc;
}

// How many of the next entries to work on together. A small entry counts with
// all its bytes. A big one has a fixed cost, and never more of those are open
// than there are workers. An entry over the budget runs by itself.
fn rar_next_batch(entries: &[RarEntry], ver: i32, workers: u64, budget: u64) -> usize {
    let (mut whole, mut big, mut most) = (0u64, 0u64, 0u64);
    for (i, e) in entries.iter().enumerate() {
        if ver == 5 && rar5_is_big(e) {
            let cost = rar5_big_cost(e);
            big += cost;
            most = most.max(cost);
        } else if e.method != 0 {
            whole = whole.saturating_add(e.comp_size.saturating_add(e.unp_size));
        }
        if i != 0 && whole.saturating_add(big.min(most * workers)) > budget {
            return i;
        }
    }
    entries.len()
}

pub(crate) unsafe fn rar_arc_unpack(
    archive_path: *mut i8,
    output_dir_or_null: *mut i8,
    stats: *mut KramUnpackStats,
    quiet: bool,
) -> bool {
    let t0: f64 = kram_now_sec();
    let mut r: RarReader = RarReader::new();
    if !rar_open(&raw mut r, archive_path) {
        return false;
    }
    if !scratch_names(
        output_dir_or_null,
        &mut (0..r.count).map(|i| {
            let e = &*r.entries.add(i);
            (e.name, e.is_dir)
        }),
    ) {
        rar_close(&raw mut r);
        return false;
    }
    if !r.is_multi() {
        kram_input_prefetch(&raw mut r.input, r.count);
    }
    let mut has_solid: bool = false;
    {
        let mut i: usize = 0;
        'cycle1: while i < r.count {
            if (*r.entries.wrapping_add(i)).is_solid {
                has_solid = true;
                break 'cycle1;
            }
            i += 1usize;
        }
    }
    let mut files_total: usize = 0;
    let mut files_ok: usize = 0;
    let mut total_raw: u64 = 0;
    let mut all_ok: bool = true;
    if has_solid {
        let mut st5 = Rar5DecState::new();
        let mut st4 = Rar4DecState::new();
        let mut slot = RarVolSlot::new();
        {
            let mut i: usize = 0;
            while i < r.count {
                let e: *mut RarEntry = r.entries.wrapping_add(i);
                let ok: bool = rar_read_entry_from(
                    &raw mut r,
                    e,
                    &mut slot,
                    ptr::null(),
                    if r.ver == 5 {
                        RarDecoder::V5(&mut st5)
                    } else {
                        RarDecoder::V4(&mut st4)
                    },
                    true,
                    output_dir_or_null,
                    ptr::null_mut::<KramBuf>(),
                );
                if !ok {
                    all_ok = false;
                }
                if !(*e).is_dir {
                    files_total += 1usize;
                    total_raw = total_raw.saturating_add((*e).unp_size);
                    if ok {
                        files_ok += 1usize;
                    }
                }
                i += 1usize;
            }
        }
        free(st5.win.cast::<c_void>());
        free(st4.win.cast::<c_void>());
    } else {
        let ok: *mut bool = if r.count != 0 {
            calloc(r.count, size_of::<bool>()).cast::<bool>()
        } else {
            ptr::null_mut::<bool>()
        };
        if r.count != 0 && ok.is_null() {
            rar_close(&raw mut r);
            return false;
        }
        // Non-solid entries can decode in memory-budgeted parallel batches.
        const WORKERS: i32 = 12;
        let workers = kram_cpu_count().clamp(1, WORKERS) as u64;
        let budget: u64 = kram_format_budget(192u32);
        {
            let mut first: usize = 0;
            while first < r.count {
                let rest = core::slice::from_raw_parts(r.entries.add(first), r.count - first);
                let end: usize = first + rar_next_batch(rest, r.ver, workers, budget);
                let mut ctx: RarUnpackCtx = RarUnpackCtx {
                    reader: &raw mut r,
                    first,
                    out_dir: output_dir_or_null,
                    ok: ok.wrapping_add(first),
                };
                parallel_entries(
                    end - first,
                    WORKERS,
                    !output_dir_or_null.is_null(),
                    par_rar_unpack,
                    ptr::from_mut(&mut ctx).cast(),
                );
                first = end;
            }
        }
        {
            let mut i: usize = 0;
            while i < r.count {
                if !*ok.wrapping_add(i) {
                    all_ok = false;
                }
                if !(*r.entries.wrapping_add(i)).is_dir {
                    files_total += 1usize;
                    total_raw = total_raw.saturating_add((*r.entries.wrapping_add(i)).unp_size);
                    if *ok.wrapping_add(i) {
                        files_ok += 1usize;
                    }
                }
                i += 1usize;
            }
        }
        free(ok.cast::<c_void>());
    }
    let ver: i32 = r.ver;
    if !all_ok && !r.is_multi() {
        kram_input_report(&raw const r.input, cstr!("RAR"), archive_path);
    }
    rar_close(&raw mut r);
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
            cstr!("%s RAR%d %zu/%zu files (%.2f MB) in %.2fs (%.1f MB/s)\n"),
            if !output_dir_or_null.is_null() {
                cstr!("Unpacked")
            } else {
                cstr!("Verified")
            },
            ver,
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

pub(crate) unsafe fn rar_arc_info(archive_path: *mut i8) -> bool {
    let mut r: RarReader = RarReader::new();
    if !rar_open(&raw mut r, archive_path) {
        return false;
    }
    let mut total_raw: u64 = 0;
    let mut files: usize = 0;
    {
        let mut i: usize = 0;
        while i < r.count {
            if !(*r.entries.wrapping_add(i)).is_dir {
                files += 1usize;
                total_raw = total_raw.saturating_add((*r.entries.wrapping_add(i)).unp_size);
            }
            i += 1usize;
        }
    }
    let arc_bytes = r.archive_bytes();
    let vols = r.vol_count();
    if vols > 1 {
        printf!(
            cstr!("RAR%d Archive: %s (%zu files, %zu volumes, %.2f MB raw -> %.2f MB archive, %.2f%%)\n"),
            r.ver,
            archive_path,
            files,
            vols,
            total_raw as f64 / 1048576.0f64,
            arc_bytes as f64 / 1048576.0f64,
            if total_raw != 0 {
                100.0f64 * arc_bytes as f64 / total_raw as f64
            } else {
                0.0f64
            }
        );
    } else {
        printf!(
            cstr!("RAR%d Archive: %s (%zu files, %.2f MB raw -> %.2f MB archive, %.2f%%)\n"),
            r.ver,
            archive_path,
            files,
            total_raw as f64 / 1048576.0f64,
            arc_bytes as f64 / 1048576.0f64,
            if total_raw != 0 {
                100.0f64 * arc_bytes as f64 / total_raw as f64
            } else {
                0.0f64
            }
        );
    }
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
            let e: *mut RarEntry = r.entries.wrapping_add(i);
            if !(*e).is_dir {
                let mut mbuf: [i8; 16] = [0; 16];
                if (*e).method == 0 {
                    strcpy(mbuf.as_mut_ptr(), cstr!("Store"));
                } else {
                    snprintf!(
                        &raw mut mbuf as *mut i8,
                        size_of::<[i8; 16]>(),
                        cstr!("M%u-LZSS"),
                        (*e).method as i32
                    );
                }
                printf!(
                    cstr!("  %-8s %12llu %12llu %7.2f%% %08X  %s\n"),
                    &raw mut mbuf as *mut i8,
                    (*e).unp_size,
                    (*e).comp_size,
                    if (*e).unp_size != 0 {
                        100.0f64 * (*e).comp_size as f64 / (*e).unp_size as f64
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
    rar_close(&raw mut r);
    true
}

pub(crate) unsafe fn rar_arc_list(archive_path: *mut i8, out: *mut KramArcListing) -> bool {
    memset(out.cast::<c_void>(), 0, size_of::<KramArcListing>());
    let mut r: RarReader = RarReader::new();
    if !rar_open(&raw mut r, archive_path) {
        return false;
    }
    let vols = r.vol_count();
    let multi = vols > 1;
    (*out).fmt = ARC_FMT_RAR;
    if multi {
        snprintf!(
            &raw mut (*out).format_detail as *mut i8,
            size_of::<[i8; 32]>(),
            cstr!("RAR%d (%zu vols)"),
            r.ver,
            vols
        );
    } else {
        snprintf!(
            &raw mut (*out).format_detail as *mut i8,
            size_of::<[i8; 32]>(),
            cstr!("RAR%d"),
            r.ver
        );
    }
    (*out).archive_bytes = r.archive_bytes();
    (*out).n_entries = r.count;
    if r.count > 0usize {
        (*out).entries = calloc(r.count, size_of::<KramListEntry>()).cast::<KramListEntry>();
        if (*out).entries.is_null() {
            rar_close(&raw mut r);
            return false;
        }
        {
            let mut i: usize = 0;
            while i < r.count {
                let re = &*r.entries.wrapping_add(i);
                let le = &mut *(*out).entries.wrapping_add(i);
                le.path = re.name;
                // transfer ownership
                (*r.entries.wrapping_add(i)).name = ptr::null_mut::<i8>();
                le.raw_size = re.unp_size;
                le.packed_size = re.comp_size;
                le.checksum = re.crc32;
                le.is_dir = re.is_dir;
                le.offset = if multi { i as u64 } else { re.data_offset as u64 };
                le.how = rar_how(re, r.ver) | if multi { RAR_MULTI } else { 0 };
                if re.method == 0 {
                    snprintf!(
                        &raw mut le.method as *mut i8,
                        size_of::<[i8; 24]>(),
                        cstr!("Store")
                    );
                } else {
                    snprintf!(
                        &raw mut le.method as *mut i8,
                        size_of::<[i8; 24]>(),
                        cstr!("M%u-LZSS"),
                        re.method as i32
                    );
                }
                if !re.is_dir {
                    // A damaged file can claim any size.
                    let size = re.unp_size;
                    (*out).total_raw_bytes = (*out).total_raw_bytes.saturating_add(size);
                }
                i += 1usize;
            }
        }
    }
    rar_close(&raw mut r);
    true
}

const RAR_HAS_CRC: u32 = 1 << 21;
const RAR_SOLID: u32 = 1 << 22;
const RAR_ENCRYPTED: u32 = 1 << 23;
const RAR_V5: u32 = 1 << 24;
const RAR_MULTI: u32 = 1 << 25;

// The method, version and dictionary size (a power of two) share a word.
fn rar_how(e: &RarEntry, ver: i32) -> u32 {
    let flag = |set: bool, bit: u32| if set { bit } else { 0 };
    u32::from(e.method)
        | u32::from(e.unp_ver) << 8
        | e.dict_size.trailing_zeros() << 16
        | flag(e.has_crc, RAR_HAS_CRC)
        | flag(e.is_solid, RAR_SOLID)
        | flag(e.is_encrypted, RAR_ENCRYPTED)
        | flag(ver == 5, RAR_V5)
}

// Read a listed file of up to 256 MiB without its header. Solid entries and
// multi-volume archives use the cached session headers.
pub(crate) unsafe fn rar_read_listed(
    solid: &mut Option<Box<RarSolid>>,
    archive_path: *mut i8,
    input: *mut KramInput,
    item: &KramListEntry,
    out: *mut KramBuf,
) -> bool {
    if item.how & (RAR_SOLID | RAR_MULTI) != 0 {
        return rar_read_solid(solid, archive_path, input, item, out);
    }
    let mut e = RarEntry {
        name: item.path,
        comp_size: item.packed_size,
        unp_size: item.raw_size,
        crc32: item.checksum,
        data_offset: item.offset as usize,
        first_span: 0,
        span_count: 0,
        method: item.how as u8,
        unp_ver: (item.how >> 8) as u8,
        dict_size: 1 << (item.how >> 16 & 31),
        has_crc: item.how & RAR_HAS_CRC != 0,
        is_dir: false,
        is_solid: false,
        is_encrypted: item.how & RAR_ENCRYPTED != 0,
    };
    if e.unp_size > 256 << 20 {
        return false;
    }
    let (mut st4, mut st5);
    let decoder = if item.how & RAR_V5 != 0 {
        st5 = Rar5DecState::new();
        RarDecoder::V5(&mut st5)
    } else {
        st4 = Rar4DecState::new();
        RarDecoder::V4(&mut st4)
    };
    let span = [RarSpan {
        vol: 0,
        offset: e.data_offset as u64,
        len: e.comp_size,
    }];
    let mut slot = RarVolSlot::new();
    let mut reader = RarSpanReader::from_single(input, &span, &mut slot);
    rar_read_entry_spans(&mut reader, &raw mut e, decoder, false, ptr::null_mut(), out)
}

// The headers and decoder of a solid or multi-volume archive. The next preview
// goes on from here instead of rescanning headers or unpacking earlier files.
pub(crate) struct RarSolid {
    r: RarReader,
    st5: Rar5DecState,
    st4: Rar4DecState,
    // The dictionary has every file before this one. usize::MAX means that it
    // cannot be used.
    next: usize,
    header_bytes: usize,
}

impl RarSolid {
    unsafe fn reset_decoder(&mut self) {
        free(self.st5.win.cast());
        free(self.st4.win.cast());
        self.st5 = Rar5DecState::new();
        self.st4 = Rar4DecState::new();
        self.next = usize::MAX;
    }

    unsafe fn read(&mut self, item: &KramListEntry, stop: *const i32, out: *mut KramBuf) -> bool {
        let multi = item.how & RAR_MULTI != 0;
        let entries = core::slice::from_raw_parts_mut(self.r.entries, self.r.count);
        let target = if multi {
            let idx = item.offset as usize;
            if idx >= entries.len() || entries[idx].is_dir {
                return false;
            }
            idx
        } else {
            let Some(pos) = entries
                .iter()
                .position(|e| !e.is_dir && e.data_offset as u64 == item.offset)
            else {
                return false;
            };
            pos
        };
        let mut slot = RarVolSlot::new();
        if multi && item.how & RAR_SOLID == 0 {
            let e = self.r.entries.add(target);
            if (*e).unp_size > 256 << 20 {
                return false;
            }
            let (mut st4, mut st5);
            let decoder = if self.r.ver == 5 {
                st5 = Rar5DecState::new();
                RarDecoder::V5(&mut st5)
            } else {
                st4 = Rar4DecState::new();
                RarDecoder::V4(&mut st4)
            };
            return rar_read_entry_from(
                &raw mut self.r,
                e,
                &mut slot,
                stop,
                decoder,
                false,
                ptr::null_mut(),
                out,
            );
        }
        // Rewind to the entry that starts the chain, unless the decoder is
        // already somewhere between there and the wanted entry.
        let mut first = target;
        while first > 0 && (entries[first].is_dir || entries[first].is_solid) {
            first -= 1;
        }
        if self.next > first && self.next <= target {
            first = self.next;
        } else {
            self.reset_decoder();
        }
        for i in first..=target {
            let e = self.r.entries.add(i);
            if (*e).is_dir {
                continue;
            }
            // A preview that ends between two entries can be continued.
            if kram_stopped(stop) {
                self.next = i;
                return false;
            }
            self.next = usize::MAX;
            let mut data = KramBuf::EMPTY;
            let decoder = if self.r.ver == 5 {
                RarDecoder::V5(&mut self.st5)
            } else {
                RarDecoder::V4(&mut self.st4)
            };
            if (*e).unp_size > 256 << 20
                || !rar_read_entry_from(
                    &raw mut self.r,
                    e,
                    &mut slot,
                    ptr::null(),
                    decoder,
                    true,
                    ptr::null_mut(),
                    &raw mut data,
                )
            {
                return false;
            }
            self.next = i + 1;
            if i == target {
                *out = data;
                return true;
            }
            buf_free(&raw mut data);
        }
        false
    }
}

impl Drop for RarSolid {
    fn drop(&mut self) {
        unsafe {
            self.reset_decoder();
            rar_close(&raw mut self.r);
        }
    }
}

unsafe fn rar_read_solid(
    solid: &mut Option<Box<RarSolid>>,
    archive_path: *mut i8,
    input: *mut KramInput,
    item: &KramListEntry,
    out: *mut KramBuf,
) -> bool {
    let multi = item.how & RAR_MULTI != 0;
    let is_solid = item.how & RAR_SOLID != 0;
    let known = solid.is_some();
    let s = solid.get_or_insert_with(|| {
        Box::new(RarSolid {
            r: RarReader::new(),
            st5: Rar5DecState::new(),
            st4: Rar4DecState::new(),
            next: usize::MAX,
            header_bytes: 0,
        })
    });
    let mut ok = if known {
        true
    } else if multi {
        rar_open_internal(&raw mut s.r, archive_path, true) && s.r.count != 0
    } else {
        // Borrow the open file for this call only.
        s.r.input = *input;
        rar_read_headers(&raw mut s.r) && s.r.count != 0
    };
    if !multi {
        s.r.input = *input;
    }
    if ok && !known {
        let entry_bytes: usize = core::slice::from_raw_parts(s.r.entries, s.r.count)
            .iter()
            .map(|e| size_of::<RarEntry>() + strlen(e.name) + 1)
            .sum();
        let vol_bytes: usize = s
            .r
            .volumes
            .iter()
            .map(|v| v.as_bytes_with_nul().len())
            .sum();
        let span_bytes = s.r.spans.len() * size_of::<RarSpan>();
        s.header_bytes = entry_bytes + vol_bytes + span_bytes;
    }
    if ok {
        // Finish a solid entry once it is started. Its data is needed for the
        // next preview as well.
        if !multi {
            s.r.input.stop = ptr::null();
        }
        ok = s.read(item, (*input).stop, out);
    }
    if !multi {
        s.r.input = core::mem::zeroed();
    }
    let window = if !is_solid {
        0
    } else if s.r.ver == 5 {
        s.st5.win_size
    } else {
        RAR4_WIN_SIZE
    };
    let drop_session = if !s.r.input.multi.is_null() {
        true
    } else if is_solid {
        s.next == usize::MAX || (s.header_bytes + window) as u64 > kram_preview_limit()
    } else {
        !ok || s.header_bytes as u64 > kram_preview_limit()
    };
    if drop_session {
        *solid = None;
    }
    ok
}

pub(crate) unsafe fn rar_arc_extract_one(
    archive_path: *mut i8,
    entry_path: *mut i8,
    out: *mut KramBuf,
) -> bool {
    buf_init(out);
    if entry_path.is_null() {
        return false;
    }
    let mut r: RarReader = RarReader::new();
    if !rar_open(&raw mut r, archive_path) {
        return false;
    }
    let mut target: usize = r.count;
    {
        let mut i: usize = 0;
        'cycle1: while i < r.count {
            if !(*r.entries.wrapping_add(i)).is_dir
                && _stricmp((*r.entries.wrapping_add(i)).name, entry_path) == 0
            {
                target = i;
                break 'cycle1;
            }
            i += 1usize;
        }
    }
    if target == r.count {
        rar_close(&raw mut r);
        return false;
    }
    // For solid targets, rewind to the non-solid entry starting the chain.
    let mut start: usize = target;
    while start > 0usize
        && ((*r.entries.wrapping_add(start)).is_dir || (*r.entries.wrapping_add(start)).is_solid)
    {
        start -= 1usize;
    }
    let mut st5 = Rar5DecState::new();
    let mut st4 = Rar4DecState::new();
    let mut slot = RarVolSlot::new();
    let mut ok: bool = false;
    {
        let mut i: usize = start;
        'cycle3: while i <= target {
            'step3: {
                let e: *mut RarEntry = r.entries.wrapping_add(i);
                if (*e).is_dir {
                    break 'step3;
                }
                if (*e).unp_size > (256u32 * 1024u32 * 1024u32) as u64 {
                    ok = false;
                    break 'cycle3;
                }
                let mut tmp: KramBuf = unsafe { core::mem::zeroed() };
                ok = rar_read_entry_from(
                    &raw mut r,
                    e,
                    &mut slot,
                    ptr::null(),
                    if r.ver == 5 {
                        RarDecoder::V5(&mut st5)
                    } else {
                        RarDecoder::V4(&mut st4)
                    },
                    true,
                    ptr::null_mut::<i8>(),
                    &raw mut tmp,
                );
                if i == target {
                    if ok {
                        *out = tmp;
                    } else {
                        buf_free(&raw mut tmp);
                    }
                    break 'cycle3;
                }
                buf_free(&raw mut tmp);
                if !ok {
                    break 'cycle3;
                }
            }
            i += 1usize;
        }
    }
    free(st5.win.cast::<c_void>());
    free(st4.win.cast::<c_void>());
    rar_close(&raw mut r);
    if !ok {
        buf_free(out);
    }
    ok
}

#[cfg(test)]
mod table_tests {
    use super::*;

    #[test]
    fn cached_search_matches_links_across_wraparound() {
        // Force common triples with many different fourth bytes. Vary the
        // suffix and run past the 128 KiB dictionary boundary.
        let mut data = alloc::vec::Vec::new();
        for i in 0..8192u32 {
            data.extend_from_slice(b"ite");
            data.extend_from_slice(&i.wrapping_mul(0x9e37_79b1).to_le_bytes());
            data.extend_from_slice(b"item-name-value\n");
        }
        data.extend_from_slice(b"ite");
        for chain in [12, 32, 96] {
            let mut encode = |row| {
                let mut output = alloc::vec::Vec::new();
                assert!(unsafe {
                    rar5_compress(
                        data.as_mut_ptr(),
                        data.len(),
                        0,
                        chain,
                        row,
                        &mut output,
                        ptr::null_mut(),
                    )
                });
                assert!(!output.is_empty());
                output
            };
            let linked = encode(0);
            let row = rar5_row_size(1 << 20, chain, true);
            assert!(encode(row) == linked);
        }
    }

    // Eight canonical codes of equal length for 0..3 and 16..19.
    const HEADER: [u8; 5] = [0x33, 0x33, 0xfa, 0x33, 0x33];

    fn decode(tail: &[u8], table: &mut [u8]) -> (bool, usize) {
        let input = [HEADER.as_slice(), tail].concat();
        let mut reader = RarBr::new(&input, 0, input.len(), input.len() * 8);
        let mut bd = core::mem::MaybeUninit::uninit();
        let ok = read_table_lengths(&mut reader, &input, &mut bd, table);
        (ok, reader.bit_pos)
    }

    #[test]
    fn rar5_slots_and_rar4_distance_formula() {
        for len in 2..=2048u32 {
            let s = rar5_len_to_slot(len);
            assert!(s.slot < 44);
            let base = if s.slot < 8 {
                2 + s.slot as u32
            } else {
                let lb = (s.slot as u32 >> 2) - 1;
                assert_eq!(lb, s.bits);
                2 + ((4 | (s.slot as u32 & 3)) << lb)
            };
            assert_eq!(base + s.extra, len);
        }
        for d in [1, 2, 3, 4, 5, 6, 7, 8, 9, 16, 256, 257, 8192, 8193, 262144, 2097152] {
            let s = rar5_dist_to_slot(d);
            assert!(s.slot < 64);
            let decoded = if s.slot < 4 {
                s.slot as u32 + 1
            } else {
                let db = (s.slot as u32 >> 1) - 1;
                assert_eq!(db, s.bits);
                ((2 | (s.slot as u32 & 1)) << db) + s.extra + 1
            };
            assert_eq!(decoded, d);
        }
        let (mut exp_dist, mut exp_bits) = (0u32, 0u32);
        for ds in 0..60u32 {
            let bits = if ds < 4 { 0 } else { (ds - 2) >> 1 };
            let base = if ds < 4 { ds } else { (2 | (ds & 1)) << bits };
            assert_eq!(bits, exp_bits);
            assert_eq!(base, exp_dist);
            exp_dist += 1u32 << exp_bits;
            if ds >= 3 && (ds & 1) == 1 {
                exp_bits += 1;
            }
        }
    }

    #[test]
    fn emit_block_inplace_exact_limit_boundary() {
        // Build a small byte_cnt == 1 block and verify limit == size + 1 succeeds
        // while limit == size rejects cleanly.
        let toks: alloc::vec::Vec<Rar5Tok> = b"ABRACADABRA ABRACADABRA!"
            .iter()
            .map(|&b| Rar5Tok {
                lsym: u16::from(b),
                len: 0,
                dist: 0,
            })
            .collect();
        let mut exact = alloc::vec::Vec::new();
        assert!(rar5_emit_block(&mut exact, 1024, &toks, true));
        let exact_size = exact.len();
        assert!(exact_size < 255);

        let mut at_edge = alloc::vec::Vec::new();
        assert!(rar5_emit_block(&mut at_edge, exact_size + 1, &toks, true));
        assert_eq!(at_edge, exact);

        let mut over = alloc::vec::Vec::new();
        assert!(!rar5_emit_block(&mut over, exact_size, &toks, true));
        assert!(over.is_empty());
    }

    // One RAR5 file. Copies can start in the files before it.
    struct Member {
        raw: alloc::vec::Vec<u8>,
        toks: alloc::vec::Vec<Rar5Tok>,
        flags: u64,
        dict_bits: u64,
        extra: &'static [u8],
    }

    impl Member {
        fn text(text: &[u8]) -> Self {
            let toks = text.iter().map(|&b| Rar5Tok {
                lsym: u16::from(b),
                len: 0,
                dist: 0,
            });
            Self {
                raw: text.to_vec(),
                toks: toks.collect(),
                flags: 4,
                dict_bits: 0,
                extra: &[],
            }
        }

        // A solid file: some text, then bytes from the given distance back.
        fn copy(text: &[u8], before: &[u8], dist: usize, len: usize) -> Self {
            let mut file = Self::text(text);
            let mut all = [before, text].concat();
            for _ in 0..len {
                all.push(all[all.len() - dist]);
            }
            file.raw = all.split_off(before.len());
            let bonus = usize::from(dist > 256);
            file.toks.push(Rar5Tok {
                lsym: 262 + rar5_len_to_slot((len - bonus) as u32).slot as u16,
                len: (len - bonus) as u16,
                dist: dist as u32,
            });
            file
        }
    }

    unsafe fn rar5_archive(files: &[(&str, bool, Member)]) -> alloc::vec::Vec<u8> {
        let mut out = KramBuf::EMPTY;
        out.append(b"Rar!\x1a\x07\x01\0");
        rar5_append_block(&mut out, [1, 0, 0].as_mut_ptr(), 3);
        for (name, solid, file) in files {
            let mut packed = alloc::vec::Vec::new();
            assert!(file.toks.is_empty() || rar5_emit_block(&mut packed, 65536, &file.toks, true));
            let mut head = KramBuf::EMPTY;
            for value in [2, 3, file.extra.len(), packed.len()] {
                head.write_varint(value as u64);
            }
            for value in [file.flags, file.raw.len() as u64, 0] {
                head.write_varint(value);
            }
            let crc = kram_crc32(file.raw.as_ptr().cast_mut(), file.raw.len());
            head.append(&crc.to_le_bytes());
            let solid = if *solid { 64 } else { 0 };
            for value in [3 << 7 | solid | file.dict_bits << 10, 0, name.len() as u64] {
                head.write_varint(value);
            }
            head.append(name.as_bytes());
            head.append(file.extra);
            rar5_append_block(&mut out, head.data, head.len);
            buf_free(&mut head);
            out.append(&packed);
        }
        rar5_append_block(&mut out, [5, 0, 0].as_mut_ptr(), 3);
        out.take_vec()
    }

    // What the desktop knows about an archive, and what it keeps for it.
    struct Preview {
        path: alloc::ffi::CString,
        listing: KramArcListing,
        solid: Option<Box<RarSolid>>,
        stop: i32,
    }

    impl Preview {
        unsafe fn new(name: &str, archive: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!("kram-{name}-{}", std::process::id()));
            std::fs::write(&path, archive).unwrap();
            let mut preview = Self {
                path: alloc::ffi::CString::new(path.to_str().unwrap()).unwrap(),
                listing: core::mem::zeroed(),
                solid: None,
                stop: 0,
            };
            assert!(rar_arc_list(
                preview.path.as_ptr().cast_mut(),
                &mut preview.listing
            ));
            preview
        }

        unsafe fn read(&mut self, i: usize) -> Option<alloc::vec::Vec<u8>> {
            let mut input = core::mem::zeroed();
            assert!(kram_input_open(&mut input, self.path.as_ptr().cast_mut()));
            input.stop = &self.stop;
            let entry = &*self.listing.entries.add(i);
            let mut out = KramBuf::EMPTY;
            let ok = rar_read_listed(
                &mut self.solid,
                self.path.as_ptr().cast_mut(),
                &mut input,
                entry,
                &mut out,
            );
            kram_input_close(&mut input);
            ok.then(|| out.take_vec())
        }
    }

    impl Drop for Preview {
        fn drop(&mut self) {
            unsafe { kram_arc_listing_free(&mut self.listing) };
            let _ = std::fs::remove_file(self.path.to_str().unwrap());
        }
    }

    #[test]
    fn solid_previews_go_on_where_the_last_one_ended() {
        // Three files share a dictionary, with a folder between them. Two
        // more start a new one.
        let a = Member::text(b"The first file has some words in it.");
        let b = Member::copy(b"Again: ", &a.raw, a.raw.len() + 7, 30);
        let before_c = [a.raw.as_slice(), &b.raw].concat();
        let c = Member::copy(b"", &before_c, before_c.len(), 60);
        let d = Member::text(b"Nothing before this one is needed.");
        let e = Member::copy(b"But here: ", &d.raw, d.raw.len() + 10, 20);
        let texts = [&a, &b, &b, &c, &d, &e].map(|file| file.raw.clone());
        assert_eq!(texts[1], b"Again: The first file has some words ");
        assert_eq!(texts[5], b"But here: Nothing before this ");
        let mut folder = Member::text(b"");
        folder.flags = 1 | 4;
        unsafe {
            let archive = rar5_archive(&[
                ("a", false, a),
                ("b", true, b),
                ("folder", true, folder),
                ("c", true, c),
                ("d", false, d),
                ("e", true, e),
            ]);
            let mut preview = Preview::new("solid", &archive);
            for i in [3, 1, 3, 5, 4, 0, 1, 5, 3] {
                assert_eq!(preview.read(i).as_ref(), Some(&texts[i]), "file {i}");
            }

            // Go on after b. A new start would now fail on the first file.
            assert!(preview.read(1).is_some());
            let solid = preview.solid.as_mut().unwrap();
            assert_eq!(solid.next, 2);
            (*solid.r.entries).crc32 ^= 1;
            // Stopping keeps the place, too.
            preview.stop = 1;
            assert!(preview.read(3).is_none());
            preview.stop = 0;
            assert_eq!(preview.read(3).as_ref(), Some(&texts[3]));
            // After a failure, nothing of the old state is used again.
            assert!(preview.read(1).is_none());
            assert!(preview.solid.is_none());
            assert_eq!(preview.read(1).as_ref(), Some(&texts[1]));
        }
    }

    #[test]
    fn solid_previews_refuse_damage_and_large_dictionaries_are_not_kept() {
        let mut a = Member::text(b"The first file has some words in it.");
        let mut b = Member::copy(b"Again: ", &a.raw, a.raw.len() + 7, 30);
        let text = b.raw.clone();
        (a.dict_bits, b.dict_bits) = (10, 10); // 128 MiB
        unsafe {
            let mut archive = rar5_archive(&[("a", false, a), ("b", true, b)]);
            let mut preview = Preview::new("large", &archive);
            assert_eq!(preview.read(1), Some(text));
            assert!(preview.solid.is_none());
            // Damage in the first file also makes the second one wrong.
            let first = &*preview.listing.entries;
            let end = (first.offset + first.packed_size) as usize;
            archive[end - 1] ^= 0x80;
            drop(preview);
            let mut preview = Preview::new("damaged", &archive);
            assert!(preview.read(0).is_none());
            assert!(preview.read(1).is_none());

            // The extra record alone marks a file as encrypted.
            let mut secret = Member::text(b"secret");
            secret.extra = &[1, 1];
            let archive = rar5_archive(&[("a", false, secret)]);
            let mut preview = Preview::new("secret", &archive);
            assert!(preview.read(0).is_none());
        }
    }

    #[test]
    fn absurd_sizes_do_not_wrap_the_total() {
        // Two files that claim 8 EiB each. Together that is one more than fits.
        unsafe {
            let mut archive = KramBuf::EMPTY;
            archive.append(b"Rar!\x1a\x07\x01\0");
            rar5_append_block(&mut archive, [1, 0, 0].as_mut_ptr(), 3);
            for name in [b"a", b"b"] {
                let mut head = KramBuf::EMPTY;
                for value in [2, 0, 0, 1 << 63, 0, 0, 0, 1] {
                    head.write_varint(value);
                }
                head.append(name);
                rar5_append_block(&mut archive, head.data, head.len);
                buf_free(&mut head);
            }
            rar5_append_block(&mut archive, [5, 0, 0].as_mut_ptr(), 3);
            let preview = Preview::new("absurd", &archive.take_vec());
            assert_eq!(preview.listing.n_entries, 2);
            assert_eq!(preview.listing.total_raw_bytes, u64::MAX);
        }
    }

    #[test]
    fn both_repeat_widths_and_previous_table_deltas() {
        // A 1, three copies, a 2, eleven copies, four zeros, then a
        // long zero run whose last entries fall beyond this table.
        let codes = [0x30, 0x2a, 0x03, 0x1f, 0xfc];
        for (initial, a, b) in [(0, 1, 2), (15, 0, 1)] {
            let mut table = [initial; 32];
            assert_eq!(decode(&codes, &mut table[..31]), (true, 78));
            assert_eq!(table[..4], [a; 4]);
            assert_eq!(table[4..16], [b; 12]);
            assert_eq!(table[16..31], [0; 15]);
            assert_eq!(table[31], initial);
        }
    }

    #[test]
    fn first_entry_cannot_repeat_a_predecessor() {
        for first in [0x80, 0xa0] {
            let mut table = [7; 8];
            assert!(!decode(&[first, 0], &mut table).0);
            assert_eq!(table, [7; 8]);
        }
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use alloc::vec::Vec;

    fn noise(len: usize, mut seed: u32) -> Vec<u8> {
        (0..len)
            .map(|_| {
                seed = seed.wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
                (seed >> 24) as u8
            })
            .collect()
    }

    fn entry(comp_size: u64, unp_size: u64, dict_size: usize) -> RarEntry {
        RarEntry {
            comp_size,
            unp_size,
            dict_size,
            method: 3,
            ..unsafe { core::mem::zeroed() }
        }
    }

    unsafe fn through_window(packed: &mut [u8], e: &RarEntry) -> Option<u32> {
        let mut input: KramInput = core::mem::zeroed();
        input.cache = packed.as_mut_ptr();
        input.len = packed.len();
        input.end = packed.len();
        let span = [RarSpan {
            vol: 0,
            offset: e.data_offset as u64,
            len: e.comp_size,
        }];
        let mut slot = RarVolSlot::new();
        let mut reader = RarSpanReader::from_single(&mut input, &span, &mut slot);
        rar5_decompress_big(&mut Rar5DecState::new(), &mut reader, e, ptr::null_mut())
    }

    unsafe fn as_a_whole(packed: &mut [u8], e: &RarEntry) -> Option<u32> {
        let input = KramBuf {
            data: packed.as_mut_ptr(),
            len: packed.len(),
            cap: packed.len(),
        };
        let mut out = KramBuf::EMPTY;
        let ok = rar5_decompress(&mut Rar5DecState::new(), &input, e, false, &mut out);
        let crc = ok.then(|| kram_crc32(out.data, out.len));
        buf_free(&mut out);
        crc
    }

    #[test]
    fn window_and_whole_file_agree() {
        // Copy from the far end of the dictionary. The content is longer than
        // the window and its packed bytes take several reads.
        const DICT: usize = 128 << 10;
        let mut data = noise((11 << 20) + 5, 1);
        for at in (DICT..data.len() - 5000).step_by(9001) {
            let from = at - DICT + at % 3;
            data.copy_within(from..from + 4000 + at % 1000, at);
        }
        let mut packed = Vec::new();
        unsafe {
            assert!(rar5_compress(
                data.as_mut_ptr(),
                data.len(),
                0,
                32,
                0,
                &mut packed,
                ptr::null_mut(),
            ));
            assert!(packed.len() > 2 * RAR5_READ && packed.len() < data.len() / 3 * 2);
            let e = entry(packed.len() as u64, data.len() as u64, DICT);
            assert!(rar5_window_size(&e) < data.len());
            let crc = Some(kram_crc32(data.as_mut_ptr(), data.len()));
            assert_eq!(as_a_whole(&mut packed, &e), crc);
            assert_eq!(through_window(&mut packed, &e), crc);
            // Damage must have the same outcome too.
            for i in 0..40 {
                let at = packed.len() / 41 * (i + 1) + i;
                packed[at] ^= 1 << (i % 8);
                let found = through_window(&mut packed, &e);
                assert_ne!(found, crc);
                assert_eq!(found, as_a_whole(&mut packed, &e));
                packed[at] ^= 1 << (i % 8);
            }
            for cut in [1, 2, 700_000, packed.len() - 1] {
                let len = packed.len() - cut;
                let short = entry(len as u64, data.len() as u64, DICT);
                assert_eq!(through_window(&mut packed[..len], &short), None);
            }
        }
    }

    #[test]
    fn filters_reach_across_steps() {
        // Every other byte may start an x86 or an ARM call.
        let mut raw = noise((13 << 20) + 77, 2);
        for i in (0..raw.len()).step_by(2) {
            raw[i] = 0xe8 + raw[i] % 4;
        }
        const MIB: u64 = 1 << 20;
        let filters: Vec<Rar5Filter> = [
            // The longest block, one right behind it, and tiny ones.
            (0, 4 * MIB, 0, 3),
            (4 * MIB, 65536, 1, 0),
            (4 * MIB + 65536, 5, 2, 0),
            (4 * MIB + 65541, 1, 0, 1),
            // Unaligned, and longer than a step.
            (5 * MIB + 4095, 4 * MIB, 2, 0),
            // Two on the same bytes, a nested one and two that overlap.
            (10 * MIB, 99_999, 3, 0),
            (10 * MIB, 99_999, 0, 32),
            (10 * MIB + 5, 77, 1, 0),
            (11 * MIB + 1, 1_000_000, 0, 2),
            (11 * MIB + 700_000, 1_000_000, 1, 0),
            // Past the end of the file.
            (13 * MIB, 4 * MIB, 0, 4),
            (14 * MIB, 65536, 0, 1),
        ]
        .map(|(block_start, len, r#type, channels)| Rar5Filter {
            block_start,
            block_len: len as u32,
            r#type,
            channels,
        })
        .into();
        let e = entry(1, raw.len() as u64, 128 << 10);
        unsafe {
            let mut expected = raw.clone();
            for f in &filters {
                rar5_apply_filter(f, expected.as_mut_ptr(), 0, expected.len());
            }
            let mut out = Rar5Out::window(&e, ptr::null_mut()).unwrap();
            let (mut pos, mut declared) = (0, 0);
            loop {
                let (from, to) = (out.base + pos, out.base + out.stop);
                while declared < filters.len() && filters[declared].block_start < to as u64 {
                    out.filters.push(filters[declared]);
                    declared += 1;
                }
                ptr::copy_nonoverlapping(raw[from..to].as_ptr(), out.data.add(pos), to - from);
                pos = out.stop;
                if pos == out.limit {
                    break;
                }
                pos = out.advance(pos).unwrap();
                // Matches need the bytes from before the filters.
                let kept = core::slice::from_raw_parts(out.data, pos);
                assert!(pos >= e.dict_size && kept == &raw[out.base..out.base + pos]);
            }
            assert!(out.base != 0 && out.cap <= rar5_window_size(&e));
            assert!(out.save(pos));
            assert_eq!(out.crc, kram_crc32(expected.as_mut_ptr(), expected.len()));

            // No real filter holds back more than 4 MiB.
            let mut out = Rar5Out::window(&e, ptr::null_mut()).unwrap();
            out.filters.push(Rar5Filter {
                block_start: 0,
                block_len: 5 << 20,
                r#type: 1,
                channels: 0,
            });
            let mut pos = 0;
            while let Some(next) = out.advance(pos) {
                pos = out.stop.max(next);
                assert!(pos < 5 << 20);
            }
        }
    }

    #[test]
    fn x86_offsets_start_again_every_16_mib() {
        for (at, offset) in [(5, 5), ((16 << 20) - 1, 0xff_ffff), (17 << 20, 1 << 20)] {
            // The filter counts from behind the call byte.
            let mut code = [0xe8, 0x56, 0x34, 0x12, 0, 0, 0, 0];
            let filter = Rar5Filter {
                block_start: at,
                block_len: 8,
                r#type: 1,
                channels: 0,
            };
            unsafe { rar5_apply_filter(&filter, code.as_mut_ptr(), at as usize, 8) };
            let target = 0x12_3456u32.wrapping_sub((offset + 1) % (16 << 20));
            assert_eq!(code[1..5], target.to_le_bytes(), "{at}");
        }
    }

    #[test]
    fn huge_claims_take_no_memory() {
        let mut packed = noise(5000, 3);
        let e = entry(packed.len() as u64, 1 << 40, 2 << 30);
        unsafe {
            let out = Rar5Out::window(&e, ptr::null_mut()).unwrap();
            assert!(out.size > 2 << 30 && out.cap == RAR5_STEP + RAR5_MAX_MATCH);
            drop(out);
            assert_eq!(through_window(&mut packed, &e), None);
            let e = entry(packed.len() as u64, u64::MAX, 2 << 30);
            assert_eq!(through_window(&mut packed, &e), None);
        }
    }

    #[test]
    fn batches_stay_in_the_memory_budget() {
        const MIB: u64 = 1 << 20;
        let next = |list: &[RarEntry], ver| rar_next_batch(list, ver, 12, 192 * MIB);
        // A window for every worker fits, so there is no need to stop.
        let big = entry(100 * MIB, 128 * MIB, 2 << 20);
        assert!(12 * rar5_big_cost(&big) <= 192 * MIB);
        assert_eq!(next(&[big; 40], 5), 40);
        assert_eq!(rar_next_batch(&[big; 40], 5, 12, 32 * MIB), 2);
        // RAR4 has no windows, and one entry always runs.
        assert_eq!(next(&[big; 40], 4), 1);
        assert_eq!(next(&[entry(MIB, 1 << 40, 1 << 30); 40], 5), 1);
        let small = entry(MIB, 2 * MIB, 2 << 20);
        assert_eq!(next(&[small; 100], 5), 64);
        let rest = (192 * MIB - rar5_big_cost(&big)) / (3 * MIB);
        let mixed = [[big; 1].as_slice(), &[small; 100]].concat();
        assert_eq!(next(&mixed, 5), 1 + rest as usize);
        // No batch is shorter than with whole files in memory.
        for dict in 17..32 {
            for size in 1..200 {
                let e = entry(size * MIB / 2, size * MIB, 1 << dict);
                let whole = 192 * MIB / (e.comp_size + e.unp_size);
                assert!(next(&[e; 50], 5) as u64 >= whole.clamp(1, 50));
            }
        }
    }
}

#[cfg(test)]
mod multivolume_tests {
    use super::*;
    use core::sync::atomic::{AtomicUsize, Ordering};
    use std::{ffi::CString, fs, path::PathBuf, vec::Vec};

    fn temp_dir(tag: &str) -> PathBuf {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kram-rar-mv-{tag}-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn c_path(path: &std::path::Path) -> CString {
        CString::new(path.to_str().unwrap()).unwrap()
    }

    unsafe fn rar4_push_block(out: &mut Vec<u8>, htype: u8, hflags: u16, body: &[u8]) {
        let hsize = (7 + body.len()) as u16;
        let mut hdr = Vec::with_capacity(hsize as usize);
        hdr.extend_from_slice(&[0u8; 2]);
        hdr.push(htype);
        hdr.extend_from_slice(&hflags.to_le_bytes());
        hdr.extend_from_slice(&hsize.to_le_bytes());
        hdr.extend_from_slice(body);
        let crc = (kram_crc32(hdr.as_mut_ptr().add(2), hdr.len() - 2) & 0xffff) as u16;
        hdr[0..2].copy_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&hdr);
    }

    unsafe fn rar4_push_file_part(
        out: &mut Vec<u8>,
        name: &str,
        split_before: bool,
        split_after: bool,
        is_dir: bool,
        unp_size: u32,
        crc32: u32,
        part_data: &[u8],
    ) {
        let mut flags: u16 = 0x8000 | 0x1000;
        if is_dir {
            flags |= 0x00e0;
        } else {
            flags |= 0x0020;
        }
        if split_before {
            flags |= 0x0001;
        }
        if split_after {
            flags |= 0x0002;
        }
        let mut body = Vec::new();
        body.extend_from_slice(&(part_data.len() as u32).to_le_bytes());
        body.extend_from_slice(&unp_size.to_le_bytes());
        body.push(2); // Host OS: Windows
        body.extend_from_slice(&crc32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes()); // DOS time
        body.push(20); // unp_ver
        body.push(0x30); // Store
        body.extend_from_slice(&(name.len() as u16).to_le_bytes());
        body.extend_from_slice(&0x20u32.to_le_bytes()); // attr
        body.extend_from_slice(name.as_bytes());
        rar4_push_block(out, 0x74, flags, &body);
        out.extend_from_slice(part_data);
    }

    unsafe fn rar4_build_vol(
        vol_idx: usize,
        has_next: bool,
        new_numbering: bool,
        build_entries: impl FnOnce(&mut Vec<u8>),
    ) -> Vec<u8> {
        let mut vol = Vec::new();
        vol.extend_from_slice(&RAR4_SIG);
        let mut mflags: u16 = 0x0001; // MHD_VOLUME
        if new_numbering {
            mflags |= 0x0010; // MHD_NEWNUMBERING
            if vol_idx == 0 {
                mflags |= 0x0100; // MHD_FIRSTVOLUME
            }
        }
        rar4_push_block(&mut vol, 0x73, mflags, &[0u8; 6]);
        build_entries(&mut vol);
        let eflags: u16 = 0x4000 | if has_next { 0x0001 } else { 0 };
        rar4_push_block(&mut vol, 0x7b, eflags, &[]);
        vol
    }

    unsafe fn rar5_push_file_part(
        out: &mut KramBuf,
        name: &str,
        split_before: bool,
        split_after: bool,
        solid: bool,
        method: u8,
        unp_size: u64,
        final_crc: Option<u32>,
        part_data: &[u8],
    ) {
        let mut head = KramBuf::EMPTY;
        let hflags = 2u64
            | if split_before { 8 } else { 0 }
            | if split_after { 16 } else { 0 };
        head.write_varint(2); // File header
        head.write_varint(hflags);
        head.write_varint(part_data.len() as u64);
        let fflags = if final_crc.is_some() { 4 } else { 0 };
        head.write_varint(fflags);
        head.write_varint(unp_size);
        head.write_varint(32); // attr
        if let Some(crc) = final_crc {
            head.append(&crc.to_le_bytes());
        }
        let cinfo = (u64::from(method) << 7) | if solid { 64 } else { 0 };
        head.write_varint(cinfo);
        head.write_varint(0); // host OS
        head.write_varint(name.len() as u64);
        head.append(name.as_bytes());
        rar5_append_block(out, head.data, head.len);
        buf_free(&mut head);
        out.append(part_data);
    }

    unsafe fn rar5_build_vol(
        vol_idx: u64,
        has_next: bool,
        build_entries: impl FnOnce(&mut KramBuf),
    ) -> Vec<u8> {
        let mut out = KramBuf::EMPTY;
        out.append(&RAR5_SIG);
        let mut main = KramBuf::EMPTY;
        main.write_varint(1); // Main header
        main.write_varint(0); // common flags
        let aflags = 1u64 | if vol_idx > 0 { 2 } else { 0 };
        main.write_varint(aflags);
        if vol_idx > 0 {
            main.write_varint(vol_idx);
        }
        rar5_append_block(&mut out, main.data, main.len);
        buf_free(&mut main);

        build_entries(&mut out);

        let mut end = KramBuf::EMPTY;
        end.write_varint(5); // End of archive
        end.write_varint(0);
        end.write_varint(u64::from(has_next));
        rar5_append_block(&mut out, end.data, end.len);
        buf_free(&mut end);
        out.take_vec()
    }

    #[test]
    fn volume_name_increment_and_first_candidates() {
        assert_eq!(
            rar_next_new_name(b"C:\\dir12\\game.part01.rar").unwrap(),
            b"C:\\dir12\\game.part02.rar"
        );
        assert_eq!(
            rar_next_new_name(b"game.part09.rar").unwrap(),
            b"game.part10.rar"
        );
        assert_eq!(
            rar_next_new_name(b"game.part99.rar").unwrap(),
            b"game.part100.rar"
        );
        assert_eq!(
            rar_next_new_name(b"game.part1.rar").unwrap(),
            b"game.part2.rar"
        );
        assert_eq!(
            rar_next_new_name(b"game.part01.exe").unwrap(),
            b"game.part02.rar"
        );
        assert!(rar_next_new_name(b"C:\\dir12\\plain.rar").is_none());

        assert_eq!(
            rar_first_new_candidates(b"game.part100.rar"),
            alloc::vec![
                b"game.part001.rar".to_vec(),
                b"game.part01.rar".to_vec(),
                b"game.part1.rar".to_vec()
            ]
        );
        assert!(rar_first_new_candidates(b"game.part01.rar").is_empty());

        assert_eq!(rar_next_old_name(b"arc.rar").unwrap(), b"arc.r00");
        assert_eq!(rar_next_old_name(b"arc.RAR").unwrap(), b"arc.R00");
        assert_eq!(rar_next_old_name(b"arc.exe").unwrap(), b"arc.r00");
        assert_eq!(rar_next_old_name(b"arc.r00").unwrap(), b"arc.r01");
        assert_eq!(rar_next_old_name(b"arc.r99").unwrap(), b"arc.s00");
        assert!(rar_next_old_name(b"arc.z99").is_none());

        assert_eq!(
            rar_first_old_candidates(b"arc.r05")[0],
            b"arc.rar".to_vec()
        );
        assert_eq!(
            rar_first_old_candidates(b"arc.R05")[0],
            b"arc.RAR".to_vec()
        );
    }

    #[test]
    fn rar4_multivolume_new_and_old_numbering_unpack_verify_and_preview() {
        let first_data = b"header file in part 1\n".to_vec();
        let mut big_data = Vec::with_capacity(40_000);
        for i in 0..40_000usize {
            big_data.push(((i * 37 + i / 13) & 255) as u8);
        }
        let tail_data = b"tail file in part 3\n".to_vec();

        for new_numbering in [true, false] {
            let dir = temp_dir(if new_numbering { "r4new" } else { "r4old" });
            let names: [&str; 3] = if new_numbering {
                ["set.part01.rar", "set.part02.rar", "set.part03.rar"]
            } else {
                ["set.rar", "set.r00", "set.r01"]
            };
            unsafe {
                let first_crc = kram_crc32(first_data.as_ptr().cast_mut(), first_data.len());
                let big_crc = kram_crc32(big_data.as_ptr().cast_mut(), big_data.len());
                let tail_crc = kram_crc32(tail_data.as_ptr().cast_mut(), tail_data.len());
                let p1_crc = kram_crc32(big_data[..15_000].as_ptr().cast_mut(), 15_000);
                let p2_crc = kram_crc32(big_data[15_000..31_000].as_ptr().cast_mut(), 16_000);

                let v1 = rar4_build_vol(0, true, new_numbering, |v| {
                    rar4_push_file_part(
                        v,
                        "MD5\\info.txt",
                        false,
                        false,
                        false,
                        first_data.len() as u32,
                        first_crc,
                        &first_data,
                    );
                    rar4_push_file_part(
                        v,
                        "split.bin",
                        false,
                        true,
                        false,
                        big_data.len() as u32,
                        p1_crc, // intermediate CRC differs from full-file CRC
                        &big_data[..15_000],
                    );
                });
                let v2 = rar4_build_vol(1, true, new_numbering, |v| {
                    rar4_push_file_part(
                        v,
                        "split.bin",
                        true,
                        true,
                        false,
                        big_data.len() as u32,
                        p2_crc,
                        &big_data[15_000..31_000],
                    );
                });
                let v3 = rar4_build_vol(2, false, new_numbering, |v| {
                    rar4_push_file_part(
                        v,
                        "split.bin",
                        true,
                        false,
                        false,
                        big_data.len() as u32,
                        big_crc, // final volume carries full-file CRC
                        &big_data[31_000..],
                    );
                    rar4_push_file_part(
                        v,
                        "tail.txt",
                        false,
                        false,
                        false,
                        tail_data.len() as u32,
                        tail_crc,
                        &tail_data,
                    );
                    rar4_push_file_part(v, "MD5", false, false, true, 0, 0, &[]);
                });
                fs::write(dir.join(names[0]), &v1).unwrap();
                fs::write(dir.join(names[1]), &v2).unwrap();
                fs::write(dir.join(names[2]), &v3).unwrap();

                // Opening either part 1 or part 3 must list, verify, unpack, and preview all files.
                for start_name in [names[0], names[2]] {
                    let arc = c_path(&dir.join(start_name));
                    let mut listing: KramArcListing = core::mem::zeroed();
                    assert!(kram_arc_list(arc.as_ptr().cast_mut(), &mut listing));
                    assert_eq!(listing.n_entries, 4);
                    assert_eq!(listing.archive_bytes, (v1.len() + v2.len() + v3.len()) as u64);
                    assert_eq!(
                        listing.total_raw_bytes,
                        (first_data.len() + big_data.len() + tail_data.len()) as u64
                    );

                    // Verify
                    let mut st: KramUnpackStats = core::mem::zeroed();
                    assert!(rar_arc_unpack(
                        arc.as_ptr().cast_mut(),
                        ptr::null_mut(),
                        &mut st,
                        true
                    ));
                    assert_eq!(st.file_count, 3);
                    assert_eq!(st.verified_ok, 3);

                    // Unpack to disk
                    let out_dir = dir.join(format!("out-{start_name}"));
                    fs::create_dir_all(&out_dir).unwrap();
                    let out_c = c_path(&out_dir);
                    assert!(rar_arc_unpack(
                        arc.as_ptr().cast_mut(),
                        out_c.as_ptr().cast_mut(),
                        &mut st,
                        true
                    ));
                    assert_eq!(fs::read(out_dir.join("MD5/info.txt")).unwrap(), first_data);
                    assert_eq!(fs::read(out_dir.join("split.bin")).unwrap(), big_data);
                    assert_eq!(fs::read(out_dir.join("tail.txt")).unwrap(), tail_data);

                    // Preview every file via kram_preview_read
                    let mut session: *mut c_void = ptr::null_mut();
                    let stop = 0i32;
                    let entries = core::slice::from_raw_parts(listing.entries, listing.n_entries);
                    for (idx, expected) in [
                        (0usize, first_data.as_slice()),
                        (1usize, big_data.as_slice()),
                        (2usize, tail_data.as_slice()),
                    ] {
                        let at = KramPreviewAt {
                            fmt: listing.fmt,
                            stamp: listing.stamp,
                            data_end: listing.data_end,
                            entry: entries[idx],
                        };
                        let mut buf = KramBuf::EMPTY;
                        assert!(kram_preview_read(
                            &raw mut session,
                            arc.as_ptr().cast_mut(),
                            &at,
                            false,
                            &stop,
                            &raw mut buf
                        ));
                        assert_eq!(buf.bytes(), expected);
                        buf_free(&raw mut buf);
                    }
                    kram_preview_close(&raw mut session);
                    kram_arc_listing_free(&mut listing);
                }

                // Corrupting a byte in part 2 must fail CRC verification.
                let mut bad_v2 = v2.clone();
                let mid = bad_v2.len() / 2;
                bad_v2[mid] ^= 0x55;
                fs::write(dir.join(names[1]), &bad_v2).unwrap();
                let arc1 = c_path(&dir.join(names[0]));
                assert!(!rar_arc_unpack(
                    arc1.as_ptr().cast_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    true
                ));

                // Removing part 2 must fail cleanly.
                fs::remove_file(dir.join(names[1])).unwrap();
                let mut listing: KramArcListing = core::mem::zeroed();
                assert!(!kram_arc_list(arc1.as_ptr().cast_mut(), &mut listing));
            }
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn rar5_multivolume_compressed_split_and_solid_previews() {
        let dir = temp_dir("r5");
        let a_raw = b"Repeating RAR5 text block across volume boundary! ".repeat(400);
        let b_raw = b"Second file stored cleanly in final RAR5 volume.\n".repeat(50);

        unsafe {
            let mut a_packed = Vec::new();
            assert!(rar5_compress(
                a_raw.as_ptr().cast_mut(),
                a_raw.len(),
                0,
                32,
                0,
                &mut a_packed,
                ptr::null_mut(),
            ));
            assert!(a_packed.len() > 20);
            let cut1 = a_packed.len() / 3;
            let cut2 = (a_packed.len() * 2) / 3;
            let a_crc = kram_crc32(a_raw.as_ptr().cast_mut(), a_raw.len());
            let b_crc = kram_crc32(b_raw.as_ptr().cast_mut(), b_raw.len());

            let v1 = rar5_build_vol(0, true, |out| {
                rar5_push_file_part(
                    out,
                    "compressed.txt",
                    false,
                    true,
                    false,
                    3,
                    a_raw.len() as u64,
                    None,
                    &a_packed[..cut1],
                );
            });
            let v2 = rar5_build_vol(1, true, |out| {
                rar5_push_file_part(
                    out,
                    "compressed.txt",
                    true,
                    true,
                    false,
                    3,
                    a_raw.len() as u64,
                    None,
                    &a_packed[cut1..cut2],
                );
            });
            let v3 = rar5_build_vol(2, false, |out| {
                rar5_push_file_part(
                    out,
                    "compressed.txt",
                    true,
                    false,
                    false,
                    3,
                    a_raw.len() as u64,
                    Some(a_crc),
                    &a_packed[cut2..],
                );
                rar5_push_file_part(
                    out,
                    "plain.txt",
                    false,
                    false,
                    false,
                    0,
                    b_raw.len() as u64,
                    Some(b_crc),
                    &b_raw,
                );
            });
            fs::write(dir.join("bundle.part01.rar"), &v1).unwrap();
            fs::write(dir.join("bundle.part02.rar"), &v2).unwrap();
            fs::write(dir.join("bundle.part03.rar"), &v3).unwrap();

            for open_name in ["bundle.part01.rar", "bundle.part02.rar"] {
                let arc = c_path(&dir.join(open_name));
                let mut st: KramUnpackStats = core::mem::zeroed();
                assert!(rar_arc_unpack(
                    arc.as_ptr().cast_mut(),
                    ptr::null_mut(),
                    &mut st,
                    true
                ));
                assert_eq!(st.file_count, 2);
                assert_eq!(st.verified_ok, 2);

                let mut one = KramBuf::EMPTY;
                let entry_name = CString::new("compressed.txt").unwrap();
                assert!(rar_arc_extract_one(
                    arc.as_ptr().cast_mut(),
                    entry_name.as_ptr().cast_mut(),
                    &mut one
                ));
                assert_eq!(one.bytes(), a_raw.as_slice());
                buf_free(&mut one);

                let mut listing: KramArcListing = core::mem::zeroed();
                assert!(kram_arc_list(arc.as_ptr().cast_mut(), &mut listing));
                let entries = core::slice::from_raw_parts(listing.entries, listing.n_entries);
                let mut session: *mut c_void = ptr::null_mut();
                let stop = 0i32;
                for (idx, expected) in [(0usize, a_raw.as_slice()), (1usize, b_raw.as_slice())] {
                    let at = KramPreviewAt {
                        fmt: listing.fmt,
                        stamp: listing.stamp,
                        data_end: listing.data_end,
                        entry: entries[idx],
                    };
                    let mut buf = KramBuf::EMPTY;
                    assert!(kram_preview_read(
                        &raw mut session,
                        arc.as_ptr().cast_mut(),
                        &at,
                        false,
                        &stop,
                        &raw mut buf
                    ));
                    assert_eq!(buf.bytes(), expected);
                    buf_free(&raw mut buf);
                }
                kram_preview_close(&raw mut session);
                kram_arc_listing_free(&mut listing);
            }

            // Wrong volume number in part 2 must be rejected.
            let bad_v2 = rar5_build_vol(7, true, |out| {
                rar5_push_file_part(
                    out,
                    "compressed.txt",
                    true,
                    true,
                    false,
                    3,
                    a_raw.len() as u64,
                    None,
                    &a_packed[cut1..cut2],
                );
            });
            fs::write(dir.join("bundle.part02.rar"), &bad_v2).unwrap();
            let arc1 = c_path(&dir.join("bundle.part01.rar"));
            assert!(!rar_arc_unpack(
                arc1.as_ptr().cast_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                true
            ));
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
