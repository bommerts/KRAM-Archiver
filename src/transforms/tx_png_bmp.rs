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
        let mut planes = vec![0; self.size()];
        let mut prev = vec![0; self.row()];
        let mut curr = vec![0; self.row()];
        for (y, row) in rows.chunks_exact(stride).enumerate() {
            let pixels = &row[prefix..prefix + self.row()];
            split_channels(pixels, &mut curr, self.channels);
            for (ch, plane) in planes
                .chunks_exact_mut(self.width * self.height)
                .enumerate()
            {
                let x = ch * self.width;
                let offset = y * self.width;
                let samples = &curr[x..x + self.width];
                let up = &prev[x..x + self.width];
                let output = &mut plane[offset..offset + self.width];
                encode_row(samples, up, y == 0, output);
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        planes
    }

    fn decode(self, planes: &[u8], rows: &mut [u8], stride: usize, prefix: usize) {
        // Decode each channel over its preceding row, retaining the
        // overwritten pixel as the upper left neighbour for the next one.
        let mut row = vec![0; self.row()];
        for (y, dst) in rows.chunks_exact_mut(stride).enumerate() {
            for (channel, plane) in row
                .chunks_exact_mut(self.width)
                .zip(planes.chunks_exact(self.width * self.height))
            {
                let residual = &plane[y * self.width..(y + 1) * self.width];
                decode_row(residual, y == 0, channel);
            }
            join_channels(&row, &mut dst[prefix..prefix + self.row()], self.channels);
        }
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

fn encode_row(row: &[u8], up: &[u8], first: bool, output: &mut [u8]) {
    output[0] = row[0].wrapping_sub(up[0]);
    if first {
        for ((dst, &v), &left) in output[1..].iter_mut().zip(&row[1..]).zip(row) {
            *dst = v.wrapping_sub(left);
        }
    } else {
        for ((dst, pair), above) in output[1..]
            .iter_mut()
            .zip(row.windows(2))
            .zip(up.windows(2))
        {
            *dst = pair[1].wrapping_sub(median(pair[0], above[1], above[0]));
        }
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

fn split_channels(pixels: &[u8], row: &mut [u8], count: usize) {
    if count == 1 {
        row.copy_from_slice(pixels);
        return;
    }
    let width = pixels.len() / count;
    for (ch, plane) in row.chunks_exact_mut(width).enumerate() {
        let minus_green = count >= 3 && matches!(ch, 0 | 2);
        for (p, pixel) in plane.iter_mut().zip(pixels.chunks_exact(count)) {
            *p = if minus_green {
                pixel[ch].wrapping_sub(pixel[1])
            } else {
                pixel[ch]
            };
        }
    }
}

fn join_channels(row: &[u8], pixels: &mut [u8], count: usize) {
    if count == 1 {
        pixels.copy_from_slice(row);
        return;
    }
    let width = pixels.len() / count;
    let (first, rest) = row.split_at(width);
    let (second, rest) = rest.split_at(width);
    if count == 2 {
        for ((p, &a), &b) in pixels
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(first)
            .zip(second)
        {
            *p = [a, b];
        }
        return;
    }
    let (third, alpha) = rest.split_at(width);
    if count == 3 {
        for (((p, &a), &g), &b) in pixels
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(first)
            .zip(second)
            .zip(third)
        {
            *p = [a.wrapping_add(g), g, b.wrapping_add(g)];
        }
    } else {
        for ((((p, &a), &g), &b), &c) in pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(first)
            .zip(second)
            .zip(third)
            .zip(alpha)
        {
            *p = [a.wrapping_add(g), g, b.wrapping_add(g), c];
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

    out.try_reserve_exact(skeleton.len().checked_add(planes.len())?)
        .ok()?;
    out.extend_from_slice(header);
    let start = out.len();
    out.resize(start + stride * image.height, 0);
    let rows = &mut out[start..];
    image.decode(planes, rows, stride, 0);
    if pad != 0 {
        for (row, bytes) in rows.chunks_exact_mut(stride).zip(padding.chunks_exact(pad)) {
            row[image.row()..].copy_from_slice(bytes);
        }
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
    let x = i16::from(b) - i16::from(c);
    let y = i16::from(a) - i16::from(c);
    let (da, db, dc) = (x.abs(), y.abs(), (x + y).abs());
    if da <= db && da <= dc {
        a
    } else if db <= dc {
        b
    } else {
        c
    }
}

#[inline]
fn predict(filter: u8, left: u8, up: u8, corner: u8) -> u8 {
    match filter {
        1 => left,
        2 => up,
        3 => (left & up) + ((left ^ up) >> 1),
        4 => paeth(left, up, corner),
        _ => 0,
    }
}

// Invert the row filters in place. To put the original filters back,
// walk backwards so both the left pixel and the row above are still intact.
fn unfilter(image: Image, scan: &mut [u8]) -> Option<Vec<u8>> {
    let stride = image.row() + 1;
    let bpp = image.channels;
    let mut filters = Vec::with_capacity(image.height);
    let empty = vec![0; image.row()];
    let mut up: &[u8] = &empty;
    for line in scan.chunks_exact_mut(stride) {
        let filter = line[0];
        if filter > 4 {
            return None;
        }
        filters.push(filter);
        let row = &mut line[1..];
        match filter {
            0 => (),
            1 => {
                for x in bpp..row.len() {
                    row[x] = row[x].wrapping_add(row[x - bpp]);
                }
            }
            2 => {
                for (v, &b) in row.iter_mut().zip(up) {
                    *v = v.wrapping_add(b);
                }
            }
            _ => {
                for x in 0..bpp {
                    row[x] = row[x].wrapping_add(predict(filter, 0, up[x], 0));
                }
                for x in bpp..row.len() {
                    row[x] = row[x].wrapping_add(predict(filter, row[x - bpp], up[x], up[x - bpp]));
                }
            }
        }
        up = row;
    }
    Some(filters)
}

fn refilter(image: Image, scan: &mut [u8], filters: &[u8]) {
    let stride = image.row() + 1;
    let bpp = image.channels;
    let empty = vec![0; image.row()];
    for (y, &filter) in filters.iter().enumerate().rev() {
        let (above, current) = scan.split_at_mut(y * stride);
        let up = if y == 0 {
            &empty[..]
        } else {
            &above[above.len() - image.row()..]
        };
        current[0] = filter;
        let row = &mut current[1..stride];
        match filter {
            1 => {
                for x in (bpp..row.len()).rev() {
                    row[x] = row[x].wrapping_sub(row[x - bpp]);
                }
            }
            2 => {
                for (v, &b) in row.iter_mut().zip(up) {
                    *v = v.wrapping_sub(b);
                }
            }
            3 | 4 => {
                for x in (bpp..row.len()).rev() {
                    row[x] = row[x].wrapping_sub(predict(filter, row[x - bpp], up[x], up[x - bpp]));
                }
                for x in 0..bpp {
                    row[x] = row[x].wrapping_sub(predict(filter, 0, up[x], 0));
                }
            }
            _ => (),
        }
    }
}

fn encode_png(data: &[u8]) -> Option<(Vec<u8>, [Vec<u8>; 4])> {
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
    if scan.len() != expected {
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
    let mut scan = Vec::new();
    scan.try_reserve_exact(stride * image.height).ok()?;
    scan.resize(stride * image.height, 0);
    image.decode(planes, &mut scan, stride, 1);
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

pub(crate) unsafe fn tx_png_forward(data: *const u8, len: usize, out: *mut KramTxOut) -> bool {
    if len < 33 {
        return false;
    }
    let Some((meta, streams)) = encode_png(core::slice::from_raw_parts(data, len)) else {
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
}
