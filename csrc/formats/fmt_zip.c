#include "kram.h"
#include "zlib.h"
#ifdef _WIN32
#include <windows.h>
#endif

/* ============================================================================
 * Pure C ZIP / ZIP64 Archive Reader & Writer (.zip)
 * - Parallel per-file Deflate (levels 1/6/9 via vendored zlib) + Store
 * - Full ZIP64 support, Central Directory parsing, Data Descriptors, CRC32
 * ============================================================================ */

#define ZIP_SIG_LFH    0x04034B50u
#define ZIP_SIG_CDH    0x02014B50u
#define ZIP_SIG_EOCD   0x06054B50u
#define ZIP_SIG_Z64END 0x06064B50u
#define ZIP_SIG_Z64LOC 0x07064B50u

#define ZIP_METHOD_STORE   0
#define ZIP_METHOD_DEFLATE 8

/* ============================================================================
 * ZIP Writer (Parallel Compress + ZIP64-Capable Assembly)
 * ============================================================================ */
typedef struct {
    kram_buf_t comp;
    uint64_t raw_size;
    uint32_t crc;
    uint16_t method;
    bool ok;
} zip_pack_work_t;

typedef struct {
    const kram_in_list_t *list;
    int level;
    kram_prog_span_t *span;
    FILE *fp;
    kram_buf_t lfh;
    kram_buf_t cd;
    uint64_t out_off;
    uint64_t total_raw;
    bool need_zip64;
} zip_pack_ctx_t;

static bool zip_write_bytes(FILE *fp, const void *data, size_t len, uint64_t *written) {
    if (len && fwrite(data, 1, len, fp) != len) return false;
    *written += len;
    return true;
}

static bool pipe_zip_compress(size_t i, void *slot, uint64_t *held_bytes, void *arg) {
    zip_pack_ctx_t *ctx = (zip_pack_ctx_t *)arg;
    zip_pack_work_t *w = (zip_pack_work_t *)slot;
    buf_init(&w->comp);

    kram_buf_t raw;
    buf_init(&raw);
    if (!kram_read_file(ctx->list->items[i].full_path, &raw) ||
        raw.len != ctx->list->items[i].size) {
        fprintf(stderr, "Error compressing file for ZIP: %s\n", ctx->list->items[i].full_path);
        buf_free(&raw);
        return false;
    }

    w->raw_size = raw.len;
    w->crc = kram_crc32(raw.data, raw.len);
    w->method = ZIP_METHOD_STORE;

    uint64_t reported = 0;
    if (raw.len > 0 && ctx->level > 0) {
        z_stream zs;
        memset(&zs, 0, sizeof(zs));
        if (deflateInit2(&zs, ctx->level, Z_DEFLATED, -15, 8, Z_DEFAULT_STRATEGY) == Z_OK) {
            kram_buf_t def;
            /* Once output reaches the input size we store the file directly. */
            buf_init_cap(&def, raw.len < 131072 ? raw.len : raw.len / 2 + 65536);
            int ret = Z_OK;
            size_t offset = 0;
            while (offset < raw.len && ret == Z_OK && def.len < raw.len) {
                size_t slice = raw.len - offset;
                if (slice > 262144) slice = 262144;
                zs.next_in = raw.data + offset;
                zs.avail_in = (uInt)slice;
                int flush = (offset + slice == raw.len) ? Z_FINISH : Z_NO_FLUSH;
                for (;;) {
                    if (def.len == def.cap) buf_reserve(&def, 65536);
                    zs.next_out = def.data + def.len;
                    size_t avail = def.cap - def.len;
                    zs.avail_out = (avail > 0x40000000u) ? 0x40000000u : (uInt)avail;
                    size_t before = zs.avail_out;
                    ret = deflate(&zs, flush);
                    def.len += before - zs.avail_out;
                    if (ret != Z_OK || def.len >= raw.len) break;
                    if (flush == Z_NO_FLUSH && zs.avail_in == 0) break;
                }
                offset += slice;
                kram_prog_span_add(ctx->span, (uint64_t)slice);
                reported += (uint64_t)slice;
            }
            deflateEnd(&zs);
            if (ret == Z_STREAM_END && def.len < raw.len) {
                if ((uint64_t)raw.len > reported) kram_prog_span_add(ctx->span, (uint64_t)raw.len - reported);
                kram_prog_span_add(ctx->span, 4096ULL);
                w->comp = def;
                w->method = ZIP_METHOD_DEFLATE;
                buf_free(&raw);
                *held_bytes = w->comp.cap;
                w->ok = true;
                return true;
            }
            buf_free(&def);
        }
    }

    if ((uint64_t)raw.len > reported) kram_prog_span_add(ctx->span, (uint64_t)raw.len - reported);
    kram_prog_span_add(ctx->span, 4096ULL);
    w->comp = raw;
    w->method = ZIP_METHOD_STORE;
    *held_bytes = w->comp.cap;
    w->ok = true;
    return true;
}

static bool pipe_zip_emit(size_t i, void *slot, void *arg) {
    zip_pack_ctx_t *ctx = (zip_pack_ctx_t *)arg;
    zip_pack_work_t *w = (zip_pack_work_t *)slot;
    const kram_in_file_t *item = &ctx->list->items[i];
    const char *name = item->rel_path;
    uint16_t nlen = (uint16_t)strlen(name);
    uint32_t dostime = item->dos_time;
    uint16_t dos_t = (uint16_t)(dostime & 0xFFFFu);
    uint16_t dos_d = (uint16_t)(dostime >> 16);

    uint64_t lfh_off = ctx->out_off;
    uint64_t csz = w->comp.len;
    uint64_t usz = w->raw_size;
    bool entry_z64_sz = (csz >= 0xFFFFFFFFu || usz >= 0xFFFFFFFFu);
    bool entry_z64_off = (lfh_off >= 0xFFFFFFFFu);
    if (entry_z64_sz || entry_z64_off) ctx->need_zip64 = true;

    /* Local File Header */
    uint16_t ver_needed = (entry_z64_sz || entry_z64_off) ? 45 : 20;
    uint16_t flags = 0x0800; /* UTF-8 filename */
    uint16_t lfh_extra_len = entry_z64_sz ? 20 : 0;

    ctx->lfh.len = 0;
    buf_append_u32le(&ctx->lfh, ZIP_SIG_LFH);
    buf_append_u16le(&ctx->lfh, ver_needed);
    buf_append_u16le(&ctx->lfh, flags);
    buf_append_u16le(&ctx->lfh, w->method);
    buf_append_u16le(&ctx->lfh, dos_t);
    buf_append_u16le(&ctx->lfh, dos_d);
    buf_append_u32le(&ctx->lfh, w->crc);
    buf_append_u32le(&ctx->lfh, entry_z64_sz ? 0xFFFFFFFFu : (uint32_t)csz);
    buf_append_u32le(&ctx->lfh, entry_z64_sz ? 0xFFFFFFFFu : (uint32_t)usz);
    buf_append_u16le(&ctx->lfh, nlen);
    buf_append_u16le(&ctx->lfh, lfh_extra_len);
    buf_append(&ctx->lfh, name, nlen);
    if (entry_z64_sz) {
        buf_append_u16le(&ctx->lfh, 0x0001);
        buf_append_u16le(&ctx->lfh, 16);
        buf_append_u64le(&ctx->lfh, usz);
        buf_append_u64le(&ctx->lfh, csz);
    }
    if (!zip_write_bytes(ctx->fp, ctx->lfh.data, ctx->lfh.len, &ctx->out_off) ||
        !zip_write_bytes(ctx->fp, w->comp.data, (size_t)csz, &ctx->out_off)) {
        return false;
    }
    ctx->total_raw += usz;

    /* Central Directory Header */
    uint16_t cd_z64_body = (entry_z64_sz ? 16 : 0) + (entry_z64_off ? 8 : 0);
    uint16_t cd_extra_len = cd_z64_body ? (uint16_t)(4 + cd_z64_body) : 0;

    buf_append_u32le(&ctx->cd, ZIP_SIG_CDH);
    buf_append_u16le(&ctx->cd, (3u << 8) | ver_needed); /* Unix/portable creator */
    buf_append_u16le(&ctx->cd, ver_needed);
    buf_append_u16le(&ctx->cd, flags);
    buf_append_u16le(&ctx->cd, w->method);
    buf_append_u16le(&ctx->cd, dos_t);
    buf_append_u16le(&ctx->cd, dos_d);
    buf_append_u32le(&ctx->cd, w->crc);
    buf_append_u32le(&ctx->cd, entry_z64_sz ? 0xFFFFFFFFu : (uint32_t)csz);
    buf_append_u32le(&ctx->cd, entry_z64_sz ? 0xFFFFFFFFu : (uint32_t)usz);
    buf_append_u16le(&ctx->cd, nlen);
    buf_append_u16le(&ctx->cd, cd_extra_len);
    buf_append_u16le(&ctx->cd, 0); /* comment len */
    buf_append_u16le(&ctx->cd, 0); /* disk start */
    buf_append_u16le(&ctx->cd, 0); /* internal attr */
    buf_append_u32le(&ctx->cd, 0); /* external attr */
    buf_append_u32le(&ctx->cd, entry_z64_off ? 0xFFFFFFFFu : (uint32_t)lfh_off);
    buf_append(&ctx->cd, name, nlen);
    if (cd_z64_body > 0) {
        buf_append_u16le(&ctx->cd, 0x0001);
        buf_append_u16le(&ctx->cd, cd_z64_body);
        if (entry_z64_sz) {
            buf_append_u64le(&ctx->cd, usz);
            buf_append_u64le(&ctx->cd, csz);
        }
        if (entry_z64_off) buf_append_u64le(&ctx->cd, lfh_off);
    }
    return true;
}

static void pipe_zip_free(void *slot) {
    zip_pack_work_t *w = (zip_pack_work_t *)slot;
    buf_free(&w->comp);
}

bool zip_arc_pack_list(const kram_in_list_t *fl_in, const char *output_path, kram_mode_t mode,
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
        costs[i] = sz + (sz >> 1) + (sz ? 262144ULL : 16384ULL);
    }

    int level = (mode == MODE_FAST) ? 1 : (mode == MODE_BALANCED ? 6 : 9);
    kram_prog_span_t span;
    kram_prog_span_init(&span, 0.02, 0.94, total_units, "Compressing ZIP entries...");

    zip_pack_ctx_t ctx;
    memset(&ctx, 0, sizeof(ctx));
    ctx.list = &fl;
    ctx.level = level;
    ctx.span = &span;
    ctx.fp = out_file.fp;
    ctx.need_zip64 = (fl.count >= 0xFFFFu);
    buf_init_cap(&ctx.lfh, 256);
    buf_init_cap(&ctx.cd, fl.count * 96);

    bool ok = kram_ordered_pipeline(fl.count, sizeof(zip_pack_work_t), costs,
                                    kram_format_budget(192),
                                    pipe_zip_compress, pipe_zip_emit, pipe_zip_free, &ctx);
    free(costs);
    if (!ok) goto fail;

    kram_progress_report(0.96, "Building ZIP directory...");

    uint64_t cd_offset = ctx.out_off;
    uint64_t cd_size = ctx.cd.len;
    if (cd_offset >= 0xFFFFFFFFu || cd_size >= 0xFFFFFFFFu) ctx.need_zip64 = true;
    if (!zip_write_bytes(out_file.fp, ctx.cd.data, ctx.cd.len, &ctx.out_off)) goto fail;
    buf_free(&ctx.cd);

    ctx.lfh.len = 0;
    if (ctx.need_zip64) {
        uint64_t z64_off = ctx.out_off;
        buf_append_u32le(&ctx.lfh, ZIP_SIG_Z64END);
        buf_append_u64le(&ctx.lfh, 44);
        buf_append_u16le(&ctx.lfh, 45);
        buf_append_u16le(&ctx.lfh, 45);
        buf_append_u32le(&ctx.lfh, 0);
        buf_append_u32le(&ctx.lfh, 0);
        buf_append_u64le(&ctx.lfh, fl.count);
        buf_append_u64le(&ctx.lfh, fl.count);
        buf_append_u64le(&ctx.lfh, cd_size);
        buf_append_u64le(&ctx.lfh, cd_offset);

        buf_append_u32le(&ctx.lfh, ZIP_SIG_Z64LOC);
        buf_append_u32le(&ctx.lfh, 0);
        buf_append_u64le(&ctx.lfh, z64_off);
        buf_append_u32le(&ctx.lfh, 1);
    }

    /* End of Central Directory */
    buf_append_u32le(&ctx.lfh, ZIP_SIG_EOCD);
    buf_append_u16le(&ctx.lfh, 0);
    buf_append_u16le(&ctx.lfh, 0);
    buf_append_u16le(&ctx.lfh, fl.count >= 0xFFFFu ? 0xFFFFu : (uint16_t)fl.count);
    buf_append_u16le(&ctx.lfh, fl.count >= 0xFFFFu ? 0xFFFFu : (uint16_t)fl.count);
    buf_append_u32le(&ctx.lfh, cd_size >= 0xFFFFFFFFu ? 0xFFFFFFFFu : (uint32_t)cd_size);
    buf_append_u32le(&ctx.lfh, cd_offset >= 0xFFFFFFFFu ? 0xFFFFFFFFu : (uint32_t)cd_offset);
    buf_append_u16le(&ctx.lfh, 0);

    if (!zip_write_bytes(out_file.fp, ctx.lfh.data, ctx.lfh.len, &ctx.out_off)) goto fail;
    buf_free(&ctx.lfh);

    bool wrote = kram_output_finish(&out_file, fl.count, ctx.total_raw);
    double elapsed = kram_now_sec() - t0;

    if (stats) {
        stats->file_count = fl.count;
        stats->total_raw_bytes = ctx.total_raw;
        stats->archive_bytes = ctx.out_off;
        stats->dedup_saved_bytes = 0;
        stats->elapsed_sec = elapsed;
    }
    if (wrote) kram_progress_report(1.0, "Done");
    if (!quiet && wrote) {
        double mb = (double)ctx.total_raw / 1048576.0;
        double ratio = ctx.total_raw ? (100.0 * (double)ctx.out_off / (double)ctx.total_raw) : 0.0;
        printf("Packed ZIP %zu files (%.2f MB -> %.2f MB, %.2f%%) in %.2fs (%.1f MB/s) -> %s\n",
               fl.count, mb, (double)ctx.out_off / 1048576.0, ratio,
               elapsed, elapsed > 0 ? mb / elapsed : 0.0, output_path);
    }
    return wrote;

fail:
    buf_free(&ctx.lfh);
    buf_free(&ctx.cd);
    kram_output_abort(&out_file);
    return false;
}

bool zip_arc_pack(const char *input_path, const char *output_path, kram_mode_t mode,
                  kram_pack_stats_t *stats, bool quiet) {
    kram_in_list_t fl;
    if (!kram_collect_inputs(input_path, &fl)) return false;
    bool ok = zip_arc_pack_list(&fl, output_path, mode, stats, quiet);
    kram_in_list_free(&fl);
    return ok;
}

/* ============================================================================
 * ZIP Reader (Central Directory + ZIP64 + Parallel Inflate + CRC32)
 * ============================================================================ */
typedef struct {
    char *name;
    uint16_t method;
    uint16_t flags;
    uint32_t crc32;
    uint64_t comp_size;
    uint64_t uncomp_size;
    uint64_t lfh_offset;
    bool is_dir;
} zip_entry_t;

typedef struct {
    kram_input_t in;
    size_t start, end, count;
    size_t files;
    uint64_t total_raw;
} zip_reader_t;

static bool zip_parse_cd(zip_reader_t *z) {
    /* Only the final 22 bytes and up to 65535 comment bytes can hold EOCD. */
    size_t len = z->in.len;
    if (len < 22) return false;
    size_t n = len > 65557 ? 65557 : len;
    const uint8_t *tail = kram_input_view(&z->in, len - n, n);
    if (!tail) return false;
    size_t p = n - 22;
    while (rd_u32le(tail + p) != ZIP_SIG_EOCD || rd_u16le(tail + p + 20) != n - p - 22) {
        if (!p) return false;
        p--;
    }
    uint64_t count = rd_u16le(tail + p + 10);
    uint64_t size = rd_u32le(tail + p + 12);
    uint64_t offset = rd_u32le(tail + p + 16);
    size_t limit = len - n + p;

    /* Views are borrowed. Save all fields before requesting another view. */
    /* A regular central directory may end in a comment containing the
     * locator signature. It cannot also overlap a real ZIP64 locator. */
    if (limit >= 20 && (offset == UINT32_MAX || size == UINT32_MAX || offset + size <= limit - 20)) {
        const uint8_t *loc = kram_input_view(&z->in, limit - 20, 20);
        if (!loc) return false;
        if (rd_u32le(loc) == ZIP_SIG_Z64LOC) {
            uint64_t off = rd_u64le(loc + 8);
            if (limit < 76 || off > limit - 76) return false;
            const uint8_t *end = kram_input_view(&z->in, (size_t)off, 56);
            if (!end || rd_u32le(end) != ZIP_SIG_Z64END ||
                rd_u64le(end + 4) < 44 || rd_u64le(end + 4) > limit - 32 - off) return false;
            count = rd_u64le(end + 32);
            size = rd_u64le(end + 40);
            offset = rd_u64le(end + 48);
            limit = (size_t)off;
        }
    }
    if (offset > limit || size > limit - offset || count > size / 46 || count > KRAM_MAX_FILES)
        return false;
    z->start = (size_t)offset;
    z->end = z->start + (size_t)size;
    z->count = (size_t)count;
    return true;
}

static bool zip64_fields(zip_entry_t *e, const uint8_t *extra, size_t len) {
    while (len >= 4) {
        uint16_t id = rd_u16le(extra), n = rd_u16le(extra + 2);
        extra += 4;
        len -= 4;
        if (n > len) return false;
        if (id == 1) {
            /* ZIP64 stores only the fields that have a 32-bit placeholder. */
            uint64_t *fields[] = { &e->uncomp_size, &e->comp_size, &e->lfh_offset };
            for (size_t i = 0; i < 3; i++) {
                if (*fields[i] != UINT32_MAX) continue;
                if (n < 8) return false;
                *fields[i] = rd_u64le(extra);
                extra += 8;
                n -= 8;
            }
            return true;
        }
        extra += n;
        len -= n;
    }
    return false;
}

static bool zip_next(zip_reader_t *z, size_t *cursor, zip_entry_t *e, bool copy_name) {
    size_t pos = *cursor;
    if (pos > z->end || z->end - pos < 46) return false;
    const uint8_t *h = kram_input_view(&z->in, pos, 46);
    if (!h || rd_u32le(h) != ZIP_SIG_CDH) return false;
    e->flags = rd_u16le(h + 8);
    e->method = rd_u16le(h + 10);
    e->crc32 = rd_u32le(h + 16);
    e->comp_size = rd_u32le(h + 20);
    e->uncomp_size = rd_u32le(h + 24);
    size_t nlen = rd_u16le(h + 28), elen = rd_u16le(h + 30), clen = rd_u16le(h + 32);
    e->lfh_offset = rd_u32le(h + 42);
    pos += 46;
    if (!nlen || nlen + elen + clen > z->end - pos) return false;

    if (e->comp_size == UINT32_MAX || e->uncomp_size == UINT32_MAX || e->lfh_offset == UINT32_MAX) {
        if (!elen) return false;
        const uint8_t *extra = kram_input_view(&z->in, pos + nlen, elen);
        if (!extra || !zip64_fields(e, extra, elen)) return false;
    }
    const uint8_t *name = kram_input_view(&z->in, pos, nlen);
    if (!name || memchr(name, 0, nlen)) return false;
    e->is_dir = name[nlen - 1] == '/' || name[nlen - 1] == '\\';
    e->name = NULL;
    if (copy_name) {
        e->name = malloc(nlen + 1);
        if (!e->name) return false;
        for (size_t j = 0; j < nlen; j++) e->name[j] = name[j] == '\\' ? '/' : (char)name[j];
        e->name[nlen] = '\0';
    }
    *cursor = pos + nlen + elen + clen;
    return true;
}

static const char *zip_method_name(uint16_t method) {
    return method == ZIP_METHOD_STORE ? "Store" : (method == ZIP_METHOD_DEFLATE ? "Deflate" : "Other");
}

/* Validate the complete directory before extracting any entry. Listings keep
 * their names, previews keep only the matching entry. Other callers can then
 * replay the directory in bounded batches without retaining the whole index. */
static bool zip_open(zip_reader_t *z, const char *path, kram_arc_listing_t *list,
                     const char *wanted, zip_entry_t *match) {
    memset(z, 0, sizeof(*z));
    if (!kram_input_open(&z->in, path)) {
        fprintf(stderr, "Error: cannot read ZIP archive: %s\n", path);
        return false;
    }
    if (!zip_parse_cd(z)) goto fail;
    if (list && z->count) {
        list->entries = calloc(z->count, sizeof(*list->entries));
        if (!list->entries) goto fail;
    }
    size_t pos = z->start;
    for (size_t i = 0; i < z->count; i++) {
        zip_entry_t e;
        if (!zip_next(z, &pos, &e, list || (match && !match->name))) goto fail;
        if (!e.is_dir) {
            if (e.uncomp_size > UINT64_MAX - z->total_raw) { free(e.name); goto fail; }
            z->total_raw += e.uncomp_size;
            z->files++;
        }
        if (list) {
            kram_list_entry_t *item = &list->entries[list->n_entries++];
            item->path = e.name;
            item->raw_size = e.uncomp_size;
            item->packed_size = e.comp_size;
            item->checksum = e.crc32;
            item->is_dir = e.is_dir;
            snprintf(item->method, sizeof(item->method), "%s", zip_method_name(e.method));
        } else if (match && e.name && !e.is_dir && !_stricmp(e.name, wanted)) {
            *match = e;
        } else {
            free(e.name);
        }
    }
    if (pos != z->end) goto fail;
    return true;
fail:
    fprintf(stderr, "Error: invalid ZIP archive: %s\n", path);
    if (list) kram_arc_listing_free(list);
    if (match) free(match->name);
    kram_input_close(&z->in);
    return false;
}

/* A descriptor can follow the payload, so always locate the compressed
 * bytes using the central sizes and the local name and extra lengths. */
static bool zip_payload(zip_reader_t *z, const zip_entry_t *e, size_t *offset) {
    uint8_t h[30];
    if (e->lfh_offset > z->start || z->start - e->lfh_offset < sizeof(h) ||
        !kram_input_read(&z->in, (size_t)e->lfh_offset, h, sizeof(h)) ||
        rd_u32le(h) != ZIP_SIG_LFH || rd_u16le(h + 8) != e->method) return false;
    uint16_t flags = rd_u16le(h + 6) | e->flags;
    if (flags & 1) {
        fprintf(stderr, "Error: encrypted ZIP entry unsupported: %s\n", e->name);
        return false;
    }
    if (e->method == ZIP_METHOD_STORE) {
        if (e->comp_size != e->uncomp_size) return false;
    } else if (e->method != ZIP_METHOD_DEFLATE) {
        fprintf(stderr, "Error: unsupported ZIP compression method %u on %s\n", e->method, e->name);
        return false;
    }
    if (!(flags & 8)) {
        uint32_t comp = rd_u32le(h + 18), raw = rd_u32le(h + 22);
        if (rd_u32le(h + 14) != e->crc32 ||
            (comp != UINT32_MAX && comp != e->comp_size) ||
            (raw != UINT32_MAX && raw != e->uncomp_size)) return false;
    }
    size_t pos = (size_t)e->lfh_offset + sizeof(h);
    size_t skip = rd_u16le(h + 26) + rd_u16le(h + 28);
    if (skip > z->start - pos || e->comp_size > z->start - pos - skip) return false;
    *offset = pos + skip;
    return true;
}

/* One streaming path for verify, extraction and preview. The output count
 * is 64-bit even when zlib's total_out wraps at 4 GiB on Windows. */
static bool zip_stream(zip_reader_t *z, const zip_entry_t *e, size_t pos,
                       FILE *file, kram_buf_t *preview) {
    uint8_t input[65536], output[65536];
    size_t left = (size_t)e->comp_size;
    uint64_t produced = 0;
    uint32_t crc = 0;
    bool deflated = e->method == ZIP_METHOD_DEFLATE;
    z_stream zs = {0};
    if (deflated && inflateInit2(&zs, -15) != Z_OK) return false;
    bool ok = false;
    for (;;) {
        if (!zs.avail_in && left) {
            size_t n = left < sizeof(input) ? left : sizeof(input);
            if (!kram_input_read(&z->in, pos, input, n)) break;
            pos += n;
            left -= n;
            zs.next_in = input;
            zs.avail_in = (uInt)n;
        }
        const uint8_t *bytes = input;
        size_t n = zs.avail_in;
        bool done = !left;
        if (deflated) {
            zs.next_out = output;
            zs.avail_out = sizeof(output);
            int ret = inflate(&zs, Z_NO_FLUSH);
            if (ret != Z_OK && ret != Z_STREAM_END) break;
            done = ret == Z_STREAM_END;
            bytes = output;
            n = sizeof(output) - zs.avail_out;
        } else {
            zs.avail_in = 0;
        }
        if (n > e->uncomp_size - produced) break;
        if (n) {
            crc = kram_crc32_update(crc, bytes, n);
            if (file && fwrite(bytes, 1, n, file) != n) break;
            if (preview) buf_append(preview, bytes, n);
            produced += n;
        }
        if (done) {
            ok = !left && !zs.avail_in && produced == e->uncomp_size;
            break;
        }
    }
    if (deflated) inflateEnd(&zs);
    if (!ok) fprintf(stderr, "Error: ZIP data or size mismatch on %s\n", e->name);
    else if (crc != e->crc32) {
        fprintf(stderr, "Error: ZIP CRC32 mismatch on %s (got %08X, exp %08X)\n", e->name, crc, e->crc32);
        ok = false;
    }
    return ok;
}

#define ZIP_READ_BATCH 1024

typedef struct {
    zip_reader_t *reader;
    const char *dir;
    zip_entry_t entries[ZIP_READ_BATCH];
    bool ok[ZIP_READ_BATCH];
} zip_unpack_ctx_t;

static void par_zip_unpack(size_t i, void *arg) {
    zip_unpack_ctx_t *ctx = arg;
    const zip_entry_t *e = &ctx->entries[i];
    char dst[KRAM_PATH_CAP];
    ctx->ok[i] = false;
    if (ctx->dir && !kram_safe_out_path(ctx->dir, e->name, dst, sizeof(dst))) return;
    if (e->is_dir) {
        ctx->ok[i] = !ctx->dir || (kram_mkdirs_for_file(dst) && kram_mkdir(dst));
        return;
    }
    size_t pos;
    if (!zip_payload(ctx->reader, e, &pos)) return;
    kram_output_t file = {0};
    if (ctx->dir && !kram_output_open(&file, dst)) return;
    if (!zip_stream(ctx->reader, e, pos, file.fp, NULL)) {
        if (ctx->dir) kram_output_abort(&file);
        return;
    }
    ctx->ok[i] = !ctx->dir || kram_output_finish(&file, 0, 0);
}

bool zip_arc_unpack(const char *archive_path, const char *output_dir_or_null,
                    kram_unpack_stats_t *stats, bool quiet) {
    double t0 = kram_now_sec();
    zip_reader_t z;
    if (!zip_open(&z, archive_path, NULL, NULL, NULL)) return false;
    kram_input_prefetch(&z.in, z.count);
    zip_unpack_ctx_t ctx;
    ctx.reader = &z;
    ctx.dir = output_dir_or_null;
    size_t pos = z.start, files_ok = 0, remaining = z.count;
    bool all_ok = true;
    /* Workers use checked positional reads. Only this thread touches the
     * header cache, between batches when no file reads are active. */
    while (remaining) {
        size_t n = 0, first = pos;
        while (n < remaining && n < ZIP_READ_BATCH && pos - first < 1024u * 1024) {
            if (!zip_next(&z, &pos, &ctx.entries[n], true)) {
                for (size_t i = 0; i < n; i++) free(ctx.entries[i].name);
                all_ok = false;
                goto finish;
            }
            n++;
        }
        kram_parallel_for(n, 24, par_zip_unpack, &ctx);
        for (size_t i = 0; i < n; i++) {
            if (!ctx.ok[i]) all_ok = false;
            else if (!ctx.entries[i].is_dir) files_ok++;
            free(ctx.entries[i].name);
        }
        remaining -= n;
    }
finish:
    kram_input_close(&z.in);
    double elapsed = kram_now_sec() - t0;
    if (stats) {
        stats->file_count = z.files;
        stats->verified_ok = files_ok;
        stats->total_raw_bytes = z.total_raw;
        stats->elapsed_sec = elapsed;
    }
    if (!quiet) {
        double mb = (double)z.total_raw / 1048576.0;
        printf("%s ZIP %zu/%zu files (%.2f MB) in %.2fs (%.1f MB/s)\n",
               output_dir_or_null ? "Unpacked" : "Verified",
               files_ok, z.files, mb, elapsed, elapsed > 0 ? mb / elapsed : 0.0);
    }
    return all_ok && pos == z.end && files_ok == z.files;
}

bool zip_arc_info(const char *archive_path) {
    zip_reader_t z;
    if (!zip_open(&z, archive_path, NULL, NULL, NULL)) return false;
    printf("ZIP Archive: %s (%zu files, %.2f MB raw -> %.2f MB archive, %.2f%%)\n",
           archive_path, z.files, (double)z.total_raw / 1048576.0, (double)z.in.len / 1048576.0,
           z.total_raw ? 100.0 * (double)z.in.len / (double)z.total_raw : 0.0);
    printf("  %-8s %12s %12s %8s %8s  %s\n", "Method", "Raw Bytes", "Comp Bytes", "Ratio", "CRC32", "Name");
    size_t pos = z.start;
    for (size_t i = 0; i < z.count; i++) {
        zip_entry_t e;
        if (!zip_next(&z, &pos, &e, true)) { kram_input_close(&z.in); return false; }
        if (!e.is_dir) {
            printf("  %-8s %12llu %12llu %7.2f%% %08X  %s\n",
                   zip_method_name(e.method), (unsigned long long)e.uncomp_size, (unsigned long long)e.comp_size,
                   e.uncomp_size ? 100.0 * (double)e.comp_size / (double)e.uncomp_size : 0.0,
                   e.crc32, e.name);
        }
        free(e.name);
    }
    kram_input_close(&z.in);
    return pos == z.end;
}

bool zip_arc_list(const char *archive_path, kram_arc_listing_t *out) {
    memset(out, 0, sizeof(*out));
    zip_reader_t z;
    if (!zip_open(&z, archive_path, out, NULL, NULL)) return false;
    out->fmt = ARC_FMT_ZIP;
    snprintf(out->format_detail, sizeof(out->format_detail), "ZIP/ZIP64");
    out->archive_bytes = z.in.len;
    out->total_raw_bytes = z.total_raw;
    kram_input_close(&z.in);
    return true;
}

bool zip_arc_extract_one(const char *archive_path, const char *entry_path, kram_buf_t *out) {
    buf_init(out);
    zip_reader_t z;
    zip_entry_t e = {0};
    if (!entry_path || !zip_open(&z, archive_path, NULL, entry_path, &e)) return false;
    size_t pos = 0;
    bool ok = e.name && e.uncomp_size <= 256u * 1024 * 1024 && zip_payload(&z, &e, &pos);
    if (ok && e.uncomp_size) {
        out->data = malloc((size_t)e.uncomp_size);
        if (out->data) out->cap = (size_t)e.uncomp_size;
        else ok = false;
    }
    if (ok) ok = zip_stream(&z, &e, pos, NULL, out);
    if (!ok) buf_free(out);
    free(e.name);
    kram_input_close(&z.in);
    return ok;
}
