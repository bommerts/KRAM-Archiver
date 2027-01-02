//! UDF with a physical partition and optional UDF 2.50 metadata partition.
//! Addresses inside the file set are relative to the mapped partition.
use super::*;

// Check the independent tag checksum and the descriptor's CRC-16/CCITT.
fn tag(bytes: &[u8], block: Option<usize>) -> Option<u16> {
    let header = bytes.get(..16)?;
    let sum = header.iter().fold(0u8, |v, &b| v.wrapping_add(b));
    if sum.wrapping_sub(header[4]) != header[4]
        || !matches!(le16(header, 2)?, 2 | 3)
        || block.is_some_and(|b| le32(header, 12) != Some(b as u32))
    {
        return None;
    }
    let body = bytes.get(16..16 + le16(header, 10)? as usize)?;
    (le16(header, 8)? == descriptor_crc(body)).then_some(le16(header, 0)?)
}

fn descriptor_crc(body: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in body {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = (crc << 1) ^ if crc & 0x8000 == 0 { 0 } else { 0x1021 };
        }
    }
    crc
}

fn name(raw: &[u8]) -> Option<Vec<u8>> {
    match raw.split_first()? {
        (8, text) => Some(
            text.iter()
                .copied()
                .map(char::from)
                .collect::<String>()
                .into_bytes(),
        ),
        (16, text) => unicode(text),
        _ => None,
    }
}

fn address(data: &[u8], offset: usize, map: u16) -> Option<usize> {
    if le16(data, offset + 8)? != map || !(1..=0x3fff_ffff).contains(&le32(data, offset)?) {
        return None;
    }
    Some(le32(data, offset + 4)? as usize)
}

struct Partition {
    start: usize,
    blocks: usize,
    // Logical starting block and physical bytes of each metadata file extent.
    metadata: Vec<(usize, Extent)>,
}

impl Partition {
    fn map(&self) -> u16 {
        u16::from(!self.metadata.is_empty())
    }

    // A metadata file need not be contiguous. Keep file data on its recorded
    // map and translate directory and descriptor blocks through the file.
    fn region(&self, map: u16, block: usize) -> Option<Extent> {
        match map {
            0 if block < self.blocks => Some(Extent {
                at: (self.start + block) * SECTOR,
                len: (self.blocks - block) * SECTOR,
            }),
            1 => {
                let i = self.metadata.partition_point(|(first, _)| *first <= block);
                let &(first, part) = self.metadata.get(i.checked_sub(1)?)?;
                let offset = (block - first).checked_mul(SECTOR)?;
                (offset < part.len).then(|| Extent {
                    at: part.at + offset,
                    len: part.len - offset,
                })
            }
            _ => None,
        }
    }

    fn map_metadata(&mut self, src: &mut Source, location: usize) -> Option<()> {
        let mut first = 0;
        for part in self.file(src, location, 250)?? {
            if part.len == 0 || !part.len.is_multiple_of(SECTOR) {
                return None;
            }
            self.metadata.push((first, part));
            first += part.len / SECTOR;
        }
        (first > 0 && first <= self.blocks).then_some(())
    }

    fn descriptor(&self, src: &mut Source, block: usize) -> Option<([u8; SECTOR], u16)> {
        let data = src.sector(self.region(self.map(), block)?.at / SECTOR)?;
        let id = tag(&data, Some(block))?;
        Some((data, id))
    }

    fn file(&self, src: &mut Source, block: usize, kind: u8) -> Option<Option<Vec<Extent>>> {
        let (mut data, id) = self.descriptor(src, block)?;
        let header = match id {
            261 => 176,
            266 => 216, // Extended file entry.
            _ => return None,
        };
        match data[27] {
            value if value == kind => (),
            6 | 7 | 9 | 10 | 12 if kind == 5 => return Some(None), // Devices, FIFO, socket, link.
            _ => return None,
        }
        let size = u64::from_le_bytes(data[56..64].try_into().ok()?) as usize;
        let start = header + le32(&data, header - 8)? as usize;
        let mut range = start..start + le32(&data, header - 4)? as usize;
        let width = match le16(&data, 34)? & 7 {
            0 => 8,  // short_ad
            1 => 16, // long_ad
            3 if kind != 250 && size == data.get(range)?.len() => {
                let at = self.region(self.map(), block)?.at + start;
                return Some(Some(vec![Extent { at, len: size }]));
            }
            _ => return None,
        };
        let mut parts = Vec::new();
        let mut left = size;
        // Allocation extent descriptors can continue a long file's list.
        for _ in 0..128 {
            let records = data.get(range)?;
            if !records.len().is_multiple_of(width) {
                return None;
            }
            let mut next = None;
            for ad in records.chunks_exact(width) {
                if next.is_some() {
                    return None;
                }
                let map = if width == 16 {
                    le16(ad, 8)?
                } else {
                    self.map()
                };
                let raw = le32(ad, 0)?;
                let mut len = (raw & 0x3fff_ffff) as usize;
                let mut pos = le32(ad, 4)? as usize;
                if raw >> 30 == 3 {
                    if map != self.map() || len == 0 || len > SECTOR {
                        return None;
                    }
                    next = Some(pos);
                    continue;
                }
                // Do not turn unrecorded or sparse space into disc contents.
                if raw >> 30 != 0 || len > left.saturating_add((SECTOR - left % SECTOR) % SECTOR) {
                    return None;
                }
                while len > 0 {
                    if parts.len() >= 16384 {
                        return None;
                    }
                    let mut part = self.region(map, pos)?;
                    let consumed = len.min(part.len);
                    part.len = consumed.min(left);
                    left -= part.len;
                    parts.push(part);
                    len -= consumed;
                    pos += consumed / SECTOR;
                }
            }
            let Some(block) = next else {
                return (left == 0).then_some(Some(parts));
            };
            let id;
            (data, id) = self.descriptor(src, block)?;
            if id != 258 {
                return None;
            }
            range = 24..24 + le32(&data, 20)? as usize;
        }
        None
    }

    fn walk(&self, src: &mut Source, index: &mut Index, root: usize) -> Option<()> {
        let mut queue = vec![(None::<usize>, root, 0usize)];
        let mut seen = BTreeSet::new();
        let mut i = 0;
        while i < queue.len() {
            let (parent, block, depth) = queue[i];
            i += 1;
            if depth > MAX_DEPTH || !seen.insert(block) {
                return None;
            }
            let parts = self.file(src, block, 4)??;
            let len = parts.iter().map(|e| e.len).sum::<usize>();
            if !(38..=32 << 20).contains(&len) {
                return None;
            }
            index.charge(len)?;
            let mut data = vec![0; len];
            if !read_parts(&mut src.0, &parts, &mut data, None) {
                return None;
            }
            let mut rest = data.as_slice();
            while !rest.is_empty() {
                let start = 38 + le16(rest, 36)? as usize;
                let end = start + rest[19] as usize;
                let fid = rest.get(..end.next_multiple_of(4))?;
                rest = &rest[fid.len()..];
                if tag(fid, None)? != 257 {
                    return None;
                }
                if fid[18] & 0x0c != 0 {
                    continue;
                } // Deleted or parent.
                let component = name(&fid[start..end])?;
                let prefix = parent.map_or(&[][..], |i| index.entries[i].path.as_bytes());
                let path = child(prefix, &component)?;
                let icb = address(fid, 20, self.map())?;
                if fid[18] & 2 != 0 {
                    queue.push((Some(index.entries.len()), icb, depth + 1));
                    index.add(path, true, Vec::new())?;
                } else if let Some(parts) = self.file(src, icb, 5)? {
                    index.add(path, false, parts)?;
                } else {
                    index.skipped += 1;
                }
            }
        }
        Some(())
    }
}

pub(super) fn parse(src: &mut Source, index: &mut Index) -> Option<()> {
    let anchor = src.sector(256)?;
    if tag(&anchor, Some(256))? != 2 {
        return None;
    }
    let start = le32(&anchor, 20)? as usize;
    let count = (le32(&anchor, 16)? as usize).div_ceil(SECTOR);
    if !(1..=256).contains(&count) {
        return None;
    }
    let mut partition = None;
    let mut logical = None;
    for pos in start..start + count {
        let d = src.sector(pos)?;
        match tag(&d, Some(pos))? {
            5 => {
                let part = Partition {
                    start: le32(&d, 188)? as usize,
                    blocks: le32(&d, 192)? as usize,
                    metadata: Vec::new(),
                };
                if part.start + part.blocks > src.0.len / SECTOR {
                    return None;
                }
                partition = Some((le16(&d, 22)?, part));
            }
            6 => {
                if le32(&d, 212)? != SECTOR as u32 || d[440..442] != [1, 6] {
                    return None;
                }
                let number = le16(&d, 444)?;
                let metadata = match (le32(&d, 264)?, le32(&d, 268)?) {
                    (6, 1) => None,
                    (70, 2)
                        if d[446..448] == [2, 64]
                            && &d[451..474] == b"*UDF Metadata Partition"
                            && le16(&d, 484)? == number =>
                    {
                        Some(le32(&d, 486)? as usize)
                    }
                    _ => return None,
                };
                logical = Some((
                    number,
                    metadata,
                    address(&d, 248, u16::from(metadata.is_some()))?,
                ));
            }
            8 => break,
            _ => (),
        }
    }
    let (number, mut partition) = partition?;
    let (mapped, metadata, set) = logical?;
    if number != mapped {
        return None;
    }
    if let Some(location) = metadata {
        partition.map_metadata(src, location)?;
    }
    let (fsd, id) = partition.descriptor(src, set)?;
    if id != 256 {
        return None;
    }
    index.detail = b"ISO / UDF\0";
    partition.walk(src, index, address(&fsd, 400, partition.map())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(bytes: &mut [u8], kind: u16, pos: u32) {
        let crc = descriptor_crc(&bytes[16..]);
        let len = (bytes.len() - 16) as u16;
        bytes[4] = 0;
        bytes[..2].copy_from_slice(&kind.to_le_bytes());
        bytes[2] = 2;
        bytes[8..10].copy_from_slice(&crc.to_le_bytes());
        bytes[10..12].copy_from_slice(&len.to_le_bytes());
        bytes[12..16].copy_from_slice(&pos.to_le_bytes());
        bytes[4] = bytes[..16].iter().fold(0u8, |a, &b| a.wrapping_add(b));
    }

    fn sector(data: &mut [u8], at: usize) -> &mut [u8] {
        &mut data[at * SECTOR..(at + 1) * SECTOR]
    }

    fn fixture() -> Vec<u8> {
        let mut disc = vec![0u8; 264 * SECTOR];
        sector(&mut disc, 16)[1..6].copy_from_slice(b"BEA01");
        sector(&mut disc, 17)[1..6].copy_from_slice(b"NSR03");
        let anchor = sector(&mut disc, 256);
        anchor[17] = 24; // Three sectors at block 32.
        anchor[20] = 32;
        stamp(&mut anchor[..512], 2, 256);

        let partition = sector(&mut disc, 32);
        partition[188..192].copy_from_slice(&260u32.to_le_bytes());
        partition[192] = 4;
        stamp(&mut partition[..512], 5, 32);
        let logical = sector(&mut disc, 33);
        logical[213] = 8;
        logical[249] = 8;
        logical[264] = 6;
        logical[268] = 1;
        logical[440..444].copy_from_slice(&[1, 6, 1, 0]);
        stamp(&mut logical[..446], 6, 33);
        stamp(&mut sector(&mut disc, 34)[..512], 8, 34);
        let fsd = sector(&mut disc, 260);
        fsd[401] = 8;
        fsd[404] = 1;
        stamp(&mut fsd[..512], 256, 0);

        let root = sector(&mut disc, 261);
        root[27] = 4;
        root[34] = 1; // A long allocation descriptor at relative block 2.
        root[56] = 84;
        root[172] = 16;
        root[176] = 84;
        root[180] = 2;
        stamp(&mut root[..192], 261, 1);
        let dir = sector(&mut disc, 262);
        dir[18] = 10;
        stamp(&mut dir[..40], 257, 2);
        let id = &mut dir[40..84];
        id[19] = 5;
        id[21] = 8;
        id[24] = 3;
        id[38..43].copy_from_slice(b"\x10\x65\xe5\x67\x2c");
        stamp(id, 257, 2);

        let file = sector(&mut disc, 263);
        file[27] = 5;
        file[34] = 3;
        file[56] = 4;
        file[212] = 4;
        file[216..220].copy_from_slice(b"test");
        stamp(&mut file[..220], 266, 3);
        disc
    }

    #[test]
    fn physical_partition_embedded_file_and_descriptor_checks() {
        assert_eq!(descriptor_crc(b"123456789"), 0x31c3);
        let mut disc = fixture();
        let mut src = super::super::tests::source(&disc);
        let index = Index::parse(&mut src).unwrap();
        assert_eq!((index.files, index.bytes), (1, 4));
        let file = &index.entries[0];
        assert_eq!(file.path.as_bytes(), "日本".as_bytes());
        let mut data = [0; 4];
        assert!(read_parts(&mut src.0, &file.parts, &mut data, None));
        assert_eq!(&data, b"test");
        for pos in [
            256 * SECTOR + 4,
            33 * SECTOR + 440,
            262 * SECTOR + 80,
            263 * SECTOR + 216,
        ] {
            disc[pos] ^= 1;
            assert!(Index::parse(&mut super::super::tests::source(&disc)).is_none());
            disc[pos] ^= 1;
        }
    }

    #[test]
    fn udf_metadata_maps_directory_blocks_separately_from_payloads() {
        let mut disc = fixture();
        disc.resize(326 * SECTOR, 0);
        disc.copy_within(260 * SECTOR..264 * SECTOR, 292 * SECTOR);
        let p = sector(&mut disc, 32);
        p[192] = 66;
        stamp(&mut p[..512], 5, 32);
        let l = sector(&mut disc, 33);
        l[256] = 1;
        l[264] = 70;
        l[268] = 2;
        l[446..448].copy_from_slice(&[2, 64]);
        l[451..474].copy_from_slice(b"*UDF Metadata Partition");
        stamp(&mut l[..510], 6, 33);
        let meta = sector(&mut disc, 260);
        meta.fill(0);
        meta[27] = 250;
        meta[58] = 1;
        meta[212] = 8;
        meta[218] = 1;
        meta[220] = 32;
        stamp(&mut meta[..224], 266, 0);
        let fsd = sector(&mut disc, 292);
        fsd[408] = 1;
        stamp(&mut fsd[..512], 256, 0);
        let root = sector(&mut disc, 293);
        root[34] = 0;
        root[172] = 8;
        stamp(&mut root[..184], 261, 1);
        let fid = &mut sector(&mut disc, 294)[40..84];
        fid[28] = 1;
        stamp(fid, 257, 2);
        let file = sector(&mut disc, 295);
        file[34] = 1;
        file[212] = 16;
        file[216..220].copy_from_slice(&4u32.to_le_bytes());
        file[220] = 65;
        stamp(&mut file[..232], 266, 3);
        let mut src = super::super::tests::source(&disc);
        let index = Index::parse(&mut src).unwrap();
        assert_eq!(
            index.entries[0].parts,
            [Extent {
                at: 325 * SECTOR,
                len: 4
            }]
        );
        let file = sector(&mut disc, 295);
        file[224] = 1; // Outside the smaller metadata file.
        stamp(&mut file[..232], 266, 3);
        assert!(Index::parse(&mut super::super::tests::source(&disc)).is_none());
    }
}
