//! Build the native codecs, link the Rust programs and embed Windows resources.
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn build() -> cc::Build {
    let mut b = codec_build();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        b.flag("/Os");
    }
    b
}

fn codec_build() -> cc::Build {
    let mut b = cc::Build::new();
    b.cargo_metadata(false)
        .warnings(false)
        .opt_level(2)
        .debug(false);
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        b.static_crt(true)
            .define("_CRT_SECURE_NO_WARNINGS", None)
            .flag("/Gy")
            .flag("/Gw");
    }
    b
}

fn sources(dir: &str) -> Vec<PathBuf> {
    let mut files = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{dir}: {e}"))
        .map(|item| item.unwrap().path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "c"))
        .collect::<Vec<_>>();
    files.sort();
    files
}

// Embed the kernel source without comments or indentation. The native C
// preprocessor understands quoted PTX strings, and NVRTC still compiles
// the resulting source on the user's GPU at run time.
fn kernels(out: &Path) {
    let input = "src/neural/kernels.cu";
    println!("cargo:rerun-if-changed={input}");
    // Target-dependent directives must be evaluated by NVRTC, never by
    // the host compiler. Only the existing unroll hints are portable.
    let original = fs::read_to_string(input).expect("read CUDA kernels");
    let directives = original
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('#'));
    let output = out.join("kernels.cu");
    if directives.clone().any(|line| line != "#pragma unroll") {
        fs::write(output, original).expect("write embedded CUDA kernels");
        return;
    }
    let cc = build().get_compiler();
    let mut command = cc.to_command();
    if cc.is_like_msvc() {
        command.args(["/nologo", "/EP", "/TC"]);
    } else {
        command.args(["-E", "-P", "-x", "c"]);
    }
    let result = command
        .arg(input)
        .output()
        .expect("preprocess CUDA kernels");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let source = String::from_utf8(result.stdout).expect("CUDA kernel source");
    let compact = source
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(directives.eq(compact.lines().filter(|line| line.starts_with('#'))));
    fs::write(output, compact).expect("write embedded CUDA kernels");
}

fn blake3(windows: bool) {
    let mut b = build();
    b.files(["vendor/blake3/blake3.c", "vendor/blake3/blake3_dispatch.c"]);
    // Both supported targets have a SIMD baseline. Use it for the final
    // fallback so the linker can omit three unreachable scalar routines.
    // The dispatcher still checks the CPU before using newer instructions.
    let baseline = if windows {
        // The Windows build targets AVX2, including SSE4.1.
        b.define("BLAKE3_NO_SSE2", None);
        "sse41"
    } else {
        // SSE2 is part of the Linux x86-64 baseline.
        "sse2"
    };
    for func in ["compress_in_place", "compress_xof", "hash_many"] {
        b.define(
            &format!("blake3_{func}_portable"),
            format!("blake3_{func}_{baseline}").as_str(),
        );
    }
    b.define("KRAM_SHORT_DIGESTS", None).compile("blake3");
    // Only an implementation selected after the runtime CPU check
    // may use its optional instruction set.
    for (name, msvc, gcc) in [
        ("sse2", "", "-msse2"),
        ("sse41", "", "-msse4.1"),
        ("avx2", "/arch:AVX2", "-mavx2"),
        ("avx512", "/arch:AVX512", "-mavx512f -mavx512vl"),
    ] {
        if windows && name == "sse2" {
            continue;
        }
        let mut b = build();
        for flag in (if windows { msvc } else { gcc }).split_whitespace() {
            b.flag(flag);
        }
        b.file(format!("vendor/blake3/blake3_{name}.c"))
            .compile(&format!("blake3_{name}"));
    }
}

// clang-cl generates faster match searches on x64. Use it for liblzma
// when a local LLVM toolchain is present and otherwise keep MSVC.
fn local_clang() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for (key, suffix) in [
        ("LLVM_HOME", "bin"),
        ("LOCALAPPDATA", "Programs/LLVM/bin"),
        ("ProgramFiles", "LLVM/bin"),
    ] {
        println!("cargo:rerun-if-env-changed={key}");
        if let Some(base) = env::var_os(key) {
            candidates.push(PathBuf::from(base).join(suffix).join("clang-cl.exe"));
        }
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn windows_codecs() {
    let mut b = build();
    // Use the faster optimizer for Deflate's match search on x64.
    b.define("UNALIGNED_OK", None);
    let clang = local_clang();
    let mut deflate = b.clone();
    if let Some(cc) = &clang {
        deflate.compiler(cc).flag("/clang:-O2");
    }
    deflate.file("vendor/zlib/deflate.c");
    b.objects(deflate.compile_intermediates());
    for name in [
        "adler32", "compress", "crc32", "infback", "inffast", "inflate", "inftrees", "trees",
        "uncompr", "zutil",
    ] {
        b.file(format!("vendor/zlib/{name}.c"));
    }
    b.file("vendor/zlib/kram_symbols.c");
    b.compile("zlib");

    let mut b = codec_build();
    b.define("ZSTD_MULTITHREAD", None)
        .define("XXH_NAMESPACE", "ZSTD_")
        .include("vendor/zstd")
        .include("vendor/zstd/common");
    // The decoder runs for pack verification as well as extraction.
    // Favor throughput here using the existing Windows AVX2 baseline.
    let mut decoder = b.clone();
    decoder
        .define("HUF_FORCE_DECOMPRESS_X2", None)
        .flag("/arch:AVX2")
        .files(sources("vendor/zstd/decompress"));
    b.objects(decoder.compile_intermediates());
    b.flag("/Os");
    // Max mode spends most of its Zstd time in the optimal parser.
    // Give this one file the faster optimizer without growing the rest
    // of Zstd. Both compilers use the exact same definitions and ABI.
    let mut parser = b.clone();
    if let Some(cc) = &clang {
        parser.compiler(cc).flag("/clang:-O2");
    }
    parser.file("vendor/zstd/compress/zstd_opt.c");
    b.objects(parser.compile_intermediates());
    // The generic match finders otherwise inline the full search loop for
    // every strategy, dictionary type and minimum match length.
    let mut matches = b.clone();
    matches.define("ZSTD_NO_INLINE", None);
    if let Some(cc) = &clang {
        matches.compiler(cc).flag("/clang:-Os").flag("/arch:AVX2");
    }
    for dir in ["common", "compress"] {
        for path in sources(&format!("vendor/zstd/{dir}")) {
            match path.file_name().and_then(|s| s.to_str()) {
                Some("zstd_opt.c") => continue,
                Some("zstd_fast.c" | "zstd_double_fast.c" | "zstd_lazy.c") => matches.file(path),
                _ => b.file(path),
            };
        }
    }
    b.objects(matches.compile_intermediates());
    b.compile("zstd");

    let mut b = build();
    if let Some(cc) = &clang {
        b.compiler(cc).flag("/clang:-Os").flag("/arch:AVX2");
    }
    b.define("NDEBUG", None)
        .define("KRAM_LZMA_WINDOW", None)
        .define("TUKLIB_FAST_UNALIGNED_ACCESS", "1")
        // liblzma provides both the portable and CPU-dispatched CRC paths.
        .define("HAVE_USABLE_CLMUL", "1")
        .define("HAVE_CONFIG_H", "1")
        .define("LZMA_API_STATIC", None)
        .define("LZMA_SYS_ENABLE_THREADS", "1")
        .flag("/arch:AVX2")
        .include("vendor/lzma")
        .include("vendor/lzma/common");
    for dir in [
        "api",
        "common",
        "lzma",
        "lz",
        "check",
        "delta",
        "rangecoder",
        "simple",
    ] {
        b.include(format!("vendor/lzma/liblzma/{dir}"));
    }
    // Keep the match finder, range coder and optimal parser at full speed.
    // The XZ container and filter setup run just once per stream.
    let mut coding = b.clone();
    if clang.is_some() {
        coding.flag("/clang:-O3");
    }
    for dir in ["lzma", "lz"] {
        coding.files(sources(&format!("vendor/lzma/liblzma/{dir}")));
    }
    b.objects(coding.compile_intermediates());
    for dir in ["common", "delta", "simple"] {
        b.files(sources(&format!("vendor/lzma/liblzma/{dir}")));
    }
    for file in [
        "check/check",
        "check/crc32_fast",
        "check/crc64_fast",
        "check/sha256",
        "rangecoder/price_table",
    ] {
        b.file(format!("vendor/lzma/liblzma/{file}.c"));
    }
    b.file("vendor/lzma/common/tuklib_cpucores.c")
        .file("vendor/lzma/common/tuklib_physmem.c")
        .compile("lzma");
}

// rc.exe is part of the Windows SDK, separate from the MSVC bin folder.
// Reuse cc's discovered toolchain so a normal PowerShell prompt works too.
fn resource_compiler() -> Command {
    let cl = build().get_compiler();
    let path = cl
        .get_envs()
        .rev()
        .find(|(k, _)| k.to_string_lossy().eq_ignore_ascii_case("PATH"));
    let exe = path.and_then(|(_, paths)| {
        env::split_paths(paths)
            .map(|dir| dir.join("rc.exe"))
            .find(|file| file.is_file())
    });
    let mut rc = Command::new(exe.unwrap_or_else(|| PathBuf::from("rc.exe")));
    for (key, value) in cl.get_envs() {
        rc.env(key, value);
    }
    rc
}

// Copy selected PNG frames verbatim. Explorer commands only use small
// icons. Keep the full 256px artwork for the app and file associations,
// which Windows can also scale down to the intermediate 128px size.
fn icon_resources(out: &Path, stem: &str) -> String {
    let source = fs::read_to_string(format!("resources/{stem}.rc")).expect("read icon list");
    let mut script = String::new();
    for line in source.lines() {
        if let Some((id, name)) = line.split_once(" ICON ") {
            let path = name.trim_matches('"').replace("\\\\", "/");
            let bytes = fs::read(Path::new("resources").join(&path)).expect("read icon");
            assert_eq!(&bytes[..4], &[0, 0, 1, 0]);
            let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
            let entries: Vec<_> = bytes[6..6 + 16 * count]
                .as_chunks::<16>()
                .0
                .iter()
                .filter(|entry| match entry[0] {
                    0 => stem != "kram_cli" && !path.starts_with("icons/cmd_"),
                    128 => false,
                    size => stem != "kram_cli" || size <= 48,
                })
                .collect();
            assert!(!entries.is_empty());
            let mut icon = bytes[..4].to_vec();
            icon.extend_from_slice(&(entries.len() as u16).to_le_bytes());
            icon.resize(6 + 16 * entries.len(), 0);
            for (dest, entry) in entries.into_iter().enumerate() {
                let at = 6 + dest * 16;
                let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
                let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
                let new_offset = icon.len() as u32;
                icon[at..at + 12].copy_from_slice(&entry[..12]);
                icon[at + 12..at + 16].copy_from_slice(&new_offset.to_le_bytes());
                icon.extend_from_slice(&bytes[offset..offset + size]);
            }
            let name = format!("{stem}_{id}.ico");
            fs::write(out.join(&name), icon).expect("write icon resource");
            script.push_str(&format!("{id} ICON \"{name}\""));
        } else {
            script.push_str(line);
        }
        script.push('\n');
    }
    script
}

fn resources(out: &Path, shell: bool) {
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    let root = if shell {
        Path::new("..")
    } else {
        Path::new(".")
    };
    println!(
        "cargo:rerun-if-changed={}",
        root.join("resources").display()
    );
    for file in ["resources/kram.manifest", "shell_pkg/AppxManifest.xml"] {
        let file = root.join(file);
        let xml = fs::read_to_string(&file).expect("read Windows manifest");
        assert!(
            xml.contains(&format!("\"{version}.0\"")),
            "{} does not match Cargo.toml",
            file.display()
        );
        println!("cargo:rerun-if-changed={}", file.display());
    }

    for (target, name, stem, description) in [
        ("bin=kram", "kram.exe", "kram_cli", "KRAM command line"),
        ("bin=kramgui", "kramgui.exe", "kram", "KRAM Archiver"),
        ("cdylib", "KramEngine.dll", "engine", "KRAM archive engine"),
        (
            "cdylib",
            "KramShellExt.dll",
            "shell",
            "KRAM Explorer extension",
        ),
    ] {
        if shell != (stem == "shell") {
            continue;
        }
        let combined = stem == "kram_cli" && env::var_os("CARGO_FEATURE_STANDALONE").is_some();
        let description = if combined {
            "KRAM Archiver"
        } else {
            description
        };
        let res = out.join(format!("{stem}.res"));
        let script = out.join(format!("{stem}_resources.rc"));
        let (kind, base) = if target == "cdylib" {
            ("VFT_DLL", "#include <windows.h>".to_string())
        } else {
            (
                "VFT_APP",
                icon_resources(out, if combined { "kram" } else { stem }),
            )
        };
        fs::write(
            &script,
            format!(
                r#"{base}
#define KRAM_VERSION_NUM {numbers},0
#define KRAM_VERSION_STR "{version}"
#define KRAM_FILE_TYPE {kind}
#define KRAM_FILENAME "{name}"
#define KRAM_DESCRIPTION "{description}"
#include "version.rc"
"#
            ),
        )
        .expect("write resource definitions");
        let status = resource_compiler()
            .current_dir(root.join("resources"))
            .args(["/nologo", "/I.", "/I"])
            .arg(out)
            .arg("/fo")
            .arg(&res)
            .arg(&script)
            .status()
            .expect("Windows SDK resource compiler (rc.exe) is required");
        assert!(status.success(), "resource compilation failed for {name}");
        println!("cargo:rustc-link-arg-{target}={}", res.display());
    }
}

fn main() {
    let target = env::var("TARGET").unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let win = target == "x86_64-pc-windows-msvc";
    assert!(
        win || target == "x86_64-unknown-linux-gnu",
        "Kram requires Windows x64 MSVC or x86-64 Linux with glibc"
    );
    let shell = env!("CARGO_PKG_NAME") == "kram-shell";
    if win {
        resources(&out, shell);
        for lib in [
            "libcmt",
            "libvcruntime",
            "kernel32",
            "advapi32",
            "user32",
            "shell32",
            "gdi32",
            "ole32",
            "shlwapi",
            "uuid",
        ] {
            println!("cargo:rustc-link-arg={lib}.lib");
        }
        println!("cargo:rustc-link-arg=/OPT:REF,ICF");
        println!("cargo:rustc-link-arg=/Brepro");
        println!("cargo:rustc-link-arg-cdylib=/IGNORE:4104");
        println!("cargo:rustc-link-arg-cdylib=/NODEFAULTLIB:libucrt.lib");
        println!("cargo:rustc-link-arg-cdylib=ucrt.lib");
        // Everything that the two libraries import is part of Windows: System32 only.
        println!("cargo:rustc-link-arg-cdylib=/DEPENDENTLOADFLAG:0x800");
    }
    // Explorer stays independent. Loading a context menu never loads the codecs.
    if shell {
        println!("cargo:rerun-if-changed=../build.rs");
        return;
    }
    println!("cargo:rerun-if-changed=vendor");
    println!("cargo:rerun-if-changed=build.rs");
    kernels(&out);
    blake3(win);
    println!("cargo:rustc-link-search=native={}", out.display());
    let mut hashes = vec!["blake3"];
    if !win {
        hashes.push("blake3_sse2");
    }
    hashes.extend(["blake3_sse41", "blake3_avx2", "blake3_avx512"]);
    if win {
        windows_codecs();
        // Let the OS pass the normal WinMain arguments through MSVC startup.
        println!("cargo:rustc-link-arg-bin=kramgui=/SUBSYSTEM:WINDOWS");
        println!("cargo:rustc-link-arg-bin=kramgui=/ENTRY:WinMainCRTStartup");
        for lib in hashes.into_iter().chain(["zlib", "zstd", "lzma"]) {
            println!("cargo:rustc-link-arg-cdylib={lib}.lib");
            // The unit test binary and portable builds use the static engine.
            println!("cargo:rustc-link-arg-bins={lib}.lib");
        }
        // All three modules use Windows' UCRT, including for shared buffers.
        println!("cargo:rustc-link-arg-bin=kramgui=/NODEFAULTLIB:libucrt.lib");
        println!("cargo:rustc-link-arg-bin=kramgui=ucrt.lib");
        println!("cargo:rustc-link-arg-bin=kram=/NODEFAULTLIB:libucrt.lib");
        println!("cargo:rustc-link-arg-bin=kram=ucrt.lib");
        // The portable program imports from System32 only. The installed programs also
        // need their own folder, for KramEngine.dll.
        let folders = if env::var_os("CARGO_FEATURE_STANDALONE").is_some() {
            "0x800"
        } else {
            "0xA00"
        };
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:{folders}");
        for lib in [
            "comctl32", "comdlg32", "msimg32", "winhttp", "wintrust", "crypt32",
        ] {
            println!("cargo:rustc-link-arg-bin=kramgui={lib}.lib");
            if env::var_os("CARGO_FEATURE_STANDALONE").is_some() {
                println!("cargo:rustc-link-arg-bin=kram={lib}.lib");
            }
        }
        println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
    } else {
        for lib in hashes
            .into_iter()
            .chain(["z", "zstd", "lzma", "m", "dl", "pthread", "c"])
        {
            println!("cargo:rustc-link-arg-bin=kram=-l{lib}");
        }
    }
}
