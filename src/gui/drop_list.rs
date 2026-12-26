//! Read the paths of a file drop, for the window and the Explorer extension.
use crate::*;

const LONGEST_PATH: usize = 4096;

// A drop is a DROPFILES header and then the paths. Each path ends with a zero
// and one more zero ends the list. Another program wrote it, so check the
// header, every path and the end of the list against the size of the block.
// Returns the paths with their zeros, or None for anything out of the ordinary.
fn path_list(block: &[u8], count: u32) -> Option<&[u16]> {
    let (skipped, block, _) = unsafe { block.align_to::<u16>() };
    let (header, text) = block.split_first_chunk::<10>()?;
    // The paths follow the header (pFiles is 20) and are UTF-16 (fWide is set).
    // Windows reads any other list byte by byte.
    if !skipped.is_empty() || header[..2] != [20, 0] || header[8..] == [0, 0] {
        return None;
    }
    let (mut end, mut found) = (0, 0);
    loop {
        match text[end..].iter().position(|&c| c == 0)? {
            0 => break,
            n if n > LONGEST_PATH => return None,
            n => end += n + 1,
        }
        found += 1;
    }
    (found == count as usize).then_some(&text[..end])
}

// Give each dropped path, with its ending zero, to `take` until it returns
// false. Returns whether all of them were read and taken.
pub(crate) unsafe fn each_dropped_path(
    hdrop: *mut HDROP__,
    count: u32,
    mut take: impl FnMut(&[u16]) -> bool,
) -> bool {
    // DragQueryFileW starts over at the first path on every call. Asking for
    // one path after another gets very slow, so walk the list just once.
    let block: *mut u8 = GlobalLock(hdrop).cast::<u8>();
    if !block.is_null() {
        let block = core::slice::from_raw_parts(block, GlobalSize(hdrop));
        let taken =
            path_list(block, count).map(|list| list.split_inclusive(|&c| c == 0).all(&mut take));
        GlobalUnlock(hdrop);
        if let Some(taken) = taken {
            return taken;
        }
    }
    // Let Windows read unusual lists, such as those of programs without Unicode.
    let mut path: [u16; LONGEST_PATH + 1] = [0; LONGEST_PATH + 1];
    for i in 0..count {
        let need: usize = DragQueryFileW(hdrop, i, ptr::null_mut::<u16>(), 0u32) as usize;
        if need == 0
            || need > LONGEST_PATH
            || DragQueryFileW(hdrop, i, path.as_mut_ptr(), path.len() as u32) as usize != need
            || !take(&path[..=need])
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalFree(block: *mut c_void) -> *mut c_void;
    }

    // The same movable block that Explorer hands over.
    struct TestDrop(*mut HDROP__);
    impl TestDrop {
        fn new(block: &[u16]) -> Self {
            unsafe {
                let handle = GlobalAlloc(2, size_of_val(block));
                memcpy(
                    GlobalLock(handle),
                    block.as_ptr().cast(),
                    size_of_val(block),
                );
                GlobalUnlock(handle);
                Self(handle)
            }
        }
        fn count(&self) -> u32 {
            unsafe { DragQueryFileW(self.0, u32::MAX, ptr::null_mut(), 0) }
        }
        fn paths(&self) -> Option<Vec<String>> {
            let mut paths = vec![];
            let all = unsafe {
                each_dropped_path(self.0, self.count(), |path| {
                    let (zero, text) = path.split_last().unwrap();
                    assert_eq!(*zero, 0);
                    paths.push(String::from_utf16(text).unwrap());
                    true
                })
            };
            all.then_some(paths)
        }
    }
    impl Drop for TestDrop {
        fn drop(&mut self) {
            unsafe { GlobalFree(self.0) };
        }
    }

    fn block(paths: &[&str]) -> Vec<u16> {
        let mut block = vec![20, 0, 0, 0, 0, 0, 0, 0, 1, 0];
        for path in paths {
            block.extend(path.encode_utf16());
            block.push(0);
        }
        block.push(0);
        block
    }
    fn bytes(block: &[u16]) -> &[u8] {
        unsafe { block.align_to::<u8>().1 }
    }

    #[test]
    fn reads_what_windows_reads() {
        let longest = format!(r"\\?\C:\{}", "x".repeat(LONGEST_PATH - 7));
        let paths = [
            r"C:\Photos\IMG_0001.jpg",
            r"\\server\share\Łódź 本 🎵.zip",
            r"C:\",
            &longest,
        ];
        for count in 0..=paths.len() {
            let mut list = block(&paths[..count]);
            // Windows may round up the size of the block. Ignore what follows.
            list.extend([b'x' as u16, 0, b'y' as u16]);
            assert!(path_list(bytes(&list), count as u32).is_some());
            let list = TestDrop::new(&list);
            assert_eq!(list.count(), count as u32);
            assert_eq!(list.paths().unwrap(), paths[..count]);
            for (i, path) in paths[..count].iter().enumerate() {
                let mut text = [0u16; LONGEST_PATH + 1];
                let n = unsafe {
                    DragQueryFileW(list.0, i as u32, text.as_mut_ptr(), text.len() as u32)
                };
                assert_eq!(String::from_utf16(&text[..n as usize]).unwrap(), *path);
            }
        }
    }

    #[test]
    fn refuses_damaged_lists() {
        let good = block(&[r"C:\a.zip", r"C:\folder\b.txt"]);
        assert!(path_list(bytes(&good), 2).is_some());
        // Without its last byte the list has no end, and so on down to nothing.
        for size in 0..bytes(&good).len() {
            assert!(path_list(&bytes(&good)[..size], 2).is_none(), "{size}");
        }
        for count in [0, 1, 3, u32::MAX] {
            assert!(path_list(bytes(&good), count).is_none());
        }
        let changed = |at: usize, value: u32| {
            let mut list = good.clone();
            list[at] = value as u16;
            list[at + 1] = (value >> 16) as u16;
            path_list(bytes(&list), 2).is_none()
        };
        // Not UTF-16, then lists that start too early, late, uneven or outside.
        assert!(changed(8, 0));
        let size = bytes(&good).len() as u32;
        for start in [0, 18, 21, 22, size - 2, size, u32::MAX] {
            assert!(changed(0, start), "{start}");
        }
        assert!(path_list(&bytes(&good)[1..], 2).is_none());
        let too_long = format!(r"C:\{}", "x".repeat(LONGEST_PATH - 2));
        assert!(path_list(bytes(&block(&[&too_long])), 1).is_none());
        assert!(TestDrop::new(&block(&[&too_long])).paths().is_none());
    }

    #[test]
    fn windows_reads_lists_without_unicode() {
        let mut list = vec![20u8, 0, 0, 0];
        list.resize(20, 0);
        list.extend(b"C:\\one.zip\0C:\\two.txt\0\0\0");
        let list: Vec<u16> = list
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        assert!(path_list(bytes(&list), 2).is_none());
        let list = TestDrop::new(&list);
        assert_eq!(list.paths().unwrap(), [r"C:\one.zip", r"C:\two.txt"]);
    }

    #[test]
    fn stops_when_told() {
        for wide in [1, 0] {
            let mut list = block(&["a", "b", "c"]);
            // As single bytes this reads "a", then nothing.
            list[8] = wide;
            let list = TestDrop::new(&list);
            let mut seen = 0;
            let all = unsafe {
                each_dropped_path(list.0, list.count(), |_| {
                    seen += 1;
                    false
                })
            };
            assert_eq!((all, seen), (false, 1));
        }
    }

    #[test]
    fn window_takes_every_path_or_none() {
        let dropped = |paths: &[&str]| unsafe {
            let drop = TestDrop::new(&block(paths));
            let list = collect_dropped_paths(drop.0, drop.count());
            if list.is_null() {
                return None;
            }
            let mut names = vec![];
            for i in 0..paths.len() {
                let path = *list.add(i);
                let name = core::ffi::CStr::from_ptr(path);
                names.push(name.to_str().unwrap().to_owned());
                free(path.cast());
            }
            free(list.cast());
            Some(names)
        };
        // The window has room for 1,023 characters.
        let longest = format!(r"C:\{}", "x".repeat(1020));
        let mut paths = vec![
            r"C:\one.zip",
            r"\\server\share\Łódź 本 🎵.txt",
            &longest,
            r"C:\",
        ];
        assert_eq!(dropped(&paths).unwrap(), paths);
        let too_long = format!("{longest}x");
        paths.insert(1, &too_long);
        assert!(dropped(&paths).is_none());
    }
}
