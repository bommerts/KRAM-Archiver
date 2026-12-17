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

pub(crate) unsafe fn gui_updater_parse_semver(ver: *mut i8, out: *mut i32) -> bool {
    if ver.is_null() || out.is_null() {
        return false;
    }
    *out = {
        let slot = out.wrapping_add(1);
        *slot = {
            let slot = out.wrapping_add(2);
            *slot = 0;
            *slot
        };
        *slot
    };
    let mut p: *mut i8 = ver;
    while *p as i32 == b' ' as i32 || *p as i32 == 9 {
        p = p.wrapping_add(1);
    }
    if *p as i32 == b'v' as i32 || *p as i32 == b'V' as i32 {
        p = p.wrapping_add(1);
    }
    if isdigit(*p as u8 as i32) == 0 {
        return false;
    }
    'cycle2: for part in 0..3 {
        if isdigit(*p as u8 as i32) == 0 {
            break 'cycle2;
        }
        let mut val: i32 = 0;
        while isdigit(*p as u8 as i32) != 0 {
            val = val * 10 + (*p as i32 - b'0' as i32);
            if val > 999999 {
                val = 999999;
            }
            p = p.wrapping_add(1);
        }
        *out.wrapping_offset(part as isize) = val;
        if *p as i32 == b'.' as i32 {
            p = p.wrapping_add(1);
        } else {
            break 'cycle2;
        }
    }
    true
}

pub(crate) unsafe fn gui_updater_is_newer(remote_ver: *mut i8, local_ver: *mut i8) -> bool {
    let mut r: [i32; 3] = [0; 3];
    let mut l: [i32; 3] = [0; 3];
    if !gui_updater_parse_semver(remote_ver, r.as_mut_ptr()) {
        return false;
    }
    if !gui_updater_parse_semver(local_ver, l.as_mut_ptr()) {
        return false;
    }
    for i in 0..3 {
        if *(r.as_mut_ptr()).wrapping_offset(i as isize)
            != *(l.as_mut_ptr()).wrapping_offset(i as isize)
        {
            return *(r.as_mut_ptr()).wrapping_offset(i as isize)
                > *(l.as_mut_ptr()).wrapping_offset(i as isize);
        }
    }
    false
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
        if !out.is_null() && w + 1usize < cap {
            *out.wrapping_add({
                let before = w;
                w += 1;
                before
            }) = c;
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
    *out = strtoull(v, ptr::null_mut::<*mut i8>(), 10);
    true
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

// The release query follows redirects and reads the body. The asset
// query returns the location so the caller can check it before downloading.
enum HttpTarget<'a> {
    Body(&'a mut KramBuf),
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
    let (follow_redirects, out_location, loc_cap, out_body) = match target {
        HttpTarget::Body(body) => (true, ptr::null_mut(), 0, body as *mut KramBuf),
        HttpTarget::Location(text) => (false, text.as_mut_ptr(), text.len(), ptr::null_mut()),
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
    WinHttpSetOption(
        hReq,
        88u32,
        &raw mut redir as *mut c_void,
        size_of::<u32>() as u32,
    );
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
            let max_body: usize = (2 * 1024 * 1024) as usize;
            // 2 MB JSON cap
            'cycle1: loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(hReq, &raw mut avail) == 0 || avail == 0u32 {
                    break 'cycle1;
                }
                if avail > 65536u32 {
                    avail = 65536u32;
                }
                if (*out_body).len + avail as usize > max_body {
                    break 'cycle1;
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
                    break 'cycle1;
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

unsafe fn winhttp_download_file(
    url: *mut u16,
    extra_headers: *mut u16,
    dst_path: *mut u16,
    out_bytes: *mut u64,
    err_buf: *mut i8,
    err_cap: usize,
) -> bool {
    if !out_bytes.is_null() {
        *out_bytes = 0u64;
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
    WinHttpSetTimeouts(hSess, 10000, 15000, 30000, 120000);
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
    WinHttpSetOption(
        hReq,
        88u32,
        &raw mut redir as *mut c_void,
        size_of::<u32>() as u32,
    );
    if !extra_headers.is_null() && *extra_headers != 0 {
        WinHttpAddRequestHeaders(hReq, extra_headers, u32::MAX, 536870912u32 | 2147483648u32);
    }
    let mut ok: bool = false;
    let mut hf: *mut c_void = -1isize as *mut c_void;
    let mut chunk: *mut u8 = ptr::null_mut::<u8>();
    let mut total: u64 = 0;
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
        if !(200u32..300u32).contains(&status) {
            if !err_buf.is_null() {
                snprintf!(
                    err_buf,
                    err_cap,
                    cstr!("Download returned HTTP %lu."),
                    status
                );
            }
            break 'cleanup;
        }
        hf = CreateFileW(
            dst_path,
            1073741824u32,
            0u32,
            ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
            1u32,
            128u32,
            ptr::null_mut::<c_void>(),
        );
        if hf == -1isize as *mut c_void {
            if !err_buf.is_null() {
                snprintf!(
                    err_buf,
                    err_cap,
                    cstr!("Failed to create temporary update file.")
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
        let max_bytes: u64 = 256u64 * 1024u64 * 1024u64;
        'cycle1: loop {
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
                break 'cycle1;
            }
            if total + got as u64 > max_bytes {
                if !err_buf.is_null() {
                    snprintf!(
                        err_buf,
                        err_cap,
                        cstr!("Update file exceeds safety size limit.")
                    );
                }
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
                break 'cleanup;
            }
            total += got as u64;
        }
        if !out_bytes.is_null() {
            *out_bytes = total;
        }
        ok = true;
    }
    free(chunk.cast::<c_void>());
    if hf != -1isize as *mut c_void {
        if CloseHandle(hf) == 0 {
            ok = false;
        }
        if !ok {
            DeleteFileW(dst_path);
        }
    }
    WinHttpCloseHandle(hReq);
    WinHttpCloseHandle(hConn);
    WinHttpCloseHandle(hSess);
    ok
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
        HttpTarget::Body(&mut body),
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
    let json: *mut i8 = body.data.cast::<i8>();
    if !json_obj_get_str(
        json,
        cstr!("tag_name"),
        &raw mut (*out).latest_tag as *mut i8,
        size_of::<[i8; 64]>(),
    ) {
        snprintf!(
            &raw mut (*out).error as *mut i8,
            size_of::<[i8; 256]>(),
            cstr!("Release metadata missing tag_name.")
        );
        buf_free(&raw mut body);
        return false;
    }
    json_obj_get_str(
        json,
        cstr!("html_url"),
        &raw mut (*out).release_url as *mut i8,
        size_of::<[i8; 512]>(),
    );
    // Clean normalized version string
    let mut vp: *mut i8 = &raw mut (*out).latest_tag as *mut i8;
    if *vp as i32 == b'v' as i32 || *vp as i32 == b'V' as i32 {
        vp = vp.wrapping_add(1);
    }
    snprintf!(
        &raw mut (*out).latest_version as *mut i8,
        size_of::<[i8; 64]>(),
        cstr!("%s"),
        vp
    );
    // Only the official x64 setup for this tag can be an update.
    let mut expected = [0i8; 96];
    snprintf!(
        expected.as_mut_ptr(),
        expected.len(),
        cstr!("KRAM-Setup-%s-x64.exe"),
        vp
    );
    let assets: *mut i8 = json_obj_find_field(json, cstr!("assets"));
    if !assets.is_null() && *assets as i32 == b'[' as i32 {
        let mut p: *mut i8 = assets.wrapping_add(1);
        'cycle1: loop {
            p = json_skip_ws(p);
            if *p == 0 || *p as i32 == b']' as i32 {
                break 'cycle1;
            }
            if *p as i32 == b',' as i32 {
                p = p.wrapping_add(1);
                continue 'cycle1;
            }
            if *p as i32 == b'{' as i32 {
                let mut aname: [i8; 160] = [0; 160];
                let mut adl: [i8; 512] = [0; 512];
                let mut aapi: [i8; 512] = [0; 512];
                let mut asz: u64 = 0;
                json_obj_get_str(p, cstr!("name"), aname.as_mut_ptr(), size_of::<[i8; 160]>());
                json_obj_get_str(
                    p,
                    cstr!("browser_download_url"),
                    adl.as_mut_ptr(),
                    size_of::<[i8; 512]>(),
                );
                json_obj_get_str(p, cstr!("url"), aapi.as_mut_ptr(), size_of::<[i8; 512]>());
                json_obj_get_u64(p, cstr!("size"), &raw mut asz);
                if _stricmp(aname.as_mut_ptr(), expected.as_mut_ptr()) == 0
                    && (adl[0] != 0 || aapi[0] != 0)
                {
                    snprintf!(
                        &raw mut (*out).asset_name as *mut i8,
                        size_of::<[i8; 160]>(),
                        cstr!("%s"),
                        &raw mut aname as *mut i8
                    );
                    snprintf!(
                        &raw mut (*out).download_url as *mut i8,
                        size_of::<[i8; 512]>(),
                        cstr!("%s"),
                        &raw mut adl as *mut i8
                    );
                    snprintf!(
                        &raw mut (*out).api_asset_url as *mut i8,
                        size_of::<[i8; 512]>(),
                        cstr!("%s"),
                        &raw mut aapi as *mut i8
                    );
                    (*out).asset_size = asz;
                    (*out).has_installer_asset = true;
                    break 'cycle1;
                }
            }
            p = json_skip_value(p);
        }
    }
    (*out).checked = true;
    (*out).update_available = gui_updater_is_newer(&raw mut (*out).latest_tag as *mut i8, VERSION);
    buf_free(&raw mut body);
    true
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

// Deny writers and deletion from signature verification through CreateProcess.
unsafe fn lock_trusted_installer(path: *mut u16) -> *mut c_void {
    let file: *mut c_void = CreateFileW(
        path,
        2147483648u32,
        1u32,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        3u32,
        128u32,
        ptr::null_mut::<c_void>(),
    );
    if file == -1isize as *mut c_void {
        return file;
    }
    let app: *mut _CERT_CONTEXT = app_signer();
    let installer: *mut _CERT_CONTEXT = if !app.is_null() {
        trusted_signer(path, file)
    } else {
        ptr::null_mut::<_CERT_CONTEXT>()
    };
    let ok: bool = !app.is_null()
        && !installer.is_null()
        && CertComparePublicKeyInfo(
            1u32,
            &raw mut (*(*app).pCertInfo).SubjectPublicKeyInfo,
            &raw mut (*(*installer).pCertInfo).SubjectPublicKeyInfo,
        ) != 0;
    if !installer.is_null() {
        CertFreeCertificateContext(installer);
    }
    if !app.is_null() {
        CertFreeCertificateContext(app);
    }
    if !ok {
        CloseHandle(file);
        return -1isize as *mut c_void;
    }
    file
}

// Unsigned builds can notify users and link to the official release.
// Downloading and launching an installer still requires a trusted signer.
pub(crate) unsafe fn gui_updates_can_install() -> bool {
    let app = app_signer();
    if app.is_null() {
        return false;
    }
    CertFreeCertificateContext(app);
    true
}

pub(crate) unsafe fn gui_updater_download(
    info: *mut GuiUpdateInfo,
    out_installer_path: *mut u16,
    out_cap: usize,
    err_buf: *mut i8,
    err_cap: usize,
) -> bool {
    if !err_buf.is_null() && err_cap > 0usize {
        *err_buf = 0i8;
    }
    if info.is_null()
        || !(*info).has_installer_asset
        || (*info).download_url[0] == 0 && (*info).api_asset_url[0] == 0
    {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Release does not contain a Windows installer (.exe) asset.")
            );
        }
        return false;
    }
    if !gui_updates_can_install() {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Automatic installation requires a trusted, signed copy of KRAM.")
            );
        }
        return false;
    }
    let mut tmp_dir: [u16; 260] = [0; 260];
    let temp_len: u32 = GetTempPathW(MAX_PATH as u32, tmp_dir.as_mut_ptr());
    if temp_len == 0 || temp_len >= MAX_PATH as u32 {
        return false;
    }
    // Sanitize version tag for safe temp filename
    let mut wver: [u16; 64] = [0; 64];
    let mut wi: usize = 0;
    {
        let mut i: usize = 0;
        while *(&raw mut (*info).latest_version as *mut i8).wrapping_add(i) != 0
            && wi + 1usize < 64usize
        {
            let c: i8 = *(&raw mut (*info).latest_version as *mut i8).wrapping_add(i);
            if isalnum(c as u8 as i32) != 0
                || c as i32 == b'.' as i32
                || c as i32 == b'-' as i32
                || c as i32 == b'_' as i32
            {
                *(wver.as_mut_ptr()).wrapping_add({
                    let before = wi;
                    wi += 1;
                    before
                }) = c as u16;
            }
            i += 1usize;
        }
    }
    if wi == 0usize {
        wcscpy(wver.as_mut_ptr(), wide!("latest"));
    }
    let mut final_path: [u16; 520] = [0; 520];
    let mut part_path: [u16; 520] = [0; 520];
    let _ = swprintf!(
        &raw mut final_path as *mut u16,
        (MAX_PATH * 2) as usize,
        wide!("%sKRAM-%s-%lu-%llu.exe"),
        &raw mut tmp_dir as *mut u16,
        &raw mut wver as *mut u16,
        GetCurrentProcessId(),
        GetTickCount64()
    );
    let _ = swprintf!(
        &raw mut part_path as *mut u16,
        (MAX_PATH * 2) as usize,
        wide!("%s.part"),
        &raw mut final_path as *mut u16
    );
    if out_installer_path.is_null() || wcslen(final_path.as_mut_ptr()) >= out_cap {
        return false;
    }
    let mut tok: [u16; 256] = [0; 256];
    let has_tok: bool = get_optional_github_token(tok.as_mut_ptr(), 256usize);
    let mut dl_url: [u16; 2048] = [0; 2048];
    if has_tok && (*info).api_asset_url[0] != 0 {
        // Resolve signed download Location using GitHub API asset endpoint (works for private repos)
        let mut api_w: [u16; 1024] = [0; 1024];
        let mut hdrs: [u16; 512] = [0; 512];
        gui_a2w(
            &raw mut (*info).api_asset_url as *mut i8,
            api_w.as_mut_ptr(),
            1024,
        );
        let _ = swprintf!(&raw mut hdrs as *mut u16, 512usize, wide!("Accept: application/octet-stream\r\nX-GitHub-Api-Version: 2022-11-28\r\nAuthorization: Bearer %s\r\n"), &raw mut tok as *mut u16);
        let mut st: u32 = 0;
        if winhttp_get_to_buf(
            &raw mut api_w as *mut u16,
            &raw mut hdrs as *mut u16,
            &raw mut st,
            HttpTarget::Location(&mut dl_url),
            err_buf,
            err_cap,
        ) && (st == 301u32 || st == 302u32 || st == 303u32 || st == 307u32 || st == 308u32)
            && dl_url[0] != 0
        {
        } else {
            dl_url[0] = 0u16;
        }
    }
    if dl_url[0] == 0 {
        gui_a2w(
            &raw mut (*info).download_url as *mut i8,
            dl_url.as_mut_ptr(),
            2048,
        );
    }
    let mut got_bytes: u64 = 0;
    if !winhttp_download_file(
        dl_url.as_mut_ptr(),
        ptr::null_mut::<u16>(),
        part_path.as_mut_ptr(),
        &raw mut got_bytes,
        err_buf,
        err_cap,
    ) {
        return false;
    }
    let mut valid_pe: bool = false;
    if got_bytes >= 65536u64 && ((*info).asset_size == 0u64 || got_bytes == (*info).asset_size) {
        let hf: *mut c_void = CreateFileW(
            part_path.as_mut_ptr(),
            2147483648u32,
            1u32,
            ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
            3u32,
            128u32,
            ptr::null_mut::<c_void>(),
        );
        if hf != -1isize as *mut c_void {
            let mut mz: [u8; 2] = [0; 2];
            let mut rd: u32 = 0;
            if ReadFile(
                hf,
                mz.as_mut_ptr() as *mut c_void,
                2u32,
                &raw mut rd,
                ptr::null_mut::<_OVERLAPPED>(),
            ) != 0
                && rd == 2u32
                && mz[0] as i32 == b'M' as i32
                && mz[1] as i32 == b'Z' as i32
            {
                valid_pe = true;
            }
            CloseHandle(hf);
        }
    }
    let verified: *mut c_void = if valid_pe {
        lock_trusted_installer(part_path.as_mut_ptr())
    } else {
        -1isize as *mut c_void
    };
    if verified == -1isize as *mut c_void {
        DeleteFileW(part_path.as_mut_ptr());
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("The update failed its file or publisher signature check.")
            );
        }
        return false;
    }
    CloseHandle(verified);
    if MoveFileExW(part_path.as_mut_ptr(), final_path.as_mut_ptr(), 8u32) == 0 {
        DeleteFileW(part_path.as_mut_ptr());
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed to finalize downloaded update installer.")
            );
        }
        return false;
    }
    if !out_installer_path.is_null() && out_cap > 0usize {
        wcsncpy(
            out_installer_path,
            final_path.as_mut_ptr(),
            out_cap - 1usize,
        );
        *out_installer_path.wrapping_add(out_cap - 1usize) = 0u16;
    }
    true
}

pub(crate) unsafe fn gui_updater_launch_installer(
    installer_path: *mut u16,
    err_buf: *mut i8,
    err_cap: usize,
) -> bool {
    if !err_buf.is_null() && err_cap > 0usize {
        *err_buf = 0i8;
    }
    if installer_path.is_null() || *installer_path == 0 {
        if !err_buf.is_null() {
            snprintf!(err_buf, err_cap, cstr!("Missing installer path."));
        }
        return false;
    }
    // Pure per-user silent update (asInvoker, zero UAC prompt).
    // Inno Setup handles closing kramgui.exe and relaunching it via /KRAMUPDATE=1.
    let args: *mut u16 =
        wide!("/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /CLOSEAPPLICATIONS /KRAMUPDATE=1");
    let mut cmdline: [u16; 780] = [0; 780];
    let _ = swprintf!(
        &raw mut cmdline as *mut u16,
        (MAX_PATH * 3) as usize,
        wide!("\"%s\" %s"),
        installer_path,
        args
    );
    let mut si: _STARTUPINFOW = unsafe { core::mem::zeroed() };
    memset(&raw mut si as *mut c_void, 0, size_of::<_STARTUPINFOW>());
    si.cb = size_of::<_STARTUPINFOW>() as u32;
    let mut pi: _PROCESS_INFORMATION = unsafe { core::mem::zeroed() };
    memset(
        &raw mut pi as *mut c_void,
        0,
        size_of::<_PROCESS_INFORMATION>(),
    );
    let verified: *mut c_void = lock_trusted_installer(installer_path);
    if verified == -1isize as *mut c_void {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Update blocked. The KRAM publisher signature could not be verified.")
            );
        }
        return false;
    }
    let launched: i32 = CreateProcessW(
        installer_path,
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
