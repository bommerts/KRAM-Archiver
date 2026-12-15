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

/* Fixed-width text records commonly put their line endings at the same
 * position modulo 16. Allow for occasional headers and separators. */
static bool aligned_records(const uint8_t *sample) {
    size_t lines[16] = {0}, total = 0, peak = 0;
    for (size_t i = 0; i < 65536; i++) {
        if (sample[i] != '\n') continue;
        size_t hits = ++lines[i & 15];
        if (hits > peak) peak = hits;
        total++;
    }
    return total >= 16 && peak * 8 >= total * 7;
}

/* Each folder worker gets a short-lived search table. Tune its size to the
 * smaller blocks, so even Max can search on several cores at once. */
static bool folder_frame(const uint8_t *src, size_t len, kram_mode_t mode,
                         bool planes, kram_buf_t *dst) {
    dst->len = 0;
    int level = 1, table = 14, match = 7, target = 0, search = 1;
    ZSTD_strategy strategy = ZSTD_fast;
    if (mode == MODE_BALANCED) {
        /* A small table favours recent matches in numeric logs. Use two
         * match lengths for more varied data, including source code. */
        size_t n = len < 8192 ? len : 8192, digits = 0, lines = 0;
        for (size_t i = 0; i < n; i++) {
            digits += src[i] >= '0' && src[i] <= '9';
            lines += src[i] == '\n';
        }
        level = 3;
        if (lines >= 4 && digits * 8 > n) {
            table = 12;
            match = 6;
        } else {
            strategy = ZSTD_dfast;
            table = 15;
            match = 5;
        }
    } else if (mode != MODE_FAST) {
        if (dense_binary(src, len)) return true;
        level = 17;
        strategy = ZSTD_btopt;
        table = 17;
        match = 4;
        target = 64;
        /* Numeric byte planes have many short matches with identical prefixes. */
        if (planes) search = 4;
    }
    ZSTD_CCtx *cctx = ZSTD_createCCtx();
    if (!cctx) return false;
    bool ok = !ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_compressionLevel, level)) &&
              !ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_strategy, strategy)) &&
              !ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_hashLog, table)) &&
              !ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_chainLog, table)) &&
              !ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_minMatch, match)) &&
              !ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_searchLog, search)) &&
              !ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_targetLength, target)) &&
              zstd_compress_frame(cctx, src, len, dst);
    ZSTD_freeCCtx(cctx);
    return ok;
}

bool zstd_compress_folder_block(const uint8_t *src, size_t len, kram_mode_t mode,
                                bool planes, kram_buf_t *dst) {
    if (!folder_frame(src, len, mode, planes, dst)) return false;
    if ((mode == MODE_MAX || mode == MODE_NEURAL) && dst->len) {
        /* A deeper search can miss the short repeats that Balanced finds. */
        kram_buf_t other = {0};
        if (folder_frame(src, len, MODE_BALANCED, false, &other) && other.len && other.len < dst->len) {
            kram_buf_t swap = *dst;
            *dst = other;
            other = swap;
        }
        buf_free(&other);
    }
    return true;
}

bool zstd_compress_block(void **context, const uint8_t *src, size_t len, int level, kram_buf_t *dst) {
    dst->len = 0;
    if (dense_binary(src, len)) return true; /* Store the original block. */
    if (!*context) *context = ZSTD_createCCtx();
    ZSTD_CCtx *cctx = (ZSTD_CCtx *)*context;
    if (!cctx || ZSTD_isError(ZSTD_CCtx_reset(cctx, ZSTD_reset_session_and_parameters)) ||
        ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_compressionLevel, level))) return false;
    /* Neighbouring records already supply close matches. Check both
     * ends of the block before using smaller search tables. */
    if (level >= 7 && len >= 2u * 1024 * 1024 && aligned_records(src) &&
        aligned_records(src + len - 65536)) {
        if (ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_hashLog, 17)) ||
            ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_chainLog, 17)) ||
            ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_searchLog, level == 7 ? 2 : 1)) ||
            (level == 7 && ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_minMatch, 6)))) return false;
    } else if (level == 7 && len >= 2u * 1024 * 1024) {
        /* Look across the whole block with a short search at each probe. */
        if (ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_strategy, ZSTD_lazy2)) ||
            ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_windowLog, 23)) ||
            ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_searchLog, 2))) return false;
    } else if (level >= 17 &&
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

/* LZMA2 chunks can reset their coding state and continue reading from
 * the dictionary. Give each worker the actual preceding bytes the
 * decoder will have. Only the final chunk needs an end marker. */
typedef struct {
    const uint8_t *src;
    size_t len, step, overlap;
    lzma_options_lzma options;
    kram_buf_t *parts;
    kram_prog_span_t *span;
    uint64_t weight;
} lzma_jobs_t;

static void compress_piece(size_t i, lzma_jobs_t *jobs) {
    size_t offset = i * jobs->step;
    size_t n = jobs->len - offset;
    if (n > jobs->step) n = jobs->step;
    size_t history = offset < jobs->overlap ? offset : jobs->overlap;
    lzma_options_lzma opt = jobs->options;
    opt.preset_dict = history ? jobs->src + offset - history : NULL;
    opt.preset_dict_size = (uint32_t)history;
    lzma_filter filters[] = {{ LZMA_FILTER_LZMA2, &opt }, { LZMA_VLI_UNKNOWN, NULL }};
    kram_buf_t *part = &jobs->parts[i];
    /* Raw LZMA2 has no API for its exact bound. Retry a short output
     * buffer once, then let the other codecs compete if this part fails. */
    size_t cap = n + 1024;
    for (int attempt = 0; attempt < 2; attempt++, cap *= 2) {
        part->data = malloc(cap);
        if (!part->data) break;
        lzma_ret ret = lzma_raw_buffer_encode(filters, NULL, jobs->src + offset, n,
                                              part->data, &part->len, cap);
        if (ret == LZMA_OK && part->len && !part->data[part->len - 1]) break;
        buf_free(part);
        if (ret != LZMA_BUF_ERROR) break;
    }
    kram_prog_span_add(jobs->span, n * jobs->weight);
}

/* Store one standard XZ block, so the v3 reader needs no special handling. */
static bool wrap_pieces(lzma_jobs_t *jobs, size_t count, size_t limit, kram_buf_t *dst) {
    lzma_filter filters[] = {{ LZMA_FILTER_LZMA2, &jobs->options }, { LZMA_VLI_UNKNOWN, NULL }};
    lzma_block block = {0};
    block.filters = filters;
    block.uncompressed_size = jobs->len;
    block.compressed_size = 1;
    for (size_t i = 0; i < count; i++) {
        if (!jobs->parts[i].len) return false;
        block.compressed_size += jobs->parts[i].len - 1;
    }
    if (lzma_block_header_size(&block) != LZMA_OK) return false;
    lzma_stream_flags flags = {0};
    uint8_t header[LZMA_STREAM_HEADER_SIZE], bh[LZMA_BLOCK_HEADER_SIZE_MAX];
    if (lzma_stream_header_encode(&flags, header) != LZMA_OK ||
        lzma_block_header_encode(&block, bh) != LZMA_OK) return false;
    lzma_index *index = lzma_index_init(NULL);
    if (!index) return false;
    /* One index record has two variable-length integers, padding and a CRC. */
    uint8_t record[64], footer[LZMA_STREAM_HEADER_SIZE];
    size_t size = 0;
    bool ok = lzma_index_append(index, NULL, lzma_block_unpadded_size(&block), jobs->len) == LZMA_OK &&
              lzma_index_buffer_encode(index, record, &size, sizeof(record)) == LZMA_OK;
    lzma_index_end(index, NULL);
    flags.backward_size = size;
    if (!ok || lzma_stream_footer_encode(&flags, footer) != LZMA_OK) return false;

    size_t cap = (size_t)lzma_block_total_size(&block) + sizeof(header) + size + sizeof(footer);
    /* Avoid holding a second copy when STORE or Zstd already wins. */
    if (cap >= limit) return false;
    dst->data = malloc(cap);
    if (!dst->data) return false;
    dst->cap = cap;
    buf_append(dst, header, sizeof(header));
    buf_append(dst, bh, block.header_size);
    for (size_t i = 0; i < count; i++) buf_append(dst, jobs->parts[i].data, jobs->parts[i].len - 1);
    buf_push(dst, 0);
    while (dst->len & 3) buf_push(dst, 0);
    buf_append(dst, record, size);
    buf_append(dst, footer, sizeof(footer));
    return true;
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

/* Also the tie-breaking order for candidates with equal lengths. */
enum { TRY_ZSTD, TRY_LZMA2, TRY_RANS_O0, TRY_RANS_O1, NUM_TRIALS };

typedef struct {
    const uint8_t *raw;
    size_t len;
    kram_mode_t mode;
    kram_sclass_t sc;
    uint32_t window;
    kram_prog_span_t *span;
    int lzma_threads;
    cpu_candidate_t candidates[NUM_TRIALS];
    size_t rans_limit;
    bool fast_zstd;
} cpu_competition_t;

/* Give each worker the suffix of the history the decoder will have
 * at this offset. KiB-aligned cuts also preserve LZMA position contexts. */
static bool setup_pieces(const cpu_competition_t *ctx, lzma_jobs_t *jobs) {
    if (ctx->len < 2u * 1024 * 1024) return false;
    bool high = ctx->mode == MODE_MAX;
    lzma_options_lzma opt;
    if (lzma_lzma_preset(&opt, high ? 9 : 6)) return false;
    opt.nice_len = high ? 96 : 64;
    opt.depth = high ? 64 : 28;
    size_t step, overlap = 0;
    switch (ctx->sc) {
        case SCLASS_TEXT_PROSE:
            step = (high ? 960u : 672u) * 1024;
            overlap = high ? 1408u * 1024 : step;
            opt.nice_len = high ? 128 : 72;
            opt.depth = high ? 80 : 40;
            opt.pb = aligned_records(ctx->raw) ? 4 : 0;
            break;
        case SCLASS_EXECUTABLE_CODE:
        case SCLASS_EXECUTABLE_DATA:
            step = (high ? 1024u : 832u) * 1024;
            overlap = (high ? 1024u : 512u) * 1024;
            break;
        case SCLASS_PIXEL_RESIDUALS:
        case SCLASS_FLOAT_PLANES:
            step = (high ? 768u : 512u) * 1024;
            opt.pb = opt.lc = 0;
            break;
        case SCLASS_AUDIO_RESIDUALS:
            step = 1024u * 1024;
            break;
        default:
            return false;
    }
    opt.dict_size = (uint32_t)(step + overlap);
    size_t count = 1 + (ctx->len - 1) / step;
    *jobs = (lzma_jobs_t){ctx->raw, ctx->len, step, overlap, opt,
                          calloc(count, sizeof(kram_buf_t)), ctx->span, ctx->candidates[TRY_LZMA2].weight};
    return true;
}

static void compress_candidate(size_t index, void *arg) {
    cpu_competition_t *ctx = arg;
    cpu_candidate_t *c = &ctx->candidates[index];
    if (!c->weight) return;

    backend_prog_cb_t cb = { ctx->span, c->weight, 0, ctx->sc == SCLASS_RAW_BINARY };
    bool jpeg = ctx->sc == SCLASS_JPEG_CODED;
    bool ok = false;
    switch (c->codec) {
        case CODEC_ZSTD: {
            int level = jpeg ? (ctx->mode == MODE_FAST ? 1 : 9) :
                        (ctx->mode == MODE_FAST ? 3 : (ctx->mode == MODE_BALANCED ? 15 : 19));
            /* On transformed streams LZMA does the deep search. Keep a
             * faster Zstd candidate to catch distant matches. */
            if (ctx->fast_zstd && ctx->len >= 2u * 1024 * 1024)
                level = ctx->mode == MODE_MAX ? 9 : 5;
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
            ok = rans_compress_o0_below(ctx->raw, ctx->len, &c->data, ctx->rans_limit);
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

static void init_competition(cpu_competition_t *ctx, kram_sclass_t sc, const uint8_t *raw, size_t len,
                             kram_mode_t mode, kram_prog_span_t *span, uint32_t window) {
    *ctx = (cpu_competition_t){ .raw = raw, .len = len, .mode = mode, .sc = sc,
                                .window = window, .span = span, .lzma_threads = 1 };
    if (!len) return;
    uint64_t wz, wl, wr0, wr1;
    backend_cpu_weights(sc, len, mode, &wz, &wl, &wr0, &wr1);
    if ((sc == SCLASS_RAW_BINARY || sc == SCLASS_AUDIO_RESIDUALS) && dense_binary(raw, len)) {
        kram_prog_span_add(span, backend_cpu_work_units(sc, len, mode) - 4096);
        return;
    }
    if (sc == SCLASS_RAW_BINARY && wl && len >= 8u * 1024 * 1024 && len <= UINT32_MAX &&
        !repeated_bytes(raw, len, 2u * 1024 * 1024))
        ctx->window = 2u * 1024 * 1024;
    ctx->candidates[TRY_ZSTD] = (cpu_candidate_t){ CODEC_ZSTD, wz, {0} };
    ctx->candidates[TRY_LZMA2] = (cpu_candidate_t){ CODEC_LZMA2, wl, {0} };
    ctx->candidates[TRY_RANS_O0] = (cpu_candidate_t){ CODEC_RANS_O0, wr0, {0} };
    ctx->candidates[TRY_RANS_O1] = (cpu_candidate_t){ CODEC_RANS_O1, wr1, {0} };
}

/* Keep ties deterministic regardless of the order tasks finish. */
static void finish_competition(cpu_competition_t *ctx, kram_codec_t *out_codec, kram_buf_t *out_data) {
    buf_init(out_data);
    *out_codec = CODEC_STORE;
    size_t best_len = ctx->len;
    for (size_t i = 0; i < NUM_TRIALS; i++) {
        cpu_candidate_t *trial = &ctx->candidates[i];
        if (trial->data.len && trial->data.len < best_len) {
            buf_free(out_data);
            *out_data = trial->data;
            *out_codec = trial->codec;
            best_len = trial->data.len;
        } else buf_free(&trial->data);
    }
    kram_prog_span_add(ctx->span, 4096ULL);
}

bool backend_compress_cpu_prog(kram_sclass_t sc, const uint8_t *raw, size_t len, kram_mode_t mode,
                               kram_codec_t *out_codec, kram_buf_t *out_data,
                               kram_prog_span_t *span, int max_threads, uint32_t window) {
    cpu_competition_t ctx;
    init_competition(&ctx, sc, raw, len, mode, span, window);
    size_t batch = len > 1024u * 1024 ? TRY_RANS_O0 : NUM_TRIALS;
    int workers = 0;
    for (size_t i = 0; i < batch; i++) if (ctx.candidates[i].weight) workers++;
    if (max_threads < 1) max_threads = 1;
    if (workers > max_threads) workers = max_threads;
    if (len < 262144) workers = 1;
    ctx.lzma_threads = max_threads - workers + 1;
    if (workers > 1) kram_parallel_for(batch, workers, compress_candidate, &ctx);
    else batch = 0;
    for (size_t i = batch; i < NUM_TRIALS; i++) {
        /* Only use a competitor's size once its worker has finished. */
        if (i == TRY_RANS_O0) ctx.rans_limit = ctx.candidates[TRY_ZSTD].data.len;
        compress_candidate(i, &ctx);
    }
    finish_competition(&ctx, out_codec, out_data);
    return true;
}

typedef struct {
    cpu_competition_t *ctx;
    lzma_jobs_t *parts;
    size_t index, cost;
} cpu_task_t;

static int compare_tasks(const void *a, const void *b) {
    const cpu_task_t *x = a, *y = b;
    return (x->cost < y->cost) - (x->cost > y->cost);
}

static void run_task(size_t i, void *arg) {
    const cpu_task_t *t = (const cpu_task_t *)arg + i;
    if (t->parts) compress_piece(t->index, t->parts);
    else compress_candidate(t->index, t->ctx);
}

/* Use one queue for the whole batch. Each worker either compresses a
 * piece or tries a competing codec. The most expensive jobs start first. */
void backend_compress_batch(const kram_cpu_bucket_t *buckets, size_t count, kram_mode_t mode,
                            kram_prog_span_t *span, unsigned work_mib) {
    cpu_competition_t trials[SCLASS_COUNT];
    lzma_jobs_t jobs[SCLASS_COUNT] = {0};
    /* Retain the competing outputs until all workers have stopped. Allow
     * for the largest active match table on each worker. */
    size_t n = 0, capacity = count * NUM_TRIALS;
    uint64_t retained = 0;
    uint64_t peak = 12u * 1024 * 1024;
    for (size_t i = 0; i < count; i++) {
        const kram_cpu_bucket_t *b = &buckets[i];
        cpu_competition_t *ctx = &trials[i];
        init_competition(ctx, b->sc, b->raw->data, b->raw->len, mode, span, b->window);
        ctx->fast_zstd = ctx->candidates[TRY_LZMA2].weight && b->sc != SCLASS_RAW_BINARY;
        retained += (uint64_t)ctx->len * 4;
        if (!ctx->candidates[TRY_LZMA2].weight) continue;
        lzma_jobs_t *j = &jobs[i];
        if (setup_pieces(ctx, j)) {
            if (!j->parts) {
                kram_prog_span_add(span, ctx->len * ctx->candidates[TRY_LZMA2].weight);
                ctx->candidates[TRY_LZMA2].weight = 0;
                ctx->fast_zstd = false;
                continue;
            }
            capacity += 1 + (j->len - 1) / j->step;
            lzma_filter filters[] = {{ LZMA_FILTER_LZMA2, &j->options }, { LZMA_VLI_UNKNOWN, NULL }};
            uint64_t bytes = lzma_raw_encoder_memusage(filters);
            if (bytes > peak) peak = bytes;
        } else {
            size_t window = ctx->window && ctx->window < ctx->len ? ctx->window : ctx->len;
            retained += (uint64_t)window * 16;
        }
    }

    uint64_t budget = (uint64_t)work_mib * 1024 * 1024;
    int workers = budget > retained ? (int)((budget - retained) / peak) : 1;
    if (workers < 1) workers = 1;
    /* Sort by estimated search work. Warming a history costs less than
     * encoding it, and Zstd and rANS are faster per input byte. */
    cpu_task_t *tasks = calloc(capacity, sizeof(*tasks));
    for (size_t i = 0; i < count; i++) {
        cpu_competition_t *ctx = &trials[i];
        lzma_jobs_t *j = &jobs[i];
        for (size_t k = 0; k < NUM_TRIALS; k++) {
            cpu_candidate_t *c = &ctx->candidates[k];
            if (!c->weight) continue;
            if (c->codec == CODEC_LZMA2 && j->parts) {
                for (size_t p = 0; p * j->step < j->len; p++) {
                    size_t cost = j->len - p * j->step;
                    if (cost > j->step) cost = j->step;
                    size_t prev = p * j->step < j->overlap ? p * j->step : j->overlap;
                    cost += prev / 2;
                    if (ctx->sc == SCLASS_FLOAT_PLANES) cost = cost * 2 / 3;
                    if (tasks) tasks[n++] = (cpu_task_t){ctx, j, p, cost};
                    else compress_piece(p, j);
                }
            } else {
                size_t cost = ctx->len;
                if (c->codec == CODEC_ZSTD) cost /= 16;
                if (c->codec == CODEC_RANS_O0 || c->codec == CODEC_RANS_O1) cost /= 32;
                if (tasks) tasks[n++] = (cpu_task_t){ctx, NULL, k, cost};
                else compress_candidate(k, ctx);
            }
        }
    }
    if (n > 1) qsort(tasks, n, sizeof(*tasks), compare_tasks);
    kram_parallel_for(n, workers, run_task, tasks);
    free(tasks);
    for (size_t i = 0; i < count; i++) {
        lzma_jobs_t *j = &jobs[i];
        if (j->parts) {
            size_t pieces = 1 + (j->len - 1) / j->step;
            cpu_candidate_t *candidates = trials[i].candidates;
            size_t zstd = candidates[TRY_ZSTD].data.len;
            wrap_pieces(j, pieces, zstd ? zstd : j->len, &candidates[TRY_LZMA2].data);
            for (size_t k = 0; k < pieces; k++) buf_free(&j->parts[k]);
            free(j->parts);
        }
        finish_competition(&trials[i], buckets[i].codec, buckets[i].packed);
    }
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
