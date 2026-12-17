//! KRAM's four interleaved range asymmetric numeral systems (rANS) states.
//! Order zero interleaves adjacent bytes. Order one gives each lane a
//! contiguous stripe and uses its previous byte to select a probability table.
use crate::*;
use alloc::vec::Vec;
use core::mem::MaybeUninit;

const SCALE: u32 = 4096;
const FIRST: u32 = 1 << 23;
const MASK: u32 = SCALE - 1;
const ALPHABET: usize = 256;

#[derive(Default, Clone, Copy)]
struct Symbol {
    // Count while building the histogram, reciprocal while encoding.
    factor: u32,
    frequency: u16,
    // The low twelve bits hold the start, the high four the shift minus 31.
    start_shift: u16,
}

type Model = [Symbol; ALPHABET];
const EMPTY: Model = [Symbol {
    factor: 0,
    frequency: 0,
    start_shift: 0,
}; ALPHABET];

fn prepare(model: &mut Model, out: &mut Vec<u8>) -> usize {
    let (mut total, mut most, mut used) = (0u64, 0, 0u16);
    for (i, entry) in model.iter().enumerate() {
        total += entry.factor as u64;
        if entry.factor > model[most].factor {
            most = i;
        }
        used += (entry.factor > 0) as u16;
    }
    // Preserve the file format's tie break, the earliest largest symbol.
    let mut sum = 0;
    for entry in model.iter_mut().filter(|e| e.factor > 0) {
        let freq = (entry.factor as u64 * SCALE as u64 / total).max(1) as u16;
        entry.frequency = freq;
        sum += freq as u32;
    }
    if sum < SCALE {
        model[most].frequency += (SCALE - sum) as u16;
    }
    while sum > SCALE {
        let mut best = 0;
        for (i, entry) in model.iter().enumerate() {
            if entry.frequency > model[best].frequency {
                best = i;
            }
        }
        model[best].frequency -= 1;
        sum -= 1;
    }

    let mut start = 0;
    let mut bits = 0usize;
    out.extend_from_slice(&used.to_le_bytes());
    for (i, entry) in model.iter_mut().enumerate() {
        let f = entry.frequency as u32;
        if f == 0 {
            continue;
        }
        out.push(i as u8);
        out.put_size(f as usize);
        bits += entry.factor as usize * (12 - f.ilog2()) as usize;

        // x is below 2^31. Rounding 2^(31+ceil(log2 f))/f up introduces
        // less than 1/f of quotient error, so the integer quotient is exact.
        let shift = u32::BITS - (f - 1).leading_zeros();
        entry.factor = (1u64 << (31 + shift)).div_ceil(f as u64) as u32;
        entry.start_shift = start | (shift as u16) << 12;
        start += f as u16;
    }
    bits
}

#[inline(always)]
fn put(state: &mut u32, symbol: Symbol, out: &mut Vec<u8>) {
    let mut x = *state;
    let f = u32::from(symbol.frequency);
    let limit = f << 19;
    if x >= limit {
        out.push(x as u8);
        x >>= 8;
        if x >= limit {
            out.push(x as u8);
            x >>= 8;
        }
    }
    let shift = 31 + (symbol.start_shift >> 12);
    let q = ((x as u64 * symbol.factor as u64) >> shift) as u32;
    *state = x + q * (SCALE - f) + (symbol.start_shift as u32 & MASK);
}

// Emit directly into the destination. Reserve the likely length prefix,
// then move the payload only when the exact prefix has a different width.
struct Encoder<'a> {
    data: &'a mut Vec<u8>,
    states: [u32; 4],
    header: usize,
    payload: usize,
}

fn varint_len(n: usize) -> usize {
    ((usize::BITS - (n | 1).leading_zeros()) as usize).div_ceil(7)
}

impl<'a> Encoder<'a> {
    fn new(data: &'a mut Vec<u8>, bits: usize) -> Self {
        let header = data.len();
        let estimate = bits.div_ceil(8);
        let payload = header + 16 + varint_len(estimate);
        data.reserve_exact(estimate + 32);
        data.resize(payload, 0);
        Self {
            data,
            states: [FIRST; 4],
            header,
            payload,
        }
    }

    fn finish(self) {
        let Self {
            data,
            states,
            header,
            payload,
        } = self;
        for (lane, state) in states.into_iter().enumerate() {
            let at = header + lane * 4;
            data[at..at + 4].copy_from_slice(&state.to_le_bytes());
        }
        let mut n = data.len() - payload;
        let end = header + 16 + varint_len(n);
        if end != payload {
            if end > payload {
                data.resize(end + n, 0);
            }
            data.copy_within(payload..payload + n, end);
            data.truncate(end + n);
        }
        data[end..].reverse();
        for b in &mut data[header + 16..end] {
            *b = (n as u8 & 127) | if n >= 128 { 128 } else { 0 };
            n >>= 7;
        }
    }
}

pub(crate) fn order_zero(input: &[u8], out: &mut Vec<u8>, limit: usize) -> bool {
    if input.len() > u32::MAX as usize {
        return false;
    }
    if input.is_empty() {
        out.push(0);
        return true;
    }
    let mut model = EMPTY;
    for &b in input {
        model[b as usize].factor += 1;
    }
    if limit > 0 && input.len() >= 262_144 {
        // The empirical entropy is a lower bound up to rANS rounding.
        let mut bits = 0.0;
        for entry in &model {
            if entry.factor != 0 {
                let count = entry.factor as f64;
                bits += count * unsafe { log2(input.len() as f64 / count) };
            }
        }
        if bits >= limit as f64 * 8.0 + input.len() as f64 / 512.0 {
            return false;
        }
    }
    out.put_size(input.len());
    let estimate = prepare(&mut model, out);
    let mut enc = Encoder::new(out, estimate);
    for (i, &b) in input.iter().enumerate().rev() {
        put(&mut enc.states[i & 3], model[b as usize], enc.data);
    }
    enc.finish();
    true
}

pub(crate) fn order_one(input: &[u8], out: &mut Vec<u8>) -> bool {
    if input.len() > u32::MAX as usize {
        return false;
    }
    if input.len() < 64 {
        out.push(0);
        return order_zero(input, out, 0);
    }
    // Dense indices keep short alphabets small. Many integer and JPEG
    // streams use only a few of the 256 possible previous bytes.
    let mut present = [false; ALPHABET];
    present[0] = true;
    for &b in &input[..input.len() - 1] {
        present[b as usize] = true;
    }
    let mut index = [0u8; ALPHABET];
    let mut map = [0u8; 32];
    let mut count = 0;
    for (c, &active) in present.iter().enumerate() {
        if active {
            index[c] = count as u8;
            map[c / 8] |= 1 << (c & 7);
            count += 1;
        }
    }
    let mut models = Vec::new();
    if models.try_reserve_exact(count).is_err() {
        return false;
    }
    models.resize(count, EMPTY);
    let mut previous = 0;
    for &b in input {
        models[index[previous] as usize][b as usize].factor += 1;
        previous = b as usize;
    }
    out.push(1);
    out.put_size(input.len());
    out.extend_from_slice(&map);
    let estimate = models.iter_mut().map(|m| prepare(m, out)).sum();
    let stride = input.len() / 4;
    out.extend_from_slice(&[
        0,
        input[stride - 1],
        input[2 * stride - 1],
        input[3 * stride - 1],
    ]);
    let mut enc = Encoder::new(out, estimate);
    let get = |at: usize| {
        let prev = if at == 0 { 0 } else { input[at - 1] };
        models[index[prev as usize] as usize][input[at] as usize]
    };
    for at in (4 * stride..input.len()).rev() {
        put(&mut enc.states[3], get(at), enc.data);
    }
    for i in (0..stride).rev() {
        for k in (0..4).rev() {
            put(&mut enc.states[k], get(i + k * stride), enc.data);
        }
    }
    enc.finish();
    true
}

// All callers supply disjoint input and an owned, growable destination.
unsafe fn compress(
    src: *const u8,
    len: usize,
    out: *mut KramBuf,
    context: bool,
    limit: usize,
) -> bool {
    let input = if len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(src, len)
    };
    let mut data = (*out).take_vec();
    let ok = if context {
        order_one(input, &mut data)
    } else {
        order_zero(input, &mut data, limit)
    };
    out.write(KramBuf::from_vec(data));
    ok
}

pub(crate) unsafe fn rans_compress_o0(src: *const u8, len: usize, out: *mut KramBuf) -> bool {
    compress(src, len, out, false, 0)
}

pub(crate) unsafe fn rans_compress_o0_below(
    src: *const u8,
    len: usize,
    out: *mut KramBuf,
    limit: usize,
) -> bool {
    compress(src, len, out, false, limit)
}

pub(crate) unsafe fn rans_compress_o1(src: *const u8, len: usize, out: *mut KramBuf) -> bool {
    compress(src, len, out, true, 0)
}

fn frequencies(input: &mut Decoder) -> Option<[u16; ALPHABET]> {
    let mut table = [0u16; ALPHABET];
    let mut remaining = SCALE;
    for _ in 0..input.word()? {
        let symbol = input.byte()? as usize;
        let freq = input.varint()?;
        if table[symbol] != 0 || freq == 0 || freq > remaining as u64 {
            return None;
        }
        table[symbol] = freq as u16;
        remaining -= freq as u32;
    }
    (remaining == 0).then_some(table)
}

fn states(input: &mut Decoder) -> Option<[u32; 4]> {
    let mut lanes = [0; 4];
    for lane in &mut lanes {
        *lane = u32::from_le_bytes(input.read(4)?.try_into().ok()?);
    }
    Some(lanes)
}

#[inline(always)]
fn refill(mut x: u32, bytes: &mut &[u8]) -> u32 {
    while x < FIRST {
        let Some((&next, rest)) = bytes.split_first() else {
            break;
        };
        x = (x << 8) | u32::from(next);
        *bytes = rest;
    }
    x
}

fn decode_zero(mut input: Decoder, output: &mut [MaybeUninit<u8>]) -> Option<()> {
    if output.is_empty() {
        return Some(());
    }
    let freqs = frequencies(&mut input)?;
    let mut lanes = states(&mut input)?;
    let mut bytes = input.field()?;
    // One table lookup yields the symbol, the offset in its range, and
    // the frequency minus one (so the full range fits in twelve bits).
    let mut table = [0u32; SCALE as usize];
    let mut start = 0;
    for (b, f) in freqs.into_iter().enumerate() {
        if f == 0 {
            continue;
        }
        let word = ((f as u32 - 1) << 20) | b as u32;
        for (n, entry) in table[start..start + f as usize].iter_mut().enumerate() {
            *entry = word | (n as u32) << 8;
        }
        start += f as usize;
    }
    for (i, dest) in output.iter_mut().enumerate() {
        let lane = &mut lanes[i & 3];
        let x = *lane;
        let entry = table[(x & MASK) as usize];
        dest.write(entry as u8);
        let next = ((entry >> 20) + 1) * (x >> 12) + ((entry >> 8) & MASK);
        *lane = refill(next, &mut bytes);
    }
    Some(())
}

// Context-dependent tables use a byte per slot, keeping the worst case
// small. Store each range as one frequency/start pair.
struct Context {
    symbols: [u8; SCALE as usize],
    ranges: [(u16, u16); ALPHABET],
}

impl Context {
    fn read(input: &mut Decoder) -> Option<Self> {
        let frequencies = frequencies(input)?;
        let mut model = Self {
            symbols: [0; SCALE as usize],
            ranges: [(0, 0); ALPHABET],
        };
        let mut start = 0;
        for (symbol, frequency) in frequencies.into_iter().enumerate() {
            if frequency == 0 {
                continue;
            }
            model.ranges[symbol] = (frequency, start as u16);
            let end = start + frequency as usize;
            model.symbols[start..end].fill(symbol as u8);
            start = end;
        }
        Some(model)
    }

    #[inline(always)]
    fn next(&self, state: &mut u32, bytes: &mut &[u8]) -> u8 {
        let x = *state;
        let slot = x & MASK;
        let symbol = self.symbols[slot as usize];
        let (frequency, start) = self.ranges[symbol as usize];
        *state = refill(
            (x >> 12) * u32::from(frequency) + (slot - u32::from(start)),
            bytes,
        );
        symbol
    }
}

fn decode_one(mut input: Decoder, output: &mut [MaybeUninit<u8>]) -> Option<()> {
    let bitmap = input.read(32)?;
    let mut index = [u16::MAX; ALPHABET];
    let mut models = Vec::new();
    let count = bitmap.iter().map(|b| b.count_ones() as usize).sum();
    models.try_reserve_exact(count).ok()?;
    for (c, slot) in index.iter_mut().enumerate() {
        if bitmap[c / 8] & (1 << (c & 7)) != 0 {
            *slot = models.len() as u16;
            models.push(Context::read(&mut input)?);
        }
    }

    let mut previous: [u8; 4] = input.read(4)?.try_into().ok()?;
    let mut lanes = states(&mut input)?;
    let mut bytes = input.field()?;
    let stride = output.len() / 4;
    for i in 0..stride {
        for k in 0..4 {
            let model = models.get(index[previous[k] as usize] as usize)?;
            previous[k] = model.next(&mut lanes[k], &mut bytes);
            output[k * stride + i].write(previous[k]);
        }
    }
    for dest in &mut output[stride * 4..] {
        let model = models.get(index[previous[3] as usize] as usize)?;
        previous[3] = model.next(&mut lanes[3], &mut bytes);
        dest.write(previous[3]);
    }
    Some(())
}

fn decoding(input: &mut Decoder, context: bool) -> Option<(bool, usize)> {
    let use_context = context
        && match input.byte()? {
            0 => false,
            1 => true,
            _ => return None,
        };
    let n = input.varint()?;
    (n <= isize::MAX as u64).then_some((use_context, n as usize))
}

pub(crate) fn decode_symbols(src: &[u8], context: bool, count: usize) -> Option<Vec<u8>> {
    let mut input = Decoder::new(src);
    let (use_context, n) = decoding(&mut input, context)?;
    if n != count {
        return None;
    }
    let mut dest = Vec::new();
    dest.try_reserve_exact(n).ok()?;
    let out = &mut dest.spare_capacity_mut()[..n];
    if use_context {
        decode_one(input, out)?;
    } else {
        decode_zero(input, out)?;
    }
    // Both decoders write every requested symbol before returning success.
    unsafe {
        dest.set_len(n);
    }
    Some(dest)
}

pub(crate) unsafe fn rans_decode(
    src: *const u8,
    len: usize,
    dst: *mut KramBuf,
    context: bool,
    limit: usize,
) -> bool {
    if len == 0 {
        return false;
    }
    let mut input = Decoder::new(core::slice::from_raw_parts(src, len));
    let Some((use_context, size)) = decoding(&mut input, context) else {
        return false;
    };
    if size > limit {
        return false;
    }
    let dst = &mut *dst;
    dst.reserve(size);
    // This can also be a slice of a pinned batch. The caller has given
    // us that range for writing but retains ownership of the allocation.
    let output = if size == 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(dst.data.add(dst.len).cast::<MaybeUninit<u8>>(), size)
    };
    let result = if use_context {
        decode_one(input, output)
    } else {
        decode_zero(input, output)
    };
    if result.is_none() {
        return false;
    }
    dst.len += size;
    true
}

// A four-bit literal needs no extra bits. Larger magnitudes encode the
// position of the top bit and the bit below it. The remaining bits follow
// the compressed bucket stream, packed least significant bit first.

pub(crate) fn encode_integers(values: &[i64], dst: &mut Vec<u8>) -> bool {
    let mut buckets = Vec::new();
    if buckets.try_reserve_exact(values.len()).is_err() {
        return false;
    }
    let mut extra_bits = 0usize;
    for &value in values {
        let z = zigzag_enc(value);
        let bucket = if z < 16 {
            z as u8
        } else {
            let width = 62 - z.leading_zeros();
            extra_bits += width as usize;
            16 + (width as u8 - 3) * 2 + ((z >> width) as u8 & 1)
        };
        buckets.push(bucket);
    }

    let mut compressed = Vec::new();
    let ok = order_one(&buckets, &mut compressed);
    drop(buckets);
    if !ok {
        return false;
    }

    // Write the bitstream directly to the final buffer. This also avoids
    // allocating a bit buffer at all for small deltas.
    let extra_bytes = extra_bits.div_ceil(8);
    dst.reserve(20 + compressed.len() + extra_bytes);
    dst.put_size(compressed.len());
    dst.put_size(extra_bytes);
    dst.extend_from_slice(&compressed);
    drop(compressed);
    if extra_bits == 0 {
        return true;
    }
    let mut acc = 0u64;
    let mut used = 0;
    for &value in values {
        let z = zigzag_enc(value);
        if z < 16 {
            continue;
        }
        let width = 62 - z.leading_zeros();
        let extra = z & ((1u64 << width) - 1);
        acc |= extra << used;
        if used + width >= 64 {
            dst.extend_from_slice(&acc.to_le_bytes());
            acc = extra >> (64 - used);
        }
        used = (used + width) & 63;
    }
    dst.extend_from_slice(&acc.to_le_bytes()[..(used as usize).div_ceil(8)]);
    true
}

fn read_integers(src: &[u8], output: &mut [MaybeUninit<i64>]) -> Option<()> {
    let mut input = Decoder::new(src);
    let buckets_len = input.varint()? as usize;
    let extras_len = input.varint()? as usize;
    let encoded = input.read(buckets_len)?;
    let mut extra = input.read(extras_len)?;
    let mut buckets = KramBuf::EMPTY;
    let ok = unsafe {
        backend_decompress_cpu(
            CODEC_RANS_O1,
            encoded.as_ptr().cast_mut(),
            encoded.len(),
            &mut buckets,
            output.len(),
        )
    };
    let buckets = unsafe { buckets.take_vec() };
    if !ok || buckets.len() != output.len() {
        return None;
    }

    let mut acc = 0u64;
    let mut available = 0u32;
    for (dest, bucket) in output.iter_mut().zip(buckets) {
        let z = match bucket {
            0..=15 => bucket as u64,
            16..=135 => {
                let width = 3 + ((bucket as u32 - 16) >> 1);
                let mut bits = acc;
                if width > available {
                    let need = width - available;
                    let n = 8.min(extra.len());
                    if n * 8 < need as usize {
                        return None;
                    }
                    let mut word = [0; 8];
                    word[..n].copy_from_slice(&extra[..n]);
                    let word = u64::from_le_bytes(word);
                    extra = &extra[n..];
                    bits |= word << available;
                    acc = word >> need;
                    available = n as u32 * 8 - need;
                } else {
                    acc >>= width;
                    available -= width;
                }
                ((2 + (bucket as u64 & 1)) << width) | (bits & ((1u64 << width) - 1))
            }
            _ => return None,
        };
        dest.write(zigzag_dec(z));
    }
    Some(())
}

pub(crate) fn decode_integers(src: &[u8], count: usize) -> Option<Vec<i64>> {
    let mut values = Vec::new();
    values.try_reserve_exact(count).ok()?;
    read_integers(src, &mut values.spare_capacity_mut()[..count])?;
    // read_integers writes every slot on success.
    unsafe {
        values.set_len(count);
    }
    Some(values)
}

// JPEG uses the same coding for DC coefficients in an existing allocation.
pub(crate) unsafe fn rans_encode_i64_col(
    values: *const i64,
    count: usize,
    dst: *mut KramBuf,
) -> bool {
    let input = if count == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(values, count)
    };
    let mut output = (*dst).take_vec();
    let ok = encode_integers(input, &mut output);
    dst.write(KramBuf::from_vec(output));
    ok
}

pub(crate) unsafe fn rans_decode_i64_col(
    src: *const u8,
    len: usize,
    count: usize,
    values: *mut i64,
) -> bool {
    if len == 0 {
        return false;
    }
    let input = core::slice::from_raw_parts(src, len);
    let output = if count == 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(values.cast(), count)
    };
    read_integers(input, output).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Fingerprints of length-prefixed streams emitted by the C 1.0.7
    // encoder. These catch format changes even if both sides change together.
    fn extend(mut hash: u64, encoded: &[u8]) -> u64 {
        for b in encoded
            .len()
            .to_le_bytes()
            .into_iter()
            .chain(encoded.iter().copied())
        {
            hash = (hash ^ b as u64).wrapping_mul(1_099_511_628_211);
        }
        hash
    }

    #[test]
    fn compatible_streams_and_integer_limits() {
        let mut digest = [0xcbf29ce484222325u64; 3];
        for n in [
            0usize, 1, 2, 3, 4, 15, 63, 64, 65, 66, 67, 128, 257, 4096, 16385, 65537,
        ] {
            let bytes: Vec<_> = (0..n).map(|i| (i * i + 17 * i + (i >> 2)) as u8).collect();
            let ints: Vec<_> = (0..n)
                .map(|i| (1i64 << (i % 64)).wrapping_sub((i % 3) as i64))
                .collect();
            for (order, sum) in digest[..2].iter_mut().enumerate() {
                let mut stream = Vec::new();
                assert!(if order == 0 {
                    order_zero(&bytes, &mut stream, 0)
                } else {
                    order_one(&bytes, &mut stream)
                });
                *sum = extend(*sum, &stream);
                let mut raw = KramBuf::EMPTY;
                unsafe {
                    if n != 0 {
                        assert!(!rans_decode(
                            stream.as_ptr(),
                            stream.len(),
                            &mut raw,
                            order != 0,
                            n - 1
                        ));
                    }
                    assert!(rans_decode(
                        stream.as_ptr(),
                        stream.len(),
                        &mut raw,
                        order != 0,
                        n
                    ));
                    assert_eq!(raw.take_vec(), bytes);
                }
            }
            let mut encoded = Vec::new();
            assert!(encode_integers(&ints, &mut encoded));
            digest[2] = extend(digest[2], &encoded);
            assert_eq!(decode_integers(&encoded, n).unwrap(), ints);
            assert!(decode_integers(&encoded[..encoded.len() - 1], n).is_none());
        }
        assert_eq!(
            digest,
            [0xf913e4569d3e7ba0, 0xb67ab88749a563da, 0xd71bbdf2f9bf3a09]
        );
    }

    #[test]
    fn exact_reciprocals() {
        for f in 1..=4096u32 {
            let shift = 31 + u32::BITS - (f - 1).leading_zeros();
            let factor = (1u64 << shift).div_ceil(f as u64);
            let top = f << 19;
            for x in [
                0,
                1,
                f - 1,
                f,
                f + 1,
                top - 1,
                top - f,
                top - f - 1,
                (1 << 31) - 1,
            ] {
                assert_eq!(((x as u64 * factor) >> shift) as u32, x / f);
            }
        }
    }

    #[test]
    fn malformed_frequency_tables_are_refused() {
        for header in [
            &[1, 0, 1, 0][..],
            &[2, 0, 1, 2, 1, 1],
            &[1, 0, 1, 0x80, 0x21],
            &[1, 0, 1, 7],
        ] {
            assert!(frequencies(&mut Decoder::new(header)).is_none());
        }
    }
}
