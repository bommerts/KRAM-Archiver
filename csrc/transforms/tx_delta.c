#include "kram.h"

/* ============================================================================
 * KRAM Pure C Depth-1 Line-Level Cross-File DeltaRef Transform
 * Compresses versioned snapshots (backups / releases) by referencing exact
 * matching lines in an earlier file with the same basename.
 * ============================================================================ */

/* The transform and its base are bounded by the format's 512 MiB limit. */
typedef struct {
    uint32_t off, len;
    uint64_t hash;
} line_span_t;

static uint32_t count_breaks(const uint8_t *data, size_t len) {
    uint32_t n = 0;
    for (size_t i = 0; i < len; i++) n += data[i] == '\n';
    return n;
}

static size_t split_lines(const uint8_t *data, size_t len, line_span_t **out) {
    size_t count = count_breaks(data, len) + (data[len - 1] != '\n');
    line_span_t *lines = malloc(count * sizeof(*lines));
    if (!lines) return 0;
    size_t pos = 0, n = 0;
    while (pos < len) {
        size_t start = pos;
        uint64_t hash = 14695981039346656037ULL;
        uint8_t c;
        do {
            c = data[pos++];
            hash = (hash ^ c) * 1099511628211ULL;
        } while (c != '\n' && pos < len);
        lines[n++] = (line_span_t){ (uint32_t)start, (uint32_t)(pos - start), hash ? hash : 1 };
    }
    *out = lines;
    return n;
}

bool tx_delta_forward(uint32_t base_file_idx, const uint8_t *base, size_t blen,
                      const uint8_t *target, size_t tlen, kram_tx_out_t *out) {
    if (blen < 64 || tlen < 64 || blen > INT32_MAX || tlen > INT32_MAX) return false;
    /* Only apply to text-like files */
    size_t check = tlen < 1024 ? tlen : 1024;
    for (size_t i = 0; i < check; i++) {
        if (target[i] == 0) return false;
    }

    line_span_t *bl = NULL, *tl = NULL;
    size_t nb = split_lines(base, blen, &bl);
    size_t nt = split_lines(target, tlen, &tl);
    if (nb < 4 || nt < 4) { free(bl); free(tl); return false; }

    /* Build hash index of base lines */
    size_t hcap = 16;
    while (hcap < nb * 2) hcap <<= 1;
    int32_t *heads = malloc(hcap * sizeof(*heads));
    int32_t *next = malloc(nb * sizeof(*next));
    if (!heads || !next) {
        free(heads); free(next); free(bl); free(tl);
        return false;
    }
    memset(heads, -1, hcap * sizeof(int32_t));
    size_t hmask = hcap - 1;
    for (size_t i = nb; i > 0; i--) {
        size_t idx = i - 1;
        size_t b = (size_t)(bl[idx].hash & hmask);
        next[idx] = heads[b];
        heads[b] = (int32_t)idx;
    }

    kram_buf_t ops, lits;
    buf_init_cap(&ops, nt * 2 + 16);
    buf_init_cap(&lits, tlen / 4 + 64);

    size_t matched_bytes = 0;
    size_t ti = 0;
    size_t cursor_b = 0;

    while (ti < nt) {
        /* Try extending from expected cursor_b first (O(1) fast path!) */
        int64_t best_b = -1;
        size_t best_run = 0;

        if (cursor_b < nb &&
            bl[cursor_b].hash == tl[ti].hash &&
            bl[cursor_b].len == tl[ti].len &&
            memcmp(base + bl[cursor_b].off, target + tl[ti].off, tl[ti].len) == 0) {
            size_t run = 1;
            while (ti + run < nt && cursor_b + run < nb &&
                   bl[cursor_b + run].hash == tl[ti + run].hash &&
                   bl[cursor_b + run].len == tl[ti + run].len &&
                   memcmp(base + bl[cursor_b + run].off, target + tl[ti + run].off, tl[ti + run].len) == 0) {
                run++;
            }
            best_b = (int64_t)cursor_b;
            best_run = run;
        } else {
            size_t b = (size_t)(tl[ti].hash & hmask);
            int probes = 0;
            for (int32_t cur = heads[b]; cur >= 0 && probes < 16; cur = next[cur]) {
                uint32_t bi = (uint32_t)cur;
                if (bl[bi].hash == tl[ti].hash && bl[bi].len == tl[ti].len &&
                    memcmp(base + bl[bi].off, target + tl[ti].off, tl[ti].len) == 0) {
                    probes++;
                    size_t run = 1;
                    while (ti + run < nt && bi + run < nb &&
                           bl[bi + run].hash == tl[ti + run].hash &&
                           bl[bi + run].len == tl[ti + run].len &&
                           memcmp(base + bl[bi + run].off, target + tl[ti + run].off, tl[ti + run].len) == 0) {
                        run++;
                    }
                    if (run > best_run) {
                        best_run = run;
                        best_b = (int64_t)bi;
                    }
                }
            }
        }

        if (best_run > 0) {
            /* Op 0: COPY run of lines from base */
            buf_push(&ops, 0);
            buf_write_ivarint(&ops, best_b - (int64_t)cursor_b);
            buf_write_uvarint(&ops, best_run);
            const line_span_t *last = &tl[ti + best_run - 1];
            matched_bytes += last->off + last->len - tl[ti].off;
            cursor_b = (size_t)best_b + best_run;
            ti += best_run;
        } else {
            /* Accumulate consecutive literal lines */
            size_t start_off = tl[ti].off;
            size_t lit_bytes = tl[ti].len;
            ti++;
            while (ti < nt) {
                size_t b = (size_t)(tl[ti].hash & hmask);
                bool found = false;
                for (int32_t cur = heads[b]; cur >= 0; cur = next[cur]) {
                    uint32_t bi = (uint32_t)cur;
                    if (bl[bi].hash == tl[ti].hash && bl[bi].len == tl[ti].len &&
                        memcmp(base + bl[bi].off, target + tl[ti].off, tl[ti].len) == 0) {
                        found = true;
                        break;
                    }
                }
                if (found) break;
                lit_bytes += tl[ti].len;
                ti++;
            }
            /* Op 1: LITERAL bytes */
            buf_push(&ops, 1);
            buf_write_uvarint(&ops, lit_bytes);
            buf_append(&lits, target + start_off, lit_bytes);
        }
    }

    free(heads);
    free(next);
    free(bl);
    free(tl);

    /* Only accept delta if at least 35% of target bytes matched AND payload is strictly smaller */
    if (matched_bytes * 100 < tlen * 35 || ops.len + lits.len + 16 >= tlen) {
        buf_free(&ops);
        buf_free(&lits);
        return false;
    }

    tx_out_init(out, TX_DELTA_REF);
    buf_append_u32le(&out->meta, base_file_idx);
    buf_write_uvarint(&out->meta, tlen);
    tx_out_add_stream(out, SCLASS_COLUMN_SMALL_IDS, &ops);
    tx_out_add_stream(out, SCLASS_SOURCE_CODE, &lits);
    return true;
}

bool tx_delta_base_idx(const uint8_t *meta, size_t mlen, uint32_t *out_idx) {
    if (mlen < 4) return false;
    *out_idx = rd_u32le(meta);
    return true;
}

/* Decoding only needs boundaries of copied runs. A cumulative count every
 * 128 bytes caps the index at 1/32 of the base even for all-blank lines. */
#define LINE_STRIDE 128u

static size_t line_offset(const uint8_t *base, size_t len, const uint32_t *counts,
                          size_t blocks, size_t line) {
    if (!line) return 0;
    size_t lo = 0, hi = blocks;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        if (counts[mid] < line) lo = mid + 1;
        else hi = mid;
    }
    if (lo == blocks) return len; /* Last line lacks a trailing newline. */
    if (lo) line -= counts[lo-1];
    size_t pos = lo * LINE_STRIDE;
    while (line && pos < len) if (base[pos++] == '\n') line--;
    return pos;
}

bool tx_delta_inverse(const uint8_t *meta, size_t mlen, const kram_buf_t *streams, size_t ns,
                      const uint8_t *base, size_t blen, kram_buf_t *out) {
    if (ns != 2 || mlen < 4 || blen > 512u * 1024 * 1024) return false;
    size_t mpos = 4;
    uint64_t expected_len = 0;
    if (!buf_read_uvarint(meta, mlen, &mpos, &expected_len) || expected_len > 512u * 1024 * 1024) return false;

    size_t blocks = (blen + LINE_STRIDE - 1) / LINE_STRIDE;
    uint32_t *counts = blocks ? malloc(blocks * sizeof(*counts)) : NULL;
    if (blocks && !counts) return false;
    uint32_t nb = 0;
    for (size_t i = 0; i < blocks; i++) {
        size_t offset = i * LINE_STRIDE, left = blen - offset;
        nb += count_breaks(base + offset, left < LINE_STRIDE ? left : LINE_STRIDE);
        counts[i] = nb;
    }
    if (blen && base[blen-1] != '\n') nb++;

    const uint8_t *ops = streams[0].data;
    size_t ops_len = streams[0].len;
    const uint8_t *lits = streams[1].data;
    size_t lits_len = streams[1].len;

    buf_reserve(out, (size_t)expected_len);
    size_t opos = 0, lpos = 0;
    int64_t cursor_b = 0;

    while (opos < ops_len) {
        uint8_t op = ops[opos++];
        if (op == 0) {
            int64_t delta = 0;
            uint64_t run = 0;
            if (!buf_read_ivarint(ops, ops_len, &opos, &delta) ||
                !buf_read_uvarint(ops, ops_len, &opos, &run) ||
                delta < -cursor_b || delta > (int64_t)nb - cursor_b) goto fail;
            int64_t start_b = cursor_b + delta;
            if (run > nb - (size_t)start_b) goto fail;
            cursor_b = start_b + (int64_t)run;
            size_t from = line_offset(base, blen, counts, blocks, (size_t)start_b);
            size_t to = line_offset(base, blen, counts, blocks, (size_t)cursor_b);
            if (to - from > expected_len - out->len) goto fail;
            if (to > from) buf_append(out, base + from, to - from);
        } else if (op == 1) {
            uint64_t lbytes = 0;
            if (!buf_read_uvarint(ops, ops_len, &opos, &lbytes) || lbytes > lits_len - lpos ||
                lbytes > expected_len - out->len) goto fail;
            if (lbytes) buf_append(out, lits + lpos, (size_t)lbytes);
            lpos += (size_t)lbytes;
        } else {
            goto fail;
        }
    }

    free(counts);
    return (out->len == (size_t)expected_len && lpos == lits_len);
fail:
    free(counts);
    return false;
}
