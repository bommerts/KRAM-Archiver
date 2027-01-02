//! ISO 9660 data discs with a primary tree and a Unicode Joliet tree.
//! Plan both sets of directories first. They refer to the same payloads,
//! which stream to a single file or a raw split set without seeking back.
use super::*;
use alloc::collections::BTreeMap;

// The continuation bit on directory records allows files larger than 4 GiB.
// Every section except the last one has to end on a logical block boundary.
const SECTION: usize = (u32::MAX as usize / SECTOR) * SECTOR;

// Disc timestamps and short aliases use fixed-width ASCII fields. Fill
// them in place without pulling alloc::fmt into the no_std Linux binary.
fn digits(dst: &mut [u8], mut value: usize, radix: usize) {
    for b in dst.iter_mut().rev() {
        *b = b"0123456789ABCDEF"[value % radix];
        value /= radix;
    }
}

fn volume_time(stamp: &[u8; 7]) -> [u8; 16] {
    let mut time = [b'0'; 16];
    digits(&mut time[..4], usize::from(stamp[0]) + 1900, 10);
    for (i, &field) in stamp[1..6].iter().enumerate() {
        digits(&mut time[4 + 2 * i..6 + 2 * i], field as usize, 10);
    }
    time
}

fn dual16(dst: &mut [u8], at: usize, val: u16) {
    dst[at..at + 2].copy_from_slice(&val.to_le_bytes());
    dst[at + 2..at + 4].copy_from_slice(&val.to_be_bytes());
}

fn dual32(dst: &mut [u8], at: usize, val: usize) {
    dst[at..at + 4].copy_from_slice(&(val as u32).to_le_bytes());
    dst[at + 4..at + 8].copy_from_slice(&(val as u32).to_be_bytes());
}

// Directory recording times use a one-byte year since 1900 and a signed
// quarter-hour UTC offset. All source times here are already UTC.
fn date(seconds: u32) -> [u8; 7] {
    let leap = |y: u32| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let mut days = seconds / 86400;
    let mut year = 1970;
    while days >= 365 + u32::from(leap(year)) {
        days -= 365 + u32::from(leap(year));
        year += 1;
    }
    let months = [
        31,
        28 + u32::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 0;
    while days >= months[month] {
        days -= months[month];
        month += 1;
    }
    [
        (year - 1900) as u8,
        (month + 1) as u8,
        (days + 1) as u8,
        (seconds / 3600 % 24) as u8,
        (seconds / 60 % 60) as u8,
        (seconds % 60) as u8,
        0,
    ]
}

fn joliet_name(name: &str, dir: bool) -> Option<Vec<u8>> {
    let mut id: Vec<_> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
    // Preserve a literal suffix such as "notes;1" through version stripping.
    if !dir
        && name
            .rsplit_once(';')
            .is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        id.extend_from_slice(b"\0;\x001");
    }
    // Widely supported long Joliet identifiers. Never truncate a stored name.
    (id.len() <= 206).then_some(id)
}

fn primary_name(
    name: &str,
    dir: bool,
    used: &mut BTreeSet<Vec<u8>>,
    serial: &mut usize,
) -> Vec<u8> {
    let (stem, ext) = if dir {
        (name, "")
    } else {
        name.rsplit_once('.').unwrap_or((name, ""))
    };
    let clean = |s: &str, max| -> Vec<u8> {
        s.chars()
            .take(max)
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase() as u8
                } else {
                    b'_'
                }
            })
            .collect()
    };
    let mut id = clean(stem, 8);
    if id.is_empty() {
        id.push(b'_');
    }
    let mut tail = Vec::new();
    if !dir {
        tail.push(b'.');
        tail.extend(clean(ext, 3));
        tail.extend_from_slice(b";1");
    }
    id.extend_from_slice(&tail);
    while !used.insert(id.clone()) {
        *serial += 1;
        id.resize(8, 0);
        id[0] = b'K';
        digits(&mut id[1..], *serial, 16);
        id.extend_from_slice(&tail);
    }
    id
}

struct File<'a> {
    source: &'a KramInFile,
    path: &'a str,
    sector: usize,
}

struct Item {
    id: Vec<u8>,
    parent: usize,
    file: Option<usize>,
    children: Vec<usize>,
    number: u16,
    sector: usize,
    len: usize,
}

impl Item {
    fn new(parent: usize, id: Vec<u8>, file: Option<usize>, len: usize) -> Self {
        Self {
            parent,
            id,
            file,
            children: Vec::new(),
            number: 0,
            sector: 0,
            len,
        }
    }
}

struct Tree {
    items: Vec<Item>,
    dirs: Vec<usize>,
    table_at: usize,
    table_size: usize,
    joliet: bool,
}

fn record_pos(pos: usize, id_len: usize) -> (usize, usize) {
    let len = (33 + id_len).next_multiple_of(2);
    let start = if pos % SECTOR + len > SECTOR {
        pos.next_multiple_of(SECTOR)
    } else {
        pos
    };
    (start, start + len)
}

fn record(dst: &mut [u8], id: &[u8], sector: usize, length: usize, stamp: &[u8; 7], flags: u8) {
    dst[0] = dst.len() as u8;
    dual32(dst, 2, sector);
    dual32(dst, 10, length);
    dst[18..25].copy_from_slice(stamp);
    dst[25] = flags;
    dual16(dst, 28, 1);
    dst[32] = id.len() as u8;
    dst[33..33 + id.len()].copy_from_slice(id);
}

impl Tree {
    fn plan(files: &[File<'_>], joliet: bool, next: &mut usize) -> Option<Self> {
        let mut items = vec![Item::new(0, vec![0], None, 0)];
        let mut folders = BTreeMap::new();
        let mut names = 0;
        for (i, f) in files.iter().enumerate() {
            if f.path.len() + 1 >= 4096 || f.path.matches('/').count() > MAX_DEPTH {
                return None;
            }
            let mut parent = 0;
            let mut start = 0;
            for end in f
                .path
                .match_indices('/')
                .map(|(p, _)| p)
                .chain(core::iter::once(f.path.len()))
            {
                let dir = end != f.path.len();
                let prefix = &f.path[..end];
                let component = &f.path[start..end];
                start = end + 1;
                if let Some(&existing) = folders.get(prefix) {
                    if !dir {
                        return None;
                    }
                    parent = existing;
                    continue;
                }
                names += prefix.len();
                if items.len() > MAX_ENTRIES
                    || names > MAX_NAMES
                    || component.is_empty()
                    || component == "."
                    || component
                        .as_bytes()
                        .iter()
                        .any(|&b| matches!(b, 0..=31 | 127 | b'\\'))
                {
                    return None;
                }
                let index = items.len();
                if dir {
                    folders.insert(prefix, index);
                }
                let id = if joliet {
                    joliet_name(component, dir)?
                } else {
                    component.as_bytes().to_vec()
                };
                items[parent].children.push(index);
                items.push(Item::new(
                    parent,
                    id,
                    (!dir).then_some(i),
                    if dir { 0 } else { f.source.size as usize },
                ));
                parent = index;
            }
        }
        let mut dirs = vec![0];
        let mut cursor = 0;
        let mut table_size = 0usize;
        while cursor < dirs.len() {
            let d = dirs[cursor];
            cursor += 1;
            items[d].number = u16::try_from(cursor).ok()?;
            table_size += (8 + items[d].id.len()).next_multiple_of(2);
            let mut children = core::mem::take(&mut items[d].children);
            if !joliet {
                let mut used = BTreeSet::new();
                let mut serial = 0;
                for &i in &children {
                    let node = &mut items[i];
                    node.id = primary_name(
                        core::str::from_utf8(&node.id).ok()?,
                        node.file.is_none(),
                        &mut used,
                        &mut serial,
                    );
                }
            }
            children.sort_unstable_by(|&a, &b| items[a].id.cmp(&items[b].id));
            let mut pos = 68; // "." and ".."
            for &i in &children {
                let child = &items[i];
                if child.file.is_none() {
                    dirs.push(i);
                }
                for _ in 0..child.len.div_ceil(SECTION).max(1) {
                    pos = record_pos(pos, child.id.len()).1;
                }
            }
            items[d].len = pos.next_multiple_of(SECTOR);
            items[d].children = children;
        }
        let table_at = *next;
        *next += 2 * table_size.div_ceil(SECTOR);
        for &i in &dirs {
            items[i].sector = *next;
            *next += items[i].len / SECTOR;
        }
        if (*next - table_at) * SECTOR > MAX_METADATA {
            return None;
        }
        Some(Self {
            items,
            dirs,
            table_at,
            table_size,
            joliet,
        })
    }

    fn descriptor(&self, sectors: usize, stamp: &[u8; 7]) -> [u8; SECTOR] {
        let mut d = [0; SECTOR];
        d[..7].copy_from_slice(b"\x01CD001\x01");
        if self.joliet {
            d[0] = 2;
            d[88..91].copy_from_slice(b"%/E");
        }
        for (start, end, text) in [
            (8, 40, ""),
            (40, 72, "KRAM"),
            (190, 318, ""),
            (318, 446, ""),
            (446, 574, ""),
            (574, 702, "KRAM ARCHIVER"),
            (702, 739, ""),
            (739, 776, ""),
            (776, 813, ""),
        ] {
            let dst = &mut d[start..end];
            if self.joliet {
                let mut units = text.encode_utf16();
                for pair in dst.as_chunks_mut::<2>().0 {
                    pair.copy_from_slice(&units.next().unwrap_or(32).to_be_bytes());
                }
            } else {
                dst.fill(b' ');
                dst[..text.len()].copy_from_slice(text.as_bytes());
            }
        }
        dual32(&mut d, 80, sectors);
        dual16(&mut d, 120, 1);
        dual16(&mut d, 124, 1);
        dual16(&mut d, 128, SECTOR as u16);
        dual32(&mut d, 132, self.table_size);
        d[140..144].copy_from_slice(&(self.table_at as u32).to_le_bytes());
        let big = self.table_at + self.table_size.div_ceil(SECTOR);
        d[148..152].copy_from_slice(&(big as u32).to_be_bytes());
        record(
            &mut d[156..190],
            &[0],
            self.items[0].sector,
            self.items[0].len,
            stamp,
            2,
        );
        let time = volume_time(stamp);
        for start in [813, 830, 864] {
            d[start..start + 16].copy_from_slice(&time);
        }
        d[847..863].fill(b'0');
        d[881] = 1;
        d[883..891].copy_from_slice(CRC_MARK);
        d
    }

    fn write(&self, files: &[File<'_>], stamp: &[u8; 7], out: &mut Output) -> Option<()> {
        let mut table = vec![0; self.table_size.next_multiple_of(SECTOR)];
        for big in [false, true] {
            let mut p = 0;
            for &d in &self.dirs {
                let item = &self.items[d];
                let parent = self.items[item.parent].number;
                let at = item.sector as u32;
                table[p] = item.id.len() as u8;
                let sector = if big {
                    at.to_be_bytes()
                } else {
                    at.to_le_bytes()
                };
                let number = if big {
                    parent.to_be_bytes()
                } else {
                    parent.to_le_bytes()
                };
                table[p + 2..p + 6].copy_from_slice(&sector);
                table[p + 6..p + 8].copy_from_slice(&number);
                table[p + 8..p + 8 + item.id.len()].copy_from_slice(&item.id);
                p += (8 + item.id.len()).next_multiple_of(2);
            }
            out.write(&table)?;
        }
        for &d in &self.dirs {
            let dir = &self.items[d];
            let mut block = [0; SECTOR];
            for (id, index) in [(0, d), (1, dir.parent)] {
                let item = &self.items[index];
                record(
                    &mut block[id * 34..id * 34 + 34],
                    &[id as u8],
                    item.sector,
                    item.len,
                    stamp,
                    2,
                );
            }
            let mut pos = 68;
            for &i in &dir.children {
                let item = &self.items[i];
                let (mut at, time, flags) = match item.file {
                    Some(f) => (files[f].sector, date(files[f].source.mtime_unix), 0),
                    None => (item.sector, *stamp, 2),
                };
                let mut left = item.len;
                loop {
                    let n = left.min(SECTION);
                    let more = left > n;
                    let (mut start, mut end) = record_pos(pos, item.id.len());
                    if end > SECTOR {
                        out.write(&block)?;
                        block.fill(0);
                        start -= SECTOR;
                        end -= SECTOR;
                    }
                    record(
                        &mut block[start..end],
                        &item.id,
                        at,
                        n,
                        &time,
                        flags | if more { 0x80 } else { 0 },
                    );
                    pos = end;
                    if !more {
                        break;
                    }
                    left -= n;
                    at += n / SECTOR;
                }
            }
            out.write(&block)?;
        }
        Some(())
    }
}

enum Output {
    Single(KramOutput),
    Split(KramSplitOut),
}

impl Output {
    unsafe fn open(path: *mut i8, bytes: u64) -> Option<Self> {
        let split = kram_split_bytes();
        if split > 0 && bytes > split {
            if bytes.div_ceil(split) > 100_000 {
                return None;
            }
            return KramSplitOut::open(path, bytes, split).map(Self::Split);
        }
        let mut out = core::mem::zeroed();
        kram_output_open_sized(&mut out, path, bytes).then_some(Self::Single(out))
    }

    fn write(&mut self, data: &[u8]) -> Option<()> {
        let ok = unsafe {
            match self {
                Self::Single(out) => kram_write_parts(out.fp, data.as_ptr().cast_mut(), data.len()),
                Self::Split(out) => out.write(data.as_ptr(), data.len()),
            }
        };
        ok.then_some(())
    }

    unsafe fn finish(&mut self, wrote: bool, count: usize, total: u64) -> bool {
        match self {
            Self::Single(out) if wrote => return kram_output_finish(out, count, total),
            Self::Split(out) if wrote => return out.finish_verified(count, total),
            Self::Single(out) => kram_output_abort(out),
            Self::Split(out) => out.abort(),
        }
        false
    }

    unsafe fn copy(
        &mut self,
        file: &KramInFile,
        buffer: &mut [u8],
        progress: &mut KramProgSpan,
    ) -> Option<u32> {
        let mut left = file.size as usize;
        let mut crc = 0;
        if !file.held.is_null() {
            let bytes = buffer.get_mut(..left)?;
            if !read_held(file, bytes.as_mut_ptr()) {
                return None;
            }
            self.write(bytes)?;
            crc = (*file.held).crc32;
            kram_prog_span_add(progress, file.size);
        } else {
            let fp = kram_open_input(file.full_path);
            if fp.is_null() {
                return None;
            }
            let result = (|| {
                while left != 0 {
                    let n = left.min(buffer.len());
                    let chunk = &mut buffer[..n];
                    if fread(chunk.as_mut_ptr().cast(), 1, n, fp) != n {
                        return None;
                    }
                    self.write(chunk)?;
                    crc = crc32(crc, chunk);
                    kram_prog_span_add(progress, n as u64);
                    left -= n;
                }
                // Refuse a file that grew or shrank since the directory walk.
                (fread(buffer.as_mut_ptr().cast(), 1, 1, fp) == 0 && ferror(fp) == 0).then_some(())
            })();
            fclose(fp);
            result?;
        }
        let padding = (SECTOR - file.size as usize % SECTOR) % SECTOR;
        self.write(&[0; SECTOR][..padding])?;
        kram_prog_span_add(progress, 4096);
        Some(crc)
    }
}

struct Plan<'a> {
    files: Vec<File<'a>>,
    primary: Tree,
    joliet: Tree,
    sectors: usize,
    total: u64,
    stamp: [u8; 7],
}

impl<'a> Plan<'a> {
    unsafe fn new(input: &'a [KramInFile]) -> Option<Self> {
        let mut files = Vec::new();
        let mut total = 0u64;
        let mut newest = 0;
        for source in input {
            let path = CStr::from_ptr(source.rel_path).to_str().ok()?;
            if !valid_entry_name(path.as_bytes()) {
                return None;
            }
            total = total.checked_add(source.size)?;
            if total > u32::MAX as u64 * SECTOR as u64 {
                return None;
            }
            newest = newest.max(source.mtime_unix);
            files.push(File {
                source,
                path,
                sector: 0,
            });
        }
        let mut next = 19;
        let primary = Tree::plan(&files, false, &mut next)?;
        let joliet = Tree::plan(&files, true, &mut next)?;
        // Use the Joliet directory order on disc, so checking an image is one
        // forward pass through the file data even on slow media.
        for &i in &joliet.dirs {
            for &j in &joliet.items[i].children {
                if let Some(f) = joliet.items[j].file {
                    files[f].sector = next;
                    next += (files[f].source.size as usize).div_ceil(SECTOR);
                }
            }
        }
        next += ((files.len() + 1) * 4).div_ceil(SECTOR);
        u32::try_from(next).ok()?;
        Some(Self {
            files,
            primary,
            joliet,
            sectors: next,
            total,
            stamp: date(newest),
        })
    }

    unsafe fn write(&self, out: &mut Output) -> Option<()> {
        for _ in 0..16 {
            out.write(&[0; SECTOR])?;
        }
        out.write(&self.primary.descriptor(self.sectors, &self.stamp))?;
        out.write(&self.joliet.descriptor(self.sectors, &self.stamp))?;
        let mut end = [0; SECTOR];
        end[..7].copy_from_slice(b"\xffCD001\x01");
        out.write(&end)?;
        self.primary.write(&self.files, &self.stamp, out)?;
        self.joliet.write(&self.files, &self.stamp, out)?;
        let mut progress = core::mem::zeroed();
        kram_prog_span_init(
            &mut progress,
            0.02,
            0.94,
            self.total + self.files.len() as u64 * 4096,
            cstr!("Writing ISO image..."),
        );
        let mut buffer = vec![0; 1 << 20];
        let mut table = Vec::with_capacity(((self.files.len() + 1) * 4).next_multiple_of(SECTOR));
        let mut sum = 0;
        for &i in &self.joliet.dirs {
            for &j in &self.joliet.items[i].children {
                if let Some(f) = self.joliet.items[j].file {
                    let file = &self.files[f];
                    let crc = out.copy(file.source, &mut buffer, &mut progress)?;
                    table.extend_from_slice(&crc.to_le_bytes());
                    sum = table_crc(sum, file.path.as_bytes(), file.source.size, crc);
                }
            }
        }
        table.extend_from_slice(&sum.to_le_bytes());
        table.resize(table.len().next_multiple_of(SECTOR), 0);
        out.write(&table)
    }
}

pub(crate) unsafe fn iso_arc_pack_list(
    list: *mut KramInList,
    path: *mut i8,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    let start = kram_now_sec();
    let list = &*list;
    if list.count == 0 || list.count > MAX_ENTRIES {
        return false;
    }
    let Some(plan) = Plan::new(slice::from_raw_parts(list.items, list.count)) else {
        fprintf!(error_stream(), cstr!("Cannot represent the input as an ISO image. Use Unicode names of up to 103 UTF-16 units each and at most 65535 directories.\n"));
        return false;
    };
    let bytes = (plan.sectors * SECTOR) as u64;
    let Some(mut out) = Output::open(path, bytes) else {
        return false;
    };
    let written = plan.write(&mut out).is_some();
    let total = plan.total;
    drop(plan);
    if !out.finish(written, list.count, total) {
        return false;
    }
    let elapsed = kram_now_sec() - start;
    if let Some(s) = stats.as_mut() {
        *s = KramPackStats {
            file_count: list.count,
            total_raw_bytes: total,
            archive_bytes: bytes,
            dedup_saved_bytes: 0,
            elapsed_sec: elapsed,
        };
    }
    kram_progress_report(1.0, cstr!("Done"));
    if !quiet {
        printf!(
            cstr!("Created ISO image from %zu files (%.2f MB) in %.2fs -> %s\n"),
            list.count,
            bytes as f64 / 1048576.0,
            elapsed,
            path
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_width_times_and_colliding_short_names() {
        assert_eq!(&volume_time(&date(0)), b"1970010100000000");
        assert_eq!(&volume_time(&date(951827696)), b"2000022912345600");
        assert_eq!(&volume_time(&date(u32::MAX)), b"2106020706281500");
        let mut names = BTreeSet::new();
        let mut serial = 9;
        let mut alias = |name| primary_name(name, false, &mut names, &mut serial);
        assert_eq!(alias("abcdefgh1.txt"), b"ABCDEFGH.TXT;1");
        assert_eq!(alias("abcdefgh2.txt"), b"K000000A.TXT;1");
        assert_eq!(alias("k000000a.txt"), b"K000000B.TXT;1");
    }
}
