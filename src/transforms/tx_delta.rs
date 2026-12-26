//! Backups with the same file name can refer to complete lines in an
//! earlier version. One level of references keeps reconstruction bounded.
use crate::*;
use alloc::vec::Vec;

const MAX_BYTES: usize = 512 << 20;
const MAX_MATCHES: usize = 16;
const STRIDE: usize = 128;

#[inline]
fn breaks(bytes: &[u8]) -> usize {
    crate::count_byte(bytes, b'\n')
}

// A final nonempty line without a newline also consumes one line.
fn skip_lines(bytes: &[u8], mut left: usize) -> Option<usize> {
    if left == 0 {
        return Some(0);
    }
    let len = bytes.len();
    let ptr = bytes.as_ptr();
    let mut pos = 0usize;

    #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
    unsafe {
        use core::arch::x86_64::*;
        let nl = _mm256_set1_epi8(b'\n' as i8);
        while len - pos >= 64 {
            let m0 = _mm256_movemask_epi8(_mm256_cmpeq_epi8(
                _mm256_loadu_si256(ptr.add(pos).cast()),
                nl,
            )) as u32;
            let m1 = _mm256_movemask_epi8(_mm256_cmpeq_epi8(
                _mm256_loadu_si256(ptr.add(pos + 32).cast()),
                nl,
            )) as u32;
            let mut mask = u64::from(m0) | (u64::from(m1) << 32);
            let n = mask.count_ones() as usize;
            if n >= left {
                for _ in 1..left {
                    mask &= mask - 1;
                }
                return Some(pos + mask.trailing_zeros() as usize + 1);
            }
            left -= n;
            pos += 64;
        }
        if len - pos >= 32 {
            let mut mask = _mm256_movemask_epi8(_mm256_cmpeq_epi8(
                _mm256_loadu_si256(ptr.add(pos).cast()),
                nl,
            )) as u32;
            let n = mask.count_ones() as usize;
            if n >= left {
                for _ in 1..left {
                    mask &= mask - 1;
                }
                return Some(pos + mask.trailing_zeros() as usize + 1);
            }
            left -= n;
            pos += 32;
        }
        if len - pos >= 16 {
            let nl16 = _mm_set1_epi8(b'\n' as i8);
            let mut mask = _mm_movemask_epi8(_mm_cmpeq_epi8(
                _mm_loadu_si128(ptr.add(pos).cast()),
                nl16,
            )) as u32;
            let n = mask.count_ones() as usize;
            if n >= left {
                for _ in 1..left {
                    mask &= mask - 1;
                }
                return Some(pos + mask.trailing_zeros() as usize + 1);
            }
            left -= n;
            pos += 16;
        }
    }

    #[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
    unsafe {
        use core::arch::x86_64::*;
        let nl = _mm_set1_epi8(b'\n' as i8);
        while len - pos >= 64 {
            let m0 = _mm_movemask_epi8(_mm_cmpeq_epi8(
                _mm_loadu_si128(ptr.add(pos).cast()),
                nl,
            )) as u32;
            let m1 = _mm_movemask_epi8(_mm_cmpeq_epi8(
                _mm_loadu_si128(ptr.add(pos + 16).cast()),
                nl,
            )) as u32;
            let m2 = _mm_movemask_epi8(_mm_cmpeq_epi8(
                _mm_loadu_si128(ptr.add(pos + 32).cast()),
                nl,
            )) as u32;
            let m3 = _mm_movemask_epi8(_mm_cmpeq_epi8(
                _mm_loadu_si128(ptr.add(pos + 48).cast()),
                nl,
            )) as u32;
            let mut mask = u64::from(m0)
                | (u64::from(m1) << 16)
                | (u64::from(m2) << 32)
                | (u64::from(m3) << 48);
            let n = mask.count_ones() as usize;
            if n >= left {
                for _ in 1..left {
                    mask &= mask - 1;
                }
                return Some(pos + mask.trailing_zeros() as usize + 1);
            }
            left -= n;
            pos += 64;
        }
        while len - pos >= 16 {
            let mut mask = _mm_movemask_epi8(_mm_cmpeq_epi8(
                _mm_loadu_si128(ptr.add(pos).cast()),
                nl,
            )) as u32;
            let n = mask.count_ones() as usize;
            if n >= left {
                for _ in 1..left {
                    mask &= mask - 1;
                }
                return Some(pos + mask.trailing_zeros() as usize + 1);
            }
            left -= n;
            pos += 16;
        }
    }

    while pos < len {
        if bytes[pos] == b'\n' {
            left -= 1;
            if left == 0 {
                return Some(pos + 1);
            }
        }
        pos += 1;
    }
    (left == 1 && !bytes.is_empty() && !bytes.ends_with(b"\n")).then_some(len)
}

fn enough_lines(bytes: &[u8]) -> bool {
    // Three breaks and at least one byte in the fourth line.
    if bytes.len() < 4 {
        return false;
    }
    let prefix = &bytes[..bytes.len() - 1];
    let Some(i0) = crate::find_byte(prefix, b'\n') else {
        return false;
    };
    let rest = &prefix[i0 + 1..];
    let Some(i1) = crate::find_byte(rest, b'\n') else {
        return false;
    };
    crate::find_byte(&rest[i1 + 1..], b'\n').is_some()
}

#[inline]
fn first_line(bytes: &[u8]) -> &[u8] {
    match crate::find_byte(bytes, b'\n') {
        Some(last) => &bytes[..=last],
        None => bytes,
    }
}

// Hashes only choose a chain. Byte comparisons determine every match.
// Work in machine words to reduce the number of dependent multiplies.
fn line_key(bytes: &[u8]) -> usize {
    let (words, tail) = bytes.as_chunks::<8>();
    let mut h = bytes.len() as u64;
    for word in words {
        h = (h ^ u64::from_le_bytes(*word)).wrapping_mul(0x9e3779b185ebca87);
    }
    let mut last = [0; 8];
    last[..tail.len()].copy_from_slice(tail);
    h = (h ^ u64::from_le_bytes(last)).wrapping_mul(0xd6e8feb86659fd93);
    (h ^ (h >> 32)) as usize
}

#[derive(Clone, Copy, Default)]
struct Chain {
    first: u32,
    last: u32,
}

struct Position {
    offset: u32,
    line: u32,
    next: u32,
}

struct Index {
    heads: Vec<Chain>,
    items: Vec<Position>,
}

impl Index {
    fn build(base: &[u8]) -> Option<Self> {
        let slots = (base.len() / 32).clamp(16, 1 << 19).next_power_of_two();
        let mut heads = Vec::new();
        heads.try_reserve_exact(slots).ok()?;
        heads.resize(slots, Chain::default());
        let mut items: Vec<Position> = Vec::new();
        items.try_reserve_exact(slots / 2).ok()?;
        let mut previous: &[u8] = &[];
        let (mut line, mut offset, mut streak) = (0, 0, 0);
        while offset < base.len() {
            let text = first_line(&base[offset..]);
            streak = if text == previous { streak + 1 } else { 1 };
            // The fallback search considers only the first 16 exact matches.
            // A later copy in the same streak can only be used by the cursor.
            if streak <= MAX_MATCHES {
                let chain = &mut heads[line_key(text) & (slots - 1)];
                let id = items.len() as u32 + 1;
                if chain.last == 0 {
                    chain.first = id;
                } else {
                    items[chain.last as usize - 1].next = id;
                }
                chain.last = id;
                if items.len() == items.capacity() {
                    items.try_reserve(1).ok()?;
                }
                items.push(Position {
                    offset: offset as u32,
                    line,
                    next: 0,
                });
            }
            line += 1;
            previous = text;
            offset += text.len();
        }
        Some(Self { heads, items })
    }

    fn best(&self, base: &[u8], target: &[u8], line: &[u8]) -> Option<Run> {
        let mut next = self.heads[line_key(line) & (self.heads.len() - 1)].first;
        let mut best = Run::default();
        let mut matches = 0;
        while next != 0 {
            let position = &self.items[next as usize - 1];
            next = position.next;
            let start = position.offset as usize;
            let remaining = &base[start..];
            if !line_matches(remaining, line) {
                continue;
            }
            matches += 1;
            if remaining.len() > best.bytes {
                let bytes = shared_lines(remaining, target);
                if bytes > best.bytes {
                    best = Run {
                        offset: start,
                        line: position.line as usize,
                        bytes,
                    };
                }
            }
            if matches == MAX_MATCHES || best.bytes == target.len() {
                break;
            }
        }
        (best.bytes != 0).then_some(best)
    }
}

#[derive(Default)]
struct Run {
    offset: usize,
    line: usize,
    bytes: usize,
}

fn line_matches(base: &[u8], line: &[u8]) -> bool {
    (line.ends_with(b"\n") || base.len() == line.len()) && base.starts_with(line)
}

// Return the number of bytes in the longest run of complete matching lines.
// An unterminated last line must be the last line in both inputs.
fn shared_lines(base: &[u8], target: &[u8]) -> usize {
    let pos = crate::common_prefix_len(base, target);
    if pos == base.len() && pos == target.len() {
        return pos;
    }
    crate::rfind_byte(&target[..pos], b'\n').map_or(0, |i| i + 1)
}

fn encode(base: &[u8], target: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let probe = target.len().min(1024);
    if crate::find_byte(&target[..probe], 0).is_some()
        || !enough_lines(base)
        || !enough_lines(target)
    {
        return None;
    }
    let mut index = None;
    let mut ops = Vec::new();
    let mut literals = Vec::new();
    let (mut cursor, mut base_pos) = (0, 0);
    let (mut pos, mut literal_start) = (0, 0);
    while pos < target.len() {
        let rest = &target[pos..];
        let line = first_line(rest);
        let run = if line_matches(&base[base_pos..], line) {
            Some(Run {
                offset: base_pos,
                line: cursor,
                bytes: shared_lines(&base[base_pos..], rest),
            })
        } else {
            if index.is_none() {
                index = Some(Index::build(base)?);
            }
            index.as_ref()?.best(base, rest, line)
        };
        if let Some(found) = run {
            if pos != literal_start {
                ops.push(1);
                ops.put_size(pos - literal_start);
                literals.extend_from_slice(&target[literal_start..pos]);
            }
            let bytes = &rest[..found.bytes];
            let count = breaks(bytes) + usize::from(!bytes.ends_with(b"\n"));
            ops.push(0);
            ops.put_size(zigzag_enc(found.line as i64 - cursor as i64) as usize);
            ops.put_size(count);
            cursor = found.line + count;
            base_pos = found.offset + found.bytes;
            pos += found.bytes;
            literal_start = pos;
        } else {
            pos += line.len();
        }
        // The amount of literal data and operation bytes can only increase.
        if ops.len() + literals.len() + pos - literal_start + 16 >= target.len() {
            return None;
        }
    }
    if pos != literal_start {
        ops.push(1);
        ops.put_size(pos - literal_start);
        literals.extend_from_slice(&target[literal_start..pos]);
    }
    if (target.len() - literals.len()) * 100 < target.len() * 35
        || ops.len() + literals.len() + 16 >= target.len()
    {
        return None;
    }
    Some((ops, literals))
}

pub(crate) unsafe fn tx_delta_forward(
    base_id: u32,
    base: *mut u8,
    blen: usize,
    target: *mut u8,
    tlen: usize,
    out: *mut KramTxOut,
) -> bool {
    if !(64..=i32::MAX as usize).contains(&blen) || !(64..=i32::MAX as usize).contains(&tlen) {
        return false;
    }
    let base = core::slice::from_raw_parts(base, blen);
    let target = core::slice::from_raw_parts(target, tlen);
    let Some((ops, literals)) = encode(base, target) else {
        return false;
    };
    *out = KramTxOut::new(TX_DELTA_REF);
    (*out).meta.extend_from_slice(&base_id.to_le_bytes());
    (*out).meta.put_size(tlen);
    (*out).push(SCLASS_COLUMN_SMALL_IDS, ops);
    (*out).push(SCLASS_SOURCE_CODE, literals);
    true
}

pub(crate) unsafe fn tx_delta_base_idx(meta: *const u8, len: usize, id: *mut u32) -> bool {
    if len < 4 {
        return false;
    }
    *id = u32::from_le_bytes(meta.cast::<[u8; 4]>().read());
    true
}

// A cumulative count every 128 bytes uses at most 1/32 of the base size
// plus one counter, even when every byte is a newline.
fn line_offset(base: &[u8], counts: &[u32], line: usize) -> Option<usize> {
    if line == 0 {
        return Some(0);
    }
    let block = counts.partition_point(|&n| (n as usize) < line);
    if block == counts.len() {
        return (line == *counts.last()? as usize + 1 && !base.ends_with(b"\n"))
            .then_some(base.len());
    }
    let previous = if block == 0 {
        0
    } else {
        counts[block - 1] as usize
    };
    let pos = block * STRIDE;
    Some(pos + skip_lines(&base[pos..], line - previous)?)
}

fn decode(
    base: &[u8],
    expected: usize,
    operations: &[u8],
    data: &[u8],
    output: &mut Vec<u8>,
) -> Option<()> {
    if expected > MAX_BYTES || base.len() > MAX_BYTES || output.len() > expected {
        return None;
    }
    let mut counts = Vec::new();
    let mut ops = Decoder::new(operations);
    let mut literals = Decoder::new(data);
    output.try_reserve_exact(expected - output.len()).ok()?;
    let (mut cursor, mut base_pos) = (0usize, 0usize);
    while ops.remaining() != 0 {
        let bytes = match ops.byte()? {
            0 => {
                let delta = zigzag_dec(ops.varint()?);
                let first = cursor.checked_add_signed(isize::try_from(delta).ok()?)?;
                let run = usize::try_from(ops.varint()?).ok()?;
                cursor = first.checked_add(run)?;
                // Forward copies visit each base byte at most once, even
                // across deleted lines. Only a backward seek needs the index.
                let start = if delta == 0 {
                    base_pos
                } else if delta > 0 && counts.is_empty() {
                    base_pos + skip_lines(&base[base_pos..], delta as usize)?
                } else {
                    if counts.is_empty() {
                        counts.try_reserve_exact(base.len().div_ceil(STRIDE)).ok()?;
                        let mut lines = 0;
                        for block in base.chunks(STRIDE) {
                            lines += breaks(block);
                            counts.push(lines as u32);
                        }
                    }
                    line_offset(base, &counts, first)?
                };
                base_pos = if counts.is_empty() {
                    start + skip_lines(&base[start..], run)?
                } else {
                    line_offset(base, &counts, cursor)?
                };
                &base[start..base_pos]
            }
            1 => literals.read(usize::try_from(ops.varint()?).ok()?)?,
            _ => return None,
        };
        if bytes.len() > expected - output.len() {
            return None;
        }
        output.extend_from_slice(bytes);
    }
    (output.len() == expected && literals.remaining() == 0).then_some(())
}

pub(crate) unsafe fn tx_delta_inverse(
    meta: *const u8,
    len: usize,
    streams: *const KramBuf,
    count: usize,
    base: *const u8,
    blen: usize,
    size: usize,
    out: *mut KramBuf,
) -> bool {
    if count != 2 || len < 4 || blen > MAX_BYTES {
        return false;
    }
    let mut args = Decoder::new(core::slice::from_raw_parts(meta.add(4), len - 4));
    let Some(n) = args.varint() else {
        return false;
    };
    if n > size.min(MAX_BYTES) as u64 {
        return false;
    }
    let base = if blen == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(base, blen)
    };
    let mut output = (*out).take_vec();
    let ok = decode(
        base,
        n as usize,
        (*streams).bytes(),
        (*streams.add(1)).bytes(),
        &mut output,
    );
    *out = KramBuf::from_vec(output);
    ok.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_boundaries_match_scalar_scan() {
        for spacing in [1, 3, 16, 29, 128, 257, 1024] {
            let mut bytes = [b'x'; 387];
            for i in (spacing - 1..bytes.len()).step_by(spacing) {
                bytes[i] = b'\n';
            }
            for len in [0, 1, 15, 16, 17, 127, 128, 129, 256, 387] {
                let base = &bytes[..len];
                let mut offsets = vec![0];
                for (i, &byte) in base.iter().enumerate() {
                    if byte == b'\n' {
                        offsets.push(i + 1);
                    }
                }
                assert_eq!(breaks(base), offsets.len() - 1);
                if offsets.last() != Some(&len) {
                    offsets.push(len);
                }
                let counts: Vec<_> = base
                    .chunks(STRIDE)
                    .scan(0u32, |count, block| {
                        *count += breaks(block) as u32;
                        Some(*count)
                    })
                    .collect();
                for line in 0..=offsets.len() {
                    let expected = offsets.get(line).copied();
                    assert_eq!(skip_lines(base, line), expected);
                    assert_eq!(line_offset(base, &counts, line), expected);
                }
            }
        }
    }

    #[test]
    fn sequential_copies_can_switch_to_indexed_seeks() {
        let mut restored = Vec::new();
        let expected = b"a\n!b\ndb\nc\nd";
        let ops = [0, 0, 1, 1, 1, 0, 0, 1, 0, 2, 1, 0, 5, 2, 0, 0, 1];
        decode(b"a\nb\nc\nd", expected.len(), &ops, b"!", &mut restored).unwrap();
        assert_eq!(restored, expected);
        for ops in [&[0, 0, 5][..], &[0, 8, 1], &[0, 10, 0], &[0, 0, 4, 0, 0, 1]] {
            assert!(decode(b"a\nb\nc\nd", 7, ops, b"", &mut Vec::new()).is_none());
        }
    }

    #[test]
    fn moves_whole_lines_and_keeps_unterminated_edits() {
        let mut base = b"section one\r\n".repeat(32);
        base.extend_from_slice(&b"\n".repeat(40));
        base.extend_from_slice(&b"section two\n".repeat(37));
        base.extend_from_slice(b"last line");
        let mut target = b"section two\n".repeat(37);
        target.extend_from_slice(b"new content\n");
        target.extend_from_slice(&b"section one\r\n".repeat(32));
        target.extend_from_slice(&b"\n".repeat(40));
        target.extend_from_slice(b"last");
        let (ops, literals) = encode(&base, &target).unwrap();
        assert_eq!(literals, b"new content\nlast");
        let mut result = Vec::new();
        decode(&base, target.len(), &ops, &literals, &mut result).unwrap();
        assert_eq!(result, target);
        assert_eq!(shared_lines(b"x\ny", b"x\ny\n"), 2);
        assert_eq!(shared_lines(b"x\ny", b"x\ny"), 3);
    }

    #[test]
    fn literal_lengths_come_from_the_operations_stream() {
        let mut restored = Vec::new();
        decode(
            b"ab\ncd",
            7,
            &[0, 0, 1, 1, 2, 0, 0, 1],
            b"\xff\n",
            &mut restored,
        )
        .unwrap();
        assert_eq!(restored, b"ab\n\xff\ncd");
        for ops in [
            &[0, 1, 1][..],
            &[0, 0, 3],
            &[1, 3],
            &[1, 0x80],
            &[2],
            &[0, 0],
        ] {
            assert!(decode(b"a\nb", 3, ops, b"hi", &mut Vec::new()).is_none());
        }
        assert!(decode(b"a\nb", 2, &[1, 2], b"abc", &mut Vec::new()).is_none());
        assert!(decode(b"a\nb", 1, &[0, 0, 1], &[], &mut Vec::new()).is_none());
    }

    #[test]
    fn enough_lines_and_skip_lines_boundary_cases() {
        assert!(!enough_lines(b""));
        assert!(!enough_lines(b"\n\n\n"));
        assert!(enough_lines(b"\n\n\na"));
        assert!(enough_lines(b"\n\n\n\n"));
        assert!(!enough_lines(b"a\nb\nc\n"));
        assert!(enough_lines(b"a\nb\nc\nd"));
        for len in [31, 32, 33, 47, 48, 49, 63, 64, 65, 95, 96, 97, 127, 128, 129] {
            let mut buf = vec![b'a'; len];
            for i in (0..len).step_by(7) {
                buf[i] = b'\n';
            }
            let mut expected = vec![0];
            for (i, &b) in buf.iter().enumerate() {
                if b == b'\n' {
                    expected.push(i + 1);
                }
            }
            if expected.last() != Some(&len) {
                expected.push(len);
            }
            for line in 0..=expected.len() {
                assert_eq!(skip_lines(&buf, line), expected.get(line).copied());
            }
        }
    }
}
