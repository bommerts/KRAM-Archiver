# KRAM Archiver 1.1.0

KRAM creates, opens, verifies and converts KRAM, ZIP, RAR and ARJ archives. The Windows desktop app, Explorer commands, command line, archive engine and GPU host code now run in Rust. The KRAM v3 archive format stays the same. You can open existing archives without converting them.

## Downloads

| Platform | Release file |
| --- | --- |
| Windows 10 or 11, x64 with AVX2 | [KRAM-Setup-1.1.0-x64.exe](https://github.com/bommerts/KRAM-Archiver/releases/download/v1.1.0/KRAM-Setup-1.1.0-x64.exe) |
| Debian or Ubuntu, amd64 | [kram_1.1.0_amd64.deb](https://github.com/bommerts/KRAM-Archiver/releases/download/v1.1.0/kram_1.1.0_amd64.deb) |
| SHA-256 checksums | [SHA256SUMS.txt](https://github.com/bommerts/KRAM-Archiver/releases/download/v1.1.0/SHA256SUMS.txt) |

**Windows** users can run the installer over the previous release. It keeps the same installation folder, Explorer integration and settings. Launch **KRAM Archiver** from Start or run `kramgui.exe`. Use `kram.exe` in a terminal. The installer offers Explorer commands, file associations, a PATH entry and a desktop shortcut.

This release is unsigned. To upgrade from an unsigned version, download the installer from [GitHub Releases](https://github.com/bommerts/KRAM-Archiver/releases/latest) and run it manually. Windows may show an unknown publisher warning. You can compare `Get-FileHash .\KRAM-Setup-1.1.0-x64.exe` with the published SHA-256 checksum.

**Debian and Ubuntu** users can install the command line with the package manager.

```sh
sudo apt install ./kram_1.1.0_amd64.deb
kram --version
```

## Windows desktop

![KRAM desktop with the archive list, file details and preview](docs/screenshot.png)

Open Settings with `Ctrl+,` to change the theme, default archive extension, update checks and Explorer options. Preferences are stored under `HKCU\Software\KRAM`. The app checks for updates by default and respects your existing preference. Use **Help > Check for Updates** for a manual check. On unsigned builds the **View release** button opens GitHub. Automatic installation requires trusted signatures from the same publisher on both the app and the installer.

## Archive files

Drag files into Kram, open a folder in the desktop app, or use the CLI. With no explicit mode Kram chooses Balanced. The destination extension selects the format. Use a new filename for each archive and an empty folder for each extraction.

```powershell
.\kram.exe pack .\documents .\backup.krm --mode balanced
.\kram.exe info .\backup.krm
.\kram.exe verify .\backup.krm
.\kram.exe unpack .\backup.krm .\restored
.\kram.exe convert .\backup.krm .\backup.zip
```

Use Fast when time matters most. Max spends more CPU time searching for a smaller archive. Neural can use a supported NVIDIA GPU to compress text. If the stored result uses NeuralGPU, recovery requires a compatible GPU and the matching model. For an archive you must be able to open on a CPU alone, choose Fast, Balanced or Max.

Before removing any originals, verify your archive and check the restored files. If extraction is interrupted, files that were already restored can remain in the destination. Kram represents files by their relative paths. Empty subfolders have no entries. Links and junctions inside a selection are rejected.

## Memory and temporary space

Kram limits how much work it queues based on available memory. Large jobs switch to block compression above 64 MiB of input or 4,096 files. Folder batches can share repeated bytes. Oversized files stream through smaller blocks. The compression and extraction queues use a fixed maximum number of workers and release completed output in order. The scheduling budget is separate from codec buffers, file metadata, GPU memory and the optional model.

A large single file that fits in one batch is written directly. For multi-batch jobs, leave room beside the output for up to twice the compressed size. Conversion also needs temporary room for the extracted files. The verification and comparison scripts use unique temporary directories and remove them when finished.

## Optional NVIDIA support

Kram dynamically loads the NVIDIA driver, NVRTC 12 with its built-ins, and cuBLASLt 12. On Windows the optional libraries can be placed in cuda_rt beside the executable. CPU operations work without them. Kram looks for a local snapshot of Qwen/Qwen2.5-0.5B by default. Install the matching model separately in the usual Hugging Face cache. No model or GPU library is included in the application binaries.

```powershell
.\kram.exe pack .\article.txt .\article.krm --mode neural
.\kram.exe info .\article.krm
```

Check for NeuralGPU in the archive details. When no suitable model is available or CPU compression produces a smaller file, a successful pack can use the CPU result.

## Build on Windows

Use 64-bit Windows 10 or 11, an AVX2-capable CPU, stable Rust for the x64 MSVC target, Visual Studio C++ build tools with the Windows SDK, and PowerShell 7. Run the following command in the project folder.

```powershell
pwsh -NoProfile -File .\build.ps1
```

The CLI links its C runtime statically. The desktop app and Explorer library use the Universal C Runtime included with Windows. No separate Visual C++ redistributable is required.

If clang-cl is available in the bin directory under `LLVM_HOME`, `%LOCALAPPDATA%\Programs\LLVM` or `%ProgramFiles%\LLVM`, the build uses it for liblzma and the Zstandard optimal parser. It uses MSVC for the rest of the native code. Without clang-cl, all native libraries use MSVC. The compiler choice affects throughput and binary sizes.

To produce `dist/KRAM-Setup-1.1.0-x64.exe`, use Inno Setup 6 and run `.\build.ps1 -Installer`. This command rebuilds the programs and checks their versions before packaging them.

The build puts the desktop app, CLI and Explorer library in the project root. The target directory is Cargo's build cache. The script does not register Explorer commands, install a package or change your default archive handler. The shell package assets are in shell_pkg.

## Test the Windows build

The comparison examples assume a second checkout containing the older C binaries and a sample corpus. You can substitute your own paths. The regular tests exercise all four formats, damaged input, Unicode names, duplicate files, parallel work, conversion and refusal to replace existing files. The optional large test writes a file over 4 GiB. Allow at least 12 GiB free. The GPU test checks for actual neural output and exact recovery, including the error shown without the model.

```powershell
cargo test --locked --bin kram
pwsh -NoProfile -File .\tests\regression.ps1
pwsh -NoProfile -File .\tests\regression.ps1 -Large -Neural
.\tests\compare.ps1 -Baseline '..\Kram Archiver\kram.exe' -InputPath '..\Kram Archiver\bench\corpus' -Mode balanced -Runs 6
.\tests\desktop.ps1 -Baseline '..\Kram Archiver\kramgui.exe'
```

The comparison uses a warm file cache, reverses the run order each time and includes process startup. It times both readers on the same archive. It checks the relative paths, lengths and SHA-256 hashes after cross-version extraction. Reported memory is for the CLI process on the host. It excludes GPU memory and the operating system's file cache.

Use `-Mode fast`, `-Mode max` or `-Mode neural` to change compression. For neural tests use a text file and a local model. Use `-Format zip`, `-Format rar` or `-Format arj` to measure other formats. Add `-Strict` to fail the run if a median time, a median memory peak or a compared binary size exceeds the C build. `-AsObject` returns the raw samples as well as medians.

The desktop test needs 64-bit PowerShell 7.4 or newer. It generates a temporary ZIP with 25,000 entries, opens each build in a hidden window, checks the list length and closes that window. It discards one warm-up per build and alternates the order for ten measured runs. If automatic updates are enabled, the test uses a short timeout to finish before an update check. Use `-Files 1000` if the list takes too long to load.

## Performance during the Rust conversion

These tests compared the C and Rust builds before the 1.1.0 version change. Both reported 1.0.7. Tests ran on Windows x64 with a Ryzen 9 9950X3D, 128 GiB of RAM and an RTX 5090. The C baseline is commit `7caebdf` built with MSVC. The Rust build used Rust 1.99.1 with MSVC and clang-cl for native libraries. Each pair shows the C result first and the Rust result second. Lower is better.

| Mode or format | Pack (ms) | Verify (ms) | Extract (ms) | Peak RAM during pack (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Fast | 170.8 to 151.5 | 60.9 to 55.6 | 334.0 to 322.3 | 108.7 to 94.5 |
| Balanced | 512.3 to 468.5 | 99.9 to 79.2 | 357.0 to 335.9 | 395.2 to 370.8 |
| Max | 714.7 to 658.0 | 99.3 to 80.7 | 377.4 to 348.1 | 442.4 to 402.4 |
| ZIP | 240.5 to 237.6 | 43.9 to 35.3 | 478.7 to 317.3 | 63.8 to 62.4 |
| ARJ | 188.7 to 161.1 | 50.4 to 38.8 | 511.0 to 322.4 | 60.6 to 57.3 |
| RAR | 416.8 to 410.2 | 63.7 to 53.8 | 549.9 to 342.5 | 140.6 to 122.4 |
| Neural | 8143.3 to 6071.7 | 4253.4 to 3430.5 | 4144.8 to 3319.9 | 525.2 to 513.3 |

The first six rows use the same 556 files (56,777,968 bytes) from the C benchmark corpus. Fast, Balanced and Max used 20 timed runs per build. ZIP, ARJ and RAR each used 16 in Balanced mode. Neural used four runs with a 1.08 MB English text file and Qwen2.5-0.5B in FP8 mode. Each time covers the entire command, including model loading for Neural. The table reports median times and the median peak working set.

The C and Rust archives in these seven cases matched byte for byte. Two additional GPU measurements sampled dedicated video memory about every 33 ms while packing. Both recorded 4,315.7 MiB for C and 4,251.7 MiB for Rust, plus 74 MiB shared in both builds.

We also tested large files and folders, duplicates, format edge cases and each of the six corpus subsets. Across all 41 input and mode combinations, both versions produced identical archives and restored files with matching SHA-256 hashes. Rust had a lower median time in 74 of 75 operation comparisons. Fast mode took 139.4 ms versus 137.5 ms in C on 293 small GZIP, PDF and ZIP test files. Two subsets used slightly more peak RAM in Balanced mode, up 0.15 MiB for Office documents and 1.32 MiB for text and code. Office documents in Fast mode used 0.92 MiB more peak private committed memory. These four cases include 20 runs per build. Small differences can vary from run to run.

Across ten timed launches per build, the time to load a ZIP with 24,749 rows at the top level fell from 353.14 to 42.29 ms. Peak working memory fell from 43.47 to 22.44 MiB. A second set of ten launches using the included PowerShell test measured 394.92 ms for C and 52.19 ms for Rust, with 43.46 MiB and 22.43 MiB respectively. Both tests timed startup through list layout in a hidden window, before drawing it on screen.

The Windows CLI shrank from 1,337,856 to 1,326,080 bytes, the desktop app from 2,066,944 to 1,637,888 bytes and the Explorer DLL from 163,840 to 35,328 bytes. These sizes exclude the optional NVIDIA libraries and models. The stripped Linux CLI went from 429,600 to 424,544 bytes. Linux compatibility was tested in a virtual machine. All timings above are from Windows.

## Build the Linux CLI

Use stable Rust and a C toolchain on x86-64 Linux with glibc. On Debian install `build-essential`, `liblzma-dev`, `libzstd-dev`, `zlib1g-dev` and `dpkg-dev`. The desktop app and the Explorer extension are Windows components.

```sh
make
make test
make deb
```

The build creates `kram` at the repository root. The `make deb` target packages that same CLI as `dist/kram_1.1.0_amd64.deb`.

## Source layout

The Rust modules are in `src`. The [previous C source](https://github.com/bommerts/KRAM-Archiver/tree/7caebdf7e18adedf722164b373908095db761174) remains available for comparison. The Windows build links the existing native BLAKE3, zlib, Zstandard and XZ Utils (liblzma) codec sources from vendor. Linux builds BLAKE3 and links the system compression libraries. The optional CUDA kernels are in src/neural/kernels.cu and are compiled by NVRTC when requested. The project keeps native data layouts and uses unsafe Rust at system and codec boundaries, in the application buffers and in several performance-sensitive loops.
