#include "kram.h"

/* ============================================================================
 * KRAM Pure C Gear-Hash FastCDC + BLAKE3 Chunk Deduplication Pool
 * Stream recipes preserve the original sequence of chunks in every file.
 * ============================================================================ */

#define CDC_MIN_SIZE  4096
#define CDC_AVG_SIZE 16384
#define CDC_MAX_SIZE 65536

/* Masks for FastCDC normalized chunking (avg 16KB -> 14 bits: maskS=15 bits, maskL=13 bits) */
#define CDC_MASK_S 0x0000D90303530000ULL
#define CDC_MASK_L 0x0000D90003530000ULL

static uint64_t g_gear_table[256];
static bool g_gear_init = false;

static void init_gear_table(void) {
    if (g_gear_init) return;
    uint64_t s = 0x517CC1B727220A95ULL;
    for (int i = 0; i < 256; i++) {
        s ^= s >> 12;
        s ^= s << 25;
        s ^= s >> 27;
        g_gear_table[i] = s * 0x2545F4914F6CDD1DULL;
    }
    g_gear_init = true;
}

static size_t fastcdc_cut(const uint8_t *data, size_t len) {
    if (len <= CDC_MIN_SIZE) return len;
    size_t max_len = len < CDC_MAX_SIZE ? len : CDC_MAX_SIZE;
    size_t normal = len < CDC_AVG_SIZE ? len : CDC_AVG_SIZE;
    uint64_t fp = 0;
    size_t i = CDC_MIN_SIZE;
    for (; i < normal; i++) {
        fp = (fp << 1) + g_gear_table[data[i]];
        if ((fp & CDC_MASK_S) == 0) return i + 1;
    }
    for (; i < max_len; i++) {
        fp = (fp << 1) + g_gear_table[data[i]];
        if ((fp & CDC_MASK_L) == 0) return i + 1;
    }
    return max_len;
}

/* Split a batch into content-defined spans. An inserted byte should not
 * prevent a later copy of the same data from sharing a chunk. */
typedef struct raw_span {
    const uint8_t *src;
    size_t len;
    uint32_t id;
} raw_span_t;

typedef struct {
    kram_buf_t *block;
    raw_span_t *spans;
    size_t count;
} raw_spans_t;

static void find_spans(size_t index, void *ctx) {
    raw_spans_t *s = (raw_spans_t *)ctx + index;
    for (size_t pos = 0; pos < s->block->len; ) {
        raw_span_t *span = &s->spans[s->count++];
        span->src = s->block->data + pos;
        span->len = fastcdc_cut(span->src, s->block->len - pos);
        pos += span->len;
    }
}

/* The current file owns every block in this batch. Only replace the
 * original recipe for a substantial saving and bound the extra metadata. */
size_t pool_share_blocks(kram_manifest_t *m, kram_buf_t **blocks, size_t count, size_t *capacity) {
    const size_t max_refs = 1024u * 1024;
    kram_stream_recipe_t *s = m->files[0].root.streams;
    /* Reserve a reference for every original block still to be read.
     * Both the reference list and the unique chunk list fit this bound. */
    size_t reserved = s->n_chunks + 1 + (size_t)(m->total_raw_bytes / blocks[0]->len);
    if (reserved + count > max_refs) return count;
    size_t result = count;
    size_t per_block = blocks[0]->len / CDC_MIN_SIZE + 1;
    raw_spans_t *list = calloc(count, sizeof(*list));
    raw_span_t *all = calloc(count * per_block, sizeof(*all));
    raw_span_t **seen = calloc(65536, sizeof(*seen));
    uint8_t *copy = NULL;
    if (!list || !all || !seen) goto done;
    init_gear_table();
    for (size_t i = 0; i < count; i++) {
        list[i].block = blocks[i];
        list[i].spans = all + i * per_block;
    }
    kram_parallel_for(count, (int)count, find_spans, list);
    size_t total = 0, unique = 0, refs = 0;
    uint32_t next = (uint32_t)(m->n_chunks - count);
    for (size_t i = 0; i < count; i++) {
        total += blocks[i]->len;
        refs += list[i].count;
        for (size_t j = 0; j < list[i].count; j++) {
            raw_span_t *x = list[i].spans + j;
            if (x->len >= 16) {
                uint64_t h = rd_u64le(x->src) ^ rd_u64le(x->src + x->len / 2);
                size_t key = ((h + x->len) * 0x9e3779b185ebca87ULL) >> 48;
                raw_span_t *prev = seen[key];
                if (prev && prev->len == x->len && !memcmp(prev->src, x->src, x->len)) {
                    x->id = prev->id;
                    continue;
                }
                seen[key] = x;
            }
            x->id = next++;
            unique += x->len;
        }
    }
    size_t needed = reserved + refs;
    if (unique > total / 2 || needed > max_refs) goto done;
    copy = malloc(unique);
    if (!copy) goto done;
    if (needed > *capacity) {
        size_t cap = needed > max_refs / 2 ? max_refs : needed * 2;
        kram_chunk_rec_t *chunks = realloc(m->chunks, cap * sizeof(*chunks));
        if (!chunks) goto done;
        m->chunks = chunks;
        uint32_t *ids = realloc(s->chunk_ids, cap * sizeof(*ids));
        if (!ids) goto done;
        s->chunk_ids = ids;
        *capacity = cap;
    }
    s->n_chunks -= count;
    m->n_chunks -= count;
    size_t pos = 0, slot = 0;
    /* An extra maximum chunk per slot guarantees the compacted data
     * fits in the existing slots, even when no chunk can be split. */
    size_t target = (unique + count - 1) / count + CDC_MAX_SIZE;
    if (target < 512u * 1024) target = 512u * 1024;
    for (size_t i = 0; i < count; i++) blocks[i]->len = 0;
    for (size_t i = 0; i < count; i++) {
        for (size_t j = 0; j < list[i].count; j++) {
            raw_span_t *x = list[i].spans + j;
            if (x->id == m->n_chunks) {
                if (blocks[slot]->len + x->len > target) slot++;
                memcpy(copy + pos, x->src, x->len);
                pos += x->len;
                m->chunks[m->n_chunks++] = (kram_chunk_rec_t){ (uint16_t)(m->n_buckets + slot),
                                                               blocks[slot]->len, x->len };
                blocks[slot]->len += x->len;
            }
            s->chunk_ids[s->n_chunks++] = x->id;
        }
    }
    result = slot + 1;
    pos = 0;
    for (size_t i = 0; i < result; i++) {
        memcpy(blocks[i]->data, copy + pos, blocks[i]->len);
        pos += blocks[i]->len;
    }
    m->total_dedup_saved += total - unique;
done:
    free(copy);
    free(seen);
    free(all);
    free(list);
    return result;
}

typedef struct {
    uint8_t hash[32];
    uint32_t chunk_id;
    uint8_t sclass;
    uint8_t used;
} hash_slot_t;

struct kram_chunk_pool {
    bool enable_cdc;
    kram_buf_t buckets[SCLASS_COUNT];
    kram_chunk_rec_t *chunks;
    size_t n_chunks;
    size_t cap_chunks;

    hash_slot_t *ht;
    size_t ht_cap;
    size_t ht_used;

    uint64_t dedup_saved;
};

static uint64_t slot_key_hash(uint8_t sc, const uint8_t h[32]) {
    uint64_t k = rd_u64le(h) ^ ((uint64_t)sc * 0x9E3779B97F4A7C15ULL);
    k ^= k >> 33;
    k *= 0xFF51AFD7ED558CCDULL;
    k ^= k >> 33;
    return k;
}

static void ht_grow(kram_chunk_pool_t *p) {
    size_t new_cap = p->ht_cap ? p->ht_cap * 2 : 4096;
    hash_slot_t *nht = (hash_slot_t *)calloc(new_cap, sizeof(hash_slot_t));
    if (!nht) { fprintf(stderr, "OOM in dedup ht_grow\n"); exit(1); }
    size_t mask = new_cap - 1;
    for (size_t i = 0; i < p->ht_cap; i++) {
        if (p->ht[i].used) {
            size_t idx = (size_t)(slot_key_hash(p->ht[i].sclass, p->ht[i].hash) & mask);
            while (nht[idx].used) idx = (idx + 1) & mask;
            nht[idx] = p->ht[i];
        }
    }
    free(p->ht);
    p->ht = nht;
    p->ht_cap = new_cap;
}

static uint32_t pool_intern(kram_chunk_pool_t *p, kram_sclass_t sc, const uint8_t *data, size_t len,
                            kram_buf_t *whole) {
    uint8_t h[32];
    kram_blake3(data, len, h);

    if (p->ht_used * 10 >= p->ht_cap * 7) ht_grow(p);
    size_t mask = p->ht_cap - 1;
    size_t idx = (size_t)(slot_key_hash((uint8_t)sc, h) & mask);
    while (p->ht[idx].used) {
        if (p->ht[idx].sclass == (uint8_t)sc && memcmp(p->ht[idx].hash, h, 32) == 0) {
            p->dedup_saved += len;
            return p->ht[idx].chunk_id;
        }
        idx = (idx + 1) & mask;
    }

    if (p->n_chunks == p->cap_chunks) {
        p->cap_chunks = p->cap_chunks ? p->cap_chunks * 2 : 1024;
        p->chunks = realloc(p->chunks, p->cap_chunks * sizeof(*p->chunks));
        if (!p->chunks) { fprintf(stderr, "OOM in dedup chunks\n"); exit(1); }
    }
    uint32_t cid = (uint32_t)p->n_chunks++;
    /* Deduplicate against the original class, then append once in file order.
     * Code and prose share a compression bucket, as in the v3 layout. */
    kram_sclass_t group = sc == SCLASS_SOURCE_CODE ? SCLASS_TEXT_PROSE : sc;
    kram_buf_t *bucket = &p->buckets[group];
    p->chunks[cid] = (kram_chunk_rec_t){ (uint16_t)group, bucket->len, len };
    if (whole && !bucket->len) {
        *bucket = *whole;
        buf_init(whole);
    } else buf_append(bucket, data, len);

    memcpy(p->ht[idx].hash, h, 32);
    p->ht[idx].chunk_id = cid;
    p->ht[idx].sclass = (uint8_t)sc;
    p->ht[idx].used = 1;
    p->ht_used++;
    return cid;
}

kram_chunk_pool_t *pool_create(size_t file_count) {
    init_gear_table();
    kram_chunk_pool_t *p = (kram_chunk_pool_t *)calloc(1, sizeof(kram_chunk_pool_t));
    p->enable_cdc = (file_count > 1);
    return p;
}

void pool_destroy(kram_chunk_pool_t *p) {
    if (!p) return;
    for (int i = 0; i < SCLASS_COUNT; i++) buf_free(&p->buckets[i]);
    free(p->chunks);
    free(p->ht);
    free(p);
}

static bool should_cdc_class(kram_sclass_t sc) {
    return (sc == SCLASS_TEXT_PROSE || sc == SCLASS_SOURCE_CODE ||
            sc == SCLASS_XML_MARKUP || sc == SCLASS_STRUCTURED_TEXT ||
            sc == SCLASS_RAW_BINARY || sc == SCLASS_EXECUTABLE_DATA);
}

/* On a single large input, avoid a chunk list unless FastCDC finds real
 * duplication. The table is a hint only. Normal chunk hashes still decide
 * whether two chunks will share storage. */
static bool has_repeated_chunks(const uint8_t *src, size_t len) {
    const uint8_t *seen[4096] = {0};
    size_t shared = 0;
    for (size_t i = 0; i + CDC_MIN_SIZE <= len; ) {
        size_t cut = fastcdc_cut(src + i, len - i);
        uint64_t h = rd_u64le(src + i) * 0x9e3779b185ebca87ULL;
        const uint8_t *prev = seen[h >> 52];
        if (prev && !memcmp(prev, src + i, cut)) {
            shared += cut;
            if (shared >= len / 16) return true;
        }
        seen[h >> 52] = src + i;
        i += cut;
    }
    return false;
}

void pool_add_stream(kram_chunk_pool_t *p, kram_sclass_t sc, kram_buf_t *input, kram_stream_recipe_t *out_recipe) {
    const uint8_t *data = input->data;
    size_t len = input->len;
    memset(out_recipe, 0, sizeof(*out_recipe));
    out_recipe->sclass = sc;
    out_recipe->raw_len = len;
    if (len == 0) return;

    if (len > CDC_MAX_SIZE && should_cdc_class(sc) &&
        (p->enable_cdc || (len >= 8u * 1024 * 1024 && has_repeated_chunks(data, len)))) {
        size_t cap = (len / CDC_MIN_SIZE) + 4;
        uint32_t *ids = (uint32_t *)malloc(cap * sizeof(uint32_t));
        size_t n = 0;
        size_t off = 0;
        while (off < len) {
            size_t cut = fastcdc_cut(data + off, len - off);
            if (n == cap) {
                cap *= 2;
                ids = (uint32_t *)realloc(ids, cap * sizeof(uint32_t));
            }
            ids[n++] = pool_intern(p, sc, data + off, cut, NULL);
            off += cut;
        }
        out_recipe->chunk_ids = ids;
        out_recipe->n_chunks = n;
    } else {
        uint32_t *ids = (uint32_t *)malloc(sizeof(uint32_t));
        ids[0] = pool_intern(p, sc, data, len, input);
        out_recipe->chunk_ids = ids;
        out_recipe->n_chunks = 1;
    }
}

/* Sample long matches to find chunks that repeat distant passages (e.g.
 * documentation shared with source files). Insert those chunks after the
 * matching 512 KiB of text so a worker's history can find the repeats.
 * Only physical offsets change. File order, chunk IDs and recipes stay put. */
typedef struct { size_t id, group; } text_chunk_t;

static int compare_text_chunks(const void *a, const void *b) {
    const text_chunk_t *x = a, *y = b;
    if (x->group != y->group) return x->group > y->group ? 1 : -1;
    return (x->id > y->id) - (x->id < y->id);
}

uint32_t pool_text_window(kram_chunk_pool_t *p) {
    const uint32_t local = 2560u * 1024, extended = 4u * 1024 * 1024;
    kram_buf_t *text = &p->buckets[SCLASS_TEXT_PROSE];
    if (text->len < 2 * local || text->len > UINT32_MAX) return 0;
    /* A single file or a heavily deduplicated stream has already retained
     * its natural order. Keep its whole dictionary when it fits. */
    if (!p->enable_cdc || p->dedup_saved >= text->len)
        return text->len <= 8u * 1024 * 1024 ? (uint32_t)text->len : 0;
    uint32_t *seen = calloc(1u << 18, sizeof(*seen));
    text_chunk_t *order = malloc(p->n_chunks * sizeof(*order));
    if (!seen || !order) { free(seen); free(order); return 0; }

    size_t n = 0, moved = 0, distant = 0;
    for (size_t i = 0; i < p->n_chunks; i++) {
        const kram_chunk_rec_t *c = &p->chunks[i];
        if (c->bucket_id != SCLASS_TEXT_PROSE) continue;
        size_t start = (size_t)c->offset_in_bucket, end = start + (size_t)c->len;
        size_t hits = 0, group = 2 * (start >> 19);
        uint64_t positions = 0;
        for (size_t j = start; j + 32 <= end; j++) {
            const uint8_t *s = text->data + j;
            uint64_t h = (rd_u64le(s) ^ rd_u64le(s + 8)) * 0x9e3779b185ebca87ULL;
            if (h & 31) continue;
            uint32_t prev = seen[h >> 46];
            seen[h >> 46] = (uint32_t)j;
            if (prev && (uint64_t)prev + local < start && !memcmp(text->data + prev, s, 32)) {
                hits++;
                positions += prev;
                if (j - prev > extended) distant++;
            }
        }
        /* One sample in 32, with at least 5 percent distant matches. */
        if (hits >= 2 && hits * 32 * 20 > c->len) {
            group = 2 * (size_t)((positions / hits) >> 19) + 1;
            moved += (size_t)c->len;
        }
        order[n++] = (text_chunk_t){i, group};
    }
    free(seen);
    /* Preserve the original layout if few chunks benefit or if most of
     * the data would have to move. */
    if (moved < text->len / 16 || moved > text->len / 4) {
        free(order);
        return distant * 32 < text->len / 256 ? extended : 0;
    }
    uint8_t *data = malloc(text->len);
    if (!data) { free(order); return 0; }
    qsort(order, n, sizeof(*order), compare_text_chunks);
    size_t off = 0;
    for (size_t i = 0; i < n; i++) {
        kram_chunk_rec_t *c = &p->chunks[order[i].id];
        memcpy(data + off, text->data + c->offset_in_bucket, (size_t)c->len);
        c->offset_in_bucket = off;
        off += (size_t)c->len;
    }
    free(order);
    free(text->data);
    text->data = data;
    text->cap = text->len;
    return local;
}

void pool_build_buckets(kram_chunk_pool_t *p,
                        kram_sclass_t **out_classes, kram_buf_t **out_bufs, size_t *out_nbuckets,
                        kram_chunk_rec_t **out_chunks, size_t *out_nchunks,
                        uint64_t *out_saved) {
    int class_to_bid[SCLASS_COUNT];
    for (int i = 0; i < SCLASS_COUNT; i++) class_to_bid[i] = -1;

    size_t nb = 0;
    for (int i = 0; i < SCLASS_COUNT; i++) {
        if (p->buckets[i].len) class_to_bid[i] = (int)(nb++);
    }

    kram_sclass_t *classes = nb ? (kram_sclass_t *)malloc(nb * sizeof(kram_sclass_t)) : NULL;
    kram_buf_t *bufs = nb ? (kram_buf_t *)calloc(nb, sizeof(kram_buf_t)) : NULL;
    for (int i = 0; i < SCLASS_COUNT; i++) {
        int bid = class_to_bid[i];
        if (bid >= 0) {
            classes[bid] = (kram_sclass_t)i;
            bufs[bid] = p->buckets[i];
            buf_init(&p->buckets[i]);
        }
    }

    for (size_t i = 0; i < p->n_chunks; i++)
        p->chunks[i].bucket_id = (uint16_t)class_to_bid[p->chunks[i].bucket_id];

    *out_classes = classes;
    *out_bufs = bufs;
    *out_nbuckets = nb;
    *out_chunks = p->chunks;
    p->chunks = NULL;
    *out_nchunks = p->n_chunks;
    *out_saved = p->dedup_saved;
}
