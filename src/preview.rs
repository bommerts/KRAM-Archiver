use crate::*;
use alloc::boxed::Box;

// What one desktop preview leaves for the next. The archive is closed in
// between, so other programs can still rename, replace or delete it.
struct PreviewSession {
    stamp: Option<FileStamp>,
    krm: Reader,
    solid: Option<Box<RarSolid>>,
}

impl Drop for PreviewSession {
    fn drop(&mut self) {
        unsafe { reader_close(&raw mut self.krm) };
    }
}

// The desktop only holds the pointer. A null pointer is an empty option.
type Slot = Option<Box<PreviewSession>>;

// How much a session can keep. 80 MiB hold the largest solid KRAM archive, or
// a 64 MiB RAR dictionary with its headers. With little free memory, the limit
// is an eighth of it, but at least 32 MiB.
pub(crate) unsafe fn kram_preview_limit() -> u64 {
    u64::from(kram_work_mib(80)) << 20
}

// Read one listed entry. As long as the archive is the listed file, go
// straight to the entry. This also tells entries with equal names apart.
// If held is set, out still has this entry from the previous call.
pub(crate) unsafe fn kram_preview_read(
    session: *mut *mut c_void,
    path: *mut i8,
    at: *const KramPreviewAt,
    held: bool,
    stop: *const i32,
    out: *mut KramBuf,
) -> bool {
    let (slot, at) = (&mut *session.cast::<Slot>(), &*at);
    let fp = kram_open_read(path);
    if fp.is_null() {
        *slot = None;
        buf_free(out);
        return false;
    }
    let stamp = file_stamp(fp);
    // Nothing kept from another file is of any use.
    let kept = slot.take().filter(|s| stamp.is_some() && s.stamp == stamp);
    if held && kept.is_some() {
        *slot = kept;
        fclose(fp);
        return true;
    }
    buf_free(out);
    let s = slot.insert(kept.unwrap_or_else(|| {
        Box::new(PreviewSession {
            stamp,
            krm: Reader::default(),
            solid: None,
        })
    }));
    if at.fmt == ARC_FMT_KRM {
        return kram_preview_krm(&raw mut s.krm, path, fp, stamp, &at.entry, stop, out);
    }
    if stamp != Some(at.stamp) {
        // The archive changed after it was listed. Search it by name.
        fclose(fp);
        s.stamp = None;
        return kram_arc_extract_one(path, at.entry.path, out);
    }
    let mut input: KramInput = core::mem::zeroed();
    if !kram_input_open_file(&raw mut input, fp) {
        return false;
    }
    input.stop = stop;
    let ok = match at.fmt {
        ARC_FMT_ZIP => zip_read_listed(path, &raw mut input, at, out),
        ARC_FMT_RAR => rar_read_listed(&mut s.solid, path, &raw mut input, &at.entry, out),
        ARC_FMT_ARJ => arj_read_listed(path, &raw mut input, &at.entry, out),
        ARC_FMT_ISO => iso_read_listed(path, &mut input, &at.entry, out),
        _ => false,
    };
    kram_input_close(&raw mut input);
    ok
}

// Called after some time without a preview. A few decoded blocks can stay.
pub(crate) unsafe fn kram_preview_trim(session: *mut *mut c_void) {
    if let Some(s) = &mut *session.cast::<Slot>() {
        s.solid = None;
        reader_trim(&raw mut s.krm, 12 << 20);
    }
}

pub(crate) unsafe fn kram_preview_close(session: *mut *mut c_void) {
    *session.cast::<Slot>() = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::{AtomicUsize, Ordering};
    use std::{ffi::CString, fs, path::PathBuf};

    const FORMATS: [i32; 4] = [ARC_FMT_ZIP, ARC_FMT_RAR, ARC_FMT_ARJ, ARC_FMT_KRM];

    fn c_path(path: PathBuf) -> CString {
        CString::new(path.to_str().unwrap()).unwrap()
    }

    fn crc(bytes: &[u8]) -> [u8; 4] {
        unsafe { kram_crc32(bytes.as_ptr().cast_mut(), bytes.len()) }.to_le_bytes()
    }

    // Everything the desktop has for one open archive, in a folder of its own.
    struct Desktop {
        dir: PathBuf,
        path: CString,
        listing: KramArcListing,
        session: *mut c_void,
        stop: i32,
    }

    impl Desktop {
        unsafe fn new(fmt: i32, files: &[(&str, &[u8])]) -> Self {
            static COUNT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "kram-preview-{}-{}",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            let mut desktop = Self {
                path: c_path(dir.join("archive")),
                dir,
                listing: core::mem::zeroed(),
                session: ptr::null_mut(),
                stop: 0,
            };
            desktop.pack(fmt, files);
            desktop.list();
            desktop
        }

        fn archive(&self) -> PathBuf {
            self.dir.join("archive")
        }

        unsafe fn pack(&self, fmt: i32, files: &[(&str, &[u8])]) {
            let paths: Vec<_> = files
                .iter()
                .map(|(name, data)| {
                    fs::write(self.dir.join(name), data).unwrap();
                    c_path(self.dir.join(name))
                })
                .collect();
            let paths: Vec<_> = paths.iter().map(|p| p.as_ptr().cast_mut()).collect();
            assert!(kram_arc_pack_multi(
                &paths,
                self.path.as_ptr().cast_mut(),
                fmt,
                MODE_FAST,
                ptr::null_mut(),
                ptr::null_mut(),
                true,
            ));
        }

        // Write an edited archive in place. Files written within one step of the
        // clock, up to 16 ms, get the same times. Nobody edits an archive that
        // soon after its preview, but a test does.
        fn rewrite(&self, data: &[u8]) {
            let time = || fs::metadata(self.archive()).unwrap().modified().unwrap();
            let old = time();
            while time() == old {
                std::thread::sleep(core::time::Duration::from_millis(1));
                fs::write(self.archive(), data).unwrap();
            }
        }

        unsafe fn list(&mut self) {
            kram_arc_listing_free(&raw mut self.listing);
            assert!(kram_arc_list(
                self.path.as_ptr().cast_mut(),
                &raw mut self.listing
            ));
        }

        unsafe fn entries(&self) -> &[KramListEntry] {
            core::slice::from_raw_parts(self.listing.entries, self.listing.n_entries)
        }

        unsafe fn find(&self, name: &str) -> usize {
            self.entries()
                .iter()
                .position(|e| core::ffi::CStr::from_ptr(e.path).to_bytes() == name.as_bytes())
                .unwrap()
        }

        unsafe fn read(&mut self, i: usize) -> Option<Vec<u8>> {
            let at = KramPreviewAt {
                fmt: self.listing.fmt,
                stamp: self.listing.stamp,
                data_end: self.listing.data_end,
                entry: self.entries()[i],
            };
            let mut data = KramBuf::EMPTY;
            let ok = kram_preview_read(
                &raw mut self.session,
                self.path.as_ptr().cast_mut(),
                &at,
                false,
                &self.stop,
                &raw mut data,
            );
            let bytes = data.bytes().to_vec();
            buf_free(&raw mut data);
            ok.then_some(bytes)
        }

        unsafe fn session(&mut self) -> &mut PreviewSession {
            &mut *self.session.cast::<PreviewSession>()
        }
    }

    impl Drop for Desktop {
        fn drop(&mut self) {
            unsafe {
                kram_preview_close(&raw mut self.session);
                kram_arc_listing_free(&raw mut self.listing);
            }
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    // Change bytes in a file header and correct its checksum. A RAR header
    // starts with it, an ARJ header ends with it, and a ZIP header has none.
    fn patch(data: &mut [u8], fmt: i32, at: usize, new: &[u8]) {
        let (body, sum) = match fmt {
            ARC_FMT_RAR => {
                let header = |p: usize| p + 4..p + 5 + usize::from(data[p + 4]);
                let p = (0..at)
                    .rev()
                    .filter(|&p| header(p).end > at && header(p).end <= data.len())
                    .find(|&p| data[p..p + 4] == crc(&data[header(p)]))
                    .unwrap();
                (header(p), p)
            }
            ARC_FMT_ARJ => {
                let p = data[..at]
                    .windows(2)
                    .rposition(|w| w == [0x60, 0xea])
                    .unwrap();
                let end = p + 4 + usize::from(u16::from_le_bytes([data[p + 2], data[p + 3]]));
                (p + 4..end, end)
            }
            _ => (0..0, 0),
        };
        data[at..at + new.len()].copy_from_slice(new);
        if !body.is_empty() {
            let new = crc(&data[body]);
            data[sum..sum + 4].copy_from_slice(&new);
        }
    }

    unsafe fn rename(desktop: &mut Desktop, fmt: i32, names: &[(&str, &str)]) {
        let mut data = fs::read(desktop.archive()).unwrap();
        if fmt == ARC_FMT_KRM {
            // The session has the manifest after a preview.
            assert!(desktop.read(0).is_some());
            let krm = &mut desktop.session().krm;
            for f in &mut krm.man.files {
                let new = names.iter().find(|n| n.0.as_bytes() == f.path.to_bytes());
                f.path = CString::new(new.unwrap().1).unwrap();
            }
            let mut manifest = KramBuf::EMPTY;
            manifest_encode(&krm.man, &raw mut manifest);
            data = [
                b"KRAM\x02\0\0",
                (manifest.len as u32).to_le_bytes().as_slice(),
                manifest.bytes(),
                &data[krm.payload as usize..],
            ]
            .concat();
            buf_free(&raw mut manifest);
            kram_preview_close(&raw mut desktop.session);
        } else {
            for (old, new) in names {
                for at in 0..data.len() - old.len() {
                    if data[at..].starts_with(old.as_bytes()) {
                        patch(&mut data, fmt, at, new.as_bytes());
                    }
                }
            }
        }
        fs::write(desktop.archive(), data).unwrap();
    }

    // Names can repeat, or differ only in case. A row must show its own file
    // and not the first one with that name.
    #[test]
    fn equal_names_show_their_own_files() {
        let files = [
            ("1.txt", b"one".as_slice()),
            ("2.txt", b"second"),
            ("3.txt", b"the third"),
        ];
        for fmt in FORMATS {
            unsafe {
                let mut desktop = Desktop::new(fmt, &files);
                let rows = files.map(|(name, data)| (desktop.find(name), data));
                rename(
                    &mut desktop,
                    fmt,
                    &[("1.txt", "a.txt"), ("2.txt", "A.txt"), ("3.txt", "a.txt")],
                );
                desktop.list();
                assert_eq!(desktop.entries().len(), 3);
                for (i, data) in [rows[2], rows[0], rows[1], rows[2]] {
                    assert_eq!(desktop.read(i).as_deref(), Some(data), "format {fmt}");
                }
            }
        }
    }

    // Nothing keeps the archive open between two previews. Other programs can
    // replace or edit it, and the positions in the old listing are then wrong.
    #[test]
    fn changed_archives_are_noticed() {
        let old = [("a.txt", b"old text".as_slice()), ("b.txt", b"no change")];
        let new = [
            ("0.txt", [7; 5000].as_slice()),
            ("a.txt", b"new text"),
            ("b.txt", b"no change"),
        ];
        for fmt in FORMATS.into_iter().chain([ARC_FMT_ISO]) {
            for in_place in [false, true] {
                unsafe {
                    let mut desktop = Desktop::new(fmt, &old);
                    let (a, b) = (desktop.find("a.txt"), desktop.find("b.txt"));
                    assert_eq!(desktop.read(a).unwrap(), b"old text");
                    assert_eq!(desktop.read(b).unwrap(), b"no change");

                    let archive = desktop.archive();
                    if in_place {
                        // Not even the date tells that this is another archive.
                        let date = fs::metadata(&archive).unwrap().modified().unwrap();
                        let other = Desktop::new(fmt, &new);
                        fs::write(&archive, fs::read(other.archive()).unwrap()).unwrap();
                        let file = fs::File::options().write(true).open(&archive).unwrap();
                        file.set_modified(date).unwrap();
                    } else {
                        fs::remove_file(&archive).unwrap();
                        desktop.pack(fmt, &new);
                    }
                    // A KRAM listing has a checksum of the old text.
                    let text = (fmt != ARC_FMT_KRM).then_some(b"new text".as_slice());
                    assert_eq!(desktop.read(a).as_deref(), text, "format {fmt}");
                    assert_eq!(desktop.read(b).unwrap(), b"no change");

                    fs::remove_file(&archive).unwrap();
                    assert!(desktop.read(b).is_none());
                }
            }
        }
    }

    #[test]
    fn damaged_and_encrypted_files_are_refused() {
        let text = b"A few words that every format can compress. ".repeat(200);
        for fmt in FORMATS {
            unsafe {
                let mut desktop = Desktop::new(fmt, &[("text", &text), ("other", b"fine")]);
                let i = desktop.find("text");
                assert_eq!(desktop.read(i).unwrap(), text);
                let whole = fs::read(desktop.archive()).unwrap();
                let entry = desktop.entries()[i];
                assert!(entry.packed_size < entry.raw_size);

                // One wrong bit in the packed data
                let mut data = whole.clone();
                let at = match fmt {
                    ARC_FMT_KRM => data.len() - 1,
                    ARC_FMT_ZIP => entry.offset as usize + 34 + entry.packed_size as usize / 2,
                    _ => entry.offset as usize + entry.packed_size as usize / 2,
                };
                data[at] ^= 16;
                desktop.rewrite(&data);
                desktop.list();
                assert!(desktop.read(i).is_none(), "format {fmt}");
                if fmt != ARC_FMT_KRM {
                    let other = desktop.find("other");
                    assert_eq!(desktop.read(other).unwrap(), b"fine");
                }

                // The encryption flag alone, with data that is still readable
                let mut data = whole;
                match fmt {
                    ARC_FMT_ZIP => {
                        for at in 0..data.len() - 4 {
                            if data[at..].starts_with(b"PK\x01\x02") {
                                data[at + 8] |= 1;
                            }
                        }
                    }
                    ARC_FMT_ARJ => {
                        let name = data.windows(5).position(|w| w == b"text\0").unwrap();
                        let flags = data[name - 26] | 1;
                        patch(&mut data, fmt, name - 26, &[flags]);
                    }
                    _ => continue,
                }
                desktop.rewrite(&data);
                desktop.list();
                assert!(desktop.read(i).is_none(), "format {fmt}");
            }
        }
    }

    #[test]
    fn iso_preview_checks_crc_and_preserves_unicode() {
        unsafe {
            let name = "Café 東京.txt";
            let mut desktop = Desktop::new(ARC_FMT_ISO, &[(name, b"hello"), ("zero", b"")]);
            let i = desktop.find(name);
            assert_eq!(desktop.read(i).unwrap(), b"hello");
            assert_eq!(desktop.read(desktop.find("zero")).unwrap(), b"");
            let mut image = fs::read(desktop.archive()).unwrap();
            image[desktop.entries()[i].offset as usize] ^= 1;
            desktop.rewrite(&image);
            desktop.list();
            assert!(desktop.read(i).is_none());
        }
    }

    // A solid block takes long to decode, so the next preview uses it again.
    #[test]
    fn decoded_blocks_stay_until_the_session_is_idle() {
        // Random letters pack well enough and are never stored as a table.
        let text = |mut seed: u32| -> Vec<u8> {
            core::iter::repeat_with(|| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                b'a' + (seed >> 28) as u8
            })
            .take(7 << 20)
            .collect()
        };
        let files = [text(1), text(2), text(3)];
        unsafe {
            let mut desktop = Desktop::new(
                ARC_FMT_KRM,
                &[("1.txt", &files[0]), ("2.txt", &files[1]), ("3.txt", &files[2])],
            );
            let rows = ["1.txt", "2.txt", "3.txt"].map(|name| desktop.find(name));
            for (i, data) in rows.into_iter().zip(&files) {
                assert!(desktop.read(i).as_ref() == Some(data));
            }
            let held = desktop.session().krm.held;
            assert!(held > 20 << 20 && held <= kram_preview_limit(), "{held}");
            // A stopped preview loads nothing. It can only use what is there.
            desktop.stop = 1;
            assert!(desktop.read(rows[1]).as_ref() == Some(&files[1]));
            kram_preview_trim(&raw mut desktop.session);
            assert_eq!(desktop.session().krm.held, 0);
            assert!(desktop.read(rows[1]).is_none());
            desktop.stop = 0;
            assert!(desktop.read(rows[1]).as_ref() == Some(&files[1]));
        }
    }

    #[test]
    fn stopped_previews_can_start_again() {
        for fmt in FORMATS.into_iter().chain([ARC_FMT_ISO]) {
            unsafe {
                let mut desktop = Desktop::new(fmt, &[("a", b"first"), ("b", b"second")]);
                let (a, b) = (desktop.find("a"), desktop.find("b"));
                desktop.stop = 1;
                assert!(desktop.read(b).is_none(), "format {fmt}");
                desktop.stop = 0;
                assert_eq!(desktop.read(b).unwrap(), b"second", "format {fmt}");
                assert_eq!(desktop.read(a).unwrap(), b"first", "format {fmt}");
            }
        }
    }
}
