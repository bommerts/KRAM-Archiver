//! Small files on their way from one archive to another.
//!
//! A conversion used to write every file to a temporary folder, read each one
//! back and delete them all. Windows creates, virus-scans and deletes files
//! one by one, so with thousands of small files that was nearly all of the
//! work. The unpackers still check every file first, but small ones now go
//! one after another into a single scratch file. No other program can read or
//! change it, and Windows deletes it when it is closed, even if the process is
//! killed.
//!
//! Large files still use the folder. So does every file of a conversion with
//! a name that a folder would refuse or change, so the outcome stays the same.
use crate::*;
use alloc::{string::String, vec::Vec};
use core::{
    cell::UnsafeCell,
    ffi::CStr,
    sync::atomic::{
        AtomicPtr,
        Ordering::{Acquire, Relaxed, Release},
    },
};

// Files up to this size go to the scratch file. An unpack worker holds one in
// memory at a time, and there are at most 24 of them.
const SMALL_FILE: usize = 1 << 20;
// Gather files up to this size, so that Windows sees few and large writes.
const GATHER: usize = 1 << 20;
// The largest file on a FAT32 drive. Whatever comes after it uses the folder.
const SCRATCH_LIMIT: u64 = u32::MAX as u64;
const _: () = assert!(SMALL_FILE <= GATHER);

// The conversion that is unpacking now, and its folder. Only the workers of
// that conversion have this exact folder pointer, so any other extraction in
// the process never looks at a Scratch that could be gone by then. A second
// conversion finds the place taken and uses its folder for everything.
static ACTIVE: AtomicPtr<Scratch> = AtomicPtr::new(ptr::null_mut());
static ACTIVE_DIR: AtomicPtr<i8> = AtomicPtr::new(ptr::null_mut());

pub(crate) struct Scratch {
    dir: *mut i8,
    // Null until every name has been checked, and for good if one is unusual.
    file: AtomicPtr<c_void>,
    lock: UnsafeCell<_RTL_SRWLOCK>,
    log: UnsafeCell<Log>,
}

struct Log {
    files: KramInList,
    // The last part of the scratch file, which is still in memory.
    gather: KramBuf,
    written: u64,
    // Never cleared. One lost file would make a wrong archive.
    failed: bool,
    unix_time: u32,
    dos_time: u32,
}

unsafe fn active(dir: *mut i8) -> Option<&'static Scratch> {
    if dir.is_null() || ACTIVE_DIR.load(Relaxed) != dir {
        return None;
    }
    ACTIVE.load(Relaxed).as_ref()
}

unsafe fn ready(dir: *mut i8) -> Option<&'static Scratch> {
    active(dir).filter(|scratch| !scratch.file.load(Relaxed).is_null())
}

impl Scratch {
    pub(crate) unsafe fn new(dir: *mut i8) -> Self {
        // Files in a folder would have the time of the conversion as well.
        let mut now = core::mem::zeroed();
        GetSystemTimeAsFileTime(&mut now);
        Self {
            dir,
            file: AtomicPtr::new(ptr::null_mut()),
            lock: UnsafeCell::new(_RTL_SRWLOCK {
                Ptr: ptr::null_mut(),
            }),
            log: UnsafeCell::new(Log {
                files: core::mem::zeroed(),
                gather: KramBuf::EMPTY,
                written: 0,
                failed: false,
                unix_time: filetime_to_unix(&mut now),
                dos_time: filetime_to_dos(&mut now),
            }),
        }
    }

    // Separate from new, because the workers need the final address.
    pub(crate) fn start(&self) {
        let none = ptr::null_mut();
        if ACTIVE_DIR
            .compare_exchange(none, self.dir, Acquire, Relaxed)
            .is_ok()
        {
            ACTIVE.store(ptr::from_ref(self).cast_mut(), Relaxed);
        }
    }

    fn stop(&self) {
        if ACTIVE.load(Relaxed) == ptr::from_ref(self).cast_mut() {
            ACTIVE.store(ptr::null_mut(), Relaxed);
            ACTIVE_DIR.store(ptr::null_mut(), Release);
        }
    }

    // If this fails, the conversion goes through the folder as before.
    unsafe fn open(&self) {
        const READ_WRITE_DELETE: u32 = 0xC001_0000;
        const CREATE_NEW: u32 = 1;
        // Keep the data in memory rather than on the disk while there is room.
        const TEMPORARY: u32 = 0x100;
        const DELETE_ON_CLOSE: u32 = 0x0400_0000;
        const OVERLAPPED: u32 = 0x4000_0000;
        // Refuse a link with this name instead of writing where it points.
        const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        let mut path = [0i8; 4096];
        let mut wide = [0u16; 4096];
        let n = snprintf!(path.as_mut_ptr(), path.len(), cstr!("%s.tmp"), self.dir);
        if n < 0
            || n as usize >= path.len()
            || !kram_wpath(path.as_mut_ptr(), wide.as_mut_ptr(), wide.len())
        {
            return;
        }
        let data = malloc(GATHER).cast::<u8>();
        if data.is_null() {
            return;
        }
        (*self.log.get()).gather = KramBuf {
            data,
            len: 0,
            cap: GATHER,
        };
        let file = CreateFileW(
            wide.as_mut_ptr(),
            READ_WRITE_DELETE,
            0,
            ptr::null_mut(),
            CREATE_NEW,
            TEMPORARY | DELETE_ON_CLOSE | OVERLAPPED | OPEN_REPARSE_POINT,
            ptr::null_mut(),
        );
        if file != -1isize as *mut c_void {
            self.file.store(file, Relaxed);
        }
    }

    // None if the caller has to write a normal file.
    unsafe fn add(&self, name: *mut i8, path: *mut i8, bytes: &[u8]) -> Option<bool> {
        let crc32 = kram_crc32(bytes.as_ptr().cast_mut(), bytes.len());
        AcquireSRWLockExclusive(self.lock.get());
        let log = &mut *self.log.get();
        let end = log.written + (log.gather.len + bytes.len()) as u64;
        let added = if end > SCRATCH_LIMIT {
            None
        } else {
            Some(log.add(self.file.load(Relaxed), name, path, bytes, crc32))
        };
        ReleaseSRWLockExclusive(self.lock.get());
        if added == Some(false) {
            tell_write_error(self.dir);
        }
        added
    }

    // Call this after the workers have ended. Keep the Scratch until every
    // file on the list has been read back.
    pub(crate) unsafe fn finish(&self, files: &mut KramInList) -> bool {
        self.stop();
        let log = &mut *self.log.get();
        let ok = log.flush(self.file.load(Relaxed));
        if !ok {
            tell_write_error(self.dir);
        }
        buf_free(&mut log.gather);
        *files = core::mem::replace(&mut log.files, core::mem::zeroed());
        ok
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        self.stop();
        unsafe {
            let log = self.log.get_mut();
            kram_in_list_free(&mut log.files);
            buf_free(&mut log.gather);
            let file = *self.file.get_mut();
            if !file.is_null() {
                CloseHandle(file);
            }
        }
    }
}

impl Log {
    unsafe fn add(
        &mut self,
        scratch: *mut c_void,
        name: *mut i8,
        path: *mut i8,
        bytes: &[u8],
        crc32: u32,
    ) -> bool {
        let full = self.gather.len + bytes.len() > self.gather.cap;
        if self.failed || full && !self.flush(scratch) {
            return false;
        }
        let at = self.written + self.gather.len as u64;
        let size = bytes.len() as u64;
        let (unix, dos) = (self.unix_time, self.dos_time);
        let held = malloc(size_of::<KramHeld>()).cast::<KramHeld>();
        if held.is_null() || !in_list_push_ts(&mut self.files, name, path, size, unix, dos) {
            free(held.cast());
            self.failed = true;
            return false;
        }
        held.write(KramHeld { scratch, at, crc32 });
        (*self.files.items.add(self.files.count - 1)).held = held;
        self.gather.append(bytes);
        true
    }

    // The files in a failed write were already accepted, so a later write that
    // works again must not hide it.
    unsafe fn flush(&mut self, scratch: *mut c_void) -> bool {
        if self.failed {
            return false;
        }
        let bytes = self.gather.bytes();
        if !bytes.is_empty() && !write_at(scratch, self.written, bytes) {
            self.failed = true;
            return false;
        }
        self.written += bytes.len() as u64;
        self.gather.len = 0;
        true
    }
}

// A conversion wants to see the names before the first file is unpacked.
pub(crate) unsafe fn scratch_waiting(dir: *mut i8) -> bool {
    active(dir).is_some()
}

// Pass every name, and whether it is a folder, before the first file is
// unpacked. False means that no folder could hold these files either.
pub(crate) unsafe fn scratch_names(
    dir: *mut i8,
    names: &mut dyn Iterator<Item = (*mut i8, bool)>,
) -> bool {
    let Some(scratch) = active(dir) else {
        return true;
    };
    // The length in bytes can only make this check too careful.
    match check_names(strlen(dir) + 1, names) {
        Names::Plain => scratch.open(),
        Names::Unusual => {}
        Names::Clash(name) => {
            fprintf!(
                error_stream(),
                cstr!("Invalid or duplicate archive name: %s\n"),
                name
            );
            return false;
        }
    }
    true
}

// Will write_verified put a file of this size in the scratch file?
pub(crate) unsafe fn scratch_takes(dir: *mut i8, size: u64) -> bool {
    size <= SMALL_FILE as u64 && ready(dir).is_some()
}

// Entries up to this size are decoded in memory instead of to a file.
pub(crate) unsafe fn small_entry_limit(dir: *mut i8) -> u64 {
    if ready(dir).is_some() {
        SMALL_FILE as u64
    } else {
        BUFFERED_ENTRY_LIMIT
    }
}

// The packers only look for files, so a conversion needs no empty folders.
pub(crate) unsafe fn make_entry_folder(dir: *mut i8, path: *mut i8) -> bool {
    dir.is_null() || ready(dir).is_some() || kram_mkdirs_for_file(path) && kram_mkdir(path)
}

// For bytes that have passed every check. path is dir, a separator and the
// name in the archive.
pub(crate) unsafe fn write_verified(dir: *mut i8, path: *mut i8, bytes: &[u8]) -> bool {
    ready(dir)
        .filter(|_| bytes.len() <= SMALL_FILE)
        .and_then(|scratch| scratch.add(path.add(strlen(dir) + 1), path, bytes))
        .unwrap_or_else(|| write_verified_file(path, bytes))
}

enum Names {
    Plain,
    Unusual,
    Clash(*mut i8),
}

// Sorts before every character a plain name can have.
const SEPARATOR: u8 = 1;

fn is_separator(c: &u8) -> bool {
    matches!(c, b'/' | b'\\')
}

// The folder refused a second file with the same name, and a file and a folder
// with the same name. Find those here, with names compared the way NTFS does.
unsafe fn check_names(prefix: usize, names: &mut dyn Iterator<Item = (*mut i8, bool)>) -> Names {
    struct Entry<'a> {
        name: &'a str,
        folder: bool,
        key: (usize, usize),
    }
    let mut keys = String::new();
    let mut entries = Vec::new();
    for (name, folder) in names {
        let Some(name) = plain_name(CStr::from_ptr(name).to_bytes(), folder, prefix) else {
            return Names::Unusual;
        };
        // A capital can take one byte more than the small letter.
        if keys.try_reserve(2 * name.len()).is_err() || entries.try_reserve(1).is_err() {
            return Names::Unusual;
        }
        let start = keys.len();
        for c in name.chars() {
            keys.push(match c {
                '/' | '\\' => SEPARATOR.into(),
                _ => capital(c),
            });
        }
        entries.push(Entry {
            name,
            folder,
            key: (start, keys.len()),
        });
    }
    let key = |entry: &Entry| &keys.as_bytes()[entry.key.0..entry.key.1];
    entries.sort_unstable_by(|a, b| key(a).cmp(key(b)));
    for pair in entries.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let same = common_prefix_len(key(a), key(b));
        // Is a the same name as b, or a folder that b is in?
        let whole = same == key(a).len() && key(b).get(same).is_none_or(|&c| c == SEPARATOR);
        let inside = key(b).len() > same;
        if whole && !(a.folder && (inside || b.folder)) {
            return Names::Clash(b.name.as_ptr().cast_mut().cast());
        }
        // A folder keeps one spelling. If files disagree about it, only a real
        // folder can tell which one it is.
        let shared = key(a)[..same].iter().filter(|&&c| c == SEPARATOR).count();
        if !same_folders(a.name, b.name, shared + usize::from(whole)) {
            return Names::Unusual;
        }
    }
    Names::Plain
}

fn same_folders(a: &str, b: &str, count: usize) -> bool {
    let a = a.as_bytes().split(is_separator).take(count);
    a.eq(b.as_bytes().split(is_separator).take(count))
}

// Gives back the name if a folder would store it exactly like this.
fn plain_name(name: &[u8], folder: bool, prefix: usize) -> Option<&str> {
    // Windows allows 247 characters for a folder. Packing allows 100 levels.
    const MAX_PATH: usize = 247;
    const MAX_DEPTH: usize = 90;
    let end = name.len() - usize::from(folder && name.last().is_some_and(is_separator));
    let text = core::str::from_utf8(&name[..end]).ok()?;
    let parts = || text.as_bytes().split(is_separator);
    (valid_entry_name(text.as_bytes())
        && prefix + text.encode_utf16().count() <= MAX_PATH
        && parts().count() <= MAX_DEPTH
        && parts().all(plain_part))
    .then_some(text)
}

fn plain_part(part: &[u8]) -> bool {
    // LONGNA~1.TXT can be another name for a file with a long name.
    let short = part
        .windows(2)
        .any(|pair| pair[0] == b'~' && pair[1].is_ascii_digit());
    // Devices, with any extension. A port can have a raised 1, 2 or 3.
    let stem = part.split(|&c| c == b'.').next().unwrap_or_default();
    let stem = stem.trim_ascii_end();
    let is = |name: &str| stem.eq_ignore_ascii_case(name.as_bytes());
    let port = stem.split_at_checked(3).is_some_and(|(name, number)| {
        (name.eq_ignore_ascii_case(b"com") || name.eq_ignore_ascii_case(b"lpt"))
            && matches!(number, [b'0'..=b'9'] | [0xc2, 0xb2 | 0xb3 | 0xb9])
    });
    let device = port
        || ["con", "prn", "aux", "nul", "conin$", "conout$"]
            .into_iter()
            .any(is);
    let refused = part
        .iter()
        .any(|&c| c < b' ' || matches!(c, b'<' | b'>' | b'"' | b'|' | b'?' | b'*'));
    !part.is_empty() && part != b"." && !short && !device && !refused
}

// NTFS ignores case by comparing capitals, with this table. It looks at single
// UTF-16 units, so a letter that needs two of them keeps its case.
fn capital(c: char) -> char {
    #[link(name = "ntdll", kind = "raw-dylib")]
    unsafe extern "system" {
        fn RtlUpcaseUnicodeChar(unit: u16) -> u16;
    }
    if c.is_ascii() {
        return c.to_ascii_uppercase();
    }
    u16::try_from(c)
        .ok()
        .and_then(|unit| char::from_u32(unsafe { RtlUpcaseUnicodeChar(unit) }.into()))
        .unwrap_or(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ffi::CString, os::windows::io::AsRawHandle, path::Path};

    // The scratch file sits beside this folder, which itself is not needed.
    fn folder(test: &str) -> CString {
        let name = format!("kram-scratch-{}-{test}", std::process::id());
        let path = std::env::temp_dir().join(name);
        CString::new(path.to_str().unwrap()).unwrap()
    }

    unsafe fn open(dir: &CString) -> Scratch {
        let scratch = Scratch::new(dir.as_ptr().cast_mut());
        scratch.open();
        assert!(!scratch.file.load(Relaxed).is_null());
        scratch
    }

    fn exists(dir: &CString) -> bool {
        Path::new(&format!("{}.tmp", dir.to_str().unwrap())).exists()
    }

    // An early version missed the first case. It made an archive with wrong
    // bytes in it and reported success.
    #[test]
    fn a_failed_write_is_never_forgotten() {
        let dir = folder("failed");
        let read_only = std::fs::File::open("Cargo.toml").unwrap();
        let broken = read_only.as_raw_handle().cast();
        for last_write in [false, true] {
            unsafe {
                let scratch = open(&dir);
                let working = scratch.file.load(Relaxed);
                let (a, b, c) = (cstr!("a"), cstr!("b"), cstr!("c"));
                assert_eq!(scratch.add(a, a, &vec![7; GATHER]), Some(true));
                scratch.file.store(broken, Relaxed);
                if !last_write {
                    // This needs room, so the bytes of a are written and lost.
                    assert_eq!(scratch.add(b, b, b"b"), Some(false));
                    scratch.file.store(working, Relaxed);
                    assert_eq!(scratch.add(c, c, b"c"), Some(false));
                }
                let mut files = core::mem::zeroed();
                assert!(!scratch.finish(&mut files));
                scratch.file.store(working, Relaxed);
                assert!(!scratch.finish(&mut core::mem::zeroed()));
                kram_in_list_free(&mut files);
            }
            assert!(!exists(&dir));
        }
    }

    #[test]
    fn stored_files_come_back_checked() {
        let dir = folder("stored");
        let sizes = [0, 1, GATHER - 1, 0, 70_000, SMALL_FILE, 3, GATHER - 2, 5];
        let bytes =
            |i: usize| -> Vec<u8> { (0..sizes[i]).map(|k| (k * 7 / 5 + i) as u8).collect() };
        unsafe {
            let scratch = open(&dir);
            for i in 0..sizes.len() {
                let name = CString::new(format!("dir/{i}")).unwrap();
                let name = name.as_ptr().cast_mut();
                assert_eq!(scratch.add(name, name, &bytes(i)), Some(true));
            }
            // A file that no longer fits is left to the caller.
            let log = &mut *scratch.log.get();
            let written = core::mem::replace(&mut log.written, SCRATCH_LIMIT);
            assert_eq!(scratch.add(cstr!("x"), cstr!("x"), b"x"), None);
            log.written = written;
            let mut files: KramInList = core::mem::zeroed();
            assert!(scratch.finish(&mut files));
            assert!(exists(&dir));
            assert_eq!(files.count, sizes.len());
            for i in 0..sizes.len() {
                let file = &*files.items.add(i);
                let mut out = KramBuf::EMPTY;
                assert!(read_input(file, &mut out));
                assert!(out.bytes() == bytes(i), "file {i}");
                buf_free(&mut out);
                if sizes[i] != 0 {
                    // Bytes that are not the checked ones must not be packed.
                    (*file.held).at += 1;
                    assert!(!read_input(file, &mut out));
                    assert!(out.data.is_null());
                }
            }
            kram_in_list_free(&mut files);
        }
        assert!(!exists(&dir));
    }

    #[test]
    fn names_are_compared_like_a_folder_does() {
        // A final slash marks a folder. "file:" makes it a file all the same.
        let check = |list: &[u8]| {
            let names: Vec<_> = list
                .split(|&c| c == b'&')
                .map(|name| {
                    let file = name.strip_prefix(b"file:");
                    let folder = file.is_none() && name.ends_with(b"/");
                    (CString::new(file.unwrap_or(name)).unwrap(), folder)
                })
                .collect();
            let mut names = names
                .iter()
                .map(|(name, folder)| (name.as_ptr().cast_mut(), *folder));
            match unsafe { check_names(60, &mut names) } {
                Names::Plain => "plain",
                Names::Unusual => "unusual",
                Names::Clash(_) => "clash",
            }
        };
        let plain = [
            "b&b2&a/&a/b&a-b&a\\c&a/d/&a/d/e&a/",
            "~$report.docx&a~b&x~&com10&auxiliary.c&lpt&com.txt&.git",
            "\u{c4}/x&\u{c4}/y&\u{4e2d}\u{6587}/1&\u{1f600}&e\u{301}",
            // Letters that a folder does keep apart.
            "\u{df}&ss&\u{131}&i&\u{212a}&k&\u{1c6}&\u{1c5}&\u{10428}&\u{10400}",
            &"x".repeat(187),
        ];
        let clash = [
            "a&b&a",
            "a.txt&A.TXT",
            "d/a&D\\a",
            "\u{e9}&\u{c9}",
            "\u{1c6}&x&\u{1c4}",
            "a&a/",
            "a/&a",
            "a&a-b&a/b",
            "a/b/c&a.b&A",
            "a/b/&a/b",
        ];
        let unusual = [
            // Only a real folder can tell which spelling wins.
            "Dir/a&dir/b",
            "Dir/&dir/b",
            "a/Dir/x&a/dir-2/x&a/dir/y",
            "\u{c9}/a&\u{e9}/b",
            // A folder refuses these, or stores them under another name.
            "",
            "/",
            "a//",
            "file:a/",
            "../a",
            ".",
            "./a",
            "a/./b",
            "a.",
            "a /b",
            "c:a",
            "a?",
            "a|b/c",
            "a\tb",
            "a\"b",
            "LONGNA~1.TXT",
            "aux",
            "x/Nul.txt",
            "com1 .c",
            "LPT\u{b2}",
            "conin$",
            &"x".repeat(188),
            &("d/".repeat(90) + "x"),
        ];
        for (names, expected) in [
            (&plain[..], "plain"),
            (&clash[..], "clash"),
            (&unusual[..], "unusual"),
        ] {
            for list in names {
                assert_eq!(check(list.as_bytes()), expected, "{list:?}");
            }
        }
        assert_eq!(check(b"\xff"), "unusual");
    }
}
