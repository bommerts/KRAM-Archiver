#include "neural_internal.h"
#ifdef _WIN32
#include <windows.h>
#else
#include <dirent.h>
#include <sys/stat.h>
#endif

/* ============================================================================
 * KRAM Pure C Qwen2.5 Config + Streaming Safetensors Loader
 * Supports both single `model.safetensors` (0.5B, 1.5B) and sharded
 * `model-00001-of-00002.safetensors` + `model.safetensors.index.json` (3B)!
 * ============================================================================ */

static bool path_exists_file(const char *p) {
#ifdef _WIN32
    DWORD a = GetFileAttributesA(p);
    return (a != INVALID_FILE_ATTRIBUTES && !(a & FILE_ATTRIBUTE_DIRECTORY));
#else
    struct stat st;
    return (stat(p, &st) == 0 && S_ISREG(st.st_mode));
#endif
}

bool qwen_resolve_snapshot(const char *model_spec, char out_dir[512]) {
    if (!model_spec || !model_spec[0]) return false;

    /* 1. Direct directory containing config.json */
    char test_cfg[600];
    snprintf(test_cfg, sizeof(test_cfg), "%s/config.json", model_spec);
    if (path_exists_file(test_cfg)) {
        snprintf(out_dir, 512, "%s", model_spec);
        return true;
    }

    /* 2. HuggingFace Hub cache: ~/.cache/huggingface/hub/models--<org>--<name>/snapshots/<rev> */
#ifdef _WIN32
    const char *home = getenv("USERPROFILE");
#else
    const char *home = getenv("HOME");
#endif
    if (!home || !home[0]) return false;

    char repo_dir[256];
    if ((size_t)snprintf(repo_dir, sizeof(repo_dir), "models--%s", model_spec) >= sizeof(repo_dir)) return false;
    for (char *p = repo_dir; *p; p++) {
        if (*p == '/' || *p == '\\') {
            /* Replace single '/' with "--" */
            size_t tail_len = strlen(p + 1);
            if ((size_t)(p - repo_dir) + 2 + tail_len >= sizeof(repo_dir)) return false;
            memmove(p + 2, p + 1, tail_len + 1);
            p[0] = '-'; p[1] = '-';
            p++;
        }
    }

    bool found = false;
#ifdef _WIN32
    char snap_pat[600];
    snprintf(snap_pat, sizeof(snap_pat), "%s\\.cache\\huggingface\\hub\\%s\\snapshots\\*", home, repo_dir);
    WIN32_FIND_DATAA fd;
    HANDLE h = FindFirstFileA(snap_pat, &fd);
    if (h == INVALID_HANDLE_VALUE) return false;
    do {
        if (fd.cFileName[0] == '.') continue;
        if (fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) {
            snprintf(out_dir, 512, "%s\\.cache\\huggingface\\hub\\%s\\snapshots\\%s", home, repo_dir, fd.cFileName);
            snprintf(test_cfg, sizeof(test_cfg), "%s/config.json", out_dir);
            if (path_exists_file(test_cfg)) {
                found = true;
                break;
            }
        }
    } while (FindNextFileA(h, &fd));
    FindClose(h);
#else
    char snap_root[600];
    snprintf(snap_root, sizeof(snap_root), "%s/.cache/huggingface/hub/%s/snapshots", home, repo_dir);
    DIR *d = opendir(snap_root);
    if (!d) return false;
    struct dirent *ent;
    while ((ent = readdir(d)) != NULL) {
        if (ent->d_name[0] == '.') continue;
        snprintf(out_dir, 512, "%s/%s", snap_root, ent->d_name);
        snprintf(test_cfg, sizeof(test_cfg), "%s/config.json", out_dir);
        if (path_exists_file(test_cfg)) {
            found = true;
            break;
        }
    }
    closedir(d);
#endif
    return found;
}

static bool json_find_double(const char *s, const char *key, double *out) {
    char pat[128];
    snprintf(pat, sizeof(pat), "\"%s\"", key);
    const char *p = strstr(s, pat);
    if (!p) return false;
    p += strlen(pat);
    while (*p && *p != ':') p++;
    if (*p != ':') return false;
    p++;
    while (*p == ' ' || *p == '\t' || *p == '\r' || *p == '\n') p++;
    if (strncmp(p, "true", 4) == 0) { *out = 1.0; return true; }
    if (strncmp(p, "false", 5) == 0) { *out = 0.0; return true; }
    char *end = NULL;
    double v = strtod(p, &end);
    if (end == p || !(v >= 0 && v <= INT32_MAX)) return false;
    *out = v;
    return true;
}

/* Only metadata is kept in RAM. Check the byte ranges against the shard
 * once, before any GPU memory is allocated. */
static bool parse_shard_header(const char *j, size_t jlen, FILE *file, uint64_t payload,
                               qwen_weights_t *w) {
    size_t p = 0;
    while (p < jlen && j[p] != '{') p++;
    if (p < jlen) p++;

    size_t cap = w->n_tensors + 512;
    st_tensor_t *tensors = realloc(w->tensors, cap * sizeof(*tensors));
    if (!tensors) return false;
    w->tensors = tensors;

    while (p < jlen) {
        while (p < jlen && (j[p] == ' ' || j[p] == '\t' || j[p] == '\r' || j[p] == '\n' || j[p] == ',')) p++;
        if (p >= jlen || j[p] == '}') break;
        if (j[p] != '"') { p++; continue; }
        p++;
        size_t ks = p;
        while (p < jlen && j[p] != '"') p++;
        size_t klen = p - ks;
        if (p < jlen) p++;
        while (p < jlen && j[p] != '{') p++;
        if (p >= jlen) break;
        size_t os = p;
        int depth = 0;
        while (p < jlen) {
            if (j[p] == '{') depth++;
            else if (j[p] == '}') { if (--depth == 0) { p++; break; } }
            p++;
        }
        size_t olen = p - os;

        if (klen == 12 && memcmp(j + ks, "__metadata__", 12) == 0) continue;

        /* Copy object substring temporarily for simple parsing */
        char obj[512];
        size_t cpy = olen < sizeof(obj) - 1 ? olen : sizeof(obj) - 1;
        memcpy(obj, j + os, cpy);
        obj[cpy] = '\0';

        const char *op = strstr(obj, "\"data_offsets\"");
        if (!op || !(op = strchr(op, '['))) return false;
        char *end;
        uint64_t o0 = strtoull(++op, &end, 10);
        if (end == op) return false;
        op = end + strspn(end, " \r\n\t");
        if (*op++ != ',') return false;
        uint64_t o1 = strtoull(op, &end, 10);
        if (end == op || end[strspn(end, " \r\n\t")] != ']' || o0 > o1 || o1 > payload) return false;

        if (w->n_tensors >= cap) {
            cap *= 2;
            tensors = realloc(w->tensors, cap * sizeof(*tensors));
            if (!tensors) return false;
            w->tensors = tensors;
        }
        st_tensor_t *t = &w->tensors[w->n_tensors];
        t->name = malloc(klen + 1);
        if (!t->name) return false;
        memcpy(t->name, j + ks, klen);
        t->name[klen] = '\0';
        t->file = file;
        t->data_off = (int64_t)(8 + jlen + o0);
        t->nbytes = o1 - o0;
        w->n_tensors++;
    }
    return true;
}

static bool open_shard(const char *path, qwen_weights_t *w, int index) {
    FILE *file = w->shards[index] = kram_open_read(path);
    if (!file || kram_seek(file, 0, SEEK_END)) return false;
    int64_t size = kram_tell(file);
    uint8_t prefix[8];
    if (size < 16 || kram_seek(file, 0, SEEK_SET) ||
        fread(prefix, 1, sizeof(prefix), file) != sizeof(prefix)) return false;
    uint64_t len = rd_u64le(prefix);
    if (!len || len > 8u * 1024 * 1024 || len > (uint64_t)size - 8) return false;
    char *header = malloc((size_t)len);
    if (!header) return false;
    bool ok = fread(header, 1, (size_t)len, file) == len &&
              parse_shard_header(header, (size_t)len, file, (uint64_t)size - 8 - len, w);
    free(header);
    return ok;
}

bool qwen_weights_open(const char *snapshot_dir, qwen_weights_t *w) {
    memset(w, 0, sizeof(*w));
    snprintf(w->snapshot_dir, sizeof(w->snapshot_dir), "%s", snapshot_dir);

    /* 1. Load config.json */
    char cfg_path[600];
    snprintf(cfg_path, sizeof(cfg_path), "%s/config.json", snapshot_dir);
    kram_buf_t cb; buf_init(&cb);
    if (!kram_read_file(cfg_path, &cb)) { buf_free(&cb); return false; }
    buf_push(&cb, 0);
    const char *cs = (const char *)cb.data;

    double v = 0;
    if (json_find_double(cs, "hidden_size", &v))         w->cfg.hidden_size = (int)v;
    if (json_find_double(cs, "intermediate_size", &v))   w->cfg.intermediate_size = (int)v;
    if (json_find_double(cs, "num_hidden_layers", &v))   w->cfg.num_layers = (int)v;
    if (json_find_double(cs, "num_attention_heads", &v)) w->cfg.num_q_heads = (int)v;
    if (json_find_double(cs, "num_key_value_heads", &v)) w->cfg.num_kv_heads = (int)v;
    if (json_find_double(cs, "vocab_size", &v))          w->cfg.vocab_size = (int)v;
    if (json_find_double(cs, "bos_token_id", &v))        w->cfg.bos_token_id = (int)v;
    else w->cfg.bos_token_id = 151643;
    if (json_find_double(cs, "tie_word_embeddings", &v)) w->cfg.tie_word_embeddings = (v > 0.5) ? 1 : 0;
    else w->cfg.tie_word_embeddings = 1;
    if (json_find_double(cs, "rms_norm_eps", &v))        w->cfg.rms_norm_eps = (float)v;
    else w->cfg.rms_norm_eps = 1e-6f;
    if (json_find_double(cs, "rope_theta", &v))          w->cfg.rope_theta = (float)v;
    else w->cfg.rope_theta = 1000000.0f;
    buf_free(&cb);

    if (w->cfg.hidden_size <= 0 || w->cfg.hidden_size > INT32_MAX / 3 ||
        w->cfg.intermediate_size <= 0 || w->cfg.intermediate_size > INT32_MAX / 2 ||
        w->cfg.vocab_size <= 0 || w->cfg.num_layers <= 0 || w->cfg.num_q_heads <= 0 ||
        w->cfg.num_kv_heads <= 0 || w->cfg.num_q_heads % w->cfg.num_kv_heads ||
        w->cfg.hidden_size % w->cfg.num_q_heads) return false;
    w->cfg.head_dim = w->cfg.hidden_size / w->cfg.num_q_heads;
    if (w->cfg.head_dim > 128 || w->cfg.head_dim % 32) return false;

    /* 2. Open single `model.safetensors` OR enumerate all `model-*.safetensors` shards */
    char single_path[600];
    snprintf(single_path, sizeof(single_path), "%s/model.safetensors", snapshot_dir);
    if (path_exists_file(single_path)) {
        w->shards = calloc(1, sizeof(*w->shards));
        if (!w->shards) return false;
        w->n_shards = 1;
        if (!open_shard(single_path, w, 0)) {
            qwen_weights_close(w); return false;
        }
        return true;
    }

    /* Sharded model: scan `model-*.safetensors` */
    char shard_paths[32][600];
    int ns = 0;
#ifdef _WIN32
    char pat[600];
    snprintf(pat, sizeof(pat), "%s\\model-*.safetensors", snapshot_dir);
    WIN32_FIND_DATAA fd;
    HANDLE h = FindFirstFileA(pat, &fd);
    if (h == INVALID_HANDLE_VALUE) return false;
    do {
        if (ns < 32 && !(fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) {
            snprintf(shard_paths[ns++], 600, "%s/%s", snapshot_dir, fd.cFileName);
        }
    } while (FindNextFileA(h, &fd));
    FindClose(h);
#else
    DIR *d = opendir(snapshot_dir);
    if (!d) return false;
    struct dirent *ent;
    while ((ent = readdir(d)) != NULL) {
        size_t nl = strlen(ent->d_name);
        if (ns < 32 && nl > 18 && strncmp(ent->d_name, "model-", 6) == 0 &&
            strcmp(ent->d_name + nl - 12, ".safetensors") == 0) {
            snprintf(shard_paths[ns++], 600, "%s/%s", snapshot_dir, ent->d_name);
        }
    }
    closedir(d);
#endif
    if (ns == 0) return false;

    w->shards = calloc((size_t)ns, sizeof(*w->shards));
    if (!w->shards) return false;
    w->n_shards = ns;
    for (int i = 0; i < ns; i++) {
        if (!open_shard(shard_paths[i], w, i)) {
            qwen_weights_close(w); return false;
        }
    }
    return true;
}

void qwen_weights_close(qwen_weights_t *w) {
    if (!w) return;
    for (size_t i = 0; i < w->n_tensors; i++) free(w->tensors[i].name);
    free(w->tensors);
    for (int i = 0; i < w->n_shards; i++) {
        if (w->shards[i]) fclose(w->shards[i]);
    }
    free(w->shards);
    memset(w, 0, sizeof(*w));
}

const st_tensor_t *qwen_tensor(const qwen_weights_t *w, const char *name) {
    for (size_t i = 0; i < w->n_tensors; i++) {
        if (strcmp(w->tensors[i].name, name) == 0) return &w->tensors[i];
    }
    return NULL;
}
