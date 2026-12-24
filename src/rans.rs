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

// Each packed encode table entry holds:
//   bits 0..12:  start (0..4095)
//   bits 12..18: rshift = 31 + ceil(log2(f)) (31..43)
//   bits 19..32: frequency f (1..4096), so (entry & 0xfff8_0000) == (f << 19)
//   bits 32..64: exact reciprocal factor = ceil(2^rshift / f)

#[inline(always)]
fn varint_len(n: usize) -> usize {
    ((usize::BITS - (n | 1).leading_zeros()) as usize).div_ceil(7)
}

#[inline(always)]
fn put_varint_slice(dst: &mut [u8], mut at: usize, mut n: usize) -> usize {
    while n >= 128 {
        dst[at] = (n as u8 & 127) | 128;
        at += 1;
        n >>= 7;
    }
    dst[at] = n as u8;
    at + 1
}

fn count_o0(input: &[u8], model: &mut [u64; ALPHABET]) {
    let n = input.len();
    if n < 512 {
        for &b in input {
            model[b as usize] += 1;
        }
        return;
    }
    let mut b0 = [0u32; ALPHABET];
    let mut b1 = [0u32; ALPHABET];
    let mut b2 = [0u32; ALPHABET];
    let mut b3 = [0u32; ALPHABET];
    let end = n & !3;
    let mut p = input.as_ptr();
    unsafe {
        let stop = p.add(end);
        while p < stop {
            b0[*p as usize] += 1;
            b1[*p.add(1) as usize] += 1;
            b2[*p.add(2) as usize] += 1;
            b3[*p.add(3) as usize] += 1;
            p = p.add(4);
        }
    }
    for &b in &input[end..] {
        b0[b as usize] += 1;
    }
    for k in 0..ALPHABET {
        model[k] = b0[k] as u64 + b1[k] as u64 + b2[k] as u64 + b3[k] as u64;
    }
}

fn prepare_core(model: &mut [u64; ALPHABET], freq: &mut [u16; ALPHABET]) -> (u16, u64) {
    let mut total = 0u64;
    let mut most = 0usize;
    let mut most_count = model[0];
    let mut used = 0u16;
    for (i, &c) in model.iter().enumerate() {
        total += c;
        if c > most_count {
            most = i;
            most_count = c;
        }
        used += (c > 0) as u16;
    }
    // Preserve the file format's tie break, the earliest largest symbol.
    let mut sum = 0u32;
    for i in 0..ALPHABET {
        let c = model[i];
        if c > 0 {
            let scaled = (c * SCALE as u64 / total).max(1) as u16;
            freq[i] = scaled;
            sum += scaled as u32;
        } else {
            freq[i] = 0;
        }
    }
    if sum < SCALE {
        freq[most] += (SCALE - sum) as u16;
    }
    while sum > SCALE {
        let mut best = 0usize;
        let mut best_f = freq[0];
        for i in 1..ALPHABET {
            let fi = freq[i];
            if fi > best_f {
                best = i;
                best_f = fi;
            }
        }
        freq[best] -= 1;
        sum -= 1;
    }

    let mut start = 0u64;
    let mut bits = 0u64;
    for i in 0..ALPHABET {
        let f = freq[i] as u32;
        if f == 0 {
            continue;
        }
        bits += model[i] * (12 - f.ilog2()) as u64;
        // x is below 2^31. Rounding 2^(31+ceil(log2 f))/f up introduces
        // less than 1/f of quotient error, so the integer quotient is exact.
        let shift = u32::BITS - (f - 1).leading_zeros();
        let rshift = (31 + shift) as u64;
        let factor = (1u64 << rshift).div_ceil(f as u64);
        model[i] = (factor << 32) | ((f as u64) << 19) | (rshift << 12) | start;
        start += f as u64;
    }
    (used, bits)
}

fn prepare_slice(model: &mut [u64; ALPHABET], dst: &mut [u8], at: usize) -> (usize, u64) {
    let mut freq = [0u16; ALPHABET];
    let (used, bits) = prepare_core(model, &mut freq);
    dst[at..at + 2].copy_from_slice(&used.to_le_bytes());
    let mut p = at + 2;
    for (i, &f) in freq.iter().enumerate() {
        if f != 0 {
            dst[p] = i as u8;
            p = put_varint_slice(dst, p + 1, f as usize);
        }
    }
    (p, bits)
}

#[inline(always)]
unsafe fn put_rev_fast(mut x: u32, sym: u64, ptr: *mut u8, wp: &mut usize) -> u32 {
    let limit = (sym & 0xfff8_0000) as u32;
    if x >= limit {
        *wp -= 1;
        *ptr.add(*wp) = x as u8;
        x >>= 8;
        if x >= limit {
            *wp -= 1;
            *ptr.add(*wp) = x as u8;
            x >>= 8;
        }
    }
    let q = ((x as u64 * (sym >> 32)) >> ((sym >> 12) & 63)) as u32;
    let f = limit >> 19;
    x + q * (SCALE - f) + (sym as u32 & MASK)
}

// Write renormalized bytes backwards from the end of reserved tail space,
// producing forward decoder order without per-byte push or reverse().
// Reserves 26 bytes ahead of the payload (16 for states, up to 10 for varint).
struct RevBuf<'a> {
    out: &'a mut Vec<u8>,
    hdr_end: usize,
    min_wp: usize,
    end: usize,
    wp: usize,
}

impl<'a> RevBuf<'a> {
    fn new(out: &'a mut Vec<u8>, estimate: usize) -> Self {
        Self::with_cap(out, estimate.saturating_add(64))
    }

    fn with_cap(out: &'a mut Vec<u8>, payload_cap: usize) -> Self {
        let hdr_end = out.len();
        let min_wp = hdr_end + 26;
        let cap = payload_cap.max(8);
        let span = 26 + cap;
        out.reserve_exact(span);
        let end = hdr_end + span;
        Self {
            out,
            hdr_end,
            min_wp,
            end,
            wp: end,
        }
    }

    #[inline(always)]
    fn as_mut_ptr(&mut self) -> *mut u8 {
        self.out.as_mut_ptr()
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self, wp: usize) -> (*mut u8, usize) {
        let written = self.end - wp;
        let extra = written.max(4096);
        // Move the written tail down into the initialized range so Vec::reserve
        // preserves it if reallocating, then shift it back to the new end.
        unsafe {
            let p = self.out.as_mut_ptr();
            core::ptr::copy(p.add(wp), p.add(self.hdr_end), written);
            self.out.set_len(self.hdr_end + written);
        }
        let new_span = 26 + written + extra;
        self.out.reserve(26 + extra);
        let new_end = self.hdr_end + new_span;
        let new_wp = new_end - written;
        unsafe {
            let p = self.out.as_mut_ptr();
            core::ptr::copy(p.add(self.hdr_end), p.add(new_wp), written);
            self.out.set_len(self.hdr_end);
        }
        self.end = new_end;
        self.wp = new_wp;
        (self.out.as_mut_ptr(), new_wp)
    }

    fn finish(self, wp: usize, s0: u32, s1: u32, s2: u32, s3: u32) {
        let payload_len = self.end - wp;
        let vlen = varint_len(payload_len);
        let dest_off = self.hdr_end + 16 + vlen;
        debug_assert!(wp >= dest_off);
        unsafe {
            let p = self.out.as_mut_ptr();
            wr_u32le(p.add(self.hdr_end), s0);
            wr_u32le(p.add(self.hdr_end + 4), s1);
            wr_u32le(p.add(self.hdr_end + 8), s2);
            wr_u32le(p.add(self.hdr_end + 12), s3);
            let mut n = payload_len;
            let mut vp = self.hdr_end + 16;
            while n >= 128 {
                *p.add(vp) = (n as u8 & 127) | 128;
                vp += 1;
                n >>= 7;
            }
            *p.add(vp) = n as u8;
            debug_assert_eq!(vp + 1, dest_off);
            core::ptr::copy(p.add(wp), p.add(dest_off), payload_len);
            self.out.set_len(dest_off + payload_len);
        }
    }
}

#[inline(always)]
fn encode_o0_payload(input: &[u8], model: &[u64; ALPHABET], mut buf: RevBuf<'_>) {
    let n = input.len();
    let src = input.as_ptr();
    let mut ptr = buf.as_mut_ptr();
    let min_wp = buf.min_wp;
    let mut wp = buf.wp;
    let (mut s0, mut s1, mut s2, mut s3) = (FIRST, FIRST, FIRST, FIRST);

    let rem = n & 3;
    unsafe {
        if rem == 3 {
            s2 = put_rev_fast(s2, model[*src.add(n - 1) as usize], ptr, &mut wp);
            s1 = put_rev_fast(s1, model[*src.add(n - 2) as usize], ptr, &mut wp);
            s0 = put_rev_fast(s0, model[*src.add(n - 3) as usize], ptr, &mut wp);
        } else if rem == 2 {
            s1 = put_rev_fast(s1, model[*src.add(n - 1) as usize], ptr, &mut wp);
            s0 = put_rev_fast(s0, model[*src.add(n - 2) as usize], ptr, &mut wp);
        } else if rem == 1 {
            s0 = put_rev_fast(s0, model[*src.add(n - 1) as usize], ptr, &mut wp);
        }
    }

    let mut i = n - rem;
    while i > 0 {
        while i > 0 && wp >= min_wp + 8 {
            i -= 4;
            unsafe {
                s3 = put_rev_fast(s3, model[*src.add(i + 3) as usize], ptr, &mut wp);
                s2 = put_rev_fast(s2, model[*src.add(i + 2) as usize], ptr, &mut wp);
                s1 = put_rev_fast(s1, model[*src.add(i + 1) as usize], ptr, &mut wp);
                s0 = put_rev_fast(s0, model[*src.add(i) as usize], ptr, &mut wp);
            }
        }
        if i > 0 {
            (ptr, wp) = buf.grow(wp);
        }
    }
    buf.finish(wp, s0, s1, s2, s3);
}

#[inline(always)]
fn encode_o1_payload(input: &[u8], table: &[u64], index: &[u16; ALPHABET], mut buf: RevBuf<'_>) {
    let n = input.len();
    let stride = n >> 2;
    let off1 = stride;
    let off2 = stride * 2;
    let off3 = stride * 3;
    let off4 = stride * 4;
    let src = input.as_ptr();
    let ts = table.as_ptr();
    let idx = index.as_ptr();
    let mut ptr = buf.as_mut_ptr();
    let min_wp = buf.min_wp;
    let mut wp = buf.wp;
    let (mut s0, mut s1, mut s2, mut s3) = (FIRST, FIRST, FIRST, FIRST);

    let mut at = n;
    while at > off4 {
        at -= 1;
        unsafe {
            let prev = *src.add(at - 1) as usize;
            let curr = *src.add(at) as usize;
            s3 = put_rev_fast(s3, *ts.add(*idx.add(prev) as usize + curr), ptr, &mut wp);
        }
    }

    let (mut c0, mut c1, mut c2, mut c3) = unsafe {
        (
            *src.add(stride - 1) as usize,
            *src.add(off2 - 1) as usize,
            *src.add(off3 - 1) as usize,
            *src.add(off4 - 1) as usize,
        )
    };
    let mut i = stride - 1;
    while i > 0 {
        while i > 0 && wp >= min_wp + 8 {
            i -= 1;
            unsafe {
                let p3 = *src.add(off3 + i) as usize;
                let p2 = *src.add(off2 + i) as usize;
                let p1 = *src.add(off1 + i) as usize;
                let p0 = *src.add(i) as usize;
                s3 = put_rev_fast(s3, *ts.add(*idx.add(p3) as usize + c3), ptr, &mut wp);
                s2 = put_rev_fast(s2, *ts.add(*idx.add(p2) as usize + c2), ptr, &mut wp);
                s1 = put_rev_fast(s1, *ts.add(*idx.add(p1) as usize + c1), ptr, &mut wp);
                s0 = put_rev_fast(s0, *ts.add(*idx.add(p0) as usize + c0), ptr, &mut wp);
                c3 = p3;
                c2 = p2;
                c1 = p1;
                c0 = p0;
            }
        }
        if i > 0 {
            (ptr, wp) = buf.grow(wp);
        }
    }
    if wp < min_wp + 8 {
        (ptr, wp) = buf.grow(wp);
    }
    unsafe {
        let p3 = *src.add(off3 - 1) as usize;
        let p2 = *src.add(off2 - 1) as usize;
        let p1 = *src.add(off1 - 1) as usize;
        s3 = put_rev_fast(s3, *ts.add(*idx.add(p3) as usize + c3), ptr, &mut wp);
        s2 = put_rev_fast(s2, *ts.add(*idx.add(p2) as usize + c2), ptr, &mut wp);
        s1 = put_rev_fast(s1, *ts.add(*idx.add(p1) as usize + c1), ptr, &mut wp);
        s0 = put_rev_fast(s0, *ts.add(*idx.add(0) as usize + c0), ptr, &mut wp);
    }
    buf.finish(wp, s0, s1, s2, s3);
}

pub(crate) fn order_zero(input: &[u8], out: &mut Vec<u8>, limit: usize) -> bool {
    if input.len() > u32::MAX as usize {
        return false;
    }
    if input.is_empty() {
        out.push(0);
        return true;
    }
    let mut model = [0u64; ALPHABET];
    count_o0(input, &mut model);
    if limit > 0 && input.len() >= 262_144 {
        // The empirical entropy is a lower bound up to rANS rounding.
        let mut bits = 0.0;
        for &count in &model {
            if count != 0 {
                let count = count as f64;
                bits += count * unsafe { log2(input.len() as f64 / count) };
            }
        }
        if bits >= limit as f64 * 8.0 + input.len() as f64 / 512.0 {
            return false;
        }
    }
    let mut hdr_buf = [0u8; 576];
    let hp = put_varint_slice(&mut hdr_buf, 0, input.len());
    let (hdr_len, bits) = prepare_slice(&mut model, &mut hdr_buf, hp);
    let payload_cap = (bits.div_ceil(8) as usize).saturating_add(64);
    out.reserve_exact(hdr_len + 26 + payload_cap);
    out.extend_from_slice(&hdr_buf[..hdr_len]);
    let buf = RevBuf::with_cap(out, payload_cap);
    encode_o0_payload(input, &model, buf);
    true
}

fn build_o1_models(input: &[u8], index: &mut [u16; ALPHABET], map: &mut [u8; 32]) -> Option<(usize, Vec<u64>)> {
    let n = input.len();
    let src = input.as_ptr();
    let mut present = [0u8; ALPHABET];
    present[0] = 1;
    let pm = n - 1;
    let mut i = 0usize;
    while i + 4 <= pm {
        unsafe {
            present[*src.add(i) as usize] = 1;
            present[*src.add(i + 1) as usize] = 1;
            present[*src.add(i + 2) as usize] = 1;
            present[*src.add(i + 3) as usize] = 1;
        }
        i += 4;
    }
    while i < pm {
        unsafe {
            present[*src.add(i) as usize] = 1;
        }
        i += 1;
    }

    let mut count = 0usize;
    for (c, &active) in present.iter().enumerate() {
        if active != 0 {
            index[c] = (count as u16) << 8;
            map[c >> 3] |= 1 << (c & 7);
            count += 1;
        }
    }

    let mut table = Vec::new();
    table.try_reserve_exact(count << 8).ok()?;
    table.resize(count << 8, 0u64);
    let ts = table.as_mut_ptr();
    let mut prev = 0usize;
    let mut j = 0usize;
    while j + 4 <= n {
        unsafe {
            let b0 = *src.add(j) as usize;
            let b1 = *src.add(j + 1) as usize;
            let b2 = *src.add(j + 2) as usize;
            let b3 = *src.add(j + 3) as usize;
            *ts.add(index[prev] as usize + b0) += 1;
            *ts.add(index[b0] as usize + b1) += 1;
            *ts.add(index[b1] as usize + b2) += 1;
            *ts.add(index[b2] as usize + b3) += 1;
            prev = b3;
        }
        j += 4;
    }
    while j < n {
        unsafe {
            let b = *src.add(j) as usize;
            *ts.add(index[prev] as usize + b) += 1;
            prev = b;
        }
        j += 1;
    }
    Some((count, table))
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
    let mut index = [0u16; ALPHABET];
    let mut map = [0u8; 32];
    let Some((count, mut table)) = build_o1_models(input, &mut index, &mut map) else {
        return false;
    };
    out.reserve(count * 16 + 48);
    out.push(1);
    out.put_size(input.len());
    out.extend_from_slice(&map);
    let mut hdr_buf = [0u8; 576];
    let mut bits = 0u64;
    for c in 0..count {
        let hist = unsafe { &mut *table.as_mut_ptr().add(c << 8).cast::<[u64; ALPHABET]>() };
        let (len, ctx_bits) = prepare_slice(hist, &mut hdr_buf, 0);
        out.extend_from_slice(&hdr_buf[..len]);
        bits += ctx_bits;
    }
    let stride = input.len() / 4;
    out.extend_from_slice(&[
        0,
        input[stride - 1],
        input[2 * stride - 1],
        input[3 * stride - 1],
    ]);
    let buf = RevBuf::new(out, bits.div_ceil(8) as usize);
    encode_o1_payload(input, &table, &index, buf);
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
    let count = input.word()? as usize;
    if count > ALPHABET {
        return None;
    }
    let mut table = [0u16; ALPHABET];
    let mut remaining = SCALE;
    for _ in 0..count {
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
    let bytes = input.read(16)?;
    let p = bytes.as_ptr();
    Some(unsafe {
        [
            rd_u32le(p),
            rd_u32le(p.add(4)),
            rd_u32le(p.add(8)),
            rd_u32le(p.add(12)),
        ]
    })
}

fn decode_zero(mut input: Decoder, output: &mut [MaybeUninit<u8>]) -> Option<()> {
    if output.is_empty() {
        return Some(());
    }
    let freqs = frequencies(&mut input)?;
    let [mut s0, mut s1, mut s2, mut s3] = states(&mut input)?;
    let bytes = input.field()?;
    // One table lookup yields the symbol, the offset in its range, and
    // the frequency minus one (so the full range fits in twelve bits).
    let mut table = [0u32; SCALE as usize];
    let mut start = 0usize;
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

    let n = output.len();
    let n4 = n & !3;
    let out_ptr = output.as_mut_ptr().cast::<u8>();
    let payload_ptr = bytes.as_ptr();
    let plen = bytes.len();
    let mut bp = 0usize;
    let mut i = 0usize;
    while i < n4 {
        let e0 = table[(s0 & MASK) as usize];
        let e1 = table[(s1 & MASK) as usize];
        let e2 = table[(s2 & MASK) as usize];
        let e3 = table[(s3 & MASK) as usize];
        let w = (e0 & 255) | ((e1 & 255) << 8) | ((e2 & 255) << 16) | ((e3 & 255) << 24);
        unsafe {
            wr_u32le(out_ptr.add(i), w);
        }
        s0 = ((e0 >> 20) + 1) * (s0 >> 12) + ((e0 >> 8) & MASK);
        s1 = ((e1 >> 20) + 1) * (s1 >> 12) + ((e1 >> 8) & MASK);
        s2 = ((e2 >> 20) + 1) * (s2 >> 12) + ((e2 >> 8) & MASK);
        s3 = ((e3 >> 20) + 1) * (s3 >> 12) + ((e3 >> 8) & MASK);
        while s0 < FIRST && bp < plen {
            s0 = (s0 << 8) | unsafe { *payload_ptr.add(bp) } as u32;
            bp += 1;
        }
        while s1 < FIRST && bp < plen {
            s1 = (s1 << 8) | unsafe { *payload_ptr.add(bp) } as u32;
            bp += 1;
        }
        while s2 < FIRST && bp < plen {
            s2 = (s2 << 8) | unsafe { *payload_ptr.add(bp) } as u32;
            bp += 1;
        }
        while s3 < FIRST && bp < plen {
            s3 = (s3 << 8) | unsafe { *payload_ptr.add(bp) } as u32;
            bp += 1;
        }
        i += 4;
    }
    if i < n {
        unsafe {
            *out_ptr.add(i) = table[(s0 & MASK) as usize] as u8;
            if i + 1 < n {
                *out_ptr.add(i + 1) = table[(s1 & MASK) as usize] as u8;
                if i + 2 < n {
                    *out_ptr.add(i + 2) = table[(s2 & MASK) as usize] as u8;
                }
            }
        }
    }
    Some(())
}

fn decode_one(mut input: Decoder, output: &mut [MaybeUninit<u8>]) -> Option<()> {
    let bitmap = input.read(32)?;
    let mut idx = [u16::MAX; ALPHABET];
    let mut count = 0usize;
    for (c, slot) in idx.iter_mut().enumerate() {
        if bitmap[c >> 3] & (1 << (c & 7)) != 0 {
            *slot = count as u16;
            count += 1;
        }
    }

    // Power-of-two SoA layout: 4096-byte symbol slices and 256-entry packed
    // range tables ((freq << 16) | start) per active context.
    let mut symbols = Vec::<u8>::new();
    symbols.try_reserve_exact(count << 12).ok()?;
    let mut ranges = Vec::<u32>::new();
    ranges.try_reserve_exact(count << 8).ok()?;
    ranges.resize(count << 8, 0u32);
    {
        let sym_uninit = &mut symbols.spare_capacity_mut()[..count << 12];
        for c in 0..count {
            let freqs = frequencies(&mut input)?;
            let sym_off = c << 12;
            let rng_off = c << 8;
            let mut start = 0usize;
            for (sym, f) in freqs.into_iter().enumerate() {
                if f == 0 {
                    continue;
                }
                ranges[rng_off + sym] = ((f as u32) << 16) | start as u32;
                let end = start + f as usize;
                sym_uninit[sym_off + start..sym_off + end].fill(MaybeUninit::new(sym as u8));
                start = end;
            }
            debug_assert_eq!(start, SCALE as usize);
        }
    }
    unsafe {
        symbols.set_len(count << 12);
    }

    let prev = input.read(4)?;
    let (mut p0, mut p1, mut p2, mut p3) = (
        prev[0] as usize,
        prev[1] as usize,
        prev[2] as usize,
        prev[3] as usize,
    );
    let [mut s0, mut s1, mut s2, mut s3] = states(&mut input)?;
    let bytes = input.field()?;
    let payload_ptr = bytes.as_ptr();
    let plen = bytes.len();
    let mut bp = 0usize;

    let stride = output.len() / 4;
    let off1 = stride;
    let off2 = stride * 2;
    let off3 = stride * 3;
    let out_ptr = output.as_mut_ptr().cast::<u8>();
    let sym_ptr = symbols.as_ptr();
    let rng_ptr = ranges.as_ptr();

    for i in 0..stride {
        let c0 = idx[p0] as usize;
        let c1 = idx[p1] as usize;
        let c2 = idx[p2] as usize;
        let c3 = idx[p3] as usize;
        // Present contexts store 0..count (< 256); absent contexts store u16::MAX.
        if (c0 | c1 | c2 | c3) >= ALPHABET {
            return None;
        }
        debug_assert!(c0 < count && c1 < count && c2 < count && c3 < count);
        let sl0 = s0 & MASK;
        let sl1 = s1 & MASK;
        let sl2 = s2 & MASK;
        let sl3 = s3 & MASK;
        let (sym0, sym1, sym2, sym3, r0, r1, r2, r3) = unsafe {
            let sym0 = *sym_ptr.add((c0 << 12) + sl0 as usize) as usize;
            let sym1 = *sym_ptr.add((c1 << 12) + sl1 as usize) as usize;
            let sym2 = *sym_ptr.add((c2 << 12) + sl2 as usize) as usize;
            let sym3 = *sym_ptr.add((c3 << 12) + sl3 as usize) as usize;
            let r0 = *rng_ptr.add((c0 << 8) + sym0);
            let r1 = *rng_ptr.add((c1 << 8) + sym1);
            let r2 = *rng_ptr.add((c2 << 8) + sym2);
            let r3 = *rng_ptr.add((c3 << 8) + sym3);
            *out_ptr.add(i) = sym0 as u8;
            *out_ptr.add(off1 + i) = sym1 as u8;
            *out_ptr.add(off2 + i) = sym2 as u8;
            *out_ptr.add(off3 + i) = sym3 as u8;
            (sym0, sym1, sym2, sym3, r0, r1, r2, r3)
        };
        p0 = sym0;
        p1 = sym1;
        p2 = sym2;
        p3 = sym3;
        s0 = (s0 >> 12) * (r0 >> 16) + (sl0 - (r0 & 0xffff));
        s1 = (s1 >> 12) * (r1 >> 16) + (sl1 - (r1 & 0xffff));
        s2 = (s2 >> 12) * (r2 >> 16) + (sl2 - (r2 & 0xffff));
        s3 = (s3 >> 12) * (r3 >> 16) + (sl3 - (r3 & 0xffff));
        while s0 < FIRST && bp < plen {
            s0 = (s0 << 8) | unsafe { *payload_ptr.add(bp) } as u32;
            bp += 1;
        }
        while s1 < FIRST && bp < plen {
            s1 = (s1 << 8) | unsafe { *payload_ptr.add(bp) } as u32;
            bp += 1;
        }
        while s2 < FIRST && bp < plen {
            s2 = (s2 << 8) | unsafe { *payload_ptr.add(bp) } as u32;
            bp += 1;
        }
        while s3 < FIRST && bp < plen {
            s3 = (s3 << 8) | unsafe { *payload_ptr.add(bp) } as u32;
            bp += 1;
        }
    }
    for i in stride * 4..output.len() {
        let c3 = idx[p3] as usize;
        if c3 >= ALPHABET {
            return None;
        }
        debug_assert!(c3 < count);
        let sl3 = s3 & MASK;
        let (sym3, r3) = unsafe {
            let sym3 = *sym_ptr.add((c3 << 12) + sl3 as usize) as usize;
            let r3 = *rng_ptr.add((c3 << 8) + sym3);
            *out_ptr.add(i) = sym3 as u8;
            (sym3, r3)
        };
        p3 = sym3;
        s3 = (s3 >> 12) * (r3 >> 16) + (sl3 - (r3 & 0xffff));
        while s3 < FIRST && bp < plen {
            s3 = (s3 << 8) | unsafe { *payload_ptr.add(bp) } as u32;
            bp += 1;
        }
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
    let mut buckets: Vec<u8> = Vec::new();
    if buckets.try_reserve_exact(values.len()).is_err() {
        return false;
    }
    let mut extra_bits = 0usize;
    let bptr = buckets.as_mut_ptr();
    for (i, &value) in values.iter().enumerate() {
        let z = zigzag_enc(value);
        let bucket = if z < 16 {
            z as u8
        } else {
            let width = 62 - z.leading_zeros();
            extra_bits += width as usize;
            16 + (width as u8 - 3) * 2 + ((z >> width) as u8 & 1)
        };
        unsafe {
            *bptr.add(i) = bucket;
        }
    }
    unsafe {
        buckets.set_len(values.len());
    }

    let mut compressed = Vec::new();
    let ok = order_one(&buckets, &mut compressed);
    drop(buckets);
    if !ok {
        return false;
    }

    // Write the bitstream directly into pre-sized destination capacity.
    let extra_bytes = extra_bits.div_ceil(8);
    let hdr_extra = varint_len(compressed.len()) + varint_len(extra_bytes);
    dst.reserve(hdr_extra + compressed.len() + extra_bytes);
    dst.put_size(compressed.len());
    dst.put_size(extra_bytes);
    dst.extend_from_slice(&compressed);
    drop(compressed);
    if extra_bits == 0 {
        return true;
    }
    let start = dst.len();
    let base = unsafe { dst.as_mut_ptr().add(start) };
    let mut p = base;
    let mut acc = 0u64;
    let mut used = 0u32;
    for &value in values {
        let z = zigzag_enc(value);
        if z < 16 {
            continue;
        }
        let width = 62 - z.leading_zeros();
        let extra = z & ((1u64 << width) - 1);
        acc |= extra << used;
        if used + width >= 64 {
            unsafe {
                p.cast::<u64>().write_unaligned(acc.to_le());
                p = p.add(8);
            }
            acc = extra >> (64 - used);
        }
        used = (used + width) & 63;
    }
    let rem = (used as usize).div_ceil(8);
    let tail = acc.to_le_bytes();
    unsafe {
        core::ptr::copy_nonoverlapping(tail.as_ptr(), p, rem);
        debug_assert_eq!(p.add(rem).offset_from(base) as usize, extra_bytes);
        dst.set_len(start + extra_bytes);
    }
    true
}

#[cold]
fn read_tail_le(slice: &[u8]) -> u64 {
    let mut word = 0u64;
    for (j, &byte) in slice.iter().enumerate() {
        word |= (byte as u64) << (j * 8);
    }
    word
}

fn read_integers(src: &[u8], output: &mut [MaybeUninit<i64>]) -> Option<()> {
    let mut input = Decoder::new(src);
    let buckets_len = usize::try_from(input.varint()?).ok()?;
    let extras_len = usize::try_from(input.varint()?).ok()?;
    let encoded = input.read(buckets_len)?;
    let extra = input.read(extras_len)?;
    let buckets = decode_symbols(encoded, true, output.len())?;

    let extra_ptr = extra.as_ptr();
    let extra_len = extra.len();
    let mut ep = 0usize;
    let mut acc = 0u64;
    let mut available = 0u32;
    for (dest, bucket) in output.iter_mut().zip(buckets) {
        let z = if bucket < 16 {
            bucket as u64
        } else {
            if bucket > 135 {
                return None;
            }
            let width = 3 + ((bucket as u32 - 16) >> 1);
            let mut bits = acc;
            if width > available {
                let need = width - available;
                if extra_len - ep >= 8 {
                    let word = unsafe { rd_u64le(extra_ptr.add(ep)) };
                    ep += 8;
                    bits |= word << available;
                    acc = word >> need;
                    available = 64 - need;
                } else {
                    let take = extra_len - ep;
                    if take * 8 < need as usize {
                        return None;
                    }
                    let word = read_tail_le(&extra[ep..]);
                    ep = extra_len;
                    bits |= word << available;
                    acc = word >> need;
                    available = take as u32 * 8 - need;
                }
            } else {
                acc >>= width;
                available -= width;
            }
            ((2 + (bucket as u64 & 1)) << width) | (bits & ((1u64 << width) - 1))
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

    // Simple scalar reference encoder matching the original forward-push +
    // reverse wire format, used to verify bit-for-bit identity of tuned loops.
    fn ref_prepare(counts: &[u32; ALPHABET], out: &mut Vec<u8>) -> [(u16, u16); ALPHABET] {
        let mut total = 0u64;
        let mut most = 0usize;
        let mut used = 0u16;
        for (i, &c) in counts.iter().enumerate() {
            total += c as u64;
            if c > counts[most] {
                most = i;
            }
            used += (c > 0) as u16;
        }
        let mut freq = [0u16; ALPHABET];
        let mut sum = 0u32;
        for i in 0..ALPHABET {
            if counts[i] > 0 {
                let f = (counts[i] as u64 * SCALE as u64 / total).max(1) as u16;
                freq[i] = f;
                sum += f as u32;
            }
        }
        if sum < SCALE {
            freq[most] += (SCALE - sum) as u16;
        }
        while sum > SCALE {
            let mut best = 0usize;
            for i in 0..ALPHABET {
                if freq[i] > freq[best] {
                    best = i;
                }
            }
            freq[best] -= 1;
            sum -= 1;
        }
        let mut table = [(0u16, 0u16); ALPHABET];
        let mut start = 0u16;
        out.extend_from_slice(&used.to_le_bytes());
        for i in 0..ALPHABET {
            let f = freq[i];
            if f == 0 {
                continue;
            }
            out.push(i as u8);
            out.put_size(f as usize);
            table[i] = (f, start);
            start += f;
        }
        table
    }

    fn ref_put(state: &mut u32, freq: u16, start: u16, payload: &mut Vec<u8>) {
        let mut x = *state;
        let f = u32::from(freq);
        let limit = f << 19;
        while x >= limit {
            payload.push(x as u8);
            x >>= 8;
        }
        *state = (x / f) * SCALE + (x % f) + u32::from(start);
    }

    fn ref_finish(out: &mut Vec<u8>, states: [u32; 4], mut payload: Vec<u8>) {
        for s in states {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out.put_size(payload.len());
        payload.reverse();
        out.extend_from_slice(&payload);
    }

    fn ref_order_zero(input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        if input.is_empty() {
            out.push(0);
            return out;
        }
        let mut counts = [0u32; ALPHABET];
        for &b in input {
            counts[b as usize] += 1;
        }
        out.put_size(input.len());
        let table = ref_prepare(&counts, &mut out);
        let mut states = [FIRST; 4];
        let mut payload = Vec::new();
        for (i, &b) in input.iter().enumerate().rev() {
            let (f, start) = table[b as usize];
            ref_put(&mut states[i & 3], f, start, &mut payload);
        }
        ref_finish(&mut out, states, payload);
        out
    }

    fn ref_order_one(input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        if input.len() < 64 {
            out.push(0);
            out.extend_from_slice(&ref_order_zero(input));
            return out;
        }
        let mut present = [false; ALPHABET];
        present[0] = true;
        for &b in &input[..input.len() - 1] {
            present[b as usize] = true;
        }
        let mut index = [0usize; ALPHABET];
        let mut map = [0u8; 32];
        let mut count = 0usize;
        for (c, &active) in present.iter().enumerate() {
            if active {
                index[c] = count;
                map[c / 8] |= 1 << (c & 7);
                count += 1;
            }
        }
        let mut counts = alloc::vec![[0u32; ALPHABET]; count];
        let mut prev = 0usize;
        for &b in input {
            counts[index[prev]][b as usize] += 1;
            prev = b as usize;
        }
        out.push(1);
        out.put_size(input.len());
        out.extend_from_slice(&map);
        let mut tables = Vec::with_capacity(count);
        for c in &counts {
            tables.push(ref_prepare(c, &mut out));
        }
        let stride = input.len() / 4;
        out.extend_from_slice(&[
            0,
            input[stride - 1],
            input[2 * stride - 1],
            input[3 * stride - 1],
        ]);
        let mut states = [FIRST; 4];
        let mut payload = Vec::new();
        let get = |at: usize| {
            let p = if at == 0 { 0 } else { input[at - 1] as usize };
            tables[index[p]][input[at] as usize]
        };
        for at in (4 * stride..input.len()).rev() {
            let (f, start) = get(at);
            ref_put(&mut states[3], f, start, &mut payload);
        }
        for i in (0..stride).rev() {
            for k in (0..4).rev() {
                let (f, start) = get(i + k * stride);
                ref_put(&mut states[k], f, start, &mut payload);
            }
        }
        ref_finish(&mut out, states, payload);
        out
    }

    fn xorshift_bytes(seed: u64, n: usize) -> Vec<u8> {
        let mut s = seed;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            out.push((s >> 24) as u8);
        }
        out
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
    fn edge_lengths_and_scalar_identity() {
        let lengths = [
            0usize, 1, 2, 3, 4, 5, 7, 15, 16, 17, 63, 64, 65, 66, 67, 511, 512, 513, 1024, 4096,
        ];
        for n in lengths {
            let varied: Vec<u8> = (0..n)
                .map(|i| ((i * 31) ^ (i >> 3) ^ (i * i)).wrapping_add(5) as u8)
                .collect();
            let single = alloc::vec![0xABu8; n];
            let noisy = xorshift_bytes(0x9E37_79B9_7F4A_7C15 ^ (n as u64 + 1), n);

            for sample in [&varied, &single, &noisy] {
                let expected_o0 = ref_order_zero(sample);
                let mut got_o0 = Vec::new();
                assert!(order_zero(sample, &mut got_o0, 0));
                assert_eq!(got_o0, expected_o0);
                assert_eq!(decode_symbols(&got_o0, false, n).unwrap(), *sample);

                let expected_o1 = ref_order_one(sample);
                let mut got_o1 = Vec::new();
                assert!(order_one(sample, &mut got_o1));
                assert_eq!(got_o1, expected_o1);
                assert_eq!(decode_symbols(&got_o1, true, n).unwrap(), *sample);

                // Verify appending onto an existing buffer preserves the prefix.
                let mut prefixed_o0 = alloc::vec![0xDEu8, 0xAD];
                assert!(order_zero(sample, &mut prefixed_o0, 0));
                assert_eq!(&prefixed_o0[..2], &[0xDE, 0xAD]);
                assert_eq!(&prefixed_o0[2..], &expected_o0[..]);

                let mut prefixed_o1 = alloc::vec![0xBEu8, 0xEF];
                assert!(order_one(sample, &mut prefixed_o1));
                assert_eq!(&prefixed_o1[..2], &[0xBE, 0xEF]);
                assert_eq!(&prefixed_o1[2..], &expected_o1[..]);
            }
        }
    }

    #[test]
    fn rev_buf_grow_matches_normal_encoding() {
        for n in [4096usize, 16385] {
            let noisy = xorshift_bytes(0x1234_5678_9ABC_DEF0 ^ n as u64, n);

            // Force RevBuf::grow repeatedly on Order-0 with an 8-byte initial payload cap.
            let mut normal_o0 = Vec::new();
            assert!(order_zero(&noisy, &mut normal_o0, 0));

            let mut model = [0u64; ALPHABET];
            count_o0(&noisy, &mut model);
            let mut hdr_buf = [0u8; 576];
            let hp = put_varint_slice(&mut hdr_buf, 0, noisy.len());
            let (hdr_len, _) = prepare_slice(&mut model, &mut hdr_buf, hp);
            let mut grown_o0 = alloc::vec![0x5Au8, 0xA5];
            grown_o0.extend_from_slice(&hdr_buf[..hdr_len]);
            let buf_o0 = RevBuf::with_cap(&mut grown_o0, 8);
            encode_o0_payload(&noisy, &model, buf_o0);
            assert_eq!(&grown_o0[..2], &[0x5A, 0xA5]);
            assert_eq!(&grown_o0[2..], &normal_o0[..]);
            assert_eq!(decode_symbols(&grown_o0[2..], false, n).unwrap(), noisy);

            // Force RevBuf::grow repeatedly on Order-1 with an 8-byte initial payload cap.
            let mut normal_o1 = Vec::new();
            assert!(order_one(&noisy, &mut normal_o1));

            let mut index = [0u16; ALPHABET];
            let mut map = [0u8; 32];
            let (count, mut table) = build_o1_models(&noisy, &mut index, &mut map).unwrap();
            let mut grown_o1 = alloc::vec![0x3Cu8, 0xC3];
            grown_o1.push(1);
            grown_o1.put_size(noisy.len());
            grown_o1.extend_from_slice(&map);
            let mut ctx_hdr = [0u8; 576];
            for c in 0..count {
                let hist = unsafe { &mut *table.as_mut_ptr().add(c << 8).cast::<[u64; ALPHABET]>() };
                let (len, _) = prepare_slice(hist, &mut ctx_hdr, 0);
                grown_o1.extend_from_slice(&ctx_hdr[..len]);
            }
            let stride = noisy.len() / 4;
            grown_o1.extend_from_slice(&[
                0,
                noisy[stride - 1],
                noisy[2 * stride - 1],
                noisy[3 * stride - 1],
            ]);
            let buf_o1 = RevBuf::with_cap(&mut grown_o1, 8);
            encode_o1_payload(&noisy, &table, &index, buf_o1);
            assert_eq!(&grown_o1[..2], &[0x3C, 0xC3]);
            assert_eq!(&grown_o1[2..], &normal_o1[..]);
            assert_eq!(decode_symbols(&grown_o1[2..], true, n).unwrap(), noisy);
        }
    }

    #[test]
    fn entropy_limit_cutoff_and_hist_banks() {
        for n in [0usize, 1, 3, 4, 511, 512, 513, 515, 516, 1027, 4096] {
            let sample = xorshift_bytes(0xCAFE_BABE_DEAD_BEEFu64 ^ (n as u64 + 7), n);
            let mut got = [0u64; ALPHABET];
            count_o0(&sample, &mut got);
            let mut expected = [0u64; ALPHABET];
            for &b in &sample {
                expected[b as usize] += 1;
            }
            assert_eq!(got, expected);
        }

        let noisy = xorshift_bytes(0xF00D_FACE_1234_5678, 262_144);
        let mut rejected = Vec::new();
        assert!(!order_zero(&noisy, &mut rejected, 262_144 - 1024));
        assert!(rejected.is_empty());

        let mut accepted = Vec::new();
        assert!(order_zero(&noisy, &mut accepted, 0));
        assert_eq!(decode_symbols(&accepted, false, noisy.len()).unwrap(), noisy);

        let skewed: Vec<u8> = (0..262_144usize).map(|i| (i & 3) as u8).collect();
        let mut compressed = Vec::new();
        assert!(order_zero(&skewed, &mut compressed, 200_000));
        assert_eq!(
            decode_symbols(&compressed, false, skewed.len()).unwrap(),
            skewed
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
            &[0, 0][..],
            &[1, 1],
            &[1, 0, 1, 0],
            &[2, 0, 1, 2, 1, 1],
            &[1, 0, 1, 0x80, 0x21],
            &[1, 0, 1, 7],
        ] {
            assert!(frequencies(&mut Decoder::new(header)).is_none());
        }

        // Absent initial previous context in an Order-1 stream must fail cleanly.
        let mut bad_o1 = Vec::new();
        bad_o1.push(1);
        bad_o1.put_size(4);
        let mut map = [0u8; 32];
        map[0] = 1; // Only context 0 is present.
        bad_o1.extend_from_slice(&map);
        bad_o1.extend_from_slice(&1u16.to_le_bytes());
        bad_o1.push(0);
        bad_o1.put_size(SCALE as usize);
        bad_o1.extend_from_slice(&[0, 5, 0, 0]); // Context 5 is absent.
        for _ in 0..4 {
            bad_o1.extend_from_slice(&FIRST.to_le_bytes());
        }
        bad_o1.push(0);
        assert!(decode_symbols(&bad_o1, true, 4).is_none());
    }

    #[test]
    fn integer_column_edge_cases() {
        // Empty column.
        let mut empty_enc = Vec::new();
        assert!(encode_integers(&[], &mut empty_enc));
        assert_eq!(decode_integers(&empty_enc, 0).unwrap(), Vec::<i64>::new());

        // Extrema, literals, split-byte boundaries, and exact 64-bit extra-bit multiples.
        let extrema = [
            0i64,
            -1,
            7,
            -8,
            8,
            -9,
            273,
            i64::MAX,
            i64::MIN,
            718_638,
            -3351,
        ];
        let mut enc = alloc::vec![0x77u8];
        assert!(encode_integers(&extrema, &mut enc));
        assert_eq!(enc[0], 0x77);
        assert_eq!(decode_integers(&enc[1..], extrema.len()).unwrap(), extrema);

        // Exact multiple of 64 extra bits (64 values with width 3 -> 192 bits, 0 tail bytes).
        let exact_words = alloc::vec![8i64; 64];
        let mut enc_words = Vec::new();
        assert!(encode_integers(&exact_words, &mut enc_words));
        assert_eq!(decode_integers(&enc_words, 64).unwrap(), exact_words);

        // Single i64::MIN (62 extra bits -> 8-byte partial tail).
        let one_min = [i64::MIN];
        let mut enc_min = Vec::new();
        assert!(encode_integers(&one_min, &mut enc_min));
        assert_eq!(decode_integers(&enc_min, 1).unwrap(), one_min);

        // Truncated extra payload with a valid varint header (needs 8 bytes, given 7).
        let mut bucket_stream = Vec::new();
        assert!(order_one(&[135u8], &mut bucket_stream));
        let mut short_extra = Vec::new();
        short_extra.put_size(bucket_stream.len());
        short_extra.put_size(7);
        short_extra.extend_from_slice(&bucket_stream);
        short_extra.extend_from_slice(&[0u8; 7]);
        assert!(decode_integers(&short_extra, 1).is_none());

        // Out-of-range bucket (> 135) must be rejected.
        let mut bad_bucket = Vec::new();
        assert!(order_one(&[136u8], &mut bad_bucket));
        let mut bad_col = Vec::new();
        bad_col.put_size(bad_bucket.len());
        bad_col.put_size(16);
        bad_col.extend_from_slice(&bad_bucket);
        bad_col.extend_from_slice(&[0u8; 16]);
        assert!(decode_integers(&bad_col, 1).is_none());
    }
}
