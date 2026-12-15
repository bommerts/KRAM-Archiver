#include "kram.h"

/* ============================================================================
 * KRAM Pure C 100% Bit-Exact Baseline JPEG (SOF0) DCT-Domain rANS Re-coder
 *
 * Parses JPEG markers, decodes exact Huffman-coded 8x8 quantized DCT blocks,
 * re-codes them in DCT domain using:
 *   - 2D predicted DC residuals via bit-level rANS (`rans_encode_i64_col`)
 *   - Per-component block `last_nz` (EOB position) via Order-1 rANS
 *   - Context-adaptive multi-band AC magnitude buckets (`(band, prev_nz_ctx)`)
 *     via Order-1 rANS + tightly packed sign & extra bits
 * Self-verifies 100% byte-for-byte Huffman scan reproduction during encode!
 * ============================================================================ */

typedef struct {
    bool valid;
    uint8_t bits[17];      /* count of codes of length 1..16 */
    uint8_t vals[256];
    int total_syms;
    /* Encode LUT */
    uint16_t enc_code[256];
    uint8_t  enc_len[256];
    /* Decode tables */
    int32_t maxcode[18];
    int32_t valoffset[18];
    int16_t fast_sym[256]; /* 8-bit fast peek LUT: >=0 sym, <0 slow path */
    uint8_t fast_len[256];
} jpg_huff_t;

static bool jpg_huff_build(jpg_huff_t *h) {
    memset(h->enc_len, 0, sizeof(h->enc_len));
    for (int i = 0; i < 256; i++) h->fast_sym[i] = -1;

    uint32_t code = 0;
    int idx = 0;
    for (int len = 1; len <= 16; len++) {
        /* Reject an oversubscribed tree before filling either lookup table. */
        if (code + h->bits[len] > (1u << len) || idx + h->bits[len] > 256) return false;
        if (h->bits[len] == 0) {
            h->maxcode[len] = -1;
        } else {
            h->valoffset[len] = idx - (int32_t)code;
            for (int k = 0; k < h->bits[len]; k++) {
                uint8_t sym = h->vals[idx++];
                h->enc_code[sym] = (uint16_t)code;
                h->enc_len[sym] = (uint8_t)len;
                if (len <= 8) {
                    int shift = 8 - len;
                    uint32_t base = code << shift;
                    uint32_t rep = 1u << shift;
                    for (uint32_t r = 0; r < rep; r++) {
                        h->fast_sym[base + r] = sym;
                        h->fast_len[base + r] = (uint8_t)len;
                    }
                }
                code++;
            }
            h->maxcode[len] = (int32_t)(code - 1);
        }
        code <<= 1;
    }
    h->total_syms = idx;
    h->valid = (idx > 0 && idx <= 256);
    return h->valid;
}

typedef struct {
    const uint8_t *data;
    size_t len;
    size_t pos;
    uint32_t bitbuf;
    int bitcnt;
    bool hit_marker;
    uint8_t marker_byte;
} jpg_br_t;

static void jpg_br_init(jpg_br_t *r, const uint8_t *d, size_t l, size_t start) {
    r->data = d; r->len = l; r->pos = start;
    r->bitbuf = 0; r->bitcnt = 0;
    r->hit_marker = false; r->marker_byte = 0;
}

static inline void jpg_br_fill(jpg_br_t *r) {
    while (r->bitcnt <= 24) {
        if (r->pos >= r->len) {
            r->bitbuf = (r->bitbuf << 8) | 0xFFu;
            r->bitcnt += 8;
            break;
        }
        uint8_t b = r->data[r->pos++];
        if (b == 0xFF) {
            if (r->pos < r->len && r->data[r->pos] == 0x00) {
                r->pos++; /* stuffed FF 00 -> literal 0xFF */
            } else {
                /* Hit actual JPEG marker (e.g. RSTn or EOI) - rewind before FF! */
                r->pos--;
                r->hit_marker = true;
                r->marker_byte = (r->pos + 1 < r->len) ? r->data[r->pos + 1] : 0;
                break;
            }
        }
        r->bitbuf = (r->bitbuf << 8) | b;
        r->bitcnt += 8;
    }
}

static inline int jpg_br_huff(jpg_br_t *r, const jpg_huff_t *h) {
    if (r->bitcnt < 16 && !r->hit_marker) jpg_br_fill(r);
    if (r->bitcnt >= 8) {
        uint8_t peek = (uint8_t)((r->bitbuf >> (r->bitcnt - 8)) & 0xFF);
        int16_t s = h->fast_sym[peek];
        if (s >= 0) {
            r->bitcnt -= h->fast_len[peek];
            return s;
        }
    }
    int32_t code = 0;
    for (int len = 1; len <= 16; len++) {
        if (r->bitcnt == 0) {
            if (r->hit_marker) return -1;
            jpg_br_fill(r);
            if (r->bitcnt == 0) return -1;
        }
        r->bitcnt--;
        code = (code << 1) | (int32_t)((r->bitbuf >> r->bitcnt) & 1u);
        if (code <= h->maxcode[len]) {
            int idx = code + h->valoffset[len];
            if (idx < 0 || idx >= h->total_syms) return -1;
            return h->vals[idx];
        }
    }
    return -1;
}

static inline int jpg_br_bits(jpg_br_t *r, int n) {
    if (n == 0) return 0;
    if (r->bitcnt < n && !r->hit_marker) jpg_br_fill(r);
    if (r->bitcnt < n) return -1;
    r->bitcnt -= n;
    return (int)((r->bitbuf >> r->bitcnt) & ((1u << n) - 1u));
}

static inline int jpg_extend(int v, int s) {
    int vt = 1 << (s - 1);
    if (v < vt) return v - ((1 << s) - 1);
    return v;
}

typedef struct {
    kram_buf_t *buf;
    uint32_t bitbuf;
    int bitcnt;
} jpg_bw_t;

static inline void jpg_bw_init(jpg_bw_t *w, kram_buf_t *b) { w->buf = b; w->bitbuf = 0; w->bitcnt = 0; }

static inline void jpg_bw_put(jpg_bw_t *w, uint32_t bits, int n) {
    if (n <= 0) return;
    w->bitbuf = (w->bitbuf << n) | (bits & ((1u << n) - 1u));
    w->bitcnt += n;
    while (w->bitcnt >= 8) {
        w->bitcnt -= 8;
        uint8_t byte = (uint8_t)((w->bitbuf >> w->bitcnt) & 0xFF);
        buf_push(w->buf, byte);
        if (byte == 0xFF) buf_push(w->buf, 0x00);
    }
}

static inline void jpg_bw_align(jpg_bw_t *w, uint8_t pad_bits) {
    if (w->bitcnt > 0) {
        int need = 8 - w->bitcnt;
        jpg_bw_put(w, pad_bits, need);
    }
}

static inline int jpg_val_bits(int v, uint32_t *out_bits) {
    if (v == 0) { *out_bits = 0; return 0; }
    int av = v < 0 ? -v : v;
    unsigned msb = kram_bsr32((uint32_t)av);
    int s = (int)msb + 1;
    *out_bits = (v > 0) ? (uint32_t)v : (uint32_t)(v + ((1 << s) - 1));
    return s;
}

typedef struct {
    uint8_t id;
    uint8_t hs, vs;
    uint8_t td, ta;
    size_t width_blocks, count, first;
} jpg_comp_t;

typedef struct {
    uint16_t width, height;
    uint8_t ncomp;
    jpg_comp_t comp[4];
    uint16_t dri;
    jpg_huff_t dc_huff[4];
    jpg_huff_t ac_huff[4];
    size_t scan_start;
    size_t mcu_cols, mcu_total, total_blocks;
} jpg_hdr_t;

/* DC samples are stored in raster order within each component. The scan
 * interleaves components, each with up to four blocks per MCU. */
static bool jpg_layout(jpg_hdr_t *hdr) {
    size_t max_h = 1, max_v = 1;
    for (int c = 0; c < hdr->ncomp; c++) {
        if (hdr->comp[c].hs > max_h) max_h = hdr->comp[c].hs;
        if (hdr->comp[c].vs > max_v) max_v = hdr->comp[c].vs;
    }
    hdr->mcu_cols = (hdr->width + max_h * 8 - 1) / (max_h * 8);
    hdr->mcu_total = hdr->mcu_cols * ((hdr->height + max_v * 8 - 1) / (max_v * 8));
    for (int c = 0; c < hdr->ncomp; c++) {
        jpg_comp_t *p = &hdr->comp[c];
        p->width_blocks = hdr->mcu_cols * p->hs;
        p->count = hdr->mcu_total * p->hs * p->vs;
        p->first = hdr->total_blocks;
        hdr->total_blocks += p->count;
    }
    return hdr->total_blocks != 0;
}

static bool jpg_parse_headers(const uint8_t *data, size_t len, jpg_hdr_t *hdr) {
    memset(hdr, 0, sizeof(*hdr));
    if (len < 64 || data[0] != 0xFF || data[1] != 0xD8) return false;
    size_t pos = 2;
    bool have_sof0 = false;

    while (pos + 2 <= len) {
        if (data[pos] != 0xFF) return false;
        while (pos < len && data[pos] == 0xFF) pos++;
        if (pos >= len) return false;
        uint8_t m = data[pos++];
        if (m == 0xD9 || m == 0x00) return false;
        if (m == 0x01 || (m >= 0xD0 && m <= 0xD7)) continue;

        if (pos + 2 > len) return false;
        uint16_t seg_len = (uint16_t)((data[pos] << 8) | data[pos + 1]);
        if (seg_len < 2 || pos + seg_len > len) return false;
        const uint8_t *seg = data + pos + 2;
        size_t slen = seg_len - 2;
        pos += seg_len;

        if (m == 0xC0) { /* SOF0: Baseline DCT */
            if (slen < 6) return false;
            if (seg[0] != 8) return false; /* 8-bit only */
            hdr->height = (uint16_t)((seg[1] << 8) | seg[2]);
            hdr->width  = (uint16_t)((seg[3] << 8) | seg[4]);
            hdr->ncomp  = seg[5];
            if (hdr->ncomp != 1 && hdr->ncomp != 3) return false;
            if (slen < (size_t)6 + hdr->ncomp * 3) return false;
            for (int c = 0; c < hdr->ncomp; c++) {
                hdr->comp[c].id = seg[6 + c * 3];
                hdr->comp[c].hs = seg[6 + c * 3 + 1] >> 4;
                hdr->comp[c].vs = seg[6 + c * 3 + 1] & 0x0F;
                if (hdr->comp[c].hs == 0 || hdr->comp[c].vs == 0 ||
                    hdr->comp[c].hs > 2 || hdr->comp[c].vs > 2) return false;
            }
            have_sof0 = true;
        } else if (m == 0xC1 || m == 0xC2 || m == 0xC3) {
            return false; /* progressive / lossless / extended not baseline */
        } else if (m == 0xDD) { /* DRI */
            if (slen >= 2) hdr->dri = (uint16_t)((seg[0] << 8) | seg[1]);
        } else if (m == 0xC4) { /* DHT */
            size_t p = 0;
            while (p < slen) {
                if (p + 17 > slen) return false;
                uint8_t tc_th = seg[p++];
                int tc = tc_th >> 4;
                int th = tc_th & 0x0F;
                if (tc > 1 || th > 3) return false;
                jpg_huff_t *ht = (tc == 0) ? &hdr->dc_huff[th] : &hdr->ac_huff[th];
                memset(ht, 0, sizeof(*ht));
                int tot = 0;
                for (int i = 1; i <= 16; i++) {
                    ht->bits[i] = seg[p++];
                    tot += ht->bits[i];
                }
                if (tot > 256 || p + (size_t)tot > slen) return false;
                memcpy(ht->vals, seg + p, (size_t)tot);
                p += (size_t)tot;
                if (!jpg_huff_build(ht)) return false;
            }
        } else if (m == 0xDA) { /* SOS */
            if (!have_sof0 || slen < 1) return false;
            uint8_t ns = seg[0];
            if (ns != hdr->ncomp || slen != (size_t)(4 + ns * 2)) return false;
            for (int c = 0; c < ns; c++) {
                uint8_t cid = seg[1 + c * 2];
                uint8_t tda = seg[1 + c * 2 + 1];
                if (cid != hdr->comp[c].id) return false; /* standard component order */
                hdr->comp[c].td = tda >> 4;
                hdr->comp[c].ta = tda & 0x0F;
                if (hdr->comp[c].td > 3 || hdr->comp[c].ta > 3) return false;
                if (!hdr->dc_huff[hdr->comp[c].td].valid || !hdr->ac_huff[hdr->comp[c].ta].valid)
                    return false;
            }
            /* Baseline scan parameters: Ss=0, Se=63, Ah/Al=0 */
            if (seg[1 + ns * 2] != 0 || seg[2 + ns * 2] != 63 || seg[3 + ns * 2] != 0) return false;
            hdr->scan_start = pos;
            return jpg_layout(hdr);
        }
    }
    return false;
}

static size_t jpg_dc_index(const jpg_hdr_t *hdr, const jpg_comp_t *p, size_t mcu, int sb) {
    if (p->hs == 1 && p->vs == 1) return p->first + mcu;
    size_t y = (mcu / hdr->mcu_cols) * p->vs + sb / p->hs;
    size_t x = (mcu % hdr->mcu_cols) * p->hs + sb % p->hs;
    return p->first + y * p->width_blocks + x;
}

/* Convert DC samples to residuals in reverse so each predictor still sees
 * the original left and top neighbors. Decoding visits them in forward order. */
static bool jpg_predict_dc(const jpg_hdr_t *hdr, int64_t *dc, bool inverse) {
    for (int c = 0; c < hdr->ncomp; c++) {
        const jpg_comp_t *p = &hdr->comp[c];
        int64_t *plane = dc + p->first;
        size_t width = p->width_blocks;
        for (size_t n = 0; n < p->count; n++) {
            size_t i = inverse ? n : p->count - 1 - n;
            int pred = 0;
            if (i < width) {
                if (i) pred = (int)plane[i - 1];
            } else if (i % width == 0) {
                pred = (int)plane[i - width];
            } else {
                int left = (int)plane[i - 1], top = (int)plane[i - width];
                int lo = left < top ? left : top, hi = left > top ? left : top;
                int grad = left + top - (int)plane[i - width - 1];
                pred = grad < lo ? lo : (grad > hi ? hi : grad);
            }
            if (inverse && (plane[i] < INT16_MIN - pred || plane[i] > INT16_MAX - pred))
                return false;
            plane[i] += inverse ? pred : -pred;
        }
    }
    return true;
}

static bool jpg_read_block(jpg_br_t *br, const jpg_hdr_t *hdr, const jpg_comp_t *p,
                           int *diff, int16_t ac[64], int *last) {
    int ds = jpg_br_huff(br, &hdr->dc_huff[p->td]);
    if (ds < 0 || ds > 11) return false;
    int bits = jpg_br_bits(br, ds);
    if (bits < 0) return false;
    *diff = ds ? jpg_extend(bits, ds) : 0;
    *last = 0;
    for (int k = 1; k < 64; ) {
        int rs = jpg_br_huff(br, &hdr->ac_huff[p->ta]);
        if (rs < 0) return false;
        if (rs == 0) break;
        if (rs == 0xF0) { k += 16; continue; }
        k += rs >> 4;
        int s = rs & 15;
        if (!s || s > 10 || k >= 64) return false;
        int ab = jpg_br_bits(br, s);
        if (ab < 0) return false;
        *last = k;
        ac[k++] = (int16_t)jpg_extend(ab, s);
    }
    return true;
}

static bool jpg_write_block(jpg_bw_t *bw, const jpg_hdr_t *hdr, const jpg_comp_t *p,
                            int diff, const int16_t ac[64], int last) {
    const jpg_huff_t *dch = &hdr->dc_huff[p->td], *ach = &hdr->ac_huff[p->ta];
    uint32_t bits;
    int ds = jpg_val_bits(diff, &bits);
    if (ds > 11 || !dch->enc_len[ds]) return false;
    jpg_bw_put(bw, dch->enc_code[ds], dch->enc_len[ds]);
    jpg_bw_put(bw, bits, ds);
    int run = 0;
    for (int k = 1; k <= last; k++) {
        if (!ac[k]) { run++; continue; }
        while (run >= 16) {
            if (!ach->enc_len[0xF0]) return false;
            jpg_bw_put(bw, ach->enc_code[0xF0], ach->enc_len[0xF0]);
            run -= 16;
        }
        int s = jpg_val_bits(ac[k], &bits);
        int rs = (run << 4) | s;
        if (s > 10 || !ach->enc_len[rs]) return false;
        jpg_bw_put(bw, ach->enc_code[rs], ach->enc_len[rs]);
        jpg_bw_put(bw, bits, s);
        run = 0;
    }
    if (last < 63 || run) {
        if (!ach->enc_len[0]) return false;
        jpg_bw_put(bw, ach->enc_code[0], ach->enc_len[0]);
    }
    return true;
}

static void jpg_restart(jpg_bw_t *bw, uint8_t pad, size_t number, int prev_dc[4]) {
    jpg_bw_align(bw, pad);
    buf_push(bw->buf, 0xFF);
    buf_push(bw->buf, (uint8_t)(0xD0 + (number & 7)));
    memset(prev_dc, 0, 4 * sizeof(*prev_dc));
}

/* Map |AC| to a token (0..15 literal, 16..21 exponent) plus any remaining bits. */
static inline uint8_t ac_mag_tok(int av, uint32_t *extra, int *nb) {
    if (av < 16) { *extra = 0; *nb = 0; return (uint8_t)av; }
    unsigned msb = kram_bsr32((uint32_t)av);
    *nb = (int)msb;
    *extra = (uint32_t)av & ((1u << msb) - 1u);
    return (uint8_t)(16 + (msb - 4));
}

static inline int ac_extra_bits(uint8_t tok) {
    return tok >= 16 ? 4 + (tok - 16) : 0;
}

/* Frequency band by zigzag position. */
static const uint8_t ac_freq_band[64] = {
     0,  0,  1,  2,  3,  3,  4,  4,  4,  5,  5,  5,  5,  6,  6,  6,
     6,  6,  7,  7,  7,  7,  7,  7,  7,  8,  8,  8,  8,  8,  8,  8,
     8,  8,  9,  9,  9,  9,  9,  9,  9,  9,  9,  9,  9, 10, 10, 10,
    10, 10, 10, 10, 10, 10, 10, 11, 11, 11, 11, 11, 11, 11, 11, 11
};

/* Bit writer/reader for sign + AC extra bits */
typedef struct { kram_buf_t b; uint64_t acc; int bits; } jraw_w_t;
static inline void jrw_put(jraw_w_t *w, uint32_t v, int n) {
    if (n <= 0) return;
    w->acc |= ((uint64_t)v & ((1ULL << n) - 1ULL)) << w->bits;
    w->bits += n;
    while (w->bits >= 8) {
        buf_push(&w->b, (uint8_t)(w->acc & 0xFF));
        w->acc >>= 8;
        w->bits -= 8;
    }
}
static inline void jrw_flush(jraw_w_t *w) {
    if (w->bits > 0) { buf_push(&w->b, (uint8_t)(w->acc & 0xFF)); w->acc = 0; w->bits = 0; }
}

typedef struct { const uint8_t *d; size_t l, p; uint64_t acc; int bits; } jraw_r_t;
static inline uint32_t jrr_get(jraw_r_t *r, int n) {
    if (n <= 0) return 0;
    while (r->bits < n && r->p < r->l) {
        r->acc |= ((uint64_t)r->d[r->p++]) << r->bits;
        r->bits += 8;
    }
    uint32_t v = (uint32_t)(r->acc & ((1ULL << n) - 1ULL));
    r->acc >>= n;
    r->bits -= n;
    return v;
}

/* Keep the smaller AC representation, preferring order-0 on a tie. */
static bool jpg_pack_band(const kram_buf_t *band, kram_buf_t *payload) {
    if (!band->len) {
        buf_write_uvarint(payload, 0);
        return true;
    }
    kram_buf_t o0 = {0}, o1 = {0};
    bool ok = rans_compress_o0(band->data, band->len, &o0) &&
              rans_compress_o1(band->data, band->len, &o1);
    if (ok) {
        const kram_buf_t *best = o1.len < o0.len ? &o1 : &o0;
        buf_write_uvarint(payload, 1 + best->len);
        buf_push(payload, best == &o1);
        buf_append(payload, best->data, best->len);
    }
    buf_free(&o0);
    buf_free(&o1);
    return ok;
}

bool tx_jpeg_forward(const uint8_t *data, size_t len, kram_tx_out_t *out) {
    jpg_hdr_t hdr;
    if (!jpg_parse_headers(data, len, &hdr) || hdr.total_blocks > 4000000) return false;

    bool ok = false;
    kram_buf_t pads = {0}, verify = {0}, payload = {0}, tmp = {0};
    kram_buf_t ac_bands[3][12] = {0};
    jraw_w_t raw[3] = {0};
    int64_t *dc = malloc(hdr.total_blocks * sizeof(*dc));
    uint8_t *eob = malloc(hdr.total_blocks);
    if (!dc || !eob) goto done;

    jpg_br_t br;
    jpg_bw_t bw;
    jpg_br_init(&br, data, len, hdr.scan_start);
    jpg_bw_init(&bw, &verify);
    size_t checked = hdr.scan_start;
    int prev_dc[4] = {0};

    /* Verify the scan in small batches. Only one 8x8 coefficient block
     * is needed while collecting each component's tokens. */
    for (size_t mcu = 0; mcu < hdr.mcu_total; mcu++) {
        if (hdr.dri && mcu && mcu % hdr.dri == 0) {
            if (br.bitcnt > 7 || br.pos + 2 > len || data[br.pos] != 0xFF ||
                (data[br.pos + 1] & 0xF8) != 0xD0) goto done;
            uint8_t pad = br.bitcnt ? (uint8_t)(br.bitbuf & ((1u << br.bitcnt) - 1u)) : 0xFF;
            jpg_restart(&bw, pad, pads.len, prev_dc);
            buf_push(&pads, pad);
            jpg_br_init(&br, data, len, br.pos + 2);
        }
        for (int c = 0; c < hdr.ncomp; c++) {
            const jpg_comp_t *p = &hdr.comp[c];
            int nsub = p->hs * p->vs;
            for (int sb = 0; sb < nsub; sb++) {
                int16_t ac[64] = {0};
                int diff, last;
                if (!jpg_read_block(&br, &hdr, p, &diff, ac, &last) ||
                    !jpg_write_block(&bw, &hdr, p, diff, ac, last)) goto done;
                prev_dc[c] += diff;
                if (prev_dc[c] < INT16_MIN || prev_dc[c] > INT16_MAX) goto done;
                dc[jpg_dc_index(&hdr, p, mcu, sb)] = prev_dc[c];
                eob[p->first + mcu * nsub + sb] = (uint8_t)last;
                for (int k = 1; k <= last; k++) {
                    int v = ac[k], nb;
                    uint32_t extra;
                    uint8_t tok = ac_mag_tok(v < 0 ? -v : v, &extra, &nb);
                    buf_push(&ac_bands[c][ac_freq_band[k]], tok);
                    if (v) jrw_put(&raw[c], (extra << 1) | (v < 0), nb + 1);
                }
            }
        }
        if (verify.len >= 4096) {
            if (verify.len > len - checked || memcmp(verify.data, data + checked, verify.len)) goto done;
            checked += verify.len;
            verify.len = 0;
        }
    }

    int extra_bytes = br.bitcnt / 8, rem = br.bitcnt % 8;
    uint8_t pad = rem ? (uint8_t)((br.bitbuf >> (extra_bytes * 8)) & ((1u << rem) - 1u)) : 0xFF;
    buf_push(&pads, pad);
    jpg_bw_align(&bw, pad);
    if (verify.len > len - checked || memcmp(verify.data, data + checked, verify.len)) goto done;
    size_t scan_end = checked + verify.len;
    if (scan_end < len && (scan_end + 1 == len || data[scan_end] != 0xFF || !data[scan_end + 1]))
        goto done;
    size_t scan_size = scan_end - hdr.scan_start;
    buf_init_cap(&payload, scan_size);

    if (!jpg_predict_dc(&hdr, dc, false) ||
        !rans_encode_i64_col(dc, hdr.total_blocks, &tmp)) goto done;
    free(dc);
    dc = NULL;
    buf_write_uvarint(&payload, tmp.len);
    buf_append(&payload, tmp.data, tmp.len);

    /* EOB and AC records contain luma, then the two chroma planes joined
     * in component order. Their sign and magnitude bits share one stream. */
    for (int g = 0; g < 2; g++) {
        size_t start = g ? hdr.comp[0].count : 0;
        size_t count = g ? hdr.total_blocks - start : hdr.comp[0].count;
        tmp.len = 0;
        if (count && !rans_compress_o1(eob + start, count, &tmp)) goto done;
        buf_write_uvarint(&payload, tmp.len);
        buf_append(&payload, tmp.data, tmp.len);
    }
    for (int g = 0; g < 2; g++) {
        for (int b = 0; b < 12; b++) {
            if (g && ac_bands[2][b].len) {
                buf_append(&ac_bands[1][b], ac_bands[2][b].data, ac_bands[2][b].len);
                buf_free(&ac_bands[2][b]);
            }
            if (!jpg_pack_band(&ac_bands[g][b], &payload)) goto done;
            buf_free(&ac_bands[g][b]);
        }
    }
    for (int c = 1; c < hdr.ncomp; c++) {
        for (size_t i = 0; i < raw[c].b.len; i++) jrw_put(&raw[0], raw[c].b.data[i], 8);
        jrw_put(&raw[0], (uint32_t)raw[c].acc, raw[c].bits);
    }
    jrw_flush(&raw[0]);
    buf_write_uvarint(&payload, raw[0].b.len);
    buf_append(&payload, raw[0].b.data, raw[0].b.len);
    if (payload.len + 32 >= scan_size) goto done;

    kram_buf_t skel;
    buf_init_cap(&skel, len - scan_size);
    buf_append(&skel, data, hdr.scan_start);
    buf_append(&skel, data + scan_end, len - scan_end);
    tx_out_init(out, TX_JPEG_DCT);
    buf_write_uvarint(&out->meta, hdr.scan_start);
    buf_write_uvarint(&out->meta, len - scan_end);
    buf_write_uvarint(&out->meta, pads.len);
    buf_append(&out->meta, pads.data, pads.len);
    tx_out_add_stream(out, SCLASS_SKELETON, &skel);
    tx_out_add_stream(out, SCLASS_JPEG_CODED, &payload);
    ok = true;

done:
    free(eob);
    free(dc);
    buf_free(&pads);
    buf_free(&verify);
    buf_free(&tmp);
    buf_free(&payload);
    for (int c = 0; c < 3; c++) {
        buf_free(&raw[c].b);
        for (int b = 0; b < 12; b++) buf_free(&ac_bands[c][b]);
    }
    return ok;
}

typedef struct {
    const uint8_t *eob;
    const uint8_t *band[12];
    size_t count[12];
    jraw_r_t raw;
} jpg_plane_reader_t;

/* A block with EOB k contributes one token for every position from 1 to k.
 * Count them before decoding so each component can read its own band's
 * slice directly while the JPEG scan interleaves the components. */
static bool jpg_count_tokens(jpg_plane_reader_t *plane, size_t blocks) {
    size_t hist[64] = {0};
    for (size_t i = 0; i < blocks; i++) {
        uint8_t last = plane->eob[i];
        if (last >= 64) return false;
        hist[last]++;
    }
    size_t active = 0;
    for (int k = 63; k >= 1; k--) {
        active += hist[k];
        plane->count[ac_freq_band[k]] += active;
    }
    return true;
}

static bool jpg_write_scan(const jpg_hdr_t *hdr, const int64_t *dc, jpg_plane_reader_t *planes,
                           const uint8_t *pads, size_t n_pads, kram_buf_t *out) {
    jpg_bw_t bw;
    jpg_bw_init(&bw, out);
    int prev_dc[4] = {0};
    size_t rst = 0;
    for (size_t mcu = 0; mcu < hdr->mcu_total; mcu++) {
        if (hdr->dri && mcu && mcu % hdr->dri == 0) {
            jpg_restart(&bw, rst < n_pads ? pads[rst] : 0xFF, rst, prev_dc);
            rst++;
        }
        for (int c = 0; c < hdr->ncomp; c++) {
            const jpg_comp_t *p = &hdr->comp[c];
            jpg_plane_reader_t *src = &planes[c];
            for (int sb = 0; sb < p->hs * p->vs; sb++) {
                int value = (int)dc[jpg_dc_index(hdr, p, mcu, sb)];
                int16_t ac[64];
                int last = *src->eob++;
                for (int k = 1; k <= last; k++) {
                    uint8_t tok = *src->band[ac_freq_band[k]]++;
                    int mag = tok;
                    if (tok) {
                        int nb = ac_extra_bits(tok);
                        uint32_t bits = jrr_get(&src->raw, nb + 1);
                        if (nb) mag = (1 << nb) | (int)(bits >> 1);
                        if (bits & 1) mag = -mag;
                    }
                    ac[k] = (int16_t)mag;
                }
                if (!jpg_write_block(&bw, hdr, p, value - prev_dc[c], ac, last)) return false;
                prev_dc[c] = value;
            }
        }
    }
    jpg_bw_align(&bw, rst < n_pads ? pads[rst] : 0xFF);
    return true;
}

bool tx_jpeg_inverse(const uint8_t *meta, size_t mlen, const kram_buf_t *streams, size_t ns, kram_buf_t *out) {
    if (ns != 2) return false;
    size_t mpos = 0;
    uint64_t hdr_len = 0, tail_len = 0, pad_len = 0;
    if (!buf_read_uvarint(meta, mlen, &mpos, &hdr_len)) return false;
    if (!buf_read_uvarint(meta, mlen, &mpos, &tail_len)) return false;
    if (!buf_read_uvarint(meta, mlen, &mpos, &pad_len)) return false;
    if (pad_len > mlen - mpos || hdr_len > streams[0].len || tail_len != streams[0].len - hdr_len) return false;

    const uint8_t *pads = meta + mpos;
    const uint8_t *skel = streams[0].data;

    jpg_hdr_t hdr;
    if (!jpg_parse_headers(skel, (size_t)hdr_len, &hdr) || hdr.scan_start != hdr_len) return false;

    if (hdr.total_blocks > 32000000) return false;
    const uint8_t *pay = streams[1].data;
    size_t plen = streams[1].len, pos = 0;
    uint64_t len = 0;
    if (!buf_read_uvarint(pay, plen, &pos, &len) || len > plen - pos) return false;

    bool ok = false;
    kram_buf_t eob[2] = {0}, bands[2][12] = {0};
    jpg_plane_reader_t planes[3] = {0};
    int64_t *dc = malloc(hdr.total_blocks * sizeof(*dc));
    if (!dc || !rans_decode_i64_col(pay + pos, (size_t)len, hdr.total_blocks, dc) ||
        !jpg_predict_dc(&hdr, dc, true)) goto done;
    pos += (size_t)len;

    for (int g = 0; g < 2; g++) {
        if (!buf_read_uvarint(pay, plen, &pos, &len) || len > plen - pos) goto done;
        size_t count = g ? hdr.total_blocks - hdr.comp[0].count : hdr.comp[0].count;
        if (len && !backend_decompress_cpu(CODEC_RANS_O1, pay + pos, (size_t)len,
                                           &eob[g], count)) goto done;
        if (eob[g].len != count) goto done;
        pos += (size_t)len;
    }
    planes[0].eob = eob[0].data;
    if (hdr.ncomp == 3) {
        planes[1].eob = eob[1].data;
        planes[2].eob = eob[1].data + hdr.comp[1].count;
    }
    for (int c = 0; c < hdr.ncomp; c++)
        if (!jpg_count_tokens(&planes[c], hdr.comp[c].count)) goto done;

    size_t remaining = 512u * 1024 * 1024;
    for (int g = 0; g < 2; g++) {
        for (int b = 0; b < 12; b++) {
            if (!buf_read_uvarint(pay, plen, &pos, &len) || len > plen - pos) goto done;
            size_t count = planes[g].count[b] + (g ? planes[2].count[b] : 0);
            if (!len && !count) continue;
            if (!count || count > remaining || len < 2 || pay[pos] > 1) goto done;
            kram_codec_t codec = pay[pos] ? CODEC_RANS_O1 : CODEC_RANS_O0;
            kram_buf_t *band = &bands[g][b];
            if (!backend_decompress_cpu(codec, pay + pos + 1, (size_t)len - 1,
                                        band, count) || band->len != count) goto done;
            planes[g].band[b] = band->data;
            if (g) planes[2].band[b] = band->data + planes[1].count[b];
            remaining -= count;
            pos += (size_t)len;
        }
    }

    /* Raw bits are packed consecutively, with no padding between planes.
     * Validate the magnitudes and total bit count before consuming them. */
    if (!buf_read_uvarint(pay, plen, &pos, &len) || len > plen - pos) goto done;
    uint64_t bit = 0;
    for (int c = 0; c < hdr.ncomp; c++) {
        jpg_plane_reader_t *plane = &planes[c];
        plane->raw = (jraw_r_t){pay + pos, (size_t)len, (size_t)(bit / 8), 0, 0};
        jrr_get(&plane->raw, (int)(bit % 8));
        for (int b = 0; b < 12; b++) {
            for (size_t i = 0; i < plane->count[b]; i++) {
                uint8_t tok = plane->band[b][i];
                if (tok > 21) goto done; /* Baseline AC magnitudes use at most 10 bits. */
                bit += (tok != 0) + ac_extra_bits(tok);
            }
        }
        if (bit > len * 8) goto done;
    }

    buf_append(out, skel, (size_t)hdr_len);
    if (!jpg_write_scan(&hdr, dc, planes, pads, (size_t)pad_len, out)) goto done;
    buf_append(out, skel + hdr_len, (size_t)tail_len);
    ok = true;
done:
    free(dc);
    for (int g = 0; g < 2; g++) {
        buf_free(&eob[g]);
        for (int b = 0; b < 12; b++) buf_free(&bands[g][b]);
    }
    return ok;
}
