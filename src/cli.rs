//! Command-line entry points. Paths stay in UTF-8 on Windows and retain
//! their original bytes on Linux.
use crate::*;
#[cfg(windows)]
use alloc::vec::Vec;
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
            Formats: .kram / .krm (KRAM), .zip (ZIP/ZIP64), .rar (RAR5/RAR4), .arj (ARJ)\n\n\
            Usage:\n  kram pack <input> <output.kram|.krm|.zip|.rar|.arj> [--format kram|krm|zip|rar|arj] [--mode fast|balanced|max|neural] [--model Qwen/Qwen2.5-0.5B|1.5B|3B] [--fp8|--bf16] [--ctx 512|1024]\n  \
            kram unpack <archive> <output_dir>\n  \
            kram verify <archive>\n  \
            kram info <archive>   (alias: list)\n  \
            kram convert <in_archive> <out_archive> [--format kram|krm|zip|rar|arj] [--mode ...]\n\
            %s  kram bench [corpus_dir] [--modes fast,balanced,max,neural] [--model ...] [--fp8|--bf16] [--ctx 512|1024]\n  \
            kram --version\n\n\
            Restoring neural data requires a compatible NVIDIA GPU and the matching model.\n\
            Use --mode max for CPU-only recovery.\n"), VERSION, GUI.as_ptr().cast_mut());
    }
}

struct Options<'a> {
    mode: i32,
    format: i32,
    neural: KramNeuralOpts,
    paths: [Option<&'a CStr>; 2],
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
            paths: [None; 2],
            modes: None,
            neural: KramNeuralOpts {
                model_spec: cstr!("Qwen/Qwen2.5-0.5B"),
                chunk_len: 512,
                batch_size: 0,
                top_k: 512,
                use_fp8: 1,
            },
        };
        let mut paths = opt.paths.iter_mut();
        while let Some(arg) = args.next() {
            match arg.to_bytes() {
                b"--fp8" => opt.neural.use_fp8 = 1,
                b"--bf16" => opt.neural.use_fp8 = 0,
                flag @ (b"--mode" | b"--format" | b"-f" | b"--modes" | b"--model" | b"--ctx"
                | b"--batch") => {
                    let Some(value) = args.next() else { break };
                    let p = value.as_ptr().cast_mut();
                    match flag {
                        b"--mode" => opt.mode = mode(value.to_bytes()),
                        b"--format" | b"-f" => opt.format = unsafe { arc_fmt_parse(p) },
                        b"--modes" => opt.modes = Some(value),
                        b"--model" => opt.neural.model_spec = p,
                        b"--ctx" => opt.neural.chunk_len = unsafe { atoi(p) },
                        _ => opt.neural.batch_size = unsafe { atoi(p) },
                    }
                }
                [b'-', ..] => {}
                _ => {
                    if let Some(path) = paths.next() {
                        *path = Some(arg);
                    }
                }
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
        let ok = kram_arc_pack(
            input,
            output,
            self.format,
            self.mode,
            &raw mut self.neural,
            null_mut(),
            false,
        );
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
    let [first, second] = opt.paths;
    let path = |s: &CStr| s.as_ptr().cast_mut();
    // The codec calls borrow argument bytes only for this invocation.
    unsafe {
        let ok = match (command.to_bytes(), first, second) {
            (b"--version" | b"-v" | b"version", _, _) => {
                printf!(cstr!("kram %s\n"), VERSION);
                return 0;
            }
            (b"--help" | b"-h" | b"help", _, _) => {
                usage();
                return 0;
            }
            (b"pack", Some(p), Some(q)) => opt.pack(path(p), path(q)),
            (b"unpack" | b"extract", Some(p), Some(q)) => {
                kram_arc_unpack(path(p), path(q), null_mut(), false)
            }
            (b"verify" | b"test", Some(p), _) => {
                kram_arc_unpack(path(p), null_mut(), null_mut(), false)
            }
            (b"info" | b"list", Some(p), _) => kram_arc_info(path(p)),
            (b"convert", Some(p), Some(q)) => {
                kram_arc_convert(path(p), path(q), opt.format, opt.mode, &raw mut opt.neural)
            }
            #[cfg(not(all(windows, feature = "standalone")))]
            (b"gui", _, _) => open_gui(first),
            (b"bench", _, _) => {
                let corpus = path(first.unwrap_or(c"bench/corpus"));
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

// Only CLI commands use a console. Never create one for desktop launches.
#[cfg(all(windows, feature = "standalone"))]
unsafe fn connect_terminal() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
        return;
    }
    // The CRT opened the streams before we attached. Reconnect missing
    // streams individually so inherited pipes and files remain redirected.
    for stream in [output_stream(), error_stream()] {
        if _fileno(stream) < 0 {
            freopen(c"CONOUT$".as_ptr(), c"w".as_ptr(), stream);
        }
    }
}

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
    Some(run_desktop(
        GetModuleHandleW(null_mut()),
        show,
        argc,
        argv,
        explicit,
    ))
}

// Rust's Windows GUI startup uses mainCRTStartup. Read the original wide
// command line so Unicode paths never go through the ANSI code page.
#[cfg(all(windows, feature = "standalone"))]
#[no_mangle]
unsafe extern "C" fn main() -> i32 {
    let mut argc = 0;
    let argv = CommandLineToArgvW(GetCommandLineW(), &mut argc);
    if argv.is_null() {
        return 1;
    }
    let status = wmain(argc, argv);
    LocalFree(argv.cast());
    status
}

// Convert the argument vector into one owned buffer. Each input string
// includes its trailing NUL, so even an empty argument is preserved.
#[cfg(windows)]
#[cfg_attr(not(feature = "standalone"), no_mangle)]
unsafe extern "C" fn wmain(argc: i32, argv: *mut *mut u16) -> i32 {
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
    #[cfg(feature = "standalone")]
    connect_terminal();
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
