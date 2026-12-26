//! PNG and uncompressed BMP share one reversible predictor. The archive
//! stores each channel separately, with red and blue relative to green.
//! Retain only the neighbouring rows needed for prediction.
use crate::*;
use alloc::{vec, vec::Vec};

#[derive(Clone, Copy)]
struct Image {
    width: usize,
    height: usize,
    channels: usize,
}

impl Image {
    fn new(w: u32, h: u32, channels: u8) -> Option<Self> {
        if w == 0 || h == 0 || !(1..=4).contains(&channels) {
            return None;
        }
        let width = w as usize;
        let height = h as usize;
        let channels = channels as usize;
        (width * channels + 4).checked_mul(height)?;
        Some(Self {
            width,
            height,
            channels,
        })
    }

    fn parse(meta: &[u8]) -> Option<Self> {
        Self::new(le(meta)?, le(meta.get(4..)?)?, *meta.get(8)?)
    }

    fn metadata(self) -> Vec<u8> {
        let mut meta = Vec::with_capacity(32);
        meta.extend_from_slice(&(self.width as u32).to_le_bytes());
        meta.extend_from_slice(&(self.height as u32).to_le_bytes());
        meta.push(self.channels as u8);
        meta
    }

    fn row(self) -> usize {
        self.width * self.channels
    }
    fn size(self) -> usize {
        self.row() * self.height
    }

    fn encode(self, rows: &[u8], stride: usize, prefix: usize) -> Vec<u8> {
        let total = self.size();
        let row_bytes = self.row();
        let plane_size = self.width * self.height;
        assert!(prefix + row_bytes <= stride && rows.len() >= stride * self.height);
        let mut planes = Vec::with_capacity(total);
        let dst_base = planes.spare_capacity_mut()[..total]
            .as_mut_ptr()
            .cast::<u8>();
        // Keep prev zeroed for y == 0 so encode_row reads up[0] == 0.
        let mut prev = vec![0; row_bytes];
        let mut curr = vec![0; row_bytes];
        for y in 0..self.height {
            let start = y * stride + prefix;
            let pixels = &rows[start..start + row_bytes];
            split_channels(pixels, &mut curr, self.width, self.channels);
            let y_off = y * self.width;
            for ch in 0..self.channels {
                let x = ch * self.width;
                let samples = &curr[x..x + self.width];
                let up = &prev[x..x + self.width];
                // SAFETY: each (ch, y) covers a disjoint [ch*plane_size + y*width .. +width)
                // slice inside planes's allocated capacity of total bytes.
                unsafe {
                    let out = dst_base.add(ch * plane_size + y_off);
                    encode_row_ptr(samples, up, y == 0, out);
                }
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        // SAFETY: every (ch, y) in 0..channels x 0..height initialized its width bytes.
        unsafe {
            planes.set_len(total);
        }
        planes
    }

    fn decode_uninit(
        self,
        planes: &[u8],
        rows: &mut [core::mem::MaybeUninit<u8>],
        stride: usize,
        prefix: usize,
        mut fill_row: impl FnMut(usize, &mut [core::mem::MaybeUninit<u8>]),
    ) {
        let row_bytes = self.row();
        let plane_size = self.width * self.height;
        assert!(
            planes.len() == self.size()
                && rows.len() == stride * self.height
                && prefix + row_bytes <= stride
        );
        // Decode each channel over its preceding row, retaining the
        // overwritten pixel as the upper left neighbour for the next one.
        let mut row = vec![0; row_bytes];
        for (y, dst) in rows.chunks_exact_mut(stride).enumerate() {
            let y_off = y * self.width;
            for (ch, channel) in row.chunks_exact_mut(self.width).enumerate() {
                let p_off = ch * plane_size + y_off;
                decode_row(&planes[p_off..p_off + self.width], y == 0, channel);
            }
            fill_row(y, dst);
            join_channels_uninit(
                &row,
                &mut dst[prefix..prefix + row_bytes],
                self.width,
                self.channels,
            );
        }
    }

    #[cfg(test)]
    fn decode(self, planes: &[u8], rows: &mut [u8], stride: usize, prefix: usize) {
        // SAFETY: decode_uninit only writes initialized u8 bytes into rows.
        let uninit = unsafe {
            core::slice::from_raw_parts_mut(
                rows.as_mut_ptr().cast::<core::mem::MaybeUninit<u8>>(),
                rows.len(),
            )
        };
        self.decode_uninit(planes, uninit, stride, prefix, |_, _| {});
    }
}

fn le(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}

fn be(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?))
}

#[inline]
fn median(a: u8, b: u8, c: u8) -> u8 {
    // a + b - clamp(c, min(a,b), max(a,b)) avoids per-pixel branches.
    a.wrapping_add(b)
        .wrapping_sub(c.max(a.min(b)).min(a.max(b)))
}

// Writes row.len() bytes into output[..row.len()].
// SAFETY: output must be valid for writes of row.len() bytes, and up.len() >= row.len() > 0.
unsafe fn encode_row_ptr(row: &[u8], up: &[u8], first: bool, output: *mut u8) {
    let w = row.len();
    debug_assert!(w > 0 && up.len() >= w);
    let row_ptr = row.as_ptr();
    let up_ptr = up.as_ptr();
    *output = (*row_ptr).wrapping_sub(*up_ptr);
    let mut x = 1usize;

    if first {
        #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
        {
            use core::arch::x86_64::*;
            while x + 32 <= w {
                let cur = _mm256_loadu_si256(row_ptr.add(x).cast());
                let left = _mm256_loadu_si256(row_ptr.add(x - 1).cast());
                _mm256_storeu_si256(output.add(x).cast(), _mm256_sub_epi8(cur, left));
                x += 32;
            }
            if x + 16 <= w {
                let cur = _mm_loadu_si128(row_ptr.add(x).cast());
                let left = _mm_loadu_si128(row_ptr.add(x - 1).cast());
                _mm_storeu_si128(output.add(x).cast(), _mm_sub_epi8(cur, left));
                x += 16;
            }
        }
        #[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
        {
            use core::arch::x86_64::*;
            while x + 16 <= w {
                let cur = _mm_loadu_si128(row_ptr.add(x).cast());
                let left = _mm_loadu_si128(row_ptr.add(x - 1).cast());
                _mm_storeu_si128(output.add(x).cast(), _mm_sub_epi8(cur, left));
                x += 16;
            }
        }
        while x < w {
            *output.add(x) = (*row_ptr.add(x)).wrapping_sub(*row_ptr.add(x - 1));
            x += 1;
        }
        return;
    }

    // For all (a, b, c) in u8^3, lo <= clamp(c, lo, hi) <= hi, so
    // (a + b - clamp(c, lo, hi)) lies in [lo, hi] and matches wrapping u8.
    #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
    {
        use core::arch::x86_64::*;
        while x + 32 <= w {
            let cur = _mm256_loadu_si256(row_ptr.add(x).cast());
            let va = _mm256_loadu_si256(row_ptr.add(x - 1).cast());
            let vb = _mm256_loadu_si256(up_ptr.add(x).cast());
            let vc = _mm256_loadu_si256(up_ptr.add(x - 1).cast());
            let lo = _mm256_min_epu8(va, vb);
            let hi = _mm256_max_epu8(va, vb);
            let m = _mm256_min_epu8(_mm256_max_epu8(vc, lo), hi);
            let pred = _mm256_sub_epi8(_mm256_add_epi8(va, vb), m);
            _mm256_storeu_si256(output.add(x).cast(), _mm256_sub_epi8(cur, pred));
            x += 32;
        }
        if x + 16 <= w {
            let cur = _mm_loadu_si128(row_ptr.add(x).cast());
            let va = _mm_loadu_si128(row_ptr.add(x - 1).cast());
            let vb = _mm_loadu_si128(up_ptr.add(x).cast());
            let vc = _mm_loadu_si128(up_ptr.add(x - 1).cast());
            let lo = _mm_min_epu8(va, vb);
            let hi = _mm_max_epu8(va, vb);
            let m = _mm_min_epu8(_mm_max_epu8(vc, lo), hi);
            let pred = _mm_sub_epi8(_mm_add_epi8(va, vb), m);
            _mm_storeu_si128(output.add(x).cast(), _mm_sub_epi8(cur, pred));
            x += 16;
        }
    }
    #[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
    {
        use core::arch::x86_64::*;
        while x + 16 <= w {
            let cur = _mm_loadu_si128(row_ptr.add(x).cast());
            let va = _mm_loadu_si128(row_ptr.add(x - 1).cast());
            let vb = _mm_loadu_si128(up_ptr.add(x).cast());
            let vc = _mm_loadu_si128(up_ptr.add(x - 1).cast());
            let lo = _mm_min_epu8(va, vb);
            let hi = _mm_max_epu8(va, vb);
            let m = _mm_min_epu8(_mm_max_epu8(vc, lo), hi);
            let pred = _mm_sub_epi8(_mm_add_epi8(va, vb), m);
            _mm_storeu_si128(output.add(x).cast(), _mm_sub_epi8(cur, pred));
            x += 16;
        }
    }
    while x < w {
        let pred = median(*row_ptr.add(x - 1), *up_ptr.add(x), *up_ptr.add(x - 1));
        *output.add(x) = (*row_ptr.add(x)).wrapping_sub(pred);
        x += 1;
    }
}

fn decode_row(residual: &[u8], first: bool, row: &mut [u8]) {
    if first {
        let mut left = 0u8;
        for (v, &delta) in row.iter_mut().zip(residual) {
            left = left.wrapping_add(delta);
            *v = left;
        }
    } else {
        let mut corner = row[0];
        let mut left = corner.wrapping_add(residual[0]);
        row[0] = left;
        for (up, &delta) in row[1..].iter_mut().zip(&residual[1..]) {
            left = median(left, *up, corner).wrapping_add(delta);
            corner = *up;
            *up = left;
        }
    }
}

fn split_channels(pixels: &[u8], row: &mut [u8], width: usize, count: usize) {
    if count == 1 {
        row[..width].copy_from_slice(&pixels[..width]);
        return;
    }
    let (first, rest) = row.split_at_mut(width);
    if count == 2 {
        let second = &mut rest[..width];
        for ((p, a), b) in pixels
            .as_chunks::<2>()
            .0
            .iter()
            .zip(first)
            .zip(second)
        {
            *a = p[0];
            *b = p[1];
        }
        return;
    }
    let (second, rest) = rest.split_at_mut(width);
    let (third, rest) = rest.split_at_mut(width);
    if count == 3 {
        for (((p, r), g_out), b) in pixels
            .as_chunks::<3>()
            .0
            .iter()
            .zip(first)
            .zip(second)
            .zip(third)
        {
            let g = p[1];
            *r = p[0].wrapping_sub(g);
            *g_out = g;
            *b = p[2].wrapping_sub(g);
        }
    } else {
        let alpha = &mut rest[..width];
        for ((((p, r), g_out), b), a) in pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(first)
            .zip(second)
            .zip(third)
            .zip(alpha)
        {
            let g = p[1];
            *r = p[0].wrapping_sub(g);
            *g_out = g;
            *b = p[2].wrapping_sub(g);
            *a = p[3];
        }
    }
}

fn join_channels_uninit(
    row: &[u8],
    pixels: &mut [core::mem::MaybeUninit<u8>],
    width: usize,
    count: usize,
) {
    assert!(row.len() >= width * count && pixels.len() >= width * count);
    let dst = pixels.as_mut_ptr().cast::<u8>();
    if count == 1 {
        unsafe {
            core::ptr::copy_nonoverlapping(row.as_ptr(), dst, width);
        }
        return;
    }
    let (first, rest) = row.split_at(width);
    let (second, rest) = rest.split_at(width);
    if count == 2 {
        for i in 0..width {
            unsafe {
                dst.add(i * 2)
                    .cast::<[u8; 2]>()
                    .write([first[i], second[i]]);
            }
        }
        return;
    }
    let (third, alpha) = rest.split_at(width);
    if count == 3 {
        for i in 0..width {
            let g = second[i];
            unsafe {
                dst.add(i * 3).cast::<[u8; 3]>().write([
                    first[i].wrapping_add(g),
                    g,
                    third[i].wrapping_add(g),
                ]);
            }
        }
    } else {
        for i in 0..width {
            let g = second[i];
            unsafe {
                dst.add(i * 4).cast::<[u8; 4]>().write([
                    first[i].wrapping_add(g),
                    g,
                    third[i].wrapping_add(g),
                    alpha[i],
                ]);
            }
        }
    }
}

fn encode_bmp(data: &[u8]) -> Option<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    if data.len() < 54 || !data.starts_with(b"BM") {
        return None;
    }
    let offset = le(&data[10..])? as usize;
    if le(&data[14..])? < 40 || !(54..data.len()).contains(&offset) {
        return None;
    }
    let w = le(&data[18..])?;
    let h = (le(&data[22..])? as i32).unsigned_abs();
    if w > i32::MAX as u32 || data[26..28] != [1, 0] || le(&data[30..])? != 0 {
        return None;
    }
    let channels = match u16::from_le_bytes([data[28], data[29]]) {
        24 => 3,
        32 => 4,
        _ => return None,
    };
    let image = Image::new(w, h, channels)?;
    let stride = (image.row() + 3) & !3;
    let (rows, tail) = data[offset..].split_at_checked(stride * image.height)?;
    let mut skeleton = Vec::with_capacity(data.len() - image.size());
    skeleton.extend_from_slice(&data[..offset]);
    if stride > image.row() {
        for row in rows.chunks_exact(stride) {
            skeleton.extend_from_slice(&row[image.row()..]);
        }
    }
    skeleton.extend_from_slice(tail);

    let mut meta = image.metadata();
    meta.extend_from_slice(&(offset as u32).to_le_bytes());
    meta.put_size(tail.len());
    Some((meta, skeleton, image.encode(rows, stride, 0)))
}

fn decode_bmp(meta: &[u8], skeleton: &[u8], planes: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let image = Image::parse(meta)?;
    if image.channels < 3 || image.size() != planes.len() {
        return None;
    }
    let offset = le(&meta[9..])? as usize;
    let tail_len = usize::try_from(Decoder::new(meta.get(13..)?).varint()?).ok()?;
    let stride = (image.row() + 3) & !3;
    let pad = stride - image.row();
    let (header, rest) = skeleton.split_at_checked(offset)?;
    let (padding, tail) = rest.split_at_checked(pad * image.height)?;
    if tail_len != tail.len() {
        return None;
    }

    let body_len = stride * image.height;
    let row_bytes = image.row();
    out.try_reserve_exact(skeleton.len().checked_add(planes.len())?)
        .ok()?;
    out.extend_from_slice(header);
    let start = out.len();
    image.decode_uninit(
        planes,
        &mut out.spare_capacity_mut()[..body_len],
        stride,
        0,
        |y, dst| {
            if pad != 0 {
                let bytes = &padding[y * pad..(y + 1) * pad];
                for (d, &b) in dst[row_bytes..stride].iter_mut().zip(bytes) {
                    d.write(b);
                }
            }
        },
    );
    // SAFETY: decode_uninit initialized pixels [0..row_bytes] and fill_row
    // initialized padding [row_bytes..stride] for every row in 0..image.height.
    unsafe {
        out.set_len(start + body_len);
    }
    out.extend_from_slice(tail);
    Some(())
}

pub(crate) unsafe fn tx_bmp_forward(data: *const u8, len: usize, out: *mut KramTxOut) -> bool {
    if len < 54 {
        return false;
    }
    let Some((meta, skeleton, planes)) = encode_bmp(core::slice::from_raw_parts(data, len)) else {
        return false;
    };
    *out = KramTxOut::new(TX_BMP_PIXELS);
    (*out).meta = meta;
    (*out).push(SCLASS_SKELETON, skeleton);
    (*out).push(SCLASS_PIXEL_RESIDUALS, planes);
    true
}

pub(crate) unsafe fn tx_bmp_inverse(
    meta: *const u8,
    len: usize,
    streams: *const KramBuf,
    count: usize,
    out: *mut KramBuf,
) -> bool {
    if count != 2 || len < 13 {
        return false;
    }
    let mut result = (*out).take_vec();
    let ok = decode_bmp(
        core::slice::from_raw_parts(meta, len),
        (*streams).bytes(),
        (*streams.add(1)).bytes(),
        &mut result,
    );
    *out = KramBuf::from_vec(result);
    ok.is_some()
}

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[inline]
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let x = i32::from(b) - i32::from(c);
    let y = i32::from(a) - i32::from(c);
    let (da, db, dc) = (x.abs(), y.abs(), (x + y).abs());
    if da <= db && da <= dc {
        a
    } else if db <= dc {
        b
    } else {
        c
    }
}

// Invert the row filters in place. To put the original filters back,
// walk backwards so both the left pixel and the row above are still intact.
fn unfilter(image: Image, scan: &mut [u8]) -> Option<Vec<u8>> {
    let row_bytes = image.row();
    let stride = row_bytes + 1;
    let bpp = image.channels;
    let mut filters = Vec::with_capacity(image.height);
    for y in 0..image.height {
        let (above, rest) = scan.split_at_mut(y * stride);
        let line = &mut rest[..stride];
        let filter = line[0];
        if filter > 4 {
            return None;
        }
        filters.push(filter);
        let row = &mut line[1..];
        match filter {
            0 => (),
            1 => {
                for x in bpp..row_bytes {
                    row[x] = row[x].wrapping_add(row[x - bpp]);
                }
            }
            2 => {
                if y > 0 {
                    let up = &above[above.len() - row_bytes..];
                    for (v, &b) in row.iter_mut().zip(up) {
                        *v = v.wrapping_add(b);
                    }
                }
            }
            3 => {
                if y == 0 {
                    for x in bpp..row_bytes {
                        row[x] = row[x].wrapping_add(row[x - bpp] >> 1);
                    }
                } else {
                    let up = &above[above.len() - row_bytes..];
                    for x in 0..bpp {
                        row[x] = row[x].wrapping_add(up[x] >> 1);
                    }
                    for x in bpp..row_bytes {
                        let left = row[x - bpp];
                        let u = up[x];
                        row[x] = row[x].wrapping_add((left & u) + ((left ^ u) >> 1));
                    }
                }
            }
            4 => {
                if y == 0 {
                    for x in bpp..row_bytes {
                        row[x] = row[x].wrapping_add(row[x - bpp]);
                    }
                } else {
                    let up = &above[above.len() - row_bytes..];
                    for x in 0..bpp {
                        row[x] = row[x].wrapping_add(up[x]);
                    }
                    for x in bpp..row_bytes {
                        row[x] = row[x].wrapping_add(paeth(row[x - bpp], up[x], up[x - bpp]));
                    }
                }
            }
            _ => unreachable!(),
        }
    }
    Some(filters)
}

fn refilter(image: Image, scan: &mut [u8], filters: &[u8]) {
    let row_bytes = image.row();
    let stride = row_bytes + 1;
    let bpp = image.channels;
    for (y, &filter) in filters.iter().enumerate().rev() {
        let (above, current) = scan.split_at_mut(y * stride);
        current[0] = filter;
        let row = &mut current[1..stride];
        match filter {
            1 => {
                for x in (bpp..row_bytes).rev() {
                    row[x] = row[x].wrapping_sub(row[x - bpp]);
                }
            }
            2 => {
                if y > 0 {
                    let up = &above[above.len() - row_bytes..];
                    for (v, &b) in row.iter_mut().zip(up) {
                        *v = v.wrapping_sub(b);
                    }
                }
            }
            3 => {
                if y == 0 {
                    for x in (bpp..row_bytes).rev() {
                        row[x] = row[x].wrapping_sub(row[x - bpp] >> 1);
                    }
                } else {
                    let up = &above[above.len() - row_bytes..];
                    for x in (bpp..row_bytes).rev() {
                        let left = row[x - bpp];
                        let u = up[x];
                        row[x] = row[x].wrapping_sub((left & u) + ((left ^ u) >> 1));
                    }
                    for x in 0..bpp {
                        row[x] = row[x].wrapping_sub(up[x] >> 1);
                    }
                }
            }
            4 => {
                if y == 0 {
                    for x in (bpp..row_bytes).rev() {
                        row[x] = row[x].wrapping_sub(row[x - bpp]);
                    }
                } else {
                    let up = &above[above.len() - row_bytes..];
                    for x in (bpp..row_bytes).rev() {
                        row[x] = row[x].wrapping_sub(paeth(row[x - bpp], up[x], up[x - bpp]));
                    }
                    for x in 0..bpp {
                        row[x] = row[x].wrapping_sub(up[x]);
                    }
                }
            }
            _ => (),
        }
    }
}

fn encode_png(data: &[u8], room: &mut Allowance) -> Option<(Vec<u8>, [Vec<u8>; 4])> {
    if !data.starts_with(SIGNATURE) {
        return None;
    }
    let mut skeleton = SIGNATURE.to_vec();
    let mut chunks = Vec::new();
    let mut header = None;
    let mut count = 0;
    let mut input = &data[8..];
    // Most small PNGs keep the stream in one chunk. Borrow that chunk
    // until a second one actually needs concatenation.
    let mut first = None;
    let mut combined = Vec::new();
    while !input.is_empty() {
        let length = be(input)? as usize;
        let (chunk, tail) = input.split_at_checked(length + 12)?;
        input = tail;
        let tag = &chunk[4..8];
        let body = &chunk[8..8 + length];
        if tag == b"IHDR" && length == 13 {
            header = Some(body);
        }
        if tag == b"IDAT" {
            chunks.push(1);
            chunks.put_size(length);
            if let Some(old) = first {
                if combined.is_empty() {
                    combined.extend_from_slice(old);
                }
                combined.extend_from_slice(body);
            } else {
                first = Some(body);
            }
            skeleton.extend_from_slice(&chunk[8 + length..]);
        } else {
            chunks.push(0);
            chunks.put_size(chunk.len());
            skeleton.extend_from_slice(chunk);
        }
        count += 1;
    }
    let header = header?;
    if header[8] != 8 || header[12] != 0 {
        return None;
    }
    let channels = match header[9] {
        0 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    let image = Image::new(be(header)?, be(&header[4..])?, channels)?;
    let expected = (image.row() + 1) * image.height;
    if image.width > 65535 || image.height > 65535 || expected > tx_deflate::MAX_PLAIN {
        return None;
    }
    let idat = if combined.is_empty() {
        first?
    } else {
        &combined
    };
    if idat.len() < 8 {
        return None;
    }
    let mut meta = image.metadata();
    meta.extend_from_slice(&idat[..2]);
    meta.extend_from_slice(&idat[idat.len() - 4..]);
    meta.put_size(count);
    meta.extend_from_slice(&chunks);
    drop(chunks);
    let (mut scan, recipe) = unwrap_stream(&idat[2..idat.len() - 4])?;
    drop(combined);
    if scan.len() != expected || !room.take(expected) {
        return None;
    }
    let filters = unfilter(image, &mut scan)?;
    let planes = image.encode(&scan, image.row() + 1, 1);
    Some((meta, [skeleton, recipe.to_vec(), filters, planes]))
}

fn decode_png(
    meta: &[u8],
    [skel, recipe, filters, planes]: [&[u8]; 4],
    out: &mut Vec<u8>,
) -> Option<()> {
    let image = Image::parse(meta)?;
    if filters.len() != image.height || image.size() != planes.len() || skel.len() < 8 {
        return None;
    }
    let mut chunks = Decoder::new(meta.get(15..)?);
    let count = chunks.varint()?;
    let stride = image.row() + 1;
    let total = stride * image.height;
    let mut scan = Vec::new();
    scan.try_reserve_exact(total).ok()?;
    image.decode_uninit(
        planes,
        &mut scan.spare_capacity_mut()[..total],
        stride,
        1,
        |y, dst| {
            dst[0].write(filters[y]);
        },
    );
    // SAFETY: decode_uninit initialized [1..stride] and fill_row wrote dst[0]
    // for every row in 0..image.height.
    unsafe {
        scan.set_len(total);
    }
    refilter(image, &mut scan, filters);
    let mut idat = Vec::with_capacity(scan.len() / 2 + 64);
    idat.extend_from_slice(&meta[9..11]);
    recreate_stream(&scan, recipe, &mut idat)?;
    drop(scan);
    idat.extend_from_slice(&meta[11..15]);
    let mut payload = Decoder::new(&idat);
    let mut skeleton = Decoder::new(skel);
    out.extend_from_slice(skeleton.read(8)?);
    for _ in 0..count {
        let is_idat = chunks.byte()? != 0;
        let n = usize::try_from(chunks.varint()?).ok()?;
        if is_idat {
            let bytes = payload.read(n)?;
            let crc = skeleton.read(4)?;
            out.extend_from_slice(&(n as u32).to_be_bytes());
            out.extend_from_slice(b"IDAT");
            out.extend_from_slice(bytes);
            out.extend_from_slice(crc);
        } else {
            out.extend_from_slice(skeleton.read(n)?);
        }
    }
    (chunks.remaining() == 0 && skeleton.remaining() == 0 && payload.remaining() == 0).then_some(())
}

pub(crate) unsafe fn tx_png_forward(
    data: *const u8,
    len: usize,
    room: &mut Allowance,
    out: *mut KramTxOut,
) -> bool {
    if len < 33 {
        return false;
    }
    let Some((meta, streams)) = encode_png(core::slice::from_raw_parts(data, len), room) else {
        return false;
    };
    *out = KramTxOut::new(TX_PNG_PIXELS);
    (*out).meta = meta;
    let classes = [
        SCLASS_SKELETON,
        SCLASS_PREFLATE_CORR,
        SCLASS_COLUMN_SMALL_IDS,
        SCLASS_PIXEL_RESIDUALS,
    ];
    for (class, bytes) in classes.into_iter().zip(streams) {
        (*out).push(class, bytes);
    }
    true
}

pub(crate) unsafe fn tx_png_inverse(
    meta: *const u8,
    len: usize,
    streams: *const KramBuf,
    count: usize,
    out: *mut KramBuf,
) -> bool {
    if count != 4 || len < 16 {
        return false;
    }
    let inputs = core::array::from_fn(|i| (*streams.add(i)).bytes());
    let mut result = (*out).take_vec();
    let ok = decode_png(core::slice::from_raw_parts(meta, len), inputs, &mut result);
    *out = KramBuf::from_vec(result);
    ok.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_filters_and_pixel_prediction() {
        for width in [1, 2, 15, 16, 17, 31, 32, 33, 63, 64, 65, 257] {
            for channels in 1..=4 {
                let image = Image::new(width, 13, channels).unwrap();
                let stride = image.row() + 1;
                let mut scan = vec![0; stride * image.height];
                for (y, line) in scan.chunks_mut(stride).enumerate() {
                    line[0] = (y % 5) as u8;
                    for (i, x) in line[1..].iter_mut().enumerate() {
                        *x = ((i + y * 61) * (y * 37 + 1)) as u8;
                    }
                }
                let raw = scan.clone();
                let filters = unfilter(image, &mut scan).unwrap();
                let planes = image.encode(&scan, stride, 1);
                scan.fill(0);
                image.decode(&planes, &mut scan, stride, 1);
                refilter(image, &mut scan, &filters);
                assert_eq!(scan, raw);
            }
        }
    }

    #[test]
    fn bmp_retains_header_orientation_padding_and_tail() {
        for height in [-2i32, 1, 3] {
            for channels in [3, 4] {
                for width in 1u32..=36 {
                    let stride = (width as usize * channels + 3) & !3;
                    let size = 60 + stride * height.unsigned_abs() as usize + 9;
                    let mut bytes = vec![0; size];
                    bytes[..2].copy_from_slice(b"BM");
                    bytes[10] = 60;
                    bytes[14] = 40;
                    bytes[18..22].copy_from_slice(&width.to_le_bytes());
                    bytes[22..26].copy_from_slice(&height.to_le_bytes());
                    bytes[26] = 1;
                    bytes[28] = (channels * 8) as u8;
                    for (i, x) in bytes[54..].iter_mut().enumerate() {
                        *x = (i * 153) as u8;
                    }
                    let (meta, skeleton, planes) = encode_bmp(&bytes).unwrap();
                    let mut restored = Vec::new();
                    decode_bmp(&meta, &skeleton, &planes, &mut restored).unwrap();
                    assert_eq!(restored, bytes);
                    assert!(decode_bmp(&meta, &skeleton[1..], &planes, &mut Vec::new()).is_none());
                }
            }
        }
    }

    #[test]
    fn simd_encode_row_and_filters_match_reference() {
        fn fnv64(mut h: u64, bytes: &[u8]) -> u64 {
            for &b in bytes {
                h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
            }
            h
        }

        // Verify SIMD encode_row_ptr matches scalar median across boundary widths
        // and extreme u8 wraparound combinations (e.g., 200+200-0, 255+255-0).
        let vals = [0u8, 1, 2, 63, 127, 128, 200, 250, 254, 255];
        for width in [1, 2, 15, 16, 17, 18, 31, 32, 33, 34, 48, 49, 64, 65, 97] {
            let row: Vec<u8> = (0..width)
                .map(|i| vals[(i * 7 + width) % vals.len()])
                .collect();
            let up: Vec<u8> = (0..width)
                .map(|i| vals[(i * 3 + 5 + width) % vals.len()])
                .collect();
            for first in [true, false] {
                let mut got = vec![0u8; width];
                let mut expected = vec![0u8; width];
                unsafe {
                    encode_row_ptr(&row, &up, first, got.as_mut_ptr());
                }
                expected[0] = row[0].wrapping_sub(up[0]);
                for x in 1..width {
                    expected[x] = if first {
                        row[x].wrapping_sub(row[x - 1])
                    } else {
                        row[x].wrapping_sub(median(row[x - 1], up[x], up[x - 1]))
                    };
                }
                assert_eq!(got, expected);
            }
        }

        // Verify exact byte-for-byte match against KRAM 1.3.0 reference hash.
        let mut h = 0xcbf29ce484222325u64;
        for width in [1u32, 2, 15, 16, 17, 65] {
            for channels in 1..=4u8 {
                let image = Image::new(width, 13, channels).unwrap();
                let stride = image.row() + 1;
                let mut scan = vec![0u8; stride * image.height];
                for (y, line) in scan.chunks_exact_mut(stride).enumerate() {
                    line[0] = (y % 5) as u8;
                    for (i, x) in line[1..].iter_mut().enumerate() {
                        *x = ((i + y * 61) * (y * 37 + 1)) as u8;
                    }
                }
                let filters = unfilter(image, &mut scan).unwrap();
                let planes = image.encode(&scan, stride, 1);
                h = fnv64(h, &filters);
                h = fnv64(h, &scan);
                h = fnv64(h, &planes);
            }
        }
        assert_eq!(h, 0xb8cfcc948803dc97);
    }
}
