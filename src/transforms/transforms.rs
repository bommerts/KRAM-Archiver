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
}

impl<'a> Restored<'a> {
    pub(crate) const BLOCK: usize = 128 * 1024;

    pub(crate) fn buffer(bytes: &'a mut alloc::vec::Vec<u8>) -> Self {
        Self { bytes, sink: None }
    }

    pub(crate) fn stream(bytes: &'a mut alloc::vec::Vec<u8>, sink: &'a mut Sink<'a>) -> Self {
        Self {
            bytes,
            sink: Some(sink),
        }
    }

    pub(crate) fn reserve(&mut self, length: usize) -> Option<()> {
        let capacity = if self.sink.is_some() {
            length.min(Self::BLOCK)
        } else {
            length
        };
        self.bytes.try_reserve_exact(capacity).ok()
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

    // Send long unmodified spans directly from the pinned decode buffer.
    #[inline]
    pub(crate) fn append(&mut self, part: &[u8]) -> Option<()> {
        if self.sink.is_some() && self.bytes.len() + part.len() > Self::BLOCK {
            self.flush()?;
            if part.len() >= Self::BLOCK {
                return self.sink.as_mut()?(part).then_some(());
            }
        }
        self.bytes.extend_from_slice(part);
        Some(())
    }
}

pub(crate) unsafe fn tx_forward(
    path: *mut i8,
    input: *mut KramBuf,
    depth: i32,
    keep_input: bool,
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
        DTYPE_ZIP if depth < 2 => tx_zip_forward(data, len, depth, out),
        DTYPE_GZIP if depth < 2 => tx_gzip_forward(path, data, len, depth, out),
        DTYPE_PDF => tx_pdf_forward(data, len, out),
        DTYPE_PNG => tx_png_forward(data, len, out),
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
    if ok {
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

pub(crate) unsafe fn tx_inverse(
    node: &KramTxNode,
    streams: &mut [KramBuf],
    children: &mut [KramBuf],
    out: &mut KramBuf,
) -> bool {
    let kind = node.kind;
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
        TX_JPEG_DCT => tx_jpeg_inverse(meta, len, streams, count, out),
        TX_BMP_PIXELS => tx_bmp_inverse(meta, len, streams, count, out),
        TX_WAV_PCM => tx_wav_inverse(meta, len, streams, count, out),
        TX_FLOAT_SHUF => tx_float_inverse(meta, len, streams, count, out),
        TX_JSON_COL | TX_CSV_COL | TX_LOG_TEMPLATE => {
            decode_table(kind, meta, len, streams, count, out)
        }
        TX_XML_SPLIT => tx_xml_inverse(meta, len, streams, count, out),
        TX_PE_X64 => tx_pe_x64_inverse(meta, len, streams, count, out),
        _ => false,
    }
}
