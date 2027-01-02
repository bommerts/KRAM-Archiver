//! Command-line entry points. Paths stay in UTF-8 on Windows and retain
//! their original bytes on Linux.
use crate::*;
use alloc::{borrow::Cow, vec::Vec};
use core::{cell::UnsafeCell, ffi::CStr, ptr::null_mut, slice};

#[derive(Default)]
struct ProgressBar {
    start: f64,
    last_draw: f64,
    fraction: f64,
    drawn: bool,
    finished: bool,
}

struct Progress {
    #[cfg(windows)]
    lock: UnsafeCell<_RTL_SRWLOCK>,
    #[cfg(target_os = "linux")]
    lock: UnsafeCell<pthread_mutex_t>,
    bar: UnsafeCell<ProgressBar>,
}

impl ProgressBar {
    fn draw(&mut self, fraction: f64, stage: &CStr) {
        let done = stage == c"Done";
        self.fraction = self.fraction.max(fraction).min(1.0);
        let now = unsafe { kram_now_sec() };
        if !done && self.drawn && now - self.last_draw < 0.05 {
            return;
        }
        self.last_draw = now;
        self.drawn = true;
        let pct = if done {
            100
        } else {
            ((100.0 * self.fraction) as i32).min(99)
        };
        let filled = if done {
            24
        } else {
            (24.0 * self.fraction + 0.5) as usize
        };
        let mut bar = [b'-'; 25];
        bar[24] = 0;
        bar[..filled].fill(b'#');
        unsafe {
            let err = error_stream();
            fprintf!(
                err,
                cstr!("\r[%s] %3d%%  %.1fs  %-28.28s"),
                bar.as_mut_ptr(),
                pct,
                now - self.start,
                stage.as_ptr().cast_mut()
            );
            if done {
                fprintf!(err, cstr!("\n"));
                self.finished = true;
            }
            fflush(err);
        }
    }
}

// The caller owns the progress context until all pack workers have joined.
// Only the worker holding the lock borrows the progress bar mutably.
unsafe extern "C" fn report(fraction: f64, stage: *mut i8, ctx: *mut c_void) {
    let Some(progress) = ctx.cast::<Progress>().as_ref() else {
        return;
    };
    let label = if stage.is_null() || *stage == 0 {
        c"Compressing..."
    } else {
        CStr::from_ptr(stage)
    };
    #[cfg(windows)]
    AcquireSRWLockExclusive(progress.lock.get());
    #[cfg(target_os = "linux")]
    pthread_mutex_lock(progress.lock.get());
    (*progress.bar.get()).draw(fraction, label);
    #[cfg(windows)]
    ReleaseSRWLockExclusive(progress.lock.get());
    #[cfg(target_os = "linux")]
    pthread_mutex_unlock(progress.lock.get());
}

fn usage() {
    #[cfg(all(windows, not(feature = "standalone")))]
    const GUI: &CStr = c"  kram gui [folder_or_archive]       (launches kramgui.exe desktop app)\n";
    #[cfg(all(windows, feature = "standalone"))]
    const GUI: &CStr = c"  kram [gui] [folder_or_archive]     (opens the desktop app)\n";
    #[cfg(target_os = "linux")]
    const GUI: &CStr = c"";
    unsafe {
        printf!(cstr!("KRAM v%s (Lossless Multi-Format Archiver + Direct CUDA Neural Engine)\n\
            Formats: .kram / .krm (KRAM), .zip (ZIP/ZIP64), .rar (RAR5/RAR4), .arj (ARJ), .iso (disc image)\n\n\
            Usage:\n  kram pack <input> <output.kram|.krm|.zip|.rar|.arj|.iso> [--format kram|krm|zip|rar|arj|iso] [--mode fast|balanced|max|neural] [--split <size>] [--model Qwen/Qwen2.5-0.5B|1.5B|3B] [--fp8|--bf16] [--ctx 512|1024]\n  \
            kram unpack <archive> ... <output_dir>\n  \
            kram verify <archive> ...\n  \
            kram info <archive> ...   (alias: list)\n  \
            kram convert <in_archive> <out_archive> [--format kram|krm|zip|rar|arj|iso] [--mode ...] [--split <size>]\n\
            %s  kram bench [corpus_dir] [--modes fast,balanced,max,neural] [--model ...] [--fp8|--bf16] [--ctx 512|1024]\n  \
            kram --version\n\n\
            --split <size> (or -s <size>) splits output into volumes (e.g. 100M, 2G, 4.7G; minimum 4K).\n\
            ISO output is an uncompressed, non-bootable ISO 9660 data disc with Joliet names.\n\
            ISO verification checks structure, file readability and available checksums.\n\
            unpack, verify and info take one or more archives, also as a pattern such as *.zip.\n\
            unpack puts one archive straight into the folder. With more, each gets its own new subfolder.\n\n\
            Restoring neural data requires a compatible NVIDIA GPU and the matching model.\n\
            Use --mode max for CPU-only recovery.\n"), VERSION, GUI.as_ptr().cast_mut());
    }
}

struct Options<'a> {
    mode: i32,
    format: i32,
    split: u64,
    bad_split: Option<&'a CStr>,
    neural: KramNeuralOpts,
    paths: Vec<&'a CStr>,
    unknown: Option<&'a CStr>,
    modes: Option<&'a CStr>,
}

fn mode(name: &[u8]) -> i32 {
    if name.eq_ignore_ascii_case(b"fast") {
        MODE_FAST
    } else if name.eq_ignore_ascii_case(b"max") {
        MODE_MAX
    } else if name.eq_ignore_ascii_case(b"neural") {
        MODE_NEURAL
    } else {
        MODE_BALANCED
    }
}

impl<'a> Options<'a> {
    fn parse(mut args: impl Iterator<Item = &'a CStr>) -> Self {
        let mut opt = Self {
            mode: MODE_BALANCED,
            format: ARC_FMT_AUTO,
            split: 0,
            bad_split: None,
            paths: Vec::new(),
            unknown: None,
            modes: None,
            neural: KramNeuralOpts {
                model_spec: cstr!("Qwen/Qwen2.5-0.5B"),
                chunk_len: 512,
                batch_size: 0,
                top_k: 512,
                use_fp8: 1,
            },
        };
        while let Some(arg) = args.next() {
            match arg.to_bytes() {
                b"--fp8" => opt.neural.use_fp8 = 1,
                b"--bf16" => opt.neural.use_fp8 = 0,
                flag @ (b"--mode" | b"--format" | b"-f" | b"--split" | b"-s" | b"--modes"
                | b"--model" | b"--ctx" | b"--batch") => {
                    let Some(value) = args.next() else {
                        if flag == b"--split" || flag == b"-s" {
                            opt.bad_split = Some(arg);
                        }
                        break;
                    };
                    let p = value.as_ptr().cast_mut();
                    match flag {
                        b"--mode" => opt.mode = mode(value.to_bytes()),
                        b"--format" | b"-f" => opt.format = unsafe { arc_fmt_parse(p) },
                        b"--split" | b"-s" => match kram_parse_split_size(value.to_bytes()) {
                            Some(sz) => opt.split = sz,
                            None => opt.bad_split = Some(value),
                        },
                        b"--modes" => opt.modes = Some(value),
                        b"--model" => opt.neural.model_spec = p,
                        b"--ctx" => opt.neural.chunk_len = unsafe { atoi(p) },
                        _ => opt.neural.batch_size = unsafe { atoi(p) },
                    }
                }
                [b'-', ..] => opt.unknown = opt.unknown.or(Some(arg)),
                _ => opt.paths.push(arg),
            }
        }
        opt
    }

    unsafe fn pack(&mut self, input: *mut i8, output: *mut i8) -> bool {
        let tty = _isatty(_fileno(error_stream())) != 0;
        let mut progress = Progress {
            #[cfg(windows)]
            lock: UnsafeCell::new(core::mem::zeroed()),
            #[cfg(target_os = "linux")]
            lock: UnsafeCell::new(libc::PTHREAD_MUTEX_INITIALIZER),
            bar: UnsafeCell::new(ProgressBar::default()),
        };
        if tty {
            progress.bar.get_mut().start = kram_now_sec();
            kram_progress_set(Some(report), (&raw mut progress).cast());
        }
        kram_split_set(self.split);
        let ok = kram_arc_pack(
            input,
            output,
            self.format,
            self.mode,
            &raw mut self.neural,
            null_mut(),
            false,
        );
        kram_split_set(0);
        if tty {
            kram_progress_set(None, null_mut());
            let bar = progress.bar.get_mut();
            if bar.drawn && !bar.finished {
                fprintf!(error_stream(), cstr!("\n"));
                fflush(error_stream());
            }
            #[cfg(target_os = "linux")]
            pthread_mutex_destroy(progress.lock.get());
        }
        ok
    }
}

/// What to do with each archive on the command line.
#[derive(Clone, Copy)]
enum Job<'a> {
    Info,
    Verify,
    Unpack(&'a CStr),
}

impl Job<'_> {
    fn done(self) -> *mut i8 {
        match self {
            Job::Info => cstr!("Listed"),
            Job::Verify => cstr!("Verified"),
            Job::Unpack(_) => cstr!("Unpacked"),
        }
    }

    unsafe fn run(self, archive: &CStr, stats: &mut KramUnpackStats, several: bool) -> bool {
        let path = archive.as_ptr().cast_mut();
        if is_pattern(archive) {
            fprintf!(
                error_stream(),
                cstr!("Error: no files found, or cannot read the folder: %s\n"),
                path
            );
            return false;
        }
        match self {
            Job::Info => kram_arc_info(path),
            Job::Verify => kram_arc_unpack(path, null_mut(), stats, several),
            Job::Unpack(folder) if several => unpack_to_subfolder(archive, folder, stats),
            Job::Unpack(folder) => kram_arc_unpack(path, folder.as_ptr().cast_mut(), stats, false),
        }
    }
}

/// Give the archive its own new folder. Adding to an existing one could mix files.
unsafe fn unpack_to_subfolder(archive: &CStr, folder: &CStr, stats: &mut KramUnpackStats) -> bool {
    let name = archive_folder(archive.to_bytes());
    let mut out = [0i8; 4096];
    let n = snprintf!(
        out.as_mut_ptr(),
        out.len(),
        cstr!("%s/%.*s"),
        folder.as_ptr().cast_mut(),
        name.len() as i32,
        name.as_ptr().cast_mut()
    );
    if n < 0 || n as usize >= out.len() {
        fprintf!(
            error_stream(),
            cstr!("Error: the folder name is too long\n")
        );
        return false;
    }
    if !kram_mkdir_new(out.as_mut_ptr()) {
        return false;
    }
    let path = archive.as_ptr().cast_mut();
    let ok = kram_arc_unpack(path, out.as_mut_ptr(), stats, true);
    if !ok {
        kram_rmdir_empty(out.as_mut_ptr());
    }
    ok
}

// No file on Windows can have these in its name. Linux shells expand them.
fn is_pattern(path: &CStr) -> bool {
    let special = |c| matches!(c, &b'*' | &b'?');
    cfg!(windows) && file_name(path.to_bytes()).iter().any(special)
}

/// Add the files that match, sorted by name. False means there are too many.
#[cfg(windows)]
unsafe fn find_files(pattern: &CStr, list: &mut Vec<Cow<'_, CStr>>) -> bool {
    // Bounds the memory for names in a folder with millions of files.
    const MAX_ARCHIVES: usize = 500_000;
    let bytes = pattern.to_bytes();
    let folder = &bytes[..bytes.len() - file_name(bytes).len()];
    let mut wide = [0; 4096];
    if !kram_wpath(pattern.as_ptr().cast_mut(), wide.as_mut_ptr(), wide.len()) {
        return true;
    }
    let mut item: _WIN32_FIND_DATAW = core::mem::zeroed();
    let search = FindFirstFileW(wide.as_mut_ptr(), &raw mut item);
    if search == -1isize as *mut c_void {
        return true;
    }
    let first = list.len();
    let complete = loop {
        // A name that is not valid Unicode is still listed, and then reported.
        let mut name = [0i8; 1024];
        WideCharToMultiByte(
            65001,
            0,
            item.cFileName.as_mut_ptr(),
            -1,
            name.as_mut_ptr(),
            name.len() as i32,
            null_mut(),
            null_mut(),
        );
        let name = CStr::from_ptr(name.as_ptr());
        if item.dwFileAttributes & 16 == 0 && extension_fits(bytes, name.to_bytes()) {
            let name = name.to_bytes_with_nul();
            let mut path = Vec::new();
            if list.len() == MAX_ARCHIVES
                || list.try_reserve(1).is_err()
                || path.try_reserve_exact(folder.len() + name.len()).is_err()
            {
                break false;
            }
            path.extend_from_slice(folder);
            path.extend_from_slice(name);
            let path = alloc::ffi::CString::from_vec_with_nul_unchecked(path);
            list.push(Cow::Owned(path));
        }
        if FindNextFileW(search, &raw mut item) == 0 {
            // Do not pass off part of a folder as all of it.
            if GetLastError() != 18 {
                list.truncate(first);
            }
            break true;
        }
    };
    FindClose(search);
    qsort(
        list.as_mut_ptr().add(first).cast(),
        list.len() - first,
        size_of::<Cow<CStr>>(),
        Some(by_name),
    );
    complete
}

#[cfg(windows)]
unsafe extern "C" fn by_name(a: *mut c_void, b: *mut c_void) -> i32 {
    let name = |item: *mut c_void| (*item.cast::<Cow<CStr>>()).as_ptr().cast_mut();
    _stricmp(name(a), name(b))
}

/// Handle the archives in order. A single one prints what it always did. With
/// several, a failure does not stop the rest and each result has a name.
unsafe fn each_archive(job: Job, args: &[&CStr]) -> bool {
    let mut archives = Vec::new();
    for &arg in args {
        let first = archives.len();
        // Windows shells leave patterns to the program.
        #[cfg(windows)]
        if is_pattern(arg) && !find_files(arg, &mut archives) {
            fprintf!(error_stream(), cstr!("Error: too many archives\n"));
            return false;
        }
        // A pattern without any files stays in the list as a failure.
        if archives.len() == first {
            archives.push(Cow::Borrowed(arg));
        }
    }
    let total = archives.len();
    let mut good = 0usize;
    for archive in &archives {
        let mut stats: KramUnpackStats = core::mem::zeroed();
        let ok = job.run(archive, &mut stats, total > 1);
        if total == 1 {
            return ok;
        }
        good += usize::from(ok);
        let path = archive.as_ptr().cast_mut();
        if ok && matches!(job, Job::Info) {
            printf!(cstr!("\n"));
        } else if ok || stats.file_count != 0 {
            printf!(
                cstr!("%s %s: %zu/%zu files (%.2f MB) in %.2fs\n"),
                if ok { job.done() } else { cstr!("FAILED") },
                path,
                stats.verified_ok,
                stats.file_count,
                stats.total_raw_bytes as f64 / 1048576.0,
                stats.elapsed_sec
            );
        } else {
            printf!(cstr!("FAILED %s\n"), path);
        }
        // Errors are never held back, so show this before the next archive.
        fflush(output_stream());
    }
    printf!(
        cstr!("%s %zu of %zu archives, %zu failed\n"),
        job.done(),
        good,
        total,
        total - good
    );
    good == total
}

#[cfg(all(windows, not(feature = "standalone")))]
unsafe fn open_gui(path: Option<&CStr>) -> bool {
    let mut exe = [0i8; 4096];
    let n = GetModuleFileNameA(null_mut(), exe.as_mut_ptr(), exe.len() as u32) as usize;
    if n == 0 || n >= exe.len() {
        return false;
    }
    let Some(slash) = exe[..n].iter().rposition(|&c| c == b'\\' as i8) else {
        return false;
    };
    let name = c"kramgui.exe".to_bytes_with_nul();
    if slash + 1 + name.len() > exe.len() {
        return false;
    }
    ptr::copy_nonoverlapping(
        name.as_ptr().cast(),
        exe.as_mut_ptr().add(slash + 1),
        name.len(),
    );
    let mut command = [0i8; 8192];
    let n = if let Some(p) = path {
        snprintf!(
            command.as_mut_ptr(),
            command.len(),
            cstr!("\"%s\" \"%s\""),
            exe.as_mut_ptr(),
            p.as_ptr().cast_mut()
        )
    } else {
        snprintf!(
            command.as_mut_ptr(),
            command.len(),
            cstr!("\"%s\""),
            exe.as_mut_ptr()
        )
    };
    if n < 0 || n as usize >= command.len() {
        return false;
    }
    let mut si: _STARTUPINFOA = core::mem::zeroed();
    si.cb = size_of::<_STARTUPINFOA>() as u32;
    let mut pi = core::mem::zeroed();
    if CreateProcessA(
        exe.as_mut_ptr(),
        command.as_mut_ptr(),
        null_mut(),
        null_mut(),
        0,
        0,
        null_mut(),
        null_mut(),
        &raw mut si,
        &raw mut pi,
    ) == 0
    {
        fprintf!(
            error_stream(),
            cstr!("Error: could not launch %s\n"),
            exe.as_mut_ptr()
        );
        return false;
    }
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    true
}

#[cfg(target_os = "linux")]
unsafe fn open_gui(_: Option<&CStr>) -> bool {
    fprintf!(error_stream(), cstr!("Desktop GUI is currently Windows-only. Use CLI subcommands (pack, unpack, verify, info, convert).\n"));
    false
}

fn run<'a>(mut args: impl Iterator<Item = &'a CStr>) -> i32 {
    let Some(command) = args.next() else {
        usage();
        return 1;
    };
    let mut opt = Options::parse(args);
    let paths = core::mem::take(&mut opt.paths);
    let path = |s: &CStr| s.as_ptr().cast_mut();
    // Skipping an argument could hide a mistake, so refuse what has no meaning.
    let extra = match (command.to_bytes(), paths.as_slice()) {
        (_, []) => None,
        (b"pack" | b"convert", [_, _, extra, ..]) | (b"gui" | b"bench", [_, extra, ..]) => {
            opt.unknown.or(Some(*extra))
        }
        _ => opt.unknown,
    };
    // The codec calls borrow argument bytes only for this invocation.
    unsafe {
        if let Some(extra) = extra {
            fprintf!(
                error_stream(),
                cstr!("Error: unexpected argument: %s\n"),
                path(extra)
            );
            return 1;
        }
        if let Some(bad) = opt.bad_split {
            fprintf!(
                error_stream(),
                cstr!("Error: invalid split volume size: %s (minimum 4K, e.g. 100M or 2G)\n"),
                path(bad)
            );
            return 1;
        }
        let ok = match (command.to_bytes(), paths.as_slice()) {
            (b"--version" | b"-v" | b"version", _) => {
                printf!(cstr!("kram %s\n"), VERSION);
                return 0;
            }
            (b"--help" | b"-h" | b"help", _) => {
                usage();
                return 0;
            }
            (b"pack", [p, q]) => opt.pack(path(p), path(q)),
            (b"unpack" | b"extract", [archives @ .., folder]) if !archives.is_empty() => {
                each_archive(Job::Unpack(folder), archives)
            }
            (b"verify" | b"test", [_, ..]) => each_archive(Job::Verify, &paths),
            (b"info" | b"list", [_, ..]) => each_archive(Job::Info, &paths),
            (b"convert", [p, q]) => {
                kram_split_set(opt.split);
                let ok =
                    kram_arc_convert(path(p), path(q), opt.format, opt.mode, &raw mut opt.neural);
                kram_split_set(0);
                ok
            }
            #[cfg(not(all(windows, feature = "standalone")))]
            (b"gui", _) => open_gui(paths.first().copied()),
            (b"bench", _) => {
                let corpus = path(paths.first().copied().unwrap_or(c"bench/corpus"));
                let rc = kram_run_bench(
                    corpus,
                    opt.modes.map_or(null_mut(), path),
                    opt.neural.model_spec,
                    opt.neural.use_fp8,
                    opt.neural.chunk_len,
                );
                kram_neural_shutdown();
                return rc;
            }
            _ => {
                usage();
                return 1;
            }
        };
        kram_neural_shutdown();
        i32::from(!ok)
    }
}

// The console entry point makes shells wait. The manifest prevents Explorer
// from creating a console on Windows 11 24H2 and later.
#[cfg(all(windows, feature = "standalone"))]
unsafe fn desktop_request(argc: i32, argv: *mut *mut u16, command: &[u8]) -> Option<i32> {
    let explicit = command == b"gui";
    const SHELL_ACTIONS: &[&[u8]] = &[
        b"--check-update",
        b"--register-shell",
        b"--unregister-shell",
        b"--quick-pack",
        b"--pack-dialog",
        b"--extract-dialog",
        b"--extract-here",
        b"--extract-folder",
        b"--verify",
        b"--convert-krm",
    ];
    let shell_action = command.starts_with(b"--")
        && SHELL_ACTIONS
            .iter()
            .any(|s| command.eq_ignore_ascii_case(s));
    if argc > 1 && !explicit && !shell_action {
        // CLI verbs take priority over identically named directories such as bench.
        if argc != 2
            || command.starts_with(b"-")
            || matches!(
                command,
                b"pack"
                    | b"unpack"
                    | b"extract"
                    | b"verify"
                    | b"test"
                    | b"info"
                    | b"list"
                    | b"convert"
                    | b"bench"
                    | b"help"
                    | b"version"
            )
            || GetFileAttributesW(*argv.add(1)) == u32::MAX
        {
            return None;
        }
    }
    let mut startup: _STARTUPINFOW = core::mem::zeroed();
    GetStartupInfoW(&mut startup);
    let show = if startup.dwFlags & 1 != 0 {
        i32::from(startup.wShowWindow)
    } else {
        1
    };
    // Release an inherited console or one allocated by older Windows versions.
    FreeConsole();
    Some(run_desktop(
        GetModuleHandleW(null_mut()),
        show,
        argc,
        argv,
        explicit,
    ))
}

// Convert the argument vector into one owned buffer. Each input string
// includes its trailing NUL, so even an empty argument is preserved.
#[cfg(windows)]
#[no_mangle]
pub unsafe extern "C" fn wmain(argc: i32, argv: *mut *mut u16) -> i32 {
    // Libraries that Windows opens later must not come from this program's folder.
    // 0x800 is System32, 0x400 the folders that a library in this process adds itself.
    SetDefaultDllDirectories(0x800 | 0x400);
    let args = slice::from_raw_parts(argv, argc.max(0) as usize);
    let mut bytes = Vec::<u8>::new();
    for &s in args.iter().skip(1) {
        let n = WideCharToMultiByte(65001, 128, s, -1, null_mut(), 0, null_mut(), null_mut());
        if n <= 0 || bytes.try_reserve(n as usize).is_err() {
            return 1;
        }
        let old = bytes.len();
        if WideCharToMultiByte(
            65001,
            128,
            s,
            -1,
            bytes.as_mut_ptr().add(old).cast(),
            n,
            null_mut(),
            null_mut(),
        ) != n
        {
            return 1;
        }
        bytes.set_len(old + n as usize);
    }
    #[cfg(feature = "standalone")]
    if let Some(status) = desktop_request(
        argc,
        argv,
        bytes.split(|&b| b == 0).next().unwrap_or_default(),
    ) {
        return status;
    }
    run(bytes
        .split_inclusive(|&b| b == 0)
        .map(|s| CStr::from_bytes_with_nul_unchecked(s)))
}

#[cfg(target_os = "linux")]
#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut i8) -> i32 {
    let args = slice::from_raw_parts(argv, argc.max(0) as usize);
    run(args.iter().skip(1).map(|&s| CStr::from_ptr(s)))
}
