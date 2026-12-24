use crate::*;
const KRAM_MAX_FILES: u32 = 500000;
const RAR5_BLOCK_TOKENS: u32 = 65536;
const RAR5_HASH_BITS: i32 = 16;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RarBr {
    pub(crate) data: *mut u8,
    pub(crate) len: usize,
    pub(crate) bit_pos: usize,
    pub(crate) bit_limit: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Rar5Filter {
    pub(crate) block_start: u64,
    pub(crate) block_len: u32,
    pub(crate) r#type: u8,
    pub(crate) channels: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Rar5DecState {
    pub(crate) win: *mut u8,
    pub(crate) win_size: usize,
    pub(crate) win_pos: usize,

    pub(crate) old_dist: [u32; 4],
    pub(crate) last_len: u32,
    pub(crate) ld: KramHuffDec,
    pub(crate) dd: KramHuffDec,
    pub(crate) ldd: KramHuffDec,
    pub(crate) rd: KramHuffDec,
    pub(crate) tables_ready: bool,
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

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Rar4DecState {
    pub(crate) win: *mut u8,
    pub(crate) win_pos: usize,
    pub(crate) old_dist: [u32; 4],
    pub(crate) last_len: u32,
    pub(crate) low_dist_rep: u32,
    pub(crate) prev_low_dist: u32,
    pub(crate) old_table: [u8; 404],
    pub(crate) ld: KramHuffDec,
    pub(crate) dd: KramHuffDec,
    pub(crate) ldd: KramHuffDec,
    pub(crate) rd: KramHuffDec,
    pub(crate) tables_ready: bool,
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
static mut RAR4_SIG: [u8; 7] = [82u8, 97u8, 114u8, 33u8, 26u8, 7u8, 0u8];
static mut RAR5_SIG: [u8; 8] = [82u8, 97u8, 114u8, 33u8, 26u8, 7u8, 1u8, 0u8];

unsafe fn rar_br_init(br: *mut RarBr, data: *mut u8, len: usize, bit_limit: usize) {
    (*br).data = data;
    (*br).len = len;
    (*br).bit_pos = 0usize;
    (*br).bit_limit = bit_limit;
}

#[inline]
unsafe fn rar_br_peek16(br: *mut RarBr) -> u32 {
    let reader = &*br;
    let byte = reader.bit_pos >> 3;
    let shift = reader.bit_pos & 7;
    if byte >= reader.len {
        return 0;
    }
    let remain = reader.len - byte;
    let p = reader.data.add(byte);
    let word = if remain >= 4 {
        u32::from_be(p.cast::<u32>().read_unaligned())
    } else {
        // Match the original zero extension at the end of a block.
        let mut tail = [0; 4];
        ptr::copy_nonoverlapping(p, tail.as_mut_ptr(), remain);
        u32::from_be_bytes(tail)
    };
    (word << shift) >> 16
}

unsafe fn rar_br_get(br: *mut RarBr, n: i32) -> u32 {
    if n == 0 {
        return 0u32;
    }
    if n <= 16 {
        let v: u32 = rar_br_peek16(br) >> (16 - n);
        (*br).bit_pos += n as usize;
        return v;
    }
    let hi: u32 = rar_br_get(br, 16);
    let lo: u32 = rar_br_get(br, n - 16);
    hi << (n - 16) | lo
}

#[inline]
unsafe fn rar_huff_decode(br: *mut RarBr, h: *mut KramHuffDec) -> i32 {
    let table = &*h;
    if let Some((symbol, width)) = table.lookup(rar_br_peek16(br) as u16) {
        (*br).bit_pos += width as usize;
        i32::from(symbol)
    } else if table.is_single {
        (*br).bit_pos += table.max_len as usize;
        i32::from(table.single_sym)
    } else {
        -1
    }
}

// RAR5 Length/Distance Slot Conversions & Built-in Filters
unsafe fn rar5_slot_to_len(br: *mut RarBr, slot: i32) -> u32 {
    if slot < 8 {
        return (2 + slot) as u32;
    }
    let lbits: i32 = (slot >> 2) - 1;
    let base: u32 = 2u32 + ((4u32 | (slot & 3) as u32) << lbits);
    base + rar_br_get(br, lbits)
}

unsafe fn rar5_len_to_slot(len: u32, out_bits: *mut i32, out_extra: *mut u32) -> i32 {
    if len < 10u32 {
        *out_bits = 0;
        *out_extra = 0u32;
        return (len - 2u32) as i32;
    }
    let v: u32 = len - 2u32;
    let lbits = v.ilog2() as i32 - 2;
    let top2: i32 = (v >> lbits & 3u32) as i32;
    let slot: i32 = (lbits + 1) << 2 | top2;
    *out_bits = lbits;
    *out_extra = v & ((1u32 << lbits) - 1u32);
    slot
}

unsafe fn rar5_dist_to_slot(dist: u32, out_bits: *mut i32, out_extra: *mut u32) -> i32 {
    let d: u32 = dist - 1u32;
    if d < 4u32 {
        *out_bits = 0;
        *out_extra = 0u32;
        return d as i32;
    }
    let dbits = d.ilog2() as i32 - 1;
    let slot: i32 = (dbits + 1) << 1 | (d >> dbits & 1u32) as i32;
    *out_bits = dbits;
    *out_extra = d & ((1u32 << dbits) - 1u32);
    slot
}

unsafe fn rar5_apply_filter(f: *mut Rar5Filter, buf: *mut u8, buf_len: usize) {
    if (*f).block_start >= buf_len as u64 || (*f).block_len == 0u32 {
        return;
    }
    let start: usize = (*f).block_start as usize;
    let mut flen: usize = (*f).block_len as usize;
    if start + flen > buf_len {
        flen = buf_len - start;
    }
    let data: *mut u8 = buf.wrapping_add(start);
    if (*f).r#type == 0 {
        // FILTER_DELTA
        let ch: usize = (*f).channels as usize;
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
            {
                let mut dst: usize = c;
                while dst < flen {
                    prev = (prev as i32
                        - *data.wrapping_add({
                            let before = src_pos;
                            src_pos += 1;
                            before
                        }) as i32) as u8;
                    *tmp.wrapping_add(dst) = prev;
                    dst += ch;
                }
            }
        }
        memcpy(data.cast::<c_void>(), tmp.cast::<c_void>(), flen);
        free(tmp.cast::<c_void>());
    } else if (*f).r#type as i32 == 1 || (*f).r#type as i32 == 2 {
        // FILTER_E8 / FILTER_E8E9
        let file_size: u32 = 16777216;
        let cmp2: u8 = (if (*f).r#type as i32 == 2 { 233 } else { 232 }) as u8;
        {
            let mut cur: usize = 0;
            while cur + 4usize < flen {
                let b: u8 = *data.wrapping_add({
                    let before = cur;
                    cur += 1;
                    before
                });
                if b as i32 == 232 || b as i32 == cmp2 as i32 {
                    let offset: u32 = (start + cur) as u32;
                    let addr: u32 = rd_u32le(data.wrapping_add(cur));
                    if (addr as i32) < 0 {
                        if (addr + offset) as i32 >= 0 {
                            wr_u32le(data.wrapping_add(cur), addr + file_size);
                        }
                    } else if addr < file_size {
                        wr_u32le(data.wrapping_add(cur), addr - offset);
                    }
                    cur += 4usize;
                }
            }
        }
    } else if (*f).r#type as i32 == 3 {
        // FILTER_ARM (24-bit BL 0xEB)
        {
            let mut cur: usize = 0;
            while cur + 4usize <= flen {
                if *data.wrapping_add(cur + 3usize) as i32 == 235 {
                    let mut offset: u32 = *data.wrapping_add(cur) as u32
                        | (*data.wrapping_add(cur + 1usize) as u32) << 8
                        | (*data.wrapping_add(cur + 2usize) as u32) << 16;
                    offset -= ((start + cur) / 4usize) as u32;
                    *data.wrapping_add(cur) = (offset & 255u32) as u8;
                    *data.wrapping_add(cur + 1usize) = (offset >> 8 & 255u32) as u8;
                    *data.wrapping_add(cur + 2usize) = (offset >> 16 & 255u32) as u8;
                }
                cur += 4usize;
            }
        }
    }
}

unsafe fn rar5_dec_reset(st: *mut Rar5DecState, dict_size: usize) {
    if (*st).win_size < dict_size {
        free((*st).win as *mut c_void);
        (*st).win = calloc(1usize, dict_size).cast::<u8>();
        (*st).win_size = dict_size;
    }
    (*st).win_pos = 0usize;

    memset(
        &raw mut (*st).old_dist as *mut u32 as *mut c_void,
        0,
        size_of::<[u32; 4]>(),
    );
    (*st).last_len = 0u32;
    (*st).tables_ready = false;
}

// RAR4 lengths are deltas from the preceding table. RAR5 starts at
// zero. Both formats use the same alphabet and bounded repeat codes.
unsafe fn read_table_lengths(br: *mut RarBr, table: &mut [u8]) -> bool {
    let mut lengths = [0u8; 20];
    let mut pos = 0;
    while pos < lengths.len() {
        let len = rar_br_get(br, 4);
        if len == 15 {
            let zeros = rar_br_get(br, 4) as usize;
            if zeros != 0 {
                pos += zeros + 2;
                continue;
            }
        }
        lengths[pos] = len as u8;
        pos += 1;
    }
    let mut alphabet: KramHuffDec = core::mem::zeroed();
    if !alphabet.build(&lengths, 15) {
        return false;
    }
    pos = 0;
    while pos < table.len() {
        let sym = rar_huff_decode(br, &mut alphabet);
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
                    rar_br_get(br, 3) + 3
                } else {
                    rar_br_get(br, 7) + 11
                };
                let end = table.len().min(pos + count as usize);
                table[pos..end].fill(value);
                pos = end;
            }
            _ => return false,
        }
    }
    true
}

unsafe fn rar5_read_tables(br: *mut RarBr, st: *mut Rar5DecState) -> bool {
    let mut table = [0; 430];
    if !read_table_lengths(br, &mut table) {
        return false;
    }
    if !(*st).ld.build(&table[0..306], 15) {
        return false;
    }
    if !(*st).dd.build(&table[306..370], 15) {
        return false;
    }
    if !(*st).ldd.build(&table[370..386], 15) {
        return false;
    }
    if !(*st).rd.build(&table[386..430], 15) {
        return false;
    }
    (*st).tables_ready = true;
    true
}

unsafe fn rar5_read_filter_val(br: *mut RarBr) -> u32 {
    let bc: u32 = rar_br_get(br, 2) + 1u32;
    let mut v: u32 = 0;
    for i in 0u32..bc {
        v |= rar_br_get(br, 8) << (i * 8u32);
    }
    v
}

unsafe fn rar5_decompress(
    st: *mut Rar5DecState,
    packed: &KramBuf,
    entry: &RarEntry,
    keep_history: bool,
    out: *mut KramBuf,
) -> bool {
    let (src, src_len) = (packed.data, packed.len);
    let (unp_size, dict_size, solid) = (entry.unp_size as usize, entry.dict_size, entry.is_solid);
    if keep_history {
        if !solid || (*st).win.is_null() || (*st).win_size < dict_size {
            rar5_dec_reset(st, dict_size);
        }
        if (*st).win.is_null() {
            return false;
        }
    } else {
        // Fresh state per independent entry. Filters run after match expansion.
        (*st).win_size = dict_size;
    }
    buf_reserve(out, unp_size);
    let win_mask = (*st).win_size - 1;
    // dict_size is power of 2
    let mut filters: *mut Rar5Filter = ptr::null_mut::<Rar5Filter>();
    let mut n_filters: usize = 0;
    let mut cap_filters: usize = 0;
    let mut pos: usize = 0;
    let mut last_block: bool = false;
    'fail: {
        'cycle1: while (*out).len < unp_size && pos < src_len {
            if pos + 2usize > src_len {
                break 'fail;
            }
            let bflags: u8 = *src.wrapping_add(pos);
            let bcksum: u8 = *src.wrapping_add(pos + 1usize);
            let bit_size: i32 = (bflags as i32 & 7) + 1;
            let byte_cnt: i32 = (bflags as i32 >> 3 & 3) + 1;
            if byte_cnt > 3 || pos + 2usize + byte_cnt as usize > src_len {
                break 'fail;
            }
            let mut bsize: u32 = 0;
            let mut check: u8 = (90 ^ bflags as i32) as u8;
            for k in 0..byte_cnt {
                let b: u8 = *src.wrapping_add(pos + 2usize + k as usize);
                bsize |= (b as u32) << (k * 8);
                check ^= b as i32 as u8;
            }
            if check as i32 != bcksum as i32 {
                fprintf!(
                    error_stream(),
                    cstr!("Error: RAR5 block checksum mismatch\n")
                );
                break 'fail;
            }
            pos += 2usize + byte_cnt as usize;
            if bsize == 0u32 || pos + bsize as usize > src_len {
                break 'fail;
            }
            last_block = bflags as i32 & 64 != 0;
            let has_table: bool = bflags as i32 & 128 != 0;
            let total_bits: usize = (bsize as usize - 1usize) * 8usize + bit_size as usize;
            let mut br: RarBr = unsafe { core::mem::zeroed() };
            rar_br_init(
                &raw mut br,
                src.wrapping_add(pos),
                bsize as usize,
                total_bits,
            );
            if has_table && !rar5_read_tables(&raw mut br, st) {
                break 'fail;
            }
            if !(*st).tables_ready {
                break 'fail;
            }
            while br.bit_pos < br.bit_limit && (*out).len < unp_size {
                let sym: i32 = rar_huff_decode(&raw mut br, &raw mut (*st).ld);
                if sym < 0 {
                    break 'fail;
                }
                if sym < 256 {
                    let b: u8 = sym as u8;
                    *(*out).data.wrapping_add({
                        let before = (*out).len;
                        (*out).len += 1;
                        before
                    }) = b;
                    if keep_history {
                        *(*st).win.add((*st).win_pos) = b;
                        (*st).win_pos = ((*st).win_pos + 1) & win_mask;
                    }
                } else if sym == 256 {
                    // Filter declaration
                    let fstart: u32 = rar5_read_filter_val(&raw mut br);
                    let flen: u32 = rar5_read_filter_val(&raw mut br);
                    let ftype: u8 = rar_br_get(&raw mut br, 3) as u8;
                    let fch: u8 = (if ftype == 0 {
                        (rar_br_get(&raw mut br, 5) + 1u32) as u8 as i32
                    } else {
                        0
                    }) as u8;
                    if n_filters == cap_filters {
                        cap_filters = if cap_filters != 0 {
                            cap_filters * 2usize
                        } else {
                            8usize
                        };
                        filters = realloc(
                            filters.cast::<c_void>(),
                            (cap_filters as u64 * size_of::<Rar5Filter>() as u64) as usize,
                        )
                        .cast::<Rar5Filter>();
                    }
                    (*filters.wrapping_add(n_filters)).block_start =
                        ((*out).len + fstart as usize) as u64;
                    (*filters.wrapping_add(n_filters)).block_len = flen;
                    (*filters.wrapping_add(n_filters)).r#type = ftype;
                    (*filters.wrapping_add(n_filters)).channels = fch;
                    n_filters += 1usize;
                } else {
                    let mut mlen: u32 = 0;
                    let mut dist: u32 = 0;
                    if sym == 257 {
                        dist = (*st).old_dist[0];
                        mlen = (*st).last_len;
                        if mlen == 0u32 || dist == 0u32 {
                            break 'fail;
                        }
                    } else if sym < 262 {
                        let idx: i32 = sym - 258;
                        dist = *(&raw mut (*st).old_dist as *mut u32).wrapping_offset(idx as isize);
                        {
                            let mut k: i32 = idx;
                            while k > 0 {
                                *(&raw mut (*st).old_dist as *mut u32)
                                    .wrapping_offset(k as isize) = *(&raw mut (*st).old_dist
                                    as *mut u32)
                                    .wrapping_offset((k - 1) as isize);
                                k -= 1;
                            }
                        }
                        (*st).old_dist[0] = dist;
                        let rslot: i32 = rar_huff_decode(&raw mut br, &raw mut (*st).rd);
                        if !(0..44).contains(&rslot) {
                            break 'fail;
                        }
                        mlen = rar5_slot_to_len(&raw mut br, rslot);
                        (*st).last_len = mlen;
                    } else {
                        mlen = rar5_slot_to_len(&raw mut br, sym - 262);
                        let dslot: i32 = rar_huff_decode(&raw mut br, &raw mut (*st).dd);
                        if !(0..64).contains(&dslot) {
                            break 'fail;
                        }
                        if dslot < 4 {
                            dist = dslot as u32 + 1u32;
                        } else {
                            let dbits: i32 = (dslot >> 1) - 1;
                            let base: u32 = (2u32 | (dslot & 1) as u32) << dbits;
                            if dbits < 4 {
                                dist = base + rar_br_get(&raw mut br, dbits) + 1u32;
                            } else {
                                let hi: u32 = if dbits > 4 {
                                    rar_br_get(&raw mut br, dbits - 4) << 4
                                } else {
                                    0u32
                                };
                                let lo: i32 = rar_huff_decode(&raw mut br, &raw mut (*st).ldd);
                                if !(0..16).contains(&lo) {
                                    break 'fail;
                                }
                                dist = base + hi + lo as u32 + 1u32;
                            }
                        }
                        if dist > 256u32 {
                            mlen += 1u32;
                            if dist > 8192u32 {
                                mlen += 1u32;
                                if dist > 262144u32 {
                                    mlen += 1u32;
                                }
                            }
                        }
                        (*st).old_dist[3] = (*st).old_dist[2];
                        (*st).old_dist[2] = (*st).old_dist[1];
                        (*st).old_dist[1] = (*st).old_dist[0];
                        (*st).old_dist[0] = dist;
                        (*st).last_len = mlen;
                    }
                    if dist == 0u32 || dist as usize > (*st).win_size {
                        break 'fail;
                    }
                    let length = (mlen as usize).min(unp_size - (*out).len);
                    if keep_history {
                        for _ in 0..length {
                            let pos = (*st).win_pos;
                            let byte = *(*st).win.add(pos.wrapping_sub(dist as usize) & win_mask);
                            *(*out).data.add((*out).len) = byte;
                            (*out).len += 1;
                            *(*st).win.add(pos) = byte;
                            (*st).win_pos = (pos + 1) & win_mask;
                        }
                    } else {
                        copy_match(&mut *out, dist as usize, length);
                    }
                }
            }
            pos += bsize as usize;
            if last_block {
                break 'cycle1;
            }
        }
        {
            let mut i: usize = 0;
            while i < n_filters {
                rar5_apply_filter(filters.wrapping_add(i), (*out).data, (*out).len);
                i += 1usize;
            }
        }
        free(filters.cast::<c_void>());
        return (*out).len == unp_size;
    }
    free(filters.cast::<c_void>());
    false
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

// A nonempty RAR5 block always produces a header and payload. Return
// false and drop the trial if these bytes would cancel all savings.
unsafe fn rar5_emit_block(
    out: &mut alloc::vec::Vec<u8>,
    limit: usize,
    toks: *mut Rar5Tok,
    ntoks: usize,
    is_last: bool,
) -> bool {
    let mut ld_f: [u32; 306] = [0; 306];
    let mut dd_f: [u32; 64] = [0; 64];
    let mut ldd_f: [u32; 16] = [0; 16];
    let mut rd_f: [u32; 44] = [0; 44];
    for i in 0..ntoks {
        let s: u16 = (*toks.wrapping_add(i)).lsym;
        *(ld_f.as_mut_ptr()).wrapping_add(s as usize) += 1u32;
        if s as i32 >= 258 && (s as i32) < 262 {
            let mut lb: i32 = 0;
            let mut le: u32 = 0;
            let rs: i32 =
                rar5_len_to_slot((*toks.wrapping_add(i)).len as u32, &raw mut lb, &raw mut le);
            *(rd_f.as_mut_ptr()).wrapping_offset(rs as isize) += 1u32;
        } else if s as i32 >= 262 {
            let mut db: i32 = 0;
            let mut de: u32 = 0;
            let ds: i32 = rar5_dist_to_slot((*toks.wrapping_add(i)).dist, &raw mut db, &raw mut de);
            *(dd_f.as_mut_ptr()).wrapping_offset(ds as isize) += 1u32;
            if db >= 4 {
                *(ldd_f.as_mut_ptr()).wrapping_add((de & 15u32) as usize) += 1u32;
            }
        }
    }
    let mut all_len: [u8; 430] = [0; 430];
    let mut ld_c: [u32; 306] = [0; 306];
    let mut dd_c: [u32; 64] = [0; 64];
    let mut ldd_c: [u32; 16] = [0; 16];
    let mut rd_c: [u32; 44] = [0; 44];
    // force_two_syms=true guarantees valid complete canonical trees even on unused tables!
    kram_huff_build_lengths(ld_f.as_mut_ptr(), 306usize, 15, all_len.as_mut_ptr(), true);
    kram_huff_build_lengths(
        dd_f.as_mut_ptr(),
        64usize,
        15,
        (all_len.as_mut_ptr()).wrapping_add(306),
        true,
    );
    kram_huff_build_lengths(
        ldd_f.as_mut_ptr(),
        16usize,
        15,
        (all_len.as_mut_ptr()).wrapping_add(306).wrapping_add(64),
        true,
    );
    kram_huff_build_lengths(
        rd_f.as_mut_ptr(),
        44usize,
        15,
        (all_len.as_mut_ptr())
            .wrapping_add(306)
            .wrapping_add(64)
            .wrapping_add(16),
        true,
    );
    kram_huff_build_codes(all_len.as_mut_ptr(), 306usize, 15, ld_c.as_mut_ptr());
    kram_huff_build_codes(
        (all_len.as_mut_ptr()).wrapping_add(306),
        64usize,
        15,
        dd_c.as_mut_ptr(),
    );
    kram_huff_build_codes(
        (all_len.as_mut_ptr()).wrapping_add(306).wrapping_add(64),
        16usize,
        15,
        ldd_c.as_mut_ptr(),
    );
    kram_huff_build_codes(
        (all_len.as_mut_ptr())
            .wrapping_add(306)
            .wrapping_add(64)
            .wrapping_add(16),
        44usize,
        15,
        rd_c.as_mut_ptr(),
    );
    // RLE-encode all_len[0..429] into BD symbols (0..19)
    let mut rle_sym: [u8; 430] = [0; 430];
    let mut rle_ex: [u8; 430] = [0; 430];
    let mut nrle: usize = 0;
    let mut bd_f: [u32; 20] = [0; 20];
    {
        let mut i: i32 = 0;
        while i < 306 + 64 + 16 + 44 {
            if *(&raw mut all_len as *mut u8).wrapping_offset(i as isize) == 0 {
                let mut z: i32 = 0;
                while i + z < 306 + 64 + 16 + 44
                    && *(&raw mut all_len as *mut u8).wrapping_offset((i + z) as isize) == 0
                {
                    z += 1;
                }
                let mut rem: i32 = z;
                while rem > 0 {
                    if rem >= 11 {
                        let r: i32 = if rem > 138 { 138 } else { rem };
                        *(rle_sym.as_mut_ptr()).wrapping_add(nrle) = 19u8;
                        *(rle_ex.as_mut_ptr()).wrapping_add({
                            let before = nrle;
                            nrle += 1;
                            before
                        }) = (r - 11) as u8;
                        bd_f[19] += 1u32;
                        rem -= r;
                    } else if rem >= 3 {
                        let r: i32 = if rem > 10 { 10 } else { rem };
                        *(rle_sym.as_mut_ptr()).wrapping_add(nrle) = 18u8;
                        *(rle_ex.as_mut_ptr()).wrapping_add({
                            let before = nrle;
                            nrle += 1;
                            before
                        }) = (r - 3) as u8;
                        bd_f[18] += 1u32;
                        rem -= r;
                    } else {
                        *(rle_sym.as_mut_ptr()).wrapping_add(nrle) = 0u8;
                        *(rle_ex.as_mut_ptr()).wrapping_add({
                            let before = nrle;
                            nrle += 1;
                            before
                        }) = 0u8;
                        bd_f[0] += 1u32;
                        rem -= 1;
                    }
                }
                i += z;
            } else {
                let v: u8 = *(all_len.as_mut_ptr()).wrapping_offset(
                    ({
                        let before = i;
                        i += 1;
                        before
                    }) as isize,
                );
                *(rle_sym.as_mut_ptr()).wrapping_add(nrle) = v;
                *(rle_ex.as_mut_ptr()).wrapping_add({
                    let before = nrle;
                    nrle += 1;
                    before
                }) = 0u8;
                *(bd_f.as_mut_ptr()).wrapping_add(v as usize) += 1u32;
                let mut rep: i32 = 0;
                while i + rep < 306 + 64 + 16 + 44
                    && *(all_len.as_mut_ptr()).wrapping_offset((i + rep) as isize) as i32
                        == v as i32
                {
                    rep += 1;
                }
                if rep >= 3 {
                    let mut rem: i32 = rep;
                    while rem >= 3 {
                        if rem >= 11 {
                            let r: i32 = if rem > 138 { 138 } else { rem };
                            *(rle_sym.as_mut_ptr()).wrapping_add(nrle) = 17u8;
                            *(rle_ex.as_mut_ptr()).wrapping_add({
                                let before = nrle;
                                nrle += 1;
                                before
                            }) = (r - 11) as u8;
                            bd_f[17] += 1u32;
                            rem -= r;
                        } else {
                            let r: i32 = if rem > 10 { 10 } else { rem };
                            *(rle_sym.as_mut_ptr()).wrapping_add(nrle) = 16u8;
                            *(rle_ex.as_mut_ptr()).wrapping_add({
                                let before = nrle;
                                nrle += 1;
                                before
                            }) = (r - 3) as u8;
                            bd_f[16] += 1u32;
                            rem -= r;
                        }
                    }
                    i += rep - rem;
                }
            }
        }
    }
    // Limit BD code lengths to max_bits=14 so no BD length ever equals 15 (escape value)!
    let mut bd_len: [u8; 20] = [0; 20];
    let mut bd_c: [u32; 20] = [0; 20];
    kram_huff_build_lengths(bd_f.as_mut_ptr(), 20usize, 14, bd_len.as_mut_ptr(), true);
    kram_huff_build_codes(bd_len.as_mut_ptr(), 20usize, 14, bd_c.as_mut_ptr());
    let mut pay = alloc::vec::Vec::with_capacity(ntoks + 512);
    let mut bw = BitWriter::new(&mut pay);
    // Write BD bit-length table (20 x 4 bits, all <= 14)
    for i in 0..20 {
        bw.write_code(4, *(bd_len.as_mut_ptr()).wrapping_offset(i as isize) as u32);
    }
    // Write RLE-coded 430 lengths
    {
        let mut i: usize = 0;
        while i < nrle {
            let s: u8 = *(rle_sym.as_mut_ptr()).wrapping_add(i);
            bw.write_code(
                *(bd_len.as_mut_ptr()).wrapping_add(s as usize) as i32,
                *(bd_c.as_mut_ptr()).wrapping_add(s as usize),
            );
            if s as i32 == 16 || s as i32 == 18 {
                bw.write_code(3, *(rle_ex.as_mut_ptr()).wrapping_add(i) as u32);
            } else if s as i32 == 17 || s as i32 == 19 {
                bw.write_code(7, *(rle_ex.as_mut_ptr()).wrapping_add(i) as u32);
            }
            i += 1usize;
        }
    }
    let ld_l: *mut u8 = all_len.as_mut_ptr();
    let dd_l: *mut u8 = (all_len.as_mut_ptr()).wrapping_add(306);
    let ldd_l: *mut u8 = (all_len.as_mut_ptr()).wrapping_add(306).wrapping_add(64);
    let rd_l: *mut u8 = (all_len.as_mut_ptr())
        .wrapping_add(306)
        .wrapping_add(64)
        .wrapping_add(16);
    // Emit block tokens
    for i in 0..ntoks {
        let s: u16 = (*toks.wrapping_add(i)).lsym;
        bw.write_code(
            *ld_l.wrapping_add(s as usize) as i32,
            *(ld_c.as_mut_ptr()).wrapping_add(s as usize),
        );
        if (s as i32) < 256 || s as i32 == 257 {
        } else if (s as i32) < 262 {
            let mut lb: i32 = 0;
            let mut le: u32 = 0;
            let rs: i32 =
                rar5_len_to_slot((*toks.wrapping_add(i)).len as u32, &raw mut lb, &raw mut le);
            bw.write_code(
                *rd_l.wrapping_offset(rs as isize) as i32,
                *(rd_c.as_mut_ptr()).wrapping_offset(rs as isize),
            );
            if lb > 0 {
                bw.write_code(lb, le);
            }
        } else {
            let mut lb: i32 = 0;
            let mut le: u32 = 0;
            rar5_len_to_slot((*toks.wrapping_add(i)).len as u32, &raw mut lb, &raw mut le);
            if lb > 0 {
                bw.write_code(lb, le);
            }
            let mut db: i32 = 0;
            let mut de: u32 = 0;
            let ds: i32 = rar5_dist_to_slot((*toks.wrapping_add(i)).dist, &raw mut db, &raw mut de);
            bw.write_code(
                *dd_l.wrapping_offset(ds as isize) as i32,
                *(dd_c.as_mut_ptr()).wrapping_offset(ds as isize),
            );
            if db > 0 && db < 4 {
                bw.write_code(db, de);
            } else if db >= 4 {
                if db > 4 {
                    bw.write_code(db - 4, de >> 4);
                }
                let lo: i32 = (de & 15u32) as i32;
                bw.write_code(
                    *ldd_l.wrapping_offset(lo as isize) as i32,
                    *(ldd_c.as_mut_ptr()).wrapping_offset(lo as isize),
                );
            }
        }
    }
    let mut last_bits = bw.finish() as i32;
    // RAR5 Block Header
    let bsize = pay.len() as u32;

    if last_bits == 0 {
        last_bits = 8;
    }
    let byte_cnt: i32 = if bsize <= 255u32 {
        1
    } else {
        if bsize <= 65535u32 {
            2
        } else {
            3
        }
    };
    let bflags: u8 =
        ((last_bits - 1) & 7 | (byte_cnt - 1) << 3 | (if is_last { 64 } else { 0 }) | 128) as u8;
    let mut cksum: u8 = (90 ^ bflags as i32) as u8;
    for k in 0..byte_cnt {
        cksum ^= (bsize >> (k * 8) & 255u32) as u8 as i32 as u8;
    }
    let size = pay.len() + 2 + byte_cnt as usize;
    if size >= limit - out.len() {
        out.clear();
        return false;
    }
    reserve_encoded(out, size, limit);
    out.push(bflags);
    out.push(cksum);
    out.extend_from_slice(&bsize.to_le_bytes()[..byte_cnt as usize]);
    out.extend_from_slice(&pay);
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
    let toks: *mut Rar5Tok = malloc(
        ((if len < blk_cap { len } else { blk_cap }) as u64 * size_of::<Rar5Tok>() as u64) as usize,
    )
    .cast::<Rar5Tok>();
    if head.is_null() || toks.is_null() {
        free(head.cast::<c_void>());
        free(toks.cast::<c_void>());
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
    let mut ntoks: usize = 0;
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
                    if *(old_dist.as_mut_ptr()).wrapping_offset(oi as isize) == best_dist as u32 {
                        best_old = oi;
                        break 'cycle5;
                    }
                }
            }
            if best_old == 0 && best_len as u32 == last_len && last_len > 0u32 {
                (*toks.wrapping_add(ntoks)).lsym = 257u16;
                (*toks.wrapping_add(ntoks)).len = best_len as u16;
                (*toks.wrapping_add(ntoks)).dist = best_dist as u32;
                ntoks += 1usize;
            } else if best_old >= 0 {
                let d: u32 = *(old_dist.as_mut_ptr()).wrapping_offset(best_old as isize);
                {
                    let mut k: i32 = best_old;
                    while k > 0 {
                        *(old_dist.as_mut_ptr()).wrapping_offset(k as isize) =
                            *(old_dist.as_mut_ptr()).wrapping_offset((k - 1) as isize);
                        k -= 1;
                    }
                }
                old_dist[0] = d;
                last_len = best_len as u32;
                (*toks.wrapping_add(ntoks)).lsym = (258 + best_old) as u16;
                (*toks.wrapping_add(ntoks)).len = best_len as u16;
                (*toks.wrapping_add(ntoks)).dist = d;
                ntoks += 1usize;
            } else {
                let bonus: u32 = (if best_dist > 256usize { 1u32 } else { 0u32 })
                    + (if best_dist > 8192usize { 1u32 } else { 0u32 })
                    + (if best_dist > 262144usize { 1u32 } else { 0u32 });
                let adj_len: u32 = best_len as u32 - bonus;
                let mut lb: i32 = 0;
                let mut le: u32 = 0;
                let lslot: i32 = rar5_len_to_slot(adj_len, &raw mut lb, &raw mut le);
                (*toks.wrapping_add(ntoks)).lsym = (262 + lslot) as u16;
                (*toks.wrapping_add(ntoks)).len = adj_len as u16;
                (*toks.wrapping_add(ntoks)).dist = best_dist as u32;
                ntoks += 1usize;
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
            {
                let mut k: usize = 1;
                while k < ins_lim && pos + k + 3usize <= len {
                    let (h, entry) = rar5_key(src, len, pos + k, tag_mask);
                    rar5_insert(head, prev, rows, h, entry, dict_size - 1, row);
                    k += 1usize;
                }
            }
            pos += best_len;
        } else {
            (*toks.wrapping_add(ntoks)).lsym = *src.wrapping_add(pos) as u16;
            (*toks.wrapping_add(ntoks)).len = 0u16;
            (*toks.wrapping_add(ntoks)).dist = 0u32;
            ntoks += 1usize;
            pos += 1usize;
        }
        if ntoks == blk_cap {
            let keep = rar5_emit_block(out, len, toks, ntoks, pos >= len);
            ntoks = 0;
            if !keep {
                break;
            }
        }
        if !span.is_null() && pos - last_rep >= 131072usize {
            kram_prog_span_add(span, (pos - last_rep) as u64);
            last_rep = pos;
        }
    }
    if ntoks > 0usize {
        rar5_emit_block(out, len, toks, ntoks, true);
    }
    if !span.is_null() && len > last_rep {
        kram_prog_span_add(span, (len - last_rep) as u64);
    }
    free(toks.cast::<c_void>());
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
    if len != 0 && fwrite(data, 1usize, len, fp) != len {
        return false;
    }
    *written += len as u64;
    true
}

unsafe extern "C" fn pipe_rar5_compress(
    i: usize,
    slot: *mut c_void,
    held_bytes: *mut u64,
    arg: *mut c_void,
) -> bool {
    let ctx: *mut RarPackCtx = arg.cast::<RarPackCtx>();
    let w: *mut RarPackWork = slot.cast::<RarPackWork>();
    buf_init(&raw mut (*w).comp);
    let mut raw = KramBuf::EMPTY;
    if !read_input(&*(*(*ctx).list).items.add(i), &mut raw) {
        fprintf!(
            error_stream(),
            cstr!("Error compressing file for RAR5: %s\n"),
            (*(*(*ctx).list).items.wrapping_add(i)).full_path
        );
        buf_free(&raw mut raw);
        return false;
    }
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
        if !rar5_compress(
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
        &raw mut RAR5_SIG as *mut u8 as *mut c_void,
        size_of::<[u8; 8]>(),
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
static mut rar4_len_decode: [u8; 28] = [
    0u8, 1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8, 8u8, 10u8, 12u8, 14u8, 16u8, 20u8, 24u8, 28u8, 32u8,
    40u8, 48u8, 56u8, 64u8, 80u8, 96u8, 112u8, 128u8, 160u8, 192u8, 224u8,
];
static mut rar4_len_bits: [u8; 28] = [
    0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 1u8, 1u8, 1u8, 1u8, 2u8, 2u8, 2u8, 2u8, 3u8, 3u8, 3u8,
    3u8, 4u8, 4u8, 4u8, 4u8, 5u8, 5u8, 5u8, 5u8,
];
static mut rar4_sd_decode: [u8; 8] = [0u8, 4u8, 8u8, 16u8, 32u8, 64u8, 128u8, 192u8];
static mut rar4_sd_bits: [u8; 8] = [2u8, 2u8, 3u8, 4u8, 5u8, 6u8, 6u8, 6u8];

unsafe fn rar4_dec_reset(st: *mut Rar4DecState) {
    if (*st).win.is_null() {
        (*st).win = calloc(1usize, 4194304usize).cast::<u8>();
    }
    // 4 MB
    (*st).win_pos = 0usize;
    memset(
        &raw mut (*st).old_dist as *mut u32 as *mut c_void,
        0,
        size_of::<[u32; 4]>(),
    );
    (*st).last_len = 0u32;
    (*st).low_dist_rep = 0u32;
    (*st).prev_low_dist = 0u32;
    memset(
        &raw mut (*st).old_table as *mut u8 as *mut c_void,
        0,
        size_of::<[u8; 404]>(),
    );
    (*st).tables_ready = false;
}

unsafe fn rar4_read_tables(br: *mut RarBr, st: *mut Rar4DecState) -> bool {
    // Align to byte boundary
    (*br).bit_pos = ((*br).bit_pos + 7usize) & !7usize;
    if rar_br_get(br, 1) != 0u32 {
        fprintf!(
            error_stream(),
            cstr!("Error: RAR4 PPMd block unsupported\n")
        );
        return false;
    }
    if rar_br_get(br, 1) == 0 {
        (*st).old_table.fill(0);
    }
    let mut table = (*st).old_table;
    if !read_table_lengths(br, &mut table) {
        return false;
    }
    (*st).old_table = table;
    if !(*st).ld.build(&table[0..299], 15) {
        return false;
    }
    if !(*st).dd.build(&table[299..359], 15) {
        return false;
    }
    if !(*st).ldd.build(&table[359..376], 15) {
        return false;
    }
    if !(*st).rd.build(&table[376..404], 15) {
        return false;
    }
    (*st).low_dist_rep = 0u32;
    (*st).tables_ready = true;
    true
}
// Shared read-only tables. Independent RAR4 entries may start decoding
// on multiple workers at the same time.
const RAR4_DISTANCES: [(u32, u8); 60] = {
    let mut table = [(0, 0); 60];
    let (mut dist, mut bits, mut i) = (0, 0, 0);
    while i < table.len() {
        table[i] = (dist, bits);
        dist += 1u32 << bits;
        if i >= 3 && i % 2 == 1 {
            bits += 1;
        }
        i += 1;
    }
    table
};

unsafe fn rar4_decompress_v29(
    st: *mut Rar4DecState,
    src: *mut u8,
    src_len: usize,
    unp_size: usize,
    solid: bool,
    keep_history: bool,
    out: *mut KramBuf,
) -> bool {
    if keep_history {
        if !solid || (*st).win.is_null() {
            rar4_dec_reset(st);
        }
        if (*st).win.is_null() {
            return false;
        }
    }
    buf_reserve(out, unp_size);
    let win_mask = 4194303usize;
    let mut br: RarBr = unsafe { core::mem::zeroed() };
    rar_br_init(&raw mut br, src, src_len, src_len * 8usize);
    if (!solid || !(*st).tables_ready) && !rar4_read_tables(&raw mut br, st) {
        return false;
    }
    while (*out).len < unp_size {
        let sym: i32 = rar_huff_decode(&raw mut br, &raw mut (*st).ld);
        if sym < 0 {
            return false;
        }
        if sym < 256 {
            let b: u8 = sym as u8;
            *(*out).data.wrapping_add({
                let before = (*out).len;
                (*out).len += 1;
                before
            }) = b;
            if keep_history {
                *(*st).win.add((*st).win_pos) = b;
                (*st).win_pos = ((*st).win_pos + 1) & win_mask;
            }
        } else if sym == 256 {
            // Only 1 starts a new table in this file. Both 00 and 01 would
            // end the file before we reached its declared size.
            if rar_br_get(&raw mut br, 1) == 0 || !rar4_read_tables(&raw mut br, st) {
                return false;
            }
        } else if sym == 257 {
            fprintf!(
                error_stream(),
                cstr!("Error: RAR4 VM filter block unsupported\n")
            );
            return false;
        } else {
            let mut mlen: u32 = 0;
            let mut dist: u32 = 0;
            if sym == 258 {
                dist = (*st).old_dist[0];
                mlen = (*st).last_len;
            } else if sym < 263 {
                let idx: i32 = sym - 259;
                dist = *(&raw mut (*st).old_dist as *mut u32).wrapping_offset(idx as isize);
                {
                    let mut k: i32 = idx;
                    while k > 0 {
                        *(&raw mut (*st).old_dist as *mut u32).wrapping_offset(k as isize) =
                            *(&raw mut (*st).old_dist as *mut u32)
                                .wrapping_offset((k - 1) as isize);
                        k -= 1;
                    }
                }
                (*st).old_dist[0] = dist;
                let rslot: i32 = rar_huff_decode(&raw mut br, &raw mut (*st).rd);
                if !(0..28).contains(&rslot) {
                    return false;
                }
                mlen = *(&raw mut rar4_len_decode as *mut u8).wrapping_offset(rslot as isize)
                    as u32
                    + 2u32
                    + rar_br_get(
                        &raw mut br,
                        *(&raw mut rar4_len_bits as *mut u8).wrapping_offset(rslot as isize) as i32,
                    );
                (*st).last_len = mlen;
            } else if sym < 271 {
                let s: i32 = sym - 263;
                dist = *(&raw mut rar4_sd_decode as *mut u8).wrapping_offset(s as isize) as u32
                    + rar_br_get(
                        &raw mut br,
                        *(&raw mut rar4_sd_bits as *mut u8).wrapping_offset(s as isize) as i32,
                    )
                    + 1u32;
                mlen = 2u32;
                (*st).old_dist[3] = (*st).old_dist[2];
                (*st).old_dist[2] = (*st).old_dist[1];
                (*st).old_dist[1] = (*st).old_dist[0];
                (*st).old_dist[0] = dist;
                (*st).last_len = mlen;
            } else {
                let lslot: i32 = sym - 271;
                mlen = *(&raw mut rar4_len_decode as *mut u8).wrapping_offset(lslot as isize)
                    as u32
                    + 3u32
                    + rar_br_get(
                        &raw mut br,
                        *(&raw mut rar4_len_bits as *mut u8).wrapping_offset(lslot as isize) as i32,
                    );
                let dslot: i32 = rar_huff_decode(&raw mut br, &raw mut (*st).dd);
                if !(0..60).contains(&dslot) {
                    return false;
                }
                let (base, bits) = RAR4_DISTANCES[dslot as usize];
                dist = base + 1;
                let b = i32::from(bits);
                if b > 0 {
                    if dslot > 9 {
                        if b > 4 {
                            dist += rar_br_get(&raw mut br, b - 4) << 4;
                        }
                        if (*st).low_dist_rep > 0u32 {
                            (*st).low_dist_rep -= 1u32;
                            dist += (*st).prev_low_dist;
                        } else {
                            let ld: i32 = rar_huff_decode(&raw mut br, &raw mut (*st).ldd);
                            if ld < 0 {
                                return false;
                            }
                            if ld == 16 {
                                (*st).low_dist_rep = 15u32;
                                dist += (*st).prev_low_dist;
                            } else {
                                dist += ld as u32;
                                (*st).prev_low_dist = ld as u32;
                            }
                        }
                    } else {
                        dist += rar_br_get(&raw mut br, b);
                    }
                }
                if dist >= 8192u32 {
                    mlen += 1u32;
                    if dist >= 262144u32 {
                        mlen += 1u32;
                    }
                }
                (*st).old_dist[3] = (*st).old_dist[2];
                (*st).old_dist[2] = (*st).old_dist[1];
                (*st).old_dist[1] = (*st).old_dist[0];
                (*st).old_dist[0] = dist;
                (*st).last_len = mlen;
            }
            if dist == 0u32 || dist > 4194304u32 {
                return false;
            }
            let length = (mlen as usize).min(unp_size - (*out).len);
            if keep_history {
                for _ in 0..length {
                    let pos = (*st).win_pos;
                    let byte = *(*st).win.add(pos.wrapping_sub(dist as usize) & win_mask);
                    *(*out).data.add((*out).len) = byte;
                    (*out).len += 1;
                    *(*st).win.add(pos) = byte;
                    (*st).win_pos = (pos + 1) & win_mask;
                }
            } else {
                copy_match(&mut *out, dist as usize, length);
            }
        }
    }
    (*out).len == unp_size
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
                        &raw mut RAR5_SIG as *mut u8 as *mut c_void,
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
                    &raw mut RAR4_SIG as *mut u8 as *mut c_void,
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
    fprintf!(
        error_stream(),
        cstr!("Error: invalid RAR archive: %s\n"),
        path
    );
    rar_close(r);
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

unsafe fn rar_copy_stored(r#in: *mut KramInput, ver: i32, e: *mut RarEntry, path: *mut i8) -> bool {
    if (*e).comp_size != (*e).unp_size {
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
        let Some(crc) = read_stored(
            r#in,
            (*e).data_offset,
            (*e).unp_size as usize,
            fp,
            (*e).has_crc,
        ) else {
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
        return dir.is_null()
            || kram_mkdirs_for_file(&raw mut dst as *mut i8)
                && kram_mkdir(&raw mut dst as *mut i8);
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
        && (*e).unp_size <= BUFFERED_ENTRY_LIMIT
        && (*e).unp_size == (*e).comp_size;
    if (*e).method == 0 && preview.is_null() && !buffered {
        return rar_copy_stored(
            r#in,
            ver,
            e,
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
        ok = write_verified(dst.as_mut_ptr(), out.bytes());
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
    // Only the matching decoder state is used. Independent entries have
    // no following solid member and borrow their own output for history.
    let entry = (*ctx).entries.add(i);
    let rc = if (*ctx).ver == 5 {
        let mut state = core::mem::zeroed();
        rar_read_entry(
            (*ctx).input,
            entry,
            RarDecoder::V5(&mut state),
            false,
            (*ctx).out_dir,
            ptr::null_mut(),
        )
    } else {
        let mut state = core::mem::zeroed();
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

pub(crate) unsafe fn rar_arc_unpack(
    archive_path: *mut i8,
    output_dir_or_null: *mut i8,
    stats: *mut KramUnpackStats,
    quiet: bool,
) -> bool {
    let t0: f64 = kram_now_sec();
    let mut r: RarReader = unsafe { core::mem::zeroed() };
    if !rar_open(&raw mut r, archive_path) {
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
        let mut st5: Rar5DecState = unsafe { core::mem::zeroed() };
        let mut st4: Rar4DecState = unsafe { core::mem::zeroed() };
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
                    total_raw += (*e).unp_size;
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
        let budget: u64 = kram_format_budget(192u32);
        {
            let mut first: usize = 0;
            while first < r.count {
                let mut end: usize = first;
                let mut bytes: u64 = 0;
                'cycle4: while end < r.count {
                    let e: *mut RarEntry = r.entries.wrapping_add(end);
                    let cost = if (*e).method != 0 {
                        (*e).comp_size.saturating_add((*e).unp_size)
                    } else {
                        0
                    };
                    if end != first && (bytes >= budget || cost > budget - bytes) {
                        break 'cycle4;
                    }
                    bytes += cost;
                    end += 1usize;
                }
                let mut ctx: RarUnpackCtx = RarUnpackCtx {
                    input: &raw mut r.input,
                    ver: r.ver,
                    entries: r.entries.wrapping_add(first),
                    out_dir: output_dir_or_null,
                    ok: ok.wrapping_add(first),
                };
                parallel_entries(
                    end - first,
                    12,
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
                    total_raw += (*r.entries.wrapping_add(i)).unp_size;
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
                total_raw += (*r.entries.wrapping_add(i)).unp_size;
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
                    (*out).total_raw_bytes += (*r.entries.wrapping_add(i)).unp_size;
                }
                i += 1usize;
            }
        }
    }
    rar_close(&raw mut r);
    true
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
    let mut st5: Rar5DecState = unsafe { core::mem::zeroed() };
    let mut st4: Rar4DecState = unsafe { core::mem::zeroed() };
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
        let mut input = [HEADER.as_slice(), tail].concat();
        let mut reader = RarBr {
            data: input.as_mut_ptr(),
            len: input.len(),
            bit_pos: 0,
            bit_limit: input.len() * 8,
        };
        // The bit reader borrows input for the duration of this call.
        let ok = unsafe { read_table_lengths(&mut reader, table) };
        (ok, reader.bit_pos)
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
