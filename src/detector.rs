//! Classify a file without allocating or inspecting more than 4 KiB.
use crate::*;
use core::ffi::CStr;

pub(crate) unsafe fn kram_get_basename(path: *mut i8) -> *mut i8 {
    let bytes = CStr::from_ptr(path).to_bytes();
    match bytes.iter().rposition(|&c| matches!(c, b'/' | b'\\')) {
        Some(i) => path.add(i + 1),
        None => path,
    }
}

pub(crate) fn path_extension(path: &[u8]) -> &[u8] {
    match path.iter().rposition(|&c| matches!(c, b'.' | b'/' | b'\\')) {
        Some(i) if path[i] == b'.' => &path[i + 1..],
        _ => &[],
    }
}

pub(crate) unsafe fn kram_get_ext(path: *mut i8) -> *mut i8 {
    let bytes = CStr::from_ptr(path).to_bytes();
    let ext = path_extension(bytes);
    if ext.is_empty() {
        cstr!("")
    } else {
        path.add(bytes.len() - ext.len())
    }
}

/// The last part of a path. On Windows it can follow a drive letter: C:a.zip.
pub(crate) fn file_name(path: &[u8]) -> &[u8] {
    let ends_folder = |c: &u8| matches!(c, b'/' | b'\\') || cfg!(windows) && *c == b':';
    &path[path.iter().rposition(ends_folder).map_or(0, |i| i + 1)..]
}

/// The folder an archive is unpacked into: its name without the extension.
/// Windows drops dots and spaces at the end of a folder name, so do the same.
pub(crate) fn archive_folder(path: &[u8]) -> &[u8] {
    let name = file_name(path);
    let dot = name.iter().rposition(|&c| c == b'.').unwrap_or(name.len());
    match name[..dot].iter().rposition(|c| !matches!(c, b'.' | b' ')) {
        Some(last) => &name[..=last],
        None => name,
    }
}

/// Windows also searches short names: *.zip finds old.zipx as OLD~1.ZIP. It
/// has compared the letters already, so the length is enough to tell.
pub(crate) fn extension_fits(pattern: &[u8], name: &[u8]) -> bool {
    let letters = |s: &[u8]| s.iter().filter(|&&b| b & 0xc0 != 0x80).count();
    let wanted = path_extension(pattern);
    wanted.is_empty()
        || wanted.iter().any(|c| matches!(c, b'*' | b'?'))
        || letters(wanted) == letters(path_extension(name))
}

#[cfg(test)]
#[test]
fn folder_is_named_after_the_archive() {
    for (path, folder) in [
        ("backups/january.zip", "january"),
        ("backups.old\\photos.v2.KRM", "photos.v2"),
        ("backups.old/notes", "notes"),
        ("spaced . .rar", "spaced"),
        (".zip", ".zip"),
        ("...zip", "...zip"),
    ] {
        assert_eq!(archive_folder(path.as_bytes()), folder.as_bytes());
    }
    #[cfg(windows)]
    assert_eq!(archive_folder(b"C:january.zip"), b"january");
}

#[cfg(test)]
#[test]
fn short_names_do_not_widen_a_pattern() {
    let fits = |a: &str, b: &str| extension_fits(a.as_bytes(), b.as_bytes());
    assert!(fits("in\\*.zip", "OLD.ZIP") && fits("*.\u{17e}ip", "a.\u{17d}IP"));
    assert!(fits("*", "a.zipx") && fits("*.*", "notes") && fits("*.z*", "a.zipx"));
    assert!(!fits("*.zip", "a.zipx") && !fits("in.zip/*.zip", "a.zip~") && !fits("*.zip", "zip"));
}

#[cfg(test)]
#[test]
fn extension_stops_at_the_filename() {
    assert_eq!(path_extension(b"files.backup/document"), b"");
    assert_eq!(path_extension(b"files.backup\\document."), b"");
    assert_eq!(path_extension(b"files.backup\\image.v2.KRM"), b"KRM");
    assert_eq!(path_extension(b".hidden"), b"hidden");
    assert_eq!(path_extension(b""), b"");
}

fn probably_text(s: &[u8]) -> bool {
    let mut controls = 0;
    for &byte in s {
        match byte {
            0 => return false,
            1..=8 | 14..=31 => controls += 1,
            _ => {}
        }
    }
    controls * 100 < s.len() * 2
}

fn lines(mut sample: &[u8]) -> impl Iterator<Item = &[u8]> {
    core::iter::from_fn(move || {
        while !sample.is_empty() {
            let line = match crate::util::find_byte(sample, b'\n') {
                Some(i) => {
                    let head = &sample[..i];
                    sample = &sample[i + 1..];
                    head
                }
                None => {
                    let head = sample;
                    sample = &[];
                    head
                }
            };
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if !line.is_empty() {
                return Some(line);
            }
        }
        None
    })
}

fn ndjson(sample: &[u8]) -> bool {
    let mut count = 0;
    for line in lines(sample).take(10) {
        if !line.starts_with(b"{") || !line.ends_with(b"}") {
            return false;
        }
        count += 1;
    }
    count >= 3
}

fn xml(sample: &[u8]) -> bool {
    let start = sample
        .iter()
        .position(|c| !matches!(c, b' ' | b'\t'..=b'\r'))
        .unwrap_or(sample.len());
    let s = &sample[start..];
    if !s.starts_with(b"<") {
        return false;
    }
    s.starts_with(b"<?xml")
        || s.starts_with(b"<html")
        || s.starts_with(b"<!DOCTYPE")
        || s.starts_with(b"<svg")
        || s.windows(2).filter(|w| *w == b"</").nth(2).is_some()
}

fn log(sample: &[u8]) -> bool {
    let (mut total, mut matches) = (0, 0);
    for line in lines(sample).take(8) {
        total += 1;
        if line.len() >= 20
            && line[4] == b'-'
            && line[7] == b'-'
            && matches!(line[10], b'T' | b' ')
            && line[13] == b':'
            && line[16] == b':'
        {
            matches += 1;
        }
    }
    total >= 3 && matches + 1 >= total
}

fn csv(sample: &[u8]) -> bool {
    let mut rows = lines(sample)
        .take(8)
        .map(|line| line.iter().filter(|&&b| b == b',').count());
    let Some(first) = rows.next() else {
        return false;
    };
    if first < 3 {
        return false;
    }
    let mut count = 1;
    for n in rows {
        if n != first {
            return false;
        }
        count += 1;
    }
    count >= 4
}

pub(crate) fn detect(extension: &[u8], data: &[u8]) -> i32 {
    let len = data.len();
    let sample = &data[..len.min(4096)];
    if sample.starts_with(b"\x89PNG\r\n\x1a\n") {
        return DTYPE_PNG;
    }
    if sample.starts_with(b"\xff\xd8\xff") {
        return DTYPE_JPEG;
    }
    if sample.starts_with(b"PK\x03\x04") {
        return DTYPE_ZIP;
    }
    if sample.starts_with(b"\x1f\x8b\x08") {
        return DTYPE_GZIP;
    }
    if sample.starts_with(b"%PDF-") {
        return DTYPE_PDF;
    }
    if sample.starts_with(b"RIFF") && sample.get(8..12) == Some(b"WAVE") {
        return DTYPE_WAV;
    }
    if len >= 54 && sample.starts_with(b"BM") {
        let size = u32::from_le_bytes([sample[2], sample[3], sample[4], sample[5]]) as usize;
        if size == len || (size > 54 && size <= len + 4) {
            return DTYPE_BMP;
        }
    }
    // The longest recognized suffix is "ndjson".
    let mut buf = [0u8; 6];
    let ext = if extension.len() <= buf.len() {
        let s = &mut buf[..extension.len()];
        s.copy_from_slice(extension);
        s.make_ascii_lowercase();
        &*s
    } else {
        &[]
    };
    let mz = sample.starts_with(b"MZ");
    let elf = sample.starts_with(b"\x7fELF");
    if len >= 64 && (elf || (mz && matches!(ext, b"exe" | b"dll" | b"sys" | b"pyd"))) {
        return DTYPE_PE_ELF;
    }
    if len >= 256 && ext == b"f32" && len.is_multiple_of(4) {
        return DTYPE_FLOAT32;
    }
    if len >= 256 && ext == b"f64" && len.is_multiple_of(8) {
        return DTYPE_FLOAT64;
    }
    if !probably_text(sample) {
        return if len >= 256 && (mz || elf) {
            DTYPE_PE_ELF
        } else {
            DTYPE_RAW_BINARY
        };
    }
    // Order matters when a name suggests one type and the contents another.
    if matches!(ext, b"ndjson" | b"jsonl") || ndjson(sample) {
        return DTYPE_NDJSON;
    }
    if matches!(ext, b"csv" | b"tsv") {
        return DTYPE_CSV;
    }
    if matches!(ext, b"xml" | b"html" | b"htm" | b"svg" | b"rels") || xml(sample) {
        return DTYPE_XML_HTML;
    }
    if ext == b"log" || log(sample) {
        return DTYPE_SERVER_LOG;
    }
    match ext {
        b"py" | b"rs" | b"c" | b"h" | b"cpp" | b"hpp" | b"js" | b"ts" | b"java" | b"go" | b"cs"
        | b"sh" | b"ps1" | b"sql" | b"css" | b"toml" | b"yaml" | b"yml" | b"json" => {
            DTYPE_SOURCE_CODE
        }
        _ if csv(sample) => DTYPE_CSV,
        _ => DTYPE_PLAIN_TEXT,
    }
}

#[cfg(test)]
#[test]
fn line_scanner_and_xml_guard_preserve_edge_cases() {
    for sample in [
        &b""[..],
        b"\n",
        b"\r",
        b"\r\n",
        b"a\r\n",
        b"a\nb",
        b"a\n\nb\n",
        b"abc\r",
        b"\n\r\nx\r\n\r\ny",
    ] {
        let actual: alloc::vec::Vec<&[u8]> = lines(sample).collect();
        let expected: alloc::vec::Vec<&[u8]> = sample
            .split(|&c| c == b'\n')
            .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
            .filter(|line| !line.is_empty())
            .collect();
        assert_eq!(actual, expected);
    }
    assert!(xml(b"  \t\r\n<?xml version=\"1.0\"?>"));
    assert!(xml(b"<html lang=\"en\">"));
    assert!(xml(b"<!DOCTYPE html>"));
    assert!(xml(b"<svg viewBox=\"0 0 1 1\">"));
    assert!(xml(b"<a><b><c></c></b></a>"));
    assert!(!xml(b"<a><b></b></a>"));
    assert!(!xml(b"plain text <?xml"));
}
