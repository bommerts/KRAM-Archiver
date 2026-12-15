#include "kram.h"
#include <math.h>

/* ============================================================================
 * KRAM Pure C WAV Audio Transform (Mid-Side + Levinson-Durbin Order-10 LPC +
 * FLAC-Style Partitioned Golomb-Rice Bitstream) & Float32/Float64 6-Mode
 * Predictor Transform
 * ============================================================================ */

static inline int32_t floor_div2(int32_t x) {
    return (x - (x & 1)) / 2;
}

typedef struct {
    kram_buf_t *buf;
    uint64_t acc;
    int bits;
} bsw_t;

static inline void bsw_init(bsw_t *w, kram_buf_t *b) { w->buf = b; w->acc = 0; w->bits = 0; }
static inline void bsw_put(bsw_t *w, uint32_t val, int n) {
    if (n <= 0) return;
    w->acc = (w->acc << n) | ((uint64_t)val & ((1ULL << n) - 1ULL));
    w->bits += n;
    while (w->bits >= 8) {
        w->bits -= 8;
        buf_push(w->buf, (uint8_t)((w->acc >> w->bits) & 0xFF));
    }
}
static inline void bsw_flush(bsw_t *w) {
    if (w->bits > 0) {
        buf_push(w->buf, (uint8_t)((w->acc << (8 - w->bits)) & 0xFF));
        w->bits = 0;
        w->acc = 0;
    }
}

typedef struct {
    const uint8_t *data;
    size_t len, pos;
    uint64_t acc;
    int bits;
} bsr_t;

/* Keep unread bits at the high end of the accumulator. WAV fields use at
 * most 20 bits, so a refill always has room for another four bytes. */
static inline bool bsr_fill(bsr_t *r) {
    if (r->len - r->pos >= 4) {
        r->acc |= (uint64_t)rd_u32be(r->data + r->pos) << (32 - r->bits);
        r->bits += 32;
        r->pos += 4;
    } else {
        if (r->pos == r->len) return false;
        while (r->pos < r->len) {
            r->bits += 8;
            r->acc |= (uint64_t)r->data[r->pos++] << (64 - r->bits);
        }
    }
    return true;
}

static inline bool bsr_get(bsr_t *r, int n, uint32_t *value) {
    if (r->bits < n && (!bsr_fill(r) || r->bits < n)) return false;
    *value = n ? (uint32_t)(r->acc >> (64 - n)) : 0;
    r->acc <<= n;
    r->bits -= n;
    return true;
}

#define WAV_BLK 4096
#define WAV_PARTS 16
#define LPC_ORD 10
#define LPC_SHIFT 10

static void fit_lpc_order(const int32_t *s, size_t n, int order, int16_t *qcoef) {
    memset(qcoef, 0, sizeof(int16_t) * (size_t)order);
    if (n <= (size_t)order + 4) return;

    double r[LPC_ORD + 1] = {0};
    /* Taper each end of the fitting window to keep the cut between blocks
     * from dominating the predictor. Encode the original samples below. */
    double samples[WAV_BLK];
    for (size_t i = 0; i < n; i++) samples[i] = s[i];
    size_t edge = n / 32;
    for (size_t i = 0; i < edge; i++) {
        double weight = (double)i / (double)edge;
        samples[i] *= weight;
        samples[n - 1 - i] *= weight;
    }
    for (int lag = 0; lag <= order; lag++) {
        double sum = 0.0;
        for (size_t i = (size_t)lag; i < n; i++) {
            sum += samples[i] * samples[i - lag];
        }
        r[lag] = sum;
    }
    if (r[0] < 1.0) return;
    r[0] *= 1.000001; /* Keep the fit stable even on nearly periodic samples. */

    double a[LPC_ORD + 1] = {0};
    double an[LPC_ORD + 1] = {0};
    double err = r[0];

    for (int m = 1; m <= order; m++) {
        double num = r[m];
        for (int j = 1; j < m; j++) num -= a[j] * r[m - j];
        double k = num / (err + 1e-12);
        if (k > 0.99999) k = 0.99999;
        if (k < -0.99999) k = -0.99999;
        an[m] = k;
        for (int j = 1; j < m; j++) an[j] = a[j] - k * a[m - j];
        for (int j = 1; j <= m; j++) a[j] = an[j];
        err *= (1.0 - k * k);
        if (err < 1e-9) break;
    }

    for (int j = 0; j < order; j++) {
        double v = a[j + 1] * (double)(1 << LPC_SHIFT);
        if (v > 32767.0) v = 32767.0;
        if (v < -32768.0) v = -32768.0;
        qcoef[j] = (int16_t)llround(v);
    }
}

static bool encode_rice_partition(bsw_t *bw, const int32_t *res, size_t n) {
    uint32_t z[WAV_BLK / WAV_PARTS], peak = 0;
    for (size_t i = 0; i < n; i++) {
        z[i] = (uint32_t)zigzag_enc(res[i]);
        if (z[i] > peak) peak = z[i];
    }
    /* A quotient above 64 even at k=14 also exceeds the 20-bit escape.
     * Decline this transform so the original PCM is preserved. */
    if ((peak >> 14) > 64) return false;
    int best_k = 0;
    while ((peak >> best_k) > 64) best_k++;
    uint32_t best_bits = UINT32_MAX;
    for (int k = best_k; k <= 14; k++) {
        uint32_t bits = (uint32_t)n * (1u + k);
        for (size_t i = 0; i < n; i++) bits += z[i] >> k;
        /* Each additional remainder bit saves fewer or equal unary bits. */
        if (bits >= best_bits) break;
        best_bits = bits;
        best_k = k;
    }
    bsw_put(bw, (uint32_t)best_k, 4);
    uint32_t stop = 1u << best_k;
    for (size_t i = 0; i < n; i++) {
        uint32_t q = z[i] >> best_k;
        while (q > 16) { bsw_put(bw, 0, 16); q -= 16; }
        bsw_put(bw, stop | (z[i] & (stop - 1)), (int)q + 1 + best_k);
    }
    return true;
}

static bool decode_rice_partition(bsr_t *br, int32_t *res, size_t n) {
    uint32_t k;
    if (!bsr_get(br, 4, &k)) return false;
    for (size_t i = 0; i < n; i++) {
        uint32_t z;
        if (k == 15) {
            if (!bsr_get(br, 20, &z)) return false;
        } else {
            uint32_t q = 0;
            while (!br->acc) {
                q += br->bits;
                br->bits = 0;
                if (q > 64 || !bsr_fill(br)) return false;
            }
            int zeros = 63 - (int)kram_bsr64(br->acc);
            q += zeros;
            br->acc <<= zeros + 1;
            br->bits -= zeros + 1;
            if (q > 64 || !bsr_get(br, (int)k, &z)) return false;
            z |= q << k;
        }
        res[i] = (int32_t)zigzag_dec(z);
    }
    return true;
}

static int32_t lpc_predict(const int32_t *blk, size_t i, const int16_t *q, int order) {
    int64_t acc = 0;
    for (int j = 0; j < order; j++) acc += (int64_t)q[j] * blk[i - 1 - j];
    return (int32_t)(acc >> LPC_SHIFT);
}

static bool encode_audio_channel(const uint8_t *pcm, size_t frames, int channels,
                                 int channel, kram_buf_t *out) {
    bsw_t bw;
    bsw_init(&bw, out);
    int32_t blk[WAV_BLK];
    while (frames) {
        size_t n = frames > WAV_BLK ? WAV_BLK : frames;
        for (size_t i = 0; i < n; i++, pcm += channels * 2) {
            int32_t left = (int16_t)rd_u16le(pcm);
            if (channels == 1) blk[i] = left;
            else {
                int32_t right = (int16_t)rd_u16le(pcm + 2);
                blk[i] = channel ? left - right : floor_div2(left + right);
            }
        }
        frames -= n;
        int order = n > LPC_ORD + 8 ? LPC_ORD : 0;
        bsw_put(&bw, (uint32_t)order, 4);
        int16_t q[LPC_ORD];
        if (order) {
            fit_lpc_order(blk, n, order, q);
            for (int j = 0; j < order; j++) bsw_put(&bw, (uint16_t)q[j], 16);
        }
        size_t warm = order ? (size_t)order : n;
        for (size_t i = 0; i < warm; i++) bsw_put(&bw, (uint32_t)blk[i], 18);
        /* Predict backwards so the original preceding samples remain available. */
        for (size_t i = n; i-- > warm; ) blk[i] -= lpc_predict(blk, i, q, order);
        size_t count = n - warm;
        for (size_t p = 0, pos = warm; pos < n; p++) {
            size_t len = count / WAV_PARTS + (p < count % WAV_PARTS);
            if (!encode_rice_partition(&bw, blk + pos, len)) return false;
            pos += len;
        }
    }
    bsw_flush(&bw);
    return true;
}

static bool decode_audio_block(bsr_t *br, size_t n, int32_t *blk) {
    uint32_t order, u;
    if (!bsr_get(br, 4, &order) || order > LPC_ORD || order > n) return false;
    int16_t q[LPC_ORD];
    for (uint32_t j = 0; j < order; j++) {
        if (!bsr_get(br, 16, &u)) return false;
        q[j] = (int16_t)u;
    }
    size_t warm = order ? order : n;
    for (size_t i = 0; i < warm; i++) {
        if (!bsr_get(br, 18, &u)) return false;
        blk[i] = (int32_t)(u ^ 0x20000u) - 0x20000;
    }
    size_t count = n - warm;
    for (size_t p = 0, pos = warm; pos < n; p++) {
        size_t len = count / WAV_PARTS + (p < count % WAV_PARTS);
        if (!decode_rice_partition(br, blk + pos, len)) return false;
        pos += len;
    }
    for (size_t i = warm; i < n; i++) {
        blk[i] += lpc_predict(blk, i, q, (int)order);
        if (blk[i] < -65535 || blk[i] > 65535) return false;
    }
    return true;
}

bool tx_wav_forward(const uint8_t *data, size_t len, kram_tx_out_t *out) {
    if (len < 44 || memcmp(data, "RIFF", 4) != 0 || memcmp(data + 8, "WAVE", 4) != 0) return false;

    uint16_t audio_fmt = 0, channels = 0, bps = 0;
    size_t data_off = 0, data_len = 0;
    bool have_fmt = false, have_data = false;

    size_t pos = 12;
    while (pos + 8 <= len) {
        uint32_t csz = rd_u32le(data + pos + 4);
        if ((uint64_t)pos + 8 + csz > len) break;
        if (memcmp(data + pos, "fmt ", 4) == 0 && csz >= 16) {
            audio_fmt = rd_u16le(data + pos + 8);
            channels  = rd_u16le(data + pos + 10);
            bps       = rd_u16le(data + pos + 22);
            have_fmt = true;
        } else if (memcmp(data + pos, "data", 4) == 0) {
            data_off = pos + 8;
            data_len = csz;
            have_data = true;
            break;
        }
        pos += 8 + csz + (csz & 1);
    }

    if (!have_fmt || !have_data || audio_fmt != 1 || bps != 16 || (channels != 1 && channels != 2))
        return false;
    size_t frame_sz = (size_t)channels * 2;
    if (data_len < frame_sz * 32 || (data_len % frame_sz) != 0) return false;
    size_t nframes = data_len / frame_sz;

    /* Each channel ends on a byte boundary. Append directly to one stream. */
    kram_buf_t encoded, skel;
    buf_init_cap(&encoded, data_len);
    size_t first = 0;
    for (int c = 0; c < channels; c++) {
        if (!encode_audio_channel(data + data_off, nframes, channels, c, &encoded)) {
            buf_free(&encoded);
            return false;
        }
        if (!c) first = encoded.len;
    }
    buf_init_cap(&skel, len - data_len);
    buf_append(&skel, data, data_off);
    buf_append(&skel, data + data_off + data_len, len - data_off - data_len);
    tx_out_init(out, TX_WAV_PCM);
    buf_push(&out->meta, (uint8_t)channels);
    buf_write_uvarint(&out->meta, data_off);
    buf_write_uvarint(&out->meta, nframes);
    buf_write_uvarint(&out->meta, first);
    buf_write_uvarint(&out->meta, encoded.len - first);
    tx_out_add_stream(out, SCLASS_SKELETON, &skel);
    tx_out_add_stream(out, SCLASS_AUDIO_RESIDUALS, &encoded);
    return true;
}

bool tx_wav_inverse(const uint8_t *meta, size_t mlen, const kram_buf_t *streams, size_t ns, kram_buf_t *out) {
    if (ns != 2 || mlen < 4) return false;
    size_t mpos = 0;
    uint8_t channels = meta[mpos++];
    uint64_t data_off = 0, nframes = 0, b0len = 0, b1len = 0;
    if (!buf_read_uvarint(meta, mlen, &mpos, &data_off)) return false;
    if (!buf_read_uvarint(meta, mlen, &mpos, &nframes)) return false;
    if (!buf_read_uvarint(meta, mlen, &mpos, &b0len)) return false;
    if (!buf_read_uvarint(meta, mlen, &mpos, &b1len)) return false;
    if ((channels != 1 && channels != 2) || nframes > 128u * 1024 * 1024 ||
        streams[0].len < data_off || b0len > streams[1].len || b1len != streams[1].len - b0len) return false;

    uint64_t min_bytes = (nframes + 7) / 8;
    if (mpos != mlen || !nframes || b0len < min_bytes ||
        (channels == 2 ? b1len < min_bytes : b1len != 0)) return false;

    bsr_t br[2] = {
        { streams[1].data, (size_t)b0len, 0, 0, 0 },
        { streams[1].data + b0len, (size_t)b1len, 0, 0, 0 }
    };
    int32_t blk[2][WAV_BLK];
    size_t pcm_bytes = (size_t)nframes * channels * 2;
    if (streams[0].len > SIZE_MAX - pcm_bytes) return false;
    size_t total = streams[0].len + pcm_bytes;
    if (!out->cap) buf_init_cap(out, total);
    else buf_reserve(out, total);
    uint8_t *dest = out->data + out->len;
    uint8_t *pcm = dest + data_off;
    while (nframes) {
        size_t n = nframes > WAV_BLK ? WAV_BLK : (size_t)nframes;
        for (int c = 0; c < channels; c++)
            if (!decode_audio_block(&br[c], n, blk[c])) return false;
        for (size_t i = 0; i < n; i++) {
            int32_t left = blk[0][i], right = 0;
            if (channels == 2) {
                right = left - floor_div2(blk[1][i]);
                left = right + blk[1][i];
            }
            if (left < INT16_MIN || left > INT16_MAX || right < INT16_MIN || right > INT16_MAX)
                return false;
            *pcm++ = (uint8_t)left;
            *pcm++ = (uint8_t)((uint16_t)left >> 8);
            if (channels == 2) {
                *pcm++ = (uint8_t)right;
                *pcm++ = (uint8_t)((uint16_t)right >> 8);
            }
        }
        nframes -= n;
    }
    /* Only zero padding can remain in the last byte of each channel. */
    for (int c = 0; c < channels; c++)
        if (br[c].pos != br[c].len || br[c].bits >= 8 || br[c].acc) return false;

    if (data_off) memcpy(dest, streams[0].data, (size_t)data_off);
    if (streams[0].len > data_off)
        memcpy(pcm, streams[0].data + data_off, streams[0].len - (size_t)data_off);
    out->len += total;
    return true;
}

/* ============================================================================
 * Float32 / Float64 6-Mode Adaptive Predictor + Byte-Transpose Transform
 * ============================================================================ */
static inline uint64_t f32_to_sortable(uint32_t u) {
    uint32_t mask = (u & 0x80000000u) ? 0xFFFFFFFFu : 0x80000000u;
    return (uint64_t)(u ^ mask);
}
static inline uint32_t sortable_to_f32(uint32_t u) {
    uint32_t mask = (u & 0x80000000u) ? 0x80000000u : 0xFFFFFFFFu;
    return u ^ mask;
}
static inline uint64_t f64_to_sortable(uint64_t u) {
    uint64_t mask = (u & 0x8000000000000000ULL) ? 0xFFFFFFFFFFFFFFFFULL : 0x8000000000000000ULL;
    return u ^ mask;
}
static inline uint64_t sortable_to_f64(uint64_t u) {
    uint64_t mask = (u & 0x8000000000000000ULL) ? 0x8000000000000000ULL : 0xFFFFFFFFFFFFFFFFULL;
    return u ^ mask;
}

static void float_apply_mode(const uint8_t *data, size_t n, int elem, int mode, uint8_t *dst) {
    /* First compute residual array, then transpose bytes (MSB plane first) */
    uint8_t *tmp = (uint8_t *)malloc(n * (size_t)elem);
    if (elem == 4) {
        uint32_t p1 = 0, p2 = 0, p3 = 0;
        float fp1 = 0.0f, fp2 = 0.0f;
        for (size_t i = 0; i < n; i++) {
            uint32_t raw = rd_u32le(data + i * 4);
            uint32_t outv = raw;
            if (mode == 1) {
                outv = raw ^ p1;
                p1 = raw;
            } else if (mode == 2 || mode == 3 || mode == 4) {
                uint32_t s = (uint32_t)f32_to_sortable(raw);
                uint32_t pred = (mode == 2) ? p1 :
                                (mode == 3) ? (2u * p1 - p2) :
                                              (3u * p1 - 3u * p2 + p3);
                outv = (i < (size_t)(mode - 1)) ? s : (s - pred);
                p3 = p2; p2 = p1; p1 = s;
            } else if (mode == 5) {
                float f; memcpy(&f, &raw, 4);
                float pf = (i >= 2) ? (2.0f * fp1 - fp2) : ((i == 1) ? fp1 : 0.0f);
                uint32_t pu; memcpy(&pu, &pf, 4);
                outv = raw ^ pu;
                fp2 = fp1; fp1 = f;
            }
            wr_u32le(tmp + i * 4, outv);
        }
    } else {
        uint64_t p1 = 0, p2 = 0, p3 = 0;
        double fp1 = 0.0, fp2 = 0.0;
        for (size_t i = 0; i < n; i++) {
            uint64_t raw = rd_u64le(data + i * 8);
            uint64_t outv = raw;
            if (mode == 1) {
                outv = raw ^ p1;
                p1 = raw;
            } else if (mode == 2 || mode == 3 || mode == 4) {
                uint64_t s = f64_to_sortable(raw);
                uint64_t pred = (mode == 2) ? p1 :
                                (mode == 3) ? (2ULL * p1 - p2) :
                                              (3ULL * p1 - 3ULL * p2 + p3);
                outv = (i < (size_t)(mode - 1)) ? s : (s - pred);
                p3 = p2; p2 = p1; p1 = s;
            } else if (mode == 5) {
                double f; memcpy(&f, &raw, 8);
                double pf = (i >= 2) ? (2.0 * fp1 - fp2) : ((i == 1) ? fp1 : 0.0);
                uint64_t pu; memcpy(&pu, &pf, 8);
                outv = raw ^ pu;
                fp2 = fp1; fp1 = f;
            }
            for (int b = 0; b < 8; b++) tmp[i * 8 + b] = (uint8_t)(outv >> (b * 8));
        }
    }
    /* Byte-plane transpose (MSB plane first for best LZ/rANS locality) */
    for (int b = 0; b < elem; b++) {
        uint8_t *plane = dst + (size_t)(elem - 1 - b) * n;
        for (size_t i = 0; i < n; i++) plane[i] = tmp[i * (size_t)elem + b];
    }
    free(tmp);
}

static double estimate_shannon_bytes(const uint8_t *buf, size_t n, uint32_t *pairs) {
    uint32_t cnt[256] = {0};
    /* Large samples can also estimate how well the preceding byte
     * predicts the next one. Use H(pair) - H(previous) in that case. */
    if (pairs) {
        memset(pairs, 0, 65536 * sizeof(*pairs));
        for (size_t i = 1; i < n; i++) {
            cnt[buf[i - 1]]++;
            pairs[rd_u16le(buf + i - 1)]++;
        }
    } else {
        for (size_t i = 0; i < n; i++) cnt[buf[i]]++;
    }
    double h = 0.0;
    for (size_t i = 0; i < 256; i++)
        if (cnt[i] > 1) h += cnt[i] * log2((double)cnt[i]);
    if (!pairs) return ((double)n * log2((double)n) - h) / 8.0;
    for (size_t i = 0; i < 65536; i++)
        if (pairs[i] > 1) h -= pairs[i] * log2((double)pairs[i]);
    return h / 8.0;
}

bool tx_float_forward(const uint8_t *data, size_t len, int elem_size, kram_tx_out_t *out) {
    if ((elem_size != 4 && elem_size != 8) || len < (size_t)elem_size * 16) return false;
    size_t n = len / (size_t)elem_size;
    size_t rem = len % (size_t)elem_size;

    /* Evaluate all 6 modes on sample (up to 65536 elements) via plane entropy */
    size_t sample_n = n < 65536 ? n : 65536;
    uint8_t *sample_buf = (uint8_t *)malloc(sample_n * (size_t)elem_size);
    if (!sample_buf) return false;
    uint32_t *pairs = sample_n == 65536 ? malloc(65536 * sizeof(*pairs)) : NULL;
    int best_mode = 0;
    double best_score = 1e30;
    for (int m = 0; m < 6; m++) {
        float_apply_mode(data, sample_n, elem_size, m, sample_buf);
        double score = 0.0;
        for (int b = 0; b < elem_size; b++) {
            score += estimate_shannon_bytes(sample_buf + (size_t)b * sample_n, sample_n, pairs);
        }
        if (score < best_score) { best_score = score; best_mode = m; }
    }
    free(pairs);
    free(sample_buf);

    kram_buf_t planes;
    buf_init_cap(&planes, len);
    float_apply_mode(data, n, elem_size, best_mode, planes.data);
    planes.len = n * (size_t)elem_size;
    if (rem > 0) buf_append(&planes, data + n * (size_t)elem_size, rem);

    tx_out_init(out, TX_FLOAT_SHUF);
    buf_push(&out->meta, (uint8_t)elem_size);
    buf_push(&out->meta, (uint8_t)best_mode);
    buf_write_uvarint(&out->meta, n);
    buf_write_uvarint(&out->meta, rem);

    tx_out_add_stream(out, SCLASS_FLOAT_PLANES, &planes);
    return true;
}

bool tx_float_inverse(const uint8_t *meta, size_t mlen, const kram_buf_t *streams, size_t ns, kram_buf_t *out) {
    if (ns != 1 || mlen < 4) return false;
    int elem = meta[0];
    int mode = meta[1];
    size_t mpos = 2;
    uint64_t n = 0, rem = 0;
    if (!buf_read_uvarint(meta, mlen, &mpos, &n)) return false;
    if (!buf_read_uvarint(meta, mlen, &mpos, &rem)) return false;
    if ((elem != 4 && elem != 8) || n != streams[0].len / (size_t)elem ||
        rem != streams[0].len % (size_t)elem) return false;

    const uint8_t *src = streams[0].data;
    buf_reserve(out, streams[0].len);

    if (elem == 4) {
        uint32_t p1 = 0, p2 = 0, p3 = 0;
        float fp1 = 0.0f, fp2 = 0.0f;
        for (size_t i = 0; i < (size_t)n; i++) {
            uint32_t v = 0;
            for (int b = 0; b < 4; b++) {
                v |= ((uint32_t)src[(size_t)(3 - b) * (size_t)n + i]) << (b * 8);
            }
            uint32_t raw = v;
            if (mode == 1) {
                raw = v ^ p1;
                p1 = raw;
            } else if (mode == 2 || mode == 3 || mode == 4) {
                uint32_t pred = (mode == 2) ? p1 :
                                (mode == 3) ? (2u * p1 - p2) :
                                              (3u * p1 - 3u * p2 + p3);
                uint32_t s = (i < (size_t)(mode - 1)) ? v : (v + pred);
                raw = sortable_to_f32(s);
                p3 = p2; p2 = p1; p1 = s;
            } else if (mode == 5) {
                float pf = (i >= 2) ? (2.0f * fp1 - fp2) : ((i == 1) ? fp1 : 0.0f);
                uint32_t pu; memcpy(&pu, &pf, 4);
                raw = v ^ pu;
                float f; memcpy(&f, &raw, 4);
                fp2 = fp1; fp1 = f;
            }
            buf_append_u32le(out, raw);
        }
    } else {
        uint64_t p1 = 0, p2 = 0, p3 = 0;
        double fp1 = 0.0, fp2 = 0.0;
        for (size_t i = 0; i < (size_t)n; i++) {
            uint64_t v = 0;
            for (int b = 0; b < 8; b++) {
                v |= ((uint64_t)src[(size_t)(7 - b) * (size_t)n + i]) << (b * 8);
            }
            uint64_t raw = v;
            if (mode == 1) {
                raw = v ^ p1;
                p1 = raw;
            } else if (mode == 2 || mode == 3 || mode == 4) {
                uint64_t pred = (mode == 2) ? p1 :
                                (mode == 3) ? (2ULL * p1 - p2) :
                                              (3ULL * p1 - 3ULL * p2 + p3);
                uint64_t s = (i < (size_t)(mode - 1)) ? v : (v + pred);
                raw = sortable_to_f64(s);
                p3 = p2; p2 = p1; p1 = s;
            } else if (mode == 5) {
                double pf = (i >= 2) ? (2.0 * fp1 - fp2) : ((i == 1) ? fp1 : 0.0);
                uint64_t pu; memcpy(&pu, &pf, 8);
                raw = v ^ pu;
                double f; memcpy(&f, &raw, 8);
                fp2 = fp1; fp1 = f;
            }
            buf_append_u64le(out, raw);
        }
    }
    if (rem > 0) buf_append(out, src + (size_t)n * (size_t)elem, (size_t)rem);
    return true;
}
