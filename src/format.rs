//! KRAM v3 manifest. On disk, all variable-length counts precede their
//! contents. Validate both the count limit and the bytes still available
//! before allocating anything controlled by a count.
use crate::*;
use alloc::vec::Vec;
use core::{ffi::CStr, slice};

const VERSION_ON_DISK: u16 = 3;
const MAX_CHUNKS: usize = 4_000_000;
const MAX_FILES: usize = 500_000;
const MAX_CLASSES_PER_NODE: usize = 65_536;
const PATH_CAP: usize = 4096;
const MAX_DEPTH: u32 = 3;

fn path_name(name: &[u8]) -> Option<alloc::ffi::CString> {
    if name.is_empty() || name.len() >= PATH_CAP {
        return None;
    }
    let mut bytes = reserved(name.len() + 1)?;
    bytes.extend_from_slice(name);
    bytes.push(0);
    alloc::ffi::CString::from_vec_with_nul(bytes).ok()
}

impl KramManifest {
    pub(crate) fn new(mode: i32, total_raw_bytes: u64) -> Self {
        Self {
            version: VERSION_ON_DISK,
            mode,
            total_raw_bytes,
            ..Default::default()
        }
    }

    // Packing reserves space for the full file list before starting workers.
    // This keeps pointers in the folder jobs stable through the batch.
    pub(crate) unsafe fn append_file(&mut self, item: &KramInFile) -> Option<*mut KramFileEntry> {
        debug_assert!(self.files.len() < self.files.capacity());
        self.files.push(KramFileEntry {
            path: path_name(CStr::from_ptr(item.rel_path).to_bytes())?,
            raw_size: item.size,
            blake3: [0; 32],
            root: KramTxNode {
                kind: TX_RAW,
                ..Default::default()
            },
        });
        Some(self.files.as_mut_ptr().add(self.files.len() - 1))
    }
}

#[inline]
fn reserved<T>(count: usize) -> Option<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(count).ok()?;
    Some(v)
}

#[inline]
unsafe fn write_bytes(out: &mut KramBuf, bytes: &[u8]) {
    out.write_varint(bytes.len() as u64);
    out.append(bytes);
}

unsafe fn encode_node(node: &KramTxNode, out: &mut KramBuf) {
    out.push(node.kind as u8);
    write_bytes(out, &node.meta);
    out.write_varint(node.streams.len() as u64);
    for stream in &node.streams {
        out.push(stream.sclass as u8);
        out.write_varint(stream.raw_len);
        out.write_varint(stream.chunk_ids.len() as u64);
        let mut previous = 0;
        for &id in &stream.chunk_ids {
            out.write_varint(zigzag_enc(i64::from(id) - i64::from(previous)));
            previous = id;
        }
    }
    out.write_varint(node.children.len() as u64);
    for child in &node.children {
        encode_node(child, out);
    }
}

pub(crate) unsafe fn manifest_encode(manifest: *const KramManifest, dst: *mut KramBuf) {
    let (m, out) = (&*manifest, &mut *dst);
    out.append(&m.version.to_le_bytes());
    out.push(m.mode as u8);
    out.write_varint(m.total_raw_bytes);
    out.write_varint(m.total_dedup_saved);

    out.write_varint(m.buckets.len() as u64);
    for b in &m.buckets {
        out.append(&b.id.to_le_bytes());
        out.push(b.sclass as u8);
        out.push(b.codec as u8);
        out.write_varint(b.raw_size);
        out.write_varint(b.compressed_size);
        out.write_varint(b.payload_offset);
        write_bytes(out, &b.codec_meta);
    }
    out.write_varint(m.chunks.len() as u64);
    for chunk in &m.chunks {
        out.append(&chunk.bucket_id.to_le_bytes());
        out.write_varint(chunk.offset_in_bucket);
        out.write_varint(chunk.len);
    }
    out.write_varint(m.files.len() as u64);
    for file in &m.files {
        write_bytes(out, file.path.to_bytes());
        out.write_varint(file.raw_size);
        out.append(&file.blake3);
        encode_node(&file.root, out);
    }
}

impl<'a> Decoder<'a> {
    #[inline]
    fn count(&mut self, maximum: usize, min_bytes: usize) -> Option<usize> {
        let count = usize::try_from(self.varint()?).ok()?;
        (count <= maximum && count <= (self.remaining()) / min_bytes).then_some(count)
    }

    fn metadata(&mut self) -> Option<alloc::boxed::Box<[u8]>> {
        let len = usize::try_from(self.varint()?).ok()?;
        let bytes = self.read(len)?;
        let mut metadata = reserved(len)?;
        metadata.extend_from_slice(bytes);
        Some(metadata.into_boxed_slice())
    }

    fn node(&mut self, depth: u32) -> Option<KramTxNode> {
        if depth > MAX_DEPTH {
            return None;
        }
        let kind = self.byte()?;
        if kind >= TX_COUNT {
            return None;
        }
        let metadata = self.metadata()?;
        let count = self.count(MAX_CLASSES_PER_NODE, 3)?;
        let mut streams = reserved(count)?;
        for _ in 0..count {
            let sclass = self.byte()?;
            if sclass >= SCLASS_COUNT {
                return None;
            }
            let raw_len = self.varint()?;
            let n = self.count(MAX_CHUNKS, 1)?;
            let mut chunk_ids = reserved(n)?;
            let mut previous = 0i64;
            for _ in 0..n {
                previous = previous.checked_add(zigzag_dec(self.varint()?))?;
                chunk_ids.push(u32::try_from(previous).ok()?);
            }
            streams.push(KramStreamRecipe {
                sclass,
                raw_len,
                chunk_ids,
            });
        }
        let count = self.count(MAX_FILES, 4)?;
        let mut children = reserved(count)?;
        for _ in 0..count {
            children.push(self.node(depth + 1)?);
        }
        Some(KramTxNode {
            kind,
            meta: metadata,
            streams: streams.into_boxed_slice(),
            children: children.into_boxed_slice(),
        })
    }

    fn decode(&mut self, m: &mut KramManifest) -> Option<()> {
        m.version = self.word()?;
        m.mode = self.byte()?;
        if m.version != VERSION_ON_DISK || m.mode > MODE_NEURAL {
            return None;
        }
        m.total_raw_bytes = self.varint()?;
        m.total_dedup_saved = self.varint()?;

        let count = self.count(1 << 16, 8)?;
        m.buckets = reserved(count)?;
        for index in 0..count {
            let id = self.word()?;
            let sclass = self.byte()?;
            let codec = self.byte()?;
            if usize::from(id) != index || sclass >= SCLASS_COUNT || codec > CODEC_NEURAL_GPU {
                return None;
            }
            m.buckets.push(KramBucketRec {
                id,
                sclass,
                codec,
                raw_size: self.varint()?,
                compressed_size: self.varint()?,
                payload_offset: self.varint()?,
                codec_meta: self.metadata()?,
            });
        }

        let count = self.count(MAX_CHUNKS, 4)?;
        m.chunks = reserved(count)?;
        for _ in 0..count {
            let chunk = KramChunkRec {
                bucket_id: self.word()?,
                offset_in_bucket: self.varint()?,
                len: self.varint()?,
            };
            let size = m.buckets.get(usize::from(chunk.bucket_id))?.raw_size;
            if chunk.len == 0 || chunk.len > size.checked_sub(chunk.offset_in_bucket)? {
                return None;
            }
            m.chunks.push(chunk);
        }

        let count = self.count(MAX_FILES, 39)?;
        if count == 0 {
            return None;
        }
        m.files = reserved(count)?;
        for _ in 0..count {
            let len = self.count(PATH_CAP - 1, 1)?;
            m.files.push(KramFileEntry {
                path: path_name(self.read(len)?)?,
                raw_size: self.varint()?,
                blake3: self.read(32)?.try_into().ok()?,
                root: self.node(0)?,
            });
        }
        (self.remaining() == 0).then_some(())
    }
}

pub(crate) unsafe fn manifest_decode(data: *const u8, len: usize, out: *mut KramManifest) -> bool {
    *out = KramManifest::default();
    if data.is_null() || len < 3 || len > isize::MAX as usize {
        return false;
    }
    let mut decoder = Decoder::new(slice::from_raw_parts(data, len));
    if decoder.decode(&mut *out).is_some() {
        true
    } else {
        *out = KramManifest::default();
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_preserve_bytes_and_leave_room_for_the_terminator() {
        assert!(path_name(b"").is_none());
        assert!(path_name(b"a\0b").is_none());
        assert!(path_name(b"b\0").is_none());
        let name = "目录/étude 📂.txt".as_bytes();
        assert_eq!(path_name(name).unwrap().to_bytes(), name);
        assert_eq!(path_name(b"\xff.bin").unwrap().to_bytes(), b"\xff.bin");
        let limit = [b'x'; PATH_CAP];
        assert_eq!(path_name(&limit[1..]).unwrap().to_bytes(), &limit[1..]);
        assert!(path_name(&limit).is_none());
    }

    #[test]
    fn truncated_nested_manifests_release_partial_trees() {
        let mut original = KramManifest::new(MODE_FAST, 0);
        let child = KramTxNode {
            kind: TX_RAW,
            streams: alloc::vec![KramStreamRecipe::default()].into_boxed_slice(),
            ..Default::default()
        };
        original.buckets.push(KramBucketRec {
            codec: CODEC_NEURAL_GPU,
            raw_size: 8,
            compressed_size: 12,
            codec_meta: alloc::vec![5;45].into_boxed_slice(),
            ..Default::default()
        });
        original.chunks.push(KramChunkRec {
            bucket_id: 0,
            offset_in_bucket: 1,
            len: 7,
        });
        for name in [b"a.zip", b"b.zip"] {
            original.files.push(KramFileEntry {
                path: path_name(name).unwrap(),
                blake3: [23; 32],
                raw_size: 0,
                root: KramTxNode {
                    kind: TX_ZIP_DEFLATE,
                    meta: alloc::vec![1, 2, 3].into_boxed_slice(),
                    children: alloc::vec![child.clone(), child.clone()].into_boxed_slice(),
                    ..Default::default()
                },
            });
        }
        unsafe {
            let mut bytes = KramBuf::EMPTY;
            manifest_encode(&original, &mut bytes);
            let mut decoded = KramManifest::default();
            assert!(manifest_decode(bytes.data, bytes.len, &mut decoded));
            assert_eq!(decoded.files.len(), 2);
            assert!(decoded.files[1].root == original.files[1].root);
            assert_eq!(
                decoded.buckets[0].codec_meta,
                original.buckets[0].codec_meta
            );
            assert_eq!(decoded.chunks[0].len, 7);
            for len in 0..bytes.len {
                assert!(!manifest_decode(bytes.data, len, &mut decoded));
                assert!(decoded.files.is_empty());
                assert!(decoded.chunks.is_empty());
                assert!(decoded.buckets.is_empty());
            }
            bytes.push(0);
            assert!(!manifest_decode(bytes.data, bytes.len, &mut decoded));
            buf_free(&mut bytes);
        }
    }
}
