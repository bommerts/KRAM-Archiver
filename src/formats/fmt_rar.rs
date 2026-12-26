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

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RarEntry {
    pub(crate) name: *mut i8,
    pub(crate) comp_size: u64,
    pub(crate) unp_size: u64,
    pub(crate) crc32: u32,
    pub(crate) data_offset: usize,
    pub(crate) method: u8,
    pub(crate) unp_ver: u8,
    pub(crate) dict_size: usize,
    pub(crate) has_crc: bool,
    pub(crate) is_dir: bool,
    pub(crate) is_solid: bool,
    pub(crate) is_encrypted: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RarReader {
    pub(crate) input: KramInput,
    pub(crate) entries: *mut RarEntry,
    pub(crate) count: usize,
    pub(crate) ver: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RarUnpackCtx {
    pub(crate) input: *mut KramInput,
    pub(crate) ver: i32,
    pub(crate) entries: *mut RarEntry,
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

// Packed bytes of one entry. A small entry is in memory as a whole. A big one
// passes through a fixed buffer, if need be in the middle of a block, because
// a single block can hold 16 MiB.
struct RarPacked {
    buf: KramBuf,
    input: *mut KramInput,
    next: usize, // archive position of the first byte not read yet
    left: usize, // bytes not read yet
}

impl RarPacked {
    // Drop the bytes before `pos` and fill the buffer up again.
    #[cold]
    #[inline(never)]
    unsafe fn refill(&mut self, pos: usize) -> bool {
        let kept = self.buf.len - pos;
        let mut n = self.buf.cap - kept;
        // A file stream would read anything but whole pages in two parts.
        n = if self.left > n { n & !4095 } else { self.left };
        ptr::copy(self.buf.data.add(pos), self.buf.data, kept);
        if !kram_input_read(self.input, self.next, self.buf.data.add(kept).cast(), n) {
            return false;
        }
        self.next += n;
        self.left -= n;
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
        input: ptr::null_mut(),
        next: 0,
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
    input: *mut KramInput,
    entry: &RarEntry,
    fp: *mut _iobuf,
) -> Option<u32> {
    if entry.unp_size > isize::MAX as u64 {
        return None;
    }
    let left = entry.comp_size as usize;
    let cap = left.min(RAR5_READ);
    let mut piece = alloc::vec::Vec::<u8>::new();
    piece.try_reserve_exact(cap).ok()?;
    let mut packed = RarPacked {
        buf: KramBuf {
            data: piece.as_mut_ptr(),
            len: 0,
            cap,
        },
        input,
        next: entry.data_offset,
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
        if bsize == 0 || bsize > src_len - pos + packed.left {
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

unsafe extern "C" fn pipe_rar5_emit(i: usize, slot: *mut c_void, arg: *mut c_void) -> bool {
    let ctx: *mut RarPackCtx = arg.cast::<RarPackCtx>();
    let w: *mut RarPackWork = slot.cast::<RarPackWork>();
    let item: *mut KramInFile = (*(*ctx).list).items.wrapping_add(i);
    let name: *mut i8 = (*item).rel_path;
    let nlen: usize = strlen(name);
    (*ctx).fh.len = 0usize;
    buf_write_uvarint(&raw mut (*ctx).fh, 2u64);
    // head_type = File
    buf_write_uvarint(&raw mut (*ctx).fh, 2u64);
    // head_flags = Data Area present
    buf_write_uvarint(&raw mut (*ctx).fh, (*w).comp.len as u64);
    // data_size
    buf_write_uvarint(&raw mut (*ctx).fh, (2 | 4) as u64);
    // file_flags = Unix mtime + CRC32
    buf_write_uvarint(&raw mut (*ctx).fh, (*w).raw_size);
    // unpacked_size
    buf_write_uvarint(&raw mut (*ctx).fh, 32u64);
    // attributes (normal file)
    buf_append_u32le(&raw mut (*ctx).fh, (*item).mtime_unix);
    buf_append_u32le(&raw mut (*ctx).fh, (*w).crc);
    let comp_info: u64 = ((*w).method as u64) << 7 | ((*w).dict_bits as u64) << 10;
    buf_write_uvarint(&raw mut (*ctx).fh, comp_info);
    buf_write_uvarint(&raw mut (*ctx).fh, 0u64);
    // host_os = Windows
    buf_write_uvarint(&raw mut (*ctx).fh, nlen as u64);
    buf_append(&raw mut (*ctx).fh, name.cast::<c_void>(), nlen);
    (*ctx).blk.len = 0usize;
    rar5_append_block(&raw mut (*ctx).blk, (*ctx).fh.data, (*ctx).fh.len);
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
    buf_init_cap(&raw mut ctx.blk, 256usize);
    buf_init_cap(&raw mut ctx.fh, 256usize);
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
    'fail: {
        if !rar_write_bytes(
            out_file.fp,
            ctx.blk.data.cast::<c_void>(),
            ctx.blk.len,
            &raw mut ctx.archive_size,
        ) {
            free(costs.cast::<c_void>());
            break 'fail;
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
        buf_free(&raw mut ctx.fh);
        buf_free(&raw mut ctx.blk);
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
            printf!(cstr!("Packed RAR5 %zu files (%.2f MB -> %.2f MB, %.2f%%) in %.2fs (%.1f MB/s) -> %s\n"), fl.count, mb, ctx.archive_size as f64 / 1048576.0f64, ratio, elapsed, if elapsed > 0.0f64 { mb / elapsed } else { 0.0f64 }, output_path);
        }
        return wrote;
    }
    buf_free(&raw mut ctx.fh);
    buf_free(&raw mut ctx.blk);
    kram_output_abort(&raw mut out_file);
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
    memset(r.cast::<c_void>(), 0, size_of::<RarReader>());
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

unsafe fn rar_parse_v5(r: *mut RarReader, sig_pos: usize) -> bool {
    let r#in: *mut KramInput = &raw mut (*r).input;
    let mut pos: usize = (sig_pos as u64 + size_of::<[u8; 8]>() as u64) as usize;
    let mut cap: usize = 0;
    let mut main_seen: bool = false;
    let mut complete: bool = false;
    'cycle1: while pos + 6usize <= (*r#in).len {
        let mut peek: usize = (*r#in).len - pos;
        if peek > 14usize {
            peek = 14usize;
        }
        let p: *mut u8 = kram_input_view(r#in, pos, peek);
        if p.is_null() {
            return false;
        }
        let head_crc: u32 = rd_u32le(p);
        let mut vp: usize = 4;
        let mut head_size: u64 = 0;
        if !buf_read_uvarint(p, peek, &raw mut vp, &raw mut head_size) {
            return false;
        }
        let vint_len: usize = vp - 4usize;
        let crc_start: usize = pos + 4usize;
        let body_start: usize = pos + vp;
        if head_size > ((*r#in).len - body_start) as u64
            || head_size > (2u32 * 1024u32 * 1024u32) as u64
        {
            return false;
        }
        let total_hdr: usize = vint_len + head_size as usize;
        let mut heap_hdr: *mut u8 = ptr::null_mut::<u8>();
        let mut hdr: *mut u8 = ptr::null_mut::<u8>();
        if total_hdr <= KRAM_HEADER_WINDOW as usize {
            hdr = kram_input_view(r#in, crc_start, total_hdr);
            if hdr.is_null() {
                return false;
            }
        } else {
            heap_hdr = malloc(total_hdr).cast::<u8>();
            if heap_hdr.is_null()
                || !kram_input_read(r#in, crc_start, heap_hdr.cast::<c_void>(), total_hdr)
            {
                free(heap_hdr.cast::<c_void>());
                return false;
            }
            hdr = heap_hdr;
        }
        let actual_crc: u32 = kram_crc32(hdr, total_hdr);
        if actual_crc != head_crc {
            fprintf!(error_stream(), cstr!("Error: RAR5 header CRC32 mismatch\n"));
            free(heap_hdr.cast::<c_void>());
            return false;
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
        if !ok
            || data_sz > ((*r#in).len - data_off) as u64
            || extra_sz > (bend - bp) as u64
            || hflags & 24u64 != 0
        {
            free(heap_hdr.cast::<c_void>());
            return false;
        }
        if !main_seen && htype != 1u64 {
            free(heap_hdr.cast::<c_void>());
            return false;
        }
        if htype == 1u64 {
            let mut flags: u64 = 0;
            if main_seen
                || !buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut flags)
                || flags & 1u64 != 0
            {
                free(heap_hdr.cast::<c_void>());
                return false;
            }
            main_seen = true;
        } else if htype == 4u64 {
            fprintf!(
                error_stream(),
                cstr!("Error: encrypted RAR5 archive header unsupported\n")
            );
            free(heap_hdr.cast::<c_void>());
            return false;
        } else if htype == 5u64 {
            let mut flags: u64 = 0;
            if data_sz != 0
                || !buf_read_uvarint(hdr, bend, &raw mut bp, &raw mut flags)
                || flags & 1u64 != 0
            {
                free(heap_hdr.cast::<c_void>());
                return false;
            }
            free(heap_hdr.cast::<c_void>());
            complete = true;
            break 'cycle1;
        } else if htype == 2u64 {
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
                return false;
            }
            let e: *mut RarEntry = rar_add_entry(r, &raw mut cap);
            if e.is_null() {
                free(heap_hdr.cast::<c_void>());
                return false;
            }
            (*e).name = malloc(nlen as usize + 1usize).cast::<i8>();
            if (*e).name.is_null() {
                free(heap_hdr.cast::<c_void>());
                return false;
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
            (*e).crc32 = fcrc;
            (*e).has_crc = fflags & 4u64 != 0u64;
            (*e).is_dir = fflags & 1u64 != 0u64;
            (*e).is_solid = cinfo & 64u64 != 0u64;
            (*e).method = (cinfo >> 7 & 7u64) as u8;
            let dbits: u32 = (cinfo >> 10 & 15u64) as u32;
            (*e).dict_size = 131072usize << (if dbits > 14u32 { 14u32 } else { dbits });
            (*e).data_offset = data_off;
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
                        return false;
                    }
                    let rnext: usize = ep + rsz as usize;
                    if buf_read_uvarint(hdr, rnext, &raw mut ep, &raw mut rtype) && rtype == 1u64 {
                        (*e).is_encrypted = true;
                    }
                    ep = rnext;
                }
            }
        }
        free(heap_hdr.cast::<c_void>());
        pos = data_off + data_sz as usize;
    }
    main_seen && complete
}

unsafe fn rar_parse_v4(r: *mut RarReader, sig_pos: usize) -> bool {
    let r#in: *mut KramInput = &raw mut (*r).input;
    let mut pos: usize = (sig_pos as u64 + size_of::<[u8; 7]>() as u64) as usize;
    let mut cap: usize = 0;
    let mut main_seen: bool = false;
    let mut complete: bool = false;
    'cycle1: while pos + 7usize <= (*r#in).len {
        let base: *mut u8 = kram_input_view(r#in, pos, 7usize);
        if base.is_null() {
            return false;
        }
        let hcrc: u16 = rd_u16le(base);
        let htype: u8 = *base.wrapping_add(2);
        let hflags: u16 = rd_u16le(base.wrapping_add(3));
        let hsize: u16 = rd_u16le(base.wrapping_add(5));
        if (hsize as i32) < 7 || hsize as usize > (*r#in).len - pos {
            return false;
        }
        let h: *mut u8 = kram_input_view(r#in, pos, hsize as usize);
        if h.is_null() {
            return false;
        }
        let calc: u32 = kram_crc32(h.wrapping_add(2), hsize as usize - 2usize);
        if (calc & 65535u32) as u16 as i32 != hcrc as i32 {
            return false;
        }
        let mut add_sz: u64 = 0;
        if hflags as u32 & 32768u32 != 0 || htype as i32 == 116 {
            if (hsize as i32) < 11 {
                return false;
            }
            add_sz = rd_u32le(h.wrapping_add(7)) as u64;
        }
        if !main_seen && htype as i32 != 115 {
            return false;
        }
        if htype as i32 == 115 {
            if main_seen || (hsize as i32) < 13 || hflags as i32 & 1 != 0 {
                return false;
            }
            main_seen = true;
        }
        if htype as i32 == 123 {
            if add_sz != 0 || hflags as i32 & 1 != 0 {
                return false;
            }
            complete = true;
            break 'cycle1;
        }
        if htype as i32 == 116 {
            if (hsize as i32) < 32 || hflags as i32 & 3 != 0 {
                return false;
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
                    return false;
                }
                pack_sz |= (rd_u32le(h.wrapping_add(np)) as u64) << 32;
                unp_sz |= (rd_u32le(h.wrapping_add(np).wrapping_add(4)) as u64) << 32;
                np += 8usize;
            }
            if nlen == 0 || np + nlen as usize > hsize as usize {
                return false;
            }
            add_sz = pack_sz;
            // Find actual ASCII/UTF-8 name length (before NUL if LHD_UNICODE 0x0200)
            let mut real_nlen: usize = 0;
            while real_nlen < nlen as usize && *h.wrapping_add(np + real_nlen) != 0 {
                real_nlen += 1usize;
            }
            let e: *mut RarEntry = rar_add_entry(r, &raw mut cap);
            if e.is_null() {
                return false;
            }
            (*e).name = malloc(real_nlen + 1usize).cast::<i8>();
            if (*e).name.is_null() {
                return false;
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
            (*e).is_dir = hflags as u32 & 224u32 == 224u32;
            (*e).is_solid = hflags as u32 & 16u32 != 0u32;
            (*e).is_encrypted = hflags as u32 & 4u32 != 0u32;
            (*e).dict_size = 4194304usize;
            (*e).data_offset = pos + hsize as usize;
        }
        if add_sz > ((*r#in).len - pos - hsize as usize) as u64 {
            return false;
        }
        pos += hsize as usize + add_sz as usize;
    }
    main_seen && complete
}

unsafe fn rar_open(r: *mut RarReader, path: *mut i8) -> bool {
    memset(r.cast::<c_void>(), 0, size_of::<RarReader>());
    if !kram_input_open(&raw mut (*r).input, path) {
        fprintf!(
            error_stream(),
            cstr!("Error: cannot read RAR archive: %s\n"),
            path
        );
        return false;
    }
    if rar_read_headers(r) {
        return true;
    }
    if !kram_input_report(&raw const (*r).input, cstr!("RAR"), path) {
        fprintf!(
            error_stream(),
            cstr!("Error: invalid RAR archive: %s\n"),
            path
        );
    }
    rar_close(r);
    false
}

unsafe fn rar_read_headers(r: *mut RarReader) -> bool {
    let scan: usize = if (*r).input.len > 65536usize {
        65536usize
    } else {
        (*r).input.len
    };
    let view_len: usize = if (*r).input.len > (65536 + 8) as usize {
        (65536 + 8) as usize
    } else {
        (*r).input.len
    };
    let prefix: *mut u8 = if view_len >= 7usize {
        kram_input_view(&raw mut (*r).input, 0usize, view_len)
    } else {
        ptr::null_mut::<u8>()
    };
    if !prefix.is_null() {
        {
            let mut p: usize = 0;
            'cycle1: while p + 7usize <= scan {
                if p + 8usize <= view_len
                    && memcmp(
                        prefix.wrapping_add(p).cast::<c_void>(),
                        RAR5_SIG.as_ptr().cast::<c_void>(),
                        8usize,
                    ) == 0
                {
                    if rar_parse_v5(r, p) {
                        (*r).ver = 5;
                        return true;
                    }
                    break 'cycle1;
                }
                if memcmp(
                    prefix.wrapping_add(p).cast::<c_void>(),
                    RAR4_SIG.as_ptr().cast::<c_void>(),
                    7usize,
                ) == 0
                {
                    if rar_parse_v4(r, p) {
                        (*r).ver = 4;
                        return true;
                    }
                    break 'cycle1;
                }
                p += 1usize;
            }
        }
    }
    false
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
    r#in: *mut KramInput,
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
    if !path.is_null() && !kram_output_open_guarded(&raw mut file, path, size) {
        return false;
    }
    'fail: {
        let fp = if path.is_null() {
            ptr::null_mut()
        } else {
            file.fp
        };
        let crc = match big {
            Some(st) => rar5_decompress_big(st, r#in, &*e, fp),
            None => read_stored(
                r#in,
                (*e).data_offset,
                (*e).unp_size as usize,
                fp,
                (*e).has_crc,
            ),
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

unsafe fn rar_read_entry(
    r#in: *mut KramInput,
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
            r#in,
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
    let mut ok: bool = packed.len == 0
        || !packed.data.is_null()
            && kram_input_read(
                r#in,
                (*e).data_offset,
                packed.data.cast::<c_void>(),
                packed.len,
            );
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

unsafe extern "C" fn par_rar_unpack(i: usize, arg: *mut c_void) {
    let ctx: *mut RarUnpackCtx = arg.cast::<RarUnpackCtx>();
    // Only initialize lightweight control fields; Huffman tables remain
    // uninitialized until built on the first compressed block.
    let entry = (*ctx).entries.add(i);
    let rc = if (*ctx).ver == 5 {
        let mut state = Rar5DecState::new();
        rar_read_entry(
            (*ctx).input,
            entry,
            RarDecoder::V5(&mut state),
            false,
            (*ctx).out_dir,
            ptr::null_mut(),
        )
    } else {
        let mut state = Rar4DecState::new();
        rar_read_entry(
            (*ctx).input,
            entry,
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
    // The last archive may have gone to another drive.
    #[cfg(windows)]
    NO_GUARD.store(false, core::sync::atomic::Ordering::Relaxed);
    let t0: f64 = kram_now_sec();
    let mut r: RarReader = unsafe { core::mem::zeroed() };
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
    kram_input_prefetch(&raw mut r.input, r.count);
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
        {
            let mut i: usize = 0;
            while i < r.count {
                let e: *mut RarEntry = r.entries.wrapping_add(i);
                let ok: bool = rar_read_entry(
                    &raw mut r.input,
                    e,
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
                    input: &raw mut r.input,
                    ver: r.ver,
                    entries: r.entries.wrapping_add(first),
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
    if !all_ok {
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
    let mut r: RarReader = unsafe { core::mem::zeroed() };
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
    printf!(
        cstr!("RAR%d Archive: %s (%zu files, %.2f MB raw -> %.2f MB archive, %.2f%%)\n"),
        r.ver,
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
    let mut r: RarReader = unsafe { core::mem::zeroed() };
    if !rar_open(&raw mut r, archive_path) {
        return false;
    }
    (*out).fmt = ARC_FMT_RAR;
    snprintf!(
        &raw mut (*out).format_detail as *mut i8,
        size_of::<[i8; 32]>(),
        cstr!("RAR%d"),
        r.ver
    );
    (*out).archive_bytes = r.input.len as u64;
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
                (*(*out).entries.wrapping_add(i)).path = (*r.entries.wrapping_add(i)).name;
                // transfer ownership
                (*r.entries.wrapping_add(i)).name = ptr::null_mut::<i8>();
                (*(*out).entries.wrapping_add(i)).raw_size = (*r.entries.wrapping_add(i)).unp_size;
                (*(*out).entries.wrapping_add(i)).packed_size =
                    (*r.entries.wrapping_add(i)).comp_size;
                (*(*out).entries.wrapping_add(i)).checksum = (*r.entries.wrapping_add(i)).crc32;
                (*(*out).entries.wrapping_add(i)).is_dir = (*r.entries.wrapping_add(i)).is_dir;
                (*(*out).entries.wrapping_add(i)).offset =
                    (*r.entries.wrapping_add(i)).data_offset as u64;
                (*(*out).entries.wrapping_add(i)).how = rar_how(&*r.entries.wrapping_add(i), r.ver);
                if (*r.entries.wrapping_add(i)).method == 0 {
                    snprintf!(
                        &raw mut (*(*out).entries.wrapping_add(i)).method as *mut i8,
                        size_of::<[i8; 24]>(),
                        cstr!("Store")
                    );
                } else {
                    snprintf!(
                        &raw mut (*(*out).entries.wrapping_add(i)).method as *mut i8,
                        size_of::<[i8; 24]>(),
                        cstr!("M%u-LZSS"),
                        (*r.entries.wrapping_add(i)).method as i32
                    );
                }
                if !(*r.entries.wrapping_add(i)).is_dir {
                    // A damaged file can claim any size.
                    let size = (*r.entries.wrapping_add(i)).unp_size;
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

// Read a listed file of up to 256 MiB without its header. Only a solid one
// needs the files before it.
pub(crate) unsafe fn rar_read_listed(
    solid: &mut Option<Box<RarSolid>>,
    input: *mut KramInput,
    item: &KramListEntry,
    out: *mut KramBuf,
) -> bool {
    if item.how & RAR_SOLID != 0 {
        return rar_read_solid(solid, input, item, out);
    }
    let mut e = RarEntry {
        name: item.path,
        comp_size: item.packed_size,
        unp_size: item.raw_size,
        crc32: item.checksum,
        data_offset: item.offset as usize,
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
    rar_read_entry(input, &raw mut e, decoder, false, ptr::null_mut(), out)
}

// The headers and decoder of a solid archive. The next preview goes on from
// here instead of unpacking everything before its file again.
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
        let entries = core::slice::from_raw_parts_mut(self.r.entries, self.r.count);
        let Some(target) = entries
            .iter()
            .position(|e| !e.is_dir && e.data_offset as u64 == item.offset)
        else {
            return false;
        };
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
        for (i, e) in entries.iter_mut().enumerate().take(target + 1).skip(first) {
            if e.is_dir {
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
            if e.unp_size > 256 << 20
                || !rar_read_entry(
                    &raw mut self.r.input,
                    e,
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
    input: *mut KramInput,
    item: &KramListEntry,
    out: *mut KramBuf,
) -> bool {
    let known = solid.is_some();
    let s = solid.get_or_insert_with(|| {
        Box::new(RarSolid {
            r: core::mem::zeroed(),
            st5: Rar5DecState::new(),
            st4: Rar4DecState::new(),
            next: usize::MAX,
            header_bytes: 0,
        })
    });
    // Borrow the open file for this call only.
    s.r.input = *input;
    let mut ok = known || rar_read_headers(&raw mut s.r) && s.r.count != 0;
    if ok && !known {
        s.header_bytes = core::slice::from_raw_parts(s.r.entries, s.r.count)
            .iter()
            .map(|e| size_of::<RarEntry>() + strlen(e.name) + 1)
            .sum();
    }
    if ok {
        // Finish an entry once it is started. Its data is needed for the next
        // preview as well.
        s.r.input.stop = ptr::null();
        ok = s.read(item, (*input).stop, out);
    }
    s.r.input = core::mem::zeroed();
    let window = if s.r.ver == 5 {
        s.st5.win_size
    } else {
        RAR4_WIN_SIZE
    };
    if s.next == usize::MAX || (s.header_bytes + window) as u64 > kram_preview_limit() {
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
    let mut r: RarReader = unsafe { core::mem::zeroed() };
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
                ok = rar_read_entry(
                    &raw mut r.input,
                    e,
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
            let ok = rar_read_listed(&mut self.solid, &mut input, entry, &mut out);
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
        rar5_decompress_big(&mut Rar5DecState::new(), &mut input, e, ptr::null_mut())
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
