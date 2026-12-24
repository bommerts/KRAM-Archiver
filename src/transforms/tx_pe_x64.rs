//! Group executable code, absolute branch targets and non-code data into
//! separate streams. Each candidate consumes one flag, even when its target
//! is outside the image and the relative address stays in the code stream.
use crate::*;
use alloc::vec::Vec;

const CODE: usize = 0;
const CALL: usize = 1;
const JUMP: usize = 2;
const RIP: usize = 3;
const FLAGS: usize = 4;
const DATA: usize = 5;
const CLASSES: [i32; 6] = [
    SCLASS_EXECUTABLE_CODE,
    SCLASS_EXECUTABLE_CODE,
    SCLASS_EXECUTABLE_CODE,
    SCLASS_EXECUTABLE_CODE,
    SCLASS_COLUMN_SMALL_IDS,
    SCLASS_EXECUTABLE_DATA,
];

#[derive(Clone, Copy)]
struct Section {
    offset: usize,
    size: usize,
    address: u32,
}

struct Image {
    x64: bool,
    limit: u32,
    code: Vec<Section>,
}

#[inline]
fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}

impl Image {
    fn parse(bytes: &[u8]) -> Self {
        let mut image = Self {
            x64: bytes.starts_with(b"\x7fELF\x02"),
            limit: (bytes.len().min(1 << 28) * 4) as u32,
            code: Vec::new(),
        };
        if bytes.starts_with(b"MZ") {
            if let Some(offset) = bytes.get(0x3c..0x40).map(word) {
                if let Some(pe) = bytes.get(offset as usize..) {
                    image.read_sections(pe, bytes.len());
                }
            }
        }
        // Files without a usable section table use one contiguous code stream.
        if image.code.is_empty() {
            image.code.push(Section {
                offset: 0,
                size: bytes.len(),
                address: 0,
            });
        }
        image
    }

    fn read_sections(&mut self, pe: &[u8], file_len: usize) {
        if pe.len() < 24 || !pe.starts_with(b"PE\0\0") {
            return;
        }
        self.x64 = pe[4..6] == [0x64, 0x86];
        let count = u16::from_le_bytes([pe[6], pe[7]]) as usize;
        let opt_size = u16::from_le_bytes([pe[20], pe[21]]) as usize;
        let end = 24 + opt_size;
        if opt_size >= 60 && end <= pe.len() {
            let size = word(&pe[24 + 56..]);
            if (1..1 << 30).contains(&size) {
                self.limit = size;
            }
        }
        if !(1..=128).contains(&count) {
            return;
        }
        let Some(table) = pe.get(end..end + 40 * count) else {
            return;
        };
        for header in table.as_chunks::<40>().0 {
            let size = word(&header[16..]) as usize;
            let offset = word(&header[20..]) as usize;
            if word(&header[36..]) & 0x20000020 != 0 && size >= 256 && offset + size <= file_len {
                let address = word(&header[12..]);
                // Keep the first section when two headers start at the same byte.
                let at = self.code.partition_point(|s| s.offset <= offset);
                self.code.insert(
                    at,
                    Section {
                        offset,
                        size,
                        address,
                    },
                );
            }
        }
        let mut end = 0;
        self.code.retain(|s| {
            if s.offset < end {
                return false;
            }
            end = s.offset + s.size;
            true
        });
    }
}

// All bytes after the first byte of a recognized prefix are disjoint from
// the set of prefix starts. An unchanged prefix therefore uses one flag on
// both paths, even when its four displacement bytes start another prefix.
#[inline]
fn candidate(code: &[u8], remaining: usize, x64: bool) -> Option<(usize, usize)> {
    if remaining < 5 {
        return None;
    }
    match code {
        [0xe8, ..] => Some((1, CALL)),
        [0xe9, ..] => Some((1, JUMP)),
        [0x0f, 0x80..=0x8f, ..] if remaining >= 6 => Some((2, JUMP)),
        [0xff, 0x15 | 0x25, ..] if x64 && remaining >= 6 => Some((2, RIP)),
        [0x44 | 0x48 | 0x4c, 0x8d | 0x8b | 0x89 | 0x3b | 0x39 | 0x03 | 0x2b | 0x85, m, ..]
            if x64 && remaining >= 7 && m & 0xc7 == 5 =>
        {
            Some((3, RIP))
        }
        _ => None,
    }
}

// Input and output scan the same prefix classes. Reject whole runs of
// ordinary bytes before doing individual length, address and flag checks.
// A transformed address can contain more prefixes, so skip mask bits for
// positions the caller has already consumed.
#[derive(Default)]
struct Prefixes {
    base: usize,
    mask: u32,
}

impl Prefixes {
    #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
    #[inline]
    fn possible(bytes: &[u8; 34], x64: bool) -> u32 {
        use core::arch::x86_64::*;
        // The three overlapping 32-byte windows end at bytes 31, 32 and 33.
        // False positives (including 0x40) go through candidate below.
        unsafe {
            let p = bytes.as_ptr();
            let a = _mm256_loadu_si256(p.cast());
            let b = _mm256_loadu_si256(p.add(1).cast());
            let eq = |v, byte: u8| _mm256_cmpeq_epi8(v, _mm256_set1_epi8(byte as i8));
            let masked = |v, mask: u8| _mm256_and_si256(v, _mm256_set1_epi8(mask as i8));
            let either = _mm256_or_si256;
            let both = _mm256_and_si256;
            let direct = eq(masked(a, 0xfe), 0xe8);
            let branch = both(eq(a, 0x0f), eq(masked(b, 0xf0), 0x80));
            let mut mask = either(direct, branch);
            if x64 {
                let c = _mm256_loadu_si256(p.add(2).cast());
                let indirect = both(eq(a, 0xff), either(eq(b, 0x15), eq(b, 0x25)));
                let relative = both(eq(masked(a, 0xf3), 0x40), eq(masked(c, 0xc7), 5));
                mask = either(mask, either(indirect, relative));
            }
            _mm256_movemask_epi8(mask) as u32
        }
    }

    #[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
    #[inline]
    fn possible(bytes: &[u8; 34], x64: bool) -> u32 {
        use core::arch::x86_64::*;
        #[inline(always)]
        unsafe fn scan16(p: *const u8, x64: bool) -> u32 {
            let a = _mm_loadu_si128(p.cast());
            let b = _mm_loadu_si128(p.add(1).cast());
            let eq = |v, byte: u8| _mm_cmpeq_epi8(v, _mm_set1_epi8(byte as i8));
            let masked = |v, mask: u8| _mm_and_si128(v, _mm_set1_epi8(mask as i8));
            let either = _mm_or_si128;
            let both = _mm_and_si128;
            let direct = eq(masked(a, 0xfe), 0xe8);
            let branch = both(eq(a, 0x0f), eq(masked(b, 0xf0), 0x80));
            let mut mask = either(direct, branch);
            if x64 {
                let c = _mm_loadu_si128(p.add(2).cast());
                let indirect = both(eq(a, 0xff), either(eq(b, 0x15), eq(b, 0x25)));
                let relative = both(eq(masked(a, 0xf3), 0x40), eq(masked(c, 0xc7), 5));
                mask = either(mask, either(indirect, relative));
            }
            _mm_movemask_epi8(mask) as u32
        }
        // Pair two 16-byte SSE2 scans over bytes 0..18 and 16..34 to cover all 32 positions.
        unsafe {
            let p = bytes.as_ptr();
            scan16(p, x64) | (scan16(p.add(16), x64) << 16)
        }
    }

    #[inline]
    fn next(
        &mut self,
        code: &[u8],
        pos: usize,
        remaining: usize,
        x64: bool,
    ) -> Option<(usize, usize, usize)> {
        if remaining < 5 || pos >= code.len() {
            return None;
        }
        let end = pos.saturating_add(remaining - 4).min(code.len());
        loop {
            if self.mask == 0 {
                if self.base >= end {
                    return None;
                }
                #[cfg(target_arch = "x86_64")]
                if let Some(bytes) = code[self.base..].first_chunk::<34>() {
                    self.mask = Self::possible(bytes, x64);
                    if self.mask == 0 {
                        self.base += 32;
                        continue;
                    }
                }
                if self.mask == 0 {
                    self.mask = u32::MAX;
                }
            }
            let i = self.base + self.mask.trailing_zeros() as usize;
            self.mask &= self.mask - 1;
            if self.mask == 0 {
                self.base += 32;
            }
            if i >= end {
                return None;
            }
            if i >= pos {
                if let Some((prefix, stream)) = candidate(&code[i..], remaining - (i - pos), x64) {
                    return Some((i, prefix, stream));
                }
            }
        }
    }
}

#[derive(Default)]
struct Output {
    streams: [Vec<u8>; 6],
    flags: usize,
}

impl Output {
    fn encode_code(&mut self, bytes: &[u8], section: &Section, image: &Image) {
        let mut pos = 0;
        let mut start = 0;
        let mut prefixes = Prefixes::default();
        while let Some((offset, prefix, stream)) =
            prefixes.next(bytes, pos, bytes.len() - pos, image.x64)
        {
            pos = offset;
            let addr = pos + prefix;
            let next = addr + 4;
            let target = section
                .address
                .wrapping_add(next as u32)
                .wrapping_add(word(&bytes[addr..]));
            if self.flags.is_multiple_of(8) {
                self.streams[FLAGS].push(0);
            }
            if target < image.limit {
                self.streams[FLAGS][self.flags / 8] |= 1 << (self.flags % 8);
                self.streams[CODE].extend_from_slice(&bytes[start..addr]);
                self.streams[stream].extend_from_slice(&target.to_be_bytes());
                pos = next;
                start = next;
            } else {
                pos += 1;
            }
            self.flags += 1;
        }
        if start < bytes.len() {
            self.streams[CODE].extend_from_slice(&bytes[start..]);
        }
    }
}

fn encode(bytes: &[u8]) -> (Vec<u8>, [Vec<u8>; 6]) {
    let image = Image::parse(bytes);
    let size: usize = image.code.iter().map(|section| section.size).sum();
    let mut out = Output::default();
    out.streams[CODE].reserve_exact(size);
    out.streams[DATA].reserve_exact(bytes.len() - size);
    let mut cursor = 0;
    let mut parts = image.code.len();
    for s in &image.code {
        parts += usize::from(s.offset > cursor);
        cursor = s.offset + s.size;
    }
    parts += usize::from(cursor < bytes.len());
    let mut meta = Vec::with_capacity(10 * parts + 3);
    meta.push(u8::from(image.x64));
    meta.put_size(parts);
    cursor = 0;
    for section in &image.code {
        if cursor < section.offset {
            meta.push(0);
            meta.put_size(section.offset - cursor);
            meta.extend_from_slice(&[0; 4]);
            out.streams[DATA].extend_from_slice(&bytes[cursor..section.offset]);
        }
        meta.push(1);
        meta.put_size(section.size);
        meta.extend_from_slice(&section.address.to_le_bytes());
        cursor = section.offset + section.size;
        out.encode_code(&bytes[section.offset..cursor], section, &image);
    }
    if cursor < bytes.len() {
        meta.push(0);
        meta.put_size(bytes.len() - cursor);
        meta.extend_from_slice(&[0; 4]);
        out.streams[DATA].extend_from_slice(&bytes[cursor..]);
    }
    (meta, out.streams)
}

#[cfg(test)]
fn decode(meta: &[u8], streams: [&[u8]; 6], output: &mut Vec<u8>) -> Option<()> {
    restore_executable(meta, streams, &mut Restored::buffer(output))
}

pub(crate) fn restore_executable(
    meta: &[u8],
    streams: [&[u8]; 6],
    output: &mut Restored,
) -> Option<()> {
    let mut header = Decoder::new(meta);
    let x64 = header.byte()? != 0;
    let parts = header.varint()?;
    // Each part needs at least 6 bytes in meta (1 kind + 1 varint + 4 address).
    if parts > (header.remaining() / 6) as u64 {
        return None;
    }
    let [mut code_stream, mut call, mut jump, mut rip, flags, mut data_stream] = streams;
    // A saved target always replaces exactly four bytes. The stream sizes
    // bound allocation even when the header claims a much larger image.
    let expected = code_stream
        .len()
        .checked_add(call.len())?
        .checked_add(jump.len())?
        .checked_add(rip.len())?
        .checked_add(data_stream.len())?;
    output.reserve(expected)?;
    let mut flag = 0usize;
    for _ in 0..parts {
        let is_code = header.byte()? != 0;
        let size = usize::try_from(header.varint()?).ok()?;
        let address = word(header.read(4)?);
        if !is_code {
            let (data, tail) = data_stream.split_at_checked(size)?;
            if !data.is_empty() {
                output.append(data)?;
            }
            data_stream = tail;
            continue;
        }
        let code = code_stream;
        let mut pos = 0;
        let mut start = 0;
        let mut left = size;
        let mut prefixes = Prefixes::default();
        while let Some((offset, prefix, stream)) = prefixes.next(code, pos, left, x64) {
            left -= offset - pos;
            pos = offset;
            let Some(&bits) = flags.get(flag >> 3) else {
                if pos > start {
                    output.append(&code[start..pos])?;
                }
                return None;
            };
            let changed = bits & (1 << (flag & 7)) != 0;
            flag += 1;
            if changed {
                let target_stream = match stream {
                    CALL => &mut call,
                    JUMP => &mut jump,
                    _ => &mut rip,
                };
                let Some((bytes, tail)) = target_stream.split_at_checked(4) else {
                    // The original decoder already emitted a one-byte opcode.
                    let end = pos + usize::from(prefix == 1);
                    if end > start {
                        output.append(&code[start..end])?;
                    }
                    return None;
                };
                *target_stream = tail;
                pos += prefix;
                left -= prefix + 4;
                let target = u32::from_be_bytes(bytes.try_into().ok()?);
                let disp = target
                    .wrapping_sub(address)
                    .wrapping_sub((size - left) as u32);
                let lit = &code[start..pos];
                let disp_bytes = disp.to_le_bytes();
                if lit.len() <= Restored::BLOCK - 4 {
                    let buf = output.block(lit.len() + 4)?;
                    if !lit.is_empty() {
                        buf.extend_from_slice(lit);
                    }
                    buf.extend_from_slice(&disp_bytes);
                } else {
                    output.append(lit)?;
                    output.block(4)?.extend_from_slice(&disp_bytes);
                }
                start = pos;
                continue;
            }
            pos += 1;
            left -= 1;
        }
        let tail = left.min(code.len() - pos);
        pos += tail;
        left -= tail;
        if pos > start {
            output.append(&code[start..pos])?;
        }
        if left != 0 {
            return None;
        }
        code_stream = &code[pos..];
    }
    (code_stream.is_empty()
        && call.is_empty()
        && jump.is_empty()
        && rip.is_empty()
        && data_stream.is_empty())
    .then_some(())
}

pub(crate) unsafe fn tx_pe_x64_forward(data: *const u8, len: usize, out: *mut KramTxOut) -> bool {
    if len < 1024 {
        return false;
    }
    let (meta, streams) = encode(core::slice::from_raw_parts(data, len));
    *out = KramTxOut::new(TX_PE_X64);
    (*out).meta = meta;
    for (class, stream) in CLASSES.into_iter().zip(streams) {
        (*out).push(class, stream);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_sections_and_restore_targets() {
        let mut input = [0; 2048];
        input[..2].copy_from_slice(b"MZ");
        input[60] = 128;
        input[128..136].copy_from_slice(b"PE\0\0\x64\x86\x03\0");
        // Ignore an overlapping section and sort by file position.
        for (i, offset) in [1536u32, 1280, 1024].into_iter().enumerate() {
            let header = &mut input[152 + i * 40..];
            header[12..16].copy_from_slice(&offset.to_le_bytes());
            header[16..20].copy_from_slice(&512u32.to_le_bytes());
            header[20..24].copy_from_slice(&offset.to_le_bytes());
            header[36] = 32;
        }
        input[1024] = 0xe8;
        input[1536..1538].copy_from_slice(b"\x0f\x82");
        input[1552..1555].copy_from_slice(b"\x48\x8d\x05");
        input[1568..1574].copy_from_slice(b"\xff\x15\x00\x00\x00\x40");
        input[2046..].copy_from_slice(b"\xe9\xff");
        let (meta, streams) = encode(&input);
        assert_eq!(streams[CALL], 1029u32.to_be_bytes());
        assert_eq!(streams[JUMP], 1542u32.to_be_bytes());
        assert_eq!(streams[RIP], 1559u32.to_be_bytes());
        assert_eq!(streams[DATA], input[..1024]);
        assert_eq!(streams[FLAGS], [7]);
        let mut decoded = Vec::new();
        let mut borrowed = streams.each_ref().map(Vec::as_slice);
        decode(&meta, borrowed, &mut decoded).unwrap();
        assert_eq!(decoded, input);
        borrowed[FLAGS] = &[];
        assert!(decode(&meta, borrowed, &mut Vec::new()).is_none());
    }

    #[test]
    fn malformed_header_and_overlapping_opcodes_stay_reversible() {
        let mut input = [0; 1024];
        input[..2].copy_from_slice(b"MZ");
        input[60..64].copy_from_slice(&u32::MAX.to_le_bytes());
        input[129..135].copy_from_slice(b"\xe8\xe9\0\0\0\0");
        input[256..262].copy_from_slice(b"\xe9\xe8\0\0\0\x80");
        let (meta, streams) = encode(&input);
        let mut decoded = Vec::new();
        decode(&meta, streams.each_ref().map(Vec::as_slice), &mut decoded).unwrap();
        assert_eq!(decoded, input);
    }

    #[test]
    fn streaming_handles_address_boundaries_and_failed_writes() {
        let mut input = vec![0u8; 3 * Restored::BLOCK + 41];
        input[..5].copy_from_slice(b"\x7fELF\x02");
        for offset in (29..input.len() - 7).step_by(31) {
            input[offset..offset + 3].copy_from_slice(&[0x48, 0x8d, 0x05]);
        }
        let (meta, streams) = encode(&input);
        let borrowed = streams.each_ref().map(Vec::as_slice);
        let mut scratch = Vec::new();
        let mut bytes = Vec::new();
        let mut send = |part: &[u8]| {
            bytes.extend_from_slice(part);
            true
        };
        let mut out = Restored::stream(&mut scratch, &mut send);
        restore_executable(&meta, borrowed, &mut out).unwrap();
        out.flush().unwrap();
        assert_eq!(input, bytes);
        assert!(scratch.capacity() <= Restored::BLOCK);
        let mut reject = |_: &[u8]| false;
        let mut out = Restored::stream(&mut scratch, &mut reject);
        assert!(restore_executable(&meta, borrowed, &mut out).is_none());
    }

    #[test]
    fn candidates_cross_vector_and_section_edges() {
        for is64 in [false, true] {
            for pos in 0..67 {
                for pat in [
                    &[0xe8][..],
                    &[0xe9],
                    &[0x0f, 0x8f],
                    &[0xff, 0x15],
                    &[0x4c, 0x8b, 5],
                ] {
                    let mut data = [0; 100];
                    data[pos..pos + pat.len()].copy_from_slice(pat);
                    for size in 0..8 {
                        let expected =
                            candidate(&data[pos..], size, is64).map(|(n, s)| (pos, n, s));
                        assert_eq!(
                            Prefixes::default().next(&data, 0, pos + size, is64),
                            expected
                        );
                    }
                }
            }
        }
    }
}
