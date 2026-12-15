@echo off
if not defined VSCMD_VER (
    if exist "C:\Program Files\Microsoft Visual Studio\18\Enterprise\VC\Auxiliary\Build\vcvars64.bat" (
        call "C:\Program Files\Microsoft Visual Studio\18\Enterprise\VC\Auxiliary\Build\vcvars64.bat" >nul
    ) else if exist "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat" (
        call "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat" >nul
    ) else if exist "C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Auxiliary\Build\vcvars64.bat" (
        call "C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Auxiliary\Build\vcvars64.bat" >nul
    ) else if exist "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" (
        call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul
    ) else if exist "C:\Program Files\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" (
        call "C:\Program Files\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul
    ) else (
        echo ERROR: Visual Studio x64 Build Tools ^(vcvars64.bat^) not found.
        exit /b 1
    )
    if errorlevel 1 exit /b 1
)

mkdir vendor\lib 2>nul
if /I "%~1"=="lzma" goto build_lzma

echo [1/4] Building vendor/lib/blake3.lib ...
mkdir vendor\obj\blake3 2>nul
rem Keep the CPU dispatcher portable. Only the selected implementation may use AVX.
cl /nologo /c /O2 /MT /MP /Fovendor\obj\blake3\ vendor\blake3\blake3.c vendor\blake3\blake3_dispatch.c vendor\blake3\blake3_portable.c vendor\blake3\blake3_sse2.c vendor\blake3\blake3_sse41.c
if errorlevel 1 exit /b 1
cl /nologo /c /O2 /MT /arch:AVX2 /Fovendor\obj\blake3\ vendor\blake3\blake3_avx2.c
if errorlevel 1 exit /b 1
cl /nologo /c /O2 /MT /arch:AVX512 /Fovendor\obj\blake3\ vendor\blake3\blake3_avx512.c
if errorlevel 1 exit /b 1
lib /nologo /OUT:vendor\lib\blake3.lib vendor\obj\blake3\*.obj
if errorlevel 1 exit /b 1
if /I "%~1"=="blake3" exit /b 0

echo [2/4] Building vendor/lib/zlib.lib ...
mkdir vendor\obj\zlib 2>nul
cl /nologo /c /O2 /MT /MP /W0 /D_CRT_SECURE_NO_WARNINGS /Fovendor\obj\zlib\ vendor\zlib\adler32.c vendor\zlib\compress.c vendor\zlib\crc32.c vendor\zlib\deflate.c vendor\zlib\infback.c vendor\zlib\inffast.c vendor\zlib\inflate.c vendor\zlib\inftrees.c vendor\zlib\trees.c vendor\zlib\uncompr.c vendor\zlib\zutil.c
if errorlevel 1 exit /b 1
lib /nologo /OUT:vendor\lib\zlib.lib vendor\obj\zlib\*.obj
if errorlevel 1 exit /b 1

echo [3/4] Building vendor/lib/zstd.lib ...
mkdir vendor\obj\zstd 2>nul
cl /nologo /c /O2 /MT /MP /W0 /DZSTD_MULTITHREAD /DXXH_NAMESPACE=ZSTD_ /Ivendor\zstd /Ivendor\zstd\common /Fovendor\obj\zstd\ vendor\zstd\common\*.c vendor\zstd\compress\*.c vendor\zstd\decompress\*.c
if errorlevel 1 exit /b 1
lib /nologo /OUT:vendor\lib\zstd.lib vendor\obj\zstd\*.obj
if errorlevel 1 exit /b 1

:build_lzma
echo [4/4] Building vendor/lib/lzma.lib ...
mkdir vendor\obj\lzma 2>nul
rem x64 supports fast unaligned word comparisons in the LZMA match finder.
cl /nologo /c /O2 /MT /MP /W0 /DNDEBUG /DTUKLIB_FAST_UNALIGNED_ACCESS=1 /arch:AVX2 /DHAVE_CONFIG_H=1 /DLZMA_API_STATIC /DLZMA_SYS_ENABLE_THREADS=1 /Ivendor\lzma /Ivendor\lzma\liblzma\api /Ivendor\lzma\liblzma\common /Ivendor\lzma\liblzma\lzma /Ivendor\lzma\liblzma\lz /Ivendor\lzma\liblzma\check /Ivendor\lzma\liblzma\delta /Ivendor\lzma\liblzma\rangecoder /Ivendor\lzma\liblzma\simple /Ivendor\lzma\common /Fovendor\obj\lzma\ vendor\lzma\liblzma\common\*.c vendor\lzma\liblzma\lzma\fastpos_table.c vendor\lzma\liblzma\lzma\lzma*.c vendor\lzma\liblzma\lz\*.c vendor\lzma\liblzma\check\check.c vendor\lzma\liblzma\check\crc32_fast.c vendor\lzma\liblzma\check\crc64_fast.c vendor\lzma\liblzma\check\sha256.c vendor\lzma\liblzma\delta\*.c vendor\lzma\liblzma\rangecoder\price_table.c vendor\lzma\liblzma\simple\*.c vendor\lzma\common\tuklib_cpucores.c vendor\lzma\common\tuklib_physmem.c
if errorlevel 1 exit /b 1
lib /nologo /OUT:vendor\lib\lzma.lib vendor\obj\lzma\*.obj
if errorlevel 1 exit /b 1
type nul >vendor\obj\lzma\fast_match.ok
if /I "%~1"=="lzma" exit /b 0

echo ALL 4 PURE C VENDOR LIBS BUILT OK!
