//! Shared bindings for the C runtime and compression libraries.
use crate::*;
pub(crate) type _iobuf = c_void;
pub(crate) type lzma_allocator = c_void;
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ZSTD_inBuffer_s {
    pub(crate) src: *mut c_void,
    pub(crate) size: usize,
    pub(crate) pos: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ZSTD_outBuffer_s {
    pub(crate) dst: *mut c_void,
    pub(crate) size: usize,
    pub(crate) pos: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct blake3_chunk_state {
    pub(crate) cv: [u32; 8],
    pub(crate) chunk_counter: u64,
    pub(crate) buf: [u8; 64],
    pub(crate) buf_len: u8,
    pub(crate) blocks_compressed: u8,
    pub(crate) flags: u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct blake3_hasher {
    pub(crate) key: [u32; 8],
    pub(crate) chunk: blake3_chunk_state,
    pub(crate) cv_stack_len: u8,
    pub(crate) cv_stack: [u8; 1760],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct lzma_block {
    pub(crate) version: u32,
    pub(crate) header_size: u32,
    pub(crate) check: i32,
    pub(crate) compressed_size: u64,
    pub(crate) uncompressed_size: u64,
    pub(crate) filters: *mut lzma_filter,
    pub(crate) raw_check: [u8; 64],
    pub(crate) reserved_ptr1: *mut c_void,
    pub(crate) reserved_ptr2: *mut c_void,
    pub(crate) reserved_ptr3: *mut c_void,
    pub(crate) reserved_int1: u32,
    pub(crate) reserved_int2: u32,
    pub(crate) reserved_int3: u64,
    pub(crate) reserved_int4: u64,
    pub(crate) reserved_int5: u64,
    pub(crate) reserved_int6: u64,
    pub(crate) reserved_int7: u64,
    pub(crate) reserved_int8: u64,
    pub(crate) reserved_enum1: i32,
    pub(crate) reserved_enum2: i32,
    pub(crate) reserved_enum3: i32,
    pub(crate) reserved_enum4: i32,
    pub(crate) ignore_check: u8,
    pub(crate) reserved_bool2: u8,
    pub(crate) reserved_bool3: u8,
    pub(crate) reserved_bool4: u8,
    pub(crate) reserved_bool5: u8,
    pub(crate) reserved_bool6: u8,
    pub(crate) reserved_bool7: u8,
    pub(crate) reserved_bool8: u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct lzma_filter {
    pub(crate) id: u64,
    pub(crate) options: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct lzma_mt {
    pub(crate) flags: u32,
    pub(crate) threads: u32,
    pub(crate) block_size: u64,
    pub(crate) timeout: u32,
    pub(crate) preset: u32,
    pub(crate) filters: *mut lzma_filter,
    pub(crate) check: i32,
    pub(crate) reserved_enum1: i32,
    pub(crate) reserved_enum2: i32,
    pub(crate) reserved_enum3: i32,
    pub(crate) reserved_int1: u32,
    pub(crate) reserved_int2: u32,
    pub(crate) reserved_int3: u32,
    pub(crate) reserved_int4: u32,
    pub(crate) memlimit_threading: u64,
    pub(crate) memlimit_stop: u64,
    pub(crate) reserved_int7: u64,
    pub(crate) reserved_int8: u64,
    pub(crate) reserved_ptr1: *mut c_void,
    pub(crate) reserved_ptr2: *mut c_void,
    pub(crate) reserved_ptr3: *mut c_void,
    pub(crate) reserved_ptr4: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct lzma_options_lzma {
    pub(crate) dict_size: u32,
    pub(crate) preset_dict: *mut u8,
    pub(crate) preset_dict_size: u32,
    pub(crate) lc: u32,
    pub(crate) lp: u32,
    pub(crate) pb: u32,
    pub(crate) mode: i32,
    pub(crate) nice_len: u32,
    pub(crate) mf: i32,
    pub(crate) depth: u32,
    pub(crate) ext_flags: u32,
    pub(crate) ext_size_low: u32,
    pub(crate) ext_size_high: u32,
    pub(crate) reserved_int4: u32,
    pub(crate) reserved_int5: u32,
    pub(crate) reserved_int6: u32,
    pub(crate) reserved_int7: u32,
    pub(crate) reserved_int8: u32,
    pub(crate) reserved_enum1: i32,
    pub(crate) reserved_enum2: i32,
    pub(crate) reserved_enum3: i32,
    pub(crate) reserved_enum4: i32,
    pub(crate) reserved_ptr1: *mut c_void,
    pub(crate) reserved_ptr2: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct lzma_stream {
    pub(crate) next_in: *mut u8,
    pub(crate) avail_in: usize,
    pub(crate) total_in: u64,
    pub(crate) next_out: *mut u8,
    pub(crate) avail_out: usize,
    pub(crate) total_out: u64,
    pub(crate) allocator: *mut lzma_allocator,
    pub(crate) internal: *mut c_void,
    pub(crate) reserved_ptr1: *mut c_void,
    pub(crate) reserved_ptr2: *mut c_void,
    pub(crate) reserved_ptr3: *mut c_void,
    pub(crate) reserved_ptr4: *mut c_void,
    pub(crate) seek_pos: u64,
    pub(crate) reserved_int2: u64,
    pub(crate) reserved_int3: usize,
    pub(crate) reserved_int4: usize,
    pub(crate) reserved_enum1: i32,
    pub(crate) reserved_enum2: i32,
}
#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramLzmaWindow {
    pub(crate) allocator: [usize; 3],
    pub(crate) out: *mut u8,
    pub(crate) size: usize,
}
// One overflow byte plus 32 bytes for LZ_DICT_EXTRA vector copy tail.
pub(crate) const LZMA_WINDOW_PAD: usize = 33;
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct lzma_stream_flags {
    pub(crate) version: u32,
    pub(crate) backward_size: u64,
    pub(crate) check: i32,
    pub(crate) reserved_enum1: i32,
    pub(crate) reserved_enum2: i32,
    pub(crate) reserved_enum3: i32,
    pub(crate) reserved_enum4: i32,
    pub(crate) reserved_bool1: u8,
    pub(crate) reserved_bool2: u8,
    pub(crate) reserved_bool3: u8,
    pub(crate) reserved_bool4: u8,
    pub(crate) reserved_bool5: u8,
    pub(crate) reserved_bool6: u8,
    pub(crate) reserved_bool7: u8,
    pub(crate) reserved_bool8: u8,
    pub(crate) reserved_int1: u32,
    pub(crate) reserved_int2: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct z_stream_s {
    pub(crate) next_in: *mut u8,
    pub(crate) avail_in: u32,
    pub(crate) total_in: core::ffi::c_ulong,
    pub(crate) next_out: *mut u8,
    pub(crate) avail_out: u32,
    pub(crate) total_out: core::ffi::c_ulong,
    pub(crate) msg: *mut i8,
    pub(crate) state: *mut c_void,
    pub(crate) zalloc: Option<unsafe extern "C" fn(*mut c_void, u32, u32) -> *mut c_void>,
    pub(crate) zfree: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub(crate) opaque: *mut c_void,
    pub(crate) data_type: i32,
    pub(crate) adler: core::ffi::c_ulong,
    pub(crate) reserved: core::ffi::c_ulong,
}
pub(crate) const LZMA_BUF_ERROR: i32 = 10;
pub(crate) const LZMA_CHECK_NONE: i32 = 0;
pub(crate) const LZMA_FINISH: i32 = 3;
pub(crate) const LZMA_MF_HC4: i32 = 4;
pub(crate) const LZMA_MODE_FAST: i32 = 1;
pub(crate) const LZMA_MF_BT3: i32 = 19;
pub(crate) const LZMA_OK: i32 = 0;
pub(crate) const LZMA_RESERVED_ENUM: i32 = 0;
pub(crate) const LZMA_RUN: i32 = 0;
pub(crate) const LZMA_STREAM_END: i32 = 1;
pub(crate) const ZSTD_btopt: i32 = 7;
pub(crate) const ZSTD_btlazy2: i32 = 6;
pub(crate) const ZSTD_c_chainLog: i32 = 103;
pub(crate) const ZSTD_c_compressionLevel: i32 = 100;
pub(crate) const ZSTD_c_enableLongDistanceMatching: i32 = 160;
pub(crate) const ZSTD_c_hashLog: i32 = 102;
pub(crate) const ZSTD_c_ldmHashLog: i32 = 161;
pub(crate) const ZSTD_c_ldmMinMatch: i32 = 162;
pub(crate) const ZSTD_c_ldmHashRateLog: i32 = 164;
pub(crate) const ZSTD_c_minMatch: i32 = 105;
pub(crate) const ZSTD_c_nbWorkers: i32 = 400;
pub(crate) const ZSTD_c_searchLog: i32 = 104;
pub(crate) const ZSTD_c_strategy: i32 = 107;
pub(crate) const ZSTD_c_targetLength: i32 = 106;
pub(crate) const ZSTD_c_windowLog: i32 = 101;
pub(crate) const ZSTD_d_windowLogMax: i32 = 100;
pub(crate) const ZSTD_dfast: i32 = 2;
pub(crate) const ZSTD_e_continue: i32 = 0;
pub(crate) const ZSTD_e_end: i32 = 2;
pub(crate) const ZSTD_fast: i32 = 1;
pub(crate) const ZSTD_lazy2: i32 = 5;
pub(crate) const ZSTD_reset_session_and_parameters: i32 = 3;

extern "C" {
    pub(crate) fn ZSTD_CCtx_reset(arg0: *mut c_void, arg1: i32) -> usize;
    pub(crate) fn ZSTD_CCtx_setParameter(arg0: *mut c_void, arg1: i32, arg2: i32) -> usize;
    pub(crate) fn ZSTD_CCtx_setPledgedSrcSize(arg0: *mut c_void, arg1: u64) -> usize;
    pub(crate) fn ZSTD_CStreamOutSize() -> usize;
    pub(crate) fn ZSTD_DCtx_setParameter(arg0: *mut c_void, arg1: i32, arg2: i32) -> usize;
    pub(crate) fn ZSTD_compress2(
        arg0: *mut c_void,
        arg1: *mut c_void,
        arg2: usize,
        arg3: *mut c_void,
        arg4: usize,
    ) -> usize;
    pub(crate) fn ZSTD_compressBound(arg0: usize) -> usize;
    pub(crate) fn ZSTD_compressCCtx(
        arg0: *mut c_void,
        arg1: *mut c_void,
        arg2: usize,
        arg3: *mut c_void,
        arg4: usize,
        arg5: i32,
    ) -> usize;
    pub(crate) fn ZSTD_compressStream2(
        arg0: *mut c_void,
        arg1: *mut ZSTD_outBuffer_s,
        arg2: *mut ZSTD_inBuffer_s,
        arg3: i32,
    ) -> usize;
    pub(crate) fn ZSTD_createCCtx() -> *mut c_void;
    pub(crate) fn ZSTD_createDCtx() -> *mut c_void;
    #[cfg(windows)]
    pub(crate) fn ZSTD_decompressBegin(ctx: *mut c_void) -> usize;
    #[cfg(windows)]
    pub(crate) fn ZSTD_nextSrcSizeToDecompress(ctx: *mut c_void) -> usize;
    #[cfg(windows)]
    pub(crate) fn ZSTD_decompressContinue(
        ctx: *mut c_void,
        dst: *mut u8,
        capacity: usize,
        src: *const u8,
        len: usize,
    ) -> usize;
    #[cfg(windows)]
    pub(crate) fn ZSTD_findFrameCompressedSize(src: *const u8, len: usize) -> usize;
    pub(crate) fn ZSTD_decompress(
        arg0: *mut c_void,
        arg1: usize,
        arg2: *mut c_void,
        arg3: usize,
    ) -> usize;
    pub(crate) fn ZSTD_decompressStream(
        arg0: *mut c_void,
        arg1: *mut ZSTD_outBuffer_s,
        arg2: *mut ZSTD_inBuffer_s,
    ) -> usize;
    pub(crate) fn ZSTD_freeCCtx(arg0: *mut c_void) -> usize;
    pub(crate) fn ZSTD_freeDCtx(arg0: *mut c_void) -> usize;
    pub(crate) fn ZSTD_decompressionMargin(src: *mut c_void, size: usize) -> usize;
    pub(crate) fn ZSTD_getFrameContentSize(arg0: *mut c_void, arg1: usize) -> u64;
    pub(crate) fn ZSTD_isError(arg0: usize) -> u32;
    pub(crate) fn abs(arg0: i32) -> i32;
    pub(crate) fn atoi(arg0: *mut i8) -> i32;
    // Internal calls into the bundled BLAKE3 implementation. On x64 its
    // widest dispatch returns at most 16 chaining values, 32 bytes each.
    pub(crate) fn kram_blake3_whole(input: *const u8, len: usize, out: *mut u8);
    pub(crate) fn blake3_compress_subtree_wide(
        input: *const u8,
        len: usize,
        key: *const u32,
        chunk: u64,
        flags: u8,
        out: *mut u8,
        use_tbb: bool,
    ) -> usize;
    pub(crate) fn blake3_compress_in_place(
        cv: *mut u32,
        block: *const u8,
        len: u8,
        counter: u64,
        flags: u8,
    );
    pub(crate) fn blake3_hasher_finalize(arg0: *mut blake3_hasher, arg1: *mut u8, arg2: usize);
    pub(crate) fn blake3_hasher_init(arg0: *mut blake3_hasher);
    pub(crate) fn blake3_hasher_update(
        state: *mut blake3_hasher,
        input: *const c_void,
        length: usize,
    );
    pub(crate) fn calloc(arg0: usize, arg1: usize) -> *mut c_void;
    pub(crate) fn compressBound(arg0: core::ffi::c_ulong) -> core::ffi::c_ulong;
    pub(crate) fn cos(arg0: f64) -> f64;
    pub(crate) fn cosf(arg0: f32) -> f32;
    pub(crate) fn lzma_crc32(data: *const u8, len: usize, crc: u32) -> u32;
    #[cfg(test)]
    pub(crate) fn crc32(arg0: core::ffi::c_ulong, arg1: *mut u8, arg2: u32) -> core::ffi::c_ulong;
    pub(crate) fn crc32_combine(
        first: core::ffi::c_ulong,
        second: core::ffi::c_ulong,
        second_len: core::ffi::c_long,
    ) -> core::ffi::c_ulong;
    pub(crate) fn deflate(arg0: *mut z_stream_s, arg1: i32) -> i32;
    pub(crate) fn deflateEnd(arg0: *mut z_stream_s) -> i32;
    pub(crate) fn deflateInit2_(
        arg0: *mut z_stream_s,
        arg1: i32,
        arg2: i32,
        arg3: i32,
        arg4: i32,
        arg5: i32,
        arg6: *mut i8,
        arg7: i32,
    ) -> i32;
    pub(crate) fn deflateSetDictionary(stream: *mut z_stream_s, data: *const u8, len: u32) -> i32;
    pub(crate) fn deflateParams(arg0: *mut z_stream_s, arg1: i32, arg2: i32) -> i32;
    pub(crate) fn deflateReset(arg0: *mut z_stream_s) -> i32;
    pub(crate) fn exit(arg0: i32) -> !;
    pub(crate) fn fclose(arg0: *mut _iobuf) -> i32;
    pub(crate) fn ferror(arg0: *mut _iobuf) -> i32;
    pub(crate) fn fflush(arg0: *mut _iobuf) -> i32;
    pub(crate) fn fgetc(arg0: *mut _iobuf) -> i32;
    pub(crate) fn fopen(arg0: *mut i8, arg1: *mut i8) -> *mut _iobuf;
    pub(crate) fn fread(arg0: *mut c_void, arg1: usize, arg2: usize, arg3: *mut _iobuf) -> usize;
    pub(crate) fn free(arg0: *mut c_void);
    #[link_name = "fwrite"]
    pub(crate) fn crt_fwrite(
        data: *const c_void,
        size: usize,
        count: usize,
        stream: *mut _iobuf,
    ) -> usize;
    pub(crate) fn getenv(arg0: *mut i8) -> *mut i8;
    pub(crate) fn inflate(arg0: *mut z_stream_s, arg1: i32) -> i32;
    pub(crate) fn inflateEnd(arg0: *mut z_stream_s) -> i32;
    pub(crate) fn inflateInit2_(arg0: *mut z_stream_s, arg1: i32, arg2: *mut i8, arg3: i32) -> i32;
    pub(crate) fn inflateMark(arg0: *mut z_stream_s) -> core::ffi::c_long;
    pub(crate) fn isalnum(arg0: i32) -> i32;
    pub(crate) fn isdigit(arg0: i32) -> i32;
    pub(crate) fn isspace(arg0: i32) -> i32;
    pub(crate) fn llround(arg0: f64) -> i64;
    pub(crate) fn log2(arg0: f64) -> f64;
    pub(crate) fn lzma_block_header_encode(arg0: *mut lzma_block, arg1: *mut u8) -> i32;
    pub(crate) fn lzma_block_header_size(arg0: *mut lzma_block) -> i32;
    pub(crate) fn lzma_block_total_size(arg0: *mut lzma_block) -> u64;
    pub(crate) fn lzma_block_unpadded_size(arg0: *mut lzma_block) -> u64;
    pub(crate) fn lzma_code(arg0: *mut lzma_stream, arg1: i32) -> i32;
    pub(crate) fn lzma_end(arg0: *mut lzma_stream);
    pub(crate) fn lzma_index_append(
        arg0: *mut c_void,
        arg1: *mut lzma_allocator,
        arg2: u64,
        arg3: u64,
    ) -> i32;
    pub(crate) fn lzma_index_buffer_encode(
        arg0: *mut c_void,
        arg1: *mut u8,
        arg2: *mut usize,
        arg3: usize,
    ) -> i32;
    pub(crate) fn lzma_index_end(arg0: *mut c_void, arg1: *mut lzma_allocator);
    pub(crate) fn lzma_index_init(arg0: *mut lzma_allocator) -> *mut c_void;
    pub(crate) fn lzma_lzma_preset(arg0: *mut lzma_options_lzma, arg1: u32) -> u8;
    #[cfg(windows)]
    pub(crate) fn kram_deflate_symbols(arg0: *mut z_stream_s, arg1: *mut *const u8) -> u32;
    #[cfg(windows)]
    pub(crate) fn kram_lzma2_piece(
        options: *const lzma_options_lzma,
        input: *const u8,
        size: usize,
        available: usize,
        out: *mut u8,
        written: *mut usize,
        capacity: usize,
    ) -> i32;
    #[cfg(windows)]
    pub(crate) fn kram_window_decoder(
        stream: *mut lzma_stream,
        window: *mut KramLzmaWindow,
        out: *mut u8,
        size: usize,
    ) -> i32;
    pub(crate) fn lzma_raw_buffer_encode(
        arg0: *mut lzma_filter,
        arg1: *mut lzma_allocator,
        arg2: *mut u8,
        arg3: usize,
        arg4: *mut u8,
        arg5: *mut usize,
        arg6: usize,
    ) -> i32;
    pub(crate) fn lzma_raw_encoder_memusage(arg0: *mut lzma_filter) -> u64;
    pub(crate) fn lzma_stream_buffer_bound(arg0: usize) -> usize;
    pub(crate) fn lzma_stream_buffer_encode(
        arg0: *mut lzma_filter,
        arg1: i32,
        arg2: *mut lzma_allocator,
        arg3: *mut u8,
        arg4: usize,
        arg5: *mut u8,
        arg6: *mut usize,
        arg7: usize,
    ) -> i32;
    pub(crate) fn lzma_stream_decoder(arg0: *mut lzma_stream, arg1: u64, arg2: u32) -> i32;
    pub(crate) fn lzma_stream_encoder(
        arg0: *mut lzma_stream,
        arg1: *mut lzma_filter,
        arg2: i32,
    ) -> i32;
    pub(crate) fn lzma_stream_encoder_mt(arg0: *mut lzma_stream, arg1: *mut lzma_mt) -> i32;
    pub(crate) fn lzma_stream_footer_encode(arg0: *mut lzma_stream_flags, arg1: *mut u8) -> i32;
    pub(crate) fn lzma_stream_header_encode(arg0: *mut lzma_stream_flags, arg1: *mut u8) -> i32;
    pub(crate) fn malloc(arg0: usize) -> *mut c_void;
    pub(crate) fn memchr(arg0: *mut c_void, arg1: i32, arg2: usize) -> *mut c_void;
    pub(crate) fn memcmp(arg0: *const c_void, arg1: *const c_void, arg2: usize) -> i32;
    pub(crate) fn memcpy(arg0: *mut c_void, arg1: *const c_void, arg2: usize) -> *mut c_void;
    pub(crate) fn memmove(arg0: *mut c_void, arg1: *const c_void, arg2: usize) -> *mut c_void;
    pub(crate) fn memset(arg0: *mut c_void, arg1: i32, arg2: usize) -> *mut c_void;
    pub(crate) fn pow(arg0: f64, arg1: f64) -> f64;
    pub(crate) fn qsort(
        arg0: *mut c_void,
        arg1: usize,
        arg2: usize,
        arg3: Option<unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32>,
    );
    pub(crate) fn realloc(arg0: *mut c_void, arg1: usize) -> *mut c_void;
    pub(crate) fn remove(arg0: *mut i8) -> i32;
    pub(crate) fn setvbuf(arg0: *mut _iobuf, arg1: *mut i8, arg2: i32, arg3: usize) -> i32;
    pub(crate) fn sin(arg0: f64) -> f64;
    pub(crate) fn sinf(arg0: f32) -> f32;
    pub(crate) fn sqrtf(arg0: f32) -> f32;
    pub(crate) fn strchr(arg0: *mut i8, arg1: i32) -> *mut i8;
    pub(crate) fn strcmp(arg0: *mut i8, arg1: *mut i8) -> i32;
    pub(crate) fn strcpy(arg0: *mut i8, arg1: *mut i8) -> *mut i8;
    pub(crate) fn strcspn(arg0: *mut i8, arg1: *mut i8) -> usize;
    pub(crate) fn strlen(arg0: *const i8) -> usize;
    pub(crate) fn strncmp(arg0: *mut i8, arg1: *mut i8, arg2: usize) -> i32;
    pub(crate) fn strrchr(arg0: *mut i8, arg1: i32) -> *mut i8;
    pub(crate) fn strspn(arg0: *mut i8, arg1: *mut i8) -> usize;
    pub(crate) fn strstr(arg0: *mut i8, arg1: *mut i8) -> *mut i8;
    pub(crate) fn strtod(arg0: *mut i8, arg1: *mut *mut i8) -> f64;
    pub(crate) fn strtoull(arg0: *mut i8, arg1: *mut *mut i8, arg2: i32) -> u64;
    pub(crate) fn tolower(arg0: i32) -> i32;
}

// Sizes, alignments and selected offsets from the x64 headers.
native_layout!(ZSTD_inBuffer_s, 24, 8, src = 0, size = 8, pos = 16);
native_layout!(ZSTD_outBuffer_s, 24, 8, dst = 0, size = 8, pos = 16);
native_layout!(
    blake3_chunk_state,
    112,
    8,
    cv = 0,
    chunk_counter = 32,
    buf = 40,
    buf_len = 104,
    blocks_compressed = 105,
    flags = 106
);
native_layout!(
    blake3_hasher,
    1912,
    8,
    key = 0,
    chunk = 32,
    cv_stack_len = 144,
    cv_stack = 145
);
native_layout!(
    lzma_block,
    208,
    8,
    version = 0,
    header_size = 4,
    check = 8,
    compressed_size = 16,
    uncompressed_size = 24,
    filters = 32,
    raw_check = 40,
    reserved_ptr1 = 104,
    reserved_ptr2 = 112,
    reserved_ptr3 = 120,
    reserved_int1 = 128,
    reserved_int2 = 132,
    reserved_int3 = 136,
    reserved_int4 = 144,
    reserved_int5 = 152,
    reserved_int6 = 160,
    reserved_int7 = 168,
    reserved_int8 = 176,
    reserved_enum1 = 184,
    reserved_enum2 = 188,
    reserved_enum3 = 192,
    reserved_enum4 = 196,
    ignore_check = 200,
    reserved_bool2 = 201,
    reserved_bool3 = 202,
    reserved_bool4 = 203,
    reserved_bool5 = 204,
    reserved_bool6 = 205,
    reserved_bool7 = 206,
    reserved_bool8 = 207
);
native_layout!(lzma_filter, 16, 8, id = 0, options = 8);
native_layout!(
    lzma_mt,
    128,
    8,
    flags = 0,
    threads = 4,
    block_size = 8,
    timeout = 16,
    preset = 20,
    filters = 24,
    check = 32,
    reserved_enum1 = 36,
    reserved_enum2 = 40,
    reserved_enum3 = 44,
    reserved_int1 = 48,
    reserved_int2 = 52,
    reserved_int3 = 56,
    reserved_int4 = 60,
    memlimit_threading = 64,
    memlimit_stop = 72,
    reserved_int7 = 80,
    reserved_int8 = 88,
    reserved_ptr1 = 96,
    reserved_ptr2 = 104,
    reserved_ptr3 = 112,
    reserved_ptr4 = 120
);
native_layout!(
    lzma_options_lzma,
    112,
    8,
    dict_size = 0,
    preset_dict = 8,
    preset_dict_size = 16,
    lc = 20,
    lp = 24,
    pb = 28,
    mode = 32,
    nice_len = 36,
    mf = 40,
    depth = 44,
    ext_flags = 48,
    ext_size_low = 52,
    ext_size_high = 56,
    reserved_int4 = 60,
    reserved_int5 = 64,
    reserved_int6 = 68,
    reserved_int7 = 72,
    reserved_int8 = 76,
    reserved_enum1 = 80,
    reserved_enum2 = 84,
    reserved_enum3 = 88,
    reserved_enum4 = 92,
    reserved_ptr1 = 96,
    reserved_ptr2 = 104
);
native_layout!(
    lzma_stream,
    136,
    8,
    next_in = 0,
    avail_in = 8,
    total_in = 16,
    next_out = 24,
    avail_out = 32,
    total_out = 40,
    allocator = 48,
    internal = 56,
    reserved_ptr1 = 64,
    reserved_ptr2 = 72,
    reserved_ptr3 = 80,
    reserved_ptr4 = 88,
    seek_pos = 96,
    reserved_int2 = 104,
    reserved_int3 = 112,
    reserved_int4 = 120,
    reserved_enum1 = 128,
    reserved_enum2 = 132
);
native_layout!(
    lzma_stream_flags,
    56,
    8,
    version = 0,
    backward_size = 8,
    check = 16,
    reserved_enum1 = 20,
    reserved_enum2 = 24,
    reserved_enum3 = 28,
    reserved_enum4 = 32,
    reserved_bool1 = 36,
    reserved_bool2 = 37,
    reserved_bool3 = 38,
    reserved_bool4 = 39,
    reserved_bool5 = 40,
    reserved_bool6 = 41,
    reserved_bool7 = 42,
    reserved_bool8 = 43,
    reserved_int1 = 44,
    reserved_int2 = 48
);
#[cfg(target_os = "linux")]
native_layout!(
    z_stream_s,
    112,
    8,
    next_out = 24,
    total_out = 40,
    adler = 96
);
#[cfg(windows)]
native_layout!(KramLzmaWindow, 40, 8, allocator = 0, out = 24, size = 32);
#[cfg(windows)]
native_layout!(
    z_stream_s,
    88,
    8,
    next_in = 0,
    avail_in = 8,
    total_in = 12,
    next_out = 16,
    avail_out = 24,
    total_out = 28,
    msg = 32,
    state = 40,
    zalloc = 48,
    zfree = 56,
    opaque = 64,
    data_type = 72,
    adler = 76,
    reserved = 80
);
