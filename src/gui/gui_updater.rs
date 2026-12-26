use crate::*;
const MAX_PATH: i32 = 260;

unsafe fn get_optional_github_token(out: *mut u16, cap: usize) -> bool {
    if out.is_null() || cap == 0usize {
        return false;
    }
    *out = 0u16;
    let mut n: u32 = GetEnvironmentVariableW(wide!("KRAM_GITHUB_TOKEN"), out, cap as u32);
    if n > 0u32 && (n as usize) < cap {
        return true;
    }
    n = GetEnvironmentVariableW(wide!("GITHUB_TOKEN"), out, cap as u32);
    if n > 0u32 && (n as usize) < cap {
        return true;
    }
    let mut hk: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegOpenKeyExW(
        18446744071562067969usize as *mut HKEY__,
        wide!("Software\\KRAM"),
        0u32,
        ((131072 | 1 | 8 | 16) & !1048576) as u32,
        &raw mut hk,
    ) == 0
    {
        let mut r#type: u32 = 0u32;
        let mut cb: u32 = ((cap - 1usize) as u64 * size_of::<u16>() as u64) as u32;
        let rc: i32 = RegQueryValueExW(
            hk,
            wide!("GitHubToken"),
            ptr::null_mut::<u32>(),
            &raw mut r#type,
            out.cast::<u8>(),
            &raw mut cb,
        );
        RegCloseKey(hk);
        if rc == 0 && (r#type == 1u32 || r#type == 2u32) && *out != 0 {
            *out.wrapping_add(cap - 1usize) = 0u16;
            return true;
        }
    }
    *out = 0u16;
    false
}

// The signed record goes to the window by value and also stays beside the download
// for the next start. A copy read back proves nothing by itself: `digest` checks its
// signature, version and size each time, and the installer must match before every use.
#[derive(Clone, Copy, PartialEq)]
struct ReleaseProof {
    record: [u8; update_manifest::MAX_MANIFEST],
    len: usize,
    version: [i8; 64],
    size: u64,
}

impl ReleaseProof {
    fn digest(&self) -> Option<[u8; 32]> {
        let bytes = self.version.map(|b| b as u8);
        let version = core::ffi::CStr::from_bytes_until_nul(&bytes).ok()?;
        update_manifest::verify(self.record.get(..self.len)?, version.to_bytes(), self.size)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct PendingInstaller {
    pub(crate) path: [u16; 520],
    proof: ReleaseProof,
}

impl PendingInstaller {
    pub(crate) const EMPTY: Self = Self {
        path: [0; 520],
        proof: ReleaseProof {
            record: [0; update_manifest::MAX_MANIFEST],
            len: 0,
            version: [0; 64],
            size: 0,
        },
    };

    pub(crate) fn is_empty(&self) -> bool {
        self.path[0] == 0
    }

    /// This window no longer offers the file. The next start can still use it, unless
    /// automatic updates are off. Another window may have switched them off.
    pub(crate) unsafe fn discard(&self) {
        if !self.is_empty() && !gui_pref_load_auto_update() {
            gui_updater_forget();
        }
    }
}

pub(crate) struct GuiUpdateInfo {
    automatic: bool,
    pub(crate) update_available: bool,
    pub(crate) has_installer_asset: bool,
    pub(crate) latest_version: [i8; 64],
    pub(crate) error: [i8; 256],
    installer: Asset,
    manifest: Asset,
    proof: ReleaseProof,
}

#[derive(Clone, Copy, Default)]
struct Asset {
    id: u64,
    size: u64,
}

pub(crate) fn gui_updates_can_install(info: &GuiUpdateInfo) -> bool {
    info.update_available && info.has_installer_asset && info.proof.len != 0
}

// --- Minimal Safe JSON Helpers (Depth-Aware, Escape-Safe) ---
unsafe fn json_skip_ws(mut p: *mut i8) -> *mut i8 {
    while *p as i32 == b' ' as i32 || *p as i32 == 9 || *p as i32 == 13 || *p as i32 == 10 {
        p = p.wrapping_add(1);
    }
    p
}

unsafe fn json_read_string(mut p: *mut i8, out: *mut i8, cap: usize) -> *mut i8 {
    if *p as i32 != b'"' as i32 {
        return ptr::null_mut::<i8>();
    }
    p = p.wrapping_add(1);
    let mut w: usize = 0;
    while *p != 0 && *p as i32 != b'"' as i32 {
        let mut c: i8 = *({
            let before = p;
            p = p.wrapping_add(1);
            before
        });
        if c as i32 == b'\\' as i32 && *p != 0 {
            let e: i8 = *({
                let before = p;
                p = p.wrapping_add(1);
                before
            });
            if e as i32 == b'"' as i32 || e as i32 == b'\\' as i32 || e as i32 == b'/' as i32 {
                c = e;
            } else if e as i32 == b'n' as i32 {
                c = 10i8;
            } else if e as i32 == b'r' as i32 {
                c = 13i8;
            } else if e as i32 == b't' as i32 {
                c = 9i8;
            } else if e as i32 == b'u' as i32
                && *p != 0
                && *p.wrapping_add(1) != 0
                && *p.wrapping_add(2) != 0
                && *p.wrapping_add(3) != 0
            {
                let mut code: u32 = 0;
                for k in 0..4 {
                    let h: i8 = *p.wrapping_offset(k as isize);
                    code <<= 4u32;
                    if h as i32 >= b'0' as i32 && (h as i32) <= b'9' as i32 {
                        code |= (h as i32 - b'0' as i32) as u32;
                    } else if h as i32 >= b'a' as i32 && (h as i32) <= b'f' as i32 {
                        code |= (h as i32 - b'a' as i32 + 10) as u32;
                    } else if h as i32 >= b'A' as i32 && (h as i32) <= b'F' as i32 {
                        code |= (h as i32 - b'A' as i32 + 10) as u32;
                    } else {
                        return ptr::null_mut();
                    }
                }
                p = p.wrapping_add(4);
                c = (if code < 128u32 {
                    code as i8 as i32
                } else {
                    b'?' as i32
                }) as i8;
            } else {
                c = e;
            }
        }
        if !out.is_null() {
            if c == 0 || w + 1 >= cap {
                return ptr::null_mut();
            }
            *out.add(w) = c;
            w += 1;
        }
    }
    if !out.is_null() && cap > 0usize {
        *out.wrapping_add(w) = 0i8;
    }
    if *p as i32 == b'"' as i32 {
        p.wrapping_add(1)
    } else {
        ptr::null_mut::<i8>()
    }
}

unsafe fn json_skip_value(mut p: *mut i8) -> *mut i8 {
    p = json_skip_ws(p);
    if *p == 0 {
        return p;
    }
    if *p as i32 == b'"' as i32 {
        let e: *mut i8 = json_read_string(p, ptr::null_mut::<i8>(), 0usize);
        return if !e.is_null() {
            e
        } else {
            p.wrapping_add(strlen(p))
        };
    }
    if *p as i32 == b'{' as i32 || *p as i32 == b'[' as i32 {
        let open_c: i8 = *p;
        let close_c: i8 = (if *p as i32 == b'{' as i32 {
            b'}' as i32
        } else {
            b']' as i32
        }) as i8;
        let mut depth: i32 = 1;
        p = p.wrapping_add(1);
        'cycle1: while *p != 0 && depth > 0 {
            if *p as i32 == b'"' as i32 {
                let e: *mut i8 = json_read_string(p, ptr::null_mut::<i8>(), 0usize);
                if e.is_null() {
                    return p.wrapping_add(strlen(p));
                }
                p = e;
                continue 'cycle1;
            }
            if *p as i32 == open_c as i32 {
                depth += 1;
            } else if *p as i32 == close_c as i32 {
                depth -= 1;
            }
            p = p.wrapping_add(1);
        }
        return p;
    }
    while *p != 0
        && *p as i32 != b',' as i32
        && *p as i32 != b'}' as i32
        && *p as i32 != b']' as i32
        && *p as i32 != b' ' as i32
        && *p as i32 != 9
        && *p as i32 != 13
        && *p as i32 != 10
    {
        p = p.wrapping_add(1);
    }
    p
}

// Find a direct child field inside a JSON object starting at `{`
unsafe fn json_obj_find_field(obj_start: *mut i8, target_key: *mut i8) -> *mut i8 {
    let mut p: *mut i8 = json_skip_ws(obj_start);
    if *p as i32 != b'{' as i32 {
        return ptr::null_mut::<i8>();
    }
    p = p.wrapping_add(1);
    'cycle1: loop {
        p = json_skip_ws(p);
        if *p == 0 || *p as i32 == b'}' as i32 {
            return ptr::null_mut::<i8>();
        }
        if *p as i32 == b',' as i32 {
            p = p.wrapping_add(1);
            continue 'cycle1;
        }
        if *p as i32 != b'"' as i32 {
            return ptr::null_mut::<i8>();
        }
        let mut key: [i8; 128] = [0; 128];
        p = json_read_string(p, key.as_mut_ptr(), size_of::<[i8; 128]>());
        if p.is_null() {
            return ptr::null_mut::<i8>();
        }
        p = json_skip_ws(p);
        if *p as i32 != b':' as i32 {
            return ptr::null_mut::<i8>();
        }
        p = json_skip_ws(p.wrapping_add(1));
        if strcmp(key.as_mut_ptr(), target_key) == 0 {
            return p;
        }
        p = json_skip_value(p);
    }
}

unsafe fn json_obj_get_str(obj: *mut i8, key: *mut i8, out: *mut i8, cap: usize) -> bool {
    let v: *mut i8 = json_obj_find_field(obj, key);
    if v.is_null() || *v as i32 != b'"' as i32 {
        return false;
    }
    !json_read_string(v, out, cap).is_null()
}

unsafe fn json_obj_get_u64(obj: *mut i8, key: *mut i8, out: *mut u64) -> bool {
    let v: *mut i8 = json_obj_find_field(obj, key);
    if v.is_null() || isdigit(*v as u8 as i32) == 0 {
        return false;
    }
    let mut end = ptr::null_mut();
    *out = strtoull(v, &mut end, 10);
    *out != u64::MAX && matches!(*json_skip_ws(end) as u8, b',' | b'}')
}

// --- WinHTTP Session & HTTPS Helpers ---
unsafe fn open_http_session() -> *mut c_void {
    let mut ua: [u16; 128] = [0; 128];
    let mut wver: [u16; 32] = [0; 32];
    gui_a2w(VERSION, wver.as_mut_ptr(), 32);
    let _ = swprintf!(
        &raw mut ua as *mut u16,
        128usize,
        wide!("KRAM-Archiver/%s"),
        &raw mut wver as *mut u16
    );
    let mut h: *mut c_void = WinHttpOpen(
        ua.as_mut_ptr(),
        4u32,
        ptr::null_mut::<u16>(),
        ptr::null_mut::<u16>(),
        0u32,
    );
    if h.is_null() {
        h = WinHttpOpen(
            ua.as_mut_ptr(),
            0u32,
            ptr::null_mut::<u16>(),
            ptr::null_mut::<u16>(),
            0u32,
        );
    }
    if h.is_null() {
        return ptr::null_mut::<c_void>();
    }
    let mut protos: u32 = (2048 | 8192) as u32;
    if WinHttpSetOption(
        h,
        84u32,
        &raw mut protos as *mut c_void,
        size_of::<u32>() as u32,
    ) == 0
    {
        protos = 2048u32;
        WinHttpSetOption(
            h,
            84u32,
            &raw mut protos as *mut c_void,
            size_of::<u32>() as u32,
        );
    }
    WinHttpSetTimeouts(h, 8000, 10000, 15000, 30000);
    h
}

// Follow redirects only for unauthenticated downloads. Keep API headers on api.github.com.
enum HttpTarget<'a> {
    Body(&'a mut KramBuf, usize),
    Location(&'a mut [u16]),
}
unsafe fn winhttp_get_to_buf(
    url: *mut u16,
    extra_headers: *mut u16,
    out_status: *mut u32,
    target: HttpTarget,
    err_buf: *mut i8,
    err_cap: usize,
) -> bool {
    let (follow_redirects, out_location, loc_cap, out_body, max_body) = match target {
        HttpTarget::Body(body, cap) => (
            extra_headers.is_null(),
            ptr::null_mut(),
            0,
            body as *mut KramBuf,
            cap,
        ),
        HttpTarget::Location(text) => (false, text.as_mut_ptr(), text.len(), ptr::null_mut(), 0),
    };
    if !out_status.is_null() {
        *out_status = 0u32;
    }
    if !out_location.is_null() && loc_cap > 0usize {
        *out_location = 0u16;
    }
    if !out_body.is_null() {
        buf_init(out_body);
    }
    let mut uc: _WINHTTP_URL_COMPONENTS = unsafe { core::mem::zeroed() };
    memset(
        &raw mut uc as *mut c_void,
        0,
        size_of::<_WINHTTP_URL_COMPONENTS>(),
    );
    uc.dwStructSize = size_of::<_WINHTTP_URL_COMPONENTS>() as u32;
    let mut host: [u16; 256] = [0; 256];
    let mut path: [u16; 2048] = [0; 2048];
    uc.lpszHostName = host.as_mut_ptr();
    uc.dwHostNameLength = 256u32;
    uc.lpszUrlPath = path.as_mut_ptr();
    uc.dwUrlPathLength = 2048u32;
    if WinHttpCrackUrl(url, 0u32, 0u32, &raw mut uc) == 0 || uc.nScheme != 2 {
        if !err_buf.is_null() {
            snprintf!(err_buf, err_cap, cstr!("Invalid update URL."));
        }
        return false;
    }
    let hSess: *mut c_void = open_http_session();
    if hSess.is_null() {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed to initialize WinHTTP session.")
            );
        }
        return false;
    }
    let hConn: *mut c_void = WinHttpConnect(hSess, host.as_mut_ptr(), uc.nPort, 0u32);
    if hConn.is_null() {
        let e: u32 = GetLastError();
        WinHttpCloseHandle(hSess);
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Could not connect to server (error %lu)."),
                e
            );
        }
        return false;
    }
    let flags: u32 = (if uc.nScheme == 2 { 8388608 } else { 0 }) as u32;
    let hReq: *mut c_void = WinHttpOpenRequest(
        hConn,
        wide!("GET"),
        if path[0] != 0 {
            path.as_mut_ptr()
        } else {
            wide!("/")
        },
        ptr::null_mut::<u16>(),
        ptr::null_mut::<u16>(),
        ptr::null_mut::<*mut u16>(),
        flags,
    );
    if hReq.is_null() {
        let e: u32 = GetLastError();
        WinHttpCloseHandle(hConn);
        WinHttpCloseHandle(hSess);
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed to open HTTP request (error %lu)."),
                e
            );
        }
        return false;
    }
    let mut redir: u32 = (if follow_redirects { 1 } else { 0 }) as u32;
    if WinHttpSetOption(
        hReq,
        88u32,
        &raw mut redir as *mut c_void,
        size_of::<u32>() as u32,
    ) == 0
    {
        WinHttpCloseHandle(hReq);
        WinHttpCloseHandle(hConn);
        WinHttpCloseHandle(hSess);
        return false;
    }
    if !extra_headers.is_null() && *extra_headers != 0 {
        WinHttpAddRequestHeaders(hReq, extra_headers, u32::MAX, 536870912u32 | 2147483648u32);
    }
    let mut ok: bool = false;
    'cleanup: {
        if WinHttpSendRequest(
            hReq,
            ptr::null_mut::<u16>(),
            0u32,
            ptr::null_mut::<c_void>(),
            0u32,
            0u32,
            0usize,
        ) == 0
            || WinHttpReceiveResponse(hReq, ptr::null_mut::<c_void>()) == 0
        {
            let e: u32 = GetLastError();
            if !err_buf.is_null() {
                snprintf!(
                    err_buf,
                    err_cap,
                    cstr!("Network request failed (WinHTTP error %lu)."),
                    e
                );
            }
            break 'cleanup;
        }
        let mut status: u32 = 0;
        let mut st_sz: u32 = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            hReq,
            (19 | 536870912) as u32,
            ptr::null_mut::<u16>(),
            &raw mut status as *mut c_void,
            &raw mut st_sz,
            ptr::null_mut::<u32>(),
        );
        if !out_status.is_null() {
            *out_status = status;
        }
        if !out_location.is_null() && loc_cap > 0usize {
            let mut lcb: u32 = ((loc_cap - 1usize) as u64 * size_of::<u16>() as u64) as u32;
            if WinHttpQueryHeaders(
                hReq,
                33u32,
                ptr::null_mut::<u16>(),
                out_location.cast::<c_void>(),
                &raw mut lcb,
                ptr::null_mut::<u32>(),
            ) == 0
            {
                *out_location = 0u16;
            }
        }
        if !out_body.is_null() {
            // A truncated signed record must never be accepted as a complete response.
            'cycle1: loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(hReq, &raw mut avail) == 0 {
                    break 'cleanup;
                }
                if avail == 0u32 {
                    break 'cycle1;
                }
                if avail > 65536u32 {
                    avail = 65536u32;
                }
                if (*out_body).len + avail as usize > max_body {
                    break 'cleanup;
                }
                buf_reserve(out_body, (avail + 1u32) as usize);
                let mut got: u32 = 0;
                if WinHttpReadData(
                    hReq,
                    (*out_body).data.wrapping_add((*out_body).len) as *mut c_void,
                    avail,
                    &raw mut got,
                ) == 0
                    || got == 0u32
                {
                    break 'cleanup;
                }
                (*out_body).len += got as usize;
            }
            buf_push(out_body, 0u8);
        }
        ok = true;
    }
    WinHttpCloseHandle(hReq);
    WinHttpCloseHandle(hConn);
    WinHttpCloseHandle(hSess);
    ok
}

/// Opens the partial download for this window alone. Its name is known in advance, so
/// a link in its place could send the data elsewhere. Such a link is removed instead.
unsafe fn open_partial(path: *mut u16, len: &mut u64) -> *mut c_void {
    let file = CreateFileW(
        path,
        0x40000000,
        0,
        ptr::null_mut(),
        4,
        0x00200080,
        ptr::null_mut(),
    );
    if file == INVALID_FILE {
        return INVALID_FILE;
    }
    let mut meta: _BY_HANDLE_FILE_INFORMATION = core::mem::zeroed();
    if GetFileInformationByHandle(file, &mut meta) == 0
        || meta.dwFileAttributes & (0x400 | 0x10) != 0 // reparse point or directory
        || meta.nNumberOfLinks != 1
    {
        CloseHandle(file);
        DeleteFileW(path);
        return INVALID_FILE;
    }
    *len = (u64::from(meta.nFileSizeHigh) << 32) | u64::from(meta.nFileSizeLow);
    file
}

/// Where the body of the server's answer goes in a file that already has `have` bytes.
/// None is an answer that must not touch the file, such as a Wi-Fi sign-in page.
unsafe fn body_offset(
    status: u32,
    length: Option<u32>,
    range: &[u16; 96],
    have: u64,
    size: u64,
) -> Option<u64> {
    let mut rest = [0u16; 96];
    let _ = swprintf!(
        rest.as_mut_ptr(),
        rest.len(),
        wide!("bytes %llu-%llu/%llu"),
        have,
        size - 1,
        size
    );
    match (status, length) {
        (206, _) if have != 0 && *range == rest => Some(have),
        (200, Some(length)) if u64::from(length) == size => Some(0),
        // Some proxies leave the length out. Do not risk an earlier part for that.
        (200, None) if have == 0 => Some(0),
        _ => None,
    }
}

/// Downloads the installer, or the rest of it when an earlier start got a part.
unsafe fn winhttp_download_file(
    url: *mut u16,
    dst_path: *mut u16,
    info: &GuiUpdateInfo,
    err_buf: *mut i8,
    err_cap: usize,
) -> bool {
    let expected_size = info.proof.size;
    let mut uc: _WINHTTP_URL_COMPONENTS = unsafe { core::mem::zeroed() };
    memset(
        &raw mut uc as *mut c_void,
        0,
        size_of::<_WINHTTP_URL_COMPONENTS>(),
    );
    uc.dwStructSize = size_of::<_WINHTTP_URL_COMPONENTS>() as u32;
    let mut host: [u16; 256] = [0; 256];
    let mut path: [u16; 2048] = [0; 2048];
    uc.lpszHostName = host.as_mut_ptr();
    uc.dwHostNameLength = 256u32;
    uc.lpszUrlPath = path.as_mut_ptr();
    uc.dwUrlPathLength = 2048u32;
    if WinHttpCrackUrl(url, 0u32, 0u32, &raw mut uc) == 0 || uc.nScheme != 2 {
        if !err_buf.is_null() {
            snprintf!(err_buf, err_cap, cstr!("Invalid asset download URL."));
        }
        return false;
    }
    let hSess: *mut c_void = open_http_session();
    if hSess.is_null() {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed to initialize WinHTTP session.")
            );
        }
        return false;
    }
    WinHttpSetTimeouts(hSess, 10000, 15000, 30000, 30000);
    let hConn: *mut c_void = WinHttpConnect(hSess, host.as_mut_ptr(), uc.nPort, 0u32);
    if hConn.is_null() {
        WinHttpCloseHandle(hSess);
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Could not connect to download host.")
            );
        }
        return false;
    }
    let flags: u32 = (if uc.nScheme == 2 { 8388608 } else { 0 }) as u32;
    let hReq: *mut c_void = WinHttpOpenRequest(
        hConn,
        wide!("GET"),
        if path[0] != 0 {
            path.as_mut_ptr()
        } else {
            wide!("/")
        },
        ptr::null_mut::<u16>(),
        ptr::null_mut::<u16>(),
        ptr::null_mut::<*mut u16>(),
        flags,
    );
    if hReq.is_null() {
        WinHttpCloseHandle(hConn);
        WinHttpCloseHandle(hSess);
        if !err_buf.is_null() {
            snprintf!(err_buf, err_cap, cstr!("Failed to open download request."));
        }
        return false;
    }
    let mut redir: u32 = 1;
    if WinHttpSetOption(
        hReq,
        88u32,
        &raw mut redir as *mut c_void,
        size_of::<u32>() as u32,
    ) == 0
    {
        WinHttpCloseHandle(hReq);
        WinHttpCloseHandle(hConn);
        WinHttpCloseHandle(hSess);
        return false;
    }
    let mut ok: bool = false;
    let mut chunk: *mut u8 = ptr::null_mut::<u8>();
    let mut total: u64 = 0;
    let mut keep_part: bool = true;
    let hf: *mut c_void = open_partial(dst_path, &mut total);
    'cleanup: {
        if hf == INVALID_FILE {
            if !err_buf.is_null() {
                snprintf!(
                    err_buf,
                    err_cap,
                    cstr!("Failed to create temporary update file.")
                );
            }
            break 'cleanup;
        }
        if total == expected_size {
            ok = true; // complete, but KRAM was closed before it was verified
            break 'cleanup;
        }
        if total > expected_size {
            total = 0;
        }
        if total != 0 {
            let mut range = [0u16; 64];
            let _ = swprintf!(
                range.as_mut_ptr(),
                range.len(),
                wide!("Range: bytes=%llu-\r\n"),
                total
            );
            WinHttpAddRequestHeaders(hReq, range.as_mut_ptr(), u32::MAX, 536870912u32);
        }
        if WinHttpSendRequest(
            hReq,
            ptr::null_mut::<u16>(),
            0u32,
            ptr::null_mut::<c_void>(),
            0u32,
            0u32,
            0usize,
        ) == 0
            || WinHttpReceiveResponse(hReq, ptr::null_mut::<c_void>()) == 0
        {
            let e: u32 = GetLastError();
            if !err_buf.is_null() {
                snprintf!(
                    err_buf,
                    err_cap,
                    cstr!("Download failed (WinHTTP error %lu)."),
                    e
                );
            }
            break 'cleanup;
        }
        let mut status: u32 = 0;
        let mut st_sz: u32 = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            hReq,
            (19 | 536870912) as u32,
            ptr::null_mut::<u16>(),
            &raw mut status as *mut c_void,
            &raw mut st_sz,
            ptr::null_mut::<u32>(),
        );
        let mut length: u32 = 0;
        st_sz = size_of::<u32>() as u32;
        let has_length: bool = WinHttpQueryHeaders(
            hReq,
            (5 | 536870912) as u32,
            ptr::null_mut::<u16>(),
            &raw mut length as *mut c_void,
            &raw mut st_sz,
            ptr::null_mut::<u32>(),
        ) != 0;
        let mut range = [0u16; 96];
        st_sz = size_of::<[u16; 95]>() as u32;
        WinHttpQueryHeaders(
            hReq,
            53u32,
            ptr::null_mut::<u16>(),
            range.as_mut_ptr().cast::<c_void>(),
            &raw mut st_sz,
            ptr::null_mut::<u32>(),
        );
        let length = has_length.then_some(length);
        let Some(offset) = body_offset(status, length, &range, total, expected_size) else {
            // The server cannot go on from this part, so start over next time.
            keep_part = status != 206 && status != 416;
            if !err_buf.is_null() {
                snprintf!(
                    err_buf,
                    err_cap,
                    cstr!("Download returned HTTP %lu."),
                    status
                );
            }
            break 'cleanup;
        };
        total = offset;
        if SetFilePointerEx(hf, total as i64, ptr::null_mut(), 0) == 0 || SetEndOfFile(hf) == 0 {
            if !err_buf.is_null() {
                snprintf!(
                    err_buf,
                    err_cap,
                    cstr!("Disk write error saving update installer.")
                );
            }
            break 'cleanup;
        }
        chunk = malloc(65536usize).cast::<u8>();
        if chunk.is_null() {
            if !err_buf.is_null() {
                snprintf!(
                    err_buf,
                    err_cap,
                    cstr!("Out of memory during update download.")
                );
            }
            break 'cleanup;
        }

        let (mut mark, mut mark_time) = (total, GetTickCount64());
        'cycle1: loop {
            if info.automatic && !startup_update_allowed() {
                break 'cleanup; // switched off, or a manual check wants to go on with this file
            }
            // A server that sends a few bytes now and then never runs into the timeout.
            let now: u64 = GetTickCount64();
            if now - mark_time >= 30000 {
                if total - mark < 16384 {
                    if !err_buf.is_null() {
                        snprintf!(
                            err_buf,
                            err_cap,
                            cstr!("The connection is too slow for the update right now.")
                        );
                    }
                    break 'cleanup;
                }
                (mark, mark_time) = (total, now);
            }
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(hReq, &raw mut avail) == 0 {
                if !err_buf.is_null() {
                    snprintf!(
                        err_buf,
                        err_cap,
                        cstr!("Connection interrupted during update download.")
                    );
                }
                break 'cleanup;
            }
            if avail == 0u32 {
                break 'cycle1;
            }
            if avail > 65536u32 {
                avail = 65536u32;
            }
            let mut got: u32 = 0;
            if WinHttpReadData(hReq, chunk.cast::<c_void>(), avail, &raw mut got) == 0 {
                if !err_buf.is_null() {
                    snprintf!(
                        err_buf,
                        err_cap,
                        cstr!("Read error during update download.")
                    );
                }
                break 'cleanup;
            }
            if got == 0u32 {
                break 'cleanup;
            }
            if total + got as u64 > expected_size {
                if !err_buf.is_null() {
                    snprintf!(
                        err_buf,
                        err_cap,
                        cstr!("Update file exceeds safety size limit.")
                    );
                }
                keep_part = false;
                break 'cleanup;
            }
            let mut written: u32 = 0;
            if WriteFile(
                hf,
                chunk.cast::<c_void>(),
                got,
                &raw mut written,
                ptr::null_mut::<_OVERLAPPED>(),
            ) == 0
                || written != got
            {
                if !err_buf.is_null() {
                    snprintf!(
                        err_buf,
                        err_cap,
                        cstr!("Disk write error saving update installer.")
                    );
                }
                keep_part = false; // the disk may be full
                break 'cleanup;
            }
            total += got as u64;
        }
        if total != expected_size {
            if !err_buf.is_null() {
                snprintf!(
                    err_buf,
                    err_cap,
                    cstr!("Connection interrupted during update download.")
                );
            }
            break 'cleanup;
        }
        ok = true;
    }
    free(chunk.cast::<c_void>());
    if hf != INVALID_FILE {
        if CloseHandle(hf) == 0 {
            ok = false;
        }
        if !ok && (!keep_part || total == 0) {
            DeleteFileW(dst_path);
        }
    }
    WinHttpCloseHandle(hReq);
    WinHttpCloseHandle(hConn);
    WinHttpCloseHandle(hSess);
    ok
}

const INVALID_FILE: *mut c_void = -1isize as *mut c_void;
const HOUR: u64 = 3600 * 10_000_000; // in steps of Windows file times
const DAY: u64 = 24 * HOUR;

fn ticks(time: _FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

unsafe fn now_ticks() -> u64 {
    let mut now = core::mem::zeroed();
    GetSystemTimeAsFileTime(&mut now);
    ticks(now)
}

/// KRAM plans at most a day ahead. More than that means the clock was set back.
fn check_due(next: u64, now: u64) -> bool {
    now >= next || next - now > DAY + HOUR
}

/// The update kept in the temporary folder between starts: one signed record, and one
/// installer or the first part of it. The names are fixed, so there is never a second.
/// kram.iss knows them too, to delete the files when KRAM is uninstalled.
struct SavedUpdate {
    dir: [u16; 260],
}

/// Held by the one window that works on the saved update. Windows closes the file, and
/// removes it, even when KRAM ends in the middle.
struct UpdateTurn(*mut c_void);

impl Drop for UpdateTurn {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

impl SavedUpdate {
    unsafe fn open() -> Option<Self> {
        let mut dir = [0u16; 260];
        let n = GetTempPathW(dir.len() as u32, dir.as_mut_ptr()) as usize;
        (n != 0 && n < dir.len()).then_some(Self { dir })
    }

    unsafe fn path(&self, suffix: *mut u16) -> [u16; 520] {
        let mut path = [0u16; 520];
        let _ = swprintf!(
            path.as_mut_ptr(),
            path.len(),
            wide!("%sKRAM-Update-x64%s"),
            self.dir.as_ptr().cast_mut(),
            suffix
        );
        path
    }

    unsafe fn take_turn(&self, wait_ms: u64) -> Option<UpdateTurn> {
        let mut path = self.path(wide!(".lock"));
        let start = GetTickCount64();
        loop {
            // Nothing is shared, so a second window cannot open it.
            let file = CreateFileW(
                path.as_mut_ptr(),
                0x40000000,
                0,
                ptr::null_mut(),
                4,
                0x04200000, // delete on close, do not follow links
                ptr::null_mut(),
            );
            if file != INVALID_FILE {
                return Some(UpdateTurn(file));
            }
            // 32 is a busy window. 5 is a lock that Windows is just removing, or a folder KRAM
            // cannot write to. Anything else, such as a missing folder, will not change.
            let wait_ms = match GetLastError() {
                32 => wait_ms,
                5 => wait_ms.min(2_000),
                _ => 0,
            };
            if GetTickCount64() - start >= wait_ms {
                return None;
            }
            Sleep(100);
        }
    }

    /// The record an earlier start saved, if this KRAM would accept it from GitHub too.
    unsafe fn record(&self) -> Option<ReleaseProof> {
        let file = CreateFileW(
            self.path(wide!(".txt")).as_mut_ptr(),
            0x80000000,
            1,
            ptr::null_mut(),
            3,
            0x00200000,
            ptr::null_mut(),
        );
        if file == INVALID_FILE {
            return None;
        }
        let mut proof = PendingInstaller::EMPTY.proof;
        let mut len = 0u32;
        let ok = ReadFile(
            file,
            proof.record.as_mut_ptr().cast(),
            proof.record.len() as u32,
            &mut len,
            ptr::null_mut(),
        );
        CloseHandle(file);
        if ok == 0 {
            return None;
        }
        proof.len = len as usize;
        let (version, size) = update_manifest::claims(&proof.record[..proof.len])?;
        if version.len() >= proof.version.len() {
            return None;
        }
        for (to, &from) in proof.version.iter_mut().zip(version) {
            *to = from as i8;
        }
        proof.size = size;
        proof.digest().is_some().then_some(proof)
    }

    /// Saves the record of the release to download. Files of any other release go. The same
    /// record is written over itself each time, so that it never gets older than the files it
    /// belongs to, and is not lost when KRAM or the PC stops in the middle.
    unsafe fn save_record(&self, proof: &ReleaseProof) {
        let same = self.record() == Some(*proof);
        if !same {
            self.remove();
        }
        let file = CreateFileW(
            self.path(wide!(".txt")).as_mut_ptr(),
            0x40000000,
            0,
            ptr::null_mut(),
            if same { 3 } else { 1 },
            0x00200080, // do not follow links
            ptr::null_mut(),
        );
        if file != INVALID_FILE {
            let mut written = 0u32;
            WriteFile(
                file,
                proof.record.as_ptr().cast_mut().cast(),
                proof.len as u32,
                &mut written,
                ptr::null_mut(),
            );
            CloseHandle(file);
        }
    }

    unsafe fn remove(&self) {
        for suffix in [wide!(".txt"), wide!(".exe"), wide!(".exe.part")] {
            DeleteFileW(self.path(suffix).as_mut_ptr());
        }
    }
}

/// Deletes the saved update. A download that is still running keeps its own file open
/// and cleans up when it ends.
pub(crate) unsafe fn gui_updater_forget() {
    if let Some(saved) = SavedUpdate::open() {
        saved.remove();
    }
}

/// True when an earlier start already finished the download of this release.
pub(crate) unsafe fn gui_updater_has_installer(info: &GuiUpdateInfo) -> bool {
    SavedUpdate::open().is_some_and(|saved| {
        saved.record() == Some(info.proof)
            && GetFileAttributesW(saved.path(wide!(".exe")).as_mut_ptr()) != u32::MAX
    })
}

/// How many days an update file may stay. None is a file that is not ours.
fn days_to_keep(name: &[u16]) -> Option<u64> {
    let mut ascii = [0u8; 56];
    if name.len() > ascii.len() {
        return None;
    }
    for (out, &ch) in ascii.iter_mut().zip(name) {
        *out = u8::try_from(ch).ok()?;
    }
    let rest = ascii[..name.len()].strip_prefix(b"KRAM-Update-x64")?;
    if matches!(rest, b".txt" | b".exe" | b".exe.part") {
        return Some(14);
    }
    // KRAM 1.3.3 and older gave every download a new name.
    let rest = rest.strip_prefix(b"-")?;
    let ids = rest
        .strip_suffix(b".exe.part")
        .or_else(|| rest.strip_suffix(b".exe"))?;
    let mut parts = ids.split(|&b| b == b'-');
    let ours = [10, 20].into_iter().all(|limit| {
        parts
            .next()
            .is_some_and(|p| !p.is_empty() && p.len() <= limit && p.iter().all(u8::is_ascii_digit))
    }) && parts.next().is_none();
    ours.then_some(1)
}

// Reclaim a saved update nobody installs, and leftovers from crashes.
unsafe fn prune_downloads(saved: &SavedUpdate) {
    let n = wcslen(saved.dir.as_ptr().cast_mut());
    let mut path = saved.path(wide!("*"));
    let mut entry: _WIN32_FIND_DATAW = core::mem::zeroed();
    let search = FindFirstFileW(path.as_mut_ptr(), &mut entry);
    if search == INVALID_FILE {
        return;
    }
    let now = now_ticks();
    loop {
        let name = entry
            .cFileName
            .split(|&ch| ch == 0)
            .next()
            .unwrap_or_default();
        let age = now.abs_diff(ticks(entry.ftLastWriteTime));
        if entry.dwFileAttributes & 0x410 == 0
            && days_to_keep(name).is_some_and(|days| age > days * DAY)
        {
            path[n..n + name.len()].copy_from_slice(name);
            path[n + name.len()] = 0;
            DeleteFileW(path.as_mut_ptr());
        }
        if FindNextFileW(search, &mut entry) == 0 {
            break;
        }
    }
    FindClose(search);
}

/// What a new window should offer. Goes online at most once a day for each user, and
/// does nothing while another window is busy with the same update.
pub(crate) unsafe fn gui_updater_startup(info: &mut GuiUpdateInfo) -> bool {
    let Some(saved) = SavedUpdate::open() else {
        return false;
    };
    let Some(_turn) = saved.take_turn(0) else {
        return false;
    };
    prune_downloads(&saved);
    let record = saved.record();
    if record.is_none() {
        saved.remove(); // installed by now, or damaged
    }
    // With automatic updates off, a start only clears away what is left.
    if !startup_update_allowed() {
        return false;
    }
    let now = now_ticks();
    if check_due(gui_pref_load_next_update_check(), now) {
        // Written first, so that closing KRAM during a check does not repeat it at once.
        gui_pref_save_next_update_check(now + HOUR);
        if gui_updater_check(info) {
            gui_pref_save_next_update_check(now + DAY);
            info.automatic = true;
            return true;
        }
    }
    // Checked today already, or offline. Go on with the update from an earlier start.
    let Some(proof) = record else {
        return false;
    };
    *info = core::mem::zeroed();
    info.automatic = true;
    info.update_available = true;
    info.has_installer_asset = true;
    info.latest_version = proof.version;
    info.proof = proof;
    true
}

pub(crate) unsafe fn gui_updater_check(out: *mut GuiUpdateInfo) -> bool {
    if out.is_null() {
        return false;
    }
    memset(out.cast::<c_void>(), 0, size_of::<GuiUpdateInfo>());
    let mut wrepo: [u16; 128] = [0; 128];
    let mut url: [u16; 512] = [0; 512];
    gui_a2w(cstr!("bommerts/KRAM-Archiver"), wrepo.as_mut_ptr(), 128);
    let _ = swprintf!(
        &raw mut url as *mut u16,
        512usize,
        wide!("https://api.github.com/repos/%s/releases/latest"),
        &raw mut wrepo as *mut u16
    );
    let mut tok: [u16; 256] = [0; 256];
    let mut hdrs: [u16; 512] = [0; 512];
    if get_optional_github_token(tok.as_mut_ptr(), 256usize) {
        let _ = swprintf!(&raw mut hdrs as *mut u16, 512usize, wide!("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\nAuthorization: Bearer %s\r\n"), &raw mut tok as *mut u16);
    } else {
        wcscpy(
            hdrs.as_mut_ptr(),
            wide!("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n"),
        );
    }
    let mut status: u32 = 0;
    let mut body: KramBuf = unsafe { core::mem::zeroed() };
    buf_init(&raw mut body);
    if !winhttp_get_to_buf(
        url.as_mut_ptr(),
        hdrs.as_mut_ptr(),
        &raw mut status,
        HttpTarget::Body(&mut body, 2 * 1024 * 1024),
        &raw mut (*out).error as *mut i8,
        size_of::<[i8; 256]>(),
    ) {
        buf_free(&raw mut body);
        return false;
    }
    if status == 404u32 {
        snprintf!(
            &raw mut (*out).error as *mut i8,
            size_of::<[i8; 256]>(),
            cstr!("No published GitHub release found on %s (or repo is private)."),
            cstr!("bommerts/KRAM-Archiver")
        );
        buf_free(&raw mut body);
        return false;
    }
    if status == 401u32 || status == 403u32 {
        snprintf!(
            &raw mut (*out).error as *mut i8,
            size_of::<[i8; 256]>(),
            cstr!("GitHub API access denied or rate-limited (HTTP %lu)."),
            status
        );
        buf_free(&raw mut body);
        return false;
    }
    if status != 200u32 || body.len == 0 {
        snprintf!(
            &raw mut (*out).error as *mut i8,
            size_of::<[i8; 256]>(),
            cstr!("Unexpected response from GitHub Releases (HTTP %lu)."),
            status
        );
        buf_free(&raw mut body);
        return false;
    }

    let ok = read_release(body.data.cast(), &mut *out);
    buf_free(&raw mut body);
    if !ok {
        snprintf!(
            (*out).error.as_mut_ptr(),
            256,
            cstr!("Invalid GitHub release metadata.")
        );
        return false;
    }
    let info = &mut *out;
    if !info.update_available || !info.has_installer_asset || info.manifest.id == 0 {
        // A release without a signed record can only open the official release page.
        // GitHub no longer offers the saved update, so KRAM must not either.
        gui_updater_forget();
        return true;
    }
    if !fetch_manifest(info) {
        snprintf!(
            info.error.as_mut_ptr(),
            256,
            cstr!("Could not verify the signed KRAM update manifest. Installation blocked.")
        );
        return false;
    }
    true
}

// Read only the expected Windows assets. Construct URLs locally, so metadata
// can never supply an arbitrary destination for authenticated requests.
unsafe fn read_release(json: *mut i8, info: &mut GuiUpdateInfo) -> bool {
    let mut tag = [0i8; 64];
    if !json_obj_get_str(json, cstr!("tag_name"), tag.as_mut_ptr(), tag.len())
        || tag[0] != b'v' as i8
    {
        return false;
    }
    let version = core::ffi::CStr::from_ptr(tag.as_ptr().add(1)).to_bytes();
    if update_manifest::semver(version).is_none() {
        return false;
    }
    info.latest_version[..version.len()].copy_from_slice(&tag[1..1 + version.len()]);
    info.update_available = update_manifest::newer(version);
    if !info.update_available {
        return true;
    }
    let mut expected = [0i8; 96];
    snprintf!(
        expected.as_mut_ptr(),
        expected.len(),
        cstr!("KRAM-Setup-%s-x64.exe"),
        info.latest_version.as_mut_ptr()
    );
    let assets = json_obj_find_field(json, cstr!("assets"));
    if assets.is_null() || *assets != b'[' as i8 {
        return false;
    }
    let mut p = json_skip_ws(assets.add(1));
    while *p == b'{' as i8 {
        let mut name = [0i8; 160];
        if !json_obj_get_str(p, cstr!("name"), name.as_mut_ptr(), name.len()) {
            return false;
        }
        let asset = if strcmp(name.as_mut_ptr(), expected.as_mut_ptr()) == 0 {
            Some(&mut info.installer)
        } else if strcmp(name.as_mut_ptr(), cstr!("KRAM-Update-x64.txt")) == 0 {
            Some(&mut info.manifest)
        } else {
            None
        };
        if let Some(asset) = asset {
            if asset.id != 0
                || !json_obj_get_u64(p, cstr!("id"), &mut asset.id)
                || asset.id == 0
                || !json_obj_get_u64(p, cstr!("size"), &mut asset.size)
                || asset.size == 0
            {
                return false;
            }
        }
        p = json_skip_ws(json_skip_value(p));
        if *p != b',' as i8 {
            break;
        }
        p = json_skip_ws(p.add(1));
    }
    info.has_installer_asset = info.installer.id != 0;
    *p == b']' as i8
}

unsafe fn asset_url(info: &GuiUpdateInfo, manifest: bool, url: &mut [u16; 2048]) {
    let mut tok = [0u16; 256];
    let asset = if manifest {
        info.manifest
    } else {
        info.installer
    };
    // A saved record has no asset number. The public address works without one.
    if asset.id != 0 && get_optional_github_token(tok.as_mut_ptr(), tok.len()) {
        let mut api = [0u16; 256];
        let mut headers = [0u16; 512];
        let _ = swprintf!(
            api.as_mut_ptr(),
            api.len(),
            wide!("https://api.github.com/repos/bommerts/KRAM-Archiver/releases/assets/%llu"),
            asset.id
        );
        let _ = swprintf!(headers.as_mut_ptr(),headers.len(),wide!("Accept: application/octet-stream\r\nX-GitHub-Api-Version: 2022-11-28\r\nAuthorization: Bearer %s\r\n"),tok.as_mut_ptr());
        let mut status = 0;
        if winhttp_get_to_buf(
            api.as_mut_ptr(),
            headers.as_mut_ptr(),
            &mut status,
            HttpTarget::Location(url),
            ptr::null_mut(),
            0,
        ) && matches!(status, 301 | 302 | 303 | 307 | 308)
            && url[0] != 0
        {
            return;
        }
    }
    let mut v = [0u16; 64];
    gui_a2w(info.latest_version.as_ptr().cast_mut(), v.as_mut_ptr(), 64);
    if manifest {
        let _ = swprintf!(url.as_mut_ptr(),url.len(),wide!("https://github.com/bommerts/KRAM-Archiver/releases/download/v%s/KRAM-Update-x64.txt"),v.as_mut_ptr());
    } else {
        let _ = swprintf!(url.as_mut_ptr(),url.len(),wide!("https://github.com/bommerts/KRAM-Archiver/releases/download/v%s/KRAM-Setup-%s-x64.exe"),v.as_mut_ptr(),v.as_mut_ptr());
    }
}

unsafe fn fetch_manifest(info: &mut GuiUpdateInfo) -> bool {
    if info.manifest.size > update_manifest::MAX_MANIFEST as u64
        || info.installer.size > update_manifest::MAX_BYTES
    {
        return false;
    }
    let mut url = [0u16; 2048];
    asset_url(info, true, &mut url);
    let mut status = 0;
    let mut body = KramBuf::EMPTY;
    let ok = winhttp_get_to_buf(
        url.as_mut_ptr(),
        ptr::null_mut(),
        &mut status,
        HttpTarget::Body(&mut body, info.manifest.size as usize),
        info.error.as_mut_ptr(),
        info.error.len(),
    ) && status == 200
        && body.len == info.manifest.size as usize + 1;
    if ok {
        // The HTTP helper appends one NUL for JSON. It is not signed.
        let len = body.len - 1;
        let mut proof = PendingInstaller::EMPTY.proof;
        proof.record[..len].copy_from_slice(core::slice::from_raw_parts(body.data, len));
        proof.len = len;
        proof.version = info.latest_version;
        proof.size = info.installer.size;
        if proof.digest().is_some() {
            info.proof = proof;
        }
    }
    buf_free(&mut body);
    gui_updates_can_install(info)
}

// Keep the certificate from the chain actually accepted by WinVerifyTrust.
// Looking up a different signature separately could select the wrong signer.
unsafe fn trusted_signer(path: *mut u16, file: *mut c_void) -> *mut _CERT_CONTEXT {
    let mut policy: _GUID = _GUID {
        Data1: 11191659u32,
        Data2: 52548u16,
        Data3: 4560u16,
        Data4: [140u8, 194u8, 0u8, 192u8, 79u8, 194u8, 149u8, 238u8],
    };
    let mut image: WINTRUST_FILE_INFO_ = unsafe { core::mem::zeroed() };
    image.cbStruct = size_of::<WINTRUST_FILE_INFO_>() as u32;
    image.pcwszFilePath = path;
    image.hFile = file;
    let mut trust: _WINTRUST_DATA = unsafe { core::mem::zeroed() };
    trust.cbStruct = size_of::<_WINTRUST_DATA>() as u32;
    trust.dwUIChoice = 2u32;
    trust.fdwRevocationChecks = 1u32;
    trust.dwProvFlags = 128u32;
    trust.dwUnionChoice = 1u32;
    trust.anon.pFile = &raw mut image;
    trust.dwStateAction = 1u32;
    let mut cert: *mut _CERT_CONTEXT = ptr::null_mut::<_CERT_CONTEXT>();
    if WinVerifyTrust(
        (-1isize as *mut c_void).cast::<HWND__>(),
        &raw mut policy,
        &raw mut trust as *mut c_void,
    ) == 0
    {
        let provider: *mut _CRYPT_PROVIDER_DATA =
            WTHelperProvDataFromStateData(trust.hWVTStateData);
        let signer: *mut _CRYPT_PROVIDER_SGNR = if !provider.is_null() {
            WTHelperGetProvSignerFromChain(provider, 0u32, 0, 0u32)
        } else {
            ptr::null_mut::<_CRYPT_PROVIDER_SGNR>()
        };
        if !signer.is_null()
            && (*signer).csCertChain != 0
            && !(*signer).pasCertChain.is_null()
            && !(*(*signer).pasCertChain).pCert.is_null()
        {
            cert = CertDuplicateCertificateContext((*(*signer).pasCertChain).pCert);
        }
    }
    trust.dwStateAction = 2u32;
    WinVerifyTrust(
        (-1isize as *mut c_void).cast::<HWND__>(),
        &raw mut policy,
        &raw mut trust as *mut c_void,
    );
    cert
}

unsafe fn app_signer() -> *mut _CERT_CONTEXT {
    let mut path: [u16; 1024] = [0; 1024];
    let n: u32 = GetModuleFileNameW(ptr::null_mut::<HINSTANCE__>(), path.as_mut_ptr(), 1024u32);
    if n != 0 && n < 1024u32 {
        trusted_signer(path.as_mut_ptr(), ptr::null_mut::<c_void>())
    } else {
        ptr::null_mut::<_CERT_CONTEXT>()
    }
}

// Verify a freshly opened handle both after download and just before launch.
// Keep the final handle open without write/delete sharing through CreateProcess.
unsafe fn lock_trusted_installer(path: *mut u16, proof: &ReleaseProof) -> *mut c_void {
    const INVALID: *mut c_void = -1isize as *mut c_void;
    let Some(digest) = proof.digest() else {
        return INVALID;
    };
    let file = CreateFileW(
        path,
        0x80000000,
        1,
        ptr::null_mut(),
        3,
        0x00200000,
        ptr::null_mut(),
    );
    if file == INVALID {
        return INVALID;
    }
    let mut meta: _BY_HANDLE_FILE_INFORMATION = core::mem::zeroed();
    if GetFileInformationByHandle(file, &mut meta) == 0
        || meta.dwFileAttributes & (0x400 | 0x10) != 0 // reparse point or directory
        || meta.nNumberOfLinks != 1
        || !update_manifest::verify_installer(file, proof.size, &digest)
    {
        CloseHandle(file);
        return INVALID;
    }
    // A trusted Authenticode build still requires its matching publisher too.
    let app = app_signer();
    if !app.is_null() {
        let installer = trusted_signer(path, file);
        let matches = !installer.is_null()
            && CertComparePublicKeyInfo(
                1,
                &raw mut (*(*app).pCertInfo).SubjectPublicKeyInfo,
                &raw mut (*(*installer).pCertInfo).SubjectPublicKeyInfo,
            ) != 0;
        if !installer.is_null() {
            CertFreeCertificateContext(installer);
        }
        CertFreeCertificateContext(app);
        if !matches {
            CloseHandle(file);
            return INVALID;
        }
    }
    file
}

pub(crate) unsafe fn gui_updater_download(
    info: *mut GuiUpdateInfo,
    out: &mut PendingInstaller,
    err_buf: *mut i8,
    err_cap: usize,
) -> bool {
    *out = PendingInstaller::EMPTY;
    if !err_buf.is_null() && err_cap > 0 {
        *err_buf = 0;
    }
    let Some(info) = info.as_ref() else {
        return false;
    };
    if !gui_updates_can_install(info) || info.proof.digest().is_none() {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("A verified KRAM update manifest is required.")
            );
        }
        return false;
    }
    let Some(saved) = SavedUpdate::open() else {
        return false;
    };
    // The automatic download leaves the work to a window that is busy with it, but not to
    // one that only looks for a moment while it starts. A manual one waits longer, because
    // the automatic one it replaces may need 30 seconds to notice.
    let Some(_turn) = saved.take_turn(if info.automatic { 2_000 } else { 35_000 }) else {
        let busy = GetLastError() == 32;
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                if busy {
                    cstr!("Another KRAM window is downloading this update.")
                } else {
                    cstr!("Failed to create temporary update file.")
                }
            );
        }
        return false;
    };
    saved.save_record(&info.proof);
    let mut final_path = saved.path(wide!(".exe"));
    let mut part_path = saved.path(wide!(".exe.part"));
    let ready = lock_trusted_installer(final_path.as_mut_ptr(), &info.proof);
    if ready != INVALID_FILE {
        CloseHandle(ready);
        *out = PendingInstaller {
            path: final_path,
            proof: info.proof,
        };
        return true;
    }
    DeleteFileW(final_path.as_mut_ptr());

    let mut url = [0u16; 2048];
    asset_url(info, false, &mut url);
    // A damaged part from an earlier start costs one more download, not the update.
    let mut again = GetFileAttributesW(part_path.as_mut_ptr()) != u32::MAX;
    let verified = loop {
        if !winhttp_download_file(
            url.as_mut_ptr(),
            part_path.as_mut_ptr(),
            info,
            err_buf,
            err_cap,
        ) {
            return false;
        }
        SetLastError(0);
        let file = lock_trusted_installer(part_path.as_mut_ptr(), &info.proof);
        if file != INVALID_FILE {
            break file;
        }
        if GetLastError() == 32 {
            // A virus scanner has it open, for example. The next start checks it again.
            if !err_buf.is_null() {
                snprintf!(
                    err_buf,
                    err_cap,
                    cstr!("Another program is using the downloaded update. Please try again.")
                );
            }
            return false;
        }
        DeleteFileW(part_path.as_mut_ptr());
        if !again {
            // Without the record, the next try waits for the next check.
            saved.remove();
            if !err_buf.is_null() {
                snprintf!(
                    err_buf,
                    err_cap,
                    cstr!("The installer failed its KRAM update verification.")
                );
            }
            return false;
        }
        again = false;
    };
    CloseHandle(verified);
    if MoveFileExW(part_path.as_mut_ptr(), final_path.as_mut_ptr(), 8) == 0 {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed to finalize downloaded update installer.")
            );
        }
        return false;
    }
    *out = PendingInstaller {
        path: final_path,
        proof: info.proof,
    };
    true
}

/// Where this open file really is: an ordinary path without links in it. While the file
/// is open, Windows lets nobody rename it or a folder above it.
unsafe fn real_path(file: *mut c_void, path: &mut [u16; 520]) -> bool {
    let mut found = [0u16; 528];
    let n = GetFinalPathNameByHandleW(file, found.as_mut_ptr(), found.len() as u32, 0);
    if n == 0 || n as usize >= found.len() {
        return false;
    }
    let found = plain_path(&mut found);
    // Windows drops a dot at the end of an ordinary name. That would be another file.
    let cap = path.len() as u32;
    let n = GetFullPathNameW(found.as_mut_ptr(), cap, path.as_mut_ptr(), ptr::null_mut());
    n != 0 && n < cap && path[..=n as usize] == found[..=n as usize]
}

pub(crate) unsafe fn gui_updater_launch_installer(
    installer: &PendingInstaller,
    err_buf: *mut i8,
    err_cap: usize,
) -> bool {
    if !err_buf.is_null() && err_cap > 0usize {
        *err_buf = 0i8;
    }
    let installer_path = installer.path.as_ptr().cast_mut();
    if installer.is_empty() || installer.path[519] != 0 {
        if !err_buf.is_null() {
            snprintf!(err_buf, err_cap, cstr!("Missing installer path."));
        }
        return false;
    }
    // Pure per-user silent update (asInvoker, zero UAC prompt).
    // Inno Setup handles closing kramgui.exe and relaunching it via /KRAMUPDATE=1.
    let args: *mut u16 =
        wide!("/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /CLOSEAPPLICATIONS /FORCECLOSEAPPLICATIONS /KRAMUPDATE=1");
    let mut cmdline: [u16; 780] = [0; 780];
    let mut si: _STARTUPINFOW = unsafe { core::mem::zeroed() };
    memset(&raw mut si as *mut c_void, 0, size_of::<_STARTUPINFOW>());
    si.cb = size_of::<_STARTUPINFOW>() as u32;
    let mut pi: _PROCESS_INFORMATION = unsafe { core::mem::zeroed() };
    memset(
        &raw mut pi as *mut c_void,
        0,
        size_of::<_PROCESS_INFORMATION>(),
    );
    let verified: *mut c_void = lock_trusted_installer(installer_path, &installer.proof);
    if verified == -1isize as *mut c_void {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Update blocked. The installer no longer matches the verified KRAM release. Choose Help > Check for Updates to get it again.")
            );
        }
        return false;
    }
    // Start exactly the file that was checked. A link in the saved path can change.
    let mut path = [0u16; 520];
    let mut launched = 0;
    if real_path(verified, &mut path) {
        let _ = swprintf!(
            &raw mut cmdline as *mut u16,
            (MAX_PATH * 3) as usize,
            wide!("\"%s\" %s"),
            path.as_mut_ptr(),
            args
        );
        launched = CreateProcessW(
            path.as_mut_ptr(),
            cmdline.as_mut_ptr(),
            ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
            ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
            0,
            0u32,
            ptr::null_mut::<c_void>(),
            ptr::null_mut::<u16>(),
            &raw mut si,
            &raw mut pi,
        );
    }
    let err: u32 = GetLastError();
    CloseHandle(verified);
    if launched != 0 {
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
        return true;
    }
    if !err_buf.is_null() {
        snprintf!(
            err_buf,
            err_cap,
            cstr!("Failed to launch update installer (error %lu)."),
            err
        );
    }
    false
}

#[cfg(test)]
mod updater_tests {
    use super::*;
    use std::fs;
    use std::os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    };
    use std::path::PathBuf;

    // A folder of its own for each test. The real temporary folder stays out of it.
    fn saved_in(test: &str) -> (PathBuf, SavedUpdate) {
        let dir = std::env::temp_dir().join(format!("kram-{test}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut saved = SavedUpdate { dir: [0; 260] };
        let text = dir.join(""); // ends in a backslash, like GetTempPathW
        for (to, from) in saved.dir.iter_mut().zip(text.as_os_str().encode_wide()) {
            *to = from;
        }
        (dir, saved)
    }

    fn names(dir: &PathBuf) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn release(json: &core::ffi::CStr) -> Option<GuiUpdateInfo> {
        let mut info: GuiUpdateInfo = unsafe { core::mem::zeroed() };
        unsafe { read_release(json.as_ptr().cast_mut(), &mut info) }.then_some(info)
    }

    #[test]
    fn metadata_alone_never_allows_installation() {
        let mut info = release(cr#"{"tag_name":"v999999.0.0","assets":[{"name":"KRAM-Update-x64.txt","id":7,"size":240},{"name":"KRAM-Setup-999999.0.0-x64.exe","size":85000,"id":93}]}"#).unwrap();
        assert!(info.update_available && info.has_installer_asset);
        assert_eq!((info.installer.id, info.installer.size), (93, 85000));
        assert_eq!(info.manifest.id, 7);
        assert!(!gui_updates_can_install(&info));
        let mut pending = PendingInstaller::EMPTY;
        let mut error = [0i8; 256];
        assert!(!unsafe {
            gui_updater_download(&mut info, &mut pending, error.as_mut_ptr(), error.len())
        });
        assert!(pending.is_empty());
        assert_ne!(error[0], 0);
        let unsigned = release(cr#"{"tag_name":"v999999.0.0","assets":[{"name":"KRAM-Setup-999999.0.0-x64.exe","size":85000,"id":93}]}"#).unwrap();
        assert!(unsigned.has_installer_asset && !gui_updates_can_install(&unsigned));
    }

    #[test]
    fn only_exact_release_assets_are_eligible() {
        let wrong = release(cr#"{"tag_name":"v999999.0.0","assets":[{"name":"KRAM-Setup-1.0.0-x64.exe"},{"name":"KRAM-Setup-999999.0.0-arm64.exe"}]}"#).unwrap();
        assert!(wrong.update_available && !wrong.has_installer_asset);
        assert!(
            !release(cr#"{"tag_name":"v0.0.1"}"#)
                .unwrap()
                .update_available
        );
        for bad in [
            cr#"{"tag_name":"v999999.0.0","assets":[{"name":"KRAM-Update-x64.txt","id":1,"size":240},{"name":"KRAM-Update-x64.txt","id":2,"size":240}]}"#,
            cr#"{"tag_name":"v999999.0.0\u0000more","assets":[]}"#,
            cr#"{"tag_name":"v999999.0.0-beta","assets":[]}"#,
            cr#"{"tag_name":"v999999.0.0","assets":[{"name":"KRAM-Update-x64.txt","id":1,"size":24.0}]}"#,
        ] {assert!(release(bad).is_none());}
    }

    #[test]
    fn automatic_checks_are_a_day_apart() {
        let now = 1000 * DAY;
        assert!(check_due(0, now) && check_due(now, now));
        assert!(!check_due(now + 1, now) && !check_due(now + DAY, now));
        // A small clock correction does not repeat a check. A clock set back by
        // years does not stop the checks for years.
        assert!(!check_due(now + DAY, now - HOUR));
        assert!(check_due(now + DAY, now - HOUR - 1));
        assert!(check_due(u64::MAX, now));
    }

    #[test]
    fn one_window_at_a_time_works_on_the_update() {
        let (dir, saved) = saved_in("turn");
        let first = unsafe { saved.take_turn(0) };
        assert!(first.is_some());
        assert!(unsafe { saved.take_turn(150) }.is_none());
        drop(first);
        assert!(unsafe { saved.take_turn(0) }.is_some());
        assert!(names(&dir).is_empty());
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn a_saved_record_must_pass_the_signature_check_again() {
        let (dir, saved) = saved_in("record");
        let forged = format!(
            "KRAM-UPDATE-V1\n999999.3.2\nKRAM-Setup-999999.3.2-x64.exe\n85000\n{}\n{}\n",
            "ab".repeat(32),
            "cd".repeat(64)
        );
        let (version, size) = update_manifest::claims(forged.as_bytes()).unwrap();
        assert_eq!((version, size), (&b"999999.3.2"[..], 85000));
        // A real record of this version or an older one is as useless as a forged one.
        let installed = include_str!("../../dist/KRAM-Update-x64.txt");
        for record in [installed, &forged, "", "KRAM-UPDATE-V1\n", &"9".repeat(600)] {
            fs::write(dir.join("KRAM-Update-x64.txt"), record).unwrap();
            assert!(unsafe { saved.record() }.is_none(), "{record}");
        }
        for name in ["KRAM-Update-x64.exe", "KRAM-Update-x64.exe.part", "other"] {
            fs::write(dir.join(name), "MZ").unwrap();
        }
        unsafe { saved.remove() };
        assert_eq!(names(&dir), ["other"]);
        assert!(unsafe { saved.record() }.is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_partial_download_never_writes_through_a_link() {
        let (dir, saved) = saved_in("part");
        let victim = dir.join("victim");
        fs::write(&victim, "keep me").unwrap();
        fs::hard_link(&victim, dir.join("KRAM-Update-x64.exe.part")).unwrap();
        let mut path = unsafe { saved.path(wide!(".exe.part")) };
        let mut len = 0;
        let file = unsafe { open_partial(path.as_mut_ptr(), &mut len) };
        assert_eq!((file, len), (INVALID_FILE, 0));
        assert_eq!(names(&dir), ["victim"]);
        assert_eq!(fs::read(&victim).unwrap(), b"keep me");
        // A file of our own keeps what an earlier start wrote, for one writer at a time.
        fs::write(dir.join("KRAM-Update-x64.exe.part"), "first").unwrap();
        let file = unsafe { open_partial(path.as_mut_ptr(), &mut len) };
        assert_ne!(file, INVALID_FILE);
        assert_eq!(len, 5);
        let file = unsafe { fs::File::from_raw_handle(file) };
        let second = unsafe { open_partial(path.as_mut_ptr(), &mut len) };
        assert_eq!(second, INVALID_FILE);
        drop(file);
        fs::remove_dir_all(dir).unwrap();
    }

    // Makes this empty folder a junction. Starting "mklink" instead would pass on files that
    // other tests have open.
    fn link(folder: &PathBuf, target: &str) {
        extern "system" {
            fn DeviceIoControl(
                file: *mut c_void,
                code: u32,
                data: *const u16,
                size: u32,
                out: *mut c_void,
                cap: u32,
                got: *mut u32,
                overlapped: *mut c_void,
            ) -> i32;
        }
        let name: Vec<u16> = format!("\\??\\{target}").encode_utf16().collect();
        let bytes = name.len() as u16 * 2;
        // The tag 0xA0000003, the length, a gap, then where the real and the shown name are.
        let mut data = vec![3, 0xA000, bytes + 12, 0, 0, bytes, bytes + 2, 0];
        data.extend(name);
        data.extend([0, 0]);
        let folder = fs::OpenOptions::new()
            .write(true)
            .custom_flags(0x02200000) // a folder, and not where it leads
            .open(folder)
            .unwrap();
        let (handle, size, mut got) = (folder.as_raw_handle(), data.len() as u32 * 2, 0);
        let none = ptr::null_mut();
        let set = 0x900A4; // FSCTL_SET_REPARSE_POINT
        let done = unsafe {
            DeviceIoControl(
                handle.cast(),
                set,
                data.as_ptr(),
                size,
                none,
                0,
                &mut got,
                none,
            )
        };
        assert_ne!(done, 0);
    }

    #[test]
    fn a_link_that_changes_does_not_change_the_installer() {
        let (dir, _) = saved_in("link");
        let real = fs::canonicalize(&dir).unwrap(); // starts with \\?\
        let real = &real.to_str().unwrap()[4..];
        let found = |file: &fs::File| {
            let mut path = [0u16; 520];
            let known = unsafe { real_path(file.as_raw_handle().cast(), &mut path) };
            let len = path.iter().position(|&c| c == 0).unwrap();
            known.then(|| String::from_utf16(&path[..len]).unwrap())
        };
        let way = dir.join("way");
        for name in ["checked", "other"] {
            fs::create_dir(dir.join(name)).unwrap();
            fs::write(dir.join(name).join("setup.exe"), name).unwrap();
        }
        fs::create_dir(&way).unwrap();
        link(&way, &format!("{real}\\checked"));
        let file = fs::File::open(way.join("setup.exe")).unwrap();
        link(&way, &format!("{real}\\other"));
        assert_eq!(fs::read(way.join("setup.exe")).unwrap(), b"other");
        assert_eq!(found(&file), Some(format!("{real}\\checked\\setup.exe")));
        // An ordinary path cannot name this folder.
        let dot = PathBuf::from(format!("\\\\?\\{real}\\dot."));
        fs::create_dir(&dot).unwrap();
        fs::write(dot.join("setup.exe"), "dot").unwrap();
        assert_eq!(found(&fs::File::open(dot.join("setup.exe")).unwrap()), None);
        drop(file);
        fs::remove_dir(way).unwrap();
        fs::remove_dir_all(format!("\\\\?\\{real}")).unwrap();
    }

    #[test]
    fn only_the_missing_bytes_are_added_to_a_partial_download() {
        let offset = |status, length, range: &str, have| {
            let mut text = [0u16; 96];
            for (to, from) in text.iter_mut().zip(range.encode_utf16()) {
                *to = from;
            }
            unsafe { body_offset(status, length, &text, have, 3000) }
        };
        let rest = "bytes 1000-2999/3000";
        assert_eq!(offset(206, Some(2000), rest, 1000), Some(1000));
        assert_eq!(offset(206, None, rest, 1000), Some(1000));
        // A server without resume support sends the whole file.
        assert_eq!(offset(200, Some(3000), "", 1000), Some(0));
        assert_eq!(offset(200, Some(3000), "", 0), Some(0));
        assert_eq!(offset(200, None, "", 0), Some(0));
        // Any other range, a sign-in page and errors leave the file alone.
        for range in [
            "",
            "bytes 0-2999/3000",
            "bytes 1000-2999/4000",
            "bytes 1000-2999/30001",
        ] {
            assert_eq!(offset(206, Some(2000), range, 1000), None, "{range}");
        }
        assert_eq!(offset(206, Some(3000), "bytes 0-2999/3000", 0), None);
        assert_eq!(offset(200, Some(4147), "", 1000), None);
        assert_eq!(offset(200, Some(4147), "", 0), None);
        assert_eq!(offset(200, None, "", 1000), None);
        for status in [204, 302, 403, 404, 416, 429, 503] {
            assert_eq!(offset(status, Some(3000), rest, 1000), None);
        }
    }

    #[test]
    fn saved_files_go_after_two_weeks() {
        let (dir, saved) = saved_in("age");
        let now = std::time::SystemTime::now();
        let day = std::time::Duration::from_secs(86_400);
        for (name, time) in [
            ("KRAM-Update-x64.txt", now - day * 13),
            ("KRAM-Update-x64.exe", now - day * 15),
            ("KRAM-Update-x64.exe.part", now + day * 15), // the clock was wrong
            ("KRAM-Update-x64-1-2.exe", now - day * 2),
            ("KRAM-Update-x64-1-3.exe.part", now),
            ("KRAM-Update-x64.zip", now - day * 99),
        ] {
            let file = fs::File::create(dir.join(name)).unwrap();
            file.set_modified(time).unwrap();
        }
        unsafe { prune_downloads(&saved) };
        assert_eq!(
            names(&dir),
            [
                "KRAM-Update-x64-1-3.exe.part",
                "KRAM-Update-x64.txt",
                "KRAM-Update-x64.zip"
            ]
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cleanup_only_matches_update_files() {
        let days = |s: &str| days_to_keep(&s.encode_utf16().collect::<Vec<_>>());
        for saved in [
            "KRAM-Update-x64.txt",
            "KRAM-Update-x64.exe",
            "KRAM-Update-x64.exe.part",
        ] {
            assert_eq!(days(saved), Some(14));
        }
        assert_eq!(days("KRAM-Update-x64-456-123.exe"), Some(1));
        assert_eq!(
            days("KRAM-Update-x64-4294967295-18446744073709551615.exe.part"),
            Some(1)
        );
        for other in [
            "KRAM-Update-x64",
            "KRAM-Update-x64.exe.bak",
            "KRAM-Update-x64.txt.part",
            "KRAM-Update-x64--123.exe",
            "KRAM-Update-x64-3-4-5.exe",
            "KRAM-Update-x64-1-20.exe.bak",
            "KRAM-Update-x64-copy.exe",
            "KRAM-Setup-1.3.1-x64.exe",
        ] {
            assert_eq!(days(other), None, "{other}");
        }
    }
}
