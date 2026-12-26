//! Transform dispatch and ownership transfer for a file and its children.
use crate::*;
use core::ffi::CStr;

// A root transform can emit directly to the verifier or a temporary
// output file. Nested transforms, previews and duplicate recipes retain
// their output because another operation still needs the bytes.
type Sink<'a> = dyn FnMut(&[u8]) -> bool + 'a;
pub(crate) struct Restored<'a> {
    pub(crate) bytes: &'a mut alloc::vec::Vec<u8>,
    sink: Option<&'a mut Sink<'a>>,
    pub(crate) limit: usize,
}

impl<'a> Restored<'a> {
    pub(crate) const BLOCK: usize = 128 * 1024;

    pub(crate) fn buffer(bytes: &'a mut alloc::vec::Vec<u8>) -> Self {
        Self {
            bytes,
            sink: None,
            limit: usize::MAX,
        }
    }

    pub(crate) fn stream(bytes: &'a mut alloc::vec::Vec<u8>, sink: &'a mut Sink<'a>) -> Self {
        Self {
            bytes,
            sink: Some(sink),
            limit: usize::MAX,
        }
    }

    // A few bytes can stand for gigabytes, but the archive states the size of
    // every file. Stop one block above it, because a bounded write asks for
    // more room than it may use.
    pub(crate) fn limited(self, size: usize) -> Self {
        Self {
            limit: size.saturating_add(Self::BLOCK),
            ..self
        }
    }

    // How long the bytes may get before a stream has to send them on.
    #[inline]
    fn most(&self) -> usize {
        if self.sink.is_some() {
            Self::BLOCK
        } else {
            self.limit
        }
    }

    // A buffer cannot send anything on. It is full for good.
    fn make_room(&mut self) -> Option<()> {
        self.sink.as_ref()?;
        self.flush()
    }

    pub(crate) fn reserve(&mut self, length: usize) -> Option<()> {
        if length > self.limit {
            return None;
        }
        self.bytes.try_reserve_exact(length.min(self.most())).ok()
    }

    pub(crate) fn flush(&mut self) -> Option<()> {
        if !self.bytes.is_empty() {
            if let Some(write) = self.sink.as_mut() {
                if !write(self.bytes) {
                    return None;
                }
                self.bytes.clear();
            }
        }
        Some(())
    }

    // Flush before a bounded write would cross the end of the block.
    #[inline]
    pub(crate) fn block(&mut self, size: usize) -> Option<&mut alloc::vec::Vec<u8>> {
        debug_assert!(size <= Self::BLOCK);
        if self.bytes.len() + size > self.most() {
            self.make_room()?;
        }
        Some(self.bytes)
    }

    // Send long unmodified spans directly from the pinned decode buffer.
    #[inline]
    pub(crate) fn append(&mut self, part: &[u8]) -> Option<()> {
        if self.bytes.len() + part.len() > self.most() {
            self.make_room()?;
            if part.len() >= Self::BLOCK {
                return self.sink.as_mut()?(part).then_some(());
            }
        }
        self.bytes.extend_from_slice(part);
        Some(())
    }
}

#[cfg(test)]
pub(crate) fn check_streaming(expected: &[u8], decode: impl Fn(&mut Restored) -> Option<()>) {
    let mut scratch = alloc::vec::Vec::with_capacity(Restored::BLOCK);
    let mut remaining = expected;
    let mut calls = 0;
    let mut write = |part: &[u8]| {
        calls += 1;
        remaining = remaining.strip_prefix(part).unwrap();
        true
    };
    let mut out = Restored::stream(&mut scratch, &mut write);
    decode(&mut out).unwrap();
    out.flush().unwrap();
    assert!(remaining.is_empty() && calls > 1);
    assert_eq!(scratch.capacity(), Restored::BLOCK);

    for fail_at in [1, 2] {
        scratch.clear();
        let mut writes = 0;
        let mut reject = |_: &[u8]| {
            writes += 1;
            writes != fail_at
        };
        let mut out = Restored::stream(&mut scratch, &mut reject);
        assert!(decode(&mut out).and_then(|()| out.flush()).is_none());
        assert_eq!(writes, fail_at);
    }
}

pub(crate) fn can_stream(kind: i32) -> bool {
    matches!(
        kind,
        TX_JSON_COL
            | TX_CSV_COL
            | TX_LOG_TEMPLATE
            | TX_XML_SPLIT
            | TX_WAV_PCM
            | TX_FLOAT_SHUF
            | TX_PE_X64
    )
}

// Root files can feed the hash and output file in blocks. Use the very
// same decoder for nested files, previews and retained copies.
pub(crate) unsafe fn restore_streams(
    node: &KramTxNode,
    inputs: &[KramBuf],
    out: &mut Restored,
) -> Option<()> {
    let meta = &node.meta;
    match (node.kind, inputs) {
        (TX_JSON_COL | TX_CSV_COL | TX_LOG_TEMPLATE, [a, b, c, d, e]) => {
            expand_table(node.kind, meta, [a, b, c, d, e].map(|s| s.bytes()), out)
        }
        (TX_XML_SPLIT, [a, b, c, d]) => restore_markup(meta, [a, b, c, d].map(|s| s.bytes()), out),
        (TX_WAV_PCM, [skeleton, samples]) => {
            restore_wave(meta, skeleton.bytes(), samples.bytes(), out)
        }
        (TX_FLOAT_SHUF, [plane]) => restore_float(meta, plane.bytes(), out),
        (TX_PE_X64, bufs) if bufs.len() == 6 => {
            restore_executable(meta, core::array::from_fn(|i| bufs[i].bytes()), out)
        }
        _ => None,
    }
}

pub(crate) unsafe fn tx_forward(
    path: *mut i8,
    input: *mut KramBuf,
    depth: i32,
    keep_input: bool,
    room: &mut Allowance,
    out: *mut KramTxOut,
) {
    let (data, len) = ((*input).data, (*input).len);
    let kind = if len == 0 {
        DTYPE_RAW_BINARY
    } else {
        let ext = CStr::from_ptr(kram_get_ext(path)).to_bytes();
        detect(ext, (*input).bytes())
    };
    let ok = match kind {
        DTYPE_ZIP | DTYPE_GZIP | DTYPE_PDF | DTYPE_PNG if room.is_spent() => false,
        DTYPE_ZIP if depth < 2 => tx_zip_forward(data, len, depth, room, out),
        DTYPE_GZIP if depth < 2 => tx_gzip_forward(path, data, len, depth, room, out),
        DTYPE_PDF => tx_pdf_forward(data, len, room, out),
        DTYPE_PNG => tx_png_forward(data, len, room, out),
        DTYPE_JPEG => tx_jpeg_forward(data, len, out),
        DTYPE_WAV => tx_wav_forward(data, len, out),
        DTYPE_BMP => tx_bmp_forward(data, len, out),
        DTYPE_NDJSON => encode_table((*input).bytes(), TX_JSON_COL, out),
        DTYPE_CSV => encode_table((*input).bytes(), TX_CSV_COL, out),
        DTYPE_SERVER_LOG => encode_table((*input).bytes(), TX_LOG_TEMPLATE, out),
        DTYPE_XML_HTML => tx_xml_forward(data, len, out),
        DTYPE_FLOAT32 => tx_float_forward(data, len, 4, false, out),
        DTYPE_FLOAT64 => tx_float_forward(data, len, 8, false, out),
        DTYPE_PE_ELF => tx_pe_x64_forward(data, len, out),
        _ => false,
    };
    // Readers refuse a file whose parts unpack to more than this. Keep such
    // an archive as it is. The total includes everything nested inside it.
    if ok && (depth != 0 || (*out).stream_bytes() <= MAX_BLOCK) {
        if !keep_input {
            buf_free(input);
        }
        return;
    }
    let fallback = match kind {
        DTYPE_NDJSON | DTYPE_CSV | DTYPE_SERVER_LOG => SCLASS_STRUCTURED_TEXT,
        DTYPE_XML_HTML => SCLASS_XML_MARKUP,
        DTYPE_PE_ELF => SCLASS_EXECUTABLE_CODE,
        DTYPE_SOURCE_CODE => SCLASS_SOURCE_CODE,
        DTYPE_PLAIN_TEXT => SCLASS_TEXT_PROSE,
        _ => SCLASS_RAW_BINARY,
    };
    *out = KramTxOut::new(TX_RAW);
    // A later version can still depend on a delta base.
    let raw = if keep_input {
        (*input).bytes().to_vec()
    } else {
        (*input).take_vec()
    };
    (*out).push(fallback, raw);
}

// The result may be at most this long. Kinds that cannot give more than they
// take in need no check.
pub(crate) unsafe fn tx_inverse(
    node: &KramTxNode,
    streams: &mut [KramBuf],
    children: &mut [KramBuf],
    size: usize,
    out: &mut KramBuf,
) -> bool {
    let kind = node.kind;
    if can_stream(kind) {
        let mut bytes = (*out).take_vec();
        let previous = bytes.len();
        let mut dest = Restored::buffer(&mut bytes).limited(size);
        let ok = restore_streams(node, streams, &mut dest).is_some();
        if !ok {
            bytes.truncate(previous);
        }
        *out = KramBuf::from_vec(bytes);
        return ok;
    }
    let (meta, len) = (node.meta.as_ptr().cast_mut(), node.meta.len());
    let (streams, count) = (streams.as_mut_ptr(), streams.len());
    let (children, child_count) = (children.as_mut_ptr(), children.len());
    match kind {
        TX_RAW if count == 1 => {
            (*out).append((*streams).bytes());
            true
        }
        TX_ZIP_DEFLATE => tx_zip_inverse(meta, len, streams, count, children, child_count, out),
        TX_GZIP_DEFLATE => tx_gzip_inverse(meta, len, streams, count, children, child_count, out),
        TX_PDF_FLATE => tx_pdf_inverse(meta, len, streams, count, out),
        TX_PNG_PIXELS => tx_png_inverse(meta, len, streams, count, out),
        TX_JPEG_DCT => tx_jpeg_inverse(meta, len, streams, count, size, out),
        TX_BMP_PIXELS => tx_bmp_inverse(meta, len, streams, count, out),
        _ => false,
    }
}
