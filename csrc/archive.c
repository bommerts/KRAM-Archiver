#include "kram.h"
#include "blake3.h"
#ifdef _WIN32
#include <io.h>
#include <windows.h>
#else
#include <errno.h>
#include <sys/stat.h>
#include <unistd.h>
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

/* Size each phase separately. No worker or compression buffer stays alive
 * between operations. */
static int worker_limit(unsigned budget_mib, unsigned mib_per_worker, int cap) {
    int cores = kram_cpu_count();
    if (cap > cores) cap = cores;
    unsigned slots = budget_mib / mib_per_worker;
    if (slots < (unsigned)cap) cap = (int)slots;
    return cap > 0 ? cap : 1;
}

typedef struct {
    kram_buf_t raw;
    size_t last_use;
    uint8_t hash[32];
    kram_tx_out_t tx;
    int32_t delta_base_idx; /* >= 0 if candidate for depth-1 delta */
    bool ok;
} pack_file_work_t;

/* Sort an index only. The first occurrence of a name is always a non-delta base. */
typedef struct {
    const char *name;
    size_t index;
} name_index_t;

static int compare_names(const void *a, const void *b) {
    const name_index_t *x = a, *y = b;
    int order = _stricmp(x->name, y->name);
    return order ? order : (x->index > y->index) - (x->index < y->index);
}

static void find_delta_bases(const file_list_t *fl, pack_file_work_t *work) {
    if (fl->count < 2) return;
    name_index_t *names = malloc(fl->count * sizeof(*names));
    if (!names) return; /* Plain transforms remain valid without deltas. */
    for (size_t i = 0; i < fl->count; i++) {
        names[i].name = kram_get_basename(fl->items[i].rel_path);
        names[i].index = i;
    }
    qsort(names, fl->count, sizeof(*names), compare_names);
    for (size_t first = 0, next = 1; next < fl->count; next++) {
        if (_stricmp(names[first].name, names[next].name)) {
            first = next;
            continue;
        }
        size_t i = names[next].index, j = names[first].index;
        uint64_t a = fl->items[i].size, b = fl->items[j].size;
        if (a && b && a <= b * 3 && b <= a * 3) {
            work[i].delta_base_idx = (int32_t)j;
            work[j].last_use = i;
        }
    }
    free(names);
}

typedef struct {
    file_list_t *fl;
    pack_file_work_t *work;
    kram_prog_span_t *span;
    size_t first;
} read_ctx_t;

static void par_read_hash(size_t i, void *arg) {
    read_ctx_t *ctx = (read_ctx_t *)arg;
    i += ctx->first;
    pack_file_work_t *w = &ctx->work[i];
    buf_init(&w->raw);
    w->ok = kram_read_file(ctx->fl->items[i].full_path, &w->raw) &&
            w->raw.len == ctx->fl->items[i].size;
    if (w->ok) kram_blake3(w->raw.data, w->raw.len, w->hash);
    kram_prog_span_add(ctx->span, ctx->fl->items[i].size + 4096ULL);
}

static void par_transform(size_t i, void *arg) {
    read_ctx_t *ctx = (read_ctx_t *)arg;
    i += ctx->first;
    pack_file_work_t *w = &ctx->work[i];
    if (!w->ok) return;
    uint64_t weight = (uint64_t)w->raw.len + 4096ULL;
    if (w->delta_base_idx >= 0) {
        pack_file_work_t *base = &ctx->work[w->delta_base_idx];
        if (memcmp(w->hash, base->hash, 32) &&
            tx_delta_forward((uint32_t)w->delta_base_idx, base->raw.data, base->raw.len,
                             w->raw.data, w->raw.len, &w->tx)) {
            kram_prog_span_add(ctx->span, weight);
            return;
        }
    }
    tx_forward(ctx->fl->items[i].rel_path, &w->raw, 0, w->last_use != 0, &w->tx);
    kram_prog_span_add(ctx->span, weight);
}

static void pool_ingest_tx(kram_chunk_pool_t *pool, kram_tx_out_t *src, kram_tx_node_t *dst) {
    memset(dst, 0, sizeof(*dst));
    dst->kind = src->kind;
    dst->meta = src->meta;
    buf_init(&src->meta);

    dst->n_streams = src->n_streams;
    if (src->n_streams > 0) {
        dst->streams = (kram_stream_recipe_t *)calloc(src->n_streams, sizeof(kram_stream_recipe_t));
        for (size_t i = 0; i < src->n_streams; i++) {
            pool_add_stream(pool, src->streams[i].sclass, &src->streams[i].data, &dst->streams[i]);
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
    int threads;
    size_t order[SCLASS_COUNT];
    bool retain_neural;
    uint32_t window[SCLASS_COUNT];
    size_t end;
    kram_output_t spool;
    size_t staged[SCLASS_COUNT];
} bkt_comp_ctx_t;

static bool neural_eligible_class(kram_sclass_t sc) {
    return (sc == SCLASS_TEXT_PROSE || sc == SCLASS_SOURCE_CODE ||
            sc == SCLASS_XML_MARKUP || sc == SCLASS_STRUCTURED_TEXT);
}

static void release_bucket(bkt_comp_ctx_t *ctx, size_t i) {
    kram_buf_t *raw = &ctx->raw_bufs[i], *packed = &ctx->comp_bufs[i];
    bool retain = ctx->retain_neural && neural_eligible_class(ctx->classes[i]);
    if (ctx->codecs[i] == CODEC_STORE) {
        if (retain) buf_append(packed, raw->data, raw->len);
        else { *packed = *raw; buf_init(raw); }
    }
    if (!retain) buf_free(raw);
}

static void par_compress_bucket(size_t job, void *arg) {
    bkt_comp_ctx_t *ctx = (bkt_comp_ctx_t *)arg;
    /* Start the longest job in this batch first, so smaller jobs can
     * finish alongside it even when only two workers fit. */
    size_t i = ctx->order[ctx->end - 1 - job];
    kram_buf_t *raw = &ctx->raw_bufs[i];
    backend_compress_cpu_prog(ctx->classes[i], raw->data, raw->len,
                              ctx->mode, &ctx->codecs[i], &ctx->comp_bufs[i], ctx->span, ctx->threads,
                              ctx->window[i]);
    release_bucket(ctx, i);
}

/* Large jobs keep bounded batches in memory. Only jobs exceeding a batch
 * need a spool file while the compressed sizes for the header are unknown. */
#define BLOCK_BYTES (8u * 1024 * 1024)
#define SMALL_JOB_BYTES (64u * 1024 * 1024)
#define BLOCK_WORKERS 16
#define FOLDER_SHARE_MIN (64u * 1024)
#define FOLDER_BLOCK_MIB 2u
#define FOLDER_BLOCK (FOLDER_BLOCK_MIB * 1024 * 1024)
#define FOLDER_STREAM_BYTES (128u * 1024 * 1024)
/* Allow a third of the work budget for input, a third for compressed
 * blocks, and the rest for the active workers. */
#define FOLDER_BUDGET_MIB 1024u
#define FOLDER_SLOTS (FOLDER_BUDGET_MIB / (3 * FOLDER_BLOCK_MIB))

typedef struct {
    kram_buf_t raw, packed;
    void *zstd;
    bool planes;
} block_slot_t;

typedef struct {
    block_slot_t slots[FOLDER_SLOTS];
    size_t full, capacity, recipe_capacity;
    uint16_t *group_sizes;
    int workers;
    int level; /* Zero selects the folder settings for this mode. */
    kram_mode_t mode;
    kram_prog_span_t progress;
} block_batch_t;

static void compress_block(size_t i, void *arg) {
    block_batch_t *batch = arg;
    block_slot_t *slot = &batch->slots[i];
    const kram_buf_t *raw = &slot->raw;
    bool ok = batch->level
        ? zstd_compress_block(&slot->zstd, raw->data, raw->len, batch->level, &slot->packed)
        : zstd_compress_folder_block(raw->data, raw->len, batch->mode, slot->planes, &slot->packed);
    if (!ok) slot->packed.len = 0;
    /* A stored block already has its own copy in the input batch. */
    if (!batch->level && (!slot->packed.len || slot->packed.len >= raw->len))
        buf_free(&slot->packed);
    kram_prog_span_add(&batch->progress, 3 * slot->raw.len);
}

/* Only the calling thread updates offsets and writes to the spool, always in input order. */
static bool flush_blocks(FILE *spool, kram_manifest_t *m, block_batch_t *batch, uint64_t *offset) {
    if (batch->recipe_capacity && batch->full >= 4) {
        kram_buf_t *blocks[BLOCK_WORKERS];
        for (size_t i = 0; i < batch->full; i++) blocks[i] = &batch->slots[i].raw;
        uint64_t before = m->total_dedup_saved;
        batch->full = pool_share_blocks(m, blocks, batch->full, &batch->recipe_capacity);
        kram_prog_span_add(&batch->progress, 3 * (m->total_dedup_saved - before));
    }
    /* Keep shared ranges together during verification. Removing duplicate
     * bytes can leave a batch with fewer blocks than its capacity. */
    if (batch->group_sizes && batch->full)
        batch->group_sizes[m->n_buckets] = (uint16_t)batch->full;
    kram_parallel_for(batch->full, batch->workers, compress_block, batch);
    for (size_t i = 0; i < batch->full; i++) {
        block_slot_t *slot = &batch->slots[i];
        bool compressed = slot->packed.len && slot->packed.len < slot->raw.len;
        const kram_buf_t *src = compressed ? &slot->packed : &slot->raw;
        kram_bucket_rec_t *b = &m->buckets[m->n_buckets];
        b->id = (uint16_t)m->n_buckets++;
        b->raw_size = slot->raw.len;
        b->payload_offset = *offset;
        b->sclass = SCLASS_RAW_BINARY;
        b->codec = compressed ? CODEC_ZSTD : CODEC_STORE;
        b->compressed_size = src->len;
        if (spool && fwrite(src->data, 1, src->len, spool) != src->len) return false;
        *offset += src->len;
        slot->planes = false;
        if (spool) slot->raw.len = 0;
    }
    batch->full = 0;
    return true;
}

static bool pack_stream_blocks(const kram_in_file_t *items, size_t count, kram_manifest_t *man,
                               block_batch_t *batch, FILE *spool, uint64_t *offset) {
    kram_buf_t *block = &batch->slots[0].raw;
    size_t block_size = batch->level ? BLOCK_BYTES : FOLDER_BLOCK;
    for (size_t i = 0; i < count; i++) {
        const kram_in_file_t *item = &items[i];
        kram_file_entry_t *f = &man->files[man->n_files++];
        f->path = _strdup(item->rel_path);
        f->raw_size = item->size;
        f->root.kind = TX_RAW;
        f->root.n_streams = 1;
        kram_stream_recipe_t *s = f->root.streams = (kram_stream_recipe_t *)calloc(1, sizeof(*s));
        if (!s || !f->path) return false;
        s->sclass = SCLASS_RAW_BINARY;
        s->raw_len = item->size;
        s->chunk_ids = (uint32_t *)malloc((size_t)(item->size / block_size + 2) * sizeof(uint32_t));
        if (!s->chunk_ids) return false;
        FILE *fp = kram_open_read(item->full_path);
        if (!fp) return false;
        blake3_hasher hash;
        blake3_hasher_init(&hash);
        uint64_t left = item->size;
        while (left) {
            if (!block->data) buf_init_cap(block, block_size);
            size_t n = block_size - block->len;
            if (n > left) n = (size_t)left;
            if (fread(block->data + block->len, 1, n, fp) != n) { fclose(fp); return false; }
            blake3_hasher_update(&hash, block->data + block->len, n);
            kram_chunk_rec_t *chunk = &man->chunks[man->n_chunks];
            s->chunk_ids[s->n_chunks++] = (uint32_t)man->n_chunks++;
            chunk->bucket_id = (uint16_t)(man->n_buckets + batch->full);
            chunk->offset_in_bucket = block->len;
            chunk->len = n;
            block->len += n;
            left -= n;
            kram_prog_span_add(&batch->progress, n);
            if (block->len == block_size) {
                if (++batch->full == batch->capacity && !flush_blocks(spool, man, batch, offset)) {
                    fclose(fp);
                    return false;
                }
                block = &batch->slots[batch->full].raw;
            }
        }
        bool complete = fgetc(fp) == EOF && !ferror(fp);
        fclose(fp);
        if (!complete) return false;
        blake3_hasher_finalize(&hash, f->blake3, 32);
    }
    if (block->len) batch->full++;
    if (batch->full && !flush_blocks(spool, man, batch, offset)) return false;
    return true;
}

/* Place related files next to one another without reordering the input list.
 * Each file has a disjoint slice of the batch until every reader has joined. */
typedef struct {
    const kram_in_file_t *item;
    const char *name, *ext;
    kram_file_entry_t *entry;
    uint8_t *data;
    bool ok;
} folder_file_t;

static int compare_folder_files(const void *a, const void *b) {
    const folder_file_t *x = a, *y = b;
    int cmp = _stricmp(x->ext, y->ext);
    if (!cmp) cmp = _stricmp(x->name, y->name);
    return cmp ? cmp : strcmp(x->item->rel_path, y->item->rel_path);
}

typedef struct {
    folder_file_t *files;
    kram_prog_span_t *progress;
} folder_read_t;

static void read_folder_file(size_t index, void *ctx) {
    folder_read_t *read = ctx;
    folder_file_t *job = &read->files[index];
    const kram_in_file_t *item = job->item;
    FILE *fp = kram_open_read(item->full_path);
    if (!fp) return;
    size_t n = (size_t)item->size;
    bool complete = fread(job->data, 1, n, fp) == n && fgetc(fp) == EOF && !ferror(fp);
    fclose(fp);
    if (!complete) return;
    kram_blake3(job->data, n, job->entry->blake3);

    /* Byte planes have exactly the input length, including the trailing bytes. */
    if (n >= 65536 && n <= BLOCK_BYTES) {
        int elem = !_stricmp(job->ext, "f32") ? 4 : !_stricmp(job->ext, "f64") ? 8 : 0;
        kram_tx_out_t tx = {0};
        if (elem && tx_float_forward(job->data, n, elem, true, &tx)) {
            kram_tx_node_t *root = &job->entry->root;
            memcpy(job->data, tx.streams[0].data.data, n);
            root->kind = tx.kind;
            root->meta = tx.meta;
            buf_init(&tx.meta);
            tx_out_free(&tx);
        }
    }
    job->ok = true;
    kram_prog_span_add(read->progress, n + 4096ULL);
}

/* A recipe can reference a range of an earlier file as well as new bytes.
 * Split at block boundaries so existing v3 readers need no special case. */
static void folder_span(kram_manifest_t *m, kram_stream_recipe_t *s, size_t pos, size_t n) {
    while (n) {
        size_t offset = pos % FOLDER_BLOCK;
        size_t take = FOLDER_BLOCK - offset;
        if (take > n) take = n;
        s->chunk_ids[s->n_chunks++] = (uint32_t)m->n_chunks;
        m->chunks[m->n_chunks++] = (kram_chunk_rec_t){
            (uint16_t)(m->n_buckets + pos / FOLDER_BLOCK), offset, take };
        pos += take;
        n -= take;
    }
}

/* A batch can share a file's recipe only after comparing all stored bytes.
 * A hash collision or allocation failure in the lookup table just loses a match. */
static bool layout_folder_batch(folder_file_t *files, size_t count, kram_manifest_t *m,
                                block_batch_t *batch, uint8_t *raw) {
    size_t bins = 256, used = 0;
    while (bins < count * 2 && bins < 65536) bins *= 2;
    folder_file_t **seen = calloc(bins, sizeof(*seen));
    size_t base = 0, base_len = 0;
    for (size_t i = 0; i < count; i++) {
        folder_file_t *file = &files[i];
        kram_file_entry_t *f = file->entry;
        size_t n = (size_t)f->raw_size;
        if (!file->ok) { free(seen); return false; }
        kram_stream_recipe_t *s = f->root.streams = calloc(1, sizeof(*s));
        if (!s) { free(seen); return false; }
        f->root.n_streams = 1;
        s->sclass = f->root.kind == TX_FLOAT_SHUF ? SCLASS_FLOAT_PLANES : SCLASS_RAW_BINARY;
        s->raw_len = n;
        if (!n) continue;
        /* Each of at most three ranges may have two partial blocks. */
        size_t refs = n / FOLDER_BLOCK + (n >= FOLDER_SHARE_MIN ? 6 : 2);
        s->chunk_ids = malloc(refs * sizeof(*s->chunk_ids));
        if (!s->chunk_ids) { free(seen); return false; }
        size_t key = rd_u32le(f->blake3) & (bins - 1);
        folder_file_t *prev = seen ? seen[key] : NULL;
        if (prev && prev->entry->raw_size == n && !memcmp(prev->entry->blake3, f->blake3, 32) &&
            !memcmp(prev->data, file->data, n)) {
            const kram_stream_recipe_t *same = prev->entry->root.streams;
            s->n_chunks = same->n_chunks;
            memcpy(s->chunk_ids, same->chunk_ids, s->n_chunks * sizeof(*s->chunk_ids));
            m->total_dedup_saved += n;
            kram_prog_span_add(&batch->progress, 3 * n);
            continue;
        }
        /* Similar versions often have only a new header, tail or middle.
         * Compare against the last complete file, never a compacted fragment. */
        size_t head = 0, tail = 0;
        if (base_len && n >= FOLDER_SHARE_MIN) {
            size_t common = n < base_len ? n : base_len;
            const size_t step = 4096;
            while (common - head >= step &&
                   !memcmp(raw + base + head, file->data + head, step)) head += step;
            while (common - head - tail >= step &&
                   !memcmp(raw + base + base_len - tail - step, file->data + n - tail - step, step)) tail += step;
            if (head + tail < FOLDER_SHARE_MIN) head = tail = 0;
        }
        if (head + tail) {
            m->total_dedup_saved += head + tail;
            kram_prog_span_add(&batch->progress, 3 * (head + tail));
        } else {
            if (seen) seen[key] = file;
            if (n >= FOLDER_SHARE_MIN) {
                base = used;
                base_len = n;
            }
        }
        size_t middle = n - head - tail;
        if (middle && raw + used != file->data + head)
            memmove(raw + used, file->data + head, middle);
        file->data = raw + used;
        folder_span(m, s, base, head);
        folder_span(m, s, used, middle);
        if (middle && f->root.kind == TX_FLOAT_SHUF) {
            for (size_t j = used / FOLDER_BLOCK; j <= (used + middle - 1) / FOLDER_BLOCK; j++)
                batch->slots[j].planes = true;
        }
        folder_span(m, s, base + base_len - tail, tail);
        used += middle;
    }
    free(seen);
    batch->full = (used + FOLDER_BLOCK - 1) / FOLDER_BLOCK;
    for (size_t i = 0; i < batch->full; i++) {
        kram_buf_t *b = &batch->slots[i].raw;
        b->len = used - i * FOLDER_BLOCK;
        if (b->len > FOLDER_BLOCK) b->len = FOLDER_BLOCK;
    }
    return true;
}

static bool pack_folder_batches(const kram_in_list_t *list, folder_file_t *files, uint8_t *raw,
                                kram_manifest_t *m, block_batch_t *batch, FILE *spool, uint64_t *offset) {
    size_t limit = batch->capacity * FOLDER_BLOCK;
    for (size_t i = 0; i < batch->capacity; i++)
        batch->slots[i].raw.data = raw + i * FOLDER_BLOCK;
    for (size_t i = 0; i < list->count; i++) {
        files[i].item = &list->items[i];
        files[i].name = kram_get_basename(files[i].item->rel_path);
        files[i].ext = kram_get_ext(files[i].name);
    }
    qsort(files, list->count, sizeof(*files), compare_folder_files);
    while (m->n_files < list->count) {
        size_t first = m->n_files, bytes = 0;
        /* Stream an oversized file by itself. Neighbouring files still use
         * parallel reads and can share a recipe within their own batch. */
        if (files[first].item->size > limit) {
            if (!pack_stream_blocks(files[first].item, 1, m, batch, spool, offset)) return false;
            kram_prog_span_add(&batch->progress, 4096);
            continue;
        }
        do {
            folder_file_t *job = &files[m->n_files];
            const kram_in_file_t *item = job->item;
            if (item->size > limit - bytes) break;
            job->entry = &m->files[m->n_files++];
            job->entry->path = _strdup(item->rel_path);
            if (!job->entry->path) return false;
            job->entry->raw_size = item->size;
            job->entry->root.kind = TX_RAW;
            job->data = raw + bytes;
            bytes += (size_t)item->size;
        } while (m->n_files < list->count);
        size_t count = m->n_files - first;
        if (!count) return false;
        int readers = bytes / count >= 32768 ? 12 : 8;
        if (readers > batch->workers) readers = batch->workers;
        folder_read_t jobs = { files + first, &batch->progress };
        kram_parallel_for(count, readers, read_folder_file, &jobs);
        if (!layout_folder_batch(files + first, count, m, batch, raw) ||
            !flush_blocks(spool, m, batch, offset)) return false;
    }
    return true;
}

typedef struct {
    const kram_manifest_t *manifest;
    const kram_buf_t *raw;
    size_t rejected;
    block_batch_t *batch;
} pack_check_t;

static bool check_new_archive(const char *path, void *ctx);

static bool stream_pack(const kram_in_list_t *list, const char *path, kram_mode_t mode,
                        uint64_t total, kram_pack_stats_t *stats, bool quiet) {
    double start = kram_now_sec();
    if (list->count > KRAM_MAX_FILES || total > (UINT16_MAX + 1ULL) * BLOCK_BYTES) {
        fprintf(stderr, "Input exceeds KRAM block or file count limit.\n");
        return false;
    }
    block_batch_t batch = {0};
    unsigned budget = kram_work_mib(FOLDER_BUDGET_MIB);
    size_t room = (size_t)(budget / (3 * FOLDER_BLOCK_MIB)) * FOLDER_BLOCK;
    /* Keep a whole job together when it avoids a spool. Otherwise two
     * blocks per worker at full parallelism are enough to keep the CPU busy. */
    if (total > room && room > FOLDER_STREAM_BYTES) room = FOLDER_STREAM_BYTES;
    bool folder = list->count > 1 && budget >= 128 && kram_cpu_count() > 1;
    /* Consecutive whole-file batches together exceed one full batch.
     * Reserve an extra partial block for each possible batch boundary. */
    uint64_t count = (total + FOLDER_BLOCK - 1) / FOLDER_BLOCK;
    if (total > room) count += 2 * (total / room) + 1;
    if (count > UINT16_MAX + 1u) folder = false;
    if (!folder) count = (total + BLOCK_BYTES - 1) / BLOCK_BYTES;
    bool direct = folder && total <= room;
    kram_output_t spool = {0}, dest = {0};
    if (!kram_output_open(direct ? &dest : &spool, path)) return false;
    kram_manifest_t man = {0};
    man.version = KRAM_VERSION;
    man.mode = mode;
    man.total_raw_bytes = total;
    man.files = calloc(list->count, sizeof(*man.files));
    /* New data adds one span per file plus block crossings. Allow two
     * extra partial blocks at each end of a file that can share ranges. */
    size_t chunks = list->count + (size_t)count;
    if (folder) {
        for (size_t i = 0; i < list->count; i++)
            if (list->items[i].size >= FOLDER_SHARE_MIN) chunks += 4;
    }
    man.chunks = calloc(chunks, sizeof(*man.chunks));
    man.buckets = count ? calloc((size_t)count, sizeof(*man.buckets)) : NULL;
    kram_buf_t header = {0}, packed = {0};
    uint64_t offset = 0, size = 0;
    bool ok = false;
    uint8_t *raw = NULL;
    folder_file_t *files = NULL;
    if (!man.files || !man.chunks || (count && !man.buckets)) goto cleanup;
    batch.mode = mode;
    if (folder) {
        batch.capacity = direct ? (size_t)count : room / FOLDER_BLOCK;
        if (!direct) batch.group_sizes = calloc((size_t)count, sizeof(*batch.group_sizes));
        batch.workers = worker_limit(budget / 3, mode == MODE_MAX || mode == MODE_NEURAL ? 6 : 3, 32);
        kram_prog_span_init(&batch.progress, 0.02, 0.83, total * 4 + list->count * 4096ULL,
                            "Compressing in blocks...");
        files = calloc(list->count, sizeof(*files));
        raw = malloc(total < room ? (size_t)total + 1 : room);
        if (!files || !raw || !pack_folder_batches(list, files, raw, &man, &batch, spool.fp, &offset))
            goto cleanup;
    } else {
        /* A single file can share repeated spans inside each batch. */
        if (list->count == 1) batch.recipe_capacity = (size_t)count + 1;
        batch.level = mode == MODE_FAST ? 4 : mode == MODE_BALANCED ? 7 : 17;
        batch.workers = worker_limit(kram_work_mib(512), batch.level >= 17 ? 32 : 24, BLOCK_WORKERS);
        batch.capacity = (size_t)batch.workers;
        kram_prog_span_init(&batch.progress, 0.02, 0.83, total * 4, "Compressing in blocks...");
        if (!pack_stream_blocks(list->items, list->count, &man, &batch, spool.fp, &offset)) goto cleanup;
    }
    if (!direct && (fflush(spool.fp) || kram_seek(spool.fp, 0, SEEK_SET))) goto cleanup;
    manifest_encode(&man, &header);
    if (header.len > KRAM_MANIFEST_LIMIT) goto cleanup;
    bool compressed = zstd_compress_buf(header.data, header.len, 5, false, &packed) && packed.len < header.len;
    kram_buf_t *meta = compressed ? &packed : &header;
    uint8_t prefix[KRAM_MAGIC_LEN + 5] = KRAM_MAGIC;
    prefix[KRAM_MAGIC_LEN] = compressed ? CODEC_ZSTD : CODEC_STORE;
    for (int j = 0; j < 4; j++) prefix[KRAM_MAGIC_LEN + 1 + j] = (uint8_t)(meta->len >> (8*j));
    size = sizeof(prefix) + meta->len + offset;
    if (!direct && !kram_output_open(&dest, path)) goto cleanup;
    ok = fwrite(prefix, 1, sizeof(prefix), dest.fp) == sizeof(prefix) &&
         fwrite(meta->data, 1, meta->len, dest.fp) == meta->len;
    if (direct) {
        for (size_t i = 0; ok && i < man.n_buckets; i++) {
            const kram_bucket_rec_t *b = &man.buckets[i];
            const block_slot_t *slot = &batch.slots[i];
            const uint8_t *data = b->codec == CODEC_STORE ? slot->raw.data : slot->packed.data;
            size_t n = (size_t)b->compressed_size;
            ok = fwrite(data, 1, n, dest.fp) == n;
            kram_progress_report(0.85 + 0.12 * (i + 1) / man.n_buckets, "Writing archive...");
        }
    } else {
        uint8_t *scratch = batch.slots[0].raw.data;
        for (uint64_t pos = 0; ok && pos < offset;) {
            size_t n = offset - pos > BLOCK_BYTES ? BLOCK_BYTES : (size_t)(offset - pos);
            ok = fread(scratch, 1, n, spool.fp) == n && fwrite(scratch, 1, n, dest.fp) == n;
            pos += n;
            kram_progress_report(0.85 + 0.12 * (double)pos / offset, "Writing archive...");
        }
    }
cleanup:
    if (!ok && dest.fp) kram_output_abort(&dest);
    if (spool.fp) kram_output_abort(&spool);
    free(files);
    buf_free(&header);
    buf_free(&packed);
    if (ok && folder) {
        pack_check_t check = { .manifest = &man, .rejected = SIZE_MAX, .batch = &batch };
        ok = kram_output_finish_checked(&dest, check_new_archive, &check);
    }
    free(batch.group_sizes);
    free(raw);
    for (size_t i = 0; i < batch.capacity; i++) {
        if (!folder) buf_free(&batch.slots[i].raw);
        buf_free(&batch.slots[i].packed);
        zstd_free_block_context(batch.slots[i].zstd);
    }
    uint64_t shared = man.total_dedup_saved;
    manifest_free(&man);
    if (!ok || (!folder && !kram_output_finish(&dest, list->count, total))) return false;
    if (stats) {
        stats->file_count = list->count;
        stats->total_raw_bytes = total;
        stats->archive_bytes = size;
        stats->dedup_saved_bytes = shared;
        stats->elapsed_sec = kram_now_sec() - start;
    }
    kram_progress_report(1.0, "Done");
    if (!quiet) printf("Packed and verified %zu files (%.2f MB -> %.2f MB) -> %s\n",
                       list->count, total / 1048576.0, size / 1048576.0, path);
    return true;
}

/* When a large final dictionary would overlap several MiB of finished
 * output, stage the completed buckets once, in archive order. Only the
 * small-job path uses this spool and its contents cannot exceed the sum
 * of the input bucket lengths. Neural trials retain their CPU fallback. */
static bool stage_completed(bkt_comp_ctx_t *cpu, size_t n, const char *path) {
    size_t total = 0;
    for (size_t i = 0; i < n; i++) total += cpu->comp_bufs[i].len;
    if (total < 4u * 1024 * 1024) return true;
    if (!kram_output_open(&cpu->spool, path)) return false;
    FILE *fp = cpu->spool.fp;
    for (size_t i = 0; i < n; i++) {
        kram_buf_t *data = &cpu->comp_bufs[i];
        if (!data->len) continue;
        if (fwrite(data->data, 1, data->len, fp) != data->len) return false;
        cpu->staged[i] = data->len;
        buf_free(data);
    }
    return !fflush(fp) && !kram_seek(fp, 0, SEEK_SET);
}

static bool copy_staged(FILE *src, FILE *dest, size_t remaining) {
    uint8_t buf[65536];
    while (remaining) {
        size_t n = remaining < sizeof(buf) ? remaining : sizeof(buf);
        if (fread(buf, 1, n, src) != n || fwrite(buf, 1, n, dest) != n) return false;
        remaining -= n;
    }
    return true;
}

/* A neural candidate is tentative until the normal on-disk verification has
 * compared its decoded bytes with the original and checked every file hash.
 * Keep the CPU results in memory so only a failed candidate needs replacing. */
static bool write_solid(const char *path, kram_manifest_t *m, const bkt_comp_ctx_t *cpu,
                        kram_buf_t *neural, uint64_t *archive_size, bool *used_neural) {
    pack_check_t check = { .manifest = m, .raw = cpu->raw_bufs, .rejected = SIZE_MAX };
    for (;;) {
        uint64_t offset = 0;
        *used_neural = false;
        for (size_t i = 0; i < m->n_buckets; i++) {
            kram_bucket_rec_t *b = &m->buckets[i];
            b->codec = neural[i].len ? CODEC_NEURAL_GPU : cpu->codecs[i];
            b->compressed_size = neural[i].len ? neural[i].len :
                                 cpu->staged[i] ? cpu->staged[i] : cpu->comp_bufs[i].len;
            b->payload_offset = offset;
            offset += b->compressed_size;
            if (neural[i].len) *used_neural = true;
        }
        kram_buf_t raw = {0}, packed = {0};
        manifest_encode(m, &raw);
        if (raw.len > KRAM_MANIFEST_LIMIT) { buf_free(&raw); return false; }
        uint8_t codec = m->mode == MODE_FAST ? CODEC_ZSTD : CODEC_LZMA2;
        bool compressed = codec == CODEC_ZSTD ?
            zstd_compress_buf(raw.data, raw.len, 9, false, &packed) :
            lzma2_compress_buf(raw.data, raw.len, 6, &packed);
        if (!compressed || packed.len >= raw.len) codec = CODEC_STORE;
        const kram_buf_t *meta = codec == CODEC_STORE ? &raw : &packed;
        uint8_t prefix[KRAM_MAGIC_LEN + 5] = KRAM_MAGIC;
        prefix[KRAM_MAGIC_LEN] = codec;
        wr_u32le(prefix + KRAM_MAGIC_LEN + 1, (uint32_t)meta->len);
        *archive_size = sizeof(prefix) + meta->len + offset;
        kram_output_t dest;
        bool opened = kram_output_open(&dest, path);
        bool ok = opened && fwrite(prefix, 1, sizeof(prefix), dest.fp) == sizeof(prefix) &&
                  fwrite(meta->data, 1, meta->len, dest.fp) == meta->len;
        buf_free(&raw);
        buf_free(&packed);
        if (!opened) return false;
        for (size_t i = 0; ok && i < m->n_buckets; i++) {
            const kram_buf_t *src = neural[i].len ? &neural[i] : &cpu->comp_bufs[i];
            ok = cpu->staged[i] ? copy_staged(cpu->spool.fp, dest.fp, cpu->staged[i]) :
                 fwrite(src->data, 1, src->len, dest.fp) == src->len;
            kram_progress_report(0.95 + 0.03 * (i + 1) / m->n_buckets, "Writing archive...");
        }
        if (!ok) { kram_output_abort(&dest); return false; }
        if (!*used_neural) {
            for (size_t i = 0; i < m->n_buckets; i++) buf_free(&cpu->comp_bufs[i]);
            return kram_output_finish(&dest, m->n_files, m->total_raw_bytes);
        }
        check.rejected = SIZE_MAX;
        if (kram_output_finish_checked(&dest, check_new_archive, &check)) return true;
        if (check.rejected >= m->n_buckets || !neural[check.rejected].len) return false;
        buf_free(&neural[check.rejected]);
    }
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

    pack_file_work_t *work = calloc(fl.count, sizeof(*work));
    if (!work) { flist_free(&fl); return false; }
    for (size_t i = 0; i < fl.count; i++) work[i].delta_base_idx = -1;
    find_delta_bases(&fl, work);

    kram_chunk_pool_t *pool = pool_create(fl.count);
    kram_manifest_t man = {0};
    man.version = KRAM_VERSION;
    man.mode = mode;
    man.total_raw_bytes = bytes;
    man.files = calloc(fl.count, sizeof(*man.files));

    /* Keep just one batch and any earlier file still needed for a delta.
     * The pool sees exactly the same order, regardless of batch boundaries. */
    kram_prog_span_t prep;
    kram_prog_span_init(&prep, 0.02, 0.32, 3 * read_units, "Reading and transforming files...");
    read_ctx_t ctx = { &fl, work, &prep, 0 };
    /* Allow up to 16 simultaneous transforms. A nested archive gets
     * 64 MiB of the scheduling budget even when its input is small. */
    unsigned work_mib = kram_work_mib(1024);
    uint64_t prep_bytes = (uint64_t)(work_mib / 8) * 1024 * 1024;
    int prep_workers = worker_limit(work_mib, 16, 16);
    int nested_workers = worker_limit(work_mib, 64, 16);
    int image_workers = worker_limit(work_mib, 32, 16);
    while (man.files && man.n_files < fl.count) {
        size_t first = ctx.first = man.n_files;
        size_t end = first;
        uint64_t batch_size = 0;
        do {
            batch_size += fl.items[end++].size;
        } while (end < fl.count && end - first < 1024 &&
                 batch_size + fl.items[end].size <= prep_bytes);
        kram_parallel_for(end - first, prep_workers, par_read_hash, &ctx);
        size_t j = first;
        while (j < end && work[j].ok) j++;
        if (j != end) {
            fprintf(stderr, "Error reading file: %s\n", fl.items[j].full_path);
            break;
        }
        /* Image and nested archive transforms may temporarily expand small
         * inputs many times over. Limit simultaneous scratch buffers. */
        int tx_workers = prep_workers;
        for (size_t i = first; i < end; i++) {
            const kram_buf_t *raw = &work[i].raw;
            if (raw->len < 4) continue;
            const uint8_t *p = raw->data;
            if (tx_workers > image_workers && p[0] == 0xff && p[1] == 0xd8) tx_workers = image_workers;
            if (tx_workers > nested_workers && (!memcmp(p, "PK\x03\x04", 4) ||
                (p[0] == 0x1f && p[1] == 0x8b))) tx_workers = nested_workers;
        }
        kram_parallel_for(end - first, tx_workers, par_transform, &ctx);
        for (size_t i = first; i < end; i++) {
            if (!work[i].last_use) buf_free(&work[i].raw);
            int32_t base = work[i].delta_base_idx;
            if (base >= 0 && work[base].last_use == i) buf_free(&work[base].raw);
            kram_file_entry_t *file = &man.files[man.n_files++];
            file->path = fl.items[i].rel_path;
            fl.items[i].rel_path = NULL;
            file->raw_size = fl.items[i].size;
            memcpy(file->blake3, work[i].hash, 32);
            pool_ingest_tx(pool, &work[i].tx, &file->root);
            tx_out_free(&work[i].tx);
            kram_prog_span_add(&prep, file->raw_size + 4096ULL);
        }
    }
    if (man.n_files != fl.count) {
        for (size_t i = 0; i < fl.count; i++) buf_free(&work[i].raw);
        free(work);
        pool_destroy(pool);
        manifest_free(&man);
        flist_free(&fl);
        return false;
    }
    free(work);
    uint64_t total_raw = bytes;
    kram_sclass_t *bkt_classes = NULL;
    kram_buf_t *bkt_raw = NULL;
    size_t n_buckets = 0;
    uint32_t text_window = (mode == MODE_BALANCED || mode == MODE_MAX) ? pool_text_window(pool) : 0;
    pool_build_buckets(pool, &bkt_classes, &bkt_raw, &n_buckets,
                       &man.chunks, &man.n_chunks, &man.total_dedup_saved);
    pool_destroy(pool);

    /* Keep the input for a bucket only until its last candidate is ready.
     * Small buckets finish first to leave space for large match tables. */
    kram_codec_t bkt_codecs[SCLASS_COUNT] = {0};
    kram_buf_t bkt_comp[SCLASS_COUNT] = {0}, neural[SCLASS_COUNT] = {0};
    kram_mode_t cpu_m = mode == MODE_NEURAL ? MODE_MAX : mode;
    kram_prog_span_t comp_span;
    bkt_comp_ctx_t bctx = { .classes = bkt_classes, .raw_bufs = bkt_raw, .codecs = bkt_codecs,
                            .comp_bufs = bkt_comp, .mode = cpu_m, .span = &comp_span,
                            .retain_neural = mode == MODE_NEURAL };
    size_t lengths[SCLASS_COUNT], cost[SCLASS_COUNT];
    uint64_t comp_units = 0;
    for (size_t i = 0; i < n_buckets; i++) {
        lengths[i] = bkt_raw[i].len;
        if (bkt_classes[i] == SCLASS_TEXT_PROSE) bctx.window[i] = text_window;
        if (bkt_classes[i] == SCLASS_FLOAT_PLANES && cpu_m != MODE_FAST) bctx.window[i] = 1024u * 1024;
        cost[i] = bctx.window[i] && bctx.window[i] < lengths[i] ? bctx.window[i] : lengths[i];
        comp_units += backend_cpu_work_units(bkt_classes[i], lengths[i], cpu_m);
        size_t j = i;
        while (j && lengths[bctx.order[j-1]] > lengths[i]) {
            bctx.order[j] = bctx.order[j-1];
            j--;
        }
        bctx.order[j] = i;
    }
    kram_prog_span_init(&comp_span, 0.34, mode == MODE_NEURAL ? 0.42 : 0.58,
                        comp_units, "Compressing buckets...");
    /* LZMA's search tables use several times the dictionary size. Charge
     * for both candidates while they compete on independent buckets. */
    unsigned compression_mib = kram_work_mib(1024);
    work_mib = compression_mib > 512 ? 512 : compression_mib;
    const bool fast = cpu_m == MODE_FAST;
    const size_t batch_limit = (size_t)work_mib * 1024 * 1024 / (fast ? 8 : 16);
    const int workers = worker_limit(work_mib, fast ? 16 : 64, fast ? 16 : 8);
    bool ready = true;
    size_t first = 0;
    while (first < n_buckets) {
        size_t end = first, queued = 0;
        do {
            queued += cost[bctx.order[end++]];
        } while (end < n_buckets && queued + cost[bctx.order[end]] <= batch_limit);
        if (end == n_buckets && cost[bctx.order[end - 1]] >= BLOCK_BYTES &&
            mode != MODE_FAST && mode != MODE_NEURAL &&
            !stage_completed(&bctx, n_buckets, output_path)) {
            ready = false;
            break;
        }
        if ((mode == MODE_BALANCED || mode == MODE_MAX) && compression_mib >= 192 && workers > 1) {
            kram_cpu_bucket_t jobs[SCLASS_COUNT];
            for (size_t j = first; j < end; j++) {
                size_t i = bctx.order[j];
                jobs[j - first] = (kram_cpu_bucket_t){ bkt_classes[i], &bkt_raw[i], bctx.window[i],
                                                      &bkt_codecs[i], &bkt_comp[i] };
            }
            backend_compress_batch(jobs, end - first, mode, bctx.span, compression_mib);
            for (size_t j = first; j < end; j++) release_bucket(&bctx, bctx.order[j]);
        } else {
            bctx.threads = fast ? 1 : worker_limit(work_mib, 64, end - first == 1 ? 3 : 2);
            bctx.end = end;
            kram_parallel_for(end - first, workers, par_compress_bucket, &bctx);
        }
        first = end;
    }

    /* Decide eligibility before starting CUDA. A missing model, tiny input or
     * very repetitive text should cost only the normal CPU pass. */
    if (mode == MODE_NEURAL) {
        uint64_t units = 0;
        bool eligible[SCLASS_COUNT] = {0};
        for (size_t i = 0; i < n_buckets; i++) {
            eligible[i] = neural_eligible_class(bkt_classes[i]) && bkt_raw[i].len >= 2048 &&
                          (double)bkt_comp[i].len / (double)bkt_raw[i].len >= 0.08;
            if (eligible[i]) units += bkt_raw[i].len;
        }
        if (units) {
            kram_prog_span_t n_span;
            kram_prog_span_init(&n_span, 0.76, 0.16, units, "Running neural GPU pass...");
            for (size_t i = 0; i < n_buckets; i++) {
                if (!eligible[i]) continue;
                if (!kram_neural_compress(bkt_raw[i].data, bkt_raw[i].len, nopts, &neural[i]) ||
                    neural[i].len >= bkt_comp[i].len)
                    buf_free(&neural[i]);
                kram_prog_span_add(&n_span, bkt_raw[i].len);
            }
        }
    }

    kram_progress_report(0.92, "Finalizing archive...");
    man.buckets = n_buckets ? calloc(n_buckets, sizeof(*man.buckets)) : NULL;
    if (man.buckets) man.n_buckets = n_buckets;
    for (size_t i = 0; i < man.n_buckets; i++) {
        man.buckets[i].id = (uint16_t)i;
        man.buckets[i].sclass = bkt_classes[i];
        man.buckets[i].raw_size = lengths[i];
        if (!neural[i].len) buf_free(&bkt_raw[i]);
    }
    size_t file_count = fl.count;
    uint64_t saved = man.total_dedup_saved, archive_size = 0;
    bool used_neural = false;
    bool wrote = ready && man.n_buckets == n_buckets &&
                 write_solid(output_path, &man, &bctx, neural, &archive_size, &used_neural);
    if (bctx.spool.fp) kram_output_abort(&bctx.spool);
    for (size_t i = 0; i < n_buckets; i++) {
        buf_free(&bkt_raw[i]);
        buf_free(&bkt_comp[i]);
        buf_free(&neural[i]);
    }
    free(bkt_raw);
    free(bkt_classes);
    manifest_free(&man);
    flist_free(&fl);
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

    return wrote;
}

/* ============================================================================
 * Unpack & Verify
 * ============================================================================ */
#define CACHE_BYTES (12u * 1024 * 1024)
#define MAX_BUFFERED_BYTES (512u * 1024 * 1024)

typedef struct {
    uint64_t volume, file, size, modified, changed;
} file_stamp_t;

struct kram_reader {
    FILE *fp;
    uint64_t size, payload;
    kram_manifest_t man;
    kram_buf_t *cache;
    uint64_t held, largest_transform, read_ahead, shared_cache;
    size_t first;
    int decode_workers;
    bool neural_decode_failed, pinned;
    pack_check_t *check;
    file_stamp_t stamp;
};
typedef kram_reader_t reader_t;

static void reader_close(reader_t *r) {
    if (r->fp) fclose(r->fp);
    if (r->cache) {
        /* Zero capacity marks storage borrowed from the packing batch. */
        for (size_t i = 0; i < r->man.n_buckets; i++)
            if (r->cache[i].cap) buf_free(&r->cache[i]);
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

static bool valid_layout(reader_t *r, uint64_t payload_size) {
    const kram_manifest_t *m = &r->man;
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
        /* Deduplication can hide how much data a transform has to rebuild.
         * Count its streams, output, and any earlier file it references. */
        if (raw) continue;
        uint64_t scratch = f->raw_size + MAX_BUFFERED_BYTES - budget;
        if (f->root.kind == TX_DELTA_REF) {
            uint32_t base;
            if (!tx_delta_base_idx(f->root.meta.data, f->root.meta.len, &base)) return false;
            uint64_t size = m->files[base].raw_size;
            scratch = size > SMALL_JOB_BYTES ? size : scratch + size;
        }
        if (scratch > r->largest_transform) r->largest_transform = scratch;
    }
    return remaining == 0;
}

static bool reader_open_file(reader_t *r, FILE *fp) {
    memset(r, 0, sizeof(*r));
    r->fp = fp;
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
        !valid_layout(r, r->size - r->payload)) goto fail;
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

static bool reader_open(reader_t *r, const char *path) {
    return reader_open_file(r, kram_open_read(path));
}

typedef struct {
    reader_t *reader;
    size_t first;
    bool parallel_read;
#ifdef _WIN32
    HANDLE handle;
#endif
} decode_batch_t;

/* Read at an independent offset so one worker can decode while another
 * reads. The original FILE's seek position is private to the caller. */
static bool read_block_at(const decode_batch_t *batch, uint64_t at, uint8_t *data, size_t n) {
#ifdef _WIN32
    OVERLAPPED ov = {0};
    ov.Offset = (DWORD)at;
    ov.OffsetHigh = (DWORD)(at >> 32);
    ov.hEvent = CreateEventW(NULL, TRUE, FALSE, NULL);
    if (!ov.hEvent) return false;
    DWORD done = 0;
    bool ok = (ReadFile(batch->handle, data, (DWORD)n, NULL, &ov) ||
               GetLastError() == ERROR_IO_PENDING) &&
              GetOverlappedResult(batch->handle, &ov, &done, TRUE) && done == n;
    CloseHandle(ov.hEvent);
    return ok;
#else
    int fd = fileno(batch->reader->fp);
    while (n) {
        ssize_t got = pread(fd, data, n, (off_t)at);
        if (got < 0 && errno == EINTR) continue;
        if (got <= 0) return false;
        at += (size_t)got;
        data += got;
        n -= (size_t)got;
    }
    return true;
#endif
}

/* A worker owns just one cache slot. The shared file handle, cache eviction
 * and error reporting stay on the calling thread. */
static void decode_slot(size_t index, void *arg) {
    const decode_batch_t *batch = arg;
    size_t id = batch->first + index;
    const kram_bucket_rec_t *b = &batch->reader->man.buckets[id];
    kram_buf_t *raw = &batch->reader->cache[id];
    /* Read back the saved bytes even when we can reuse the write buffers.
     * check_new_archive has checked all lengths and codecs against the writer. */
    pack_check_t *check = batch->reader->check;
    if (check && check->batch) {
        block_slot_t *s = &check->batch->slots[index];
        size_t n = (size_t)b->compressed_size;
        if (b->codec != CODEC_STORE && n > s->packed.cap) {
            uint8_t *p = realloc(s->packed.data, n);
            if (!p) return;
            s->packed.data = p;
            s->packed.cap = n;
        }
        uint8_t *buf = b->codec == CODEC_STORE ? s->raw.data : s->packed.data;
        if (batch->parallel_read) {
            if (!read_block_at(batch, batch->reader->payload + b->payload_offset, buf, n)) return;
        } else if (fread(buf, 1, n, batch->reader->fp) != n) return;
        kram_buf_t decoded = { .data = s->raw.data, .cap = (size_t)b->raw_size };
        if (b->codec != CODEC_STORE &&
            (!backend_decompress_cpu(b->codec, buf, n, &decoded, decoded.cap) || decoded.len != b->raw_size))
            return;
        raw->data = decoded.data;
        raw->len = (size_t)b->raw_size;
        return;
    }
    if (batch->parallel_read) {
        size_t n = (size_t)b->compressed_size;
        raw->data = malloc(n);
        if (!raw->data || !read_block_at(batch, batch->reader->payload + b->payload_offset, raw->data, n)) {
            buf_free(raw);
            return;
        }
        raw->cap = raw->len = n;
    }
    if (b->codec == CODEC_STORE) return;
    kram_buf_t packed = *raw;
    buf_init(raw);
    kram_codec_t codec = b->codec;
    size_t skip = 0;
    bool ok = true;
    /* Older CPU1 archives carry a recovery copy after the neural payload. */
    if (b->codec_meta.len) {
        const uint8_t *p = b->codec_meta.data;
        codec = (kram_codec_t)p[4];
        skip = (size_t)rd_u64le(p + 5);
        uint8_t hash[32];
        kram_blake3(packed.data, skip, hash);
        ok = !memcmp(hash, p + 13, 32);
    }
    if (ok) {
        raw->data = malloc((size_t)b->raw_size);
        if (raw->data) raw->cap = (size_t)b->raw_size;
        else ok = false;
    }
    if (ok && codec == CODEC_NEURAL_GPU)
        ok = kram_neural_decompress(packed.data, packed.len, raw);
    else if (ok)
        ok = backend_decompress_cpu(codec, packed.data + skip, packed.len - skip, raw, (size_t)b->raw_size);
    buf_free(&packed);
    if (!ok || raw->len != b->raw_size) buf_free(raw);
}

static bool load_buckets(reader_t *r, size_t first, size_t count) {
    if (!count) return true;
    int64_t start = (int64_t)(r->payload + r->man.buckets[first].payload_offset);
    if (kram_seek(r->fp, start, SEEK_SET)) return false;
    const kram_bucket_rec_t *head = &r->man.buckets[first];
    if (count == 1 && head->codec == CODEC_LZMA2) {
        kram_buf_t *raw = &r->cache[first];
        raw->data = malloc((size_t)head->raw_size);
        if (!raw->data) return false;
        raw->cap = (size_t)head->raw_size;
        if (!lzma2_decode_file(r->fp, (size_t)head->compressed_size, raw, raw->cap)) return false;
        if (!r->held) r->first = first;
        r->held += raw->cap;
        return true;
    }
    decode_batch_t batch = { .reader = r, .first = first };
    batch.parallel_read = count > 1 && r->decode_workers > 1 && r->man.n_files > 1 &&
                          head->sclass == SCLASS_RAW_BINARY;
#ifdef _WIN32
    if (batch.parallel_read) {
        HANDLE source = (HANDLE)_get_osfhandle(_fileno(r->fp));
        batch.handle = ReOpenFile(source, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                                  FILE_FLAG_OVERLAPPED);
        if (batch.handle == INVALID_HANDLE_VALUE) batch.parallel_read = false;
    }
#endif
    bool reuse = r->check && r->check->batch;
    if (!batch.parallel_read && !reuse) {
        for (size_t i = first; i < first + count; i++) {
            size_t n = (size_t)r->man.buckets[i].compressed_size;
            kram_buf_t *slot = &r->cache[i];
            slot->data = malloc(n);
            if (!slot->data) return false;
            slot->cap = n;
            if (fread(slot->data, 1, n, r->fp) != n) return false;
            slot->len = n;
        }
    }
    int workers = reuse && !batch.parallel_read ? 1 : r->decode_workers;
    kram_parallel_for(count, workers, decode_slot, &batch);
#ifdef _WIN32
    if (batch.parallel_read) CloseHandle(batch.handle);
#endif
    if (!r->held) r->first = first;
    for (size_t i = first; i < first + count; i++) {
        const kram_bucket_rec_t *b = &r->man.buckets[i];
        kram_buf_t *raw = &r->cache[i];
        if (b->codec == CODEC_NEURAL_GPU && !b->codec_meta.len) {
            if (r->check) {
                const kram_buf_t *original = &r->check->raw[i];
                if (!raw->data || raw->len != original->len ||
                    memcmp(raw->data, original->data, raw->len)) {
                    r->check->rejected = i;
                    return false;
                }
            } else if (!raw->data) {
                r->neural_decode_failed = true;
                fprintf(stderr, "Neural decoding failed. Check for a compatible NVIDIA GPU and the matching model.\n");
            }
        }
        if (!raw->data) return false;
        r->held += raw->cap;
    }
    return true;
}

static const uint8_t *read_chunk(reader_t *r, const kram_chunk_rec_t *chunk) {
    size_t id = chunk->bucket_id;
    kram_buf_t *raw = &r->cache[id];
    if (!raw->data) {
        if (r->pinned) return NULL;
        if (r->check && r->check->batch) {
            /* Each window reuses the same input and output storage. Drop
             * every old view before overwriting any part of that storage. */
            const block_batch_t *batch = r->check->batch;
            size_t capacity = batch->capacity;
            size_t count = r->man.n_buckets - id;
            if (count > capacity) count = capacity;
            if (r->man.n_buckets > capacity && batch->group_sizes && batch->group_sizes[id])
                count = batch->group_sizes[id];
            size_t old = r->man.n_buckets - r->first;
            if (old > capacity) old = capacity;
            memset(r->cache + r->first, 0, old * sizeof(*r->cache));
            if (!load_buckets(r, id, count)) return NULL;
            return raw->data + (size_t)chunk->offset_in_bucket;
        }
        const kram_bucket_rec_t *b = &r->man.buckets[id];
        uint64_t needed = b->raw_size;
        size_t count = 1;
        /* Shared blocks have variable lengths and can be needed again. */
        if (r->read_ahead && (b->codec != CODEC_STORE || r->man.n_files > 1 || r->shared_cache) &&
            b->sclass == SCLASS_RAW_BINARY && b->raw_size <= BLOCK_BYTES &&
            (r->shared_cache || r->man.n_files > 1 || b->raw_size == BLOCK_BYTES) &&
            b->compressed_size <= BLOCK_BYTES && b->codec <= CODEC_ZSTD) {
            if (b->codec != CODEC_STORE) needed += b->compressed_size;
            size_t window = r->man.n_files > 1 ? FOLDER_SLOTS : (size_t)r->decode_workers;
            while (count < window && id + count < r->man.n_buckets) {
                const kram_bucket_rec_t *next = &r->man.buckets[id + count];
                if (r->cache[id + count].data || next->sclass != SCLASS_RAW_BINARY ||
                    next->raw_size > BLOCK_BYTES || next->compressed_size > BLOCK_BYTES ||
                    next->codec > CODEC_ZSTD) break;
                uint64_t extra = next->raw_size;
                if (next->codec != CODEC_STORE) extra += next->compressed_size;
                if (needed + extra > r->read_ahead) break;
                needed += extra;
                count++;
            }
        }
        uint64_t limit = r->shared_cache ? r->shared_cache : CACHE_BYTES;
        while (r->held && r->held + needed > limit) {
            kram_buf_t *old = &r->cache[r->first];
            r->held -= old->cap;
            buf_free(old);
            r->first = (r->first + 1) % r->man.n_buckets;
        }
        if (!load_buckets(r, id, count)) return NULL;
    }
    return raw->data + (size_t)chunk->offset_in_bucket;
}
/* Pinned buckets cannot be evicted during a batch. Use a read-only view
 * for contiguous chunks and allocate a copy only for scattered streams. */
static bool gather_stream(reader_t *r, const kram_stream_recipe_t *sr, kram_buf_t *dst) {
    if (!sr->n_chunks) return true;
    const kram_chunk_rec_t *chunks = r->man.chunks;
    const kram_chunk_rec_t *first = &chunks[sr->chunk_ids[0]];
    if (r->pinned) {
        /* Borrowed blocks from a single batch occupy one contiguous buffer. */
        const kram_chunk_rec_t *prev = first;
        size_t i;
        for (i = 1; i < sr->n_chunks; i++) {
            const kram_chunk_rec_t *c = &chunks[sr->chunk_ids[i]];
            if (c->bucket_id == prev->bucket_id) {
                if (prev->offset_in_bucket + prev->len != c->offset_in_bucket) break;
            } else {
                const kram_buf_t *a = &r->cache[prev->bucket_id], *b = &r->cache[c->bucket_id];
                if (a->cap || b->cap || !a->data || !b->data ||
                    a->data + prev->offset_in_bucket + prev->len != b->data + c->offset_in_bucket) break;
            }
            prev = c;
        }
        if (i == sr->n_chunks) {
            dst->data = (uint8_t *)read_chunk(r, first);
            dst->len = (size_t)sr->raw_len;
            return dst->data != NULL; /* Zero capacity marks a borrowed view. */
        }
    }
    buf_init_cap(dst, (size_t)sr->raw_len);
    for (size_t i = 0; i < sr->n_chunks; i++) {
        const kram_chunk_rec_t *c = &chunks[sr->chunk_ids[i]];
        const uint8_t *data = read_chunk(r, c);
        if (!data) return false;
        buf_append(dst, data, (size_t)c->len);
    }
    return true;
}

static bool reconstruct_node(reader_t *r, const kram_tx_node_t *node, kram_buf_t *out) {
    const kram_manifest_t *man = &r->man;
    kram_buf_t *streams = node->n_streams ? calloc(node->n_streams, sizeof(*streams)) : NULL;
    if (node->n_streams && !streams) return false;
    bool ok = false;
    for (size_t s = 0; s < node->n_streams; s++) {
        if (!gather_stream(r, &node->streams[s], &streams[s])) goto done;
    }
    if (node->kind == TX_RAW && streams[0].cap) {
        *out = streams[0];
        buf_init(&streams[0]);
        ok = true;
        goto done;
    }

    if (node->kind == TX_DELTA_REF) {
        uint32_t bidx = 0;
        kram_buf_t base = {0};
        ok = tx_delta_base_idx(node->meta.data, node->meta.len, &bidx) &&
             man->files[bidx].raw_size <= MAX_BUFFERED_BYTES &&
             reconstruct_node(r, &man->files[bidx].root, &base) &&
             tx_delta_inverse(node->meta.data, node->meta.len, streams, node->n_streams,
                              base.data, base.len, out);
        buf_free(&base);
        goto done;
    }

    kram_buf_t *children = node->n_children ? calloc(node->n_children, sizeof(*children)) : NULL;
    if (node->n_children && !children) goto done;
    ok = true;
    for (size_t ch = 0; ch < node->n_children; ch++) {
        if (!reconstruct_node(r, &node->children[ch], &children[ch])) {
            ok = false;
            break;
        }
    }
    if (ok) {
        ok = tx_inverse(node->kind, node->meta.data, node->meta.len,
                        streams, node->n_streams, children, node->n_children, out);
    }
    for (size_t ch = 0; ch < node->n_children; ch++) buf_free(&children[ch]);
    free(children);
done:
    for (size_t s = 0; s < node->n_streams; s++)
        if (streams[s].cap) buf_free(&streams[s]);
    free(streams);
    return ok;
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
            /* Feed adjacent spans to the hash and output in a single call. */
            while (i + 1 < s->n_chunks) {
                const kram_chunk_rec_t *next = &r->man.chunks[s->chunk_ids[i + 1]];
                if (next->bucket_id != chunk->bucket_id || next->offset_in_bucket != chunk->offset_in_bucket + n)
                    break;
                n += (size_t)next->len;
                i++;
            }
            if (!data || (dir && fwrite(data, 1, n, file.fp) != n)) { ok = false; break; }
            blake3_hasher_update(&hash, data, n);
            if (preview) buf_append(preview, data, n);
        }
    } else {
        kram_buf_t data = {0};
        if (f->raw_size <= BLOCK_BYTES) buf_init_cap(&data, (size_t)f->raw_size);
        ok = reconstruct_node(r, &f->root, &data) && data.len == f->raw_size;
        if (ok && data.len) {
            blake3_hasher_update(&hash, data.data, data.len);
            if (dir && fwrite(data.data, 1, data.len, file.fp) != data.len) ok = false;
            if (preview) { *preview = data; buf_init(&data); }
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

typedef struct {
    reader_t *reader;
    const char *dir;
    const size_t *indices;
    size_t first, spread_count;
#ifdef _WIN32
    volatile LONG failed, completed;
#else
    int failed, completed;
#endif
} unpack_jobs_t;

static void unpack_file(size_t i, void *arg) {
    unpack_jobs_t *jobs = arg;
#ifdef _WIN32
    if (InterlockedCompareExchange(&jobs->failed, 0, 0)) return;
#else
    if (__atomic_load_n(&jobs->failed, __ATOMIC_RELAXED)) return;
#endif
    /* Adjacent names often share a parent directory. Interleave 32 slices
     * so writers spend less time waiting to create files in the same folder.
     * Each of the first 'rem' slices has one extra file. */
    if (jobs->spread_count >= 64) {
        const size_t lanes = 32;
        size_t lane = i % lanes, rem = jobs->spread_count % lanes;
        i = lane * (jobs->spread_count / lanes) + (lane < rem ? lane : rem) + i / lanes;
    }
    size_t index = jobs->indices ? jobs->indices[i] : jobs->first + i;
    bool ok = read_entry(jobs->reader, &jobs->reader->man.files[index], jobs->dir, NULL);
#ifdef _WIN32
    if (ok) InterlockedIncrement(&jobs->completed);
    else InterlockedExchange(&jobs->failed, 1);
#else
    if (ok) __atomic_fetch_add(&jobs->completed, 1, __ATOMIC_RELAXED);
    else __atomic_store_n(&jobs->failed, 1, __ATOMIC_RELAXED);
#endif
}

/* Fall back to manifest order for aliases and file/directory conflicts.
 * Map separators to the lowest nonzero character so a path sorts directly
 * before its descendants even when other names share its prefix. */
#ifdef _WIN32
typedef wchar_t target_char_t;
#else
typedef char target_char_t;
#endif

typedef struct {
    target_char_t *name;
    size_t len;
} target_key_t;

static int compare_targets(const void *a, const void *b) {
    const target_key_t *x = a, *y = b;
    size_t n = x->len < y->len ? x->len : y->len;
#ifdef _WIN32
    int cmp = CompareStringOrdinal(x->name, (int)n, y->name, (int)n, TRUE) - CSTR_EQUAL;
#else
    int cmp = memcmp(x->name, y->name, n);
#endif
    return cmp ? cmp : (x->len > y->len) - (x->len < y->len);
}

static bool independent_targets(const kram_manifest_t *m) {
    target_key_t *keys = calloc(m->n_files, sizeof(*keys));
    if (!keys) return false;
    bool ok = false;
    for (size_t i = 0; i < m->n_files; i++) {
        const char *path = m->files[i].path;
        size_t cap = strlen(path) + 1;
        target_char_t *name = keys[i].name = malloc(cap * sizeof(*name));
        if (!name) goto done;
#ifdef _WIN32
        if (!kram_wpath(path, name, cap) || strchr(path, '~')) goto done;
#else
        memcpy(name, path, cap);
#endif
        size_t j = 0;
        for (; name[j]; j++) {
            if (name[j] == 1) goto done;
            if (name[j] == '/' || name[j] == '\\') name[j] = 1;
            if (name[j] == '.' && (!j || name[j-1] == 1) &&
                (!name[j+1] || name[j+1] == '/' || name[j+1] == '\\')) goto done;
        }
        if (!j || name[j-1] == 1) goto done;
        keys[i].len = j;
    }
    qsort(keys, m->n_files, sizeof(*keys), compare_targets);
    for (size_t i = 1; i < m->n_files; i++) {
        size_t len = keys[i-1].len;
        if (keys[i].len < len || (keys[i].name[len] && keys[i].name[len] != 1)) continue;
        target_key_t prefix = { keys[i].name, len };
        if (!compare_targets(&keys[i-1], &prefix)) goto done;
    }
    ok = true;
done:
    for (size_t i = 0; i < m->n_files; i++) free(keys[i].name);
    free(keys);
    return ok;
}

/* A solid archive has at most one bucket per class. Include nested streams
 * and the earlier file needed by a delta in the same read-only batch. */
static uint32_t bucket_mask(const kram_manifest_t *m, const kram_tx_node_t *node) {
    uint32_t mask = 0;
    for (size_t s = 0; s < node->n_streams; s++) {
        const kram_stream_recipe_t *stream = &node->streams[s];
        for (size_t c = 0; c < stream->n_chunks; c++)
            mask |= 1u << m->chunks[stream->chunk_ids[c]].bucket_id;
    }
    for (size_t i = 0; i < node->n_children; i++)
        mask |= bucket_mask(m, &node->children[i]);
    uint32_t base;
    if (node->kind == TX_DELTA_REF && tx_delta_base_idx(node->meta.data, node->meta.len, &base))
        mask |= bucket_mask(m, &m->files[base].root);
    return mask;
}

static bool unpack_batch(reader_t *r, const char *dir, size_t *count,
                         const size_t *indices, size_t n, int workers) {
    size_t spread_count = dir && !indices && workers > 1 ? n : 0;
    unpack_jobs_t jobs = { r, dir, indices, *count, spread_count, 0, 0 };
    kram_parallel_for(n, workers, unpack_file, &jobs);
    *count += (size_t)jobs.completed;
    return !jobs.failed;
}

static bool unpack_groups(reader_t *r, const char *dir, size_t *count,
                          uint8_t *groups, size_t *indices, int workers) {
    const kram_manifest_t *m = &r->man;
    uint32_t required[SCLASS_COUNT + 1] = {0};
    /* Group by the largest shared bucket, keeping file order within a group.
     * The last group contains empty files and needs no decoded bytes. */
    for (size_t i = 0; i < m->n_files; i++) {
        uint32_t mask = bucket_mask(m, &m->files[i].root);
        size_t group = m->n_buckets;
        for (size_t j = 0; j < m->n_buckets; j++) {
            if ((mask & (1u << j)) &&
                (group == m->n_buckets || m->buckets[j].raw_size > m->buckets[group].raw_size))
                group = j;
        }
        groups[i] = (uint8_t)group;
        required[group] |= mask;
    }

    for (size_t g = 0; g <= m->n_buckets; g++) {
        size_t n = 0;
        for (size_t i = 0; i < m->n_files; i++)
            if (groups[i] == g) indices[n++] = i;
        if (!n) continue;
        uint64_t bytes = 0;
        for (size_t i = 0; i < m->n_buckets; i++) {
            if (required[g] & (1u << i)) bytes += m->buckets[i].raw_size;
            else {
                r->held -= r->cache[i].cap;
                buf_free(&r->cache[i]);
            }
        }
        /* A large primary bucket must be decoded anyway. Keep its small
         * dependencies beside it to avoid reloading it for every file. */
        uint64_t primary = g < m->n_buckets ? m->buckets[g].raw_size : 0;
        r->pinned = bytes <= CACHE_BYTES || bytes - primary <= CACHE_BYTES / 2;
        if (r->pinned) {
            /* Decode the largest first, before smaller buffers occupy RAM. */
            if (g < m->n_buckets && !r->cache[g].data && !load_buckets(r, g, 1)) return false;
            for (size_t i = 0; i < m->n_buckets; i++)
                if ((required[g] & (1u << i)) && !r->cache[i].data && !load_buckets(r, i, 1))
                    return false;
        }
        if (!unpack_batch(r, dir, count, indices, n, r->pinned ? workers : 1)) return false;
    }
    return *count == m->n_files;
}

/* Only simple, independent file recipes can share the block read-ahead
 * window. The float transform also has a single stream and no file references. */
static bool block_recipes(const reader_t *r) {
    if (!r->largest_transform) return true;
    if (r->largest_transform > 2 * BLOCK_BYTES) return false;
    for (size_t i = 0; i < r->man.n_files; i++) {
        const kram_tx_node_t *root = &r->man.files[i].root;
        if (root->kind != TX_RAW && (root->kind != TX_FLOAT_SHUF ||
                                    root->n_streams != 1 || root->n_children)) return false;
    }
    return true;
}

/* A streaming archive can have many files in one block. Only the caller
 * may refill the cache. Workers can share it until the next block is needed. */
static bool unpack_blocks(reader_t *r, const char *dir, size_t *count, int workers) {
    const kram_manifest_t *m = &r->man;
    while (*count < m->n_files) {
        const kram_file_entry_t *f = &m->files[*count];
        const kram_stream_recipe_t *stream = f->root.streams;
        if (stream->n_chunks && !read_chunk(r, &m->chunks[stream->chunk_ids[0]])) return false;
        size_t end = *count;
        while (end < m->n_files) {
            const kram_stream_recipe_t *s = m->files[end].root.streams;
            size_t i = 0;
            while (i < s->n_chunks && r->cache[m->chunks[s->chunk_ids[i]].bucket_id].data) i++;
            if (i != s->n_chunks) break;
            end++;
        }
        if (end - *count < 2) {
            /* Files spanning the cache boundary continue streaming in order. */
            if (!read_entry(r, f, dir, NULL)) return false;
            (*count)++;
        } else {
            r->pinned = true;
            bool ok = unpack_batch(r, dir, count, NULL, end - *count, workers);
            r->pinned = false;
            if (!ok) return false;
        }
    }
    return true;
}

static bool unpack_entries(reader_t *r, const char *dir, size_t *count) {
    *count = 0;
    const kram_manifest_t *m = &r->man;
    const size_t n = m->n_files;
    unsigned work_mib = kram_work_mib(512);
    bool blocks = n > 1 && block_recipes(r);
    r->decode_workers = blocks ? worker_limit(work_mib, 12, 32)
                               : worker_limit(work_mib, 32, BLOCK_WORKERS);
    unsigned ahead = work_mib / 2;
    /* Extraction also needs space for concurrent output, while verification
     * can spend the full read window on decoding the next batch. */
    unsigned limit_mib = !blocks ? 96 : (dir ? 128 : 256);
    if (ahead > limit_mib) ahead = limit_mib;
    r->read_ahead = (uint64_t)ahead * 1024 * 1024;
    if (n == 1 && m->total_dedup_saved && !r->largest_transform) {
        /* A compacted batch holds at most 64 MiB of distinct data. */
        uint64_t keep = (uint64_t)(work_mib < 256 ? work_mib / 4 : 64) * 1024 * 1024;
        if (keep > CACHE_BYTES) r->shared_cache = keep;
    }
    bool solid = m->n_buckets <= SCLASS_COUNT && r->largest_transform <= SMALL_JOB_BYTES;
    blocks = blocks && r->decode_workers > 1;
    bool independent = !dir || n <= 1 || ((solid || blocks) && independent_targets(m));
    if (solid) {
        uint64_t total = 0;
        bool neural = false;
        for (size_t i = 0; i < m->n_buckets; i++) {
            const kram_bucket_rec_t *b = &m->buckets[i];
            total += b->raw_size;
            if (b->codec == CODEC_NEURAL_GPU) neural = true;
        }
        /* Keep the cache immutable while independent files are restored.
         * Reserve room for each worker's temporary buffers. */
        unsigned scratch_mib = (unsigned)((2 * r->largest_transform + 1048575) >> 20);
        int workers = independent && (dir || m->total_raw_bytes >= 262144)
                    ? worker_limit(work_mib, scratch_mib < 16 ? 16 : scratch_mib, 24) : 1;
        /* Always do a single GPU decode. CPU jobs can fall back to groups
         * when the full decoded archive would use too much memory. */
        uint64_t limit = (uint64_t)work_mib * 1024 * 1024 / 4;
        if (neural || limit > SMALL_JOB_BYTES) limit = SMALL_JOB_BYTES;
        if (total <= limit && r->size - r->payload <= limit) {
            if (!load_buckets(r, 0, m->n_buckets)) return false;
            r->pinned = true;
            return unpack_batch(r, dir, count, NULL, n, workers);
        }
        if (independent && !neural && total <= SMALL_JOB_BYTES) {
            uint8_t *groups = malloc(n);
            size_t *indices = malloc(n * sizeof(*indices));
            if (groups && indices) {
                bool ok = unpack_groups(r, dir, count, groups, indices, workers);
                free(groups);
                free(indices);
                return ok;
            }
            free(groups);
            free(indices);
        }
    }
    if (blocks && independent)
        return unpack_blocks(r, dir, count, worker_limit(work_mib, 16, dir ? 12 : 24));
    while (*count < n && read_entry(r, &m->files[*count], dir, NULL)) (*count)++;
    return *count == n;
}

static bool check_new_archive(const char *path, void *ctx) {
    pack_check_t *check = ctx;
    const kram_manifest_t *expected = check->manifest;
    reader_t r;
    if (!reader_open(&r, path)) return false;
    r.check = check;
    bool ok = r.man.n_buckets == expected->n_buckets && r.man.n_files == expected->n_files &&
              r.man.total_raw_bytes == expected->total_raw_bytes;
    for (size_t i = 0; ok && i < r.man.n_buckets; i++) {
        const kram_bucket_rec_t *b = &r.man.buckets[i], *orig = &expected->buckets[i];
        ok = b->codec == orig->codec && b->raw_size == orig->raw_size &&
             b->compressed_size == orig->compressed_size && b->codec_meta.len == 0;
    }
    for (size_t i = 0; ok && i < r.man.n_files; i++)
        ok = !memcmp(r.man.files[i].blake3, expected->files[i].blake3, 32) &&
             !strcmp(r.man.files[i].path, expected->files[i].path);
    size_t count = 0;
    if (ok && check->batch) {
        r.decode_workers = check->batch->workers;
        int workers = worker_limit(kram_work_mib(FOLDER_BUDGET_MIB) / 3,
                                   r.largest_transform ? 16 : 1, r.decode_workers);
        ok = block_recipes(&r) && unpack_blocks(&r, NULL, &count, workers) && count == r.man.n_files;
    } else if (ok) {
        ok = unpack_entries(&r, NULL, &count);
    }
    reader_close(&r);
    if (!ok && check->rejected == SIZE_MAX)
        fprintf(stderr, "Archive verification failed. Output discarded.\n");
    return ok;
}

bool kram_unpack(const char *archive_path, const char *dir, kram_unpack_stats_t *stats, bool quiet) {
    double start = kram_now_sec();
    reader_t r;
    if (!reader_open(&r, archive_path)) {
        fprintf(stderr, "Invalid or unsupported KRAM archive: %s\n", archive_path);
        return false;
    }
    size_t count;
    bool ok = unpack_entries(&r, dir, &count);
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

static const kram_file_entry_t *find_entry(const reader_t *r, const char *entry_path) {
    for (size_t i = 0; i < r->man.n_files; i++) {
        const kram_file_entry_t *f = &r->man.files[i];
        if (!strcmp(f->path, entry_path)) return f;
    }
    return NULL;
}

bool kram_extract_one_krm(const char *archive_path, const char *entry_path, kram_buf_t *out) {
    buf_init(out);
    reader_t r;
    if (!reader_open(&r, archive_path)) return false;
    const kram_file_entry_t *f = find_entry(&r, entry_path);
    bool ok = f && read_entry(&r, f, NULL, out);
    reader_close(&r);
    return ok;
}

/* Capture the identity of the open file, including metadata change time so
 * replacing an archive with one of the same size and date invalidates it. */
static bool file_stamp(FILE *fp, file_stamp_t *stamp) {
#ifdef _WIN32
    HANDLE file = (HANDLE)_get_osfhandle(_fileno(fp));
    BY_HANDLE_FILE_INFORMATION info;
    FILE_BASIC_INFO basic;
    if (!GetFileInformationByHandle(file, &info) ||
        !GetFileInformationByHandleEx(file, FileBasicInfo, &basic, sizeof(basic))) return false;
    stamp->volume = info.dwVolumeSerialNumber;
    stamp->file = ((uint64_t)info.nFileIndexHigh << 32) | info.nFileIndexLow;
    stamp->size = ((uint64_t)info.nFileSizeHigh << 32) | info.nFileSizeLow;
    stamp->modified = basic.LastWriteTime.QuadPart;
    stamp->changed = basic.ChangeTime.QuadPart;
#else
    struct stat st;
    if (fstat(fileno(fp), &st)) return false;
    stamp->volume = st.st_dev;
    stamp->file = st.st_ino;
    stamp->size = st.st_size;
    stamp->modified = (uint64_t)st.st_mtim.tv_sec * 1000000000ULL + st.st_mtim.tv_nsec;
    stamp->changed = (uint64_t)st.st_ctim.tv_sec * 1000000000ULL + st.st_ctim.tv_nsec;
#endif
    return true;
}

bool kram_preview_current(kram_reader_t *reader, const char *archive_path) {
    if (!reader) return false;
    FILE *fp = kram_open_read(archive_path);
    if (!fp) return false;
    file_stamp_t stamp;
    bool ok = file_stamp(fp, &stamp) && !memcmp(&stamp, &reader->stamp, sizeof(stamp));
    fclose(fp);
    return ok;
}

void kram_preview_close(kram_reader_t **reader) {
    if (!reader || !*reader) return;
    reader_close(*reader);
    free(*reader);
    *reader = NULL;
}

bool kram_preview_krm(kram_reader_t **reader, const char *archive_path, const char *entry_path,
                      uint64_t listed_size, uint32_t checksum, kram_buf_t *out) {
    buf_init(out);
    FILE *fp = kram_open_read(archive_path);
    file_stamp_t stamp;
    if (!fp) {
        kram_preview_close(reader);
        return false;
    }
    /* A filesystem without reliable identity information can still serve a
     * verified preview. Never retain that reader across selections. */
    bool cacheable = file_stamp(fp, &stamp);
    reader_t *r = *reader;
    if (r && cacheable && !memcmp(&stamp, &r->stamp, sizeof(stamp))) {
        r->fp = fp;
    } else {
        kram_preview_close(reader);
        r = malloc(sizeof(*r));
        if (!r) { fclose(fp); return false; }
        if (!reader_open_file(r, fp)) { free(r); return false; }
        if (cacheable) r->stamp = stamp;
        *reader = r;
    }
    const kram_file_entry_t *f = find_entry(r, entry_path);
    bool ok = f && f->raw_size == listed_size && rd_u32le(f->blake3) == checksum &&
              read_entry(r, f, NULL, out);
    /* Keep only decoded data between selections, never a lock on the archive. */
    fclose(r->fp);
    r->fp = NULL;
    if (ok && cacheable) ok = kram_preview_current(r, archive_path);
    if (!ok || !cacheable) {
        if (!ok) buf_free(out);
        kram_preview_close(reader);
    } else if (r->held > CACHE_BYTES) {
        for (size_t i = 0; i < r->man.n_buckets; i++) buf_free(&r->cache[i]);
        r->held = 0;
    }
    return ok;
}
