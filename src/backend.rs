use crate::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct BackendProgCb {
    pub(crate) span: *mut KramProgSpan,
    pub(crate) mult: u64,
    pub(crate) reported: u64,
    pub(crate) binary: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LzmaJobs {
    pub(crate) src: *mut u8,
    pub(crate) len: usize,
    pub(crate) step: usize,
    pub(crate) overlap: usize,
    pub(crate) options: lzma_options_lzma,
    pub(crate) parts: *mut KramBuf,
    pub(crate) span: *mut KramProgSpan,
    pub(crate) weight: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CpuCandidate {
    pub(crate) codec: i32,
    pub(crate) weight: u64,
    pub(crate) data: KramBuf,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CpuCompetition {
    pub(crate) raw: *mut u8,
    pub(crate) len: usize,
    pub(crate) mode: i32,
    pub(crate) sc: i32,
    pub(crate) window: u32,
    pub(crate) span: *mut KramProgSpan,
    pub(crate) lzma_threads: i32,
    pub(crate) candidates: [CpuCandidate; 4],
    pub(crate) rans_limit: usize,
    pub(crate) fast_zstd: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CpuTask {
    pub(crate) ctx: *mut CpuCompetition,
    pub(crate) parts: *mut LzmaJobs,
    pub(crate) index: usize,
    pub(crate) cost: usize,
}

unsafe fn backend_prog_credit(cb: *mut BackendProgCb, delta_bytes: u64) {
    if !cb.is_null() && !(*cb).span.is_null() && (*cb).mult > 0u64 && delta_bytes > 0u64 {
        (*cb).reported += delta_bytes;
        kram_prog_span_add((*cb).span, delta_bytes * (*cb).mult);
    }
}

// A full frame needs just over 8 MiB. Avoid rounding that up to 16 MiB
// per worker, and let the caller store the original on allocation failure.
unsafe fn reserve_frame(dst: &mut KramBuf, bytes: usize) -> bool {
    let Some(need) = dst.len.checked_add(bytes) else {
        return false;
    };
    if dst.cap < need {
        let p = realloc(dst.data.cast(), need);
        if p.is_null() {
            return false;
        }
        dst.data = p.cast();
        dst.cap = need;
    }
    true
}

unsafe fn zstd_compress_frame(
    cctx: *mut c_void,
    src: *mut u8,
    len: usize,
    dst: *mut KramBuf,
) -> bool {
    let bound = ZSTD_compressBound(len);
    if bound == 0 || ZSTD_isError(bound) != 0 || !reserve_frame(&mut *dst, bound) {
        return false;
    }
    let res: usize = ZSTD_compress2(
        cctx,
        (*dst).data.wrapping_add((*dst).len) as *mut c_void,
        bound,
        src.cast::<c_void>(),
        len,
    );
    if ZSTD_isError(res) != 0 {
        return false;
    }
    (*dst).len += res;
    true
}

// The standalone encoder can use internal workers. Archive blocks already
// run on their own workers, so they do not need another set of buffers.
unsafe fn zstd_frame_workers(cctx: *mut c_void, len: usize, mut threads: i32) {
    if len >= (2 * 1024 * 1024) as usize && kram_cpu_count() > 1 {
        let jobs: usize = 1usize + (len - 1usize) / (8 * 1024 * 1024) as usize;
        if threads > 8 {
            threads = 8;
        }
        if threads as usize > jobs {
            threads = jobs as i32;
        }
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_nbWorkers, threads);
    }
}

#[inline]
unsafe fn check_repeat8(
    ptr: *const u8,
    i: usize,
    w: u64,
    hash: u64,
    seen: &mut [u32; 1 << 18],
) -> bool {
    let slot = &mut seen[(hash >> 46) as usize];
    let prev = *slot as usize;
    if prev != 0 && rd_u64le(ptr.add(prev - 1)) == w {
        return true;
    }
    *slot = (i + 1) as u32;
    false
}

#[inline]
unsafe fn check_repeat32(
    ptr: *const u8,
    i: usize,
    w: u64,
    hash: u64,
    distance: usize,
    seen: &mut [u32; 1 << 18],
) -> bool {
    let slot = &mut seen[(hash >> 46) as usize];
    let prev = *slot as usize;
    if prev != 0 {
        let earlier = prev - 1;
        if i - earlier >= distance
            && rd_u64le(ptr.add(earlier)) == w
            && rd_u64le(ptr.add(earlier + 8)) == rd_u64le(ptr.add(i + 8))
            && rd_u64le(ptr.add(earlier + 16)) == rd_u64le(ptr.add(i + 16))
            && rd_u64le(ptr.add(earlier + 24)) == rd_u64le(ptr.add(i + 24))
        {
            return true;
        }
    }
    *slot = (i + 1) as u32;
    false
}

// Sample by content so two copies need not align. A short repeat rules
// out random data. Require a longer phrase before enlarging a dictionary.
fn repeated_bytes(bytes: &[u8], distance: usize) -> bool {
    const SLOTS: usize = 1 << 18;
    const MULT: u64 = 11400714785074694791;
    let width = if distance == 0 { 8 } else { 32 };
    if bytes.len() < width {
        return false;
    }
    let mut seen_vec = alloc::vec::Vec::new();
    if seen_vec.try_reserve_exact(SLOTS).is_err() {
        return true;
    }
    seen_vec.resize(SLOTS, 0u32);
    let seen: &mut [u32; SLOTS] = unsafe { &mut *seen_vec.as_mut_ptr().cast::<[u32; SLOTS]>() };
    let mut mask = 31u64;
    while bytes.len() / (mask as usize + 1) > SLOTS {
        mask = 2 * mask + 1;
    }
    let limit = bytes.len() - width + 1;
    let ptr = bytes.as_ptr();
    let mut i = 0;
    unsafe {
        if distance == 0 {
            while i + 4 <= limit {
                let w0 = rd_u64le(ptr.add(i));
                let w1 = rd_u64le(ptr.add(i + 1));
                let w2 = rd_u64le(ptr.add(i + 2));
                let w3 = rd_u64le(ptr.add(i + 3));
                let h0 = w0.wrapping_mul(MULT);
                let h1 = w1.wrapping_mul(MULT);
                let h2 = w2.wrapping_mul(MULT);
                let h3 = w3.wrapping_mul(MULT);
                if ((h0 >> 32) & mask) == 0 && check_repeat8(ptr, i, w0, h0, seen) {
                    return true;
                }
                if ((h1 >> 32) & mask) == 0 && check_repeat8(ptr, i + 1, w1, h1, seen) {
                    return true;
                }
                if ((h2 >> 32) & mask) == 0 && check_repeat8(ptr, i + 2, w2, h2, seen) {
                    return true;
                }
                if ((h3 >> 32) & mask) == 0 && check_repeat8(ptr, i + 3, w3, h3, seen) {
                    return true;
                }
                i += 4;
            }
            while i < limit {
                let w = rd_u64le(ptr.add(i));
                let h = w.wrapping_mul(MULT);
                if ((h >> 32) & mask) == 0 && check_repeat8(ptr, i, w, h, seen) {
                    return true;
                }
                i += 1;
            }
        } else {
            while i + 4 <= limit {
                let w0 = rd_u64le(ptr.add(i));
                let w1 = rd_u64le(ptr.add(i + 1));
                let w2 = rd_u64le(ptr.add(i + 2));
                let w3 = rd_u64le(ptr.add(i + 3));
                let h0 = w0.wrapping_mul(MULT);
                let h1 = w1.wrapping_mul(MULT);
                let h2 = w2.wrapping_mul(MULT);
                let h3 = w3.wrapping_mul(MULT);
                if ((h0 >> 32) & mask) == 0 && check_repeat32(ptr, i, w0, h0, distance, seen) {
                    return true;
                }
                if ((h1 >> 32) & mask) == 0
                    && check_repeat32(ptr, i + 1, w1, h1, distance, seen)
                {
                    return true;
                }
                if ((h2 >> 32) & mask) == 0
                    && check_repeat32(ptr, i + 2, w2, h2, distance, seen)
                {
                    return true;
                }
                if ((h3 >> 32) & mask) == 0
                    && check_repeat32(ptr, i + 3, w3, h3, distance, seen)
                {
                    return true;
                }
                i += 4;
            }
            while i < limit {
                let w = rd_u64le(ptr.add(i));
                let h = w.wrapping_mul(MULT);
                if ((h >> 32) & mask) == 0 && check_repeat32(ptr, i, w, h, distance, seen) {
                    return true;
                }
                i += 1;
            }
        }
    }
    false
}

fn even_distribution(bytes: &[u8]) -> bool {
    if bytes.len() < 4096 {
        return true;
    }
    let mut bins = [[0u32; 256]; 4];
    let (groups, tail) = bytes.as_chunks::<4>();
    for &[a, b, c, d] in groups {
        bins[0][usize::from(a)] += 1;
        bins[1][usize::from(b)] += 1;
        bins[2][usize::from(c)] += 1;
        bins[3][usize::from(d)] += 1;
    }
    for &v in tail {
        bins[0][usize::from(v)] += 1;
    }
    let mut sum = 0;
    for (i, &a) in bins[0].iter().enumerate() {
        let n = u64::from(a + bins[1][i] + bins[2][i] + bins[3][i]);
        sum += n * n;
    }
    let n = bytes.len() as u64;
    256 * sum <= n * (n + 384)
}

// Every 128 KiB must resemble independent bytes and resist a Zstd trial.
// Keep the same decisions as the C encoder, but perform the first cheap
// distribution check before allocating the trial buffers.
unsafe fn resists_compression(bytes: &[u8]) -> bool {
    const BLOCK: usize = 128 << 10;
    if !even_distribution(&bytes[..BLOCK]) {
        return false;
    }
    let bound = ZSTD_compressBound(BLOCK);
    let mut output = alloc::vec::Vec::<u8>::new();
    if output.try_reserve_exact(bound).is_err() {
        return false;
    }
    let ctx = ZSTD_createCCtx();
    if ctx.is_null() {
        return false;
    }
    let result = bytes.chunks(BLOCK).enumerate().all(|(i, chunk)| {
        if i != 0 && !even_distribution(chunk) {
            return false;
        }
        let n = ZSTD_compressCCtx(
            ctx,
            output.as_mut_ptr().cast(),
            bound,
            chunk.as_ptr().cast_mut().cast(),
            chunk.len(),
            3,
        );
        ZSTD_isError(n) == 0 && n >= chunk.len()
    });
    ZSTD_freeCCtx(ctx);
    result
}

fn pair_squares(bytes: &[u8]) -> Option<u64> {
    let n = bytes.len();
    if n < 2 {
        return Some(0);
    }
    let mut pairs = alloc::vec::Vec::new();
    pairs.try_reserve_exact(65536).ok()?;
    pairs.resize(65536, 0u32);
    let p: &mut [u32; 65536] = unsafe { &mut *pairs.as_mut_ptr().cast::<[u32; 65536]>() };
    let ptr = bytes.as_ptr();
    let mut i = 0;
    while i + 8 <= n {
        let w = unsafe { rd_u64le(ptr.add(i)) };
        p[(w & 65535) as usize] += 1;
        p[((w >> 8) & 65535) as usize] += 1;
        p[((w >> 16) & 65535) as usize] += 1;
        p[((w >> 24) & 65535) as usize] += 1;
        p[((w >> 32) & 65535) as usize] += 1;
        p[((w >> 40) & 65535) as usize] += 1;
        p[((w >> 48) & 65535) as usize] += 1;
        i += 7;
    }
    while i + 2 <= n {
        let key = usize::from(bytes[i]) | (usize::from(bytes[i + 1]) << 8);
        p[key] += 1;
        i += 1;
    }
    Some(p.iter().map(|&v| u64::from(v) * u64::from(v)).sum())
}

// A random prefix or repeated compressed assets must not suppress a full
// search. Release each set of scratch tables before the next allocation.
unsafe fn dense_binary(src: *mut u8, len: usize) -> bool {
    if !(1 << 20..=u32::MAX as usize).contains(&len) {
        return false;
    }
    let bytes = core::slice::from_raw_parts(src, len);
    if !resists_compression(bytes) {
        return false;
    }
    let Some(sum) = pair_squares(bytes) else {
        return false;
    };
    let n = (len - 1) as f64;
    (sum as f64) * 65536.0 <= n * (n + 67584.0) && !repeated_bytes(bytes, 0)
}

// Fixed-width records often put the line ending at the same position
// modulo 16. Allow occasional headers and separators.
unsafe fn aligned_records(sample: *mut u8) -> bool {
    let slice = core::slice::from_raw_parts(sample, 65536);
    let mut lines = [0usize; 16];
    let mut total = 0;
    let mut pos = 0;
    while let Some(rel) = crate::find_byte(&slice[pos..], b'\n') {
        let hit = pos + rel;
        lines[hit & 15] += 1;
        total += 1;
        pos = hit + 1;
    }
    total >= 16 && lines.into_iter().any(|n| n * 8 >= total * 7)
}

// Each folder worker gets a short-lived search table. Tune its size to the
// smaller blocks, so even Max can search on several cores at once.
unsafe fn folder_frame(
    src: *mut u8,
    len: usize,
    mode: i32,
    planes: bool,
    dst: *mut KramBuf,
) -> bool {
    (*dst).len = 0usize;
    let mut level: i32 = 1;
    let mut table: i32 = 14;
    let mut r#match: i32 = 7;
    let mut target: i32 = 0;
    let mut search: i32 = 1;
    let mut strategy: i32 = ZSTD_fast;
    if mode == MODE_BALANCED {
        // A small table favours recent matches in numeric logs. Use two
        // match lengths for more varied data, including source code.
        let n: usize = if len < 8192usize { len } else { 8192usize };
        let mut digits: usize = 0;
        let mut lines: usize = 0;
        for i in 0..n {
            digits += (*src.wrapping_add(i) as i32 >= b'0' as i32
                && (*src.wrapping_add(i) as i32) <= b'9' as i32) as usize;
            lines += (*src.wrapping_add(i) as i32 == 10) as usize;
        }
        level = 3;
        if lines >= 4usize && digits * 8usize > n {
            table = 12;
            r#match = 6;
        } else {
            strategy = ZSTD_dfast;
            table = 15;
            r#match = 5;
        }
    } else if mode != MODE_FAST {
        if dense_binary(src, len) {
            return true;
        }
        level = 17;
        strategy = ZSTD_btopt;
        table = 17;
        r#match = 4;
        target = 64;
        // Numeric byte planes have many short matches with identical prefixes.
        if planes {
            search = 4;
        }
    }
    let cctx: *mut c_void = ZSTD_createCCtx();
    if cctx.is_null() {
        return false;
    }
    let ok: bool = ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_compressionLevel, level)) == 0
        && ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_strategy, strategy)) == 0
        && ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_hashLog, table)) == 0
        && ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_chainLog, table)) == 0
        && ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_minMatch, r#match)) == 0
        && ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_searchLog, search)) == 0
        && ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_targetLength, target)) == 0
        && zstd_compress_frame(cctx, src, len, dst);
    ZSTD_freeCCtx(cctx);
    ok
}

pub(crate) unsafe fn zstd_compress_folder_block(
    src: *mut u8,
    len: usize,
    mode: i32,
    planes: bool,
    dst: *mut KramBuf,
) -> bool {
    if !folder_frame(src, len, mode, planes, dst) {
        return false;
    }
    if (mode == MODE_MAX || mode == MODE_NEURAL) && (*dst).len != 0 {
        // A deeper search can miss the short repeats that Balanced finds.
        let mut other: KramBuf = unsafe { core::mem::zeroed() };
        if folder_frame(src, len, MODE_BALANCED, false, &raw mut other)
            && other.len != 0
            && other.len < (*dst).len
        {
            core::ptr::swap(dst, &mut other);
        }
        buf_free(&raw mut other);
    }
    true
}

// Fixed-width data such as UTF-16 can have many short, misleading matches.
// Compare both searches on the same prefix and require a clear win before
// using the smaller table. Skip the trial for ordinary text and binaries.
unsafe fn prefer_short_matches(
    cctx: *mut c_void,
    src: *mut u8,
    len: usize,
    dst: *mut KramBuf,
) -> bool {
    const SAMPLE: usize = 256 << 10;
    let strided = |at| {
        let data = core::slice::from_raw_parts(src.add(at), 4096);
        data.iter().zip(&data[2..]).filter(|(x, y)| x == y).count() >= 1536
    };
    if !strided(0) || !strided(len - 4096) {
        return false;
    }
    let trial = |strategy, table, min_match| {
        if ZSTD_isError(ZSTD_CCtx_reset(cctx, ZSTD_reset_session_and_parameters)) != 0
            || ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_compressionLevel, 7)) != 0
            || ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_strategy, strategy)) != 0
            || ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_windowLog, 23)) != 0
            || ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_searchLog, 2)) != 0
            || ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_hashLog, table)) != 0
            || ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_minMatch, min_match)) != 0
            || !zstd_compress_frame(cctx, src, SAMPLE, dst)
        {
            return None;
        }
        let size = (*dst).len;
        (*dst).len = 0;
        Some(size)
    };
    matches!((trial(ZSTD_lazy2, 0, 0), trial(ZSTD_fast, 16, 5)), (Some(a), Some(b)) if b * 100 < a * 98)
}

pub(crate) unsafe fn zstd_compress_block(
    context: *mut *mut c_void,
    src: *mut u8,
    len: usize,
    level: i32,
    dst: *mut KramBuf,
) -> bool {
    (*dst).len = 0usize;
    if dense_binary(src, len) {
        return true;
    }
    // Store the original block.
    if (*context).is_null() {
        *context = ZSTD_createCCtx();
    }
    let cctx: *mut c_void = *context;
    if !cctx.is_null() && level == 7 && len >= 2 << 20 && prefer_short_matches(cctx, src, len, dst)
    {
        // Most such blocks fit in half the usual allocation. Retry with
        // the full compression bound if the rest differs from the sample.
        if !reserve_frame(&mut *dst, len / 2) {
            return false;
        }
        let n = ZSTD_compress2(cctx, (*dst).data.cast(), (*dst).cap, src.cast(), len);
        if ZSTD_isError(n) == 0 {
            (*dst).len = n;
            return true;
        }
        return zstd_compress_frame(cctx, src, len, dst);
    }
    if cctx.is_null()
        || ZSTD_isError(ZSTD_CCtx_reset(cctx, ZSTD_reset_session_and_parameters)) != 0
        || ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_compressionLevel, level)) != 0
    {
        return false;
    }
    // Neighbouring records already supply close matches. Check both
    // ends of the block before using smaller search tables.
    if level >= 7
        && len >= (2u32 * 1024u32 * 1024u32) as usize
        && aligned_records(src)
        && aligned_records(src.wrapping_add(len).wrapping_sub(65536))
    {
        if ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_hashLog, 17)) != 0
            || ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_chainLog, 17)) != 0
            || ZSTD_isError(ZSTD_CCtx_setParameter(
                cctx,
                ZSTD_c_searchLog,
                if level == 7 { 2 } else { 1 },
            )) != 0
            || level == 7 && ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_minMatch, 6)) != 0
        {
            return false;
        }
    } else if level == 7 && len >= (2u32 * 1024u32 * 1024u32) as usize {
        // Look across the whole block with a short search at each probe.
        if ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_strategy, ZSTD_lazy2)) != 0
            || ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_windowLog, 23)) != 0
            || ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_searchLog, 2)) != 0
        {
            return false;
        }
    } else if level >= 17
        && (ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_chainLog, 21)) != 0
            || ZSTD_isError(ZSTD_CCtx_setParameter(cctx, ZSTD_c_hashLog, 20)) != 0)
    {
        return false;
    }
    zstd_compress_frame(cctx, src, len, dst)
}

pub(crate) unsafe fn zstd_free_block_context(context: *mut c_void) {
    ZSTD_freeCCtx(context);
}

// Deep searches can spend most of their time exploring equivalent matches
// on repetitive binary records. Only shorten the search if two separated
// samples both shrink at least eightfold using the default fast encoder.
unsafe fn repetitive_records(
    cctx: *mut c_void,
    src: *mut u8,
    len: usize,
    dst: *mut KramBuf,
) -> bool {
    const SAMPLE: usize = 128 << 10;
    let start = (*dst).len;
    for offset in [len / 4, len / 4 * 3] {
        let ok = zstd_compress_frame(cctx, src.add(offset), SAMPLE, dst);
        let size = (*dst).len - start;
        (*dst).len = start;
        if !ok || size > SAMPLE / 8 {
            return false;
        }
    }
    true
}

unsafe fn zstd_compress_buf_prog(
    src: *mut u8,
    len: usize,
    level: i32,
    ldm: bool,
    dst: *mut KramBuf,
    cb: *mut BackendProgCb,
) -> bool {
    let cctx: *mut c_void = ZSTD_createCCtx();
    if cctx.is_null() {
        return false;
    }
    let wide = !cb.is_null() && (*cb).binary && len >= 2 << 20;
    let repetitive = wide && ldm && level == 17 && repetitive_records(cctx, src, len, dst);
    ZSTD_CCtx_setParameter(cctx, ZSTD_c_compressionLevel, level);
    if ldm && len >= 65536usize {
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_enableLongDistanceMatching, 1);
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_windowLog, 27);
    }
    if !cb.is_null() && ldm && len >= 65536usize {
        let hash_log: i32 = if wide {
            20
        } else {
            if (*cb).binary {
                19
            } else {
                17
            }
        };
        let chain = if repetitive {
            20
        } else if wide {
            22
        } else {
            hash_log + 1
        };
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_chainLog, chain);
        if repetitive {
            ZSTD_CCtx_setParameter(cctx, ZSTD_c_strategy, ZSTD_btlazy2);
            ZSTD_CCtx_setParameter(cctx, ZSTD_c_minMatch, 4);
            ZSTD_CCtx_setParameter(cctx, ZSTD_c_searchLog, 1);
            ZSTD_CCtx_setParameter(cctx, ZSTD_c_targetLength, 32);
            ZSTD_CCtx_setParameter(cctx, ZSTD_c_ldmMinMatch, 18);
        }
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_hashLog, hash_log);
        ZSTD_CCtx_setParameter(cctx, ZSTD_c_ldmHashLog, if wide { 18 } else { 15 });
        ZSTD_CCtx_setParameter(
            cctx,
            ZSTD_c_ldmHashRateLog,
            if wide {
                7
            } else {
                if level >= 19 {
                    4
                } else {
                    5
                }
            },
        );
    } else if cb.is_null() {
        zstd_frame_workers(cctx, len, kram_cpu_count());
    }
    // Use the input directly for Fast and for the wider binary search.
    if !ldm
        || cb.is_null()
        || (*cb).binary
        || (*cb).span.is_null()
        || !kram_progress_active()
        || len < 262144usize
    {
        let ok: bool = zstd_compress_frame(cctx, src, len, dst);
        ZSTD_freeCCtx(cctx);
        backend_prog_credit(cb, len as u64);
        return ok;
    }
    ZSTD_CCtx_setPledgedSrcSize(cctx, len as u64);
    let mut out_chunk: usize = ZSTD_CStreamOutSize();
    if out_chunk < 131072usize {
        out_chunk = 131072usize;
    }
    let mut offset: usize = 0;
    while offset < len {
        let mut slice: usize = len - offset;
        if slice > 262144usize {
            slice = 262144usize;
        }
        let mut r#in: ZSTD_inBuffer_s = ZSTD_inBuffer_s {
            src: src.wrapping_add(offset).cast::<c_void>(),
            size: slice,
            pos: 0usize,
        };
        let directive: i32 = if offset + slice == len {
            ZSTD_e_end
        } else {
            ZSTD_e_continue
        };
        let mut prev_pos: usize = 0;
        'cycle2: loop {
            buf_reserve(dst, out_chunk);
            let mut out: ZSTD_outBuffer_s = ZSTD_outBuffer_s {
                dst: (*dst).data.wrapping_add((*dst).len) as *mut c_void,
                size: (*dst).cap - (*dst).len,
                pos: 0usize,
            };
            let ret: usize = ZSTD_compressStream2(cctx, &raw mut out, &raw mut r#in, directive);
            if ZSTD_isError(ret) != 0 {
                ZSTD_freeCCtx(cctx);
                return false;
            }
            (*dst).len += out.pos;
            if r#in.pos > prev_pos {
                backend_prog_credit(cb, (r#in.pos - prev_pos) as u64);
                prev_pos = r#in.pos;
            }
            if directive == ZSTD_e_end {
                if ret == 0usize {
                    break 'cycle2;
                }
            } else {
                if r#in.pos == r#in.size {
                    break 'cycle2;
                }
            }
        }
        offset += slice;
    }
    ZSTD_freeCCtx(cctx);
    true
}

pub(crate) unsafe fn zstd_compress_buf(
    src: *mut u8,
    len: usize,
    level: i32,
    ldm: bool,
    dst: *mut KramBuf,
) -> bool {
    zstd_compress_buf_prog(src, len, level, ldm, dst, ptr::null_mut::<BackendProgCb>())
}

unsafe fn zstd_decode(src: *mut u8, len: usize, dst: *mut KramBuf, limit: usize) -> bool {
    let content_size: u64 = ZSTD_getFrameContentSize(src.cast::<c_void>(), len);
    // Zstd reserves the two largest sizes for unknown and invalid frames.
    if content_size < u64::MAX - 1 {
        if content_size > limit as u64 {
            return false;
        }
        buf_reserve(dst, content_size as usize);
        let res: usize = ZSTD_decompress(
            (*dst).data.wrapping_add((*dst).len) as *mut c_void,
            content_size as usize,
            src.cast::<c_void>(),
            len,
        );
        if ZSTD_isError(res) != 0 {
            return false;
        }
        (*dst).len += res;
        return true;
    }
    // Frames with unknown output size use the same bounded buffer as XZ.
    let decoder = ZSTD_createDCtx();
    if decoder.is_null() || (*dst).len > limit {
        ZSTD_freeDCtx(decoder);
        return false;
    }
    ZSTD_DCtx_setParameter(decoder, ZSTD_d_windowLogMax, 27);
    let mut input = ZSTD_inBuffer_s {
        src: src.cast(),
        size: len,
        pos: 0,
    };
    let dst = &mut *dst;
    let mut sentinel = 0;
    let ok = loop {
        let before = input.pos;
        let (data, space) = dst.decode_window(limit, &mut sentinel);
        let mut out = ZSTD_outBuffer_s {
            dst: data.cast(),
            size: space,
            pos: 0,
        };
        let ret = ZSTD_decompressStream(decoder, &mut out, &mut input);
        if ZSTD_isError(ret) != 0 || out.pos > limit - dst.len {
            break false;
        }
        dst.len += out.pos;
        if ret == 0 {
            break input.pos == len;
        }
        if out.pos == 0 && before == input.pos {
            break false;
        }
    };
    ZSTD_freeDCtx(decoder);
    ok
}

unsafe fn compress_piece(i: usize, jobs: *mut LzmaJobs) {
    let offset: usize = i * (*jobs).step;
    let mut n: usize = (*jobs).len - offset;
    if n > (*jobs).step {
        n = (*jobs).step;
    }
    let history: usize = if offset < (*jobs).overlap {
        offset
    } else {
        (*jobs).overlap
    };
    let mut opt = (*jobs).options;
    let input = (*jobs).src.add(offset);
    let part = (*jobs).parts.add(i);
    // The low bytes of a floating point stream often have no usable
    // matches. Emit standard uncompressed LZMA2 chunks for independent
    // pieces that resist both the distribution check and a Zstd trial.
    if (*jobs).overlap == 0 && opt.mf == LZMA_MF_HC4 && n >= 128 << 10 {
        let bytes = core::slice::from_raw_parts(input, n);
        let mut raw = alloc::vec::Vec::new();
        if resists_compression(bytes)
            && raw.try_reserve_exact(n + 3 * n.div_ceil(65536) + 1).is_ok()
        {
            for (index, chunk) in bytes.chunks(65536).enumerate() {
                raw.push(if index == 0 { 1 } else { 2 });
                raw.extend_from_slice(&((chunk.len() - 1) as u16).to_be_bytes());
                raw.extend_from_slice(chunk);
            }
            raw.push(0);
            *part = KramBuf::from_vec(raw);
            kram_prog_span_add((*jobs).span, n as u64 * (*jobs).weight);
            return;
        }
    }
    // First and last pieces rarely fill the nominal history. Trim the tree
    // to the available data, keeping liblzma's BT4 hash mask unchanged so
    // collisions, match decisions and the advertised XZ window stay identical.
    let window = opt.dict_size as usize;
    let lowest_same_mask = if window <= 131072 {
        4096
    } else {
        window.next_power_of_two() / 2 + 1
    };
    opt.dict_size = (history + n).max(lowest_same_mask).min(window) as u32;
    opt.preset_dict = if history != 0 {
        (*jobs).src.wrapping_add(offset).wrapping_sub(history)
    } else {
        ptr::null_mut::<u8>()
    };
    opt.preset_dict_size = history as u32;
    let mut filters: [lzma_filter; 2] = [
        lzma_filter {
            id: 33u64,
            options: &raw mut opt as *mut c_void,
        },
        lzma_filter {
            id: u64::MAX,
            options: ptr::null_mut::<c_void>(),
        },
    ];
    // Raw LZMA2 has no API for its exact bound. Retry a short output
    // buffer once, then let the other codecs compete if this part fails.
    let mut cap: usize = n + 1024usize;
    {
        let mut attempt: i32 = 0;
        'cycle1: while attempt < 2 {
            (*part).data = malloc(cap).cast::<u8>();
            if (*part).data.is_null() {
                break 'cycle1;
            }
            // The bundled encoder can borrow a complete window, including
            // its history. Leave the last piece to the padded stream API.
            let mut ret = LZMA_BUF_ERROR;
            #[cfg(windows)]
            if (*jobs).len - offset - n >= 8 {
                ret = kram_lzma2_piece(
                    &opt,
                    input,
                    n,
                    (*jobs).len - offset,
                    (*part).data,
                    &raw mut (*part).len,
                    cap,
                );
            }
            if ret != LZMA_OK {
                (*part).len = 0;
                ret = lzma_raw_buffer_encode(
                    filters.as_mut_ptr(),
                    ptr::null_mut(),
                    input,
                    n,
                    (*part).data,
                    &raw mut (*part).len,
                    cap,
                );
            }
            if ret == LZMA_OK
                && (*part).len != 0
                && *(*part).data.wrapping_add((*part).len - 1usize) == 0
            {
                break 'cycle1;
            }
            buf_free(part);
            if ret != LZMA_BUF_ERROR {
                break 'cycle1;
            }
            attempt += 1;
            cap *= 2usize;
        }
    }
    kram_prog_span_add((*jobs).span, n as u64 * (*jobs).weight);
}

// Store one standard XZ block, so the v3 reader needs no special handling.
unsafe fn wrap_pieces(jobs: *mut LzmaJobs, count: usize, limit: usize, dst: *mut KramBuf) -> bool {
    let mut filters: [lzma_filter; 2] = [
        lzma_filter {
            id: 33u64,
            options: &raw mut (*jobs).options as *mut c_void,
        },
        lzma_filter {
            id: u64::MAX,
            options: ptr::null_mut::<c_void>(),
        },
    ];
    let mut block: lzma_block = unsafe { core::mem::zeroed() };
    block.filters = &raw mut filters as *mut lzma_filter;
    block.uncompressed_size = (*jobs).len as u64;
    block.compressed_size = 1u64;
    for i in 0..count {
        if (*(*jobs).parts.wrapping_add(i)).len == 0 {
            return false;
        }
        block.compressed_size += ((*(*jobs).parts.wrapping_add(i)).len - 1usize) as u64;
    }
    if lzma_block_header_size(&raw mut block) != LZMA_OK {
        return false;
    }
    let mut flags: lzma_stream_flags = unsafe { core::mem::zeroed() };
    let mut header: [u8; 12] = [0; 12];
    let mut bh: [u8; 1024] = [0; 1024];
    if lzma_stream_header_encode(&raw mut flags, header.as_mut_ptr()) != LZMA_OK
        || lzma_block_header_encode(&raw mut block, bh.as_mut_ptr()) != LZMA_OK
    {
        return false;
    }
    let index: *mut c_void = lzma_index_init(ptr::null_mut::<lzma_allocator>());
    if index.is_null() {
        return false;
    }
    // One index record has two variable-length integers, padding and a CRC.
    let mut record: [u8; 64] = [0; 64];
    let mut footer: [u8; 12] = [0; 12];
    let mut size: usize = 0;
    let ok: bool = lzma_index_append(
        index,
        ptr::null_mut::<lzma_allocator>(),
        lzma_block_unpadded_size(&raw mut block),
        (*jobs).len as u64,
    ) == LZMA_OK
        && lzma_index_buffer_encode(
            index,
            record.as_mut_ptr(),
            &raw mut size,
            size_of::<[u8; 64]>(),
        ) == LZMA_OK;
    lzma_index_end(index, ptr::null_mut::<lzma_allocator>());
    flags.backward_size = size as u64;
    if !ok || lzma_stream_footer_encode(&raw mut flags, footer.as_mut_ptr()) != LZMA_OK {
        return false;
    }
    let cap: usize = (lzma_block_total_size(&raw mut block) as usize as u64
        + size_of::<[u8; 12]>() as u64
        + size as u64
        + size_of::<[u8; 12]>() as u64) as usize;
    // Avoid holding a second copy when STORE or Zstd already wins.
    if cap >= limit {
        return false;
    }
    (*dst).data = malloc(cap).cast::<u8>();
    if (*dst).data.is_null() {
        return false;
    }
    (*dst).cap = cap;
    buf_append(
        dst,
        header.as_mut_ptr() as *mut c_void,
        size_of::<[u8; 12]>(),
    );
    buf_append(
        dst,
        bh.as_mut_ptr() as *mut c_void,
        block.header_size as usize,
    );
    for i in 0..count {
        buf_append(
            dst,
            (*(*jobs).parts.wrapping_add(i)).data as *mut c_void,
            (*(*jobs).parts.wrapping_add(i)).len - 1usize,
        );
    }
    buf_push(dst, 0u8);
    // Pad the XZ block to a four-byte boundary.
    for _ in 0..(4 - ((*dst).len & 3)) % 4 {
        buf_push(dst, 0);
    }
    buf_append(dst, record.as_mut_ptr() as *mut c_void, size);
    buf_append(
        dst,
        footer.as_mut_ptr() as *mut c_void,
        size_of::<[u8; 12]>(),
    );
    true
}

// A stream's class and memory budget determine the dictionary and the
// number of compression workers available to its candidate encoders.
pub(crate) struct CompressionPlan {
    pub(crate) sc: i32,
    pub(crate) threads: i32,
    pub(crate) window: u32,
}

unsafe fn lzma2_compress_buf_prog(
    src: *mut u8,
    len: usize,
    level: i32,
    dst: *mut KramBuf,
    cb: *mut BackendProgCb,
    plan: CompressionPlan,
) -> bool {
    let CompressionPlan {
        threads,
        sc,
        window,
    } = plan;
    let preset = level.clamp(0, 9) as u32;
    let mut strm: lzma_stream = core::mem::zeroed();
    let mut ret: i32 = 0;
    // A match cannot start before the start of the input. Size the match
    // finder and the advertised decoder dictionary to the actual stream.
    let mut options: lzma_options_lzma = unsafe { core::mem::zeroed() };
    if lzma_lzma_preset(&raw mut options, preset) != 0 {
        return false;
    }
    if len < options.dict_size as usize {
        options.dict_size = if len < 4096usize { 4096u32 } else { len as u32 };
    }
    if window != 0 && options.dict_size >= window {
        // Both text and transposed byte planes lack word alignment.
        // Use more literal contexts and a deeper phrase search on text.
        options.dict_size = window;
        options.pb = 0u32;
        let text: bool = sc == SCLASS_TEXT_PROSE;
        options.lc = (if text { 4 } else { 1 }) as u32;
        options.nice_len = (if text { 192 } else { 96 }) as u32;
        options.depth = (if text { 144 } else { 64 }) as u32;
    }
    let mut filters: [lzma_filter; 2] = [
        lzma_filter {
            id: 33u64,
            options: &raw mut options as *mut c_void,
        },
        lzma_filter {
            id: u64::MAX,
            options: ptr::null_mut::<c_void>(),
        },
    ];
    // The threaded preset-6 encoder makes 24 MiB blocks. For a single
    // block the buffer encoder writes the same sized-block header without
    // having to stage another copy of the input on a worker.
    if window == 0
        && preset == 6u32
        && len >= (8u32 * 1024u32 * 1024u32) as usize
        && len <= (24u32 * 1024u32 * 1024u32) as usize
    {
        let bound: usize = lzma_stream_buffer_bound(len);
        if bound == 0 {
            return false;
        }
        if (*dst).cap == 0 {
            buf_init_cap(dst, bound);
        } else {
            buf_reserve(dst, bound);
        }
        ret = lzma_stream_buffer_encode(
            &raw mut filters as *mut lzma_filter,
            LZMA_CHECK_NONE,
            ptr::null_mut::<lzma_allocator>(),
            src,
            len,
            (*dst).data,
            &raw mut (*dst).len,
            (*dst).cap,
        );
        backend_prog_credit(cb, len as u64);
        return ret == LZMA_OK;
    }
    if window == 0 && len >= (8u32 * 1024u32 * 1024u32) as usize && preset <= 6u32 {
        let mut mt: lzma_mt = unsafe { core::mem::zeroed() };
        memset(&raw mut mt as *mut c_void, 0, size_of::<lzma_mt>());
        mt.preset = preset;
        mt.check = LZMA_CHECK_NONE;
        mt.threads = if threads > 1 { 2u32 } else { 1u32 };
        ret = lzma_stream_encoder_mt(&raw mut strm, &raw mut mt);
    } else {
        ret = lzma_stream_encoder(
            &raw mut strm,
            &raw mut filters as *mut lzma_filter,
            LZMA_CHECK_NONE,
        );
    }
    if ret != LZMA_OK {
        return false;
    }
    // Offer a complete input when there is no progress bar. The GUI gets
    // updates at the original 256 KiB boundaries. Each call writes directly
    // to the output tail, including retries after a full buffer.
    let report = !cb.is_null() && !(*cb).span.is_null() && kram_progress_active() && len >= 262144;
    let dst = &mut *dst;
    let mut offset = 0;
    let ok = loop {
        if strm.avail_in == 0 && offset < len {
            let n = if report {
                (len - offset).min(262144)
            } else {
                len - offset
            };
            strm.next_in = src.add(offset);
            strm.avail_in = n;
            offset += n;
        }
        if dst.len == dst.cap {
            dst.reserve((len / 8).clamp(4096, 65536));
        }
        let space = dst.cap - dst.len;
        strm.next_out = dst.data.add(dst.len);
        strm.avail_out = space;
        let action = if offset == len { LZMA_FINISH } else { LZMA_RUN };
        let ret = lzma_code(&mut strm, action);
        dst.len += space - strm.avail_out;
        if report && strm.total_in > (*cb).reported {
            backend_prog_credit(cb, strm.total_in - (*cb).reported);
        }
        if ret == LZMA_STREAM_END {
            break true;
        }
        if ret != LZMA_OK {
            break false;
        }
    };
    lzma_end(&mut strm);
    if ok && !report {
        backend_prog_credit(cb, len as u64);
    }
    ok
}

pub(crate) unsafe fn lzma2_compress_buf(
    src: *mut u8,
    len: usize,
    level: i32,
    dst: *mut KramBuf,
) -> bool {
    lzma2_compress_buf_prog(
        src,
        len,
        level,
        dst,
        ptr::null_mut::<BackendProgCb>(),
        CompressionPlan {
            threads: kram_cpu_count(),
            sc: SCLASS_RAW_BINARY,
            window: 0,
        },
    )
}

// Large XZ buckets can feed the decoder straight from the archive. Keep
// checking the exact compressed length, including bytes still on disk.
// When fixed is true and dst has at least limit + LZMA_WINDOW_PAD bytes of
// capacity on Windows, borrow dst directly as the linear LZMA2 history.
unsafe fn lzma_decode_inner(
    fp: *mut _iobuf,
    src: *mut u8,
    len: usize,
    dst: *mut KramBuf,
    limit: usize,
    fixed: bool,
) -> bool {
    let dst = &mut *dst;
    if dst.len > limit {
        return false;
    }
    #[cfg(windows)]
    let use_window = fixed
        && dst.len == 0
        && !dst.data.is_null()
        && limit
            .checked_add(LZMA_WINDOW_PAD)
            .is_some_and(|need| dst.cap >= need);
    #[cfg(not(windows))]
    let _ = fixed;

    let mut stream: lzma_stream = core::mem::zeroed();
    #[cfg(windows)]
    let mut window: KramLzmaWindow = core::mem::zeroed();
    let init_ret = {
        #[cfg(windows)]
        {
            if use_window {
                kram_window_decoder(&mut stream, &mut window, dst.data, limit)
            } else {
                lzma_stream_decoder(&mut stream, 128 << 20, 0)
            }
        }
        #[cfg(not(windows))]
        {
            lzma_stream_decoder(&mut stream, 128 << 20, 0)
        }
    };
    if init_ret != LZMA_OK {
        return false;
    }
    // In-memory buckets need no staging. Limit the file path to a single
    // small input block and let the decoder write straight into its bucket.
    let mut input = core::mem::MaybeUninit::<[u8; 16384]>::uninit();
    let mut left = len;
    if fp.is_null() {
        stream.next_in = src;
        stream.avail_in = len;
        left = 0;
    }
    let mut sentinel = 0;
    let ok = loop {
        if stream.avail_in == 0 && left != 0 {
            let n = left.min(16384);
            if fread(input.as_mut_ptr().cast(), 1, n, fp) != n {
                break false;
            }
            stream.next_in = input.as_mut_ptr().cast();
            stream.avail_in = n;
            left -= n;
        }
        let (data, space) = {
            #[cfg(windows)]
            {
                if use_window {
                    // One overflow byte catches streams that exceed limit.
                    (dst.data.add(dst.len), limit + 1 - dst.len)
                } else {
                    dst.decode_window(limit, &mut sentinel)
                }
            }
            #[cfg(not(windows))]
            {
                dst.decode_window(limit, &mut sentinel)
            }
        };
        stream.next_out = data;
        stream.avail_out = space;
        let action = if left == 0 { LZMA_FINISH } else { LZMA_RUN };
        let ret = lzma_code(&mut stream, action);
        let written = space - stream.avail_out;
        if written > limit - dst.len {
            break false;
        }
        dst.len += written;
        if ret == LZMA_STREAM_END {
            break left == 0 && stream.avail_in == 0;
        }
        if ret != LZMA_OK {
            break false;
        }
    };
    lzma_end(&mut stream);
    ok
}

pub(crate) unsafe fn lzma2_decode_file(
    fp: *mut _iobuf,
    len: usize,
    dst: *mut KramBuf,
    expected: usize,
) -> bool {
    lzma_decode_inner(fp, ptr::null_mut::<u8>(), len, dst, expected, true)
        && (*dst).len == expected
}

pub(crate) unsafe fn lzma2_decode_manifest(fp: *mut _iobuf, len: usize, dst: &mut KramBuf) -> bool {
    // Stream compressed metadata from disk instead of retaining a second
    // manifest. Start near the usual decoded size, keeping the hard limit.
    dst.reserve((len * 2).clamp(4096, 65536));
    lzma_decode_inner(fp, ptr::null_mut(), len, dst, 64 << 20, false)
}

unsafe fn wants_rans_compete(sc: i32) -> bool {
    sc == SCLASS_COLUMN_NUMERIC
        || sc == SCLASS_COLUMN_SMALL_IDS
        || sc == SCLASS_PIXEL_RESIDUALS
        || sc == SCLASS_FLOAT_PLANES
        || sc == SCLASS_AUDIO_RESIDUALS
        || sc == SCLASS_PREFLATE_CORR
}

unsafe fn backend_cpu_weights(
    sc: i32,
    len: usize,
    mode: i32,
    wz: *mut u64,
    wl: *mut u64,
    wr0: *mut u64,
    wr1: *mut u64,
) {
    *wz = 0u64;
    *wl = 0u64;
    *wr0 = 0u64;
    *wr1 = 0u64;
    if len == 0usize {
        return;
    }
    if sc == SCLASS_JPEG_CODED {
        *wz = 5u64;
        return;
    }
    *wz = (if mode == MODE_FAST {
        10
    } else {
        if mode == MODE_BALANCED {
            25
        } else {
            30
        }
    }) as u64;
    if mode != MODE_FAST {
        let use_lzma: bool =
            mode != MODE_BALANCED || sc != SCLASS_AUDIO_RESIDUALS && sc != SCLASS_RAW_BINARY;
        if use_lzma {
            *wl = 65u64;
        }
    }
    if wants_rans_compete(sc) {
        *wr0 = 4u64;
        if mode != MODE_FAST && len >= 256usize {
            *wr1 = 6u64;
        }
    }
}

pub(crate) unsafe fn backend_cpu_work_units(sc: i32, len: usize, mode: i32) -> u64 {
    let mut wz: u64 = 0;
    let mut wl: u64 = 0;
    let mut wr0: u64 = 0;
    let mut wr1: u64 = 0;
    backend_cpu_weights(
        sc,
        len,
        mode,
        &raw mut wz,
        &raw mut wl,
        &raw mut wr0,
        &raw mut wr1,
    );
    len as u64 * (wz + wl + wr0 + wr1) + 4096u64
}
const TRY_ZSTD: i32 = 0;
const TRY_LZMA2: i32 = 1;
const TRY_RANS_O0: i32 = 2;
const TRY_RANS_O1: i32 = 3;
const NUM_TRIALS: i32 = 4;

// Give each worker the suffix of the history the decoder will have
// at this offset. KiB-aligned cuts also preserve LZMA position contexts.
unsafe fn setup_pieces(ctx: &CpuCompetition, jobs: &mut LzmaJobs) -> bool {
    let high = ctx.mode == MODE_MAX;
    let threshold = if high || ctx.sc == SCLASS_TEXT_PROSE {
        2 << 20
    } else {
        512 << 10
    };
    if ctx.len < threshold {
        return false;
    }
    let mut opt: lzma_options_lzma = core::mem::zeroed();
    if lzma_lzma_preset(&mut opt, if high { 9 } else { 6 }) != 0 {
        return false;
    }
    opt.nice_len = if high { 96 } else { 32 };
    opt.depth = if high { 64 } else { 12 };
    let (size_kib, history_kib) = match ctx.sc {
        SCLASS_TEXT_PROSE => {
            opt.pb = if aligned_records(ctx.raw) { 4 } else { 0 };
            if high {
                opt.nice_len = 128;
                opt.depth = 80;
                (960, 1408)
            } else {
                opt.mf = LZMA_MF_BT3;
                opt.depth = 20;
                (288, 192)
            }
        }
        SCLASS_EXECUTABLE_CODE | SCLASS_EXECUTABLE_DATA => {
            if high {
                (1024, 1024)
            } else {
                opt.mf = LZMA_MF_HC4;
                opt.nice_len = 48;
                opt.depth = 20;
                if ctx.sc == SCLASS_EXECUTABLE_DATA {
                    opt.lc = 1;
                }
                (320, 192)
            }
        }
        SCLASS_PIXEL_RESIDUALS | SCLASS_FLOAT_PLANES => {
            opt.lc = 0;
            opt.pb = 0;
            if high {
                (768, 0)
            } else if ctx.sc == SCLASS_FLOAT_PLANES {
                opt.mf = LZMA_MF_HC4;
                (256, 0)
            } else {
                opt.mode = LZMA_MODE_FAST;
                opt.nice_len = 96;
                opt.depth = 32;
                (320, 192)
            }
        }
        SCLASS_XML_MARKUP | SCLASS_COLUMN_NUMERIC | SCLASS_COLUMN_SMALL_IDS if !high => {
            opt.mf = LZMA_MF_HC4;
            opt.pb = 0;
            if ctx.sc == SCLASS_COLUMN_NUMERIC {
                (256, 0)
            } else {
                (384, 128)
            }
        }
        SCLASS_AUDIO_RESIDUALS => (1024, 0),
        _ => return false,
    };
    let (step, overlap) = (size_kib << 10, history_kib << 10);
    opt.dict_size = (step + overlap) as u32;
    let count = ctx.len.div_ceil(step);
    *jobs = LzmaJobs {
        src: ctx.raw,
        len: ctx.len,
        step,
        overlap,
        options: opt,
        parts: calloc(count, size_of::<KramBuf>()).cast(),
        span: ctx.span,
        weight: ctx.candidates[TRY_LZMA2 as usize].weight,
    };
    true
}

unsafe extern "C" fn compress_candidate(index: usize, arg: *mut c_void) {
    let ctx: *mut CpuCompetition = arg.cast::<CpuCompetition>();
    let c: *mut CpuCandidate =
        (&raw mut (*ctx).candidates as *mut CpuCandidate).wrapping_add(index);
    if (*c).weight == 0 {
        return;
    }
    let mut cb: BackendProgCb = BackendProgCb {
        span: (*ctx).span,
        mult: (*c).weight,
        reported: 0u64,
        binary: (*ctx).sc == SCLASS_RAW_BINARY,
    };
    let jpeg: bool = (*ctx).sc == SCLASS_JPEG_CODED;
    let mut ok: bool = false;
    match (*c).codec {
        CODEC_ZSTD => {
            let mut level: i32 = if jpeg {
                if (*ctx).mode == MODE_FAST {
                    1
                } else {
                    9
                }
            } else {
                if (*ctx).mode == MODE_FAST {
                    3
                } else {
                    if (*ctx).mode == MODE_BALANCED {
                        15
                    } else {
                        19
                    }
                }
            };
            // On transformed streams LZMA does the deep search. Keep a
            // faster Zstd candidate to catch distant matches.
            if (*ctx).fast_zstd {
                if (*ctx).mode == MODE_MAX && (*ctx).len >= 2 << 20 {
                    level = 9;
                } else if (*ctx).mode == MODE_BALANCED && (*ctx).len >= 512 << 10 {
                    level = 4;
                }
            }
            // Balanced relies on Zstd alone for untransformed binary data.
            if cb.binary && level == 15 && (*ctx).len >= (2u32 * 1024u32 * 1024u32) as usize {
                level = 17;
            }
            ok = zstd_compress_buf_prog(
                (*ctx).raw,
                (*ctx).len,
                level,
                !jpeg && (*ctx).mode != MODE_FAST,
                &raw mut (*c).data,
                &raw mut cb,
            );
        }
        CODEC_LZMA2 => {
            ok = lzma2_compress_buf_prog(
                (*ctx).raw,
                (*ctx).len,
                if (*ctx).mode == MODE_BALANCED { 6 } else { 9 },
                &raw mut (*c).data,
                &raw mut cb,
                CompressionPlan {
                    threads: (*ctx).lzma_threads,
                    sc: (*ctx).sc,
                    window: (*ctx).window,
                },
            );
        }
        CODEC_RANS_O0 => {
            ok = rans_compress_o0_below(
                (*ctx).raw,
                (*ctx).len,
                &raw mut (*c).data,
                (*ctx).rans_limit,
            );
        }
        CODEC_RANS_O1 => {
            ok = rans_compress_o1((*ctx).raw, (*ctx).len, &raw mut (*c).data);
        }
        _ => {}
    }
    if !ok || (*c).data.len >= (*ctx).len || jpeg && (*ctx).len - (*c).data.len <= 16usize {
        buf_free(&raw mut (*c).data);
    }
    // Account for rANS and any encoder that stopped before consuming all input.
    if cb.reported < (*ctx).len as u64 {
        backend_prog_credit(&raw mut cb, (*ctx).len as u64 - cb.reported);
    }
}

unsafe fn init_competition(
    ctx: *mut CpuCompetition,
    sc: i32,
    raw: *mut u8,
    len: usize,
    mode: i32,
    span: *mut KramProgSpan,
    window: u32,
) {
    *ctx = CpuCompetition {
        raw,
        len,
        mode,
        sc,
        window,
        span,
        lzma_threads: 1,
        ..unsafe { core::mem::zeroed() }
    };
    if len == 0 {
        return;
    }
    let mut wz: u64 = 0;
    let mut wl: u64 = 0;
    let mut wr0: u64 = 0;
    let mut wr1: u64 = 0;
    backend_cpu_weights(
        sc,
        len,
        mode,
        &raw mut wz,
        &raw mut wl,
        &raw mut wr0,
        &raw mut wr1,
    );
    if (sc == SCLASS_RAW_BINARY || sc == SCLASS_AUDIO_RESIDUALS) && dense_binary(raw, len) {
        kram_prog_span_add(span, backend_cpu_work_units(sc, len, mode) - 4096u64);
        return;
    }
    if sc == SCLASS_RAW_BINARY
        && wl != 0
        && len >= (8u32 * 1024u32 * 1024u32) as usize
        && len <= u32::MAX as usize
        && !repeated_bytes(core::slice::from_raw_parts(raw, len), 2 << 20)
    {
        (*ctx).window = 2u32 * 1024u32 * 1024u32;
    }
    for (trial, (codec, weight)) in (*ctx).candidates.iter_mut().zip([
        (CODEC_ZSTD, wz),
        (CODEC_LZMA2, wl),
        (CODEC_RANS_O0, wr0),
        (CODEC_RANS_O1, wr1),
    ]) {
        trial.codec = codec;
        trial.weight = weight;
    }
}

// Keep ties deterministic regardless of the order tasks finish.
unsafe fn finish_competition(
    ctx: &mut CpuCompetition,
    out_codec: *mut i32,
    out_data: *mut KramBuf,
) {
    buf_init(out_data);
    *out_codec = CODEC_STORE;
    let mut best_len = ctx.len;
    for trial in &mut ctx.candidates {
        if trial.data.len != 0 && trial.data.len < best_len {
            ptr::swap(out_data, &mut trial.data);
            *out_codec = trial.codec;
            best_len = (*out_data).len;
        }
        buf_free(&mut trial.data);
    }
    kram_prog_span_add(ctx.span, 4096);
}

pub(crate) unsafe fn backend_compress_cpu_prog(
    plan: CompressionPlan,
    raw: *mut u8,
    len: usize,
    mode: i32,
    out_codec: *mut i32,
    out_data: *mut KramBuf,
    span: *mut KramProgSpan,
) -> bool {
    let CompressionPlan {
        sc,
        threads: mut max_threads,
        window,
    } = plan;
    let mut ctx: CpuCompetition = unsafe { core::mem::zeroed() };
    init_competition(&raw mut ctx, sc, raw, len, mode, span, window);
    let mut batch: usize = (if len > (1024u32 * 1024u32) as usize {
        TRY_RANS_O0
    } else {
        NUM_TRIALS
    }) as usize;
    let mut workers: i32 = 0;
    {
        let mut i: usize = 0;
        while i < batch {
            if (*(&raw mut ctx.candidates as *mut CpuCandidate).wrapping_add(i)).weight != 0 {
                workers += 1;
            }
            i += 1usize;
        }
    }
    if max_threads < 1 {
        max_threads = 1;
    }
    if workers > max_threads {
        workers = max_threads;
    }
    if len < 262144usize {
        workers = 1;
    }
    ctx.lzma_threads = max_threads - workers + 1;
    if workers > 1 {
        kram_parallel_for(
            batch,
            workers,
            Some(compress_candidate),
            &raw mut ctx as *mut c_void,
        );
    } else {
        batch = 0usize;
    }
    for i in batch..NUM_TRIALS as usize {
        // Only use a competitor's size once its worker has finished.
        if i == TRY_RANS_O0 as usize {
            ctx.rans_limit = ctx.candidates[TRY_ZSTD as usize].data.len;
        }
        compress_candidate(i, &raw mut ctx as *mut c_void);
    }
    finish_competition(&mut ctx, out_codec, out_data);
    true
}

unsafe extern "C" fn compare_tasks(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut CpuTask = a.cast::<CpuTask>();
    let y: *mut CpuTask = b.cast::<CpuTask>();
    ((*x).cost < (*y).cost) as i32 - ((*x).cost > (*y).cost) as i32
}

unsafe extern "C" fn run_task(i: usize, arg: *mut c_void) {
    let t: *mut CpuTask = arg.cast::<CpuTask>().wrapping_add(i);
    if !(*t).parts.is_null() {
        compress_piece((*t).index, (*t).parts);
    } else {
        compress_candidate((*t).index, (*t).ctx as *mut c_void);
    }
}

// When two large dictionaries dominate a batch, start those two searches
// first. Whichever finishes first releases its match table before both
// workers for the smaller trials start. The third callback owns that tail.
unsafe extern "C" fn run_leading_tasks(i: usize, arg: *mut c_void) {
    let &(tasks, count) = &*arg.cast::<(*mut CpuTask, usize)>();
    if i < 2 {
        run_task(i, tasks.cast());
    } else {
        kram_parallel_for(count - 2, 2, Some(run_task), tasks.add(2).cast());
    }
}

// Use one queue for the whole batch. Each worker either compresses a
// piece or tries a competing codec. The most expensive jobs start first.
pub(crate) unsafe fn backend_compress_batch(
    buckets: &[KramCpuBucket],
    mode: i32,
    span: *mut KramProgSpan,
    work_mib: u32,
) {
    // A solid batch holds up to 16 buckets. Neither array can move while
    // workers hold pointers to its entries.
    let mut trials: [CpuCompetition; 16] = core::mem::zeroed();
    let mut jobs: [LzmaJobs; 16] = core::mem::zeroed();
    let count = buckets.len();
    let mut capacity = count * NUM_TRIALS as usize;
    let mut input_bytes = 0u64;
    let mut longest_split = 0;
    let mut outputs = 0u64;
    let mut retained = 0u64;
    let mut peak = 12u64 << 20;
    for (i, b) in buckets.iter().enumerate() {
        let ctx = &mut trials[i];
        init_competition(ctx, b.sc, (*b.raw).data, (*b.raw).len, mode, span, b.window);
        input_bytes += ctx.len as u64;
        // Keep all competing outputs until the last worker stops.
        outputs += ctx.len as u64 * 4;
        let weight = ctx.candidates[TRY_LZMA2 as usize].weight;
        if weight == 0 {
            continue;
        }
        ctx.fast_zstd = b.sc != SCLASS_RAW_BINARY;
        let j = &mut jobs[i];
        if !setup_pieces(ctx, j) {
            let window = if ctx.window == 0 {
                ctx.len
            } else {
                ctx.len.min(ctx.window as usize)
            };
            retained += window as u64 * 16;
            continue;
        }
        if j.parts.is_null() {
            kram_prog_span_add(span, ctx.len as u64 * weight);
            ctx.candidates[TRY_LZMA2 as usize].weight = 0;
            ctx.fast_zstd = false;
            continue;
        }
        let pieces = j.len.div_ceil(j.step);
        longest_split = longest_split.max(pieces);
        capacity += pieces;
        let mut filters = [
            lzma_filter {
                id: 33,
                options: (&raw mut j.options).cast(),
            },
            lzma_filter {
                id: u64::MAX,
                options: ptr::null_mut(),
            },
        ];
        peak = peak.max(lzma_raw_encoder_memusage(filters.as_mut_ptr()));
    }
    // Unpacked documents and images compress so well that their outputs stay
    // far below this estimate. Always leave a quarter for the search tables.
    retained += outputs.min(u64::from(work_mib) * (768 << 10));

    // Each LZMA search needs a large private table. Small batches can
    // use fewer workers unless that would serialize pieces of the same
    // stream. Scale larger batches with input size. Max keeps longer
    // histories. CPU and memory limits always take priority.
    let (per_worker, ceiling) = if mode == MODE_MAX {
        (1280 << 10, 20)
    } else {
        (768 << 10, 30)
    };
    let base = longest_split.clamp(8, if mode == MODE_BALANCED { 14 } else { 12 }) as u64;
    let searches = input_bytes.div_ceil(per_worker).clamp(base, ceiling);
    let budget = u64::from(work_mib) << 20;
    let workers = (budget.saturating_sub(retained) / peak).clamp(1, searches) as i32;

    let mut tasks = alloc::vec::Vec::new();
    let queued = tasks.try_reserve_exact(capacity).is_ok();
    for i in 0..count {
        let ctx = &raw mut trials[i];
        let parts = &raw mut jobs[i];
        for k in 0..NUM_TRIALS as usize {
            let c = (*ctx).candidates[k];
            if c.weight == 0 {
                continue;
            }
            if c.codec == CODEC_LZMA2 && !(*parts).parts.is_null() {
                let j = &*parts;
                for index in 0..j.len.div_ceil(j.step) {
                    let offset = index * j.step;
                    // Warming a history is cheaper than encoding new bytes.
                    let mut cost = (j.len - offset).min(j.step) + offset.min(j.overlap) / 2;
                    if mode == MODE_BALANCED && (*ctx).sc == SCLASS_PIXEL_RESIDUALS {
                        // Even short residual runs need a lot of match probes.
                        cost *= 2;
                    } else if (*ctx).sc == SCLASS_FLOAT_PLANES {
                        if mode == MODE_BALANCED && cost >= 128 << 10 {
                            // Uniform low bytes tend to be stored directly.
                            // Queue the other planes early so a slow match
                            // search is never the last job to start.
                            let sample = core::slice::from_raw_parts(j.src.add(offset), 16 << 10);
                            cost = if even_distribution(sample) {
                                cost / 8
                            } else {
                                cost * 5 / 4
                            };
                        } else {
                            cost = cost * 2 / 3;
                        }
                    }
                    if queued {
                        tasks.push(CpuTask {
                            ctx,
                            parts,
                            index,
                            cost,
                        });
                    } else {
                        compress_piece(index, parts);
                    }
                }
            } else if queued {
                let len = (*ctx).len;
                let cost = match c.codec {
                    // The full optimal parser can outlast an LZMA search.
                    CODEC_ZSTD if mode == MODE_MAX && longest_split == 0 => len * 2,
                    CODEC_ZSTD => len / 16,
                    CODEC_RANS_O0 | CODEC_RANS_O1 => len / 32,
                    _ => len,
                };
                tasks.push(CpuTask {
                    ctx,
                    parts: ptr::null_mut(),
                    index: k,
                    cost,
                });
            } else {
                compress_candidate(k, ctx.cast());
            }
        }
    }
    if !tasks.is_empty() {
        qsort(
            tasks.as_mut_ptr().cast(),
            tasks.len(),
            size_of::<CpuTask>(),
            Some(compare_tasks),
        );
        // Each task owns one piece or one codec's output. This call joins
        // all workers before their inputs, tables or results are reused.
        if mode == MODE_BALANCED
            && longest_split == 0
            && workers >= 3
            && kram_cpu_count() >= 3
            && tasks.len() > 2
            && tasks[1].cost >= 1 << 20
            && tasks[0].cost + tasks[1].cost >= input_bytes as usize * 2 / 3
        {
            let mut batch = (tasks.as_mut_ptr(), tasks.len());
            kram_parallel_for(3, 2, Some(run_leading_tasks), (&raw mut batch).cast());
        } else {
            // If two optimal searches dominate, reuse one more worker for
            // the smaller trials instead of allocating all dictionaries at once.
            let workers = if mode == MODE_MAX
                && longest_split == 0
                && tasks.len() > 3
                && tasks[1].cost >= 2 << 20
                && tasks[0].cost + tasks[1].cost >= input_bytes as usize * 4 / 3
            {
                workers.min(3)
            } else {
                workers
            };
            kram_parallel_for(
                tasks.len(),
                workers,
                Some(run_task),
                tasks.as_mut_ptr().cast(),
            );
        }
    }
    drop(tasks);
    for (i, b) in buckets.iter().enumerate() {
        let j = &mut jobs[i];
        let ctx = &mut trials[i];
        if !j.parts.is_null() {
            let pieces = j.len.div_ceil(j.step);
            let zstd = ctx.candidates[TRY_ZSTD as usize].data.len;
            let limit = if zstd == 0 { j.len } else { zstd };
            wrap_pieces(
                j,
                pieces,
                limit,
                &mut ctx.candidates[TRY_LZMA2 as usize].data,
            );
            for part in core::slice::from_raw_parts_mut(j.parts, pieces) {
                buf_free(part);
            }
            free(j.parts.cast());
        }
        finish_competition(ctx, b.codec, b.packed);
    }
}

pub(crate) unsafe fn backend_compress_cpu(
    sc: i32,
    raw: *mut u8,
    len: usize,
    mode: i32,
    out_codec: *mut i32,
    out_data: *mut KramBuf,
) -> bool {
    if !backend_compress_cpu_prog(
        CompressionPlan {
            sc,
            threads: kram_cpu_count(),
            window: 0,
        },
        raw,
        len,
        mode,
        out_codec,
        out_data,
        ptr::null_mut::<KramProgSpan>(),
    ) {
        return false;
    }
    if *out_codec == CODEC_STORE {
        buf_append(out_data, raw.cast::<c_void>(), len);
    }
    true
}

pub(crate) unsafe fn zstd_decompress_buf(src: *mut u8, len: usize, dst: *mut KramBuf) -> bool {
    zstd_decode(src, len, dst, (256u32 * 1024u32 * 1024u32) as usize)
}

pub(crate) unsafe fn lzma2_decompress_buf(src: *mut u8, len: usize, dst: *mut KramBuf) -> bool {
    lzma_decode_inner(
        ptr::null_mut::<_iobuf>(),
        src,
        len,
        dst,
        (256u32 * 1024u32 * 1024u32) as usize,
        false,
    )
}

pub(crate) unsafe fn backend_decompress_cpu(
    codec: i32,
    comp: *mut u8,
    len: usize,
    out_raw: *mut KramBuf,
    limit: usize,
) -> bool {
    if (*out_raw).len != 0 {
        return false;
    }
    match codec {
        CODEC_STORE => {
            if len > limit {
                return false;
            }
            buf_append(out_raw, comp.cast::<c_void>(), len);
            true
        }
        CODEC_ZSTD => zstd_decode(comp, len, out_raw, limit),
        CODEC_LZMA2 => lzma_decode_inner(ptr::null_mut::<_iobuf>(), comp, len, out_raw, limit, true),
        CODEC_RANS_O0 | CODEC_RANS_O1 => {
            rans_decode(comp, len, out_raw, codec == CODEC_RANS_O1, limit)
        }
        _ => false,
    }
}

#[cfg(test)]
#[test]
fn short_search_requires_two_repetitive_samples() {
    let mut src = alloc::vec![0; 2 << 20];
    let mut dst = KramBuf::EMPTY;
    unsafe {
        let ctx = ZSTD_createCCtx();
        assert!(!ctx.is_null());
        assert!(repetitive_records(
            ctx,
            src.as_mut_ptr(),
            src.len(),
            &mut dst
        ));
        let mut rng = 8137u32;
        let last = src.len() * 3 / 4;
        for b in &mut src[last..] {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            *b = rng as u8;
        }
        assert!(!repetitive_records(
            ctx,
            src.as_mut_ptr(),
            src.len(),
            &mut dst
        ));
        assert_eq!(dst.len, 0);
        ZSTD_freeCCtx(ctx);
        buf_free(&mut dst);
    }
}

#[cfg(test)]
#[test]
fn literal_lzma2_pieces_mix_with_compressed_pieces() {
    const WIDTH: usize = 256 << 10;
    let mut data = alloc::vec![0u8; 2 * WIDTH + 73];
    let mut seed = 7859u32;
    for byte in &mut data[WIDTH..2 * WIDTH] {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        *byte = seed as u8;
    }
    let mut parts = [KramBuf::EMPTY; 3];
    let mut jobs: LzmaJobs = unsafe { core::mem::zeroed() };
    jobs.src = data.as_mut_ptr();
    jobs.len = data.len();
    jobs.step = WIDTH;
    jobs.parts = parts.as_mut_ptr();
    unsafe {
        assert_eq!(lzma_lzma_preset(&mut jobs.options, 6), 0);
        jobs.options.mf = LZMA_MF_HC4;
        jobs.options.dict_size = WIDTH as u32;
        for i in 0..3 {
            compress_piece(i, &mut jobs);
        }
        assert_eq!(parts[1].len, WIDTH + 4 * 3 + 1);
        assert_eq!(&parts[1].bytes()[..3], &[1, 255, 255]);
        let mut packed = KramBuf::EMPTY;
        let mut restored = KramBuf::EMPTY;
        assert!(wrap_pieces(&mut jobs, 3, data.len(), &mut packed));
        assert!(lzma2_decompress_buf(packed.data, packed.len, &mut restored));
        assert_eq!(restored.bytes(), data);
        for buf in &mut parts {
            buf_free(buf);
        }
        buf_free(&mut restored);
        buf_free(&mut packed);
    }
}

#[cfg(all(test, windows))]
#[test]
fn borrowed_windows_match_raw_lzma2() {
    // Mix incompressible chunks, long matches spanning the history boundary
    // and a nonzero tail that the match finder must ignore.
    let mut seed = 12345u32;
    let mut bytes = vec![0u8; 320 * 1024 + 8];
    for i in 0..bytes.len() {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        bytes[i] = if (65536..166000).contains(&i) {
            bytes[i - 8192]
        } else {
            seed as u8
        };
    }
    let original = bytes.clone();
    for history in [0, 1, 71, 72, 65536, 98303] {
        let n = bytes.len() - history - 8;
        let mut expected = vec![0; n + 1024];
        let mut result = expected.clone();
        unsafe {
            let mut opt = core::mem::zeroed();
            assert_eq!(lzma_lzma_preset(&mut opt, 6), 0);
            opt.dict_size = (n + history) as u32;
            opt.nice_len = 72;
            if history > 0 {
                opt.preset_dict = bytes.as_mut_ptr();
                opt.preset_dict_size = history as u32;
            }
            let mut filters = [
                lzma_filter {
                    id: 33,
                    options: (&raw mut opt).cast(),
                },
                lzma_filter {
                    id: u64::MAX,
                    options: ptr::null_mut(),
                },
            ];
            let input = bytes.as_mut_ptr().add(history);
            let mut len = 0;
            assert_eq!(
                lzma_raw_buffer_encode(
                    filters.as_mut_ptr(),
                    ptr::null_mut(),
                    input,
                    n,
                    expected.as_mut_ptr(),
                    &mut len,
                    expected.len()
                ),
                LZMA_OK
            );
            let mut written = 0;
            let mut encode = |available, cap| {
                kram_lzma2_piece(
                    &opt,
                    input,
                    n,
                    available,
                    result.as_mut_ptr(),
                    &mut written,
                    cap,
                )
            };
            assert_ne!(encode(n, n + 1024), LZMA_OK);
            assert_eq!(encode(n + 8, 32), LZMA_BUF_ERROR);
            assert_eq!(encode(n + 8, n + 1024), LZMA_OK);
            assert_eq!(written, len);
            assert_eq!(&result[..written], &expected[..len]);
            assert_eq!(bytes, original);
        }
    }
}

#[cfg(test)]
#[test]
fn tuned_backend_probes_match_scalar_references() {
    for n in [0usize, 1, 2, 7, 8, 9, 14, 15, 16, 17, 1025] {
        let mut data = alloc::vec::Vec::with_capacity(n);
        for i in 0..n {
            data.push(((i * 13 + (i >> 3)) & 255) as u8);
        }
        let mut ref_counts = alloc::vec![0u64; 65536];
        for pair in data.array_windows::<2>() {
            ref_counts[usize::from(u16::from_le_bytes(*pair))] += 1;
        }
        let expected: u64 = ref_counts.iter().map(|&c| c * c).sum();
        assert_eq!(pair_squares(&data), Some(expected));
    }

    let ref_repeated = |data: &[u8], distance: usize| -> bool {
        const SLOTS: usize = 1 << 18;
        let width = if distance == 0 { 8 } else { 32 };
        if data.len() < width {
            return false;
        }
        let mut seen = alloc::vec![0u32; SLOTS];
        let mut mask = 31u64;
        while data.len() / (mask as usize + 1) > SLOTS {
            mask = 2 * mask + 1;
        }
        for (i, word) in data[..data.len() - width + 8]
            .array_windows::<8>()
            .enumerate()
        {
            let hash = u64::from_le_bytes(*word).wrapping_mul(11400714785074694791);
            if (hash >> 32) & mask != 0 {
                continue;
            }
            let slot = &mut seen[(hash >> 46) as usize];
            if *slot != 0 {
                let earlier = *slot as usize - 1;
                if i - earlier >= distance && data[earlier..earlier + width] == data[i..i + width]
                {
                    return true;
                }
            }
            *slot = (i + 1) as u32;
        }
        false
    };

    let mut buf = alloc::vec![0u8; 1024];
    let mut seed = 0x1234_5678_9abc_def1u64;
    for b in &mut buf {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *b = (seed >> 56) as u8;
    }
    for n in [0usize, 7, 8, 9, 11, 12, 31, 32, 33, 35, 36, 1024] {
        assert_eq!(repeated_bytes(&buf[..n], 0), ref_repeated(&buf[..n], 0));
        assert_eq!(repeated_bytes(&buf[..n], 64), ref_repeated(&buf[..n], 64));
    }
    let slice = &mut buf[..];
    for k in 0..64 {
        slice[512 + k] = slice[64 + k];
    }
    assert!(repeated_bytes(slice, 0) && ref_repeated(slice, 0));
    assert!(repeated_bytes(slice, 64) && ref_repeated(slice, 64));
    assert!(!repeated_bytes(slice, 600) && !ref_repeated(slice, 600));

    let mut rec = alloc::vec![b'a'; 65536];
    unsafe {
        assert!(!aligned_records(rec.as_mut_ptr()));
    }
    for i in 0..65536 {
        if (i & 15) == 15 {
            rec[i] = b'\n';
        }
    }
    unsafe {
        assert!(aligned_records(rec.as_mut_ptr()));
    }
    for i in 0..65536 {
        rec[i] = if i % 17 == 0 { b'\n' } else { b'x' };
    }
    unsafe {
        assert!(!aligned_records(rec.as_mut_ptr()));
    }
}

#[cfg(all(test, windows))]
#[test]
fn kram_window_decoder_round_trips_and_guards() {
    const LZMA_FULL_FLUSH: i32 = 2;
    const LZMA_FILTER_DELTA: u64 = 0x03;
    const LZMA_FILTER_X86: u64 = 0x04;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct LzmaOptionsDelta {
        kind: i32,
        dist: u32,
        reserved_int: [u32; 4],
        reserved_ptr: [*mut c_void; 2],
    }

    unsafe fn decode_window_fixed(comp: &[u8], limit: usize) -> Option<alloc::vec::Vec<u8>> {
        let cap = limit + LZMA_WINDOW_PAD;
        let ptr = malloc(cap).cast::<u8>();
        assert!(!ptr.is_null());
        let mut out = KramBuf {
            data: ptr,
            len: 0,
            cap,
        };
        let ok = backend_decompress_cpu(
            CODEC_LZMA2,
            comp.as_ptr().cast_mut(),
            comp.len(),
            &mut out,
            limit,
        );
        let res = if ok {
            Some(out.bytes().to_vec())
        } else {
            None
        };
        buf_free(&mut out);
        res
    }

    unsafe fn wrap_raw_lzma2_xz(
        raw_lzma2: &[u8],
        raw_len: usize,
        header_dict_size: u32,
    ) -> alloc::vec::Vec<u8> {
        let mut opt: lzma_options_lzma = core::mem::zeroed();
        assert_eq!(lzma_lzma_preset(&mut opt, 6), 0);
        opt.dict_size = header_dict_size;
        let mut filters = [
            lzma_filter {
                id: 33,
                options: (&raw mut opt).cast(),
            },
            lzma_filter {
                id: u64::MAX,
                options: ptr::null_mut(),
            },
        ];
        let mut block: lzma_block = core::mem::zeroed();
        block.filters = filters.as_mut_ptr();
        block.uncompressed_size = raw_len as u64;
        block.compressed_size = raw_lzma2.len() as u64;
        assert_eq!(lzma_block_header_size(&mut block), LZMA_OK);

        let mut flags: lzma_stream_flags = core::mem::zeroed();
        let mut header = [0u8; 12];
        let mut bh = [0u8; 1024];
        assert_eq!(lzma_stream_header_encode(&mut flags, header.as_mut_ptr()), LZMA_OK);
        assert_eq!(lzma_block_header_encode(&mut block, bh.as_mut_ptr()), LZMA_OK);

        let index = lzma_index_init(ptr::null_mut());
        assert!(!index.is_null());
        assert_eq!(
            lzma_index_append(
                index,
                ptr::null_mut(),
                lzma_block_unpadded_size(&mut block),
                raw_len as u64,
            ),
            LZMA_OK
        );
        let mut record = [0u8; 64];
        let mut index_len = 0;
        assert_eq!(
            lzma_index_buffer_encode(index, record.as_mut_ptr(), &mut index_len, record.len()),
            LZMA_OK
        );
        lzma_index_end(index, ptr::null_mut());

        flags.backward_size = index_len as u64;
        let mut footer = [0u8; 12];
        assert_eq!(lzma_stream_footer_encode(&mut flags, footer.as_mut_ptr()), LZMA_OK);

        let mut xz = alloc::vec::Vec::new();
        xz.extend_from_slice(&header);
        xz.extend_from_slice(&bh[..block.header_size as usize]);
        xz.extend_from_slice(raw_lzma2);
        while (xz.len() & 3) != 0 {
            xz.push(0);
        }
        xz.extend_from_slice(&record[..index_len]);
        xz.extend_from_slice(&footer);
        xz
    }

    // 1. Valid round-trips across multiple dict sizes (4 KiB..1 MiB), including
    // payloads larger than dict_size so full > history in the linear window.
    let mut seed = 0x51a7_c3e9u32;
    let mut payload = alloc::vec![0u8; 192 * 1024];
    for i in 0..payload.len() {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        payload[i] = if i >= 4096 && (i & 511) < 200 {
            payload[i - 3072]
        } else if i >= 65536 && (i & 1023) < 128 {
            payload[i - 49152]
        } else {
            seed as u8
        };
    }

    unsafe {
        for dict_size in [4096u32, 16384, 65536, 262144, 1 << 20] {
            let mut opt: lzma_options_lzma = core::mem::zeroed();
            assert_eq!(lzma_lzma_preset(&mut opt, 6), 0);
            opt.dict_size = dict_size;
            let mut filters = [
                lzma_filter {
                    id: 33,
                    options: (&raw mut opt).cast(),
                },
                lzma_filter {
                    id: u64::MAX,
                    options: ptr::null_mut(),
                },
            ];
            let mut comp = alloc::vec![0u8; lzma_stream_buffer_bound(payload.len())];
            let mut comp_len = 0;
            assert_eq!(
                lzma_stream_buffer_encode(
                    filters.as_mut_ptr(),
                    LZMA_CHECK_NONE,
                    ptr::null_mut(),
                    payload.as_ptr().cast_mut(),
                    payload.len(),
                    comp.as_mut_ptr(),
                    &mut comp_len,
                    comp.len(),
                ),
                LZMA_OK
            );
            comp.truncate(comp_len);
            assert_eq!(
                decode_window_fixed(&comp, payload.len()).as_deref(),
                Some(payload.as_slice())
            );
        }

        // Empty payload and 1-byte overflow check at limit = 0.
        let mut opt0: lzma_options_lzma = core::mem::zeroed();
        assert_eq!(lzma_lzma_preset(&mut opt0, 6), 0);
        opt0.dict_size = 4096;
        let mut filters0 = [
            lzma_filter {
                id: 33,
                options: (&raw mut opt0).cast(),
            },
            lzma_filter {
                id: u64::MAX,
                options: ptr::null_mut(),
            },
        ];
        let mut empty_xz = alloc::vec![0u8; 256];
        let mut empty_len = 0;
        assert_eq!(
            lzma_stream_buffer_encode(
                filters0.as_mut_ptr(),
                LZMA_CHECK_NONE,
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                empty_xz.as_mut_ptr(),
                &mut empty_len,
                empty_xz.len(),
            ),
            LZMA_OK
        );
        empty_xz.truncate(empty_len);
        assert_eq!(decode_window_fixed(&empty_xz, 0).as_deref(), Some(&[][..]));

        let one_byte = [0xA5u8];
        let mut one_xz = alloc::vec![0u8; 256];
        let mut one_len = 0;
        assert_eq!(
            lzma_stream_buffer_encode(
                filters0.as_mut_ptr(),
                LZMA_CHECK_NONE,
                ptr::null_mut(),
                one_byte.as_ptr().cast_mut(),
                1,
                one_xz.as_mut_ptr(),
                &mut one_len,
                one_xz.len(),
            ),
            LZMA_OK
        );
        one_xz.truncate(one_len);
        assert_eq!(decode_window_fixed(&one_xz, 0), None);
        assert_eq!(
            decode_window_fixed(&one_xz, 1).as_deref(),
            Some(&one_byte[..])
        );

        // 2a. Multi-XZ-block stream via LZMA_FULL_FLUSH.
        let multi_src = &payload[..70000];
        let mut opt_multi: lzma_options_lzma = core::mem::zeroed();
        assert_eq!(lzma_lzma_preset(&mut opt_multi, 6), 0);
        opt_multi.dict_size = 16384;
        let mut filters_multi = [
            lzma_filter {
                id: 33,
                options: (&raw mut opt_multi).cast(),
            },
            lzma_filter {
                id: u64::MAX,
                options: ptr::null_mut(),
            },
        ];
        let mut strm: lzma_stream = core::mem::zeroed();
        assert_eq!(
            lzma_stream_encoder(&mut strm, filters_multi.as_mut_ptr(), LZMA_CHECK_NONE),
            LZMA_OK
        );
        let mut multi_xz = alloc::vec![0u8; lzma_stream_buffer_bound(multi_src.len()) + 4096];
        strm.next_out = multi_xz.as_mut_ptr();
        strm.avail_out = multi_xz.len();
        let parts = [
            &multi_src[..19999],
            &multi_src[19999..45001],
            &multi_src[45001..],
        ];
        for (idx, part) in parts.iter().enumerate() {
            strm.next_in = part.as_ptr().cast_mut();
            strm.avail_in = part.len();
            let action = if idx + 1 == parts.len() {
                LZMA_FINISH
            } else {
                LZMA_FULL_FLUSH
            };
            loop {
                let ret = lzma_code(&mut strm, action);
                if ret == LZMA_STREAM_END {
                    break;
                }
                assert_eq!(ret, LZMA_OK);
            }
        }
        let multi_len = multi_xz.len() - strm.avail_out;
        lzma_end(&mut strm);
        multi_xz.truncate(multi_len);
        assert_eq!(
            decode_window_fixed(&multi_xz, multi_src.len()).as_deref(),
            Some(multi_src)
        );

        // 2b. In-block LZMA2 dictionary reset: rebase without clobbering the
        // preceding nonzero byte and with dict_get0 returning 0 after reset.
        let mut p1 = payload[..8192].to_vec();
        p1[8191] = 0xFF;
        let p2 = payload[8192..16384].to_vec();
        let mut raw1 = alloc::vec![0u8; 16384];
        let mut raw2 = alloc::vec![0u8; 16384];
        let (mut len1, mut len2) = (0, 0);
        assert_eq!(
            lzma_raw_buffer_encode(
                filters_multi.as_mut_ptr(),
                ptr::null_mut(),
                p1.as_mut_ptr(),
                p1.len(),
                raw1.as_mut_ptr(),
                &mut len1,
                raw1.len(),
            ),
            LZMA_OK
        );
        assert_eq!(
            lzma_raw_buffer_encode(
                filters_multi.as_mut_ptr(),
                ptr::null_mut(),
                p2.as_ptr().cast_mut(),
                p2.len(),
                raw2.as_mut_ptr(),
                &mut len2,
                raw2.len(),
            ),
            LZMA_OK
        );
        let mut combined_raw = alloc::vec::Vec::with_capacity(len1 - 1 + len2);
        combined_raw.extend_from_slice(&raw1[..len1 - 1]);
        combined_raw.extend_from_slice(&raw2[..len2]);
        let reset_xz = wrap_raw_lzma2_xz(&combined_raw, p1.len() + p2.len(), 16384);
        let mut expected_reset = p1.clone();
        expected_reset.extend_from_slice(&p2);
        assert_eq!(
            decode_window_fixed(&reset_xz, expected_reset.len()).as_deref(),
            Some(expected_reset.as_slice())
        );

        // 3. Invalid back-reference distance beyond advertised dict_size.
        let mut dist_data = alloc::vec![0u8; 16384];
        let mut s = 0x9e37_79b9u32;
        for b in &mut dist_data[..8192] {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            *b = s as u8;
        }
        dist_data.copy_within(0..8192, 8192);
        let mut opt_big: lzma_options_lzma = core::mem::zeroed();
        assert_eq!(lzma_lzma_preset(&mut opt_big, 6), 0);
        opt_big.dict_size = 65536;
        let mut filters_big = [
            lzma_filter {
                id: 33,
                options: (&raw mut opt_big).cast(),
            },
            lzma_filter {
                id: u64::MAX,
                options: ptr::null_mut(),
            },
        ];
        let mut raw_dist = alloc::vec![0u8; 32768];
        let mut raw_dist_len = 0;
        assert_eq!(
            lzma_raw_buffer_encode(
                filters_big.as_mut_ptr(),
                ptr::null_mut(),
                dist_data.as_mut_ptr(),
                dist_data.len(),
                raw_dist.as_mut_ptr(),
                &mut raw_dist_len,
                raw_dist.len(),
            ),
            LZMA_OK
        );
        raw_dist.truncate(raw_dist_len);
        assert!(raw_dist.len() < 10000);
        let bad_dict_xz = wrap_raw_lzma2_xz(&raw_dist, dist_data.len(), 4096);
        let good_dict_xz = wrap_raw_lzma2_xz(&raw_dist, dist_data.len(), 65536);
        let mut ring_out = KramBuf::EMPTY;
        assert!(!lzma2_decompress_buf(
            bad_dict_xz.as_ptr().cast_mut(),
            bad_dict_xz.len(),
            &mut ring_out
        ));
        buf_free(&mut ring_out);
        assert_eq!(decode_window_fixed(&bad_dict_xz, dist_data.len()), None);
        assert_eq!(
            decode_window_fixed(&good_dict_xz, dist_data.len()).as_deref(),
            Some(dist_data.as_slice())
        );

        // 4. Output exceeding limit by 1 byte.
        assert_eq!(decode_window_fixed(&good_dict_xz, dist_data.len() - 1), None);

        // 5. Truncated inputs.
        for trunc in [0usize, 1, 12, good_dict_xz.len() / 2, good_dict_xz.len() - 1] {
            assert_eq!(
                decode_window_fixed(&good_dict_xz[..trunc], dist_data.len()),
                None
            );
        }

        // 6. Multi-filter chains (BCJ x86 + LZMA2 and Delta + LZMA2) fall back cleanly.
        let mut chain_data = alloc::vec![0u8; 32768];
        for (i, b) in chain_data.iter_mut().enumerate() {
            *b = match i % 16 {
                0 => 0xE8,
                5 => 0xE9,
                _ => ((i / 4) as u8).wrapping_mul(3),
            };
        }
        let mut opt_chain: lzma_options_lzma = core::mem::zeroed();
        assert_eq!(lzma_lzma_preset(&mut opt_chain, 6), 0);
        opt_chain.dict_size = 32768;

        let mut bcj_filters = [
            lzma_filter {
                id: LZMA_FILTER_X86,
                options: ptr::null_mut(),
            },
            lzma_filter {
                id: 33,
                options: (&raw mut opt_chain).cast(),
            },
            lzma_filter {
                id: u64::MAX,
                options: ptr::null_mut(),
            },
        ];
        let mut bcj_xz = alloc::vec![0u8; lzma_stream_buffer_bound(chain_data.len())];
        let mut bcj_len = 0;
        assert_eq!(
            lzma_stream_buffer_encode(
                bcj_filters.as_mut_ptr(),
                LZMA_CHECK_NONE,
                ptr::null_mut(),
                chain_data.as_mut_ptr(),
                chain_data.len(),
                bcj_xz.as_mut_ptr(),
                &mut bcj_len,
                bcj_xz.len(),
            ),
            LZMA_OK
        );
        bcj_xz.truncate(bcj_len);
        assert_eq!(
            decode_window_fixed(&bcj_xz, chain_data.len()).as_deref(),
            Some(chain_data.as_slice())
        );

        let mut delta_opt = LzmaOptionsDelta {
            kind: 0,
            dist: 4,
            reserved_int: [0; 4],
            reserved_ptr: [ptr::null_mut(); 2],
        };
        let mut delta_filters = [
            lzma_filter {
                id: LZMA_FILTER_DELTA,
                options: (&raw mut delta_opt).cast(),
            },
            lzma_filter {
                id: 33,
                options: (&raw mut opt_chain).cast(),
            },
            lzma_filter {
                id: u64::MAX,
                options: ptr::null_mut(),
            },
        ];
        let mut delta_xz = alloc::vec![0u8; lzma_stream_buffer_bound(chain_data.len())];
        let mut delta_len = 0;
        assert_eq!(
            lzma_stream_buffer_encode(
                delta_filters.as_mut_ptr(),
                LZMA_CHECK_NONE,
                ptr::null_mut(),
                chain_data.as_mut_ptr(),
                chain_data.len(),
                delta_xz.as_mut_ptr(),
                &mut delta_len,
                delta_xz.len(),
            ),
            LZMA_OK
        );
        delta_xz.truncate(delta_len);
        assert_eq!(
            decode_window_fixed(&delta_xz, chain_data.len()).as_deref(),
            Some(chain_data.as_slice())
        );
    }
}

// A PC with little free memory has to make the same archive as any other.
// The budget may only decide how many pieces are compressed at a time.
#[cfg(test)]
#[test]
fn memory_budget_never_changes_the_compressed_bytes() {
    let mut seed = 23u32;
    let mut stream = |step: u32| -> alloc::vec::Vec<u8> {
        (0..1200 << 10)
            .map(|i: u32| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (i / step % 23 + (seed >> 29)) as u8 + b'a'
            })
            .collect()
    };
    let mut inputs = [
        (SCLASS_TEXT_PROSE, 512 << 10, stream(7)),
        (SCLASS_PIXEL_RESIDUALS, 0, stream(3)),
        (SCLASS_COLUMN_SMALL_IDS, 0, stream(1)),
        (SCLASS_STRUCTURED_TEXT, 0, stream(5)),
    ];
    for mode in [MODE_BALANCED, MODE_MAX] {
        let mut results = [32, 1024].map(|work_mib| {
            let mut raw = inputs.each_mut().map(|(_, _, bytes)| KramBuf {
                data: bytes.as_mut_ptr(),
                len: bytes.len(),
                cap: 0,
            });
            let mut codecs = [0; 4];
            let mut packed = [KramBuf::EMPTY; 4];
            let buckets: [_; 4] = core::array::from_fn(|i| KramCpuBucket {
                sc: inputs[i].0,
                raw: &raw mut raw[i],
                window: inputs[i].1,
                codec: &raw mut codecs[i],
                packed: &raw mut packed[i],
            });
            unsafe { backend_compress_batch(&buckets, mode, ptr::null_mut(), work_mib) };
            (codecs, packed)
        });
        let [small, large] = &mut results;
        assert_eq!(small.0, large.0);
        for (a, b) in small.1.iter_mut().zip(&mut large.1) {
            unsafe {
                assert!(a.len != 0 && a.bytes() == b.bytes());
                buf_free(a);
                buf_free(b);
            }
        }
    }
}
