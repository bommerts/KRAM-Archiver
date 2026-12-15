#include "kram.h"
#ifdef _WIN32
#include <windows.h>
#endif

/* ============================================================================
 * Pure C ARJ Archive Reader & Writer (.arj)
 * - Full official ARJ binary format (0x60 0xEA headers + header & data CRC32)
 * - Decoder: Method 0 (Store), Methods 1-3 (LZSS + Block Canonical Huffman),
 *            Method 4 (ARJ Fastest unary-coded LZSS)
 * - Encoder: Method 0 (Store), Method 4 (Fastest LZSS in --mode fast),
 *            Method 1 (26 KB LZSS + Block Canonical Huffman in balanced/max)
 * ============================================================================ */

#define ARJ_HEADER_ID_LO 0x60
#define ARJ_HEADER_ID_HI 0xEA
#define ARJ_PATHSYM_FLAG 0x10
#define ARJ_GARBLED_FLAG 0x01
#define ARJ_VOLUME_FLAG  0x04

#define ARJ_DDICSIZ   26624u
#define ARJ_THRESHOLD 3u
#define ARJ_MAXMATCH  256u
#define ARJ_NC        510u  /* 255 + MAXMATCH + 2 - THRESHOLD */
#define ARJ_NT        19u
#define ARJ_NP        17u
#define ARJ_CBIT      9
#define ARJ_TBIT      5
#define ARJ_PBIT      5

/* ============================================================================
 * MSB-First Bit Reader & Writer (for ARJ Methods 1-4)
 * ============================================================================ */
typedef struct {
    const uint8_t *data;
    size_t len;
    size_t pos;
    uint64_t bitbuf;
    int nbits;
} arj_br_t;

static void arj_br_init(arj_br_t *br, const uint8_t *data, size_t len) {
    br->data = data;
    br->len = len;
    br->pos = 0;
    br->bitbuf = 0;
    br->nbits = 0;
}

static inline void arj_br_fill(arj_br_t *br, int need) {
    while (br->nbits < need) {
        uint8_t b = (br->pos < br->len) ? br->data[br->pos++] : 0;
        br->bitbuf = (br->bitbuf << 8) | b;
        br->nbits += 8;
    }
}

static inline uint32_t arj_br_peek(arj_br_t *br, int n) {
    if (n == 0) return 0;
    arj_br_fill(br, n);
    return (uint32_t)((br->bitbuf >> (br->nbits - n)) & ((1ULL << n) - 1));
}

static inline uint32_t arj_br_get(arj_br_t *br, int n) {
    if (n == 0) return 0;
    uint32_t v = arj_br_peek(br, n);
    br->nbits -= n;
    return v;
}

typedef struct {
    kram_buf_t *out;
    uint64_t bitbuf;
    int nbits;
} arj_bw_t;

static void arj_bw_init(arj_bw_t *bw, kram_buf_t *out) {
    bw->out = out;
    bw->bitbuf = 0;
    bw->nbits = 0;
}

static inline void arj_bw_put(arj_bw_t *bw, int n, uint32_t val) {
    if (n == 0) return;
    bw->bitbuf = (bw->bitbuf << n) | (val & ((1ULL << n) - 1));
    bw->nbits += n;
    while (bw->nbits >= 8) {
        bw->nbits -= 8;
        buf_push(bw->out, (uint8_t)((bw->bitbuf >> bw->nbits) & 0xFF));
    }
}

static void arj_bw_flush(arj_bw_t *bw) {
    if (bw->nbits > 0) {
        buf_push(bw->out, (uint8_t)((bw->bitbuf << (8 - bw->nbits)) & 0xFF));
        bw->nbits = 0;
        bw->bitbuf = 0;
    }
}

/* ============================================================================
 * ARJ Canonical Huffman Decoder Table Wrapper
 * ============================================================================ */
typedef struct {
    kram_huff_dec_t h;
    bool is_const;
    uint16_t const_sym;
} arj_htab_t;

static inline int arj_huff_decode(arj_br_t *br, const arj_htab_t *t) {
    if (t->is_const) return t->const_sym;
    arj_br_fill(br, 16);
    uint32_t p12 = (uint32_t)((br->bitbuf >> (br->nbits - 12)) & 0xFFFu);
    uint16_t fe = t->h.fast[p12];
    if (fe != 0) {
        br->nbits -= (fe & 31);
        return fe >> 5;
    }
    int32_t code = (int32_t)p12;
    for (int len = 13; len <= t->h.max_len; len++) {
        code = (int32_t)((br->bitbuf >> (br->nbits - len)) & ((1ULL << len) - 1));
        if (code < t->h.max_code[len]) {
            br->nbits -= len;
            return t->h.syms[t->h.sym_off[len] + (code - t->h.first_code[len])];
        }
    }
    return -1;
}

static bool arj_read_pt_len(arj_br_t *br, int nn, int nbit, int i_special, arj_htab_t *out) {
    memset(out, 0, sizeof(*out));
    int n = (int)arj_br_get(br, nbit);
    if (n == 0) {
        out->is_const = true;
        out->const_sym = (uint16_t)arj_br_get(br, nbit);
        return out->const_sym < nn;
    }
    if (n > nn) return false;
    uint8_t lens[32];
    memset(lens, 0, sizeof(lens));
    int i = 0;
    while (i < n) {
        int c = (int)arj_br_get(br, 3);
        if (c == 7) {
            while (arj_br_get(br, 1)) {
                c++;
                if (c > 16) return false;
            }
        }
        lens[i++] = (uint8_t)c;
        if (i == i_special) {
            int z = (int)arj_br_get(br, 2);
            while (z-- > 0 && i < nn) lens[i++] = 0;
        }
    }
    return kram_huff_dec_init(&out->h, lens, (size_t)nn, 16);
}

static bool arj_read_c_len(arj_br_t *br, const arj_htab_t *pt, arj_htab_t *out) {
    memset(out, 0, sizeof(*out));
    int n = (int)arj_br_get(br, ARJ_CBIT);
    if (n == 0) {
        out->is_const = true;
        out->const_sym = (uint16_t)arj_br_get(br, ARJ_CBIT);
        return out->const_sym < ARJ_NC;
    }
    if (n > (int)ARJ_NC) return false;
    uint8_t lens[ARJ_NC];
    memset(lens, 0, sizeof(lens));
    int i = 0;
    while (i < n) {
        int c = arj_huff_decode(br, pt);
        if (c < 0) return false;
        if (c <= 2) {
            int run = (c == 0) ? 1 : (c == 1 ? ((int)arj_br_get(br, 4) + 3) : ((int)arj_br_get(br, ARJ_CBIT) + 20));
            while (run-- > 0 && i < n) lens[i++] = 0;
        } else {
            int cl = c - 2;
            if (cl > 16) return false;
            lens[i++] = (uint8_t)cl;
        }
    }
    return kram_huff_dec_init(&out->h, lens, ARJ_NC, 16);
}

/* ============================================================================
 * ARJ Methods 1-3 Decompressor (LH7-style 26 KB LZSS + Block Huffman)
 * ============================================================================ */
static void arj_copy_match(kram_buf_t *out, size_t dist, size_t len) {
    uint8_t *dst = out->data + out->len;
    const uint8_t *src = dst - dist;
    if (dist >= len) memcpy(dst, src, len);
    else if (dist == 1) memset(dst, *src, len);
    else {
        /* Overlap deliberately repeats bytes produced earlier in this match. */
        for (size_t i = 0; i < len; i++) dst[i] = src[i];
    }
    out->len += len;
}

static bool arj_decompress_m13(const uint8_t *src, size_t src_len, size_t orig_size, kram_buf_t *out) {
    buf_reserve(out, orig_size);
    arj_br_t br;
    arj_br_init(&br, src, src_len);

    arj_htab_t pt_tab, c_tab, p_tab;
    memset(&c_tab, 0, sizeof(c_tab));
    memset(&p_tab, 0, sizeof(p_tab));
    uint32_t blocksize = 0;

    while (out->len < orig_size) {
        if (blocksize == 0) {
            blocksize = arj_br_get(&br, 16);
            if (blocksize == 0) return false;
            if (!arj_read_pt_len(&br, ARJ_NT, ARJ_TBIT, 3, &pt_tab)) return false;
            if (!arj_read_c_len(&br, &pt_tab, &c_tab)) return false;
            if (!arj_read_pt_len(&br, ARJ_NP, ARJ_PBIT, -1, &p_tab)) return false;
        }
        blocksize--;

        int c = arj_huff_decode(&br, &c_tab);
        if (c < 0) return false;
        if (c < 256) {
            out->data[out->len++] = (uint8_t)c;
        } else {
            size_t mlen = (size_t)(c - (256 - (int)ARJ_THRESHOLD));
            int p_sym = arj_huff_decode(&br, &p_tab);
            if (p_sym < 0 || p_sym >= (int)ARJ_NP) return false;
            uint32_t offset = (uint32_t)p_sym;
            if (p_sym >= 2) {
                offset = (1U << (p_sym - 1)) + arj_br_get(&br, p_sym - 1);
            }
            size_t dist = (size_t)offset + 1;
            if (dist > out->len || out->len + mlen > orig_size) return false;
            arj_copy_match(out, dist, mlen);
        }
    }
    return (out->len == orig_size);
}

/* ============================================================================
 * ARJ Method 4 Decompressor (Fastest Unary-Coded LZSS)
 * ============================================================================ */
static uint32_t arj_m4_decode_len(arj_br_t *br) {
    uint32_t c = 0, width, plus = 0, pwr = 1; /* STRTL = 0, STOPL = 7 */
    for (width = 0; width < 7; width++) {
        if (arj_br_get(br, 1) == 0) break;
        plus += pwr;
        pwr <<= 1;
    }
    if (width != 0) c = arj_br_get(br, (int)width);
    return c + plus;
}

static uint32_t arj_m4_decode_ptr(arj_br_t *br) {
    uint32_t c = 0, width, plus = 0, pwr = 1U << 9; /* STRTP = 9, STOPP = 13 */
    for (width = 9; width < 13; width++) {
        if (arj_br_get(br, 1) == 0) break;
        plus += pwr;
        pwr <<= 1;
    }
    if (width != 0) c = arj_br_get(br, (int)width);
    return c + plus;
}

static bool arj_decompress_m4(const uint8_t *src, size_t src_len, size_t orig_size, kram_buf_t *out) {
    buf_reserve(out, orig_size);
    arj_br_t br;
    arj_br_init(&br, src, src_len);

    while (out->len < orig_size) {
        uint32_t c = arj_m4_decode_len(&br);
        if (c == 0) {
            out->data[out->len++] = (uint8_t)arj_br_get(&br, 8);
        } else {
            size_t mlen = (size_t)c + ARJ_THRESHOLD - 1;
            uint32_t offset = arj_m4_decode_ptr(&br);
            size_t dist = (size_t)offset + 1;
            if (dist > out->len || out->len + mlen > orig_size) return false;
            arj_copy_match(out, dist, mlen);
        }
    }
    return (out->len == orig_size);
}

/* ============================================================================
 * Shared Hash-Chain LZSS Match Finder for ARJ Method 1 & Method 4 Encoders
 * ============================================================================ */
#define ARJ_HASH_BITS 15
#define ARJ_HASH_SIZE (1u << ARJ_HASH_BITS)

static inline uint32_t arj_hash3(const uint8_t *p) {
    uint32_t v = (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16);
    return ((v * 2654435761u) >> (32 - ARJ_HASH_BITS)) & (ARJ_HASH_SIZE - 1);
}

/* ARJ Method 4 Encoder (Fastest LZSS, max window 15872, max match 256) */
static void arj_m4_encode_len(arj_bw_t *bw, uint32_t val) {
    /* val in 0..254 */
    uint32_t plus = 0, pwr = 1;
    for (uint32_t width = 0; width < 7; width++) {
        if (val < plus + pwr) {
            arj_bw_put(bw, 1, 0);
            if (width > 0) arj_bw_put(bw, (int)width, val - plus);
            return;
        }
        arj_bw_put(bw, 1, 1);
        plus += pwr;
        pwr <<= 1;
    }
    /* width == 7: no trailing 0 bit! */
    arj_bw_put(bw, 7, val - plus);
}

static void arj_m4_encode_ptr(arj_bw_t *bw, uint32_t offset) {
    /* offset in 0..15871 */
    uint32_t plus = 0, pwr = 1U << 9;
    for (uint32_t width = 9; width < 13; width++) {
        if (offset < plus + pwr) {
            arj_bw_put(bw, 1, 0);
            arj_bw_put(bw, (int)width, offset - plus);
            return;
        }
        arj_bw_put(bw, 1, 1);
        plus += pwr;
        pwr <<= 1;
    }
    /* width == 13: no trailing 0 bit! */
    arj_bw_put(bw, 13, offset - plus);
}

static bool arj_compress_m4(const uint8_t *src, size_t len, kram_buf_t *out, kram_prog_span_t *span) {
    const size_t max_win = 15872;
    const int max_chain = 16;
    /* Each chain link is written before its position becomes a head. */
    int32_t *head = malloc((ARJ_HASH_SIZE + (len < max_win ? len : max_win)) * sizeof(*head));
    if (!head) return false;
    int32_t *prev = head + ARJ_HASH_SIZE;
    for (size_t i = 0; i < ARJ_HASH_SIZE; i++) head[i] = -1;

    arj_bw_t bw;
    arj_bw_init(&bw, out);

    size_t pos = 0, last_rep = 0;
    while (pos < len) {
        size_t best_len = 0, best_dist = 0;
        if (pos + ARJ_THRESHOLD <= len) {
            uint32_t h = arj_hash3(src + pos);
            int32_t cur = head[h];
            size_t max_l = len - pos;
            if (max_l > ARJ_MAXMATCH) max_l = ARJ_MAXMATCH;
            int steps = 0;
            while (cur >= 0 && steps++ < max_chain) {
                size_t dist = pos - (size_t)cur;
                if (dist > max_win) break;
                const uint8_t *a = src + cur;
                const uint8_t *b = src + pos;
                if (a[best_len] == b[best_len] && a[0] == b[0] && a[1] == b[1] && a[2] == b[2]) {
                    size_t ml = kram_match_len(a, b, 3, max_l);
                    if (ml > best_len) {
                        best_len = ml;
                        best_dist = dist;
                        if (ml == max_l) break;
                    }
                }
                cur = prev[(size_t)cur % max_win];
            }
            prev[pos % max_win] = head[h];
            head[h] = (int32_t)pos;
        }

        if (best_len >= ARJ_THRESHOLD) {
            arj_m4_encode_len(&bw, (uint32_t)(best_len - ARJ_THRESHOLD + 1));
            arj_m4_encode_ptr(&bw, (uint32_t)(best_dist - 1));
            for (size_t k = 1; k < best_len && pos + k + ARJ_THRESHOLD <= len; k++) {
                uint32_t h = arj_hash3(src + pos + k);
                prev[(pos + k) % max_win] = head[h];
                head[h] = (int32_t)(pos + k);
            }
            pos += best_len;
        } else {
            arj_m4_encode_len(&bw, 0);
            arj_bw_put(&bw, 8, src[pos]);
            pos++;
        }
        if (span && pos - last_rep >= 131072) {
            kram_prog_span_add(span, (uint64_t)(pos - last_rep));
            last_rep = pos;
        }
    }
    if (span && len > last_rep) {
        kram_prog_span_add(span, (uint64_t)(len - last_rep));
    }
    arj_bw_flush(&bw);
    free(head);
    return true;
}

/* ============================================================================
 * ARJ Method 1 Encoder (26 KB LZSS + Block Canonical Huffman)
 * ============================================================================ */
typedef struct {
    uint16_t sym;    /* 0..255 literal, 256..509 match len */
    uint16_t offset; /* dist - 1 (0..26623) for matches */
} arj_tok_t;

static int arj_offset_to_psym(uint32_t offset, int *out_ebits, uint32_t *out_extra) {
    if (offset == 0) { *out_ebits = 0; *out_extra = 0; return 0; }
    if (offset == 1) { *out_ebits = 0; *out_extra = 0; return 1; }
    int eb = 0;
    uint32_t v = offset;
    while (v >>= 1) eb++;
    *out_ebits = eb;
    *out_extra = offset - (1U << eb);
    return eb + 1;
}

static void arj_write_pt_len(arj_bw_t *bw, const uint8_t *lens, int nn, int nbit, int i_special, int const_sym) {
    if (const_sym >= 0) {
        arj_bw_put(bw, nbit, 0);
        arj_bw_put(bw, nbit, (uint32_t)const_sym);
        return;
    }
    int n = nn;
    while (n > 0 && lens[n - 1] == 0) n--;
    arj_bw_put(bw, nbit, (uint32_t)n);
    int i = 0;
    while (i < n) {
        int c = lens[i++];
        if (c < 7) {
            arj_bw_put(bw, 3, (uint32_t)c);
        } else {
            arj_bw_put(bw, 3, 7);
            for (int k = 0; k < c - 7; k++) arj_bw_put(bw, 1, 1);
            arj_bw_put(bw, 1, 0);
        }
        if (i == i_special) {
            int z = 0;
            while (z < 3 && i < n && lens[i] == 0) { z++; i++; }
            arj_bw_put(bw, 2, (uint32_t)z);
        }
    }
}

static void arj_emit_m1_block(arj_bw_t *bw, const arj_tok_t *toks, size_t ntoks) {
    uint32_t c_freq[ARJ_NC] = {0};
    uint32_t p_freq[ARJ_NP] = {0};
    int c_active = 0, c_only = -1;
    int p_active = 0, p_only = -1;

    for (size_t i = 0; i < ntoks; i++) {
        c_freq[toks[i].sym]++;
        if (toks[i].sym >= 256) {
            int eb; uint32_t ex;
            int ps = arj_offset_to_psym(toks[i].offset, &eb, &ex);
            p_freq[ps]++;
        }
    }
    for (size_t i = 0; i < ARJ_NC; i++) if (c_freq[i]) { c_active++; c_only = (int)i; }
    for (size_t i = 0; i < ARJ_NP; i++) if (p_freq[i]) { p_active++; p_only = (int)i; }

    uint8_t c_len[ARJ_NC]; uint32_t c_code[ARJ_NC];
    uint8_t p_len[ARJ_NP]; uint32_t p_code[ARJ_NP];
    memset(c_len, 0, sizeof(c_len)); memset(c_code, 0, sizeof(c_code));
    memset(p_len, 0, sizeof(p_len)); memset(p_code, 0, sizeof(p_code));

    int c_const = (c_active <= 1) ? (c_only >= 0 ? c_only : 0) : -1;
    int p_const = (p_active <= 1) ? (p_only >= 0 ? p_only : 0) : -1;

    if (c_const < 0) {
        kram_huff_build_lengths(c_freq, ARJ_NC, 16, c_len, false);
        kram_huff_build_codes(c_len, ARJ_NC, 16, c_code);
    }
    if (p_const < 0) {
        kram_huff_build_lengths(p_freq, ARJ_NP, 16, p_len, false);
        kram_huff_build_codes(p_len, ARJ_NP, 16, p_code);
    }

    /* Block size (16 bits) */
    arj_bw_put(bw, 16, (uint32_t)ntoks);

    /* Encode pt_len + c_len */
    if (c_const >= 0) {
        /* Empty dummy pt_len (const 0) + const c_len */
        arj_write_pt_len(bw, NULL, ARJ_NT, ARJ_TBIT, 3, 0);
        arj_bw_put(bw, ARJ_CBIT, 0);
        arj_bw_put(bw, ARJ_CBIT, (uint32_t)c_const);
    } else {
        int cn = (int)ARJ_NC;
        while (cn > 0 && c_len[cn - 1] == 0) cn--;

        /* RLE-encode c_len[0..cn-1] into pt tokens */
        uint8_t rle_sym[ARJ_NC];
        uint16_t rle_ex[ARJ_NC];
        size_t nrle = 0;
        uint32_t pt_freq[ARJ_NT] = {0};

        int i = 0;
        while (i < cn) {
            if (c_len[i] == 0) {
                int z = 0;
                while (i + z < cn && c_len[i + z] == 0) z++;
                while (z > 0) {
                    if (z >= 20) {
                        int run = (z > 531) ? 531 : z;
                        rle_sym[nrle] = 2; rle_ex[nrle++] = (uint16_t)(run - 20);
                        pt_freq[2]++; z -= run;
                    } else if (z >= 3) {
                        int run = (z > 18) ? 18 : z;
                        rle_sym[nrle] = 1; rle_ex[nrle++] = (uint16_t)(run - 3);
                        pt_freq[1]++; z -= run;
                    } else {
                        rle_sym[nrle] = 0; rle_ex[nrle++] = 0;
                        pt_freq[0]++; z--;
                    }
                }
                while (i < cn && c_len[i] == 0) i++;
            } else {
                uint8_t s = (uint8_t)(c_len[i++] + 2);
                rle_sym[nrle] = s; rle_ex[nrle++] = 0;
                pt_freq[s]++;
            }
        }

        int pt_active = 0, pt_only = -1;
        for (size_t k = 0; k < ARJ_NT; k++) if (pt_freq[k]) { pt_active++; pt_only = (int)k; }
        int pt_const = (pt_active <= 1) ? (pt_only >= 0 ? pt_only : 0) : -1;
        uint8_t pt_len[ARJ_NT]; uint32_t pt_code[ARJ_NT];
        memset(pt_len, 0, sizeof(pt_len)); memset(pt_code, 0, sizeof(pt_code));
        if (pt_const < 0) {
            kram_huff_build_lengths(pt_freq, ARJ_NT, 16, pt_len, false);
            kram_huff_build_codes(pt_len, ARJ_NT, 16, pt_code);
        }

        arj_write_pt_len(bw, pt_len, ARJ_NT, ARJ_TBIT, 3, pt_const);
        arj_bw_put(bw, ARJ_CBIT, (uint32_t)cn);
        for (size_t k = 0; k < nrle; k++) {
            uint8_t s = rle_sym[k];
            if (pt_const < 0) arj_bw_put(bw, pt_len[s], pt_code[s]);
            if (s == 1) arj_bw_put(bw, 4, rle_ex[k]);
            else if (s == 2) arj_bw_put(bw, ARJ_CBIT, rle_ex[k]);
        }
    }

    /* Encode p_len */
    arj_write_pt_len(bw, p_len, ARJ_NP, ARJ_PBIT, -1, p_const);

    /* Emit block tokens */
    for (size_t i = 0; i < ntoks; i++) {
        uint16_t s = toks[i].sym;
        if (c_const < 0) arj_bw_put(bw, c_len[s], c_code[s]);
        if (s >= 256) {
            int eb; uint32_t ex;
            int ps = arj_offset_to_psym(toks[i].offset, &eb, &ex);
            if (p_const < 0) arj_bw_put(bw, p_len[ps], p_code[ps]);
            if (eb > 0) arj_bw_put(bw, eb, ex);
        }
    }
}

static bool arj_compress_m1(const uint8_t *src, size_t len, int max_chain, kram_buf_t *out,
                            kram_prog_span_t *span) {
    const size_t max_win = ARJ_DDICSIZ;
    const size_t blk_cap = 16384;
    int32_t *head = malloc((ARJ_HASH_SIZE + (len < max_win ? len : max_win)) * sizeof(*head));
    arj_tok_t *toks = malloc((len < blk_cap ? len : blk_cap) * sizeof(*toks));
    if (!head || !toks) { free(head); free(toks); return false; }
    int32_t *prev = head + ARJ_HASH_SIZE;
    for (size_t i = 0; i < ARJ_HASH_SIZE; i++) head[i] = -1;

    arj_bw_t bw;
    arj_bw_init(&bw, out);

    size_t ntoks = 0, pos = 0, last_rep = 0;
    while (pos < len) {
        size_t best_len = 0, best_dist = 0;
        if (pos + ARJ_THRESHOLD <= len) {
            uint32_t h = arj_hash3(src + pos);
            int32_t cur = head[h];
            size_t max_l = len - pos;
            if (max_l > ARJ_MAXMATCH) max_l = ARJ_MAXMATCH;
            int steps = 0;
            while (cur >= 0 && steps++ < max_chain) {
                size_t dist = pos - (size_t)cur;
                if (dist > max_win) break;
                const uint8_t *a = src + cur;
                const uint8_t *b = src + pos;
                if (a[best_len] == b[best_len] && a[0] == b[0] && a[1] == b[1] && a[2] == b[2]) {
                    size_t ml = kram_match_len(a, b, 3, max_l);
                    if (ml > best_len) {
                        best_len = ml;
                        best_dist = dist;
                        if (ml == max_l) break;
                    }
                }
                cur = prev[(size_t)cur % max_win];
            }
            prev[pos % max_win] = head[h];
            head[h] = (int32_t)pos;
        }

        if (best_len >= ARJ_THRESHOLD) {
            toks[ntoks].sym = (uint16_t)(best_len + (256 - ARJ_THRESHOLD));
            toks[ntoks].offset = (uint16_t)(best_dist - 1);
            ntoks++;
            for (size_t k = 1; k < best_len && pos + k + ARJ_THRESHOLD <= len; k++) {
                uint32_t h = arj_hash3(src + pos + k);
                prev[(pos + k) % max_win] = head[h];
                head[h] = (int32_t)(pos + k);
            }
            pos += best_len;
        } else {
            toks[ntoks].sym = src[pos];
            toks[ntoks].offset = 0;
            ntoks++;
            pos++;
        }

        if (ntoks == blk_cap) {
            arj_emit_m1_block(&bw, toks, ntoks);
            ntoks = 0;
        }
        if (span && pos - last_rep >= 131072) {
            kram_prog_span_add(span, (uint64_t)(pos - last_rep));
            last_rep = pos;
        }
    }
    if (ntoks > 0) arj_emit_m1_block(&bw, toks, ntoks);
    if (span && len > last_rep) {
        kram_prog_span_add(span, (uint64_t)(len - last_rep));
    }
    arj_bw_flush(&bw);

    free(toks);
    free(head);
    return true;
}

/* ============================================================================
 * ARJ Archive Writer (Pack)
 * ============================================================================ */
typedef struct {
    kram_buf_t comp;
    uint32_t raw_size;
    uint32_t crc;
    uint8_t method;
    bool ok;
} arj_pack_work_t;

typedef struct {
    const kram_in_list_t *list;
    kram_mode_t mode;
    kram_prog_span_t *span;
    FILE *fp;
    kram_buf_t hdr_buf;
    uint64_t archive_size;
    uint64_t total_raw;
} arj_pack_ctx_t;

static bool arj_write_bytes(FILE *fp, const void *data, size_t len, uint64_t *written) {
    if (len && fwrite(data, 1, len, fp) != len) return false;
    *written += len;
    return true;
}

static void arj_write_header(kram_buf_t *out, uint8_t method, uint8_t file_type,
                             uint32_t dos_time, uint32_t comp_sz, uint32_t orig_sz,
                             uint32_t crc, const char *name) {
    kram_buf_t hdr;
    buf_init_cap(&hdr, 64 + strlen(name));

    buf_push(&hdr, 30); /* first_hdr_size */
    buf_push(&hdr, 11); /* archiver_version (2.6x) */
    buf_push(&hdr, 1);  /* min_version */
    buf_push(&hdr, 2);  /* host_os = UNIX/portable */
    buf_push(&hdr, ARJ_PATHSYM_FLAG); /* '/' path separator */
    buf_push(&hdr, method);
    buf_push(&hdr, file_type);
    buf_push(&hdr, 0);  /* reserved */
    buf_append_u32le(&hdr, dos_time);
    buf_append_u32le(&hdr, comp_sz);
    buf_append_u32le(&hdr, orig_sz);
    buf_append_u32le(&hdr, crc);

    const char *slash = strrchr(name, '/');
    uint16_t name_pos = slash ? (uint16_t)((slash - name) + 1) : 0;
    buf_append_u16le(&hdr, name_pos);
    buf_append_u16le(&hdr, 0); /* file_mode */
    buf_append_u16le(&hdr, 0); /* host_data */

    buf_append(&hdr, name, strlen(name) + 1); /* filename + NUL */
    buf_push(&hdr, 0);                        /* comment = "" + NUL */

    uint32_t hcrc = kram_crc32(hdr.data, hdr.len);
    buf_push(out, ARJ_HEADER_ID_LO);
    buf_push(out, ARJ_HEADER_ID_HI);
    buf_append_u16le(out, (uint16_t)hdr.len);
    buf_append(out, hdr.data, hdr.len);
    buf_append_u32le(out, hcrc);
    buf_append_u16le(out, 0); /* no extended headers */
    buf_free(&hdr);
}

static bool pipe_arj_compress(size_t i, void *slot, uint64_t *held_bytes, void *arg) {
    arj_pack_ctx_t *ctx = (arj_pack_ctx_t *)arg;
    arj_pack_work_t *w = (arj_pack_work_t *)slot;
    buf_init(&w->comp);

    kram_buf_t raw;
    buf_init(&raw);
    if (!kram_read_file(ctx->list->items[i].full_path, &raw) ||
        raw.len != ctx->list->items[i].size || raw.len > 0xFFFFFFFFu) {
        fprintf(stderr, "Error compressing file for ARJ: %s\n", ctx->list->items[i].full_path);
        buf_free(&raw);
        return false;
    }

    w->raw_size = (uint32_t)raw.len;
    w->crc = kram_crc32(raw.data, raw.len);
    w->method = 0;

    if (raw.len > 0) {
        kram_buf_t c;
        buf_init_cap(&c, raw.len / 2 + 64);
        uint8_t m = ctx->mode == MODE_FAST ? 4 : 1;
        int chain = ctx->mode == MODE_BALANCED ? 32 : 128;
        bool ok = m == 4 ? arj_compress_m4(raw.data, raw.len, &c, ctx->span)
                         : arj_compress_m1(raw.data, raw.len, chain, &c, ctx->span);
        if (!ok) { buf_free(&c); buf_free(&raw); return false; }
        if (c.len < raw.len) {
            w->comp = c;
            w->method = m;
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
    *held_bytes = w->comp.cap;
    w->ok = true;
    return true;
}

static bool pipe_arj_emit(size_t i, void *slot, void *arg) {
    arj_pack_ctx_t *ctx = (arj_pack_ctx_t *)arg;
    arj_pack_work_t *w = (arj_pack_work_t *)slot;
    const kram_in_file_t *item = &ctx->list->items[i];
    ctx->hdr_buf.len = 0;
    arj_write_header(&ctx->hdr_buf, w->method, 0, item->dos_time,
                     (uint32_t)w->comp.len, w->raw_size, w->crc,
                     item->rel_path);
    if (!arj_write_bytes(ctx->fp, ctx->hdr_buf.data, ctx->hdr_buf.len, &ctx->archive_size) ||
        !arj_write_bytes(ctx->fp, w->comp.data, w->comp.len, &ctx->archive_size)) {
        return false;
    }
    ctx->total_raw += w->raw_size;
    return true;
}

static void pipe_arj_free(void *slot) {
    arj_pack_work_t *w = (arj_pack_work_t *)slot;
    buf_free(&w->comp);
}

bool arj_arc_pack_list(const kram_in_list_t *fl_in, const char *output_path, kram_mode_t mode,
                       kram_pack_stats_t *stats, bool quiet) {
    double t0 = kram_now_sec();
    if (!fl_in || fl_in->count == 0) return false;
    const kram_in_list_t fl = *fl_in;

    kram_output_t out_file;
    if (!kram_output_open(&out_file, output_path)) return false;
    setvbuf(out_file.fp, NULL, _IOFBF, 262144);

    uint64_t *costs = (uint64_t *)malloc(fl.count * sizeof(uint64_t));
    if (!costs) { kram_output_abort(&out_file); return false; }

    uint64_t total_units = 0;
    for (size_t i = 0; i < fl.count; i++) {
        uint64_t sz = fl.items[i].size;
        total_units += sz + 4096ULL;
        costs[i] = sz + (sz >> 1) + (sz ? 524288ULL : 16384ULL);
    }

    kram_prog_span_t span;
    kram_prog_span_init(&span, 0.02, 0.94, total_units, "Compressing ARJ entries...");

    arj_pack_ctx_t ctx;
    memset(&ctx, 0, sizeof(ctx));
    ctx.list = &fl;
    ctx.mode = mode;
    ctx.span = &span;
    ctx.fp = out_file.fp;
    buf_init_cap(&ctx.hdr_buf, 256);

    /* Main Archive Header (file_type = 2) */
    arj_write_header(&ctx.hdr_buf, 0, 2, fl.items[0].dos_time, 0, 0, 0, kram_get_basename(output_path));
    if (!arj_write_bytes(out_file.fp, ctx.hdr_buf.data, ctx.hdr_buf.len, &ctx.archive_size)) {
        free(costs);
        goto fail;
    }

    bool ok = kram_ordered_pipeline(fl.count, sizeof(arj_pack_work_t), costs,
                                    kram_format_budget(192),
                                    pipe_arj_compress, pipe_arj_emit, pipe_arj_free, &ctx);
    free(costs);
    if (!ok) goto fail;

    /* ARJ End-of-Archive Marker: 0x60 0xEA 0x00 0x00 */
    uint8_t eoa[4] = { ARJ_HEADER_ID_LO, ARJ_HEADER_ID_HI, 0, 0 };
    if (!arj_write_bytes(out_file.fp, eoa, sizeof(eoa), &ctx.archive_size)) goto fail;
    buf_free(&ctx.hdr_buf);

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
        printf("Packed ARJ %zu files (%.2f MB -> %.2f MB, %.2f%%) in %.2fs (%.1f MB/s) -> %s\n",
               fl.count, mb, (double)ctx.archive_size / 1048576.0, ratio,
               elapsed, elapsed > 0 ? mb / elapsed : 0.0, output_path);
    }
    return wrote;

fail:
    buf_free(&ctx.hdr_buf);
    kram_output_abort(&out_file);
    return false;
}

bool arj_arc_pack(const char *input_path, const char *output_path, kram_mode_t mode,
                  kram_pack_stats_t *stats, bool quiet) {
    kram_in_list_t fl;
    if (!kram_collect_inputs(input_path, &fl)) return false;
    bool ok = arj_arc_pack_list(&fl, output_path, mode, stats, quiet);
    kram_in_list_free(&fl);
    return ok;
}

/* ============================================================================
 * ARJ Archive Reader (Parse, Unpack, Verify, Info)
 * ============================================================================ */
typedef struct {
    char *name;
    uint8_t method;
    uint8_t flags;
    uint8_t file_type;
    uint32_t comp_size;
    uint32_t orig_size;
    uint32_t crc32;
    size_t data_offset;
} arj_entry_t;

typedef struct {
    kram_input_t input;
    arj_entry_t *entries;
    size_t count;
} arj_reader_t;

static void arj_close(arj_reader_t *r) {
    for (size_t i = 0; i < r->count; i++) free(r->entries[i].name);
    free(r->entries);
    kram_input_close(&r->input);
}

static arj_entry_t *arj_add_entry(arj_reader_t *r, size_t *cap, const uint8_t *h,
                                 const uint8_t *name, size_t len) {
    if (r->count >= KRAM_MAX_FILES) return NULL;
    if (r->count == *cap) {
        *cap = *cap ? *cap * 2 : 32;
        arj_entry_t *more = realloc(r->entries, *cap * sizeof(*more));
        if (!more) return NULL;
        r->entries = more;
    }
    arj_entry_t *e = &r->entries[r->count++];
    memset(e, 0, sizeof(*e));
    e->name = malloc(len + 1);
    if (!e->name) return NULL;
    memcpy(e->name, name, len + 1);
    for (size_t k = 0; k < len; k++) if (e->name[k] == '\\') e->name[k] = '/';
    e->file_type = h[6];
    if (e->file_type != 3) {
        e->method = h[5];
        e->flags = h[4];
        e->comp_size = rd_u32le(h + 12);
        e->orig_size = rd_u32le(h + 16);
        e->crc32 = rd_u32le(h + 20);
    }
    return e;
}

static bool arj_parse_archive(arj_reader_t *r) {
    kram_input_t *in = &r->input;
    /* Scan the self-extracting prefix. The candidate's header can extend
     * beyond the scan limit. Its CRC distinguishes it from a false signature. */
    size_t limit = in->len > 65536 ? 65536 : in->len;
    if (limit < 4) return false;
    const uint8_t *prefix = kram_input_view(in, 0, limit);
    if (!prefix) return false;
    size_t pos = 0;
    for (; pos + 4 <= limit; pos++) {
        if (prefix[pos] != ARJ_HEADER_ID_LO || prefix[pos + 1] != ARJ_HEADER_ID_HI) continue;
        size_t len = rd_u16le(prefix + pos + 2);
        if (len < 30 || len > 2600 || len + 4 > in->len - pos - 4) continue;
        const uint8_t *h = kram_input_view(in, pos + 4, len + 4);
        if (!h) return false;
        if (kram_crc32(h, len) == rd_u32le(h + len)) break;
        prefix = kram_input_view(in, 0, limit);
        if (!prefix) return false;
    }
    if (pos + 4 > limit) return false;

    size_t cap = 0;
    bool seen_main = false;
    for (;;) {
        const uint8_t *id = kram_input_view(in, pos, 4);
        if (!id || id[0] != ARJ_HEADER_ID_LO || id[1] != ARJ_HEADER_ID_HI) return false;
        size_t bsz = rd_u16le(id + 2);
        pos += 4;
        if (bsz == 0) return seen_main;
        if (bsz < 30 || bsz > 2600) return false;
        const uint8_t *h = kram_input_view(in, pos, bsz + 4);
        if (!h) return false;
        if (kram_crc32(h, bsz) != rd_u32le(h + bsz)) {
            fprintf(stderr, "Error: ARJ header CRC32 mismatch\n");
            return false;
        }

        uint8_t first_sz = h[0], flags = h[4], file_type = h[6];
        if (first_sz < 30 || first_sz > bsz) return false;
        const uint8_t *name = h + first_sz;
        const uint8_t *end = memchr(name, 0, bsz - first_sz);
        if (!end || (seen_main && name == end)) return false;
        size_t payload = 0;
        arj_entry_t *e = NULL;
        if (!seen_main) {
            if (file_type != 2) return false;
            seen_main = true;
        } else {
            if (flags & 0x0C) return false; /* Incomplete or continued file. */
            if (file_type <= 1 || file_type == 3) {
                /* Copy the name before the next header view invalidates it. */
                e = arj_add_entry(r, &cap, h, name, (size_t)(end - name));
                if (!e) return false;
                payload = e->comp_size;
            } else payload = rd_u32le(h + 12);
        }
        pos += bsz + 4;

        for (;;) {
            const uint8_t *size = kram_input_view(in, pos, 2);
            if (!size) return false;
            size_t esz = rd_u16le(size);
            pos += 2;
            if (!esz) break;
            const uint8_t *ext = kram_input_view(in, pos, esz + 4);
            if (!ext || kram_crc32(ext, esz) != rd_u32le(ext + esz)) return false;
            pos += esz + 4;
        }
        if (payload > in->len - pos) return false;
        if (e) e->data_offset = pos;
        pos += payload;
    }
}

static bool arj_open(arj_reader_t *r, const char *path) {
    memset(r, 0, sizeof(*r));
    if (!kram_input_open(&r->input, path)) {
        fprintf(stderr, "Error: cannot read ARJ archive: %s\n", path);
        return false;
    }
    if (arj_parse_archive(r)) return true;
    fprintf(stderr, "Error: invalid ARJ archive: %s\n", path);
    arj_close(r);
    return false;
}

static bool arj_crc_matches(const arj_entry_t *e, uint32_t crc) {
    if (crc == e->crc32) return true;
    fprintf(stderr, "Error: ARJ CRC32 mismatch on %s (got %08X, exp %08X)\n", e->name, crc, e->crc32);
    return false;
}

/* Stored entries can be verified and written in one pass, even when a
 * single entry is larger than the memory budget for a whole batch. */
static bool arj_copy_stored(kram_input_t *in, const arj_entry_t *e, const char *path) {
    kram_output_t file = {0};
    if (path && !kram_output_open(&file, path)) return false;
    uint8_t buf[65536];
    uint32_t crc = 0;
    size_t pos = 0;
    while (pos < e->orig_size) {
        size_t n = e->orig_size - pos;
        if (n > sizeof(buf)) n = sizeof(buf);
        if (!kram_input_read(in, e->data_offset + pos, buf, n) ||
            (path && fwrite(buf, 1, n, file.fp) != n)) goto fail;
        crc = kram_crc32_update(crc, buf, n);
        pos += n;
    }
    if (!arj_crc_matches(e, crc)) goto fail;
    return !path || kram_output_finish(&file, 0, 0);
fail:
    if (path) kram_output_abort(&file);
    return false;
}

static bool arj_read_entry(kram_input_t *in, const arj_entry_t *e, const char *dir, kram_buf_t *preview) {
    char dst[KRAM_PATH_CAP];
    if (dir && !kram_safe_out_path(dir, e->name, dst, sizeof(dst))) return false;
    if (e->file_type == 3) return !dir || (kram_mkdirs_for_file(dst) && kram_mkdir(dst));
    if (e->flags & ARJ_GARBLED_FLAG) {
        fprintf(stderr, "Error: encrypted ARJ entry unsupported: %s\n", e->name);
        return false;
    }
    if (e->method > 4) {
        fprintf(stderr, "Error: unsupported ARJ method %u on %s\n", e->method, e->name);
        return false;
    }
    if (!e->method) {
        if (e->comp_size != e->orig_size) return false;
        if (!preview) return arj_copy_stored(in, e, dir ? dst : NULL);
    }

    kram_buf_t raw = {0}, packed = {0};
    packed.len = packed.cap = e->comp_size;
    packed.data = packed.len ? malloc(packed.len) : NULL;
    bool ok = !packed.len || (packed.data && kram_input_read(in, e->data_offset, packed.data, packed.len));
    if (ok && !e->method) {
        raw = packed;
        buf_init(&packed);
    } else if (ok) {
        raw.data = e->orig_size ? malloc(e->orig_size) : NULL;
        raw.cap = e->orig_size;
        ok = (!e->orig_size || raw.data) &&
             (e->method == 4 ? arj_decompress_m4(packed.data, packed.len, e->orig_size, &raw)
                             : arj_decompress_m13(packed.data, packed.len, e->orig_size, &raw));
    }
    buf_free(&packed);
    if (!ok) {
        fprintf(stderr, "Error: ARJ decompress failed (method %u) on %s\n", e->method, e->name);
    } else ok = arj_crc_matches(e, kram_crc32(raw.data, raw.len));
    if (ok && dir) ok = kram_write_file(dst, raw.data, raw.len);
    if (ok && preview) *preview = raw;
    else buf_free(&raw);
    return ok;
}

typedef struct {
    kram_input_t *input;
    const arj_entry_t *entries;
    const char *out_dir;
    bool *ok;
} arj_unpack_ctx_t;

static void par_arj_unpack(size_t i, void *arg) {
    arj_unpack_ctx_t *ctx = arg;
    ctx->ok[i] = arj_read_entry(ctx->input, &ctx->entries[i], ctx->out_dir, NULL);
}

bool arj_arc_unpack(const char *archive_path, const char *output_dir_or_null,
                    kram_unpack_stats_t *stats, bool quiet) {
    double t0 = kram_now_sec();
    arj_reader_t r;
    if (!arj_open(&r, archive_path)) return false;
    kram_input_prefetch(&r.input, r.count);
    bool *ok = r.count ? calloc(r.count, sizeof(*ok)) : NULL;
    if (r.count && !ok) { arj_close(&r); return false; }

    /* The LZSS decoders need both packed and original bytes. During
     * extraction, shorter batches reduce contention between file writes. */
    const uint64_t budget = kram_format_budget(output_dir_or_null ? 22 : 192);
    for (size_t first = 0; first < r.count; ) {
        size_t end = first;
        uint64_t bytes = 0;
        while (end < r.count) {
            const arj_entry_t *e = &r.entries[end];
            uint64_t cost = e->method ? (uint64_t)e->orig_size + e->comp_size : 0;
            if (end != first && (bytes >= budget || cost > budget - bytes)) break;
            bytes += cost;
            end++;
        }
        arj_unpack_ctx_t ctx = { &r.input, r.entries + first, output_dir_or_null, ok + first };
        kram_parallel_for(end - first, output_dir_or_null ? 32 : 24, par_arj_unpack, &ctx);
        first = end;
    }

    size_t files_total = 0, files_ok = 0;
    uint64_t total_raw = 0;
    bool all_ok = true;
    for (size_t i = 0; i < r.count; i++) {
        if (!ok[i]) all_ok = false;
        if (r.entries[i].file_type != 3) {
            files_total++;
            total_raw += r.entries[i].orig_size;
            if (ok[i]) files_ok++;
        }
    }
    free(ok);
    arj_close(&r);

    double elapsed = kram_now_sec() - t0;
    if (stats) {
        stats->file_count = files_total;
        stats->verified_ok = files_ok;
        stats->total_raw_bytes = total_raw;
        stats->elapsed_sec = elapsed;
    }
    if (!quiet) {
        double mb = (double)total_raw / 1048576.0;
        printf("%s ARJ %zu/%zu files (%.2f MB) in %.2fs (%.1f MB/s)\n",
               output_dir_or_null ? "Unpacked" : "Verified",
               files_ok, files_total, mb, elapsed, elapsed > 0 ? mb / elapsed : 0.0);
    }
    return all_ok;
}

static void arj_method_name(uint8_t method, char *name, size_t cap) {
    if (method == 0) snprintf(name, cap, "Store");
    else if (method <= 3) snprintf(name, cap, "M%u-Huff", method);
    else if (method == 4) snprintf(name, cap, "M4-Fast");
    else snprintf(name, cap, "M%u", method);
}

bool arj_arc_info(const char *archive_path) {
    arj_reader_t r;
    if (!arj_open(&r, archive_path)) return false;
    uint64_t total_raw = 0;
    size_t files = 0;
    for (size_t i = 0; i < r.count; i++) {
        if (r.entries[i].file_type != 3) { files++; total_raw += r.entries[i].orig_size; }
    }
    printf("ARJ Archive: %s (%zu files, %.2f MB raw -> %.2f MB archive, %.2f%%)\n",
           archive_path, files, (double)total_raw / 1048576.0, (double)r.input.len / 1048576.0,
           total_raw ? 100.0 * (double)r.input.len / (double)total_raw : 0.0);
    printf("  %-8s %12s %12s %8s %8s  %s\n", "Method", "Raw Bytes", "Comp Bytes", "Ratio", "CRC32", "Name");
    for (size_t i = 0; i < r.count; i++) {
        const arj_entry_t *e = &r.entries[i];
        if (e->file_type == 3) continue;
        char method[16];
        arj_method_name(e->method, method, sizeof(method));
        printf("  %-8s %12u %12u %7.2f%% %08X  %s\n",
               method, e->orig_size, e->comp_size,
               e->orig_size ? 100.0 * (double)e->comp_size / (double)e->orig_size : 0.0,
               e->crc32, e->name);
    }
    arj_close(&r);
    return true;
}

bool arj_arc_list(const char *archive_path, kram_arc_listing_t *out) {
    memset(out, 0, sizeof(*out));
    arj_reader_t r;
    if (!arj_open(&r, archive_path)) return false;
    if (r.count) {
        out->entries = calloc(r.count, sizeof(*out->entries));
        if (!out->entries) { arj_close(&r); return false; }
    }
    out->fmt = ARC_FMT_ARJ;
    snprintf(out->format_detail, sizeof(out->format_detail), "ARJ");
    out->archive_bytes = r.input.len;
    out->n_entries = r.count;
    for (size_t i = 0; i < r.count; i++) {
        arj_entry_t *e = &r.entries[i];
        kram_list_entry_t *item = &out->entries[i];
        item->path = e->name;
        e->name = NULL; /* transfer ownership */
        item->raw_size = e->orig_size;
        item->packed_size = e->comp_size;
        item->checksum = e->crc32;
        item->is_dir = e->file_type == 3;
        arj_method_name(e->method, item->method, sizeof(item->method));
        if (!item->is_dir) out->total_raw_bytes += e->orig_size;
    }
    arj_close(&r);
    return true;
}

bool arj_arc_extract_one(const char *archive_path, const char *entry_path, kram_buf_t *out) {
    buf_init(out);
    arj_reader_t r;
    if (!arj_open(&r, archive_path)) return false;
    bool ok = false;
    for (size_t i = 0; i < r.count; i++) {
        const arj_entry_t *e = &r.entries[i];
        if (e->file_type == 3 || (e->flags & ARJ_GARBLED_FLAG) || _stricmp(e->name, entry_path)) continue;
        if (e->orig_size <= 256u * 1024 * 1024) ok = arj_read_entry(&r.input, e, NULL, out);
        break;
    }
    arj_close(&r);
    if (!ok) buf_free(out);
    return ok;
}
