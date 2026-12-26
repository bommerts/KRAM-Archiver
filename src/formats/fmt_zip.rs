use crate::*;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
const KRAM_MAX_FILES: u32 = 500000;
const ZIP_WORKERS: usize = 16;
const ZIP_WINDOW: usize = 1024 * 1024;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ZipPackWork {
    pub(crate) comp: KramBuf,
    // One piece of a big file, after room for the end of the piece before.
    pub(crate) raw: KramBuf,
    pub(crate) raw_size: u64,
    pub(crate) crc: u32,
    pub(crate) method: u16,
    pub(crate) ok: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ZipPackCtx {
    pub(crate) list: *mut KramInList,
    pub(crate) level: i32,
    pub(crate) span: *mut KramProgSpan,
    pub(crate) fp: *mut _iobuf,
    // The name of that file until it is finished.
    pub(crate) temp: *mut i8,
    pub(crate) lfh: KramBuf,
    pub(crate) cd: KramBuf,
    pub(crate) out_off: u64,
    pub(crate) total_raw: u64,
    pub(crate) need_zip64: bool,
    pub(crate) plan: *mut ZipPlan,
    pub(crate) now: ZipBigNow,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ZipEntry {
    pub(crate) name: *mut i8,
    pub(crate) method: u16,
    pub(crate) flags: u16,
    pub(crate) crc32: u32,
    pub(crate) comp_size: u64,
    pub(crate) uncomp_size: u64,
    pub(crate) lfh_offset: u64,
    pub(crate) is_dir: bool,
    // Only one run of a big entry. The Deflate stream goes on after it.
    pub(crate) goes_on: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ZipReader {
    pub(crate) r#in: KramInput,
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) count: usize,
    pub(crate) files: usize,
    pub(crate) total_raw: u64,
}

// Neighbouring entries that one worker reads with a single request. Their
// names and sizes stay in the central directory, starting at this record.
#[derive(Clone, Copy)]
struct ZipSpan {
    record: usize,
    start: usize,
    size: u32,
    count: u32,
    raw: u64,
}

struct ZipReadPlan {
    spans: Vec<ZipSpan>,
    max_entries: usize,
    claimed: u64,
}

impl ZipReadPlan {
    // Offsets and sizes are only claims until the local header is checked.
    // They decide what to read ahead, never what to accept. No window can
    // leave the data area, which ends at the central directory.
    fn add(&mut self, record: usize, next: usize, data_end: usize, e: &ZipEntry) -> bool {
        let start = e.lfh_offset.min(data_end as u64) as usize;
        // The local name and extra field are about as long as the central
        // ones. A wrong guess only costs one more read. Entries that claim
        // more than the whole archive overlap. They get no window, so all
        // windows add up to the archive plus about 4 KiB per entry at most.
        self.claimed = self.claimed.saturating_add(e.comp_size);
        let size = if self.claimed > data_end as u64 {
            0
        } else {
            (e.comp_size + (next - record) as u64 + 128).min((data_end - start) as u64) as usize
        };
        // Leave several spans per worker, and split highly compressed data
        // that would keep a single worker busy.
        let room = (data_end / 48).clamp(128 * 1024, ZIP_WINDOW);
        if let Some(last) = self.spans.last_mut() {
            let end = last.start + last.size as usize;
            // Skipping a small gap is cheaper than another request.
            if (last.count as usize) < self.max_entries
                && (last.start..=end + 4096).contains(&start)
                && end.max(start + size) - last.start <= room
                && last.raw.saturating_add(e.uncomp_size) <= 4 * room as u64
            {
                last.size = (end.max(start + size) - last.start) as u32;
                last.count += 1;
                last.raw += e.uncomp_size;
                return true;
            }
        }
        if self.spans.try_reserve(1).is_err() {
            return false;
        }
        self.spans.push(ZipSpan {
            record,
            start,
            size: size.min(ZIP_WINDOW) as u32,
            count: 1,
            raw: e.uncomp_size,
        });
        true
    }
}

pub(crate) unsafe fn zip_write_bytes(
    fp: *mut _iobuf,
    data: *mut c_void,
    len: usize,
    written: *mut u64,
) -> bool {
    if len != 0 && fwrite(data, 1usize, len, fp) != len {
        return false;
    }
    *written += len as u64;
    true
}

// The bytes stay in the slot until they are compressed.
unsafe extern "C" fn pipe_zip_read(i: usize, slot: *mut c_void, arg: *mut c_void) -> bool {
    let ctx = &*arg.cast::<ZipPackCtx>();
    // A piece of a big file is read when it is its turn.
    let ZipJob::File(index) = (&(*ctx.plan).jobs)[i] else {
        return true;
    };
    let file = &*(*ctx.list).items.add(index as usize);
    let raw = &mut (*slot.cast::<ZipPackWork>()).comp;
    if !read_input(file, raw) {
        fprintf!(
            error_stream(),
            cstr!("Error compressing file for ZIP: %s\n"),
            file.full_path
        );
        return false;
    }
    true
}

unsafe extern "C" fn pipe_zip_compress(
    i: usize,
    slot: *mut c_void,
    held_bytes: *mut u64,
    arg: *mut c_void,
) -> bool {
    let ctx: *mut ZipPackCtx = arg.cast::<ZipPackCtx>();
    let w: *mut ZipPackWork = slot.cast::<ZipPackWork>();
    if let ZipJob::Piece { big, piece } = (&(*(*ctx).plan).jobs)[i] {
        return zip_piece(ctx, big, piece, w, held_bytes);
    }
    let mut raw = (*w).comp;
    buf_init(&raw mut (*w).comp);
    (*w).raw_size = raw.len as u64;
    (*w).crc = kram_crc32(raw.data, raw.len);
    (*w).method = 0u16;
    let mut reported: u64 = 0;
    if raw.len > 0usize && (*ctx).level > 0 {
        let mut zs: z_stream_s = unsafe { core::mem::zeroed() };
        if deflateInit2_(
            &raw mut zs,
            (*ctx).level,
            8,
            -15,
            8,
            0,
            cstr!("1.4"),
            size_of::<z_stream_s>() as i32,
        ) == 0
        {
            // Store an entry directly as soon as DEFLATE output reaches
            // the input length. No final expansion beyond it is needed.
            // Starting at a quarter of the input avoids a large
            // copy just before a nearly full buffer reaches the cap.
            let initial = if raw.len <= 131072 {
                raw.len
            } else {
                raw.len.div_ceil(4)
            };
            let mut def = alloc::vec::Vec::with_capacity(initial);
            let mut ret = 0;
            while reported < raw.len as u64 && ret == 0 && def.len() < raw.len {
                let offset = reported as usize;
                let chunk = (raw.len - offset).min(262144);
                zs.next_in = raw.data.add(offset);
                zs.avail_in = chunk as u32;
                let flush = if offset + chunk == raw.len { 4 } else { 0 };
                loop {
                    if def.len() == def.capacity() {
                        reserve_encoded(&mut def, 1, raw.len);
                    }
                    let used = def.len();
                    let avail = (def.capacity().min(raw.len) - used).min(1 << 30);
                    // zlib only writes to the spare capacity and returns
                    // the number of unused bytes in avail_out.
                    zs.next_out = def.as_mut_ptr().add(used);
                    zs.avail_out = avail as u32;
                    ret = deflate(&mut zs, flush);
                    def.set_len(used + avail - zs.avail_out as usize);
                    if ret != 0 || def.len() >= raw.len || (flush == 0 && zs.avail_in == 0) {
                        break;
                    }
                }
                reported += chunk as u64;
                kram_prog_span_add((*ctx).span, chunk as u64);
            }
            deflateEnd(&mut zs);
            if ret == 1 && def.len() < raw.len {
                if raw.len as u64 > reported {
                    kram_prog_span_add((*ctx).span, raw.len as u64 - reported);
                }
                kram_prog_span_add((*ctx).span, 4096);
                (*w).comp = KramBuf::from_vec(def);
                (*w).method = 8;
                buf_free(&raw mut raw);
                *held_bytes = (*w).comp.cap as u64;
                (*w).ok = true;
                return true;
            }
        }
    }
    if raw.len as u64 > reported {
        kram_prog_span_add((*ctx).span, raw.len as u64 - reported);
    }
    kram_prog_span_add((*ctx).span, 4096u64);
    (*w).comp = raw;
    (*w).method = 0u16;
    *held_bytes = (*w).comp.cap as u64;
    (*w).ok = true;
    true
}

#[inline(always)]
unsafe fn zip_put_u16le(p: &mut *mut u8, v: u16) {
    (*p).cast::<u16>().write_unaligned(v.to_le());
    *p = (*p).add(2);
}

#[inline(always)]
unsafe fn zip_put_u32le(p: &mut *mut u8, v: u32) {
    (*p).cast::<u32>().write_unaligned(v.to_le());
    *p = (*p).add(4);
}

#[inline(always)]
unsafe fn zip_put_u64le(p: &mut *mut u8, v: u64) {
    (*p).cast::<u64>().write_unaligned(v.to_le());
    *p = (*p).add(8);
}

// Unified LFH and CD header serializer writing directly into a caller-owned
// KramBuf with a single upfront reserve (74 + name.len() max bytes).
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn zip_append_record(
    out: &mut KramBuf,
    name: &[u8],
    method: u16,
    dos_time: u32,
    crc: u32,
    packed: u64,
    raw: u64,
    offset: u64,
    central: bool,
) {
    let large = packed >= u32::MAX as u64 || raw >= u32::MAX as u64;
    let distant = offset >= u32::MAX as u64;
    let ver_needed: u16 = if large || distant { 45 } else { 20 };
    let mut body: u16 = if large { 16 } else { 0 };
    if central && distant {
        body += 8;
    }
    let extra_len: u16 = if body == 0 { 0 } else { body + 4 };
    out.reserve(74 + name.len());
    let mut p = out.data.add(out.len);
    if central {
        zip_put_u32le(&mut p, 33639248u32);
        // Unix/portable creator
        zip_put_u16le(&mut p, (3u16 << 8) | ver_needed);
    } else {
        zip_put_u32le(&mut p, 67324752u32);
    }
    zip_put_u16le(&mut p, ver_needed);
    // UTF-8 filename flag
    zip_put_u16le(&mut p, 2048u16);
    zip_put_u16le(&mut p, method);
    zip_put_u32le(&mut p, dos_time);
    zip_put_u32le(&mut p, crc);
    zip_put_u32le(&mut p, if large { u32::MAX } else { packed as u32 });
    zip_put_u32le(&mut p, if large { u32::MAX } else { raw as u32 });
    zip_put_u16le(&mut p, name.len() as u16);
    zip_put_u16le(&mut p, extra_len);
    if central {
        // comment len (2) + disk start (2) + internal attr (2) + external attr (4)
        zip_put_u64le(&mut p, 0u64);
        zip_put_u16le(&mut p, 0u16);
        zip_put_u32le(&mut p, if distant { u32::MAX } else { offset as u32 });
    }
    ptr::copy_nonoverlapping(name.as_ptr(), p, name.len());
    p = p.add(name.len());
    if body > 0 {
        zip_put_u16le(&mut p, 1u16);
        zip_put_u16le(&mut p, body);
        if large {
            zip_put_u64le(&mut p, raw);
            zip_put_u64le(&mut p, packed);
        }
        if central && distant {
            zip_put_u64le(&mut p, offset);
        }
    }
    out.len = p.offset_from(out.data) as usize;
}

unsafe fn zip_append_end(
    out: &mut KramBuf,
    count: usize,
    cd_size: u64,
    cd_offset: u64,
    z64_off: u64,
    need_zip64: bool,
) {
    out.reserve(98);
    let mut p = out.data.add(out.len);
    if need_zip64 {
        zip_put_u32le(&mut p, 101075792u32);
        zip_put_u64le(&mut p, 44u64);
        zip_put_u16le(&mut p, 45u16);
        zip_put_u16le(&mut p, 45u16);
        zip_put_u64le(&mut p, 0u64);
        zip_put_u64le(&mut p, count as u64);
        zip_put_u64le(&mut p, count as u64);
        zip_put_u64le(&mut p, cd_size);
        zip_put_u64le(&mut p, cd_offset);
        zip_put_u32le(&mut p, 117853008u32);
        zip_put_u32le(&mut p, 0u32);
        zip_put_u64le(&mut p, z64_off);
        zip_put_u32le(&mut p, 1u32);
    }
    // End of Central Directory
    zip_put_u32le(&mut p, 101010256u32);
    zip_put_u32le(&mut p, 0u32);
    let n = count.min(65535) as u16;
    zip_put_u16le(&mut p, n);
    zip_put_u16le(&mut p, n);
    zip_put_u32le(&mut p, cd_size.min(u32::MAX as u64) as u32);
    zip_put_u32le(&mut p, cd_offset.min(u32::MAX as u64) as u32);
    zip_put_u16le(&mut p, 0u16);
    out.len = p.offset_from(out.data) as usize;
}

unsafe extern "C" fn pipe_zip_emit(i: usize, slot: *mut c_void, arg: *mut c_void) -> bool {
    let ctx: *mut ZipPackCtx = arg.cast::<ZipPackCtx>();
    let w: *mut ZipPackWork = slot.cast::<ZipPackWork>();
    let i = match (&(*(*ctx).plan).jobs)[i] {
        ZipJob::File(index) => index as usize,
        ZipJob::Piece { big, piece } => return zip_add_piece(ctx, big, piece, w),
    };
    let item: *mut KramInFile = (*(*ctx).list).items.wrapping_add(i);
    let name: *mut i8 = (*item).rel_path;
    let nlen: usize = strlen(name);
    if nlen == 0 || nlen > 65535 {
        return false;
    }
    let name_bytes = core::slice::from_raw_parts(name.cast::<u8>(), nlen);
    let dostime: u32 = (*item).dos_time;
    let lfh_off: u64 = (*ctx).out_off;
    let csz: u64 = (*w).comp.len as u64;
    let usz: u64 = (*w).raw_size;
    if csz >= u32::MAX as u64 || usz >= u32::MAX as u64 || lfh_off >= u32::MAX as u64 {
        (*ctx).need_zip64 = true;
    }
    // Local File Header
    (*ctx).lfh.len = 0usize;
    zip_append_record(
        &mut (*ctx).lfh,
        name_bytes,
        (*w).method,
        dostime,
        (*w).crc,
        csz,
        usz,
        lfh_off,
        false,
    );
    if !zip_write_bytes(
        (*ctx).fp,
        (*ctx).lfh.data as *mut c_void,
        (*ctx).lfh.len,
        &raw mut (*ctx).out_off,
    ) || !zip_write_bytes(
        (*ctx).fp,
        (*w).comp.data as *mut c_void,
        csz as usize,
        &raw mut (*ctx).out_off,
    ) {
        return false;
    }
    (*ctx).total_raw += usz;
    // Central Directory Header
    zip_append_record(
        &mut (*ctx).cd,
        name_bytes,
        (*w).method,
        dostime,
        (*w).crc,
        csz,
        usz,
        lfh_off,
        true,
    );
    true
}

unsafe extern "C" fn pipe_zip_free(slot: *mut c_void) {
    let w: *mut ZipPackWork = slot.cast::<ZipPackWork>();
    buf_free(&raw mut (*w).comp);
    buf_free(&raw mut (*w).raw);
}

// Read the finished archive back from the disk and decode all of it.
unsafe extern "C" fn zip_check(path: *mut i8, arg: *mut c_void) -> bool {
    let ctx: *mut ZipPackCtx = arg.cast::<ZipPackCtx>();
    let mut stats: KramUnpackStats = unsafe { core::mem::zeroed() };
    let runs = &mut (*(*ctx).plan).runs;
    let ok = zip_unpack_runs(path, ptr::null_mut(), &raw mut stats, true, runs);
    let expected = OutputExpected {
        files: (*(*ctx).list).count,
        bytes: (*ctx).total_raw,
    };
    output_matches(ok, &stats, &expected)
}

pub(crate) unsafe fn zip_arc_pack_list(
    fl_in: *mut KramInList,
    output_path: *mut i8,
    mode: i32,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    let t0: f64 = kram_now_sec();
    if fl_in.is_null() || (*fl_in).count == 0usize {
        return false;
    }
    let mut fl: KramInList = *fl_in;
    let mut out_file: KramOutput = unsafe { core::mem::zeroed() };
    if !kram_output_open(&raw mut out_file, output_path) {
        return false;
    }
    let mut plan = ZipPlan::default();
    let mut total_units: u64 = 0;
    for i in 0..fl.count {
        let item = fl.items.add(i);
        total_units += (*item).size + 4096;
        if !plan.add(item, i) {
            kram_output_abort(&raw mut out_file);
            return false;
        }
    }
    let level: i32 = if mode == MODE_FAST {
        1
    } else {
        if mode == MODE_BALANCED {
            6
        } else {
            9
        }
    };
    let mut span: KramProgSpan = unsafe { core::mem::zeroed() };
    kram_prog_span_init(
        &raw mut span,
        0.02f64,
        0.94f64,
        total_units,
        cstr!("Compressing ZIP entries..."),
    );
    let mut ctx: ZipPackCtx = unsafe { core::mem::zeroed() };
    memset(&raw mut ctx as *mut c_void, 0, size_of::<ZipPackCtx>());
    ctx.list = &raw mut fl;
    ctx.level = level;
    ctx.span = &raw mut span;
    ctx.fp = out_file.fp;
    ctx.temp = out_file.temp.as_mut_ptr();
    ctx.need_zip64 = fl.count >= 65535usize;
    ctx.plan = &raw mut plan;
    buf_init_cap(&raw mut ctx.lfh, 256usize);
    buf_init_cap(&raw mut ctx.cd, fl.count * 96usize);
    let ok: bool = kram_ordered_pipeline(
        plan.jobs.len(),
        total_units,
        size_of::<ZipPackWork>(),
        plan.costs.as_mut_ptr(),
        kram_format_budget(192u32),
        SlotOps {
            remote: fl.remote,
            read: pipe_zip_read,
            produce: pipe_zip_compress,
            emit: pipe_zip_emit,
            cleanup: pipe_zip_free,
        },
        &raw mut ctx as *mut c_void,
    );
    'fail: {
        if !ok {
            break 'fail;
        }
        kram_progress_report(0.96f64, cstr!("Building ZIP directory..."));
        let cd_offset: u64 = ctx.out_off;
        let cd_size: u64 = ctx.cd.len as u64;
        if cd_offset >= u32::MAX as u64 || cd_size >= u32::MAX as u64 {
            ctx.need_zip64 = true;
        }
        if !zip_write_bytes(
            out_file.fp,
            ctx.cd.data.cast::<c_void>(),
            ctx.cd.len,
            &raw mut ctx.out_off,
        ) {
            break 'fail;
        }
        buf_free(&raw mut ctx.cd);
        ctx.lfh.len = 0usize;
        zip_append_end(
            &mut ctx.lfh,
            fl.count,
            cd_size,
            cd_offset,
            ctx.out_off,
            ctx.need_zip64,
        );
        if !zip_write_bytes(
            out_file.fp,
            ctx.lfh.data.cast::<c_void>(),
            ctx.lfh.len,
            &raw mut ctx.out_off,
        ) {
            break 'fail;
        }
        buf_free(&raw mut ctx.lfh);
        let wrote: bool =
            kram_output_finish_checked(&raw mut out_file, Some(zip_check), (&raw mut ctx).cast());
        let elapsed: f64 = kram_now_sec() - t0;
        if !stats.is_null() {
            (*stats).file_count = fl.count;
            (*stats).total_raw_bytes = ctx.total_raw;
            (*stats).archive_bytes = ctx.out_off;
            (*stats).dedup_saved_bytes = 0u64;
            (*stats).elapsed_sec = elapsed;
        }
        if wrote {
            kram_progress_report(1.0f64, cstr!("Done"));
        }
        if !quiet && wrote {
            let mb: f64 = ctx.total_raw as f64 / 1048576.0f64;
            let ratio: f64 = if ctx.total_raw != 0 {
                100.0f64 * ctx.out_off as f64 / ctx.total_raw as f64
            } else {
                0.0f64
            };
            printf!(cstr!("Packed ZIP %zu files (%.2f MB -> %.2f MB, %.2f%%) in %.2fs (%.1f MB/s) -> %s\n"), fl.count, mb, ctx.out_off as f64 / 1048576.0f64, ratio, elapsed, if elapsed > 0.0f64 { mb / elapsed } else { 0.0f64 }, output_path);
        }
        return wrote;
    }
    buf_free(&raw mut ctx.lfh);
    buf_free(&raw mut ctx.cd);
    kram_output_abort(&raw mut out_file);
    false
}

pub(crate) unsafe fn zip_arc_pack(
    input_path: *mut i8,
    output_path: *mut i8,
    mode: i32,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    let mut fl: KramInList = unsafe { core::mem::zeroed() };
    if !kram_collect_inputs(input_path, &raw mut fl) {
        return false;
    }
    let ok: bool = zip_arc_pack_list(&raw mut fl, output_path, mode, stats, quiet);
    kram_in_list_free(&raw mut fl);
    ok
}

unsafe fn zip_parse_cd(z: *mut ZipReader) -> bool {
    // Only the final 22 bytes and up to 65535 comment bytes can hold EOCD.
    let len: usize = (*z).r#in.len;
    if len < 22usize {
        return false;
    }
    let n: usize = if len > 65557usize { 65557usize } else { len };
    let tail: *mut u8 = kram_input_view(&raw mut (*z).r#in, len - n, n);
    if tail.is_null() {
        return false;
    }
    let mut p: usize = n - 22usize;
    while rd_u32le(tail.wrapping_add(p)) != 101010256u32
        || rd_u16le(tail.wrapping_add(p).wrapping_add(20)) as usize != n - p - 22usize
    {
        if p == 0 {
            return false;
        }
        p -= 1usize;
    }
    let mut count: u64 = rd_u16le(tail.wrapping_add(p).wrapping_add(10)) as u64;
    let mut size: u64 = rd_u32le(tail.wrapping_add(p).wrapping_add(12)) as u64;
    let mut offset: u64 = rd_u32le(tail.wrapping_add(p).wrapping_add(16)) as u64;
    let mut limit: usize = len - n + p;
    // A regular central directory may end in a comment containing the
    // locator signature. It cannot also overlap a real ZIP64 locator.
    if limit >= 20usize
        && (offset == u32::MAX as u64
            || size == u32::MAX as u64
            || offset + size <= (limit - 20usize) as u64)
    {
        let loc: *mut u8 = kram_input_view(&raw mut (*z).r#in, limit - 20usize, 20usize);
        if loc.is_null() {
            return false;
        }
        if rd_u32le(loc) == 117853008u32 {
            let off: u64 = rd_u64le(loc.wrapping_add(8));
            if limit < 76usize || off > (limit - 76usize) as u64 {
                return false;
            }
            let end: *mut u8 = kram_input_view(&raw mut (*z).r#in, off as usize, 56usize);
            if end.is_null()
                || rd_u32le(end) != 101075792u32
                || rd_u64le(end.wrapping_add(4)) < 44u64
                || rd_u64le(end.wrapping_add(4)) > (limit - 32usize) as u64 - off
            {
                return false;
            }
            count = rd_u64le(end.wrapping_add(32));
            size = rd_u64le(end.wrapping_add(40));
            offset = rd_u64le(end.wrapping_add(48));
            limit = off as usize;
        }
    }
    if offset > limit as u64
        || size > limit as u64 - offset
        || count > size / 46u64
        || count > KRAM_MAX_FILES as u64
    {
        return false;
    }
    (*z).start = offset as usize;
    (*z).end = (*z).start + size as usize;
    (*z).count = count as usize;
    true
}

unsafe fn zip64_fields(e: *mut ZipEntry, mut extra: *mut u8, mut len: usize) -> bool {
    while len >= 4usize {
        let id: u16 = rd_u16le(extra);
        let mut n: u16 = rd_u16le(extra.wrapping_add(2));
        extra = extra.wrapping_add(4);
        len -= 4usize;
        if n as usize > len {
            return false;
        }
        if id as i32 == 1 {
            // ZIP64 stores only the fields that have a 32-bit placeholder.
            let mut fields: [*mut u64; 3] = [
                &raw mut (*e).uncomp_size,
                &raw mut (*e).comp_size,
                &raw mut (*e).lfh_offset,
            ];
            'cycle2: for i in 0..3usize {
                if **(&raw mut fields as *mut *mut u64).wrapping_add(i) != u32::MAX as u64 {
                    continue 'cycle2;
                }
                if (n as i32) < 8 {
                    return false;
                }
                **(&raw mut fields as *mut *mut u64).wrapping_add(i) = rd_u64le(extra);
                extra = extra.wrapping_add(8);
                n -= 8u16;
            }
            return true;
        }
        extra = extra.wrapping_offset(n as i32 as isize);
        len -= n as usize;
    }
    false
}

unsafe fn zip_next(
    z: *mut ZipReader,
    cursor: *mut usize,
    e: *mut ZipEntry,
    copy_name: bool,
    paths: Option<&mut &mut [i8]>,
) -> bool {
    let mut pos: usize = *cursor;
    if pos > (*z).end || (*z).end - pos < 46usize {
        return false;
    }
    let h: *mut u8 = kram_input_view(&raw mut (*z).r#in, pos, 46usize);
    if h.is_null() || rd_u32le(h) != 33639248u32 {
        return false;
    }
    (*e).flags = rd_u16le(h.wrapping_add(8));
    (*e).method = rd_u16le(h.wrapping_add(10));
    (*e).crc32 = rd_u32le(h.wrapping_add(16));
    (*e).comp_size = rd_u32le(h.wrapping_add(20)) as u64;
    (*e).uncomp_size = rd_u32le(h.wrapping_add(24)) as u64;
    let nlen: usize = rd_u16le(h.wrapping_add(28)) as usize;
    let elen: usize = rd_u16le(h.wrapping_add(30)) as usize;
    let clen: usize = rd_u16le(h.wrapping_add(32)) as usize;
    (*e).lfh_offset = rd_u32le(h.wrapping_add(42)) as u64;
    pos += 46usize;
    if nlen == 0 || nlen + elen + clen > (*z).end - pos {
        return false;
    }
    if (*e).comp_size == u32::MAX as u64
        || (*e).uncomp_size == u32::MAX as u64
        || (*e).lfh_offset == u32::MAX as u64
    {
        if elen == 0 {
            return false;
        }
        let extra: *mut u8 = kram_input_view(&raw mut (*z).r#in, pos + nlen, elen);
        if extra.is_null() || !zip64_fields(e, extra, elen) {
            return false;
        }
    }
    let name: *mut u8 = kram_input_view(&raw mut (*z).r#in, pos, nlen);
    if name.is_null() || !memchr(name.cast::<c_void>(), 0, nlen).is_null() {
        return false;
    }
    (*e).is_dir = *name.wrapping_add(nlen - 1usize) as i32 == b'/' as i32
        || *name.wrapping_add(nlen - 1usize) as i32 == b'\\' as i32;
    (*e).name = ptr::null_mut::<i8>();
    if copy_name {
        (*e).name = if let Some(pool) = paths {
            let Some(bytes) = pool.split_off_mut(..nlen + 1) else {
                return false;
            };
            bytes.as_mut_ptr()
        } else {
            malloc(nlen + 1usize).cast::<i8>()
        };
        if (*e).name.is_null() {
            return false;
        }
        for j in 0..nlen {
            *(*e).name.wrapping_add(j) = (if *name.wrapping_add(j) as i32 == b'\\' as i32 {
                b'/' as i32
            } else {
                *name.wrapping_add(j) as i8 as i32
            }) as i8;
        }
        *(*e).name.wrapping_add(nlen) = 0i8;
    }
    *cursor = pos + nlen + elen + clen;
    true
}

unsafe fn zip_method_name(method: u16) -> *mut i8 {
    if method == 0 {
        cstr!("Store")
    } else {
        if method as i32 == 8 {
            cstr!("Deflate")
        } else {
            cstr!("Other")
        }
    }
}

// Validate the complete directory before extracting any entry. Listings keep
// their names, previews keep only the matching entry. Verification and
// extraction plan their reads, then replay the directory span by span.
unsafe fn zip_open(
    z: *mut ZipReader,
    path: *mut i8,
    list: *mut KramArcListing,
    wanted: *mut i8,
    r#match: *mut ZipEntry,
    mut plan: Option<&mut ZipReadPlan>,
) -> bool {
    memset(z.cast::<c_void>(), 0, size_of::<ZipReader>());
    if !kram_input_open(&raw mut (*z).r#in, path) {
        fprintf!(
            error_stream(),
            cstr!("Error: cannot read ZIP archive: %s\n"),
            path
        );
        return false;
    }
    'fail: {
        if !zip_parse_cd(z) {
            break 'fail;
        }
        if let Some(plan) = plan.as_mut() {
            kram_input_prefetch(&raw mut (*z).r#in, (*z).count);
            // The replay needs the directory again, so keep up to 64 MiB of
            // it, or less if memory is short. Beyond that every worker reads
            // its own part in 64 KiB steps. Longer spans then avoid reading
            // the same step many times.
            let size = ((*z).end - (*z).start) as u64;
            if size > kram_format_budget(128) / 2
                || !kram_input_hold(&raw mut (*z).r#in, (*z).start, (*z).end)
            {
                plan.max_entries = plan.max_entries.max(512);
            }
            // Small archives keep one entry per job, for an even load.
            plan.max_entries = plan.max_entries.min((*z).count / 64).max(1);
        }
        let mut paths = None;
        if !list.is_null() && (*z).count != 0 {
            (*list).entries =
                calloc((*z).count, size_of::<KramListEntry>()).cast::<KramListEntry>();
            if (*list).entries.is_null() {
                break 'fail;
            }
            // Each record spends at least 46 bytes on its fixed fields.
            // Use the remainder plus one terminator per name as a bound.
            // Fall back to exact allocations for long comments and extras.
            let space = (*z).end - (*z).start - 45 * (*z).count;
            if space <= 128 * (*z).count {
                (*list).paths = calloc(space, 1).cast();
                if !(*list).paths.is_null() {
                    paths = Some(core::slice::from_raw_parts_mut((*list).paths, space));
                }
            }
        }
        let mut pos: usize = (*z).start;
        {
            let mut i: usize = 0;
            while i < (*z).count {
                let mut e: ZipEntry = unsafe { core::mem::zeroed() };
                let record = pos;
                if !zip_next(
                    z,
                    &raw mut pos,
                    &raw mut e,
                    !list.is_null() || !r#match.is_null() && (*r#match).name.is_null(),
                    paths.as_mut(),
                ) {
                    break 'fail;
                }
                if let Some(plan) = plan.as_mut() {
                    if !plan.add(record, pos, (*z).start, &e) {
                        break 'fail;
                    }
                }
                if !e.is_dir {
                    if e.uncomp_size > u64::MAX - (*z).total_raw {
                        if paths.is_none() {
                            free(e.name.cast::<c_void>());
                        }
                        break 'fail;
                    }
                    (*z).total_raw += e.uncomp_size;
                    (*z).files += 1usize;
                }
                if !list.is_null() {
                    let item: *mut KramListEntry = (*list).entries.wrapping_add({
                        let before = (*list).n_entries;
                        (*list).n_entries += 1;
                        before
                    });
                    (*item).path = e.name;
                    (*item).raw_size = e.uncomp_size;
                    (*item).packed_size = e.comp_size;
                    (*item).checksum = e.crc32;
                    (*item).is_dir = e.is_dir;
                    (*item).offset = e.lfh_offset;
                    (*item).how = u32::from(e.method) | u32::from(e.flags) << 16;
                    // The longest label is "Deflate". No formatting is needed.
                    strcpy((*item).method.as_mut_ptr(), zip_method_name(e.method));
                } else if !r#match.is_null()
                    && !e.name.is_null()
                    && !e.is_dir
                    && _stricmp(e.name, wanted) == 0
                {
                    *r#match = e;
                } else {
                    free(e.name.cast::<c_void>());
                }
                i += 1usize;
            }
        }
        if pos != (*z).end {
            break 'fail;
        }
        return true;
    }
    if !kram_input_report(&raw const (*z).r#in, cstr!("ZIP"), path) {
        fprintf!(
            error_stream(),
            cstr!("Error: invalid ZIP archive: %s\n"),
            path
        );
    }
    if !list.is_null() {
        kram_arc_listing_free(list);
    }
    if !r#match.is_null() {
        free((*r#match).name as *mut c_void);
    }
    kram_input_close(&raw mut (*z).r#in);
    false
}

// A descriptor can follow the payload, so always locate the compressed
// bytes using the central sizes and the local name and extra lengths.
unsafe fn zip_payload(z: *mut ZipReader, e: *mut ZipEntry, offset: *mut usize) -> bool {
    let mut h: [u8; 30] = [0; 30];
    if (*e).lfh_offset > (*z).start as u64
        || ((*z).start as u64 - (*e).lfh_offset) < size_of::<[u8; 30]>() as u64
        || !kram_input_read(
            &raw mut (*z).r#in,
            (*e).lfh_offset as usize,
            h.as_mut_ptr() as *mut c_void,
            size_of::<[u8; 30]>(),
        )
        || rd_u32le(h.as_mut_ptr()) != 67324752u32
        || rd_u16le((h.as_mut_ptr()).wrapping_add(8)) as i32 != (*e).method as i32
    {
        return false;
    }
    let flags: u16 = (rd_u16le((h.as_mut_ptr()).wrapping_add(6)) as i32 | (*e).flags as i32) as u16;
    if flags as i32 & 1 != 0 {
        fprintf!(
            error_stream(),
            cstr!("Error: encrypted ZIP entry unsupported: %s\n"),
            (*e).name
        );
        return false;
    }
    if (*e).method == 0 {
        if (*e).comp_size != (*e).uncomp_size {
            return false;
        }
    } else if (*e).method as i32 != 8 {
        fprintf!(
            error_stream(),
            cstr!("Error: unsupported ZIP compression method %u on %s\n"),
            (*e).method as i32,
            (*e).name
        );
        return false;
    }
    if flags as i32 & 8 == 0 {
        let comp: u32 = rd_u32le((h.as_mut_ptr()).wrapping_add(18));
        let raw: u32 = rd_u32le((h.as_mut_ptr()).wrapping_add(22));
        if rd_u32le((h.as_mut_ptr()).wrapping_add(14)) != (*e).crc32
            || comp != u32::MAX && comp as u64 != (*e).comp_size
            || raw != u32::MAX && raw as u64 != (*e).uncomp_size
        {
            return false;
        }
    }
    let pos: usize = ((*e).lfh_offset as usize as u64 + size_of::<[u8; 30]>() as u64) as usize;
    let skip: usize = (rd_u16le((h.as_mut_ptr()).wrapping_add(26)) as i32
        + rd_u16le((h.as_mut_ptr()).wrapping_add(28)) as i32) as usize;
    if skip > (*z).start - pos || (*e).comp_size > ((*z).start - pos - skip) as u64 {
        return false;
    }
    *offset = pos + skip;
    true
}

// One streaming path for verify, extraction and preview. The output count
// is 64-bit even when zlib's total_out wraps at 4 GiB on Windows.
pub(crate) unsafe fn zip_stream(
    z: *mut ZipReader,
    e: *mut ZipEntry,
    mut pos: usize,
    file: *mut _iobuf,
    preview: *mut KramBuf,
) -> bool {
    // Never allocate more than two 64 KiB buffers, even for ZIP64.
    // Small entries need just their actual sizes. Stored entries share
    // their input with the checksum and file writer.
    let deflated = (*e).method == 8;
    let mut left = (*e).comp_size as usize;
    // Runs of a big file are read side by side. Bigger reads keep a hard
    // disk from jumping between them all the time.
    let in_size = left.clamp(1, if (*e).name.is_null() { 1 << 20 } else { 65536 });
    let out_size = if deflated {
        (*e).uncomp_size.clamp(1, 65536) as usize
    } else {
        0
    };
    let mut scratch = alloc::vec::Vec::<u8>::new();
    if scratch.try_reserve_exact(in_size + out_size).is_err() {
        return false;
    }
    // The reader and zlib initialize disjoint ranges in spare capacity.
    // Consume only the number of initialized bytes reported by each.
    let input = scratch.as_mut_ptr();
    let output = input.add(in_size);
    let mut produced: u64 = 0;
    let mut crc: u32 = 0;

    let mut zs: z_stream_s = unsafe { core::mem::zeroed() };
    if deflated
        && inflateInit2_(
            &raw mut zs,
            -15,
            cstr!("1.4"),
            size_of::<z_stream_s>() as i32,
        ) != 0
    {
        return false;
    }
    let mut ok: bool = false;
    'cycle1: loop {
        if zs.avail_in == 0 && left != 0 {
            let n = left.min(in_size);
            if !kram_input_read(&raw mut (*z).r#in, pos, input as *mut c_void, n) {
                break 'cycle1;
            }
            pos += n;
            left -= n;
            zs.next_in = input;
            zs.avail_in = n as u32;
        }
        let mut bytes: *mut u8 = input;
        let mut n: usize = zs.avail_in as usize;
        let mut done: bool = left == 0;
        if deflated {
            zs.next_out = output;
            zs.avail_out = out_size as u32;
            let ret: i32 = inflate(&raw mut zs, 0);
            if ret != 0 && ret != 1 {
                break 'cycle1;
            }
            done = ret == 1;
            if (*e).goes_on {
                if done {
                    break 'cycle1;
                }
                // The next run can start here only if this one used all its
                // bytes and stopped between two blocks, on a whole byte.
                done = left == 0 && zs.avail_in == 0 && zs.data_type == 128;
            }
            bytes = output;
            n = out_size - zs.avail_out as usize;
        } else {
            zs.avail_in = 0u32;
        }
        if n > ((*e).uncomp_size - produced) as usize {
            break 'cycle1;
        }
        if n != 0 {
            crc = kram_crc32_update(crc, bytes, n);
            if !file.is_null() && fwrite(bytes.cast::<c_void>(), 1usize, n, file) != n {
                break 'cycle1;
            }
            if !preview.is_null() {
                buf_append(preview, bytes.cast::<c_void>(), n);
            }
            produced += n as u64;
        }
        if done {
            ok = left == 0 && zs.avail_in == 0 && produced == (*e).uncomp_size;
            break 'cycle1;
        }
    }
    if deflated {
        inflateEnd(&raw mut zs);
    }
    if (*e).name.is_null() {
        // Only a run. If something is wrong with it, the whole entry is
        // decoded as well, and that decides and tells the user.
        return ok && crc == (*e).crc32;
    }
    if !file.is_null() && ferror(file) != 0 {
        // Nothing is wrong with the archive.
        return false;
    }
    if !ok {
        fprintf!(
            error_stream(),
            cstr!("Error: ZIP data or size mismatch on %s\n"),
            (*e).name
        );
    } else if crc != (*e).crc32 {
        fprintf!(
            error_stream(),
            cstr!("Error: ZIP CRC32 mismatch on %s (got %08X, exp %08X)\n"),
            (*e).name,
            crc,
            (*e).crc32
        );
        ok = false;
    }
    ok
}

unsafe fn zip_unpack_entry(
    z: *mut ZipReader,
    e: *mut ZipEntry,
    dir: *mut i8,
    runs: &[ZipRun],
) -> bool {
    let mut pos: usize = 0;
    if dir.is_null() {
        return (*e).is_dir
            || zip_payload(z, e, &raw mut pos)
                && (zip_runs_prove(runs, &*e, pos)
                    || zip_stream(z, e, pos, ptr::null_mut(), ptr::null_mut()));
    }
    let mut dst: [i8; 4096] = [0; 4096];
    if !kram_safe_out_path(
        dir,
        (*e).name,
        dst.as_mut_ptr(),
        size_of::<[i8; 4096]>(),
    ) {
        return false;
    }
    if (*e).is_dir {
        return make_entry_folder(dir, dst.as_mut_ptr());
    }
    if !zip_payload(z, e, &raw mut pos) {
        return false;
    }
    #[cfg(windows)]
    if (*e).uncomp_size <= small_entry_limit(dir) {
        let mut data = Vec::new();
        if data.try_reserve_exact((*e).uncomp_size as usize).is_ok() {
            let mut buffer = KramBuf::from_vec(data);
            let ok = zip_stream(z, e, pos, ptr::null_mut(), &mut buffer)
                && write_verified(dir, dst.as_mut_ptr(), buffer.bytes());
            buf_free(&mut buffer);
            return ok;
        }
    }
    let mut file: KramOutput = unsafe { core::mem::zeroed() };
    if !kram_output_open(&raw mut file, dst.as_mut_ptr()) {
        return false;
    }
    if !zip_stream(z, e, pos, file.fp, ptr::null_mut()) {
        kram_output_abort(&raw mut file);
        return false;
    }
    kram_output_finish(&raw mut file, 0usize, 0u64)
}

// Only for the check after packing. See fmt_zip_big.rs.
#[derive(Clone, Copy)]
pub(crate) struct ZipRuns {
    pub(crate) reader: *mut ZipReader,
    pub(crate) runs: *mut ZipRun,
}

struct ZipReadJob<'a> {
    reader: *mut ZipReader,
    dir: *mut i8,
    spans: &'a [ZipSpan],
    runs: &'a [ZipRun],
    next: AtomicUsize,
    records_ok: AtomicUsize,
    files_ok: AtomicUsize,
    unread: AtomicBool,
}

impl ZipReadJob<'_> {
    // Neighbours tend to share a folder, and writers wait for each other
    // there. Take turns between folders, but only among nearby spans, so
    // that a hard disk does not have to seek across the whole archive.
    fn claim(&self) -> Option<&ZipSpan> {
        const NEARBY: usize = 128;
        let i = self.next.fetch_add(1, Relaxed);
        if self.dir.is_null() || i >= self.spans.len() {
            return self.spans.get(i);
        }
        let first = i - i % NEARBY;
        let count = NEARBY.min(self.spans.len() - first);
        self.spans.get(first + spread_index(i - first, count))
    }
}

// Workers share the open file and the directory. Neither changes until all
// workers have joined. Each one moves its own window over the entries.
unsafe extern "C" fn zip_unpack_worker(_: usize, arg: *mut c_void) {
    let job = &*arg.cast::<ZipReadJob>();
    let shared = &raw mut (*job.reader).r#in;
    let mut central = *job.reader;
    let mut local = *job.reader;
    let mut records = ptr::null_mut();
    if (*shared).first > central.start || (*shared).end < central.end {
        records = malloc(KRAM_HEADER_WINDOW as usize);
        if records.is_null() {
            return;
        }
        central.r#in.cache = records.cast();
        central.r#in.first = 0;
        central.r#in.end = 0;
    }
    // Without a window, or if its read fails, entries are read one by one.
    let whole = (*shared).first == 0 && (*shared).end == (*shared).len;
    let window = if whole {
        ptr::null_mut()
    } else {
        malloc(ZIP_WINDOW)
    };
    // Room for the longest name a record can hold.
    let mut name: [i8; 65536] = [0; 65536];
    let mut records_ok = 0;
    let mut files_ok = 0;
    while let Some(s) = job.claim() {
        let mut pos = s.record;
        let mut ready = window.is_null();
        let mut unread = false;
        local.r#in = *shared;
        for _ in 0..s.count {
            let mut e: ZipEntry = core::mem::zeroed();
            let record = pos;
            let mut space = &mut name[..];
            if !zip_next(&mut central, &mut pos, &mut e, true, Some(&mut space)) {
                // The record was valid before, so its second read failed.
                job.unread.store(true, Relaxed);
                break;
            }
            // Folders have no data to read. The runs of a big entry are done.
            let done = !job.runs.is_empty() && e.comp_size > ZIP_WINDOW as u64;
            if !ready && !e.is_dir && !done {
                ready = true;
                if kram_input_read(shared, s.start, window, s.size as usize) {
                    local.r#in.cache = window.cast();
                    local.r#in.first = s.start;
                    local.r#in.end = s.start + s.size as usize;
                } else {
                    unread = true;
                }
            }
            if zip_unpack_entry(&mut local, &mut e, job.dir, job.runs) {
                records_ok += pos - record;
                files_ok += usize::from(!e.is_dir);
            } else if unread {
                job.unread.store(true, Relaxed);
            }
        }
    }
    free(window);
    free(records);
    job.records_ok.fetch_add(records_ok, Relaxed);
    job.files_ok.fetch_add(files_ok, Relaxed);
}

// One team serves the whole archive, however many entries it has.
unsafe fn zip_unpack_spans<'a>(
    reader: *mut ZipReader,
    dir: *mut i8,
    spans: &'a [ZipSpan],
    runs: &'a [ZipRun],
) -> ZipReadJob<'a> {
    let mut job = ZipReadJob {
        reader,
        dir,
        spans,
        runs,
        next: AtomicUsize::new(0),
        records_ok: AtomicUsize::new(0),
        files_ok: AtomicUsize::new(0),
        unread: AtomicBool::new(false),
    };
    let workers = spans.len().min(ZIP_WORKERS);
    kram_parallel_for(
        workers,
        workers as i32,
        Some(zip_unpack_worker),
        (&raw mut job).cast(),
    );
    job
}

pub(crate) unsafe fn zip_arc_unpack(
    archive_path: *mut i8,
    output_dir_or_null: *mut i8,
    stats: *mut KramUnpackStats,
    quiet: bool,
) -> bool {
    zip_unpack_runs(archive_path, output_dir_or_null, stats, quiet, &mut [])
}

// Big entries that were just packed come with their runs. Those are decoded
// first, side by side, so that no entry has to wait for a single thread.
pub(crate) unsafe fn zip_unpack_runs(
    archive_path: *mut i8,
    output_dir_or_null: *mut i8,
    stats: *mut KramUnpackStats,
    quiet: bool,
    runs: &mut [ZipRun],
) -> bool {
    let t0: f64 = kram_now_sec();
    let mut z: ZipReader = unsafe { core::mem::zeroed() };
    // Only a conversion needs all names at once. Listing them here takes no
    // extra reads.
    let mut listing: KramArcListing = core::mem::zeroed();
    // Creating small files takes longer than reading them. Few entries per
    // span keep the writers in different folders.
    let mut plan = ZipReadPlan {
        spans: Vec::new(),
        max_entries: if output_dir_or_null.is_null() {
            4096
        } else {
            8
        },
        claimed: 0,
    };
    if !zip_open(
        &raw mut z,
        archive_path,
        if scratch_waiting(output_dir_or_null) {
            &raw mut listing
        } else {
            ptr::null_mut::<KramArcListing>()
        },
        ptr::null_mut::<i8>(),
        ptr::null_mut::<ZipEntry>(),
        Some(&mut plan),
    ) {
        return false;
    }
    let names_ok = scratch_names(
        output_dir_or_null,
        &mut (0..listing.n_entries).map(|i| {
            let e = &*listing.entries.add(i);
            (e.path, e.is_dir)
        }),
    );
    kram_arc_listing_free(&raw mut listing);
    if !names_ok {
        kram_input_close(&raw mut z.r#in);
        return false;
    }
    if !runs.is_empty() {
        kram_input_prefetch(&raw mut z.r#in, runs.len());
        let mut ctx = ZipRuns {
            reader: &raw mut z,
            runs: runs.as_mut_ptr(),
        };
        parallel_entries(runs.len(), 32, false, par_zip_run, (&raw mut ctx).cast());
    }
    // Verification does not create paths. Start the largest spans first so
    // that one near the end cannot keep the other workers waiting.
    if output_dir_or_null.is_null() {
        heavy_first(&mut plan.spans, ZIP_WORKERS, |s| s.raw as usize);
    }
    let job = zip_unpack_spans(&raw mut z, output_dir_or_null, &plan.spans, runs);
    let files_ok = job.files_ok.into_inner();
    // Counted in bytes, this also proves the replay covered the directory.
    let all_ok = job.records_ok.into_inner() == z.end - z.start;
    if !all_ok
        && !kram_input_report(&raw const z.r#in, cstr!("ZIP"), archive_path)
        && job.unread.into_inner()
    {
        fprintf!(
            error_stream(),
            cstr!("Error: cannot read ZIP archive: %s\n"),
            archive_path
        );
    }
    kram_input_close(&raw mut z.r#in);
    let elapsed: f64 = kram_now_sec() - t0;
    if !stats.is_null() {
        (*stats).file_count = z.files;
        (*stats).verified_ok = files_ok;
        (*stats).total_raw_bytes = z.total_raw;
        (*stats).elapsed_sec = elapsed;
    }
    if !quiet {
        let mb: f64 = z.total_raw as f64 / 1048576.0f64;
        printf!(
            cstr!("%s ZIP %zu/%zu files (%.2f MB) in %.2fs (%.1f MB/s)\n"),
            if !output_dir_or_null.is_null() {
                cstr!("Unpacked")
            } else {
                cstr!("Verified")
            },
            files_ok,
            z.files,
            mb,
            elapsed,
            if elapsed > 0.0f64 {
                mb / elapsed
            } else {
                0.0f64
            }
        );
    }
    all_ok && files_ok == z.files
}

pub(crate) unsafe fn zip_arc_info(archive_path: *mut i8) -> bool {
    let mut z: ZipReader = unsafe { core::mem::zeroed() };
    if !zip_open(
        &raw mut z,
        archive_path,
        ptr::null_mut::<KramArcListing>(),
        ptr::null_mut::<i8>(),
        ptr::null_mut::<ZipEntry>(),
        None,
    ) {
        return false;
    }
    printf!(
        cstr!("ZIP Archive: %s (%zu files, %.2f MB raw -> %.2f MB archive, %.2f%%)\n"),
        archive_path,
        z.files,
        z.total_raw as f64 / 1048576.0f64,
        z.r#in.len as f64 / 1048576.0f64,
        if z.total_raw != 0 {
            100.0f64 * z.r#in.len as f64 / z.total_raw as f64
        } else {
            0.0f64
        }
    );
    printf!(
        cstr!("  %-8s %12s %12s %8s %8s  %s\n"),
        cstr!("Method"),
        cstr!("Raw Bytes"),
        cstr!("Comp Bytes"),
        cstr!("Ratio"),
        cstr!("CRC32"),
        cstr!("Name")
    );
    let mut pos: usize = z.start;
    {
        let mut i: usize = 0;
        while i < z.count {
            let mut e: ZipEntry = unsafe { core::mem::zeroed() };
            if !zip_next(&raw mut z, &raw mut pos, &raw mut e, true, None) {
                kram_input_close(&raw mut z.r#in);
                return false;
            }
            if !e.is_dir {
                printf!(
                    cstr!("  %-8s %12llu %12llu %7.2f%% %08X  %s\n"),
                    zip_method_name(e.method),
                    e.uncomp_size,
                    e.comp_size,
                    if e.uncomp_size != 0 {
                        100.0f64 * e.comp_size as f64 / e.uncomp_size as f64
                    } else {
                        0.0f64
                    },
                    e.crc32,
                    e.name
                );
            }
            free(e.name.cast::<c_void>());
            i += 1usize;
        }
    }
    kram_input_close(&raw mut z.r#in);
    pos == z.end
}

pub(crate) unsafe fn zip_arc_list(archive_path: *mut i8, out: *mut KramArcListing) -> bool {
    memset(out.cast::<c_void>(), 0, size_of::<KramArcListing>());
    let mut z: ZipReader = unsafe { core::mem::zeroed() };
    if !zip_open(
        &raw mut z,
        archive_path,
        out,
        ptr::null_mut::<i8>(),
        ptr::null_mut::<ZipEntry>(),
        None,
    ) {
        return false;
    }
    (*out).fmt = ARC_FMT_ZIP;
    snprintf!(
        &raw mut (*out).format_detail as *mut i8,
        size_of::<[i8; 32]>(),
        cstr!("ZIP/ZIP64")
    );
    (*out).archive_bytes = z.r#in.len as u64;
    (*out).total_raw_bytes = z.total_raw;
    (*out).data_end = z.start as u64;
    kram_input_close(&raw mut z.r#in);
    true
}

// Unpack one entry of up to 256 MiB into memory.
unsafe fn zip_read_entry(z: *mut ZipReader, e: *mut ZipEntry, out: *mut KramBuf) -> bool {
    let mut pos: usize = 0;
    let mut ok: bool = (*e).uncomp_size <= (256u32 * 1024u32 * 1024u32) as u64
        && zip_payload(z, e, &raw mut pos);
    if ok && (*e).uncomp_size != 0 {
        (*out).data = malloc((*e).uncomp_size as usize).cast::<u8>();
        if !(*out).data.is_null() {
            (*out).cap = (*e).uncomp_size as usize;
        } else {
            ok = false;
        }
    }
    if ok {
        ok = zip_stream(z, e, pos, ptr::null_mut::<_iobuf>(), out);
    }
    if !ok {
        buf_free(out);
    }
    ok
}

// The listing has all the fields of the central directory. The local header
// is read and compared as usual, in one request with a small payload.
pub(crate) unsafe fn zip_read_listed(
    input: *mut KramInput,
    at: &KramPreviewAt,
    out: *mut KramBuf,
) -> bool {
    let item = &at.entry;
    let mut z = ZipReader {
        r#in: *input,
        start: at.data_end as usize,
        ..core::mem::zeroed()
    };
    let mut e = ZipEntry {
        name: item.path,
        method: item.how as u16,
        flags: (item.how >> 16) as u16,
        crc32: item.checksum,
        comp_size: item.packed_size,
        uncomp_size: item.raw_size,
        lfh_offset: item.offset,
        ..core::mem::zeroed()
    };
    !kram_input_view(&raw mut z.r#in, e.lfh_offset as usize, 30).is_null()
        && zip_read_entry(&raw mut z, &raw mut e, out)
}

pub(crate) unsafe fn zip_arc_extract_one(
    archive_path: *mut i8,
    entry_path: *mut i8,
    out: *mut KramBuf,
) -> bool {
    buf_init(out);
    let mut z: ZipReader = unsafe { core::mem::zeroed() };
    let mut e: ZipEntry = unsafe { core::mem::zeroed() };
    if entry_path.is_null()
        || !zip_open(
            &raw mut z,
            archive_path,
            ptr::null_mut::<KramArcListing>(),
            entry_path,
            &raw mut e,
            None,
        )
    {
        return false;
    }
    let ok: bool = !e.name.is_null() && zip_read_entry(&raw mut z, &raw mut e, out);
    free(e.name.cast::<c_void>());
    kram_input_close(&raw mut z.r#in);
    ok
}

#[cfg(test)]
mod read_tests {
    use super::*;

    // Offset, packed size and raw size, with 60 bytes per record. Each record
    // must land in one span, in order, and each window inside the data area.
    fn plan(entries: &[(u64, u64, u64)], data_end: usize, max_entries: usize) -> Vec<ZipSpan> {
        let mut plan = ZipReadPlan {
            spans: Vec::new(),
            max_entries,
            claimed: 0,
        };
        for (i, &(lfh_offset, comp_size, uncomp_size)) in entries.iter().enumerate() {
            let e = ZipEntry {
                lfh_offset,
                comp_size,
                uncomp_size,
                ..unsafe { core::mem::zeroed() }
            };
            assert!(plan.add(i * 60, i * 60 + 60, data_end, &e));
        }
        let mut record = 0;
        for s in &plan.spans {
            assert_eq!(s.record, record);
            assert!((1..=max_entries).contains(&(s.count as usize)));
            assert!(s.size as usize <= ZIP_WINDOW && s.start + s.size as usize <= data_end);
            record += s.count as usize * 60;
        }
        assert_eq!(record, entries.len() * 60);
        // Whatever the directory claims, the windows never add up to more
        // than the archive itself and one small gap per entry.
        let bytes: usize = plan.spans.iter().map(|s| s.size as usize).sum();
        assert!(bytes <= data_end + entries.len() * 4300);
        plan.spans
    }

    #[test]
    fn neighbours_share_reads_and_other_layouts_stay_bounded() {
        let near: Vec<_> = (0..100_000).map(|i| (i * 350, 300, 900)).collect();
        assert!(plan(&near, 35_000_000, 4096).len() < 64);
        assert_eq!(plan(&near, 35_000_000, 8).len(), 12_500);
        // Highly compressed data must still spread over all workers.
        let dense: Vec<_> = (0..1000).map(|i| (i * 350, 300, 300_000)).collect();
        assert!(plan(&dense, 9_000_000, 4096).len() > 200);

        // A directory in another order than the data.
        let mixed: Vec<_> = (0..near.len()).map(|i| near[i * 7919 % near.len()]).collect();
        let spans = plan(&mixed, 35_000_000, 4096);
        assert!(spans.iter().all(|s| s.size < 5000));
        let apart: Vec<_> = (0..64).map(|i| (i << 20, 300, 300)).collect();
        assert_eq!(plan(&apart, 64 << 20, 4096).len(), 64);
        let large: Vec<_> = (0..9).map(|i| (i * 5_000_000, 4_999_000, 9_999_999)).collect();
        assert_eq!(plan(&large, 45_000_000, 4096).len(), 9);

        let claims: Vec<_> = (0..20_000).map(|i| (i * 7919 % (18 << 20), 1_000_000, 1)).collect();
        plan(&claims, 20 << 20, 4096);
        const MAX: u64 = u64::MAX;
        let wild = [(MAX, 5, 5), (0, MAX, MAX), (MAX, MAX, MAX), (7, 0, 0), (0, 1, MAX)];
        plan(&wild, 1000, 4096);
        plan(&wild, 0, 1);
    }

    #[test]
    fn writers_take_each_span_once_without_leaving_the_area() {
        for n in [1, 31, 127, 128, 129, 300, 1000] {
            let spans: Vec<_> = (0..n)
                .map(|record| ZipSpan {
                    record,
                    start: 0,
                    size: 0,
                    count: 1,
                    raw: 0,
                })
                .collect();
            let job = ZipReadJob {
                reader: ptr::null_mut(),
                dir: cstr!("out"),
                spans: &spans,
                runs: &[],
                next: AtomicUsize::new(0),
                records_ok: AtomicUsize::new(0),
                files_ok: AtomicUsize::new(0),
                unread: AtomicBool::new(false),
            };
            let mut order: Vec<_> = core::iter::from_fn(|| job.claim().map(|s| s.record)).collect();
            assert!(order.iter().enumerate().all(|(i, &s)| i / 128 == s / 128));
            order.sort_unstable();
            assert!(order.into_iter().eq(0..n));
        }
    }

    const FILES: usize = 1500;
    const TARGET: usize = 777;

    #[derive(Clone, Copy, Default)]
    struct Shape {
        gap: usize,
        local_extra: usize,
        descriptor: bool,
        zip64: bool,
        shuffle: usize,
        shared: usize,
    }

    // More than 8 MiB of stored entries, so that the archive is not read
    // whole. Also return where the data of one entry starts.
    fn archive(shape: Shape) -> (Vec<u8>, usize) {
        fn put16(out: &mut Vec<u8>, values: &[usize]) {
            for &v in values {
                out.extend_from_slice(&(v as u16).to_le_bytes());
            }
        }
        fn put32(out: &mut Vec<u8>, values: &[u32]) {
            for v in values {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut out = Vec::new();
        let mut records = Vec::new();
        let mut target = 0;
        for i in 0..FILES {
            let mut raw: Vec<u8> = (0..6000 + i % 97).map(|k| ((k * (i + 3)) >> 4) as u8).collect();
            let crc = unsafe { kram_crc32(raw.as_mut_ptr(), raw.len()) };
            let name = std::format!("dir{}/file{i}", i / 40);
            let size = raw.len() as u32;
            let flags = if shape.descriptor { 8 } else { 0 };
            out.resize(out.len() + i % 3 * shape.gap, 0xee);
            let offset = out.len();
            let mut extra = Vec::new();
            let mut fields = [crc, size, size];
            if shape.descriptor {
                fields = [0; 3];
            } else if shape.zip64 {
                fields = [crc, u32::MAX, u32::MAX];
                put16(&mut extra, &[1, 16]);
                put32(&mut extra, &[size, 0, size, 0]);
            }
            if shape.local_extra != 0 {
                put16(&mut extra, &[0x7777, shape.local_extra]);
                extra.resize(extra.len() + shape.local_extra, 0);
            }
            out.extend_from_slice(b"PK\x03\x04");
            put16(&mut out, &[45, flags, 0, 0, 0]);
            put32(&mut out, &fields);
            put16(&mut out, &[name.len(), extra.len()]);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&extra);
            if i == TARGET {
                target = out.len();
            }
            out.extend_from_slice(&raw);
            if shape.descriptor {
                out.extend_from_slice(b"PK\x07\x08");
                put32(&mut out, &[crc, size, size]);
            }

            extra.clear();
            let mut fields = [size, size, offset as u32];
            if shape.zip64 {
                fields = [u32::MAX; 3];
                put16(&mut extra, &[1, 24]);
                put32(&mut extra, &[size, 0, size, 0, offset as u32, 0]);
            }
            let mut record = b"PK\x01\x02".to_vec();
            put16(&mut record, &[45, 45, flags, 0, 0, 0]);
            put32(&mut record, &[crc, fields[0], fields[1]]);
            put16(&mut record, &[name.len(), extra.len(), 0, 0, 0]);
            put32(&mut record, &[0, fields[2]]);
            record.extend_from_slice(name.as_bytes());
            record.extend_from_slice(&extra);
            records.push(record);
        }
        assert!(out.len() > 8 << 20);
        let start = out.len();
        let step = shape.shuffle.max(1);
        for i in 0..FILES {
            for _ in 0..shape.shared + 1 {
                out.extend_from_slice(&records[i * step % FILES]);
            }
        }
        let size = out.len() - start;
        let count = FILES * (shape.shared + 1);
        out.extend_from_slice(b"PK\x05\x06");
        put16(&mut out, &[0, 0, count, count]);
        put32(&mut out, &[size as u32, start as u32]);
        put16(&mut out, &[0]);
        (out, target)
    }

    // Verify an archive after optionally dropping the directory from memory,
    // or cutting the file short behind the reader's back.
    fn verify(bytes: &[u8], held: bool, cut: Option<usize>) -> (usize, bool, bool) {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Relaxed);
        let name = std::format!("kram-zip-{}-{id}.tmp", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, bytes).unwrap();
        let text = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        let mut plan = ZipReadPlan {
            spans: Vec::new(),
            max_entries: 4096,
            claimed: 0,
        };
        let result = unsafe {
            let mut z: ZipReader = core::mem::zeroed();
            assert!(zip_open(
                &mut z,
                text.as_ptr().cast_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                Some(&mut plan),
            ));
            assert!(z.r#in.first <= z.start && z.r#in.end >= z.end);
            if !held {
                assert!(!kram_input_view(&mut z.r#in, 0, 1).is_null());
                assert!(z.r#in.end < z.start);
            }
            if let Some(len) = cut {
                let file = std::fs::OpenOptions::new().write(true).open(&path);
                file.unwrap().set_len(len as u64).unwrap();
            }
            let job = zip_unpack_spans(&mut z, ptr::null_mut(), &plan.spans, &[]);
            let all_ok = job.records_ok.into_inner() == z.end - z.start;
            kram_input_close(&mut z.r#in);
            (job.files_ok.into_inner(), all_ok, job.unread.into_inner())
        };
        std::fs::remove_file(&path).unwrap();
        result
    }

    #[test]
    fn every_layout_checks_each_entry_and_blames_only_the_damaged_one() {
        let plain = Shape::default();
        for shape in [
            plain,
            Shape { gap: 9000, ..plain },
            Shape { local_extra: 7000, ..plain },
            Shape { descriptor: true, ..plain },
            Shape { zip64: true, ..plain },
            Shape { shuffle: 7, ..plain },
            Shape { shuffle: FILES - 1, ..plain },
            Shape { shared: 1, ..plain },
        ] {
            let (mut bytes, target) = archive(shape);
            let copies = shape.shared + 1;
            let count = FILES * copies;
            for held in [true, false] {
                assert_eq!(verify(&bytes, held, None), (count, true, false));
            }
            bytes[target + 3000] ^= 1;
            for held in [true, false] {
                assert_eq!(verify(&bytes, held, None), (count - copies, false, false));
            }
        }
    }

    // A window that cannot be read must cost only the entries behind the
    // fault, exactly as when every entry was read by itself.
    #[test]
    fn failed_window_still_checks_the_readable_entries() {
        let (bytes, target) = archive(Shape::default());
        let cut = Some(target + 10);
        assert_eq!(verify(&bytes, true, cut), (TARGET, false, true));
        // Without the directory in memory there is nothing left to check.
        assert_eq!(verify(&bytes, false, cut), (0, false, true));
        assert_eq!(verify(&bytes, true, Some(0)), (0, false, true));
    }
}
