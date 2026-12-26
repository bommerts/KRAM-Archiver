use crate::*;
const KRAM_MAX_FILES: u32 = 500000;
const ZIP_READ_BATCH: i32 = 1024;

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

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ZipUnpackCtx {
    pub(crate) reader: *mut ZipReader,
    pub(crate) dir: *mut i8,
    pub(crate) entries: [ZipEntry; 1024],
    pub(crate) ok: [bool; 1024],
    // Only for the check after packing. See fmt_zip_big.rs.
    pub(crate) runs: *mut ZipRun,
    pub(crate) run_count: usize,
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

unsafe extern "C" fn pipe_zip_compress(
    i: usize,
    slot: *mut c_void,
    held_bytes: *mut u64,
    arg: *mut c_void,
) -> bool {
    let ctx: *mut ZipPackCtx = arg.cast::<ZipPackCtx>();
    let w: *mut ZipPackWork = slot.cast::<ZipPackWork>();
    let i = match (&(*(*ctx).plan).jobs)[i] {
        ZipJob::File(index) => index as usize,
        ZipJob::Piece { big, piece } => return zip_piece(ctx, big, piece, w, held_bytes),
    };
    buf_init(&raw mut (*w).comp);
    let mut raw = KramBuf::EMPTY;
    if !read_input(&*(*(*ctx).list).items.add(i), &mut raw) {
        fprintf!(
            error_stream(),
            cstr!("Error compressing file for ZIP: %s\n"),
            (*(*(*ctx).list).items.wrapping_add(i)).full_path
        );
        buf_free(&raw mut raw);
        return false;
    }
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
    setvbuf(out_file.fp, ptr::null_mut::<i8>(), 0, 262144usize);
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
// their names, previews keep only the matching entry. Other callers can then
// replay the directory in bounded batches without retaining the whole index.
unsafe fn zip_open(
    z: *mut ZipReader,
    path: *mut i8,
    list: *mut KramArcListing,
    wanted: *mut i8,
    r#match: *mut ZipEntry,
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
                if !zip_next(
                    z,
                    &raw mut pos,
                    &raw mut e,
                    !list.is_null() || !r#match.is_null() && (*r#match).name.is_null(),
                    paths.as_mut(),
                ) {
                    break 'fail;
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

unsafe extern "C" fn par_zip_unpack(i: usize, arg: *mut c_void) {
    let ctx: *mut ZipUnpackCtx = arg.cast::<ZipUnpackCtx>();
    let e: *mut ZipEntry = (&raw mut (*ctx).entries as *mut ZipEntry).wrapping_add(i);
    let mut dst: [i8; 4096] = [0; 4096];
    let ok = (&raw mut (*ctx).ok).cast::<bool>().add(i);
    *ok = false;
    if !(*ctx).dir.is_null()
        && !kram_safe_out_path(
            (*ctx).dir,
            (*e).name,
            dst.as_mut_ptr(),
            size_of::<[i8; 4096]>(),
        )
    {
        return;
    }
    if (*e).is_dir {
        *ok = make_entry_folder((*ctx).dir, dst.as_mut_ptr());
        return;
    }
    let mut pos: usize = 0;
    if !zip_payload((*ctx).reader, e, &raw mut pos) {
        return;
    }
    let runs = core::slice::from_raw_parts((*ctx).runs, (*ctx).run_count);
    if zip_runs_prove(runs, &*e, pos) {
        *ok = true;
        return;
    }
    #[cfg(windows)]
    if !(*ctx).dir.is_null() && (*e).uncomp_size <= small_entry_limit((*ctx).dir) {
        let mut data = alloc::vec::Vec::new();
        if data.try_reserve_exact((*e).uncomp_size as usize).is_ok() {
            let mut buffer = KramBuf::from_vec(data);
            *ok = zip_stream((*ctx).reader, e, pos, ptr::null_mut(), &mut buffer)
                && write_verified((*ctx).dir, dst.as_mut_ptr(), buffer.bytes());
            buf_free(&mut buffer);
            return;
        }
    }
    let mut file: KramOutput = unsafe { core::mem::zeroed() };
    if !(*ctx).dir.is_null() && !kram_output_open(&raw mut file, dst.as_mut_ptr()) {
        return;
    }
    if !zip_stream((*ctx).reader, e, pos, file.fp, ptr::null_mut::<KramBuf>()) {
        if !(*ctx).dir.is_null() {
            kram_output_abort(&raw mut file);
        }
        return;
    }
    *ok = (*ctx).dir.is_null() || kram_output_finish(&raw mut file, 0usize, 0u64);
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
    kram_input_prefetch(&raw mut z.r#in, z.count.max(runs.len()));
    let mut ctx: ZipUnpackCtx = unsafe { core::mem::zeroed() };
    ctx.reader = &raw mut z;
    ctx.dir = output_dir_or_null;
    ctx.runs = runs.as_mut_ptr();
    ctx.run_count = runs.len();
    parallel_entries(ctx.run_count, 32, false, par_zip_run, (&raw mut ctx).cast());
    let mut pos: usize = z.start;
    let mut files_ok: usize = 0;
    let mut remaining: usize = z.count;
    let mut all_ok: bool = true;
    'finish: {
        // Workers use checked positional reads. Only this thread touches the
        // header cache, between batches when no file reads are active.
        while remaining != 0 {
            let mut n: usize = 0;
            let first: usize = pos;
            while n < remaining
                && n < ZIP_READ_BATCH as usize
                && pos - first < (1024u32 * 1024u32) as usize
            {
                if !zip_next(
                    &raw mut z,
                    &raw mut pos,
                    (&raw mut ctx.entries as *mut ZipEntry).wrapping_add(n),
                    true,
                    None,
                ) {
                    {
                        let mut i: usize = 0;
                        while i < n {
                            free(
                                (*(&raw mut ctx.entries as *mut ZipEntry).wrapping_add(i)).name
                                    as *mut c_void,
                            );
                            i += 1usize;
                        }
                    }
                    all_ok = false;
                    break 'finish;
                }
                n += 1usize;
            }
            // Verification does not create paths. Start the largest entries
            // first so a large file near the end cannot stall a whole batch.
            if output_dir_or_null.is_null() && n > 16 {
                let mut front = 0;
                for i in 0..n {
                    if ctx.entries[i].uncomp_size >= 512 * 1024 {
                        ctx.entries.swap(front, i);
                        front += 1;
                    }
                }
            }
            parallel_entries(
                n,
                16,
                !output_dir_or_null.is_null(),
                par_zip_unpack,
                ptr::from_mut(&mut ctx).cast(),
            );
            {
                let mut i: usize = 0;
                while i < n {
                    if !*(&raw mut ctx.ok as *mut bool).wrapping_add(i) {
                        all_ok = false;
                    } else if !(*(&raw mut ctx.entries as *mut ZipEntry).wrapping_add(i)).is_dir {
                        files_ok += 1usize;
                    }
                    free(
                        (*(&raw mut ctx.entries as *mut ZipEntry).wrapping_add(i)).name
                            as *mut c_void,
                    );
                    i += 1usize;
                }
            }
            remaining -= n;
        }
    }
    if !all_ok {
        kram_input_report(&raw const z.r#in, cstr!("ZIP"), archive_path);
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
    all_ok && pos == z.end && files_ok == z.files
}

pub(crate) unsafe fn zip_arc_info(archive_path: *mut i8) -> bool {
    let mut z: ZipReader = unsafe { core::mem::zeroed() };
    if !zip_open(
        &raw mut z,
        archive_path,
        ptr::null_mut::<KramArcListing>(),
        ptr::null_mut::<i8>(),
        ptr::null_mut::<ZipEntry>(),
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
        )
    {
        return false;
    }
    let ok: bool = !e.name.is_null() && zip_read_entry(&raw mut z, &raw mut e, out);
    free(e.name.cast::<c_void>());
    kram_input_close(&raw mut z.r#in);
    ok
}
