#include "kram.h"
#include "zstd.h"
#ifndef LZMA_API_STATIC
#define LZMA_API_STATIC
#endif
#include "lzma.h"

/* ============================================================================
 * KRAM Pure C Compression Backends: Zstd, LZMA2, Order-0/1 rANS, Neural GPU
 * ============================================================================ */

typedef struct {
    kram_prog_span_t *span;
    uint64_t          mult;
    uint64_t          reported;
    bool              binary;
} backend_prog_cb_t;

static void backend_prog_credit(backend_prog_cb_t *cb, uint64_t delta_bytes) {
    if (cb && cb->span && cb->mult > 0 && delta_bytes > 0) {
        cb->reported += delta_bytes;
        kram_prog_span_add(cb->span, delta_bytes * cb->mult);
    }
}

static bool zstd_compress_frame(ZSTD_CCtx *cctx, const uint8_t *src, size_t len, kram_buf_t *dst) {
    size_t bound = ZSTD_compressBound(len);
    if (!bound || ZSTD_isError(bound) || bound > SIZE_MAX - dst->len) return false;
    /* The bound is just over 8 MiB for a full block. Avoid rounding it up to 16 MiB per worker. */
    if (dst->cap < dst->len + bound) {
        uint8_t *p = (uint8_t *)realloc(dst->data, dst->len + bound);
        if (!p) return false;
        dst->data = p;
        dst->cap = dst->len + bound;
    }
    size_t res = ZSTD_compress2(cctx, dst->data + dst->len, bound, src, len);
    if (ZSTD_isError(res)) return false;
    dst->len += res;
    return true;
}

/* The standalone encoder can use internal workers. Archive blocks already
 * run on their own workers, so they do not need another set of buffers. */
static void zstd_frame_workers(ZSTD_CCtx *cctx, size_t len, int threads) {
    if (len >= 2 * 1024 * 1024 && kram_cpu_count() > 1) {
        size_t jobs = 1 + (len - 1) / (8 * 1024 * 1024);
        if (threads > 8) threads = 8;
        if ((size_t)threads > jobs) threads = (int)jobs;
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_nbWorkers, threads);
    }
}

/* Sample by content so the two copies need not align. Scale the sample
 * rate to keep the position table bounded even on a large input. */
static bool repeated_bytes(const uint8_t *src, size_t len, size_t distance) {
    /* A short repeat rules out random data. Require a longer phrase to
     * justify growing a multi-megabyte dictionary for distant matches. */
    size_t width = distance ? 32 : 8;
    uint32_t *seen = calloc(1u << 18, sizeof(*seen));
    if (!seen) return true; /* Keep the full search if the probe fails. */
    uint32_t mask = 31;
    while (len / (mask + 1) > (1u << 18)) mask = 2 * mask + 1;
    bool found = false;
    for (size_t i = 0; i + width <= len; i++) {
        uint64_t word = rd_u64le(src + i), h = word * 0x9e3779b185ebca87ULL;
        if ((h >> 32) & mask) continue;
        size_t j = h >> 46;
        if (seen[j] && i + 1 - seen[j] >= distance && !memcmp(src + seen[j] - 1, src + i, width)) {
            found = true;
            break;
        }
        seen[j] = (uint32_t)i + 1;
    }
    free(seen);
    return found;
}

/* Avoid opening large match tables for high-entropy binary blocks.
 * Every 128 KiB must resemble independent bytes and resist a Zstd trial.
 * Also check adjacent pairs and sampled long-distance repeats so a random
 * prefix or repeated compressed assets do not suppress the normal search. */
static bool dense_binary(const uint8_t *src, size_t len) {
    if (len < 1024u * 1024 || len > UINT32_MAX) return false;
    const size_t block = 128u * 1024;
    uint32_t *pairs = NULL;
    size_t bound = ZSTD_compressBound(block);
    uint8_t *tmp = malloc(bound);
    ZSTD_CCtx *test = ZSTD_createCCtx();
    bool dense = false;
    if (!tmp || !test) goto done;
    for (size_t base = 0; base < len; base += block) {
        size_t n = len - base < block ? len - base : block;
        uint32_t bins[256] = {0};
        for (size_t i = base; i < base + n; i++) bins[src[i]]++;
        uint64_t sum = 0;
        for (size_t i = 0; i < 256; i++) sum += (uint64_t)bins[i] * bins[i];
        /* Pearson chi-squared limits for 256 bytes and 65536 byte pairs,
         * each about six standard deviations above its expected value. */
        if (n >= 4096 && 256 * sum > (uint64_t)n * (n + 384)) goto done;
        size_t res = ZSTD_compressCCtx(test, tmp, bound, src + base, n, 3);
        if (ZSTD_isError(res) || res < n) goto done;
    }
    pairs = calloc(65536, sizeof(*pairs));
    if (!pairs) goto done;
    for (size_t i = 1; i < len; i++) pairs[rd_u16le(src + i - 1)]++;
    double sum = 0;
    for (size_t i = 0; i < 65536; i++) sum += (double)pairs[i] * pairs[i];
    if (sum * 65536 > (double)(len - 1) * (len - 1 + 67584)) goto done;
    dense = !repeated_bytes(src, len, 0);
done:
    ZSTD_freeCCtx(test);
    free(tmp);
    free(pairs);
    return dense;
}

bool zstd_compress_block(void **context, const uint8_t *src, size_t len, int level, kram_buf_t *dst) {
    dst->len = 0;
    if (dense_binary(src, len)) return true; /* Store the original block. */
    if (!*context) *context = ZSTD_createCCtx();
    ZSTD_CCtx *cctx = (ZSTD_CCtx *)*context;
    if (!cctx || ZSTD_isError(ZSTD_CCtx_reset(cctx, ZSTD_reset_session_and_parameters)) ||
        ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_compressionLevel, level))) return false;
    /* Max runs one search per frame with 8 MiB and 4 MiB match tables. */
    if (level >= 17 &&
        (ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_chainLog, 21)) ||
         ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_hashLog, 20)))) return false;
    return zstd_compress_frame(cctx, src, len, dst);
}

void zstd_free_block_context(void *context) {
    ZSTD_freeCCtx((ZSTD_CCtx *)context);
}

static bool zstd_compress_buf_prog(const uint8_t *src, size_t len, int level, bool ldm,
                                   kram_buf_t *dst, backend_prog_cb_t *cb) {
    ZSTD_CCtx *cctx = ZSTD_createCCtx();
    if (!cctx) return false;

    ZSTD_CCtx_setParameter(cctx, ZSTD_c_compressionLevel, level);
    if (ldm && len >= 65536) {
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_enableLongDistanceMatching, 1);
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_windowLog, 27);
    }
    if (cb && ldm && len >= 65536) {
        /* Leave the standalone comparison codec at its normal settings.
         * Bucket competitors share a memory budget with LZMA. */
        bool wide = cb->binary && len >= 2u * 1024 * 1024;
        int hash_log = wide ? 20 : cb->binary ? 19 : 17;
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_chainLog, wide ? 22 : hash_log + 1);
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_hashLog, hash_log);
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_ldmHashLog, wide ? 18 : 15);
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_ldmHashRateLog, wide ? 7 : level >= 19 ? 4 : 5);
    } else if (!cb) {
        zstd_frame_workers(cctx, len, kram_cpu_count());
    }

    /* Use the input directly for Fast and for the wider binary search. */
    if (!ldm || !cb || cb->binary || !cb->span || !kram_progress_active() || len < 262144) {
        bool ok = zstd_compress_frame(cctx, src, len, dst);
        ZSTD_freeCCtx(cctx);
        backend_prog_credit(cb, (uint64_t)len);
        return ok;
    }

    ZSTD_CCtx_setPledgedSrcSize(cctx, (unsigned long long)len);
    size_t out_chunk = ZSTD_CStreamOutSize();
    if (out_chunk < 131072) out_chunk = 131072;

    size_t offset = 0;
    while (offset < len) {
        size_t slice = len - offset;
        if (slice > 262144) slice = 262144;
        ZSTD_inBuffer in = { src + offset, slice, 0 };
        ZSTD_EndDirective directive = (offset + slice == len) ? ZSTD_e_end : ZSTD_e_continue;
        size_t prev_pos = 0;
        for (;;) {
            buf_reserve(dst, out_chunk);
            ZSTD_outBuffer out = { dst->data + dst->len, dst->cap - dst->len, 0 };
            size_t ret = ZSTD_compressStream2(cctx, &out, &in, directive);
            if (ZSTD_isError(ret)) {
                ZSTD_freeCCtx(cctx);
                return false;
            }
            dst->len += out.pos;
            if (in.pos > prev_pos) {
                backend_prog_credit(cb, (uint64_t)(in.pos - prev_pos));
                prev_pos = in.pos;
            }
            if (directive == ZSTD_e_end) {
                if (ret == 0) break;
            } else {
                if (in.pos == in.size) break;
            }
        }
        offset += slice;
    }

    ZSTD_freeCCtx(cctx);
    return true;
}

bool zstd_compress_buf(const uint8_t *src, size_t len, int level, bool ldm, kram_buf_t *dst) {
    return zstd_compress_buf_prog(src, len, level, ldm, dst, NULL);
}

static bool zstd_decode(const uint8_t *src, size_t len, kram_buf_t *dst, size_t limit) {
    unsigned long long content_size = ZSTD_getFrameContentSize(src, len);
    if (content_size != ZSTD_CONTENTSIZE_UNKNOWN && content_size != ZSTD_CONTENTSIZE_ERROR) {
        if (content_size > limit) return false;
        buf_reserve(dst, (size_t)content_size);
        size_t res = ZSTD_decompress(dst->data + dst->len, (size_t)content_size, src, len);
        if (ZSTD_isError(res)) return false;
        dst->len += res;
        return true;
    }
    /* Streaming fallback if frame size unknown */
    ZSTD_DCtx *dctx = ZSTD_createDCtx();
    if (!dctx) return false;
    ZSTD_DCtx_setParameter(dctx, ZSTD_d_windowLogMax, 27);
    ZSTD_inBuffer in = { src, len, 0 };
    uint8_t tmp[65536];
    bool ok = false;
    while (in.pos < in.size) {
        ZSTD_outBuffer out = { tmp, sizeof(tmp), 0 };
        size_t r = ZSTD_decompressStream(dctx, &out, &in);
        if (ZSTD_isError(r) || out.pos > limit - dst->len) break;
        if (out.pos > 0) buf_append(dst, tmp, out.pos);
        if (r == 0) { ok = in.pos == in.size; break; }
    }
    ZSTD_freeDCtx(dctx);
    return ok;
}

static bool lzma2_compress_buf_prog(const uint8_t *src, size_t len, int level, kram_buf_t *dst,
                                    backend_prog_cb_t *cb, int threads, kram_sclass_t sc, uint32_t window) {
    uint32_t preset = (uint32_t)(level < 0 ? 0 : (level > 9 ? 9 : level));
    lzma_stream strm = LZMA_STREAM_INIT;
    lzma_ret ret;

    /* A match cannot start before the start of the input. Size the match
     * finder and the advertised decoder dictionary to the actual stream. */
    lzma_options_lzma options;
    if (lzma_lzma_preset(&options, preset)) return false;
    if (len < options.dict_size)
        options.dict_size = len < LZMA_DICT_SIZE_MIN ? LZMA_DICT_SIZE_MIN : (uint32_t)len;
    if (window && options.dict_size >= window) {
        /* Both text and transposed byte planes lack word alignment.
         * Use more literal contexts and a deeper phrase search on text. */
        options.dict_size = window;
        options.pb = 0;
        bool text = sc == SCLASS_TEXT_PROSE;
        options.lc = text ? 4 : 1;
        options.nice_len = text ? 192 : 96;
        options.depth = text ? 144 : 64;
    }
    lzma_filter filters[] = { { LZMA_FILTER_LZMA2, &options }, { LZMA_VLI_UNKNOWN, NULL } };
    /* The threaded preset-6 encoder makes 24 MiB blocks. For a single
     * block the buffer encoder writes the same sized-block header without
     * having to stage another copy of the input on a worker. */
    if (!window && preset == 6 && len >= 8u * 1024 * 1024 && len <= 24u * 1024 * 1024) {
        size_t bound = lzma_stream_buffer_bound(len);
        if (!bound) return false;
        if (!dst->cap) buf_init_cap(dst, bound);
        else buf_reserve(dst, bound);
        ret = lzma_stream_buffer_encode(filters, LZMA_CHECK_NONE, NULL, src, len,
                                        dst->data, &dst->len, dst->cap);
        backend_prog_credit(cb, len);
        return ret == LZMA_OK;
    }
    if (!window && len >= 8u * 1024 * 1024 && preset <= 6) {
        lzma_mt mt;
        memset(&mt, 0, sizeof(mt));
        mt.preset = preset;
        mt.check = LZMA_CHECK_NONE;
        mt.threads = threads > 1 ? 2u : 1u;
        ret = lzma_stream_encoder_mt(&strm, &mt);
    } else {
        ret = lzma_stream_encoder(&strm, filters, LZMA_CHECK_NONE);
    }
    if (ret != LZMA_OK) return false;

    bool report_chunks = (cb && cb->span && kram_progress_active() && len >= 262144);
    uint8_t outbuf[65536];

    if (!report_chunks) {
        strm.next_in = src;
        strm.avail_in = len;
        while (1) {
            strm.next_out = outbuf;
            strm.avail_out = sizeof(outbuf);
            ret = lzma_code(&strm, LZMA_FINISH);
            size_t have = sizeof(outbuf) - strm.avail_out;
            if (have > 0) buf_append(dst, outbuf, have);
            if (ret == LZMA_STREAM_END) break;
            if (ret != LZMA_OK) {
                lzma_end(&strm);
                return false;
            }
        }
        lzma_end(&strm);
        backend_prog_credit(cb, (uint64_t)len);
        return true;
    }

    size_t offset = 0;
    while (offset < len) {
        size_t slice = len - offset;
        if (slice > 262144) slice = 262144;
        strm.next_in = src + offset;
        strm.avail_in = slice;
        lzma_action act = (offset + slice == len) ? LZMA_FINISH : LZMA_RUN;
        while (1) {
            strm.next_out = outbuf;
            strm.avail_out = sizeof(outbuf);
            ret = lzma_code(&strm, act);
            size_t have = sizeof(outbuf) - strm.avail_out;
            if (have > 0) buf_append(dst, outbuf, have);
            if (strm.total_in > cb->reported) backend_prog_credit(cb, strm.total_in - cb->reported);
            if (act == LZMA_FINISH) {
                if (ret == LZMA_STREAM_END) break;
            } else {
                if (strm.avail_in == 0 && ret == LZMA_OK) break;
            }
            if (ret != LZMA_OK) {
                lzma_end(&strm);
                return false;
            }
        }
        offset += slice;
    }
    lzma_end(&strm);
    return true;
}

bool lzma2_compress_buf(const uint8_t *src, size_t len, int level, kram_buf_t *dst) {
    return lzma2_compress_buf_prog(src, len, level, dst, NULL, kram_cpu_count(), SCLASS_RAW_BINARY, 0);
}

/* Large XZ buckets can feed the decoder straight from the archive. Keep
 * checking the exact compressed length, including bytes still on disk. */
static bool lzma_decode(FILE *fp, const uint8_t *src, size_t len, kram_buf_t *dst, size_t limit) {
    lzma_stream strm = LZMA_STREAM_INIT;
    lzma_ret ret = lzma_stream_decoder(&strm, 128u * 1024 * 1024, 0);
    if (ret != LZMA_OK) return false;
    uint8_t input[65536], output[65536];
    size_t remaining = fp ? len : 0;
    strm.next_in = src;
    strm.avail_in = fp ? 0 : len;
    bool ok = false;
    for (;;) {
        if (!strm.avail_in && remaining) {
            size_t n = remaining < sizeof(input) ? remaining : sizeof(input);
            if (fread(input, 1, n, fp) != n) break;
            remaining -= n;
            strm.next_in = input;
            strm.avail_in = n;
        }
        strm.next_out = output;
        strm.avail_out = sizeof(output);
        ret = lzma_code(&strm, remaining ? LZMA_RUN : LZMA_FINISH);
        size_t have = sizeof(output) - strm.avail_out;
        if (have > limit - dst->len) break;
        buf_append(dst, output, have);
        if (ret == LZMA_STREAM_END) {
            ok = !remaining && !strm.avail_in;
            break;
        }
        if (ret != LZMA_OK) break;
    }
    lzma_end(&strm);
    return ok;
}

bool lzma2_decode_file(FILE *fp, size_t len, kram_buf_t *dst, size_t expected) {
    return lzma_decode(fp, NULL, len, dst, expected) && dst->len == expected;
}

static bool wants_rans_compete(kram_sclass_t sc) {
    return (sc == SCLASS_COLUMN_NUMERIC || sc == SCLASS_COLUMN_SMALL_IDS ||
            sc == SCLASS_PIXEL_RESIDUALS || sc == SCLASS_FLOAT_PLANES ||
            sc == SCLASS_AUDIO_RESIDUALS || sc == SCLASS_PREFLATE_CORR);
}

static void backend_cpu_weights(kram_sclass_t sc, size_t len, kram_mode_t mode,
                                uint64_t *wz, uint64_t *wl, uint64_t *wr0, uint64_t *wr1) {
    *wz = 0; *wl = 0; *wr0 = 0; *wr1 = 0;
    if (len == 0) return;
    if (sc == SCLASS_JPEG_CODED) {
        *wz = 5;
        return;
    }
    *wz = (mode == MODE_FAST) ? 10 : ((mode == MODE_BALANCED) ? 25 : 30);
    if (mode != MODE_FAST) {
        bool use_lzma = (mode != MODE_BALANCED) ||
                        (sc != SCLASS_AUDIO_RESIDUALS && sc != SCLASS_RAW_BINARY);
        if (use_lzma) *wl = 65;
    }
    if (wants_rans_compete(sc)) {
        *wr0 = 4;
        if (mode != MODE_FAST && len >= 256) *wr1 = 6;
    }
}

uint64_t backend_cpu_work_units(kram_sclass_t sc, size_t len, kram_mode_t mode) {
    uint64_t wz, wl, wr0, wr1;
    backend_cpu_weights(sc, len, mode, &wz, &wl, &wr0, &wr1);
    return (uint64_t)len * (wz + wl + wr0 + wr1) + 4096ULL;
}

typedef struct {
    kram_codec_t codec;
    uint64_t weight;
    kram_buf_t data;
} cpu_candidate_t;

typedef struct {
    const uint8_t *raw;
    size_t len;
    kram_mode_t mode;
    kram_sclass_t sc;
    uint32_t window;
    kram_prog_span_t *span;
    int lzma_threads;
    cpu_candidate_t *candidates;
} cpu_competition_t;

static void compress_candidate(size_t index, void *arg) {
    const cpu_competition_t *ctx = (const cpu_competition_t *)arg;
    cpu_candidate_t *c = &ctx->candidates[index];
    if (!c->weight) return;

    backend_prog_cb_t cb = { ctx->span, c->weight, 0, ctx->sc == SCLASS_RAW_BINARY };
    bool jpeg = ctx->sc == SCLASS_JPEG_CODED;
    bool ok = false;
    switch (c->codec) {
        case CODEC_ZSTD: {
            int level = jpeg ? (ctx->mode == MODE_FAST ? 1 : 9) :
                        (ctx->mode == MODE_FAST ? 3 : (ctx->mode == MODE_BALANCED ? 15 : 19));
            /* Balanced relies on Zstd alone for untransformed binary data. */
            if (cb.binary && level == 15 && ctx->len >= 2u * 1024 * 1024) level = 17;
            ok = zstd_compress_buf_prog(ctx->raw, ctx->len, level,
                                        !jpeg && ctx->mode != MODE_FAST, &c->data, &cb);
            break;
        }
        case CODEC_LZMA2:
            ok = lzma2_compress_buf_prog(ctx->raw, ctx->len, ctx->mode == MODE_BALANCED ? 6 : 9,
                                         &c->data, &cb, ctx->lzma_threads, ctx->sc, ctx->window);
            break;
        case CODEC_RANS_O0:
            ok = rans_compress_o0(ctx->raw, ctx->len, &c->data);
            break;
        case CODEC_RANS_O1:
            ok = rans_compress_o1(ctx->raw, ctx->len, &c->data);
            break;
        default:
            break;
    }
    if (!ok || c->data.len >= ctx->len || (jpeg && ctx->len - c->data.len <= 16))
        buf_free(&c->data);
    /* Account for rANS and any encoder that stopped before consuming all input. */
    if (cb.reported < ctx->len) backend_prog_credit(&cb, ctx->len - cb.reported);
}

bool backend_compress_cpu_prog(kram_sclass_t sc, const uint8_t *raw, size_t len, kram_mode_t mode,
                               kram_codec_t *out_codec, kram_buf_t *out_data,
                               kram_prog_span_t *span, int max_threads, uint32_t window) {
    buf_init(out_data);
    *out_codec = CODEC_STORE;
    if (len == 0) {
        kram_prog_span_add(span, 4096ULL);
        return true;
    }

    uint64_t wz, wl, wr0, wr1;
    backend_cpu_weights(sc, len, mode, &wz, &wl, &wr0, &wr1);
    if ((sc == SCLASS_RAW_BINARY || sc == SCLASS_AUDIO_RESIDUALS) && dense_binary(raw, len)) {
        kram_prog_span_add(span, backend_cpu_work_units(sc, len, mode));
        return true;
    }
    if (sc == SCLASS_RAW_BINARY && wl && len >= 8u * 1024 * 1024 && len <= UINT32_MAX &&
        !repeated_bytes(raw, len, 2u * 1024 * 1024))
        window = 2u * 1024 * 1024;
    /* The fixed order preserves tie breaking regardless of which worker finishes first. */
    cpu_candidate_t trials[] = {
        { CODEC_ZSTD,    wz,  {0} },
        { CODEC_LZMA2,   wl,  {0} },
        { CODEC_RANS_O0, wr0, {0} },
        { CODEC_RANS_O1, wr1, {0} }
    };
    const size_t count = sizeof(trials) / sizeof(trials[0]);

    /* Larger rANS candidates have their own reverse buffers. Run those one at
     * a time after the two heavy codecs to bound peak memory per bucket. */
    size_t batch = len > 1024u * 1024 ? 2 : count;
    int workers = 0;
    for (size_t i = 0; i < batch; i++) if (trials[i].weight) workers++;
    if (max_threads < 1) max_threads = 1;
    if (workers > max_threads) workers = max_threads;
    if (len < 262144) workers = 1;

    cpu_competition_t ctx = { raw, len, mode, sc, window, span, max_threads - workers + 1, trials };
    if (workers > 1) kram_parallel_for(batch, workers, compress_candidate, &ctx);
    else batch = 0;

    size_t best_len = len;
    for (size_t i = 0; i < count; i++) {
        if (i >= batch) compress_candidate(i, &ctx);
        cpu_candidate_t *trial = &trials[i];
        if (trial->data.len && trial->data.len < best_len) {
            buf_free(out_data);
            *out_data = trial->data;
            *out_codec = trial->codec;
            best_len = trial->data.len;
        } else {
            buf_free(&trial->data);
        }
    }
    kram_prog_span_add(span, 4096ULL);
    return true;
}

bool backend_compress_cpu(kram_sclass_t sc, const uint8_t *raw, size_t len, kram_mode_t mode,
                          kram_codec_t *out_codec, kram_buf_t *out_data) {
    if (!backend_compress_cpu_prog(sc, raw, len, mode, out_codec, out_data, NULL, kram_cpu_count(), 0))
        return false;
    if (*out_codec == CODEC_STORE) buf_append(out_data, raw, len);
    return true;
}

bool zstd_decompress_buf(const uint8_t *src, size_t len, kram_buf_t *dst) {
    return zstd_decode(src, len, dst, 256u * 1024 * 1024);
}

bool lzma2_decompress_buf(const uint8_t *src, size_t len, kram_buf_t *dst) {
    return lzma_decode(NULL, src, len, dst, 256u * 1024 * 1024);
}

bool backend_decompress_cpu(kram_codec_t codec, const uint8_t *comp, size_t len,
                            kram_buf_t *out_raw, size_t limit) {
    if (out_raw->len) return false;
    switch (codec) {
        case CODEC_STORE:
            if (len > limit) return false;
            buf_append(out_raw, comp, len);
            return true;
        case CODEC_ZSTD:
            return zstd_decode(comp, len, out_raw, limit);
        case CODEC_LZMA2:
            return lzma_decode(NULL, comp, len, out_raw, limit);
        case CODEC_RANS_O0:
        case CODEC_RANS_O1: {
            size_t pos = codec == CODEC_RANS_O1 ? 1 : 0;
            uint64_t size;
            if (!buf_read_uvarint(comp, len, &pos, &size) || size > limit) return false;
            return codec == CODEC_RANS_O0 ? rans_decompress_o0(comp, len, out_raw)
                                          : rans_decompress_o1(comp, len, out_raw);
        }
        default:
            return false;
    }
}
