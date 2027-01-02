//! Data disc images. ISO 9660 and UDF share the same bounded directory index,
//! streaming extraction, guarded output and single-entry preview.
use crate::*;
use alloc::{collections::BTreeSet, ffi::CString, string::String, vec, vec::Vec};
use core::{ffi::CStr, slice};

#[path = "fmt_iso_write.rs"]
mod writer;
pub(crate) use writer::iso_arc_pack_list;
#[path = "fmt_udf.rs"]
mod udf;

const SECTOR: usize = 2048;
const MAX_ENTRIES: usize = 500_000;
const MAX_EXTENTS: usize = 1_000_000;
const MAX_DEPTH: usize = 128;
const MAX_NAMES: usize = 128 << 20;
const MAX_METADATA: usize = 256 << 20;
const PREVIEW_LIMIT: usize = 256 << 20;
const INDIRECT: u32 = 2;
const CRC_MARK: &[u8; 8] = b"KRAMCRC1";

pub(crate) fn iso_signature(header: &[u8]) -> bool {
    matches!(
        header.get(1..6),
        Some(b"CD001" | b"BEA01" | b"NSR02" | b"NSR03")
    )
}

// With --format iso the filename need not say .iso. The descriptor can
// straddle two volumes. Only inspect the prefix needed to recognize it.
pub(crate) unsafe fn iso_split_signature(prefix: &[u8], width: usize) -> bool {
    let mut paths = Vec::new();
    let mut sizes = Vec::new();
    let mut bytes = 0u64;
    while bytes < (16 * SECTOR + 7) as u64 {
        if paths.len() > 16 * SECTOR / KRAM_MIN_SPLIT as usize {
            return false;
        }
        let Ok(path) = CString::new(kram_split_part_name(prefix, paths.len() + 1, width)) else {
            return false;
        };
        let Some(len) = kram_file_size(path.as_ptr().cast_mut()) else {
            return false;
        };
        paths.push(path);
        sizes.push(len);
        bytes = bytes.saturating_add(len);
    }
    let mut src = Source(core::mem::zeroed());
    let mut header = [0; 7];
    kram_input_open_multi(&mut src.0, paths, sizes)
        && src.read(16 * SECTOR, &mut header).is_some()
        && iso_signature(&header)
}

struct Source(KramInput);

impl Drop for Source {
    fn drop(&mut self) {
        unsafe { kram_input_close(&mut self.0) }
    }
}

impl Source {
    unsafe fn open(path: *mut i8, stop: *const i32) -> Option<Self> {
        let mut src = Self(core::mem::zeroed());
        let ok = match kram_split_discover(CStr::from_ptr(path).to_bytes()) {
            SplitDiscovery::Found { paths, lens } => kram_input_open_multi(&mut src.0, paths, lens),
            SplitDiscovery::MissingFirst(_) => false,
            SplitDiscovery::NotSplit => kram_input_open(&mut src.0, path),
        };
        src.0.stop = stop;
        ok.then_some(src)
    }

    fn read(&mut self, at: usize, bytes: &mut [u8]) -> Option<()> {
        unsafe {
            (!kram_stopped(self.0.stop)
                && kram_input_read(&mut self.0, at, bytes.as_mut_ptr().cast(), bytes.len()))
            .then_some(())
        }
    }

    fn sector(&mut self, block: usize) -> Option<[u8; SECTOR]> {
        let mut bytes = [0; SECTOR];
        self.read(block.checked_mul(SECTOR)?, &mut bytes)?;
        Some(bytes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Extent {
    at: usize,
    len: usize,
}

impl Extent {
    fn checked(at: usize, len: usize, limit: usize) -> Option<Self> {
        (at.checked_add(len)? <= limit).then_some(Self { at, len })
    }
}

struct Entry {
    path: CString,
    dir: bool,
    size: usize,
    parts: Vec<Extent>,
    crc: Option<u32>,
}

impl Entry {
    fn name(&self) -> *mut i8 {
        self.path.as_ptr().cast_mut()
    }
}

#[derive(Default)]
struct Index {
    entries: Vec<Entry>,
    detail: &'static [u8],
    files: usize,
    bytes: usize,
    names: usize,
    metadata: usize,
    extents: usize,
    skipped: usize,
    checksums: bool,
}

impl Index {
    fn charge(&mut self, len: usize) -> Option<()> {
        self.metadata = self.metadata.checked_add(len)?;
        (self.metadata <= MAX_METADATA).then_some(())
    }

    fn add(&mut self, path: CString, dir: bool, parts: Vec<Extent>) -> Option<()> {
        self.names += path.as_bytes().len();
        self.extents += parts.len();
        if self.entries.len() >= MAX_ENTRIES || self.names > MAX_NAMES || self.extents > MAX_EXTENTS
        {
            return None;
        }
        let mut size = 0usize;
        if !dir {
            for part in &parts {
                size = size.checked_add(part.len)?;
            }
            self.bytes = self.bytes.checked_add(size)?;
            self.files += 1;
        }
        self.entries.try_reserve(1).ok()?;
        self.entries.push(Entry {
            path,
            dir,
            size,
            parts,
            crc: None,
        });
        Some(())
    }

    fn parse(src: &mut Source) -> Option<Self> {
        let mut primary = None;
        let mut joliet = None;
        let mut terminated = false;
        let mut udf = false;
        // A UDF bridge may contain an ISO tree with only a README. Prefer the
        // actual UDF filesystem when a volume recognition sequence follows it.
        for i in 16..80 {
            if (i + 1) * SECTOR > src.0.len {
                break;
            }
            let d = src.sector(i)?;
            match &d[1..6] {
                b"CD001" if !terminated => match (d[0], d[6]) {
                    (1, 1) if primary.is_none() => primary = Some(d),
                    (2, 1) if matches!(&d[88..91], b"%/@" | b"%/C" | b"%/E") => joliet = Some(d),
                    (255, 1) => terminated = true,
                    (0..=3, _) => (),
                    _ => return None,
                },
                b"BEA01" => (),
                b"NSR02" | b"NSR03" => {
                    udf = true;
                    break;
                }
                _ => break,
            }
        }
        let mut index = Index::default();
        if udf {
            udf::parse(src, &mut index)?;
        } else {
            let pvd = primary?;
            if !terminated {
                return None;
            }
            let volume = Volume::parse(&pvd, src.0.len)?;
            let checked = &pvd[883..891] == CRC_MARK;
            let selected = if let Some(svd) = joliet {
                let other = Volume::parse(&svd, src.0.len)?;
                if other.limit != volume.limit
                    || other.block != volume.block
                    || checked != (&svd[883..891] == CRC_MARK)
                {
                    return None;
                }
                other
            } else {
                volume
            };
            selected.walk(src, &mut index, joliet.is_some())?;
            if checked {
                if joliet.is_none() || selected.block != SECTOR || index.skipped != 0 {
                    return None;
                }
                index.check_table(src, selected.limit)?;
            }
        }
        // Hard links and deduplicated images can refer to the same data more
        // than once. Bound amplification and reject duplicate destination paths.
        if index.bytes > src.0.len.saturating_mul(64).max(256 << 20) {
            return None;
        }
        let mut names: Vec<_> = index.entries.iter().map(|e| e.path.as_bytes()).collect();
        names.sort_unstable();
        if names.windows(2).any(|n| n[0] == n[1]) {
            return None;
        }
        Some(index)
    }

    // Application use bytes identify KRAM's optional CRC table. The last
    // sectors hold one little-endian CRC per file in Joliet breadth-first
    // order and a final CRC covering each name, length and checksum.
    fn check_table(&mut self, src: &mut Source, limit: usize) -> Option<()> {
        let len = (self.files + 1) * 4;
        let start = limit.checked_sub(len.next_multiple_of(SECTOR))?;
        let mut table = vec![0; len];
        src.read(start, &mut table)?;
        let mut sum = 0;
        for (i, entry) in self.entries.iter_mut().filter(|e| !e.dir).enumerate() {
            if entry.parts.iter().any(|p| p.at + p.len > start) {
                return None;
            }
            let crc = le32(&table, i * 4)?;
            sum = table_crc(sum, entry.path.as_bytes(), entry.size as u64, crc);
            entry.crc = Some(crc);
        }
        self.checksums = true;
        (le32(&table, len - 4)? == sum).then_some(())
    }
}

fn crc32(previous: u32, data: &[u8]) -> u32 {
    unsafe { kram_crc32_update(previous, data.as_ptr().cast_mut(), data.len()) }
}

fn table_crc(previous: u32, path: &[u8], size: u64, crc: u32) -> u32 {
    let sum = crc32(crc32(previous, path), &[0]);
    crc32(crc32(sum, &size.to_le_bytes()), &crc.to_le_bytes())
}

fn le16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn le32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn both16(data: &[u8], at: usize) -> Option<usize> {
    let val = le16(data, at)?;
    (val.swap_bytes() == le16(data, at + 2)?).then_some(val as usize)
}

fn both32(data: &[u8], at: usize) -> Option<usize> {
    let val = le32(data, at)?;
    (val.swap_bytes() == le32(data, at + 4)?).then_some(val as usize)
}

fn unicode(bytes: &[u8]) -> Option<Vec<u8>> {
    let (pairs, []) = bytes.as_chunks::<2>() else {
        return None;
    };
    let chars = pairs.iter().copied().map(u16::from_be_bytes);
    char::decode_utf16(chars)
        .collect::<Result<String, _>>()
        .ok()
        .map(String::into_bytes)
}

// A disc record describes a single component, never a path. Check after
// decoding extensions and removing version suffixes and before any output.
fn child(parent: &[u8], name: &[u8]) -> Option<CString> {
    if name == b"."
        || !valid_entry_name(name)
        || name.len() > 1023
        || name
            .iter()
            .any(|&b| matches!(b, 0..=31 | 127 | b'/' | b'\\'))
        || parent.len() + name.len() + 1 >= 4096
    {
        return None;
    }
    let mut path = Vec::with_capacity(parent.len() + name.len() + 2);
    if !parent.is_empty() {
        path.extend_from_slice(parent);
        path.push(b'/');
    }
    path.extend_from_slice(name);
    CString::new(path).ok()
}

struct Volume {
    block: usize,
    limit: usize,
    root: Extent,
}

impl Volume {
    fn parse(d: &[u8], file_len: usize) -> Option<Self> {
        let block = both16(d, 128)?;
        let limit = both32(d, 80)?.checked_mul(block)?;
        if !matches!(block, 512 | 1024 | SECTOR)
            || limit > file_len
            || limit < 18 * SECTOR
            || both16(d, 120)? != 1
            || both16(d, 124)? != 1
        {
            return None;
        }
        let mut vol = Self {
            block,
            limit,
            root: Extent { at: 0, len: 0 },
        };
        let r = &d[156..190];
        if r[0] != 34 || r[25] & 2 == 0 || r[32..] != [1, 0] {
            return None;
        }
        vol.root = vol.extent(r)?;
        Some(vol)
    }

    fn extent(&self, record: &[u8]) -> Option<Extent> {
        let at = (both32(record, 2)? + record[1] as usize) * self.block;
        let len = both32(record, 10)?;
        if record[26] != 0
            || record[27] != 0
            || both16(record, 28)? != 1
            || (len != 0 && at < 16 * SECTOR)
        {
            return None;
        }
        Extent::checked(at, len, self.limit)
    }

    fn walk(&self, src: &mut Source, index: &mut Index, joliet: bool) -> Option<()> {
        let mut queue = vec![(None::<usize>, self.root, 0usize)];
        let mut seen = BTreeSet::new();
        let mut susp = None;
        let mut cursor = 0;
        while cursor < queue.len() {
            let (parent, dir, depth) = queue[cursor];
            cursor += 1;
            if dir.len < 68 || depth > MAX_DEPTH || !seen.insert(dir.at) {
                return None;
            }
            index.charge(dir.len)?;
            let mut pending: Option<(CString, Vec<Extent>)> = None;
            let mut ordinal = 0;
            for pos in (0..dir.len).step_by(SECTOR) {
                let mut sector = [0; SECTOR];
                let len = (dir.len - pos).min(SECTOR);
                src.read(dir.at + pos, &mut sector[..len])?;
                let mut rest = &sector[..len];
                while let Some(&length) = rest.first() {
                    if length == 0 {
                        if rest.iter().any(|&b| b != 0) {
                            return None;
                        }
                        break;
                    }
                    let rec = rest.get(..length as usize)?;
                    rest = &rest[rec.len()..];
                    let n = *rec.get(32)? as usize;
                    if n == 0 {
                        return None;
                    }
                    let id = rec.get(33..33 + n)?;
                    let system = rec.get((33 + n).next_multiple_of(2)..)?;
                    let mut part = self.extent(rec)?;
                    let mut is_dir = rec[25] & 2 != 0;
                    let more = rec[25] & 128 != 0;
                    if ordinal < 2 {
                        if !is_dir || more || id != [ordinal] || (ordinal == 0 && part.at != dir.at)
                        {
                            return None;
                        }
                        if parent.is_none() && ordinal == 0 && !joliet {
                            // System Use Sharing Protocol (SUSP), possibly after an XA header.
                            susp = [0, 14].into_iter().find_map(|i| {
                                let sp = system.get(i..i + 7)?;
                                (sp[..6] == *b"SP\x07\x01\xbe\xef").then_some(sp[6] as usize)
                            });
                        }
                        ordinal += 1;
                        continue;
                    }
                    let mut rr = RockRidge::default();
                    if let Some(skip) = susp {
                        if system.len() > skip {
                            rr.read(src, self, index, &system[skip..], 0)?;
                        }
                    }
                    if rr.relocated {
                        continue;
                    }
                    if rr.special || rec[25] & 4 != 0 {
                        if pending.is_some() || more {
                            return None;
                        }
                        index.skipped += 1;
                        continue;
                    }
                    if let Some(block) = rr.child {
                        let mut dot = [0; 34];
                        let at = block * self.block;
                        src.read(at, &mut dot)?;
                        part = self.extent(&dot)?;
                        if dot[25] & 2 == 0 || part.at != at {
                            return None;
                        }
                        is_dir = true;
                    }
                    let name = if !rr.name.is_empty() {
                        if rr.continued {
                            return None;
                        }
                        rr.name
                    } else {
                        let mut name = if joliet { unicode(id)? } else { id.to_vec() };
                        if !is_dir {
                            if let Some(p) = name.iter().rposition(|&b| b == b';') {
                                if p + 1 < name.len()
                                    && name[p + 1..].iter().all(u8::is_ascii_digit)
                                {
                                    name.truncate(p);
                                }
                            }
                            if !joliet && name.last() == Some(&b'.') {
                                name.pop();
                            }
                        }
                        name
                    };
                    let prefix = parent.map_or(&[][..], |i| index.entries[i].path.as_bytes());
                    let path = child(prefix, &name)?;
                    if is_dir {
                        if more || pending.is_some() {
                            return None;
                        }
                        queue.push((Some(index.entries.len()), part, depth + 1));
                        index.add(path, true, Vec::new())?;
                    } else {
                        let mut parts = match pending.take() {
                            Some((prev, parts)) if prev == path => parts,
                            Some(_) => return None,
                            None => Vec::new(),
                        };
                        if parts.len() >= MAX_EXTENTS - index.extents {
                            return None;
                        }
                        parts.push(part);
                        if more {
                            if part.len == 0 || !part.len.is_multiple_of(self.block) {
                                return None;
                            }
                            pending = Some((path, parts));
                        } else {
                            index.add(path, false, parts)?;
                        }
                    }
                }
            }
            if ordinal < 2 || pending.is_some() {
                return None;
            }
        }
        index.detail = if joliet {
            b"ISO 9660 / Joliet\0"
        } else if susp.is_some() {
            b"ISO 9660 / Rock Ridge\0"
        } else {
            b"ISO 9660\0"
        };
        Some(())
    }
}

#[derive(Default)]
struct RockRidge {
    name: Vec<u8>,
    continued: bool,
    child: Option<usize>,
    relocated: bool,
    special: bool,
}

impl RockRidge {
    fn read(
        &mut self,
        src: &mut Source,
        vol: &Volume,
        index: &mut Index,
        mut data: &[u8],
        depth: usize,
    ) -> Option<()> {
        while data.len() >= 4 && data[0] != 0 {
            let field = data.get(..data[2] as usize)?;
            if field.len() < 4 {
                return None;
            }
            data = &data[field.len()..];
            match &field[..2] {
                b"ST" => break,
                b"NM" => {
                    let flags = *field.get(4)?;
                    if flags & !1 != 0 || (!self.name.is_empty() && !self.continued) {
                        return None;
                    }
                    self.name.extend_from_slice(&field[5..]);
                    if self.name.len() > 1023 {
                        return None;
                    }
                    self.continued = flags & 1 != 0;
                }
                b"CE" => {
                    let at = both32(field, 4)? * vol.block + both32(field, 12)?;
                    let n = both32(field, 20)?;
                    if depth >= 8 || n == 0 || n > 65536 || at + n > vol.limit {
                        return None;
                    }
                    index.charge(n)?;
                    let mut extra = vec![0; n];
                    src.read(at, &mut extra)?;
                    self.read(src, vol, index, &extra, depth + 1)?;
                }
                b"CL" => self.child = Some(both32(field, 4)?),
                b"RE" => self.relocated = true,
                b"SL" | b"PN" => self.special = true,
                b"PX" => {
                    self.special |= !matches!(both32(field, 4)? & 0o170000, 0o040000 | 0o100000)
                }
                // Returning compressed bytes as the original file would lose data.
                b"ZF" | b"SF" => return None,
                _ => (),
            }
        }
        Some(())
    }
}

unsafe fn open_disc(path: *mut i8, stop: *const i32) -> Option<(Source, Index)> {
    let Some(mut src) = Source::open(path, stop) else {
        fprintf!(
            error_stream(),
            cstr!("Error: cannot read ISO archive: %s\n"),
            path
        );
        return None;
    };
    let Some(index) = Index::parse(&mut src) else {
        if !kram_stopped(stop) && !kram_input_report(&src.0, cstr!("ISO"), path) {
            fprintf!(
                error_stream(),
                cstr!("Error: invalid or unsupported ISO/UDF disc image: %s\n"),
                path
            );
        }
        return None;
    };
    Some((src, index))
}

fn read_parts(src: &mut KramInput, parts: &[Extent], dst: &mut [u8], crc: Option<u32>) -> bool {
    let mut remaining = &mut *dst;
    for part in parts {
        let Some((bytes, rest)) = remaining.split_at_mut_checked(part.len) else {
            return false;
        };
        if unsafe {
            kram_stopped(src.stop)
                || !kram_input_read(src, part.at, bytes.as_mut_ptr().cast(), bytes.len())
        } {
            return false;
        }
        remaining = rest;
    }
    remaining.is_empty() && crc.is_none_or(|v| crc32(0, dst) == v)
}

unsafe fn copy_entry(src: &mut Source, e: &Entry, dir: *mut i8, buffer: &mut [u8]) -> bool {
    let mut dst = [0i8; 4096];
    let path = dst.as_mut_ptr();
    if !dir.is_null() && !kram_safe_out_path(dir, e.name(), path, dst.len()) {
        return false;
    }
    if e.dir {
        return make_entry_folder(dir, path);
    }
    if e.size <= buffer.len() && (dir.is_null() || e.size as u64 <= small_entry_limit(dir)) {
        let bytes = &mut buffer[..e.size];
        return read_parts(&mut src.0, &e.parts, bytes, e.crc)
            && (dir.is_null() || write_verified(dir, path, bytes));
    }
    let mut out: KramOutput = core::mem::zeroed();
    if !dir.is_null() && !kram_output_open_sized(&mut out, path, e.size as u64) {
        return false;
    }
    let mut crc = 0;
    let copied = e.parts.iter().all(|part| {
        for pos in (0..part.len).step_by(buffer.len()) {
            let n = (part.len - pos).min(buffer.len());
            let bytes = &mut buffer[..n];
            if src.read(part.at + pos, bytes).is_none()
                || (!dir.is_null() && !kram_write_parts(out.fp, bytes.as_mut_ptr(), n))
            {
                return false;
            }
            if e.crc.is_some() {
                crc = crc32(crc, bytes);
            }
        }
        true
    });
    let ok = copied && e.crc.is_none_or(|expected| expected == crc);
    if dir.is_null() {
        return ok;
    }
    if !ok {
        kram_output_abort(&mut out);
        return false;
    }
    kram_output_finish(&mut out, 0, 0)
}

pub(crate) unsafe fn iso_arc_unpack(
    path: *mut i8,
    dir: *mut i8,
    stats: *mut KramUnpackStats,
    quiet: bool,
) -> bool {
    let start = kram_now_sec();
    let Some((mut src, index)) = open_disc(path, ptr::null()) else {
        return false;
    };
    if index.skipped != 0 {
        fprintf!(
            error_stream(),
            cstr!("ISO: skipped %zu links or special entries in %s\n"),
            index.skipped,
            path
        );
    }
    if !scratch_names(dir, &mut index.entries.iter().map(|e| (e.name(), e.dir))) {
        return false;
    }
    let mut buffer = vec![0; 1 << 20];
    let mut files = 0;
    let mut ok = true;
    for e in &index.entries {
        if !copy_entry(&mut src, e, dir, &mut buffer) {
            if !kram_input_report(&src.0, cstr!("ISO"), path) {
                fprintf!(
                    error_stream(),
                    cstr!("Error: could not verify or restore ISO entry: %s\n"),
                    e.name()
                );
            }
            ok = false;
            break;
        }
        files += usize::from(!e.dir);
    }
    let elapsed = kram_now_sec() - start;
    if let Some(s) = stats.as_mut() {
        s.file_count = index.files;
        s.verified_ok = files;
        s.total_raw_bytes = index.bytes as u64;
        s.elapsed_sec = elapsed;
        s.structure_only = !index.checksums;
        s.skipped = index.skipped as u32;
    }
    if !quiet && ok {
        printf!(
            cstr!("%s ISO %zu/%zu files (%.2f MB) in %.2fs - %s\n"),
            if dir.is_null() {
                cstr!("Verified")
            } else {
                cstr!("Unpacked")
            },
            files,
            index.files,
            index.bytes as f64 / 1048576.0,
            elapsed,
            if index.checksums {
                cstr!("CRC32 checked")
            } else {
                cstr!("structure and readability checked, no file checksums")
            }
        );
    }
    ok
}

pub(crate) unsafe fn iso_arc_info(path: *mut i8) -> bool {
    let Some((src, index)) = open_disc(path, ptr::null()) else {
        return false;
    };
    printf!(
        cstr!("%s Archive: %s (%zu files, %zu bytes, %zu bytes on disc)\n"),
        index.detail.as_ptr().cast_mut().cast::<i8>(),
        path,
        index.files,
        index.bytes,
        src.0.len
    );
    if index.skipped != 0 {
        printf!(
            cstr!("  Skipped %zu links or special entries\n"),
            index.skipped
        );
    }
    for e in &index.entries {
        if e.dir {
            printf!(cstr!("  Directory  %s/\n"), e.name());
        } else if let Some(crc) = e.crc {
            printf!(cstr!("  %12zu  %08X  %s\n"), e.size, crc, e.name());
        } else {
            printf!(cstr!("  %12zu  %s\n"), e.size, e.name());
        }
    }
    true
}

pub(crate) unsafe fn iso_arc_list(path: *mut i8, out: *mut KramArcListing) -> bool {
    let Some((src, index)) = open_disc(path, ptr::null()) else {
        return false;
    };
    let list = &mut *out;
    list.fmt = ARC_FMT_ISO;
    list.archive_bytes = src.0.len as u64;
    list.total_raw_bytes = index.bytes as u64;
    strcpy(
        list.format_detail.as_mut_ptr(),
        index.detail.as_ptr().cast_mut().cast(),
    );
    if index.entries.is_empty() {
        return true;
    }
    list.entries = calloc(index.entries.len(), size_of::<KramListEntry>()).cast();
    list.paths = malloc(index.names + index.entries.len() * 2).cast();
    if list.entries.is_null() || list.paths.is_null() {
        kram_arc_listing_free(list);
        return false;
    }
    let mut name = list.paths;
    for e in &index.entries {
        let entry = &mut *list.entries.add(list.n_entries);
        list.n_entries += 1;
        entry.path = name;
        let len = e.path.as_bytes().len();
        ptr::copy_nonoverlapping(e.name(), name, len);
        name = name.add(len);
        if e.dir {
            *name = b'/' as i8;
            name = name.add(1);
        }
        *name = 0;
        name = name.add(1);
        entry.raw_size = e.size as u64;
        entry.packed_size = entry.raw_size;
        entry.is_dir = e.dir;
        if let Some(crc) = e.crc {
            entry.checksum = crc;
            entry.how = ISO_HAS_CRC;
        }
        if e.parts.len() == 1 && src.0.multi.is_null() {
            entry.offset = e.parts[0].at as u64;
        } else {
            entry.how |= INDIRECT;
        }
        strcpy(entry.method.as_mut_ptr(), cstr!("Store"));
    }
    true
}

unsafe fn preview(
    src: &mut KramInput,
    parts: &[Extent],
    size: usize,
    crc: Option<u32>,
    out: *mut KramBuf,
) -> bool {
    if size > PREVIEW_LIMIT || kram_stopped(src.stop) {
        return false;
    }
    let data = calloc(size + 1, 1).cast::<u8>();
    if data.is_null() {
        return false;
    }
    if !read_parts(src, parts, slice::from_raw_parts_mut(data, size), crc) {
        free(data.cast());
        return false;
    }
    *out = KramBuf {
        data,
        len: size,
        cap: size + 1,
    };
    true
}

pub(crate) unsafe fn iso_arc_extract_one(
    path: *mut i8,
    name: *mut i8,
    stop: *const i32,
    out: *mut KramBuf,
) -> bool {
    let Some((mut src, index)) = open_disc(path, stop) else {
        return false;
    };
    let Some(e) = index
        .entries
        .iter()
        .find(|e| !e.dir && e.path.as_c_str() == CStr::from_ptr(name))
    else {
        return false;
    };
    preview(&mut src.0, &e.parts, e.size, e.crc, out)
}

pub(crate) unsafe fn iso_read_listed(
    path: *mut i8,
    src: &mut KramInput,
    e: &KramListEntry,
    out: *mut KramBuf,
) -> bool {
    if e.is_dir || e.raw_size > PREVIEW_LIMIT as u64 {
        return false;
    }
    if e.how & INDIRECT != 0 {
        return iso_arc_extract_one(path, e.path, src.stop, out);
    }
    let part = Extent {
        at: e.offset as usize,
        len: e.raw_size as usize,
    };
    preview(
        src,
        &[part],
        part.len,
        (e.how & ISO_HAS_CRC != 0).then_some(e.checksum),
        out,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Populate the normal input cache without depending on a mounted drive,
    // an external authoring program or KRAM's own ISO writer.
    pub(super) fn source(data: &[u8]) -> Source {
        unsafe {
            let mut src = Source(core::mem::zeroed());
            src.0.len = data.len();
            src.0.end = data.len();
            src.0.cache = malloc(data.len()).cast();
            assert!(!src.0.cache.is_null());
            ptr::copy_nonoverlapping(data.as_ptr(), src.0.cache, data.len());
            src
        }
    }

    fn both(b: &mut [u8], value: u32) {
        b[..4].copy_from_slice(&value.to_le_bytes());
        b[4..8].copy_from_slice(&value.to_be_bytes());
    }

    fn entry(dst: &mut [u8], id: &[u8], sector: u32, len: u32, flags: u8) -> usize {
        let n = (33 + id.len()).next_multiple_of(2);
        dst[0] = n as u8;
        both(&mut dst[2..], sector);
        both(&mut dst[10..], len);
        dst[25] = flags;
        dst[28..32].copy_from_slice(&[1, 0, 0, 1]);
        dst[32] = id.len() as u8;
        dst[33..33 + id.len()].copy_from_slice(id);
        n
    }

    const ROOT: usize = 20 * SECTOR;
    const FIRST: usize = ROOT + 68;

    fn plain() -> Vec<u8> {
        let mut bytes = vec![0; 26 * SECTOR];
        bytes[16 * SECTOR..][..7].copy_from_slice(b"\x00CD001\x01");
        let p = &mut bytes[17 * SECTOR..];
        p[..7].copy_from_slice(b"\x01CD001\x01");
        both(&mut p[80..], 26);
        p[120..132].copy_from_slice(&[1, 0, 0, 1, 1, 0, 0, 1, 0, 8, 8, 0]);
        entry(&mut p[156..], &[0], 20, 2048, 2);
        bytes[18 * SECTOR..][..7].copy_from_slice(b"\xffCD001\x01");
        entry(&mut bytes[ROOT..], &[0], 20, 2048, 2);
        entry(&mut bytes[ROOT + 34..], &[1], 20, 2048, 2);
        let n = entry(&mut bytes[FIRST..], b"PART.;1", 22, 2048, 128);
        entry(&mut bytes[FIRST + n..], b"PART.;1", 25, 3, 0);
        bytes[22 * SECTOR..23 * SECTOR].fill(9);
        bytes[25 * SECTOR..][..3].copy_from_slice(b"end");
        bytes
    }

    #[test]
    fn boot_record_and_noncontiguous_sections_form_one_file() {
        let mut src = source(&plain());
        let index = Index::parse(&mut src).unwrap();
        assert_eq!(index.files, 1);
        assert!(!index.checksums);
        let e = &index.entries[0];
        assert_eq!(e.path.as_bytes(), b"PART");
        let mut data = vec![0; e.size];
        assert!(read_parts(&mut src.0, &e.parts, &mut data, e.crc));
        assert_eq!(&data[..SECTOR], &[9; SECTOR]);
        assert_eq!(&data[SECTOR..], b"end");
    }

    #[test]
    fn refuses_invalid_offsets_cycles_and_unfinished_sections() {
        let original = plain();
        for at in [
            17 * SECTOR + 84,
            18 * SECTOR + 1,
            ROOT + 6,
            FIRST + 26,
            FIRST + 40 + 33,
        ] {
            let mut bad = original.clone();
            bad[at] ^= 1;
            assert!(Index::parse(&mut source(&bad)).is_none(), "byte {at}");
        }
        for (id, sector, len, flags) in [
            (b"DIR".as_slice(), 20, 2048, 2),
            (b"BAD", 26, 1, 0),
            (b"BAD", 25, 2049, 0),
            (b"BAD", 24, 2048, 128),
            (b"../file", 25, 3, 0),
            (b"..;1", 25, 3, 0),
            (b"X\\Y", 25, 3, 0),
            (b"D:bad", 25, 3, 0),
        ] {
            let mut bad = original.clone();
            bad[FIRST..ROOT + SECTOR].fill(0);
            entry(&mut bad[FIRST..], id, sector, len, flags);
            assert!(
                Index::parse(&mut source(&bad)).is_none(),
                "{id:?} at {sector}"
            );
        }
        assert!(Index::parse(&mut source(&original[..original.len() - 1])).is_none());
    }

    #[test]
    fn rock_ridge_names_follow_bounded_continuations_and_skip_links() {
        let mut disc = plain();
        disc[ROOT..ROOT + SECTOR].fill(0);
        entry(&mut disc[ROOT..], &[0], 20, 2048, 2);
        disc[ROOT] = 42;
        disc[ROOT + 34..][..7].copy_from_slice(b"SP\x07\x01\xbe\xef\x00");
        entry(&mut disc[ROOT + 42..], &[1], 20, 2048, 2);
        let file = ROOT + 76;
        let base = entry(&mut disc[file..], b"ALIAS;1", 25, 3, 0);
        let start = file + base;
        disc[start..][..10].copy_from_slice(b"NM\x0a\x01\x01First");
        let ce = start + 10;
        disc[ce..][..4].copy_from_slice(b"CE\x1c\x01");
        both(&mut disc[ce + 4..], 24);
        both(&mut disc[ce + 12..], 0);
        both(&mut disc[ce + 20..], 10);
        disc[24 * SECTOR..][..10].copy_from_slice(b"NM\x0a\x01\x00 part");
        disc[file] = (base + 38) as u8;
        let link = ce + 28;
        let n = entry(&mut disc[link..], b"LINK;1", 0, 0, 0);
        disc[link + n..][..8].copy_from_slice(b"SL\x08\x01\0\0\x01x");
        disc[link] += 8;
        let result = Index::parse(&mut source(&disc)).unwrap();
        assert_eq!((result.files, result.skipped), (1, 1));
        assert_eq!(result.entries[0].path.as_bytes(), b"First part");
        both(&mut disc[ce + 20..], 28);
        disc.copy_within(ce..ce + 28, 24 * SECTOR);
        assert!(Index::parse(&mut source(&disc)).is_none());
    }

    #[test]
    fn encoded_names_cannot_escape_a_directory() {
        for name in ["..", ".", "X:secret", "a/b", "a\\b", "a\0b"] {
            let bytes: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
            assert!(child(b"dir", &unicode(&bytes).unwrap()).is_none());
        }
        assert!(unicode(&[0xd8, 0]).is_none());
        assert!(unicode(&[1]).is_none());
    }
}
