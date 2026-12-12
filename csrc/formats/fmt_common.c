#include "kram.h"
#include "zlib.h"
#ifdef _WIN32
#include <windows.h>
#else
#include <dirent.h>
#include <sys/stat.h>
#include <unistd.h>
#endif
#include <time.h>
#include <errno.h>

/* ============================================================================
 * KRAM Multi-Archive Common Utilities, Huffman Builder & Unified Dispatcher
 * Supports: .kram / .krm (KRAM), .zip (ZIP/ZIP64), .rar (RAR5/RAR4), .arj (ARJ)
 * ============================================================================ */

const char *arc_fmt_name(kram_arc_fmt_t fmt) {
    switch (fmt) {
        case ARC_FMT_KRM: return "KRAM (.kram/.krm)";
        case ARC_FMT_ZIP: return "ZIP (.zip)";
        case ARC_FMT_RAR: return "RAR (.rar)";
        case ARC_FMT_ARJ: return "ARJ (.arj)";
        default:          return "AUTO";
    }
}

kram_arc_fmt_t arc_fmt_parse(const char *name) {
    if (!name || !name[0]) return ARC_FMT_AUTO;
    if (_stricmp(name, "krm") == 0 || _stricmp(name, "kram") == 0) return ARC_FMT_KRM;
    if (_stricmp(name, "zip") == 0) return ARC_FMT_ZIP;
    if (_stricmp(name, "rar") == 0 || _stricmp(name, "rar5") == 0) return ARC_FMT_RAR;
    if (_stricmp(name, "arj") == 0) return ARC_FMT_ARJ;
    return ARC_FMT_AUTO;
}

kram_arc_fmt_t arc_fmt_from_ext(const char *path) {
    const char *ext = kram_get_ext(path);
    if (_stricmp(ext, "zip") == 0 || _stricmp(ext, "docx") == 0 ||
        _stricmp(ext, "xlsx") == 0 || _stricmp(ext, "pptx") == 0 ||
        _stricmp(ext, "jar") == 0 || _stricmp(ext, "epub") == 0) return ARC_FMT_ZIP;
    if (_stricmp(ext, "rar") == 0) return ARC_FMT_RAR;
    if (_stricmp(ext, "arj") == 0) return ARC_FMT_ARJ;
    return ARC_FMT_KRM;
}

kram_arc_fmt_t arc_fmt_from_file(const char *path) {
    FILE *fp = kram_open_read(path);
    if (!fp) return ARC_FMT_AUTO;
    uint8_t hdr[64];
    size_t n = fread(hdr, 1, sizeof(hdr), fp);
    fclose(fp);

    if (n >= KRAM_MAGIC_LEN && memcmp(hdr, KRAM_MAGIC, KRAM_MAGIC_LEN) == 0) return ARC_FMT_KRM;
    if (n >= 7 && memcmp(hdr, "Rar!\x1A\x07", 6) == 0 && (hdr[6] == 0x00 || (n >= 8 && hdr[6] == 0x01 && hdr[7] == 0x00)))
        return ARC_FMT_RAR;
    if (n >= 4 && hdr[0] == 'P' && hdr[1] == 'K' &&
        ((hdr[2] == 0x03 && hdr[3] == 0x04) || (hdr[2] == 0x05 && hdr[3] == 0x06) || (hdr[2] == 0x07 && hdr[3] == 0x08)))
        return ARC_FMT_ZIP;
    if (n >= 4 && hdr[0] == 0x60 && hdr[1] == 0xEA) return ARC_FMT_ARJ;

    /* Fallback to extension if SFX/prefixed archive */
    return arc_fmt_from_ext(path);
}

uint32_t kram_crc32(const uint8_t *data, size_t len) {
    return kram_crc32_update(0, data, len);
}

uint32_t kram_crc32_update(uint32_t crc, const uint8_t *data, size_t len) {
    uLong c = (uLong)crc;
    while (len > 0) {
        uInt chunk = (len > 0x40000000u) ? 0x40000000u : (uInt)len;
        c = crc32(c, data, chunk);
        data += chunk;
        len -= chunk;
    }
    return (uint32_t)c;
}

/* ============================================================================
 * Shared Recursive Input Collector & Safe Extraction Path Builder
 * ============================================================================ */
#ifdef _WIN32
static uint32_t filetime_to_unix(const FILETIME *ft) {
    uint64_t t = ((uint64_t)ft->dwHighDateTime << 32) | ft->dwLowDateTime;
    if (t < 116444736000000000ULL) return 0;
    return (uint32_t)((t - 116444736000000000ULL) / 10000000ULL);
}

static uint32_t filetime_to_dos(const FILETIME *ft) {
    FILETIME lft;
    WORD fdate = 0, ftime = 0;
    if (FileTimeToLocalFileTime(ft, &lft) && FileTimeToDosDateTime(&lft, &fdate, &ftime)) {
        return ((uint32_t)fdate << 16) | (uint32_t)ftime;
    }
    return ((uint32_t)(((2026 - 1980) << 9) | (1 << 5) | 1) << 16);
}
#else
static uint32_t unix_to_dos(time_t t) {
    struct tm lt;
    if (localtime_r(&t, &lt) && lt.tm_year >= 80) {
        uint32_t yr = (uint32_t)(lt.tm_year - 80);
        uint32_t fdate = (yr << 9) | ((uint32_t)(lt.tm_mon + 1) << 5) | (uint32_t)lt.tm_mday;
        uint32_t ftime = ((uint32_t)lt.tm_hour << 11) | ((uint32_t)lt.tm_min << 5) | ((uint32_t)lt.tm_sec >> 1);
        return (fdate << 16) | ftime;
    }
    return ((uint32_t)(((2026 - 1980) << 9) | (1 << 5) | 1) << 16);
}
#endif

static bool in_list_push_ts(kram_in_list_t *fl, const char *rel, const char *full,
                            uint64_t size, uint32_t mtime_unix, uint32_t dos_time) {
    if (fl->count >= KRAM_MAX_FILES) return false;
    if (fl->count == fl->cap) {
        fl->cap = fl->cap ? fl->cap * 2 : 64;
        kram_in_file_t *items = (kram_in_file_t *)realloc(fl->items, fl->cap * sizeof(*items));
        if (!items) return false;
        fl->items = items;
    }
    kram_in_file_t *it = &fl->items[fl->count++];
    it->rel_path = _strdup(rel);
    it->full_path = _strdup(full);
    it->size = size;
    it->mtime_unix = mtime_unix;
    it->dos_time = dos_time;
    return it->rel_path && it->full_path;
}

static bool collect_item(const char *full, const char *rel, kram_in_list_t *fl, unsigned depth);

static bool collect_child(const char *dir, const char *rel, const char *name,
                          kram_in_list_t *fl, unsigned depth) {
    if (!strcmp(name, ".") || !strcmp(name, "..")) return true;
    size_t n = strlen(name), a = strlen(dir) + n + 2, b = strlen(rel) + n + 2;
    if (a > KRAM_PATH_CAP || b > KRAM_PATH_CAP) return false;
    char *path = (char *)malloc(a + b);
    if (!path) return false;
    snprintf(path, a, "%s/%s", dir, name);
    snprintf(path + a, b, "%s%s%s", rel, *rel ? "/" : "", name);
    bool ok = collect_item(path, path + a, fl, depth + 1);
    if (!ok) fprintf(stderr, "Cannot include input: %s\n", path);
    free(path);
    return ok;
}

/* Treat missing paths, directory read errors and links as failures. Never
 * archive a partial tree after an error or follow a junction into a loop. */
static bool collect_item(const char *full, const char *rel, kram_in_list_t *fl, unsigned depth) {
    if (depth > 100 || strlen(full) >= KRAM_PATH_CAP) return false;
    bool ok = true;
#ifdef _WIN32
    wchar_t path[1024];
    WIN32_FILE_ATTRIBUTE_DATA st;
    if (!kram_wpath(full, path, 1022) ||
        !GetFileAttributesExW(path, GetFileExInfoStandard, &st) ||
        (st.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT)) return false;
    if (!(st.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) {
        uint64_t size = ((uint64_t)st.nFileSizeHigh << 32) | st.nFileSizeLow;
        return in_list_push_ts(fl, *rel ? rel : kram_get_basename(full), full, size,
                               filetime_to_unix(&st.ftLastWriteTime), filetime_to_dos(&st.ftLastWriteTime));
    }
    wcscat(path, L"/*");
    WIN32_FIND_DATAW fd;
    HANDLE h = FindFirstFileW(path, &fd);
    if (h == INVALID_HANDLE_VALUE) return GetLastError() == ERROR_FILE_NOT_FOUND;
    do {
        char name[1024];
        if (!WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, fd.cFileName, -1,
                                 name, sizeof(name), NULL, NULL) ||
            !collect_child(full, rel, name, fl, depth)) { ok = false; break; }
    } while (FindNextFileW(h, &fd));
    if (GetLastError() != ERROR_NO_MORE_FILES) ok = false;
    FindClose(h);
#else
    struct stat st;
    if (lstat(full, &st)) return false;
    if (S_ISREG(st.st_mode))
        return in_list_push_ts(fl, *rel ? rel : kram_get_basename(full), full, (uint64_t)st.st_size,
                               (uint32_t)st.st_mtime, unix_to_dos(st.st_mtime));
    if (!S_ISDIR(st.st_mode)) return false;
    DIR *d = opendir(full);
    if (!d) return false;
    for (;;) {
        errno = 0;
        struct dirent *ent = readdir(d);
        if (!ent) { ok = errno == 0; break; }
        if (!collect_child(full, rel, ent->d_name, fl, depth)) { ok = false; break; }
    }
    closedir(d);
#endif
    return ok;
}

static int cmp_in_file(const void *a, const void *b) {
    const char *left = ((const kram_in_file_t *)a)->rel_path;
    const char *right = ((const kram_in_file_t *)b)->rel_path;
#ifdef _WIN32
    return _stricmp(left, right);
#else
    return strcmp(left, right);
#endif
}

bool kram_collect_inputs(const char *input_path, kram_in_list_t *out) {
    return kram_collect_inputs_multi(&input_path, 1, out);
}

bool kram_collect_inputs_multi(const char **input_paths, size_t n_paths, kram_in_list_t *out) {
    memset(out, 0, sizeof(*out));
    for (size_t i = 0; i < n_paths; i++) {
        const char *path = input_paths[i];
        if (!path || !*path) goto fail;
        const char *prefix = n_paths == 1 ? "" : kram_get_basename(path);
        size_t before = out->count;
        if (!collect_item(path, prefix, out, 0) || before == out->count) {
            fprintf(stderr, "Cannot include input or no files found: %s\n", path);
            goto fail;
        }
    }
    if (!out->count) goto fail;
    qsort(out->items, out->count, sizeof(kram_in_file_t), cmp_in_file);
    for (size_t i = 0; i < out->count; i++) {
        char check[KRAM_PATH_CAP];
        if (!kram_safe_out_path(".", out->items[i].rel_path, check, sizeof(check)) ||
            (i && !cmp_in_file(&out->items[i-1], &out->items[i]))) {
            fprintf(stderr, "Invalid or duplicate archive name: %s\n", out->items[i].rel_path);
            goto fail;
        }
    }
    return true;
fail:
    kram_in_list_free(out);
    return false;
}

void kram_in_list_free(kram_in_list_t *list) {
    if (!list) return;
    for (size_t i = 0; i < list->count; i++) {
        free(list->items[i].rel_path);
        free(list->items[i].full_path);
    }
    free(list->items);
    memset(list, 0, sizeof(*list));
}

bool kram_safe_out_path(const char *out_dir, const char *entry_name, char *dst, size_t dst_cap) {
    if (!out_dir || !*out_dir || !entry_name || !*entry_name) return false;
    const char *p = entry_name;
    while (*p) {
        size_t n = strcspn(p, "/\\");
        if (!n || (n == 2 && !memcmp(p, "..", 2)) || memchr(p, ':', n)) return false;
#ifdef _WIN32
        if ((p[n-1] == '.' || p[n-1] == ' ') && !(n == 1 && *p == '.')) return false;
#endif
        p += n;
        if (*p) p++;
    }
    int n = snprintf(dst, dst_cap, "%s/%s", out_dir, entry_name);
    if (n <= 0 || (size_t)n >= dst_cap) return false;
    for (char *s = dst; *s; s++) if (*s == '\\') *s = '/';
    return true;
}

/* ============================================================================
 * Shared Length-Limited Canonical MSB-First Huffman Builder & Fast Decoder
 * Guaranteed exact Kraft sum == 2^max_bits, lengths in [1..max_bits].
 * ============================================================================ */
typedef struct {
    uint64_t weight;
    int32_t  left;
    int32_t  right;
    int32_t  sym;
} huff_node_t;

static void compute_depths(const huff_node_t *nodes, int idx, int depth, uint8_t *lens) {
    if (nodes[idx].sym >= 0) {
        lens[nodes[idx].sym] = (uint8_t)(depth > 255 ? 255 : depth);
        return;
    }
    compute_depths(nodes, nodes[idx].left, depth + 1, lens);
    compute_depths(nodes, nodes[idx].right, depth + 1, lens);
}

void kram_huff_build_lengths(const uint32_t *freqs, size_t n, int max_bits, uint8_t *lens_out, bool force_two_syms) {
    memset(lens_out, 0, n);
    if (n == 0) return;

    size_t active[512];
    size_t k = 0;
    for (size_t i = 0; i < n && i < 512; i++) {
        if (freqs[i] > 0) active[k++] = i;
    }
    if (k == 0) {
        if (force_two_syms && n >= 2) {
            lens_out[0] = 1;
            lens_out[1] = 1;
        }
        return;
    }
    if (k == 1) {
        lens_out[active[0]] = 1;
        if (force_two_syms && n >= 2) {
            size_t other = (active[0] == 0) ? 1 : 0;
            lens_out[other] = 1;
        }
        return;
    }

    /* Build optimal Huffman tree using simple O(k^2) min-extraction (k <= 510 -> < 0.05 ms!) */
    huff_node_t nodes[1024];
    int pool[512];
    int pool_n = (int)k;
    for (size_t i = 0; i < k; i++) {
        nodes[i].weight = freqs[active[i]];
        nodes[i].left = nodes[i].right = -1;
        nodes[i].sym = (int32_t)active[i];
        pool[i] = (int)i;
    }
    int next_node = (int)k;
    while (pool_n > 1) {
        /* Find 2 smallest weight nodes in pool */
        int i1 = 0, i2 = 1;
        if (nodes[pool[i2]].weight < nodes[pool[i1]].weight) { int t = i1; i1 = i2; i2 = t; }
        for (int i = 2; i < pool_n; i++) {
            uint64_t w = nodes[pool[i]].weight;
            if (w < nodes[pool[i1]].weight) { i2 = i1; i1 = i; }
            else if (w < nodes[pool[i2]].weight) { i2 = i; }
        }
        int n1 = pool[i1], n2 = pool[i2];
        int parent = next_node++;
        nodes[parent].weight = nodes[n1].weight + nodes[n2].weight;
        nodes[parent].left = n1;
        nodes[parent].right = n2;
        nodes[parent].sym = -1;
        /* Replace i1 with parent, remove i2 */
        pool[i1] = parent;
        pool[i2] = pool[--pool_n];
    }
    compute_depths(nodes, pool[0], 0, lens_out);

    /* Enforce max_bits while maintaining exact Kraft sum == (1ULL << max_bits) */
    bool overflow = false;
    for (size_t i = 0; i < k; i++) {
        if (lens_out[active[i]] > max_bits) {
            lens_out[active[i]] = (uint8_t)max_bits;
            overflow = true;
        }
    }
    if (!overflow) return;

    uint64_t target = 1ULL << max_bits;
    uint64_t kraft = 0;
    for (size_t i = 0; i < k; i++) kraft += 1ULL << (max_bits - lens_out[active[i]]);

    /* Step B: reduce kraft <= target by incrementing deepest < max_bits (tiebreak: lowest freq) */
    while (kraft > target) {
        int best = -1;
        for (size_t i = 0; i < k; i++) {
            size_t s = active[i];
            if (lens_out[s] < max_bits) {
                if (best < 0 || lens_out[s] > lens_out[best] ||
                    (lens_out[s] == lens_out[best] && freqs[s] < freqs[best])) {
                    best = (int)s;
                }
            }
        }
        if (best < 0) break;
        lens_out[best]++;
        kraft -= 1ULL << (max_bits - lens_out[best]);
    }

    /* Step C: fill slack up to exact target by decrementing highest-freq eligible symbol */
    while (kraft < target) {
        uint64_t rem = target - kraft;
        int best = -1;
        for (size_t i = 0; i < k; i++) {
            size_t s = active[i];
            if (lens_out[s] > 1) {
                uint64_t add = 1ULL << (max_bits - lens_out[s]);
                if (add <= rem) {
                    if (best < 0 || freqs[s] > freqs[best] ||
                        (freqs[s] == freqs[best] && lens_out[s] > lens_out[best])) {
                        best = (int)s;
                    }
                }
            }
        }
        if (best < 0) break;
        kraft += 1ULL << (max_bits - lens_out[best]);
        lens_out[best]--;
    }
}

void kram_huff_build_codes(const uint8_t *lens, size_t n, int max_bits, uint32_t *codes_out) {
    uint32_t bl_count[18] = {0};
    for (size_t i = 0; i < n; i++) {
        codes_out[i] = 0;
        if (lens[i] > 0 && lens[i] <= max_bits) bl_count[lens[i]]++;
    }
    uint32_t next_code[18] = {0};
    uint32_t code = 0;
    for (int b = 1; b <= max_bits; b++) {
        code = (code + bl_count[b - 1]) << 1;
        next_code[b] = code;
    }
    for (size_t i = 0; i < n; i++) {
        if (lens[i] > 0 && lens[i] <= max_bits) {
            codes_out[i] = next_code[lens[i]]++;
        }
    }
}

bool kram_huff_dec_init(kram_huff_dec_t *d, const uint8_t *lens, size_t n, int max_bits) {
    memset(d, 0, sizeof(*d));
    if (n > 512 || max_bits > 16) return false;
    uint32_t bl_count[18] = {0};
    int nonzero = 0;
    uint16_t last_sym = 0;
    for (size_t i = 0; i < n; i++) {
        if (lens[i] > max_bits) return false;
        if (lens[i] > 0) {
            bl_count[lens[i]]++;
            nonzero++;
            last_sym = (uint16_t)i;
            if (lens[i] > d->max_len) d->max_len = lens[i];
        }
    }
    if (nonzero == 0) {
        d->is_single = true;
        d->single_sym = 0;
        return true;
    }
    if (nonzero == 1) {
        d->is_single = true;
        d->single_sym = last_sym;
        /* Also populate normal tables in case 1-bit code 0 is read */
    }

    uint32_t next_code[18] = {0};
    uint32_t code = 0;
    uint16_t off = 0;
    for (int b = 1; b <= max_bits; b++) {
        code = (code + bl_count[b - 1]) << 1;
        next_code[b] = code;
        d->first_code[b] = (int32_t)code;
        d->max_code[b]   = (int32_t)(code + bl_count[b]);
        d->sym_off[b]    = off;
        off = (uint16_t)(off + bl_count[b]);
        if (bl_count[b] > 0 && d->max_code[b] > (1 << b)) return false;
    }

    uint16_t cur_off[18];
    memcpy(cur_off, d->sym_off, sizeof(cur_off));
    for (size_t i = 0; i < n; i++) {
        int l = lens[i];
        if (l == 0) continue;
        uint32_t c = next_code[l]++;
        d->syms[cur_off[l]++] = (uint16_t)i;
        if (l <= 12) {
            uint32_t shift = 12 - l;
            uint32_t start = c << shift;
            uint32_t cnt = 1U << shift;
            uint16_t entry = (uint16_t)((i << 5) | l);
            for (uint32_t k = 0; k < cnt; k++) {
                d->fast[start + k] = entry;
            }
        }
    }
    return true;
}

/* ============================================================================
 * Unified Multi-Format Dispatcher (pack, unpack, verify, info, convert)
 * ============================================================================ */
bool kram_arc_pack(const char *input_path, const char *output_path, kram_arc_fmt_t fmt,
                   kram_mode_t mode, const kram_neural_opts_t *nopts, kram_pack_stats_t *stats, bool quiet) {
    if (fmt == ARC_FMT_AUTO) fmt = arc_fmt_from_ext(output_path);
    kram_progress_report(0.0, "Scanning files...");
    switch (fmt) {
        case ARC_FMT_KRM: return kram_pack(input_path, output_path, mode, nopts, stats, quiet);
        case ARC_FMT_ZIP: return zip_arc_pack(input_path, output_path, mode, stats, quiet);
        case ARC_FMT_RAR: return rar_arc_pack(input_path, output_path, mode, stats, quiet);
        case ARC_FMT_ARJ: return arj_arc_pack(input_path, output_path, mode, stats, quiet);
        default:          return kram_pack(input_path, output_path, mode, nopts, stats, quiet);
    }
}

bool kram_arc_unpack(const char *archive_path, const char *output_dir_or_null,
                     kram_unpack_stats_t *stats, bool quiet) {
    if (stats) memset(stats, 0, sizeof(*stats));
    kram_arc_fmt_t fmt = arc_fmt_from_file(archive_path);
    switch (fmt) {
        case ARC_FMT_KRM: return kram_unpack(archive_path, output_dir_or_null, stats, quiet);
        case ARC_FMT_ZIP: return zip_arc_unpack(archive_path, output_dir_or_null, stats, quiet);
        case ARC_FMT_RAR: return rar_arc_unpack(archive_path, output_dir_or_null, stats, quiet);
        case ARC_FMT_ARJ: return arj_arc_unpack(archive_path, output_dir_or_null, stats, quiet);
        default:
            fprintf(stderr, "Error: unrecognized archive format: %s\n", archive_path);
            return false;
    }
}

bool kram_arc_info(const char *archive_path) {
    kram_arc_fmt_t fmt = arc_fmt_from_file(archive_path);
    switch (fmt) {
        case ARC_FMT_KRM: return kram_info(archive_path);
        case ARC_FMT_ZIP: return zip_arc_info(archive_path);
        case ARC_FMT_RAR: return rar_arc_info(archive_path);
        case ARC_FMT_ARJ: return arj_arc_info(archive_path);
        default:
            fprintf(stderr, "Error: unrecognized archive format: %s\n", archive_path);
            return false;
    }
}

void kram_arc_listing_free(kram_arc_listing_t *lst) {
    if (!lst) return;
    for (size_t i = 0; i < lst->n_entries; i++) free(lst->entries[i].path);
    free(lst->entries);
    free(lst->buckets);
    memset(lst, 0, sizeof(*lst));
}

bool kram_arc_list(const char *archive_path, kram_arc_listing_t *out) {
    memset(out, 0, sizeof(*out));
    kram_arc_fmt_t fmt = arc_fmt_from_file(archive_path);
    switch (fmt) {
        case ARC_FMT_KRM: return kram_list_krm(archive_path, out);
        case ARC_FMT_ZIP: return zip_arc_list(archive_path, out);
        case ARC_FMT_RAR: return rar_arc_list(archive_path, out);
        case ARC_FMT_ARJ: return arj_arc_list(archive_path, out);
        default: return false;
    }
}

bool kram_arc_extract_one(const char *archive_path, const char *entry_path, kram_buf_t *out) {
    buf_init(out);
    kram_arc_fmt_t fmt = arc_fmt_from_file(archive_path);
    switch (fmt) {
        case ARC_FMT_KRM: return kram_extract_one_krm(archive_path, entry_path, out);
        case ARC_FMT_ZIP: return zip_arc_extract_one(archive_path, entry_path, out);
        case ARC_FMT_RAR: return rar_arc_extract_one(archive_path, entry_path, out);
        case ARC_FMT_ARJ: return arj_arc_extract_one(archive_path, entry_path, out);
        default: return false;
    }
}

bool kram_arc_pack_multi(const char **input_paths, size_t n_paths, const char *output_path,
                         kram_arc_fmt_t fmt, kram_mode_t mode, const kram_neural_opts_t *nopts,
                         kram_pack_stats_t *stats, bool quiet) {
    if (fmt == ARC_FMT_AUTO) fmt = arc_fmt_from_ext(output_path);
    kram_progress_report(0.0, "Scanning files...");
    kram_in_list_t fl;
    if (!kram_collect_inputs_multi(input_paths, n_paths, &fl)) return false;
    bool ok = false;
    switch (fmt) {
        case ARC_FMT_KRM: ok = kram_pack_list(&fl, output_path, mode, nopts, stats, quiet); break;
        case ARC_FMT_ZIP: ok = zip_arc_pack_list(&fl, output_path, mode, stats, quiet); break;
        case ARC_FMT_RAR: ok = rar_arc_pack_list(&fl, output_path, mode, stats, quiet); break;
        case ARC_FMT_ARJ: ok = arj_arc_pack_list(&fl, output_path, mode, stats, quiet); break;
        default:          ok = kram_pack_list(&fl, output_path, mode, nopts, stats, quiet); break;
    }
    kram_in_list_free(&fl);
    return ok;
}

#ifdef _WIN32
static bool remove_temp_tree(wchar_t *path, size_t len, size_t cap) {
    if (len + 3 > cap) return false;
    wcscpy(path + len, L"\\*");
    WIN32_FIND_DATAW fd;
    HANDLE h = FindFirstFileW(path, &fd);
    bool ok = true;
    if (h != INVALID_HANDLE_VALUE) {
        do {
            if (!wcscmp(fd.cFileName, L".") || !wcscmp(fd.cFileName, L"..")) continue;
            size_t n = wcslen(fd.cFileName);
            if (len + n + 2 > cap) { ok = false; continue; }
            wcscpy(path + len + 1, fd.cFileName);
            if (!(fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) {
                if (!DeleteFileW(path)) ok = false;
            } else if (fd.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) {
                if (!RemoveDirectoryW(path)) ok = false;
            } else if (!remove_temp_tree(path, len + n + 1, cap)) ok = false;
        } while (FindNextFileW(h, &fd));
        FindClose(h);
    }
    path[len] = 0;
    return RemoveDirectoryW(path) && ok;
}

static bool remove_dir_rec(const char *dir) {
    wchar_t path[KRAM_PATH_CAP];
    return kram_wpath(dir, path, KRAM_PATH_CAP) && remove_temp_tree(path, wcslen(path), KRAM_PATH_CAP);
}
#else
static bool remove_dir_rec(const char *dir) {
    DIR *d = opendir(dir);
    if (d) {
        struct dirent *ent;
        while ((ent = readdir(d)) != NULL) {
            if (strcmp(ent->d_name, ".") == 0 || strcmp(ent->d_name, "..") == 0) continue;
            char sub[KRAM_PATH_CAP];
            if ((size_t)snprintf(sub, sizeof(sub), "%s/%s", dir, ent->d_name) >= sizeof(sub)) continue;
            struct stat st;
            if (lstat(sub, &st) == 0 && S_ISDIR(st.st_mode)) remove_dir_rec(sub);
            else unlink(sub);
        }
        closedir(d);
    }
    return rmdir(dir) == 0;
}
#endif

bool kram_arc_convert(const char *in_archive, const char *out_archive, kram_arc_fmt_t out_fmt,
                      kram_mode_t mode, const kram_neural_opts_t *nopts) {
    char tmp_dir[KRAM_PATH_CAP];
#ifdef _WIN32
    wchar_t dir[KRAM_PATH_CAP];
    char tmp_base[KRAM_PATH_CAP];
    DWORD n = GetTempPathW(KRAM_PATH_CAP, dir);
    if (!n || n >= KRAM_PATH_CAP ||
        !WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, dir, -1, tmp_base, sizeof(tmp_base), NULL, NULL))
        return false;
    int used = snprintf(tmp_dir, sizeof(tmp_dir), "%skram_conv_%lu_%llu",
             tmp_base, (unsigned long)GetCurrentProcessId(), (unsigned long long)GetTickCount64());
#else
    const char *tmp_base = getenv("TMPDIR");
    if (!tmp_base || !tmp_base[0]) tmp_base = "/tmp";
    int used = snprintf(tmp_dir, sizeof(tmp_dir), "%s/kram_conv_%lu_%llu",
             tmp_base, (unsigned long)getpid(), (unsigned long long)(kram_now_sec() * 1000000.0));
#endif
    if (used < 0 || (size_t)used >= sizeof(tmp_dir)) return false;
#ifdef _WIN32
    if (!kram_wpath(tmp_dir, dir, KRAM_PATH_CAP) || !CreateDirectoryW(dir, NULL)) {
#else
    if (mkdir(tmp_dir, 0700) != 0) {
#endif
        fprintf(stderr, "Error: failed to create temp directory: %s\n", tmp_dir);
        return false;
    }

    kram_arc_fmt_t in_fmt = arc_fmt_from_file(in_archive);
    if (out_fmt == ARC_FMT_AUTO) out_fmt = arc_fmt_from_ext(out_archive);
    printf("Converting %s [%s] -> %s [%s]...\n",
           in_archive, arc_fmt_name(in_fmt), out_archive, arc_fmt_name(out_fmt));

    bool ok = kram_arc_unpack(in_archive, tmp_dir, NULL, false);
    if (ok) {
        ok = kram_arc_pack(tmp_dir, out_archive, out_fmt, mode, nopts, NULL, false);
    }
    if (!remove_dir_rec(tmp_dir)) fprintf(stderr, "Could not fully clean temporary directory: %s\n", tmp_dir);
    return ok;
}
