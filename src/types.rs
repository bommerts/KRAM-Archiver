use crate::*;
use alloc::{boxed::Box, vec::Vec};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct KramBuf {
    pub(crate) data: *mut u8,
    pub(crate) len: usize,
    pub(crate) cap: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramProgSpan {
    pub(crate) base_frac: f64,
    pub(crate) span_frac: f64,
    pub(crate) total_units: u64,
    pub(crate) done_units: i64,
    pub(crate) stage: *mut i8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramOutput {
    pub(crate) fp: *mut _iobuf,
    pub(crate) path: *mut i8,
    pub(crate) temp: [i8; 4096],
    // Closing this handle deletes the file, until it is finished.
    #[cfg(windows)]
    pub(crate) guard: *mut c_void,
}

// A pending transform owns every stream and child until the archive
// consumes it. Dropping a partial batch releases the entire tree.
pub(crate) struct KramTxStream {
    pub(crate) sclass: i32,
    pub(crate) data: Vec<u8>,
    pub(crate) chunks: Vec<(usize, [u8; 32])>,
}

#[derive(Default)]
pub(crate) struct KramTxOut {
    pub(crate) kind: i32,
    pub(crate) meta: Vec<u8>,
    pub(crate) streams: Vec<KramTxStream>,
    pub(crate) children: Vec<KramTxOut>,
}

impl KramTxOut {
    pub(crate) fn new(kind: i32) -> Self {
        Self {
            kind,
            streams: Vec::with_capacity(1),
            ..Self::default()
        }
    }

    pub(crate) fn push(&mut self, sclass: i32, data: Vec<u8>) {
        self.streams.push(KramTxStream {
            sclass,
            data,
            chunks: Vec::new(),
        });
    }

    pub(crate) fn stream_bytes(&self) -> u64 {
        self.streams.iter().map(|s| s.data.len() as u64).sum::<u64>()
            + self.children.iter().map(Self::stream_bytes).sum::<u64>()
    }
}

// Recipes own their variable-length data. Editing a copy of a node must
// never change the chunk references or metadata of another file.
#[derive(Default, Clone, PartialEq, Eq)]
pub(crate) struct KramStreamRecipe {
    pub(crate) sclass: i32,
    pub(crate) raw_len: u64,
    pub(crate) chunk_ids: Vec<u32>,
}

#[derive(Default, Clone, PartialEq, Eq)]
pub(crate) struct KramTxNode {
    pub(crate) kind: i32,
    pub(crate) meta: Box<[u8]>,
    pub(crate) streams: Box<[KramStreamRecipe]>,
    pub(crate) children: Box<[KramTxNode]>,
}

#[derive(Default)]
pub(crate) struct KramFileEntry {
    pub(crate) path: alloc::ffi::CString,
    pub(crate) raw_size: u64,
    pub(crate) blake3: [u8; 32],
    pub(crate) root: KramTxNode,
}

impl KramFileEntry {
    // Legacy path APIs use writable pointer types for read-only names.
    pub(crate) fn path_ptr(&self) -> *mut i8 {
        self.path.as_ptr().cast_mut()
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramChunkRec {
    pub(crate) bucket_id: u16,
    pub(crate) offset_in_bucket: u64,
    pub(crate) len: u64,
}

#[derive(Default)]
pub(crate) struct KramBucketRec {
    pub(crate) id: u16,
    pub(crate) sclass: i32,
    pub(crate) codec: i32,
    pub(crate) raw_size: u64,
    pub(crate) compressed_size: u64,
    pub(crate) payload_offset: u64,
    pub(crate) codec_meta: Box<[u8]>,
}

#[derive(Default)]
pub(crate) struct KramManifest {
    pub(crate) version: u16,
    pub(crate) mode: i32,
    pub(crate) total_raw_bytes: u64,
    pub(crate) total_dedup_saved: u64,
    pub(crate) files: Vec<KramFileEntry>,
    pub(crate) chunks: Vec<KramChunkRec>,
    pub(crate) buckets: Vec<KramBucketRec>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramCpuBucket {
    pub(crate) sc: i32,
    pub(crate) raw: *mut KramBuf,
    pub(crate) window: u32,
    pub(crate) codec: *mut i32,
    pub(crate) packed: *mut KramBuf,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramNeuralOpts {
    pub(crate) model_spec: *mut i8,
    pub(crate) chunk_len: i32,
    pub(crate) batch_size: i32,
    pub(crate) top_k: i32,
    pub(crate) use_fp8: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramPackStats {
    pub(crate) file_count: usize,
    pub(crate) total_raw_bytes: u64,
    pub(crate) archive_bytes: u64,
    pub(crate) dedup_saved_bytes: u64,
    pub(crate) elapsed_sec: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramUnpackStats {
    pub(crate) file_count: usize,
    pub(crate) verified_ok: usize,
    pub(crate) total_raw_bytes: u64,
    pub(crate) elapsed_sec: f64,
    pub(crate) neural_decode_failed: bool,
    pub(crate) structure_only: bool,
    pub(crate) skipped: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramInFile {
    pub(crate) rel_path: *mut i8,
    pub(crate) full_path: *mut i8,
    pub(crate) size: u64,
    pub(crate) mtime_unix: u32,
    pub(crate) dos_time: u32,
    // Null for a normal file. During a conversion there may be no file at
    // full_path, because the bytes wait in a scratch file instead.
    pub(crate) held: *mut KramHeld,
}

// Where a conversion keeps one small file, and the checksum it had there.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramHeld {
    pub(crate) scratch: ReadHandle,
    pub(crate) at: u64,
    pub(crate) crc32: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramInList {
    pub(crate) items: *mut KramInFile,
    pub(crate) count: usize,
    pub(crate) cap: usize,
    // At least one input is on a network drive.
    pub(crate) remote: bool,
    // Used only while several threads look for files on a share: where to leave
    // folders for later, and the number of entries that all of them have found.
    pub(crate) folders: *mut KramInList,
    pub(crate) total: *const core::sync::atomic::AtomicUsize,
}

// Tells whether an archive is still the file that was read before.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct FileStamp {
    pub(crate) volume: u64,
    pub(crate) file: u64,
    pub(crate) size: u64,
    pub(crate) modified: u64,
    pub(crate) changed: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramListEntry {
    pub(crate) path: *mut i8,
    pub(crate) raw_size: u64,
    pub(crate) packed_size: u64,
    // Where the entry is. This is its number in a KRAM manifest, the local
    // header in a ZIP, the packed data in a RAR or ARJ, or a disc byte offset.
    pub(crate) offset: u64,
    // The remaining header fields of a ZIP, RAR or ARJ entry.
    pub(crate) how: u32,
    pub(crate) checksum: u32,
    pub(crate) method: [i8; 24],
    pub(crate) is_dir: bool,
    pub(crate) has_blake3: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramListBucket {
    pub(crate) sclass: [i8; 24],
    pub(crate) codec: [i8; 16],
    pub(crate) raw_size: u64,
    pub(crate) comp_size: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramArcListing {
    pub(crate) fmt: i32,
    pub(crate) format_detail: [i8; 32],
    pub(crate) total_raw_bytes: u64,
    pub(crate) archive_bytes: u64,
    pub(crate) dedup_saved_bytes: u64,
    pub(crate) entries: *mut KramListEntry,
    pub(crate) n_entries: usize,
    pub(crate) buckets: *mut KramListBucket,
    pub(crate) n_buckets: usize,
    // When present, all entry names are slices of this one allocation.
    pub(crate) paths: *mut i8,
    // The listed file. All zero when Windows cannot identify it.
    pub(crate) stamp: FileStamp,
    // ZIP entries must end before the central directory starts.
    pub(crate) data_end: u64,
}

// One listed entry, copied for the preview thread. The desktop can drop or
// replace the listing while that thread is still working.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramPreviewAt {
    pub(crate) fmt: i32,
    pub(crate) stamp: FileStamp,
    pub(crate) data_end: u64,
    pub(crate) entry: KramListEntry,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramHuffDec {
    pub(crate) fast: [u16; 4096],
    pub(crate) first_code: [i32; 18],
    pub(crate) max_code: [i32; 18],
    pub(crate) sym_off: [u16; 18],
    pub(crate) syms: [u16; 512],
    pub(crate) max_len: i32,
    pub(crate) single_sym: u16,
    pub(crate) is_single: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramHuffDecSmall {
    pub(crate) fast: [u16; 256],
    pub(crate) first_code: [i32; 18],
    pub(crate) max_code: [i32; 18],
    pub(crate) sym_off: [u16; 18],
    pub(crate) syms: [u16; 64],
    pub(crate) max_len: i32,
    pub(crate) single_sym: u16,
    pub(crate) is_single: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramInput {
    pub(crate) fp: *mut _iobuf,
    pub(crate) len: usize,
    pub(crate) first: usize,
    pub(crate) end: usize,
    pub(crate) cache: *mut u8,
    #[cfg(windows)]
    pub(crate) offsets: ReadHandle,
    // Set for a preview only. Reads fail once the value is not zero.
    pub(crate) stop: *const i32,
    // Optional multi-volume backing (null for single-file archives).
    pub(crate) multi: *mut c_void,
}

// Wire integers can start at any byte boundary. The caller has already
// checked the field width against the containing record.
#[inline]
pub(crate) const fn kram_bsr32(v: u32) -> u32 {
    if v == 0 {
        0
    } else {
        v.ilog2()
    }
}

#[inline]
pub(crate) const fn kram_bsr64(v: u64) -> u32 {
    if v == 0 {
        0
    } else {
        v.ilog2()
    }
}

#[inline]
pub(crate) unsafe fn rd_u16le(p: *const u8) -> u16 {
    u16::from_le(p.cast::<u16>().read_unaligned())
}
#[inline]
pub(crate) unsafe fn rd_u32le(p: *const u8) -> u32 {
    u32::from_le(p.cast::<u32>().read_unaligned())
}
#[inline]
pub(crate) unsafe fn rd_u64le(p: *const u8) -> u64 {
    u64::from_le(p.cast::<u64>().read_unaligned())
}
#[inline]
pub(crate) unsafe fn rd_u32be(p: *const u8) -> u32 {
    u32::from_be(p.cast::<u32>().read_unaligned())
}
#[inline]
pub(crate) unsafe fn wr_u32be(p: *mut u8, value: u32) {
    p.cast::<u32>().write_unaligned(value.to_be());
}
#[inline]
pub(crate) unsafe fn wr_u32le(p: *mut u8, value: u32) {
    p.cast::<u32>().write_unaligned(value.to_le());
}

// ARJ and RAR have already matched the first n bytes. XOR locates
// the first differing byte without a second byte-by-byte scan.
#[inline]
pub(crate) unsafe fn kram_match_len(
    a: *const u8,
    b: *const u8,
    mut n: usize,
    limit: usize,
) -> usize {
    while limit.saturating_sub(n) >= 8 {
        let diff = rd_u64le(a.add(n)) ^ rd_u64le(b.add(n));
        if diff != 0 {
            return n + (diff.trailing_zeros() / 8) as usize;
        }
        n += 8;
    }
    while n < limit && *a.add(n) == *b.add(n) {
        n += 1;
    }
    n
}

#[inline]
pub(crate) const fn zigzag_enc(v: i64) -> u64 {
    ((v as u64) << 1) ^ ((v >> 63) as u64)
}

#[inline]
pub(crate) const fn zigzag_dec(v: u64) -> i64 {
    (v >> 1) as i64 ^ -((v & 1) as i64)
}

pub(crate) const SCLASS_TEXT_PROSE: i32 = 0;
pub(crate) const SCLASS_SOURCE_CODE: i32 = 1;
pub(crate) const SCLASS_XML_MARKUP: i32 = 2;
pub(crate) const SCLASS_STRUCTURED_TEXT: i32 = 3;
pub(crate) const SCLASS_COLUMN_NUMERIC: i32 = 4;
pub(crate) const SCLASS_COLUMN_SMALL_IDS: i32 = 5;
pub(crate) const SCLASS_COLUMN_BINARY: i32 = 6;
pub(crate) const SCLASS_PIXEL_RESIDUALS: i32 = 7;
pub(crate) const SCLASS_AUDIO_RESIDUALS: i32 = 8;
pub(crate) const SCLASS_FLOAT_PLANES: i32 = 9;
pub(crate) const SCLASS_EXECUTABLE_CODE: i32 = 10;
pub(crate) const SCLASS_EXECUTABLE_DATA: i32 = 11;
pub(crate) const SCLASS_PREFLATE_CORR: i32 = 12;
pub(crate) const SCLASS_SKELETON: i32 = 13;
pub(crate) const SCLASS_JPEG_CODED: i32 = 14;
pub(crate) const SCLASS_RAW_BINARY: i32 = 15;
pub(crate) const SCLASS_COUNT: i32 = 16;

// Readers refuse a larger block, and a file whose parts unpack to more.
pub(crate) const MAX_BLOCK: u64 = 512 << 20;

pub(crate) const TX_RAW: i32 = 0;
pub(crate) const TX_ZIP_DEFLATE: i32 = 1;
pub(crate) const TX_GZIP_DEFLATE: i32 = 2;
pub(crate) const TX_PDF_FLATE: i32 = 3;
pub(crate) const TX_PNG_PIXELS: i32 = 4;
pub(crate) const TX_JPEG_DCT: i32 = 5;
pub(crate) const TX_JSON_COL: i32 = 6;
pub(crate) const TX_CSV_COL: i32 = 7;
pub(crate) const TX_LOG_TEMPLATE: i32 = 8;
pub(crate) const TX_XML_SPLIT: i32 = 9;
pub(crate) const TX_WAV_PCM: i32 = 10;
pub(crate) const TX_BMP_PIXELS: i32 = 11;
pub(crate) const TX_FLOAT_SHUF: i32 = 12;
pub(crate) const TX_PE_X64: i32 = 13;
pub(crate) const TX_DELTA_REF: i32 = 14;
pub(crate) const TX_COUNT: i32 = 15;

pub(crate) const CODEC_STORE: i32 = 0;
pub(crate) const CODEC_ZSTD: i32 = 1;
pub(crate) const CODEC_LZMA2: i32 = 2;
pub(crate) const CODEC_RANS_O0: i32 = 3;
pub(crate) const CODEC_RANS_O1: i32 = 4;
pub(crate) const CODEC_NEURAL_GPU: i32 = 5;

pub(crate) const MODE_FAST: i32 = 0;
pub(crate) const MODE_BALANCED: i32 = 1;
pub(crate) const MODE_MAX: i32 = 2;
pub(crate) const MODE_NEURAL: i32 = 3;

pub(crate) const DTYPE_ZIP: i32 = 0;
pub(crate) const DTYPE_GZIP: i32 = 1;
pub(crate) const DTYPE_PDF: i32 = 2;
pub(crate) const DTYPE_PNG: i32 = 3;
pub(crate) const DTYPE_JPEG: i32 = 4;
pub(crate) const DTYPE_WAV: i32 = 5;
pub(crate) const DTYPE_BMP: i32 = 6;
pub(crate) const DTYPE_NDJSON: i32 = 7;
pub(crate) const DTYPE_CSV: i32 = 8;
pub(crate) const DTYPE_SERVER_LOG: i32 = 9;
pub(crate) const DTYPE_XML_HTML: i32 = 10;
pub(crate) const DTYPE_FLOAT32: i32 = 11;
pub(crate) const DTYPE_FLOAT64: i32 = 12;
pub(crate) const DTYPE_PE_ELF: i32 = 13;
pub(crate) const DTYPE_SOURCE_CODE: i32 = 14;
pub(crate) const DTYPE_PLAIN_TEXT: i32 = 15;
pub(crate) const DTYPE_RAW_BINARY: i32 = 16;

pub(crate) const ARC_FMT_AUTO: i32 = 0;
pub(crate) const ARC_FMT_KRM: i32 = 1;
pub(crate) const ARC_FMT_ZIP: i32 = 2;
pub(crate) const ARC_FMT_RAR: i32 = 3;
pub(crate) const ARC_FMT_ARJ: i32 = 4;
pub(crate) const ARC_FMT_ISO: i32 = 5;
pub(crate) const ISO_HAS_CRC: u32 = 1;

pub(crate) const KRAM_HEADER_WINDOW: i32 = 65600;
