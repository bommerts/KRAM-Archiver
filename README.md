# KRAM Archiver 1.2.0

KRAM creates, opens, verifies and converts KRAM, ZIP, RAR and ARJ archives. Version 1.2.0 speeds up packing and extraction and uses less memory on large folders. You can open existing KRAM v3 archives without converting them.

## Downloads

| Platform | Release file |
| --- | --- |
| Windows 10 or 11, x64 with AVX2 | [KRAM-Setup-1.2.0-x64.exe](https://github.com/bommerts/KRAM-Archiver/releases/download/v1.2.0/KRAM-Setup-1.2.0-x64.exe) |
| Debian or Ubuntu, amd64 | [kram_1.2.0_amd64.deb](https://github.com/bommerts/KRAM-Archiver/releases/download/v1.2.0/kram_1.2.0_amd64.deb) |
| SHA-256 checksums | [SHA256SUMS.txt](https://github.com/bommerts/KRAM-Archiver/releases/download/v1.2.0/SHA256SUMS.txt) |

**Windows** users can run the installer over the previous release. It keeps the same installation folder, Explorer integration and settings. Launch **KRAM Archiver** from Start or run `kramgui.exe`. Use `kram.exe` in a terminal. The installer offers Explorer commands, file associations, a PATH entry and a desktop shortcut.

This release is unsigned. To upgrade from an unsigned version, download the installer from [GitHub Releases](https://github.com/bommerts/KRAM-Archiver/releases/latest) and run it manually. Windows may show an unknown publisher warning. You can compare `Get-FileHash .\KRAM-Setup-1.2.0-x64.exe` with the published SHA-256 checksum.

**Debian and Ubuntu** users can install the command line with the package manager.

```sh
sudo apt install ./kram_1.2.0_amd64.deb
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

If clang-cl is available in the bin directory under `LLVM_HOME`, `%LOCALAPPDATA%\Programs\LLVM` or `%ProgramFiles%\LLVM`, the build uses it for liblzma, the zlib Deflate match search and the Zstandard optimal parser. It uses MSVC for the rest of the native code. Without clang-cl, all native libraries use MSVC. The compiler choice affects throughput and binary sizes.

To produce `dist/KRAM-Setup-1.2.0-x64.exe`, use Inno Setup 6 and run `.\build.ps1 -Installer`. This command rebuilds the programs and checks their versions before packaging them.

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

## Windows performance in 1.2.0

We compared the [optimized Rust build](https://github.com/bommerts/KRAM-Archiver/commit/92ea045bfca79722d30bd1d99e38c92f8d34e7d7) before its version changed to 1.2.0 with the [previous C implementation](https://github.com/bommerts/KRAM-Archiver/tree/7caebdf7e18adedf722164b373908095db761174). Each pair shows **C / Rust**. Lower is better. The medians include program startup and the verification that runs during KRAM packing.

| Mode or format | Pack (ms) | Verify (ms) | Extract (ms) | Peak RAM during pack (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Fast | 171.3 / 153.3 | 58.7 / 53.7 | 327.1 / 275.1 | 108.2 / 85.3 |
| Balanced | 518.6 / 474.3 | 97.8 / 75.7 | 363.6 / 294.3 | 391.6 / 347.4 |
| Max | 689.6 / 659.6 | 96.4 / 76.7 | 362.2 / 301.8 | 443.3 / 378.9 |
| ZIP | 236.2 / 217.2 | 38.4 / 31.2 | 419.1 / 284.2 | 63.3 / 60.9 |
| ARJ | 177.2 / 152.3 | 44.0 / 34.3 | 433.2 / 292.5 | 59.9 / 56.6 |
| RAR | 395.0 / 357.5 | 57.3 / 48.4 | 445.1 / 295.8 | 136.0 / 116.2 |
| NeuralGPU | 7442.4 / 5763.1 | 4171.3 / 3346.5 | 4409.2 / 3497.3 | 522.5 / 511.1 |

The first six rows use 556 files (56,777,968 bytes) and ten runs per build. ZIP, ARJ and RAR use Balanced mode. We ran the Windows x64 tests on a Ryzen 9 9950X3D with 128 GiB of RAM and an RTX 5090, using Rust 1.99.1, MSVC and clang-cl.

The NeuralGPU row uses four runs per build on 1,080,781 bytes of English text with Qwen2.5-0.5B. Times include loading the model. Two additional packing runs per build sampled GPU memory about every 33 ms. Median peak dedicated GPU memory fell from 4,315.7 to 4,251.7 MiB. Shared GPU memory was 74 MiB in both builds.

Across 36 combinations of input, mode and format, the two programs produced byte-identical archives. Each restored the other's archives with matching paths, sizes and SHA-256 hashes. Rust had lower medians for 89 of 92 command timings, 88 of 92 peak working sets and all 92 peak private memory measurements. The three slower commands were faster on repeat. Fast text verification was 0.76 ms faster in one series and 0.34 ms slower in another. Three peak working sets remained up to 0.38 MiB higher on repeat.

For a ZIP with 24,749 top-level rows, median desktop startup through list layout fell from 374.90 to 43.43 ms over ten runs per build. Peak RAM fell from 41.66 to 20.84 MiB. This test uses a hidden window and excludes the first screen paint.

## Build the Linux CLI

Use stable Rust and a C toolchain on x86-64 Linux with glibc. On Debian install `build-essential`, `liblzma-dev`, `libzstd-dev`, `zlib1g-dev` and `dpkg-dev`. The desktop app and the Explorer extension are Windows components.

```sh
make
make test
make deb
```

The build creates `kram` at the repository root. The `make deb` target packages that same CLI as `dist/kram_1.2.0_amd64.deb`.

## Source layout

The Rust modules are in `src`. The [previous C source](https://github.com/bommerts/KRAM-Archiver/tree/7caebdf7e18adedf722164b373908095db761174) remains available for comparison. The Windows build links the existing native BLAKE3, zlib, Zstandard and XZ Utils (liblzma) codec sources from vendor. Linux builds BLAKE3 and links the system compression libraries. The optional CUDA kernels are in src/neural/kernels.cu and are compiled by NVRTC when requested. The project keeps native data layouts and uses unsafe Rust at system and codec boundaries, in the application buffers and in several performance-sensitive loops.
