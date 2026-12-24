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

fn coefficients(block: &[i32], x: &mut [f64]) -> [i16; ORDER] {
    // Taper both ends for the fit. Encode the original samples below.
    let n = block.len();
    let x = &mut x[..n + ORDER];
    for (dst, &v) in x[..n].iter_mut().zip(block) {
        *dst = f64::from(v);
    }
    x[n..n + ORDER].fill(0.0);
    let edge = n / 32;
    if edge > 0 {
        let edge_f = edge as f64;
        for i in 0..edge {
            let weight = i as f64 / edge_f;
            x[i] *= weight;
            x[n - 1 - i] *= weight;
        }
    }
    // Keep sample order and separate multiply/add operations to match the
    // reference encoder bit-for-bit. The zero tail keeps the final window in
    // bounds.
    let (mut r0, mut r1, mut r2, mut r3, mut r4, mut r5) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut r6, mut r7, mut r8, mut r9, mut r10) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let xp = x.as_ptr();
    for i in 0..n {
        // SAFETY: x has length n + ORDER, so i + ORDER < x.len().
        unsafe {
            let v0 = *xp.add(i);
            r0 += v0 * v0;
            r1 += *xp.add(i + 1) * v0;
            r2 += *xp.add(i + 2) * v0;
            r3 += *xp.add(i + 3) * v0;
            r4 += *xp.add(i + 4) * v0;
            r5 += *xp.add(i + 5) * v0;
            r6 += *xp.add(i + 6) * v0;
            r7 += *xp.add(i + 7) * v0;
            r8 += *xp.add(i + 8) * v0;
            r9 += *xp.add(i + 9) * v0;
            r10 += *xp.add(i + 10) * v0;
        }
    }
    if r0 < 1.0 {
        return [0; ORDER];
    }

    // Levinson-Durbin with a small stability margin for periodic audio.
    let r = [r0 * 1.000001, r1, r2, r3, r4, r5, r6, r7, r8, r9, r10];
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

fn encode_partition(
    bits: &mut BitWriter<'_>,
    residuals: &[i32],
    values: &mut [u32; BLOCK / PARTS],
) -> Option<()> {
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
    let count = encoded.len() as u32;
    for k in min_k..=14 {
        let mut qsum = 0u32;
        for &z in encoded.iter() {
            qsum += z >> k;
        }
        let size = (1 + k) * count + qsum;
        if size >= cost {
            break;
        }
        best = k;
        cost = size;
    }
    bits.put(best, 4);
    let stop = 1 << best;
    let mask = stop - 1;
    for &z in encoded.iter() {
        let mut q = z >> best;
        while q > 16 {
            bits.put(0, 16);
            q -= 16;
        }
        bits.put(stop | (z & mask), q + 1 + best);
    }
    Some(())
}

fn encode_channel(pcm: &[u8], channels: usize, channel: usize, out: &mut Vec<u8>) -> Option<()> {
    let mut bits = BitWriter::new(out);
    let mut samples = [0; BLOCK];
    let mut x_buf = Vec::new();
    let mut values = [0u32; BLOCK / PARTS];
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
        if x_buf.is_empty() {
            x_buf.resize(BLOCK + ORDER, 0.0);
        }
        bits.put(ORDER as u32, 4);
        let q = coefficients(block, &mut x_buf);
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
            encode_partition(&mut bits, &block[pos..pos + size], &mut values)?;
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
        if k == 15 {
            for v in &mut block[pos..pos + size] {
                let z = bits.get(20)?;
                *v = ((z >> 1) as i32) ^ -((z & 1) as i32);
            }
        } else {
            for v in &mut block[pos..pos + size] {
                let z = (bits.unary()? << k) | bits.get(k)?;
                *v = ((z >> 1) as i32) ^ -((z & 1) as i32);
            }
        }
        pos += size;
    }
    // The writer uses order ten for all normal blocks. Give the optimizer
    // a fixed-length dot product for that case, including on older archives.
    // Warm-up samples are signed 18-bit, all following values have
    // magnitude at most 65535. Use a transposed filter only when its
    // partial sums provably fit in 32 bits, even on invalid archives.
    if order == ORDER && q.iter().map(|&x| i32::from(x).abs()).sum::<i32>() < (1 << 14) {
        let t0 = i32::from(q[0]);
        let t1 = i32::from(q[1]);
        let t2 = i32::from(q[2]);
        let t3 = i32::from(q[3]);
        let t4 = i32::from(q[4]);
        let t5 = i32::from(q[5]);
        let t6 = i32::from(q[6]);
        let t7 = i32::from(q[7]);
        let t8 = i32::from(q[8]);
        let t9 = i32::from(q[9]);
        let (mut d0, mut d1, mut d2, mut d3, mut d4) = (0i32, 0i32, 0i32, 0i32, 0i32);
        let (mut d5, mut d6, mut d7, mut d8, mut d9) = (0i32, 0i32, 0i32, 0i32, 0i32);
        for &v in &block[..ORDER] {
            d0 = d1 + v * t0;
            d1 = d2 + v * t1;
            d2 = d3 + v * t2;
            d3 = d4 + v * t3;
            d4 = d5 + v * t4;
            d5 = d6 + v * t5;
            d6 = d7 + v * t6;
            d7 = d8 + v * t7;
            d8 = d9 + v * t8;
            d9 = v * t9;
        }
        for slot in &mut block[ORDER..] {
            let v = *slot + (d0 >> SCALE);
            if !(-65535..=65535).contains(&v) {
                return None;
            }
            *slot = v;
            d0 = d1 + v * t0;
            d1 = d2 + v * t1;
            d2 = d3 + v * t2;
            d3 = d4 + v * t3;
            d4 = d5 + v * t4;
            d5 = d6 + v * t5;
            d6 = d7 + v * t6;
            d7 = d8 + v * t7;
            d8 = d9 + v * t8;
            d9 = v * t9;
        }
    } else if order == ORDER {
        // Do the work for the oldest samples first. The newest sample
        // depends on the previous iteration and has the least time to run.
        let f0 = i64::from(q[0]);
        let f1 = i64::from(q[1]);
        let f2 = i64::from(q[2]);
        let f3 = i64::from(q[3]);
        let f4 = i64::from(q[4]);
        let f5 = i64::from(q[5]);
        let f6 = i64::from(q[6]);
        let f7 = i64::from(q[7]);
        let f8 = i64::from(q[8]);
        let f9 = i64::from(q[9]);
        for i in ORDER..block.len() {
            let sum = i64::from(block[i - 10]) * f9
                + i64::from(block[i - 9]) * f8
                + i64::from(block[i - 8]) * f7
                + i64::from(block[i - 7]) * f6
                + i64::from(block[i - 6]) * f5
                + i64::from(block[i - 5]) * f4
                + i64::from(block[i - 4]) * f3
                + i64::from(block[i - 3]) * f2
                + i64::from(block[i - 2]) * f1
                + i64::from(block[i - 1]) * f0;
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

#[inline(never)]
fn restore_wave_stereo(
    a: &[u8],
    b: &[u8],
    mut frames: usize,
    mid: &mut [i32; BLOCK],
    out: &mut Restored,
) -> Option<()> {
    let mut left = BitReader::new(a);
    let mut side = BitReader::new(b);
    let mut diff = [0; BLOCK];
    while frames != 0 {
        let n = frames.min(BLOCK);
        decode_block(&mut left, &mut mid[..n])?;
        decode_block(&mut side, &mut diff[..n])?;
        let need = n * 4;
        let buf = out.block(need)?;
        let old_len = buf.len();
        let dst = buf.spare_capacity_mut()[..need].as_mut_ptr().cast::<u8>();
        for i in 0..n {
            let d = diff[i];
            let r = mid[i] - (d >> 1);
            let l = i16::try_from(r + d).ok()?;
            let r = i16::try_from(r).ok()?;
            let packed = u32::from(l as u16) | (u32::from(r as u16) << 16);
            unsafe {
                dst.add(i * 4).cast::<[u8; 4]>().write(packed.to_le_bytes());
            }
        }
        unsafe {
            buf.set_len(old_len + need);
        }
        frames -= n;
    }
    // Only zero padding in the final byte of each channel is allowed.
    if !left.finished() || !side.finished() {
        return None;
    }
    Some(())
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
    let mut mid = [0; BLOCK];
    let size = skeleton.len().checked_add(frames * channels * 2)?;
    out.reserve(size)?;
    out.append(&skeleton[..offset])?;
    if channels == 1 {
        let mut left = BitReader::new(a);
        while frames != 0 {
            let n = frames.min(BLOCK);
            decode_block(&mut left, &mut mid[..n])?;
            let need = n * 2;
            let buf = out.block(need)?;
            let old_len = buf.len();
            let dst = buf.spare_capacity_mut()[..need].as_mut_ptr().cast::<u8>();
            for (i, &v) in mid[..n].iter().enumerate() {
                let s = i16::try_from(v).ok()?;
                unsafe {
                    dst.add(i * 2).cast::<[u8; 2]>().write(s.to_le_bytes());
                }
            }
            unsafe {
                buf.set_len(old_len + need);
            }
            frames -= n;
        }
        // Only zero padding in the final byte of the channel is allowed.
        if !left.finished() {
            return None;
        }
    } else {
        restore_wave_stereo(a, b, frames, &mut mid, out)?;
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
    #[test]
    fn wav_matches_reference_bitstream_and_64bit_fallback() {
        fn fnv64(bytes: &[u8]) -> u64 {
            let mut h = 0xcbf29ce484222325u64;
            for &b in bytes {
                h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
            }
            h
        }
        let mut pcm = Vec::with_capacity(4200 * 4);
        let mut acc = 1234i32;
        for i in 0..4200i32 {
            acc = acc.wrapping_mul(1103515245).wrapping_add(12345);
            let l = (((i * 137) % 20000) - 10000 + ((acc >> 20) & 255)) as i16;
            let r = (i32::from(l) - (((i * 29) % 500) - 250)) as i16;
            pcm.extend_from_slice(&l.to_le_bytes());
            pcm.extend_from_slice(&r.to_le_bytes());
        }
        let mut ch0 = Vec::new();
        let mut ch1 = Vec::new();
        encode_channel(&pcm, 2, 0, &mut ch0).unwrap();
        encode_channel(&pcm, 2, 1, &mut ch1).unwrap();
        assert_eq!(ch0.len(), 6017);
        assert_eq!(fnv64(&ch0), 0x9b55fd419edbfa6d);
        assert_eq!(ch1.len(), 4429);
        assert_eq!(fnv64(&ch1), 0x31e27a336d75e0b2);

        // Order-10 block with tap sum >= 16384 exercises the 64-bit direct fallback.
        let mut big = Vec::new();
        let mut bw = BitWriter::new(&mut big);
        bw.put(10, 4);
        let taps = [2048i16, -2048, 2048, -2048, 2048, -2048, 2048, -2048, 2048, -2048];
        for c in taps {
            bw.put(c as u16 as u32, 16);
        }
        for _ in 0..10 {
            bw.put(10, 18);
        }
        for _ in 0..16 {
            bw.put(0, 4);
            bw.put(1, 1);
        }
        bw.finish();
        let mut dec = [0i32; 26];
        let mut br = BitReader::new(&big);
        decode_block(&mut br, &mut dec).unwrap();
        assert!(br.finished());
        assert_eq!(&dec[..10], &[10; 10]);
        assert_eq!(dec[10], 0);
    }
}

// Floating point predictors run on the exact input bit patterns. Modes 2
// to 4 use differences after mapping the sign bit into sortable order.
// Mode dispatch is hoisted outside the inner loop with flat plane pointers.
struct WritePlanes4(*mut u8, *mut u8, *mut u8, *mut u8);

impl WritePlanes4 {
    #[inline(always)]
    unsafe fn new(base: *mut u8, stride: usize) -> Self {
        let p0 = base;
        let p1 = p0.add(stride);
        let p2 = p1.add(stride);
        let p3 = p2.add(stride);
        Self(p0, p1, p2, p3)
    }

    #[inline(always)]
    unsafe fn write(&self, i: usize, v: u32) {
        *self.0.add(i) = (v >> 24) as u8;
        *self.1.add(i) = (v >> 16) as u8;
        *self.2.add(i) = (v >> 8) as u8;
        *self.3.add(i) = v as u8;
    }

    #[inline(always)]
    unsafe fn transpose_from(&self, src: *const u8, count: usize) {
        for i in 0..count {
            let b = src.add(i * 4).cast::<[u8; 4]>().read();
            *self.0.add(i) = b[3];
            *self.1.add(i) = b[2];
            *self.2.add(i) = b[1];
            *self.3.add(i) = b[0];
        }
    }
}

struct ReadPlanes4(*const u8, *const u8, *const u8, *const u8);

impl ReadPlanes4 {
    #[inline(always)]
    unsafe fn new(base: *const u8, stride: usize, start: usize) -> Self {
        let p0 = base.add(start);
        let p1 = p0.add(stride);
        let p2 = p1.add(stride);
        let p3 = p2.add(stride);
        Self(p0, p1, p2, p3)
    }

    #[inline(always)]
    unsafe fn read(&self, j: usize) -> u32 {
        (u32::from(*self.0.add(j)) << 24)
            | (u32::from(*self.1.add(j)) << 16)
            | (u32::from(*self.2.add(j)) << 8)
            | u32::from(*self.3.add(j))
    }

    #[inline(always)]
    unsafe fn untranspose_to(&self, dst: *mut u8, n: usize) {
        for j in 0..n {
            dst.add(j * 4).cast::<[u8; 4]>().write([
                *self.3.add(j),
                *self.2.add(j),
                *self.1.add(j),
                *self.0.add(j),
            ]);
        }
    }
}

struct WritePlanes8(
    *mut u8,
    *mut u8,
    *mut u8,
    *mut u8,
    *mut u8,
    *mut u8,
    *mut u8,
    *mut u8,
);

impl WritePlanes8 {
    #[inline(always)]
    unsafe fn new(base: *mut u8, stride: usize) -> Self {
        let p0 = base;
        let p1 = p0.add(stride);
        let p2 = p1.add(stride);
        let p3 = p2.add(stride);
        let p4 = p3.add(stride);
        let p5 = p4.add(stride);
        let p6 = p5.add(stride);
        let p7 = p6.add(stride);
        Self(p0, p1, p2, p3, p4, p5, p6, p7)
    }

    #[inline(always)]
    unsafe fn write(&self, i: usize, v: u64) {
        *self.0.add(i) = (v >> 56) as u8;
        *self.1.add(i) = (v >> 48) as u8;
        *self.2.add(i) = (v >> 40) as u8;
        *self.3.add(i) = (v >> 32) as u8;
        *self.4.add(i) = (v >> 24) as u8;
        *self.5.add(i) = (v >> 16) as u8;
        *self.6.add(i) = (v >> 8) as u8;
        *self.7.add(i) = v as u8;
    }

    #[inline(always)]
    unsafe fn transpose_from(&self, src: *const u8, count: usize) {
        for i in 0..count {
            let b = src.add(i * 8).cast::<[u8; 8]>().read();
            *self.0.add(i) = b[7];
            *self.1.add(i) = b[6];
            *self.2.add(i) = b[5];
            *self.3.add(i) = b[4];
            *self.4.add(i) = b[3];
            *self.5.add(i) = b[2];
            *self.6.add(i) = b[1];
            *self.7.add(i) = b[0];
        }
    }
}

struct ReadPlanes8(
    *const u8,
    *const u8,
    *const u8,
    *const u8,
    *const u8,
    *const u8,
    *const u8,
    *const u8,
);

impl ReadPlanes8 {
    #[inline(always)]
    unsafe fn new(base: *const u8, stride: usize, start: usize) -> Self {
        let p0 = base.add(start);
        let p1 = p0.add(stride);
        let p2 = p1.add(stride);
        let p3 = p2.add(stride);
        let p4 = p3.add(stride);
        let p5 = p4.add(stride);
        let p6 = p5.add(stride);
        let p7 = p6.add(stride);
        Self(p0, p1, p2, p3, p4, p5, p6, p7)
    }

    #[inline(always)]
    unsafe fn read(&self, j: usize) -> u64 {
        (u64::from(*self.0.add(j)) << 56)
            | (u64::from(*self.1.add(j)) << 48)
            | (u64::from(*self.2.add(j)) << 40)
            | (u64::from(*self.3.add(j)) << 32)
            | (u64::from(*self.4.add(j)) << 24)
            | (u64::from(*self.5.add(j)) << 16)
            | (u64::from(*self.6.add(j)) << 8)
            | u64::from(*self.7.add(j))
    }

    #[inline(always)]
    unsafe fn untranspose_to(&self, dst: *mut u8, n: usize) {
        for j in 0..n {
            dst.add(j * 8).cast::<[u8; 8]>().write([
                *self.7.add(j),
                *self.6.add(j),
                *self.5.add(j),
                *self.4.add(j),
                *self.3.add(j),
                *self.2.add(j),
                *self.1.add(j),
                *self.0.add(j),
            ]);
        }
    }
}

macro_rules! float_codec {
    ($name:ident, $word:ty, $signed:ty, $float:ty, $width:literal, $wplanes:ident, $rplanes:ident) => {
        struct $name;

        impl $name {
            const SIGN: $word = 1 << (<$word>::BITS - 1);

            #[inline(always)]
            fn map_sign(bits: $word) -> $word {
                let mask = (((bits as $signed) >> (<$word>::BITS - 1)) as $word) | Self::SIGN;
                bits ^ mask
            }

            #[inline(always)]
            fn unmap_sign(x: $word) -> $word {
                let mask = (!(((x as $signed) >> (<$word>::BITS - 1)) as $word)) | Self::SIGN;
                x ^ mask
            }

            #[inline(never)]
            unsafe fn split_mode<const MODE: u8>(src: *const u8, dst: *mut u8, count: usize) {
                let planes = $wplanes::new(dst, count);
                if MODE == 0 {
                    planes.transpose_from(src, count);
                    return;
                }
                if MODE == 1 {
                    let mut a: $word = 0;
                    for i in 0..count {
                        let bits = <$word>::from_le_bytes(
                            src.add(i * $width).cast::<[u8; $width]>().read(),
                        );
                        planes.write(i, bits ^ a);
                        a = bits;
                    }
                    return;
                }
                if MODE == 2 {
                    let mut a: $word = 0;
                    for i in 0..count {
                        let bits = <$word>::from_le_bytes(
                            src.add(i * $width).cast::<[u8; $width]>().read(),
                        );
                        let x = Self::map_sign(bits);
                        planes.write(i, x.wrapping_sub(a));
                        a = x;
                    }
                    return;
                }
                if MODE == 3 {
                    let mut a: $word = 0;
                    let mut b: $word = 0;
                    let warm = count.min(2);
                    for i in 0..warm {
                        let bits = <$word>::from_le_bytes(
                            src.add(i * $width).cast::<[u8; $width]>().read(),
                        );
                        let x = Self::map_sign(bits);
                        planes.write(i, x);
                        b = a;
                        a = x;
                    }
                    for i in warm..count {
                        let bits = <$word>::from_le_bytes(
                            src.add(i * $width).cast::<[u8; $width]>().read(),
                        );
                        let x = Self::map_sign(bits);
                        let pred = a.wrapping_mul(2).wrapping_sub(b);
                        planes.write(i, x.wrapping_sub(pred));
                        b = a;
                        a = x;
                    }
                    return;
                }
                if MODE == 4 {
                    let mut a: $word = 0;
                    let mut b: $word = 0;
                    let mut c: $word = 0;
                    let warm = count.min(3);
                    for i in 0..warm {
                        let bits = <$word>::from_le_bytes(
                            src.add(i * $width).cast::<[u8; $width]>().read(),
                        );
                        let x = Self::map_sign(bits);
                        planes.write(i, x);
                        c = b;
                        b = a;
                        a = x;
                    }
                    for i in warm..count {
                        let bits = <$word>::from_le_bytes(
                            src.add(i * $width).cast::<[u8; $width]>().read(),
                        );
                        let x = Self::map_sign(bits);
                        let pred = a.wrapping_sub(b).wrapping_mul(3).wrapping_add(c);
                        planes.write(i, x.wrapping_sub(pred));
                        c = b;
                        b = a;
                        a = x;
                    }
                    return;
                }
                // Mode 5: exact non-FMA IEEE-754 linear prediction. A lone
                // preceding value is used without arithmetic, preserving NaN.
                let mut a: $word = 0;
                let mut b: $word = 0;
                let warm = count.min(2);
                for i in 0..warm {
                    let bits = <$word>::from_le_bytes(
                        src.add(i * $width).cast::<[u8; $width]>().read(),
                    );
                    planes.write(i, bits ^ a);
                    b = a;
                    a = bits;
                }
                for i in warm..count {
                    let bits = <$word>::from_le_bytes(
                        src.add(i * $width).cast::<[u8; $width]>().read(),
                    );
                    let pred = (2.0 * <$float>::from_bits(a) - <$float>::from_bits(b)).to_bits();
                    planes.write(i, bits ^ pred);
                    b = a;
                    a = bits;
                }
            }

            #[inline(never)]
            unsafe fn restore_chunk<const MODE: u8>(
                src: *const u8,
                count: usize,
                start: usize,
                n: usize,
                state: &mut [$word; 3],
                dst: *mut u8,
            ) {
                let planes = $rplanes::new(src, count, start);
                if MODE == 0 {
                    planes.untranspose_to(dst, n);
                    return;
                }
                if MODE == 1 {
                    let mut a = state[0];
                    for j in 0..n {
                        let x = planes.read(j) ^ a;
                        a = x;
                        dst.add(j * $width)
                            .cast::<[u8; $width]>()
                            .write(x.to_le_bytes());
                    }
                    state[0] = a;
                    return;
                }
                if MODE == 2 {
                    let mut a = state[0];
                    for j in 0..n {
                        let x = planes.read(j).wrapping_add(a);
                        a = x;
                        let out = Self::unmap_sign(x);
                        dst.add(j * $width)
                            .cast::<[u8; $width]>()
                            .write(out.to_le_bytes());
                    }
                    state[0] = a;
                    return;
                }
                if MODE == 3 {
                    let [mut a, mut b, _] = *state;
                    let warm = 2usize.saturating_sub(start).min(n);
                    for j in 0..warm {
                        let x = planes.read(j);
                        b = a;
                        a = x;
                        let out = Self::unmap_sign(x);
                        dst.add(j * $width)
                            .cast::<[u8; $width]>()
                            .write(out.to_le_bytes());
                    }
                    for j in warm..n {
                        let pred = a.wrapping_mul(2).wrapping_sub(b);
                        let x = planes.read(j).wrapping_add(pred);
                        b = a;
                        a = x;
                        let out = Self::unmap_sign(x);
                        dst.add(j * $width)
                            .cast::<[u8; $width]>()
                            .write(out.to_le_bytes());
                    }
                    state[0] = a;
                    state[1] = b;
                    return;
                }
                if MODE == 4 {
                    let [mut a, mut b, mut c] = *state;
                    let warm = 3usize.saturating_sub(start).min(n);
                    for j in 0..warm {
                        let x = planes.read(j);
                        c = b;
                        b = a;
                        a = x;
                        let out = Self::unmap_sign(x);
                        dst.add(j * $width)
                            .cast::<[u8; $width]>()
                            .write(out.to_le_bytes());
                    }
                    for j in warm..n {
                        let pred = a.wrapping_sub(b).wrapping_mul(3).wrapping_add(c);
                        let x = planes.read(j).wrapping_add(pred);
                        c = b;
                        b = a;
                        a = x;
                        let out = Self::unmap_sign(x);
                        dst.add(j * $width)
                            .cast::<[u8; $width]>()
                            .write(out.to_le_bytes());
                    }
                    *state = [a, b, c];
                    return;
                }
                // Mode 5: exact non-FMA IEEE-754 linear prediction.
                let [mut a, mut b, _] = *state;
                let warm = 2usize.saturating_sub(start).min(n);
                for j in 0..warm {
                    let x = planes.read(j) ^ a;
                    b = a;
                    a = x;
                    dst.add(j * $width)
                        .cast::<[u8; $width]>()
                        .write(x.to_le_bytes());
                }
                for j in warm..n {
                    let pred = (2.0 * <$float>::from_bits(a) - <$float>::from_bits(b)).to_bits();
                    let x = planes.read(j) ^ pred;
                    b = a;
                    a = x;
                    dst.add(j * $width)
                        .cast::<[u8; $width]>()
                        .write(x.to_le_bytes());
                }
                state[0] = a;
                state[1] = b;
            }

            fn split(src: &[u8], mode: u8, dest: &mut Vec<u8>) {
                let count = src.len() / $width;
                let len = count * $width;
                dest.clear();
                if count != 0 {
                    dest.reserve(src.len());
                    let dst = dest.spare_capacity_mut()[..len].as_mut_ptr().cast::<u8>();
                    // SAFETY: src has at least len bytes and dst has capacity for len bytes.
                    unsafe {
                        match mode {
                            1 => Self::split_mode::<1>(src.as_ptr(), dst, count),
                            2 => Self::split_mode::<2>(src.as_ptr(), dst, count),
                            3 => Self::split_mode::<3>(src.as_ptr(), dst, count),
                            4 => Self::split_mode::<4>(src.as_ptr(), dst, count),
                            5 => Self::split_mode::<5>(src.as_ptr(), dst, count),
                            _ => Self::split_mode::<0>(src.as_ptr(), dst, count),
                        }
                        dest.set_len(len);
                    }
                }
                dest.extend_from_slice(&src[len..]);
            }

            #[cfg(test)]
            fn merge(src: &[u8], mode: u8, dest: &mut Vec<u8>) {
                Self::restore(src, mode, &mut Restored::buffer(dest)).unwrap();
            }

            fn restore(src: &[u8], mode: u8, output: &mut Restored) -> Option<()> {
                let count = src.len() / $width;
                let len = count * $width;
                let tail = &src[len..];
                output.reserve(src.len())?;
                if count != 0 {
                    let mut state = [0 as $word; 3];
                    let step = Restored::BLOCK / $width;
                    for start in (0..count).step_by(step) {
                        let n = (count - start).min(step);
                        let dest = &mut *output.bytes;
                        let old_len = dest.len();
                        let dst = dest.spare_capacity_mut()[..n * $width]
                            .as_mut_ptr()
                            .cast::<u8>();
                        // All n words are initialized. Keep the prediction
                        // state across flushes, including mode 5's two inputs.
                        unsafe {
                            match mode {
                                1 => Self::restore_chunk::<1>(
                                    src.as_ptr(),
                                    count,
                                    start,
                                    n,
                                    &mut state,
                                    dst,
                                ),
                                2 => Self::restore_chunk::<2>(
                                    src.as_ptr(),
                                    count,
                                    start,
                                    n,
                                    &mut state,
                                    dst,
                                ),
                                3 => Self::restore_chunk::<3>(
                                    src.as_ptr(),
                                    count,
                                    start,
                                    n,
                                    &mut state,
                                    dst,
                                ),
                                4 => Self::restore_chunk::<4>(
                                    src.as_ptr(),
                                    count,
                                    start,
                                    n,
                                    &mut state,
                                    dst,
                                ),
                                5 => Self::restore_chunk::<5>(
                                    src.as_ptr(),
                                    count,
                                    start,
                                    n,
                                    &mut state,
                                    dst,
                                ),
                                _ => Self::restore_chunk::<0>(
                                    src.as_ptr(),
                                    count,
                                    start,
                                    n,
                                    &mut state,
                                    dst,
                                ),
                            }
                            dest.set_len(old_len + n * $width);
                        }
                        output.flush()?;
                    }
                }
                output.append(tail)
            }
        }
    };
}
float_codec!(Float32, u32, i32, f32, 4, WritePlanes4, ReadPlanes4);
float_codec!(Float64, u64, i64, f64, 8, WritePlanes8, ReadPlanes8);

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

    #[test]
    fn float_split_matches_reference_hashes() {
        fn fnv64(bytes: &[u8]) -> u64 {
            let mut h = 0xcbf29ce484222325u64;
            for &b in bytes {
                h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
            }
            h
        }
        let input: Vec<u8> = (0..1027).map(|n| (n * 53 + n / 7) as u8).collect();
        let exp32 = [
            0xbbea6397530e79dbu64,
            0xa0a3b6a2afd9fd1e,
            0x7d21af7da291e80b,
            0x801f5d3c2183db77,
            0xd16dc703e3057132,
            0x1054cf064e42db80,
        ];
        let exp64 = [
            0x1318a0b4527fbdf1u64,
            0x63d9374542e73662,
            0x9a22702ace562486,
            0xf4651932b1a254b5,
            0xf426d22f2ccec0d7,
            0x50f1adedf9ef3724,
        ];
        let mut planes = Vec::new();
        for mode in 0..6u8 {
            Float32::split(&input, mode, &mut planes);
            assert_eq!(fnv64(&planes), exp32[mode as usize]);
            Float64::split(&input, mode, &mut planes);
            assert_eq!(fnv64(&planes), exp64[mode as usize]);
        }
    }
}
