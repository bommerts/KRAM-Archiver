# KRAM Archiver 1.6.1

KRAM creates, opens, verifies and converts KRAM, ZIP, RAR and ARJ archives and ISO disc images. Version 1.6.1 adds KRAM Archiver to the Windows **Open with** list for ISO files without changing your default app. Existing KRAM v3 archives still open directly.

## Downloads

| Platform | Release file |
| --- | --- |
| Windows 10 or 11, x64 with AVX2 | [KRAM-Setup-1.6.1-x64.exe](https://github.com/bommerts/KRAM-Archiver/releases/download/v1.6.1/KRAM-Setup-1.6.1-x64.exe) |
| Debian or Ubuntu, amd64 | [kram_1.6.1_amd64.deb](https://github.com/bommerts/KRAM-Archiver/releases/download/v1.6.1/kram_1.6.1_amd64.deb) |
| SHA-256 checksums | [SHA256SUMS.txt](https://github.com/bommerts/KRAM-Archiver/releases/download/v1.6.1/SHA256SUMS.txt) |
| Signed Windows update manifest | [KRAM-Update-x64.txt](https://github.com/bommerts/KRAM-Archiver/releases/download/v1.6.1/KRAM-Update-x64.txt) |

**Windows** users can run the installer over the previous release. It keeps the same installation folder, Explorer integration and settings. Launch **KRAM Archiver** from Start or run `kramgui.exe`. Use `kram.exe` in a terminal. The installer offers Explorer commands, file associations, a PATH entry and a desktop shortcut.

If you have 1.3.1 or earlier, download and run this installer manually once. The update manifest is signed. The installer itself has no Windows publisher signature. Windows may show an unknown publisher warning. You can compare `Get-FileHash .\KRAM-Setup-1.6.1-x64.exe` with the published SHA-256 checksum.

**Debian and Ubuntu** users can install the command line with the package manager.

```sh
sudo apt install ./kram_1.6.1_amd64.deb
kram --version
```

## Windows desktop

![KRAM desktop with the archive list, file details and preview](docs/screenshot.png)

Open Settings with `Ctrl+,` to change the theme, default archive extension, update checks and Explorer options. Preferences are stored under `HKCU\Software\KRAM`. Use **Help > Check for Updates** to check manually even when automatic updates are off.

With **Automatic updates** on, KRAM checks at startup, at most once a day, downloads a verified new installer and asks before installing and restarting. You can defer the update or dismiss it. An interrupted download continues at the next start. KRAM keeps one installer (about 3 MB) in your temporary folder for up to 14 days, and deletes it when a newer version replaces it or when you turn automatic updates off. The installer updates the installed desktop app. It leaves any standalone copy in place. Versions through 1.3.1 require a manual upgrade to 1.3.2 or later.

KRAM checks the release manifest against its built-in public key, then checks the x64 installer's name, version, length and SHA-256 hash. It checks the file again when you choose **Install Now**. A missing manifest leaves only **View release**. Verification failures block installation. If KRAM itself has a trusted Windows publisher signature, the installer must also match that publisher. A signed manifest does not remove Windows' unknown publisher warning.

## Archive files

Drag files into Kram, open a folder in the desktop app, or use the CLI. With no explicit mode Kram chooses Balanced. The destination extension selects the format. Use a new filename for each archive and an empty folder for each extraction.

```powershell
.\kram.exe pack .\documents .\backup.krm --mode balanced
.\kram.exe info .\backup.krm
.\kram.exe verify .\backup.krm
.\kram.exe unpack .\backup.krm .\restored
.\kram.exe convert .\backup.krm .\backup.zip
```

`verify`, `info` and `unpack` also take several archives. For many small ones, a single command is much faster than a loop.

```powershell
.\kram.exe verify .\backups\*.krm
.\kram.exe unpack .\january.zip .\february.rar .\restored
```

With several archives, `unpack` puts each one in its own new subfolder, here `restored\january` and `restored\february`. It never adds to a folder that already exists. A failure does not stop the other archives, and the exit code is 0 only if all of them succeeded. You can use `*` and `?` in a file name, but not in a folder name. A pattern that finds a single archive works like the name of that archive.

Use Fast when time matters most. Max spends more CPU time searching for a smaller archive. Neural can use a supported NVIDIA GPU to compress text. If the stored result uses NeuralGPU, recovery requires a compatible GPU and the matching model. For an archive you must be able to open on a CPU alone, choose Fast, Balanced or Max.

Before removing any originals, verify your archive and check the restored files. If extraction is interrupted, files that were already restored can remain in the destination. Kram represents files by their relative paths. Empty subfolders have no entries. Links and junctions inside a selection are rejected.

## ISO disc images

With Explorer integration enabled, right-click an `.iso` file in Windows and choose **Open with > KRAM Archiver**. You can browse, preview and extract files without mounting the disc. KRAM leaves your existing ISO default and Windows Mount in place.

To make a data disc, choose **ISO** in Pack or Convert, use an `.iso` destination, or specify `--format iso`.

```sh
kram info disc.iso
kram verify disc.iso
kram unpack disc.iso ./restored
kram pack ./photos photos.iso
kram convert photos.iso photos.zip
kram convert backup.zip backup.iso --split 2G
kram verify backup.iso.001
```

- KRAM reads ISO 9660, Joliet, Rock Ridge names and UDF images with a physical partition and optional metadata partition. It skips symbolic links and special files. Use a short destination folder on Windows if the image has deep paths.
- New images are **uncompressed, non-bootable ISO 9660 data discs**. Joliet preserves Unicode names up to 103 UTF-16 units per component. Older readers may limit names to 64 units or show short aliases. Conversion copies regular files and omits boot records, permissions and empty folders. Keep the original ISO if you need a bootable disc.
- Verification reads every regular file and checks the disc structure. KRAM also stores and checks CRC32 values for files in its own images. Without those checksums, a readable file can still contain changed data.
- Keep numbered parts together. KRAM reads them as one image. Use a single file when you plan to mount the ISO.

All five formats support split archives. Use `--split` or `-s` on the command line, or **Split into Volumes** in the Windows Pack and Convert dialogs.

## Memory and temporary space

Kram limits how much work it queues based on available memory. Large jobs switch to block compression above 64 MiB of input or 4,096 files. Folder batches can share repeated bytes. Oversized files stream through smaller blocks. ZIP packs and checks files of 4 MiB and more in small pieces, while RAR and ARJ load each file as a whole. The compression and extraction queues use a fixed maximum number of workers and release completed output in order. The scheduling budget is separate from codec buffers, file metadata, GPU memory and the optional model.

For smaller .krm jobs, checking and extracting keep the largest block in memory, plus up to a quarter of free memory (64 to 512 MiB) for the other blocks. This avoids unpacking the same data again for every file.

Packing a smaller .krm job also opens the ZIP, gzip, PNG and PDF data inside your files, because the contents pack better. They stay in memory until the archive is ready. One file can take 64 MiB plus 64 times its size for this. All files together can take 512 MiB plus 64 times their size, but at most half of the free memory. Whatever does not fit is packed as it is. A folder with many large pictures can therefore give a bigger archive on a PC that is short of memory.

A large single file that fits in one batch is written directly. For multi-batch jobs, leave room beside the output for up to twice the compressed size. Conversion also needs temporary room for the extracted files. The verification and comparison scripts use unique temporary directories and remove them when finished.

Big files in RAR archives are checked and written while they are decoded, so each needs one and a half dictionaries plus up to 16 MiB of memory instead of room for the whole file. Files in solid RAR archives are still held whole.

## Optional NVIDIA support

Kram dynamically loads the NVIDIA driver, NVRTC 12 with its built-ins, and cuBLASLt 12. On Windows, put the NVRTC and cuBLASLt files in a cuda_rt folder beside the executable. Kram does not look for them anywhere else. CPU operations work without them. Kram looks for a local snapshot of Qwen/Qwen2.5-0.5B by default. Install the matching model separately in the usual Hugging Face cache. No model or GPU library is included in the application binaries.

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

The default Windows build creates **one portable `kram.exe`** in the project root. Copy just that file. Double-click it to open the desktop, or pass an archive or folder to open it directly. Windows 11 24H2 and later [skip creating a console window](https://learn.microsoft.com/en-us/windows/console/console-allocation-policy) when launched from Explorer. On older versions of Windows, a console may briefly appear.

PowerShell and Command Prompt wait for commands such as `.\kram.exe --help` to finish. In PowerShell, use `$version = .\kram.exe --version` to capture output and `$LASTEXITCODE` to check the result. To open the desktop and keep using the prompt, run `Start-Process .\kram.exe`.

`.\build.ps1 -Standalone` selects the same portable build. It uses the runtime included with Windows and needs neither Kram DLL. NeuralGPU still needs its optional NVIDIA libraries and model. For Windows 11 top-level Explorer menus, use the installer.

Use `.\build.ps1 -Shared` to build the installer's split layout in the project root. Keep `KramEngine.dll` beside `kramgui.exe` and `kram.exe` in that layout. Explorer loads `KramShellExt.dll` separately.

If clang-cl is available in the bin directory under `LLVM_HOME`, `%LOCALAPPDATA%\Programs\LLVM` or `%ProgramFiles%\LLVM`, the build uses it for liblzma, the zlib Deflate match search and selected Zstandard encoders. It uses MSVC for the rest of the native code. Without clang-cl, all native libraries use MSVC. The compiler choice affects throughput and binary sizes.

To produce `dist/KRAM-Setup-1.6.1-x64.exe`, use Inno Setup 6 and run `.\build.ps1 -Installer`. This command rebuilds the programs and checks their versions before packaging them.

For a Windows release, run `.\build.ps1 -Installer -SignUpdate` under the Windows account holding the KRAM release key. Verify the final installer with `.\packaging\windows\update-manifest.ps1 -Verify`. Commit `dist/KRAM-Update-x64.txt` with the two packages and their updated `SHA256SUMS.txt`, then create and publish the release tag with all four files.

The signing script uses the non-exportable Windows user key `KRAM.Archiver.Release.v1` (ECDSA P-256). Only its public key belongs in `resources/update-public-key.bin`. Keep the signing profile available. Losing the key requires a manual upgrade to a build that trusts a replacement. The `-InitializeKey` option is for initial provisioning only.

The target directory is Cargo's build cache. The script does not register Explorer commands, install a package or change your default archive handler. The shell package assets are in shell_pkg.

## Test the Windows build

The comparison examples assume a separate folder containing the baseline programs and a sample corpus. You can substitute your own paths. The regular tests exercise all five formats, damaged input, Unicode names, duplicate files, parallel work, conversion and refusal to replace existing files. The optional large test writes a file over 4 GiB. Allow at least 12 GiB free. The GPU test checks for actual neural output and exact recovery, including the error shown without the model.

```powershell
cargo test --release --locked --bin kram --features standalone
pwsh -NoProfile -File .\tests\regression.ps1
pwsh -NoProfile -File .\tests\regression.ps1 -Large -Neural
.\tests\compare.ps1 -Baseline '..\baseline\kram.exe' -InputPath '..\baseline\bench\corpus' -Mode balanced -Runs 6
.\tests\desktop.ps1 -Combined -Sort
.\tests\desktop.ps1 -Combined -Baseline '..\baseline\kramgui.exe' -Sort
```

The comparison uses a warm file cache, reverses the run order each time and includes process startup. It times both readers on the same archive. It checks the relative paths, lengths and SHA-256 hashes after cross-version extraction. Reported memory is for the CLI process on the host. It excludes GPU memory and the operating system's file cache.

Use `-Mode fast`, `-Mode max` or `-Mode neural` to change compression. For neural tests use a text file and a local model. Use `-Format zip`, `-Format rar` or `-Format arj` to measure other formats. The total counts the shared engine once. Add `-Strict` to fail the run if a median time, a median memory peak, a comparable binary size or the total size exceeds the baseline. `-AsObject` returns the raw samples as well as medians.

The desktop test needs 64-bit PowerShell 7.4 or newer. In combined mode it also checks an ISO with the same files outside the timed runs. It generates a temporary ZIP with 25,000 entries, opens each build in a hidden window, checks the list length and closes that window. It discards one warm-up per build and alternates the order for ten measured runs. Add `-Sort` to time four clicks on the Name column per run and verify that the preview changes with the order. If automatic updates are enabled, the test uses a short timeout to finish before an update check. Use `-Files 1000` if the list takes too long to load.

`tests/installer.ps1` and `tests/package.sh` test the finished packages in `dist` on a throwaway machine because they replace and remove the installed KRAM.

## Published Windows 1.3.0 performance

We tested the Windows x64 binaries packaged in 1.3.0 against the [previous C implementation](https://github.com/bommerts/KRAM-Archiver/tree/7caebdf7e18adedf722164b373908095db761174). The tests ran on a Ryzen 9 9950X3D with 128 GiB of RAM and an RTX 5090. We built with Rust 1.99.1, MSVC and clang-cl.

Each pair shows **C / Rust**. Lower is better. Times are medians from process startup through exit. KRAM packing includes its built-in verification. The first six rows use 556 files totaling 56,777,968 bytes, with ten runs per build. ZIP, ARJ and RAR use Balanced mode.

| Mode or format | Pack (ms) | Verify (ms) | Extract (ms) | Peak RAM during pack (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Fast | 181.3 / 171.5 | 62.1 / 56.7 | 330.9 / 274.5 | 108.8 / 85.6 |
| Balanced | 601.2 / 513.2 | 104.5 / 84.8 | 366.9 / 297.3 | 385.3 / 348.6 |
| Max | 727.7 / 668.1 | 104.2 / 84.2 | 366.1 / 308.2 | 443.0 / 373.2 |
| ZIP | 265.2 / 249.6 | 44.7 / 34.5 | 474.6 / 305.1 | 62.8 / 61.0 |
| ARJ | 199.7 / 175.5 | 50.2 / 38.1 | 442.0 / 300.2 | 60.8 / 56.3 |
| RAR | 361.0 / 331.6 | 67.3 / 54.6 | 416.0 / 275.2 | 145.0 / 118.4 |
| NeuralGPU | 7881.7 / 5802.6 | 4259.4 / 3360.0 | 4131.0 / 3252.0 | 522.6 / 511.0 |

### Fast text verification

On 340 text and code files, three independent 50-pair series took 22.29 / 20.89 ms, 25.47 / 23.59 ms and 29.93 / 28.34 ms. Both programs read the same archive in each series. C wrote the first two archives and Rust wrote the third. In two more tests we rotated C, 1.2.0 and 1.3.0 through all six launch orders for 180 rounds each. The 1.3.0 medians were 1.68 and 1.10 ms faster than C, and 0.67 and 0.65 ms faster than 1.2.0. Startup alone still favored C.

The 50-pair test on the Rust archive was noisy enough that its estimated 95% interval included a tie. We ran 300 more pairs per archive writer. Verification took 21.72 / 20.12 ms on the C archive and 21.48 / 19.82 ms on the Rust archive. The 95% intervals for the Rust lead were 1.42 to 1.82 ms and 1.44 to 1.90 ms. We calculated them by resampling complete two-pair cycles of alternating launch order 5,000 times. These results describe this machine and these inputs.

### Peak working set

These medians come from separate 20-pair repeats. The structured folder contains CSV, JSON lines, an access log and XML.

| Operation | C (MiB) | Rust (MiB) |
| --- | ---: | ---: |
| Structured files, Balanced verify | 22.98 | 11.09 |
| Structured files, Max verify | 22.64 | 11.05 |
| All 556 files, Fast extract | 58.17 | 54.20 |

### Other results

The main sweep covered 36 combinations of input, mode and format. Rust had lower medians for 91 of 92 timings, all 92 peak working sets and all 92 peak private memory measurements. Fast backup verification took 18.81 / 18.99 ms in the first series and 18.79 / 18.51 ms on repeat. In a further 300 pairs, backup verification took 18.15 / 17.83 ms. Balanced packing of 293 Deflate test files was faster in the main sweep, slower by 6.31 ms on a 20-pair repeat and faster by 19.39 ms in another 32 pairs.

All 36 main comparisons produced byte-identical archives. Both readers restored matching relative paths, lengths and SHA-256 hashes. The same checks passed between 1.2.0 and 1.3.0 in all three KRAM CPU modes, ZIP, ARJ, RAR and NeuralGPU.

For **NeuralGPU**, we ran four pairs on 1,080,781 bytes of English text using Qwen2.5-0.5B. Times include model loading. Two additional packing runs per build sampled GPU memory about every 33 ms. Median peak dedicated GPU memory was 4,315.7 / 4,251.7 MiB. Shared GPU memory was 74 MiB in both programs.

The **desktop app** opened a ZIP with 24,749 top-level rows and laid out the list in 446.42 / 49.68 ms with a peak working set of 41.71 / 20.84 MiB. These medians cover ten pairs with a hidden window and exclude the first screen paint.

## Build the Linux CLI

Use stable Rust and a C toolchain on x86-64 Linux with glibc. On Debian install `build-essential`, `liblzma-dev`, `libzstd-dev`, `zlib1g-dev` and `dpkg-dev`. The desktop app and the Explorer extension are Windows components.

```sh
make
make test
make deb
```

The build creates `kram` at the repository root. The `make deb` target packages that same CLI as `dist/kram_1.6.1_amd64.deb`.

## Source layout

The Rust modules are in `src`. The [previous C source](https://github.com/bommerts/KRAM-Archiver/tree/7caebdf7e18adedf722164b373908095db761174) remains available for comparison. The Windows build links the existing native BLAKE3, zlib, Zstandard and XZ Utils (liblzma) codec sources from vendor. Linux builds BLAKE3 and links the system compression libraries. The optional CUDA kernels are in src/neural/kernels.cu and are compiled by NVRTC when requested. The project keeps native data layouts and uses unsafe Rust at system and codec boundaries, in the application buffers and in several performance-sensitive loops.
