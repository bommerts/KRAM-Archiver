//! Lossless PCM and floating-point transforms for KRAM v3.
use crate::*;
use alloc::vec::Vec;

const ORDER: usize = 10;
const SCALE: u32 = 10;
const BLOCK: usize = 4096;
const PARTS: usize = 16;

// Keep unread bits in the high end. Each request is at most 20 bits,
// so a refill always has space for four bytes.
struct BitReader<'a> {
    bytes: &'a [u8],
    word: u64,
    valid: u32,
}

impl<'a> BitReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            word: 0,
            valid: 0,
        }
    }

    #[inline]
    fn refill(&mut self) -> Option<()> {
        if let Some((head, rest)) = self.bytes.split_first_chunk::<4>() {
            self.word |= u64::from(u32::from_be_bytes(*head)) << (32 - self.valid);
            self.valid += 32;
            self.bytes = rest;
        } else {
            if self.bytes.is_empty() {
                return None;
            }
            for &b in self.bytes {
                self.valid += 8;
                self.word |= u64::from(b) << (64 - self.valid);
            }
            self.bytes = &[];
        }
        Some(())
    }

    #[inline]
    fn get(&mut self, n: u32) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        if self.valid < n {
            self.refill()?;
            if self.valid < n {
                return None;
            }
        }
        let value = (self.word >> (64 - n)) as u32;
        self.word <<= n;
        self.valid -= n;
        Some(value)
    }

    #[inline]
    fn unary(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.word == 0 {
            zeros += self.valid;
            if zeros > 64 {
                return None;
            }
            self.valid = 0;
            self.refill()?;
        }
        let run = self.word.leading_zeros();
        zeros += run;
        if zeros > 64 {
            return None;
        }
        self.word <<= run + 1;
        self.valid -= run + 1;
        Some(zeros)
    }

    fn finished(&self) -> bool {
        self.bytes.is_empty() && self.valid < 8 && self.word == 0
    }
}

fn coefficients(block: &[i32]) -> [i16; ORDER] {
    // Taper both ends for the fit. Encode the original samples below.
    let n = block.len();
    let mut x = [0.0; BLOCK + ORDER];
    for (dst, &v) in x.iter_mut().zip(block) {
        *dst = f64::from(v);
    }
    let edge = n / 32;
    for i in 0..edge {
        let weight = i as f64 / edge as f64;
        x[i] *= weight;
        x[n - 1 - i] *= weight;
    }
    // Process all lags together so independent sums can use SIMD. The
    // zero tail keeps the final window in bounds. Keep sample order and
    // separate multiply/add operations to match the C encoder exactly.
    let mut r = [0.0; ORDER + 1];
    for window in x.windows(ORDER + 1).take(n) {
        for (sum, &v) in r.iter_mut().zip(window) {
            *sum += v * window[0];
        }
    }
    if r[0] < 1.0 {
        return [0; ORDER];
    }

    // Levinson-Durbin with a small stability margin for periodic audio.
    r[0] *= 1.000001;
    let mut a = [0.0; ORDER + 1];
    let mut error = r[0];
    for m in 1..=ORDER {
        let mut num = r[m];
        for j in 1..m {
            num -= a[j] * r[m - j];
        }
        let k = (num / (error + 1e-12)).clamp(-0.99999, 0.99999);
        let prev = a;
        a[m] = k;
        for j in 1..m {
            a[j] = prev[j] - k * prev[m - j];
        }
        error *= 1.0 - k * k;
        if error < 1e-9 {
            break;
        }
    }
    core::array::from_fn(|i| {
        let v = (a[i + 1] * (1 << SCALE) as f64).clamp(-32768.0, 32767.0);
        // The CRT rounds halfway cases away from zero on both platforms.
        unsafe { llround(v) as i16 }
    })
}

#[inline]
fn predict(history: &[i32], q: &[i16]) -> i32 {
    let mut sum = 0i64;
    for (&v, &c) in history.iter().rev().zip(q) {
        sum += i64::from(v) * i64::from(c);
    }
    (sum >> SCALE) as i32
}

// The first n % PARTS partitions have one additional sample.
fn partitions(n: usize) -> impl Iterator<Item = usize> {
    (0..PARTS.min(n)).map(move |i| n / PARTS + usize::from(i < n % PARTS))
}

fn encode_partition(bits: &mut BitWriter<'_>, residuals: &[i32]) -> Option<()> {
    let mut values = [0u32; BLOCK / PARTS];
    let encoded = &mut values[..residuals.len()];
    let mut peak = 0;
    for (z, &v) in encoded.iter_mut().zip(residuals) {
        *z = zigzag_enc(i64::from(v)) as u32;
        peak = peak.max(*z);
    }
    // A quotient over 64 at k=14 exceeds even the 20-bit escape.
    // Fall back to ordinary compression in that case.
    if peak >> 14 > 64 {
        return None;
    }
    let mut min_k = 0;
    while peak >> min_k > 64 {
        min_k += 1;
    }
    let mut best = min_k;
    let mut cost = u32::MAX;
    for k in min_k..=14 {
        let size = (1 + k) * encoded.len() as u32 + encoded.iter().map(|z| z >> k).sum::<u32>();
        if size >= cost {
            break;
        }
        best = k;
        cost = size;
    }
    bits.put(best, 4);
    let stop = 1 << best;
    for &z in encoded.iter() {
        let mut q = z >> best;
        while q > 16 {
            bits.put(0, 16);
            q -= 16;
        }
        bits.put(stop | (z & (stop - 1)), q + 1 + best);
    }
    Some(())
}

fn encode_channel(pcm: &[u8], channels: usize, channel: usize, out: &mut Vec<u8>) -> Option<()> {
    let mut bits = BitWriter::new(out);
    let mut samples = [0; BLOCK];
    let stride = 2 * channels;
    for bytes in pcm.chunks(BLOCK * stride) {
        let n = bytes.len() / stride;
        let block = &mut samples[..n];
        if channels == 1 {
            for (v, pair) in block.iter_mut().zip(bytes.as_chunks::<2>().0) {
                *v = i16::from_le_bytes(*pair) as i32;
            }
        } else {
            for (v, frame) in block.iter_mut().zip(bytes.as_chunks::<4>().0) {
                let l = i16::from_le_bytes([frame[0], frame[1]]) as i32;
                let r = i16::from_le_bytes([frame[2], frame[3]]) as i32;
                *v = if channel == 0 { (l + r) >> 1 } else { l - r };
            }
        }
        if n <= ORDER + 8 {
            bits.put(0, 4);
            for &v in block.iter() {
                bits.put(v as u32, 18);
            }
            continue;
        }
        bits.put(ORDER as u32, 4);
        let q = coefficients(block);
        for c in q {
            bits.put(c as u32, 16);
        }
        for &v in &block[..ORDER] {
            bits.put(v as u32, 18);
        }
        // Reverse order keeps the original history for each prediction.
        for i in (ORDER..n).rev() {
            block[i] -= predict(&block[i - ORDER..i], &q);
        }
        let mut pos = ORDER;
        for size in partitions(n - ORDER) {
            encode_partition(&mut bits, &block[pos..pos + size])?;
            pos += size;
        }
    }
    bits.finish();
    Some(())
}

fn decode_block(bits: &mut BitReader<'_>, block: &mut [i32]) -> Option<()> {
    let order = bits.get(4)? as usize;
    if order > ORDER || order > block.len() {
        return None;
    }
    let mut q = [0; ORDER];
    for v in &mut q[..order] {
        *v = bits.get(16)? as i16;
    }
    let warm = if order == 0 { block.len() } else { order };
    for v in &mut block[..warm] {
        *v = (bits.get(18)? ^ 131072) as i32 - 131072;
    }
    let mut pos = warm;
    for size in partitions(block.len() - warm) {
        let k = bits.get(4)?;
        for v in &mut block[pos..pos + size] {
            let z = if k == 15 {
                bits.get(20)?
            } else {
                (bits.unary()? << k) | bits.get(k)?
            };
            *v = zigzag_dec(u64::from(z)) as i32;
        }
        pos += size;
    }
    // The writer uses order ten for all normal blocks. Give the optimizer
    // a fixed-length dot product for that case, including on older archives.
    // Warm-up samples are signed 18-bit, all following values have
    // magnitude at most 65535. Use a transposed filter only when its
    // partial sums provably fit in 32 bits, even on invalid archives.
    if order == ORDER && q.iter().map(|&x| i32::from(x).abs()).sum::<i32>() < (1 << 14) {
        let taps = q.map(i32::from);
        let mut delay = [0i32; ORDER + 1];
        for (i, v) in block.iter_mut().enumerate() {
            if i >= ORDER {
                *v += delay[0] >> SCALE;
                if !(-65535..=65535).contains(v) {
                    return None;
                }
            }
            for j in 0..ORDER {
                delay[j] = delay[j + 1] + *v * taps[j];
            }
        }
    } else if order == ORDER {
        // Do the work for the oldest samples first. The newest sample
        // depends on the previous iteration and has the least time to run.
        let factors = q.map(i64::from);
        for i in ORDER..block.len() {
            let mut sum = 0i64;
            for j in (0..ORDER).rev() {
                sum += i64::from(block[i - 1 - j]) * factors[j];
            }
            let v = block[i] + (sum >> SCALE) as i32;
            if !(-65535..=65535).contains(&v) {
                return None;
            }
            block[i] = v;
        }
    } else {
        for i in warm..block.len() {
            let v = block[i] + predict(&block[i - order..i], &q[..order]);
            if !(-65535..=65535).contains(&v) {
                return None;
            }
            block[i] = v;
        }
    }
    Some(())
}

struct Pcm {
    channels: usize,
    start: usize,
    end: usize,
}

fn pcm_format(bytes: &[u8]) -> Option<Pcm> {
    if bytes.len() < 44 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12;
    let mut format = None;
    loop {
        let header = bytes.get(pos..pos + 8)?;
        let n = u32::from_le_bytes(header[4..].try_into().ok()?) as usize;
        let start = pos + 8;
        let end = start.checked_add(n)?;
        let body = bytes.get(start..end)?;
        match &header[..4] {
            b"fmt " if n >= 16 => {
                let code = u16::from_le_bytes([body[0], body[1]]);
                let channels = u16::from_le_bytes([body[2], body[3]]) as usize;
                let bits = u16::from_le_bytes([body[14], body[15]]);
                format = Some((code, channels, bits));
            }
            b"data" => {
                let (1, channels @ (1 | 2), 16) = format? else {
                    return None;
                };
                let stride = 2 * channels;
                if n < 32 * stride || !n.is_multiple_of(stride) {
                    return None;
                }
                return Some(Pcm {
                    channels,
                    start,
                    end,
                });
            }
            _ => (),
        }
        pos = end + (n & 1);
    }
}

pub(crate) unsafe fn tx_wav_forward(data: *mut u8, len: usize, out: *mut KramTxOut) -> bool {
    if len < 44 {
        return false;
    }
    let input = core::slice::from_raw_parts(data, len);
    let Some(Pcm {
        channels,
        start,
        end,
    }) = pcm_format(input)
    else {
        return false;
    };
    let pcm = &input[start..end];
    let mut encoded = Vec::with_capacity(pcm.len());
    if encode_channel(pcm, channels, 0, &mut encoded).is_none() {
        return false;
    }
    let first = encoded.len();
    if channels == 2 && encode_channel(pcm, channels, 1, &mut encoded).is_none() {
        return false;
    }
    let mut header = Vec::with_capacity(24);
    header.push(channels as u8);
    header.put_size(start);
    header.put_size(pcm.len() / (2 * channels));
    header.put_size(first);
    header.put_size(encoded.len() - first);
    let mut skeleton = Vec::with_capacity(len - pcm.len());
    skeleton.extend_from_slice(&input[..start]);
    skeleton.extend_from_slice(&input[end..]);
    *out = KramTxOut::new(TX_WAV_PCM);
    (*out).meta = header;
    (*out).push(SCLASS_SKELETON, skeleton);
    (*out).push(SCLASS_AUDIO_RESIDUALS, encoded);
    true
}

pub(crate) fn restore_wave(
    header: &[u8],
    skeleton: &[u8],
    residuals: &[u8],
    out: &mut Restored,
) -> Option<()> {
    let mut h = Decoder::new(header);
    let channels = h.byte()? as usize;
    let offset = usize::try_from(h.varint()?).ok()?;
    let mut frames = usize::try_from(h.varint()?).ok()?;
    let first = usize::try_from(h.varint()?).ok()?;
    let second = usize::try_from(h.varint()?).ok()?;
    if h.remaining() != 0
        || !matches!(channels, 1 | 2)
        || !(1..=128 * 1024 * 1024).contains(&frames)
        || offset > skeleton.len()
        || first.checked_add(second)? != residuals.len()
        || first < frames.div_ceil(8)
        || (if channels == 1 {
            second != 0
        } else {
            second < frames.div_ceil(8)
        })
    {
        return None;
    }
    let (a, b) = residuals.split_at(first);
    let mut left = BitReader::new(a);
    let mut side = BitReader::new(b);
    let mut mid = [0; BLOCK];
    let mut diff = [0; BLOCK];
    let size = skeleton.len().checked_add(frames * channels * 2)?;
    out.reserve(size)?;
    out.append(&skeleton[..offset])?;
    while frames != 0 {
        let n = frames.min(BLOCK);
        decode_block(&mut left, &mut mid[..n])?;
        let out = out.block(n * channels * 2)?;
        if channels == 1 {
            for &v in &mid[..n] {
                out.extend_from_slice(&i16::try_from(v).ok()?.to_le_bytes());
            }
        } else {
            decode_block(&mut side, &mut diff[..n])?;
            for i in 0..n {
                let r = mid[i] - (diff[i] >> 1);
                let l = i16::try_from(r + diff[i]).ok()?.to_le_bytes();
                let r = i16::try_from(r).ok()?.to_le_bytes();
                out.extend_from_slice(&[l[0], l[1], r[0], r[1]]);
            }
        }
        frames -= n;
    }
    // Only zero padding in the final byte of each channel is allowed.
    if !left.finished() || !side.finished() {
        return None;
    }
    out.append(&skeleton[offset..])
}

#[cfg(test)]
mod audio_tests {
    use super::*;

    #[test]
    fn pcm_streaming_keeps_both_channels_and_trailing_data() {
        for channels in [1, 2] {
            let frames = 3 * Restored::BLOCK / (channels * 2) + 19;
            let pcm: Vec<u8> = (0..frames * channels)
                .flat_map(|i| (i as i16).wrapping_mul(23).to_le_bytes())
                .collect();
            let mut coded = Vec::new();
            encode_channel(&pcm, channels, 0, &mut coded).unwrap();
            let split = coded.len();
            if channels == 2 {
                encode_channel(&pcm, channels, 1, &mut coded).unwrap();
            }
            let mut header = alloc::vec![channels as u8];
            for n in [4, frames, split, coded.len() - split] {
                header.put_size(n);
            }
            let expected = [b"head", pcm.as_slice(), b"tail"].concat();
            check_streaming(&expected, |out| {
                restore_wave(&header, b"headtail", &coded, out)
            });
        }
    }

    #[test]
    fn pcm_block_boundaries_and_padding() {
        for channels in 1..=2 {
            for frames in [
                1, 18, 19, 31, 32, 33, 255, 256, 4095, 4096, 4097, 4114, 4115,
            ] {
                let pcm: Vec<u8> = (0..frames * channels)
                    .flat_map(|i| [i16::MIN, i16::MAX, 0, -1, i as i16][i % 5].to_le_bytes())
                    .collect();
                let mut coded = Vec::new();
                encode_channel(&pcm, channels, 0, &mut coded).unwrap();
                let split = coded.len();
                if channels == 2 {
                    encode_channel(&pcm, channels, 1, &mut coded).unwrap();
                }
                let mut h = Vec::new();
                h.push(channels as u8);
                for v in [0, frames, split, coded.len() - split] {
                    h.put_size(v);
                }
                let mut output = Vec::new();
                restore_wave(&h, &[], &coded, &mut Restored::buffer(&mut output)).unwrap();
                assert_eq!(output, pcm);
                assert!(
                    restore_wave(&h, &[], &coded[1..], &mut Restored::buffer(&mut Vec::new()))
                        .is_none()
                );
                if frames == 1 {
                    coded[split - 1] |= 1;
                    assert!(
                        restore_wave(&h, &[], &coded, &mut Restored::buffer(&mut Vec::new()))
                            .is_none()
                    );
                }
            }
        }
    }

    #[test]
    fn unary_runs_and_escaped_values() {
        for n in [0, 1, 31, 32, 33, 63, 64, 65] {
            let mut bytes = Vec::new();
            let mut bw = BitWriter::new(&mut bytes);
            for _ in 0..n {
                bw.put(0, 1);
            }
            bw.put(1, 1);
            bw.put(0xfffef, 20);
            bw.finish();
            let mut r = BitReader::new(&bytes);
            assert_eq!(r.unary(), (n <= 64).then_some(n));
            if n <= 64 {
                assert_eq!(r.get(20), Some(0xfffef));
                assert!(r.finished());
            }
        }
    }
}

// Floating point predictors run on the exact input bit patterns. Modes 2
// to 4 use differences after mapping the sign bit into sortable order.
// A single implementation keeps both widths and directions in sync.
macro_rules! float_codec {
    ($name:ident, $word:ty, $float:ty, $width:literal) => {
        #[derive(Default)]
        struct $name([$word; 3]);

        impl $name {
            #[inline(always)]
            fn step<const RESTORE: bool>(&mut self, bits: $word, i: usize, mode: u8) -> $word {
                let [a, b, c] = self.0;
                const SIGN: $word = 1 << (<$word>::BITS - 1);
                let (next, result) = match mode {
                    1 | 5 => {
                        // A lone preceding value is used without arithmetic,
                        // preserving the payload of a signaling NaN.
                        let prediction = if mode == 5 && i >= 2 {
                            (2.0 * <$float>::from_bits(a) - <$float>::from_bits(b)).to_bits()
                        } else {
                            a
                        };
                        let x = bits ^ prediction;
                        (if RESTORE { x } else { bits }, x)
                    }
                    2..=4 => {
                        let prediction = if i < mode as usize - 1 {
                            0
                        } else {
                            match mode {
                                2 => a,
                                3 => a.wrapping_mul(2).wrapping_sub(b),
                                _ => a.wrapping_sub(b).wrapping_mul(3).wrapping_add(c),
                            }
                        };
                        if RESTORE {
                            let x = bits.wrapping_add(prediction);
                            (x, if x & SIGN == 0 { !x } else { x ^ SIGN })
                        } else {
                            let x = if bits & SIGN == 0 { bits ^ SIGN } else { !bits };
                            (x, x.wrapping_sub(prediction))
                        }
                    }
                    _ => return bits,
                };
                self.0 = [next, a, b];
                result
            }

            fn split(src: &[u8], mode: u8, dest: &mut Vec<u8>) {
                let (words, tail) = src.as_chunks::<$width>();
                dest.clear();
                if !words.is_empty() {
                    let len = words.len() * $width;
                    dest.reserve(src.len());
                    let mut chunks = dest.spare_capacity_mut()[..len].chunks_exact_mut(words.len());
                    let planes: [&mut [_]; $width] =
                        core::array::from_fn(|_| chunks.next().unwrap());
                    let mut state = Self::default();
                    for (i, word) in words.iter().enumerate() {
                        let value = state.step::<false>(<$word>::from_le_bytes(*word), i, mode);
                        let bytes = value.to_be_bytes();
                        for b in 0..$width {
                            planes[b][i].write(bytes[b]);
                        }
                    }
                    // Each of the disjoint planes now has words.len() initialized bytes.
                    unsafe {
                        dest.set_len(len);
                    }
                }
                dest.extend_from_slice(tail);
            }

            #[cfg(test)]
            fn merge(src: &[u8], mode: u8, dest: &mut Vec<u8>) {
                Self::restore(src, mode, &mut Restored::buffer(dest)).unwrap();
            }

            fn restore(src: &[u8], mode: u8, output: &mut Restored) -> Option<()> {
                let count = src.len() / $width;
                let (bytes, tail) = src.split_at(count * $width);
                output.reserve(src.len())?;
                if count != 0 {
                    let mut chunks = bytes.chunks_exact(count);
                    let planes: [&[u8]; $width] = core::array::from_fn(|_| chunks.next().unwrap());
                    let mut state = Self::default();
                    let step = Restored::BLOCK / $width;
                    for start in (0..count).step_by(step) {
                        let n = (count - start).min(step);
                        let dest = &mut *output.bytes;
                        let size = dest.len() + n * $width;
                        let words = &mut dest.spare_capacity_mut()[..n * $width]
                            .as_chunks_mut::<$width>()
                            .0[..];
                        for (j, word) in words.iter_mut().enumerate() {
                            let i = start + j;
                            let bits =
                                <$word>::from_be_bytes(core::array::from_fn(|b| planes[b][i]));
                            let value = state.step::<true>(bits, i, mode);
                            *word = value.to_le_bytes().map(core::mem::MaybeUninit::new);
                        }
                        // All n words were initialized. Keep the prediction
                        // state across flushes, including mode 5's two inputs.
                        unsafe {
                            dest.set_len(size);
                        }
                        output.flush()?;
                    }
                }
                output.append(tail)
            }
        }
    };
}
float_codec!(Float32, u32, f32, 4);
float_codec!(Float64, u64, f64, 8);

// In a 65536-value sample there are at most 65535 adjacent pairs.
// A 16-bit count suffices even if the entire plane is a single byte.
const FLOAT_SAMPLE: usize = 65536;

fn float_mode(
    data: &[u8],
    width: usize,
    quick: bool,
    split: fn(&[u8], u8, &mut Vec<u8>),
) -> Option<u8> {
    let count = (data.len() / width).min(if quick { 4096 } else { FLOAT_SAMPLE });
    let sample = &data[..count * width];
    let mut planes = Vec::new();
    planes.try_reserve_exact(sample.len()).ok()?;
    let mut pairs = Vec::<u16>::new();
    if count == FLOAT_SAMPLE && pairs.try_reserve_exact(65536).is_ok() {
        pairs.resize(65536, 0);
    }

    // Small counts occur repeatedly across all planes. Lazily cache the
    // exact same c * log2(c) terms and accumulate in original index order.
    let mut lookup = [0.0; 256];
    let mut term = |n: usize| {
        if n < 2 {
            return 0.0;
        }
        if n < lookup.len() && lookup[n] != 0.0 {
            return lookup[n];
        }
        let value = n as f64 * unsafe { log2(n as f64) };
        if n < lookup.len() {
            lookup[n] = value;
        }
        value
    };
    let base = term(count);
    let mut best = (f64::INFINITY, 0);
    for mode in 0..if quick { 5 } else { 6 } {
        split(sample, mode, &mut planes);
        let mut score = 0.0;
        for plane in planes.chunks_exact(count) {
            let mut freq = [0u32; 256];
            if pairs.is_empty() {
                for &b in plane {
                    freq[b as usize] += 1;
                }
            } else {
                pairs.fill(0);
                for w in plane.windows(2) {
                    freq[w[0] as usize] += 1;
                    pairs[u16::from_le_bytes([w[0], w[1]]) as usize] += 1;
                }
            }
            let mut h = 0.0;
            for &c in &freq {
                if c > 1 {
                    h += term(c as usize);
                }
            }
            if pairs.is_empty() {
                h = base - h;
            } else {
                // Fast skip for tables dominated by unused or unique pairs.
                for group in pairs.as_chunks::<8>().0 {
                    if group.iter().all(|&c| c < 2) {
                        continue;
                    }
                    for &c in group {
                        if c > 1 {
                            h -= term(c as usize);
                        }
                    }
                }
            }
            score += h / 8.0;
        }
        if score < best.0 {
            best = (score, mode);
        }
    }
    Some(best.1)
}

pub(crate) unsafe fn tx_float_forward(
    data: *mut u8,
    len: usize,
    elem_size: i32,
    quick: bool,
    out: *mut KramTxOut,
) -> bool {
    let split = match elem_size {
        4 => Float32::split,
        8 => Float64::split,
        _ => return false,
    };
    let width = elem_size as usize;
    if len < width * 16 {
        return false;
    }
    let input = core::slice::from_raw_parts(data, len);
    let Some(mode) = float_mode(input, width, quick, split) else {
        return false;
    };
    let mut planes = Vec::with_capacity(len);
    split(input, mode, &mut planes);
    let mut header = Vec::with_capacity(16);
    header.push(width as u8);
    header.push(mode);
    header.put_size(len / width);
    header.put_size(len % width);
    *out = KramTxOut::new(TX_FLOAT_SHUF);
    (*out).meta = header;
    (*out).push(SCLASS_FLOAT_PLANES, planes);
    true
}

pub(crate) fn restore_float(header: &[u8], input: &[u8], output: &mut Restored) -> Option<()> {
    if header.len() < 4 {
        return None;
    }
    let width = header[0] as usize;
    let mut sizes = Decoder::new(&header[2..]);
    if !matches!(width, 4 | 8)
        || sizes.varint()? != (input.len() / width) as u64
        || sizes.varint()? != (input.len() % width) as u64
    {
        return None;
    }
    if width == 4 {
        Float32::restore(input, header[1], output)
    } else {
        Float64::restore(input, header[1], output)
    }
}

#[cfg(test)]
mod float_tests {
    use super::*;

    #[test]
    fn every_predictor_preserves_special_values_and_tails() {
        for width in [4, 8] {
            let mut bytes = Vec::new();
            if width == 4 {
                for v in [
                    0,
                    0x80000000,
                    1,
                    0x7f800000,
                    0xff800000,
                    0x7fc12345,
                    0x7f800010,
                    0x7f7fffff,
                    0x00800000u32,
                ] {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
            } else {
                for v in [
                    0,
                    0x8000000000000000,
                    1,
                    0x7ff0000000000000,
                    0xfff0000000000000,
                    0x7ff80123456789ab,
                    0x7ff0000000000001,
                    0x7fefffffffffffff,
                    0x0010000000000000u64,
                ] {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
            for n in 0..=bytes.len() {
                for mode in 0..6 {
                    let mut split = Vec::new();
                    let mut restored = Vec::new();
                    if width == 4 {
                        Float32::split(&bytes[..n], mode, &mut split);
                        Float32::merge(&split, mode, &mut restored);
                    } else {
                        Float64::split(&bytes[..n], mode, &mut split);
                        Float64::merge(&split, mode, &mut restored);
                    }
                    assert_eq!(restored, &bytes[..n]);
                }
            }
        }
    }

    #[test]
    fn prediction_survives_streaming_and_a_partial_final_word() {
        let input: Vec<u8> = (0..2 * Restored::BLOCK + 37)
            .map(|n| (n * 53 + n / 7) as u8)
            .collect();
        for width in [4, 8] {
            for mode in 0..6 {
                let mut header = vec![width as u8, mode];
                header.put_size(input.len() / width);
                header.put_size(input.len() % width);
                let mut planes = Vec::new();
                if width == 4 {
                    Float32::split(&input, mode, &mut planes);
                } else {
                    Float64::split(&input, mode, &mut planes);
                }
                let mut restored = Vec::new();
                let mut scratch = Vec::new();
                let mut send = |part: &[u8]| {
                    assert!(part.len() <= Restored::BLOCK);
                    restored.extend_from_slice(part);
                    true
                };
                let mut out = Restored::stream(&mut scratch, &mut send);
                restore_float(&header, &planes, &mut out).unwrap();
                out.flush().unwrap();
                assert_eq!(input, restored);
                assert!(scratch.capacity() <= Restored::BLOCK);
                let mut reject = |_: &[u8]| false;
                assert!(restore_float(
                    &header,
                    &planes,
                    &mut Restored::stream(&mut scratch, &mut reject)
                )
                .is_none());
            }
        }
    }
}
