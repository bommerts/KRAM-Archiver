//! Backups with the same file name can refer to complete lines in an
//! earlier version. One level of references keeps reconstruction bounded.
use crate::*;
use alloc::vec::Vec;

const MAX_BYTES: usize = 512 << 20;
const MAX_MATCHES: usize = 16;
const STRIDE: usize = 128;

fn breaks(bytes: &[u8]) -> usize {
    bytes.iter().map(|&b| usize::from(b == b'\n')).sum()
}

fn enough_lines(bytes: &[u8]) -> bool {
    // Three breaks and at least one byte in the fourth line.
    bytes[..bytes.len().saturating_sub(1)]
        .iter()
        .filter(|&&b| b == b'\n')
        .nth(2)
        .is_some()
}

fn first_line(bytes: &[u8]) -> &[u8] {
    // The platform memchr is vectorized. It reads only this slice.
    let newline = unsafe { memchr(bytes.as_ptr().cast_mut().cast(), 10, bytes.len()) };
    if newline.is_null() {
        bytes
    } else {
        let last = newline as usize - bytes.as_ptr() as usize;
        &bytes[..=last]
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
    let stop = base.len().min(target.len());
    let mut pos = 0;
    for (x, y) in base
        .as_chunks::<32>()
        .0
        .iter()
        .zip(target.as_chunks::<32>().0)
    {
        if x != y {
            break;
        }
        pos += 32;
    }
    while pos < stop && base[pos] == target[pos] {
        pos += 1;
    }
    if pos == base.len() && pos == target.len() {
        return pos;
    }
    target[..pos]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1)
}

fn encode(base: &[u8], target: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    if target[..target.len().min(1024)].contains(&0) || !enough_lines(base) || !enough_lines(target)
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
fn line_offset(base: &[u8], counts: &[u32], line: usize) -> usize {
    if line == 0 {
        return 0;
    }
    let block = counts.partition_point(|&n| (n as usize) < line);
    if block == counts.len() {
        return base.len();
    }
    let previous = if block == 0 {
        0
    } else {
        counts[block - 1] as usize
    };
    let mut left = line - previous;
    let mut pos = block * STRIDE;
    while left > 0 && pos < base.len() {
        if base[pos] == b'\n' {
            left -= 1;
        }
        pos += 1;
    }
    pos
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
    counts.try_reserve_exact(base.len().div_ceil(STRIDE)).ok()?;
    let mut lines = 0;
    for block in base.chunks(STRIDE) {
        lines += breaks(block);
        counts.push(lines as u32);
    }
    if !base.is_empty() && !base.ends_with(b"\n") {
        lines += 1;
    }
    let mut ops = Decoder::new(operations);
    let mut literals = Decoder::new(data);
    output.try_reserve_exact(expected - output.len()).ok()?;
    let mut cursor = 0usize;
    while ops.remaining() != 0 {
        let bytes = match ops.byte()? {
            0 => {
                let delta = zigzag_dec(ops.varint()?);
                let first = cursor.checked_add_signed(isize::try_from(delta).ok()?)?;
                let run = usize::try_from(ops.varint()?).ok()?;
                cursor = first.checked_add(run)?;
                if cursor > lines {
                    return None;
                }
                &base[line_offset(base, &counts, first)..line_offset(base, &counts, cursor)]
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
    out: *mut KramBuf,
) -> bool {
    if count != 2 || len < 4 || blen > MAX_BYTES {
        return false;
    }
    let mut args = Decoder::new(core::slice::from_raw_parts(meta.add(4), len - 4));
    let Some(n) = args.varint() else {
        return false;
    };
    if n > MAX_BYTES as u64 {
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
}
