//! Lossless recoding of baseline JPEG scans. The header and the tail stay
//! verbatim. We accept a scan only when the stored coefficients, restart
//! positions and pad bits reproduce its Huffman bytes exactly.
use crate::*;
use alloc::vec::Vec;

const BANDS: usize = 12;
// No version of KRAM packed more. The arrays take up to 72 bytes per block.
const MAX_BLOCKS: usize = 4_000_000;
const BAND: [usize; 64] = [
    0, 0, 1, 2, 3, 3, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 6, 6, 7, 7, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 8, 8,
    8, 8, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 11, 11, 11, 11,
    11, 11, 11, 11, 11,
];

struct Huffman<'a> {
    symbols: &'a [u8],
    unique: bool,
    // Packed (code << 8) | length for writing and (symbol << 8) | length
    // for decoding a complete code in the next byte. Zero means unavailable.
    write: [u32; 256],
    short: [u16; 256],
    upper: [i32; 17],
    offset: [i32; 17],
}

impl<'a> Huffman<'a> {
    fn read(input: &mut Decoder<'a>) -> Option<Self> {
        let counts = input.read(16)?;
        let total = counts.iter().map(|&n| n as usize).sum::<usize>();
        if !(1..=256).contains(&total) {
            return None;
        }
        let symbols = input.read(total)?;
        let mut table = Self {
            symbols,
            unique: true,
            write: [0; 256],
            short: [0; 256],
            upper: [-1; 17],
            offset: [0; 17],
        };
        let (mut code, mut index) = (0usize, 0);
        for (len, &count) in (1..=16).zip(counts) {
            code <<= 1;
            if count == 0 {
                continue;
            }
            let end = code + count as usize;
            if end > 1 << len {
                return None;
            }
            table.offset[len] = index as i32 - code as i32;
            while code < end {
                let symbol = symbols[index];
                table.unique &= table.write[symbol as usize] == 0;
                table.write[symbol as usize] = (code << 8 | len) as u32;
                if len <= 8 {
                    let first = code << (8 - len);
                    let end = (code + 1) << (8 - len);
                    table.short[first..end].fill(u16::from(symbol) << 8 | len as u16);
                }
                index += 1;
                code += 1;
            }
            table.upper[len] = code as i32 - 1;
        }
        Some(table)
    }
}

#[derive(Copy, Clone, Default)]
struct Component {
    id: u8,
    h: usize,
    v: usize,
    dc: usize,
    ac: usize,
    width: usize,
    first: usize,
    count: usize,
}

impl Component {
    // DC values are stored in raster order. One scan unit can supply
    // two adjacent blocks on each of two different rows.
    fn index(&self, columns: usize, unit: usize, sub: usize) -> usize {
        if self.h == 1 && self.v == 1 {
            return self.first + unit;
        }
        let y = (unit / columns) * self.v + sub / self.h;
        let x = (unit % columns) * self.h + sub % self.h;
        self.first + y * self.width + x
    }

    fn predict(&self, values: &mut [i64], inverse: bool) -> Option<()> {
        let data = values.get_mut(self.first..self.first + self.count)?;
        let width = self.width;
        for n in 0..data.len() {
            // Pack backwards so that each prediction sees unmodified neighbours.
            let i = if inverse { n } else { data.len() - 1 - n };
            let prediction = if i < width {
                if i == 0 {
                    0
                } else {
                    data[i - 1]
                }
            } else if i % width == 0 {
                data[i - width]
            } else {
                let (left, above) = (data[i - 1], data[i - width]);
                (left + above - data[i - width - 1]).clamp(left.min(above), left.max(above))
            };
            if inverse {
                let value = data[i].checked_add(prediction)?;
                data[i] = i16::try_from(value).ok()? as i64;
            } else {
                data[i] -= prediction;
            }
        }
        Some(())
    }
}

#[derive(Default)]
struct Header<'a> {
    components: [Component; 3],
    n: usize,
    dc: [Option<Huffman<'a>>; 4],
    ac: [Option<Huffman<'a>>; 4],
    restart: usize,
    start: usize,
    columns: usize,
    units: usize,
    blocks: usize,
}

fn be16(bytes: &[u8]) -> usize {
    u16::from_be_bytes([bytes[0], bytes[1]]) as usize
}

impl<'a> Header<'a> {
    fn parse(data: &'a [u8]) -> Option<Self> {
        if data.len() < 64 || !data.starts_with(&[255, 216]) {
            return None;
        }
        let mut input = Decoder::new(&data[2..]);
        let mut header = Self::default();
        let (mut width, mut height) = (0, 0);
        loop {
            if input.byte()? != 255 {
                return None;
            }
            let mut marker = input.byte()?;
            while marker == 255 {
                marker = input.byte()?;
            }
            match marker {
                0 | 0xd9 => return None,
                1 | 0xd0..=0xd7 => continue,
                _ => (),
            }
            let len = be16(input.read(2)?).checked_sub(2)?;
            let seg = input.read(len)?;
            match marker {
                0xc0 => {
                    if seg.len() < 6 || seg[0] != 8 || !matches!(seg[5], 1 | 3) {
                        return None;
                    }
                    header.n = seg[5] as usize;
                    height = be16(&seg[1..]);
                    width = be16(&seg[3..]);
                    let descriptors = seg.get(6..6 + 3 * header.n)?;
                    for (comp, desc) in header
                        .components
                        .iter_mut()
                        .zip(descriptors.as_chunks::<3>().0)
                    {
                        comp.id = desc[0];
                        comp.h = (desc[1] >> 4) as usize;
                        comp.v = (desc[1] & 15) as usize;
                        if !(1..=2).contains(&comp.h) || !(1..=2).contains(&comp.v) {
                            return None;
                        }
                    }
                }
                0xc1..=0xc3 => return None,
                0xdd if seg.len() >= 2 => header.restart = be16(seg),
                0xc4 => {
                    let mut tables = Decoder::new(seg);
                    while tables.remaining() != 0 {
                        let tag = tables.byte()?;
                        let table = match tag >> 4 {
                            0 => &mut header.dc,
                            1 => &mut header.ac,
                            _ => return None,
                        };
                        *table.get_mut((tag & 15) as usize)? = Some(Huffman::read(&mut tables)?);
                    }
                }
                0xda => {
                    if header.n == 0
                        || len != 4 + 2 * header.n
                        || seg[0] as usize != header.n
                        || !seg.ends_with(&[0, 63, 0])
                    {
                        return None;
                    }
                    let comps = &mut header.components[..header.n];
                    let max_h = comps.iter().map(|c| c.h).max()?;
                    let max_v = comps.iter().map(|c| c.v).max()?;
                    header.columns = width.div_ceil(max_h * 8);
                    header.units = header.columns * height.div_ceil(max_v * 8);
                    for (comp, desc) in comps.iter_mut().zip(seg[1..].as_chunks::<2>().0) {
                        if comp.id != desc[0] {
                            return None;
                        }
                        comp.dc = (desc[1] >> 4) as usize;
                        comp.ac = (desc[1] & 15) as usize;
                        header.dc.get(comp.dc)?.as_ref()?;
                        header.ac.get(comp.ac)?.as_ref()?;
                        comp.width = header.columns * comp.h;
                        comp.first = header.blocks;
                        comp.count = header.units * comp.h * comp.v;
                        header.blocks += comp.count;
                    }
                    header.start = data.len() - input.remaining();
                    return (header.blocks > 0).then_some(header);
                }
                _ => (),
            }
        }
    }

    fn parts(&self) -> &[Component] {
        &self.components[..self.n]
    }
    // The header alone says how large the picture is. Every block takes at
    // least two bits, one code for DC and one for the end of the block.
    fn fits(&self, scan_size: usize) -> bool {
        self.blocks <= MAX_BLOCKS.min(scan_size.saturating_mul(4))
    }
    fn is_restart(&self, unit: usize) -> bool {
        self.restart != 0 && unit != 0 && unit.is_multiple_of(self.restart)
    }
}

struct Scan<'a> {
    data: &'a [u8],
    pos: usize,
    bits: u32,
    count: u32,
    marker: bool,
}

impl<'a> Scan<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        Self {
            data,
            pos,
            bits: 0,
            count: 0,
            marker: false,
        }
    }

    #[inline]
    fn refill(&mut self) {
        if self.marker {
            return;
        }
        // Most groups contain no stuffed bytes. Keep the same lookahead
        // even at a restart, where the residual bits specify the pad.
        if let Some(bytes) = self.data.get(self.pos..self.pos + 4) {
            let next = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            let inv = !next;
            if inv.wrapping_sub(0x01010101) & !inv & 0x80808080 == 0 {
                let kept = self.count.div_ceil(8);
                self.bits =
                    ((u64::from(self.bits) << (32 - kept * 8)) as u32) | (next >> (kept * 8));
                self.pos += (4 - kept) as usize;
                self.count += 32 - kept * 8;
                return;
            }
        }
        while self.count <= 24 {
            let Some(&byte) = self.data.get(self.pos) else {
                self.marker = true;
                break;
            };
            if byte == 255 {
                if self.data.get(self.pos + 1) != Some(&0) {
                    self.marker = true;
                    break;
                }
                self.pos += 1;
            }
            self.bits = (self.bits << 8) | u32::from(byte);
            self.count += 8;
            self.pos += 1;
        }
    }

    #[inline]
    fn symbol(&mut self, table: &Huffman) -> Option<u8> {
        if self.count < 16 {
            self.refill();
        }
        if self.count >= 8 {
            let index = (self.bits >> (self.count - 8)) as u8;
            let fast = table.short[index as usize];
            if fast != 0 {
                self.count -= u32::from(fast as u8);
                return Some((fast >> 8) as u8);
            }
        }
        self.long_code(table)
    }

    #[inline(never)]
    fn long_code(&mut self, table: &Huffman) -> Option<u8> {
        let mut code = 0;
        for len in 1..=16 {
            if self.count == 0 {
                self.refill();
            }
            self.count = self.count.checked_sub(1)?;
            code = (code << 1) | ((self.bits >> self.count) & 1) as i32;
            if code <= table.upper[len] {
                let index = code + table.offset[len];
                return table.symbols.get(index as usize).copied();
            }
        }
        None
    }

    #[inline]
    fn value(&mut self, len: u8) -> Option<i32> {
        if len == 0 {
            return Some(0);
        }
        if self.count < u32::from(len) {
            self.refill();
        }
        self.count = self.count.checked_sub(u32::from(len))?;
        let mask = (1 << len) - 1;
        let bits = ((self.bits >> self.count) & mask) as i32;
        Some(if bits < 1 << (len - 1) {
            bits - mask as i32
        } else {
            bits
        })
    }

    fn pad(&self) -> u8 {
        let rest = self.count & 7;
        if rest == 0 {
            0xff
        } else {
            (self.bits >> (self.count - rest)) as u8 & ((1 << rest) - 1)
        }
    }

    fn restart(&mut self, number: usize) -> Option<u8> {
        let marker = self.data.get(self.pos..self.pos + 2)?;
        if self.count > 7 || marker != [255, 0xd0 + (number & 7) as u8] {
            return None;
        }
        let pad = self.pad();
        *self = Self::new(self.data, self.pos + 2);
        Some(pad)
    }
}

struct Writer<'a> {
    output: &'a mut Vec<u8>,
    bits: u64,
    used: u32,
}

impl<'a> Writer<'a> {
    fn new(output: &'a mut Vec<u8>) -> Self {
        Self {
            output,
            bits: 0,
            used: 0,
        }
    }

    #[inline]
    fn byte(&mut self, b: u8) {
        self.output.push(b);
        if b == 255 {
            self.output.push(0);
        }
    }

    #[inline]
    fn put(&mut self, code: u32, n: u32) {
        // Up to 31 bits pending plus a 16-bit Huffman code and 11 value bits.
        self.bits = self.bits << n | u64::from(code);
        self.used += n;
        if self.used >= 32 {
            self.used -= 32;
            let word = (self.bits >> self.used) as u32;
            let inv = !word;
            if inv.wrapping_sub(0x01010101) & !inv & 0x80808080 == 0 {
                self.output.extend_from_slice(&word.to_be_bytes());
            } else {
                for b in word.to_be_bytes() {
                    self.byte(b);
                }
            }
        }
    }

    #[inline]
    fn emit(&mut self, table: &Huffman, prefix: u8, value: i32, limit: u32) -> Option<()> {
        let magnitude = value.unsigned_abs();
        let n = 32 - magnitude.leading_zeros();
        if n > limit {
            return None;
        }
        let h = table.write[(prefix | n as u8) as usize];
        if h == 0 {
            return None;
        }
        let suffix = if value >= 0 {
            magnitude
        } else {
            (1 << n) - 1 - magnitude
        };
        self.put((h >> 8) << n | suffix, (h & 255) + n);
        Some(())
    }

    fn align(&mut self, pad: u8) {
        let n = (8 - self.used % 8) % 8;
        self.put(u32::from(pad) & ((1 << n) - 1), n);
        while self.used != 0 {
            self.used -= 8;
            self.byte((self.bits >> self.used) as u8);
        }
    }

    fn restart(&mut self, pad: u8, number: usize) {
        self.align(pad);
        self.output
            .extend_from_slice(&[0xff, 0xd0 + (number & 7) as u8]);
    }
}

struct Block {
    values: [i16; 64],
    nonzero: u64,
    last: usize,
}

impl Block {
    fn new() -> Self {
        Self {
            values: [0; 64],
            nonzero: 0,
            last: 0,
        }
    }

    fn read(&mut self, scan: &mut Scan, ac: &Huffman) -> Option<()> {
        let mut k = 1usize;
        while k < 64 {
            let sym = scan.symbol(ac)?;
            if sym == 0 {
                break;
            }
            if sym == 240 {
                k += 16;
                continue;
            }
            k += (sym >> 4) as usize;
            let n = sym & 15;
            if !(1..=10).contains(&n) || k >= 64 {
                return None;
            }
            self.values[k] = scan.value(n)? as i16;
            self.nonzero |= 1 << k;
            self.last = k;
            k += 1;
        }
        // A trailing ZRL would be lost when the writer emits the usual
        // single end-of-block code. Leave such scans in their original form.
        (k == self.last + 1).then_some(())
    }

    fn write(&self, writer: &mut Writer, dc: &Huffman, ac: &Huffman, diff: i32) -> Option<()> {
        writer.emit(dc, 0, diff, 11)?;
        // Visit the set bits in zigzag order without rescanning the zeros.
        let mut pending = self.nonzero;
        let mut start = 1;
        while pending != 0 {
            let k = pending.trailing_zeros() as usize;
            let mut run = k - start;
            while run >= 16 {
                writer.emit(ac, 0xf0, 0, 0)?;
                run -= 16;
            }
            writer.emit(ac, (run << 4) as u8, self.values[k] as i32, 10)?;
            start = k + 1;
            pending &= pending - 1;
        }
        if start < 64 {
            writer.emit(ac, 0, 0, 0)?;
        }
        Some(())
    }
}

// KRAM stores signs and extra magnitude bits least significant bit first.
// Finish each plane without adding byte alignment between planes.
#[derive(Default)]
struct Extras {
    bytes: Vec<u8>,
    bits: u64,
    used: u32,
}

impl Extras {
    #[inline]
    fn put(&mut self, value: u32, count: u32) {
        self.bits |= (value as u64) << self.used;
        self.used += count;
        if self.used >= 32 {
            self.bytes
                .extend_from_slice(&(self.bits as u32).to_le_bytes());
            self.bits >>= 32;
            self.used -= 32;
        }
    }

    fn append(&mut self, other: Self) {
        if self.used == 0 {
            self.bytes.extend_from_slice(&other.bytes);
        } else {
            for word in other.bytes.as_chunks::<4>().0 {
                self.put(u32::from_le_bytes(*word), 32);
            }
        }
        self.put(other.bits as u32, other.used);
    }

    fn finish(mut self) -> Vec<u8> {
        self.bytes
            .extend_from_slice(&self.bits.to_le_bytes()[..self.used.div_ceil(8) as usize]);
        self.bytes
    }
}

#[derive(Default)]
struct Tokens {
    bands: [Vec<u8>; BANDS],
    extra: Extras,
}

impl Tokens {
    fn push(&mut self, block: &Block) {
        for (k, &index) in BAND.iter().enumerate().take(block.last + 1).skip(1) {
            let value = block.values[k];
            let mag = value.unsigned_abs() as u32;
            let band = &mut self.bands[index];
            let sign = u32::from(value < 0);
            if mag < 16 {
                band.push(mag as u8);
                if mag != 0 {
                    self.extra.put(sign, 1);
                }
            } else {
                let n = mag.ilog2();
                band.push((12 + n) as u8);
                self.extra.put(((mag ^ (1 << n)) << 1) | sign, n + 1);
            }
        }
    }
}

fn pack_band(input: &[u8], payload: &mut Vec<u8>, scratch: &mut [Vec<u8>; 2]) -> Option<()> {
    if input.is_empty() {
        payload.push(0);
        return Some(());
    }
    let [zero, one] = scratch;
    zero.clear();
    one.clear();
    if !rans::order_zero(input, zero, 0) || !rans::order_one(input, one) {
        return None;
    }
    let context = one.len() < zero.len();
    let best = if context { one } else { zero };
    payload.put_size(1 + best.len());
    payload.push(u8::from(context));
    payload.extend_from_slice(best);
    Some(())
}

fn encode(data: &[u8]) -> Option<KramTxOut> {
    let hdr = Header::parse(data)?;
    // For a one-to-one code table, canonical zero runs, the original pad
    // bits and the expected restart sequence determine the exact encoding.
    // Check those conditions during parsing to avoid encoding every block
    // twice. The archive verifier still reconstructs and hashes every file.
    if !hdr.fits(data.len() - hdr.start)
        || hdr.dc.iter().chain(&hdr.ac).flatten().any(|t| !t.unique)
    {
        return None;
    }
    let mut dc = Vec::new();
    dc.try_reserve_exact(hdr.blocks).ok()?;
    dc.resize(hdr.blocks, 0i64);
    let mut eob = Vec::new();
    eob.try_reserve_exact(hdr.blocks).ok()?;
    eob.resize(hdr.blocks, 0u8);
    let mut parts = [Tokens::default(), Tokens::default(), Tokens::default()];
    let mut pads = Vec::new();
    let mut scan = Scan::new(data, hdr.start);
    let mut previous = [0; 3];
    for unit in 0..hdr.units {
        if hdr.is_restart(unit) {
            let pad = scan.restart(pads.len())?;
            pads.push(pad);
            previous.fill(0);
        }
        for (i, comp) in hdr.parts().iter().enumerate() {
            let dch = hdr.dc[comp.dc].as_ref()?;
            let ach = hdr.ac[comp.ac].as_ref()?;
            let n = comp.h * comp.v;
            for sub in 0..n {
                let len = scan.symbol(dch)?;
                if len > 11 {
                    return None;
                }
                let diff = scan.value(len)?;
                let mut block = Block::new();
                block.read(&mut scan, ach)?;
                previous[i] += diff;
                dc[comp.index(hdr.columns, unit, sub)] = i16::try_from(previous[i]).ok()? as i64;
                eob[comp.first + unit * n + sub] = block.last as u8;
                parts[i].push(&block);
            }
        }
    }
    if scan.count > 7 {
        return None;
    }
    pads.push(scan.pad());
    let tail = data.get(scan.pos..)?;
    if !tail.is_empty() && (tail.len() < 2 || tail[0] != 255 || tail[1] == 0) {
        return None;
    }
    let scan_size = scan.pos - hdr.start;

    let mut payload = Vec::with_capacity(scan_size);
    let mut scratch = [Vec::new(), Vec::new()];
    for comp in hdr.parts() {
        comp.predict(&mut dc, false)?;
    }
    if !encode_integers(&dc, &mut scratch[0]) {
        return None;
    }
    drop(dc);
    payload.put_field(&scratch[0]);
    let (luma, chroma) = eob.split_at(hdr.components[0].count);
    for items in [luma, chroma] {
        scratch[0].clear();
        if !items.is_empty() && !rans::order_one(items, &mut scratch[0]) {
            return None;
        }
        payload.put_field(&scratch[0]);
    }
    drop(eob);
    // The two chroma planes share each entropy model, in component order.
    let [first, second, third] = parts;
    for bytes in first.bands {
        pack_band(&bytes, &mut payload, &mut scratch)?;
    }
    for (mut bytes, more) in second.bands.into_iter().zip(third.bands) {
        bytes.extend_from_slice(&more);
        drop(more);
        pack_band(&bytes, &mut payload, &mut scratch)?;
    }
    drop(scratch);
    let mut extra = first.extra;
    extra.append(second.extra);
    extra.append(third.extra);
    payload.put_field(&extra.finish());
    if payload.len() + 32 >= scan_size {
        return None;
    }

    let mut out = KramTxOut::new(TX_JPEG_DCT);
    out.meta.put_size(hdr.start);
    out.meta.put_size(tail.len());
    out.meta.put_field(&pads);
    let mut skeleton = Vec::with_capacity(data.len() - scan_size);
    skeleton.extend_from_slice(&data[..hdr.start]);
    skeleton.extend_from_slice(tail);
    out.push(SCLASS_SKELETON, skeleton);
    out.push(SCLASS_JPEG_CODED, payload);
    Some(out)
}

#[derive(Default)]
struct Plane<'a> {
    eob: &'a [u8],
    bands: [&'a [u8]; BANDS],
    bit: usize,
}

fn token_counts(ends: &[u8]) -> Option<[usize; BANDS]> {
    let mut frequency = [0usize; 64];
    for &end in ends {
        *frequency.get_mut(end as usize)? += 1;
    }
    let mut count = [0; BANDS];
    let mut active = 0;
    for k in (1..64).rev() {
        active += frequency[k];
        count[BAND[k]] += active;
    }
    Some(count)
}

impl Plane<'_> {
    fn get_block(&mut self, raw: &[u8]) -> Option<Block> {
        let last = self.eob.split_off_first().copied()? as usize;
        let mut block = Block::new();
        block.last = last;
        for (k, &index) in BAND.iter().enumerate().take(last + 1).skip(1) {
            let token = *self.bands[index].split_off_first()?;
            if token == 0 {
                continue;
            }
            let extra = if token >= 16 { token - 12 } else { 0 };
            let pos = self.bit / 8;
            let tail = raw.get(pos..)?;
            let word = match tail {
                [a, b, c, ..] => u32::from_le_bytes([*a, *b, *c, 0]),
                [a, b] => u32::from_le_bytes([*a, *b, 0, 0]),
                [a] => *a as u32,
                [] => return None,
            };
            let bits = word >> (self.bit % 8);
            self.bit += 1 + extra as usize;
            let mag = if token < 16 {
                token as i16
            } else {
                ((1 << extra) | ((bits >> 1) & ((1 << extra) - 1))) as i16
            };
            block.values[k] = if bits & 1 == 0 { mag } else { -mag };
            block.nonzero |= 1 << k;
        }
        Some(block)
    }
}

fn decode(
    meta: &[u8],
    skeleton: &[u8],
    payload: &[u8],
    size: usize,
    result: &mut Vec<u8>,
) -> Option<()> {
    let mut metadata = Decoder::new(meta);
    let start = metadata.varint()? as usize;
    let tail = metadata.varint()? as usize;
    let pads = metadata.field()?;
    let (head, rest) = skeleton.split_at_checked(start)?;
    if rest.len() != tail {
        return None;
    }
    let hdr = Header::parse(head)?;
    if hdr.start != start || !hdr.fits(size) {
        return None;
    }
    let mut src = Decoder::new(payload);
    let mut dc = decode_integers(src.field()?, hdr.blocks)?;
    for comp in hdr.parts() {
        comp.predict(&mut dc, true)?;
    }
    let mut end = [Vec::new(), Vec::new()];
    let luma = hdr.components[0].count;
    for (i, n) in [luma, hdr.blocks - luma].into_iter().enumerate() {
        let encoded = src.field()?;
        if !encoded.is_empty() || n > 0 {
            end[i] = rans::decode_symbols(encoded, true, n)?;
        }
    }

    // Count tokens from the end positions before allocation. The luminance
    // plane is separate. Each colour plane consumes a disjoint part of the
    // shared chroma stream while blocks arrive in interleaved scan order.
    let mut planes = [Plane::default(), Plane::default(), Plane::default()];
    planes[0].eob = &end[0];
    (planes[1].eob, planes[2].eob) = end[1].split_at_checked(hdr.components[1].count)?;
    let mut counts = [[0; BANDS]; 3];
    for (count, plane) in counts.iter_mut().zip(&planes) {
        *count = token_counts(plane.eob)?;
    }
    let mut storage: [[Vec<u8>; BANDS]; 2] = Default::default();
    let mut remaining = 512usize * 1024 * 1024;
    for (g, bands) in storage.iter_mut().enumerate() {
        for (b, band) in bands.iter_mut().enumerate() {
            let encoded = src.field()?;
            let n = counts[g][b] + if g == 1 { counts[2][b] } else { 0 };
            if n == 0 && encoded.is_empty() {
                continue;
            }
            if n == 0 || encoded.len() < 2 || encoded[0] > 1 {
                return None;
            }
            remaining = remaining.checked_sub(n)?;
            *band = rans::decode_symbols(&encoded[1..], encoded[0] != 0, n)?;
            if g == 0 {
                planes[0].bands[b] = band;
            } else {
                (planes[1].bands[b], planes[2].bands[b]) = band.split_at_checked(counts[1][b])?;
            }
        }
    }
    let raw = src.field()?;
    let mut bit = 0usize;
    for plane in &mut planes {
        plane.bit = bit;
        for band in plane.bands {
            for &token in band {
                bit += match token {
                    0 => 0,
                    1..=15 => 1,
                    16..=21 => (token - 11) as usize,
                    _ => return None,
                };
            }
        }
        if bit.div_ceil(8) > raw.len() {
            return None;
        }
    }

    result.extend_from_slice(head);
    let mut writer = Writer::new(result);
    let mut previous = [0; 3];
    let mut pad = pads.iter().copied();
    let mut number = 0;
    for unit in 0..hdr.units {
        if hdr.is_restart(unit) {
            writer.restart(pad.next().unwrap_or(255), number);
            number += 1;
            previous.fill(0);
        }
        for (i, comp) in hdr.parts().iter().enumerate() {
            let dch = hdr.dc[comp.dc].as_ref()?;
            let ach = hdr.ac[comp.ac].as_ref()?;
            for sub in 0..comp.h * comp.v {
                let value = dc[comp.index(hdr.columns, unit, sub)] as i32;
                let block = planes[i].get_block(raw)?;
                block.write(&mut writer, dch, ach, value - previous[i])?;
                previous[i] = value;
            }
        }
    }
    writer.align(pad.next().unwrap_or(255));
    result.extend_from_slice(rest);
    Some(())
}

pub(crate) unsafe fn tx_jpeg_forward(data: *const u8, len: usize, out: *mut KramTxOut) -> bool {
    if len < 64 {
        return false;
    }
    let Some(encoded) = encode(core::slice::from_raw_parts(data, len)) else {
        return false;
    };
    *out = encoded;
    true
}

pub(crate) unsafe fn tx_jpeg_inverse(
    meta: *const u8,
    len: usize,
    streams: *const KramBuf,
    count: usize,
    size: usize,
    out: *mut KramBuf,
) -> bool {
    if count != 2 || len < 3 {
        return false;
    }
    let mut result = (*out).take_vec();
    let ok = decode(
        core::slice::from_raw_parts(meta, len),
        (*streams).bytes(),
        (*streams.add(1)).bytes(),
        size,
        &mut result,
    );
    *out = KramBuf::from_vec(result);
    ok.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_codes_and_redundant_zero_runs_do_not_get_rewritten() {
        let mut codes = [0; 18];
        codes[0] = 2;
        let duplicate = Huffman::read(&mut Decoder::new(&codes)).unwrap();
        assert!(!duplicate.unique);
        // One-bit codes 0 and 1 now mean ZRL and EOB, respectively.
        codes[16] = 240;
        let ac = Huffman::read(&mut Decoder::new(&codes)).unwrap();
        assert!(ac.unique);
        assert!(Block::new()
            .read(&mut Scan::new(&[0b1000_0000], 0), &ac)
            .is_some());
        assert!(Block::new()
            .read(&mut Scan::new(&[0b0100_0000], 0), &ac)
            .is_none());
        assert!(Block::new().read(&mut Scan::new(&[], 0), &ac).is_none());
    }

    #[test]
    fn refill_never_discards_partial_bytes() {
        for tail in [
            [18, 52, 86, 120],
            [18, 255, 0, 64],
            [18, 52, 255, 217],
            [255, 217, 0, 0],
        ] {
            for count in 0..16 {
                let mut scan = Scan::new(&tail, 0);
                scan.count = count;
                scan.bits = 0x7fd5;
                let mut reference = (scan.bits, scan.count, 0, false);
                while reference.1 <= 24 {
                    let Some(&b) = tail.get(reference.2) else {
                        reference.3 = true;
                        break;
                    };
                    if b == 255 {
                        if tail.get(reference.2 + 1) != Some(&0) {
                            reference.3 = true;
                            break;
                        }
                        reference.2 += 1;
                    }
                    reference.0 = (reference.0 << 8) | u32::from(b);
                    reference.1 += 8;
                    reference.2 += 1;
                }
                scan.refill();
                assert_eq!((scan.bits, scan.count, scan.pos, scan.marker), reference);
            }
        }
    }

    #[test]
    fn restart_padding_and_marker_order_are_preserved() {
        // A one-component scan, with exactly three entropy bits per block.
        let mut data = vec![
            255, 216, 255, 192, 0, 11, 8, 1, 128, 2, 0, 1, 1, 17, 0, 255, 196, 0, 38,
        ];
        for (selector, len) in [(0, 1), (16, 2)] {
            data.push(selector);
            data.extend((1..=16).map(|n| u8::from(n == len)));
            data.push(0);
        }
        data.extend([255, 221, 0, 4, 0, 43, 255, 218, 0, 8, 1, 1, 0, 0, 63, 0]);
        let first = data.len();
        let mut left = 64usize * 48;
        let mut rst = 0;
        while left > 0 {
            let units = left.min(43);
            let bits = 3 * units;
            data.resize(data.len() + bits / 8, 0);
            if !bits.is_multiple_of(8) {
                data.push((1 << (8 - bits % 8)) - 1);
            }
            left -= units;
            if left > 0 {
                data.extend([255, 208 + (rst & 7)]);
                rst += 1;
            }
        }
        data.extend([255, 217]);
        let tx = encode(&data).unwrap();
        let mut result = Vec::new();
        let payload = &tx.streams[1].data;
        let skeleton = &tx.streams[0].data;
        decode(&tx.meta, skeleton, payload, data.len(), &mut result).unwrap();
        assert_eq!(result, data);
        // There are 3,072 blocks. A file of 767 bytes cannot hold them.
        assert!(decode(&tx.meta, skeleton, payload, 767, &mut Vec::new()).is_none());
        // Removing a scan byte must not let the decoder invent zero bits.
        assert!(encode(&data[..data.len() - 3]).is_none());
        assert!(decode(
            &tx.meta,
            skeleton,
            &payload[1..],
            data.len(),
            &mut Vec::new()
        )
        .is_none());
        data[first + 18] = 209;
        assert!(encode(&data).is_none());
    }
}
