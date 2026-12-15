#include "kram.h"
#ifdef _WIN32
#include <windows.h>
#endif

/* ============================================================================
 * Pure C RAR5 & RAR4 Archive Reader + Standard RAR5 Writer (.rar)
 * - RAR5 Reader: Vint parser, Header/Data CRC32, Method 0 (Store) +
 *   Full RAR5 LZSS/Huffman (NC=306, DC=64, LDC=16, RC=44, BD=20, old_dist[4],
 *   solid archives, & all 4 built-in filters: Delta, E8, E8E9, ARM)
 * - RAR4 Reader: Block CRC16 + Header parser, Method 0x30 (Store) +
 *   RAR29/RAR3/RAR4 LZSS/Huffman (299/60/17/28 tables, 4 MB window)
 * - RAR5 Writer: Spec-compliant RAR5 archives (Method 0 Store + Method 3 full
 *   RAR5 LZSS+Huffman with LRU old_dist[4] and parallel per-file compression)
 * ============================================================================ */

static const uint8_t RAR4_SIG[7] = { 0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00 };
static const uint8_t RAR5_SIG[8] = { 0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00 };

#define RAR5_NC  306
#define RAR5_DC  64
#define RAR5_LDC 16
#define RAR5_RC  44
#define RAR5_BC  20
#define RAR5_TOTAL_LENS (RAR5_NC + RAR5_DC + RAR5_LDC + RAR5_RC) /* 430 */

/* ============================================================================
 * MSB-First Bit Reader & Writer for RAR5 / RAR4
 * ============================================================================ */
typedef struct {
    const uint8_t *data;
    size_t len;
    size_t bit_pos;
    size_t bit_limit;
} rar_br_t;

static void rar_br_init(rar_br_t *br, const uint8_t *data, size_t len, size_t bit_limit) {
    br->data = data;
    br->len = len;
    br->bit_pos = 0;
    br->bit_limit = bit_limit;
}

static inline uint32_t rar_br_peek16(const rar_br_t *br) {
    size_t byte_pos = br->bit_pos >> 3;
    int bit_off = (int)(br->bit_pos & 7);
    uint32_t b0 = (byte_pos < br->len) ? br->data[byte_pos] : 0;
    uint32_t b1 = (byte_pos + 1 < br->len) ? br->data[byte_pos + 1] : 0;
    uint32_t b2 = (byte_pos + 2 < br->len) ? br->data[byte_pos + 2] : 0;
    uint32_t v = (b0 << 16) | (b1 << 8) | b2;
    return (v >> (8 - bit_off)) & 0xFFFFu;
}

static inline uint32_t rar_br_get(rar_br_t *br, int n) {
    if (n == 0) return 0;
    if (n <= 16) {
        uint32_t v = rar_br_peek16(br) >> (16 - n);
        br->bit_pos += (size_t)n;
        return v;
    }
    uint32_t hi = rar_br_get(br, 16);
    uint32_t lo = rar_br_get(br, n - 16);
    return (hi << (n - 16)) | lo;
}

static inline int rar_huff_decode(rar_br_t *br, const kram_huff_dec_t *h) {
    uint32_t p16 = rar_br_peek16(br);
    uint32_t p12 = p16 >> 4;
    uint16_t fe = h->fast[p12];
    if (fe != 0) {
        br->bit_pos += (fe & 31);
        return fe >> 5;
    }
    for (int len = 13; len <= h->max_len; len++) {
        int32_t code = (int32_t)(p16 >> (16 - len));
        if (code < h->max_code[len]) {
            br->bit_pos += (size_t)len;
            return h->syms[h->sym_off[len] + (code - h->first_code[len])];
        }
    }
    if (h->is_single) {
        br->bit_pos += (h->max_len > 0 ? (size_t)h->max_len : 0);
        return h->single_sym;
    }
    return -1;
}

typedef struct {
    kram_buf_t *out;
    uint64_t bitbuf;
    int nbits;
    size_t total_bits;
} rar_bw_t;

static void rar_bw_init(rar_bw_t *bw, kram_buf_t *out) {
    bw->out = out;
    bw->bitbuf = 0;
    bw->nbits = 0;
    bw->total_bits = 0;
}

static inline void rar_bw_put(rar_bw_t *bw, int n, uint32_t val) {
    if (n == 0) return;
    bw->bitbuf = (bw->bitbuf << n) | (val & ((1ULL << n) - 1));
    bw->nbits += n;
    bw->total_bits += (size_t)n;
    while (bw->nbits >= 8) {
        bw->nbits -= 8;
        buf_push(bw->out, (uint8_t)((bw->bitbuf >> bw->nbits) & 0xFF));
    }
}

static void rar_bw_flush(rar_bw_t *bw) {
    if (bw->nbits > 0) {
        buf_push(bw->out, (uint8_t)((bw->bitbuf << (8 - bw->nbits)) & 0xFF));
        bw->nbits = 0;
        bw->bitbuf = 0;
    }
}

/* ============================================================================
 * RAR5 Length/Distance Slot Conversions & Built-in Filters
 * ============================================================================ */
static uint32_t rar5_slot_to_len(rar_br_t *br, int slot) {
    if (slot < 8) return (uint32_t)(2 + slot);
    int lbits = (slot >> 2) - 1;
    uint32_t base = 2u + ((4u | (uint32_t)(slot & 3)) << lbits);
    return base + rar_br_get(br, lbits);
}

static int rar5_len_to_slot(uint32_t len, int *out_bits, uint32_t *out_extra) {
    if (len < 10) {
        *out_bits = 0;
        *out_extra = 0;
        return (int)(len - 2);
    }
    uint32_t v = len - 2;
    int msb = 0;
    uint32_t tmp = v;
    while (tmp >>= 1) msb++;
    int lbits = msb - 2;
    int top2 = (int)((v >> lbits) & 3);
    int slot = ((lbits + 1) << 2) | top2;
    *out_bits = lbits;
    *out_extra = v & ((1U << lbits) - 1);
    return slot;
}

static int rar5_dist_to_slot(uint32_t dist, int *out_bits, uint32_t *out_extra) {
    uint32_t d = dist - 1;
    if (d < 4) {
        *out_bits = 0;
        *out_extra = 0;
        return (int)d;
    }
    int msb = 0;
    uint32_t tmp = d;
    while (tmp >>= 1) msb++;
    int dbits = msb - 1;
    int slot = ((dbits + 1) << 1) | (int)((d >> dbits) & 1);
    *out_bits = dbits;
    *out_extra = d & ((1U << dbits) - 1);
    return slot;
}

typedef struct {
    uint64_t block_start;
    uint32_t block_len;
    uint8_t  type;
    uint8_t  channels;
} rar5_filter_t;

static void rar5_apply_filter(const rar5_filter_t *f, uint8_t *buf, size_t buf_len) {
    if (f->block_start >= buf_len || f->block_len == 0) return;
    size_t start = (size_t)f->block_start;
    size_t flen = (size_t)f->block_len;
    if (start + flen > buf_len) flen = buf_len - start;
    uint8_t *data = buf + start;

    if (f->type == 0) {
        /* FILTER_DELTA */
        size_t ch = f->channels;
        if (ch == 0 || ch > 32) return;
        uint8_t *tmp = (uint8_t *)malloc(flen);
        if (!tmp) return;
        size_t src_pos = 0;
        for (size_t c = 0; c < ch; c++) {
            uint8_t prev = 0;
            for (size_t dst = c; dst < flen; dst += ch) {
                prev = (uint8_t)(prev - data[src_pos++]);
                tmp[dst] = prev;
            }
        }
        memcpy(data, tmp, flen);
        free(tmp);
    } else if (f->type == 1 || f->type == 2) {
        /* FILTER_E8 / FILTER_E8E9 */
        const uint32_t file_size = 0x1000000u;
        uint8_t cmp2 = (f->type == 2) ? 0xE9 : 0xE8;
        for (size_t cur = 0; cur + 4 < flen; ) {
            uint8_t b = data[cur++];
            if (b == 0xE8 || b == cmp2) {
                uint32_t offset = (uint32_t)(start + cur);
                uint32_t addr = rd_u32le(data + cur);
                if ((int32_t)addr < 0) {
                    if ((int32_t)(addr + offset) >= 0) wr_u32le(data + cur, addr + file_size);
                } else if (addr < file_size) {
                    wr_u32le(data + cur, addr - offset);
                }
                cur += 4;
            }
        }
    } else if (f->type == 3) {
        /* FILTER_ARM (24-bit BL 0xEB) */
        for (size_t cur = 0; cur + 4 <= flen; cur += 4) {
            if (data[cur + 3] == 0xEB) {
                uint32_t offset = (uint32_t)(data[cur] | ((uint32_t)data[cur + 1] << 8) | ((uint32_t)data[cur + 2] << 16));
                offset -= (uint32_t)((start + cur) / 4);
                data[cur]     = (uint8_t)(offset & 0xFF);
                data[cur + 1] = (uint8_t)((offset >> 8) & 0xFF);
                data[cur + 2] = (uint8_t)((offset >> 16) & 0xFF);
            }
        }
    }
}

/* ============================================================================
 * RAR5 Decompressor (Supports Solid Dictionary State & Filters)
 * ============================================================================ */
typedef struct {
    uint8_t *win;
    size_t win_size;
    size_t win_pos;
    size_t win_filled;
    uint32_t old_dist[4];
    uint32_t last_len;
    kram_huff_dec_t ld, dd, ldd, rd;
    bool tables_ready;
} rar5_dec_state_t;

static void rar5_dec_reset(rar5_dec_state_t *st, size_t dict_size) {
    if (st->win_size < dict_size) {
        free(st->win);
        st->win = (uint8_t *)calloc(1, dict_size);
        st->win_size = dict_size;
    }
    st->win_pos = 0;
    st->win_filled = 0;
    memset(st->old_dist, 0, sizeof(st->old_dist));
    st->last_len = 0;
    st->tables_ready = false;
}

static bool rar5_read_tables(rar_br_t *br, rar5_dec_state_t *st) {
    uint8_t bl_len[RAR5_BC];
    memset(bl_len, 0, sizeof(bl_len));
    for (int i = 0; i < RAR5_BC; i++) {
        uint32_t l = rar_br_get(br, 4);
        if (l == 15) {
            uint32_t zc = rar_br_get(br, 4);
            if (zc == 0) {
                bl_len[i] = 15;
            } else {
                zc += 2;
                while (zc-- > 0 && i < RAR5_BC) bl_len[i++] = 0;
                i--;
            }
        } else {
            bl_len[i] = (uint8_t)l;
        }
    }
    kram_huff_dec_t bd;
    if (!kram_huff_dec_init(&bd, bl_len, RAR5_BC, 15)) return false;

    uint8_t table[RAR5_TOTAL_LENS];
    memset(table, 0, sizeof(table));
    for (int i = 0; i < RAR5_TOTAL_LENS; ) {
        int sym = rar_huff_decode(br, &bd);
        if (sym < 0 || sym >= RAR5_BC) return false;
        if (sym < 16) {
            table[i++] = (uint8_t)sym;
        } else if (sym < 18) {
            if (i == 0) return false;
            uint32_t n = (sym == 16) ? (rar_br_get(br, 3) + 3) : (rar_br_get(br, 7) + 11);
            uint8_t prev = table[i - 1];
            while (n-- > 0 && i < RAR5_TOTAL_LENS) table[i++] = prev;
        } else {
            uint32_t n = (sym == 18) ? (rar_br_get(br, 3) + 3) : (rar_br_get(br, 7) + 11);
            while (n-- > 0 && i < RAR5_TOTAL_LENS) table[i++] = 0;
        }
    }

    if (!kram_huff_dec_init(&st->ld,  table,                                      RAR5_NC,  15)) return false;
    if (!kram_huff_dec_init(&st->dd,  table + RAR5_NC,                            RAR5_DC,  15)) return false;
    if (!kram_huff_dec_init(&st->ldd, table + RAR5_NC + RAR5_DC,                  RAR5_LDC, 15)) return false;
    if (!kram_huff_dec_init(&st->rd,  table + RAR5_NC + RAR5_DC + RAR5_LDC,       RAR5_RC,  15)) return false;
    st->tables_ready = true;
    return true;
}

static uint32_t rar5_read_filter_val(rar_br_t *br) {
    uint32_t bc = rar_br_get(br, 2) + 1;
    uint32_t v = 0;
    for (uint32_t i = 0; i < bc; i++) v |= rar_br_get(br, 8) << (i * 8);
    return v;
}

static bool rar5_decompress(rar5_dec_state_t *st, const uint8_t *src, size_t src_len,
                            size_t unp_size, size_t dict_size, bool solid, kram_buf_t *out) {
    if (!solid || st->win == NULL || st->win_size < dict_size) {
        rar5_dec_reset(st, dict_size);
    }
    if (!st->win) return false;
    buf_reserve(out, unp_size);
    size_t win_mask = st->win_size - 1; /* dict_size is power of 2 */

    rar5_filter_t *filters = NULL;
    size_t n_filters = 0, cap_filters = 0;

    size_t pos = 0;
    bool last_block = false;
    while (out->len < unp_size && pos < src_len) {
        if (pos + 2 > src_len) goto fail;
        uint8_t bflags = src[pos];
        uint8_t bcksum = src[pos + 1];
        int bit_size   = (bflags & 7) + 1;
        int byte_cnt   = ((bflags >> 3) & 3) + 1;
        if (byte_cnt > 3 || pos + 2 + (size_t)byte_cnt > src_len) goto fail;

        uint32_t bsize = 0;
        uint8_t check = (uint8_t)(0x5A ^ bflags);
        for (int k = 0; k < byte_cnt; k++) {
            uint8_t b = src[pos + 2 + k];
            bsize |= (uint32_t)b << (k * 8);
            check ^= b;
        }
        if (check != bcksum) {
            fprintf(stderr, "Error: RAR5 block checksum mismatch\n");
            goto fail;
        }
        pos += 2 + (size_t)byte_cnt;
        if (bsize == 0 || pos + bsize > src_len) goto fail;

        last_block = (bflags & 0x40) != 0;
        bool has_table = (bflags & 0x80) != 0;
        size_t total_bits = ((size_t)bsize - 1) * 8 + (size_t)bit_size;

        rar_br_t br;
        rar_br_init(&br, src + pos, bsize, total_bits);
        if (has_table) {
            if (!rar5_read_tables(&br, st)) goto fail;
        }
        if (!st->tables_ready) goto fail;

        while (br.bit_pos < br.bit_limit && out->len < unp_size) {
            int sym = rar_huff_decode(&br, &st->ld);
            if (sym < 0) goto fail;
            if (sym < 256) {
                uint8_t b = (uint8_t)sym;
                out->data[out->len++] = b;
                st->win[st->win_pos] = b;
                st->win_pos = (st->win_pos + 1) & win_mask;
                if (st->win_filled < st->win_size) st->win_filled++;
            } else if (sym == 256) {
                /* Filter declaration */
                uint32_t fstart = rar5_read_filter_val(&br);
                uint32_t flen   = rar5_read_filter_val(&br);
                uint8_t  ftype  = (uint8_t)rar_br_get(&br, 3);
                uint8_t  fch    = (ftype == 0) ? (uint8_t)(rar_br_get(&br, 5) + 1) : 0;
                if (n_filters == cap_filters) {
                    cap_filters = cap_filters ? cap_filters * 2 : 8;
                    filters = (rar5_filter_t *)realloc(filters, cap_filters * sizeof(rar5_filter_t));
                }
                filters[n_filters].block_start = out->len + fstart;
                filters[n_filters].block_len = flen;
                filters[n_filters].type = ftype;
                filters[n_filters].channels = fch;
                n_filters++;
            } else {
                uint32_t mlen = 0, dist = 0;
                if (sym == 257) {
                    dist = st->old_dist[0];
                    mlen = st->last_len;
                    if (mlen == 0 || dist == 0) goto fail;
                } else if (sym < 262) {
                    int idx = sym - 258;
                    dist = st->old_dist[idx];
                    for (int k = idx; k > 0; k--) st->old_dist[k] = st->old_dist[k - 1];
                    st->old_dist[0] = dist;
                    int rslot = rar_huff_decode(&br, &st->rd);
                    if (rslot < 0 || rslot >= RAR5_RC) goto fail;
                    mlen = rar5_slot_to_len(&br, rslot);
                    st->last_len = mlen;
                } else {
                    mlen = rar5_slot_to_len(&br, sym - 262);
                    int dslot = rar_huff_decode(&br, &st->dd);
                    if (dslot < 0 || dslot >= RAR5_DC) goto fail;
                    if (dslot < 4) {
                        dist = (uint32_t)dslot + 1;
                    } else {
                        int dbits = (dslot >> 1) - 1;
                        uint32_t base = (2u | (uint32_t)(dslot & 1)) << dbits;
                        if (dbits < 4) {
                            dist = base + rar_br_get(&br, dbits) + 1;
                        } else {
                            uint32_t hi = (dbits > 4) ? (rar_br_get(&br, dbits - 4) << 4) : 0;
                            int lo = rar_huff_decode(&br, &st->ldd);
                            if (lo < 0 || lo >= RAR5_LDC) goto fail;
                            dist = base + hi + (uint32_t)lo + 1;
                        }
                    }
                    if (dist > 0x100u) {
                        mlen++;
                        if (dist > 0x2000u) {
                            mlen++;
                            if (dist > 0x40000u) mlen++;
                        }
                    }
                    st->old_dist[3] = st->old_dist[2];
                    st->old_dist[2] = st->old_dist[1];
                    st->old_dist[1] = st->old_dist[0];
                    st->old_dist[0] = dist;
                    st->last_len = mlen;
                }

                if (dist == 0 || dist > st->win_size) goto fail;
                for (uint32_t k = 0; k < mlen && out->len < unp_size; k++) {
                    uint8_t b = st->win[(st->win_pos - dist) & win_mask];
                    out->data[out->len++] = b;
                    st->win[st->win_pos] = b;
                    st->win_pos = (st->win_pos + 1) & win_mask;
                    if (st->win_filled < st->win_size) st->win_filled++;
                }
            }
        }
        pos += bsize;
        if (last_block) break;
    }

    for (size_t i = 0; i < n_filters; i++) {
        rar5_apply_filter(&filters[i], out->data, out->len);
    }
    free(filters);
    return (out->len == unp_size);

fail:
    free(filters);
    return false;
}

/* ============================================================================
 * RAR5 Compressor (Spec-Compliant Method 3 LZSS + Canonical Huffman)
 * ============================================================================ */
typedef struct {
    uint16_t lsym; /* 0..255 lit, 257 repeat0, 258..261 olddist, 262..305 new match */
    uint16_t len;  /* raw match length (or adjusted length for new match) */
    uint32_t dist; /* 1-based distance for new matches */
} rar5_tok_t;

#define RAR5_HASH_BITS 16
#define RAR5_HASH_SIZE (1u << RAR5_HASH_BITS)
#define RAR5_BLOCK_TOKENS 65536u

static inline uint32_t rar5_hash3(const uint8_t *p) {
    uint32_t v = (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16);
    return ((v * 2654435761u) >> (32 - RAR5_HASH_BITS)) & (RAR5_HASH_SIZE - 1);
}

static void rar5_emit_block(kram_buf_t *out, const rar5_tok_t *toks, size_t ntoks, bool is_last) {
    uint32_t ld_f[RAR5_NC] = {0}, dd_f[RAR5_DC] = {0}, ldd_f[RAR5_LDC] = {0}, rd_f[RAR5_RC] = {0};

    for (size_t i = 0; i < ntoks; i++) {
        uint16_t s = toks[i].lsym;
        ld_f[s]++;
        if (s >= 258 && s < 262) {
            int lb; uint32_t le;
            int rs = rar5_len_to_slot(toks[i].len, &lb, &le);
            rd_f[rs]++;
        } else if (s >= 262) {
            int db; uint32_t de;
            int ds = rar5_dist_to_slot(toks[i].dist, &db, &de);
            dd_f[ds]++;
            if (db >= 4) ldd_f[de & 0xF]++;
        }
    }

    uint8_t all_len[RAR5_TOTAL_LENS];
    uint32_t ld_c[RAR5_NC], dd_c[RAR5_DC], ldd_c[RAR5_LDC], rd_c[RAR5_RC];

    /* force_two_syms=true guarantees valid complete canonical trees even on unused tables! */
    kram_huff_build_lengths(ld_f,  RAR5_NC,  15, all_len,                             true);
    kram_huff_build_lengths(dd_f,  RAR5_DC,  15, all_len + RAR5_NC,                   true);
    kram_huff_build_lengths(ldd_f, RAR5_LDC, 15, all_len + RAR5_NC + RAR5_DC,         true);
    kram_huff_build_lengths(rd_f,  RAR5_RC,  15, all_len + RAR5_NC + RAR5_DC + RAR5_LDC, true);

    kram_huff_build_codes(all_len,                             RAR5_NC,  15, ld_c);
    kram_huff_build_codes(all_len + RAR5_NC,                   RAR5_DC,  15, dd_c);
    kram_huff_build_codes(all_len + RAR5_NC + RAR5_DC,         RAR5_LDC, 15, ldd_c);
    kram_huff_build_codes(all_len + RAR5_NC + RAR5_DC + RAR5_LDC, RAR5_RC, 15, rd_c);

    /* RLE-encode all_len[0..429] into BD symbols (0..19) */
    uint8_t rle_sym[RAR5_TOTAL_LENS];
    uint8_t rle_ex[RAR5_TOTAL_LENS];
    size_t nrle = 0;
    uint32_t bd_f[RAR5_BC] = {0};

    for (int i = 0; i < RAR5_TOTAL_LENS; ) {
        if (all_len[i] == 0) {
            int z = 0;
            while (i + z < RAR5_TOTAL_LENS && all_len[i + z] == 0) z++;
            int rem = z;
            while (rem > 0) {
                if (rem >= 11) {
                    int r = (rem > 138) ? 138 : rem;
                    rle_sym[nrle] = 19; rle_ex[nrle++] = (uint8_t)(r - 11);
                    bd_f[19]++; rem -= r;
                } else if (rem >= 3) {
                    int r = (rem > 10) ? 10 : rem;
                    rle_sym[nrle] = 18; rle_ex[nrle++] = (uint8_t)(r - 3);
                    bd_f[18]++; rem -= r;
                } else {
                    rle_sym[nrle] = 0; rle_ex[nrle++] = 0;
                    bd_f[0]++; rem--;
                }
            }
            i += z;
        } else {
            uint8_t v = all_len[i++];
            rle_sym[nrle] = v; rle_ex[nrle++] = 0;
            bd_f[v]++;
            int rep = 0;
            while (i + rep < RAR5_TOTAL_LENS && all_len[i + rep] == v) rep++;
            if (rep >= 3) {
                int rem = rep;
                while (rem >= 3) {
                    if (rem >= 11) {
                        int r = (rem > 138) ? 138 : rem;
                        rle_sym[nrle] = 17; rle_ex[nrle++] = (uint8_t)(r - 11);
                        bd_f[17]++; rem -= r;
                    } else {
                        int r = (rem > 10) ? 10 : rem;
                        rle_sym[nrle] = 16; rle_ex[nrle++] = (uint8_t)(r - 3);
                        bd_f[16]++; rem -= r;
                    }
                }
                i += (rep - rem);
            }
        }
    }

    /* Limit BD code lengths to max_bits=14 so no BD length ever equals 15 (escape value)! */
    uint8_t bd_len[RAR5_BC];
    uint32_t bd_c[RAR5_BC];
    kram_huff_build_lengths(bd_f, RAR5_BC, 14, bd_len, true);
    kram_huff_build_codes(bd_len, RAR5_BC, 14, bd_c);

    kram_buf_t pay;
    buf_init_cap(&pay, ntoks + 512);
    rar_bw_t bw;
    rar_bw_init(&bw, &pay);

    /* Write BD bit-length table (20 x 4 bits, all <= 14) */
    for (int i = 0; i < RAR5_BC; i++) rar_bw_put(&bw, 4, bd_len[i]);

    /* Write RLE-coded 430 lengths */
    for (size_t i = 0; i < nrle; i++) {
        uint8_t s = rle_sym[i];
        rar_bw_put(&bw, bd_len[s], bd_c[s]);
        if (s == 16 || s == 18) rar_bw_put(&bw, 3, rle_ex[i]);
        else if (s == 17 || s == 19) rar_bw_put(&bw, 7, rle_ex[i]);
    }

    const uint8_t *ld_l  = all_len;
    const uint8_t *dd_l  = all_len + RAR5_NC;
    const uint8_t *ldd_l = all_len + RAR5_NC + RAR5_DC;
    const uint8_t *rd_l  = all_len + RAR5_NC + RAR5_DC + RAR5_LDC;

    /* Emit block tokens */
    for (size_t i = 0; i < ntoks; i++) {
        uint16_t s = toks[i].lsym;
        rar_bw_put(&bw, ld_l[s], ld_c[s]);
        if (s < 256 || s == 257) {
            /* literal or repeat-last */
        } else if (s < 262) {
            int lb; uint32_t le;
            int rs = rar5_len_to_slot(toks[i].len, &lb, &le);
            rar_bw_put(&bw, rd_l[rs], rd_c[rs]);
            if (lb > 0) rar_bw_put(&bw, lb, le);
        } else {
            int lb; uint32_t le;
            rar5_len_to_slot(toks[i].len, &lb, &le);
            if (lb > 0) rar_bw_put(&bw, lb, le);

            int db; uint32_t de;
            int ds = rar5_dist_to_slot(toks[i].dist, &db, &de);
            rar_bw_put(&bw, dd_l[ds], dd_c[ds]);
            if (db > 0 && db < 4) {
                rar_bw_put(&bw, db, de);
            } else if (db >= 4) {
                if (db > 4) rar_bw_put(&bw, db - 4, de >> 4);
                int lo = (int)(de & 0xF);
                rar_bw_put(&bw, ldd_l[lo], ldd_c[lo]);
            }
        }
    }
    rar_bw_flush(&bw);

    /* RAR5 Block Header */
    uint32_t bsize = (uint32_t)pay.len;
    int last_bits = (int)(bw.total_bits & 7);
    if (last_bits == 0) last_bits = 8;
    int byte_cnt = (bsize <= 0xFFu) ? 1 : (bsize <= 0xFFFFu ? 2 : 3);
    uint8_t bflags = (uint8_t)(((last_bits - 1) & 7) | ((byte_cnt - 1) << 3) |
                               (is_last ? 0x40 : 0) | 0x80 /* table_present */);
    uint8_t cksum = (uint8_t)(0x5A ^ bflags);
    for (int k = 0; k < byte_cnt; k++) cksum ^= (uint8_t)((bsize >> (k * 8)) & 0xFF);

    buf_push(out, bflags);
    buf_push(out, cksum);
    for (int k = 0; k < byte_cnt; k++) buf_push(out, (uint8_t)((bsize >> (k * 8)) & 0xFF));
    buf_append(out, pay.data, pay.len);
    buf_free(&pay);
}

/* Keep the newest positions for a hash next to one another on larger
 * inputs. Reading a row visits exactly the same candidates, newest first,
 * as walking the linked history. Short files and small budgets use links. */
static int rar5_row_size(uint64_t len, int chain, bool use_rows) {
    return use_rows && len >= 1024 * 1024 && len <= INT32_MAX ? chain : 0;
}

static inline void rar5_insert(int32_t *head, int32_t *prev, uint32_t h, size_t pos,
                               size_t mask, int row) {
    if (row) {
        /* First trip fills the row. Subsequent trips keep the cursor
         * between row and 2*row-1 so a full search can wrap once. */
        if (++head[h] == 2 * row) head[h] = row;
        int index = head[h] >= row ? head[h] - row : head[h];
        prev[h * row + index] = (int32_t)pos;
    } else {
        prev[pos & mask] = head[h];
        head[h] = (int32_t)pos;
    }
}

static bool rar5_compress(const uint8_t *src, size_t len, uint8_t dict_bits, int max_chain, int row,
                          kram_buf_t *out, kram_prog_span_t *span) {
    const size_t dict_size = (size_t)131072u << dict_bits; /* 128 KB << dict_bits */
    const size_t blk_cap = RAR5_BLOCK_TOKENS;
    const size_t max_match = 2048;

    /* Only initialized links are reachable from the heads. A short file
     * cannot use more dictionary entries or tokens than it has bytes. */
    size_t links = len < dict_size ? len : dict_size;
    size_t entries = row ? RAR5_HASH_SIZE * row : links;
    int32_t *head = malloc((RAR5_HASH_SIZE + entries) * sizeof(*head));
    if (!head && row) {
        row = 0;
        head = malloc((RAR5_HASH_SIZE + links) * sizeof(*head));
    }
    rar5_tok_t *toks = malloc((len < blk_cap ? len : blk_cap) * sizeof(*toks));
    if (!head || !toks) { free(head); free(toks); return false; }
    int32_t *prev = head + RAR5_HASH_SIZE;
    for (size_t i = 0; i < RAR5_HASH_SIZE; i++) head[i] = -1;

    uint32_t old_dist[4] = {0, 0, 0, 0};
    uint32_t last_len = 0;

    size_t ntoks = 0, pos = 0, last_rep = 0;
    while (pos < len) {
        size_t best_len = 0, best_dist = 0;
        int best_old = -1;
        size_t max_l = len - pos;
        if (max_l > max_match) max_l = max_match;

        /* 1. Check LRU old_dist[0..3] first for ultra-cheap repeat matches! */
        if (max_l >= 2) {
            for (int oi = 0; oi < 4; oi++) {
                uint32_t d = old_dist[oi];
                if (d == 0 || d > pos) continue;
                const uint8_t *a = src + pos - d;
                const uint8_t *b = src + pos;
                if (a[0] == b[0] && a[1] == b[1]) {
                    size_t ml = kram_match_len(a, b, 2, max_l);
                    if (ml > best_len) {
                        best_len = ml;
                        best_dist = d;
                        best_old = oi;
                        if (ml == max_l) break;
                    }
                }
            }
        }

        /* 2. Hash-chain LZSS search */
        if (pos + 3 <= len) {
            uint32_t h = rar5_hash3(src + pos);
            int32_t cursor = head[h];
            int steps = 0;
            if (best_len < 64) {
                while (cursor >= 0 && steps++ < max_chain) {
                    int32_t cur = row ? prev[h * row + (cursor >= row ? cursor - row : cursor)] : cursor;
                    size_t dist = pos - (size_t)cur;
                    if (dist > dict_size) break;
                    const uint8_t *a = src + cur;
                    const uint8_t *b = src + pos;
                    size_t min_req = 3u + (dist > 0x100u ? 1u : 0u) + (dist > 0x2000u ? 1u : 0u) + (dist > 0x40000u ? 1u : 0u);
                    if (min_req <= max_l && a[0] == b[0] && a[1] == b[1] && a[2] == b[2]) {
                        if (best_len == 0 || a[best_len < max_l ? best_len : max_l - 1] == b[best_len < max_l ? best_len : max_l - 1]) {
                            size_t ml = kram_match_len(a, b, 3, max_l);
                            if (ml >= min_req && ml > best_len + (best_old >= 0 ? 1u : 0u)) {
                                best_len = ml;
                                best_dist = dist;
                                best_old = -1;
                                if (ml == max_l) break;
                            }
                        }
                    }
                    cursor = row ? cursor - 1 : prev[(size_t)cur & (dict_size - 1)];
                }
            }
            rar5_insert(head, prev, h, pos, dict_size - 1, row);
        }

        if (best_len >= 2) {
            /* Check if match matches an LRU distance */
            if (best_old < 0) {
                for (int oi = 0; oi < 4; oi++) {
                    if (old_dist[oi] == (uint32_t)best_dist) { best_old = oi; break; }
                }
            }
            if (best_old == 0 && (uint32_t)best_len == last_len && last_len > 0) {
                toks[ntoks].lsym = 257;
                toks[ntoks].len = (uint16_t)best_len;
                toks[ntoks].dist = (uint32_t)best_dist;
                ntoks++;
            } else if (best_old >= 0) {
                uint32_t d = old_dist[best_old];
                for (int k = best_old; k > 0; k--) old_dist[k] = old_dist[k - 1];
                old_dist[0] = d;
                last_len = (uint32_t)best_len;
                toks[ntoks].lsym = (uint16_t)(258 + best_old);
                toks[ntoks].len = (uint16_t)best_len;
                toks[ntoks].dist = d;
                ntoks++;
            } else {
                uint32_t bonus = (best_dist > 0x100u ? 1u : 0u) +
                                 (best_dist > 0x2000u ? 1u : 0u) +
                                 (best_dist > 0x40000u ? 1u : 0u);
                uint32_t adj_len = (uint32_t)best_len - bonus;
                int lb; uint32_t le;
                int lslot = rar5_len_to_slot(adj_len, &lb, &le);
                toks[ntoks].lsym = (uint16_t)(262 + lslot);
                toks[ntoks].len = (uint16_t)adj_len;
                toks[ntoks].dist = (uint32_t)best_dist;
                ntoks++;

                old_dist[3] = old_dist[2];
                old_dist[2] = old_dist[1];
                old_dist[1] = old_dist[0];
                old_dist[0] = (uint32_t)best_dist;
                last_len = (uint32_t)best_len;
            }

            /* Insert skipped positions into hash table */
            size_t ins_lim = (best_len < 64) ? best_len : 16;
            for (size_t k = 1; k < ins_lim && pos + k + 3 <= len; k++) {
                uint32_t h = rar5_hash3(src + pos + k);
                rar5_insert(head, prev, h, pos + k, dict_size - 1, row);
            }
            pos += best_len;
        } else {
            toks[ntoks].lsym = src[pos];
            toks[ntoks].len = 0;
            toks[ntoks].dist = 0;
            ntoks++;
            pos++;
        }

        if (ntoks == blk_cap) {
            rar5_emit_block(out, toks, ntoks, pos >= len);
            ntoks = 0;
        }
        if (span && pos - last_rep >= 131072) {
            kram_prog_span_add(span, (uint64_t)(pos - last_rep));
            last_rep = pos;
        }
    }
    if (ntoks > 0) rar5_emit_block(out, toks, ntoks, true);
    if (span && len > last_rep) {
        kram_prog_span_add(span, (uint64_t)(len - last_rep));
    }

    free(toks);
    free(head);
    return true;
}

/* ============================================================================
 * RAR5 Archive Writer (Pack)
 * ============================================================================ */
static void rar5_append_block(kram_buf_t *arc, const uint8_t *body, size_t body_len) {
    kram_buf_t sz_vint;
    buf_init_cap(&sz_vint, 12);
    buf_write_uvarint(&sz_vint, (uint64_t)body_len);
    uint32_t crc = kram_crc32_update(0, sz_vint.data, sz_vint.len);
    crc = kram_crc32_update(crc, body, body_len);
    buf_append_u32le(arc, crc);
    buf_append(arc, sz_vint.data, sz_vint.len);
    buf_append(arc, body, body_len);
    buf_free(&sz_vint);
}

typedef struct {
    kram_buf_t comp;
    uint64_t raw_size;
    uint32_t crc;
    uint8_t method;
    uint8_t dict_bits;
    bool ok;
} rar_pack_work_t;

typedef struct {
    const kram_in_list_t *list;
    kram_mode_t mode;
    kram_prog_span_t *span;
    FILE *fp;
    kram_buf_t blk;
    kram_buf_t fh;
    int chain;
    bool use_rows;
    uint64_t archive_size;
    uint64_t total_raw;
} rar_pack_ctx_t;

static uint8_t rar5_pick_dict_bits(kram_mode_t mode, uint64_t size) {
    uint8_t db = 0;
    uint8_t max_db = (mode == MODE_FAST) ? 1 : (mode == MODE_BALANCED ? 2 : 4);
    while (db < max_db && ((uint64_t)131072u << db) < size) db++;
    return db;
}

static bool rar_write_bytes(FILE *fp, const void *data, size_t len, uint64_t *written) {
    if (len && fwrite(data, 1, len, fp) != len) return false;
    *written += len;
    return true;
}

static bool pipe_rar5_compress(size_t i, void *slot, uint64_t *held_bytes, void *arg) {
    rar_pack_ctx_t *ctx = (rar_pack_ctx_t *)arg;
    rar_pack_work_t *w = (rar_pack_work_t *)slot;
    buf_init(&w->comp);

    kram_buf_t raw;
    buf_init(&raw);
    if (!kram_read_file(ctx->list->items[i].full_path, &raw) ||
        raw.len != ctx->list->items[i].size) {
        fprintf(stderr, "Error compressing file for RAR5: %s\n", ctx->list->items[i].full_path);
        buf_free(&raw);
        return false;
    }

    w->raw_size = raw.len;
    w->crc = kram_crc32(raw.data, raw.len);
    w->method = 0;
    w->dict_bits = 0;

    if (raw.len > 0) {
        /* Choose dictionary power: 128 KB (0), 256 KB (1), 512 KB (2), 1 MB (3), 2 MB (4) */
        uint8_t db = rar5_pick_dict_bits(ctx->mode, raw.len);
        int row = rar5_row_size(raw.len, ctx->chain, ctx->use_rows);

        kram_buf_t c;
        buf_init_cap(&c, raw.len / 2 + 256);
        if (!rar5_compress(raw.data, raw.len, db, ctx->chain, row, &c, ctx->span)) {
            buf_free(&c);
            buf_free(&raw);
            return false;
        }
        if (c.len < raw.len) {
            w->comp = c;
            w->method = 3;
            w->dict_bits = db;
            buf_free(&raw);
            kram_prog_span_add(ctx->span, 4096ULL);
            *held_bytes = w->comp.cap;
            w->ok = true;
            return true;
        }
        buf_free(&c);
    }

    kram_prog_span_add(ctx->span, 4096ULL);
    w->comp = raw;
    w->method = 0;
    w->dict_bits = 0;
    *held_bytes = w->comp.cap;
    w->ok = true;
    return true;
}

static bool pipe_rar5_emit(size_t i, void *slot, void *arg) {
    rar_pack_ctx_t *ctx = (rar_pack_ctx_t *)arg;
    rar_pack_work_t *w = (rar_pack_work_t *)slot;
    const kram_in_file_t *item = &ctx->list->items[i];
    const char *name = item->rel_path;
    size_t nlen = strlen(name);

    ctx->fh.len = 0;
    buf_write_uvarint(&ctx->fh, 2);                /* head_type = File */
    buf_write_uvarint(&ctx->fh, 0x0002);           /* head_flags = Data Area present */
    buf_write_uvarint(&ctx->fh, w->comp.len);      /* data_size */
    buf_write_uvarint(&ctx->fh, 0x0002 | 0x0004);  /* file_flags = Unix mtime + CRC32 */
    buf_write_uvarint(&ctx->fh, w->raw_size);      /* unpacked_size */
    buf_write_uvarint(&ctx->fh, 0x20);             /* attributes (normal file) */
    buf_append_u32le(&ctx->fh, item->mtime_unix);
    buf_append_u32le(&ctx->fh, w->crc);
    uint64_t comp_info = ((uint64_t)w->method << 7) | ((uint64_t)w->dict_bits << 10);
    buf_write_uvarint(&ctx->fh, comp_info);
    buf_write_uvarint(&ctx->fh, 0); /* host_os = Windows */
    buf_write_uvarint(&ctx->fh, nlen);
    buf_append(&ctx->fh, name, nlen);

    ctx->blk.len = 0;
    rar5_append_block(&ctx->blk, ctx->fh.data, ctx->fh.len);
    if (!rar_write_bytes(ctx->fp, ctx->blk.data, ctx->blk.len, &ctx->archive_size) ||
        !rar_write_bytes(ctx->fp, w->comp.data, w->comp.len, &ctx->archive_size)) {
        return false;
    }
    ctx->total_raw += w->raw_size;
    return true;
}

static void pipe_rar5_free(void *slot) {
    rar_pack_work_t *w = (rar_pack_work_t *)slot;
    buf_free(&w->comp);
}

bool rar_arc_pack_list(const kram_in_list_t *fl_in, const char *output_path, kram_mode_t mode,
                       kram_pack_stats_t *stats, bool quiet) {
    double t0 = kram_now_sec();
    if (!fl_in || fl_in->count == 0) return false;
    const kram_in_list_t fl = *fl_in;

    kram_output_t out_file;
    if (!kram_output_open(&out_file, output_path)) return false;
    setvbuf(out_file.fp, NULL, _IOFBF, 262144);

    uint64_t *costs = (uint64_t *)malloc(fl.count * sizeof(uint64_t));
    if (!costs) { kram_output_abort(&out_file); return false; }

    int chain = mode == MODE_FAST ? 12 : mode == MODE_BALANCED ? 32 : 96;
    uint64_t budget = kram_format_budget(384);
    bool use_rows = budget >= 128u * 1024 * 1024;
    uint64_t total_units = 0;
    for (size_t i = 0; i < fl.count; i++) {
        uint64_t sz = fl.items[i].size;
        uint8_t db = sz ? rar5_pick_dict_bits(mode, sz) : 0;
        total_units += sz + 4096ULL;
        int row = rar5_row_size(sz, chain, use_rows);
        uint64_t positions = row ? RAR5_HASH_SIZE * row : (131072u << db);
        if (!row && positions > sz) positions = sz;
        uint64_t tokens = sz < RAR5_BLOCK_TOKENS ? sz : RAR5_BLOCK_TOKENS;
        uint64_t scratch = (RAR5_HASH_SIZE + positions) * sizeof(int32_t) + tokens * sizeof(rar5_tok_t);
        costs[i] = sz + (sz >> 1) + (sz ? scratch : 16384u);
    }

    kram_prog_span_t span;
    kram_prog_span_init(&span, 0.02, 0.94, total_units, "Compressing RAR5 entries...");

    rar_pack_ctx_t ctx;
    memset(&ctx, 0, sizeof(ctx));
    ctx.list = &fl;
    ctx.mode = mode;
    ctx.chain = chain;
    ctx.use_rows = use_rows;
    ctx.span = &span;
    ctx.fp = out_file.fp;
    buf_init_cap(&ctx.blk, 256);
    buf_init_cap(&ctx.fh, 256);

    /* 1. RAR5 Signature + 2. Main Archive Header (type=1, flags=0, archive_flags=0) */
    uint8_t main_body[3] = { 1, 0, 0 };
    buf_append(&ctx.blk, RAR5_SIG, sizeof(RAR5_SIG));
    rar5_append_block(&ctx.blk, main_body, sizeof(main_body));
    if (!rar_write_bytes(out_file.fp, ctx.blk.data, ctx.blk.len, &ctx.archive_size)) {
        free(costs);
        goto fail;
    }

    bool ok = kram_ordered_pipeline(fl.count, sizeof(rar_pack_work_t), costs, budget,
                                    pipe_rar5_compress, pipe_rar5_emit, pipe_rar5_free, &ctx);
    free(costs);
    if (!ok) goto fail;

    /* 4. End-of-Archive Header (type=5, flags=0, end_flags=0) */
    uint8_t end_body[3] = { 5, 0, 0 };
    ctx.blk.len = 0;
    rar5_append_block(&ctx.blk, end_body, sizeof(end_body));
    if (!rar_write_bytes(out_file.fp, ctx.blk.data, ctx.blk.len, &ctx.archive_size)) goto fail;
    buf_free(&ctx.fh);
    buf_free(&ctx.blk);

    bool wrote = kram_output_finish(&out_file, fl.count, ctx.total_raw);
    double elapsed = kram_now_sec() - t0;

    if (stats) {
        stats->file_count = fl.count;
        stats->total_raw_bytes = ctx.total_raw;
        stats->archive_bytes = ctx.archive_size;
        stats->dedup_saved_bytes = 0;
        stats->elapsed_sec = elapsed;
    }
    if (wrote) kram_progress_report(1.0, "Done");
    if (!quiet && wrote) {
        double mb = (double)ctx.total_raw / 1048576.0;
        double ratio = ctx.total_raw ? (100.0 * (double)ctx.archive_size / (double)ctx.total_raw) : 0.0;
        printf("Packed RAR5 %zu files (%.2f MB -> %.2f MB, %.2f%%) in %.2fs (%.1f MB/s) -> %s\n",
               fl.count, mb, (double)ctx.archive_size / 1048576.0, ratio,
               elapsed, elapsed > 0 ? mb / elapsed : 0.0, output_path);
    }
    return wrote;

fail:
    buf_free(&ctx.fh);
    buf_free(&ctx.blk);
    kram_output_abort(&out_file);
    return false;
}

bool rar_arc_pack(const char *input_path, const char *output_path, kram_mode_t mode,
                  kram_pack_stats_t *stats, bool quiet) {
    kram_in_list_t fl;
    if (!kram_collect_inputs(input_path, &fl)) return false;
    bool ok = rar_arc_pack_list(&fl, output_path, mode, stats, quiet);
    kram_in_list_free(&fl);
    return ok;
}

/* ============================================================================
 * RAR4 (RAR29/RAR3/RAR4) LZSS + Huffman Decompressor (non-PPMd blocks)
 * ============================================================================ */
#define RAR4_NC  299
#define RAR4_DC  60
#define RAR4_LDC 17
#define RAR4_RC  28
#define RAR4_BC  20
#define RAR4_TOTAL_LENS (RAR4_NC + RAR4_DC + RAR4_LDC + RAR4_RC) /* 404 */

static const uint8_t  rar4_len_decode[28] = {0,1,2,3,4,5,6,7,8,10,12,14,16,20,24,28,32,40,48,56,64,80,96,112,128,160,192,224};
static const uint8_t  rar4_len_bits[28]   = {0,0,0,0,0,0,0,0,1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4,  4,  5,  5,  5,  5};
static const uint8_t  rar4_sd_decode[8]   = {0,4,8,16,32,64,128,192};
static const uint8_t  rar4_sd_bits[8]     = {2,2,3, 4, 5, 6,  6,  6};

typedef struct {
    uint8_t *win;
    size_t win_pos;
    uint32_t old_dist[4];
    uint32_t last_len;
    uint32_t low_dist_rep;
    uint32_t prev_low_dist;
    uint8_t old_table[RAR4_TOTAL_LENS];
    kram_huff_dec_t ld, dd, ldd, rd;
    bool tables_ready;
} rar4_dec_state_t;

static void rar4_dec_reset(rar4_dec_state_t *st) {
    if (!st->win) st->win = (uint8_t *)calloc(1, 0x400000u); /* 4 MB */
    st->win_pos = 0;
    memset(st->old_dist, 0, sizeof(st->old_dist));
    st->last_len = 0;
    st->low_dist_rep = 0;
    st->prev_low_dist = 0;
    memset(st->old_table, 0, sizeof(st->old_table));
    st->tables_ready = false;
}

static bool rar4_read_tables(rar_br_t *br, rar4_dec_state_t *st) {
    /* Align to byte boundary */
    br->bit_pos = (br->bit_pos + 7) & ~(size_t)7;
    if (rar_br_get(br, 1) != 0) {
        fprintf(stderr, "Error: RAR4 PPMd block unsupported\n");
        return false;
    }
    if (rar_br_get(br, 1) == 0) memset(st->old_table, 0, sizeof(st->old_table));

    uint8_t bl_len[RAR4_BC];
    for (int i = 0; i < RAR4_BC; i++) {
        uint32_t l = rar_br_get(br, 4);
        if (l == 15) {
            uint32_t zc = rar_br_get(br, 4);
            if (zc == 0) bl_len[i] = 15;
            else {
                zc += 2;
                while (zc-- > 0 && i < RAR4_BC) bl_len[i++] = 0;
                i--;
            }
        } else bl_len[i] = (uint8_t)l;
    }
    kram_huff_dec_t bd;
    if (!kram_huff_dec_init(&bd, bl_len, RAR4_BC, 15)) return false;

    uint8_t table[RAR4_TOTAL_LENS];
    for (int i = 0; i < RAR4_TOTAL_LENS; ) {
        int sym = rar_huff_decode(br, &bd);
        if (sym < 0) return false;
        if (sym < 16) {
            table[i] = (uint8_t)((sym + st->old_table[i]) & 15);
            i++;
        } else if (sym < 18) {
            if (i == 0) return false;
            uint32_t n = (sym == 16) ? (rar_br_get(br, 3) + 3) : (rar_br_get(br, 7) + 11);
            uint8_t prev = table[i - 1];
            while (n-- > 0 && i < RAR4_TOTAL_LENS) table[i++] = prev;
        } else {
            uint32_t n = (sym == 18) ? (rar_br_get(br, 3) + 3) : (rar_br_get(br, 7) + 11);
            while (n-- > 0 && i < RAR4_TOTAL_LENS) table[i++] = 0;
        }
    }
    memcpy(st->old_table, table, RAR4_TOTAL_LENS);
    if (!kram_huff_dec_init(&st->ld,  table,                                RAR4_NC,  15)) return false;
    if (!kram_huff_dec_init(&st->dd,  table + RAR4_NC,                      RAR4_DC,  15)) return false;
    if (!kram_huff_dec_init(&st->ldd, table + RAR4_NC + RAR4_DC,            RAR4_LDC, 15)) return false;
    if (!kram_huff_dec_init(&st->rd,  table + RAR4_NC + RAR4_DC + RAR4_LDC, RAR4_RC,  15)) return false;
    st->low_dist_rep = 0;
    st->tables_ready = true;
    return true;
}

static uint32_t rar4_ddecode[RAR4_DC];
static uint8_t  rar4_dbits[RAR4_DC];
static bool     rar4_dist_ready = false;

static void rar4_init_dist_tables(void) {
    if (rar4_dist_ready) return;
    uint32_t dist = 0;
    int bit_len = 0;
    for (int i = 0; i < RAR4_DC; i++) {
        rar4_ddecode[i] = dist;
        rar4_dbits[i] = (uint8_t)bit_len;
        dist += (1U << bit_len);
        if (i >= 3 && (i & 1)) bit_len++;
    }
    rar4_dist_ready = true;
}

static bool rar4_decompress_v29(rar4_dec_state_t *st, const uint8_t *src, size_t src_len,
                                size_t unp_size, bool solid, kram_buf_t *out) {
    rar4_init_dist_tables();

    if (!solid || !st->win) rar4_dec_reset(st);
    if (!st->win) return false;
    buf_reserve(out, unp_size);
    const size_t win_mask = 0x3FFFFFu;

    rar_br_t br;
    rar_br_init(&br, src, src_len, src_len * 8);
    if (!solid || !st->tables_ready) {
        if (!rar4_read_tables(&br, st)) return false;
    }

    while (out->len < unp_size) {
        int sym = rar_huff_decode(&br, &st->ld);
        if (sym < 0) return false;
        if (sym < 256) {
            uint8_t b = (uint8_t)sym;
            out->data[out->len++] = b;
            st->win[st->win_pos] = b;
            st->win_pos = (st->win_pos + 1) & win_mask;
        } else if (sym == 256) {
            /* Only 1 starts a new table in this file. Both 00 and 01 would
             * end the file before we reached its declared size. */
            if (!rar_br_get(&br, 1) || !rar4_read_tables(&br, st)) return false;
        } else if (sym == 257) {
            fprintf(stderr, "Error: RAR4 VM filter block unsupported\n");
            return false;
        } else {
            uint32_t mlen = 0, dist = 0;
            if (sym == 258) {
                dist = st->old_dist[0];
                mlen = st->last_len;
            } else if (sym < 263) {
                int idx = sym - 259;
                dist = st->old_dist[idx];
                for (int k = idx; k > 0; k--) st->old_dist[k] = st->old_dist[k - 1];
                st->old_dist[0] = dist;
                int rslot = rar_huff_decode(&br, &st->rd);
                if (rslot < 0 || rslot >= RAR4_RC) return false;
                mlen = (uint32_t)rar4_len_decode[rslot] + 2u + rar_br_get(&br, rar4_len_bits[rslot]);
                st->last_len = mlen;
            } else if (sym < 271) {
                int s = sym - 263;
                dist = (uint32_t)rar4_sd_decode[s] + rar_br_get(&br, rar4_sd_bits[s]) + 1u;
                mlen = 2;
                st->old_dist[3] = st->old_dist[2]; st->old_dist[2] = st->old_dist[1];
                st->old_dist[1] = st->old_dist[0]; st->old_dist[0] = dist;
                st->last_len = mlen;
            } else {
                int lslot = sym - 271;
                mlen = (uint32_t)rar4_len_decode[lslot] + 3u + rar_br_get(&br, rar4_len_bits[lslot]);
                int dslot = rar_huff_decode(&br, &st->dd);
                if (dslot < 0 || dslot >= RAR4_DC) return false;
                dist = rar4_ddecode[dslot] + 1u;
                int b = rar4_dbits[dslot];
                if (b > 0) {
                    if (dslot > 9) {
                        if (b > 4) dist += rar_br_get(&br, b - 4) << 4;
                        if (st->low_dist_rep > 0) {
                            st->low_dist_rep--;
                            dist += st->prev_low_dist;
                        } else {
                            int ld = rar_huff_decode(&br, &st->ldd);
                            if (ld < 0) return false;
                            if (ld == 16) {
                                st->low_dist_rep = 15;
                                dist += st->prev_low_dist;
                            } else {
                                dist += (uint32_t)ld;
                                st->prev_low_dist = (uint32_t)ld;
                            }
                        }
                    } else {
                        dist += rar_br_get(&br, b);
                    }
                }
                if (dist >= 0x2000u) {
                    mlen++;
                    if (dist >= 0x40000u) mlen++;
                }
                st->old_dist[3] = st->old_dist[2]; st->old_dist[2] = st->old_dist[1];
                st->old_dist[1] = st->old_dist[0]; st->old_dist[0] = dist;
                st->last_len = mlen;
            }

            if (dist == 0 || dist > 0x400000u) return false;
            for (uint32_t k = 0; k < mlen && out->len < unp_size; k++) {
                uint8_t b = st->win[(st->win_pos - dist) & win_mask];
                out->data[out->len++] = b;
                st->win[st->win_pos] = b;
                st->win_pos = (st->win_pos + 1) & win_mask;
            }
        }
    }
    return (out->len == unp_size);
}

/* ============================================================================
 * Unified RAR5 + RAR4 Parser, Unpacker, Verifier & Info
 * ============================================================================ */
typedef struct {
    char *name;
    uint64_t comp_size;
    uint64_t unp_size;
    uint32_t crc32;
    size_t data_offset;
    uint8_t method;
    uint8_t unp_ver;
    size_t dict_size;
    bool has_crc;
    bool is_dir;
    bool is_solid;
    bool is_encrypted;
} rar_entry_t;

typedef struct {
    kram_input_t input;
    rar_entry_t *entries;
    size_t count;
    int ver;
} rar_reader_t;

static void rar_close(rar_reader_t *r) {
    for (size_t i = 0; i < r->count; i++) free(r->entries[i].name);
    free(r->entries);
    kram_input_close(&r->input);
    memset(r, 0, sizeof(*r));
}

static rar_entry_t *rar_add_entry(rar_reader_t *r, size_t *cap) {
    if (r->count >= KRAM_MAX_FILES) return NULL;
    if (r->count == *cap) {
        *cap = *cap ? *cap * 2 : 32;
        rar_entry_t *more = (rar_entry_t *)realloc(r->entries, *cap * sizeof(*more));
        if (!more) return NULL;
        r->entries = more;
    }
    rar_entry_t *e = &r->entries[r->count++];
    memset(e, 0, sizeof(*e));
    return e;
}

static bool rar_parse_v5(rar_reader_t *r, size_t sig_pos) {
    kram_input_t *in = &r->input;
    size_t pos = sig_pos + sizeof(RAR5_SIG);
    size_t cap = 0;
    bool main_seen = false, complete = false;

    while (pos + 6 <= in->len) {
        size_t peek = in->len - pos;
        if (peek > 14) peek = 14;
        const uint8_t *p = kram_input_view(in, pos, peek);
        if (!p) return false;
        uint32_t head_crc = rd_u32le(p);
        size_t vp = 4;
        uint64_t head_size = 0;
        if (!buf_read_uvarint(p, peek, &vp, &head_size)) return false;

        size_t vint_len = vp - 4;
        size_t crc_start = pos + 4;
        size_t body_start = pos + vp;
        if (head_size > in->len - body_start || head_size > 2u * 1024 * 1024) return false;

        size_t total_hdr = vint_len + (size_t)head_size;
        uint8_t *heap_hdr = NULL;
        const uint8_t *hdr = NULL;
        if (total_hdr <= KRAM_HEADER_WINDOW) {
            hdr = kram_input_view(in, crc_start, total_hdr);
            if (!hdr) return false;
        } else {
            heap_hdr = (uint8_t *)malloc(total_hdr);
            if (!heap_hdr || !kram_input_read(in, crc_start, heap_hdr, total_hdr)) {
                free(heap_hdr);
                return false;
            }
            hdr = heap_hdr;
        }

        uint32_t actual_crc = kram_crc32(hdr, total_hdr);
        if (actual_crc != head_crc) {
            fprintf(stderr, "Error: RAR5 header CRC32 mismatch\n");
            free(heap_hdr);
            return false;
        }

        size_t bp = vint_len, bend = total_hdr;
        uint64_t htype = 0, hflags = 0, extra_sz = 0, data_sz = 0;
        bool ok = buf_read_uvarint(hdr, bend, &bp, &htype) &&
                  buf_read_uvarint(hdr, bend, &bp, &hflags) &&
                  (!(hflags & 0x0001) || buf_read_uvarint(hdr, bend, &bp, &extra_sz)) &&
                  (!(hflags & 0x0002) || buf_read_uvarint(hdr, bend, &bp, &data_sz));
        size_t data_off = body_start + (size_t)head_size;
        if (!ok || data_sz > in->len - data_off || extra_sz > bend - bp || (hflags & 0x18)) {
            free(heap_hdr);
            return false;
        }
        if (!main_seen && htype != 1) { free(heap_hdr); return false; }

        if (htype == 1) {
            uint64_t flags;
            if (main_seen || !buf_read_uvarint(hdr, bend, &bp, &flags) || (flags & 1)) {
                free(heap_hdr);
                return false;
            }
            main_seen = true;
        } else if (htype == 4) {
            fprintf(stderr, "Error: encrypted RAR5 archive header unsupported\n");
            free(heap_hdr);
            return false;
        } else if (htype == 5) {
            uint64_t flags;
            if (data_sz || !buf_read_uvarint(hdr, bend, &bp, &flags) || (flags & 1)) {
                free(heap_hdr);
                return false;
            }
            free(heap_hdr);
            complete = true;
            break;
        } else if (htype == 2) {
            uint64_t fflags = 0, unp_sz = 0, attr = 0, cinfo = 0, hos = 0, nlen = 0;
            uint32_t fcrc = 0;
            bool fok = buf_read_uvarint(hdr, bend, &bp, &fflags) &&
                       buf_read_uvarint(hdr, bend, &bp, &unp_sz) &&
                       buf_read_uvarint(hdr, bend, &bp, &attr);
            if (fok && (fflags & 0x0002)) {
                if (bp + 4 > bend) fok = false; else bp += 4;
            }
            if (fok && (fflags & 0x0004)) {
                if (bp + 4 > bend) fok = false; else { fcrc = rd_u32le(hdr + bp); bp += 4; }
            }
            fok = fok && buf_read_uvarint(hdr, bend, &bp, &cinfo) &&
                  buf_read_uvarint(hdr, bend, &bp, &hos) &&
                  buf_read_uvarint(hdr, bend, &bp, &nlen) &&
                  nlen && nlen <= bend - bp &&
                  extra_sz <= bend - bp - nlen &&
                  !memchr(hdr + bp, 0, (size_t)nlen);
            if (!fok) { free(heap_hdr); return false; }

            rar_entry_t *e = rar_add_entry(r, &cap);
            if (!e) { free(heap_hdr); return false; }
            e->name = (char *)malloc((size_t)nlen + 1);
            if (!e->name) { free(heap_hdr); return false; }
            memcpy(e->name, hdr + bp, (size_t)nlen);
            e->name[nlen] = '\0';
            for (size_t k = 0; k < (size_t)nlen; k++) if (e->name[k] == '\\') e->name[k] = '/';
            e->comp_size = data_sz;
            e->unp_size = unp_sz;
            e->crc32 = fcrc;
            e->has_crc = (fflags & 0x0004) != 0;
            e->is_dir = (fflags & 0x0001) != 0;
            e->is_solid = (cinfo & 0x40) != 0;
            e->method = (uint8_t)((cinfo >> 7) & 7);
            uint32_t dbits = (uint32_t)((cinfo >> 10) & 0xF);
            e->dict_size = (size_t)131072u << (dbits > 14 ? 14 : dbits);
            e->data_offset = data_off;

            /* Inspect extra area for encryption record (type 0x01) */
            if (extra_sz > 0 && extra_sz <= (uint64_t)(bend - (bp + (size_t)nlen))) {
                size_t ep = bend - (size_t)extra_sz;
                while (ep < bend) {
                    uint64_t rsz = 0, rtype = 0;
                    if (!buf_read_uvarint(hdr, bend, &ep, &rsz) || !rsz || rsz > bend - ep) {
                        free(heap_hdr);
                        return false;
                    }
                    size_t rnext = ep + (size_t)rsz;
                    if (buf_read_uvarint(hdr, rnext, &ep, &rtype) && rtype == 0x01) e->is_encrypted = true;
                    ep = rnext;
                }
            }
        }

        free(heap_hdr);
        pos = data_off + (size_t)data_sz;
    }

    return main_seen && complete;
}

static bool rar_parse_v4(rar_reader_t *r, size_t sig_pos) {
    kram_input_t *in = &r->input;
    size_t pos = sig_pos + sizeof(RAR4_SIG);
    size_t cap = 0;
    bool main_seen = false, complete = false;

    while (pos + 7 <= in->len) {
        const uint8_t *base = kram_input_view(in, pos, 7);
        if (!base) return false;
        uint16_t hcrc   = rd_u16le(base);
        uint8_t  htype  = base[2];
        uint16_t hflags = rd_u16le(base + 3);
        uint16_t hsize  = rd_u16le(base + 5);
        if (hsize < 7 || hsize > in->len - pos) return false;

        const uint8_t *h = kram_input_view(in, pos, hsize);
        if (!h) return false;
        uint32_t calc = kram_crc32(h + 2, (size_t)hsize - 2);
        if ((uint16_t)(calc & 0xFFFFu) != hcrc) return false;

        uint64_t add_sz = 0;
        if ((hflags & 0x8000u) || htype == 0x74) {
            if (hsize < 11) return false;
            add_sz = rd_u32le(h + 7);
        }

        if (!main_seen && htype != 0x73) return false;
        if (htype == 0x73) {
            if (main_seen || hsize < 13 || (hflags & 1)) return false;
            main_seen = true;
        }
        if (htype == 0x7B) {
            if (add_sz || (hflags & 1)) return false;
            complete = true;
            break;
        }
        if (htype == 0x74) {
            if (hsize < 32 || (hflags & 3)) return false;
            uint64_t pack_sz = rd_u32le(h + 7);
            uint64_t unp_sz  = rd_u32le(h + 11);
            uint32_t fcrc    = rd_u32le(h + 16);
            uint8_t  unp_ver = h[24];
            uint8_t  method  = h[25];
            uint16_t nlen    = rd_u16le(h + 26);
            size_t np = 32;
            if (hflags & 0x0100u) {
                if (np + 8 > hsize) return false;
                pack_sz |= (uint64_t)rd_u32le(h + np) << 32;
                unp_sz  |= (uint64_t)rd_u32le(h + np + 4) << 32;
                np += 8;
            }
            if (!nlen || np + nlen > hsize) return false;
            add_sz = pack_sz;

            /* Find actual ASCII/UTF-8 name length (before NUL if LHD_UNICODE 0x0200) */
            size_t real_nlen = 0;
            while (real_nlen < nlen && h[np + real_nlen] != 0) real_nlen++;

            rar_entry_t *e = rar_add_entry(r, &cap);
            if (!e) return false;
            e->name = (char *)malloc(real_nlen + 1);
            if (!e->name) return false;
            memcpy(e->name, h + np, real_nlen);
            e->name[real_nlen] = '\0';
            for (size_t k = 0; k < real_nlen; k++) if (e->name[k] == '\\') e->name[k] = '/';
            e->comp_size = pack_sz;
            e->unp_size = unp_sz;
            e->crc32 = fcrc;
            e->has_crc = true;
            e->method = (uint8_t)(method >= 0x30 ? method - 0x30 : method);
            e->unp_ver = unp_ver;
            e->is_dir = ((hflags & 0x00E0u) == 0x00E0u);
            e->is_solid = (hflags & 0x0010u) != 0;
            e->is_encrypted = (hflags & 0x0004u) != 0;
            e->dict_size = 0x400000u;
            e->data_offset = pos + hsize;
        }
        if (add_sz > in->len - pos - hsize) return false;
        pos += hsize + (size_t)add_sz;
    }

    return main_seen && complete;
}

static bool rar_open(rar_reader_t *r, const char *path) {
    memset(r, 0, sizeof(*r));
    rar4_init_dist_tables();
    if (!kram_input_open(&r->input, path)) {
        fprintf(stderr, "Error: cannot read RAR archive: %s\n", path);
        return false;
    }
    size_t scan = (r->input.len > 65536) ? 65536 : r->input.len;
    size_t view_len = (r->input.len > 65536 + 8) ? (65536 + 8) : r->input.len;
    const uint8_t *prefix = view_len >= 7 ? kram_input_view(&r->input, 0, view_len) : NULL;
    if (prefix) {
        for (size_t p = 0; p + 7 <= scan; p++) {
            if (p + 8 <= view_len && memcmp(prefix + p, RAR5_SIG, 8) == 0) {
                if (rar_parse_v5(r, p)) { r->ver = 5; return true; }
                break;
            }
            if (memcmp(prefix + p, RAR4_SIG, 7) == 0) {
                if (rar_parse_v4(r, p)) { r->ver = 4; return true; }
                break;
            }
        }
    }
    fprintf(stderr, "Error: invalid RAR archive: %s\n", path);
    rar_close(r);
    return false;
}

static bool rar_crc_matches(int ver, const rar_entry_t *e, uint32_t crc) {
    if (!e->has_crc || crc == e->crc32) return true;
    fprintf(stderr, "Error: RAR%d CRC32 mismatch on %s (got %08X, exp %08X)\n",
            ver, e->name, crc, e->crc32);
    return false;
}

static bool rar_copy_stored(kram_input_t *in, int ver, const rar_entry_t *e, const char *path) {
    if (e->comp_size != e->unp_size) return false;
    if (!e->has_crc && !path) {
        fprintf(stderr, "No supported checksum for %s\n", e->name);
        return false;
    }
    kram_output_t file = {0};
    if (path && !kram_output_open(&file, path)) return false;
    uint8_t buf[65536];
    uint32_t crc = 0;
    size_t pos = 0;
    while (pos < e->unp_size) {
        size_t n = (size_t)(e->unp_size - pos);
        if (n > sizeof(buf)) n = sizeof(buf);
        if (!kram_input_read(in, e->data_offset + pos, buf, n) ||
            (path && fwrite(buf, 1, n, file.fp) != n)) goto fail;
        if (e->has_crc) crc = kram_crc32_update(crc, buf, n);
        pos += n;
    }
    if (!rar_crc_matches(ver, e, crc)) goto fail;
    return !path || kram_output_finish(&file, 0, 0);
fail:
    if (path) kram_output_abort(&file);
    return false;
}

static bool rar_read_entry(kram_input_t *in, int ver, const rar_entry_t *e,
                           rar5_dec_state_t *st5, rar4_dec_state_t *st4,
                           const char *dir, kram_buf_t *preview) {
    char dst[KRAM_PATH_CAP];
    if (dir && !kram_safe_out_path(dir, e->name, dst, sizeof(dst))) return false;
    if (e->is_dir) return !dir || (kram_mkdirs_for_file(dst) && kram_mkdir(dst));
    if (e->is_encrypted) {
        fprintf(stderr, "Error: encrypted RAR entry unsupported: %s\n", e->name);
        return false;
    }
    if (e->method == 0 && !preview) {
        return rar_copy_stored(in, ver, e, dir ? dst : NULL);
    }
    if (!e->has_crc && !dir && !preview) {
        fprintf(stderr, "No supported checksum for %s\n", e->name);
        return false;
    }
    if (e->comp_size > SIZE_MAX || e->unp_size > SIZE_MAX) return false;

    kram_buf_t packed = {0}, out = {0};
    packed.len = packed.cap = (size_t)e->comp_size;
    packed.data = packed.len ? (uint8_t *)malloc(packed.len) : NULL;
    bool ok = !packed.len || (packed.data && kram_input_read(in, e->data_offset, packed.data, packed.len));

    if (ok && e->method == 0) {
        if (e->comp_size == e->unp_size) {
            out = packed;
            buf_init(&packed);
        } else {
            ok = false;
        }
    } else if (ok) {
        out.data = e->unp_size ? (uint8_t *)malloc((size_t)e->unp_size) : NULL;
        out.cap = (size_t)e->unp_size;
        if (e->unp_size && !out.data) {
            ok = false;
        } else if (ver == 5) {
            ok = rar5_decompress(st5, packed.data, packed.len, (size_t)e->unp_size,
                                 e->dict_size, e->is_solid, &out);
        } else if (ver == 4 && e->unp_ver == 29) {
            ok = rar4_decompress_v29(st4, packed.data, packed.len, (size_t)e->unp_size,
                                     e->is_solid, &out);
        } else {
            fprintf(stderr, "Error: unsupported RAR%d version %u method %u on %s\n",
                    ver, e->unp_ver, e->method, e->name);
            ok = false;
        }
    }
    buf_free(&packed);

    if (ok && out.len != e->unp_size) ok = false;
    if (ok && e->has_crc) ok = rar_crc_matches(ver, e, kram_crc32(out.data, out.len));
    if (ok && dir) ok = kram_write_file(dst, out.data, out.len);
    if (ok && preview) *preview = out;
    else buf_free(&out);
    return ok;
}

typedef struct {
    kram_input_t *input;
    int ver;
    const rar_entry_t *entries;
    const char *out_dir;
    bool *ok;
} rar_unpack_ctx_t;

static void par_rar_unpack(size_t i, void *arg) {
    rar_unpack_ctx_t *ctx = (rar_unpack_ctx_t *)arg;
    rar5_dec_state_t st5 = {0};
    rar4_dec_state_t st4 = {0};
    ctx->ok[i] = rar_read_entry(ctx->input, ctx->ver, &ctx->entries[i],
                                &st5, &st4, ctx->out_dir, NULL);
    free(st5.win);
    free(st4.win);
}

bool rar_arc_unpack(const char *archive_path, const char *output_dir_or_null,
                    kram_unpack_stats_t *stats, bool quiet) {
    double t0 = kram_now_sec();
    rar_reader_t r;
    if (!rar_open(&r, archive_path)) return false;
    kram_input_prefetch(&r.input, r.count);

    bool has_solid = false;
    for (size_t i = 0; i < r.count; i++) {
        if (r.entries[i].is_solid) { has_solid = true; break; }
    }

    size_t files_total = 0, files_ok = 0;
    uint64_t total_raw = 0;
    bool all_ok = true;

    if (has_solid) {
        rar5_dec_state_t st5 = {0};
        rar4_dec_state_t st4 = {0};
        for (size_t i = 0; i < r.count; i++) {
            const rar_entry_t *e = &r.entries[i];
            bool ok = rar_read_entry(&r.input, r.ver, e, &st5, &st4, output_dir_or_null, NULL);
            if (!ok) all_ok = false;
            if (!e->is_dir) {
                files_total++;
                total_raw += e->unp_size;
                if (ok) files_ok++;
            }
        }
        free(st5.win);
        free(st4.win);
    } else {
        bool *ok = r.count ? (bool *)calloc(r.count, sizeof(*ok)) : NULL;
        if (r.count && !ok) { rar_close(&r); return false; }

        /* Non-solid entries can decode in memory-budgeted parallel batches. */
        const uint64_t budget = kram_format_budget(192);
        for (size_t first = 0; first < r.count; ) {
            size_t end = first;
            uint64_t bytes = 0;
            while (end < r.count) {
                const rar_entry_t *e = &r.entries[end];
                uint64_t win = e->method ? (uint64_t)(r.ver == 5 ? e->dict_size : 0x400000u) : 0;
                uint64_t cost = e->method ? (e->comp_size + e->unp_size + win) : 0;
                if (end != first && (bytes >= budget || cost > budget - bytes)) break;
                bytes += cost;
                end++;
            }
            rar_unpack_ctx_t ctx = { &r.input, r.ver, r.entries + first, output_dir_or_null, ok + first };
            kram_parallel_for(end - first, 24, par_rar_unpack, &ctx);
            first = end;
        }
        for (size_t i = 0; i < r.count; i++) {
            if (!ok[i]) all_ok = false;
            if (!r.entries[i].is_dir) {
                files_total++;
                total_raw += r.entries[i].unp_size;
                if (ok[i]) files_ok++;
            }
        }
        free(ok);
    }

    int ver = r.ver;
    rar_close(&r);

    double elapsed = kram_now_sec() - t0;
    if (stats) {
        stats->file_count = files_total;
        stats->verified_ok = files_ok;
        stats->total_raw_bytes = total_raw;
        stats->elapsed_sec = elapsed;
    }
    if (!quiet) {
        double mb = (double)total_raw / 1048576.0;
        printf("%s RAR%d %zu/%zu files (%.2f MB) in %.2fs (%.1f MB/s)\n",
               output_dir_or_null ? "Unpacked" : "Verified",
               ver, files_ok, files_total, mb, elapsed, elapsed > 0 ? mb / elapsed : 0.0);
    }
    return all_ok;
}

bool rar_arc_info(const char *archive_path) {
    rar_reader_t r;
    if (!rar_open(&r, archive_path)) return false;
    uint64_t total_raw = 0;
    size_t files = 0;
    for (size_t i = 0; i < r.count; i++) {
        if (!r.entries[i].is_dir) { files++; total_raw += r.entries[i].unp_size; }
    }
    printf("RAR%d Archive: %s (%zu files, %.2f MB raw -> %.2f MB archive, %.2f%%)\n",
           r.ver, archive_path, files, (double)total_raw / 1048576.0, (double)r.input.len / 1048576.0,
           total_raw ? 100.0 * (double)r.input.len / (double)total_raw : 0.0);
    printf("  %-8s %12s %12s %8s %8s  %s\n", "Method", "Raw Bytes", "Comp Bytes", "Ratio", "CRC32", "Name");
    for (size_t i = 0; i < r.count; i++) {
        const rar_entry_t *e = &r.entries[i];
        if (!e->is_dir) {
            char mbuf[16];
            if (e->method == 0) strcpy(mbuf, "Store");
            else snprintf(mbuf, sizeof(mbuf), "M%u-LZSS", e->method);
            printf("  %-8s %12llu %12llu %7.2f%% %08X  %s\n",
                   mbuf, (unsigned long long)e->unp_size, (unsigned long long)e->comp_size,
                   e->unp_size ? 100.0 * (double)e->comp_size / (double)e->unp_size : 0.0,
                   e->crc32, e->name);
        }
    }
    rar_close(&r);
    return true;
}

bool rar_arc_list(const char *archive_path, kram_arc_listing_t *out) {
    memset(out, 0, sizeof(*out));
    rar_reader_t r;
    if (!rar_open(&r, archive_path)) return false;

    out->fmt = ARC_FMT_RAR;
    snprintf(out->format_detail, sizeof(out->format_detail), "RAR%d", r.ver);
    out->archive_bytes = r.input.len;
    out->n_entries = r.count;
    if (r.count > 0) {
        out->entries = (kram_list_entry_t *)calloc(r.count, sizeof(kram_list_entry_t));
        if (!out->entries) { rar_close(&r); return false; }
        for (size_t i = 0; i < r.count; i++) {
            out->entries[i].path = r.entries[i].name; /* transfer ownership */
            r.entries[i].name = NULL;
            out->entries[i].raw_size = r.entries[i].unp_size;
            out->entries[i].packed_size = r.entries[i].comp_size;
            out->entries[i].checksum = r.entries[i].crc32;
            out->entries[i].is_dir = r.entries[i].is_dir;
            if (r.entries[i].method == 0) snprintf(out->entries[i].method, sizeof(out->entries[i].method), "Store");
            else snprintf(out->entries[i].method, sizeof(out->entries[i].method), "M%u-LZSS", r.entries[i].method);
            if (!r.entries[i].is_dir) out->total_raw_bytes += r.entries[i].unp_size;
        }
    }
    rar_close(&r);
    return true;
}

bool rar_arc_extract_one(const char *archive_path, const char *entry_path, kram_buf_t *out) {
    buf_init(out);
    if (!entry_path) return false;
    rar_reader_t r;
    if (!rar_open(&r, archive_path)) return false;

    size_t target = r.count;
    for (size_t i = 0; i < r.count; i++) {
        if (!r.entries[i].is_dir && _stricmp(r.entries[i].name, entry_path) == 0) {
            target = i;
            break;
        }
    }
    if (target == r.count) { rar_close(&r); return false; }

    /* For solid targets, rewind to the non-solid entry starting the chain. */
    size_t start = target;
    while (start > 0 && (r.entries[start].is_dir || r.entries[start].is_solid)) start--;

    rar5_dec_state_t st5 = {0};
    rar4_dec_state_t st4 = {0};
    bool ok = false;
    for (size_t i = start; i <= target; i++) {
        const rar_entry_t *e = &r.entries[i];
        if (e->is_dir) continue;
        if (e->unp_size > 256u * 1024 * 1024) { ok = false; break; }
        kram_buf_t tmp = {0};
        ok = rar_read_entry(&r.input, r.ver, e, &st5, &st4, NULL, &tmp);
        if (i == target) {
            if (ok) *out = tmp;
            else buf_free(&tmp);
            break;
        }
        buf_free(&tmp);
        if (!ok) break;
    }

    free(st5.win);
    free(st4.win);
    rar_close(&r);
    if (!ok) buf_free(out);
    return ok;
}
