use crate::*;
use alloc::{boxed::Box, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};
const KRAM_MAX_FILES: u32 = 500000;

// The solid path handles at most 4096 files. A batch can contain up to
// 1024. Only base files needed by later deltas outlive the current batch.
#[derive(Default)]
struct PackFileWork {
    raw: KramBuf,
    last_use: usize,
    hash: [u8; 32],
    tx: KramTxOut,
    base: Option<u16>,
    copy_distance: u16,
    ok: bool,
}

impl Drop for PackFileWork {
    fn drop(&mut self) {
        unsafe {
            buf_free(&mut self.raw);
        }
    }
}

struct NameIndex {
    name: *mut i8,
    index: usize,
}

struct ReadCtx<'a> {
    lost: &'a LostInput,
    room: &'a AtomicI64,
    files: *const KramInFile,
    work: *mut PackFileWork,
    multi_file: bool,
    span: *mut KramProgSpan,
    jobs: *const u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct BktCompCtx {
    pub(crate) classes: *mut i32,
    pub(crate) raw_bufs: *mut KramBuf,
    pub(crate) codecs: *mut i32,
    pub(crate) comp_bufs: *mut KramBuf,
    pub(crate) mode: i32,
    pub(crate) span: *mut KramProgSpan,
    pub(crate) threads: i32,
    pub(crate) order: [usize; 16],
    pub(crate) retain_neural: bool,
    pub(crate) window: [u32; 16],
    pub(crate) end: usize,
    pub(crate) spool: KramOutput,
    pub(crate) staged: [usize; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct BlockSlot {
    pub(crate) raw: KramBuf,
    pub(crate) packed: KramBuf,
    pub(crate) zstd: *mut c_void,
    pub(crate) planes: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct BlockBatch {
    lost: *const LostInput,
    pub(crate) slots: [BlockSlot; 170],
    pub(crate) full: usize,
    pub(crate) capacity: usize,
    share_blocks: bool,
    last_stream: bool,
    pub(crate) group_sizes: *mut u16,
    pub(crate) workers: i32,
    pub(crate) level: i32,
    pub(crate) mode: i32,
    pub(crate) progress: KramProgSpan,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct FolderFile {
    pub(crate) item: *mut KramInFile,
    pub(crate) name: *mut i8,
    pub(crate) ext: *mut i8,
    pub(crate) entry: *mut KramFileEntry,
    pub(crate) data: *mut u8,
    pub(crate) ok: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct FolderRead {
    lost: *const LostInput,
    large_index: usize,
    large_workers: i32,
    pub(crate) files: *mut FolderFile,
    pub(crate) progress: *mut KramProgSpan,
    remote: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PackCheck {
    pub(crate) manifest: *mut KramManifest,
    pub(crate) raw: *mut KramBuf,
    pub(crate) rejected: usize,
    pub(crate) batch: *mut BlockBatch,
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct Reader {
    pub(crate) fp: *mut _iobuf,
    pub(crate) multi: *mut KramMultiVol,
    pub(crate) size: u64,
    pub(crate) payload: u64,
    pub(crate) man: KramManifest,
    pub(crate) cache: *mut KramBuf,
    pub(crate) held: u64,
    pub(crate) largest_transform: u64,
    pub(crate) read_ahead: u64,
    pub(crate) shared_cache: u64,
    pub(crate) first: usize,
    pub(crate) decode_workers: i32,
    pub(crate) neural_decode_failed: bool,
    // Set when the archive could not be read, for example after its share was
    // lost. That is not the same as a damaged archive.
    pub(crate) unreadable: AtomicBool,
    pub(crate) reported: bool,
    pub(crate) pinned: bool,
    pub(crate) check: *mut PackCheck,
    // Only previews can stop. The reader stays usable when they do.
    pub(crate) stop: *const i32,
    pub(crate) stopped: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct DecodeBatch {
    pub(crate) reader: *mut Reader,
    pub(crate) first: usize,
    pub(crate) parallel_read: bool,
    #[cfg(windows)]
    pub(crate) handle: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct UnpackJobs {
    pub(crate) reader: *mut Reader,
    pub(crate) dir: *mut i8,
    pub(crate) indices: *mut usize,
    pub(crate) first: usize,
    pub(crate) next_copy: *const usize,
    pub(crate) failed: i32,
    pub(crate) completed: i32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct TargetKey {
    pub(crate) name: *mut u16,
    pub(crate) len: usize,
}

#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct TargetKey {
    pub(crate) name: *mut i8,
    pub(crate) len: usize,
}

// Sort by extension, then by relative path for directory locality.
unsafe extern "C" fn cmp_file_item(a: *mut c_void, b: *mut c_void) -> i32 {
    let a = (*a.cast::<KramInFile>()).rel_path;
    let b = (*b.cast::<KramInFile>()).rel_path;
    let order = _stricmp(kram_get_ext(a), kram_get_ext(b));
    if order == 0 {
        strcmp(a, b)
    } else {
        order
    }
}

// Size each phase separately. No worker or compression buffer stays alive
// between operations.
unsafe fn worker_limit(budget_mib: u32, mib_per_worker: u32, mut cap: i32) -> i32 {
    let cores: i32 = kram_cpu_count();
    if cap > cores {
        cap = cores;
    }
    let slots: u32 = budget_mib / mib_per_worker;
    if slots < cap as u32 {
        cap = slots as i32;
    }
    if cap > 0 {
        cap
    } else {
        1
    }
}

// Ask the system for all the memory a phase can need. If it cannot provide
// that, halve the bytes to hold and the workers until it can. Running out
// halfway would look like a damaged archive.
unsafe fn fit_memory(mut hold: u64, workers: &mut i32, need: impl Fn(u64, i32) -> u64) -> u64 {
    while hold >= 1 << 20 {
        // Without black_box the compiler drops this unused allocation.
        let room = core::hint::black_box(malloc(need(hold, *workers) as usize));
        free(room);
        if !room.is_null() {
            break;
        }
        hold /= 2;
        *workers = (*workers / 2).max(1);
    }
    hold
}

unsafe extern "C" fn compare_names(a: *mut c_void, b: *mut c_void) -> i32 {
    let x = &*a.cast::<NameIndex>();
    let y = &*b.cast::<NameIndex>();
    let order = _stricmp(x.name, y.name);
    if order == 0 {
        x.index.cmp(&y.index) as i32
    } else {
        order
    }
}

unsafe fn find_delta_bases(files: &[KramInFile], work: &mut [PackFileWork]) {
    if files.len() < 2 {
        return;
    }
    let mut names = Vec::new();
    if names.try_reserve_exact(files.len()).is_err() {
        return;
    }
    for (index, file) in files.iter().enumerate() {
        names.push(NameIndex {
            name: kram_get_basename(file.rel_path),
            index,
        });
    }
    qsort(
        names.as_mut_ptr().cast(),
        names.len(),
        size_of::<NameIndex>(),
        Some(compare_names),
    );
    let mut first = &names[0];
    for next in &names[1..] {
        if _stricmp(first.name, next.name) != 0 {
            first = next;
            continue;
        }
        let (i, j) = (next.index, first.index);
        let (a, b) = (files[i].size, files[j].size);
        if a != 0 && b != 0 && a <= b * 3 && b <= a * 3 {
            work[i].base = Some(j as u16);
            work[j].last_use = i;
        }
    }
}

unsafe fn report_unreadable(file: &KramInFile) {
    fprintf!(
        error_stream(),
        cstr!("Error reading file: %s\n"),
        file.full_path
    );
}

unsafe extern "C" fn par_read_hash(index: usize, arg: *mut c_void) {
    let ctx = &*arg.cast::<ReadCtx>();
    if ctx.lost.file().is_some() {
        return;
    }
    let i = usize::from(*ctx.jobs.add(index));
    let file = &*ctx.files.add(i);
    let w = &mut *ctx.work.add(i);
    w.ok = read_input(file, &mut w.raw);
    if w.ok {
        kram_blake3(w.raw.data, w.raw.len, w.hash.as_mut_ptr());
    } else {
        ctx.lost.check(file);
    }
    kram_prog_span_add(ctx.span, file.size + 4096);
}

// A worker writes only its own transform. The raw bytes and hashes of
// delta bases remain read-only until the batch has joined.
unsafe extern "C" fn par_transform(index: usize, arg: *mut c_void) {
    let ctx = &*arg.cast::<ReadCtx>();
    let i = usize::from(*ctx.jobs.add(index));
    let file = &*ctx.files.add(i);
    let w = ctx.work.add(i);
    let mut delta = false;
    if let Some(id) = (*w).base {
        let base = ctx.work.add(usize::from(id));
        if (*w).hash != (*base).hash {
            delta = tx_delta_forward(
                u32::from(id),
                (*base).raw.data,
                (*base).raw.len,
                (*w).raw.data,
                (*w).raw.len,
                &raw mut (*w).tx,
            );
        }
    }
    if !delta {
        let mut room = Allowance::new((*w).raw.len, ctx.room);
        tx_forward(
            file.rel_path,
            &raw mut (*w).raw,
            0,
            (*w).last_use != 0,
            &mut room,
            &raw mut (*w).tx,
        );
    }
    // No other worker can borrow this input unless it is a delta base.
    if (*w).last_use == 0 {
        buf_free(&raw mut (*w).raw);
    }
    scan_transform(&mut (*w).tx, ctx.multi_file, true);
    kram_prog_span_add(ctx.span, file.size + 4096);
}

// Count the next files that can run side by side because their limits fit in
// what is left. A single file may ask for more. It then takes all of it, and
// everything after that stays packed.
unsafe fn sure_to_fit(jobs: &[u16], work: &[PackFileWork], left: i64) -> usize {
    let starts: [&[u8]; 4] = [b"PK\x03\x04", &[31, 139], b"%PDF", b"\x89PNG"];
    let mut left = usize::try_from(left).unwrap_or(usize::MAX);
    let mut count = 0;
    for &id in jobs {
        let data = work[usize::from(id)].raw.bytes();
        if starts.iter().any(|&start| data.starts_with(start)) {
            let most = Allowance::most(data.len());
            if most > left && count != 0 {
                break;
            }
            left = left.saturating_sub(most);
        }
        count += 1;
    }
    count
}

unsafe fn same_transform(files: &[KramInFile], work: &[PackFileWork], i: usize, j: usize) -> bool {
    let (a, b) = (&work[i], &work[j]);
    if a.raw.len != b.raw.len || a.hash != b.hash {
        return false;
    }
    // Matching the base itself always takes the ordinary transform path.
    // A delta can be shared only if it refers to the same earlier file.
    let base = |w: &PackFileWork| w.base.filter(|&id| w.hash != work[usize::from(id)].hash);
    if base(a) != base(b) {
        return false;
    }
    let (x, y) = (files[i].rel_path, files[j].rel_path);
    let ext = |path| core::ffi::CStr::from_ptr(kram_get_ext(path)).to_bytes();
    if !ext(x).eq_ignore_ascii_case(ext(y)) {
        return false;
    }
    // Gzip can infer the inner name from its outer path, using a 512 byte buffer.
    if a.raw.bytes().starts_with(&[31, 139])
        && (strlen(x) >= 512
            || strlen(y) >= 512
            || strlen(kram_get_basename(x)) <= 6
            || strcmp(kram_get_basename(x), kram_get_basename(y)) != 0)
    {
        return false;
    }
    a.raw.bytes() == b.raw.bytes()
}

impl KramTxNode {
    fn stream_bytes(&self) -> u64 {
        self.streams.iter().map(|s| s.raw_len).sum::<u64>()
            + self.children.iter().map(Self::stream_bytes).sum::<u64>()
    }
}

// References are local to the current batch. A collision just skips an
// optimization. Every accepted copy also passed a full byte comparison.
unsafe fn transform_jobs(
    files: &[KramInFile],
    work: &mut [PackFileWork],
    first: usize,
    end: usize,
    span: &mut KramProgSpan,
) -> Vec<u16> {
    let mut jobs = Vec::with_capacity(end - first);
    let slots = (2 * (end - first)).next_power_of_two();
    let mut seen = alloc::vec![u16::MAX; slots];
    let mut credit = 0;
    for i in first..end {
        let hash = usize::from(u16::from_ne_bytes([work[i].hash[0], work[i].hash[1]]));
        let mut copy = None;
        for probe in 0..4 {
            let slot = (hash + probe) & (slots - 1);
            let previous = usize::from(seen[slot]);
            if previous >= i {
                seen[slot] = i as u16;
                break;
            }
            if same_transform(files, work, i, previous) {
                copy = Some(previous);
                break;
            }
        }
        if let Some(j) = copy {
            work[i].copy_distance = (i - j) as u16;
            if work[i].last_use == 0 {
                buf_free(&mut work[i].raw);
            }
            credit += files[i].size + 4096;
        } else {
            jobs.push(i as u16);
        }
    }
    if credit != 0 {
        kram_prog_span_add(span, credit);
    }
    jobs
}

/// Transfer the transform metadata and replace its byte streams with chunk IDs.
fn pool_ingest_tx(pool: &mut ChunkPool, tx: KramTxOut, file_hash: Option<&[u8; 32]>) -> KramTxNode {
    let hash = if tx.kind == TX_RAW && tx.streams.len() == 1 {
        file_hash
    } else {
        None
    };
    let streams = tx
        .streams
        .into_iter()
        .map(|stream| pool.add(stream, hash))
        .collect();
    let children = tx
        .children
        .into_iter()
        .map(|child| pool_ingest_tx(pool, child, None))
        .collect();
    KramTxNode {
        kind: tx.kind,
        meta: tx.meta.into_boxed_slice(),
        streams,
        children,
    }
}

unsafe fn neural_eligible_class(sc: i32) -> bool {
    sc == SCLASS_TEXT_PROSE
        || sc == SCLASS_SOURCE_CODE
        || sc == SCLASS_XML_MARKUP
        || sc == SCLASS_STRUCTURED_TEXT
}

unsafe fn release_bucket(ctx: *mut BktCompCtx, i: usize) {
    let raw: *mut KramBuf = (*ctx).raw_bufs.wrapping_add(i);
    let packed: *mut KramBuf = (*ctx).comp_bufs.wrapping_add(i);
    let retain: bool =
        (*ctx).retain_neural && neural_eligible_class(*(*ctx).classes.wrapping_add(i));
    if *(*ctx).codecs.wrapping_add(i) == CODEC_STORE {
        if retain {
            buf_append(packed, (*raw).data as *mut c_void, (*raw).len);
        } else {
            *packed = *raw;
            buf_init(raw);
        }
    }
    if !retain {
        buf_free(raw);
    }
}

unsafe extern "C" fn par_compress_bucket(job: usize, arg: *mut c_void) {
    let ctx: *mut BktCompCtx = arg.cast::<BktCompCtx>();
    // Start the longest job in this batch first, so smaller jobs can
    // finish alongside it even when only two workers fit.
    let i: usize = *(&raw mut (*ctx).order as *mut usize).wrapping_add((*ctx).end - 1usize - job);
    let raw: *mut KramBuf = (*ctx).raw_bufs.wrapping_add(i);
    let plan = CompressionPlan {
        sc: *(*ctx).classes.add(i),
        threads: (*ctx).threads,
        window: (*ctx).window[i],
    };
    backend_compress_cpu_prog(
        plan,
        (*raw).data,
        (*raw).len,
        (*ctx).mode,
        (*ctx).codecs.add(i),
        (*ctx).comp_bufs.add(i),
        (*ctx).span,
    );
    release_bucket(ctx, i);
}

unsafe extern "C" fn compress_block(i: usize, arg: *mut c_void) {
    let batch: *mut BlockBatch = arg.cast::<BlockBatch>();
    encode_block(i, batch);
    let len = (*batch).slots[i].raw.len;
    kram_prog_span_add(&raw mut (*batch).progress, (3 * len) as u64);
}

unsafe fn encode_block(i: usize, batch: *mut BlockBatch) {
    let slot: *mut BlockSlot = (&raw mut (*batch).slots as *mut BlockSlot).wrapping_add(i);
    let raw: *mut KramBuf = &raw mut (*slot).raw;
    let ok: bool = (if (*batch).level != 0 {
        zstd_compress_block(
            &raw mut (*slot).zstd,
            (*raw).data,
            (*raw).len,
            (*batch).level,
            &raw mut (*slot).packed,
        ) as i32
    } else {
        zstd_compress_folder_block(
            (*raw).data,
            (*raw).len,
            (*batch).mode,
            (*slot).planes,
            &raw mut (*slot).packed,
        ) as i32
    }) != 0;
    if !ok {
        (*slot).packed.len = 0usize;
    }
    let stored = (*slot).packed.len == 0 || (*slot).packed.len >= (*raw).len;
    if stored && ((*batch).level == 0 || (*batch).last_stream) {
        buf_free(&raw mut (*slot).packed);
    }
    if !stored
        && ((*batch).level == 0 || (*batch).last_stream)
        && (*slot).packed.cap - (*slot).packed.len >= 256 << 10
    {
        // A folder can hold up to 170 completed frames while writing the header.
        // Return the unused space at the end of large compressor allocations.
        let packed = &mut (*slot).packed;
        let smaller = realloc(packed.data.cast(), packed.len);
        if !smaller.is_null() {
            packed.data = smaller.cast();
            packed.cap = packed.len;
        }
    }
    if (*batch).last_stream {
        zstd_free_block_context((*slot).zstd);
        (*slot).zstd = ptr::null_mut();
    }
}

fn record_block(man: &mut KramManifest, offset: &mut u64, raw: usize, packed: usize) {
    let compressed = packed != 0 && packed < raw;
    let size = if compressed { packed } else { raw } as u64;
    man.buckets.push(KramBucketRec {
        id: man.buckets.len() as u16,
        raw_size: raw as u64,
        payload_offset: *offset,
        sclass: SCLASS_RAW_BINARY,
        codec: if compressed { CODEC_ZSTD } else { CODEC_STORE },
        compressed_size: size,
        ..Default::default()
    });
    *offset += size;
}

// Only the calling thread updates offsets and writes to the spool, always in input order.
unsafe fn flush_blocks(
    spool: *mut _iobuf,
    m: *mut KramManifest,
    batch: *mut BlockBatch,
    offset: *mut u64,
) -> bool {
    if (*batch).share_blocks && (*batch).full >= 4 {
        let before = (*m).total_dedup_saved;
        let slots = &mut (&mut (*batch).slots)[..(*batch).full];
        (*batch).full = pool_share_blocks(&mut *m, slots);
        kram_prog_span_add(
            &raw mut (*batch).progress,
            3 * ((*m).total_dedup_saved - before),
        );
    }
    // Keep shared ranges together during verification. Removing duplicate
    // bytes can leave a batch with fewer blocks than its capacity.
    if !(*batch).group_sizes.is_null() && (*batch).full != 0 {
        *(*batch).group_sizes.wrapping_add((*m).buckets.len()) = (*batch).full as u16;
    }
    kram_parallel_for(
        (*batch).full,
        (*batch).workers,
        Some(compress_block),
        batch.cast::<c_void>(),
    );
    {
        let mut i: usize = 0;
        while i < (*batch).full {
            let slot: *mut BlockSlot = (&raw mut (*batch).slots as *mut BlockSlot).wrapping_add(i);
            let compressed: bool = (*slot).packed.len != 0 && (*slot).packed.len < (*slot).raw.len;
            let src: *mut KramBuf = if compressed {
                &raw mut (*slot).packed
            } else {
                &raw mut (*slot).raw
            };
            record_block(&mut *m, &mut *offset, (*slot).raw.len, (*slot).packed.len);
            if !spool.is_null()
                && fwrite((*src).data as *mut c_void, 1usize, (*src).len, spool) != (*src).len
            {
                return false;
            }
            (*slot).planes = false;
            if !spool.is_null() || (*batch).level != 0 {
                // The manifest has the sizes. An exact-capacity stream must not
                // enqueue the first slot a second time after its final flush.
                (*slot).raw.len = 0;
            }
            i += 1usize;
        }
    }
    (*batch).full = 0usize;
    true
}

unsafe fn read_block_at(batch: *mut DecodeBatch, at: u64, dst: *mut u8, len: usize) -> bool {
    let r = (*batch).reader;
    if !(*r).multi.is_null() {
        return read_multi_at(r, at, dst, len);
    }
    #[cfg(windows)]
    let handle = (*batch).handle;
    #[cfg(target_os = "linux")]
    let handle = fileno((*r).fp);
    read_archive_at(r, handle, at, dst, len)
}

unsafe fn read_multi_at(r: *const Reader, at: u64, dst: *mut u8, len: usize) -> bool {
    let ok = (*(*r).multi).read(at, dst, len, (*r).stop);
    if !ok && (*(*r).multi).io_error.load(Relaxed) {
        (*r).unreadable.store(true, Relaxed);
    }
    ok
}

// The stream keeps its own error flag, but workers read past it.
unsafe fn read_archive_at(
    r: *const Reader,
    handle: ReadHandle,
    at: u64,
    dst: *mut u8,
    len: usize,
) -> bool {
    if !(*r).multi.is_null() {
        return read_multi_at(r, at, dst, len);
    }
    let ok = read_at(handle, at, dst, len);
    if !ok {
        (*r).unreadable.store(true, Relaxed);
    }
    ok
}

// The BLAKE3 library hashes each aligned part in the reading thread.
// Join equally sized siblings from left to right. The rightmost part
// may be short, so an odd node moves up one level without a sibling.
// Both supported targets use little-endian words.
type ChainingValue = [u32; 8];
const BLAKE3_LANES: usize = 16;
// At most 16 native 8 MiB blocks or 64 borrowed 2 MiB folder slots.
const MAX_READ_PARTS: usize = 64;
const BLAKE3_CHUNK: usize = 1024;

fn merge_hashes(key: ChainingValue, mut nodes: &mut [ChainingValue], root: bool) -> ChainingValue {
    const PARENT: u8 = 4;
    const ROOT: u8 = 8;
    while nodes.len() > 1 {
        let n = nodes.len();
        let flags = if root && n == 2 {
            PARENT | ROOT
        } else {
            PARENT
        };
        for i in 0..n / 2 {
            let mut combined = key;
            // The two adjacent 32-byte values form one parent block.
            unsafe {
                blake3_compress_in_place(
                    combined.as_mut_ptr(),
                    nodes.as_ptr().add(i * 2).cast(),
                    64,
                    0,
                    flags,
                );
            }
            nodes[i] = combined;
        }
        if n & 1 != 0 {
            nodes[n / 2] = nodes[n - 1];
        }
        nodes = &mut nodes[..n.div_ceil(2)];
    }
    nodes[0]
}

fn digest_bytes(cv: ChainingValue) -> [u8; 32] {
    let mut bytes = [0; 32];
    for (buf, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(cv) {
        *buf = word.to_le_bytes();
    }
    bytes
}

fn hash_part(key: ChainingValue, bytes: &[u8], offset: u64) -> ChainingValue {
    let mut nodes = [[0; 8]; BLAKE3_LANES];
    debug_assert!(!bytes.is_empty() && offset.is_multiple_of(BLAKE3_CHUNK as u64));
    let n = unsafe {
        blake3_compress_subtree_wide(
            bytes.as_ptr(),
            bytes.len(),
            key.as_ptr(),
            offset / BLAKE3_CHUNK as u64,
            0,
            nodes.as_mut_ptr().cast(),
            false,
        )
    };
    merge_hashes(key, &mut nodes[..n], false)
}

// The 16-bit bucket index limits an input to 65,536 blocks. Retain
// just one pending left sibling at each height, even across batches.
#[derive(Default)]
struct FileTree {
    levels: [ChainingValue; 16],
    complete: u32,
    digest: [u8; 32],
}

impl FileTree {
    fn append(&mut self, key: ChainingValue, mut value: ChainingValue, last: bool) {
        // Adding a full block combines each occupied level from the
        // bottom up. A short final block closes all remaining levels.
        let mut count = self.complete;
        let mut height = 0;
        while count > 0 && (last || count & 1 != 0) {
            if count & 1 != 0 {
                value = merge_hashes(key, &mut [self.levels[height], value], last && count == 1);
            }
            count >>= 1;
            height += 1;
        }
        if last {
            debug_assert_ne!(self.complete, 0);
            self.digest = digest_bytes(value);
        } else {
            self.levels[height] = value;
            self.complete += 1;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct ReadPart {
    cv: ChainingValue,
    data: *mut u8,
    len: usize,
    at: u64,
    ok: bool,
}

struct ReadParts {
    key: ChainingValue,
    handle: ReadHandle,
    parts: *mut ReadPart,
}

unsafe extern "C" fn read_part(i: usize, ctx: *mut c_void) {
    let jobs = &*ctx.cast::<ReadParts>();
    let part = &mut *jobs.parts.add(i);
    part.ok = read_at(jobs.handle, part.at, part.data, part.len);
    if part.ok {
        part.cv = hash_part(
            jobs.key,
            core::slice::from_raw_parts(part.data, part.len),
            part.at,
        );
    }
}

// Workers fill disjoint regions of the batch buffers. Reopen the existing
// handle, never the path. The caller still checks for data beyond the
// expected end. Failure leaves the original file position unchanged.
unsafe fn read_parts(
    fp: *mut _iobuf,
    parts: &mut [ReadPart],
    workers: i32,
    key: ChainingValue,
) -> bool {
    if workers < 2 || parts.len() < 2 {
        return false;
    }
    // A complete part must be a power-of-two subtree. The last one
    // is allowed to be short, exactly as in a sequential hash.
    let base = parts[0].at;
    let width = parts[0].len;
    if !width.is_power_of_two()
        || width < BLAKE3_CHUNK
        || !base.is_multiple_of(width as u64)
        || parts.len() > MAX_READ_PARTS
        || parts.iter().enumerate().any(|(i, p)| {
            p.at != base + (i * width) as u64
                || p.len == 0
                || p.len > width
                || (p.len != width && i + 1 != parts.len())
        })
    {
        return false;
    }
    #[cfg(windows)]
    let handle = {
        let h = reopen_for_offsets(fp);
        if h == -1isize as ReadHandle {
            return false;
        }
        h
    };
    #[cfg(target_os = "linux")]
    let handle = fileno(fp);
    let mut job = ReadParts {
        key,
        handle,
        parts: parts.as_mut_ptr(),
    };
    kram_parallel_for(parts.len(), workers, Some(read_part), (&raw mut job).cast());
    #[cfg(windows)]
    CloseHandle(handle);
    parts.iter().all(|p| p.ok)
}

unsafe fn read_big_file(
    fp: *mut _iobuf,
    dst: *mut u8,
    len: usize,
    workers: i32,
) -> Option<[u8; 32]> {
    if len < 16 << 20 || workers < 2 {
        return None;
    }
    let mut parts = [ReadPart::default(); BLAKE3_LANES];
    let width = len.div_ceil(parts.len()).max(4 << 20).next_power_of_two();
    let n = len.div_ceil(width);
    for (i, part) in parts[..n].iter_mut().enumerate() {
        let at = i * width;
        *part = ReadPart {
            cv: [0; 8],
            data: dst.add(at),
            len: width.min(len - at),
            at: at as u64,
            ok: false,
        };
    }
    let mut hash: blake3_hasher = core::mem::zeroed();
    blake3_hasher_init(&mut hash);
    if !read_parts(fp, &mut parts[..n], workers, hash.key) {
        return None;
    }
    let mut tree = FileTree::default();
    for (i, part) in parts[..n].iter().enumerate() {
        tree.append(hash.key, part.cv, i + 1 == n);
    }
    Some(tree.digest)
}

// Stream a single file or an oversized folder member, one aligned batch
// at a time. Incorporate its hash before compaction reuses the buffers.
unsafe fn read_stream_batch(
    fp: *mut _iobuf,
    batch: *mut BlockBatch,
    base: u64,
    left: usize,
    width: usize,
    key: ChainingValue,
    tree: &mut FileTree,
) -> bool {
    let mut parts = [ReadPart::default(); MAX_READ_PARTS];
    let count = left.div_ceil(width).min((*batch).capacity);
    let parts = &mut parts[..count];
    for (i, part) in parts.iter_mut().enumerate() {
        let slot = &mut (*batch).slots[i].raw;
        if slot.data.is_null() {
            buf_init_cap(slot, width);
        }
        debug_assert_eq!(slot.len, 0);
        debug_assert!(slot.cap >= width || (slot.cap == 0 && (*batch).level == 0));
        part.data = slot.data;
        part.len = width.min(left - i * width);
        part.at = base + (i * width) as u64;
    }
    if !read_parts(fp, parts, (*batch).workers.min(8), key) {
        // Includes a lone final block and systems without offset reads.
        if _fseeki64(fp, base as i64, 0) != 0 {
            return false;
        }
        for part in &mut *parts {
            if fread(part.data.cast(), 1, part.len, fp) != part.len {
                return false;
            }
            part.cv = hash_part(
                key,
                core::slice::from_raw_parts(part.data, part.len),
                part.at,
            );
        }
    }
    for part in parts {
        let last = part.at + part.len as u64 == base + left as u64;
        tree.append(key, part.cv, last);
    }
    true
}

// Nearly identical blocks can share their prefix and suffix without
// another full-file pass. Keep at most one small edit per block.
#[derive(Default)]
struct BlockEdit {
    start: usize,
    data: Vec<u8>,
}

impl BlockEdit {
    fn compare(&mut self, bytes: &[u8], first: &[u8]) -> bool {
        let first = &first[..bytes.len()];
        if bytes == first {
            return true;
        }
        // Compare long equal ranges a page at a time before finding the
        // precise first and last differing bytes.
        let mut start = bytes
            .as_chunks::<4096>()
            .0
            .iter()
            .zip(first.as_chunks::<4096>().0)
            .take_while(|(x, y)| x == y)
            .count()
            * 4096;
        let mut end = bytes.len()
            - bytes
                .as_rchunks::<4096>()
                .1
                .iter()
                .rev()
                .zip(first.as_rchunks::<4096>().1.iter().rev())
                .take_while(|(x, y)| x == y)
                .count()
                * 4096;
        while bytes[start] == first[start] {
            start += 1;
        }
        while bytes[end - 1] == first[end - 1] {
            end -= 1;
        }
        if end - start > 65536 {
            return false;
        }
        self.start = start;
        self.data.extend_from_slice(&bytes[start..end]);
        true
    }
}

// A single, direct batch needs all the final frames but does not need
// all of the original blocks resident at once. Read, hash and compress
// each block on the same worker. Keep the source open for stored ranges.
unsafe fn pack_direct_file(
    item: &KramInFile,
    man: &mut KramManifest,
    batch: *mut BlockBatch,
    offset: &mut u64,
) -> *mut _iobuf {
    use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
    struct Work<'a> {
        batch: *mut BlockBatch,
        reads: ReadParts,
        unique: *mut usize,
        seen: &'a [AtomicU64],
        repeated: &'a [u8],
        edits: *mut BlockEdit,
        next: AtomicUsize,
        count: usize,
    }
    unsafe extern "C" fn run(mut i: usize, arg: *mut c_void) {
        let work = &*arg.cast::<Work>();
        let mut buffer = KramBuf::EMPTY;
        buf_init_cap(&mut buffer, FILE_BLOCK);
        loop {
            let part = work.reads.parts.add(i);
            let raw = &raw mut (*work.batch).slots[i].raw;
            *raw = buffer;
            (*part).data = buffer.data;
            read_part(i, (&raw const work.reads).cast_mut().cast());
            if !(*part).ok {
                buf_free(raw);
                return;
            }
            (*raw).len = (*part).len;
            if work.repeated.is_empty() {
                *work.unique.add(i) = minimum_unique((*raw).bytes(), work.seen);
                encode_block(i, work.batch);
            } else {
                // Samples only choose the plan. Check every byte, including
                // any short tail, before sharing the first block.
                if i == 0 {
                    (*part).ok = (*raw).bytes() == work.repeated;
                    encode_block(i, work.batch);
                } else {
                    (*part).ok = (*work.edits.add(i)).compare((*raw).bytes(), work.repeated);
                }
            }
            // Reuse this allocation until the lane is finished. A final
            // stored block can go directly to the writer without a reread.
            let next = work.next.fetch_add(1, Relaxed);
            if next >= work.count {
                if (*work.batch).slots[i].packed.len != 0 || !work.repeated.is_empty() && i != 0 {
                    buf_free(raw);
                }
                return;
            }
            buffer = raw.replace(KramBuf::EMPTY);
            i = next;
        }
    }
    let fp = kram_open_input(item.full_path);
    if fp.is_null() {
        return ptr::null_mut();
    }
    #[cfg(windows)]
    let handle = {
        let h = reopen_for_offsets(fp);
        if h == -1isize as ReadHandle {
            fclose(fp);
            return ptr::null_mut();
        }
        h
    };
    #[cfg(target_os = "linux")]
    let handle = fileno(fp);
    let total = item.size as usize;
    let n = total.div_ceil(FILE_BLOCK);
    debug_assert!(n <= 16 && n <= (*batch).capacity && (*batch).last_stream);
    let mut hash: blake3_hasher = core::mem::zeroed();
    blake3_hasher_init(&mut hash);
    let mut parts = [ReadPart::default(); 16];
    let mut unique = [0; 16];
    let seen = [const { AtomicU64::new(0) }; 1024];
    for (i, part) in parts[..n].iter_mut().enumerate() {
        part.at = (i * FILE_BLOCK) as u64;
        part.len = FILE_BLOCK.min(total - i * FILE_BLOCK);
    }
    // A repeated disk image or backup can otherwise go through an entire
    // compression pass just to discover that it should have been shared.
    let mut first = [0; 64];
    let mut sample = [0; 64];
    let mut repeated = Vec::<u8>::new();
    if read_at(handle, 0, first.as_mut_ptr(), first.len())
        && parts[1..n].iter().all(|part| {
            let len = first.len().min(part.len);
            read_at(handle, part.at, sample.as_mut_ptr(), len) && sample[..len] == first[..len]
        })
        && repeated.try_reserve_exact(FILE_BLOCK).is_ok()
        && read_at(handle, 0, repeated.as_mut_ptr(), FILE_BLOCK)
    {
        repeated.set_len(FILE_BLOCK);
    }
    let mut edits: [BlockEdit; 16] = core::array::from_fn(|_| BlockEdit::default());
    // The memory budget of this batch already pays for a worker per block.
    // Each one starts on a block of its own, so never use more than that.
    let workers = (*batch).workers.min(n as i32);
    let work = Work {
        batch,
        reads: ReadParts {
            key: hash.key,
            handle,
            parts: parts.as_mut_ptr(),
        },
        unique: unique.as_mut_ptr(),
        seen: &seen,
        repeated: &repeated,
        edits: edits.as_mut_ptr(),
        next: AtomicUsize::new(workers as usize),
        count: n,
    };
    kram_parallel_for(
        workers as usize,
        workers,
        Some(run),
        (&raw const work).cast_mut().cast(),
    );
    #[cfg(windows)]
    CloseHandle(handle);
    // The normal path compares repeated spans byte for byte. Use it
    // whenever sharing could save half the original bytes.
    let share = !repeated.is_empty();
    let ready = (share || unique.iter().sum::<usize>() > total / 2)
        && parts[..n].iter().all(|p| p.ok)
        && _fseeki64(fp, item.size as i64, 0) == 0
        && fgetc(fp) == -1
        && ferror(fp) == 0;
    let Some(entry) = ready.then(|| man.append_file(item)).flatten() else {
        for slot in &mut (&mut (*batch).slots)[..n] {
            buf_free(&mut slot.packed);
            buf_free(&mut slot.raw);
        }
        fclose(fp);
        return ptr::null_mut();
    };
    let mut stream = KramStreamRecipe {
        sclass: SCLASS_RAW_BINARY,
        raw_len: item.size,
        chunk_ids: Vec::with_capacity(n),
    };
    let mut changes = Vec::new();
    let mut tree = FileTree::default();
    for (i, part) in parts[..n].iter().enumerate() {
        tree.append(hash.key, part.cv, i + 1 == n);
        let mut add = |bucket_id: u16, start: usize, len: usize| {
            if len != 0 {
                stream.chunk_ids.push(man.chunks.len() as u32);
                man.chunks.push(KramChunkRec {
                    bucket_id,
                    offset_in_bucket: start as u64,
                    len: len as u64,
                });
            }
        };
        if !share || i == 0 {
            add(i as u16, 0, part.len);
            record_block(man, offset, part.len, (*batch).slots[i].packed.len);
            continue;
        }
        let edit = &edits[i];
        man.total_dedup_saved += (part.len - edit.data.len()) as u64;
        if edit.data.is_empty() && part.len == FILE_BLOCK {
            stream.chunk_ids.push(0);
            continue;
        }
        let end = edit.start + edit.data.len();
        add(0, 0, edit.start);
        add(1, changes.len(), edit.data.len());
        add(0, end, part.len - end);
        changes.extend_from_slice(&edit.data);
    }
    if !changes.is_empty() {
        record_block(man, offset, changes.len(), 0);
        (*batch).slots[1].raw = KramBuf::from_vec(changes);
    }
    if share && (*batch).slots[0].packed.len == 0 {
        buf_free(&raw mut (*batch).slots[0].raw);
        (*batch).slots[0].raw = KramBuf::from_vec(repeated);
    }
    (*entry).blake3 = tree.digest;
    (*entry).root.streams = Box::new([stream]);
    kram_prog_span_add(&raw mut (*batch).progress, 4 * item.size);
    fp
}

unsafe fn pack_stream_blocks(
    items: *mut KramInFile,
    count: usize,
    man: *mut KramManifest,
    batch: *mut BlockBatch,
    spool: *mut _iobuf,
    offset: *mut u64,
) -> bool {
    let lost = &*(*batch).lost;
    let mut block: *mut KramBuf = &raw mut (*batch).slots[0].raw;
    let block_size: usize = (if (*batch).level != 0 {
        8u32 * 1024u32 * 1024u32
    } else {
        2u32 * 1024u32 * 1024u32
    }) as usize;
    for i in 0..count {
        let item: *mut KramInFile = items.wrapping_add(i);
        let Some(f) = (*man).append_file(&*item) else {
            return false;
        };
        let mut stream = KramStreamRecipe {
            sclass: SCLASS_RAW_BINARY,
            raw_len: (*item).size,
            ..Default::default()
        };
        if stream
            .chunk_ids
            .try_reserve_exact(((*item).size / block_size as u64) as usize + 2)
            .is_err()
        {
            return false;
        }
        (*f).root.streams = Box::new([stream]);
        // A file in the scratch file of a conversion is small. Read all of it
        // first, so that its checksum covers every byte used here.
        let mut small = Vec::new();
        let mut fp: *mut _iobuf = ptr::null_mut();
        if (*item).held.is_null() {
            fp = kram_open_input((*item).full_path);
            if fp.is_null() {
                lost.check(item);
                return false;
            }
        } else {
            let mut data = KramBuf::EMPTY;
            if !read_input(&*item, &mut data) {
                return false;
            }
            small = data.take_vec();
        }
        let mut hash: blake3_hasher = unsafe { core::mem::zeroed() };
        blake3_hasher_init(&raw mut hash);
        let mut left: u64 = (*item).size;
        let preloaded = count == 1
            && !fp.is_null()
            && (*batch).workers > 1
            && (2..=MAX_READ_PARTS).contains(&(*batch).capacity)
            && (2..=65536).contains(&(left as usize).div_ceil(block_size));
        let mut tree = FileTree::default();
        while left != 0 {
            if preloaded
                && (*batch).full == 0
                && !read_stream_batch(
                    fp,
                    batch,
                    (*item).size - left,
                    left as usize,
                    block_size,
                    hash.key,
                    &mut tree,
                )
            {
                lost.check(item);
                fclose(fp);
                return false;
            }
            if (*block).data.is_null() {
                buf_init_cap(block, block_size);
            }
            let mut n: usize = block_size - (*block).len;
            if n > left as usize {
                n = left as usize;
            }
            let to = (*block).data.add((*block).len);
            if fp.is_null() {
                let from = small.len() - left as usize;
                ptr::copy_nonoverlapping(small.as_ptr().add(from), to, n);
            } else if !preloaded && fread(to.cast(), 1, n, fp) != n {
                lost.check(item);
                fclose(fp);
                return false;
            }
            if !preloaded {
                blake3_hasher_update(
                    &raw mut hash,
                    (*block).data.wrapping_add((*block).len) as *mut c_void,
                    n,
                );
            }
            (&mut (*f).root.streams)[0]
                .chunk_ids
                .push((*man).chunks.len() as u32);
            (*man).chunks.push(KramChunkRec {
                bucket_id: ((*man).buckets.len() + (*batch).full) as u16,
                offset_in_bucket: (*block).len as u64,
                len: n as u64,
            });
            (*block).len += n;
            left -= n as u64;
            kram_prog_span_add(&raw mut (*batch).progress, n as u64);
            if (*block).len == block_size {
                if ({
                    (*batch).full += 1;
                    (*batch).full
                }) == (*batch).capacity
                    && !flush_blocks(spool, man, batch, offset)
                {
                    if !fp.is_null() {
                        fclose(fp);
                    }
                    return false;
                }
                block = &raw mut (*(&raw mut (*batch).slots as *mut BlockSlot)
                    .wrapping_add((*batch).full))
                .raw;
            }
        }
        if !fp.is_null() {
            let complete = (!preloaded || _fseeki64(fp, (*item).size as i64, 0) == 0)
                && fgetc(fp) == -1
                && ferror(fp) == 0;
            if !complete {
                lost.check(item);
            }
            fclose(fp);
            if !complete {
                return false;
            }
        }
        if preloaded {
            (*f).blake3 = tree.digest;
        } else {
            blake3_hasher_finalize(&raw mut hash, &raw mut (*f).blake3 as *mut u8, 32usize);
        }
    }
    if (*block).len != 0 {
        (*batch).full += 1usize;
    }
    if (*batch).full != 0 && !flush_blocks(spool, man, batch, offset) {
        return false;
    }
    true
}

unsafe extern "C" fn compare_folder_files(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut FolderFile = a.cast::<FolderFile>();
    let y: *mut FolderFile = b.cast::<FolderFile>();
    let mut cmp: i32 = _stricmp((*x).ext, (*y).ext);
    if cmp == 0 {
        cmp = _stricmp((*x).name, (*y).name);
    }
    if cmp != 0 {
        cmp
    } else {
        strcmp((*(*x).item).rel_path, (*(*y).item).rel_path)
    }
}

unsafe extern "C" fn read_folder_file(index: usize, ctx: *mut c_void) {
    let read: *mut FolderRead = ctx.cast::<FolderRead>();
    let lost = &*(*read).lost;
    if lost.file().is_some() {
        return;
    }
    let job: *mut FolderFile = (*read).files.add(index);
    let item: *mut KramInFile = (*job).item;
    let n: usize = (*item).size as usize;
    let mut digest = None;
    let complete = if !(*item).held.is_null() {
        read_held(&*item, (*job).data)
    } else {
        let fp: *mut _iobuf = kram_open_input((*item).full_path);
        if fp.is_null() {
            lost.check(item);
            return;
        }
        if index == (*read).large_index {
            digest = read_big_file(fp, (*job).data, n, (*read).large_workers);
        }
        let read_ok = if digest.is_some() {
            _fseeki64(fp, n as i64, 0) == 0
        } else {
            fread((*job).data.cast(), 1, n, fp) == n
        };
        let at_end = read_ok && fgetc(fp) == -1 && ferror(fp) == 0;
        if !at_end {
            lost.check(item);
        }
        fclose(fp);
        at_end
    };
    if !complete {
        return;
    }
    if let Some(sum) = digest {
        (*(*job).entry).blake3 = sum;
    } else {
        kram_blake3((*job).data, n, &raw mut (*(*job).entry).blake3 as *mut u8);
    }
    (*job).ok = true;
    if !(*read).remote {
        split_numbers(index, ctx);
    }
    kram_prog_span_add((*read).progress, n as u64 + 4096u64);
}

// This needs a second buffer as large as the file. The many threads that
// read from a share leave it for later, so that only a few do it at once.
unsafe extern "C" fn split_numbers(index: usize, ctx: *mut c_void) {
    let read: *mut FolderRead = ctx.cast::<FolderRead>();
    let job: *mut FolderFile = (*read).files.add(index);
    let n: usize = (*(*job).item).size as usize;
    // Byte planes have exactly the input length, including the trailing bytes.
    if (*job).ok && n >= 65536usize && n <= (8u32 * 1024u32 * 1024u32) as usize {
        let elem: i32 = if _stricmp((*job).ext, cstr!("f32")) == 0 {
            4
        } else {
            if _stricmp((*job).ext, cstr!("f64")) == 0 {
                8
            } else {
                0
            }
        };
        let mut tx = KramTxOut::default();
        if elem != 0 && tx_float_forward((*job).data, n, elem, true, &raw mut tx) {
            let root: *mut KramTxNode = &raw mut (*(*job).entry).root;
            ptr::copy_nonoverlapping(tx.streams[0].data.as_ptr(), (*job).data, n);
            (*root).kind = tx.kind;
            (*root).meta = tx.meta.into_boxed_slice();
        }
    }
}

// A recipe can reference a range of an earlier file as well as new bytes.
// Split at block boundaries so existing v3 readers need no special case.
unsafe fn folder_span(
    m: *mut KramManifest,
    s: *mut KramStreamRecipe,
    mut pos: usize,
    mut n: usize,
) {
    const BLOCK: usize = 2 << 20;
    while n != 0 {
        let offset = pos % BLOCK;
        let take = (BLOCK - offset).min(n);
        (*s).chunk_ids.push((*m).chunks.len() as u32);
        (*m).chunks.push(KramChunkRec {
            bucket_id: ((*m).buckets.len() + pos / BLOCK) as u16,
            offset_in_bucket: offset as u64,
            len: take as u64,
        });
        pos += take;
        n -= take;
    }
}

// A batch can share a file's recipe only after comparing all stored bytes.
// A hash collision or allocation failure in the lookup table just loses a match.
unsafe fn layout_folder_batch(
    files: *mut FolderFile,
    count: usize,
    m: *mut KramManifest,
    batch: *mut BlockBatch,
    raw: *mut u8,
) -> bool {
    let mut bins: usize = 256;
    let mut used: usize = 0;
    while bins < count * 2usize && bins < 65536usize {
        bins *= 2usize;
    }
    let seen: *mut *mut FolderFile =
        calloc(bins, size_of::<*mut FolderFile>()).cast::<*mut FolderFile>();
    let mut base: usize = 0;
    let mut base_len: usize = 0;
    'cycle2: for i in 0..count {
        let file: *mut FolderFile = files.wrapping_add(i);
        let f: *mut KramFileEntry = (*file).entry;
        let n: usize = (*f).raw_size as usize;
        if !(*file).ok {
            free(seen.cast::<c_void>());
            return false;
        }
        let sc = if (*f).root.kind == TX_FLOAT_SHUF {
            SCLASS_FLOAT_PLANES
        } else {
            SCLASS_RAW_BINARY
        };
        (*f).root.streams = Box::new([KramStreamRecipe {
            sclass: sc,
            raw_len: n as u64,
            ..Default::default()
        }]);
        let s = (*f).root.streams.as_mut_ptr();
        if n == 0 {
            continue 'cycle2;
        }
        // Each of at most three ranges may have two partial blocks.
        let refs: usize = n / (2u32 * 1024u32 * 1024u32) as usize
            + (if n >= (64u32 * 1024u32) as usize {
                6
            } else {
                2
            }) as usize;
        if (*s).chunk_ids.try_reserve_exact(refs).is_err() {
            free(seen.cast::<c_void>());
            return false;
        }
        let key: usize = rd_u32le(&raw mut (*f).blake3 as *mut u8) as usize & (bins - 1usize);
        let prev: *mut FolderFile = if !seen.is_null() {
            *seen.wrapping_add(key)
        } else {
            ptr::null_mut::<FolderFile>()
        };
        if !prev.is_null()
            && (*(*prev).entry).raw_size == n as u64
            && memcmp(
                &raw mut (*(*prev).entry).blake3 as *mut u8 as *mut c_void,
                &raw mut (*f).blake3 as *mut u8 as *mut c_void,
                32usize,
            ) == 0
            && memcmp((*prev).data as *mut c_void, (*file).data as *mut c_void, n) == 0
        {
            (*s).chunk_ids
                .extend_from_slice(&(&(*(*prev).entry).root.streams)[0].chunk_ids);
            (*m).total_dedup_saved += n as u64;
            kram_prog_span_add(&raw mut (*batch).progress, (3usize * n) as u64);
            continue 'cycle2;
        }
        // Similar versions often have only a new header, tail or middle.
        // Compare against the last complete file, never a compacted fragment.
        let mut head: usize = 0;
        let mut tail: usize = 0;
        if base_len != 0 && n >= (64u32 * 1024u32) as usize {
            let common: usize = if n < base_len { n } else { base_len };
            let step: usize = 4096;
            while common - head >= step
                && memcmp(
                    raw.wrapping_add(base).wrapping_add(head).cast::<c_void>(),
                    (*file).data.wrapping_add(head) as *mut c_void,
                    step,
                ) == 0
            {
                head += step;
            }
            while common - head - tail >= step
                && memcmp(
                    raw.wrapping_add(base)
                        .wrapping_add(base_len)
                        .wrapping_sub(tail)
                        .wrapping_sub(step)
                        .cast::<c_void>(),
                    (*file)
                        .data
                        .wrapping_add(n)
                        .wrapping_sub(tail)
                        .wrapping_sub(step) as *mut c_void,
                    step,
                ) == 0
            {
                tail += step;
            }
            if head + tail < (64u32 * 1024u32) as usize {
                head = {
                    tail = 0usize;
                    tail
                };
            }
        }
        if head + tail != 0 {
            (*m).total_dedup_saved += (head + tail) as u64;
            kram_prog_span_add(&raw mut (*batch).progress, (3usize * (head + tail)) as u64);
        } else {
            if !seen.is_null() {
                *seen.wrapping_add(key) = file;
            }
            if n >= (64u32 * 1024u32) as usize {
                base = used;
                base_len = n;
            }
        }
        let middle: usize = n - head - tail;
        if middle != 0 && raw.wrapping_add(used) != (*file).data.wrapping_add(head) {
            memmove(
                raw.wrapping_add(used).cast::<c_void>(),
                (*file).data.wrapping_add(head) as *mut c_void,
                middle,
            );
        }
        (*file).data = raw.wrapping_add(used);
        folder_span(m, s, base, head);
        folder_span(m, s, used, middle);
        if middle != 0 && (*f).root.kind == TX_FLOAT_SHUF {
            {
                let mut j: usize = used / (2u32 * 1024u32 * 1024u32) as usize;
                while j <= (used + middle - 1usize) / (2u32 * 1024u32 * 1024u32) as usize {
                    (*(&raw mut (*batch).slots as *mut BlockSlot).wrapping_add(j)).planes = true;
                    j += 1usize;
                }
            }
        }
        folder_span(m, s, base + base_len - tail, tail);
        used += middle;
    }
    free(seen.cast::<c_void>());
    (*batch).full = used.div_ceil((2u32 * 1024u32 * 1024u32) as usize);
    {
        let mut i: usize = 0;
        while i < (*batch).full {
            let b: *mut KramBuf =
                &raw mut (*(&raw mut (*batch).slots as *mut BlockSlot).wrapping_add(i)).raw;
            (*b).len = used - i * (2u32 * 1024u32 * 1024u32) as usize;
            if (*b).len > (2u32 * 1024u32 * 1024u32) as usize {
                (*b).len = (2u32 * 1024u32 * 1024u32) as usize;
            }
            i += 1usize;
        }
    }
    true
}

// File workers write into disjoint portions of this buffer. Once the last
// batch is compacted we can discard duplicate pages without moving any
// live blocks, including the buffers reused during read-back verification.
struct FolderBuffer {
    data: *mut u8,
    bytes: usize,
}

#[cfg(windows)]
extern "system" {
    fn VirtualAlloc(addr: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
    fn VirtualFree(addr: *mut u8, size: usize, kind: u32) -> i32;
}

impl FolderBuffer {
    fn new(bytes: usize) -> Option<Self> {
        if bytes == 0 {
            return None;
        }
        #[cfg(windows)]
        let data = unsafe {
            const RESERVE_COMMIT: u32 = 0x3000;
            const READ_WRITE: u32 = 4;
            VirtualAlloc(ptr::null_mut(), bytes, RESERVE_COMMIT, READ_WRITE)
        };
        #[cfg(target_os = "linux")]
        let data = unsafe {
            let addr = libc::mmap(
                ptr::null_mut(),
                bytes,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            );
            if addr == libc::MAP_FAILED {
                return None;
            }
            addr.cast::<u8>()
        };
        if data.is_null() {
            return None;
        }
        Some(Self { data, bytes })
    }

    // All readers have joined. The writer will only use the compact prefix.
    unsafe fn discard_tail(&mut self, used: usize) {
        let aligned = used.next_multiple_of(65536);
        if aligned >= self.bytes {
            return;
        }
        let start = self.data.add(aligned);
        let remaining = self.bytes - aligned;
        #[cfg(windows)]
        {
            const DECOMMIT: u32 = 0x4000;
            VirtualFree(start, remaining, DECOMMIT);
        }
        #[cfg(target_os = "linux")]
        libc::madvise(start.cast(), remaining, libc::MADV_DONTNEED);
    }
}

impl Drop for FolderBuffer {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            const RELEASE: u32 = 0x8000;
            VirtualFree(self.data, 0, RELEASE);
        }
        #[cfg(target_os = "linux")]
        unsafe {
            libc::munmap(self.data.cast(), self.bytes);
        }
    }
}

unsafe fn pack_folder_batches(
    list: *mut KramInList,
    files: *mut FolderFile,
    storage: &mut FolderBuffer,
    m: *mut KramManifest,
    batch: *mut BlockBatch,
    spool: *mut _iobuf,
    offset: *mut u64,
) -> bool {
    let raw = storage.data;
    let limit: usize = (*batch).capacity * (2u32 * 1024u32 * 1024u32) as usize;
    {
        let mut i: usize = 0;
        while i < (*batch).capacity {
            (*(&raw mut (*batch).slots as *mut BlockSlot).wrapping_add(i))
                .raw
                .data = raw.wrapping_add(i * (2u32 * 1024u32 * 1024u32) as usize);
            i += 1usize;
        }
    }
    {
        let mut i: usize = 0;
        while i < (*list).count {
            (*files.wrapping_add(i)).item = (*list).items.wrapping_add(i);
            (*files.wrapping_add(i)).name =
                kram_get_basename((*(*files.wrapping_add(i)).item).rel_path);
            (*files.wrapping_add(i)).ext = kram_get_ext((*files.wrapping_add(i)).name);
            i += 1usize;
        }
    }
    qsort(
        files.cast::<c_void>(),
        (*list).count,
        size_of::<FolderFile>(),
        Some(compare_folder_files),
    );
    'cycle3: while (*m).files.len() < (*list).count {
        let first: usize = (*m).files.len();
        let mut bytes: usize = 0;
        // Stream an oversized file by itself. Neighbouring files still use
        // parallel reads and can share a recipe within their own batch.
        if (*(*files.wrapping_add(first)).item).size > limit as u64 {
            if !pack_stream_blocks(
                (*files.wrapping_add(first)).item,
                1usize,
                m,
                batch,
                spool,
                offset,
            ) {
                return false;
            }
            kram_prog_span_add(&raw mut (*batch).progress, 4096u64);
            continue 'cycle3;
        }
        'cycle4: loop {
            let job: *mut FolderFile = files.wrapping_add((*m).files.len());
            let item: *mut KramInFile = (*job).item;
            if (*item).size > (limit - bytes) as u64 {
                break 'cycle4;
            }
            let Some(entry) = (*m).append_file(&*item) else {
                return false;
            };
            (*job).entry = entry;
            (*job).data = raw.wrapping_add(bytes);
            bytes += (*item).size as usize;
            if !((*m).files.len() < (*list).count) {
                break;
            }
        }
        let count: usize = (*m).files.len() - first;
        if count == 0 {
            return false;
        }
        let mut readers: i32 = if bytes / count >= 32768usize { 12 } else { 8 };
        if readers > (*batch).workers {
            readers = (*batch).workers;
        }
        // Use spare worker slots on just the largest input. Do not multiply
        // the outer pool by the number of large files.
        let group = core::slice::from_raw_parts(files.add(first), count);
        let large_index = (0..count)
            .max_by_key(|&i| (*group[i].item).size)
            .unwrap_or(0);
        let available = (*batch).workers - readers.min(count as i32) + 1;
        let mut jobs = FolderRead {
            lost: (*batch).lost,
            files: files.add(first),
            progress: &raw mut (*batch).progress,
            large_index,
            large_workers: available.min(8),
            remote: (*list).remote,
        };
        kram_parallel_read(
            (*list).remote,
            count,
            readers,
            read_folder_file,
            &raw mut jobs as *mut c_void,
        );
        if (*list).remote {
            kram_parallel_for(
                count,
                readers,
                Some(split_numbers),
                &raw mut jobs as *mut c_void,
            );
        }
        if !layout_folder_batch(files.add(first), count, m, batch, raw) {
            return false;
        }
        if spool.is_null() {
            // No later refill. This includes the case of all empty files.
            let used = (*batch)
                .slots
                .iter()
                .take((*batch).full)
                .map(|s| s.raw.len)
                .sum();
            storage.discard_tail(used);
        }
        if !flush_blocks(spool, m, batch, offset) {
            return false;
        }
    }
    true
}

unsafe fn stream_pack(
    list: *mut KramInList,
    path: *mut i8,
    mode: i32,
    total: u64,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    let start: f64 = kram_now_sec();
    if (*list).count > KRAM_MAX_FILES as usize
        || total > (u16::MAX as u64 + 1u64) * (8u32 * 1024u32 * 1024u32) as u64
    {
        fprintf!(
            error_stream(),
            cstr!("Input exceeds KRAM block or file count limit.\n")
        );
        return false;
    }
    let lost = LostInput::default();
    let mut batch: BlockBatch = unsafe { core::mem::zeroed() };
    batch.lost = &raw const lost;
    let budget: u32 = kram_work_mib(1024u32);
    let mut room: usize = (budget / (3u32 * 2u32)) as usize * (2u32 * 1024u32 * 1024u32) as usize;
    // Keep a whole job together when it avoids a spool. Otherwise two
    // blocks per worker at full parallelism are enough to keep the CPU busy.
    if total > room as u64 && room > (128u32 * 1024u32 * 1024u32) as usize {
        room = (128u32 * 1024u32 * 1024u32) as usize;
    }
    let mut folder: bool = (*list).count > 1usize && budget >= 128u32 && kram_cpu_count() > 1;
    // Consecutive whole-file batches together exceed one full batch.
    // Reserve an extra partial block for each possible batch boundary.
    let mut count: u64 = total.div_ceil((2u32 * 1024u32 * 1024u32) as u64);
    if total > room as u64 {
        count += 2u64 * (total / room as u64) + 1u64;
    }
    if count > (u16::MAX as u32 + 1u32) as u64 {
        folder = false;
    }
    if !folder {
        count = total.div_ceil((8u32 * 1024u32 * 1024u32) as u64);
    }
    // A single streaming batch already owns every byte needed for the final
    // write. Keep the block limit in sync with the CPU and memory budget so
    // the direct path can never overwrite a pending block with another batch.
    if !folder {
        batch.level = match mode {
            MODE_FAST => 4,
            MODE_BALANCED => 7,
            _ => 17,
        };
        let worker_mib = if batch.level >= 17 { 32 } else { 24 };
        batch.workers = worker_limit(kram_half_mib(0, 512), worker_mib, 16);
        batch.capacity = batch.workers as usize;
    }
    let direct = if folder {
        total <= room as u64
    } else {
        (*list).count == 1 && count <= batch.capacity as u64
    };
    let split_bytes = kram_split_bytes();
    batch.last_stream = direct && !folder;
    let mut spool: KramOutput = unsafe { core::mem::zeroed() };
    let mut dest: KramOutput = unsafe { core::mem::zeroed() };
    let mut split_out: Option<KramSplitOut> = None;
    let mut source = ptr::null_mut::<_iobuf>();
    let opened = if direct && split_bytes == 0 {
        kram_output_open(&raw mut dest, path)
    } else if direct {
        !output_exists(path)
    } else {
        kram_spool_open(&raw mut spool, path)
    };
    if !opened {
        if direct && split_bytes != 0 {
            tell_exists(path);
        }
        return false;
    }
    let mut man = KramManifest::new(mode, total);
    let files_ready = man.files.try_reserve_exact((*list).count).is_ok();
    // New data adds one span per file plus block crossings. Allow two
    // extra partial blocks at each end of a file that can share ranges.
    let mut chunks: usize = (*list).count + count as usize;
    if folder {
        {
            let mut i: usize = 0;
            while i < (*list).count {
                if (*(*list).items.wrapping_add(i)).size >= (64u32 * 1024u32) as u64 {
                    chunks += 4usize;
                }
                i += 1usize;
            }
        }
    }
    let chunks_ready = man.chunks.try_reserve_exact(chunks).is_ok();
    let buckets_ready = man.buckets.try_reserve_exact(count as usize).is_ok();
    let mut header: KramBuf = unsafe { core::mem::zeroed() };
    let mut packed: KramBuf = unsafe { core::mem::zeroed() };
    let mut offset: u64 = 0;
    let mut size: u64 = 0;
    let mut ok: bool = false;
    let mut storage = None;
    let mut files: *mut FolderFile = ptr::null_mut();
    'cleanup: {
        if !files_ready || !chunks_ready || !buckets_ready {
            break 'cleanup;
        }
        batch.mode = mode;
        if folder {
            batch.capacity = if direct {
                count as usize
            } else {
                room / (2u32 * 1024u32 * 1024u32) as usize
            };
            if !direct {
                batch.group_sizes = calloc(count as usize, size_of::<u16>()).cast::<u16>();
            }
            batch.workers = worker_limit(
                budget / 3u32,
                (if mode == MODE_MAX || mode == MODE_NEURAL {
                    6
                } else {
                    3
                }) as u32,
                32,
            );
            kram_prog_span_init(
                &raw mut batch.progress,
                0.02f64,
                0.83f64,
                total * 4u64 + (*list).count as u64 * 4096u64,
                cstr!("Compressing in blocks..."),
            );
            files = calloc((*list).count, size_of::<FolderFile>()).cast::<FolderFile>();
            storage = FolderBuffer::new((total as usize).min(room).max(1));
            let Some(buf) = storage.as_mut() else {
                break 'cleanup;
            };
            if files.is_null()
                || !pack_folder_batches(
                    list,
                    files,
                    buf,
                    &raw mut man,
                    &raw mut batch,
                    spool.fp,
                    &raw mut offset,
                )
            {
                break 'cleanup;
            }
        } else {
            // A single file can share repeated spans inside each batch.
            if (*list).count == 1usize {
                batch.share_blocks = true;
            }
            kram_prog_span_init(
                &raw mut batch.progress,
                0.02f64,
                0.83f64,
                total * 4u64,
                cstr!("Compressing in blocks..."),
            );
            if direct && mode == MODE_BALANCED {
                source = pack_direct_file(&*(*list).items, &mut man, &raw mut batch, &mut offset);
            }
            // Opening the file again also gets past a brief network drop.
            if source.is_null()
                && !pack_stream_blocks(
                    (*list).items,
                    (*list).count,
                    &raw mut man,
                    &raw mut batch,
                    spool.fp,
                    &raw mut offset,
                )
            {
                break 'cleanup;
            }
        }
        if !direct && !(noted(fflush(spool.fp) == 0) && _fseeki64(spool.fp, 0i64, 0) == 0) {
            break 'cleanup;
        }
        manifest_encode(&raw mut man, &raw mut header);
        if header.len > (64u32 * 1024u32 * 1024u32) as usize {
            break 'cleanup;
        }
        let compressed: bool =
            zstd_compress_buf(header.data, header.len, 5, false, &raw mut packed)
                && packed.len < header.len;
        let meta: *mut KramBuf = if compressed {
            &raw mut packed
        } else {
            &raw mut header
        };
        let mut prefix: [u8; 11] = *b"KRAM\x02\x00\x00\x00\x00\x00\x00";
        prefix[6] = (if compressed { CODEC_ZSTD } else { CODEC_STORE }) as u8;
        for j in 0..4 {
            *(prefix.as_mut_ptr()).wrapping_offset((6 + 1 + j) as isize) =
                ((*meta).len >> (8 * j)) as u8;
        }
        size = size_of::<[u8; 11]>() as u64 + (*meta).len as u64 + offset;
        let use_split = split_bytes != 0 && size > split_bytes;
        if use_split {
            split_out = KramSplitOut::open(path, size, split_bytes);
            if split_out.is_none() {
                break 'cleanup;
            }
        } else if dest.fp.is_null() && !kram_output_open(&raw mut dest, path) {
            break 'cleanup;
        }
        if let Some(ref mut sp) = split_out {
            ok = sp.write(prefix.as_ptr(), size_of::<[u8; 11]>())
                && sp.write((*meta).data, (*meta).len);
            if direct {
                let mut i: usize = 0;
                while ok && i < man.buckets.len() {
                    let b = &man.buckets[i];
                    let slot: *mut BlockSlot =
                        (&raw mut batch.slots as *mut BlockSlot).wrapping_add(i);
                    let data: *mut u8 = if b.codec == CODEC_STORE {
                        (*slot).raw.data
                    } else {
                        (*slot).packed.data
                    };
                    let n: usize = b.compressed_size as usize;
                    ok = if data.is_null() && b.codec == CODEC_STORE && !source.is_null() {
                        _fseeki64(source, (i * FILE_BLOCK) as i64, 0) == 0
                            && sp.copy_from_file(source, n)
                    } else {
                        sp.write(data, n)
                    };
                    kram_progress_report(
                        0.85f64 + 0.12f64 * (i + 1usize) as f64 / man.buckets.len() as f64,
                        cstr!("Writing archive..."),
                    );
                    i += 1usize;
                }
            } else {
                let scratch: *mut u8 = batch.slots[0].raw.data;
                let mut pos: u64 = 0;
                while ok && pos < offset {
                    let n: usize = (offset - pos).min(8 << 20) as usize;
                    ok = fread(scratch.cast::<c_void>(), 1usize, n, spool.fp) == n
                        && sp.write(scratch, n);
                    pos += n as u64;
                    kram_progress_report(
                        0.85f64 + 0.12f64 * pos as f64 / offset as f64,
                        cstr!("Writing archive..."),
                    );
                }
            }
        } else {
            ok = fwrite(
                prefix.as_mut_ptr() as *mut c_void,
                1usize,
                size_of::<[u8; 11]>(),
                dest.fp,
            ) == size_of::<[u8; 11]>()
                && fwrite((*meta).data as *mut c_void, 1usize, (*meta).len, dest.fp) == (*meta).len;
            if direct {
                {
                    let mut i: usize = 0;
                    while ok && i < man.buckets.len() {
                        let b = &man.buckets[i];
                        let slot: *mut BlockSlot =
                            (&raw mut batch.slots as *mut BlockSlot).wrapping_add(i);
                        let data: *mut u8 = if b.codec == CODEC_STORE {
                            (*slot).raw.data
                        } else {
                            (*slot).packed.data
                        };
                        let n: usize = b.compressed_size as usize;
                        ok = if data.is_null() && b.codec == CODEC_STORE && !source.is_null() {
                            // The final readback must still match the file hash
                            // computed during the first pass, even if input changed.
                            _fseeki64(source, (i * FILE_BLOCK) as i64, 0) == 0
                                && copy_staged(source, dest.fp, n)
                        } else {
                            fwrite(data.cast::<c_void>(), 1usize, n, dest.fp) == n
                        };
                        kram_progress_report(
                            0.85f64 + 0.12f64 * (i + 1usize) as f64 / man.buckets.len() as f64,
                            cstr!("Writing archive..."),
                        );
                        i += 1usize;
                    }
                }
            } else {
                let scratch: *mut u8 = batch.slots[0].raw.data;
                {
                    let mut pos: u64 = 0;
                    while ok && pos < offset {
                        let n: usize = if offset - pos > (8u32 * 1024u32 * 1024u32) as u64 {
                            (8u32 * 1024u32 * 1024u32) as usize
                        } else {
                            (offset - pos) as usize
                        };
                        ok = fread(scratch.cast::<c_void>(), 1usize, n, spool.fp) == n
                            && fwrite(scratch.cast::<c_void>(), 1usize, n, dest.fp) == n;
                        pos += n as u64;
                        kram_progress_report(
                            0.85f64 + 0.12f64 * pos as f64 / offset as f64,
                            cstr!("Writing archive..."),
                        );
                    }
                }
            }
        }
    }
    if let Some(file) = lost.file() {
        report_unreadable(file);
    }
    if !source.is_null() {
        fclose(source);
    }
    if !ok {
        if let Some(ref mut sp) = split_out {
            sp.abort();
        }
        if !dest.fp.is_null() {
            kram_output_abort(&raw mut dest);
        }
    }
    if !spool.fp.is_null() {
        kram_output_abort(&raw mut spool);
    }
    free(files.cast::<c_void>());
    buf_free(&raw mut header);
    buf_free(&raw mut packed);
    if ok && folder && split_out.is_none() {
        let mut check: PackCheck = PackCheck {
            manifest: &raw mut man,
            rejected: u64::MAX as usize,
            batch: &raw mut batch,
            ..unsafe { core::mem::zeroed() }
        };
        ok = kram_output_finish_checked(
            &raw mut dest,
            Some(check_new_archive),
            &raw mut check as *mut c_void,
        );
    }
    free(batch.group_sizes.cast::<c_void>());
    drop(storage);
    {
        let mut i: usize = 0;
        while i < batch.capacity {
            if !folder {
                buf_free(&raw mut (*(&raw mut batch.slots as *mut BlockSlot).wrapping_add(i)).raw);
            }
            buf_free(&raw mut (*(&raw mut batch.slots as *mut BlockSlot).wrapping_add(i)).packed);
            zstd_free_block_context(
                (*(&raw mut batch.slots as *mut BlockSlot).wrapping_add(i)).zstd,
            );
            i += 1usize;
        }
    }
    let shared: u64 = man.total_dedup_saved;
    drop(man);
    let vols = if let Some(ref mut sp) = split_out {
        if !ok || !sp.finish_verified((*list).count, total) {
            return false;
        }
        sp.vol_count()
    } else {
        if !ok || !folder && !kram_output_finish(&raw mut dest, (*list).count, total) {
            return false;
        }
        1
    };
    if !stats.is_null() {
        (*stats).file_count = (*list).count;
        (*stats).total_raw_bytes = total;
        (*stats).archive_bytes = size;
        (*stats).dedup_saved_bytes = shared;
        (*stats).elapsed_sec = kram_now_sec() - start;
    }
    kram_progress_report(1.0f64, cstr!("Done"));
    if !quiet {
        if vols > 1 {
            printf!(
                cstr!("Packed and verified %zu files into %zu volumes (%.2f MB -> %.2f MB) -> %s\n"),
                (*list).count,
                vols,
                total as f64 / 1048576.0f64,
                size as f64 / 1048576.0f64,
                split_out.as_ref().and_then(|s| s.first_path()).unwrap_or(path)
            );
        } else {
            printf!(
                cstr!("Packed and verified %zu files (%.2f MB -> %.2f MB) -> %s\n"),
                (*list).count,
                total as f64 / 1048576.0f64,
                size as f64 / 1048576.0f64,
                path
            );
        }
    }
    true
}

// When a large final dictionary would overlap several MiB of finished
// output, stage the completed buckets once, in archive order. Only the
// small-job path uses this spool and its contents cannot exceed the sum
// of the input bucket lengths. Neural trials retain their CPU fallback.
unsafe fn stage_completed(cpu: *mut BktCompCtx, n: usize, path: *mut i8) -> bool {
    let mut total: usize = 0;
    for i in 0..n {
        total += (*(*cpu).comp_bufs.wrapping_add(i)).len;
    }
    if total < (4u32 * 1024u32 * 1024u32) as usize {
        return true;
    }
    if !kram_spool_open(&raw mut (*cpu).spool, path) {
        return false;
    }
    let fp: *mut _iobuf = (*cpu).spool.fp;
    'cycle2: for i in 0..n {
        let data: *mut KramBuf = (*cpu).comp_bufs.wrapping_add(i);
        if (*data).len == 0 {
            continue 'cycle2;
        }
        if fwrite((*data).data as *mut c_void, 1usize, (*data).len, fp) != (*data).len {
            return false;
        }
        *(&raw mut (*cpu).staged as *mut usize).wrapping_add(i) = (*data).len;
        buf_free(data);
    }
    noted(fflush(fp) == 0) && _fseeki64(fp, 0i64, 0) == 0
}

unsafe fn copy_staged(src: *mut _iobuf, dest: *mut _iobuf, mut remaining: usize) -> bool {
    let mut buf = Vec::<u8>::new();
    if buf.try_reserve_exact(remaining.min(1 << 20)).is_err() {
        return false;
    }
    while remaining != 0 {
        let n = remaining.min(buf.capacity());
        if fread(buf.as_mut_ptr() as *mut c_void, 1usize, n, src) != n
            || fwrite(buf.as_mut_ptr() as *mut c_void, 1usize, n, dest) != n
        {
            return false;
        }
        remaining -= n;
    }
    true
}

// A neural candidate is tentative until the normal on-disk verification has
// compared its decoded bytes with the original and checked every file hash.
// Keep the CPU results in memory so only a failed candidate needs replacing.
unsafe fn write_solid(
    path: *mut i8,
    m: *mut KramManifest,
    cpu: *mut BktCompCtx,
    neural: *mut KramBuf,
    archive_size: *mut u64,
    used_neural: *mut bool,
) -> bool {
    let mut check: PackCheck = PackCheck {
        manifest: m,
        raw: (*cpu).raw_bufs,
        rejected: u64::MAX as usize,
        ..unsafe { core::mem::zeroed() }
    };
    loop {
        let mut offset: u64 = 0;
        *used_neural = false;
        {
            let mut i: usize = 0;
            while i < (*m).buckets.len() {
                let b = &mut (*m).buckets.as_mut_slice()[i];
                b.codec = if (*neural.wrapping_add(i)).len != 0 {
                    CODEC_NEURAL_GPU
                } else {
                    *(*cpu).codecs.wrapping_add(i)
                };
                b.compressed_size = (if (*neural.wrapping_add(i)).len != 0 {
                    (*neural.wrapping_add(i)).len
                } else {
                    if *(&raw mut (*cpu).staged as *mut usize).wrapping_add(i) != 0 {
                        *(&raw mut (*cpu).staged as *mut usize).wrapping_add(i)
                    } else {
                        (*(*cpu).comp_bufs.wrapping_add(i)).len
                    }
                }) as u64;
                b.payload_offset = offset;
                offset += b.compressed_size;
                if (*neural.wrapping_add(i)).len != 0 {
                    *used_neural = true;
                }
                i += 1usize;
            }
        }
        let mut raw: KramBuf = unsafe { core::mem::zeroed() };
        let mut packed: KramBuf = unsafe { core::mem::zeroed() };
        manifest_encode(m, &raw mut raw);
        if raw.len > (64u32 * 1024u32 * 1024u32) as usize {
            buf_free(&raw mut raw);
            return false;
        }
        let mut codec: u8 = (if (*m).mode == MODE_FAST {
            CODEC_ZSTD
        } else {
            CODEC_LZMA2
        }) as u8;
        let compressed: bool = (if codec as i32 == CODEC_ZSTD {
            zstd_compress_buf(raw.data, raw.len, 9, false, &raw mut packed) as i32
        } else {
            let level = if (*m).mode == MODE_BALANCED && raw.len >= 32 << 10 {
                2
            } else {
                6
            };
            lzma2_compress_buf(raw.data, raw.len, level, &raw mut packed) as i32
        }) != 0;
        if !compressed || packed.len >= raw.len {
            codec = CODEC_STORE as u8;
        }
        let meta: *mut KramBuf = if codec as i32 == CODEC_STORE {
            &raw mut raw
        } else {
            &raw mut packed
        };
        let mut prefix: [u8; 11] = *b"KRAM\x02\x00\x00\x00\x00\x00\x00";
        prefix[6] = codec;
        wr_u32le(
            (prefix.as_mut_ptr()).wrapping_add(6).wrapping_add(1),
            (*meta).len as u32,
        );
        *archive_size = size_of::<[u8; 11]>() as u64 + (*meta).len as u64 + offset;
        let split_bytes = kram_split_bytes();
        let use_split = split_bytes != 0 && *archive_size > split_bytes;
        let mut dest: KramOutput = unsafe { core::mem::zeroed() };
        let mut split_out: Option<KramSplitOut> = None;
        let opened: bool = if use_split {
            split_out = KramSplitOut::open(path, *archive_size, split_bytes);
            split_out.is_some()
        } else {
            kram_output_open(&raw mut dest, path)
        };
        let mut ok: bool = opened
            && if let Some(ref mut sp) = split_out {
                sp.write(prefix.as_ptr(), size_of::<[u8; 11]>())
                    && sp.write((*meta).data, (*meta).len)
            } else {
                fwrite(
                    prefix.as_mut_ptr() as *mut c_void,
                    1usize,
                    size_of::<[u8; 11]>(),
                    dest.fp,
                ) == size_of::<[u8; 11]>()
                    && fwrite((*meta).data as *mut c_void, 1usize, (*meta).len, dest.fp)
                        == (*meta).len
            };
        buf_free(&raw mut raw);
        buf_free(&raw mut packed);
        if !opened {
            return false;
        }
        {
            let mut i: usize = 0;
            while ok && i < (*m).buckets.len() {
                let src: *mut KramBuf = if (*neural.wrapping_add(i)).len != 0 {
                    neural.wrapping_add(i)
                } else {
                    (*cpu).comp_bufs.wrapping_add(i)
                };
                let staged = *(&raw mut (*cpu).staged as *mut usize).wrapping_add(i);
                ok = if let Some(ref mut sp) = split_out {
                    if staged != 0 {
                        sp.copy_from_file((*cpu).spool.fp, staged)
                    } else {
                        sp.write((*src).data, (*src).len)
                    }
                } else if staged != 0 {
                    copy_staged((*cpu).spool.fp, dest.fp, staged)
                } else {
                    fwrite((*src).data as *mut c_void, 1usize, (*src).len, dest.fp) == (*src).len
                };
                kram_progress_report(
                    0.95f64 + 0.03f64 * (i + 1usize) as f64 / (*m).buckets.len() as f64,
                    cstr!("Writing archive..."),
                );
                i += 1usize;
            }
        }
        if !ok {
            if let Some(ref mut sp) = split_out {
                sp.abort();
            } else {
                kram_output_abort(&raw mut dest);
            }
            return false;
        }
        if !*used_neural {
            {
                let mut i: usize = 0;
                while i < (*m).buckets.len() {
                    buf_free((*cpu).comp_bufs.wrapping_add(i));
                    i += 1usize;
                }
            }
            return if let Some(ref mut sp) = split_out {
                sp.finish_verified((*m).files.len(), (*m).total_raw_bytes)
            } else {
                kram_output_finish(&raw mut dest, (*m).files.len(), (*m).total_raw_bytes)
            };
        }
        check.rejected = u64::MAX as usize;
        let verified = if let Some(ref mut sp) = split_out {
            if !sp.finish_verified(0, 0) {
                false
            } else if let Some(first) = sp.first_path() {
                kram_progress_report(0.98, cstr!("Verifying archive..."));
                let ok = check_new_archive(first, &raw mut check as *mut c_void);
                if !ok {
                    sp.abort();
                }
                ok
            } else {
                sp.abort();
                false
            }
        } else {
            kram_output_finish_checked(
                &raw mut dest,
                Some(check_new_archive),
                &raw mut check as *mut c_void,
            )
        };
        if verified {
            return true;
        }
        if check.rejected >= (*m).buckets.len() || (*neural.wrapping_add(check.rejected)).len == 0 {
            return false;
        }
        buf_free(neural.wrapping_add(check.rejected));
    }
}

pub(crate) unsafe fn kram_pack_list(
    in_list: *mut KramInList,
    output_path: *mut i8,
    mode: i32,
    nopts: *mut KramNeuralOpts,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    let t0: f64 = kram_now_sec();
    if in_list.is_null() || (*in_list).count == 0usize {
        fprintf!(error_stream(), cstr!("Error: no input files to pack\n"));
        return false;
    }
    let mut bytes: u64 = 0;
    let mut names: u64 = 0;
    {
        let mut i: usize = 0;
        while i < (*in_list).count {
            names += strlen((*(*in_list).items.wrapping_add(i)).rel_path) as u64;
            if names + (39usize * (*in_list).count) as u64 > (64u32 * 1024u32 * 1024u32) as u64 {
                fprintf!(
                    error_stream(),
                    cstr!("File list exceeds the KRAM manifest size limit.\n")
                );
                return false;
            }
            if (*(*in_list).items.wrapping_add(i)).size > u64::MAX - bytes {
                return false;
            }
            bytes += (*(*in_list).items.wrapping_add(i)).size;
            i += 1usize;
        }
    }
    if bytes > (64u32 * 1024u32 * 1024u32) as u64 || (*in_list).count > 4096usize {
        return stream_pack(in_list, output_path, mode, bytes, stats, quiet);
    }
    let file_count = (*in_list).count;
    let mut files = Vec::new();
    let mut work = Vec::new();
    let mut man = KramManifest::new(mode, bytes);
    if files.try_reserve_exact(file_count).is_err()
        || work.try_reserve_exact(file_count).is_err()
        || man.files.try_reserve_exact(file_count).is_err()
    {
        return false;
    }
    // Borrow the path strings. Only the manifest keeps an owned copy of each name.
    files.extend_from_slice(core::slice::from_raw_parts((*in_list).items, file_count));
    qsort(
        files.as_mut_ptr().cast(),
        file_count,
        size_of::<KramInFile>(),
        Some(cmp_file_item),
    );
    let mut pool = ChunkPool::new(file_count);
    let mut prep: KramProgSpan = core::mem::zeroed();
    let units = bytes + file_count as u64 * 4096;
    // Every file stays in memory until it is compressed.
    let mut work_mib = kram_half_mib(bytes, 1024);
    let prep_bytes = u64::from(work_mib / 8) << 20;
    let extra = if mode == MODE_FAST { 2 } else { 8 };
    let prep_workers = worker_limit(work_mib, 16, 8 + (bytes >> 22).min(extra) as i32);
    let nested_workers = worker_limit(work_mib, 64, 16);
    let image_workers = worker_limit(work_mib, 32, 16);
    // So does what is unwrapped out of them. All files together may take one
    // full block and then the same multiple of their size as a single file.
    let room_mib = 512 + ((bytes * Allowance::GROWTH as u64) >> 20) as u32;
    let room_mib = kram_half_mib(bytes, room_mib);
    let mut room = AtomicI64::new(0);
    let mut in_order = false;
    while man.files.len() < files.len() {
        let first = man.files.len();
        if first == 0 {
            work.clear();
            work.resize_with(file_count, PackFileWork::default);
            find_delta_bases(&files, &mut work);
            pool = ChunkPool::new(file_count);
            room = AtomicI64::new(i64::from(room_mib) << 20);
            kram_prog_span_init(
                &mut prep,
                0.02,
                0.32,
                3 * units,
                cstr!("Reading and transforming files..."),
            );
        }
        let mut end = first + 1;
        let mut bytes_in_batch = files[first].size;
        while end < files.len()
            && end - first < 1024
            && bytes_in_batch + files[end].size <= prep_bytes
        {
            bytes_in_batch += files[end].size;
            end += 1;
        }
        // Reading and hashing the largest files first lets small files fill
        // gaps between workers without changing the order in the manifest.
        let mut reads: Vec<_> = (first..end).map(|id| id as u16).collect();
        heavy_first(&mut reads, prep_workers as usize, |&id| {
            files[usize::from(id)].size as usize
        });
        let lost = LostInput::default();
        let mut ctx = ReadCtx {
            lost: &lost,
            room: &room,
            files: files.as_ptr(),
            work: work.as_mut_ptr(),
            multi_file: file_count > 1,
            span: &mut prep,
            jobs: reads.as_ptr(),
        };
        kram_parallel_read(
            (*in_list).remote,
            end - first,
            prep_workers,
            par_read_hash,
            (&raw mut ctx).cast(),
        );
        drop(reads);
        if let Some(i) = (first..end).find(|&i| !work[i].ok) {
            // Skipped files are not ready either. Name the one that failed.
            report_unreadable(lost.file().unwrap_or(&files[i]));
            return false;
        }
        let mut jobs = transform_jobs(&files, &mut work, first, end, &mut prep);
        // Nested archives and images may expand many times over.
        let mut workers = prep_workers;
        let mut compressed = 0;
        for &id in &jobs {
            let data = work[usize::from(id)].raw.bytes();
            if data.starts_with(&[0xff, 0xd8]) {
                workers = workers.min(image_workers);
            } else if data.starts_with(b"PK\x03\x04") || data.starts_with(&[31, 139]) {
                workers = workers.min(nested_workers);
                compressed += 1;
            } else if data.starts_with(b"\x89PNG") {
                // One Deflate stream like the others, but it expands only once.
                compressed += 1;
            }
        }
        // Byte counts alone understate the cost of many small Deflate jobs.
        if compressed >= 64 {
            workers = workers.max((8 + compressed / 64).min(nested_workers).min(image_workers));
        }
        // JPEG walks coefficients and tests several entropy models. Start it
        // alongside the large containers that need multiple Deflate trials.
        heavy_first(&mut jobs, workers as usize, |&id| {
            let bytes = work[usize::from(id)].raw.bytes();
            if bytes.starts_with(&[0xff, 0xd8]) {
                bytes.len() * 32
            } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE") {
                bytes.len() * 4
            } else if bytes.starts_with(b"PK\x03\x04")
                || bytes.starts_with(&[31, 139])
                || bytes.starts_with(b"%PDF")
            {
                bytes.len() * 8
            } else {
                bytes.len()
            }
        });
        if in_order {
            jobs.sort_unstable();
        }
        let mut jobs = jobs.as_slice();
        while !jobs.is_empty() {
            let count = if in_order {
                sure_to_fit(jobs, &work, room.load(Relaxed))
            } else {
                jobs.len()
            };
            ctx.work = work.as_mut_ptr();
            ctx.span = &mut prep;
            ctx.jobs = jobs.as_ptr();
            kram_parallel_for(count, workers, Some(par_transform), (&raw mut ctx).cast());
            jobs = &jobs[count..];
        }
        if !in_order && room.load(Relaxed) < 0 {
            // The files unpack to more than KRAM should hold in memory. Which
            // of them came first was up to the workers. Start again and go
            // by their order, so that the same files give the same archive.
            in_order = true;
            man.files.clear();
            continue;
        }

        pool.plan_batch(work[first..end].iter().map(|w| &w.tx));
        // Commit in sorted order, even when the transforms completed out of order.
        for i in first..end {
            if let Some(id) = work[i].base {
                let base = &mut work[usize::from(id)];
                if base.last_use == i {
                    buf_free(&mut base.raw);
                }
            }
            let Some(entry) = man.append_file(&files[i]) else {
                return false;
            };
            let w = &mut work[i];
            let root = if w.copy_distance != 0 {
                let original = &man.files[i - usize::from(w.copy_distance)].root;
                pool.dedup_saved += original.stream_bytes();
                original.clone()
            } else {
                pool_ingest_tx(&mut pool, core::mem::take(&mut w.tx), Some(&w.hash))
            };
            (*entry).blake3 = w.hash;
            (*entry).root = root;
            kram_prog_span_add(&mut prep, files[i].size + 4096);
        }
    }
    drop(work);
    drop(files);
    let total_raw: u64 = bytes;
    let mut classes = [0; 16];
    let mut raw = [KramBuf::EMPTY; 16];
    let text_window = if matches!(mode, MODE_BALANCED | MODE_MAX) {
        pool.text_window(mode)
    } else {
        0
    };
    let Some(n_buckets) = pool.finish(&mut man, &mut classes, &mut raw, MAX_BLOCK as usize) else {
        // The files unpack to more than a solid archive can hold. Pack them
        // as they are, in the small blocks used for large folders.
        drop(man);
        return stream_pack(in_list, output_path, mode, bytes, stats, quiet);
    };
    let bkt_raw = raw.as_mut_ptr();
    let bkt_classes = classes.as_mut_ptr();
    // Keep the input for a bucket only until its last candidate is ready.
    // Small buckets finish first to leave space for large match tables.
    let mut bkt_codecs: [i32; 16] = [0; 16];
    let mut bkt_comp: [KramBuf; 16] = [unsafe { core::mem::zeroed() }; 16];
    let mut neural: [KramBuf; 16] = [unsafe { core::mem::zeroed() }; 16];
    let cpu_m: i32 = if mode == MODE_NEURAL { MODE_MAX } else { mode };
    let mut comp_span: KramProgSpan = unsafe { core::mem::zeroed() };
    let mut bctx: BktCompCtx = BktCompCtx {
        classes: bkt_classes,
        raw_bufs: bkt_raw,
        codecs: bkt_codecs.as_mut_ptr(),
        comp_bufs: &raw mut bkt_comp as *mut KramBuf,
        mode: cpu_m,
        span: &raw mut comp_span,
        retain_neural: mode == MODE_NEURAL,
        ..unsafe { core::mem::zeroed() }
    };
    let mut lengths: [usize; 16] = [0; 16];
    let mut cost: [usize; 16] = [0; 16];
    let mut comp_units: u64 = 0;
    {
        let mut i: usize = 0;
        while i < n_buckets {
            *(lengths.as_mut_ptr()).wrapping_add(i) = (*bkt_raw.wrapping_add(i)).len;
            if *bkt_classes.wrapping_add(i) == SCLASS_TEXT_PROSE {
                *(&raw mut bctx.window as *mut u32).wrapping_add(i) = text_window;
            }
            if *bkt_classes.wrapping_add(i) == SCLASS_FLOAT_PLANES && cpu_m != MODE_FAST {
                *(&raw mut bctx.window as *mut u32).wrapping_add(i) = 1024u32 * 1024u32;
            }
            *(cost.as_mut_ptr()).wrapping_add(i) =
                if *(&raw mut bctx.window as *mut u32).wrapping_add(i) != 0
                    && (*(&raw mut bctx.window as *mut u32).wrapping_add(i) as usize)
                        < *(lengths.as_mut_ptr()).wrapping_add(i)
                {
                    *(&raw mut bctx.window as *mut u32).wrapping_add(i) as usize
                } else {
                    *(lengths.as_mut_ptr()).wrapping_add(i)
                };
            comp_units += backend_cpu_work_units(
                *bkt_classes.wrapping_add(i),
                *(lengths.as_mut_ptr()).wrapping_add(i),
                cpu_m,
            );
            let mut j: usize = i;
            while j != 0
                && *(lengths.as_mut_ptr())
                    .wrapping_add(*(&raw mut bctx.order as *mut usize).wrapping_add(j - 1usize))
                    > *(lengths.as_mut_ptr()).wrapping_add(i)
            {
                *(&raw mut bctx.order as *mut usize).wrapping_add(j) =
                    *(&raw mut bctx.order as *mut usize).wrapping_add(j - 1usize);
                j -= 1usize;
            }
            *(&raw mut bctx.order as *mut usize).wrapping_add(j) = i;
            i += 1usize;
        }
    }
    kram_prog_span_init(
        &raw mut comp_span,
        0.34f64,
        if mode == MODE_NEURAL {
            0.42f64
        } else {
            0.58f64
        },
        comp_units,
        cstr!("Compressing buckets..."),
    );
    // LZMA's search tables use several times the dictionary size. Charge
    // for both candidates while they compete on independent buckets.
    let compression_mib: u32 = kram_half_mib(0, 1024u32);
    work_mib = if compression_mib > 512u32 {
        512u32
    } else {
        compression_mib
    };
    let fast: bool = cpu_m == MODE_FAST;
    let batch_limit: usize =
        work_mib as usize * 1024usize * 1024usize / (if fast { 8 } else { 16 }) as usize;
    let workers: i32 = worker_limit(
        work_mib,
        (if fast { 16 } else { 64 }) as u32,
        if fast { 10 } else { 8 },
    );
    let mut ready: bool = true;
    let mut first: usize = 0;
    'cycle12: while first < n_buckets {
        let mut end: usize = first;
        let mut queued: usize = 0;
        loop {
            queued += *(cost.as_mut_ptr()).wrapping_add(
                *(&raw mut bctx.order as *mut usize).wrapping_add({
                    let before = end;
                    end += 1;
                    before
                }),
            );
            if !(end < n_buckets
                && queued
                    + *(cost.as_mut_ptr())
                        .wrapping_add(*(&raw mut bctx.order as *mut usize).wrapping_add(end))
                    <= batch_limit)
            {
                break;
            }
        }
        if end == n_buckets
            && *(cost.as_mut_ptr())
                .wrapping_add(*(&raw mut bctx.order as *mut usize).wrapping_add(end - 1usize))
                >= (8u32 * 1024u32 * 1024u32) as usize
            && mode != MODE_FAST
            && mode != MODE_NEURAL
            && !stage_completed(&raw mut bctx, n_buckets, output_path)
        {
            ready = false;
            break 'cycle12;
        }
        if (mode == MODE_BALANCED || mode == MODE_MAX) && kram_cpu_count() > 1 {
            let mut jobs: [KramCpuBucket; 16] = unsafe { core::mem::zeroed() };
            let batch = &mut jobs[..end - first];
            for (job, &i) in batch.iter_mut().zip(&bctx.order[first..end]) {
                *job = KramCpuBucket {
                    sc: *bkt_classes.add(i),
                    raw: bkt_raw.add(i),
                    window: bctx.window[i],
                    codec: bkt_codecs.as_mut_ptr().add(i),
                    packed: bkt_comp.as_mut_ptr().add(i),
                };
            }
            backend_compress_batch(batch, mode, bctx.span, compression_mib);
            {
                let mut j: usize = first;
                while j < end {
                    release_bucket(
                        &raw mut bctx,
                        *(&raw mut bctx.order as *mut usize).wrapping_add(j),
                    );
                    j += 1usize;
                }
            }
        } else {
            bctx.threads = if fast {
                1
            } else {
                worker_limit(work_mib, 64u32, if end - first == 1usize { 3 } else { 2 })
            };
            bctx.end = end;
            kram_parallel_for(
                end - first,
                workers,
                Some(par_compress_bucket),
                &raw mut bctx as *mut c_void,
            );
        }
        first = end;
    }
    // Decide eligibility before starting CUDA. A missing model, tiny input or
    // very repetitive text should cost only the normal CPU pass.
    if mode == MODE_NEURAL {
        let mut units: u64 = 0;
        let mut eligible: [bool; 16] = [false; 16];
        {
            let mut i: usize = 0;
            while i < n_buckets {
                *(&raw mut eligible as *mut bool).wrapping_add(i) =
                    neural_eligible_class(*bkt_classes.wrapping_add(i))
                        && (*bkt_raw.wrapping_add(i)).len >= 2048usize
                        && (*(&raw mut bkt_comp as *mut KramBuf).wrapping_add(i)).len as f64
                            / (*bkt_raw.wrapping_add(i)).len as f64
                            >= 0.08f64;
                if *(&raw mut eligible as *mut bool).wrapping_add(i) {
                    units += (*bkt_raw.wrapping_add(i)).len as u64;
                }
                i += 1usize;
            }
        }
        if units != 0 {
            let mut n_span: KramProgSpan = unsafe { core::mem::zeroed() };
            kram_prog_span_init(
                &raw mut n_span,
                0.76f64,
                0.16f64,
                units,
                cstr!("Running neural GPU pass..."),
            );
            {
                let mut i: usize = 0;
                while i < n_buckets {
                    'step17: {
                        if !*(&raw mut eligible as *mut bool).wrapping_add(i) {
                            break 'step17;
                        }
                        if !kram_neural_compress(
                            (*bkt_raw.wrapping_add(i)).data,
                            (*bkt_raw.wrapping_add(i)).len,
                            nopts,
                            (&raw mut neural as *mut KramBuf).wrapping_add(i),
                        ) || (*(&raw mut neural as *mut KramBuf).wrapping_add(i)).len
                            >= (*(&raw mut bkt_comp as *mut KramBuf).wrapping_add(i)).len
                        {
                            buf_free((&raw mut neural as *mut KramBuf).wrapping_add(i));
                        }
                        kram_prog_span_add(&raw mut n_span, (*bkt_raw.wrapping_add(i)).len as u64);
                    }
                    i += 1usize;
                }
            }
        }
    }
    kram_progress_report(0.92f64, cstr!("Finalizing archive..."));
    if man.buckets.try_reserve_exact(n_buckets).is_ok() {
        for i in 0..n_buckets {
            man.buckets.push(KramBucketRec {
                id: i as u16,
                sclass: *bkt_classes.add(i),
                raw_size: lengths[i] as u64,
                ..Default::default()
            });
            if neural[i].len == 0 {
                buf_free(bkt_raw.add(i));
            }
        }
    }

    let saved: u64 = man.total_dedup_saved;
    let mut archive_size: u64 = 0;
    let mut used_neural: bool = false;
    let wrote: bool = ready
        && man.buckets.len() == n_buckets
        && write_solid(
            output_path,
            &raw mut man,
            &raw mut bctx,
            &raw mut neural as *mut KramBuf,
            &raw mut archive_size,
            &raw mut used_neural,
        );
    if !bctx.spool.fp.is_null() {
        kram_output_abort(&raw mut bctx.spool);
    }
    {
        let mut i: usize = 0;
        while i < n_buckets {
            buf_free(bkt_raw.wrapping_add(i));
            buf_free((&raw mut bkt_comp as *mut KramBuf).wrapping_add(i));
            buf_free((&raw mut neural as *mut KramBuf).wrapping_add(i));
            i += 1usize;
        }
    }
    drop(man);

    let elapsed: f64 = kram_now_sec() - t0;
    if !stats.is_null() {
        (*stats).file_count = file_count;
        (*stats).total_raw_bytes = total_raw;
        (*stats).archive_bytes = archive_size;
        (*stats).dedup_saved_bytes = saved;
        (*stats).elapsed_sec = elapsed;
    }
    if wrote {
        kram_progress_report(1.0f64, cstr!("Done"));
    }
    if !quiet && wrote {
        if used_neural {
            fprintf!(error_stream(), cstr!("Restoring this archive requires a compatible NVIDIA GPU and the matching model.\n"));
        }
        let mb: f64 = total_raw as f64 / 1048576.0f64;
        let ratio: f64 = if total_raw != 0 {
            100.0f64 * archive_size as f64 / total_raw as f64
        } else {
            0.0f64
        };
        printf!(
            cstr!("Packed %zu files (%.2f MB -> %.2f MB, %.2f%%) in %.2fs (%.1f MB/s) -> %s\n"),
            file_count,
            mb,
            archive_size as f64 / 1048576.0f64,
            ratio,
            elapsed,
            if elapsed > 0.0f64 {
                mb / elapsed
            } else {
                0.0f64
            },
            output_path
        );
    }
    wrote
}

pub(crate) unsafe fn reader_close(r: *mut Reader) {
    if !(*r).multi.is_null() {
        *(*r).unreadable.get_mut() |= (*(*r).multi).io_error.load(Relaxed);
        drop(Box::from_raw((*r).multi));
        (*r).multi = ptr::null_mut();
    }
    if !(*r).fp.is_null() {
        *(*r).unreadable.get_mut() |= ferror((*r).fp) != 0;
        fclose((*r).fp);
    }
    if !(*r).cache.is_null() {
        // Zero capacity marks storage borrowed from the packing batch.
        {
            let mut i: usize = 0;
            while i < (*r).man.buckets.len() {
                if (*(*r).cache.wrapping_add(i)).cap != 0 {
                    buf_free((*r).cache.wrapping_add(i));
                }
                i += 1usize;
            }
        }
        free((*r).cache as *mut c_void);
    }
    (*r).fp = ptr::null_mut();
    (*r).cache = ptr::null_mut();
    (*r).man = KramManifest::default();
}

unsafe fn valid_node(
    node: &KramTxNode,
    m: &KramManifest,
    index: usize,
    root: bool,
    budget: &mut u64,
) -> bool {
    if node.kind == TX_RAW && (node.streams.len() != 1 || !node.children.is_empty()) {
        return false;
    }
    if node.kind == TX_DELTA_REF {
        let mut base = 0;
        if !root
            || !tx_delta_base_idx(node.meta.as_ptr(), node.meta.len(), &mut base)
            || base as usize >= index
            || m.files[base as usize].root.kind == TX_DELTA_REF
        {
            return false;
        }
    }
    for stream in &node.streams {
        let Some(next) = budget.checked_sub(stream.raw_len) else {
            return false;
        };
        *budget = next;
        let mut remaining = stream.raw_len;
        for &id in &stream.chunk_ids {
            let Some(chunk) = m.chunks.get(id as usize) else {
                return false;
            };
            let Some(bytes) = remaining.checked_sub(chunk.len) else {
                return false;
            };
            remaining = bytes;
        }
        if remaining != 0 {
            return false;
        }
    }
    node.children
        .iter()
        .all(|child| valid_node(child, m, index, false, budget))
}

unsafe fn valid_layout(r: *mut Reader, payload_size: u64) -> bool {
    let manifest = &(*r).man;
    let mut next = 0;
    for bucket in &manifest.buckets {
        if bucket.payload_offset != next
            || bucket.raw_size == 0
            || bucket.compressed_size == 0
            || bucket.compressed_size > payload_size - next
            || bucket.compressed_size > MAX_BLOCK
            || bucket.raw_size > MAX_BLOCK
            || (bucket.codec == CODEC_STORE && bucket.compressed_size != bucket.raw_size)
        {
            return false;
        }
        let meta = &bucket.codec_meta;
        if !meta.is_empty() {
            if bucket.codec != CODEC_NEURAL_GPU
                || meta.len() != 45
                || !meta.starts_with(b"CPU1")
                || i32::from(meta[4]) >= CODEC_NEURAL_GPU
            {
                return false;
            }
            let split = u64::from_le_bytes(meta[5..13].try_into().unwrap());
            if !(16..bucket.compressed_size).contains(&split) {
                return false;
            }
        }
        next += bucket.compressed_size;
    }
    if next != payload_size {
        return false;
    }

    let mut remaining = manifest.total_raw_bytes;
    for (i, file) in manifest.files.iter().enumerate() {
        let name = file.path.as_bytes();
        if file.raw_size > remaining || name.len() + 2 >= 4096 || !valid_entry_name(name) {
            return false;
        }
        remaining -= file.raw_size;
        let raw = file.root.kind == TX_RAW;
        let mut budget = if raw { file.raw_size } else { MAX_BLOCK };
        if file.raw_size > budget || !valid_node(&file.root, manifest, i, true, &mut budget) {
            return false;
        }
        if raw {
            if budget != 0 {
                return false;
            }
            continue;
        }

        // Deduplication can hide how much data a transform must rebuild.
        // Include its input streams, output and any earlier file it needs.
        let mut scratch = file.raw_size + MAX_BLOCK - budget;
        if file.root.kind == TX_DELTA_REF {
            let mut base = 0;
            let meta = &file.root.meta;
            if !tx_delta_base_idx(meta.as_ptr(), meta.len(), &mut base) {
                return false;
            }
            let size = manifest.files[base as usize].raw_size;
            scratch = if size > 64 << 20 {
                size
            } else {
                scratch + size
            };
        }
        // Count even an empty transform. Zero must mean that all entries are
        // raw, since the block reader then uses the only stream of each.
        (*r).largest_transform = (*r).largest_transform.max(scratch).max(1);
    }
    remaining == 0
}

unsafe fn reader_open_file(r: *mut Reader, fp: *mut _iobuf) -> bool {
    r.write(Reader::default());
    (*r).fp = fp;
    if (*r).fp.is_null() {
        *(*r).unreadable.get_mut() = true;
        return false;
    }
    let mut hdr: [u8; 11] = [0; 11];
    let mut decoded: KramBuf = unsafe { core::mem::zeroed() };
    let size: i64 = if _fseeki64((*r).fp, 0i64, 2) != 0 {
        -1i64
    } else {
        _ftelli64((*r).fp)
    };
    'fail: {
        if size < size_of::<[u8; 11]>() as i64
            || _fseeki64((*r).fp, 0i64, 0) != 0
            || fread(
                hdr.as_mut_ptr() as *mut c_void,
                1usize,
                size_of::<[u8; 11]>(),
                (*r).fp,
            ) != size_of::<[u8; 11]>()
            || memcmp(
                hdr.as_mut_ptr() as *mut c_void,
                cstr!("KRAM\x02\0") as *mut c_void,
                6usize,
            ) != 0
        {
            break 'fail;
        }
        let n: u32 = rd_u32le((hdr.as_mut_ptr()).wrapping_add(6).wrapping_add(1));
        let codec: i32 = hdr[6] as i32;
        if n == 0
            || n > 64u32 * 1024u32 * 1024u32
            || n as u64 > size as u64 - size_of::<[u8; 11]>() as u64
            || codec > CODEC_LZMA2
        {
            break 'fail;
        }
        (*r).size = size as u64;
        (*r).payload = (size_of::<[u8; 11]>() + n as usize) as u64;
        let n = n as usize;
        let ok = if codec == CODEC_LZMA2 {
            lzma2_decode_manifest(fp, n, &mut decoded)
        } else {
            let meta = malloc(n);
            if meta.is_null() {
                break 'fail;
            }
            let read = fread(meta, 1, n, fp) == n;
            if codec == CODEC_STORE {
                decoded = KramBuf {
                    data: meta.cast(),
                    len: n,
                    cap: n,
                };
                read
            } else {
                let ok =
                    read && backend_decompress_cpu(codec, meta.cast(), n, &mut decoded, 64 << 20);
                free(meta);
                ok
            }
        };
        if !ok
            || !manifest_decode(decoded.data, decoded.len, &raw mut (*r).man)
            || !valid_layout(r, (*r).size - (*r).payload)
        {
            break 'fail;
        }
        if !(*r).man.buckets.is_empty() {
            (*r).cache = calloc((*r).man.buckets.len(), size_of::<KramBuf>()).cast::<KramBuf>();
            if (*r).cache.is_null() {
                break 'fail;
            }
        }
        buf_free(&raw mut decoded);
        return true;
    }
    buf_free(&raw mut decoded);
    *(*r).unreadable.get_mut() = size < 0;
    reader_close(r);
    false
}

unsafe fn reader_open_multi(
    r: *mut Reader,
    paths: Vec<alloc::ffi::CString>,
    lens: Vec<u64>,
) -> bool {
    r.write(Reader::default());
    let Some(multi) = KramMultiVol::new(paths, lens) else {
        *(*r).unreadable.get_mut() = true;
        return false;
    };
    let size = multi.total;
    (*r).multi = Box::into_raw(multi);
    let mut hdr: [u8; 11] = [0; 11];
    let mut decoded: KramBuf = unsafe { core::mem::zeroed() };
    'fail: {
        if size < size_of::<[u8; 11]>() as u64
            || !read_multi_at(r, 0, hdr.as_mut_ptr(), size_of::<[u8; 11]>())
            || memcmp(
                hdr.as_mut_ptr() as *mut c_void,
                cstr!("KRAM\x02\0") as *mut c_void,
                6usize,
            ) != 0
        {
            break 'fail;
        }
        let n: u32 = rd_u32le((hdr.as_mut_ptr()).wrapping_add(6).wrapping_add(1));
        let codec: i32 = hdr[6] as i32;
        if n == 0
            || n > 64u32 * 1024u32 * 1024u32
            || n as u64 > size - size_of::<[u8; 11]>() as u64
            || codec > CODEC_LZMA2
        {
            break 'fail;
        }
        (*r).size = size;
        (*r).payload = (size_of::<[u8; 11]>() + n as usize) as u64;
        let n = n as usize;
        let meta = malloc(n);
        if meta.is_null() {
            break 'fail;
        }
        let read = read_multi_at(r, size_of::<[u8; 11]>() as u64, meta.cast(), n);
        let ok = if codec == CODEC_STORE {
            decoded = KramBuf {
                data: meta.cast(),
                len: n,
                cap: n,
            };
            read
        } else {
            let ok = read && backend_decompress_cpu(codec, meta.cast(), n, &mut decoded, 64 << 20);
            free(meta);
            ok
        };
        if !ok
            || !manifest_decode(decoded.data, decoded.len, &raw mut (*r).man)
            || !valid_layout(r, (*r).size - (*r).payload)
        {
            break 'fail;
        }
        if !(*r).man.buckets.is_empty() {
            (*r).cache = calloc((*r).man.buckets.len(), size_of::<KramBuf>()).cast::<KramBuf>();
            if (*r).cache.is_null() {
                break 'fail;
            }
        }
        buf_free(&raw mut decoded);
        return true;
    }
    buf_free(&raw mut decoded);
    reader_close(r);
    false
}

unsafe fn reader_open(r: *mut Reader, path: *mut i8) -> bool {
    let bytes = core::ffi::CStr::from_ptr(path).to_bytes();
    match kram_split_discover(bytes) {
        SplitDiscovery::NotSplit => reader_open_file(r, kram_open_read(path)),
        SplitDiscovery::MissingFirst(m) => {
            r.write(Reader::default());
            fprintf!(
                error_stream(),
                cstr!("Error: missing KRAM volume: %s\n"),
                m.as_ptr().cast_mut()
            );
            (*r).reported = true;
            false
        }
        SplitDiscovery::Found { paths, lens } => reader_open_multi(r, paths, lens),
    }
}

// Like kram_input_report. Call it once the reader is closed.
unsafe fn reader_report(r: &Reader, path: *mut i8) -> bool {
    if r.reported {
        return true;
    }
    let failed = r.unreadable.load(Relaxed);
    if failed {
        fprintf!(
            error_stream(),
            cstr!("Error: cannot read KRAM archive: %s\n"),
            path
        );
    }
    failed
}

// Zstd can decode with its source at the end of the destination buffer.
// Leave room for one 128 KiB block plus frame headers, then check the
// frame's actual margin before allowing either range to overlap.
const FRAME_GAP: usize = 132 << 10;

unsafe fn read_frame(
    b: &KramBucketRec,
    read: impl FnOnce(*mut u8, usize) -> bool,
) -> Option<KramBuf> {
    // valid_layout has already bounded both sizes and rejected zeroes.
    let n = b.compressed_size as usize;
    let out = b.raw_size as usize;
    let in_place = b.codec == CODEC_ZSTD
        && b.codec_meta.is_empty()
        && n > FRAME_GAP
        && n <= out
        && out <= 64 << 20;
    let cap = if in_place { out + FRAME_GAP } else { n };
    let data = malloc(cap).cast::<u8>();
    if data.is_null() {
        return None;
    }
    if !read(data.add(cap - n), n) {
        free(data.cast());
        return None;
    }
    // The spare space in an in-place slot precedes the encoded bytes.
    // Do not expose any of that space as initialized data.
    Some(KramBuf {
        data,
        cap,
        len: if in_place { 0 } else { n },
    })
}

// The slot owns the destination. Retain it even for older Zstd streams
// that need separate input, copying only the packed bytes in that case.
unsafe fn decode_frame(slot: &mut KramBuf, b: &KramBucketRec) -> bool {
    let n = b.compressed_size as usize;
    let out = b.raw_size as usize;
    debug_assert!(slot.len == 0 && slot.cap == out + FRAME_GAP && b.codec == CODEC_ZSTD);
    let input = slot.data.add(slot.cap - n);
    if ZSTD_decompressionMargin(input.cast(), n) <= FRAME_GAP
        && ZSTD_getFrameContentSize(input.cast(), n) == out as u64
    {
        if ZSTD_decompress(slot.data.cast(), out, input.cast(), n) != out {
            return false;
        }
        slot.len = out;
        return true;
    }
    let packed = malloc(n).cast::<u8>();
    if packed.is_null() {
        return false;
    }
    ptr::copy_nonoverlapping(input, packed, n);
    let ok = backend_decompress_cpu(CODEC_ZSTD, packed, n, slot, out);
    free(packed.cast());
    ok && slot.len == out
}

// A worker owns just one cache slot. The shared file handle, cache eviction
// and error reporting stay on the calling thread.
unsafe extern "C" fn decode_slot(index: usize, arg: *mut c_void) {
    let batch: *mut DecodeBatch = arg.cast::<DecodeBatch>();
    let id: usize = (*batch).first + index;
    let b = &(*(*batch).reader).man.buckets.as_slice()[id];
    let raw: *mut KramBuf = (*(*batch).reader).cache.wrapping_add(id);
    // Read back the saved bytes even when we can reuse the write buffers.
    // check_new_archive has checked all lengths and codecs against the writer.
    let check: *mut PackCheck = (*(*batch).reader).check;
    if !check.is_null() && !(*check).batch.is_null() {
        let s: *mut BlockSlot =
            (&raw mut (*(*check).batch).slots as *mut BlockSlot).wrapping_add(index);
        let n: usize = b.compressed_size as usize;
        if b.codec != CODEC_STORE && n > (*s).packed.cap {
            let p: *mut u8 = realloc((*s).packed.data as *mut c_void, n).cast::<u8>();
            if p.is_null() {
                return;
            }
            (*s).packed.data = p;
            (*s).packed.cap = n;
        }
        let buf: *mut u8 = if b.codec == CODEC_STORE {
            (*s).raw.data
        } else {
            (*s).packed.data
        };
        if (*batch).parallel_read || !(*(*batch).reader).multi.is_null() {
            if !read_block_at(batch, (*(*batch).reader).payload + b.payload_offset, buf, n) {
                return;
            }
        } else if fread(buf.cast::<c_void>(), 1usize, n, (*(*batch).reader).fp) != n {
            return;
        }
        let mut decoded: KramBuf = KramBuf {
            data: (*s).raw.data,
            cap: b.raw_size as usize,
            ..unsafe { core::mem::zeroed() }
        };
        if b.codec != CODEC_STORE
            && (!backend_decompress_cpu(b.codec, buf, n, &raw mut decoded, decoded.cap)
                || decoded.len != b.raw_size as usize)
        {
            return;
        }
        (*raw).data = decoded.data;
        (*raw).len = b.raw_size as usize;
        return;
    }
    if (*batch).parallel_read {
        let at = (*(*batch).reader).payload + b.payload_offset;
        let Some(frame) = read_frame(b, |buf, len| read_block_at(batch, at, buf, len)) else {
            return;
        };
        *raw = frame;
    }
    if (*raw).len == 0 {
        if !decode_frame(&mut *raw, b) {
            buf_free(raw);
        }
        return;
    }
    if b.codec == CODEC_STORE {
        return;
    }
    let mut packed: KramBuf = *raw;
    buf_init(raw);
    let mut codec: i32 = b.codec;
    let mut skip: usize = 0;
    let mut ok: bool = true;
    // Older CPU1 archives carry a recovery copy after the neural payload.
    let meta = &b.codec_meta;
    if !meta.is_empty() {
        // valid_layout has checked the CPU1 record and recovery offset.
        codec = i32::from(meta[4]);
        skip = u64::from_le_bytes(meta[5..13].try_into().unwrap()) as usize;
        let mut hash: [u8; 32] = [0; 32];
        kram_blake3(packed.data, skip, hash.as_mut_ptr());
        ok = hash == meta[13..];
    }
    if ok {
        let cap = if codec == CODEC_LZMA2 {
            #[cfg(windows)]
            {
                (b.raw_size as usize).checked_add(LZMA_WINDOW_PAD)
            }
            #[cfg(not(windows))]
            {
                Some(b.raw_size as usize)
            }
        } else {
            Some(b.raw_size as usize)
        };
        if let Some(cap) = cap {
            (*raw).data = malloc(cap).cast::<u8>();
            if !(*raw).data.is_null() {
                (*raw).cap = cap;
            } else {
                ok = false;
            }
        } else {
            ok = false;
        }
    }
    if ok && codec == CODEC_NEURAL_GPU {
        ok = kram_neural_decompress(packed.data, packed.len, raw);
    } else if ok {
        ok = backend_decompress_cpu(
            codec,
            packed.data.wrapping_add(skip),
            packed.len - skip,
            raw,
            b.raw_size as usize,
        );
    }
    buf_free(&raw mut packed);
    if !ok || (*raw).len != b.raw_size as usize {
        buf_free(raw);
    }
}

unsafe fn load_buckets(r: *mut Reader, first: usize, count: usize) -> bool {
    if count == 0 {
        return true;
    }
    let is_multi = !(*r).multi.is_null();
    let start: i64 = ((*r).payload + (*r).man.buckets.as_slice()[first].payload_offset) as i64;
    if !is_multi && _fseeki64((*r).fp, start, 0) != 0 {
        return false;
    }
    let head = &(*r).man.buckets.as_slice()[first];
    if !is_multi && count == 1usize && head.codec == CODEC_LZMA2 {
        let raw: *mut KramBuf = (*r).cache.wrapping_add(first);
        let expected = head.raw_size as usize;
        #[cfg(windows)]
        let Some(cap) = expected.checked_add(LZMA_WINDOW_PAD) else {
            return false;
        };
        #[cfg(not(windows))]
        let cap = expected;
        (*raw).data = malloc(cap).cast::<u8>();
        if (*raw).data.is_null() {
            return false;
        }
        (*raw).cap = cap;
        if !lzma2_decode_file((*r).fp, head.compressed_size as usize, raw, expected) {
            buf_free(raw);
            return false;
        }
        if (*r).held == 0 {
            (*r).first = first;
        }
        (*r).held += (*raw).cap as u64;
        return true;
    }
    let mut batch: DecodeBatch = DecodeBatch {
        reader: r,
        first,
        ..unsafe { core::mem::zeroed() }
    };
    batch.parallel_read = count > 1 && (*r).decode_workers > 1 && head.sclass == SCLASS_RAW_BINARY;
    #[cfg(windows)]
    if batch.parallel_read && !is_multi {
        batch.handle = reopen_for_offsets((*r).fp);
        if batch.handle == -1isize as *mut c_void {
            batch.parallel_read = false;
        }
    }
    let reuse: bool = !(*r).check.is_null() && !(*(*r).check).batch.is_null();
    if !batch.parallel_read && !reuse {
        for i in first..first + count {
            let b = &(*r).man.buckets.as_slice()[i];
            let at = (*r).payload + b.payload_offset;
            let Some(frame) = read_frame(b, |buf, n| {
                if is_multi {
                    read_multi_at(r, at, buf, n)
                } else {
                    fread(buf.cast(), 1, n, (*r).fp) == n
                }
            }) else {
                return false;
            };
            *(*r).cache.add(i) = frame;
        }
    }
    // Tiny side streams finish sooner than workers can start.
    let workers: i32 = if !batch.parallel_read
        && (reuse
            || (*r).man.buckets.as_slice()[first..first + count]
                .iter()
                .filter(|b| b.raw_size >= 65536)
                .take(2)
                .count()
                < 2)
    {
        1
    } else {
        (*r).decode_workers
    };
    kram_parallel_for(
        count,
        workers,
        Some(decode_slot),
        &raw mut batch as *mut c_void,
    );
    #[cfg(windows)]
    if batch.parallel_read && !is_multi {
        CloseHandle(batch.handle);
    }
    if (*r).held == 0 {
        (*r).first = first;
    }
    {
        let mut i: usize = first;
        while i < first + count {
            let b = &(*r).man.buckets.as_slice()[i];
            let raw: *mut KramBuf = (*r).cache.wrapping_add(i);
            if b.codec == CODEC_NEURAL_GPU && b.codec_meta.is_empty() {
                if !(*r).check.is_null() {
                    let original: *mut KramBuf = (*(*r).check).raw.wrapping_add(i);
                    if (*raw).data.is_null()
                        || (*raw).len != (*original).len
                        || memcmp(
                            (*raw).data as *mut c_void,
                            (*original).data as *mut c_void,
                            (*raw).len,
                        ) != 0
                    {
                        (*(*r).check).rejected = i;
                        return false;
                    }
                } else if (*raw).data.is_null() {
                    (*r).neural_decode_failed = true;
                    fprintf!(error_stream(), cstr!("Neural decoding failed. Check for a compatible NVIDIA GPU and the matching model.\n"));
                }
            }
            if (*raw).data.is_null() {
                return false;
            }
            (*r).held += (*raw).cap as u64;
            i += 1usize;
        }
    }
    true
}

unsafe fn read_chunk(r: *mut Reader, chunk: *const KramChunkRec) -> *mut u8 {
    let id: usize = (*chunk).bucket_id as usize;
    let raw: *mut KramBuf = (*r).cache.wrapping_add(id);
    if (*raw).data.is_null() {
        if (*r).pinned {
            return ptr::null_mut::<u8>();
        }
        if kram_stopped((*r).stop) {
            (*r).stopped = true;
            return ptr::null_mut::<u8>();
        }
        if !(*r).check.is_null() && !(*(*r).check).batch.is_null() {
            // Each window reuses the same input and output storage. Drop
            // every old view before overwriting any part of that storage.
            let batch: *mut BlockBatch = (*(*r).check).batch;
            let capacity: usize = (*batch).capacity;
            let mut count: usize = (*r).man.buckets.len() - id;
            if count > capacity {
                count = capacity;
            }
            if (*r).man.buckets.len() > capacity
                && !(*batch).group_sizes.is_null()
                && *(*batch).group_sizes.wrapping_add(id) != 0
            {
                count = *(*batch).group_sizes.wrapping_add(id) as usize;
            }
            let mut old: usize = (*r).man.buckets.len() - (*r).first;
            if old > capacity {
                old = capacity;
            }
            memset(
                (*r).cache.wrapping_add((*r).first) as *mut c_void,
                0,
                (old as u64 * size_of::<KramBuf>() as u64) as usize,
            );
            if !load_buckets(r, id, count) {
                return ptr::null_mut::<u8>();
            }
            return (*raw).data.wrapping_add((*chunk).offset_in_bucket as usize);
        }
        let b = &(*r).man.buckets.as_slice()[id];
        let mut needed: u64 = b.raw_size;
        let mut count: usize = 1;
        // Shared blocks have variable lengths and can be needed again.
        if (*r).read_ahead != 0
            && (b.codec != CODEC_STORE || (*r).man.files.len() > 1usize || (*r).shared_cache != 0)
            && b.sclass == SCLASS_RAW_BINARY
            && b.raw_size <= (8u32 * 1024u32 * 1024u32) as u64
            && ((*r).shared_cache != 0
                || (*r).man.files.len() > 1usize
                || b.raw_size == (8u32 * 1024u32 * 1024u32) as u64)
            && b.compressed_size <= (8u32 * 1024u32 * 1024u32) as u64
            && b.codec <= CODEC_ZSTD
        {
            if b.codec != CODEC_STORE {
                needed += b.compressed_size;
            }
            let window: usize = if (*r).man.files.len() > 1usize {
                (1024u32 / (3u32 * 2u32)) as usize
            } else {
                (*r).decode_workers as usize
            };
            'cycle1: while count < window && id + count < (*r).man.buckets.len() {
                let next = &(*r).man.buckets.as_slice()[id + count];
                if !(*(*r).cache.wrapping_add(id + count)).data.is_null()
                    || next.sclass != SCLASS_RAW_BINARY
                    || next.raw_size > (8u32 * 1024u32 * 1024u32) as u64
                    || next.compressed_size > (8u32 * 1024u32 * 1024u32) as u64
                    || next.codec > CODEC_ZSTD
                {
                    break 'cycle1;
                }
                let mut extra: u64 = next.raw_size;
                if next.codec != CODEC_STORE {
                    extra += next.compressed_size;
                }
                if needed + extra > (*r).read_ahead {
                    break 'cycle1;
                }
                needed += extra;
                count += 1usize;
            }
        }
        let limit: u64 = if (*r).shared_cache != 0 {
            (*r).shared_cache
        } else {
            (12u32 * 1024u32 * 1024u32) as u64
        };
        while (*r).held != 0 && (*r).held + needed > limit {
            let old: *mut KramBuf = (*r).cache.wrapping_add((*r).first);
            (*r).held -= (*old).cap as u64;
            buf_free(old);
            (*r).first = ((*r).first + 1usize) % (*r).man.buckets.len();
        }
        if !load_buckets(r, id, count) {
            return ptr::null_mut::<u8>();
        }
    }
    (*raw).data.wrapping_add((*chunk).offset_in_bucket as usize)
}

// A worker only borrows a view while the reader has pinned its cache.
// Scattered chunks and unpinned readers must own a copy. A zero capacity
// distinguishes a borrowed view from an allocation owned by this operation.
struct StreamBuffers(alloc::vec::Vec<KramBuf>);

impl StreamBuffers {
    fn new(count: usize) -> Option<Self> {
        let mut buffers = alloc::vec::Vec::new();
        buffers.try_reserve_exact(count).ok()?;
        buffers.resize(count, KramBuf::EMPTY);
        Some(Self(buffers))
    }
    unsafe fn read(r: *mut Reader, node: &KramTxNode) -> Option<Self> {
        let mut buffers = Self::new(node.streams.len())?;
        for (recipe, dst) in node.streams.iter().zip(&mut buffers.0) {
            if !gather_stream(r, recipe, dst) {
                return None;
            }
        }
        Some(buffers)
    }
}

impl Drop for StreamBuffers {
    fn drop(&mut self) {
        for buffer in &mut self.0 {
            if buffer.cap != 0 {
                unsafe { buf_free(buffer) };
            }
        }
    }
}

unsafe fn gather_stream(r: *mut Reader, recipe: &KramStreamRecipe, dst: &mut KramBuf) -> bool {
    if recipe.chunk_ids.is_empty() {
        return true;
    }
    // valid_node has checked every ID, range and total length.
    let ids = &recipe.chunk_ids;
    let chunks = (*r).man.chunks.as_ptr();
    let chunk = |id: u32| chunks.add(id as usize);
    if (*r).pinned {
        let cache = (*r).cache;
        let contiguous = ids.windows(2).all(|pair| {
            let (left, right) = (&*chunk(pair[0]), &*chunk(pair[1]));
            if left.bucket_id == right.bucket_id {
                return left.offset_in_bucket + left.len == right.offset_in_bucket;
            }
            // The pack verifier can expose adjacent ranges of the same
            // allocation as different buckets. Separate allocations never join.
            let a = &*cache.add(left.bucket_id as usize);
            let b = &*cache.add(right.bucket_id as usize);
            a.cap == 0
                && b.cap == 0
                && !a.data.is_null()
                && !b.data.is_null()
                && a.data
                    .wrapping_add((left.offset_in_bucket + left.len) as usize)
                    == b.data.wrapping_add(right.offset_in_bucket as usize)
        });
        if contiguous {
            let data = read_chunk(r, chunk(ids[0]));
            if data.is_null() {
                return false;
            }
            *dst = KramBuf {
                data,
                len: recipe.raw_len as usize,
                cap: 0,
            };
            return true;
        }
    }
    buf_init_cap(dst, recipe.raw_len as usize);
    for &id in ids {
        let piece = chunk(id);
        let bytes = read_chunk(r, piece);
        if bytes.is_null() {
            return false;
        }
        buf_append(dst, bytes.cast(), (*piece).len as usize);
    }
    true
}

// Every file states its size, but not how much its containers hold inside, and
// a few bytes can stand for gigabytes. Since version 1.1.0, KRAM unwraps at
// most 64 MiB of each container. Older archives may hold more. Such files are
// rebuilt one at a time, because only the data itself tells how much it is.
unsafe fn rebuild_file(r: *mut Reader, file: &KramFileEntry, out: &mut KramBuf) -> bool {
    use core::sync::atomic::Ordering::{Acquire, Release};
    static BUSY: AtomicBool = AtomicBool::new(false);
    let size = file.raw_size as usize;
    let start = out.len;
    if reconstruct_node(r, &file.root, size, MAX_PLAIN, out) {
        return true;
    }
    if !matches!(file.root.kind, TX_ZIP_DEFLATE | TX_GZIP_DEFLATE) {
        return false;
    }
    loop {
        if (*r).stopped || kram_stopped((*r).stop) {
            (*r).stopped = true;
            return false;
        }
        if !BUSY.swap(true, Acquire) {
            break;
        }
        #[cfg(windows)]
        Sleep(1);
        #[cfg(target_os = "linux")]
        usleep(1000);
    }
    out.len = start;
    // Containers in containers take this twice.
    let most = (kram_half_mib(0, 4096).max(1024) as usize) << 19;
    let ok = reconstruct_node(r, &file.root, size, most, out);
    BUSY.store(false, Release);
    ok
}

// The node may give at most size bytes, and the parts of every container in it
// at most nested bytes.
unsafe fn reconstruct_node(
    r: *mut Reader,
    node: &KramTxNode,
    size: usize,
    nested: usize,
    out: &mut KramBuf,
) -> bool {
    // Root raw entries stream straight to the file hash in read_entry.
    // Nested raw entries and delta bases are read-only, so they can keep
    // a view of pinned input through the parent inverse transform.
    if node.kind == TX_RAW {
        return node.streams.len() == 1 && gather_stream(r, &node.streams[0], out);
    }
    let Some(mut streams) = StreamBuffers::read(r, node) else {
        return false;
    };
    if node.kind == TX_DELTA_REF {
        let mut id = 0;
        if !tx_delta_base_idx(node.meta.as_ptr(), node.meta.len(), &mut id)
            || id as usize >= (*r).man.files.len()
        {
            return false;
        }
        let entry = &*(*r).man.files.as_ptr().add(id as usize);
        if entry.raw_size > 512 << 20 || entry.root.kind == TX_DELTA_REF {
            return false;
        }
        let mut base = KramBuf::EMPTY;
        let ok = rebuild_file(r, entry, &mut base)
            && tx_delta_inverse(
                node.meta.as_ptr().cast_mut(),
                node.meta.len(),
                streams.0.as_mut_ptr(),
                node.streams.len(),
                base.data,
                base.len,
                size,
                out,
            );
        if base.cap != 0 {
            buf_free(&mut base);
        }
        return ok;
    }
    let Some(mut children) = StreamBuffers::new(node.children.len()) else {
        return false;
    };
    // GZIP stores the uncompressed length in its trailer. For nested text
    // builders use it only as a bounded allocation hint. Raw children can
    // borrow the bucket directly and must start with an empty descriptor.
    if node.kind == TX_GZIP_DEFLATE && node.children.len() == 1 && streams.0.len() == 2 {
        let inner = &node.children[0];
        if matches!(
            inner.kind,
            TX_JSON_COL | TX_CSV_COL | TX_LOG_TEMPLATE | TX_XML_SPLIT
        ) {
            let skeleton = streams.0[0].bytes();
            if let Some(tail) = skeleton.last_chunk::<4>() {
                let hint = u32::from_le_bytes(*tail) as usize;
                let mut bytes = Vec::new();
                if (4096..=2 << 20).contains(&hint) && bytes.try_reserve_exact(hint).is_ok() {
                    children.0[0] = KramBuf::from_vec(bytes);
                }
            }
        }
    }
    // Deflate packs at most 1032 bytes into one.
    let mut left = nested.min(size.saturating_mul(1032));
    for (part, bytes) in node.children.iter().zip(&mut children.0) {
        if !reconstruct_node(r, part, left, nested, bytes) || bytes.len > left {
            return false;
        }
        left -= bytes.len;
    }
    tx_inverse(node, &mut streams.0, &mut children.0, size, out)
}

// A file can start or end in the middle of a shared archive block.
// Split at BLAKE3 subtree boundaries, hashing contiguous runs directly.
// Only a 1 KiB leaf that straddles a block needs a scratch copy.
fn hash_ranges(
    key: ChainingValue,
    mut spans: &[&[u8]],
    mut skip: usize,
    at: usize,
    len: usize,
) -> ChainingValue {
    while skip >= spans[0].len() {
        skip -= spans[0].len();
        spans = &spans[1..];
    }
    if let Some(bytes) = spans[0][skip..].get(..len) {
        return hash_part(key, bytes, at as u64);
    }
    if len <= BLAKE3_CHUNK {
        let mut leaf = [0; BLAKE3_CHUNK];
        let mut used = 0;
        for span in spans {
            let n = (len - used).min(span.len() - skip);
            leaf[used..used + n].copy_from_slice(&span[skip..skip + n]);
            used += n;
            if used == len {
                break;
            }
            skip = 0;
        }
        return hash_part(key, &leaf[..len], at as u64);
    }
    let half = len.next_power_of_two() / 2;
    let left = hash_ranges(key, spans, skip, at, half);
    let right = hash_ranges(key, spans, skip + half, at + half, len - half);
    merge_hashes(key, &mut [left, right], false)
}

fn hash_spans(key: ChainingValue, spans: &[&[u8]], len: usize, workers: i32) -> [u8; 32] {
    struct Batch<'a> {
        key: ChainingValue,
        spans: &'a [&'a [u8]],
        len: usize,
        width: usize,
        results: *mut ChainingValue,
    }
    unsafe extern "C" fn hash_block(i: usize, arg: *mut c_void) {
        let batch = &*arg.cast::<Batch>();
        let at = i * batch.width;
        let n = batch.width.min(batch.len - at);
        *batch.results.add(i) = hash_ranges(batch.key, batch.spans, at, at, n);
    }
    let width = len.div_ceil(8).next_power_of_two();
    let n = len.div_ceil(width);
    let mut results = [[0; 8]; 8];
    let mut batch = Batch {
        key,
        spans,
        len,
        width,
        results: results.as_mut_ptr(),
    };
    // Each worker writes one distinct chaining value. Join before merging.
    unsafe { kram_parallel_for(n, workers, Some(hash_block), (&raw mut batch).cast()) };
    digest_bytes(merge_hashes(key, &mut results[..n], true))
}

// A pinned reader has immutable slots. Otherwise this is the sole caller
// and no refill can happen until we have joined every hashing worker.
unsafe fn hash_cached_blocks(
    r: *mut Reader,
    stream: &KramStreamRecipe,
    key: ChainingValue,
) -> Option<[u8; 32]> {
    let ids = &stream.chunk_ids;
    let workers = (*r).decode_workers.min(3);
    if workers < 2 || ids.len() > MAX_READ_PARTS || stream.raw_len > 128 << 20 {
        return None;
    }
    let mut spans: [&[u8]; MAX_READ_PARTS] = [&[]; MAX_READ_PARTS];
    let mut len = 0;
    for (i, &id) in ids.iter().enumerate() {
        let chunk = &(&(*r).man.chunks)[id as usize];
        let slot = &*(*r).cache.add(chunk.bucket_id as usize);
        if slot.data.is_null() {
            return None;
        }
        let start = chunk.offset_in_bucket as usize;
        spans[i] = slot.bytes().get(start..start + chunk.len as usize)?;
        len += spans[i].len();
    }
    if len < 32 << 20 || len as u64 != stream.raw_len {
        return None;
    }
    Some(hash_spans(key, &spans[..ids.len()], len, workers))
}

// A raw root can be larger than memory. Hash and write adjacent chunks in
// one pass, without constructing a second buffer for the entire file.
unsafe fn read_raw(
    r: *mut Reader,
    stream: &KramStreamRecipe,
    mut hash: Option<&mut blake3_hasher>,
    fp: *mut _iobuf,
    preview: *mut KramBuf,
) -> bool {
    if stream.chunk_ids.is_empty() {
        return true;
    }
    let ids = &stream.chunk_ids;
    let chunks = (*r).man.chunks.as_ptr();
    let mut i = 0;
    while i < ids.len() {
        let chunk = chunks.add(ids[i] as usize);
        let data = read_chunk(r, chunk);
        if data.is_null() {
            return false;
        }
        let mut n = (*chunk).len as usize;
        i += 1;
        while i < ids.len() {
            let next = &*chunks.add(ids[i] as usize);
            if next.bucket_id != (*chunk).bucket_id
                || next.offset_in_bucket != (*chunk).offset_in_bucket + n as u64
            {
                break;
            }
            n += next.len as usize;
            i += 1;
        }
        if !fp.is_null() && fwrite(data.cast(), 1, n, fp) != n {
            return false;
        }
        if let Some(state) = hash.as_deref_mut() {
            blake3_hasher_update(state, data.cast(), n);
        }
        if !preview.is_null() {
            buf_append(preview, data.cast(), n);
        }
    }
    true
}

unsafe fn read_entry(
    r: *mut Reader,
    f: *const KramFileEntry,
    dir: *mut i8,
    preview: *mut KramBuf,
) -> bool {
    read_entry_with_data(r, &*f, dir, preview, None)
}

unsafe fn stream_transform(
    r: *mut Reader,
    entry: &KramFileEntry,
    hash: &mut blake3_hasher,
    fp: *mut _iobuf,
) -> bool {
    let node = &entry.root;
    let Some(streams) = StreamBuffers::read(r, node) else {
        return false;
    };
    let mut remaining = entry.raw_size;
    let mut send = |part: &[u8]| {
        let Some(left) = remaining.checked_sub(part.len() as u64) else {
            return false;
        };
        remaining = left;
        blake3_hasher_update(hash, part.as_ptr().cast(), part.len());
        fp.is_null() || fwrite(part.as_ptr().cast(), 1, part.len(), fp) == part.len()
    };
    let mut scratch = Vec::new();
    if scratch.try_reserve_exact(Restored::BLOCK).is_err() {
        return false;
    }
    let mut out = Restored::stream(&mut scratch, &mut send).limited(entry.raw_size as usize);
    restore_streams(node, &streams.0, &mut out).is_some() && out.flush().is_some() && remaining == 0
}

#[cfg(windows)]
unsafe fn check_small_entry(entry: &KramFileEntry, dir: *mut i8, bytes: &[u8]) -> bool {
    if bytes.len() as u64 != entry.raw_size {
        return false;
    }
    let mut digest = [0; 32];
    kram_blake3(bytes.as_ptr().cast_mut(), bytes.len(), digest.as_mut_ptr());
    if digest != entry.blake3 {
        return false;
    }
    if dir.is_null() {
        return true;
    }
    let mut dest = [0; 4096];
    kram_safe_out_path(dir, entry.path_ptr(), dest.as_mut_ptr(), dest.len())
        && write_verified(dir, dest.as_mut_ptr(), bytes)
}

unsafe fn read_entry_with_data(
    r: *mut Reader,
    entry: &KramFileEntry,
    dir: *mut i8,
    preview: *mut KramBuf,
    decoded: Option<&[u8]>,
) -> bool {
    if !preview.is_null() && entry.raw_size > 512 << 20 {
        return false;
    }
    // Pinned raw data can be borrowed directly. Deltas and small transforms
    // already fit in one buffer, so they need no stdio stream either. Nor does
    // any file that goes to the scratch file of a conversion.
    #[cfg(windows)]
    if scratch_takes(dir, entry.raw_size)
        || (*r).pinned
            && preview.is_null()
            && entry.raw_size <= 2 << 20
            && (decoded.is_some()
                || entry.root.kind == TX_DELTA_REF
                || !dir.is_null() && entry.raw_size <= BUFFERED_ENTRY_LIMIT
                || entry.root.kind == TX_RAW && entry.root.streams[0].chunk_ids.len() <= 1)
    {
        let mut data = KramBuf::EMPTY;
        let ok = if let Some(bytes) = decoded {
            check_small_entry(entry, dir, bytes)
        } else {
            rebuild_file(r, entry, &mut data) && check_small_entry(entry, dir, data.bytes())
        };
        // The caller reuses these bytes for identical files.
        if ok && !preview.is_null() {
            buf_append(preview, data.data.cast(), data.len);
        }
        if data.cap != 0 {
            buf_free(&mut data);
        }
        if !ok {
            fprintf!(
                error_stream(),
                cstr!("Failed to restore or verify: %s\n"),
                entry.path_ptr()
            );
        }
        return ok;
    }
    let mut dest = [0; 4096];
    let mut file: KramOutput = core::mem::zeroed();
    if !dir.is_null()
        && (!kram_safe_out_path(dir, entry.path_ptr(), dest.as_mut_ptr(), dest.len())
            || !kram_output_open(&mut file, dest.as_mut_ptr()))
    {
        return false;
    }
    let mut hash: blake3_hasher = core::mem::zeroed();
    blake3_hasher_init(&mut hash);
    let mut cached = None;
    let ok = if let Some(bytes) = decoded {
        // A repeated recipe saves a reconstruction, never a digest or
        // destination check. Each output is still committed independently.
        blake3_hasher_update(&mut hash, bytes.as_ptr().cast(), bytes.len());
        bytes.len() as u64 == entry.raw_size
            && (dir.is_null()
                || bytes.is_empty()
                || fwrite(bytes.as_ptr().cast(), 1, bytes.len(), file.fp) == bytes.len())
    } else if entry.root.kind == TX_RAW {
        let stream = &entry.root.streams[0];
        if entry.raw_size >= 32 << 20 {
            cached = hash_cached_blocks(r, stream, hash.key);
        }
        read_raw(
            r,
            stream,
            cached.is_none().then_some(&mut hash),
            file.fp,
            preview,
        )
    } else if preview.is_null()
        && entry.raw_size >= Restored::BLOCK as u64
        && can_stream(entry.root.kind)
        && entry.root.children.is_empty()
    {
        stream_transform(r, entry, &mut hash, file.fp)
    } else {
        let mut data = KramBuf::EMPTY;
        // Request the final size once instead of growing a large transform
        // in powers of two. Keep the old growth path for oversized records.
        if entry.raw_size <= 64 << 20 {
            buf_init_cap(&mut data, entry.raw_size as usize);
        }
        let mut ok = rebuild_file(r, entry, &mut data) && data.len == entry.raw_size as usize;
        if ok && data.len != 0 {
            blake3_hasher_update(&mut hash, data.data.cast(), data.len);
            if !dir.is_null() && fwrite(data.data.cast(), 1, data.len, file.fp) != data.len {
                ok = false;
            }
            if !preview.is_null() {
                preview.write(data);
                data = KramBuf::EMPTY;
            }
        }
        buf_free(&mut data);
        ok
    };

    let digest = cached.unwrap_or_else(|| {
        let mut digest = [0; 32];
        blake3_hasher_finalize(&mut hash, digest.as_mut_ptr(), digest.len());
        digest
    });
    if !ok || digest != entry.blake3 {
        if !dir.is_null() {
            kram_output_abort(&mut file);
        }
        if !preview.is_null() {
            buf_free(preview);
        }
        fprintf!(
            error_stream(),
            cstr!("Failed to restore or verify: %s\n"),
            entry.path_ptr()
        );
        return false;
    }
    dir.is_null() || kram_output_finish(&mut file, 0, 0)
}

unsafe extern "C" fn unpack_file(i: usize, arg: *mut c_void) {
    let jobs: *mut UnpackJobs = arg.cast::<UnpackJobs>();
    if _InterlockedCompareExchange(&raw mut (*jobs).failed, 0, 0) != 0 {
        return;
    }
    let head_index = if (*jobs).indices.is_null() {
        (*jobs).first + i
    } else {
        *(*jobs).indices.add(i)
    };
    let mut index = head_index;
    let reader = (*jobs).reader;
    let mut retained = KramBuf::EMPTY;
    let mut first = true;
    loop {
        let next = if (*jobs).next_copy.is_null() {
            usize::MAX
        } else {
            *(*jobs).next_copy.add(index - (*jobs).first)
        };
        let checking = (*jobs).dir.is_null();
        let capture = if !checking && first && next != usize::MAX {
            &raw mut retained
        } else {
            ptr::null_mut()
        };
        let bytes = if first { None } else { Some(retained.bytes()) };
        let entry = &(&(*reader).man.files)[index];
        let ok = if checking && !first {
            // grouped_files proved the entire recipe, including the source
            // chunks and delta base, identical. Compare each expected digest
            // against the one already verified for these immutable bytes.
            let head = &(&(*reader).man.files)[head_index];
            entry.raw_size == head.raw_size && entry.blake3 == head.blake3
        } else {
            read_entry_with_data(reader, entry, (*jobs).dir, capture, bytes)
        };
        if !ok {
            _InterlockedExchange(&raw mut (*jobs).failed, 1);
            break;
        }
        _InterlockedIncrement(&raw mut (*jobs).completed);
        if next == usize::MAX {
            break;
        }
        index = next;
        first = false;
    }
    buf_free(&mut retained);
}

#[cfg(windows)]
unsafe extern "C" fn compare_targets(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut TargetKey = a.cast::<TargetKey>();
    let y: *mut TargetKey = b.cast::<TargetKey>();
    let n: usize = if (*x).len < (*y).len {
        (*x).len
    } else {
        (*y).len
    };
    let cmp: i32 = CompareStringOrdinal((*x).name, n as i32, (*y).name, n as i32, 1) - 2;
    if cmp != 0 {
        cmp
    } else {
        ((*x).len > (*y).len) as i32 - ((*x).len < (*y).len) as i32
    }
}

#[cfg(target_os = "linux")]
unsafe extern "C" fn compare_targets(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut TargetKey = a.cast::<TargetKey>();
    let y: *mut TargetKey = b.cast::<TargetKey>();
    let n: usize = if (*x).len < (*y).len {
        (*x).len
    } else {
        (*y).len
    };
    let cmp: i32 = memcmp((*x).name as *mut c_void, (*y).name as *mut c_void, n);
    return if cmp != 0 {
        cmp
    } else {
        ((*x).len > (*y).len) as i32 - ((*x).len < (*y).len) as i32
    };
}

// Windows can give LongFileName.txt a second name like LONGFI~1.TXT. An entry
// with such a name may land on the same file as another entry, so those
// archives restore one file at a time. Short names have up to 8 characters
// ending in ~ and a number, then up to 3 after a dot. Even a shape missed here
// could not overwrite anything: outputs are only ever created as new files. It
// could only change which of the two names is refused.
#[cfg(windows)]
fn may_be_short_name(path: &[u8]) -> bool {
    path.split(|&b| matches!(b, b'/' | b'\\')).any(|part| {
        let dot = part.iter().position(|&b| b == b'.').unwrap_or(part.len());
        let (base, ext) = part.split_at(dot);
        let chars = |s: &[u8]| s.iter().filter(|&&b| b & 0xC0 != 0x80).count();
        let digits = base.iter().rev().take_while(|b| b.is_ascii_digit()).count();
        digits > 0
            && base[..base.len() - digits].ends_with(b"~")
            && chars(base) <= 8
            && chars(ext) <= 4
    })
}

#[cfg(windows)]
unsafe fn independent_targets(m: *mut KramManifest) -> bool {
    let keys: *mut TargetKey = calloc((*m).files.len(), size_of::<TargetKey>()).cast::<TargetKey>();
    if keys.is_null() {
        return false;
    }
    let mut ok: bool = false;
    'done: {
        {
            let mut i: usize = 0;
            while i < (*m).files.len() {
                let path: *mut i8 = (*m).files.as_slice()[i].path_ptr();
                let cap: usize = strlen(path) + 1usize;
                let name: *mut u16 = {
                    (*keys.wrapping_add(i)).name =
                        malloc((cap as u64 * size_of::<u16>() as u64) as usize).cast::<u16>();
                    (*keys.wrapping_add(i)).name
                };
                if name.is_null() {
                    break 'done;
                }
                if !kram_wpath(path, name, cap)
                    || may_be_short_name(core::ffi::CStr::from_ptr(path).to_bytes())
                {
                    break 'done;
                }
                let mut j: usize = 0;
                while *name.wrapping_add(j) != 0 {
                    if *name.wrapping_add(j) as i32 == 1 {
                        break 'done;
                    }
                    if *name.wrapping_add(j) as i32 == b'/' as i32
                        || *name.wrapping_add(j) as i32 == b'\\' as i32
                    {
                        *name.wrapping_add(j) = 1u16;
                    }
                    if *name.wrapping_add(j) as i32 == b'.' as i32
                        && (j == 0 || *name.wrapping_add(j - 1usize) as i32 == 1)
                        && (*name.wrapping_add(j + 1usize) == 0
                            || *name.wrapping_add(j + 1usize) as i32 == b'/' as i32
                            || *name.wrapping_add(j + 1usize) as i32 == b'\\' as i32)
                    {
                        break 'done;
                    }
                    j += 1usize;
                }
                if j == 0 || *name.wrapping_add(j - 1usize) as i32 == 1 {
                    break 'done;
                }
                (*keys.wrapping_add(i)).len = j;
                i += 1usize;
            }
        }
        qsort(
            keys.cast::<c_void>(),
            (*m).files.len(),
            size_of::<TargetKey>(),
            Some(compare_targets),
        );
        {
            let mut i: usize = 1;
            while i < (*m).files.len() {
                'step3: {
                    let len: usize = (*keys.wrapping_add(i - 1usize)).len;
                    if (*keys.wrapping_add(i)).len < len
                        || *(*keys.wrapping_add(i)).name.wrapping_add(len) != 0
                            && *(*keys.wrapping_add(i)).name.wrapping_add(len) as i32 != 1
                    {
                        break 'step3;
                    }
                    let mut prefix: TargetKey = TargetKey {
                        name: (*keys.wrapping_add(i)).name,
                        len,
                    };
                    if compare_targets(
                        (keys.wrapping_add(i - 1usize)).cast::<c_void>(),
                        &raw mut prefix as *mut c_void,
                    ) == 0
                    {
                        break 'done;
                    }
                }
                i += 1usize;
            }
        }
        ok = true;
    }
    {
        let mut i: usize = 0;
        while i < (*m).files.len() {
            free((*keys.wrapping_add(i)).name as *mut c_void);
            i += 1usize;
        }
    }
    free(keys.cast::<c_void>());
    ok
}

#[cfg(target_os = "linux")]
unsafe fn independent_targets(m: *mut KramManifest) -> bool {
    let keys: *mut TargetKey = calloc((*m).files.len(), size_of::<TargetKey>()).cast::<TargetKey>();
    if keys.is_null() {
        return false;
    }
    let mut ok: bool = false;
    'done: {
        {
            let mut i: usize = 0;
            while i < (*m).files.len() {
                let path: *mut i8 = (*m).files.as_slice()[i].path_ptr();
                let cap: usize = strlen(path) + 1usize;
                let name: *mut i8 = {
                    (*keys.wrapping_add(i)).name =
                        malloc((cap as u64 * size_of::<i8>() as u64) as usize).cast::<i8>();
                    (*keys.wrapping_add(i)).name
                };
                if name.is_null() {
                    break 'done;
                }
                memcpy(name.cast::<c_void>(), path.cast::<c_void>(), cap);
                let mut j: usize = 0;
                while *name.wrapping_add(j) != 0 {
                    if *name.wrapping_add(j) as i32 == 1 {
                        break 'done;
                    }
                    if *name.wrapping_add(j) as i32 == b'/' as i32
                        || *name.wrapping_add(j) as i32 == b'\\' as i32
                    {
                        *name.wrapping_add(j) = 1i8;
                    }
                    if *name.wrapping_add(j) as i32 == b'.' as i32
                        && (j == 0 || *name.wrapping_add(j - 1usize) as i32 == 1)
                        && (*name.wrapping_add(j + 1usize) == 0
                            || *name.wrapping_add(j + 1usize) as i32 == b'/' as i32
                            || *name.wrapping_add(j + 1usize) as i32 == b'\\' as i32)
                    {
                        break 'done;
                    }
                    j += 1usize;
                }
                if j == 0 || *name.wrapping_add(j - 1usize) as i32 == 1 {
                    break 'done;
                }
                (*keys.wrapping_add(i)).len = j;
                i += 1usize;
            }
        }
        qsort(
            keys.cast::<c_void>(),
            (*m).files.len(),
            size_of::<TargetKey>(),
            Some(compare_targets),
        );
        {
            let mut i: usize = 1;
            while i < (*m).files.len() {
                'step3: {
                    let len: usize = (*keys.wrapping_add(i - 1usize)).len;
                    if (*keys.wrapping_add(i)).len < len
                        || *(*keys.wrapping_add(i)).name.wrapping_add(len) != 0
                            && *(*keys.wrapping_add(i)).name.wrapping_add(len) as i32 != 1
                    {
                        break 'step3;
                    }
                    let mut prefix: TargetKey = TargetKey {
                        name: (*keys.wrapping_add(i)).name,
                        len: len,
                    };
                    if compare_targets(
                        (keys.wrapping_add(i - 1usize)).cast::<c_void>(),
                        &raw mut prefix as *mut c_void,
                    ) == 0
                    {
                        break 'done;
                    }
                }
                i += 1usize;
            }
        }
        ok = true;
    }
    {
        let mut i: usize = 0;
        while i < (*m).files.len() {
            free((*keys.wrapping_add(i)).name as *mut c_void);
            i += 1usize;
        }
    }
    free(keys.cast::<c_void>());
    ok
}

// A solid archive has at most sixteen buckets. Include nested streams
// and the earlier file needed by a delta in the same read-only batch.
unsafe fn bucket_mask(m: &KramManifest, node: &KramTxNode) -> u32 {
    let mut mask = 0;
    for stream in &node.streams {
        for &id in &stream.chunk_ids {
            mask |= 1u32 << m.chunks[id as usize].bucket_id;
        }
    }
    for child in &node.children {
        mask |= bucket_mask(m, child);
    }
    let mut base = 0;
    if node.kind == TX_DELTA_REF
        && tx_delta_base_idx(node.meta.as_ptr(), node.meta.len(), &mut base)
    {
        mask |= bucket_mask(m, &m.files[base as usize].root);
    }
    mask
}

// Group only identical, validated transform trees in a pinned solid batch.
// The digest lookup is a filter. A different chunk, correction, child or
// delta base always schedules its own reconstruction, even for equal hashes.
fn grouped_files(
    files: &[KramFileEntry],
    first: usize,
    verify: bool,
) -> Option<(Vec<usize>, Vec<usize>)> {
    let max_group = if verify { 8 } else { 4 };
    let mut heads = Vec::with_capacity(files.len());
    let mut next = alloc::vec![usize::MAX; files.len()];
    let nslots = (2 * files.len()).next_power_of_two();
    let mut table = alloc::vec![(0u16, 0u8); nslots];
    for (i, file) in files.iter().enumerate() {
        if file.root.kind != TX_RAW || verify {
            let hash = u16::from_ne_bytes([file.blake3[0], file.blake3[1]]);
            let slot = &mut table[usize::from(hash) & (nslots - 1)];
            if slot.1 > 0 && slot.1 < max_group {
                let j = usize::from(slot.0);
                let prev = &files[j];
                if file.raw_size == prev.raw_size
                    && file.blake3 == prev.blake3
                    && file.root == prev.root
                {
                    next[i] = next[j];
                    next[j] = first + i;
                    slot.1 += 1;
                    continue;
                }
            }
            *slot = (i as u16, 1);
        }
        heads.push(first + i);
    }
    (heads.len() < files.len()).then_some((heads, next))
}

unsafe fn unpack_batch(
    r: *mut Reader,
    dir: *mut i8,
    count: *mut usize,
    indices: *mut usize,
    n: usize,
    workers: i32,
) -> bool {
    let first = *count;
    let manifest = &(*r).man;
    let mut grouped = if (*r).pinned
        && (*r).largest_transform != 0
        && indices.is_null()
        && workers > 1
        && (2..=4096).contains(&n)
        && manifest.total_dedup_saved != 0
        && manifest.total_raw_bytes <= 64 << 20
    {
        grouped_files(&manifest.files[first..first + n], first, dir.is_null())
    } else {
        None
    };
    // Files are grouped by extension. Large containers at the end of a
    // group can otherwise leave one worker finishing the entire check.
    let mut ordered;
    let (items, ids, next) = if dir.is_null()
        && indices.is_null()
        && (*r).pinned
        && workers > 1
        && (64..=4096).contains(&n)
    {
        let (heads, links) = if let Some((heads, links)) = &mut grouped {
            (heads, links.as_ptr())
        } else {
            ordered = (first..first + n).collect::<Vec<_>>();
            (&mut ordered, ptr::null())
        };
        heavy_first(heads, workers as usize, |&id| {
            let file = &manifest.files[id];
            if (*r).largest_transform < 256 << 10 {
                file.raw_size as usize
            } else {
                file.root.children.len()
            }
        });
        (heads.len(), heads.as_mut_ptr(), links)
    } else if let Some((heads, links)) = &grouped {
        (heads.len(), heads.as_ptr().cast_mut(), links.as_ptr())
    } else {
        (n, indices, ptr::null())
    };
    let mut jobs = UnpackJobs {
        reader: r,
        dir,
        indices: ids,
        first,
        next_copy: next,
        failed: 0,
        completed: 0,
    };
    parallel_entries(
        items,
        workers,
        !dir.is_null() && indices.is_null(),
        unpack_file,
        (&raw mut jobs).cast(),
    );
    *count += jobs.completed as usize;
    jobs.failed == 0
}

unsafe fn unpack_groups(
    r: *mut Reader,
    dir: *mut i8,
    count: *mut usize,
    groups: *mut u8,
    indices: *mut usize,
    workers: i32,
) -> bool {
    let m: *mut KramManifest = &raw mut (*r).man;
    let mut required: [u32; 17] = [0; 17];
    // Group by the largest shared bucket, keeping file order within a group.
    // The last group contains empty files and needs no decoded bytes.
    {
        let mut i: usize = 0;
        while i < (*m).files.len() {
            let mask = bucket_mask(&*m, &(&(*m).files)[i].root);
            let mut group: usize = (*m).buckets.len();
            {
                let mut j: usize = 0;
                while j < (*m).buckets.len() {
                    if mask & 1u32 << j != 0
                        && (group == (*m).buckets.len()
                            || (*m).buckets.as_slice()[j].raw_size
                                > (*m).buckets.as_slice()[group].raw_size)
                    {
                        group = j;
                    }
                    j += 1usize;
                }
            }
            *groups.wrapping_add(i) = group as u8;
            *(required.as_mut_ptr()).wrapping_add(group) |= mask;
            i += 1usize;
        }
    }
    {
        let mut g: usize = 0;
        while g <= (*m).buckets.len() {
            'step3: {
                let mut n: usize = 0;
                {
                    let mut i: usize = 0;
                    while i < (*m).files.len() {
                        if *groups.wrapping_add(i) as usize == g {
                            *indices.wrapping_add({
                                let before = n;
                                n += 1;
                                before
                            }) = i;
                        }
                        i += 1usize;
                    }
                }
                if n == 0 {
                    break 'step3;
                }
                let mut bytes: u64 = 0;
                {
                    let mut i: usize = 0;
                    while i < (*m).buckets.len() {
                        if *(required.as_mut_ptr()).wrapping_add(g) & 1u32 << i != 0 {
                            bytes += (*m).buckets.as_slice()[i].raw_size;
                        } else {
                            (*r).held -= (*(*r).cache.wrapping_add(i)).cap as u64;
                            buf_free((*r).cache.wrapping_add(i));
                        }
                        i += 1usize;
                    }
                }
                // Hold all buckets of the group if they fit, to avoid loading
                // them again for every file.
                (*r).pinned = bytes <= (*r).shared_cache;
                if (*r).pinned {
                    // Decode the largest first, before smaller buffers occupy RAM.
                    if g < (*m).buckets.len()
                        && (*(*r).cache.wrapping_add(g)).data.is_null()
                        && !load_buckets(r, g, 1usize)
                    {
                        (*r).pinned = false;
                    }
                    {
                        let mut i: usize = 0;
                        while i < (*m).buckets.len() {
                            if *(required.as_mut_ptr()).wrapping_add(g) & 1u32 << i != 0
                                && (*(*r).cache.wrapping_add(i)).data.is_null()
                                && !load_buckets(r, i, 1usize)
                            {
                                (*r).pinned = false;
                            }
                            i += 1usize;
                        }
                    }
                }
                if !unpack_batch(
                    r,
                    dir,
                    count,
                    indices,
                    n,
                    if (*r).pinned { workers } else { 1 },
                ) {
                    return false;
                }
            }
            g += 1usize;
        }
    }
    *count == (*m).files.len()
}

// Only simple, independent file recipes can share the block read-ahead
// window. The float transform also has a single stream and no file references.
unsafe fn block_recipes(r: *mut Reader) -> bool {
    if (*r).largest_transform == 0 {
        return true;
    }
    if (*r).largest_transform > (2u32 * (8u32 * 1024u32 * 1024u32)) as u64 {
        return false;
    }
    {
        let mut i: usize = 0;
        while i < (*r).man.files.len() {
            let root = &(&(*r).man.files)[i].root;
            if root.kind != TX_RAW
                && (root.kind != TX_FLOAT_SHUF
                    || root.streams.len() != 1
                    || !root.children.is_empty())
            {
                return false;
            }
            i += 1usize;
        }
    }
    true
}

// A copy points to the blocks of the first file with the same data, however
// far apart their names are. Order files by the last block they need, so that
// each block can serve all of its files while it is in memory. Files with the
// same last block keep their order.
fn sort_by_last_block(m: &mut KramManifest) {
    let last = |f: &KramFileEntry| {
        let ids = f.root.streams[0].chunk_ids.iter();
        let blocks = ids.map(|&id| usize::from(m.chunks[id as usize].bucket_id));
        blocks.max().map_or(0, |i| i + 1)
    };
    let mut start = alloc::vec![0; m.buckets.len() + 2];
    for f in &m.files {
        start[last(f) + 1] += 1;
    }
    for i in 1..start.len() {
        start[i] += start[i - 1];
    }
    let mut place = Vec::with_capacity(m.files.len());
    for f in &m.files {
        let next = &mut start[last(f)];
        place.push(*next);
        *next += 1;
    }
    for i in 0..place.len() {
        while place[i] != i {
            let to = place[i];
            m.files.swap(i, to);
            place.swap(i, to);
        }
    }
}

// Files that share data can need blocks from anywhere in the archive. Fill
// the read window with the blocks of the next files. Keep those already in
// memory and drop all others before decoding the ones still missing.
unsafe fn load_window(r: *mut Reader, first: usize, wanted: &mut [u32]) -> bool {
    let m = &(*r).man;
    // Each window starts at a later file, so that number can mark its blocks.
    let window = first as u32 + 1;
    let mut needed = 0;
    'files: for file in &m.files[first..] {
        for &id in &file.root.streams[0].chunk_ids {
            let i = usize::from(m.chunks[id as usize].bucket_id);
            if wanted[i] == window {
                continue;
            }
            let b = &m.buckets[i];
            let mut size = b.raw_size;
            if b.codec != CODEC_STORE {
                size += b.compressed_size;
            }
            // A single block may exceed the window, but only by itself.
            if needed != 0 && needed + size > (*r).read_ahead {
                break 'files;
            }
            needed += size;
            wanted[i] = window;
        }
    }
    let cache = (*r).cache;
    for (i, &used) in wanted.iter().enumerate() {
        if used != window {
            let old = cache.add(i);
            (*r).held -= (*old).cap as u64;
            buf_free(old);
        }
    }
    let missing = |i: usize| wanted.get(i) == Some(&window) && (*cache.add(i)).data.is_null();
    let mut i = 0;
    while i < wanted.len() {
        let start = i;
        while missing(i) {
            i += 1;
        }
        if !load_buckets(r, start, i - start) {
            return false;
        }
        i += 1;
    }
    true
}

// A streaming archive can have many files in one block. Only the caller
// may refill the cache. Workers can share it until the next block is needed.
unsafe fn unpack_blocks(r: *mut Reader, dir: *mut i8, count: *mut usize, workers: i32) -> bool {
    let m: *mut KramManifest = &raw mut (*r).man;
    // The check after packing reads a whole batch at once, and files share
    // data only within their batch. It never has to go back for a block.
    let shared = (*m).total_dedup_saved != 0 && (*r).check.is_null();
    let mut wanted = Vec::new();
    if shared {
        sort_by_last_block(&mut *m);
        wanted.resize((*m).buckets.len(), 0);
    }
    while *count < (*m).files.len() {
        let f: *mut KramFileEntry = (*m).files.as_ptr().cast_mut().add(*count);
        if shared {
            if !load_window(r, *count, &mut wanted) {
                return false;
            }
        } else if let Some(&id) = (&(*f).root.streams)[0].chunk_ids.first() {
            if read_chunk(r, (*m).chunks.as_ptr().add(id as usize)).is_null() {
                return false;
            }
        }
        let mut end = *count;
        while end < (*m).files.len() {
            let s = &(&(*m).files)[end].root.streams[0];
            if s.chunk_ids.iter().any(|&id| {
                let bucket = (*(*m).chunks.as_ptr().add(id as usize)).bucket_id;
                (*(*r).cache.add(bucket as usize)).data.is_null()
            }) {
                break;
            }
            end += 1usize;
        }
        if end - *count < 2usize {
            // Files spanning the cache boundary continue streaming in order.
            if !read_entry(r, f, dir, ptr::null_mut::<KramBuf>()) {
                return false;
            }
            *count += 1usize;
        } else {
            (*r).pinned = true;
            let ok: bool = unpack_batch(
                r,
                dir,
                count,
                ptr::null_mut::<usize>(),
                end - *count,
                workers,
            );
            (*r).pinned = false;
            if !ok {
                return false;
            }
        }
    }
    true
}

// The hash worker has no input yet when a solid frame starts. Use that
// time to fault in the unused pages between the first blocks and the
// compressed input. Only this worker or the decoder can own that range.
#[cfg(windows)]
struct FramePages {
    start: usize,
    end: core::cell::UnsafeCell<usize>,
    lock: core::cell::UnsafeCell<_RTL_SRWLOCK>,
}

#[cfg(windows)]
impl FramePages {
    fn new(slot: &KramBuf, bucket: &KramBucketRec) -> Self {
        let raw = bucket.raw_size as usize;
        let input = slot.cap - bucket.compressed_size as usize;
        let start = (raw / 4).max(512 << 10);
        Self {
            start: if input >= start + (1 << 20) {
                start
            } else {
                raw
            },
            end: core::cell::UnsafeCell::new(input),
            lock: core::cell::UnsafeCell::new(_RTL_SRWLOCK {
                Ptr: ptr::null_mut(),
            }),
        }
    }

    // The decoder can claim the pages first, including when no worker
    // was started. Once it does, a late worker sees an empty range.
    unsafe fn claim(&self, prepare: Option<*mut u8>) {
        AcquireSRWLockExclusive(self.lock.get());
        let end = self.end.get().replace(0);
        if let Some(data) = prepare {
            for i in (self.start..end).step_by(4096) {
                data.add(i).write(0);
            }
        }
        ReleaseSRWLockExclusive(self.lock.get());
    }
}

// Only complete blocks are released to the hash workers. Keep the final
// block private until Zstd has accepted the optional frame checksum.
#[cfg(windows)]
unsafe fn decode_prefixes(
    slot: &KramBuf,
    bucket: &KramBucketRec,
    ctx: *mut c_void,
    pages: &FramePages,
    mut publish: impl FnMut(usize),
) -> bool {
    let mut pos = slot.cap - bucket.compressed_size as usize;
    let mut limit = pages.start;
    let mut written = 0;
    let mut announced = 0;
    // Batch ready notifications on larger frames so that the decoder
    // spends less time waking readers that are keeping up with it.
    let interval = (bucket.raw_size as usize / 12).clamp(128 << 10, 512 << 10);
    if ZSTD_isError(ZSTD_decompressBegin(ctx)) != 0 {
        return false;
    }
    loop {
        let n = ZSTD_nextSrcSizeToDecompress(ctx);
        if n == 0 {
            return pos == slot.cap && written == bucket.raw_size as usize;
        }
        if n > slot.cap - pos {
            return false;
        }
        // A Zstd block produces at most 128 KiB. Even its scratch
        // writes must stay clear of both the worker and unread input.
        if limit < bucket.raw_size as usize && limit - written < 128 << 10 {
            pages.claim(None);
            limit = bucket.raw_size as usize;
        }
        let room = pos.min(limit) - written;
        let bytes =
            ZSTD_decompressContinue(ctx, slot.data.add(written), room, slot.data.add(pos), n);
        if bytes > room {
            return false;
        }
        written += bytes;
        pos += n;
        if written - announced >= interval && written < bucket.raw_size as usize {
            announced = written;
            publish(written);
        }
    }
}

// One solid frame cannot be decoded by independent workers. While the
// decoder advances, workers can check files wholly in its prefix.
#[cfg(windows)]
unsafe fn verify_solid_frame(r: *mut Reader, count: *mut usize, workers: i32) -> Option<bool> {
    use core::sync::atomic::{
        AtomicUsize,
        Ordering::{Acquire, Release},
    };
    struct Check<'a> {
        reader: *mut Reader,
        order: &'a [(u32, u32)],
        pages: FramePages,
        ready: AtomicUsize,
        next: AtomicUsize,
        links: &'a [usize],
        completed: AtomicUsize,
    }
    unsafe extern "C" fn run(lane: usize, arg: *mut c_void) {
        let job = &*arg.cast::<Check>();
        let slot = &*(*job.reader).cache;
        let bucket = &(*job.reader).man.buckets.as_slice()[0];
        if lane == 1 && job.pages.start < bucket.raw_size as usize {
            job.pages.claim(Some(slot.data));
        }
        if lane == 0 {
            let ctx = ZSTD_createDCtx();
            let ok = !ctx.is_null()
                && decode_prefixes(slot, bucket, ctx, &job.pages, |written| {
                    job.ready.store(written, Release);
                    WakeByAddressAll(job.ready.as_ptr());
                });
            ZSTD_freeDCtx(ctx);
            // Publish failure even for an invalid checksum after the last block.
            job.ready
                .store(if ok { usize::MAX - 1 } else { usize::MAX }, Release);
            WakeByAddressAll(job.ready.as_ptr());
        }
        // The decoder joins the remaining checks once it publishes the last block.
        let mut scratch = KramBuf::EMPTY;
        let mut completed = 0;
        let files = &(*job.reader).man.files;
        'checking: loop {
            let i = job.next.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            let Some(&(end, id)) = job.order.get(i) else {
                break;
            };
            loop {
                let ready = job.ready.load(Acquire);
                if ready == usize::MAX {
                    break 'checking;
                }
                if ready >= end as usize {
                    break;
                }
                if WaitOnAddress(job.ready.as_ptr(), &ready, size_of::<usize>(), u32::MAX) == 0 {
                    break 'checking;
                }
            }
            let mut index = id as usize;
            let file = &files[index];
            let ok = if file.root.kind == TX_DELTA_REF {
                // Only deltas write into this worker's private buffer. Raw
                // entries may borrow their bytes directly from the decoder.
                scratch.len = 0;
                rebuild_file(job.reader, file, &mut scratch)
                    && check_small_entry(file, ptr::null_mut(), scratch.bytes())
            } else {
                read_entry(job.reader, file, ptr::null_mut(), ptr::null_mut())
            };
            if !ok {
                break;
            }
            completed += 1;
            // Only identical recipes over the same immutable input can
            // share this digest. Check each member's metadata separately.
            while let Some(&next) = job.links.get(index) {
                if next == usize::MAX {
                    break;
                }
                let other = &files[next];
                if other.raw_size != file.raw_size || other.blake3 != file.blake3 {
                    break 'checking;
                }
                completed += 1;
                index = next;
            }
        }
        buf_free(&mut scratch);
        job.completed
            .fetch_add(completed, core::sync::atomic::Ordering::Relaxed);
    }
    let m = &(*r).man;
    let b = m.buckets.first()?;
    if b.codec != CODEC_ZSTD
        || b.compressed_size <= FRAME_GAP as u64
        || b.compressed_size > b.raw_size
        || b.raw_size < 512 << 10
        || !(8..=4096).contains(&m.files.len())
        || (*r).largest_transform > 256 << 10
        || m.buckets[1..]
            .iter()
            .any(|side| side.raw_size > 64 << 10 || side.codec > CODEC_ZSTD)
    {
        return None;
    }
    let mut order = Vec::with_capacity(m.files.len());
    for (id, file) in m.files.iter().enumerate() {
        if file.raw_size > 8 << 20 || !file.root.children.is_empty() {
            return None;
        }
        let mut end = 0;
        if file.root.kind == TX_DELTA_REF {
            // valid_node requires the base to precede this entry and forbids
            // delta chains. Its streams may reference a later part of the frame.
            let base = u32::from_le_bytes(file.root.meta[..4].try_into().ok()?);
            let &(base_end, _) = order.get(base as usize)?;
            end = base_end;
        } else if file.root.kind != TX_RAW {
            return None;
        }
        for stream in &file.root.streams {
            for &chunk in &stream.chunk_ids {
                let rec = &m.chunks[chunk as usize];
                if rec.bucket_id == 0 {
                    end = end.max((rec.offset_in_bucket + rec.len) as u32);
                }
            }
        }
        order.push((end, id as u32));
    }
    let grouped = if m.total_dedup_saved != 0 {
        grouped_files(&m.files, 0, true)
    } else {
        None
    };
    let mut links: &[usize] = &[];
    if let Some((heads, next)) = &grouped {
        links = next;
        // Heads are in ascending order and never precede their output slot.
        for (i, &head) in heads.iter().enumerate() {
            order[i] = order[head];
        }
        order.truncate(heads.len());
    }
    unsafe extern "C" fn by_end(a: *mut c_void, b: *mut c_void) -> i32 {
        (*a.cast::<(u32, u32)>())
            .0
            .cmp(&(*b.cast::<(u32, u32)>()).0) as i32
    }
    qsort(
        order.as_mut_ptr().cast(),
        order.len(),
        size_of::<(u32, u32)>(),
        Some(by_end),
    );
    let is_multi = !(*r).multi.is_null();
    if !is_multi && _fseeki64((*r).fp, (*r).payload as i64, 0) != 0 {
        return Some(false);
    }
    let mut slot = read_frame(b, |buf, n| {
        if is_multi {
            read_multi_at(r, (*r).payload, buf, n)
        } else {
            fread(buf.cast(), 1, n, (*r).fp) == n
        }
    })?;
    let n = b.compressed_size as usize;
    let input = slot.data.add(slot.cap - n);
    if slot.len != 0
        || ZSTD_getFrameContentSize(input.cast(), n) != b.raw_size
        || ZSTD_findFrameCompressedSize(input, n) != n
        || ZSTD_decompressionMargin(input.cast(), n) > FRAME_GAP
    {
        buf_free(&mut slot);
        return None;
    }
    *(*r).cache = slot;
    // All small side streams must be available before a worker sees the frame.
    if !load_buckets(r, 1, m.buckets.len() - 1) {
        return Some(false);
    }
    (*r).pinned = true;
    let job = Check {
        reader: r,
        order: &order,
        pages: FramePages::new(&slot, b),
        ready: AtomicUsize::new(0),
        links,
        completed: AtomicUsize::new(0),
        next: AtomicUsize::new(0),
    };
    // The first task always decodes, even if thread creation fails.
    // One worker can hash raw data as fast as it is decoded. Use an
    // additional worker when the files need delta reconstruction.
    let lanes = if (*r).largest_transform == 0 { 2 } else { 3 };
    kram_parallel_for(
        lanes,
        workers,
        Some(run),
        (&raw const job).cast_mut().cast(),
    );

    *count = job.completed.load(Acquire);
    Some(job.ready.load(Acquire) == usize::MAX - 1 && *count == m.files.len())
}

// As each bucket finishes, restore any files that now have all their
// inputs. Sleeping on the slowest XZ stream would block unrelated files.
#[cfg(windows)]
unsafe fn restore_solid_buckets(
    r: *mut Reader,
    dir: *mut i8,
    count: *mut usize,
    workers: i32,
) -> Option<bool> {
    use core::sync::atomic::{
        AtomicUsize,
        Ordering::{AcqRel, Acquire, Relaxed},
    };
    const DAMAGED: usize = 1 << SCLASS_COUNT;
    struct Group {
        mask: usize,
        first: usize,
        len: usize,
        next: AtomicUsize,
    }
    struct Check<'a> {
        batch: *mut DecodeBatch,
        jobs: *mut UnpackJobs,
        buckets: usize,
        decoders: usize,
        next_bucket: AtomicUsize,
        order: &'a [(usize, usize)],
        groups: &'a [Group],
        ready: AtomicUsize,
        users: [AtomicUsize; SCLASS_COUNT as usize],
    }
    unsafe extern "C" fn run(i: usize, arg: *mut c_void) {
        let check = &*arg.cast::<Check>();
        let reader = (*check.batch).reader;
        if i < check.decoders {
            loop {
                let index = check.next_bucket.fetch_add(1, Relaxed);
                if index >= check.buckets {
                    break;
                }
                decode_slot(index, check.batch.cast());
                // The first file that needs a damaged bucket finds its slot
                // empty, reports itself and stops the others.
                let slot = &*(*reader).cache.add(index);
                let bad = if slot.data.is_null() { DAMAGED } else { 0 };
                check.ready.fetch_or(1 << index | bad, AcqRel);
                WakeByAddressAll(check.ready.as_ptr());
            }
            return;
        }
        loop {
            let ready = check.ready.load(Acquire);
            for group in check.groups {
                if ready & group.mask != group.mask || group.next.load(Relaxed) >= group.len {
                    continue;
                }
                let mut pos = group.next.fetch_add(1, Relaxed);
                if pos >= group.len {
                    continue;
                }
                if !(*check.jobs).dir.is_null() && group.len >= 64 {
                    pos = spread_index(pos, group.len);
                }
                let (_, id) = check.order[group.first + pos];
                unpack_file(id, check.jobs.cast());
                // Count one user per reconstruction, including its copies
                // and delta base. The last user owns the decoded storage.
                let mut mask = group.mask;
                while mask != 0 {
                    let index = mask.trailing_zeros() as usize;
                    if check.users[index].fetch_sub(1, AcqRel) == 1 {
                        buf_free((*reader).cache.add(index));
                    }
                    mask &= mask - 1;
                }
                return;
            }
            if ready & !DAMAGED == (1 << check.buckets) - 1 {
                return;
            }
            if WaitOnAddress(check.ready.as_ptr(), &ready, size_of::<usize>(), u32::MAX) == 0 {
                return;
            }
        }
    }
    let m = &(*r).man;
    let n = m.files.len();
    if m.buckets.len() < 2
        || !(4..=4096).contains(&n)
        || m.total_raw_bytes < 2 << 20
        || m.total_raw_bytes > 64 << 20
        || m.buckets.iter().any(|b| b.codec == CODEC_NEURAL_GPU)
        || !dir.is_null() && !m.buckets.iter().any(|b| b.codec == CODEC_LZMA2)
    {
        return None;
    }
    let handle = if !(*r).multi.is_null() {
        INVALID_READ_HANDLE
    } else {
        let h = reopen_for_offsets((*r).fp);
        if h == -1isize as *mut c_void {
            return None;
        }
        h
    };
    let mut batch = DecodeBatch {
        reader: r,
        first: 0,
        parallel_read: true,
        handle,
    };
    let grouped = (m.total_dedup_saved > 0)
        .then(|| grouped_files(&m.files, 0, dir.is_null()))
        .flatten();
    let mut order = Vec::with_capacity(n);
    let mut users = [const { AtomicUsize::new(0) }; SCLASS_COUNT as usize];
    let mut queue = |id: usize| {
        let file = &m.files[id];
        let mask = bucket_mask(m, &file.root) as usize;
        for (i, count) in users.iter_mut().enumerate().take(m.buckets.len()) {
            if mask & (1 << i) != 0 {
                *count.get_mut() += 1;
            }
        }
        order.push((mask, id));
    };
    let links = if let Some((heads, links)) = &grouped {
        heads.iter().copied().for_each(queue);
        links.as_ptr()
    } else {
        (0..n).for_each(&mut queue);
        ptr::null()
    };
    order.sort_unstable_by_key(|&(mask, id)| (mask, core::cmp::Reverse(m.files[id].raw_size), id));
    let mut groups = Vec::new();
    let mut first = 0;
    for group in order.chunk_by(|a, b| a.0 == b.0) {
        groups.push(Group {
            mask: group[0].0,
            first,
            len: group.len(),
            next: AtomicUsize::new(0),
        });
        first += group.len();
    }
    groups.sort_unstable_by_key(|g| core::cmp::Reverse(m.files[order[g.first].1].raw_size));
    (*r).pinned = true;
    let mut jobs = UnpackJobs {
        reader: r,
        dir,
        indices: ptr::null_mut(),
        first: 0,
        next_copy: links,
        failed: 0,
        completed: 0,
    };
    let check = Check {
        batch: &mut batch,
        jobs: &mut jobs,
        buckets: m.buckets.len(),
        // Extraction also holds decoded output while filesystem writes
        // complete. Bound concurrent dictionaries independently of writers.
        decoders: m
            .buckets
            .len()
            .min((*r).decode_workers as usize)
            .min(if dir.is_null() || n < 64 { 7 } else { 3 }),
        next_bucket: AtomicUsize::new(0),
        order: &order,
        groups: &groups,
        ready: AtomicUsize::new(0),
        users,
    };
    // Assign decoders before dependent tasks so even one worker can
    // finish the whole batch if thread creation fails.
    kram_parallel_for(
        check.decoders + order.len(),
        workers,
        Some(run),
        (&raw const check).cast_mut().cast(),
    );
    if valid_read_handle(handle) {
        CloseHandle(handle);
    }
    *count = jobs.completed as usize;
    Some(*count == n && jobs.failed == 0 && check.ready.load(Acquire) == (1 << check.buckets) - 1)
}

// A streaming file normally has one independent frame per 8 MiB subtree.
// Only this exact layout permits hashing directly on the decoder workers.
// Shared or reordered chunks still go through the general recipe reader.
const FILE_BLOCK: usize = 8 << 20;

fn linear_blocks(m: &KramManifest) -> bool {
    let [file] = &*m.files else { return false };
    let [stream] = &*file.root.streams else {
        return false;
    };
    let n = m.buckets.len();
    file.root.kind == TX_RAW
        && (2..=65536).contains(&n)
        && n == stream.chunk_ids.len()
        && n == m.chunks.len()
        && stream.chunk_ids.iter().enumerate().all(|(i, &id)| {
            let Some(chunk) = m.chunks.get(id as usize) else {
                return false;
            };
            let b = &m.buckets[i];
            usize::from(chunk.bucket_id) == i
                && chunk.offset_in_bucket == 0
                && chunk.len == b.raw_size
                && (i + 1 == n || b.raw_size == FILE_BLOCK as u64)
                && (1..=FILE_BLOCK as u64).contains(&b.raw_size)
                && b.compressed_size <= b.raw_size
                && matches!(b.codec, CODEC_STORE | CODEC_ZSTD)
                && b.codec_meta.is_empty()
        })
}

// Workers hash disjoint ranges and take turns extending one temporary file.
// Only the ordered subtree hashes survive until the final integrity check.
unsafe fn restore_linear_blocks(r: &Reader, dir: *mut i8, budget: u32) -> Option<bool> {
    use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    if !linear_blocks(&r.man) {
        return None;
    }
    let blocks = &r.man.buckets;
    let stored = blocks.iter().all(|b| b.codec == CODEC_STORE);
    // Extraction waits for the disk, and four workers keep up with that.
    // A check has nothing to write and gets faster with up to twelve.
    let most = if dir.is_null() { 12 } else { 4 };
    let workers = worker_limit(budget, if stored { 1 } else { 18 }, most) as usize;
    if workers < 2 {
        return None;
    }
    let mut values = Vec::new();
    values.try_reserve_exact(blocks.len()).ok()?;
    values.resize(blocks.len(), None);
    #[cfg(windows)]
    let handle = if !r.multi.is_null() {
        INVALID_READ_HANDLE
    } else {
        let handle = reopen_for_offsets(r.fp);
        if handle == -1isize as ReadHandle {
            return None;
        }
        handle
    };
    #[cfg(target_os = "linux")]
    let handle = if !r.multi.is_null() {
        INVALID_READ_HANDLE
    } else {
        fileno(r.fp)
    };
    let mut output: KramOutput = core::mem::zeroed();
    let mut path = [0; 4096];
    if !dir.is_null()
        && (!kram_safe_out_path(
            dir,
            r.man.files[0].path_ptr(),
            path.as_mut_ptr(),
            path.len(),
        ) || !kram_output_open(&mut output, path.as_mut_ptr()))
    {
        #[cfg(windows)]
        if valid_read_handle(handle) {
            CloseHandle(handle);
        }
        return Some(false);
    }
    struct Job<'a> {
        reader: *const Reader,
        blocks: &'a [KramBucketRec],
        handle: ReadHandle,
        out: &'a OrderedWriter,
        payload: u64,
        key: ChainingValue,
        next: AtomicUsize,
        results: *mut Option<ChainingValue>,
    }
    unsafe extern "C" fn restore_worker(_: usize, ctx: *mut c_void) {
        let job = &*ctx.cast::<Job>();
        if !restore_parts(job) {
            job.out.cancel();
        }
    }
    unsafe fn restore_parts(job: &Job) -> bool {
        let mut scratch = Vec::<u8>::new();
        loop {
            let i = job.next.fetch_add(1, Relaxed);
            let Some(b) = job.blocks.get(i) else {
                return true;
            };
            let at = job.payload + b.payload_offset;
            let pos = i * FILE_BLOCK;
            let size = b.raw_size as usize;
            let cv = if b.codec == CODEC_STORE {
                // Uncompressed blocks need no dictionary. A small buffer
                // suffices even for the full-sized subtrees.
                const PIECE: usize = 256 << 10;
                if scratch.try_reserve_exact(PIECE).is_err() {
                    return false;
                }
                let mut parts = [[0; 8]; FILE_BLOCK / PIECE];
                for (j, part) in parts[..size.div_ceil(PIECE)].iter_mut().enumerate() {
                    let offset = j * PIECE;
                    let len = PIECE.min(size - offset);
                    let at = at + offset as u64;
                    if !read_archive_at(job.reader, job.handle, at, scratch.as_mut_ptr(), len) {
                        return false;
                    }
                    let bytes = core::slice::from_raw_parts(scratch.as_ptr(), len);
                    if !job.out.write(pos + offset, bytes) {
                        return false;
                    }
                    *part = hash_part(job.key, bytes, (pos + offset) as u64);
                }
                merge_hashes(job.key, &mut parts[..size.div_ceil(PIECE)], false)
            } else {
                let cap = size + FRAME_GAP;
                let n = b.compressed_size as usize;
                if scratch.try_reserve_exact(cap).is_err() {
                    return false;
                }
                // decode_frame checks the actual overlap margin and supports
                // old frames without a declared content size.
                let mut frame = KramBuf {
                    data: scratch.as_mut_ptr(),
                    cap,
                    len: 0,
                };
                if !read_archive_at(job.reader, job.handle, at, frame.data.add(cap - n), n)
                    || !decode_frame(&mut frame, b)
                {
                    return false;
                }
                if !job.out.write(pos, frame.bytes()) {
                    return false;
                }
                hash_part(job.key, frame.bytes(), pos as u64)
            };
            // The atomic counter assigns each slot once. No result is
            // inspected until the entire group has joined.
            *job.results.add(i) = Some(cv);
        }
    }
    let mut hash: blake3_hasher = core::mem::zeroed();
    blake3_hasher_init(&mut hash);
    let started = OrderedWriter::run(output.fp, |out| {
        let mut job = Job {
            reader: r,
            blocks,
            handle,
            out,
            payload: r.payload,
            key: hash.key,
            next: AtomicUsize::new(0),
            results: values.as_mut_ptr(),
        };
        let n = if stored && !dir.is_null() {
            1
        } else {
            workers.min(blocks.len())
        };
        kram_parallel_for(n, n as i32, Some(restore_worker), (&raw mut job).cast());
    });
    #[cfg(windows)]
    if valid_read_handle(handle) {
        CloseHandle(handle);
    }
    if !started {
        kram_output_abort(&mut output);
        return None;
    }
    let mut tree = FileTree::default();
    let ok = values.into_iter().enumerate().all(|(i, value)| {
        let Some(cv) = value else { return false };
        tree.append(hash.key, cv, i + 1 == blocks.len());
        true
    }) && tree.digest == r.man.files[0].blake3;
    if dir.is_null() {
        return Some(ok);
    }
    if !ok {
        kram_output_abort(&mut output);
        return Some(false);
    }
    Some(kram_output_finish(&mut output, 0, 0))
}

unsafe fn unpack_entries(r: *mut Reader, dir: *mut i8, count: *mut usize) -> bool {
    *count = 0usize;
    let m: *mut KramManifest = &raw mut (*r).man;
    let n: usize = (*m).files.len();
    let work_mib: u32 = kram_work_mib(512u32);
    if n == 1 && (*m).total_raw_bytes > 64 << 20 {
        if let Some(ok) = restore_linear_blocks(&*r, dir, work_mib) {
            if ok {
                *count = 1;
            } else {
                fprintf!(
                    error_stream(),
                    cstr!("Failed to restore or verify: %s\n"),
                    (&(*m).files)[0].path_ptr()
                );
            }
            return ok;
        }
    }
    let streamed: bool = block_recipes(r);
    let mut blocks: bool = n > 1usize && streamed;
    (*r).decode_workers = if blocks {
        worker_limit(work_mib, 12u32, 32)
    } else {
        worker_limit(work_mib, 32u32, 16)
    };
    let mut ahead: u32 = work_mib / 2u32;
    // Extraction also needs space for concurrent output, while verification
    // can spend the full read window on decoding the next batch.
    let limit_mib: u32 = (if !blocks {
        96
    } else {
        if !dir.is_null() {
            128
        } else {
            256
        }
    }) as u32;
    if ahead > limit_mib {
        ahead = limit_mib;
    }
    (*r).read_ahead = ahead as u64 * 1024u64 * 1024u64;
    if n == 1usize && (*m).total_dedup_saved != 0 && (*r).largest_transform == 0 {
        // A compacted batch holds at most 64 MiB of distinct data. With less
        // room than that, repeats decode the same blocks again and again.
        (*r).shared_cache = u64::from(work_mib.min(64)) << 20;
    }
    let total: u64 = (*m).buckets.iter().map(|b| b.raw_size).sum();
    // Large streamed archives already decode each block just once.
    let solid: bool =
        (*m).buckets.len() <= SCLASS_COUNT as usize && (!streamed || total <= 64 << 20);
    blocks = blocks && (*r).decode_workers > 1;
    // Shared blocks need their own file order even with a single worker.
    blocks |= n > 1 && (*m).total_dedup_saved != 0 && block_recipes(r);
    let independent: bool =
        dir.is_null() || n <= 1usize || (solid || blocks) && independent_targets(m);
    if solid {
        let largest: u64 = (*m).buckets.iter().map(|b| b.raw_size).max().unwrap_or(0);
        let neural: bool = (*m).buckets.iter().any(|b| b.codec == CODEC_NEURAL_GPU);
        // Keep the cache immutable while independent files are restored.
        // Reserve room for each worker's temporary buffers.
        let scratch_mib: u32 = ((2u64 * (*r).largest_transform + 1048575u64) >> 20) as u32;
        // Deflate reconstruction can use much more space than the final file.
        // Limit simultaneous buffers on small jobs. Large extractions can also
        // overlap disk writes, so keep the full allowance there.
        let io_limit = if !dir.is_null() && n >= 64 {
            // Avoid crowding the same directory with many small writes.
            if (*m).total_raw_bytes < 16 << 20 {
                12
            } else {
                24
            }
        } else if (*r).largest_transform >= 256 << 10 {
            8 + ((*m).total_raw_bytes >> 22).max(n as u64 / 64).min(8) as i32
        } else {
            // Pinned raw entries need only a BLAKE3 pass for verification.
            2 + ((*m).total_raw_bytes >> 22).min(14) as i32
        };
        let mut workers = if independent && (!dir.is_null() || (*m).total_raw_bytes >= 262144) {
            worker_limit(work_mib, scratch_mib.max(16), io_limit)
        } else {
            1
        };
        // Documents and images can unpack to many times their packed size.
        // Decoding a bucket again for every file is far slower than holding
        // it. Any path needs the largest one. Allow a quarter of free memory
        // (twice work_mib) for the others, but never more than 512 MiB. A GPU
        // decode is so slow that small neural archives always fit.
        let share: u32 = if neural { work_mib.max(64) } else { work_mib };
        let mut hold = u64::from(share.min(256)) << 21;
        let packed = (*r).size - (*r).payload;
        if !neural {
            // Buffers grow by doubling, so rebuilding a file can take four
            // times its data.
            let buffers = 4 * (*r).largest_transform;
            hold = fit_memory(hold, &mut workers, |hold, workers| {
                (total + packed).min(largest + hold) + workers as u64 * buffers
            });
        }
        (*r).shared_cache = largest + hold;
        if total + packed <= (*r).shared_cache {
            #[cfg(windows)]
            if workers > 1 {
                if dir.is_null() {
                    if let Some(ok) = verify_solid_frame(r, count, workers) {
                        return ok;
                    }
                }
                if let Some(ok) = restore_solid_buckets(r, dir, count, workers) {
                    return ok;
                }
            }
            if load_buckets(r, 0usize, (*m).buckets.len()) {
                (*r).pinned = true;
                return unpack_batch(r, dir, count, ptr::null_mut::<usize>(), n, workers);
            }
            if neural {
                return false;
            }
            // A bucket is damaged or memory ran out. Go on file by file to
            // restore those before it and to name the first bad one.
            for i in 0..(*m).buckets.len() {
                buf_free((*r).cache.add(i));
            }
            (*r).held = 0;
        } else if independent && !neural {
            let groups: *mut u8 = malloc(n).cast::<u8>();
            let indices: *mut usize =
                malloc((n as u64 * size_of::<usize>() as u64) as usize).cast::<usize>();
            if !groups.is_null() && !indices.is_null() {
                let ok: bool = unpack_groups(r, dir, count, groups, indices, workers);
                free(groups.cast::<c_void>());
                free(indices.cast::<c_void>());
                return ok;
            }
            free(groups.cast::<c_void>());
            free(indices.cast::<c_void>());
        }
    }
    if blocks && independent {
        return unpack_blocks(
            r,
            dir,
            count,
            worker_limit(work_mib, 16u32, if !dir.is_null() { 12 } else { 24 }),
        );
    }
    while *count < n
        && read_entry(
            r,
            (*m).files.as_ptr().cast_mut().add(*count),
            dir,
            ptr::null_mut::<KramBuf>(),
        )
    {
        *count += 1usize;
    }
    *count == n
}

unsafe extern "C" fn check_new_archive(path: *mut i8, ctx: *mut c_void) -> bool {
    let check: *mut PackCheck = ctx.cast::<PackCheck>();
    let expected: *mut KramManifest = (*check).manifest;
    let mut r = Reader::default();
    if !reader_open(&raw mut r, path) {
        return false;
    }
    r.check = check;
    let mut ok: bool = r.man.buckets.len() == (*expected).buckets.len()
        && r.man.files.len() == (*expected).files.len()
        && r.man.total_raw_bytes == (*expected).total_raw_bytes;
    {
        let mut i: usize = 0;
        while ok && i < r.man.buckets.len() {
            let b = &r.man.buckets[i];
            let orig = &(*expected).buckets.as_slice()[i];
            ok = b.codec == orig.codec
                && b.raw_size == orig.raw_size
                && b.compressed_size == orig.compressed_size
                && b.codec_meta.is_empty();
            i += 1usize;
        }
    }
    {
        let mut i: usize = 0;
        while ok && i < r.man.files.len() {
            let a = &r.man.files[i];
            let b = &(&(*expected).files)[i];
            ok = a.blake3 == b.blake3 && a.path == b.path;
            i += 1usize;
        }
    }
    let mut count: usize = 0;
    if ok && !(*check).batch.is_null() {
        r.decode_workers = (*(*check).batch).workers;
        let workers: i32 = worker_limit(
            kram_work_mib(1024u32) / 3u32,
            (if r.largest_transform != 0 { 16 } else { 1 }) as u32,
            r.decode_workers,
        );
        ok = block_recipes(&raw mut r)
            && unpack_blocks(&raw mut r, ptr::null_mut::<i8>(), &raw mut count, workers)
            && count == r.man.files.len();
    } else if ok {
        ok = unpack_entries(&raw mut r, ptr::null_mut::<i8>(), &raw mut count);
    }
    reader_close(&raw mut r);
    if !ok && (*check).rejected == u64::MAX as usize {
        fprintf!(
            error_stream(),
            cstr!("Archive verification failed. Output discarded.\n")
        );
    }
    ok
}

pub(crate) unsafe fn kram_unpack(
    archive_path: *mut i8,
    dir: *mut i8,
    stats: *mut KramUnpackStats,
    quiet: bool,
) -> bool {
    let start = kram_now_sec();
    kram_unpack_file(
        archive_path,
        kram_open_read(archive_path),
        dir,
        stats,
        quiet,
        start,
    )
}

pub(crate) unsafe fn kram_unpack_file(
    archive_path: *mut i8,
    fp: *mut _iobuf,
    dir: *mut i8,
    stats: *mut KramUnpackStats,
    quiet: bool,
    start: f64,
) -> bool {
    let mut r = Reader::default();
    let opened = if !archive_path.is_null()
        && kram_split_parse(core::ffi::CStr::from_ptr(archive_path).to_bytes()).is_some()
    {
        if !fp.is_null() {
            fclose(fp);
        }
        reader_open(&raw mut r, archive_path)
    } else {
        reader_open_file(&raw mut r, fp)
    };
    if !opened {
        if !reader_report(&r, archive_path) {
            fprintf!(
                error_stream(),
                cstr!("Invalid or unsupported KRAM archive: %s\n"),
                archive_path
            );
        }
        return false;
    }
    let mut count: usize = 0;
    let ok: bool = scratch_names(dir, &mut r.man.files.iter().map(|f| (f.path_ptr(), false)))
        && unpack_entries(&raw mut r, dir, &raw mut count);
    let elapsed: f64 = kram_now_sec() - start;
    if !stats.is_null() {
        (*stats).file_count = r.man.files.len();
        (*stats).verified_ok = count;
        (*stats).total_raw_bytes = r.man.total_raw_bytes;
        (*stats).elapsed_sec = elapsed;
        (*stats).neural_decode_failed = r.neural_decode_failed;
    }
    if !quiet {
        printf!(
            cstr!("%s %zu/%zu files (%.2f MB) in %.2fs\n"),
            if !dir.is_null() {
                cstr!("Unpacked")
            } else {
                cstr!("Verified")
            },
            count,
            r.man.files.len(),
            r.man.total_raw_bytes as f64 / 1048576.0f64,
            elapsed
        );
    }
    reader_close(&raw mut r);
    if !ok {
        reader_report(&r, archive_path);
    }
    ok
}

pub(crate) unsafe fn kram_info(archive_path: *mut i8) -> bool {
    let mut r = Reader::default();
    if !reader_open(&raw mut r, archive_path) {
        if !reader_report(&r, archive_path) {
            fprintf!(
                error_stream(),
                cstr!("Error: invalid KRAM archive: %s\n"),
                archive_path
            );
        }
        return false;
    }
    let man = &r.man;
    let vols = if r.multi.is_null() {
        1
    } else {
        (*r.multi).paths.len()
    };
    if vols > 1 {
        printf!(cstr!("KRAM Archive: %s (v%u, %zu files, %zu volumes, %.2f MB raw -> %.2f MB archive, %.2f%%, dedup saved %.2f MB)\n"), archive_path, man.version as i32, man.files.len(), vols, man.total_raw_bytes as f64 / 1048576.0f64, r.size as f64 / 1048576.0f64, if man.total_raw_bytes != 0 { 100.0f64 * r.size as f64 / man.total_raw_bytes as f64 } else { 0.0f64 }, man.total_dedup_saved as f64 / 1048576.0f64);
    } else {
        printf!(cstr!("KRAM Archive: %s (v%u, %zu files, %.2f MB raw -> %.2f MB archive, %.2f%%, dedup saved %.2f MB)\n"), archive_path, man.version as i32, man.files.len(), man.total_raw_bytes as f64 / 1048576.0f64, r.size as f64 / 1048576.0f64, if man.total_raw_bytes != 0 { 100.0f64 * r.size as f64 / man.total_raw_bytes as f64 } else { 0.0f64 }, man.total_dedup_saved as f64 / 1048576.0f64);
    }
    printf!(
        cstr!("  %-22s %-10s %12s %12s %8s\n"),
        cstr!("Bucket Class"),
        cstr!("Codec"),
        cstr!("Raw Bytes"),
        cstr!("Comp Bytes"),
        cstr!("Ratio")
    );
    {
        let mut i: usize = 0;
        while i < man.buckets.len() {
            let b = &man.buckets[i];
            printf!(
                cstr!("  %-22s %-10s %12llu %12llu %7.2f%%\n"),
                sclass_name(b.sclass),
                codec_name(b.codec),
                b.raw_size,
                b.compressed_size,
                if b.raw_size != 0 {
                    100.0f64 * b.compressed_size as f64 / b.raw_size as f64
                } else {
                    0.0f64
                }
            );
            i += 1usize;
        }
    }
    reader_close(&raw mut r);
    true
}

pub(crate) unsafe fn kram_pack(
    input_path: *mut i8,
    output_path: *mut i8,
    mode: i32,
    nopts: *mut KramNeuralOpts,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    let mut fl: KramInList = unsafe { core::mem::zeroed() };
    if !kram_collect_inputs(input_path, &raw mut fl) {
        return false;
    }
    let ok: bool = kram_pack_list(&raw mut fl, output_path, mode, nopts, stats, quiet);
    kram_in_list_free(&raw mut fl);
    ok
}

pub(crate) unsafe fn kram_list_krm(archive_path: *mut i8, out: *mut KramArcListing) -> bool {
    memset(out.cast::<c_void>(), 0, size_of::<KramArcListing>());
    let mut r = Reader::default();
    if !reader_open(&raw mut r, archive_path) {
        return false;
    }
    let man = &r.man;
    let vols = if r.multi.is_null() {
        1
    } else {
        (*r.multi).paths.len()
    };
    (*out).fmt = ARC_FMT_KRM;
    if vols > 1 {
        snprintf!(
            &raw mut (*out).format_detail as *mut i8,
            size_of::<[i8; 32]>(),
            cstr!("KRAM v%u (%zu vols)"),
            man.version as i32,
            vols
        );
    } else {
        snprintf!(
            &raw mut (*out).format_detail as *mut i8,
            size_of::<[i8; 32]>(),
            cstr!("KRAM v%u"),
            man.version as i32
        );
    }
    (*out).total_raw_bytes = man.total_raw_bytes;
    (*out).archive_bytes = r.size;
    (*out).dedup_saved_bytes = man.total_dedup_saved;
    (*out).n_buckets = man.buckets.len();
    if !man.buckets.is_empty() {
        (*out).buckets =
            calloc(man.buckets.len(), size_of::<KramListBucket>()).cast::<KramListBucket>();
        if (*out).buckets.is_null() {
            reader_close(&mut r);
            return false;
        }
        {
            let mut i: usize = 0;
            while i < man.buckets.len() {
                snprintf!(
                    &raw mut (*(*out).buckets.wrapping_add(i)).sclass as *mut i8,
                    size_of::<[i8; 24]>(),
                    cstr!("%s"),
                    sclass_name(man.buckets[i].sclass)
                );
                snprintf!(
                    &raw mut (*(*out).buckets.wrapping_add(i)).codec as *mut i8,
                    size_of::<[i8; 16]>(),
                    cstr!("%s"),
                    codec_name(man.buckets[i].codec)
                );
                (*(*out).buckets.wrapping_add(i)).raw_size = man.buckets[i].raw_size;
                (*(*out).buckets.wrapping_add(i)).comp_size = man.buckets[i].compressed_size;
                i += 1usize;
            }
        }
    }
    let overall_ratio: f64 = if man.total_raw_bytes > 0u64 {
        r.size as f64 / man.total_raw_bytes as f64
    } else {
        1.0f64
    };
    if !man.files.is_empty() {
        (*out).entries =
            calloc(man.files.len(), size_of::<KramListEntry>()).cast::<KramListEntry>();
        let bytes = man
            .files
            .iter()
            .map(|f| f.path.as_bytes_with_nul().len())
            .sum();
        (*out).paths = malloc(bytes).cast();
        if (*out).entries.is_null() || (*out).paths.is_null() {
            kram_arc_listing_free(out);
            reader_close(&mut r);
            return false;
        }
        (*out).n_entries = man.files.len();
        let mut name = (*out).paths;
        {
            let mut i: usize = 0;
            while i < man.files.len() {
                let fe: *mut KramFileEntry = man.files.as_ptr().cast_mut().add(i);
                let le: *mut KramListEntry = (*out).entries.wrapping_add(i);
                let len = (*fe).path.as_bytes_with_nul().len();
                ptr::copy_nonoverlapping((*fe).path_ptr(), name, len);
                (*le).path = name;
                name = name.add(len);
                (*le).offset = i as u64;
                (*le).raw_size = (*fe).raw_size;
                // Estimate per-file solid packed share proportionally using its bucket ratios if available
                let mut est: f64 = (*fe).raw_size as f64 * overall_ratio;
                let mut sum_est = 0.0;
                for stream in &(*fe).root.streams {
                    let mut ratio = overall_ratio;
                    if let Some(&id) = stream.chunk_ids.first() {
                        let bid = man.chunks[id as usize].bucket_id as usize;
                        let bucket = &man.buckets[bid];
                        if bucket.raw_size != 0 {
                            ratio = bucket.compressed_size as f64 / bucket.raw_size as f64;
                        }
                    }
                    sum_est += stream.raw_len as f64 * ratio;
                }
                if sum_est > 0.0 {
                    est = sum_est;
                }
                (*le).packed_size = (est + 0.5f64) as u64;
                (*le).checksum = u32::from_le_bytes((&(*fe).blake3)[..4].try_into().unwrap());
                snprintf!(
                    &raw mut (*le).method as *mut i8,
                    size_of::<[i8; 24]>(),
                    cstr!("%s"),
                    tx_kind_name((*fe).root.kind)
                );
                (*le).is_dir = false;
                (*le).has_blake3 = true;
                i += 1usize;
            }
        }
    }
    reader_close(&raw mut r);
    true
}

unsafe fn find_entry(r: *mut Reader, entry_path: *mut i8) -> *mut KramFileEntry {
    {
        let mut i: usize = 0;
        while i < (*r).man.files.len() {
            let f: *mut KramFileEntry = (*r).man.files.as_ptr().cast_mut().add(i);
            if strcmp((*f).path_ptr(), entry_path) == 0 {
                return f;
            }
            i += 1usize;
        }
    }
    ptr::null_mut::<KramFileEntry>()
}

pub(crate) unsafe fn kram_extract_one_krm(
    archive_path: *mut i8,
    entry_path: *mut i8,
    out: *mut KramBuf,
) -> bool {
    buf_init(out);
    let mut r = Reader::default();
    if !reader_open(&raw mut r, archive_path) {
        return false;
    }
    let f: *mut KramFileEntry = find_entry(&raw mut r, entry_path);
    let ok: bool = !f.is_null() && read_entry(&raw mut r, f, ptr::null_mut::<i8>(), out);
    reader_close(&raw mut r);
    ok
}

#[cfg(windows)]
// Capture the identity of the open file, including metadata change time so
// replacing an archive with one of the same size and date invalidates it.
pub(crate) unsafe fn file_stamp(fp: *mut _iobuf) -> Option<FileStamp> {
    let file: *mut c_void = _get_osfhandle(_fileno(fp)) as *mut c_void;
    let mut info: _BY_HANDLE_FILE_INFORMATION = unsafe { core::mem::zeroed() };
    let mut basic: _FILE_BASIC_INFO = unsafe { core::mem::zeroed() };
    if GetFileInformationByHandle(file, &raw mut info) == 0
        || GetFileInformationByHandleEx(
            file,
            FileBasicInfo,
            &raw mut basic as *mut c_void,
            size_of::<_FILE_BASIC_INFO>() as u32,
        ) == 0
    {
        return None;
    }
    Some(FileStamp {
        volume: info.dwVolumeSerialNumber as u64,
        file: (info.nFileIndexHigh as u64) << 32 | info.nFileIndexLow as u64,
        size: (info.nFileSizeHigh as u64) << 32 | info.nFileSizeLow as u64,
        modified: basic.LastWriteTime.QuadPart as u64,
        changed: basic.ChangeTime.QuadPart as u64,
    })
}

#[cfg(target_os = "linux")]
// Capture the identity of the open file, including metadata change time so
// replacing an archive with one of the same size and date invalidates it.
pub(crate) unsafe fn file_stamp(fp: *mut _iobuf) -> Option<FileStamp> {
    let mut st: stat = unsafe { core::mem::zeroed() };
    if fstat(fileno(fp), &raw mut st) != 0 {
        return None;
    }
    Some(FileStamp {
        volume: st.st_dev,
        file: st.st_ino,
        size: st.st_size as u64,
        modified: (st.st_mtime as u64)
            .wrapping_mul(1_000_000_000)
            .wrapping_add(st.st_mtime_nsec as u64),
        changed: (st.st_ctime as u64)
            .wrapping_mul(1_000_000_000)
            .wrapping_add(st.st_ctime_nsec as u64),
    })
}

// Free the decoded buckets when they hold more than this.
pub(crate) unsafe fn reader_trim(r: *mut Reader, limit: u64) {
    if (*r).held > limit {
        for i in 0..(*r).man.buckets.len() {
            buf_free((*r).cache.wrapping_add(i));
        }
        (*r).held = 0;
    }
}

// Read one entry from an open archive and close the file. The reader keeps
// the manifest and the decoded buckets for the next preview.
pub(crate) unsafe fn kram_preview_krm(
    r: *mut Reader,
    path: *mut i8,
    fp: *mut _iobuf,
    stamp: Option<FileStamp>,
    item: &KramListEntry,
    stop: *const i32,
    out: *mut KramBuf,
) -> bool {
    let is_split = !path.is_null()
        && kram_split_parse(core::ffi::CStr::from_ptr(path).to_bytes()).is_some();
    if is_split {
        if !(*r).man.files.is_empty() {
            match kram_split_discover(core::ffi::CStr::from_ptr(path).to_bytes()) {
                SplitDiscovery::Found { paths, lens } => {
                    let Some(m) = KramMultiVol::new(paths, lens) else {
                        fclose(fp);
                        return false;
                    };
                    (*r).multi = Box::into_raw(m);
                }
                _ => {
                    fclose(fp);
                    return false;
                }
            }
        } else if !reader_open(r, path) {
            fclose(fp);
            return false;
        }
    } else if !(*r).man.files.is_empty() {
        (*r).fp = fp;
    } else if !reader_open_file(r, fp) {
        return false;
    }
    (*r).shared_cache = kram_preview_limit();
    (*r).stop = stop;
    (*r).stopped = false;
    // The listing keeps the order of the manifest. Names can repeat, so only
    // search for one when the archive has changed.
    let f: *const KramFileEntry = match (*r).man.files.as_slice().get(item.offset as usize) {
        Some(f) if strcmp(f.path_ptr(), item.path) == 0 => f,
        _ => find_entry(r, item.path),
    };
    let mut ok: bool = !f.is_null()
        && (*f).raw_size == item.raw_size
        && rd_u32le((*f).blake3.as_ptr()) == item.checksum
        && read_entry(r, f, ptr::null_mut::<i8>(), out);
    // The open file cannot be replaced. An edit in place changes its stamp.
    if ok && stamp.is_some() && file_stamp(fp) != stamp {
        buf_free(out);
        ok = false;
    }
    // Keep only decoded data between selections, never a lock on the archive.
    fclose(fp);
    (*r).fp = ptr::null_mut::<_iobuf>();
    if !(*r).multi.is_null() {
        drop(Box::from_raw((*r).multi));
        (*r).multi = ptr::null_mut();
    }
    if ok || (*r).stopped {
        reader_trim(r, (*r).shared_cache);
    } else {
        reader_close(r);
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_run_side_by_side_only_while_their_limits_fit() {
        let starts = [&b"PK\x03\x04"[..], b"text", b"\x89PNG", b"\x1f\x8b\x08\0", b"text"];
        let mut work = Vec::new();
        for start in starts {
            work.push(PackFileWork::default());
            work.last_mut().unwrap().raw = KramBuf::from_vec(start.to_vec());
        }
        let one = Allowance::most(4) as i64;
        let count = |left| unsafe { sure_to_fit(&[0, 1, 2, 3, 4], &work, left) };
        assert_eq!([3 * one, 3 * one - 1, 2 * one, one].map(count), [5, 3, 3, 2]);
        // The first file always runs, and once nothing is left all of them do.
        assert_eq!([one - 1, 0, -1].map(count), [2, 2, 5]);
    }

    // Makes a file by hand. All its streams follow each other in one block.
    #[derive(Default)]
    struct Handmade {
        man: KramManifest,
        block: Vec<u8>,
    }

    impl Handmade {
        fn node(
            &mut self,
            kind: i32,
            meta: Vec<u8>,
            streams: &[&[u8]],
            children: Vec<KramTxNode>,
        ) -> KramTxNode {
            let streams: Vec<_> = streams
                .iter()
                .map(|bytes| {
                    let mut stream = KramStreamRecipe::default();
                    if !bytes.is_empty() {
                        stream.raw_len = bytes.len() as u64;
                        stream.chunk_ids.push(self.man.chunks.len() as u32);
                        self.man.chunks.push(KramChunkRec {
                            bucket_id: 0,
                            offset_in_bucket: self.block.len() as u64,
                            len: stream.raw_len,
                        });
                        self.block.extend_from_slice(bytes);
                    }
                    stream
                })
                .collect();
            KramTxNode {
                kind,
                meta: meta.into_boxed_slice(),
                streams: streams.into_boxed_slice(),
                children: children.into_boxed_slice(),
            }
        }

        // Lines of 1 KiB, however many. This takes about 1 KiB in the archive.
        fn table(&mut self, lines: usize) -> KramTxNode {
            let mut meta = Vec::new();
            meta.put_size(lines);
            meta.extend_from_slice(&[1, 0]);
            meta.put_field(&[b'x'; 1023]);
            self.node(TX_CSV_COL, meta, &[b",\x02\0", b"", b"", b"", b""], Vec::new())
        }

        // Returns the bytes and how much memory they took, even if it failed.
        fn rebuild(self, raw_size: u64, root: KramTxNode) -> (bool, Vec<u8>) {
            let file = KramFileEntry {
                raw_size,
                root,
                ..Default::default()
            };
            let mut block = KramBuf::from_vec(self.block);
            let mut reader = Reader {
                man: self.man,
                cache: &mut block,
                pinned: true,
                ..Default::default()
            };
            let mut out = KramBuf::EMPTY;
            unsafe {
                let ok = rebuild_file(&mut reader, &file, &mut out);
                buf_free(&mut block);
                (ok, out.take_vec())
            }
        }
    }

    #[test]
    fn a_file_never_gives_more_than_its_stated_size() {
        for (lines, stated, expected) in [
            (300, 300 << 10, true),
            (301, 300 << 10, true),
            (16_000_000, 300 << 10, false),
            (16_000_000, 1000, false),
        ] {
            let mut made = Handmade::default();
            let root = made.table(lines);
            let (ok, bytes) = made.rebuild(stated, root);
            assert_eq!(ok, expected);
            assert!(!ok || bytes.len() == lines << 10);
            assert!(bytes.capacity() < 1 << 20);
        }
    }

    #[test]
    fn parts_of_a_container_follow_its_size_as_well() {
        for (levels, lines, stated, expected) in [
            (1, 2000, 100_000, true),
            (2, 2000, 1000, true),
            // Only versions before 1.1.0 made this. It takes a second try.
            (1, 65 << 10, 1 << 20, true),
            // Deflate cannot pack this much into so little.
            (1, 20 << 10, 10_000, false),
            (1, 16_000_000, 1000, false),
        ] {
            let mut made = Handmade::default();
            let mut root = made.table(lines);
            let head = b"\x1f\x8b\x08\0\0\0\0\0\0\0checksum";
            for _ in 0..levels {
                let streams: [&[u8]; 2] = [head, &[1, 1, 128]];
                root = made.node(TX_GZIP_DEFLATE, alloc::vec![10], &streams, alloc::vec![root]);
            }
            let (ok, bytes) = made.rebuild(stated, root);
            assert_eq!(ok, expected);
            assert_eq!(bytes.starts_with(&head[..10]), ok);
            assert!(bytes.len() <= stated as usize);
        }
    }

    #[test]
    fn shared_block_edits_keep_exact_boundaries_and_limit_storage() {
        let first = alloc::vec![17; 3 * 65536];
        for (at, len) in [
            (0, 1),
            (4095, 2),
            (4096, 65536),
            (8193, 65537),
            (first.len() - 1, 1),
        ] {
            let mut bytes = first.clone();
            bytes[at..at + len].fill(85);
            let mut edit = BlockEdit::default();
            assert_eq!(edit.compare(&bytes, &first), len <= 65536);
            if len <= 65536 {
                assert_eq!(edit.start, at);
                assert_eq!(edit.data, &bytes[at..at + len]);
            } else {
                assert!(edit.data.is_empty());
            }
        }
        let mut edit = BlockEdit::default();
        assert!(edit.compare(&first[..37], &first));
        assert!(edit.data.is_empty());
    }

    #[test]
    fn file_tree_handles_every_carry_up_to_the_bucket_limit() {
        let mut hash: blake3_hasher = unsafe { core::mem::zeroed() };
        unsafe {
            blake3_hasher_init(&mut hash);
        }
        let mut tree = FileTree::default();
        let mut block = [0u8; BLAKE3_CHUNK];
        for i in 0..65536usize {
            block[..8].copy_from_slice(&i.to_le_bytes());
            let cv = hash_part(hash.key, &block, (i * block.len()) as u64);
            unsafe {
                blake3_hasher_update(&mut hash, block.as_ptr().cast(), block.len());
            }
            if i > 0
                && (i.is_power_of_two() || (i + 1).is_power_of_two() || (i + 2).is_power_of_two())
            {
                let mut reference = [0u8; 32];
                unsafe {
                    blake3_hasher_finalize(&mut hash, reference.as_mut_ptr(), 32);
                }
                // Finalization does not consume pending subtrees.
                tree.append(hash.key, cv, true);
                assert_eq!(tree.digest, reference, "block count {}", i + 1);
            }
            if i < 65535 {
                tree.append(hash.key, cv, false);
            }
        }
    }

    #[test]
    fn scattered_subtrees_match_sequential_blake3() {
        let mut bytes: Vec<u8> = (0..=2 * 1024 * 1024u32)
            .map(|n| n.wrapping_mul(2654435761).rotate_left(n & 31) as u8)
            .collect();
        let mut hash: blake3_hasher = unsafe { core::mem::zeroed() };
        unsafe { blake3_hasher_init(&mut hash) };
        for len in [8192, 8193, 65535, 131072, 131089, bytes.len()] {
            let mut reference = [0; 32];
            unsafe { kram_blake3(bytes.as_mut_ptr(), len, reference.as_mut_ptr()) };
            for offset in [1, 1023, 1024, 1025, 4095] {
                let (head, tail) = bytes[..len].split_at(offset);
                let mut spans = vec![head, &[][..], &tail[..1], &tail[1..4]];
                spans.extend(tail[4..].chunks(len / 32 + 1));
                assert_eq!(hash_spans(hash.key, &spans, len, 3), reference);
            }
        }
    }

    #[test]
    fn joined_read_hashes_match_sequential_blake3() {
        let mut bytes = Vec::<u8>::with_capacity(1 << 20);
        let mut bits = 0x3fc3384au32;
        for _ in 0..(1 << 18) {
            bits ^= bits << 13;
            bits ^= bits >> 17;
            bits ^= bits << 5;
            bytes.extend_from_slice(&bits.to_ne_bytes());
        }
        let mut hash: blake3_hasher = unsafe { core::mem::zeroed() };
        unsafe {
            blake3_hasher_init(&mut hash);
        }
        for width in [1024, 4096, 65536] {
            for n in 2..=16 {
                for tail in [
                    1,
                    3,
                    63,
                    64,
                    65,
                    1023,
                    1024,
                    1025,
                    2048,
                    4095,
                    8193,
                    16384,
                    16385,
                    32769,
                    width - 1,
                    width,
                ] {
                    if tail > width {
                        continue;
                    }
                    let len = (n - 1) * width + tail;
                    let mut reference = [0; 32];
                    unsafe {
                        kram_blake3(bytes.as_mut_ptr(), len, reference.as_mut_ptr());
                    }
                    let cvs: Vec<_> = bytes[..len]
                        .chunks(width)
                        .enumerate()
                        .map(|(i, s)| hash_part(hash.key, s, (i * width) as u64))
                        .collect();
                    let mut tree = FileTree::default();
                    for (i, &cv) in cvs.iter().enumerate() {
                        tree.append(hash.key, cv, i + 1 == cvs.len());
                    }
                    let digest = tree.digest;
                    assert_eq!(reference, digest, "width={width} n={n} tail={tail}");
                }
            }
        }
    }

    #[test]
    fn read_and_decode_overlapping_zstd_frames() {
        let mut seed = 0x049d_ca83u32;
        let mut bytes = Vec::new();
        for _ in 0..65536 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            bytes.extend_from_slice(&seed.to_le_bytes());
            bytes.extend_from_slice(&seed.to_le_bytes());
        }
        // Leave several MiB of untouched output ahead of the input. End at
        // an unaligned byte to exercise both the handoff and the last block.
        let mut large = bytes.repeat(8);
        large.push(0x73);
        check_overlapping_frame(bytes, false);
        check_overlapping_frame(large, true);
    }

    fn check_overlapping_frame(mut bytes: Vec<u8>, _expect_page_worker: bool) {
        unsafe {
            let mut packed = alloc::vec![0u8; ZSTD_compressBound(bytes.len())];
            for known_size in [true, false] {
                let ctx = ZSTD_createCCtx();
                assert!(!ctx.is_null());
                const CHECKSUM_FLAG: i32 = 201;
                assert_eq!(
                    ZSTD_isError(ZSTD_CCtx_setParameter(ctx, CHECKSUM_FLAG, 1)),
                    0
                );
                const CONTENT_SIZE_FLAG: i32 = 200;
                assert_eq!(
                    ZSTD_isError(ZSTD_CCtx_setParameter(
                        ctx,
                        CONTENT_SIZE_FLAG,
                        i32::from(known_size)
                    )),
                    0
                );
                let n = ZSTD_compress2(
                    ctx,
                    packed.as_mut_ptr().cast(),
                    packed.len(),
                    bytes.as_mut_ptr().cast(),
                    bytes.len(),
                );
                ZSTD_freeCCtx(ctx);
                assert!(n > FRAME_GAP && n <= bytes.len());
                assert!(ZSTD_decompressionMargin(packed.as_mut_ptr().cast(), n) <= FRAME_GAP);
                assert_eq!(
                    ZSTD_getFrameContentSize(packed.as_mut_ptr().cast(), n) == bytes.len() as u64,
                    known_size
                );
                let b = KramBucketRec {
                    codec: CODEC_ZSTD,
                    raw_size: bytes.len() as u64,
                    compressed_size: n as u64,
                    ..Default::default()
                };
                #[cfg(windows)]
                if known_size {
                    for (damaged, early) in [(false, false), (false, true), (true, true)] {
                        let mut slot = read_frame(&b, |dst, n| {
                            ptr::copy_nonoverlapping(packed.as_ptr(), dst, n);
                            if damaged {
                                *dst.add(n - 1) ^= 1;
                            }
                            true
                        })
                        .unwrap();
                        let ctx = ZSTD_createDCtx();
                        assert!(!ctx.is_null());
                        let mut last = 0;
                        let pages = FramePages::new(&slot, &b);
                        assert_eq!(pages.start < bytes.len(), _expect_page_worker);
                        if early {
                            pages.claim(Some(slot.data));
                        }
                        let ok = decode_prefixes(&slot, &b, ctx, &pages, |end| {
                            assert!(end > last && end < bytes.len());
                            assert_eq!(core::slice::from_raw_parts(slot.data, end), &bytes[..end]);
                            last = end;
                        });
                        assert!(last > 0);
                        assert_eq!(ok, !damaged);
                        // An unscheduled worker must not overwrite the decoder's
                        // output if it starts after the decoder claimed it.
                        pages.claim(Some(slot.data));
                        if ok {
                            assert_eq!(core::slice::from_raw_parts(slot.data, bytes.len()), bytes);
                        }
                        ZSTD_freeDCtx(ctx);
                        buf_free(&mut slot);
                    }
                }
                assert!(read_frame(&b, |_, _| false).is_none());
                for damaged in [false, true] {
                    let mut frame = read_frame(&b, |dest, len| {
                        assert_eq!(len, n);
                        ptr::copy_nonoverlapping(packed.as_ptr(), dest, n);
                        if damaged {
                            *dest ^= 0xff;
                        }
                        true
                    })
                    .unwrap();
                    assert_eq!(frame.len, 0);
                    let original_ptr = frame.data;
                    assert_eq!(decode_frame(&mut frame, &b), !damaged);
                    assert_eq!(frame.data, original_ptr);
                    if !damaged {
                        assert_eq!(core::slice::from_raw_parts(frame.data, frame.len), bytes);
                    }
                    buf_free(&mut frame);
                }
            }
        }
    }

    #[test]
    fn small_or_uncompressed_frames_use_separate_storage() {
        for (codec, n, overlap) in [
            (CODEC_ZSTD, FRAME_GAP, false),
            (CODEC_ZSTD, FRAME_GAP + 1, true),
            (CODEC_STORE, FRAME_GAP + 1, false),
            (CODEC_ZSTD, FRAME_GAP + 2, false),
        ] {
            let b = KramBucketRec {
                codec,
                raw_size: (FRAME_GAP + 1) as u64,
                compressed_size: n as u64,
                ..Default::default()
            };
            unsafe {
                let mut frame = read_frame(&b, |dest, len| {
                    ptr::write_bytes(dest, 0, len);
                    true
                })
                .unwrap();
                assert_eq!(frame.len, if overlap { 0 } else { n });
                buf_free(&mut frame);
            }
        }
    }

    #[test]
    fn readers_hold_less_when_memory_is_short() {
        const MIB: u64 = 1 << 20;
        for (limit, hold, workers) in [
            (512 * MIB, 512 * MIB, 16),
            (100 * MIB, 64 * MIB, 2),
            (0, MIB / 2, 1),
        ] {
            // No system can provide the larger amount.
            let need = |hold, _| if hold > limit { 1 << 60 } else { MIB };
            let mut n = 16;
            assert_eq!(unsafe { fit_memory(512 * MIB, &mut n, need) }, hold);
            assert_eq!(n, workers);
        }
    }

    #[test]
    fn transforms_without_data_are_refused() {
        for kind in TX_RAW + 1..TX_DELTA_REF {
            let entry = |name| KramFileEntry {
                path: alloc::ffi::CString::new(name).unwrap(),
                root: KramTxNode {
                    kind,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut r = Reader::default();
            r.man.files = alloc::vec![entry("a"), entry("b")];
            // This block cannot be decoded, so files are read one by one.
            r.man.buckets.push(KramBucketRec {
                codec: CODEC_ZSTD,
                raw_size: 1,
                compressed_size: 1,
                ..Default::default()
            });
            let mut count = 0;
            unsafe {
                r.fp = kram_open_read(cstr!("Cargo.toml"));
                r.cache = calloc(1, size_of::<KramBuf>()).cast();
                assert!(!r.fp.is_null() && !r.cache.is_null());
                assert!(valid_layout(&raw mut r, 1));
                assert!(!unpack_entries(&raw mut r, ptr::null_mut(), &mut count));
                reader_close(&raw mut r);
            }
        }
    }

    fn sample_entry() -> KramFileEntry {
        KramFileEntry {
            path: Default::default(),
            raw_size: 123,
            blake3: [42; 32],
            root: KramTxNode {
                kind: TX_ZIP_DEFLATE,
                meta: Box::new([3, 1, 0]),
                streams: Box::new([KramStreamRecipe {
                    sclass: SCLASS_RAW_BINARY,
                    raw_len: 8,
                    chunk_ids: alloc::vec![1, 2],
                }]),
                children: Box::new([KramTxNode::default()]),
            },
        }
    }

    #[cfg(windows)]
    #[test]
    fn only_possible_short_names_need_one_worker() {
        let independent = |name: &str| {
            let mut m = KramManifest::default();
            for path in ["LongFileName.txt", name] {
                let mut entry = sample_entry();
                entry.path = alloc::ffi::CString::new(path).unwrap();
                m.files.push(entry);
            }
            unsafe { independent_targets(&raw mut m) }
        };
        for name in [
            "LONGFI~1.TXT",
            "longfi~1.txt",
            "LO1A2B~1.TXT",
            "LONGF~10.TXT",
            "a~123456.b",
            "~1",
            "PROGRA~2/file.html",
            "folder\\PROGRA~1.X\\file.html",
            "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}~1.\u{e9}\u{e9}\u{e9}",
        ] {
            assert!(!independent(name), "{name}");
        }
        for name in [
            "~$report.docx",
            "~$letter.doc",
            "notes.txt~",
            "vendors~main.js",
            ".~lock.budget.ods#",
            "~WRL0001.tmp",
            "~",
            "LONGFI~1.HTML",
            "LONGFIL~1.TXT",
            "LONGFI~1a.TXT",
            "file.a~1",
        ] {
            assert!(independent(name), "{name}");
        }
    }

    #[test]
    fn shared_decodes_require_identical_trees() {
        let mut values = [sample_entry(), sample_entry()];
        assert!(grouped_files(&values, 0, false).is_some());
        values[1].root.children[0].kind = TX_XML_SPLIT;
        for verify in [false, true] {
            assert!(grouped_files(&values, 0, verify).is_none());
        }
        values[1] = sample_entry();
        values[1].root.streams[0].chunk_ids[1] = 5;
        for verify in [false, true] {
            assert!(grouped_files(&values, 0, verify).is_none());
        }
        values[1] = sample_entry();
        values[1].root.meta[0] ^= 1;
        for verify in [false, true] {
            assert!(grouped_files(&values, 0, verify).is_none());
        }
        values[1] = sample_entry();
        values[1].blake3[31] ^= 1;
        for verify in [false, true] {
            assert!(grouped_files(&values, 0, verify).is_none());
        }
        values[1] = sample_entry();
        values[1].raw_size += 1;
        for verify in [false, true] {
            assert!(grouped_files(&values, 0, verify).is_none());
        }
    }

    #[test]
    fn copy_groups_cover_each_file_once() {
        let values: Vec<_> = (0..1025).map(|_| sample_entry()).collect();
        let first = 27;
        let (heads, links) = grouped_files(&values, first, true).unwrap();
        assert_eq!(heads.len(), 129);
        let mut visited = [false; 1025];
        for mut next in heads {
            let mut count = 0;
            while next != usize::MAX {
                let i = next - first;
                assert!(!visited[i]);
                visited[i] = true;
                count += 1;
                next = links[i];
            }
            assert!(count <= 8);
        }
        assert!(visited.iter().all(|&item| item));
    }

    const BLOCK: usize = 1000;
    type Parts = Vec<core::ops::Range<usize>>;

    // Every third file is new. The others copy any earlier file, and half of
    // those can get a new middle. Sizes range from nothing to several blocks.
    fn scattered_copies(edited: bool) -> (Vec<u8>, Vec<Parts>) {
        let mut seed = 0x51ed_270bu32;
        let mut random = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % n
        };
        let mut data = Vec::new();
        let mut files = vec![Parts::new()];
        for i in 0..=120 {
            let mut parts = Vec::new();
            if i % 3 != 0 {
                parts = files[random(files.len())].clone();
            }
            if i % 3 == 0 || edited && i % 3 == 1 {
                let start = data.len();
                for _ in 0..random(3 * BLOCK) {
                    data.push(random(256) as u8);
                }
                if let [only] = &parts[..] {
                    let cut = (only.start + only.end) / 2;
                    parts = vec![only.start..cut, cut..only.end];
                }
                parts.insert(parts.len() / 2, start..data.len());
            }
            files.push(parts);
        }
        // Copies at the end also need the very first and the very last block.
        files.extend([files[1].clone(), files[121].clone(), files[1].clone()]);
        (data, files)
    }

    fn contents(data: &[u8], parts: &Parts) -> Vec<u8> {
        let mut bytes = Vec::new();
        for part in parts {
            bytes.extend_from_slice(&data[part.clone()]);
        }
        bytes
    }

    // Describe the data as small stored blocks and limit the read window.
    unsafe fn open_shared(path: &str, data: &[u8], files: &[Parts], window: usize) -> Reader {
        let path = std::ffi::CString::new(path).unwrap();
        let mut r = Reader {
            fp: kram_open_read(path.as_ptr().cast_mut()),
            cache: calloc(data.len().div_ceil(BLOCK), size_of::<KramBuf>()).cast(),
            read_ahead: (window * BLOCK) as u64,
            decode_workers: 4,
            ..Default::default()
        };
        assert!(!r.fp.is_null() && !r.cache.is_null());
        r.man.total_dedup_saved = 1;
        for (i, block) in data.chunks(BLOCK).enumerate() {
            r.man.buckets.push(KramBucketRec {
                sclass: SCLASS_RAW_BINARY,
                codec: CODEC_STORE,
                raw_size: block.len() as u64,
                compressed_size: block.len() as u64,
                payload_offset: (i * BLOCK) as u64,
                ..Default::default()
            });
        }
        for (i, parts) in files.iter().enumerate() {
            let mut bytes = contents(data, parts);
            let mut file = KramFileEntry {
                path: std::ffi::CString::new(format!("{}/{i}", i % 7)).unwrap(),
                raw_size: bytes.len() as u64,
                ..Default::default()
            };
            kram_blake3(bytes.as_mut_ptr(), bytes.len(), file.blake3.as_mut_ptr());
            let mut stream = KramStreamRecipe {
                sclass: SCLASS_RAW_BINARY,
                raw_len: file.raw_size,
                ..Default::default()
            };
            for part in parts {
                let mut at = part.start;
                while at < part.end {
                    let len = (BLOCK - at % BLOCK).min(part.end - at);
                    stream.chunk_ids.push(r.man.chunks.len() as u32);
                    r.man.chunks.push(KramChunkRec {
                        bucket_id: (at / BLOCK) as u16,
                        offset_in_bucket: (at % BLOCK) as u64,
                        len: len as u64,
                    });
                    at += len;
                }
            }
            file.root.streams = Box::new([stream]);
            r.man.files.push(file);
        }
        r
    }

    #[test]
    fn far_copies_decode_each_block_once() {
        let (data, files) = scattered_copies(false);
        let path = std::env::temp_dir().join(format!("kram-copies-{}.tmp", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        for window in [4, 9, 1000] {
            unsafe {
                let mut r = open_shared(path.to_str().unwrap(), &data, &files, window);
                let cache = r.cache;
                let mut wanted = vec![0; r.man.buckets.len()];
                let mut decoded = wanted.clone();
                let mut done = 0;
                sort_by_last_block(&mut r.man);
                while done < files.len() {
                    assert!(load_window(&mut r, done, &mut wanted));
                    assert!(r.held <= r.read_ahead);
                    for (i, n) in decoded.iter_mut().enumerate() {
                        // Clear the length to tell kept blocks from new ones.
                        *n += u32::from(core::mem::take(&mut (*cache.add(i)).len) != 0);
                    }
                    let ready = r.man.files[done..].iter().take_while(|f| {
                        let mut ids = f.root.streams[0].chunk_ids.iter();
                        ids.all(|&id| {
                            let i = r.man.chunks[id as usize].bucket_id;
                            !(*cache.add(i.into())).data.is_null()
                        })
                    });
                    let ready = ready.count();
                    assert_ne!(ready, 0);
                    done += ready;
                }
                assert!(decoded.iter().all(|&n| n == 1), "window={window}");
                reader_close(&mut r);
            }
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn far_copies_restore_exactly_and_reject_damage() {
        let (data, files) = scattered_copies(true);
        let root = std::env::temp_dir().join(format!("kram-copies-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let archive = root.join("blocks");
        for damaged in [false, true] {
            // The first block belongs to files from all over the archive.
            let mut stored = data.clone();
            stored[0] ^= u8::from(damaged);
            std::fs::write(&archive, stored).unwrap();
            for (window, workers) in [(1, 1), (3, 4), (1000, 4)] {
                let out = root.join(format!("{damaged}-{window}"));
                let dir = std::ffi::CString::new(out.to_str().unwrap()).unwrap();
                for dest in [ptr::null_mut(), dir.as_ptr().cast_mut()] {
                    unsafe {
                        let mut r = open_shared(archive.to_str().unwrap(), &data, &files, window);
                        r.decode_workers = workers;
                        let mut count = 0;
                        assert_eq!(unpack_blocks(&mut r, dest, &mut count, workers), !damaged);
                        assert_eq!(count == files.len(), !damaged);
                        reader_close(&mut r);
                    }
                }
                let mut restored = 0;
                for (i, parts) in files.iter().enumerate() {
                    if let Ok(bytes) = std::fs::read(out.join(format!("{}/{i}", i % 7))) {
                        assert_eq!(bytes, contents(&data, parts), "file={i} window={window}");
                        restored += 1;
                    }
                }
                assert_eq!(restored == files.len(), !damaged);
                // A failure must not leave partial or temporary files either.
                let left = (0..7).map(|i| {
                    let folder = std::fs::read_dir(out.join(i.to_string()));
                    folder.map_or(0, |items| items.count())
                });
                assert_eq!(left.sum::<usize>(), restored);
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn split_kram_and_rar_volumes_list_verify_unpack_and_preview() {
        let root = std::env::temp_dir().join(format!("kram-split-mv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src = root.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let a = b"Structured prose for split KRAM and RAR test!\n".repeat(400);
        let b = (0..18_000usize)
            .map(|i| ((i * 29 + i / 7) & 255) as u8)
            .collect::<Vec<u8>>();
        std::fs::write(src.join("prose.txt"), &a).unwrap();
        std::fs::write(src.join("data.bin"), &b).unwrap();

        let c = |p: &std::path::Path| std::ffi::CString::new(p.to_str().unwrap()).unwrap();
        unsafe {
            for (fmt, ext, mode) in [
                (ARC_FMT_KRM, "kram", MODE_BALANCED),
                (ARC_FMT_KRM, "krm", MODE_MAX),
                (ARC_FMT_RAR, "rar", MODE_BALANCED),
            ] {
                let single = root.join(format!("pack-{mode}.{ext}"));
                let src_c = c(&src);
                let single_c = c(&single);
                assert!(kram_arc_pack(
                    src_c.as_ptr().cast_mut(),
                    single_c.as_ptr().cast_mut(),
                    fmt,
                    mode,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    true
                ));
                let whole = std::fs::read(&single).unwrap();
                // Cut right inside the header/manifest (at byte 20) and mid-payload.
                let c1 = 20.min(whole.len() / 3);
                let c2 = (whole.len() * 2) / 3;
                let p1 = root.join(format!("split-{mode}.{ext}.001"));
                let p2 = root.join(format!("split-{mode}.{ext}.002"));
                let p3 = root.join(format!("split-{mode}.{ext}.003"));
                std::fs::write(&p1, &whole[..c1]).unwrap();
                std::fs::write(&p2, &whole[c1..c2]).unwrap();
                std::fs::write(&p3, &whole[c2..]).unwrap();

                for open in [&p1, &p2] {
                    let open_c = c(open);
                    let mut listing: KramArcListing = core::mem::zeroed();
                    assert!(kram_arc_list(open_c.as_ptr().cast_mut(), &mut listing));
                    assert_eq!(listing.fmt, fmt);
                    assert_eq!(listing.n_entries, 2);
                    assert_eq!(listing.archive_bytes, whole.len() as u64);

                    let mut st: KramUnpackStats = core::mem::zeroed();
                    assert!(kram_arc_unpack(
                        open_c.as_ptr().cast_mut(),
                        ptr::null_mut(),
                        &mut st,
                        true
                    ));
                    assert_eq!(st.verified_ok, 2);

                    let out = root.join(format!(
                        "out-{mode}-{ext}-{}",
                        open.file_name().unwrap().to_str().unwrap()
                    ));
                    std::fs::create_dir_all(&out).unwrap();
                    let out_c = c(&out);
                    assert!(kram_arc_unpack(
                        open_c.as_ptr().cast_mut(),
                        out_c.as_ptr().cast_mut(),
                        &mut st,
                        true
                    ));
                    assert_eq!(std::fs::read(out.join("prose.txt")).unwrap(), a);
                    assert_eq!(std::fs::read(out.join("data.bin")).unwrap(), b);

                    let entries = core::slice::from_raw_parts(listing.entries, listing.n_entries);
                    let mut session: *mut c_void = ptr::null_mut();
                    let stop = 0i32;
                    for (name, expected) in [("prose.txt", a.as_slice()), ("data.bin", b.as_slice())]
                    {
                        let idx = entries
                            .iter()
                            .position(|e| {
                                core::ffi::CStr::from_ptr(e.path).to_bytes() == name.as_bytes()
                            })
                            .unwrap();
                        let at = KramPreviewAt {
                            fmt: listing.fmt,
                            stamp: listing.stamp,
                            data_end: listing.data_end,
                            entry: entries[idx],
                        };
                        let mut buf = KramBuf::EMPTY;
                        assert!(kram_preview_read(
                            &raw mut session,
                            open_c.as_ptr().cast_mut(),
                            &at,
                            false,
                            &stop,
                            &raw mut buf
                        ));
                        assert_eq!(buf.bytes(), expected);
                        buf_free(&raw mut buf);
                    }
                    kram_preview_close(&raw mut session);
                    kram_arc_listing_free(&mut listing);
                }

                // Missing part .001 when opening .002 must fail cleanly.
                std::fs::remove_file(&p1).unwrap();
                let p2_c = c(&p2);
                let mut listing: KramArcListing = core::mem::zeroed();
                assert!(!kram_arc_list(p2_c.as_ptr().cast_mut(), &mut listing));
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
