use crate::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Bfile {
    pub(crate) rel: *mut i8,
    pub(crate) full: *mut i8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Bflist {
    pub(crate) items: *mut Bfile,
    pub(crate) n: usize,
    pub(crate) cap: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct BenchRow {
    pub(crate) name: *mut i8,
    pub(crate) files: usize,
    pub(crate) raw_bytes: u64,
    pub(crate) zip_bytes: u64,
    pub(crate) zip_mbps: f64,
    pub(crate) zstd3_bytes: u64,
    pub(crate) zstd3_mbps: f64,
    pub(crate) zstd19_bytes: u64,
    pub(crate) zstd19_mbps: f64,
    pub(crate) lzma6_bytes: u64,
    pub(crate) lzma6_mbps: f64,
    pub(crate) lzma9_bytes: u64,
    pub(crate) lzma9_mbps: f64,
    pub(crate) lzma9_dec_mbps: f64,
    pub(crate) kram_bytes: [u64; 4],
    pub(crate) kram_mbps: [f64; 4],
    pub(crate) kram_dec_mbps: [f64; 4],
    pub(crate) kram_ran: [bool; 4],
    pub(crate) kram_ok: [bool; 4],
}

#[cfg(windows)]
unsafe fn bwalk(root: *mut i8, pre: *mut i8, fl: *mut Bflist) {
    let mut pat: [i8; 520] = [0; 520];
    if *pre != 0 {
        snprintf!(
            &raw mut pat as *mut i8,
            size_of::<[i8; 520]>(),
            cstr!("%s\\%s\\*"),
            root,
            pre
        );
    } else {
        snprintf!(
            &raw mut pat as *mut i8,
            size_of::<[i8; 520]>(),
            cstr!("%s\\*"),
            root
        );
    }
    let mut fd: _WIN32_FIND_DATAA = unsafe { core::mem::zeroed() };
    let h: *mut c_void = FindFirstFileA(pat.as_mut_ptr(), &raw mut fd);
    if h == -1isize as *mut c_void {
        return;
    }
    loop {
        'step1: {
            if strcmp(&raw mut fd.cFileName as *mut i8, cstr!(".")) == 0
                || strcmp(&raw mut fd.cFileName as *mut i8, cstr!("..")) == 0
            {
                break 'step1;
            }
            let mut full: [i8; 520] = [0; 520];
            let mut npre: [i8; 520] = [0; 520];
            if *pre != 0 {
                snprintf!(
                    &raw mut full as *mut i8,
                    size_of::<[i8; 520]>(),
                    cstr!("%s\\%s\\%s"),
                    root,
                    pre,
                    &raw mut fd.cFileName as *mut i8
                );
                snprintf!(
                    &raw mut npre as *mut i8,
                    size_of::<[i8; 520]>(),
                    cstr!("%s\\%s"),
                    pre,
                    &raw mut fd.cFileName as *mut i8
                );
            } else {
                snprintf!(
                    &raw mut full as *mut i8,
                    size_of::<[i8; 520]>(),
                    cstr!("%s\\%s"),
                    root,
                    &raw mut fd.cFileName as *mut i8
                );
                snprintf!(
                    &raw mut npre as *mut i8,
                    size_of::<[i8; 520]>(),
                    cstr!("%s"),
                    &raw mut fd.cFileName as *mut i8
                );
            }
            if fd.dwFileAttributes & 16u32 != 0 {
                bwalk(root, npre.as_mut_ptr(), fl);
            } else {
                if (*fl).n == (*fl).cap {
                    (*fl).cap = if (*fl).cap != 0 {
                        (*fl).cap * 2usize
                    } else {
                        64usize
                    };
                    (*fl).items = realloc(
                        (*fl).items as *mut c_void,
                        ((*fl).cap as u64 * size_of::<Bfile>() as u64) as usize,
                    )
                    .cast::<Bfile>();
                }
                (*(*fl).items.wrapping_add((*fl).n)).rel = _strdup(npre.as_mut_ptr());
                (*(*fl).items.wrapping_add((*fl).n)).full = _strdup(full.as_mut_ptr());
                (*fl).n += 1usize;
            }
        }
        if FindNextFileA(h, &raw mut fd) == 0 {
            break;
        }
    }
    FindClose(h);
}

#[cfg(target_os = "linux")]
unsafe fn bwalk(root: *mut i8, pre: *mut i8, fl: *mut Bflist) {
    let mut dirp: [i8; 2048] = [0; 2048];
    if *pre != 0 {
        snprintf!(
            &raw mut dirp as *mut i8,
            size_of::<[i8; 2048]>(),
            cstr!("%s/%s"),
            root,
            pre
        );
    } else {
        snprintf!(
            &raw mut dirp as *mut i8,
            size_of::<[i8; 2048]>(),
            cstr!("%s"),
            root
        );
    }
    let d: *mut c_void = opendir(dirp.as_mut_ptr());
    if d.is_null() {
        return;
    }
    let mut ent: *mut dirent = ptr::null_mut::<dirent>();
    'cycle1: while !({
        ent = readdir(d);
        ent
    })
    .is_null()
    {
        if strcmp(&raw mut (*ent).d_name as *mut i8, cstr!(".")) == 0
            || strcmp(&raw mut (*ent).d_name as *mut i8, cstr!("..")) == 0
        {
            continue 'cycle1;
        }
        let mut full: [i8; 2048] = [0; 2048];
        let mut npre: [i8; 2048] = [0; 2048];
        snprintf!(
            &raw mut full as *mut i8,
            size_of::<[i8; 2048]>(),
            cstr!("%s/%s"),
            &raw mut dirp as *mut i8,
            &raw mut (*ent).d_name as *mut i8
        );
        if *pre != 0 {
            snprintf!(
                &raw mut npre as *mut i8,
                size_of::<[i8; 2048]>(),
                cstr!("%s/%s"),
                pre,
                &raw mut (*ent).d_name as *mut i8
            );
        } else {
            snprintf!(
                &raw mut npre as *mut i8,
                size_of::<[i8; 2048]>(),
                cstr!("%s"),
                &raw mut (*ent).d_name as *mut i8
            );
        }
        let mut st: stat = unsafe { core::mem::zeroed() };
        if stat(full.as_mut_ptr(), &raw mut st) != 0 {
            continue 'cycle1;
        }
        if st.st_mode & 61440u32 == 16384u32 {
            bwalk(root, npre.as_mut_ptr(), fl);
        } else if st.st_mode & 61440u32 == 32768u32 {
            if (*fl).n == (*fl).cap {
                (*fl).cap = if (*fl).cap != 0 {
                    (*fl).cap * 2usize
                } else {
                    64usize
                };
                (*fl).items = realloc(
                    (*fl).items as *mut c_void,
                    ((*fl).cap as u64 * size_of::<Bfile>() as u64) as usize,
                )
                .cast::<Bfile>();
            }
            (*(*fl).items.wrapping_add((*fl).n)).rel = _strdup(npre.as_mut_ptr());
            (*(*fl).items.wrapping_add((*fl).n)).full = _strdup(full.as_mut_ptr());
            (*fl).n += 1usize;
        }
    }
    closedir(d);
}

unsafe extern "C" fn cmp_bfile(a: *mut c_void, b: *mut c_void) -> i32 {
    strcmp((*a.cast::<Bfile>()).rel, (*b.cast::<Bfile>()).rel)
}

// Pack directory/file into solid tar-like byte stream for fair Zstd/LZMA2 baseline comparison
unsafe fn load_solid_tar(
    path: *mut i8,
    tar_out: *mut KramBuf,
    out_files: *mut usize,
    out_raw_sum: *mut u64,
    out_zip_bytes: *mut u64,
    out_zip_sec: *mut f64,
) -> bool {
    let mut is_dir: bool = false;
    #[cfg(windows)]
    {
        let attr: u32 = GetFileAttributesA(path);
        if attr == u32::MAX {
            return false;
        }
        is_dir = attr & 16u32 != 0u32;
    }
    #[cfg(target_os = "linux")]
    {
        let mut st: stat = unsafe { core::mem::zeroed() };
        if stat(path, &raw mut st) != 0 {
            return false;
        }
        is_dir = st.st_mode & 61440u32 == 16384u32;
    }
    let mut fl: Bflist = unsafe { core::mem::zeroed() };
    if is_dir {
        bwalk(path, cstr!(""), &raw mut fl);
        qsort(
            fl.items.cast::<c_void>(),
            fl.n,
            size_of::<Bfile>(),
            Some(cmp_bfile),
        );
    } else {
        fl.items = malloc(size_of::<Bfile>()).cast::<Bfile>();
        (*fl.items).rel = _strdup(kram_get_basename(path));
        (*fl.items).full = _strdup(path);
        fl.n = 1usize;
    }
    let mut raw_sum: u64 = 0;
    let mut zip_sum: u64 = 22;
    // EOCD
    let t_zip: f64 = kram_now_sec();
    buf_init(tar_out);
    {
        let mut i: usize = 0;
        while i < fl.n {
            'step1: {
                let mut f: KramBuf = unsafe { core::mem::zeroed() };
                buf_init(&raw mut f);
                if !kram_read_file((*fl.items.wrapping_add(i)).full, &raw mut f) {
                    buf_free(&raw mut f);
                    break 'step1;
                }
                raw_sum += f.len as u64;
                // Compact tar-like framing (path + size + bytes)
                let plen: usize = strlen((*fl.items.wrapping_add(i)).rel);
                buf_write_uvarint(tar_out, plen as u64);
                buf_append(
                    tar_out,
                    (*fl.items.wrapping_add(i)).rel as *mut c_void,
                    plen,
                );
                buf_write_uvarint(tar_out, f.len as u64);
                buf_append(tar_out, f.data.cast::<c_void>(), f.len);
                // Compute real Deflate-6 per-file ZIP size (standard .zip framing!)
                let bound: u32 = compressBound(f.len as _) as u32;
                let zout: *mut u8 = malloc((bound + 64u32) as usize).cast::<u8>();
                let mut zs: z_stream_s = unsafe { core::mem::zeroed() };
                memset(&raw mut zs as *mut c_void, 0, size_of::<z_stream_s>());
                deflateInit2_(
                    &raw mut zs,
                    6,
                    8,
                    -15,
                    8,
                    0,
                    cstr!("1.4"),
                    size_of::<z_stream_s>() as i32,
                );
                zs.next_in = f.data;
                zs.avail_in = f.len as u32;
                zs.next_out = zout;
                zs.avail_out = bound;
                deflate(&raw mut zs, 4);
                let clen: usize = zs.total_out as usize;
                deflateEnd(&raw mut zs);
                free(zout.cast::<c_void>());
                zip_sum +=
                    (30usize + plen + (if clen < f.len { clen } else { f.len }) + 46usize + plen)
                        as u64;
                buf_free(&raw mut f);
                free((*fl.items.wrapping_add(i)).rel as *mut c_void);
                free((*fl.items.wrapping_add(i)).full as *mut c_void);
            }
            i += 1usize;
        }
    }
    *out_zip_sec = kram_now_sec() - t_zip;
    free(fl.items.cast::<c_void>());
    *out_files = fl.n;
    *out_raw_sum = raw_sum;
    *out_zip_bytes = zip_sum;
    true
}

unsafe fn bench_one(
    label: *mut i8,
    target_path: *mut i8,
    run_modes: *mut bool,
    nopts: *mut KramNeuralOpts,
    row: *mut BenchRow,
) {
    memset(row.cast::<c_void>(), 0, size_of::<BenchRow>());
    (*row).name = label;
    let mut tar: KramBuf = unsafe { core::mem::zeroed() };
    let mut zip_sec: f64 = 0.0;
    if !load_solid_tar(
        target_path,
        &raw mut tar,
        &raw mut (*row).files,
        &raw mut (*row).raw_bytes,
        &raw mut (*row).zip_bytes,
        &raw mut zip_sec,
    ) {
        fprintf!(
            error_stream(),
            cstr!("Skipping missing target: %s\n"),
            target_path
        );
        return;
    }
    let raw_mb: f64 = (*row).raw_bytes as f64 / 1048576.0f64;
    (*row).zip_mbps = if zip_sec > 0.0f64 {
        raw_mb / zip_sec
    } else {
        0.0f64
    };
    // Zstd-3
    {
        let mut c: KramBuf = unsafe { core::mem::zeroed() };
        buf_init(&raw mut c);
        let t0: f64 = kram_now_sec();
        zstd_compress_buf(tar.data, tar.len, 3, false, &raw mut c);
        let dt: f64 = kram_now_sec() - t0;
        (*row).zstd3_bytes = c.len as u64;
        (*row).zstd3_mbps = if dt > 0.0f64 { raw_mb / dt } else { 0.0f64 };
        buf_free(&raw mut c);
    }
    // Zstd-19 (with LDM)
    {
        let mut c: KramBuf = unsafe { core::mem::zeroed() };
        buf_init(&raw mut c);
        let t0: f64 = kram_now_sec();
        zstd_compress_buf(tar.data, tar.len, 19, true, &raw mut c);
        let dt: f64 = kram_now_sec() - t0;
        (*row).zstd19_bytes = c.len as u64;
        (*row).zstd19_mbps = if dt > 0.0f64 { raw_mb / dt } else { 0.0f64 };
        buf_free(&raw mut c);
    }
    // LZMA2-6
    {
        let mut c: KramBuf = unsafe { core::mem::zeroed() };
        buf_init(&raw mut c);
        let t0: f64 = kram_now_sec();
        lzma2_compress_buf(tar.data, tar.len, 6, &raw mut c);
        let dt: f64 = kram_now_sec() - t0;
        (*row).lzma6_bytes = c.len as u64;
        (*row).lzma6_mbps = if dt > 0.0f64 { raw_mb / dt } else { 0.0f64 };
        buf_free(&raw mut c);
    }
    // LZMA2-9 (+ decode speed!)
    {
        let mut c: KramBuf = unsafe { core::mem::zeroed() };
        let mut d: KramBuf = unsafe { core::mem::zeroed() };
        buf_init(&raw mut c);
        buf_init(&raw mut d);
        let t0: f64 = kram_now_sec();
        lzma2_compress_buf(tar.data, tar.len, 9, &raw mut c);
        let dt: f64 = kram_now_sec() - t0;
        let td0: f64 = kram_now_sec();
        lzma2_decompress_buf(c.data, c.len, &raw mut d);
        let dtd: f64 = kram_now_sec() - td0;
        (*row).lzma9_bytes = c.len as u64;
        (*row).lzma9_mbps = if dt > 0.0f64 { raw_mb / dt } else { 0.0f64 };
        (*row).lzma9_dec_mbps = if dtd > 0.0f64 { raw_mb / dtd } else { 0.0f64 };
        buf_free(&raw mut c);
        buf_free(&raw mut d);
    }
    buf_free(&raw mut tar);
    // KRAM modes
    static mut mnames: [*mut i8; 4] = [
        cstr!("fast"),
        cstr!("balanced"),
        cstr!("max"),
        cstr!("neural"),
    ];
    kram_mkdir(cstr!("bench"));
    kram_mkdir(cstr!("bench/out_rust"));
    'cycle1: for m in 0..4 {
        if !*run_modes.wrapping_offset(m as isize) {
            continue 'cycle1;
        }
        let mut arc: [i8; 260] = [0; 260];
        snprintf!(
            &raw mut arc as *mut i8,
            size_of::<[i8; 260]>(),
            cstr!("bench/out_rust/%s_%s.kram"),
            label,
            *(&raw mut mnames as *mut *mut i8).wrapping_offset(m as isize)
        );
        let mut ps: KramPackStats = unsafe { core::mem::zeroed() };
        let mut us: KramUnpackStats = unsafe { core::mem::zeroed() };
        let pok: bool = kram_pack(target_path, arc.as_mut_ptr(), m, nopts, &raw mut ps, true);
        let uok: bool = pok
            && kram_unpack(
                &raw mut arc as *mut i8,
                ptr::null_mut::<i8>(),
                &raw mut us,
                true,
            );
        *(&raw mut (*row).kram_ran as *mut bool).wrapping_offset(m as isize) = true;
        *(&raw mut (*row).kram_ok as *mut bool).wrapping_offset(m as isize) =
            uok && us.verified_ok == us.file_count;
        *(&raw mut (*row).kram_bytes as *mut u64).wrapping_offset(m as isize) = ps.archive_bytes;
        *(&raw mut (*row).kram_mbps as *mut f64).wrapping_offset(m as isize) =
            if ps.elapsed_sec > 0.0f64 {
                raw_mb / ps.elapsed_sec
            } else {
                0.0f64
            };
        *(&raw mut (*row).kram_dec_mbps as *mut f64).wrapping_offset(m as isize) =
            if us.elapsed_sec > 0.0f64 {
                raw_mb / us.elapsed_sec
            } else {
                0.0f64
            };
        if pok {
            remove(arc.as_mut_ptr());
        }
    }
}

unsafe fn print_row(r: *mut BenchRow) {
    let mb: f64 = (*r).raw_bytes as f64 / 1048576.0f64;
    printf!(
        cstr!("\n=== %s (%zu files, %.2f MB) ===\n"),
        (*r).name,
        (*r).files,
        mb
    );
    printf!(
        cstr!("  %-16s %10s %8s %10s %10s %10s %6s\n"),
        cstr!("Codec"),
        cstr!("Bytes"),
        cstr!("Ratio"),
        cstr!("vs LZMA2-9"),
        cstr!("Comp MB/s"),
        cstr!("Dec MB/s"),
        cstr!("Exact")
    );
    printf!(
        cstr!("  %-16s %10llu %7.2f%% %+9.1f%% %10.1f %10s %6s\n"),
        cstr!("ZIP (Deflate-6)"),
        (*r).zip_bytes,
        100.0f64 * (*r).zip_bytes as f64 / (*r).raw_bytes as f64,
        100.0f64 * ((*r).zip_bytes as f64 - (*r).lzma9_bytes as f64) / (*r).lzma9_bytes as f64,
        (*r).zip_mbps,
        cstr!("-"),
        cstr!("OK")
    );
    printf!(
        cstr!("  %-16s %10llu %7.2f%% %+9.1f%% %10.1f %10s %6s\n"),
        cstr!("Zstd-19 (LDM)"),
        (*r).zstd19_bytes,
        100.0f64 * (*r).zstd19_bytes as f64 / (*r).raw_bytes as f64,
        100.0f64 * ((*r).zstd19_bytes as f64 - (*r).lzma9_bytes as f64) / (*r).lzma9_bytes as f64,
        (*r).zstd19_mbps,
        cstr!("-"),
        cstr!("OK")
    );
    printf!(
        cstr!("  %-16s %10llu %7.2f%% %+9.1f%% %10.1f %10.1f %6s\n"),
        cstr!("LZMA2-9"),
        (*r).lzma9_bytes,
        100.0f64 * (*r).lzma9_bytes as f64 / (*r).raw_bytes as f64,
        0.0f64,
        (*r).lzma9_mbps,
        (*r).lzma9_dec_mbps,
        cstr!("OK")
    );
    static mut mnames: [*mut i8; 4] = [
        cstr!("KRAM-fast"),
        cstr!("KRAM-balanced"),
        cstr!("KRAM-max"),
        cstr!("KRAM-neural"),
    ];
    'cycle1: for m in 0..4 {
        if !*(&raw mut (*r).kram_ran as *mut bool).wrapping_offset(m as isize) {
            continue 'cycle1;
        }
        printf!(
            cstr!("  %-16s %10llu %7.2f%% %+9.1f%% %10.1f %10.1f %6s\n"),
            *(&raw mut mnames as *mut *mut i8).wrapping_offset(m as isize),
            *(&raw mut (*r).kram_bytes as *mut u64).wrapping_offset(m as isize),
            100.0f64 * *(&raw mut (*r).kram_bytes as *mut u64).wrapping_offset(m as isize) as f64
                / (*r).raw_bytes as f64,
            100.0f64
                * (*(&raw mut (*r).kram_bytes as *mut u64).wrapping_offset(m as isize) as f64
                    - (*r).lzma9_bytes as f64)
                / (*r).lzma9_bytes as f64,
            *(&raw mut (*r).kram_mbps as *mut f64).wrapping_offset(m as isize),
            *(&raw mut (*r).kram_dec_mbps as *mut f64).wrapping_offset(m as isize),
            if *(&raw mut (*r).kram_ok as *mut bool).wrapping_offset(m as isize) as i32 != 0 {
                cstr!("PASS")
            } else {
                cstr!("FAIL!")
            }
        );
    }
    fflush(output_stream());
}

pub(crate) unsafe fn kram_run_bench(
    corpus_dir: *mut i8,
    modes_csv: *mut i8,
    neural_model: *mut i8,
    use_fp8: i32,
    chunk_len: i32,
) -> i32 {
    let mut run_modes: [bool; 4] = [false; 4];
    if modes_csv.is_null() || *modes_csv == 0 {
        run_modes[0] = {
            let slot = &raw mut run_modes[1];
            *slot = {
                let slot = &raw mut run_modes[2];
                *slot = true;
                *slot
            };
            *slot
        };
        if kram_neural_available() {
            run_modes[3] = true;
        }
    } else {
        if !strstr(modes_csv, cstr!("fast")).is_null() {
            run_modes[0] = true;
        }
        if !strstr(modes_csv, cstr!("balanced")).is_null() {
            run_modes[1] = true;
        }
        if !strstr(modes_csv, cstr!("max")).is_null() {
            run_modes[2] = true;
        }
        if !strstr(modes_csv, cstr!("neural")).is_null() {
            run_modes[3] = true;
        }
    }
    let mut nopts: KramNeuralOpts = unsafe { core::mem::zeroed() };
    nopts.model_spec = if !neural_model.is_null() && *neural_model != 0 {
        neural_model
    } else {
        cstr!("Qwen/Qwen2.5-0.5B")
    };
    nopts.chunk_len = if chunk_len > 0 { chunk_len } else { 512 };
    nopts.batch_size = 0;
    // auto-tuned per model & ctx
    nopts.top_k = 512;
    nopts.use_fp8 = use_fp8;
    static mut targets: [[*mut i8; 2]; 11] = [
        [cstr!("01_office_nested"), cstr!("01_office_nested")],
        [cstr!("02_media_assets"), cstr!("02_media_assets")],
        [cstr!("03_structured_data"), cstr!("03_structured_data")],
        [cstr!("04_text_and_code"), cstr!("04_text_and_code")],
        [cstr!("05_versioned_backups"), cstr!("05_versioned_backups")],
        [cstr!("06_numeric_binaries"), cstr!("06_numeric_binaries")],
        [
            cstr!("single_python313_dll"),
            cstr!("06_numeric_binaries/python313.dll"),
        ],
        [
            cstr!("single_market_csv"),
            cstr!("03_structured_data/market_ticks.csv"),
        ],
        [
            cstr!("single_prose_txt"),
            cstr!("04_text_and_code/english_technical_prose.txt"),
        ],
        [
            cstr!("single_argparse_py"),
            cstr!("04_text_and_code/python_stdlib/argparse.py"),
        ],
        [cstr!("ALL_CORPUS"), cstr!("")],
    ];
    let nt: usize = size_of::<[[*mut i8; 2]; 11]>() / size_of::<[*mut i8; 2]>();
    let rows: *mut BenchRow = calloc(nt, size_of::<BenchRow>()).cast::<BenchRow>();
    let mut all_ok: bool = true;
    for i in 0..nt {
        let mut path: [i8; 520] = [0; 520];
        if *(*(&raw mut targets as *mut [*mut i8; 2]).wrapping_add(i))[1] != 0 {
            snprintf!(
                &raw mut path as *mut i8,
                size_of::<[i8; 520]>(),
                cstr!("%s/%s"),
                corpus_dir,
                (*(&raw mut targets as *mut [*mut i8; 2]).wrapping_add(i))[1]
            );
        } else {
            snprintf!(
                &raw mut path as *mut i8,
                size_of::<[i8; 520]>(),
                cstr!("%s"),
                corpus_dir
            );
        }
        bench_one(
            (*(&raw mut targets as *mut [*mut i8; 2]).wrapping_add(i))[0],
            path.as_mut_ptr(),
            &raw mut run_modes as *mut bool,
            &raw mut nopts,
            rows.wrapping_add(i),
        );
        if (*rows.wrapping_add(i)).raw_bytes > 0u64 {
            print_row(rows.wrapping_add(i));
            for m in 0..4 {
                if *(&raw mut (*rows.wrapping_add(i)).kram_ran as *mut bool)
                    .wrapping_offset(m as isize)
                    && !*(&raw mut (*rows.wrapping_add(i)).kram_ok as *mut bool)
                        .wrapping_offset(m as isize)
                {
                    all_ok = false;
                }
            }
        }
    }
    // Write bench/results_rust.json
    let fp: *mut _iobuf = fopen(cstr!("bench/results_rust.json"), cstr!("wb"));
    if !fp.is_null() {
        fprintf!(fp, cstr!("{\n  \"engine\": \"KRAM v%s\",\n  \"neural_model\": \"%s\",\n  \"neural_fp8\": %s,\n  \"neural_ctx\": %d,\n  \"results\": [\n"), VERSION, nopts.model_spec, if nopts.use_fp8 != 0 { cstr!("true") } else { cstr!("false") }, nopts.chunk_len);
        'cycle3: for i in 0..nt {
            let r: *mut BenchRow = rows.wrapping_add(i);
            if (*r).raw_bytes == 0u64 {
                continue 'cycle3;
            }
            fprintf!(fp, cstr!("    {\"name\":\"%s\",\"files\":%zu,\"raw\":%llu,\"zip\":%llu,\"zstd3\":%llu,\"zstd19\":%llu,\"lzma6\":%llu,\"lzma9\":%llu,\"lzma9_mbps\":%.2f,\"lzma9_dec_mbps\":%.2f"), (*r).name, (*r).files, (*r).raw_bytes, (*r).zip_bytes, (*r).zstd3_bytes, (*r).zstd19_bytes, (*r).lzma6_bytes, (*r).lzma9_bytes, (*r).lzma9_mbps, (*r).lzma9_dec_mbps);
            static mut mn: [*mut i8; 4] = [
                cstr!("fast"),
                cstr!("balanced"),
                cstr!("max"),
                cstr!("neural"),
            ];
            for m in 0..4 {
                if *(&raw mut (*r).kram_ran as *mut bool).wrapping_offset(m as isize) {
                    fprintf!(fp, cstr!(",\"kram_%s\":%llu,\"kram_%s_mbps\":%.2f,\"kram_%s_dec_mbps\":%.2f,\"kram_%s_ok\":%s"), *(&raw mut mn as *mut *mut i8).wrapping_offset(m as isize), *(&raw mut (*r).kram_bytes as *mut u64).wrapping_offset(m as isize), *(&raw mut mn as *mut *mut i8).wrapping_offset(m as isize), *(&raw mut (*r).kram_mbps as *mut f64).wrapping_offset(m as isize), *(&raw mut mn as *mut *mut i8).wrapping_offset(m as isize), *(&raw mut (*r).kram_dec_mbps as *mut f64).wrapping_offset(m as isize), *(&raw mut mn as *mut *mut i8).wrapping_offset(m as isize), if *(&raw mut (*r).kram_ok as *mut bool).wrapping_offset(m as isize) as i32 != 0 { cstr!("true") } else { cstr!("false") });
                }
            }
            fprintf!(
                fp,
                cstr!("}%s\n"),
                if i + 1usize < nt {
                    cstr!(",")
                } else {
                    cstr!("")
                }
            );
        }
        fprintf!(fp, cstr!("  ]\n}\n"));
        fclose(fp);
        printf!(cstr!("\nSaved JSON report -> bench\\results_rust.json\n"));
    }
    free(rows.cast::<c_void>());
    if all_ok {
        0
    } else {
        1
    }
}
