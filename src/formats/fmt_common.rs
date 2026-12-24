use crate::*;
const KRAM_MAX_FILES: u32 = 500000;
const KRAM_PATH_CAP: i32 = 4096;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct HuffNode {
    pub(crate) weight: u64,
    pub(crate) left: i32,
    pub(crate) right: i32,
    pub(crate) sym: i32,
}

pub(crate) unsafe fn kram_input_open(input: *mut KramInput, path: *mut i8) -> bool {
    *input = core::mem::zeroed();
    let file = kram_open_read(path);
    if file.is_null() {
        return false;
    }
    (*input).fp = file;
    if _fseeki64(file, 0, 2) == 0 {
        let size = _ftelli64(file);
        if size > 0 {
            (*input).len = size as usize;
            (*input).cache = malloc((size as usize).min(KRAM_HEADER_WINDOW as usize)).cast();
            if !(*input).cache.is_null() {
                return true;
            }
        }
    }
    kram_input_close(input);
    false
}

pub(crate) unsafe fn kram_input_close(input: *mut KramInput) {
    let old = input.replace(core::mem::zeroed());
    #[cfg(windows)]
    if !old.offsets.is_null() {
        CloseHandle(old.offsets);
    }
    if !old.fp.is_null() {
        fclose(old.fp);
    }
    free(old.cache.cast());
}

// During worker batches the header window is immutable. Each reader has
// an independent file offset, with the locked stream as a fallback for
// handles that cannot be reopened for overlapped reads.
pub(crate) unsafe fn kram_input_read(
    input: *mut KramInput,
    offset: usize,
    dst: *mut c_void,
    n: usize,
) -> bool {
    let source = &*input;
    if offset > source.len || n > source.len - offset {
        return false;
    }
    if n == 0 {
        return true;
    }
    if offset >= source.first && offset + n <= source.end {
        ptr::copy_nonoverlapping(source.cache.add(offset - source.first), dst.cast(), n);
        return true;
    }
    #[cfg(windows)]
    if !source.offsets.is_null() && read_at(source.offsets, offset as u64, dst.cast(), n) {
        return true;
    }
    #[cfg(target_os = "linux")]
    if read_at(fileno(source.fp), offset as u64, dst.cast(), n) {
        return true;
    }
    _lock_file(source.fp);
    let ok = _fseeki64_nolock(source.fp, offset as i64, 0) == 0
        && _fread_nolock(dst, 1, n, source.fp) == n;
    _unlock_file(source.fp);
    ok
}

pub(crate) unsafe fn kram_input_view(input: *mut KramInput, offset: usize, n: usize) -> *mut u8 {
    let cap = KRAM_HEADER_WINDOW as usize;
    if n > cap || offset > (*input).len || n > (*input).len - offset {
        return ptr::null_mut();
    }
    if offset < (*input).first || offset + n > (*input).end {
        let size = ((*input).len - offset).min(cap);
        if !kram_input_read(input, offset, (*input).cache.cast(), size) {
            return ptr::null_mut();
        }
        (*input).first = offset;
        (*input).end = offset + size;
    }
    (*input).cache.add(offset - (*input).first)
}

pub(crate) unsafe fn kram_input_prefetch(input: *mut KramInput, entries: usize) {
    let len = (*input).len;
    if (*input).first == 0 && (*input).end == len {
        return;
    }
    // Hundreds of tiny requests cost more than a single bounded read.
    if entries >= 64
        && len <= 8192 * entries
        && len <= 8 * 1024 * 1024
        && len <= (kram_format_budget(128) / 16) as usize
    {
        let data = malloc(len);
        if !data.is_null() {
            if kram_input_read(input, 0, data, len) {
                free((*input).cache.cast());
                (*input).cache = data.cast();
                (*input).first = 0;
                (*input).end = len;
                return;
            }
            free(data);
        }
    }
    #[cfg(windows)]
    if entries > 1 && (*input).offsets.is_null() {
        let handle = reopen_for_offsets((*input).fp);
        if handle != -1isize as ReadHandle {
            (*input).offsets = handle;
        }
    }
}

pub(crate) unsafe fn arc_fmt_name(fmt: i32) -> *mut i8 {
    match fmt {
        ARC_FMT_KRM => {
            cstr!("KRAM (.kram/.krm)")
        }
        ARC_FMT_ZIP => {
            cstr!("ZIP (.zip)")
        }
        ARC_FMT_RAR => {
            cstr!("RAR (.rar)")
        }
        ARC_FMT_ARJ => {
            cstr!("ARJ (.arj)")
        }
        _ => {
            cstr!("AUTO")
        }
    }
}

pub(crate) unsafe fn arc_fmt_parse(name: *mut i8) -> i32 {
    if name.is_null() || *name == 0 {
        return ARC_FMT_AUTO;
    }
    if _stricmp(name, cstr!("krm")) == 0 || _stricmp(name, cstr!("kram")) == 0 {
        return ARC_FMT_KRM;
    }
    if _stricmp(name, cstr!("zip")) == 0 {
        return ARC_FMT_ZIP;
    }
    if _stricmp(name, cstr!("rar")) == 0 || _stricmp(name, cstr!("rar5")) == 0 {
        return ARC_FMT_RAR;
    }
    if _stricmp(name, cstr!("arj")) == 0 {
        return ARC_FMT_ARJ;
    }
    ARC_FMT_AUTO
}

pub(crate) unsafe fn arc_fmt_from_ext(path: *mut i8) -> i32 {
    let ext: *mut i8 = kram_get_ext(path);
    if _stricmp(ext, cstr!("zip")) == 0
        || _stricmp(ext, cstr!("docx")) == 0
        || _stricmp(ext, cstr!("xlsx")) == 0
        || _stricmp(ext, cstr!("pptx")) == 0
        || _stricmp(ext, cstr!("jar")) == 0
        || _stricmp(ext, cstr!("epub")) == 0
    {
        return ARC_FMT_ZIP;
    }
    if _stricmp(ext, cstr!("rar")) == 0 {
        return ARC_FMT_RAR;
    }
    if _stricmp(ext, cstr!("arj")) == 0 {
        return ARC_FMT_ARJ;
    }
    ARC_FMT_KRM
}

pub(crate) unsafe fn arc_fmt_from_file(path: *mut i8) -> i32 {
    let fp = kram_open_read(path);
    let fmt = detect_format(path, fp);
    if !fp.is_null() {
        fclose(fp);
    }
    fmt
}

unsafe fn detect_format(path: *mut i8, fp: *mut _iobuf) -> i32 {
    if fp.is_null() {
        return ARC_FMT_AUTO;
    }
    let mut hdr: [u8; 64] = [0; 64];
    let n: usize = fread(
        hdr.as_mut_ptr() as *mut c_void,
        1usize,
        size_of::<[u8; 64]>(),
        fp,
    );
    if n >= 6usize
        && memcmp(
            hdr.as_mut_ptr() as *mut c_void,
            cstr!("KRAM\x02\0") as *mut c_void,
            6usize,
        ) == 0
    {
        return ARC_FMT_KRM;
    }
    if n >= 7usize
        && memcmp(
            hdr.as_mut_ptr() as *mut c_void,
            cstr!("Rar!\x1a\x07") as *mut c_void,
            6usize,
        ) == 0
        && (hdr[6] == 0 || n >= 8usize && hdr[6] as i32 == 1 && hdr[7] == 0)
    {
        return ARC_FMT_RAR;
    }
    if n >= 4usize
        && hdr[0] as i32 == b'P' as i32
        && hdr[1] as i32 == b'K' as i32
        && (hdr[2] as i32 == 3 && hdr[3] as i32 == 4
            || hdr[2] as i32 == 5 && hdr[3] as i32 == 6
            || hdr[2] as i32 == 7 && hdr[3] as i32 == 8)
    {
        return ARC_FMT_ZIP;
    }
    if n >= 4usize && hdr[0] as i32 == 96 && hdr[1] as i32 == 234 {
        return ARC_FMT_ARJ;
    }
    // Fallback to extension if SFX/prefixed archive
    arc_fmt_from_ext(path)
}

// ZIP, ARJ and RAR use the same reflected CRC-32 as XZ. Reuse its
// vectorized implementation, including its native size_t length.
#[inline]
pub(crate) unsafe fn kram_crc32(data: *mut u8, len: usize) -> u32 {
    kram_crc32_update(0, data, len)
}

#[inline]
pub(crate) unsafe fn kram_crc32_update(crc: u32, data: *mut u8, len: usize) -> u32 {
    if len == 0 {
        crc
    } else {
        lzma_crc32(data, len, crc)
    }
}

#[cfg(test)]
mod checksum_tests {
    use super::*;
    #[test]
    fn incremental_crc_matches_zlib() {
        let mut bytes = [0u8; 1040];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (127 * i + i / 9) as u8;
        }
        unsafe {
            assert_eq!(kram_crc32_update(37, ptr::null_mut(), 0), 37);
            for start in 0..16 {
                let p = bytes.as_mut_ptr().add(start);
                for len in 0..=1024 {
                    let split = len * 3 / 7;
                    let a = kram_crc32(p, split);
                    let b = kram_crc32_update(a, p.add(split), len - split);
                    assert_eq!(b, crc32(0, p, len as u32) as u32);
                }
            }
        }
    }
}

#[cfg(windows)]
unsafe fn filetime_to_unix(ft: *mut _FILETIME) -> u32 {
    let t: u64 = ((*ft).dwHighDateTime as u64) << 32 | (*ft).dwLowDateTime as u64;
    if t < 116444736000000000u64 {
        return 0u32;
    }
    ((t - 116444736000000000u64) / 10000000u64) as u32
}

#[cfg(windows)]
unsafe fn filetime_to_dos(ft: *mut _FILETIME) -> u32 {
    let mut lft: _FILETIME = unsafe { core::mem::zeroed() };
    let mut fdate: u16 = 0;
    let mut ftime: u16 = 0;
    if FileTimeToLocalFileTime(ft, &raw mut lft) != 0
        && FileTimeToDosDateTime(&raw mut lft, &raw mut fdate, &raw mut ftime) != 0
    {
        return (fdate as u32) << 16 | ftime as u32;
    }
    (((2026 - 1980) << 9 | 1 << 5 | 1) as u32) << 16
}

unsafe fn in_list_push_ts(
    fl: *mut KramInList,
    rel: *mut i8,
    full: *mut i8,
    size: u64,
    mtime_unix: u32,
    dos_time: u32,
) -> bool {
    if (*fl).count >= KRAM_MAX_FILES as usize {
        return false;
    }
    if (*fl).count == (*fl).cap {
        (*fl).cap = if (*fl).cap != 0 {
            (*fl).cap * 2usize
        } else {
            64usize
        };
        let items: *mut KramInFile = realloc(
            (*fl).items as *mut c_void,
            ((*fl).cap as u64 * size_of::<KramInFile>() as u64) as usize,
        )
        .cast::<KramInFile>();
        if items.is_null() {
            return false;
        }
        (*fl).items = items;
    }
    let it: *mut KramInFile = (*fl).items.wrapping_add({
        let before = (*fl).count;
        (*fl).count += 1;
        before
    });
    (*it).rel_path = _strdup(rel);
    (*it).full_path = _strdup(full);
    (*it).size = size;
    (*it).mtime_unix = mtime_unix;
    (*it).dos_time = dos_time;
    !(*it).rel_path.is_null() && !(*it).full_path.is_null()
}

unsafe fn collect_child(
    dir: *mut i8,
    rel: *mut i8,
    name: *mut i8,
    fl: *mut KramInList,
    depth: u32,
    info: *mut KramInFile,
) -> bool {
    if strcmp(name, cstr!(".")) == 0 || strcmp(name, cstr!("..")) == 0 {
        return true;
    }
    let n: usize = strlen(name);
    let a: usize = (strlen(dir) as u64 + n as u64 + 2u64) as usize;
    let b: usize = (strlen(rel) as u64 + n as u64 + 2u64) as usize;
    if a > KRAM_PATH_CAP as usize || b > KRAM_PATH_CAP as usize {
        return false;
    }
    let path: *mut i8 = malloc(a + b).cast::<i8>();
    if path.is_null() {
        return false;
    }
    snprintf!(path, a, cstr!("%s/%s"), dir, name);
    snprintf!(
        path.wrapping_add(a),
        b,
        cstr!("%s%s%s"),
        rel,
        if *rel as i32 != 0 {
            cstr!("/")
        } else {
            cstr!("")
        },
        name
    );
    let ok: bool = (if !info.is_null() {
        (depth < 100u32
            && in_list_push_ts(
                fl,
                path.wrapping_add(a),
                path,
                (*info).size,
                (*info).mtime_unix,
                (*info).dos_time,
            )) as i32
    } else {
        collect_item(path, path.wrapping_add(a), fl, depth + 1u32) as i32
    }) != 0;
    if !ok {
        fprintf!(error_stream(), cstr!("Cannot include input: %s\n"), path);
    }
    free(path.cast::<c_void>());
    ok
}

#[cfg(windows)]
// Treat missing paths, directory read errors and links as failures. Never
// archive a partial tree after an error or follow a junction into a loop.
unsafe fn collect_item(full: *mut i8, rel: *mut i8, fl: *mut KramInList, depth: u32) -> bool {
    if depth > 100u32 || strlen(full) >= KRAM_PATH_CAP as usize {
        return false;
    }
    let mut ok: bool = true;
    let mut path: [u16; 1024] = [0; 1024];
    let mut st: _WIN32_FILE_ATTRIBUTE_DATA = unsafe { core::mem::zeroed() };
    if !kram_wpath(full, path.as_mut_ptr(), 1022usize)
        || GetFileAttributesExW(
            path.as_mut_ptr(),
            GetFileExInfoStandard,
            &raw mut st as *mut c_void,
        ) == 0
        || st.dwFileAttributes & 1024u32 != 0
    {
        return false;
    }
    if st.dwFileAttributes & 16u32 == 0 {
        let size: u64 = (st.nFileSizeHigh as u64) << 32 | st.nFileSizeLow as u64;
        return in_list_push_ts(
            fl,
            if *rel != 0 {
                rel
            } else {
                kram_get_basename(full)
            },
            full,
            size,
            filetime_to_unix(&raw mut st.ftLastWriteTime),
            filetime_to_dos(&raw mut st.ftLastWriteTime),
        );
    }
    wcscat(path.as_mut_ptr(), wide!("/*"));
    let mut fd: _WIN32_FIND_DATAW = unsafe { core::mem::zeroed() };
    let mut h: *mut c_void = FindFirstFileExW(
        path.as_mut_ptr(),
        FindExInfoBasic,
        &raw mut fd as *mut c_void,
        FindExSearchNameMatch,
        ptr::null_mut::<c_void>(),
        2u32,
    );
    if h == -1isize as *mut c_void && GetLastError() == 87u32 {
        h = FindFirstFileW(path.as_mut_ptr(), &raw mut fd);
    }
    if h == -1isize as *mut c_void {
        return GetLastError() == 2u32;
    }
    'cycle1: loop {
        // The directory query already supplied each file's attributes.
        if fd.dwFileAttributes & 1024u32 != 0 {
            ok = false;
            break 'cycle1;
        }
        let mut info: KramInFile = unsafe { core::mem::zeroed() };
        let file: bool = fd.dwFileAttributes & 16u32 == 0;
        if file {
            info.size = (fd.nFileSizeHigh as u64) << 32 | fd.nFileSizeLow as u64;
            info.mtime_unix = filetime_to_unix(&raw mut fd.ftLastWriteTime);
            info.dos_time = filetime_to_dos(&raw mut fd.ftLastWriteTime);
        }
        let mut name: [i8; 1024] = [0; 1024];
        if WideCharToMultiByte(
            65001u32,
            128u32,
            &raw mut fd.cFileName as *mut u16,
            -1,
            name.as_mut_ptr(),
            size_of::<[i8; 1024]>() as i32,
            ptr::null_mut::<i8>(),
            ptr::null_mut::<i32>(),
        ) == 0
            || !collect_child(
                full,
                rel,
                name.as_mut_ptr(),
                fl,
                depth,
                if file {
                    &raw mut info
                } else {
                    ptr::null_mut::<KramInFile>()
                },
            )
        {
            ok = false;
            break 'cycle1;
        }
        if FindNextFileW(h, &raw mut fd) == 0 {
            break;
        }
    }
    if GetLastError() != 18u32 {
        ok = false;
    }
    FindClose(h);
    ok
}

#[cfg(target_os = "linux")]
// Treat missing paths, directory read errors and links as failures. Never
// archive a partial tree after an error or follow a junction into a loop.
unsafe fn collect_item(full: *mut i8, rel: *mut i8, fl: *mut KramInList, depth: u32) -> bool {
    if depth > 100u32 || strlen(full) >= KRAM_PATH_CAP as usize {
        return false;
    }
    let mut ok: bool = true;
    let mut st: stat = unsafe { core::mem::zeroed() };
    if lstat(full, &raw mut st) != 0 {
        return false;
    }
    if st.st_mode & 61440u32 == 32768u32 {
        return in_list_push_ts(
            fl,
            if *rel != 0 {
                rel
            } else {
                kram_get_basename(full)
            },
            full,
            st.st_size as u64,
            st.st_mtime as u32,
            unix_to_dos(st.st_mtime),
        );
    }
    if st.st_mode & 61440u32 != 16384u32 {
        return false;
    }
    let d: *mut c_void = opendir(full);
    if d.is_null() {
        return false;
    }
    'cycle1: loop {
        *__errno_location() = 0;
        let ent: *mut dirent = readdir(d);
        if ent.is_null() {
            ok = *__errno_location() == 0;
            break 'cycle1;
        }
        if !collect_child(
            full,
            rel,
            &raw mut (*ent).d_name as *mut i8,
            fl,
            depth,
            ptr::null_mut::<KramInFile>(),
        ) {
            ok = false;
            break 'cycle1;
        }
    }
    closedir(d);
    ok
}

#[cfg(windows)]
unsafe extern "C" fn cmp_in_file(a: *mut c_void, b: *mut c_void) -> i32 {
    let left: *mut i8 = (*a.cast::<KramInFile>()).rel_path;
    let right: *mut i8 = (*b.cast::<KramInFile>()).rel_path;
    _stricmp(left, right)
}

#[cfg(target_os = "linux")]
unsafe extern "C" fn cmp_in_file(a: *mut c_void, b: *mut c_void) -> i32 {
    let left: *mut i8 = (*a.cast::<KramInFile>()).rel_path;
    let right: *mut i8 = (*b.cast::<KramInFile>()).rel_path;
    strcmp(left, right)
}

pub(crate) unsafe fn kram_collect_inputs(input_path: *mut i8, out: *mut KramInList) -> bool {
    kram_collect_inputs_multi(&[input_path], out)
}

pub(crate) unsafe fn kram_collect_inputs_multi(
    input_paths: &[*mut i8],
    out: *mut KramInList,
) -> bool {
    memset(out.cast::<c_void>(), 0, size_of::<KramInList>());
    'fail: {
        for &path in input_paths {
            if path.is_null() || *path == 0 {
                break 'fail;
            }
            let prefix: *mut i8 = if input_paths.len() == 1 {
                cstr!("")
            } else {
                kram_get_basename(path)
            };
            let before: usize = (*out).count;
            if !collect_item(path, prefix, out, 0u32) || before == (*out).count {
                fprintf!(
                    error_stream(),
                    cstr!("Cannot include input or no files found: %s\n"),
                    path
                );
                break 'fail;
            }
        }
        if (*out).count == 0 {
            break 'fail;
        }
        qsort(
            (*out).items as *mut c_void,
            (*out).count,
            size_of::<KramInFile>(),
            Some(cmp_in_file),
        );
        {
            let mut i: usize = 0;
            while i < (*out).count {
                let mut check: [i8; 4096] = [0; 4096];
                if !kram_safe_out_path(
                    cstr!("."),
                    (*(*out).items.wrapping_add(i)).rel_path,
                    check.as_mut_ptr(),
                    size_of::<[i8; 4096]>(),
                ) || i != 0
                    && cmp_in_file(
                        (*out).items.wrapping_add(i - 1usize) as *mut c_void,
                        (*out).items.wrapping_add(i) as *mut c_void,
                    ) == 0
                {
                    fprintf!(
                        error_stream(),
                        cstr!("Invalid or duplicate archive name: %s\n"),
                        (*(*out).items.wrapping_add(i)).rel_path
                    );
                    break 'fail;
                }
                i += 1usize;
            }
        }
        return true;
    }
    kram_in_list_free(out);
    false
}

pub(crate) unsafe fn kram_in_list_free(list: *mut KramInList) {
    if list.is_null() {
        return;
    }
    {
        let mut i: usize = 0;
        while i < (*list).count {
            free((*(*list).items.wrapping_add(i)).rel_path as *mut c_void);
            free((*(*list).items.wrapping_add(i)).full_path as *mut c_void);
            i += 1usize;
        }
    }
    free((*list).items as *mut c_void);
    memset(list.cast::<c_void>(), 0, size_of::<KramInList>());
}

// Check each component without building a destination during verification.
pub(crate) fn valid_entry_name(name: &[u8]) -> bool {
    if name.is_empty() {
        return false;
    }
    // An optional final separator is allowed for a directory entry.
    let mut path = name;
    while !path.is_empty() {
        let end = path
            .iter()
            .position(|&b| matches!(b, b'/' | b'\\'))
            .unwrap_or(path.len());
        let part = &path[..end];
        if part.is_empty() || part == b".." || part.contains(&b':') {
            return false;
        }
        #[cfg(windows)]
        if part != b"." && matches!(part.last(), Some(b'.' | b' ')) {
            return false;
        }
        path = path.get(end + 1..).unwrap_or_default();
    }
    true
}

#[test]
fn entry_name_components() {
    for name in ["", "/file", "\\file", "../x", "a\\..\\x", "x:y", "a//b"] {
        assert!(!valid_entry_name(name.as_bytes()), "{name}");
    }
    #[cfg(windows)]
    for name in ["a./b", "a /b", "a\\b..", "x\\.. "] {
        assert!(!valid_entry_name(name.as_bytes()), "{name}");
    }
    for name in ["./file", "dir/", "x\\y/z", ".config", "file..txt"] {
        assert!(valid_entry_name(name.as_bytes()), "{name}");
    }
}

pub(crate) unsafe fn kram_safe_out_path(
    out_dir: *mut i8,
    entry_name: *mut i8,
    dst: *mut i8,
    dst_cap: usize,
) -> bool {
    if out_dir.is_null() || *out_dir == 0 || entry_name.is_null() {
        return false;
    }
    let name = core::ffi::CStr::from_ptr(entry_name).to_bytes();
    let prefix = strlen(out_dir);
    let n = prefix + 1 + name.len();
    if n >= dst_cap || !valid_entry_name(name) {
        return false;
    }
    ptr::copy_nonoverlapping(out_dir, dst, prefix);
    *dst.add(prefix) = b'/' as i8;
    ptr::copy_nonoverlapping(entry_name, dst.add(prefix + 1), name.len() + 1);
    for c in core::slice::from_raw_parts_mut(dst, n) {
        if *c == b'\\' as i8 {
            *c = b'/' as i8;
        }
    }
    true
}

unsafe fn compute_depths(nodes: *mut HuffNode, idx: i32, depth: i32, lens: *mut u8) {
    if (*nodes.wrapping_offset(idx as isize)).sym >= 0 {
        *lens.wrapping_offset((*nodes.wrapping_offset(idx as isize)).sym as isize) =
            (if depth > 255 { 255 } else { depth }) as u8;
        return;
    }
    compute_depths(
        nodes,
        (*nodes.wrapping_offset(idx as isize)).left,
        depth + 1,
        lens,
    );
    compute_depths(
        nodes,
        (*nodes.wrapping_offset(idx as isize)).right,
        depth + 1,
        lens,
    );
}

pub(crate) unsafe fn kram_huff_build_lengths(
    freqs: *mut u32,
    n: usize,
    max_bits: i32,
    lens_out: *mut u8,
    force_two_syms: bool,
) {
    memset(lens_out.cast::<c_void>(), 0, n);
    if n == 0usize {
        return;
    }
    let mut active: [usize; 512] = [0; 512];
    let mut k: usize = 0;
    {
        let mut i: usize = 0;
        while i < n && i < 512usize {
            if *freqs.wrapping_add(i) > 0u32 {
                *(active.as_mut_ptr()).wrapping_add({
                    let before = k;
                    k += 1;
                    before
                }) = i;
            }
            i += 1usize;
        }
    }
    if k == 0usize {
        if force_two_syms && n >= 2usize {
            *lens_out = 1u8;
            *lens_out.wrapping_add(1) = 1u8;
        }
        return;
    }
    if k == 1usize {
        *lens_out.wrapping_add(active[0]) = 1u8;
        if force_two_syms && n >= 2usize {
            let other: usize = (if active[0] == 0usize { 1 } else { 0 }) as usize;
            *lens_out.wrapping_add(other) = 1u8;
        }
        return;
    }
    // Build optimal Huffman tree using simple O(k^2) min-extraction (k <= 510 -> < 0.05 ms!)
    let mut nodes: [HuffNode; 1024] = [unsafe { core::mem::zeroed() }; 1024];
    let mut pool: [i32; 512] = [0; 512];
    let mut pool_n: i32 = k as i32;
    {
        let mut i: usize = 0;
        while i < k {
            (*(&raw mut nodes as *mut HuffNode).wrapping_add(i)).weight =
                *freqs.wrapping_add(*(active.as_mut_ptr()).wrapping_add(i)) as u64;
            (*(&raw mut nodes as *mut HuffNode).wrapping_add(i)).left = {
                let slot = &raw mut (*(&raw mut nodes as *mut HuffNode).wrapping_add(i)).right;
                *slot = -1;
                *slot
            };
            (*(&raw mut nodes as *mut HuffNode).wrapping_add(i)).sym =
                *(active.as_mut_ptr()).wrapping_add(i) as i32;
            *(pool.as_mut_ptr()).wrapping_add(i) = i as i32;
            i += 1usize;
        }
    }
    let mut next_node: i32 = k as i32;
    while pool_n > 1 {
        // Find 2 smallest weight nodes in pool
        let mut i1: i32 = 0;
        let mut i2: i32 = 1;
        if ((*(&raw mut nodes as *mut HuffNode)
            .wrapping_offset(*(pool.as_mut_ptr()).wrapping_offset(i2 as isize) as isize))
        .weight)
            < (*(&raw mut nodes as *mut HuffNode)
                .wrapping_offset(*(pool.as_mut_ptr()).wrapping_offset(i1 as isize) as isize))
            .weight
        {
            core::mem::swap(&mut i1, &mut i2);
        }
        {
            let mut i: i32 = 2;
            while i < pool_n {
                let w: u64 = (*(&raw mut nodes as *mut HuffNode)
                    .wrapping_offset(*(pool.as_mut_ptr()).wrapping_offset(i as isize) as isize))
                .weight;
                if w < (*(&raw mut nodes as *mut HuffNode)
                    .wrapping_offset(*(pool.as_mut_ptr()).wrapping_offset(i1 as isize) as isize))
                .weight
                {
                    i2 = i1;
                    i1 = i;
                } else if w < (*(&raw mut nodes as *mut HuffNode)
                    .wrapping_offset(*(pool.as_mut_ptr()).wrapping_offset(i2 as isize) as isize))
                .weight
                {
                    i2 = i;
                }
                i += 1;
            }
        }
        let n1: i32 = *(pool.as_mut_ptr()).wrapping_offset(i1 as isize);
        let n2: i32 = *(pool.as_mut_ptr()).wrapping_offset(i2 as isize);
        let parent: i32 = {
            let before = next_node;
            next_node += 1;
            before
        };
        (*(&raw mut nodes as *mut HuffNode).wrapping_offset(parent as isize)).weight =
            (*(&raw mut nodes as *mut HuffNode).wrapping_offset(n1 as isize)).weight
                + (*(&raw mut nodes as *mut HuffNode).wrapping_offset(n2 as isize)).weight;
        (*(&raw mut nodes as *mut HuffNode).wrapping_offset(parent as isize)).left = n1;
        (*(&raw mut nodes as *mut HuffNode).wrapping_offset(parent as isize)).right = n2;
        (*(&raw mut nodes as *mut HuffNode).wrapping_offset(parent as isize)).sym = -1;
        // Replace i1 with parent, remove i2
        *(pool.as_mut_ptr()).wrapping_offset(i1 as isize) = parent;
        *(pool.as_mut_ptr()).wrapping_offset(i2 as isize) = *(pool.as_mut_ptr()).wrapping_offset(
            ({
                pool_n -= 1;
                pool_n
            }) as isize,
        );
    }
    compute_depths(&raw mut nodes as *mut HuffNode, pool[0], 0, lens_out);
    let mut overflow: bool = false;
    {
        let mut i: usize = 0;
        while i < k {
            if *lens_out.wrapping_add(*(active.as_mut_ptr()).wrapping_add(i)) as i32 > max_bits {
                *lens_out.wrapping_add(*(active.as_mut_ptr()).wrapping_add(i)) = max_bits as u8;
                overflow = true;
            }
            i += 1usize;
        }
    }
    if !overflow {
        return;
    }
    let target: u64 = 1u64 << max_bits;
    let mut kraft: u64 = 0;
    {
        let mut i: usize = 0;
        while i < k {
            kraft += 1u64
                << (max_bits
                    - *lens_out.wrapping_add(*(active.as_mut_ptr()).wrapping_add(i)) as i32);
            i += 1usize;
        }
    }
    // Step B: reduce kraft <= target by incrementing deepest < max_bits (tiebreak: lowest freq)
    'cycle7: while kraft > target {
        let mut best: i32 = -1;
        {
            let mut i: usize = 0;
            while i < k {
                let s: usize = *(active.as_mut_ptr()).wrapping_add(i);
                if (*lens_out.wrapping_add(s) as i32) < max_bits
                    && (best < 0
                        || *lens_out.wrapping_add(s) as i32
                            > *lens_out.wrapping_offset(best as isize) as i32
                        || *lens_out.wrapping_add(s) as i32
                            == *lens_out.wrapping_offset(best as isize) as i32
                            && *freqs.wrapping_add(s) < *freqs.wrapping_offset(best as isize))
                {
                    best = s as i32;
                }
                i += 1usize;
            }
        }
        if best < 0 {
            break 'cycle7;
        }
        *lens_out.wrapping_offset(best as isize) += 1u8;
        kraft -= 1u64 << (max_bits - *lens_out.wrapping_offset(best as isize) as i32);
    }
    // Step C: fill slack up to exact target by decrementing highest-freq eligible symbol
    'cycle9: while kraft < target {
        let rem: u64 = target - kraft;
        let mut best: i32 = -1;
        {
            let mut i: usize = 0;
            while i < k {
                let s: usize = *(active.as_mut_ptr()).wrapping_add(i);
                if *lens_out.wrapping_add(s) as i32 > 1 {
                    let add: u64 = 1u64 << (max_bits - *lens_out.wrapping_add(s) as i32);
                    if add <= rem
                        && (best < 0
                            || *freqs.wrapping_add(s) > *freqs.wrapping_offset(best as isize)
                            || *freqs.wrapping_add(s) == *freqs.wrapping_offset(best as isize)
                                && *lens_out.wrapping_add(s) as i32
                                    > *lens_out.wrapping_offset(best as isize) as i32)
                    {
                        best = s as i32;
                    }
                }
                i += 1usize;
            }
        }
        if best < 0 {
            break 'cycle9;
        }
        kraft += 1u64 << (max_bits - *lens_out.wrapping_offset(best as isize) as i32);
        *lens_out.wrapping_offset(best as isize) -= 1u8;
    }
}

pub(crate) unsafe fn kram_huff_build_codes(
    lens: *mut u8,
    n: usize,
    max_bits: i32,
    codes_out: *mut u32,
) {
    let mut bl_count: [u32; 18] = [0; 18];
    for i in 0..n {
        *codes_out.wrapping_add(i) = 0u32;
        if *lens.wrapping_add(i) as i32 > 0 && (*lens.wrapping_add(i) as i32) <= max_bits {
            *(bl_count.as_mut_ptr()).wrapping_add(*lens.wrapping_add(i) as usize) += 1u32;
        }
    }
    let mut next_code: [u32; 18] = [0; 18];
    let mut code: u32 = 0;
    {
        let mut b: i32 = 1;
        while b <= max_bits {
            code = (code + *(bl_count.as_mut_ptr()).wrapping_offset((b - 1) as isize)) << 1;
            *(next_code.as_mut_ptr()).wrapping_offset(b as isize) = code;
            b += 1;
        }
    }
    for i in 0..n {
        if *lens.wrapping_add(i) as i32 > 0 && (*lens.wrapping_add(i) as i32) <= max_bits {
            *codes_out.wrapping_add(i) = {
                let slot = (next_code.as_mut_ptr()).wrapping_add(*lens.wrapping_add(i) as usize);
                let prev = *slot;
                *slot = prev + 1u32;
                prev
            };
        }
    }
}

// RAR and ARJ share canonical MSB-first codes. Cache the first twelve
// bits and use the canonical ranges for the remaining long symbols.
impl KramHuffDec {
    pub(crate) const EMPTY: Self = Self {
        fast: [0; 4096],
        first_code: [0; 18],
        max_code: [0; 18],
        sym_off: [0; 18],
        syms: [0; 512],
        max_len: 0,
        single_sym: 0,
        is_single: false,
    };

    pub(crate) fn build(&mut self, lens: &[u8], max_bits: usize) -> bool {
        if lens.len() > self.syms.len() || max_bits > 16 {
            return false;
        }
        self.fast.fill(0);
        self.max_len = 0;
        self.single_sym = 0;
        self.is_single = false;
        let mut count = [0u16; 18];
        let mut used = 0;
        for (symbol, &len) in lens.iter().enumerate() {
            if len == 0 {
                continue;
            }
            if usize::from(len) > max_bits {
                return false;
            }
            count[len as usize] += 1;
            self.max_len = self.max_len.max(i32::from(len));
            used += 1;
            self.single_sym = symbol as u16;
        }
        self.is_single = used <= 1;
        if used == 0 {
            return true;
        }
        let mut next = [0u32; 18];
        let (mut code, mut offset) = (0u32, 0u16);
        for bits in 1..=max_bits {
            code = (code + u32::from(count[bits - 1])) << 1;
            let end = code + u32::from(count[bits]);
            if end > 1 << bits {
                return false;
            }
            next[bits] = code;
            self.first_code[bits] = code as i32;
            self.max_code[bits] = end as i32;
            self.sym_off[bits] = offset;
            offset += count[bits];
        }
        let mut positions = self.sym_off;
        for (symbol, &len) in lens.iter().enumerate() {
            if len == 0 {
                continue;
            }
            let bits = usize::from(len);
            self.syms[positions[bits] as usize] = symbol as u16;
            positions[bits] += 1;
            if bits <= 12 {
                let span = 1 << (12 - bits);
                let start = next[bits] as usize * span;
                next[bits] += 1;
                self.fast[start..start + span].fill(((symbol << 5) | bits) as u16);
            }
        }
        true
    }

    #[inline]
    pub(crate) fn lookup(&self, prefix: u16) -> Option<(u16, u32)> {
        let entry = self.fast[usize::from(prefix >> 4)];
        if entry != 0 {
            return Some((entry >> 5, u32::from(entry & 31)));
        }
        for bits in 13..=self.max_len as usize {
            let code = i32::from(prefix >> (16 - bits));
            if code < self.max_code[bits] {
                let slot =
                    usize::from(self.sym_off[bits]) + (code - self.first_code[bits]) as usize;
                return Some((*self.syms.get(slot)?, bits as u32));
            }
        }
        None
    }
}

#[cfg(test)]
mod huffman_tests {
    use super::*;

    #[test]
    fn lookup_including_the_longest_code_and_reuse() {
        let mut table = KramHuffDec::EMPTY;
        let mut lens = [0u8; 17];
        for (i, len) in lens.iter_mut().enumerate() {
            *len = (i + 1).min(16) as u8;
        }
        assert!(table.build(&lens, 16));
        for prefix in 0..=u16::MAX {
            let leading = prefix.leading_ones();
            assert_eq!(
                table.lookup(prefix),
                Some((leading as u16, (leading + 1).min(16)))
            );
        }
        assert!(!table.build(&[1, 1, 1], 16));
        assert!(!table.build(&[1, 16], 15));
        assert!(table.build(&[0, 1, 0], 15));
        assert_eq!(table.lookup(0), Some((1, 1)));
        assert_eq!(table.lookup(0xffff), None);
        assert!(table.is_single);
        assert_eq!(table.single_sym, 1);
    }
}

pub(crate) unsafe fn kram_arc_pack(
    input_path: *mut i8,
    output_path: *mut i8,
    mut fmt: i32,
    mode: i32,
    nopts: *mut KramNeuralOpts,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    if fmt == ARC_FMT_AUTO {
        fmt = arc_fmt_from_ext(output_path);
    }
    kram_progress_report(0.0f64, cstr!("Scanning files..."));
    match fmt {
        ARC_FMT_KRM => kram_pack(input_path, output_path, mode, nopts, stats, quiet),
        ARC_FMT_ZIP => zip_arc_pack(input_path, output_path, mode, stats, quiet),
        ARC_FMT_RAR => rar_arc_pack(input_path, output_path, mode, stats, quiet),
        ARC_FMT_ARJ => arj_arc_pack(input_path, output_path, mode, stats, quiet),
        _ => kram_pack(input_path, output_path, mode, nopts, stats, quiet),
    }
}

pub(crate) unsafe fn kram_arc_unpack(
    archive_path: *mut i8,
    output_dir_or_null: *mut i8,
    stats: *mut KramUnpackStats,
    quiet: bool,
) -> bool {
    if !stats.is_null() {
        memset(stats.cast::<c_void>(), 0, size_of::<KramUnpackStats>());
    }
    let start = kram_now_sec();
    let fp = kram_open_read(archive_path);
    let fmt = detect_format(archive_path, fp);
    if fmt == ARC_FMT_KRM {
        // The KRAM reader takes ownership, rewinds and validates the header.
        return kram_unpack_file(archive_path, fp, output_dir_or_null, stats, quiet, start);
    }
    if !fp.is_null() {
        fclose(fp);
    }
    match fmt {
        ARC_FMT_ZIP => zip_arc_unpack(archive_path, output_dir_or_null, stats, quiet),
        ARC_FMT_RAR => rar_arc_unpack(archive_path, output_dir_or_null, stats, quiet),
        ARC_FMT_ARJ => arj_arc_unpack(archive_path, output_dir_or_null, stats, quiet),
        _ => {
            fprintf!(
                error_stream(),
                cstr!("Error: unrecognized archive format: %s\n"),
                archive_path
            );
            false
        }
    }
}

pub(crate) unsafe fn kram_arc_info(archive_path: *mut i8) -> bool {
    let fmt: i32 = arc_fmt_from_file(archive_path);
    match fmt {
        ARC_FMT_KRM => kram_info(archive_path),
        ARC_FMT_ZIP => zip_arc_info(archive_path),
        ARC_FMT_RAR => rar_arc_info(archive_path),
        ARC_FMT_ARJ => arj_arc_info(archive_path),
        _ => {
            fprintf!(
                error_stream(),
                cstr!("Error: unrecognized archive format: %s\n"),
                archive_path
            );
            false
        }
    }
}

pub(crate) unsafe fn kram_arc_listing_free(lst: *mut KramArcListing) {
    if lst.is_null() {
        return;
    }
    if (*lst).paths.is_null() {
        let mut i: usize = 0;
        while i < (*lst).n_entries {
            free((*(*lst).entries.wrapping_add(i)).path as *mut c_void);
            i += 1usize;
        }
    } else {
        free((*lst).paths.cast());
    }
    free((*lst).entries as *mut c_void);
    free((*lst).buckets as *mut c_void);
    memset(lst.cast::<c_void>(), 0, size_of::<KramArcListing>());
}

pub(crate) unsafe fn kram_arc_list(archive_path: *mut i8, out: *mut KramArcListing) -> bool {
    memset(out.cast::<c_void>(), 0, size_of::<KramArcListing>());
    let fmt: i32 = arc_fmt_from_file(archive_path);
    match fmt {
        ARC_FMT_KRM => kram_list_krm(archive_path, out),
        ARC_FMT_ZIP => zip_arc_list(archive_path, out),
        ARC_FMT_RAR => rar_arc_list(archive_path, out),
        ARC_FMT_ARJ => arj_arc_list(archive_path, out),
        _ => false,
    }
}

pub(crate) unsafe fn kram_arc_extract_one(
    archive_path: *mut i8,
    entry_path: *mut i8,
    out: *mut KramBuf,
) -> bool {
    buf_init(out);
    let fmt: i32 = arc_fmt_from_file(archive_path);
    match fmt {
        ARC_FMT_KRM => kram_extract_one_krm(archive_path, entry_path, out),
        ARC_FMT_ZIP => zip_arc_extract_one(archive_path, entry_path, out),
        ARC_FMT_RAR => rar_arc_extract_one(archive_path, entry_path, out),
        ARC_FMT_ARJ => arj_arc_extract_one(archive_path, entry_path, out),
        _ => false,
    }
}

pub(crate) unsafe fn kram_arc_pack_multi(
    input_paths: &[*mut i8],
    output_path: *mut i8,
    mut fmt: i32,
    mode: i32,
    nopts: *mut KramNeuralOpts,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    if fmt == ARC_FMT_AUTO {
        fmt = arc_fmt_from_ext(output_path);
    }
    kram_progress_report(0.0f64, cstr!("Scanning files..."));
    let mut fl: KramInList = unsafe { core::mem::zeroed() };
    if !kram_collect_inputs_multi(input_paths, &raw mut fl) {
        return false;
    }
    let mut ok: bool = false;
    match fmt {
        ARC_FMT_KRM => {
            ok = kram_pack_list(&raw mut fl, output_path, mode, nopts, stats, quiet);
        }
        ARC_FMT_ZIP => {
            ok = zip_arc_pack_list(&raw mut fl, output_path, mode, stats, quiet);
        }
        ARC_FMT_RAR => {
            ok = rar_arc_pack_list(&raw mut fl, output_path, mode, stats, quiet);
        }
        ARC_FMT_ARJ => {
            ok = arj_arc_pack_list(&raw mut fl, output_path, mode, stats, quiet);
        }
        _ => {
            ok = kram_pack_list(&raw mut fl, output_path, mode, nopts, stats, quiet);
        }
    }
    kram_in_list_free(&raw mut fl);
    ok
}

#[cfg(windows)]
unsafe fn remove_temp_tree(path: *mut u16, len: usize, cap: usize) -> bool {
    if len + 3usize > cap {
        return false;
    }
    wcscpy(path.wrapping_add(len), wide!("\\*"));
    let mut fd: _WIN32_FIND_DATAW = unsafe { core::mem::zeroed() };
    let h: *mut c_void = FindFirstFileW(path, &raw mut fd);
    let mut ok: bool = true;
    if h != -1isize as *mut c_void {
        loop {
            'step1: {
                if wcscmp(&raw mut fd.cFileName as *mut u16, wide!(".")) == 0
                    || wcscmp(&raw mut fd.cFileName as *mut u16, wide!("..")) == 0
                {
                    break 'step1;
                }
                let n: usize = wcslen(&raw mut fd.cFileName as *mut u16);
                if len + n + 2usize > cap {
                    ok = false;
                    break 'step1;
                }
                wcscpy(
                    path.wrapping_add(len).wrapping_add(1),
                    &raw mut fd.cFileName as *mut u16,
                );
                if fd.dwFileAttributes & 16u32 == 0 {
                    if DeleteFileW(path) == 0 {
                        ok = false;
                    }
                } else if fd.dwFileAttributes & 1024u32 != 0 {
                    if RemoveDirectoryW(path) == 0 {
                        ok = false;
                    }
                } else if !remove_temp_tree(path, len + n + 1usize, cap) {
                    ok = false;
                }
            }
            if FindNextFileW(h, &raw mut fd) == 0 {
                break;
            }
        }
        FindClose(h);
    }
    *path.wrapping_add(len) = 0u16;
    RemoveDirectoryW(path) != 0 && ok
}

#[cfg(windows)]
unsafe fn remove_dir_rec(dir: *mut i8) -> bool {
    let mut path: [u16; 4096] = [0; 4096];
    kram_wpath(dir, &raw mut path as *mut u16, KRAM_PATH_CAP as usize)
        && remove_temp_tree(
            &raw mut path as *mut u16,
            wcslen(&raw mut path as *mut u16),
            KRAM_PATH_CAP as usize,
        )
}

#[cfg(target_os = "linux")]
unsafe fn remove_dir_rec(dir: *mut i8) -> bool {
    let d: *mut c_void = opendir(dir);
    if !d.is_null() {
        let mut ent: *mut dirent = ptr::null_mut::<dirent>();
        'cycle1: while !({
            ent = readdir(d);
            ent
        })
        .is_null()
        {
            if strcmp(&raw mut (*ent).d_name as *mut i8, cstr!(".")) == 0
                || strcmp(&raw mut (*ent).d_name as *mut i8, cstr!("..")) == 0
            {
                continue 'cycle1;
            }
            let mut sub: [i8; 4096] = [0; 4096];
            if snprintf!(
                &raw mut sub as *mut i8,
                size_of::<[i8; 4096]>(),
                cstr!("%s/%s"),
                dir,
                &raw mut (*ent).d_name as *mut i8
            ) as usize
                >= size_of::<[i8; 4096]>()
            {
                continue 'cycle1;
            }
            let mut st: stat = unsafe { core::mem::zeroed() };
            if lstat(sub.as_mut_ptr(), &raw mut st) == 0 && st.st_mode & 61440u32 == 16384u32 {
                remove_dir_rec(sub.as_mut_ptr());
            } else {
                unlink(sub.as_mut_ptr());
            }
        }
        closedir(d);
    }
    rmdir(dir) == 0
}

pub(crate) unsafe fn kram_arc_convert(
    in_archive: *mut i8,
    out_archive: *mut i8,
    mut out_fmt: i32,
    mode: i32,
    nopts: *mut KramNeuralOpts,
) -> bool {
    let mut tmp_dir: [i8; 4096] = [0; 4096];
    #[cfg(windows)]
    {
        let mut dir: [u16; 4096] = [0; 4096];
        let mut tmp_base: [i8; 4096] = [0; 4096];
        let n: u32 = GetTempPathW(KRAM_PATH_CAP as u32, dir.as_mut_ptr());
        if n == 0
            || n >= KRAM_PATH_CAP as u32
            || WideCharToMultiByte(
                65001u32,
                128u32,
                dir.as_mut_ptr(),
                -1,
                tmp_base.as_mut_ptr(),
                size_of::<[i8; 4096]>() as i32,
                ptr::null_mut::<i8>(),
                ptr::null_mut::<i32>(),
            ) == 0
        {
            return false;
        }
        let used: i32 = snprintf!(
            &raw mut tmp_dir as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%skram_conv_%lu_%llu"),
            &raw mut tmp_base as *mut i8,
            GetCurrentProcessId(),
            GetTickCount64()
        );
        if used < 0 || used as usize >= size_of::<[i8; 4096]>() {
            return false;
        }
        if !kram_wpath(
            tmp_dir.as_mut_ptr(),
            dir.as_mut_ptr(),
            KRAM_PATH_CAP as usize,
        ) || CreateDirectoryW(dir.as_mut_ptr(), ptr::null_mut::<_SECURITY_ATTRIBUTES>()) == 0
        {
            fprintf!(
                error_stream(),
                cstr!("Error: failed to create temp directory: %s\n"),
                &raw mut tmp_dir as *mut i8
            );
            return false;
        }
    }
    #[cfg(target_os = "linux")]
    {
        let mut tmp_base: *mut i8 = getenv(cstr!("TMPDIR"));
        if tmp_base.is_null() || *tmp_base == 0 {
            tmp_base = cstr!("/tmp");
        }
        let used: i32 = snprintf!(
            &raw mut tmp_dir as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%s/kram_conv_%lu_%llu"),
            tmp_base,
            getpid() as u64,
            (kram_now_sec() * 1.0E+6f64) as u64
        );
        if used < 0 || used as usize >= size_of::<[i8; 4096]>() {
            return false;
        }
        if mkdir(tmp_dir.as_mut_ptr(), 448u32) != 0 {
            fprintf!(
                error_stream(),
                cstr!("Error: failed to create temp directory: %s\n"),
                &raw mut tmp_dir as *mut i8
            );
            return false;
        }
    }
    let in_fmt: i32 = arc_fmt_from_file(in_archive);
    if out_fmt == ARC_FMT_AUTO {
        out_fmt = arc_fmt_from_ext(out_archive);
    }
    printf!(
        cstr!("Converting %s [%s] -> %s [%s]...\n"),
        in_archive,
        arc_fmt_name(in_fmt),
        out_archive,
        arc_fmt_name(out_fmt)
    );
    let mut ok: bool = kram_arc_unpack(
        in_archive,
        tmp_dir.as_mut_ptr(),
        ptr::null_mut::<KramUnpackStats>(),
        false,
    );
    if ok {
        ok = kram_arc_pack(
            tmp_dir.as_mut_ptr(),
            out_archive,
            out_fmt,
            mode,
            nopts,
            ptr::null_mut::<KramPackStats>(),
            false,
        );
    }
    if !remove_dir_rec(tmp_dir.as_mut_ptr()) {
        fprintf!(
            error_stream(),
            cstr!("Could not fully clean temporary directory: %s\n"),
            &raw mut tmp_dir as *mut i8
        );
    }
    ok
}

#[cfg(target_os = "linux")]
unsafe fn unix_to_dos(mut t: i64) -> u32 {
    let mut lt: tm = unsafe { core::mem::zeroed() };
    if !localtime_r(&raw mut t, &raw mut lt).is_null() && lt.tm_year >= 80 {
        let yr: u32 = (lt.tm_year - 80) as u32;
        let fdate: u32 = yr << 9 | ((lt.tm_mon + 1) as u32) << 5 | lt.tm_mday as u32;
        let ftime: u32 =
            (lt.tm_hour as u32) << 11 | (lt.tm_min as u32) << 5 | lt.tm_sec as u32 >> 1;
        return fdate << 16 | ftime;
    }
    ((2026 - 1980 << 9 | 1 << 5 | 1) as u32) << 16
}

// Copy from the decoded prefix, repeating the pattern for overlapping
// matches. The caller has checked the distance and output capacity.
// An independent RAR member can refer to the zeroed initial dictionary.
// ARJ validates its distance against the prefix and never needs padding.
#[inline]
pub(crate) unsafe fn copy_match(out: &mut KramBuf, distance: usize, len: usize) {
    debug_assert!(distance != 0 && len <= out.cap - out.len);
    let mut dst = out.data.add(out.len);
    let mut left = len;
    if distance > out.len {
        let zeros = left.min(distance - out.len);
        ptr::write_bytes(dst, 0, zeros);
        dst = dst.add(zeros);
        left -= zeros;
    }
    out.len += len;
    if left == 0 {
        return;
    }
    let src = dst.sub(distance);
    if left <= distance {
        ptr::copy_nonoverlapping(src, dst, left);
    } else if distance == 1 {
        ptr::write_bytes(dst, *src, left);
    } else {
        // Only copy bytes already written. Reusing the same pattern
        // start doubles the initialized span on each full iteration.
        let mut span = distance;
        while left > span {
            ptr::copy_nonoverlapping(src, dst, span);
            dst = dst.add(span);
            left -= span;
            span *= 2;
        }
        ptr::copy_nonoverlapping(src, dst, left);
    }
}

#[cfg(test)]
mod match_tests {
    use super::*;
    #[test]
    fn overlap_and_initial_window() {
        for prefix in 0..=40 {
            for distance in 1..=48 {
                for len in [1, 2, 3, 7, 8, 9, 16, 17, 31, 32, 33, 259, 2048] {
                    let mut buf = [0xcd; 2100];
                    let mut expected = buf;
                    for i in 0..prefix {
                        buf[i] = (i * 13) as u8;
                        expected[i] = buf[i];
                    }
                    for i in prefix..prefix + len {
                        expected[i] = if i < distance {
                            0
                        } else {
                            expected[i - distance]
                        };
                    }
                    let mut dest = KramBuf {
                        data: buf.as_mut_ptr(),
                        len: prefix,
                        cap: prefix + len,
                    };
                    unsafe {
                        copy_match(&mut dest, distance, len);
                    }
                    assert_eq!(dest.len, prefix + len);
                    assert_eq!(buf, expected);
                }
            }
        }
    }
}

// Stream stored ARJ and RAR payloads through one bounded buffer. The
// caller validates the resulting checksum before publishing the file.
pub(crate) unsafe fn read_stored(
    input: *mut KramInput,
    offset: usize,
    len: usize,
    file: *mut _iobuf,
    check: bool,
) -> Option<u32> {
    let mut scratch = alloc::vec::Vec::<u8>::new();
    let size = len.min(65536);
    scratch.try_reserve_exact(size).ok()?;
    let buf = scratch.as_mut_ptr();
    let mut crc = 0;
    let mut pos = 0;
    while pos < len {
        let n = (len - pos).min(size);
        if !kram_input_read(input, offset.checked_add(pos)?, buf.cast(), n) {
            return None;
        }
        if !file.is_null() && fwrite(buf.cast(), 1, n, file) != n {
            return None;
        }
        if check {
            crc = kram_crc32_update(crc, buf, n);
        }
        pos += n;
    }
    Some(crc)
}
