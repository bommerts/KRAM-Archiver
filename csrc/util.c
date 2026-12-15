#ifndef _CRT_SECURE_NO_WARNINGS
#define _CRT_SECURE_NO_WARNINGS
#endif
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#else
#include <sys/stat.h>
#include <sys/types.h>
#include <errno.h>
#include <pthread.h>
#include <time.h>
#include <unistd.h>
#endif
#include "kram.h"
#include "blake3.h"
#include <errno.h>

/* ============================================================================
 * Dynamic Byte Buffer
 * ============================================================================ */
void buf_init(kram_buf_t *b) {
    b->data = NULL;
    b->len = 0;
    b->cap = 0;
}

void buf_init_cap(kram_buf_t *b, size_t cap) {
    b->len = 0;
    b->cap = cap;
    b->data = cap ? (uint8_t *)malloc(cap) : NULL;
    if (cap && !b->data) { fprintf(stderr, "OOM allocating %zu bytes\n", cap); exit(1); }
}

void buf_free(kram_buf_t *b) {
    free(b->data);
    b->data = NULL;
    b->len = 0;
    b->cap = 0;
}

void buf_reserve(kram_buf_t *b, size_t extra) {
    if (extra > SIZE_MAX - b->len) { fprintf(stderr, "Buffer size overflow\n"); exit(1); }
    size_t need = b->len + extra;
    if (need <= b->cap) return;
    size_t ncap = b->cap ? b->cap : 256;
    while (ncap < need) ncap = ncap > SIZE_MAX / 2 ? need : ncap * 2;
    uint8_t *p = (uint8_t *)realloc(b->data, ncap);
    if (!p) { fprintf(stderr, "OOM reallocating %zu bytes\n", ncap); exit(1); }
    b->data = p;
    b->cap = ncap;
}

void buf_push(kram_buf_t *b, uint8_t v) {
    if (b->len == b->cap) buf_reserve(b, 1);
    b->data[b->len++] = v;
}

void buf_append(kram_buf_t *b, const void *src, size_t n) {
    if (!n) return;
    buf_reserve(b, n);
    memcpy(b->data + b->len, src, n);
    b->len += n;
}

void buf_append_u16le(kram_buf_t *b, uint16_t v) {
    uint8_t t[2] = { (uint8_t)(v & 0xFF), (uint8_t)(v >> 8) };
    buf_append(b, t, 2);
}

void buf_append_u32le(kram_buf_t *b, uint32_t v) {
    uint8_t t[4] = { (uint8_t)v, (uint8_t)(v >> 8), (uint8_t)(v >> 16), (uint8_t)(v >> 24) };
    buf_append(b, t, 4);
}

void buf_append_u64le(kram_buf_t *b, uint64_t v) {
    uint8_t t[8];
    for (int i = 0; i < 8; i++) t[i] = (uint8_t)(v >> (i * 8));
    buf_append(b, t, 8);
}

void buf_write_uvarint(kram_buf_t *b, uint64_t v) {
    buf_reserve(b, 10);
    while (v >= 0x80) {
        b->data[b->len++] = (uint8_t)((v & 0x7F) | 0x80);
        v >>= 7;
    }
    b->data[b->len++] = (uint8_t)v;
}

void buf_write_ivarint(kram_buf_t *b, int64_t v) {
    buf_write_uvarint(b, zigzag_enc(v));
}

bool buf_read_uvarint(const uint8_t *data, size_t len, size_t *pos, uint64_t *out) {
    uint64_t val = 0;
    unsigned shift = 0;
    while (*pos < len) {
        uint8_t byte = data[(*pos)++];
        if (shift == 63 && byte > 1) return false;
        val |= ((uint64_t)(byte & 0x7F)) << shift;
        if ((byte & 0x80) == 0) {
            *out = val;
            return true;
        }
        shift += 7;
        if (shift >= 64) return false;
    }
    return false;
}

bool buf_read_ivarint(const uint8_t *data, size_t len, size_t *pos, int64_t *out) {
    uint64_t u = 0;
    if (!buf_read_uvarint(data, len, pos, &u)) return false;
    *out = zigzag_dec(u);
    return true;
}

/* ============================================================================
 * Enum Names
 * ============================================================================ */
const char *sclass_name(kram_sclass_t c) {
    static const char *names[SCLASS_COUNT] = {
        "TextProse", "SourceCode", "XmlMarkup", "StructuredText",
        "ColumnNumeric", "ColumnSmallIds", "ColumnBinary", "PixelResiduals",
        "AudioResiduals", "FloatPlanes", "ExecutableCode", "ExecutableData",
        "PreflateCorr", "Skeleton", "JpegCoded", "RawBinary"
    };
    return ((unsigned)c < SCLASS_COUNT) ? names[c] : "Unknown";
}

const char *tx_kind_name(kram_tx_kind_t k) {
    static const char *names[TX_COUNT] = {
        "Raw", "ZipDeflate", "GzipDeflate", "PdfFlate", "PngPixels",
        "JpegDct", "JsonCol", "CsvCol", "LogTemplate", "XmlSplit",
        "WavPcm", "BmpPixels", "FloatShuf", "PeX64", "DeltaRef"
    };
    return ((unsigned)k < TX_COUNT) ? names[k] : "Unknown";
}

const char *codec_name(kram_codec_t c) {
    switch (c) {
        case CODEC_STORE:      return "Store";
        case CODEC_ZSTD:       return "Zstd";
        case CODEC_LZMA2:      return "Lzma2";
        case CODEC_RANS_O0:    return "rANS-O0";
        case CODEC_RANS_O1:    return "rANS-O1";
        case CODEC_NEURAL_GPU: return "NeuralGPU";
        default:               return "Unknown";
    }
}

/* ============================================================================
 * Timing, Hashing, File I/O
 * ============================================================================ */
double kram_now_sec(void) {
#ifdef _WIN32
    LARGE_INTEGER freq, now;
    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&now);
    return (double)now.QuadPart / (double)freq.QuadPart;
#else
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
#endif
}

void kram_blake3(const uint8_t *data, size_t len, uint8_t out[32]) {
    blake3_hasher h;
    blake3_hasher_init(&h);
    if (len > 0) blake3_hasher_update(&h, data, len);
    blake3_hasher_finalize(&h, out, 32);
}

#ifdef _WIN32
bool kram_wpath(const char *path, wchar_t *wide, size_t cap) {
    return MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, wide, (int)cap) > 0;
}
#endif

FILE *kram_open_read(const char *path) {
#ifdef _WIN32
    wchar_t wide[KRAM_PATH_CAP];
    return kram_wpath(path, wide, KRAM_PATH_CAP) ? _wfopen(wide, L"rb") : NULL;
#else
    return fopen(path, "rb");
#endif
}

bool kram_read_file(const char *path, kram_buf_t *out) {
    buf_init(out);
    FILE *f = kram_open_read(path);
    if (!f) return false;
    int64_t sz = kram_seek(f, 0, SEEK_END) ? -1 : kram_tell(f);
    if (sz < 0 || (uint64_t)sz > SIZE_MAX || kram_seek(f, 0, SEEK_SET)) {
        fclose(f);
        return false;
    }
    out->data = sz ? (uint8_t *)malloc((size_t)sz) : NULL;
    if (sz && !out->data) { fclose(f); return false; }
    out->cap = (size_t)sz;
    if (sz > 0) {
        size_t rd = fread(out->data, 1, (size_t)sz, f);
        if (rd != (size_t)sz) { fclose(f); buf_free(out); return false; }
        out->len = (size_t)sz;
    }
    fclose(f);
    return true;
}

bool kram_mkdir(const char *path) {
    if (!path || !path[0]) return false;
#ifdef _WIN32
    wchar_t wide[KRAM_PATH_CAP];
    if (!kram_wpath(path, wide, KRAM_PATH_CAP)) return false;
    DWORD attr = GetFileAttributesW(wide);
    if (attr == INVALID_FILE_ATTRIBUTES) {
        if (CreateDirectoryW(wide, NULL)) return true;
        if (GetLastError() != ERROR_ALREADY_EXISTS) return false;
        attr = GetFileAttributesW(wide);
    }
    return attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_DIRECTORY) &&
           !(attr & FILE_ATTRIBUTE_REPARSE_POINT);
#else
    struct stat st;
    if (lstat(path, &st) == 0) return S_ISDIR(st.st_mode);
    if (errno != ENOENT) return false;
    if (mkdir(path, 0755) == 0) return true;
    return errno == EEXIST && lstat(path, &st) == 0 && S_ISDIR(st.st_mode);
#endif
}

bool kram_mkdirs_for_file(const char *filepath) {
    char tmp[KRAM_PATH_CAP];
    size_t n = strlen(filepath);
    if (!n || n >= sizeof(tmp)) return false;
    memcpy(tmp, filepath, n + 1);
    size_t start = 1;
#ifdef _WIN32
    for (size_t i = 0; i < n; i++) if (tmp[i] == '\\') tmp[i] = '/';
    if (tmp[0] == '/' && tmp[1] == '/') {
        char *server = strchr(tmp + 2, '/');
        if (!server) return false;
        start = (size_t)(server - tmp) + 1;
    } else if (tmp[1] == ':') start = 3;
#endif
    for (size_t i = start; i < n; i++) {
        if (tmp[i] != '/' || tmp[i-1] == '/') continue;
        tmp[i] = '\0';
        if (!kram_mkdir(tmp)) return false;
        tmp[i] = '/';
    }
    return true;
}

/* Create a private sibling. Only the final, no-replace operation makes it visible
 * under the chosen name, even when another process creates that name meanwhile. */
bool kram_output_open(kram_output_t *out, const char *path) {
    memset(out, 0, sizeof(*out));
    if (!kram_mkdirs_for_file(path)) return false;
    out->path = path;
    size_t prefix = (size_t)(kram_get_basename(path) - path);
#ifdef _WIN32
    wchar_t wide[KRAM_PATH_CAP];
    if (!kram_wpath(path, wide, KRAM_PATH_CAP)) return false;
    if (GetFileAttributesW(wide) != INVALID_FILE_ATTRIBUTES) goto exists;
    static volatile LONG seq;
    for (int i = 0; i < 64; i++) {
        int n = snprintf(out->temp, sizeof(out->temp), "%.*s.kram-%lx-%lx.tmp",
                         (int)prefix, path, GetCurrentProcessId(), (DWORD)InterlockedIncrement(&seq));
        if (n < 0 || (size_t)n >= sizeof(out->temp) ||
            !kram_wpath(out->temp, wide, KRAM_PATH_CAP)) return false;
        out->fp = _wfopen(wide, L"w+bx");
        if (out->fp) return true;
        if (errno != EEXIST) break;
    }
#else
    struct stat st;
    if (!lstat(path, &st)) goto exists;
    int n = snprintf(out->temp, sizeof(out->temp), "%.*s.kram-XXXXXX", (int)prefix, path);
    if (n < 0 || (size_t)n >= sizeof(out->temp)) return false;
    int fd = mkstemp(out->temp);
    if (fd >= 0) {
        out->fp = fdopen(fd, "w+b");
        if (out->fp) return true;
        close(fd);
        unlink(out->temp);
    }
#endif
    return false;
exists:
    fprintf(stderr, "Destination already exists, choose another path: %s\n", path);
    return false;
}

void kram_output_abort(kram_output_t *out) {
    if (out->fp) fclose(out->fp);
#ifdef _WIN32
    wchar_t wide[KRAM_PATH_CAP];
    if (kram_wpath(out->temp, wide, KRAM_PATH_CAP)) DeleteFileW(wide);
#else
    unlink(out->temp);
#endif
    memset(out, 0, sizeof(*out));
}

bool kram_output_finish_checked(kram_output_t *out, kram_check_fn check, void *ctx) {
    bool ok = !ferror(out->fp);
    if (fclose(out->fp)) ok = false;
    out->fp = NULL;
    if (ok && check) {
        kram_progress_report(0.98, "Verifying archive...");
        ok = check(out->temp, ctx);
    }
#ifdef _WIN32
    wchar_t temp[KRAM_PATH_CAP], dest[KRAM_PATH_CAP];
    ok = ok && kram_wpath(out->temp, temp, KRAM_PATH_CAP) &&
         kram_wpath(out->path, dest, KRAM_PATH_CAP) &&
         MoveFileExW(temp, dest, MOVEFILE_WRITE_THROUGH);
    if (!ok) kram_output_abort(out);
#else
    ok = ok && link(out->temp, out->path) == 0;
    unlink(out->temp);
#endif
    return ok;
}

typedef struct {
    size_t files;
    uint64_t bytes;
} output_expected_t;

static bool check_archive(const char *path, void *ctx) {
    const output_expected_t *expected = ctx;
    kram_unpack_stats_t stats = {0};
    bool ok = kram_arc_unpack(path, NULL, &stats, true) &&
              stats.file_count == expected->files && stats.verified_ok == expected->files &&
              stats.total_raw_bytes == expected->bytes;
    if (!ok) fprintf(stderr, "Archive verification failed. Output discarded.\n");
    return ok;
}

bool kram_output_finish(kram_output_t *out, size_t expected_files, uint64_t expected_bytes) {
    output_expected_t expected = { expected_files, expected_bytes };
    return kram_output_finish_checked(out, expected_files ? check_archive : NULL, &expected);
}

bool kram_write_file(const char *path, const uint8_t *data, size_t len) {
    kram_output_t out;
    if (!kram_output_open(&out, path)) return false;
    if (len && fwrite(data, 1, len, out.fp) != len) { kram_output_abort(&out); return false; }
    return kram_output_finish(&out, 0, 0);
}

int kram_cpu_count(void) {
#ifdef _WIN32
    SYSTEM_INFO si;
    GetSystemInfo(&si);
    int n = (int)si.dwNumberOfProcessors;
    return n > 0 ? n : 4;
#else
    long n = sysconf(_SC_NPROCESSORS_ONLN);
    return n > 0 ? (int)n : 4;
#endif
}

unsigned kram_work_mib(unsigned cap_mib) {
    /* Sample at the start of each phase. Leave room for other programs,
     * the filesystem cache, and any one entry larger than the target. */
    uint64_t available = 0;
#ifdef _WIN32
    MEMORYSTATUSEX mem = { sizeof(mem) };
    if (GlobalMemoryStatusEx(&mem)) {
        available = mem.ullAvailPhys;
        if (mem.ullAvailPageFile < available) available = mem.ullAvailPageFile;
    }
#elif defined(_SC_AVPHYS_PAGES)
    long pages = sysconf(_SC_AVPHYS_PAGES), size = sysconf(_SC_PAGESIZE);
    if (pages > 0 && size > 0) available = (uint64_t)pages * (uint64_t)size;
#endif
    /* Use one eighth of available RAM, with a small fallback if the
     * estimate is unavailable. A phase can request a lower limit. */
    uint64_t share = available / (8u * 1024 * 1024);
    if (share < 32) share = 32;
    return share > cap_mib ? cap_mib : (unsigned)share;
}

/* ============================================================================
 * Cross-Platform Lightweight Work-Stealing Parallel-For
 * ============================================================================ */
#ifdef _WIN32
typedef struct {
    volatile LONG next_idx;
    size_t count;
    kram_par_fn fn;
    void *ctx;
} par_job_t;

static DWORD WINAPI par_worker(LPVOID arg) {
    par_job_t *j = (par_job_t *)arg;
    for (;;) {
        LONG idx = InterlockedIncrement(&j->next_idx) - 1;
        if ((size_t)idx >= j->count) break;
        j->fn((size_t)idx, j->ctx);
    }
    return 0;
}
#else
typedef struct {
    size_t next_idx;
    size_t count;
    kram_par_fn fn;
    void *ctx;
} par_job_t;

static void *par_worker(void *arg) {
    par_job_t *j = (par_job_t *)arg;
    for (;;) {
        size_t idx = __atomic_fetch_add(&j->next_idx, 1, __ATOMIC_RELAXED);
        if (idx >= j->count) break;
        j->fn(idx, j->ctx);
    }
    return NULL;
}
#endif

void kram_parallel_for(size_t count, int max_threads, kram_par_fn fn, void *ctx) {
    if (count == 0) return;
    if (count == 1 || max_threads <= 1) {
        for (size_t i = 0; i < count; i++) fn(i, ctx);
        return;
    }
    int nthreads = kram_cpu_count();
    if (max_threads > 0 && max_threads < nthreads) nthreads = max_threads;
    if ((size_t)nthreads > count) nthreads = (int)count;
    if (nthreads > 32) nthreads = 32;

    par_job_t job;
    job.next_idx = 0;
    job.count = count;
    job.fn = fn;
    job.ctx = ctx;

#ifdef _WIN32
    HANDLE handles[32];
    int spawned = 0;
    for (int t = 0; t < nthreads - 1; t++) {
        HANDLE h = CreateThread(NULL, 0, par_worker, &job, 0, NULL);
        if (h) handles[spawned++] = h;
    }
    /* Main thread participates */
    par_worker(&job);
    if (spawned > 0) {
        WaitForMultipleObjects((DWORD)spawned, handles, TRUE, INFINITE);
        for (int t = 0; t < spawned; t++) CloseHandle(handles[t]);
    }
#else
    pthread_t threads[32];
    int spawned = 0;
    for (int t = 0; t < nthreads - 1; t++) {
        if (pthread_create(&threads[spawned], NULL, par_worker, &job) == 0) {
            spawned++;
        }
    }
    /* Main thread participates */
    par_worker(&job);
    for (int t = 0; t < spawned; t++) {
        pthread_join(threads[t], NULL);
    }
#endif
}

/* ============================================================================
 * Thread-Safe Real-Time Progress Reporting
 * ============================================================================ */
static kram_progress_fn s_prog_fn  = NULL;
static void            *s_prog_ctx = NULL;

void kram_progress_set(kram_progress_fn fn, void *ctx) {
    s_prog_ctx = ctx;
    s_prog_fn  = fn;
}

bool kram_progress_active(void) {
    return s_prog_fn != NULL;
}

void kram_progress_report(double fraction, const char *stage) {
    kram_progress_fn fn = s_prog_fn;
    void *ctx = s_prog_ctx;
    if (!fn) return;
    if (fraction < 0.0) fraction = 0.0;
    if (fraction > 1.0) fraction = 1.0;
    fn(fraction, stage, ctx);
}

void kram_prog_span_init(kram_prog_span_t *sp, double base_frac, double span_frac,
                         uint64_t total_units, const char *stage) {
    if (!sp) return;
    sp->base_frac   = base_frac;
    sp->span_frac   = span_frac;
    sp->total_units = total_units;
    sp->done_units  = 0;
    sp->stage       = stage;
    kram_progress_report(base_frac, stage);
}

void kram_prog_span_add(kram_prog_span_t *sp, uint64_t delta_units) {
    if (!sp || !s_prog_fn || delta_units == 0) return;
#ifdef _WIN32
    int64_t done = (int64_t)InterlockedExchangeAdd64((volatile LONG64 *)&sp->done_units, (LONG64)delta_units)
                   + (int64_t)delta_units;
#else
    int64_t done = __atomic_add_fetch(&sp->done_units, (int64_t)delta_units, __ATOMIC_RELAXED);
#endif
    double sub = (sp->total_units > 0) ? ((double)done / (double)sp->total_units) : 1.0;
    if (sub < 0.0) sub = 0.0;
    if (sub > 1.0) sub = 1.0;
    kram_progress_report(sp->base_frac + sp->span_frac * sub, sp->stage);
}

bool kram_write_archive(const char *path, kram_buf_t *data, size_t files, uint64_t bytes) {
    kram_output_t out;
    if (!kram_output_open(&out, path)) return false;
    size_t off = 0;
    while (off < data->len) {
        size_t n = data->len - off;
        if (n > 4 * 1024 * 1024) n = 4 * 1024 * 1024;
        if (fwrite(data->data + off, 1, n, out.fp) != n) {
            kram_output_abort(&out);
            return false;
        }
        off += n;
        kram_progress_report(0.95 + 0.03 * (double)off / data->len, "Writing archive...");
    }
    buf_free(data);
    return kram_output_finish(&out, files, bytes);
}
