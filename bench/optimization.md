# Kram on Windows, December 24, 2026

The original Windows x64 build of Kram 1.3.0 at commit b8953c7 is the baseline. Both the portable and shared builds use Rust and keep that version. Published packages are unchanged.

## Portable desktop and command line

The portable build measured at aa2aff3 produced one `kram.exe` at 1,388,544 bytes. That is 53.1% smaller than the original two EXEs together (2,963,456 bytes) and 15.3% smaller than the original desktop EXE alone. The combined EXE is 4.8% larger than the old CLI alone. Neither Kram DLL is required. This comparison excludes optional Explorer and NVIDIA components. The subsequent change to open the desktop without a console brought the EXE to 1,389,056 bytes.

For the portable test, `git archive 125c56f src vendor` supplied 410 files (8,479,012 bytes on this machine). The original installed binaries matched the baseline SHA-256 hashes. The comparison used Balanced KRM with 16 paired runs. Both versions restored each other's archives with matching file names and SHA-256 hashes.

| Measure | Original | Portable | Change |
| --- | ---: | ---: | ---: |
| Compression time | 261.13 ms | 172.84 ms | 51.1% more throughput |
| Peak RAM while compressing | 169.88 MiB | 80.98 MiB | 52.3% less |
| Archive size | 1,391,768 bytes | 1,462,808 bytes | 5.1% larger |
| Verification time | 46.54 ms | 51.39 ms | 10.4% longer |
| Extraction time | 189.00 ms | 124.66 ms | 34.0% shorter |

Verification and extraction peaked near 20 MiB each, up from about 15 MiB. These increases and the slower verification kept this run from passing the optional strict check. In ten desktop runs the ZIP list opened in 52.50 ms versus 45.21 ms originally, and sorting took 6.73 ms versus 14.61 ms per click.

The remaining sections describe the shared-engine build at 125c56f. Its measurements cover a wider range of workloads.

## Balanced KRM on 556 mixed files

The input contained 56,777,968 bytes (54.15 MiB). The figures below are medians from 24 timed runs of each build. Throughput measures the amount of input handled per second. A 50% increase in throughput means one-third less time for the same work.

| Measure | Original | Updated | Change |
| --- | ---: | ---: | ---: |
| Compression throughput | 113.87 MiB/s | 182.52 MiB/s | +60.3% |
| Compression time | 475.51 ms | 296.66 ms | -37.6% |
| Verification time | 76.14 ms | 54.49 ms | -28.4% |
| Extraction time | 264.31 ms | 198.37 ms | -25.0% |
| Peak RAM while compressing | 353.73 MiB | 160.04 MiB | -54.8% |
| Peak committed memory while compressing | 464.71 MiB | 221.86 MiB | -52.3% |
| Archive size | 14,209,971 bytes | 14,425,311 bytes | +1.5% |
| Windows programs and libraries | 2,999,808 bytes | 1,490,432 bytes | -50.3% |

All 24 pairs cleared both the throughput and memory goals. Even the smallest throughput gain was 53.0%, and the smallest peak RAM reduction was 52.2%.

The comparison script also checks for regressions in each individual measurement. Verification peak commit changed from 67.81 to 70.22 MiB and extraction peak RAM from 52.82 to 53.40 MiB. Those increases kept the mixed test from passing the optional strict check.

Balanced uses shorter compression searches and processes more of the work concurrently. It can produce larger archives. For this input, Fast and Max produced byte-identical archives across builds. The 50% targets apply to the primary workload and combined size. Some individual tasks took longer or used more RAM.

On Kram source and codec files, throughput rose 59.1% and peak RAM fell 54.8%. That archive was 6.2% larger. Media alone compressed faster but raised peak RAM from 36.90 to 47.82 MiB. Verification and extraction use different buffers. Their memory use did not fall by half.

## What changed on disk

| Windows file | Original bytes | Updated bytes | Reduction |
| --- | ---: | ---: | ---: |
| kram.exe | 1,324,544 | 44,032 | 96.7% |
| kramgui.exe | 1,638,912 | 496,640 | 69.7% |
| KramShellExt.dll | 36,352 | 36,352 | 0.0% |
| KramEngine.dll | 0 | 913,408 | New shared library |
| Total | 2,999,808 | 1,490,432 | 50.3% |

These timings and the 50.3% size reduction are for the shared-engine build (`.\build.ps1 -Shared`). Keep KramEngine.dll beside both programs in that build. The total includes one copy of the shared codecs and the Explorer extension. The unchanged optional NVIDIA runtime and model are excluded from both builds.

If you only use one program, the desktop app plus its engine takes 1,410,048 bytes (14.0% smaller), and the CLI plus its engine takes 957,440 bytes (27.7% smaller).

## Desktop

The [desktop test](../tests/desktop.ps1) opened a ZIP containing 25,000 entries. It checked 24,749 visible rows and four changes in sort direction per run. These are medians for 20 runs. Opening ends when the list is ready and excludes screen painting.

| Measure | Original | Updated | Change |
| --- | ---: | ---: | ---: |
| Open list | 49.67 ms | 44.91 ms | -9.6% |
| Sort by name, per click | 15.71 ms | 5.19 ms | -67.0% |
| Peak RAM | 20.86 MiB | 19.49 MiB | -6.6% |

## Results by workload

Compression was faster on 18 of 19 inputs. NeuralGPU compression took 0.6% longer. Peak RAM rose during compression in eight cases. The desktop test retained only the medians.

Speed is original time divided by updated time. Above 1.00x is faster. Peak RAM shows original / updated MiB during compression. Archive change is the difference in output size. Rows use Balanced KRM unless otherwise marked.

| Input | Pairs | Compress | Verify | Extract | Peak RAM | Archive change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Mixed, Balanced | 24 | 1.603x | 1.397x | 1.332x | 353.7 / 160.0 | +1.5% |
| Mixed, Fast | 6 | 1.060x | 1.079x | 1.310x | 86.1 / 85.0 | Identical |
| Mixed, Max | 6 | 1.071x | 1.383x | 1.226x | 378.0 / 378.7 | Identical |
| Kram source and codecs | 8 | 1.591x | 0.991x | 1.471x | 166.6 / 75.3 | +6.2% |
| Nested Office documents | 4 | 1.641x | 0.970x | 1.067x | 37.9 / 38.3 | +0.4% |
| Media assets | 4 | 1.690x | 1.185x | 1.109x | 36.9 / 47.8 | +0.7% |
| Tables, logs and XML | 4 | 1.682x | 0.973x | 0.960x | 28.6 / 29.7 | +0.3% |
| Text and code | 6 | 1.631x | 1.009x | 1.440x | 168.9 / 80.9 | +6.8% |
| Backup versions | 4 | 1.229x | 1.026x | 1.437x | 18.3 / 18.4 | Identical |
| Numbers and binaries | 4 | 1.795x | 0.995x | 1.001x | 130.2 / 74.1 | +1.5% |
| Deflate test cases | 6 | 3.756x | 1.071x | 1.803x | 80.6 / 59.4 | -1.1% |
| UTF-16 hex, 96 MiB | 6 | 1.178x | 1.147x | 1.333x | 190.6 / 83.3 | -2.8% |
| Random, 96 MiB | 6 | 1.019x | 1.938x | 1.127x | 112.8 / 50.1 | Identical |
| Repeated, 96 MiB | 5 | 1.283x | 0.956x | 0.948x | 161.0 / 53.0 | -2.4% |
| One edit, 96 MiB | 5 | 1.287x | 0.978x | 1.005x | 161.4 / 53.0 | -2.6% |
| Mixed, ZIP | 6 | 1.145x | 1.014x | 1.806x | 61.3 / 65.3 | Identical |
| Mixed, RAR | 6 | 1.010x | 0.981x | 1.866x | 120.2 / 100.4 | Identical |
| Mixed, ARJ | 6 | 1.160x | 0.960x | 1.663x | 56.8 / 61.9 | Identical |
| NeuralGPU, README | 4 | 0.994x | 1.007x | 0.974x | 506.3 / 506.6 | Identical |

## How the tests ran

- Windows 11 Pro x64 on an AMD Ryzen 9 9950X3D with 16 cores and 32 logical processors. The neural test used a GeForce RTX 5090 and the local Qwen2.5-0.5B model.
- [The comparison script](../tests/compare.ps1) discards one warm-up and alternates the order of the two builds. Each time includes process startup and file access with a warm cache. Both readers verify and extract the original archive. Neural times include loading the model.
- Memory is the median of process peaks reported by Windows. RAM uses the peak working set. Commit uses peak committed bytes. Neither figure measures GPU memory or the system file cache.
- Each build verified and unpacked the other build's archive for every workload. All relative paths, lengths and SHA-256 hashes matched. Identical means the packed files also matched byte for byte.
- The mixed set contains the six groups from Office documents through numbers and binaries. Additional inputs include the 410 files in src and vendor and 293 Deflate fixtures. The large synthetic files use UTF-16 hex, random bytes, a repeated 8 MiB block, and a one-bit edit within those repeats.
- The [regression suite](../tests/regression.ps1) covered damaged data, no-overwrite behavior, over 4 GiB of input, GPU restore and CPU fallback. Separate fault-injection tests interrupted small writes in all four formats. No partial file remained. Windows may show the new name to folder monitors while Kram still holds a small file open exclusively. Kram clears [delete on close](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddk/ns-ntddk-_file_disposition_information_ex) after the complete write.
- All 68 unit tests passed in debug and release builds. The Windows standalone build verified the same mixed archive. The Linux CLI passed a cross-compile check and was not run.
- The local results_rust.json file contains 720 command-line samples from 360 paired timings, the desktop medians and binary hashes. The Windows build and test commands are in the [README](../README.md).
