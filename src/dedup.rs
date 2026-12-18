use crate::*;
use alloc::{borrow::Cow, vec::Vec};

// FastCDC uses a deterministic table. Compute it once at compile time so
// concurrent packs never race to initialize mutable global data.
static GEAR: [u64; 256] = {
    let mut table = [0; 256];
    let mut seed = 5_871_781_006_564_002_453_u64;
    let mut i = 0;
    while i < table.len() {
        seed ^= seed >> 12;
        seed ^= seed << 25;
        seed ^= seed >> 27;
        table[i] = seed.wrapping_mul(2_685_821_657_736_338_717);
        i += 1;
    }
    table
};

#[inline]
fn cut_chunk(data: &[u8]) -> usize {
    let end = data.len().min(65536);
    if end <= 4096 {
        return end;
    }
    let middle = end.min(16384);
    let mut hash = 0u64;
    // A stricter mask up to the target length favors 16 KiB chunks.
    for (start, tail, mask) in [
        (4096, middle, 238606963900416),
        (middle, end, 238594078998528),
    ] {
        for (index, &byte) in data[start..tail].iter().enumerate() {
            hash = (hash << 1).wrapping_add(GEAR[byte as usize]);
            if hash & mask == 0 {
                return start + index + 1;
            }
        }
    }
    end
}

// A span identifies a range inside one input block. Offsets fit in u32
// because a block holds at most 8 MiB.
#[derive(Clone, Copy, Default)]
struct Span {
    start: u32,
    len: u32,
    id: u32,
    first: bool,
}

impl Span {
    fn bytes<'a>(&self, block: &'a [u8]) -> &'a [u8] {
        &block[self.start as usize..][..self.len as usize]
    }
}

struct Scan {
    slot: *const BlockSlot,
    spans: Vec<Span>,
}

unsafe extern "C" fn find_spans(index: usize, arg: *mut c_void) {
    // The caller reserves a separate output list for each block. All
    // input buffers remain live and read-only until every worker joins.
    let scan = &mut *arg.cast::<Scan>().add(index);
    let block = &(*scan.slot).raw;
    let bytes = core::slice::from_raw_parts(block.data, block.len);
    let mut start = 0;
    while start < bytes.len() {
        let len = cut_chunk(&bytes[start..]);
        scan.spans.push(Span {
            start: start as u32,
            len: len as u32,
            ..Span::default()
        });
        start += len;
    }
}

const MIX: u64 = 11_400_714_785_074_694_791;

#[inline]
fn word(data: &[u8]) -> u64 {
    u64::from_le_bytes(data.first_chunk().copied().unwrap_or_default())
}

// MIX is odd, so the low five bits of the hash are zero exactly when
// the first bytes of the two little-endian words agree in those bits.
// Check sixteen starting positions together, preserving sample order.
fn text_samples(bytes: &[u8], mut sample: impl FnMut(usize, usize)) {
    use core::arch::x86_64::*;
    let mut emit = |i: usize| {
        let h = (word(&bytes[i..]) ^ word(&bytes[i + 8..])).wrapping_mul(MIX);
        sample(i, (h >> 46) as usize);
    };
    let end = bytes.len().saturating_sub(31);
    let mut i = 0;
    while i + 16 <= end {
        // SSE2 is part of x86-64. Both loads fit in the first 32-byte window.
        let mut mask = unsafe {
            let p = bytes.as_ptr().add(i);
            let a = _mm_loadu_si128(p.cast());
            let b = _mm_loadu_si128(p.add(8).cast());
            let bits = _mm_and_si128(_mm_xor_si128(a, b), _mm_set1_epi8(31));
            _mm_movemask_epi8(_mm_cmpeq_epi8(bits, _mm_setzero_si128())) as u32
        };
        while mask != 0 {
            emit(i + mask.trailing_zeros() as usize);
            mask &= mask - 1;
        }
        i += 16;
    }
    for pos in i..end {
        if (bytes[pos] ^ bytes[pos + 8]) & 31 == 0 {
            emit(pos);
        }
    }
}

// A collision only replaces a hint. Sharing a range requires comparing
// all its bytes. Keep the full digest table for solid archives separate.
fn identify_spans(scans: &mut [Scan], data: &[&[u8]], mut next: u32) -> Option<(usize, usize)> {
    let mut seen = Vec::new();
    seen.try_reserve_exact(1 << 16).ok()?;
    seen.resize(1 << 16, (0u16, 0u16));
    let (mut unique, mut refs) = (0, 0);
    for i in 0..scans.len() {
        refs += scans[i].spans.len();
        for j in 0..scans[i].spans.len() {
            let span = scans[i].spans[j];
            let bytes = span.bytes(data[i]);
            if bytes.len() >= 16 {
                let h = word(bytes) ^ word(&bytes[bytes.len() / 2..]);
                let key = h.wrapping_add(bytes.len() as u64).wrapping_mul(MIX) >> 48;
                let entry = &mut seen[key as usize];
                let (block, k) = *entry;
                if k != 0 {
                    let prev = scans[block as usize].spans[k as usize - 1];
                    if prev.bytes(data[block as usize]) == bytes {
                        scans[i].spans[j].id = prev.id;
                        continue;
                    }
                }
                // At most 16 blocks, each with at most 2048 cuts of 4 KiB.
                *entry = (i as u16, (j + 1) as u16);
            }
            scans[i].spans[j].id = next;
            scans[i].spans[j].first = true;
            next += 1;
            unique += bytes.len();
        }
    }
    Some((unique, refs))
}

// Both source and destination ranges are disjoint and ordered by
// (block, offset). Move earlier destinations in forward order and later
// destinations in reverse order. A forward move can't overwrite a source
// that still needs to move right, since the latter's *destination* already
// ends before this move starts. The reverse pass is symmetric. ptr::copy
// handles overlap within one range. No second copy of the batch is needed.
unsafe fn repack(slots: &[BlockSlot], scans: &[Scan], chunks: &[KramChunkRec], base: usize) {
    for reverse in [false, true] {
        for b in 0..scans.len() {
            let from = if reverse { scans.len() - 1 - b } else { b };
            let spans = &scans[from].spans;
            for k in 0..spans.len() {
                let span = spans[if reverse { spans.len() - 1 - k } else { k }];
                if !span.first {
                    continue;
                }
                let dest = chunks[span.id as usize];
                let to = dest.bucket_id as usize - base;
                let start = span.start as usize;
                let offset = dest.offset_in_bucket as usize;
                if (from, start) == (to, offset) || ((from, start) < (to, offset)) != reverse {
                    continue;
                }
                debug_assert!(offset + span.len as usize <= slots[to].raw.cap);
                ptr::copy(
                    slots[from].raw.data.add(start),
                    slots[to].raw.data.add(offset),
                    span.len as usize,
                );
            }
        }
    }
}

// The current file owns the last count chunk IDs. Replace them only
// after all reservations succeed and at least half the bytes can be shared.
pub(crate) unsafe fn pool_share_blocks(m: &mut KramManifest, slots: &mut [BlockSlot]) -> usize {
    const MAX_REFS: usize = 1 << 20;
    let count = slots.len();
    let ids = &mut m.files[0].root.streams[0].chunk_ids;
    let reserved = ids.len() + 1 + (m.total_raw_bytes / slots[0].raw.len as u64) as usize;
    if count > 16 || reserved + count > MAX_REFS {
        return count;
    }
    let mut scans: [Scan; 16] = core::array::from_fn(|_| Scan {
        slot: ptr::null(),
        spans: Vec::new(),
    });
    let scans = &mut scans[..count];
    for (scan, slot) in scans.iter_mut().zip(slots.iter()) {
        scan.slot = slot;
        if scan
            .spans
            .try_reserve_exact(slot.raw.len / 4096 + 1)
            .is_err()
        {
            return count;
        }
    }
    kram_parallel_for(
        count,
        count as i32,
        Some(find_spans),
        scans.as_mut_ptr().cast(),
    );
    let original = m.chunks.len() - count;
    let mut data: [&[u8]; 16] = [&[]; 16];
    let mut total = 0;
    for (dst, slot) in data.iter_mut().zip(slots.iter()) {
        *dst = core::slice::from_raw_parts(slot.raw.data, slot.raw.len);
        total += dst.len();
    }
    let Some((unique, refs)) = identify_spans(scans, &data, original as u32) else {
        return count;
    };
    let needed = reserved + refs;
    if unique > total / 2 || needed > MAX_REFS {
        return count;
    }
    // Reserve one entry for each remaining block and space for future
    // batches, without exceeding the manifest reference limit.
    if needed > m.chunks.capacity() || needed > ids.capacity() {
        let cap = (needed * 2).min(MAX_REFS);
        if m.chunks.try_reserve_exact(cap - m.chunks.len()).is_err()
            || ids.try_reserve_exact(cap - ids.len()).is_err()
        {
            return count;
        }
    }
    // An extra maximum chunk per slot lets each range stay whole.
    let target = (unique.div_ceil(count) + 65536).max(512 << 10);
    if slots.iter().any(|s| s.raw.cap < target) {
        return count;
    }
    ids.truncate(ids.len() - count);
    m.chunks.truncate(original);
    for s in slots.iter_mut() {
        s.raw.len = 0;
    }
    let mut slot = 0;
    for scan in scans.iter() {
        for span in &scan.spans {
            if span.first {
                debug_assert_eq!(span.id as usize, m.chunks.len());
                if slots[slot].raw.len + span.len as usize > target {
                    slot += 1;
                }
                let block = &mut slots[slot].raw;
                m.chunks.push(KramChunkRec {
                    bucket_id: (m.buckets.len() + slot) as u16,
                    offset_in_bucket: block.len as u64,
                    len: span.len as u64,
                });
                block.len += span.len as usize;
            }
            ids.push(span.id);
        }
    }
    repack(slots, scans, &m.chunks, m.buckets.len());
    m.total_dedup_saved += (total - unique) as u64;
    slot + 1
}

#[derive(Clone, Copy, Default)]
struct HashSlot {
    digest: [u8; 32],
    id: u32,
    class: u8,
    used: bool,
}

impl HashSlot {
    fn position(&self, mask: usize) -> usize {
        let mut k = word(&self.digest) ^ u64::from(self.class).wrapping_mul(11400714819323198485);
        k = (k ^ (k >> 33)).wrapping_mul(18397679294719823053);
        (k ^ (k >> 33)) as usize & mask
    }
}

#[derive(Default)]
pub(crate) struct ChunkPool {
    multi_file: bool,
    streams: [Vec<u8>; SCLASS_COUNT as usize],
    limit: [usize; SCLASS_COUNT as usize],
    chunks: Vec<KramChunkRec>,
    table: Vec<HashSlot>,
    pub(crate) dedup_saved: u64,
}

fn stream_group(sc: i32) -> usize {
    if sc == SCLASS_SOURCE_CODE {
        SCLASS_TEXT_PROSE as usize
    } else {
        sc as usize
    }
}

fn should_cut(sc: i32) -> bool {
    matches!(
        sc,
        SCLASS_TEXT_PROSE
            | SCLASS_SOURCE_CODE
            | SCLASS_XML_MARKUP
            | SCLASS_STRUCTURED_TEXT
            | SCLASS_RAW_BINARY
            | SCLASS_EXECUTABLE_DATA
    )
}

// On a single large input, avoid a chunk list unless FastCDC finds real
// duplication. The table is a hint only. Full digests still decide sharing.
fn has_repeated_chunks(data: &[u8]) -> bool {
    let mut seen = [0u32; 4096];
    let (mut shared, mut pos) = (0, 0);
    while pos + 4096 <= data.len() {
        let cut = cut_chunk(&data[pos..]);
        let index = (word(&data[pos..]).wrapping_mul(MIX) >> 52) as usize;
        let prev = core::mem::replace(&mut seen[index], pos as u32 + 1);
        if prev != 0 && data[prev as usize - 1..][..cut] == data[pos..][..cut] {
            shared += cut;
            if shared >= data.len() / 16 {
                return true;
            }
        }
        pos += cut;
    }
    false
}

impl ChunkPool {
    pub(crate) fn new(file_count: usize) -> Self {
        Self {
            multi_file: file_count > 1,
            ..Self::default()
        }
    }

    // Estimate the largest possible stream after this batch. For small
    // streams a single reservation avoids copying the earlier chunks
    // on each growth. For larger streams only cap normal Vec growth
    // so duplicates cannot force large speculative reservations.
    pub(crate) fn plan_batch<'a>(&mut self, files: impl Iterator<Item = &'a KramTxOut>) {
        fn count(tx: &KramTxOut, totals: &mut [usize; SCLASS_COUNT as usize]) {
            for s in &tx.streams {
                totals[stream_group(s.sclass)] += s.data.len();
            }
            for child in &tx.children {
                count(child, totals);
            }
        }
        for (limit, stream) in self.limit.iter_mut().zip(&self.streams) {
            *limit = stream.len();
        }
        for tx in files {
            count(tx, &mut self.limit);
        }
    }

    fn grow(&mut self) {
        let cap = (self.table.len() * 2).max(256);
        let mut table = alloc::vec![HashSlot::default();cap];
        let mask = cap - 1;
        for item in self.table.iter().filter(|s| s.used) {
            let mut i = item.position(mask);
            while table[i].used {
                i = (i + 1) & mask;
            }
            table[i] = *item;
        }
        self.table = table;
    }

    fn intern(&mut self, sc: i32, data: Cow<'_, [u8]>, known: Option<&[u8; 32]>) -> u32 {
        let digest = known.copied().unwrap_or_else(|| {
            let mut out = [0; 32];
            // BLAKE3 reads the complete slice and writes exactly 32 bytes.
            unsafe {
                kram_blake3(data.as_ptr().cast_mut(), data.len(), out.as_mut_ptr());
            }
            out
        });
        if self.chunks.len() * 10 >= self.table.len() * 7 {
            self.grow();
        }
        let item = HashSlot {
            digest,
            class: sc as u8,
            id: self.chunks.len() as u32,
            used: true,
        };
        let mask = self.table.len() - 1;
        let mut i = item.position(mask);
        while self.table[i].used {
            let prev = &self.table[i];
            if prev.class == item.class && prev.digest == item.digest {
                self.dedup_saved += data.len() as u64;
                return prev.id;
            }
            i = (i + 1) & mask;
        }
        // Match the original class first. Source code and prose then
        // join the same output stream in v3 files.
        let group = stream_group(sc);
        let stream = &mut self.streams[group];
        self.chunks.push(KramChunkRec {
            bucket_id: group as u16,
            offset_in_bucket: stream.len() as u64,
            len: data.len() as u64,
        });
        match data {
            Cow::Owned(bytes) if stream.is_empty() => *stream = bytes,
            bytes => {
                let limit = self.limit[group];
                if bytes.len() > stream.capacity() - stream.len()
                    && limit > stream.capacity()
                    && (limit < 2 * stream.capacity() || limit <= 16 << 20)
                {
                    stream.reserve_exact(limit - stream.len());
                }
                stream.extend_from_slice(&bytes);
            }
        }
        self.table[i] = item;
        item.id
    }

    pub(crate) fn add(
        &mut self,
        stream: KramTxStream,
        file_hash: Option<&[u8; 32]>,
    ) -> KramStreamRecipe {
        let sc = stream.sclass;
        let len = stream.data.len();
        let mut chunk_ids = Vec::new();
        if len > 65536
            && should_cut(sc)
            && (self.multi_file || (len >= 8 << 20 && has_repeated_chunks(&stream.data)))
        {
            chunk_ids.reserve_exact(len / 8192 + 4);
            let mut remaining = stream.data.as_slice();
            while !remaining.is_empty() {
                let (chunk, tail) = remaining.split_at(cut_chunk(remaining));
                chunk_ids.push(self.intern(sc, Cow::Borrowed(chunk), None));
                remaining = tail;
            }
        } else if len != 0 {
            // Whole raw files were already hashed by the read workers.
            chunk_ids = alloc::vec![self.intern(sc, Cow::Owned(stream.data), file_hash)];
        }
        KramStreamRecipe {
            sclass: sc,
            raw_len: len as u64,
            chunk_ids,
        }
    }

    // Sample 32-byte strings and group chunks with the earlier text that
    // helps them compress. Return the dictionary size in bytes, or zero to
    // keep the full history. Rearranging chunks never changes their IDs.
    pub(crate) fn text_window(&mut self) -> u32 {
        const LOCAL: usize = 2560 << 10;
        const EXTENDED: usize = 4 << 20;
        let text = &mut self.streams[SCLASS_TEXT_PROSE as usize];
        if !(2 * LOCAL..=u32::MAX as usize).contains(&text.len()) {
            return 0;
        }
        if !self.multi_file || self.dedup_saved >= text.len() as u64 {
            return if text.len() <= 8 << 20 {
                text.len() as u32
            } else {
                0
            };
        }
        let mut seen = Vec::<u32>::new();
        let mut order = Vec::<u64>::new();
        if seen.try_reserve_exact(1 << 18).is_err()
            || order.try_reserve_exact(self.chunks.len()).is_err()
        {
            return 0;
        }
        seen.resize(1 << 18, 0);
        let (mut moved, mut distant) = (0, 0);
        for (id, c) in self.chunks.iter().enumerate() {
            if c.bucket_id as i32 != SCLASS_TEXT_PROSE {
                continue;
            }
            let start = c.offset_in_bucket as usize;
            let bytes = &text[start..][..c.len as usize];
            let mut group = 2 * (start >> 19);
            let (mut hits, mut positions) = (0usize, 0u64);
            text_samples(bytes, |pos, slot| {
                let j = start + pos;
                let prev = core::mem::replace(&mut seen[slot], j as u32) as usize;
                if prev != 0
                    && prev + LOCAL < start
                    && text[prev..prev + 32] == bytes[pos..pos + 32]
                {
                    hits += 1;
                    positions += prev as u64;
                    if j - prev > EXTENDED {
                        distant += 1;
                    }
                }
            });
            if hits >= 2 && hits * 32 * 20 > bytes.len() {
                group = 2 * ((positions / hits as u64) >> 19) as usize + 1;
                moved += bytes.len();
            }
            order.push(((group as u64) << 32) | id as u64);
        }
        drop(seen);
        // Keep the natural order if very few or too many bytes would move.
        if moved < text.len() / 16 || moved > text.len() / 4 {
            return if distant * 32 < text.len() / 256 {
                EXTENDED as u32
            } else {
                0
            };
        }
        let mut sorted = Vec::new();
        if sorted.try_reserve_exact(text.len()).is_err() {
            return 0;
        }
        // The lower half of each key breaks group ties by the original ID.
        unsafe {
            qsort(
                order.as_mut_ptr().cast(),
                order.len(),
                size_of::<u64>(),
                Some(compare_keys),
            );
        }
        for key in order {
            let c = &mut self.chunks[key as u32 as usize];
            let start = c.offset_in_bucket as usize;
            c.offset_in_bucket = sorted.len() as u64;
            sorted.extend_from_slice(&text[start..][..c.len as usize]);
        }
        *text = sorted;
        LOCAL as u32
    }

    // Only nonempty streams become buckets. Move their allocations to
    // the codec workers and store the compact IDs in the archive manifest.
    pub(crate) fn finish(
        self,
        man: &mut KramManifest,
        classes: &mut [i32; 16],
        raw: &mut [KramBuf; 16],
    ) -> usize {
        let mut map = [0u16; SCLASS_COUNT as usize];
        let mut count = 0;
        for (sc, bytes) in self.streams.into_iter().enumerate() {
            if !bytes.is_empty() {
                map[sc] = count as u16;
                classes[count] = sc as i32;
                raw[count] = KramBuf::from_vec(bytes);
                count += 1;
            }
        }
        man.chunks = self.chunks;
        for c in &mut man.chunks {
            c.bucket_id = map[c.bucket_id as usize];
        }
        man.total_dedup_saved = self.dedup_saved;
        count
    }
}

unsafe extern "C" fn compare_keys(a: *mut c_void, b: *mut c_void) -> i32 {
    (*a.cast::<u64>()).cmp(&*b.cast::<u64>()) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_byte_checks_preserve_text_samples_and_order() {
        let mut data = [0u8; 257];
        for (i, byte) in data.iter_mut().enumerate() {
            *byte = if i < 80 {
                (i * 32) as u8
            } else {
                (i * i / 11) as u8
            };
        }
        for len in 0..=data.len() {
            let bytes = &data[..len];
            let mut actual = Vec::new();
            text_samples(bytes, |i, slot| actual.push((i, slot)));
            let expected: Vec<_> = bytes
                .windows(32)
                .enumerate()
                .filter_map(|(i, window)| {
                    let h = (word(window) ^ word(&window[8..])).wrapping_mul(MIX);
                    (h & 31 == 0).then_some((i, (h >> 46) as usize))
                })
                .collect();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn pool_resizes_without_merging_distinct_classes() {
        let mut pool = ChunkPool::new(2);
        for round in 0..2 {
            for n in 0..1024u32 {
                let data = n.to_le_bytes();
                for (index, sc) in [SCLASS_SOURCE_CODE, SCLASS_TEXT_PROSE]
                    .into_iter()
                    .enumerate()
                {
                    let id = pool.intern(sc, Cow::Borrowed(&data), None);
                    assert_eq!(id, 2 * n + index as u32);
                }
            }
            assert_eq!(pool.chunks.len(), 2048);
            assert_eq!(pool.dedup_saved, round * 8192);
        }
        assert_eq!(pool.streams[SCLASS_TEXT_PROSE as usize].len(), 8192);
    }

    #[test]
    fn shared_blocks_allow_both_directions_and_short_final_blocks() {
        const WIDTH: usize = 1 << 20;
        let mut seed = 7u32;
        let unique: Vec<Vec<u8>> = (0..4)
            .map(|_| {
                (0..WIDTH)
                    .map(|_| {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        (seed >> 24) as u8
                    })
                    .collect()
            })
            .collect();
        for order in [
            [0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 3, 3],
            [0, 0, 1, 1, 1, 2, 3, 0, 2, 1, 3, 0],
        ] {
            let mut blocks: Vec<_> = order.iter().map(|&i| unique[i].clone()).collect();
            blocks.last_mut().unwrap().truncate(65);
            let mut m = KramManifest::new(MODE_FAST, (11 * WIDTH + 65) as u64);
            m.buckets.resize_with(7, KramBucketRec::default);
            // The batch starts in the middle of the existing file.
            let mut ids = alloc::vec![0];
            m.chunks.push(KramChunkRec {
                bucket_id: 6,
                offset_in_bucket: 0,
                len: 1,
            });
            let mut slots = Vec::new();
            for b in &mut blocks {
                let raw = KramBuf {
                    data: b.as_mut_ptr(),
                    len: b.len(),
                    cap: b.capacity(),
                };
                ids.push(m.chunks.len() as u32);
                m.chunks.push(KramChunkRec {
                    bucket_id: (m.buckets.len() + slots.len()) as u16,
                    offset_in_bucket: 0,
                    len: b.len() as u64,
                });
                slots.push(BlockSlot {
                    raw,
                    packed: KramBuf::EMPTY,
                    zstd: ptr::null_mut(),
                    planes: false,
                });
            }
            let mut f = KramFileEntry::default();
            f.root.streams = alloc::vec![KramStreamRecipe {
                chunk_ids: ids,
                ..Default::default()
            }]
            .into_boxed_slice();
            m.files.push(f);
            let used = unsafe { pool_share_blocks(&mut m, &mut slots) };
            assert!(m.total_dedup_saved >= (6 * WIDTH) as u64);
            let mut pos = 0;
            for &id in &m.files[0].root.streams[0].chunk_ids[1..] {
                let c = m.chunks[id as usize];
                let index = c.bucket_id as usize - m.buckets.len();
                assert!(index < used);
                let range = c.offset_in_bucket as usize..(c.offset_in_bucket + c.len) as usize;
                assert!(range.end <= slots[index].raw.len);
                let offset = pos % WIDTH;
                assert_eq!(
                    blocks[index][range],
                    unique[order[pos / WIDTH]][offset..offset + c.len as usize]
                );
                pos += c.len as usize;
            }
            assert_eq!(pos as u64, m.total_raw_bytes);
            assert_eq!(
                slots[..used].iter().map(|s| s.raw.len as u64).sum::<u64>() + m.total_dedup_saved,
                m.total_raw_bytes
            );
        }
    }
}
