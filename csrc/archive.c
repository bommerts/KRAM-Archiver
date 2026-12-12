#include "kram.h"
#include "blake3.h"
#ifdef _WIN32
#include <windows.h>
#endif

/* ============================================================================
 * KRAM Pure C Archive Orchestrator (Pack, Unpack, Verify, Info)
 * ============================================================================ */

typedef struct {
    char *rel_path;
    char *full_path;
    uint64_t size;
} file_item_t;

typedef struct {
    file_item_t *items;
    size_t count;
    size_t cap;
} file_list_t;

static void flist_push(file_list_t *fl, const char *rel, const char *full, uint64_t size) {
    if (fl->count == fl->cap) {
        fl->cap = fl->cap ? fl->cap * 2 : 64;
        fl->items = (file_item_t *)realloc(fl->items, fl->cap * sizeof(file_item_t));
    }
    fl->items[fl->count].rel_path  = _strdup(rel);
    fl->items[fl->count].full_path = _strdup(full);
    fl->items[fl->count].size      = size;
    fl->count++;
}

static void flist_free(file_list_t *fl) {
    for (size_t i = 0; i < fl->count; i++) {
        free(fl->items[i].rel_path);
        free(fl->items[i].full_path);
    }
    free(fl->items);
}

/* Sort files by (ext, full_rel_path) to preserve crate/package directory locality! */
static int cmp_file_item(const void *a, const void *b) {
    const file_item_t *fa = (const file_item_t *)a;
    const file_item_t *fb = (const file_item_t *)b;
    const char *ea = kram_get_ext(fa->rel_path);
    const char *eb = kram_get_ext(fb->rel_path);
    int r = _stricmp(ea, eb);
    if (r != 0) return r;
    return strcmp(fa->rel_path, fb->rel_path);
}

typedef struct {
    kram_buf_t raw;
    uint64_t raw_size;
    uint8_t hash[32];
    kram_tx_out_t tx;
    int32_t delta_base_idx; /* >= 0 if candidate for depth-1 delta */
    bool ok;
} pack_file_work_t;

typedef struct {
    file_list_t *fl;
    pack_file_work_t *work;
    kram_prog_span_t *span;
} read_ctx_t;

static void par_read_hash(size_t i, void *arg) {
    read_ctx_t *ctx = (read_ctx_t *)arg;
    pack_file_work_t *w = &ctx->work[i];
    buf_init(&w->raw);
    w->ok = kram_read_file(ctx->fl->items[i].full_path, &w->raw) &&
            w->raw.len == ctx->fl->items[i].size;
    if (w->ok) kram_blake3(w->raw.data, w->raw.len, w->hash);
    kram_prog_span_add(ctx->span, ctx->fl->items[i].size + 4096ULL);
}

static void par_transform(size_t i, void *arg) {
    read_ctx_t *ctx = (read_ctx_t *)arg;
    pack_file_work_t *w = &ctx->work[i];
    if (!w->ok) return;
    uint64_t weight = (uint64_t)w->raw.len + 4096ULL;
    if (w->delta_base_idx >= 0) {
        pack_file_work_t *base = &ctx->work[w->delta_base_idx];
        if (tx_delta_forward((uint32_t)w->delta_base_idx, base->raw.data, base->raw.len,
                             w->raw.data, w->raw.len, &w->tx)) {
            kram_prog_span_add(ctx->span, weight);
            return;
        }
    }
    tx_forward(ctx->fl->items[i].rel_path, w->raw.data, w->raw.len, 0, &w->tx);
    kram_prog_span_add(ctx->span, weight);
}

static void pool_ingest_tx(kram_chunk_pool_t *pool, const kram_tx_out_t *src, kram_tx_node_t *dst) {
    memset(dst, 0, sizeof(*dst));
    dst->kind = src->kind;
    buf_init(&dst->meta);
    if (src->meta.len > 0) buf_append(&dst->meta, src->meta.data, src->meta.len);

    dst->n_streams = src->n_streams;
    if (src->n_streams > 0) {
        dst->streams = (kram_stream_recipe_t *)calloc(src->n_streams, sizeof(kram_stream_recipe_t));
        for (size_t i = 0; i < src->n_streams; i++) {
            pool_add_stream(pool, src->streams[i].sclass,
                            src->streams[i].data.data, src->streams[i].data.len,
                            &dst->streams[i]);
        }
    }

    dst->n_children = src->n_children;
    if (src->n_children > 0) {
        dst->children = (kram_tx_node_t *)calloc(src->n_children, sizeof(kram_tx_node_t));
        for (size_t i = 0; i < src->n_children; i++) {
            pool_ingest_tx(pool, &src->children[i], &dst->children[i]);
        }
    }
}

typedef struct {
    kram_sclass_t *classes;
    kram_buf_t *raw_bufs;
    kram_codec_t *codecs;
    kram_buf_t *comp_bufs;
    kram_mode_t mode;
    kram_prog_span_t *span;
} bkt_comp_ctx_t;

static void par_compress_bucket(size_t i, void *arg) {
    bkt_comp_ctx_t *ctx = (bkt_comp_ctx_t *)arg;
    /* In Neural mode, first compute CPU baseline (LZMA2/Zstd/rANS) for every bucket;
     * then neural GPU runs sequentially on eligible high-entropy text/code/xml buckets
     * and only replaces CPU if strictly smaller! */
    kram_mode_t cpu_m = (ctx->mode == MODE_NEURAL) ? MODE_MAX : ctx->mode;
    backend_compress_cpu_prog(ctx->classes[i], ctx->raw_bufs[i].data, ctx->raw_bufs[i].len,
                              cpu_m, &ctx->codecs[i], &ctx->comp_bufs[i], ctx->span);
}

static bool neural_eligible_class(kram_sclass_t sc) {
    return (sc == SCLASS_TEXT_PROSE || sc == SCLASS_SOURCE_CODE ||
            sc == SCLASS_XML_MARKUP || sc == SCLASS_STRUCTURED_TEXT);
}

/* Large jobs use ordinary v3 raw recipes. Spool compressed buckets beside
 * the target so the header can be written once their exact sizes are known. */
#define BLOCK_BYTES (8u * 1024 * 1024)
#define SMALL_JOB_BYTES (64u * 1024 * 1024)

static bool write_block(FILE *spool, kram_manifest_t *m, kram_buf_t *block, uint64_t *offset) {
    kram_bucket_rec_t *b = &m->buckets[m->n_buckets];
    b->id = (uint16_t)m->n_buckets++;
    b->raw_size = block->len;
    b->payload_offset = *offset;
    b->sclass = SCLASS_RAW_BINARY;
    kram_buf_t packed = {0};
    int level = m->mode == MODE_FAST ? 3 : (m->mode == MODE_BALANCED ? 7 : 15);
    bool compressed = zstd_compress_buf(block->data, block->len, level, false, &packed)
                      && packed.len < block->len;
    const kram_buf_t *src = compressed ? &packed : block;
    b->codec = compressed ? CODEC_ZSTD : CODEC_STORE;
    b->compressed_size = src->len;
    *offset += src->len;
    bool ok = fwrite(src->data, 1, src->len, spool) == src->len;
    buf_free(&packed);
    block->len = 0;
    return ok;
}

static bool stream_pack(const kram_in_list_t *list, const char *path, kram_mode_t mode,
                        uint64_t total, kram_pack_stats_t *stats, bool quiet) {
    double start = kram_now_sec();
    uint64_t count = total / BLOCK_BYTES + (total % BLOCK_BYTES != 0);
    if (count > UINT16_MAX + 1u || list->count > KRAM_MAX_FILES) {
        fprintf(stderr, "Input exceeds KRAM block or file count limit.\n");
        return false;
    }
    kram_output_t spool, dest;
    if (!kram_output_open(&spool, path)) return false;
    kram_manifest_t man = {0};
    man.version = KRAM_VERSION;
    man.mode = mode;
    man.total_raw_bytes = total;
    man.files = (kram_file_entry_t *)calloc(list->count, sizeof(*man.files));
    man.chunks = (kram_chunk_rec_t *)calloc(list->count + (size_t)count, sizeof(*man.chunks));
    man.buckets = count ? (kram_bucket_rec_t *)calloc((size_t)count, sizeof(*man.buckets)) : NULL;
    kram_buf_t block = {0}, header = {0}, packed = {0};
    uint64_t offset = 0, size = 0;
    bool ok = false;
    if (!man.files || !man.chunks || (count && !man.buckets)) goto cleanup;
    buf_init_cap(&block, BLOCK_BYTES);
    kram_prog_span_t span;
    kram_prog_span_init(&span, 0.02, 0.83, total, "Compressing in blocks...");
    for (size_t i = 0; i < list->count; i++) {
        const kram_in_file_t *item = &list->items[i];
        kram_file_entry_t *f = &man.files[man.n_files++];
        f->path = _strdup(item->rel_path);
        f->raw_size = item->size;
        f->root.kind = TX_RAW;
        f->root.n_streams = 1;
        kram_stream_recipe_t *s = f->root.streams = (kram_stream_recipe_t *)calloc(1, sizeof(*s));
        if (!s || !f->path) goto cleanup;
        s->sclass = SCLASS_RAW_BINARY;
        s->raw_len = item->size;
        s->chunk_ids = (uint32_t *)malloc((size_t)(item->size / BLOCK_BYTES + 2) * sizeof(uint32_t));
        if (!s->chunk_ids) goto cleanup;
        FILE *fp = kram_open_read(item->full_path);
        if (!fp) goto cleanup;
        blake3_hasher hash;
        blake3_hasher_init(&hash);
        uint64_t left = item->size;
        while (left) {
            size_t n = BLOCK_BYTES - block.len;
            if (n > left) n = (size_t)left;
            if (fread(block.data + block.len, 1, n, fp) != n) { fclose(fp); goto cleanup; }
            blake3_hasher_update(&hash, block.data + block.len, n);
            kram_chunk_rec_t *chunk = &man.chunks[man.n_chunks];
            s->chunk_ids[s->n_chunks++] = (uint32_t)man.n_chunks++;
            chunk->bucket_id = (uint16_t)man.n_buckets;
            chunk->offset_in_bucket = block.len;
            chunk->len = n;
            block.len += n;
            left -= n;
            if (block.len == BLOCK_BYTES && !write_block(spool.fp, &man, &block, &offset)) {
                fclose(fp);
                goto cleanup;
            }
            kram_prog_span_add(&span, n);
        }
        bool complete = fgetc(fp) == EOF && !ferror(fp);
        fclose(fp);
        if (!complete) goto cleanup;
        blake3_hasher_finalize(&hash, f->blake3, 32);
    }
    if (block.len && !write_block(spool.fp, &man, &block, &offset)) goto cleanup;
    if (fflush(spool.fp) || kram_seek(spool.fp, 0, SEEK_SET)) goto cleanup;
    manifest_encode(&man, &header);
    if (header.len > KRAM_MANIFEST_LIMIT) goto cleanup;
    bool compressed = zstd_compress_buf(header.data, header.len, 5, false, &packed) && packed.len < header.len;
    kram_buf_t *meta = compressed ? &packed : &header;
    uint8_t prefix[KRAM_MAGIC_LEN + 5] = KRAM_MAGIC;
    prefix[KRAM_MAGIC_LEN] = compressed ? CODEC_ZSTD : CODEC_STORE;
    for (int j = 0; j < 4; j++) prefix[KRAM_MAGIC_LEN + 1 + j] = (uint8_t)(meta->len >> (8*j));
    size = sizeof(prefix) + meta->len + offset;
    if (!kram_output_open(&dest, path)) goto cleanup;
    ok = fwrite(prefix, 1, sizeof(prefix), dest.fp) == sizeof(prefix) &&
         fwrite(meta->data, 1, meta->len, dest.fp) == meta->len;
    for (uint64_t pos = 0; ok && pos < offset;) {
        size_t n = offset - pos > BLOCK_BYTES ? BLOCK_BYTES : (size_t)(offset - pos);
        ok = fread(block.data, 1, n, spool.fp) == n && fwrite(block.data, 1, n, dest.fp) == n;
        pos += n;
        kram_progress_report(0.85 + 0.12 * (double)pos / offset, "Writing archive...");
    }
    if (!ok) kram_output_abort(&dest);
cleanup:
    kram_output_abort(&spool);
    buf_free(&header);
    buf_free(&packed);
    buf_free(&block);
    manifest_free(&man);
    if (!ok || !kram_output_finish(&dest, list->count, total)) return false;
    if (stats) {
        stats->file_count = list->count;
        stats->total_raw_bytes = total;
        stats->archive_bytes = size;
        stats->dedup_saved_bytes = 0;
        stats->elapsed_sec = kram_now_sec() - start;
    }
    kram_progress_report(1.0, "Done");
    if (!quiet) printf("Packed and verified %zu files (%.2f MB -> %.2f MB) -> %s\n",
                       list->count, total / 1048576.0, size / 1048576.0, path);
    return true;
}

bool kram_pack_list(const kram_in_list_t *in_list, const char *output_path, kram_mode_t mode,
                    const kram_neural_opts_t *nopts, kram_pack_stats_t *stats, bool quiet) {
    double t0 = kram_now_sec();
    if (!in_list || in_list->count == 0) {
        fprintf(stderr, "Error: no input files to pack\n");
        return false;
    }

    uint64_t bytes = 0, names = 0;
    for (size_t i = 0; i < in_list->count; i++) {
        names += strlen(in_list->items[i].rel_path);
        if (names + 39 * in_list->count > KRAM_MANIFEST_LIMIT) {
            fprintf(stderr, "File list exceeds the KRAM manifest size limit.\n");
            return false;
        }
        if (in_list->items[i].size > UINT64_MAX - bytes) return false;
        bytes += in_list->items[i].size;
    }
    if (bytes > SMALL_JOB_BYTES || in_list->count > 4096)
        return stream_pack(in_list, output_path, mode, bytes, stats, quiet);

    file_list_t fl = {0};
    uint64_t read_units = 0;
    for (size_t i = 0; i < in_list->count; i++) {
        flist_push(&fl, in_list->items[i].rel_path, in_list->items[i].full_path, in_list->items[i].size);
        read_units += in_list->items[i].size + 4096ULL;
    }

    qsort(fl.items, fl.count, sizeof(file_item_t), cmp_file_item);

    pack_file_work_t *work = (pack_file_work_t *)calloc(fl.count, sizeof(pack_file_work_t));
    for (size_t i = 0; i < fl.count; i++) work[i].delta_base_idx = -1;

    kram_prog_span_t read_span;
    kram_prog_span_init(&read_span, 0.02, 0.10, read_units, "Reading & hashing files...");
    read_ctx_t rctx = { &fl, work, &read_span };
    kram_parallel_for(fl.count, kram_cpu_count(), par_read_hash, &rctx);

    uint64_t total_raw = 0;
    uint64_t tx_units = 0;
    for (size_t i = 0; i < fl.count; i++) {
        if (!work[i].ok) {
            fprintf(stderr, "Error reading file: %s\n", fl.items[i].full_path);
            for (size_t j = 0; j < fl.count; j++) buf_free(&work[j].raw);
            free(work); flist_free(&fl); return false;
        }
        total_raw += work[i].raw.len;
        tx_units += (uint64_t)work[i].raw.len + 4096ULL;
    }

    /* Depth-1 DeltaRef detection across ANY earlier file with the same basename
     * (preserves full directory/crate locality while catching versioned backups!). */
    for (size_t i = 1; i < fl.count; i++) {
        const char *bi = kram_get_basename(fl.items[i].rel_path);
        for (size_t j = 0; j < i; j++) {
            if (work[j].delta_base_idx >= 0) continue; /* keep depth <= 1 */
            if (_stricmp(kram_get_basename(fl.items[j].rel_path), bi) == 0) {
                if (memcmp(work[i].hash, work[j].hash, 32) != 0) {
                    /* Only delta if sizes are within 3x of each other (avoids unrelated mod.rs) */
                    size_t a = work[i].raw.len, b = work[j].raw.len;
                    if (a > 0 && b > 0 && a <= b * 3 && b <= a * 3) {
                        work[i].delta_base_idx = (int32_t)j;
                    }
                }
                break;
            }
        }
    }

    /* Parallel reversible transform stage */
    kram_prog_span_t tx_span;
    kram_prog_span_init(&tx_span, 0.12, 0.13, tx_units, "Running domain transforms...");
    rctx.span = &tx_span;
    kram_parallel_for(fl.count, 4, par_transform, &rctx);

    /* Free raw file bytes immediately after transforms finish! */
    for (size_t i = 0; i < fl.count; i++) {
        work[i].raw_size = work[i].raw.len;
        buf_free(&work[i].raw);
    }

    /* Deduplicate & pool streams into typed global buckets */
    kram_prog_span_t dedup_span;
    kram_prog_span_init(&dedup_span, 0.25, 0.09, tx_units + 4096ULL, "Deduplicating streams...");
    kram_chunk_pool_t *pool = pool_create(fl.count);
    kram_manifest_t man;
    memset(&man, 0, sizeof(man));
    man.version = KRAM_VERSION;
    man.mode = mode;
    man.total_raw_bytes = total_raw;
    man.n_files = fl.count;
    man.files = (kram_file_entry_t *)calloc(fl.count, sizeof(kram_file_entry_t));

    for (size_t i = 0; i < fl.count; i++) {
        man.files[i].path = _strdup(fl.items[i].rel_path);
        man.files[i].raw_size = work[i].raw_size;
        memcpy(man.files[i].blake3, work[i].hash, 32);
        pool_ingest_tx(pool, &work[i].tx, &man.files[i].root);
        tx_out_free(&work[i].tx);
        kram_prog_span_add(&dedup_span, work[i].raw_size + 4096ULL);
    }
    free(work);
    kram_sclass_t *bkt_classes = NULL;
    kram_buf_t *bkt_raw = NULL;
    size_t n_buckets = 0;
    pool_build_buckets(pool, &bkt_classes, &bkt_raw, &n_buckets,
                       &man.chunks, &man.n_chunks, &man.total_dedup_saved);
    pool_destroy(pool);
    kram_prog_span_add(&dedup_span, 4096ULL);

    kram_codec_t *bkt_codecs = n_buckets ? (kram_codec_t *)calloc(n_buckets, sizeof(kram_codec_t)) : NULL;
    kram_buf_t   *bkt_comp   = n_buckets ? (kram_buf_t *)calloc(n_buckets, sizeof(kram_buf_t)) : NULL;

    bool do_neural = (mode == MODE_NEURAL && kram_neural_available());
    kram_mode_t cpu_m = (mode == MODE_NEURAL) ? MODE_MAX : mode;
    uint64_t comp_units = 0;
    for (size_t i = 0; i < n_buckets; i++) {
        comp_units += backend_cpu_work_units(bkt_classes[i], bkt_raw[i].len, cpu_m);
    }
    double cpu_span_frac = do_neural ? 0.42 : 0.58;
    kram_prog_span_t comp_span;
    kram_prog_span_init(&comp_span, 0.34, cpu_span_frac, comp_units, "Compressing buckets...");
    bkt_comp_ctx_t bctx = { bkt_classes, bkt_raw, bkt_codecs, bkt_comp, mode, &comp_span };
    /* Each LZMA encoder has its own dictionary and match finder. */
    kram_parallel_for(n_buckets, cpu_m == MODE_FAST ? 4 : 2, par_compress_bucket, &bctx);

    /* Keep only the smaller representation after a byte-for-byte round trip. */
    bool used_neural = false;
    if (do_neural) {
        uint64_t n_units = 0;
        for (size_t i = 0; i < n_buckets; i++) {
            if (!neural_eligible_class(bkt_classes[i]) || bkt_raw[i].len < 2048) continue;
            double cpu_bpb = (double)bkt_comp[i].len / (double)bkt_raw[i].len;
            if (cpu_bpb < 0.08) continue;
            n_units += (uint64_t)bkt_raw[i].len;
        }
        kram_prog_span_t n_span;
        kram_prog_span_init(&n_span, 0.76, 0.16, n_units, "Running neural GPU pass...");
        for (size_t i = 0; i < n_buckets; i++) {
            if (!neural_eligible_class(bkt_classes[i])) continue;
            if (bkt_raw[i].len < 2048) continue;
            /* Smart pre-filter: if CPU LZMA2 already crushed it below 0.08 b/B (ultra-repetitive),
             * LLM cannot beat LZMA2's long-range exact matches -> skip GPU time! */
            double cpu_bpb = (double)bkt_comp[i].len / (double)bkt_raw[i].len;
            if (cpu_bpb < 0.08) continue;

            kram_buf_t ncomp = {0}, checked = {0};
            if (kram_neural_compress(bkt_raw[i].data, bkt_raw[i].len, nopts, &ncomp) &&
                ncomp.len < bkt_comp[i].len &&
                kram_neural_decompress(ncomp.data, ncomp.len, &checked) &&
                checked.len == bkt_raw[i].len &&
                !memcmp(checked.data, bkt_raw[i].data, checked.len)) {
                buf_free(&bkt_comp[i]);
                bkt_comp[i] = ncomp;
                bkt_codecs[i] = CODEC_NEURAL_GPU;
                used_neural = true;
            } else {
                buf_free(&ncomp);
            }
            buf_free(&checked);
            kram_prog_span_add(&n_span, (uint64_t)bkt_raw[i].len);
        }
    }

    kram_progress_report(0.92, "Finalizing archive...");

    /* Populate manifest bucket records and compute payload offsets. */
    man.n_buckets = n_buckets;
    man.buckets = n_buckets ? (kram_bucket_rec_t *)calloc(n_buckets, sizeof(kram_bucket_rec_t)) : NULL;
    uint64_t pay_off = 0;
    for (size_t i = 0; i < n_buckets; i++) {
        man.buckets[i].id = (uint16_t)i;
        man.buckets[i].sclass = bkt_classes[i];
        man.buckets[i].codec = bkt_codecs[i];
        man.buckets[i].raw_size = bkt_raw[i].len;
        man.buckets[i].compressed_size = bkt_comp[i].len;
        man.buckets[i].payload_offset = pay_off;
        pay_off += bkt_comp[i].len;
        buf_free(&bkt_raw[i]);
    }
    free(bkt_raw);
    free(bkt_classes);
    free(bkt_codecs);

    /* Compress manifest itself with Zstd (or LZMA2 in max/neural) */
    kram_buf_t man_raw, man_comp;
    buf_init(&man_raw);
    buf_init(&man_comp);
    manifest_encode(&man, &man_raw);
    uint8_t man_codec = (mode == MODE_FAST) ? CODEC_ZSTD : CODEC_LZMA2;
    bool mok = (man_codec == CODEC_ZSTD) ?
               zstd_compress_buf(man_raw.data, man_raw.len, 9, false, &man_comp) :
               lzma2_compress_buf(man_raw.data, man_raw.len, 6, &man_comp);
    if (!mok || man_comp.len >= man_raw.len) {
        man_codec = CODEC_STORE;
        man_comp.len = 0;
        buf_append(&man_comp, man_raw.data, man_raw.len);
    }
    buf_free(&man_raw);

    /* Assemble final .krm archive file:
     *   [6B magic "KRAM\x02\x00"][1B man_codec][4B man_comp_len][man_comp][bucket payloads...] */
    kram_buf_t out_file;
    buf_init_cap(&out_file, 16 + man_comp.len + (size_t)pay_off);
    buf_append(&out_file, KRAM_MAGIC, KRAM_MAGIC_LEN);
    buf_push(&out_file, man_codec);
    buf_append_u32le(&out_file, (uint32_t)man_comp.len);
    buf_append(&out_file, man_comp.data, man_comp.len);
    buf_free(&man_comp);

    for (size_t i = 0; i < n_buckets; i++) {
        buf_append(&out_file, bkt_comp[i].data, bkt_comp[i].len);
        buf_free(&bkt_comp[i]);
    }
    free(bkt_comp);

    size_t archive_size = out_file.len;
    size_t file_count = fl.count;
    uint64_t saved = man.total_dedup_saved;
    manifest_free(&man);
    flist_free(&fl);
    bool wrote = kram_write_archive(output_path, &out_file, file_count, total_raw);
    double elapsed = kram_now_sec() - t0;

    if (stats) {
        stats->file_count = file_count;
        stats->total_raw_bytes = total_raw;
        stats->archive_bytes = archive_size;
        stats->dedup_saved_bytes = saved;
        stats->elapsed_sec = elapsed;
    }
    if (wrote) kram_progress_report(1.0, "Done");
    if (!quiet && wrote) {
        if (used_neural)
            fprintf(stderr, "Restoring this archive requires a compatible NVIDIA GPU and the matching model.\n");
        double mb = (double)total_raw / 1048576.0;
        double ratio = total_raw ? (100.0 * (double)archive_size / (double)total_raw) : 0.0;
        printf("Packed %zu files (%.2f MB -> %.2f MB, %.2f%%) in %.2fs (%.1f MB/s) -> %s\n",
               file_count, mb, (double)archive_size / 1048576.0, ratio,
               elapsed, elapsed > 0 ? mb / elapsed : 0.0, output_path);
    }

    buf_free(&out_file);
    return wrote;
}

/* ============================================================================
 * Unpack & Verify
 * ============================================================================ */
#define CACHE_BYTES (128u * 1024 * 1024)
#define MAX_BUFFERED_BYTES (512u * 1024 * 1024)

typedef struct {
    FILE *fp;
    uint64_t size, payload;
    kram_manifest_t man;
    kram_buf_t *cache;
    uint64_t held;
    size_t first;
    bool neural_decode_failed;
} reader_t;

static void reader_close(reader_t *r) {
    if (r->fp) fclose(r->fp);
    if (r->cache) {
        for (size_t i = 0; i < r->man.n_buckets; i++) buf_free(&r->cache[i]);
        free(r->cache);
    }
    manifest_free(&r->man);
}

static bool valid_node(const kram_tx_node_t *node, const kram_manifest_t *m, size_t index,
                       bool root, uint64_t *budget) {
    if (node->kind == TX_RAW && (node->n_streams != 1 || node->n_children)) return false;
    if (node->kind == TX_DELTA_REF) {
        uint32_t base;
        if (!root || !tx_delta_base_idx(node->meta.data, node->meta.len, &base) ||
            base >= index || m->files[base].root.kind == TX_DELTA_REF) return false;
    }
    for (size_t i = 0; i < node->n_streams; i++) {
        const kram_stream_recipe_t *s = &node->streams[i];
        if (s->raw_len > *budget) return false;
        *budget -= s->raw_len;
        uint64_t remaining = s->raw_len;
        for (size_t j = 0; j < s->n_chunks; j++) {
            uint32_t id = s->chunk_ids[j];
            if (id >= m->n_chunks || m->chunks[id].len > remaining) return false;
            remaining -= m->chunks[id].len;
        }
        if (remaining) return false;
    }
    for (size_t i = 0; i < node->n_children; i++)
        if (!valid_node(&node->children[i], m, index, false, budget)) return false;
    return true;
}

static bool valid_layout(const kram_manifest_t *m, uint64_t payload_size) {
    uint64_t next = 0, remaining = m->total_raw_bytes;
    for (size_t i = 0; i < m->n_buckets; i++) {
        const kram_bucket_rec_t *b = &m->buckets[i];
        if (b->payload_offset != next || !b->raw_size || !b->compressed_size ||
            b->compressed_size > payload_size - next || b->compressed_size > MAX_BUFFERED_BYTES ||
            b->raw_size > MAX_BUFFERED_BYTES ||
            (b->codec == CODEC_STORE && b->compressed_size != b->raw_size)) return false;
        if (b->codec_meta.len) {
            const uint8_t *p = b->codec_meta.data;
            if (b->codec != CODEC_NEURAL_GPU || b->codec_meta.len != 45 || memcmp(p, "CPU1", 4) ||
                p[4] >= CODEC_NEURAL_GPU || rd_u64le(p + 5) < 16 ||
                rd_u64le(p + 5) >= b->compressed_size) return false;
        }
        next += b->compressed_size;
    }
    if (next != payload_size) return false;
    for (size_t i = 0; i < m->n_files; i++) {
        const kram_file_entry_t *f = &m->files[i];
        char check[KRAM_PATH_CAP];
        if (f->raw_size > remaining || !kram_safe_out_path(".", f->path, check, sizeof(check))) return false;
        remaining -= f->raw_size;
        bool raw = f->root.kind == TX_RAW;
        uint64_t budget = raw ? f->raw_size : MAX_BUFFERED_BYTES;
        if ((!raw && f->raw_size > MAX_BUFFERED_BYTES) ||
            !valid_node(&f->root, m, i, true, &budget) || (raw && budget)) return false;
    }
    return remaining == 0;
}

static bool reader_open(reader_t *r, const char *path) {
    memset(r, 0, sizeof(*r));
    r->fp = kram_open_read(path);
    if (!r->fp) return false;
    uint8_t hdr[KRAM_MAGIC_LEN + 5];
    kram_buf_t decoded = {0};
    uint8_t *meta = NULL;
    int64_t size = kram_seek(r->fp, 0, SEEK_END) ? -1 : kram_tell(r->fp);
    if (size < (int64_t)sizeof(hdr) || kram_seek(r->fp, 0, SEEK_SET) ||
        fread(hdr, 1, sizeof(hdr), r->fp) != sizeof(hdr) || memcmp(hdr, KRAM_MAGIC, KRAM_MAGIC_LEN)) goto fail;
    uint32_t n = rd_u32le(hdr + KRAM_MAGIC_LEN + 1);
    kram_codec_t codec = (kram_codec_t)hdr[KRAM_MAGIC_LEN];
    if (!n || n > KRAM_MANIFEST_LIMIT || n > (uint64_t)size - sizeof(hdr) || codec > CODEC_LZMA2) goto fail;
    r->size = size;
    r->payload = sizeof(hdr) + n;
    meta = (uint8_t *)malloc(n);
    if (!meta || fread(meta, 1, n, r->fp) != n ||
        !backend_decompress_cpu(codec, meta, n, &decoded, KRAM_MANIFEST_LIMIT) ||
        !manifest_decode(decoded.data, decoded.len, &r->man) ||
        !valid_layout(&r->man, r->size - r->payload)) goto fail;
    if (r->man.n_buckets) {
        r->cache = (kram_buf_t *)calloc(r->man.n_buckets, sizeof(*r->cache));
        if (!r->cache) goto fail;
    }
    free(meta);
    buf_free(&decoded);
    return true;
fail:
    free(meta);
    buf_free(&decoded);
    reader_close(r);
    return false;
}

static const uint8_t *read_chunk(reader_t *r, const kram_chunk_rec_t *chunk) {
    size_t id = chunk->bucket_id;
    kram_buf_t *raw = &r->cache[id];
    const kram_bucket_rec_t *b = &r->man.buckets[id];
    if (!raw->data) {
        while (r->held && r->held + b->raw_size > CACHE_BYTES) {
            kram_buf_t *old = &r->cache[r->first];
            r->held -= old->len;
            buf_free(old);
            r->first = (r->first + 1) % r->man.n_buckets;
        }
        size_t n = (size_t)b->compressed_size;
        if (kram_seek(r->fp, (int64_t)(r->payload + b->payload_offset), SEEK_SET)) return NULL;
        uint8_t *bytes = (uint8_t *)malloc(n);
        if (!bytes || fread(bytes, 1, n, r->fp) != n) { free(bytes); return NULL; }
        kram_codec_t codec = b->codec;
        size_t skip = 0;
        /* Older CPU1 archives carry a recovery copy after the neural payload. */
        if (b->codec_meta.len) {
            const uint8_t *p = b->codec_meta.data;
            codec = (kram_codec_t)p[4];
            skip = (size_t)rd_u64le(p + 5);
            uint8_t hash[32];
            kram_blake3(bytes, skip, hash);
            if (memcmp(hash, p + 13, 32)) { free(bytes); return NULL; }
        }
        bool ok;
        if (codec == CODEC_STORE && n - skip == b->raw_size && !skip) {
            raw->data = bytes;
            raw->len = raw->cap = n;
            bytes = NULL;
            ok = true;
        } else if (codec == CODEC_NEURAL_GPU) {
            ok = kram_neural_decompress(bytes, n, raw);
            if (!ok) {
                r->neural_decode_failed = true;
                fprintf(stderr, "Neural decoding failed. Check for a compatible NVIDIA GPU and the matching model.\n");
            }
        } else {
            ok = backend_decompress_cpu(codec, bytes + skip, n - skip, raw, (size_t)b->raw_size);
        }
        free(bytes);
        if (!ok || raw->len != b->raw_size) { buf_free(raw); return NULL; }
        if (!r->held) r->first = id;
        r->held += raw->len;
    }
    return raw->data + (size_t)chunk->offset_in_bucket;
}

static bool reconstruct_node(reader_t *r, const kram_tx_node_t *node, kram_buf_t *out) {
    const kram_manifest_t *man = &r->man;
    /* Gather streams from deduplicated chunk pool */
    kram_buf_t *streams = node->n_streams ? (kram_buf_t *)calloc(node->n_streams, sizeof(kram_buf_t)) : NULL;
    if (node->n_streams && !streams) return false;
    for (size_t s = 0; s < node->n_streams; s++) {
        const kram_stream_recipe_t *sr = &node->streams[s];
        buf_init_cap(&streams[s], (size_t)sr->raw_len);
        for (size_t c = 0; c < sr->n_chunks; c++) {
            uint32_t cid = sr->chunk_ids[c];
            if (cid >= man->n_chunks) { goto fail_s; }
            const kram_chunk_rec_t *cr = &man->chunks[cid];
            const uint8_t *data = read_chunk(r, cr);
            if (!data) goto fail_s;
            buf_append(&streams[s], data, (size_t)cr->len);
        }
    }

    if (node->kind == TX_DELTA_REF) {
        uint32_t bidx = 0;
        kram_buf_t base = {0};
        bool ok = tx_delta_base_idx(node->meta.data, node->meta.len, &bidx) &&
                  man->files[bidx].raw_size <= MAX_BUFFERED_BYTES &&
                  reconstruct_node(r, &man->files[bidx].root, &base) &&
                  tx_delta_inverse(node->meta.data, node->meta.len, streams, node->n_streams,
                                   base.data, base.len, out);
        buf_free(&base);
        for (size_t s = 0; s < node->n_streams; s++) buf_free(&streams[s]);
        free(streams);
        return ok;
    }

    kram_buf_t *children = node->n_children ? (kram_buf_t *)calloc(node->n_children, sizeof(kram_buf_t)) : NULL;
    if (node->n_children && !children) goto fail_s;
    bool ok = true;
    for (size_t ch = 0; ch < node->n_children; ch++) {
        buf_init(&children[ch]);
        if (!reconstruct_node(r, &node->children[ch], &children[ch])) {
            ok = false; break;
        }
    }
    if (ok) {
        ok = tx_inverse(node->kind, node->meta.data, node->meta.len,
                        streams, node->n_streams, children, node->n_children, out);
    }

    for (size_t ch = 0; ch < node->n_children; ch++) buf_free(&children[ch]);
    free(children);
    for (size_t s = 0; s < node->n_streams; s++) buf_free(&streams[s]);
    free(streams);
    return ok;

fail_s:
    for (size_t s = 0; s < node->n_streams; s++) buf_free(&streams[s]);
    free(streams);
    return false;
}

static bool read_entry(reader_t *r, const kram_file_entry_t *f, const char *dir, kram_buf_t *preview) {
    char dest[KRAM_PATH_CAP];
    kram_output_t file = {0};
    if (preview && f->raw_size > MAX_BUFFERED_BYTES) return false;
    if (dir && (!kram_safe_out_path(dir, f->path, dest, sizeof(dest)) ||
                !kram_output_open(&file, dest))) return false;
    blake3_hasher hash;
    blake3_hasher_init(&hash);
    bool ok = true;
    if (f->root.kind == TX_RAW) {
        const kram_stream_recipe_t *s = &f->root.streams[0];
        for (size_t i = 0; i < s->n_chunks; i++) {
            const kram_chunk_rec_t *chunk = &r->man.chunks[s->chunk_ids[i]];
            const uint8_t *data = read_chunk(r, chunk);
            size_t n = (size_t)chunk->len;
            if (!data || (dir && fwrite(data, 1, n, file.fp) != n)) { ok = false; break; }
            blake3_hasher_update(&hash, data, n);
            if (preview) buf_append(preview, data, n);
        }
    } else {
        kram_buf_t data = {0};
        ok = reconstruct_node(r, &f->root, &data) && data.len == f->raw_size;
        if (ok && data.len) {
            blake3_hasher_update(&hash, data.data, data.len);
            if (dir && fwrite(data.data, 1, data.len, file.fp) != data.len) ok = false;
            if (preview) buf_append(preview, data.data, data.len);
        }
        buf_free(&data);
    }
    uint8_t digest[32];
    blake3_hasher_finalize(&hash, digest, 32);
    if (!ok || memcmp(digest, f->blake3, 32)) {
        if (dir) kram_output_abort(&file);
        if (preview) buf_free(preview);
        fprintf(stderr, "Failed to restore or verify: %s\n", f->path);
        return false;
    }
    return !dir || kram_output_finish(&file, 0, 0);
}

bool kram_unpack(const char *archive_path, const char *dir, kram_unpack_stats_t *stats, bool quiet) {
    double start = kram_now_sec();
    reader_t r;
    if (!reader_open(&r, archive_path)) {
        fprintf(stderr, "Invalid or unsupported KRAM archive: %s\n", archive_path);
        return false;
    }
    size_t count = 0;
    while (count < r.man.n_files && read_entry(&r, &r.man.files[count], dir, NULL)) count++;
    bool ok = count == r.man.n_files;
    double elapsed = kram_now_sec() - start;
    if (stats) {
        stats->file_count = r.man.n_files;
        stats->verified_ok = count;
        stats->total_raw_bytes = r.man.total_raw_bytes;
        stats->elapsed_sec = elapsed;
        stats->neural_decode_failed = r.neural_decode_failed;
    }
    if (!quiet) printf("%s %zu/%zu files (%.2f MB) in %.2fs\n", dir ? "Unpacked" : "Verified",
                       count, r.man.n_files, (double)r.man.total_raw_bytes / 1048576.0, elapsed);
    reader_close(&r);
    return ok;
}

bool kram_info(const char *archive_path) {
    reader_t r;
    if (!reader_open(&r, archive_path)) {
        fprintf(stderr, "Error: invalid KRAM archive: %s\n", archive_path);
        return false;
    }
    const kram_manifest_t man = r.man;
    printf("KRAM Archive: %s (v%u, %zu files, %.2f MB raw -> %.2f MB archive, %.2f%%, dedup saved %.2f MB)\n",
           archive_path, man.version, man.n_files,
           (double)man.total_raw_bytes / 1048576.0, (double)r.size / 1048576.0,
           man.total_raw_bytes ? 100.0 * (double)r.size / (double)man.total_raw_bytes : 0.0,
           (double)man.total_dedup_saved / 1048576.0);
    printf("  %-22s %-10s %12s %12s %8s\n", "Bucket Class", "Codec", "Raw Bytes", "Comp Bytes", "Ratio");
    for (size_t i = 0; i < man.n_buckets; i++) {
        const kram_bucket_rec_t *b = &man.buckets[i];
        printf("  %-22s %-10s %12llu %12llu %7.2f%%\n",
               sclass_name(b->sclass), codec_name(b->codec),
               (unsigned long long)b->raw_size, (unsigned long long)b->compressed_size,
               b->raw_size ? 100.0 * (double)b->compressed_size / (double)b->raw_size : 0.0);
    }
    reader_close(&r);
    return true;
}

bool kram_pack(const char *input_path, const char *output_path, kram_mode_t mode,
               const kram_neural_opts_t *nopts, kram_pack_stats_t *stats, bool quiet) {
    kram_in_list_t fl;
    if (!kram_collect_inputs(input_path, &fl)) return false;
    bool ok = kram_pack_list(&fl, output_path, mode, nopts, stats, quiet);
    kram_in_list_free(&fl);
    return ok;
}

bool kram_list_krm(const char *archive_path, kram_arc_listing_t *out) {
    memset(out, 0, sizeof(*out));
    reader_t r;
    if (!reader_open(&r, archive_path)) return false;

    const kram_manifest_t man = r.man;
    out->fmt = ARC_FMT_KRM;
    snprintf(out->format_detail, sizeof(out->format_detail), "KRAM v%u", man.version);
    out->total_raw_bytes = man.total_raw_bytes;
    out->archive_bytes = r.size;
    out->dedup_saved_bytes = man.total_dedup_saved;

    out->n_buckets = man.n_buckets;
    if (man.n_buckets > 0) {
        out->buckets = (kram_list_bucket_t *)calloc(man.n_buckets, sizeof(kram_list_bucket_t));
        for (size_t i = 0; i < man.n_buckets; i++) {
            snprintf(out->buckets[i].sclass, sizeof(out->buckets[i].sclass), "%s", sclass_name(man.buckets[i].sclass));
            snprintf(out->buckets[i].codec, sizeof(out->buckets[i].codec), "%s", codec_name(man.buckets[i].codec));
            out->buckets[i].raw_size = man.buckets[i].raw_size;
            out->buckets[i].comp_size = man.buckets[i].compressed_size;
        }
    }

    double overall_ratio = (man.total_raw_bytes > 0) ? ((double)r.size / (double)man.total_raw_bytes) : 1.0;
    out->n_entries = man.n_files;
    if (man.n_files > 0) {
        out->entries = (kram_list_entry_t *)calloc(man.n_files, sizeof(kram_list_entry_t));
        for (size_t i = 0; i < man.n_files; i++) {
            const kram_file_entry_t *fe = &man.files[i];
            kram_list_entry_t *le = &out->entries[i];
            le->path = _strdup(fe->path);
            le->raw_size = fe->raw_size;
            /* Estimate per-file solid packed share proportionally using its bucket ratios if available */
            double est = (double)fe->raw_size * overall_ratio;
            if (fe->root.n_streams > 0) {
                double sum_est = 0.0;
                for (size_t s = 0; s < fe->root.n_streams; s++) {
                    const kram_stream_recipe_t *sr = &fe->root.streams[s];
                    double ratio = overall_ratio;
                    if (sr->n_chunks > 0 && sr->chunk_ids[0] < man.n_chunks) {
                        uint16_t bid = man.chunks[sr->chunk_ids[0]].bucket_id;
                        if (bid < man.n_buckets && man.buckets[bid].raw_size > 0) {
                            ratio = (double)man.buckets[bid].compressed_size / (double)man.buckets[bid].raw_size;
                        }
                    }
                    sum_est += (double)sr->raw_len * ratio;
                }
                if (sum_est > 0.0) est = sum_est;
            }
            le->packed_size = (uint64_t)(est + 0.5);
            le->checksum = rd_u32le(fe->blake3);
            snprintf(le->method, sizeof(le->method), "%s", tx_kind_name(fe->root.kind));
            le->is_dir = false;
            le->has_blake3 = true;
        }
    }

    reader_close(&r);
    return true;
}

bool kram_extract_one_krm(const char *archive_path, const char *entry_path, kram_buf_t *out) {
    buf_init(out);
    reader_t r;
    if (!reader_open(&r, archive_path)) return false;
    bool ok = false;
    for (size_t i = 0; i < r.man.n_files; i++) {
        if (!strcmp(r.man.files[i].path, entry_path)) {
            ok = read_entry(&r, &r.man.files[i], NULL, out);
            break;
        }
    }
    reader_close(&r);
    return ok;
}
