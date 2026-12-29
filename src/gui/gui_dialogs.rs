use crate::*;
const MAX_PATH: i32 = 260;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PackDlgState {
    pub(crate) cfg: *mut GuiPackCfg,
    pub(crate) in_paths: *mut *mut i8,
    pub(crate) n_paths: usize,
    pub(crate) src_summary: [u16; 256],
    pub(crate) h_path: *mut HWND__,
    pub(crate) h_model: *mut HWND__,
    pub(crate) h_fp8: *mut HWND__,
    pub(crate) h_ctx: *mut HWND__,
    pub(crate) h_split: *mut HWND__,
    pub(crate) done: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ExtDlgState {
    pub(crate) cfg: *mut GuiExtractCfg,
    pub(crate) archive_path: *mut i8,
    pub(crate) h_dir: *mut HWND__,
    pub(crate) done: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ConvDlgState {
    pub(crate) cfg: *mut GuiConvertCfg,
    pub(crate) src_archive: *mut i8,
    pub(crate) h_path: *mut HWND__,
    pub(crate) h_split: *mut HWND__,
    pub(crate) done: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ProgDlgState {
    pub(crate) task: *mut GuiOpTask,
    pub(crate) hwnd: *mut HWND__,
    pub(crate) h_open: *mut HWND__,
    pub(crate) h_close: *mut HWND__,
    pub(crate) h_thread: *mut c_void,
    pub(crate) start_sec: f64,
    pub(crate) anim_tick: i32,
    pub(crate) pct_x100: i32,
    pub(crate) stage_cs: _RTL_CRITICAL_SECTION,
    pub(crate) stage_text: [i8; 128],
    pub(crate) shown: bool,
    pub(crate) finished: bool,
    pub(crate) done: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PvDlgState {
    pub(crate) title: *mut i8,
    pub(crate) data: *mut u8,
    pub(crate) len: usize,
    pub(crate) hex_mode: bool,
    pub(crate) h_edit: *mut HWND__,
    pub(crate) done: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct InfoDlgState {
    pub(crate) path: *mut i8,
    pub(crate) lst: *mut KramArcListing,
    pub(crate) done: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SettingsUpdEv {
    pub(crate) status_kind: i32,
    pub(crate) finished: bool,
    pub(crate) version: [u16; 64],
    pub(crate) msg: [u16; 320],
    pub(crate) installer: PendingInstaller,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SettingsUpdJob {
    pub(crate) dlg: *mut HWND__,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SettingsShellEv {
    pub(crate) status_kind: i32,
    pub(crate) msg: [u16; 320],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SettingsShellJob {
    pub(crate) dlg: *mut HWND__,
    pub(crate) is_register: bool,
    pub(crate) remove_assoc: bool,
    pub(crate) had_menus: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SettingsDlgState {
    pub(crate) owner: *mut HWND__,
    pub(crate) on_theme_changed: Option<unsafe extern "C" fn(*mut HWND__)>,
    pub(crate) h_reg: *mut HWND__,
    pub(crate) h_def_apps: *mut HWND__,
    pub(crate) h_unreg: *mut HWND__,
    pub(crate) h_keep_assoc: *mut HWND__,
    pub(crate) h_upd_check: *mut HWND__,
    pub(crate) shell_status: GuiShellStatus,
    pub(crate) keep_krm_assoc: bool,
    pub(crate) upd_busy: bool,
    pub(crate) shell_busy: bool,
    pub(crate) shell_busy_is_reg: bool,
    pub(crate) status_msg: [u16; 320],
    pub(crate) status_kind: i32,
    pub(crate) done: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct AbtState {
    pub(crate) done: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct UpdPromptState {
    pub(crate) new_version: [u16; 64],
    pub(crate) install_now: bool,
    pub(crate) done: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MsgboxState {
    pub(crate) text: *mut u16,
    pub(crate) flags: u32,
    pub(crate) result: i32,
    pub(crate) text_x: i32,
    pub(crate) text_y: i32,
    pub(crate) text_w: i32,
    pub(crate) text_h: i32,
    pub(crate) btn_y: i32,
    pub(crate) done: bool,
}

// KRAM Themed Modal Dialogs (Light / Dark / System on EVERY Window!)
// - Add to Archive, Extract To, Convert Archive, Threaded Progress,
// Quick Preview Viewer (Text/Hex), Archive Info, Settings/Shell Menu, About
unsafe fn center_window(hwnd: *mut HWND__, owner: *mut HWND__) {
    let mut wr: tagRECT = unsafe { core::mem::zeroed() };
    let mut pr: tagRECT = unsafe { core::mem::zeroed() };
    GetWindowRect(hwnd, &raw mut wr);
    let w: i32 = wr.right - wr.left;
    let h: i32 = wr.bottom - wr.top;
    if !owner.is_null() && IsWindowVisible(owner) != 0 {
        GetWindowRect(owner, &raw mut pr);
    } else {
        SystemParametersInfoW(48u32, 0u32, &raw mut pr as *mut c_void, 0u32);
    }
    let mut x: i32 = pr.left + (pr.right - pr.left - w) / 2;
    let mut y: i32 = pr.top + (pr.bottom - pr.top - h) / 2;
    let mut wa: tagRECT = unsafe { core::mem::zeroed() };
    SystemParametersInfoW(48u32, 0u32, &raw mut wa as *mut c_void, 0u32);
    if x < wa.left {
        x = wa.left;
    }
    if y < wa.top {
        y = wa.top;
    }
    if x + w > wa.right {
        x = wa.right - w;
    }
    if y + h > wa.bottom {
        y = wa.bottom - h;
    }
    SetWindowPos(hwnd, ptr::null_mut::<HWND__>(), x, y, 0, 0, (1 | 4) as u32);
}

const PM_REMOVE: u32 = 1;
const QS_ALLINPUT: u32 = 0x1cff;
const MWMO_INPUTAVAILABLE: u32 = 4;

/// Waits for the next message to a dialog. False once it is done or KRAM is quitting.
unsafe fn next_message(msg: &mut tagMSG, done: *const bool) -> bool {
    while !*done {
        if PeekMessageW(msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                // The main window is gone. Pass this on, or its own loop waits forever.
                PostQuitMessage(msg.wParam as i32);
                return false;
            }
            if *done {
                return false;
            }
            return true;
        }
        // Windows and installers hand their close request straight to the window.
        // GetMessageW would answer it and wait on, so look at the flag in between.
        if !*done {
            MsgWaitForMultipleObjectsEx(
                0,
                ptr::null_mut(),
                u32::MAX,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
        }
    }
    false
}

unsafe fn run_modal_loop_ex(
    hwnd: *mut HWND__,
    owner: *mut HWND__,
    done_flag: *mut bool,
    show_initially: bool,
) {
    if !owner.is_null() {
        EnableWindow(owner, 0);
    }
    if show_initially {
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
    }
    let mut msg: tagMSG = unsafe { core::mem::zeroed() };
    'cycle1: while next_message(&mut msg, done_flag) {
        if msg.message == 256u32 && msg.wParam == 27usize {
            SendMessageW(hwnd, 16u32, 0usize, 0isize);
            continue 'cycle1;
        }
        if IsDialogMessageW(hwnd, &raw mut msg) == 0 {
            TranslateMessage(&raw mut msg);
            DispatchMessageW(&raw mut msg);
        }
    }
    if !owner.is_null() {
        EnableWindow(owner, 1);
        SetForegroundWindow(owner);
    }
    if IsWindow(hwnd) != 0 {
        DestroyWindow(hwnd);
    }
}

unsafe fn run_modal_loop(hwnd: *mut HWND__, owner: *mut HWND__, done_flag: *mut bool) {
    run_modal_loop_ex(hwnd, owner, done_flag, true);
}

unsafe fn handle_common_ctlcolor(msg: u32, hdc: *mut HDC__) -> isize {
    if msg == 312u32 {
        SetTextColor(hdc, g_theme.text_primary);
        SetBkColor(hdc, g_theme.bg_window);
        return g_theme.br_window as isize;
    }
    if msg == 307u32 || msg == 308u32 {
        SetTextColor(hdc, g_theme.text_primary);
        SetBkColor(hdc, g_theme.bg_input);
        return g_theme.br_input as isize;
    }
    if msg == 309u32 {
        SetTextColor(hdc, g_theme.text_primary);
        SetBkColor(hdc, g_theme.bg_window);
        return g_theme.br_window as isize;
    }
    0isize
}

unsafe fn draw_seg_button_icon(
    dis: *mut tagDRAWITEMSTRUCT,
    active: bool,
    active_col: u32,
    icon_id: i32,
) {
    let hdc: *mut HDC__ = (*dis).hDC;
    let mut rc: tagRECT = (*dis).rcItem;
    FillRect(hdc, &raw mut rc, g_theme.br_window);
    let bg: u32 = if active {
        active_col
    } else {
        g_theme.bg_elevated
    };
    let fg: u32 = if active {
        (255 | 255 << 8) as u32 | 255u32 << 16
    } else {
        g_theme.text_primary
    };
    let brd: u32 = if active {
        active_col
    } else {
        g_theme.border_strong
    };
    gui_fill_round_rect(hdc, &raw mut rc, gui_dpi(6), bg, brd);
    let mut txt: [u16; 128] = [0; 128];
    GetWindowTextW((*dis).hwndItem, txt.as_mut_ptr(), 128);
    SetBkMode(hdc, 1);
    SetTextColor(hdc, fg);
    let of: *mut c_void = SelectObject(
        hdc,
        (if active {
            g_theme.font_ui_bold
        } else {
            g_theme.font_ui
        })
        .cast::<c_void>(),
    );
    if icon_id > 0 {
        let mut tsz: tagSIZE = unsafe { core::mem::zeroed() };
        GetTextExtentPoint32W(
            hdc,
            txt.as_mut_ptr(),
            wcslen(txt.as_mut_ptr()) as i32,
            &raw mut tsz,
        );
        let isz: i32 = gui_dpi(15);
        let gap: i32 = gui_dpi(6);
        let total_w: i32 = isz + gap + tsz.cx;
        let start_x: i32 = (rc.left + rc.right - total_w) / 2;
        let cy: i32 = (rc.top + rc.bottom) / 2;
        gui_draw_vector_icon(
            hdc,
            start_x + isz / 2,
            cy,
            isz,
            icon_id,
            if active {
                (255 | 255 << 8) as u32 | 255u32 << 16
            } else {
                active_col
            },
        );
        let mut tr: tagRECT = tagRECT {
            left: start_x + isz + gap,
            top: rc.top,
            right: rc.right - gui_dpi(4),
            bottom: rc.bottom,
        };
        DrawTextW(hdc, txt.as_mut_ptr(), -1, &raw mut tr, (4 | 32) as u32);
    } else {
        DrawTextW(hdc, txt.as_mut_ptr(), -1, &raw mut rc, (1 | 4 | 32) as u32);
    }
    SelectObject(hdc, of);
}

unsafe fn draw_seg_button(dis: *mut tagDRAWITEMSTRUCT, active: bool, active_col: u32) {
    draw_seg_button_icon(dis, active, active_col, 0);
}

unsafe fn make_label(
    parent: *mut HWND__,
    txt: *mut u16,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    bold: bool,
) -> *mut HWND__ {
    let hw: *mut HWND__ = CreateWindowExW(
        0u32,
        wide!("STATIC"),
        txt,
        (1073741824 | 268435456) as u32,
        gui_dpi(x),
        gui_dpi(y),
        gui_dpi(w),
        gui_dpi(h),
        parent,
        ptr::null_mut::<HMENU__>(),
        g_hinst,
        ptr::null_mut::<c_void>(),
    );
    SendMessageW(
        hw,
        48u32,
        (if bold {
            g_theme.font_ui_bold
        } else {
            g_theme.font_ui
        }) as usize,
        1isize,
    );
    hw
}

unsafe fn make_edit(
    parent: *mut HWND__,
    id: i32,
    txt: *mut u16,
    [x, y, w, h]: [i32; 4],
) -> *mut HWND__ {
    let hw: *mut HWND__ = CreateWindowExW(
        0u32,
        wide!("EDIT"),
        txt,
        1073741824 | 268435456 | 8388608 | 65536 | 128,
        gui_dpi(x),
        gui_dpi(y),
        gui_dpi(w),
        gui_dpi(h),
        parent,
        id as isize as *mut HMENU__,
        g_hinst,
        ptr::null_mut::<c_void>(),
    );
    SendMessageW(hw, 48u32, g_theme.font_ui as usize, 1isize);
    gui_theme_apply_control(hw);
    hw
}

unsafe fn make_btn(
    parent: *mut HWND__,
    id: i32,
    txt: *mut u16,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> *mut HWND__ {
    let hw: *mut HWND__ = CreateWindowExW(
        0u32,
        wide!("BUTTON"),
        txt,
        (1073741824 | 268435456 | 65536 | 11) as u32,
        gui_dpi(x),
        gui_dpi(y),
        gui_dpi(w),
        gui_dpi(h),
        parent,
        id as isize as *mut HMENU__,
        g_hinst,
        ptr::null_mut::<c_void>(),
    );
    SendMessageW(hw, 48u32, g_theme.font_ui as usize, 1isize);
    hw
}

pub(crate) unsafe fn gui_browse_folder(
    owner: *mut HWND__,
    title: *mut u16,
    out_dir: *mut i8,
    out_cap: usize,
) -> bool {
    static mut k_clsid_file_open_dlg: _GUID = _GUID {
        Data1: 3692845724u32,
        Data2: 59530u16,
        Data3: 19934u16,
        Data4: [165u8, 161u8, 96u8, 248u8, 42u8, 32u8, 174u8, 247u8],
    };
    static mut k_iid_file_open_dlg: _GUID = _GUID {
        Data1: 3581702792u32,
        Data2: 54445u16,
        Data3: 18280u16,
        Data4: [190u8, 2u8, 157u8, 150u8, 149u8, 50u8, 217u8, 96u8],
    };
    let mut pfd: *mut IFileOpenDialog = ptr::null_mut::<IFileOpenDialog>();
    let hr: i32 = CoCreateInstance(
        &raw mut k_clsid_file_open_dlg,
        ptr::null_mut::<IUnknown>(),
        CLSCTX_INPROC_SERVER as u32,
        &raw mut k_iid_file_open_dlg,
        &raw mut pfd as *mut *mut c_void,
    );
    if hr >= 0 && !pfd.is_null() {
        let mut opts: u32 = 0;
        if ((*(*pfd).lpVtbl).GetOptions).unwrap()(pfd, &raw mut opts) >= 0 {
            ((*(*pfd).lpVtbl).SetOptions).unwrap()(
                pfd,
                opts | FOS_PICKFOLDERS as u32
                    | FOS_FORCEFILESYSTEM as u32
                    | FOS_PATHMUSTEXIST as u32,
            );
        }
        if !title.is_null() && *title != 0 {
            ((*(*pfd).lpVtbl).SetTitle).unwrap()(pfd, title);
        }
        let mut ok: bool = false;
        if ((*(*pfd).lpVtbl).Show).unwrap()(pfd, owner) >= 0 {
            let mut psi: *mut IShellItem = ptr::null_mut::<IShellItem>();
            if ((*(*pfd).lpVtbl).GetResult).unwrap()(pfd, &raw mut psi) >= 0 && !psi.is_null() {
                let mut wpath: *mut u16 = ptr::null_mut::<u16>();
                if ((*(*psi).lpVtbl).GetDisplayName).unwrap()(
                    psi,
                    SIGDN_FILESYSPATH,
                    &raw mut wpath,
                ) >= 0
                    && !wpath.is_null()
                {
                    gui_w2a(wpath, out_dir, out_cap as i32);
                    CoTaskMemFree(wpath.cast::<c_void>());
                    ok = true;
                }
                ((*(*psi).lpVtbl).Release).unwrap()(psi);
            }
        }
        ((*(*pfd).lpVtbl).Release).unwrap()(pfd);
        return ok;
    }
    let mut bi: _browseinfoW = unsafe { core::mem::zeroed() };
    memset(&raw mut bi as *mut c_void, 0, size_of::<_browseinfoW>());
    bi.hwndOwner = owner;
    bi.lpszTitle = title;
    bi.ulFlags = (1 | 64 | (64 | 16)) as u32;
    let pidl: *mut _ITEMIDLIST = SHBrowseForFolderW(&raw mut bi);
    if pidl.is_null() {
        return false;
    }
    let mut wpath: [u16; 520] = [0; 520];
    let ok: bool = SHGetPathFromIDListW(pidl, wpath.as_mut_ptr()) != 0;
    CoTaskMemFree(pidl.cast::<c_void>());
    if ok {
        gui_w2a(wpath.as_mut_ptr(), out_dir, out_cap as i32);
    }
    ok
}
unsafe fn make_split_combo(
    parent: *mut HWND__,
    id: i32,
    x: i32,
    y: i32,
    w: i32,
) -> *mut HWND__ {
    let hw: *mut HWND__ = CreateWindowExW(
        0u32,
        wide!("COMBOBOX"),
        ptr::null_mut::<u16>(),
        (1073741824 | 268435456 | 65536 | 2 | 2097152) as u32,
        gui_dpi(x),
        gui_dpi(y),
        gui_dpi(w),
        gui_dpi(180),
        parent,
        id as isize as *mut HMENU__,
        g_hinst,
        ptr::null_mut::<c_void>(),
    );
    SendMessageW(hw, 48u32, g_theme.font_ui as usize, 1isize);
    gui_theme_apply_control(hw);
    SendMessageW(hw, 323u32, 0usize, wide!("Single file") as isize);
    SendMessageW(hw, 323u32, 0usize, wide!("10 MB") as isize);
    SendMessageW(hw, 323u32, 0usize, wide!("100 MB") as isize);
    SendMessageW(hw, 323u32, 0usize, wide!("700 MB") as isize);
    SendMessageW(hw, 323u32, 0usize, wide!("1 GB") as isize);
    SendMessageW(hw, 323u32, 0usize, wide!("2 GB") as isize);
    SendMessageW(hw, 323u32, 0usize, wide!("4 GB") as isize);
    SendMessageW(hw, 334u32, 0usize, 0isize);
    hw
}

unsafe fn parse_split_combo(
    owner: *mut HWND__,
    h_split: *mut HWND__,
    out_bytes: *mut u64,
) -> bool {
    let mut wbuf: [u16; 128] = [0; 128];
    GetWindowTextW(h_split, wbuf.as_mut_ptr(), 128);
    let mut abuf: [i8; 256] = [0; 256];
    gui_w2a(wbuf.as_mut_ptr(), abuf.as_mut_ptr(), 256);
    let bytes = core::ffi::CStr::from_ptr(abuf.as_ptr()).to_bytes();
    match kram_parse_split_size(bytes) {
        Some(v) => {
            *out_bytes = v;
            true
        }
        None => {
            gui_msgbox(
                owner,
                wide!("Invalid split volume size. Choose Single file or enter a size of at least 4 KB (e.g. 100 MB, 2 GB)."),
                wide!("KRAM"),
                48u32,
            );
            false
        }
    }
}

const ID_PACK_PATH: i32 = 1001;
const ID_PACK_BROWSE: i32 = 1002;
const ID_PACK_FMT_KRM: i32 = 1003;
const ID_PACK_FMT_ZIP: i32 = 1004;
const ID_PACK_FMT_RAR: i32 = 1005;
const ID_PACK_FMT_ARJ: i32 = 1006;
const ID_PACK_MODE_FAST: i32 = 1007;
const ID_PACK_MODE_BAL: i32 = 1008;
const ID_PACK_MODE_MAX: i32 = 1009;
const ID_PACK_MODE_NEURAL: i32 = 1010;
const ID_PACK_MODEL: i32 = 1011;
const ID_PACK_FP8: i32 = 1012;
const ID_PACK_CTX: i32 = 1013;
const ID_PACK_OK: i32 = 1014;
const ID_PACK_CANCEL: i32 = 1015;
const ID_PACK_SPLIT: i32 = 1016;

unsafe fn pack_update_ext(st: *mut PackDlgState) {
    let mut cur: [u16; 520] = [0; 520];
    GetWindowTextW((*st).h_path, cur.as_mut_ptr(), MAX_PATH * 2);
    let mut new_ext: *mut u16 = gui_kram_ext_w();
    if (*(*st).cfg).fmt == ARC_FMT_ZIP {
        new_ext = wide!(".zip");
    } else if (*(*st).cfg).fmt == ARC_FMT_RAR {
        new_ext = wide!(".rar");
    } else if (*(*st).cfg).fmt == ARC_FMT_ARJ {
        new_ext = wide!(".arj");
    }
    let dot: *mut u16 = wcsrchr(cur.as_mut_ptr(), b'.' as u16);
    let sl1: *mut u16 = wcsrchr(cur.as_mut_ptr(), b'\\' as u16);
    let sl2: *mut u16 = wcsrchr(cur.as_mut_ptr(), b'/' as u16);
    let sl: *mut u16 = if sl1 > sl2 { sl1 } else { sl2 };
    if !dot.is_null() && (sl.is_null() || dot > sl) {
        *dot = 0u16;
    }
    if wcslen(cur.as_mut_ptr()) + wcslen(new_ext) >= (MAX_PATH * 2) as usize {
        return;
    }
    wcscat(cur.as_mut_ptr(), new_ext);
    SetWindowTextW((*st).h_path, cur.as_mut_ptr());
}

unsafe fn pack_update_neural_controls(hwnd: *mut HWND__, st: *mut PackDlgState) {
    let neural_on: bool = (*(*st).cfg).fmt == ARC_FMT_KRM && (*(*st).cfg).mode == MODE_NEURAL;
    EnableWindow((*st).h_model, neural_on as i32);
    EnableWindow((*st).h_fp8, neural_on as i32);
    EnableWindow((*st).h_ctx, neural_on as i32);
    InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
}

unsafe fn pack_advisor_text(fmt: i32, mode: i32) -> *mut u16 {
    if fmt == ARC_FMT_KRM {
        if mode == MODE_FAST {
            return wide!("KRAM Fast: Semantic transforms + FastCDC dedup + Zstd. Ultra-fast (200-800 MB/s), still beats ZIP & LZMA2 on structured/office data.");
        }
        if mode == MODE_BALANCED {
            return wide!("KRAM Balanced: Full domain transforms + adaptive Zstd/LZMA2/rANS. Best daily speed-to-size ratio with 100% BLAKE3 verification.");
        }
        if mode == MODE_MAX {
            return wide!("KRAM Max: Maximum CPU density (up to 60-68% smaller than LZMA2-9 on office, CSV, logs, XML & media), 100% BLAKE3 verified.");
        }
        return wide!("Restoring neural data requires a compatible NVIDIA GPU and the same Qwen model. Choose Max for CPU-only recovery.");
    }
    if fmt == ARC_FMT_ZIP {
        return wide!("ZIP / ZIP64: Universal compatibility (Windows, macOS, Linux, browsers). Parallel zlib Deflate + CRC32.");
    }
    if fmt == ARC_FMT_RAR {
        return wide!("RAR5: Standard RAR 5.0 LZSS + Canonical Huffman with LRU distance cache. Interoperable with WinRAR, 7-Zip & libarchive.");
    }
    wide!("ARJ: Classic ARJ format - Method 4 Fastest LZSS (Fast) or Method 1 26 KB LZSS + Block Huffman (Balanced/Max) with full CRC32.")
}

unsafe extern "C" fn pack_dlg_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let mut st: *mut PackDlgState = GetWindowLongPtrW(hwnd, -21) as *mut PackDlgState;
    match msg {
        WM_CREATE => {
            let cs: *mut tagCREATESTRUCTW = lp as *mut tagCREATESTRUCTW;
            st = (*cs).lpCreateParams as *mut PackDlgState;
            SetWindowLongPtrW(hwnd, -21, st as isize);
            gui_theme_apply_window(hwnd);
            SendMessageW(hwnd, 128u32, 1usize, g_hicon_big as isize);
            SendMessageW(hwnd, 128u32, 0usize, g_hicon_small as isize);
            let htitle: *mut HWND__ =
                make_label(hwnd, wide!("Add to Archive"), 52, 14, 460, 24, true);
            if !htitle.is_null() {
                SendMessageW(htitle, 48u32, g_theme.font_ui_title as usize, 1isize);
            }
            make_label(
                hwnd,
                &raw mut (*st).src_summary as *mut u16,
                52,
                40,
                488,
                20,
                false,
            );
            make_label(hwnd, wide!("Archive Path"), 20, 72, 200, 18, true);
            let mut wout: [u16; 520] = [0; 520];
            gui_a2w(
                &raw mut (*(*st).cfg).out_path as *mut i8,
                wout.as_mut_ptr(),
                MAX_PATH * 2,
            );
            (*st).h_path = make_edit(hwnd, ID_PACK_PATH, wout.as_mut_ptr(), [20, 94, 428, 28]);
            make_btn(hwnd, ID_PACK_BROWSE, wide!("Browse..."), 456, 94, 84, 28);
            make_label(hwnd, wide!("Archive Format"), 20, 134, 200, 18, true);
            let mut kram_lbl: [u16; 32] = [0; 32];
            let _ = swprintf!(
                &raw mut kram_lbl as *mut u16,
                32usize,
                wide!("KRAM (%s)"),
                gui_kram_ext_w()
            );
            make_btn(
                hwnd,
                ID_PACK_FMT_KRM,
                kram_lbl.as_mut_ptr(),
                20,
                156,
                124,
                34,
            );
            make_btn(
                hwnd,
                ID_PACK_FMT_ZIP,
                wide!("ZIP (.zip)"),
                152,
                156,
                124,
                34,
            );
            make_btn(
                hwnd,
                ID_PACK_FMT_RAR,
                wide!("RAR5 (.rar)"),
                284,
                156,
                124,
                34,
            );
            make_btn(
                hwnd,
                ID_PACK_FMT_ARJ,
                wide!("ARJ (.arj)"),
                416,
                156,
                124,
                34,
            );
            make_label(hwnd, wide!("Compression Profile"), 20, 204, 200, 18, true);
            make_btn(hwnd, ID_PACK_MODE_FAST, wide!("Fast"), 20, 226, 124, 32);
            make_btn(hwnd, ID_PACK_MODE_BAL, wide!("Balanced"), 152, 226, 124, 32);
            make_btn(hwnd, ID_PACK_MODE_MAX, wide!("Max"), 284, 226, 124, 32);
            make_btn(
                hwnd,
                ID_PACK_MODE_NEURAL,
                wide!("Neural GPU"),
                416,
                226,
                124,
                32,
            );
            make_label(
                hwnd,
                wide!("Neural GPU Model (KRAM + Neural only)"),
                20,
                270,
                320,
                18,
                true,
            );
            (*st).h_model = CreateWindowExW(
                0u32,
                wide!("COMBOBOX"),
                ptr::null_mut::<u16>(),
                (1073741824 | 268435456 | 65536 | 3) as u32,
                gui_dpi(20),
                gui_dpi(292),
                gui_dpi(230),
                gui_dpi(160),
                hwnd,
                ID_PACK_MODEL as isize as *mut HMENU__,
                g_hinst,
                ptr::null_mut::<c_void>(),
            );
            SendMessageW((*st).h_model, 48u32, g_theme.font_ui as usize, 1isize);
            gui_theme_apply_control((*st).h_model);
            SendMessageW(
                (*st).h_model,
                323u32,
                0usize,
                wide!("Qwen/Qwen2.5-0.5B") as isize,
            );
            SendMessageW(
                (*st).h_model,
                323u32,
                0usize,
                wide!("Qwen/Qwen2.5-1.5B") as isize,
            );
            SendMessageW(
                (*st).h_model,
                323u32,
                0usize,
                wide!("Qwen/Qwen2.5-3B") as isize,
            );
            SendMessageW((*st).h_model, 334u32, 0usize, 0isize);
            (*st).h_fp8 = CreateWindowExW(
                0u32,
                wide!("COMBOBOX"),
                ptr::null_mut::<u16>(),
                (1073741824 | 268435456 | 65536 | 3) as u32,
                gui_dpi(262),
                gui_dpi(292),
                gui_dpi(134),
                gui_dpi(120),
                hwnd,
                ID_PACK_FP8 as isize as *mut HMENU__,
                g_hinst,
                ptr::null_mut::<c_void>(),
            );
            SendMessageW((*st).h_fp8, 48u32, g_theme.font_ui as usize, 1isize);
            gui_theme_apply_control((*st).h_fp8);
            SendMessageW(
                (*st).h_fp8,
                323u32,
                0usize,
                wide!("FP8 Tensor Core") as isize,
            );
            SendMessageW(
                (*st).h_fp8,
                323u32,
                0usize,
                wide!("BF16 Precision") as isize,
            );
            SendMessageW((*st).h_fp8, 334u32, 0usize, 0isize);
            (*st).h_ctx = CreateWindowExW(
                0u32,
                wide!("COMBOBOX"),
                ptr::null_mut::<u16>(),
                (1073741824 | 268435456 | 65536 | 3) as u32,
                gui_dpi(408),
                gui_dpi(292),
                gui_dpi(132),
                gui_dpi(120),
                hwnd,
                ID_PACK_CTX as isize as *mut HMENU__,
                g_hinst,
                ptr::null_mut::<c_void>(),
            );
            SendMessageW((*st).h_ctx, 48u32, g_theme.font_ui as usize, 1isize);
            gui_theme_apply_control((*st).h_ctx);
            SendMessageW((*st).h_ctx, 323u32, 0usize, wide!("Context: 512") as isize);
            SendMessageW((*st).h_ctx, 323u32, 0usize, wide!("Context: 1024") as isize);
            SendMessageW((*st).h_ctx, 334u32, 0usize, 0isize);
            make_label(hwnd, wide!("Split into Volumes"), 20, 328, 220, 18, true);
            (*st).h_split = make_split_combo(hwnd, ID_PACK_SPLIT, 20, 350, 210);
            let hhint = make_label(
                hwnd,
                wide!("Optional: 100 MB, 4.7 GB, or Single file (min 4 KB)"),
                242,
                354,
                298,
                18,
                false,
            );
            if !hhint.is_null() {
                SendMessageW(hhint, 48u32, g_theme.font_ui_small as usize, 1isize);
            }
            make_btn(hwnd, ID_PACK_CANCEL, wide!("Cancel"), 336, 464, 96, 34);
            make_btn(hwnd, ID_PACK_OK, wide!("Compress"), 440, 464, 100, 34);
            pack_update_neural_controls(hwnd, st);
            return 0isize;
        }
        WM_ERASEBKGND => {
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            FillRect(wp as *mut HDC__, &raw mut rc, g_theme.br_window);
            return 1isize;
        }
        WM_PAINT => {
            let mut ps: tagPAINTSTRUCT = unsafe { core::mem::zeroed() };
            let hdc: *mut HDC__ = BeginPaint(hwnd, &raw mut ps);
            gui_draw_vector_icon(
                hdc,
                gui_dpi(33),
                gui_dpi(32),
                gui_dpi(24),
                VICON_ADD,
                g_theme.accent,
            );
            // Advisor card
            let mut card: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(392),
                right: gui_dpi(540),
                bottom: gui_dpi(450),
            };
            gui_fill_round_rect(
                hdc,
                &raw mut card,
                gui_dpi(8),
                g_theme.bg_elevated,
                g_theme.border,
            );
            gui_draw_vector_icon(
                hdc,
                card.left + gui_dpi(19),
                (card.top + card.bottom) / 2,
                gui_dpi(17),
                VICON_INFO,
                g_theme.info,
            );
            let mut tr: tagRECT = tagRECT {
                left: card.left + gui_dpi(36),
                top: card.top + gui_dpi(8),
                right: card.right - gui_dpi(12),
                bottom: card.bottom - gui_dpi(8),
            };
            SetBkMode(hdc, 1);
            SetTextColor(hdc, g_theme.text_secondary);
            let of: *mut c_void = SelectObject(hdc, g_theme.font_ui_small.cast::<c_void>());
            DrawTextW(
                hdc,
                pack_advisor_text((*(*st).cfg).fmt, (*(*st).cfg).mode),
                -1,
                &raw mut tr,
                16_u32,
            );
            SelectObject(hdc, of);
            EndPaint(hwnd, &raw mut ps);
            return 0isize;
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX => {
            return handle_common_ctlcolor(msg, wp as *mut HDC__);
        }
        WM_DRAWITEM => {
            let dis: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
            let id: i32 = (*dis).CtlID as i32;
            if id == ID_PACK_OK {
                gui_draw_button(dis, true, false);
            } else if id == ID_PACK_CANCEL || id == ID_PACK_BROWSE {
                gui_draw_button(dis, false, false);
            } else if id == ID_PACK_FMT_KRM {
                draw_seg_button_icon(
                    dis,
                    (*(*st).cfg).fmt == ARC_FMT_KRM,
                    g_theme.badge_krm,
                    VICON_ARCHIVE,
                );
            } else if id == ID_PACK_FMT_ZIP {
                draw_seg_button_icon(
                    dis,
                    (*(*st).cfg).fmt == ARC_FMT_ZIP,
                    g_theme.badge_zip,
                    VICON_ARCHIVE,
                );
            } else if id == ID_PACK_FMT_RAR {
                draw_seg_button_icon(
                    dis,
                    (*(*st).cfg).fmt == ARC_FMT_RAR,
                    g_theme.badge_rar,
                    VICON_ARCHIVE,
                );
            } else if id == ID_PACK_FMT_ARJ {
                draw_seg_button_icon(
                    dis,
                    (*(*st).cfg).fmt == ARC_FMT_ARJ,
                    g_theme.badge_arj,
                    VICON_ARCHIVE,
                );
            } else if id == ID_PACK_MODE_FAST {
                draw_seg_button(dis, (*(*st).cfg).mode == MODE_FAST, g_theme.accent);
            } else if id == ID_PACK_MODE_BAL {
                draw_seg_button(dis, (*(*st).cfg).mode == MODE_BALANCED, g_theme.accent);
            } else if id == ID_PACK_MODE_MAX {
                draw_seg_button(dis, (*(*st).cfg).mode == MODE_MAX, g_theme.accent);
            } else if id == ID_PACK_MODE_NEURAL {
                draw_seg_button(dis, (*(*st).cfg).mode == MODE_NEURAL, g_theme.badge_krm);
            }
            return 1isize;
        }
        WM_COMMAND => {
            let id: i32 = (wp & 65535usize) as u16 as i32;
            if id == ID_PACK_FMT_KRM {
                (*(*st).cfg).fmt = ARC_FMT_KRM;
                pack_update_ext(st);
                pack_update_neural_controls(hwnd, st);
            } else if id == ID_PACK_FMT_ZIP {
                (*(*st).cfg).fmt = ARC_FMT_ZIP;
                if (*(*st).cfg).mode == MODE_NEURAL {
                    (*(*st).cfg).mode = MODE_MAX;
                }
                pack_update_ext(st);
                pack_update_neural_controls(hwnd, st);
            } else if id == ID_PACK_FMT_RAR {
                (*(*st).cfg).fmt = ARC_FMT_RAR;
                if (*(*st).cfg).mode == MODE_NEURAL {
                    (*(*st).cfg).mode = MODE_MAX;
                }
                pack_update_ext(st);
                pack_update_neural_controls(hwnd, st);
            } else if id == ID_PACK_FMT_ARJ {
                (*(*st).cfg).fmt = ARC_FMT_ARJ;
                if (*(*st).cfg).mode == MODE_NEURAL {
                    (*(*st).cfg).mode = MODE_MAX;
                }
                pack_update_ext(st);
                pack_update_neural_controls(hwnd, st);
            } else if id == ID_PACK_MODE_FAST {
                (*(*st).cfg).mode = MODE_FAST;
                pack_update_neural_controls(hwnd, st);
            } else if id == ID_PACK_MODE_BAL {
                (*(*st).cfg).mode = MODE_BALANCED;
                pack_update_neural_controls(hwnd, st);
            } else if id == ID_PACK_MODE_MAX {
                (*(*st).cfg).mode = MODE_MAX;
                pack_update_neural_controls(hwnd, st);
            } else if id == ID_PACK_MODE_NEURAL {
                (*(*st).cfg).fmt = ARC_FMT_KRM;
                (*(*st).cfg).mode = MODE_NEURAL;
                pack_update_ext(st);
                pack_update_neural_controls(hwnd, st);
            } else if id == ID_PACK_BROWSE {
                let mut fbuf: [u16; 520] = [0; 520];
                GetWindowTextW((*st).h_path, fbuf.as_mut_ptr(), MAX_PATH * 2);
                let mut ofn: tagOFNW = unsafe { core::mem::zeroed() };
                memset(&raw mut ofn as *mut c_void, 0, size_of::<tagOFNW>());
                ofn.lStructSize = size_of::<tagOFNW>() as u32;
                ofn.hwndOwner = hwnd;
                ofn.lpstrFilter = wide!("KRAM Archive (*.kram;*.krm)\0*.kram;*.krm\0ZIP Archive (*.zip)\0*.zip\0RAR5 Archive (*.rar)\0*.rar\0ARJ Archive (*.arj)\0*.arj\0All Files (*.*)\0*.*\0");
                ofn.nFilterIndex = (*(*st).cfg).fmt as u32;
                ofn.lpstrFile = fbuf.as_mut_ptr();
                ofn.nMaxFile = (MAX_PATH * 2) as u32;
                ofn.Flags = (524288 | 2048) as u32;
                if GetSaveFileNameW(&raw mut ofn) != 0 {
                    SetWindowTextW((*st).h_path, fbuf.as_mut_ptr());
                    let mut tmp: [i8; 4096] = [0; 4096];
                    gui_w2a(
                        fbuf.as_mut_ptr(),
                        tmp.as_mut_ptr(),
                        size_of::<[i8; 4096]>() as i32,
                    );
                    (*(*st).cfg).fmt = arc_fmt_from_ext(tmp.as_mut_ptr());
                    pack_update_neural_controls(hwnd, st);
                }
            } else if id == ID_PACK_OK {
                let mut wout: [u16; 520] = [0; 520];
                GetWindowTextW((*st).h_path, wout.as_mut_ptr(), MAX_PATH * 2);
                if GetWindowTextLengthW((*st).h_path) >= MAX_PATH * 2 {
                    gui_msgbox(
                        hwnd,
                        wide!("The archive path is too long."),
                        wide!("KRAM"),
                        16u32,
                    );
                    return 0isize;
                }
                gui_w2a(
                    wout.as_mut_ptr(),
                    &raw mut (*(*st).cfg).out_path as *mut i8,
                    size_of::<[i8; 4096]>() as i32,
                );
                if GetFileAttributesW(wout.as_mut_ptr()) != u32::MAX {
                    gui_msgbox(
                        hwnd,
                        wide!("That file already exists. Choose a new file name."),
                        wide!("KRAM"),
                        64u32,
                    );
                    return 0isize;
                }
                if !parse_split_combo(hwnd, (*st).h_split, &raw mut (*(*st).cfg).split_bytes) {
                    return 0isize;
                }
                let msel: i32 = SendMessageW((*st).h_model, 327u32, 0usize, 0isize) as i32;
                if msel == 1 {
                    strcpy(
                        &raw mut (*(*st).cfg).neural_model as *mut i8,
                        cstr!("Qwen/Qwen2.5-1.5B"),
                    );
                } else if msel == 2 {
                    strcpy(
                        &raw mut (*(*st).cfg).neural_model as *mut i8,
                        cstr!("Qwen/Qwen2.5-3B"),
                    );
                } else {
                    strcpy(
                        &raw mut (*(*st).cfg).neural_model as *mut i8,
                        cstr!("Qwen/Qwen2.5-0.5B"),
                    );
                }
                (*(*st).cfg).neural_fp8 =
                    if SendMessageW((*st).h_fp8, 327u32, 0usize, 0isize) as i32 == 0 {
                        1
                    } else {
                        0
                    };
                (*(*st).cfg).neural_ctx =
                    if SendMessageW((*st).h_ctx, 327u32, 0usize, 0isize) as i32 == 1 {
                        1024
                    } else {
                        512
                    };
                (*(*st).cfg).confirmed = (*(*st).cfg).out_path[0] != 0;
                (*st).done = true;
            } else if id == ID_PACK_CANCEL {
                (*(*st).cfg).confirmed = false;
                (*st).done = true;
            }
            return 0isize;
        }
        WM_QUERYENDSESSION => {
            return 1isize;
        }
        WM_ENDSESSION => {
            if wp != 0 && !st.is_null() {
                (*(*st).cfg).confirmed = false;
                (*st).done = true;
            }
            return 0isize;
        }
        WM_CLOSE => {
            (*(*st).cfg).confirmed = false;
            (*st).done = true;
            return 0isize;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub(crate) unsafe fn gui_show_pack_dialog(
    owner: *mut HWND__,
    in_paths: *mut *mut i8,
    n_paths: usize,
    cfg: *mut GuiPackCfg,
) -> bool {
    static mut reg: bool = false;
    if !reg {
        let mut wc: tagWNDCLASSW = unsafe { core::mem::zeroed() };
        wc.lpfnWndProc = Some(pack_dlg_proc);
        wc.hInstance = g_hinst;
        wc.hCursor = LoadCursorW(ptr::null_mut::<HINSTANCE__>(), 32512usize as *mut u16);
        wc.lpszClassName = wide!("KramPackDlg");
        RegisterClassW(&raw mut wc);
        reg = true;
    }
    let mut st: PackDlgState = unsafe { core::mem::zeroed() };
    memset(&raw mut st as *mut c_void, 0, size_of::<PackDlgState>());
    st.cfg = cfg;
    st.in_paths = in_paths;
    st.n_paths = n_paths;
    if n_paths == 1usize {
        let mut wb: [u16; 256] = [0; 256];
        gui_a2w(kram_get_basename(*in_paths), wb.as_mut_ptr(), 256);
        let _ = swprintf!(
            &raw mut st.src_summary as *mut u16,
            256usize,
            wide!("Source: %s"),
            &raw mut wb as *mut u16
        );
    } else {
        let _ = swprintf!(
            &raw mut st.src_summary as *mut u16,
            256usize,
            wide!("Source: %zu selected files / folders"),
            n_paths
        );
    }
    let mut wr: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: gui_dpi(560),
        bottom: gui_dpi(516),
    };
    let style: u32 = (12582912 | 524288 | 33554432) as u32;
    AdjustWindowRectEx(&raw mut wr, style, 0, 0u32);
    let hwnd: *mut HWND__ = CreateWindowExW(
        1u32,
        wide!("KramPackDlg"),
        wide!("KRAM - Add to Archive"),
        style,
        -2147483648,
        -2147483648,
        wr.right - wr.left,
        wr.bottom - wr.top,
        owner,
        ptr::null_mut::<HMENU__>(),
        g_hinst,
        &raw mut st as *mut c_void,
    );
    center_window(hwnd, owner);
    run_modal_loop(hwnd, owner, &raw mut st.done);
    (*cfg).confirmed
}
const ID_EXT_DIR: i32 = 1101;
const ID_EXT_BROWSE: i32 = 1102;
const ID_EXT_SUB: i32 = 1103;
const ID_EXT_OPEN: i32 = 1104;
const ID_EXT_OK: i32 = 1105;
const ID_EXT_CANCEL: i32 = 1106;

unsafe extern "C" fn ext_dlg_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let mut st: *mut ExtDlgState = GetWindowLongPtrW(hwnd, -21) as *mut ExtDlgState;
    match msg {
        WM_CREATE => {
            st = (*(lp as *mut tagCREATESTRUCTW)).lpCreateParams as *mut ExtDlgState;
            SetWindowLongPtrW(hwnd, -21, st as isize);
            gui_theme_apply_window(hwnd);
            SendMessageW(hwnd, 128u32, 1usize, g_hicon_big as isize);
            SendMessageW(hwnd, 128u32, 0usize, g_hicon_small as isize);
            let ht: *mut HWND__ = make_label(hwnd, wide!("Extract Archive"), 52, 14, 448, 24, true);
            SendMessageW(ht, 48u32, g_theme.font_ui_title as usize, 1isize);
            let mut wname: [u16; 256] = [0; 256];
            let mut wsub: [u16; 320] = [0; 320];
            gui_a2w(
                kram_get_basename((*st).archive_path),
                wname.as_mut_ptr(),
                256,
            );
            let _ = swprintf!(
                &raw mut wsub as *mut u16,
                320usize,
                wide!("Archive: %s"),
                &raw mut wname as *mut u16
            );
            make_label(hwnd, wsub.as_mut_ptr(), 52, 40, 448, 20, false);
            make_label(hwnd, wide!("Destination Folder"), 20, 74, 240, 18, true);
            let mut wdir: [u16; 520] = [0; 520];
            gui_a2w(
                &raw mut (*(*st).cfg).out_dir as *mut i8,
                wdir.as_mut_ptr(),
                MAX_PATH * 2,
            );
            (*st).h_dir = make_edit(hwnd, ID_EXT_DIR, wdir.as_mut_ptr(), [20, 96, 386, 28]);
            make_btn(hwnd, ID_EXT_BROWSE, wide!("Browse..."), 414, 96, 86, 28);
            make_btn(hwnd, ID_EXT_SUB, wide!(""), 20, 140, 480, 30);
            make_btn(hwnd, ID_EXT_OPEN, wide!(""), 20, 178, 480, 30);
            make_btn(hwnd, ID_EXT_CANCEL, wide!("Cancel"), 296, 226, 96, 34);
            make_btn(hwnd, ID_EXT_OK, wide!("Extract"), 400, 226, 100, 34);
            return 0isize;
        }
        WM_ERASEBKGND => {
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            FillRect(wp as *mut HDC__, &raw mut rc, g_theme.br_window);
            return 1isize;
        }
        WM_PAINT => {
            let mut ps: tagPAINTSTRUCT = unsafe { core::mem::zeroed() };
            let hdc: *mut HDC__ = BeginPaint(hwnd, &raw mut ps);
            gui_draw_vector_icon(
                hdc,
                gui_dpi(33),
                gui_dpi(32),
                gui_dpi(24),
                VICON_EXTRACT,
                g_theme.success,
            );
            EndPaint(hwnd, &raw mut ps);
            return 0isize;
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            return handle_common_ctlcolor(msg, wp as *mut HDC__);
        }
        WM_DRAWITEM => {
            let dis: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
            let id: i32 = (*dis).CtlID as i32;
            if id == ID_EXT_OK {
                gui_draw_button(dis, true, false);
            } else if id == ID_EXT_CANCEL || id == ID_EXT_BROWSE {
                gui_draw_button(dis, false, false);
            } else if id == ID_EXT_SUB || id == ID_EXT_OPEN {
                let chk: bool = (if id == ID_EXT_SUB {
                    (*(*st).cfg).create_subfolder as i32
                } else {
                    (*(*st).cfg).open_after as i32
                }) != 0;
                let lbl: *mut u16 = if id == ID_EXT_SUB {
                    wide!("Extract into a subfolder named after the archive")
                } else {
                    wide!("Open destination folder in Explorer when finished")
                };
                let hdc: *mut HDC__ = (*dis).hDC;
                let mut rc: tagRECT = (*dis).rcItem;
                FillRect(hdc, &raw mut rc, g_theme.br_window);
                let bsz: i32 = gui_dpi(18);
                let by: i32 = (rc.top + rc.bottom - bsz) / 2;
                let mut r#box: tagRECT = tagRECT {
                    left: rc.left,
                    top: by,
                    right: rc.left + bsz,
                    bottom: by + bsz,
                };
                gui_fill_round_rect(
                    hdc,
                    &raw mut r#box,
                    gui_dpi(5),
                    if chk {
                        g_theme.accent
                    } else {
                        g_theme.bg_input
                    },
                    if chk {
                        g_theme.accent
                    } else {
                        g_theme.border_strong
                    },
                );
                if chk {
                    gui_draw_vector_icon(
                        hdc,
                        (r#box.left + r#box.right) / 2,
                        (r#box.top + r#box.bottom) / 2,
                        gui_dpi(13),
                        VICON_CHECK,
                        (255 | 255 << 8) as u32 | 255u32 << 16,
                    );
                }
                let mut tr: tagRECT = tagRECT {
                    left: r#box.right + gui_dpi(10),
                    top: rc.top,
                    right: rc.right,
                    bottom: rc.bottom,
                };
                SetBkMode(hdc, 1);
                SetTextColor(hdc, g_theme.text_primary);
                let of: *mut c_void = SelectObject(hdc, g_theme.font_ui.cast::<c_void>());
                DrawTextW(hdc, lbl, -1, &raw mut tr, (4 | 32) as u32);
                SelectObject(hdc, of);
            }
            return 1isize;
        }
        WM_COMMAND => {
            let id: i32 = (wp & 65535usize) as u16 as i32;
            if id == ID_EXT_SUB {
                (*(*st).cfg).create_subfolder = !(*(*st).cfg).create_subfolder;
                InvalidateRect(GetDlgItem(hwnd, ID_EXT_SUB), ptr::null_mut::<tagRECT>(), 1);
            } else if id == ID_EXT_OPEN {
                (*(*st).cfg).open_after = !(*(*st).cfg).open_after;
                InvalidateRect(GetDlgItem(hwnd, ID_EXT_OPEN), ptr::null_mut::<tagRECT>(), 1);
            } else if id == ID_EXT_BROWSE {
                let mut dir: [i8; 4096] = [0; 4096];
                if gui_browse_folder(
                    hwnd,
                    wide!("Select Extraction Destination"),
                    dir.as_mut_ptr(),
                    size_of::<[i8; 4096]>(),
                ) {
                    let mut wdir: [u16; 520] = [0; 520];
                    gui_a2w(dir.as_mut_ptr(), wdir.as_mut_ptr(), MAX_PATH * 2);
                    SetWindowTextW((*st).h_dir, wdir.as_mut_ptr());
                }
            } else if id == ID_EXT_OK {
                let mut wdir: [u16; 520] = [0; 520];
                GetWindowTextW((*st).h_dir, wdir.as_mut_ptr(), MAX_PATH * 2);
                gui_w2a(
                    wdir.as_mut_ptr(),
                    &raw mut (*(*st).cfg).out_dir as *mut i8,
                    size_of::<[i8; 4096]>() as i32,
                );
                (*(*st).cfg).confirmed = (*(*st).cfg).out_dir[0] != 0;
                (*st).done = true;
            } else if id == ID_EXT_CANCEL {
                (*(*st).cfg).confirmed = false;
                (*st).done = true;
            }
            return 0isize;
        }
        WM_QUERYENDSESSION => {
            return 1isize;
        }
        WM_ENDSESSION => {
            if wp != 0 && !st.is_null() {
                (*(*st).cfg).confirmed = false;
                (*st).done = true;
            }
            return 0isize;
        }
        WM_CLOSE => {
            (*(*st).cfg).confirmed = false;
            (*st).done = true;
            return 0isize;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub(crate) unsafe fn gui_show_extract_dialog(
    owner: *mut HWND__,
    archive_path: *mut i8,
    cfg: *mut GuiExtractCfg,
) -> bool {
    static mut reg: bool = false;
    if !reg {
        let mut wc: tagWNDCLASSW = unsafe { core::mem::zeroed() };
        wc.lpfnWndProc = Some(ext_dlg_proc);
        wc.hInstance = g_hinst;
        wc.hCursor = LoadCursorW(ptr::null_mut::<HINSTANCE__>(), 32512usize as *mut u16);
        wc.lpszClassName = wide!("KramExtractDlg");
        RegisterClassW(&raw mut wc);
        reg = true;
    }
    let mut st: ExtDlgState = ExtDlgState {
        cfg,
        archive_path,
        h_dir: ptr::null_mut::<HWND__>(),
        done: false,
    };
    let mut wr: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: gui_dpi(520),
        bottom: gui_dpi(276),
    };
    let style: u32 = (12582912 | 524288) as u32;
    AdjustWindowRectEx(&raw mut wr, style, 0, 0u32);
    let hwnd: *mut HWND__ = CreateWindowExW(
        1u32,
        wide!("KramExtractDlg"),
        wide!("KRAM - Extract Files"),
        style,
        -2147483648,
        -2147483648,
        wr.right - wr.left,
        wr.bottom - wr.top,
        owner,
        ptr::null_mut::<HMENU__>(),
        g_hinst,
        &raw mut st as *mut c_void,
    );
    center_window(hwnd, owner);
    run_modal_loop(hwnd, owner, &raw mut st.done);
    (*cfg).confirmed
}
const ID_CONV_PATH: i32 = 1201;
const ID_CONV_BROWSE: i32 = 1202;
const ID_CONV_KRM: i32 = 1203;
const ID_CONV_ZIP: i32 = 1204;
const ID_CONV_RAR: i32 = 1205;
const ID_CONV_ARJ: i32 = 1206;
const ID_CONV_FAST: i32 = 1207;
const ID_CONV_BAL: i32 = 1208;
const ID_CONV_MAX: i32 = 1209;
const ID_CONV_OK: i32 = 1210;
const ID_CONV_CANCEL: i32 = 1211;
const ID_CONV_SPLIT: i32 = 1212;

unsafe fn conv_update_ext(st: *mut ConvDlgState) {
    let mut cur: [u16; 520] = [0; 520];
    GetWindowTextW((*st).h_path, cur.as_mut_ptr(), MAX_PATH * 2);
    let ext: *mut u16 = if (*(*st).cfg).fmt == ARC_FMT_ZIP {
        wide!(".zip")
    } else {
        if (*(*st).cfg).fmt == ARC_FMT_RAR {
            wide!(".rar")
        } else {
            if (*(*st).cfg).fmt == ARC_FMT_ARJ {
                wide!(".arj")
            } else {
                gui_kram_ext_w()
            }
        }
    };
    let dot: *mut u16 = wcsrchr(cur.as_mut_ptr(), b'.' as u16);
    let sl: *mut u16 = wcsrchr(cur.as_mut_ptr(), b'\\' as u16);
    if !dot.is_null() && (sl.is_null() || dot > sl) {
        *dot = 0u16;
    }
    if wcslen(cur.as_mut_ptr()) + wcslen(ext) >= (MAX_PATH * 2) as usize {
        return;
    }
    wcscat(cur.as_mut_ptr(), ext);
    SetWindowTextW((*st).h_path, cur.as_mut_ptr());
}

unsafe extern "C" fn conv_dlg_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let mut st: *mut ConvDlgState = GetWindowLongPtrW(hwnd, -21) as *mut ConvDlgState;
    match msg {
        WM_CREATE => {
            st = (*(lp as *mut tagCREATESTRUCTW)).lpCreateParams as *mut ConvDlgState;
            SetWindowLongPtrW(hwnd, -21, st as isize);
            gui_theme_apply_window(hwnd);
            SendMessageW(hwnd, 128u32, 1usize, g_hicon_big as isize);
            SendMessageW(hwnd, 128u32, 0usize, g_hicon_small as isize);
            let ht: *mut HWND__ = make_label(
                hwnd,
                wide!("Convert / Shrink Archive"),
                52,
                14,
                448,
                24,
                true,
            );
            SendMessageW(ht, 48u32, g_theme.font_ui_title as usize, 1isize);
            let mut wn: [u16; 256] = [0; 256];
            let mut ws: [u16; 320] = [0; 320];
            gui_a2w(kram_get_basename((*st).src_archive), wn.as_mut_ptr(), 256);
            let _ = swprintf!(
                &raw mut ws as *mut u16,
                320usize,
                wide!("Source: %s"),
                &raw mut wn as *mut u16
            );
            make_label(hwnd, ws.as_mut_ptr(), 52, 40, 448, 20, false);
            make_label(hwnd, wide!("Target Format"), 20, 74, 200, 18, true);
            let mut kram_lbl: [u16; 32] = [0; 32];
            let _ = swprintf!(
                &raw mut kram_lbl as *mut u16,
                32usize,
                wide!("KRAM (%s)"),
                gui_kram_ext_w()
            );
            make_btn(hwnd, ID_CONV_KRM, kram_lbl.as_mut_ptr(), 20, 96, 114, 34);
            make_btn(hwnd, ID_CONV_ZIP, wide!("ZIP (.zip)"), 142, 96, 114, 34);
            make_btn(hwnd, ID_CONV_RAR, wide!("RAR5 (.rar)"), 264, 96, 114, 34);
            make_btn(hwnd, ID_CONV_ARJ, wide!("ARJ (.arj)"), 386, 96, 114, 34);
            make_label(hwnd, wide!("Compression Mode"), 20, 142, 200, 18, true);
            make_btn(hwnd, ID_CONV_FAST, wide!("Fast"), 20, 164, 154, 32);
            make_btn(hwnd, ID_CONV_BAL, wide!("Balanced"), 183, 164, 154, 32);
            make_btn(hwnd, ID_CONV_MAX, wide!("Max"), 346, 164, 154, 32);
            make_label(hwnd, wide!("Output Path"), 20, 208, 200, 18, true);
            let mut wo: [u16; 520] = [0; 520];
            gui_a2w(
                &raw mut (*(*st).cfg).out_path as *mut i8,
                wo.as_mut_ptr(),
                MAX_PATH * 2,
            );
            (*st).h_path = make_edit(hwnd, ID_CONV_PATH, wo.as_mut_ptr(), [20, 230, 386, 28]);
            make_btn(hwnd, ID_CONV_BROWSE, wide!("Browse..."), 414, 230, 86, 28);
            make_label(hwnd, wide!("Split into Volumes"), 20, 268, 220, 18, true);
            (*st).h_split = make_split_combo(hwnd, ID_CONV_SPLIT, 20, 290, 200);
            let hhint = make_label(
                hwnd,
                wide!("Optional: 100 MB, 4.7 GB, or Single file"),
                232,
                294,
                268,
                18,
                false,
            );
            if !hhint.is_null() {
                SendMessageW(hhint, 48u32, g_theme.font_ui_small as usize, 1isize);
            }
            make_btn(hwnd, ID_CONV_CANCEL, wide!("Cancel"), 296, 338, 96, 34);
            make_btn(hwnd, ID_CONV_OK, wide!("Convert"), 400, 338, 100, 34);
            return 0isize;
        }
        WM_ERASEBKGND => {
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            FillRect(wp as *mut HDC__, &raw mut rc, g_theme.br_window);
            return 1isize;
        }
        WM_PAINT => {
            let mut ps: tagPAINTSTRUCT = unsafe { core::mem::zeroed() };
            let hdc: *mut HDC__ = BeginPaint(hwnd, &raw mut ps);
            gui_draw_vector_icon(
                hdc,
                gui_dpi(33),
                gui_dpi(32),
                gui_dpi(24),
                VICON_CONVERT,
                g_theme.badge_krm,
            );
            EndPaint(hwnd, &raw mut ps);
            return 0isize;
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX => {
            return handle_common_ctlcolor(msg, wp as *mut HDC__);
        }
        WM_DRAWITEM => {
            let dis: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
            let id: i32 = (*dis).CtlID as i32;
            if id == ID_CONV_OK {
                gui_draw_button(dis, true, false);
            } else if id == ID_CONV_CANCEL || id == ID_CONV_BROWSE {
                gui_draw_button(dis, false, false);
            } else if id == ID_CONV_KRM {
                draw_seg_button_icon(
                    dis,
                    (*(*st).cfg).fmt == ARC_FMT_KRM,
                    g_theme.badge_krm,
                    VICON_ARCHIVE,
                );
            } else if id == ID_CONV_ZIP {
                draw_seg_button_icon(
                    dis,
                    (*(*st).cfg).fmt == ARC_FMT_ZIP,
                    g_theme.badge_zip,
                    VICON_ARCHIVE,
                );
            } else if id == ID_CONV_RAR {
                draw_seg_button_icon(
                    dis,
                    (*(*st).cfg).fmt == ARC_FMT_RAR,
                    g_theme.badge_rar,
                    VICON_ARCHIVE,
                );
            } else if id == ID_CONV_ARJ {
                draw_seg_button_icon(
                    dis,
                    (*(*st).cfg).fmt == ARC_FMT_ARJ,
                    g_theme.badge_arj,
                    VICON_ARCHIVE,
                );
            } else if id == ID_CONV_FAST {
                draw_seg_button(dis, (*(*st).cfg).mode == MODE_FAST, g_theme.accent);
            } else if id == ID_CONV_BAL {
                draw_seg_button(dis, (*(*st).cfg).mode == MODE_BALANCED, g_theme.accent);
            } else if id == ID_CONV_MAX {
                draw_seg_button(dis, (*(*st).cfg).mode == MODE_MAX, g_theme.accent);
            }
            return 1isize;
        }
        WM_COMMAND => {
            let id: i32 = (wp & 65535usize) as u16 as i32;
            if id == ID_CONV_KRM {
                (*(*st).cfg).fmt = ARC_FMT_KRM;
                conv_update_ext(st);
                InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
            } else if id == ID_CONV_ZIP {
                (*(*st).cfg).fmt = ARC_FMT_ZIP;
                conv_update_ext(st);
                InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
            } else if id == ID_CONV_RAR {
                (*(*st).cfg).fmt = ARC_FMT_RAR;
                conv_update_ext(st);
                InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
            } else if id == ID_CONV_ARJ {
                (*(*st).cfg).fmt = ARC_FMT_ARJ;
                conv_update_ext(st);
                InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
            } else if id == ID_CONV_FAST {
                (*(*st).cfg).mode = MODE_FAST;
                InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
            } else if id == ID_CONV_BAL {
                (*(*st).cfg).mode = MODE_BALANCED;
                InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
            } else if id == ID_CONV_MAX {
                (*(*st).cfg).mode = MODE_MAX;
                InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
            } else if id == ID_CONV_BROWSE {
                let mut fbuf: [u16; 520] = [0; 520];
                GetWindowTextW((*st).h_path, fbuf.as_mut_ptr(), MAX_PATH * 2);
                let mut ofn: tagOFNW = unsafe { core::mem::zeroed() };
                ofn.lStructSize = size_of::<tagOFNW>() as u32;
                ofn.hwndOwner = hwnd;
                ofn.lpstrFilter = wide!("KRAM (*.kram;*.krm)\0*.kram;*.krm\0ZIP (*.zip)\0*.zip\0RAR5 (*.rar)\0*.rar\0ARJ (*.arj)\0*.arj\0");
                ofn.lpstrFile = fbuf.as_mut_ptr();
                ofn.nMaxFile = (MAX_PATH * 2) as u32;
                ofn.Flags = (524288 | 2048) as u32;
                if GetSaveFileNameW(&raw mut ofn) != 0 {
                    SetWindowTextW((*st).h_path, fbuf.as_mut_ptr());
                }
            } else if id == ID_CONV_OK {
                let mut wo: [u16; 520] = [0; 520];
                GetWindowTextW((*st).h_path, wo.as_mut_ptr(), MAX_PATH * 2);
                if GetWindowTextLengthW((*st).h_path) >= MAX_PATH * 2 {
                    gui_msgbox(
                        hwnd,
                        wide!("The archive path is too long."),
                        wide!("KRAM"),
                        16u32,
                    );
                    return 0isize;
                }
                gui_w2a(
                    wo.as_mut_ptr(),
                    &raw mut (*(*st).cfg).out_path as *mut i8,
                    size_of::<[i8; 4096]>() as i32,
                );
                if GetFileAttributesW(wo.as_mut_ptr()) != u32::MAX {
                    gui_msgbox(
                        hwnd,
                        wide!("That file already exists. Choose a new file name."),
                        wide!("KRAM"),
                        64u32,
                    );
                    return 0isize;
                }
                if !parse_split_combo(hwnd, (*st).h_split, &raw mut (*(*st).cfg).split_bytes) {
                    return 0isize;
                }
                (*(*st).cfg).confirmed = (*(*st).cfg).out_path[0] != 0;
                (*st).done = true;
            } else if id == ID_CONV_CANCEL {
                (*(*st).cfg).confirmed = false;
                (*st).done = true;
            }
            return 0isize;
        }
        WM_QUERYENDSESSION => {
            return 1isize;
        }
        WM_ENDSESSION => {
            if wp != 0 && !st.is_null() {
                (*(*st).cfg).confirmed = false;
                (*st).done = true;
            }
            return 0isize;
        }
        WM_CLOSE => {
            (*(*st).cfg).confirmed = false;
            (*st).done = true;
            return 0isize;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub(crate) unsafe fn gui_show_convert_dialog(
    owner: *mut HWND__,
    archive_path: *mut i8,
    cfg: *mut GuiConvertCfg,
) -> bool {
    static mut reg: bool = false;
    if !reg {
        let mut wc: tagWNDCLASSW = unsafe { core::mem::zeroed() };
        wc.lpfnWndProc = Some(conv_dlg_proc);
        wc.hInstance = g_hinst;
        wc.hCursor = LoadCursorW(ptr::null_mut::<HINSTANCE__>(), 32512usize as *mut u16);
        wc.lpszClassName = wide!("KramConvertDlg");
        RegisterClassW(&raw mut wc);
        reg = true;
    }
    let mut st: ConvDlgState = ConvDlgState {
        cfg,
        src_archive: archive_path,
        h_path: ptr::null_mut::<HWND__>(),
        h_split: ptr::null_mut::<HWND__>(),
        done: false,
    };
    let mut wr: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: gui_dpi(520),
        bottom: gui_dpi(388),
    };
    let style: u32 = (12582912 | 524288) as u32;
    AdjustWindowRectEx(&raw mut wr, style, 0, 0u32);
    let hwnd: *mut HWND__ = CreateWindowExW(
        1u32,
        wide!("KramConvertDlg"),
        wide!("KRAM - Convert Archive"),
        style,
        -2147483648,
        -2147483648,
        wr.right - wr.left,
        wr.bottom - wr.top,
        owner,
        ptr::null_mut::<HMENU__>(),
        g_hinst,
        &raw mut st as *mut c_void,
    );
    center_window(hwnd, owner);
    run_modal_loop(hwnd, owner, &raw mut st.done);
    (*cfg).confirmed
}
const ID_PROG_OPEN: i32 = 1301;
const ID_PROG_CLOSE: i32 = 1302;

unsafe extern "C" fn gui_pack_progress_cb(mut fraction: f64, stage: *mut i8, ctx: *mut c_void) {
    let st: *mut ProgDlgState = ctx.cast::<ProgDlgState>();
    if st.is_null() {
        return;
    }
    fraction = fraction.clamp(0.0, 1.0);
    let mut next_v: i32 = (fraction * 1.0E+4f64 + 0.5f64) as i32;
    if next_v > 10000 {
        next_v = 10000;
    }
    'cycle1: loop {
        let cur: i32 = (*st).pct_x100;
        if next_v <= cur {
            break 'cycle1;
        }
        if _InterlockedCompareExchange(&raw mut (*st).pct_x100, next_v, cur) == cur {
            break 'cycle1;
        }
    }
    if !stage.is_null() && *stage != 0 {
        EnterCriticalSection(&raw mut (*st).stage_cs);
        snprintf!(
            &raw mut (*st).stage_text as *mut i8,
            size_of::<[i8; 128]>(),
            cstr!("%s"),
            stage
        );
        LeaveCriticalSection(&raw mut (*st).stage_cs);
    }
}

unsafe extern "C" fn prog_worker_thread(arg: *mut c_void) -> u32 {
    let st: *mut ProgDlgState = arg.cast::<ProgDlgState>();
    let t: *mut GuiOpTask = (*st).task;
    (*t).ok = false;
    if (*t).kind == OP_PACK_MULTI {
        let mut ps: KramPackStats = unsafe { core::mem::zeroed() };
        kram_progress_set(Some(gui_pack_progress_cb), st.cast::<c_void>());
        let paths = if (*t).n_in_paths == 0 || (*t).in_paths.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts((*t).in_paths, (*t).n_in_paths)
        };
        kram_split_set((*t).split_bytes);
        (*t).ok = kram_arc_pack_multi(
            paths,
            &raw mut (*t).out_path as *mut i8,
            (*t).fmt,
            (*t).mode,
            &raw mut (*t).nopts,
            &raw mut ps,
            true,
        );
        kram_split_set(0);
        kram_progress_set(None, ptr::null_mut::<c_void>());
        if (*t).ok {
            _InterlockedExchange(&raw mut (*st).pct_x100, 10000);
            let r_mb: f64 = ps.total_raw_bytes as f64 / 1048576.0f64;
            let a_mb: f64 = ps.archive_bytes as f64 / 1048576.0f64;
            let saved: f64 = if ps.total_raw_bytes != 0 {
                100.0f64 * (1.0f64 - ps.archive_bytes as f64 / ps.total_raw_bytes as f64)
            } else {
                0.0f64
            };
            snprintf!(
                &raw mut (*t).summary as *mut i8,
                size_of::<[i8; 512]>(),
                cstr!(
                    "Packed %zu file(s): %.2f MB -> %.2f MB (%.1f%% smaller) in %.2fs (%.1f MB/s)"
                ),
                ps.file_count,
                r_mb,
                a_mb,
                saved,
                ps.elapsed_sec,
                if ps.elapsed_sec > 0.0f64 {
                    r_mb / ps.elapsed_sec
                } else {
                    0.0f64
                }
            );
        } else {
            snprintf!(
                &raw mut (*t).summary as *mut i8,
                size_of::<[i8; 512]>(),
                cstr!("Could not create %s. Check all input paths and choose a new destination."),
                &raw mut (*t).out_path as *mut i8
            );
        }
    } else if (*t).kind == OP_UNPACK {
        let mut us: KramUnpackStats = unsafe { core::mem::zeroed() };
        (*t).ok = kram_arc_unpack(
            &raw mut (*t).archive_path as *mut i8,
            &raw mut (*t).out_path as *mut i8,
            &raw mut us,
            true,
        );
        if (*t).ok {
            let r_mb: f64 = us.total_raw_bytes as f64 / 1048576.0f64;
            snprintf!(
                &raw mut (*t).summary as *mut i8,
                size_of::<[i8; 512]>(),
                cstr!("Extracted %zu/%zu file(s) (%.2f MB) in %.2fs (%.1f MB/s)"),
                us.verified_ok,
                us.file_count,
                r_mb,
                us.elapsed_sec,
                if us.elapsed_sec > 0.0f64 {
                    r_mb / us.elapsed_sec
                } else {
                    0.0f64
                }
            );
        } else if us.neural_decode_failed {
            snprintf!(&raw mut (*t).summary as *mut i8, size_of::<[i8; 512]>(), cstr!("Neural decoding failed. Check for a compatible NVIDIA GPU and the matching model."));
        } else {
            snprintf!(&raw mut (*t).summary as *mut i8, size_of::<[i8; 512]>(), cstr!("Extraction failed. Check the archive and use a writable folder without matching files. %s"), &raw mut (*t).archive_path as *mut i8);
        }
    } else if (*t).kind == OP_VERIFY {
        let mut us: KramUnpackStats = unsafe { core::mem::zeroed() };
        (*t).ok = kram_arc_unpack(
            &raw mut (*t).archive_path as *mut i8,
            ptr::null_mut::<i8>(),
            &raw mut us,
            true,
        );
        if (*t).ok {
            let r_mb: f64 = us.total_raw_bytes as f64 / 1048576.0f64;
            snprintf!(
                &raw mut (*t).summary as *mut i8,
                size_of::<[i8; 512]>(),
                cstr!("Integrity PASS: %zu/%zu file(s) (%.2f MB) bit-exact in %.2fs (%.1f MB/s)"),
                us.verified_ok,
                us.file_count,
                r_mb,
                us.elapsed_sec,
                if us.elapsed_sec > 0.0f64 {
                    r_mb / us.elapsed_sec
                } else {
                    0.0f64
                }
            );
        } else if us.neural_decode_failed {
            snprintf!(&raw mut (*t).summary as *mut i8, size_of::<[i8; 512]>(), cstr!("Neural decoding failed. Check for a compatible NVIDIA GPU and the matching model."));
        } else {
            snprintf!(
                &raw mut (*t).summary as *mut i8,
                size_of::<[i8; 512]>(),
                cstr!("Integrity FAILED on %s"),
                &raw mut (*t).archive_path as *mut i8
            );
        }
    } else if (*t).kind == OP_CONVERT {
        let t0: f64 = kram_now_sec();
        let mut fa_in: _WIN32_FILE_ATTRIBUTE_DATA = unsafe { core::mem::zeroed() };
        let mut fa_out: _WIN32_FILE_ATTRIBUTE_DATA = unsafe { core::mem::zeroed() };
        GetFileAttributesExA(
            &raw mut (*t).archive_path as *mut i8,
            GetFileExInfoStandard,
            &raw mut fa_in as *mut c_void,
        );
        let sz_in: u64 = (fa_in.nFileSizeHigh as u64) << 32 | fa_in.nFileSizeLow as u64;
        kram_split_set((*t).split_bytes);
        (*t).ok = kram_arc_convert(
            &raw mut (*t).archive_path as *mut i8,
            &raw mut (*t).out_path as *mut i8,
            (*t).fmt,
            (*t).mode,
            &raw mut (*t).nopts,
        );
        kram_split_set(0);
        let dt: f64 = kram_now_sec() - t0;
        if (*t).ok {
            if (*t).split_bytes > 0 {
                snprintf!(
                    &raw mut (*t).summary as *mut i8,
                    size_of::<[i8; 512]>(),
                    cstr!("Converted in %.2fs"),
                    dt
                );
            } else {
                GetFileAttributesExA(
                    &raw mut (*t).out_path as *mut i8,
                    GetFileExInfoStandard,
                    &raw mut fa_out as *mut c_void,
                );
                let sz_out: u64 = (fa_out.nFileSizeHigh as u64) << 32 | fa_out.nFileSizeLow as u64;
                let diff: f64 = if sz_in != 0 {
                    100.0f64 * (1.0f64 - sz_out as f64 / sz_in as f64)
                } else {
                    0.0f64
                };
                snprintf!(
                    &raw mut (*t).summary as *mut i8,
                    size_of::<[i8; 512]>(),
                    cstr!("Converted: %.2f MB -> %.2f MB (%+.1f%% saved) in %.2fs"),
                    sz_in as f64 / 1048576.0f64,
                    sz_out as f64 / 1048576.0f64,
                    diff,
                    dt
                );
            }
        } else {
            snprintf!(
                &raw mut (*t).summary as *mut i8,
                size_of::<[i8; 512]>(),
                cstr!("Archive conversion failed.")
            );
        }
    }
    // Checking an archive writes nothing, so a reason would be an old one.
    if !(*t).ok && (*t).kind != OP_VERIFY && *kram_write_error() != 0 {
        let what = match (*t).kind {
            OP_UNPACK => cstr!("Extraction failed"),
            OP_CONVERT => cstr!("Archive conversion failed"),
            _ => cstr!("Could not create the archive"),
        };
        snprintf!(
            &raw mut (*t).summary as *mut i8,
            size_of::<[i8; 512]>(),
            cstr!("%s: %s"),
            what,
            kram_write_error()
        );
    }
    let mut trim: _HEAP_OPTIMIZE_RESOURCES_INFORMATION = _HEAP_OPTIMIZE_RESOURCES_INFORMATION {
        Version: 1u32,
        Flags: 0u32,
    };
    HeapSetInformation(
        GetProcessHeap(),
        HeapOptimizeResources,
        &raw mut trim as *mut c_void,
        size_of::<_HEAP_OPTIMIZE_RESOURCES_INFORMATION>(),
    );
    PostMessageW((*st).hwnd, WM_KRAM_OP_DONE, 0usize, 0isize);
    0u32
}

unsafe extern "C" fn prog_dlg_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let mut st: *mut ProgDlgState = GetWindowLongPtrW(hwnd, -21) as *mut ProgDlgState;
    match msg {
        WM_CREATE => {
            st = (*(lp as *mut tagCREATESTRUCTW)).lpCreateParams as *mut ProgDlgState;
            (*st).hwnd = hwnd;
            (*st).start_sec = kram_now_sec();
            SetWindowLongPtrW(hwnd, -21, st as isize);
            gui_theme_apply_window(hwnd);
            SendMessageW(hwnd, 128u32, 1usize, g_hicon_big as isize);
            SendMessageW(hwnd, 128u32, 0usize, g_hicon_small as isize);
            (*st).h_open = make_btn(
                hwnd,
                ID_PROG_OPEN,
                wide!("Open Location"),
                268,
                152,
                118,
                32,
            );
            (*st).h_close = make_btn(hwnd, ID_PROG_CLOSE, wide!("Close"), 394, 152, 92, 32);
            EnableWindow((*st).h_open, 0);
            EnableWindow((*st).h_close, 0);
            SetTimer(hwnd, 1usize, 30u32, None);
            (*st).h_thread = CreateThread(
                ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
                0usize,
                Some(prog_worker_thread),
                st.cast::<c_void>(),
                0u32,
                ptr::null_mut::<u32>(),
            );
            return 0isize;
        }
        WM_TIMER => {
            (*st).anim_tick += 1;
            if !(*st).shown && !(*st).finished && kram_now_sec() - (*st).start_sec >= 0.25f64 {
                (*st).shown = true;
                ShowWindow(hwnd, 5);
                UpdateWindow(hwnd);
            }
            if (*st).shown {
                InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 0);
            }
            return 0isize;
        }
        WM_KRAM_OP_DONE => {
            KillTimer(hwnd, 1usize);
            (*st).finished = true;
            if (*(*st).task).ok
                && (*(*st).task).open_dest_after
                && (*(*st).task).kind == OP_UNPACK
                && (*(*st).task).out_path[0] != 0
            {
                gui_shell_open(
                    ptr::null_mut(),
                    &raw mut (*(*st).task).out_path as *mut i8,
                );
            }
            if (*(*st).task).ok && (*(*st).task).auto_close_on_ok {
                (*st).done = true;
                return 0isize;
            }
            if !(*st).shown {
                (*st).shown = true;
                ShowWindow(hwnd, 5);
                UpdateWindow(hwnd);
            }
            EnableWindow((*st).h_close, 1);
            if (*(*st).task).ok && (*(*st).task).kind != OP_VERIFY && (*(*st).task).out_path[0] != 0
            {
                EnableWindow((*st).h_open, 1);
            }
            SetFocus((*st).h_close);
            InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
            return 0isize;
        }
        WM_ERASEBKGND => {
            return 1isize;
        }
        WM_PAINT => {
            let mut ps: tagPAINTSTRUCT = unsafe { core::mem::zeroed() };
            let hdc: *mut HDC__ = BeginPaint(hwnd, &raw mut ps);
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            let mem: *mut HDC__ = CreateCompatibleDC(hdc);
            let bmp: *mut HBITMAP__ = CreateCompatibleBitmap(hdc, rc.right, rc.bottom);
            let ob: *mut c_void = SelectObject(mem, bmp.cast::<c_void>());
            FillRect(mem, &raw mut rc, g_theme.br_window);
            SetBkMode(mem, 1);
            // Heading + crisp status icon / animated spinner
            let mut head: *mut u16 = wide!("Working...");
            if !(*st).finished {
                if (*(*st).task).kind == OP_PACK_MULTI {
                    head = wide!("Compressing Archive...");
                } else if (*(*st).task).kind == OP_UNPACK {
                    head = wide!("Extracting Archive...");
                } else if (*(*st).task).kind == OP_VERIFY {
                    head = wide!("Verifying Archive Integrity...");
                } else {
                    head = wide!("Converting Archive...");
                }
                gui_draw_spinner(
                    mem,
                    gui_dpi(32),
                    gui_dpi(29),
                    gui_dpi(22),
                    ((*st).anim_tick * 12 % 360) as f32,
                    g_theme.accent,
                );
            } else {
                head = if (*(*st).task).ok {
                    wide!("Operation Complete")
                } else {
                    wide!("Operation Failed")
                };
                gui_draw_vector_icon(
                    mem,
                    gui_dpi(32),
                    gui_dpi(29),
                    gui_dpi(22),
                    if (*(*st).task).ok {
                        VICON_CHECK_CIRCLE
                    } else {
                        VICON_ERROR_CIRCLE
                    },
                    if (*(*st).task).ok {
                        g_theme.success
                    } else {
                        g_theme.danger
                    },
                );
            }
            SetTextColor(
                mem,
                if (*st).finished {
                    if (*(*st).task).ok {
                        g_theme.success
                    } else {
                        g_theme.danger
                    }
                } else {
                    g_theme.text_primary
                },
            );
            let of: *mut c_void = SelectObject(mem, g_theme.font_ui_title.cast::<c_void>());
            let mut hr: tagRECT = tagRECT {
                left: gui_dpi(50),
                top: gui_dpi(16),
                right: rc.right - gui_dpi(20),
                bottom: gui_dpi(42),
            };
            DrawTextW(mem, head, -1, &raw mut hr, (4 | 32) as u32);
            // Target path subtitle
            let mut wsub: [u16; 520] = [0; 520];
            let disp: *mut i8 = if (*(*st).task).kind == OP_VERIFY {
                &raw mut (*(*st).task).archive_path as *mut i8
            } else {
                &raw mut (*(*st).task).out_path as *mut i8
            };
            gui_a2w(disp, wsub.as_mut_ptr(), MAX_PATH * 2);
            SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(mem, g_theme.text_secondary);
            let mut sr: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(46),
                right: rc.right - gui_dpi(20),
                bottom: gui_dpi(66),
            };
            DrawTextW(
                mem,
                wsub.as_mut_ptr(),
                -1,
                &raw mut sr,
                (4 | 32 | 16384) as u32,
            );
            // Progress bar track + percentage complete
            let p100: i32 = _InterlockedCompareExchange(&raw mut (*st).pct_x100, 0, 0);
            let has_pct: bool = p100 >= 0;
            if has_pct || (*st).finished && (*(*st).task).ok {
                let mut pct: f64 = 0.0;
                if (*st).finished {
                    pct = if (*(*st).task).ok {
                        100.0f64
                    } else {
                        p100 as f64 / 100.0f64
                    };
                } else {
                    pct = p100 as f64 / 100.0f64;
                }
                pct = pct.clamp(0.0, 100.0);
                let mut pct_int: i32 = if (*st).finished {
                    if (*(*st).task).ok {
                        100
                    } else {
                        (pct + 0.5f64) as i32
                    }
                } else {
                    pct as i32
                };
                if !(*st).finished && pct_int > 99 {
                    pct_int = 99;
                }
                let mut bar: tagRECT = tagRECT {
                    left: gui_dpi(20),
                    top: gui_dpi(76),
                    right: rc.right - gui_dpi(72),
                    bottom: gui_dpi(94),
                };
                gui_fill_round_rect(
                    mem,
                    &raw mut bar,
                    gui_dpi(7),
                    g_theme.bg_elevated,
                    g_theme.border,
                );
                let bw: i32 = bar.right - bar.left - 4;
                let mut fill_w: i32 = if (*st).finished && (*(*st).task).ok {
                    bw
                } else {
                    (bw as f64 * (pct / 100.0f64) + 0.5f64) as i32
                };
                if fill_w > bw {
                    fill_w = bw;
                }
                if fill_w > 0 || pct > 0.0f64 && bw > 0 {
                    let min_w: i32 = gui_dpi(8);
                    if fill_w < min_w {
                        fill_w = if min_w < bw { min_w } else { bw };
                    }
                    let mut fill: tagRECT = tagRECT {
                        left: bar.left + 2,
                        top: bar.top + 2,
                        right: bar.left + 2 + fill_w,
                        bottom: bar.bottom - 2,
                    };
                    let col: u32 = if (*st).finished {
                        if (*(*st).task).ok {
                            g_theme.success
                        } else {
                            g_theme.danger
                        }
                    } else {
                        g_theme.accent
                    };
                    gui_fill_round_rect(mem, &raw mut fill, gui_dpi(6), col, u32::MAX);
                }
                let mut pctbuf: [u16; 32] = [0; 32];
                let _ = swprintf!(&raw mut pctbuf as *mut u16, 32usize, wide!("%d%%"), pct_int);
                SelectObject(mem, g_theme.font_ui_bold.cast::<c_void>());
                SetTextColor(
                    mem,
                    if (*st).finished {
                        if (*(*st).task).ok {
                            g_theme.success
                        } else {
                            g_theme.danger
                        }
                    } else {
                        g_theme.text_primary
                    },
                );
                let mut pct_rc: tagRECT = tagRECT {
                    left: rc.right - gui_dpi(66),
                    top: gui_dpi(72),
                    right: rc.right - gui_dpi(20),
                    bottom: gui_dpi(98),
                };
                DrawTextW(
                    mem,
                    pctbuf.as_mut_ptr(),
                    -1,
                    &raw mut pct_rc,
                    (2 | 4 | 32) as u32,
                );
            } else {
                let mut bar: tagRECT = tagRECT {
                    left: gui_dpi(20),
                    top: gui_dpi(76),
                    right: rc.right - gui_dpi(20),
                    bottom: gui_dpi(94),
                };
                gui_fill_round_rect(
                    mem,
                    &raw mut bar,
                    gui_dpi(7),
                    g_theme.bg_elevated,
                    g_theme.border,
                );
                if !(*st).finished {
                    let bw: i32 = bar.right - bar.left - 4;
                    let seg: i32 = bw / 3;
                    let pos: i32 = (*st).anim_tick * gui_dpi(10) % (bw + seg) - seg;
                    let mut fill: tagRECT = tagRECT {
                        left: bar.left + 2 + (if pos < 0 { 0 } else { pos }),
                        top: bar.top + 2,
                        right: bar.left + 2 + (if pos + seg > bw { bw } else { pos + seg }),
                        bottom: bar.bottom - 2,
                    };
                    if fill.right > fill.left {
                        gui_fill_round_rect(
                            mem,
                            &raw mut fill,
                            gui_dpi(6),
                            g_theme.accent,
                            u32::MAX,
                        );
                    }
                } else {
                    let mut fill: tagRECT = tagRECT {
                        left: bar.left + 2,
                        top: bar.top + 2,
                        right: bar.right - 2,
                        bottom: bar.bottom - 2,
                    };
                    gui_fill_round_rect(mem, &raw mut fill, gui_dpi(6), g_theme.danger, u32::MAX);
                }
            }
            // Status / summary text
            let mut msgbuf: [u16; 512] = [0; 512];
            if !(*st).finished {
                let el: f64 = kram_now_sec() - (*st).start_sec;
                if has_pct {
                    let mut stage_copy: [i8; 128] = [0; 128];
                    EnterCriticalSection(&raw mut (*st).stage_cs);
                    snprintf!(
                        &raw mut stage_copy as *mut i8,
                        size_of::<[i8; 128]>(),
                        cstr!("%s"),
                        &raw mut (*st).stage_text as *mut i8
                    );
                    LeaveCriticalSection(&raw mut (*st).stage_cs);
                    let mut wstage: [u16; 128] = [0; 128];
                    gui_a2w(
                        if stage_copy[0] != 0 {
                            stage_copy.as_mut_ptr()
                        } else {
                            cstr!("Compressing archive...")
                        },
                        wstage.as_mut_ptr(),
                        128,
                    );
                    let _ = swprintf!(
                        &raw mut msgbuf as *mut u16,
                        512usize,
                        wide!("%ls  Elapsed: %.1fs"),
                        &raw mut wstage as *mut u16,
                        el
                    );
                } else {
                    let _ = swprintf!(
                        &raw mut msgbuf as *mut u16,
                        512usize,
                        wide!("Running multi-threaded compression engine...  Elapsed: %.1fs"),
                        el
                    );
                }
            } else {
                gui_a2w(
                    &raw mut (*(*st).task).summary as *mut i8,
                    msgbuf.as_mut_ptr(),
                    512,
                );
            }
            SelectObject(mem, g_theme.font_ui.cast::<c_void>());
            SetTextColor(mem, g_theme.text_primary);
            let mut mr: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(104),
                right: rc.right - gui_dpi(20),
                bottom: gui_dpi(144),
            };
            DrawTextW(mem, msgbuf.as_mut_ptr(), -1, &raw mut mr, 16_u32);
            SelectObject(mem, of);
            BitBlt(hdc, 0, 0, rc.right, rc.bottom, mem, 0, 0, 13369376u32);
            SelectObject(mem, ob);
            DeleteObject(bmp.cast::<c_void>());
            DeleteDC(mem);
            EndPaint(hwnd, &raw mut ps);
            return 0isize;
        }
        WM_DRAWITEM => {
            let dis: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
            gui_draw_button(dis, (*dis).CtlID == ID_PROG_CLOSE as u32, false);
            return 1isize;
        }
        WM_COMMAND => {
            let id: i32 = (wp & 65535usize) as u16 as i32;
            if id == ID_PROG_CLOSE && (*st).finished {
                (*st).done = true;
            } else if id == ID_PROG_OPEN && (*st).finished {
                if (*(*st).task).kind == OP_UNPACK {
                    gui_shell_open(
                        ptr::null_mut(),
                        &raw mut (*(*st).task).out_path as *mut i8,
                    );
                } else {
                    gui_shell_show_in_folder(&raw mut (*(*st).task).out_path as *mut i8);
                }
            }
            return 0isize;
        }
        WM_QUERYENDSESSION => {
            return if !st.is_null() && (*st).finished { 1 } else { 0 };
        }
        WM_ENDSESSION => {
            if wp != 0 && !st.is_null() && (*st).finished {
                (*st).done = true;
            }
            return 0isize;
        }
        WM_CLOSE => {
            if (*st).finished {
                (*st).done = true;
            }
            return 0isize;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub(crate) unsafe fn gui_run_progress_dialog(owner: *mut HWND__, task: *mut GuiOpTask) -> bool {
    static mut reg: bool = false;
    if !reg {
        let mut wc: tagWNDCLASSW = unsafe { core::mem::zeroed() };
        wc.lpfnWndProc = Some(prog_dlg_proc);
        wc.hInstance = g_hinst;
        wc.hCursor = LoadCursorW(ptr::null_mut::<HINSTANCE__>(), 32512usize as *mut u16);
        wc.lpszClassName = wide!("KramProgressDlg");
        RegisterClassW(&raw mut wc);
        reg = true;
    }
    let mut st: ProgDlgState = unsafe { core::mem::zeroed() };
    memset(&raw mut st as *mut c_void, 0, size_of::<ProgDlgState>());
    st.task = task;
    st.pct_x100 = if (*task).kind == OP_PACK_MULTI { 0 } else { -1 };
    st.shown = !(*task).auto_close_on_ok;
    InitializeCriticalSection(&raw mut st.stage_cs);
    snprintf!(
        &raw mut st.stage_text as *mut i8,
        size_of::<[i8; 128]>(),
        cstr!("Preparing files...")
    );
    let mut wr: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: gui_dpi(506),
        bottom: gui_dpi(202),
    };
    let style: u32 = (12582912 | 524288) as u32;
    AdjustWindowRectEx(&raw mut wr, style, 0, 0u32);
    let hwnd: *mut HWND__ = CreateWindowExW(
        1u32,
        wide!("KramProgressDlg"),
        wide!("KRAM"),
        style,
        -2147483648,
        -2147483648,
        wr.right - wr.left,
        wr.bottom - wr.top,
        owner,
        ptr::null_mut::<HMENU__>(),
        g_hinst,
        &raw mut st as *mut c_void,
    );
    center_window(hwnd, owner);
    run_modal_loop_ex(hwnd, owner, &raw mut st.done, st.shown);
    if !st.h_thread.is_null() {
        WaitForSingleObject(st.h_thread, u32::MAX);
        CloseHandle(st.h_thread);
    }
    DeleteCriticalSection(&raw mut st.stage_cs);
    (*task).ok
}
const ID_PV_TEXT: i32 = 1401;
const ID_PV_HEX: i32 = 1402;
const ID_PV_EDIT: i32 = 1403;
const ID_PV_CLOSE: i32 = 1404;

unsafe fn data_looks_binary(d: *mut u8, n: usize) -> bool {
    let lim: usize = if n > 4096usize { 4096usize } else { n };
    let mut bad: usize = 0;
    for i in 0..lim {
        if *d.wrapping_add(i) == 0 {
            return true;
        }
        if (*d.wrapping_add(i) as i32) < 9
            || *d.wrapping_add(i) as i32 > 13 && (*d.wrapping_add(i) as i32) < 32
        {
            bad += 1usize;
        }
    }
    lim > 0usize && bad * 20usize > lim
}

unsafe fn pv_populate(st: *mut PvDlgState) {
    let mut txt: KramBuf = unsafe { core::mem::zeroed() };
    buf_init_cap(&raw mut txt, 8192usize);
    if !(*st).hex_mode {
        let lim: usize = if (*st).len > 262144usize {
            262144usize
        } else {
            (*st).len
        };
        for i in 0..lim {
            let c: u8 = *(*st).data.wrapping_add(i);
            if c as i32 == 10 {
                if i == 0usize || *(*st).data.wrapping_add(i - 1usize) as i32 != 13 {
                    buf_push(&raw mut txt, 13u8);
                }
                buf_push(&raw mut txt, 10u8);
            } else if c == 0 {
                buf_push(&raw mut txt, b'.' as i32 as u8);
            } else {
                buf_push(&raw mut txt, c);
            }
        }
        if (*st).len > lim {
            let note: *mut i8 = cstr!("\r\n\r\n--- [Preview truncated at 256 KB] ---\r\n");
            buf_append(&raw mut txt, note.cast::<c_void>(), strlen(note));
        }
    } else {
        let lim: usize = if (*st).len > 65536usize {
            65536usize
        } else {
            (*st).len
        };
        let mut line: [i8; 128] = [0; 128];
        {
            let mut off: usize = 0;
            while off < lim {
                let mut p: i32 = snprintf!(
                    &raw mut line as *mut i8,
                    size_of::<[i8; 128]>(),
                    cstr!("%08zX  "),
                    off
                );
                for k in 0..16usize {
                    if off + k < lim {
                        p += snprintf!(
                            (&raw mut line as *mut i8).wrapping_offset(p as isize),
                            size_of::<[i8; 128]>() - p as usize,
                            cstr!("%02X "),
                            *(*st).data.wrapping_add(off + k) as i32
                        );
                    } else {
                        p += snprintf!(
                            (&raw mut line as *mut i8).wrapping_offset(p as isize),
                            size_of::<[i8; 128]>() - p as usize,
                            cstr!("   ")
                        );
                    }
                    if k == 7usize {
                        *(line.as_mut_ptr()).wrapping_offset(
                            ({
                                let before = p;
                                p += 1;
                                before
                            }) as isize,
                        ) = b' ' as i32 as i8;
                    }
                }
                *(line.as_mut_ptr()).wrapping_offset(
                    ({
                        let before = p;
                        p += 1;
                        before
                    }) as isize,
                ) = b' ' as i32 as i8;
                *(line.as_mut_ptr()).wrapping_offset(
                    ({
                        let before = p;
                        p += 1;
                        before
                    }) as isize,
                ) = b'|' as i32 as i8;
                {
                    let mut k: usize = 0;
                    while k < 16usize && off + k < lim {
                        let c: u8 = *(*st).data.wrapping_add(off + k);
                        *(line.as_mut_ptr()).wrapping_offset(
                            ({
                                let before = p;
                                p += 1;
                                before
                            }) as isize,
                        ) = (if c as i32 >= 32 && (c as i32) < 127 {
                            c as i8 as i32
                        } else {
                            b'.' as i32
                        }) as i8;
                        k += 1usize;
                    }
                }
                *(line.as_mut_ptr()).wrapping_offset(
                    ({
                        let before = p;
                        p += 1;
                        before
                    }) as isize,
                ) = b'|' as i32 as i8;
                *(line.as_mut_ptr()).wrapping_offset(
                    ({
                        let before = p;
                        p += 1;
                        before
                    }) as isize,
                ) = 13i8;
                *(line.as_mut_ptr()).wrapping_offset(
                    ({
                        let before = p;
                        p += 1;
                        before
                    }) as isize,
                ) = 10i8;
                buf_append(&raw mut txt, line.as_mut_ptr() as *mut c_void, p as usize);
                off += 16usize;
            }
        }
        if (*st).len > lim {
            let note: *mut i8 = cstr!("\r\n--- [Hex dump truncated at 64 KB] ---\r\n");
            buf_append(&raw mut txt, note.cast::<c_void>(), strlen(note));
        }
    }
    buf_push(&raw mut txt, 0u8);
    let wlen: i32 = MultiByteToWideChar(
        65001u32,
        0u32,
        txt.data.cast::<i8>(),
        -1,
        ptr::null_mut::<u16>(),
        0,
    );
    let wbuf: *mut u16 =
        malloc(((wlen + 2) as usize as u64 * size_of::<u16>() as u64) as usize).cast::<u16>();
    if !wbuf.is_null() {
        MultiByteToWideChar(65001u32, 0u32, txt.data.cast::<i8>(), -1, wbuf, wlen + 1);
        SetWindowTextW((*st).h_edit, wbuf);
        free(wbuf.cast::<c_void>());
    }
    buf_free(&raw mut txt);
}

unsafe extern "C" fn pv_dlg_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let mut st: *mut PvDlgState = GetWindowLongPtrW(hwnd, -21) as *mut PvDlgState;
    match msg {
        WM_CREATE => {
            st = (*(lp as *mut tagCREATESTRUCTW)).lpCreateParams as *mut PvDlgState;
            SetWindowLongPtrW(hwnd, -21, st as isize);
            gui_theme_apply_window(hwnd);
            SendMessageW(hwnd, 128u32, 1usize, g_hicon_big as isize);
            SendMessageW(hwnd, 128u32, 0usize, g_hicon_small as isize);
            make_btn(hwnd, ID_PV_TEXT, wide!("Text View"), 14, 10, 96, 28);
            make_btn(hwnd, ID_PV_HEX, wide!("Hex Dump"), 116, 10, 96, 28);
            make_btn(hwnd, ID_PV_CLOSE, wide!("Close"), 680, 10, 86, 28);
            (*st).h_edit = CreateWindowExW(
                0u32,
                wide!("EDIT"),
                wide!(""),
                (1073741824 | 268435456 | 8388608 | 2097152 | 1048576 | 4 | 2048 | 64 | 128) as u32,
                0,
                0,
                100,
                100,
                hwnd,
                ID_PV_EDIT as isize as *mut HMENU__,
                g_hinst,
                ptr::null_mut::<c_void>(),
            );
            SendMessageW((*st).h_edit, 48u32, g_theme.font_mono as usize, 1isize);
            gui_theme_apply_control((*st).h_edit);
            pv_populate(st);
            return 0isize;
        }
        WM_SIZE => {
            let cw: i32 = (lp as usize & 65535usize) as u16 as i32;
            let ch: i32 = (lp as usize >> 16 & 65535usize) as u16 as i32;
            let pad: i32 = gui_dpi(14);
            let top: i32 = gui_dpi(48);
            MoveWindow(
                GetDlgItem(hwnd, ID_PV_CLOSE),
                cw - pad - gui_dpi(86),
                gui_dpi(10),
                gui_dpi(86),
                gui_dpi(28),
                1,
            );
            MoveWindow((*st).h_edit, pad, top, cw - pad * 2, ch - top - pad, 1);
            return 0isize;
        }
        WM_ERASEBKGND => {
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            FillRect(wp as *mut HDC__, &raw mut rc, g_theme.br_window);
            return 1isize;
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
            let hdc: *mut HDC__ = wp as *mut HDC__;
            SetTextColor(hdc, g_theme.text_primary);
            SetBkColor(hdc, g_theme.bg_input);
            return g_theme.br_input as isize;
        }
        WM_DRAWITEM => {
            let dis: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
            if (*dis).CtlID == ID_PV_TEXT as u32 {
                draw_seg_button(dis, !(*st).hex_mode, g_theme.accent);
            } else if (*dis).CtlID == ID_PV_HEX as u32 {
                draw_seg_button(dis, (*st).hex_mode, g_theme.accent);
            } else {
                gui_draw_button(dis, false, false);
            }
            return 1isize;
        }
        WM_COMMAND => {
            let id: i32 = (wp & 65535usize) as u16 as i32;
            if id == ID_PV_TEXT && (*st).hex_mode {
                (*st).hex_mode = false;
                pv_populate(st);
                InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
            } else if id == ID_PV_HEX && !(*st).hex_mode {
                (*st).hex_mode = true;
                pv_populate(st);
                InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
            } else if id == ID_PV_CLOSE {
                (*st).done = true;
            }
            return 0isize;
        }
        WM_QUERYENDSESSION => {
            return 1isize;
        }
        WM_ENDSESSION => {
            if wp != 0 && !st.is_null() {
                (*st).done = true;
            }
            return 0isize;
        }
        WM_CLOSE => {
            (*st).done = true;
            return 0isize;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub(crate) unsafe fn gui_show_preview_dialog(
    owner: *mut HWND__,
    title: *mut i8,
    data: *mut u8,
    len: usize,
) {
    static mut reg: bool = false;
    if !reg {
        let mut wc: tagWNDCLASSW = unsafe { core::mem::zeroed() };
        wc.lpfnWndProc = Some(pv_dlg_proc);
        wc.hInstance = g_hinst;
        wc.hCursor = LoadCursorW(ptr::null_mut::<HINSTANCE__>(), 32512usize as *mut u16);
        wc.lpszClassName = wide!("KramPreviewDlg");
        RegisterClassW(&raw mut wc);
        reg = true;
    }
    let mut st: PvDlgState = PvDlgState {
        title,
        data,
        len,
        hex_mode: data_looks_binary(data, len),
        h_edit: ptr::null_mut::<HWND__>(),
        done: false,
    };
    let mut wt: [u16; 320] = [0; 320];
    let mut wname: [u16; 256] = [0; 256];
    let mut wsz: [u16; 64] = [0; 64];
    gui_a2w(title, wname.as_mut_ptr(), 256);
    gui_format_size(len as u64, wsz.as_mut_ptr(), 64usize);
    let _ = swprintf!(
        &raw mut wt as *mut u16,
        320usize,
        wide!("KRAM Quick View - %s (%s)"),
        &raw mut wname as *mut u16,
        &raw mut wsz as *mut u16
    );
    let hwnd: *mut HWND__ = CreateWindowExW(
        0u32,
        wide!("KramPreviewDlg"),
        wt.as_mut_ptr(),
        (12582912 | 524288 | 262144 | 131072 | 65536 | 33554432) as u32,
        -2147483648,
        -2147483648,
        gui_dpi(800),
        gui_dpi(560),
        owner,
        ptr::null_mut::<HMENU__>(),
        g_hinst,
        &raw mut st as *mut c_void,
    );
    center_window(hwnd, owner);
    run_modal_loop(hwnd, owner, &raw mut st.done);
}
const ID_INFO_CLOSE: i32 = 1501;

unsafe extern "C" fn info_dlg_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let mut st: *mut InfoDlgState = GetWindowLongPtrW(hwnd, -21) as *mut InfoDlgState;
    match msg {
        WM_CREATE => {
            st = (*(lp as *mut tagCREATESTRUCTW)).lpCreateParams as *mut InfoDlgState;
            SetWindowLongPtrW(hwnd, -21, st as isize);
            gui_theme_apply_window(hwnd);
            SendMessageW(hwnd, 128u32, 1usize, g_hicon_big as isize);
            SendMessageW(hwnd, 128u32, 0usize, g_hicon_small as isize);
            make_btn(hwnd, ID_INFO_CLOSE, wide!("Close"), 448, 412, 92, 32);
            return 0isize;
        }
        WM_ERASEBKGND => {
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            FillRect(wp as *mut HDC__, &raw mut rc, g_theme.br_window);
            return 1isize;
        }
        WM_PAINT => {
            let mut ps: tagPAINTSTRUCT = unsafe { core::mem::zeroed() };
            let hdc: *mut HDC__ = BeginPaint(hwnd, &raw mut ps);
            let l: *mut KramArcListing = (*st).lst;
            SetBkMode(hdc, 1);
            let mut wname: [u16; 256] = [0; 256];
            let mut wfmt: [u16; 64] = [0; 64];
            let mut wraw: [u16; 64] = [0; 64];
            let mut warc: [u16; 64] = [0; 64];
            let mut wdedup: [u16; 64] = [0; 64];
            gui_a2w(kram_get_basename((*st).path), wname.as_mut_ptr(), 256);
            gui_a2w(
                &raw mut (*l).format_detail as *mut i8,
                wfmt.as_mut_ptr(),
                64,
            );
            gui_format_size((*l).total_raw_bytes, wraw.as_mut_ptr(), 64usize);
            gui_format_size((*l).archive_bytes, warc.as_mut_ptr(), 64usize);
            gui_format_size((*l).dedup_saved_bytes, wdedup.as_mut_ptr(), 64usize);
            let bcol: u32 = if (*l).fmt == ARC_FMT_KRM {
                g_theme.badge_krm
            } else {
                if (*l).fmt == ARC_FMT_ZIP {
                    g_theme.badge_zip
                } else {
                    if (*l).fmt == ARC_FMT_RAR {
                        g_theme.badge_rar
                    } else {
                        g_theme.badge_arj
                    }
                }
            };
            gui_draw_vector_icon(
                hdc,
                gui_dpi(32),
                gui_dpi(29),
                gui_dpi(22),
                VICON_ARCHIVE,
                bcol,
            );
            let of: *mut c_void = SelectObject(hdc, g_theme.font_ui_title.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_primary);
            let mut tr: tagRECT = tagRECT {
                left: gui_dpi(50),
                top: gui_dpi(16),
                right: gui_dpi(424),
                bottom: gui_dpi(42),
            };
            DrawTextW(
                hdc,
                wname.as_mut_ptr(),
                -1,
                &raw mut tr,
                (4 | 32 | 32768) as u32,
            );
            let mut pill: tagRECT = tagRECT {
                left: gui_dpi(435),
                top: gui_dpi(18),
                right: gui_dpi(540),
                bottom: gui_dpi(40),
            };
            gui_draw_pill(
                hdc,
                &raw mut pill,
                wfmt.as_mut_ptr(),
                bcol,
                (255 | 255 << 8) as u32 | 255u32 << 16,
            );
            // Summary metrics card
            let mut card: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(54),
                right: gui_dpi(540),
                bottom: gui_dpi(166),
            };
            gui_fill_round_rect(
                hdc,
                &raw mut card,
                gui_dpi(8),
                g_theme.bg_elevated,
                g_theme.border,
            );
            let ratio: f64 = if (*l).total_raw_bytes != 0 {
                100.0f64 * (*l).archive_bytes as f64 / (*l).total_raw_bytes as f64
            } else {
                0.0f64
            };
            let saved: f64 = 100.0f64 - ratio;
            let mut stat: [u16; 256] = [0; 256];
            let _ = swprintf!(
                &raw mut stat as *mut u16,
                256usize,
                wide!(
                    "Files: %zu   |   Raw: %s   |   Archive: %s   |   Ratio: %.2f%% (%.1f%% saved)"
                ),
                (*l).n_entries,
                &raw mut wraw as *mut u16,
                &raw mut warc as *mut u16,
                ratio,
                saved
            );
            SelectObject(hdc, g_theme.font_ui_bold.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_primary);
            let mut sr: tagRECT = tagRECT {
                left: card.left + gui_dpi(14),
                top: card.top + gui_dpi(14),
                right: card.right - gui_dpi(14),
                bottom: card.top + gui_dpi(36),
            };
            DrawTextW(hdc, stat.as_mut_ptr(), -1, &raw mut sr, 32_u32);
            // Visual bar
            let mut bar: tagRECT = tagRECT {
                left: card.left + gui_dpi(14),
                top: card.top + gui_dpi(46),
                right: card.right - gui_dpi(14),
                bottom: card.top + gui_dpi(66),
            };
            gui_fill_round_rect(
                hdc,
                &raw mut bar,
                gui_dpi(6),
                g_theme.bg_input,
                g_theme.border,
            );
            let bw: i32 = bar.right - bar.left - 4;
            let mut fw: i32 = (bw as f64
                * (if ratio > 100.0f64 {
                    1.0f64
                } else {
                    if ratio < 0.0f64 {
                        0.0f64
                    } else {
                        ratio / 100.0f64
                    }
                })) as i32;
            if fw < gui_dpi(6) {
                fw = gui_dpi(6);
            }
            let mut bf: tagRECT = tagRECT {
                left: bar.left + 2,
                top: bar.top + 2,
                right: bar.left + 2 + fw,
                bottom: bar.bottom - 2,
            };
            gui_fill_round_rect(
                hdc,
                &raw mut bf,
                gui_dpi(5),
                if saved >= 60.0f64 {
                    g_theme.success
                } else {
                    if saved >= 30.0f64 {
                        g_theme.info
                    } else {
                        g_theme.warning
                    }
                },
                u32::MAX,
            );
            let _ = swprintf!(
                &raw mut stat as *mut u16,
                256usize,
                wide!("Cross-file FastCDC/BLAKE3 Deduplication Saved: %s"),
                &raw mut wdedup as *mut u16
            );
            SelectObject(hdc, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_secondary);
            let mut dr: tagRECT = tagRECT {
                left: card.left + gui_dpi(14),
                top: card.top + gui_dpi(78),
                right: card.right - gui_dpi(14),
                bottom: card.top + gui_dpi(98),
            };
            DrawTextW(hdc, stat.as_mut_ptr(), -1, &raw mut dr, 32_u32);
            // Semantic Bucket Breakdown (for KRAM) or top files
            SelectObject(hdc, g_theme.font_ui_bold.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_primary);
            let mut bh: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(180),
                right: gui_dpi(540),
                bottom: gui_dpi(202),
            };
            DrawTextW(
                hdc,
                if (*l).n_buckets > 0usize {
                    wide!("KRAM Semantic Bucket Breakdown")
                } else {
                    wide!("Largest Entries in Archive")
                },
                -1,
                &raw mut bh,
                32_u32,
            );
            let mut y: i32 = gui_dpi(208);
            SelectObject(hdc, g_theme.font_ui_small.cast::<c_void>());
            if (*l).n_buckets > 0usize {
                let show: usize = if (*l).n_buckets > 7usize {
                    7usize
                } else {
                    (*l).n_buckets
                };
                for i in 0..show {
                    let b: *mut KramListBucket = (*l).buckets.wrapping_add(i);
                    let mut wsc: [u16; 32] = [0; 32];
                    let mut wcd: [u16; 24] = [0; 24];
                    let mut wrs: [u16; 32] = [0; 32];
                    let mut wcs: [u16; 32] = [0; 32];
                    let mut line: [u16; 160] = [0; 160];
                    gui_a2w(&raw mut (*b).sclass as *mut i8, wsc.as_mut_ptr(), 32);
                    gui_a2w(&raw mut (*b).codec as *mut i8, wcd.as_mut_ptr(), 24);
                    gui_format_size((*b).raw_size, wrs.as_mut_ptr(), 32usize);
                    gui_format_size((*b).comp_size, wcs.as_mut_ptr(), 32usize);
                    let br: f64 = if (*b).raw_size != 0 {
                        100.0f64 * (*b).comp_size as f64 / (*b).raw_size as f64
                    } else {
                        0.0f64
                    };
                    let _ = swprintf!(
                        &raw mut line as *mut u16,
                        160usize,
                        wide!("%-16s  [%-9s]   %s -> %s (%.1f%%)"),
                        &raw mut wsc as *mut u16,
                        &raw mut wcd as *mut u16,
                        &raw mut wrs as *mut u16,
                        &raw mut wcs as *mut u16,
                        br
                    );
                    SetTextColor(hdc, g_theme.text_primary);
                    let mut lr: tagRECT = tagRECT {
                        left: gui_dpi(20),
                        top: y,
                        right: gui_dpi(380),
                        bottom: y + gui_dpi(22),
                    };
                    DrawTextW(hdc, line.as_mut_ptr(), -1, &raw mut lr, (4 | 32) as u32);
                    let mut mb: tagRECT = tagRECT {
                        left: gui_dpi(390),
                        top: y + gui_dpi(5),
                        right: gui_dpi(540),
                        bottom: y + gui_dpi(17),
                    };
                    gui_fill_round_rect(
                        hdc,
                        &raw mut mb,
                        gui_dpi(4),
                        g_theme.bg_elevated,
                        g_theme.border,
                    );
                    let mw: i32 = ((mb.right - mb.left - 2) as f64
                        * (if br > 100.0f64 { 1.0f64 } else { br / 100.0f64 }))
                        as i32;
                    if mw > 2 {
                        let mut mf: tagRECT = tagRECT {
                            left: mb.left + 1,
                            top: mb.top + 1,
                            right: mb.left + 1 + mw,
                            bottom: mb.bottom - 1,
                        };
                        gui_fill_round_rect(hdc, &raw mut mf, gui_dpi(3), g_theme.accent, u32::MAX);
                    }
                    y += gui_dpi(27);
                }
            } else {
                let show: usize = if (*l).n_entries > 7usize {
                    7usize
                } else {
                    (*l).n_entries
                };
                for i in 0..show {
                    let e: *mut KramListEntry = (*l).entries.wrapping_add(i);
                    let mut wp2: [u16; 128] = [0; 128];
                    let mut wrs: [u16; 32] = [0; 32];
                    let mut wps: [u16; 32] = [0; 32];
                    let mut wm: [u16; 32] = [0; 32];
                    let mut line: [u16; 256] = [0; 256];
                    gui_a2w(kram_get_basename((*e).path), wp2.as_mut_ptr(), 128);
                    gui_format_size((*e).raw_size, wrs.as_mut_ptr(), 32usize);
                    gui_format_size((*e).packed_size, wps.as_mut_ptr(), 32usize);
                    gui_a2w(&raw mut (*e).method as *mut i8, wm.as_mut_ptr(), 32);
                    let _ = swprintf!(
                        &raw mut line as *mut u16,
                        256usize,
                        wide!("%s  [%s]  %s -> %s"),
                        &raw mut wp2 as *mut u16,
                        &raw mut wm as *mut u16,
                        &raw mut wrs as *mut u16,
                        &raw mut wps as *mut u16
                    );
                    SetTextColor(hdc, g_theme.text_primary);
                    let mut lr: tagRECT = tagRECT {
                        left: gui_dpi(20),
                        top: y,
                        right: gui_dpi(540),
                        bottom: y + gui_dpi(22),
                    };
                    DrawTextW(
                        hdc,
                        line.as_mut_ptr(),
                        -1,
                        &raw mut lr,
                        (4 | 32 | 32768) as u32,
                    );
                    y += gui_dpi(26);
                }
            }
            SelectObject(hdc, of);
            EndPaint(hwnd, &raw mut ps);
            return 0isize;
        }
        WM_DRAWITEM => {
            gui_draw_button(lp as *mut tagDRAWITEMSTRUCT, true, false);
            return 1isize;
        }
        WM_COMMAND => {
            if (wp & 65535usize) as u16 as i32 == ID_INFO_CLOSE {
                (*st).done = true;
            }
            return 0isize;
        }
        WM_QUERYENDSESSION => {
            return 1isize;
        }
        WM_ENDSESSION => {
            if wp != 0 && !st.is_null() {
                (*st).done = true;
            }
            return 0isize;
        }
        WM_CLOSE => {
            (*st).done = true;
            return 0isize;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub(crate) unsafe fn gui_show_info_dialog(
    owner: *mut HWND__,
    archive_path: *mut i8,
    lst: *mut KramArcListing,
) {
    static mut reg: bool = false;
    if !reg {
        let mut wc: tagWNDCLASSW = unsafe { core::mem::zeroed() };
        wc.lpfnWndProc = Some(info_dlg_proc);
        wc.hInstance = g_hinst;
        wc.hCursor = LoadCursorW(ptr::null_mut::<HINSTANCE__>(), 32512usize as *mut u16);
        wc.lpszClassName = wide!("KramInfoDlg");
        RegisterClassW(&raw mut wc);
        reg = true;
    }
    let mut st: InfoDlgState = InfoDlgState {
        path: archive_path,
        lst,
        done: false,
    };
    let mut wr: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: gui_dpi(560),
        bottom: gui_dpi(460),
    };
    let style: u32 = (12582912 | 524288) as u32;
    AdjustWindowRectEx(&raw mut wr, style, 0, 0u32);
    let hwnd: *mut HWND__ = CreateWindowExW(
        1u32,
        wide!("KramInfoDlg"),
        wide!("KRAM - Archive Information"),
        style,
        -2147483648,
        -2147483648,
        wr.right - wr.left,
        wr.bottom - wr.top,
        owner,
        ptr::null_mut::<HMENU__>(),
        g_hinst,
        &raw mut st as *mut c_void,
    );
    center_window(hwnd, owner);
    run_modal_loop(hwnd, owner, &raw mut st.done);
}
const ID_SET_TH_SYS: i32 = 1601;
const ID_SET_TH_LIGHT: i32 = 1602;
const ID_SET_TH_DARK: i32 = 1603;
const ID_SET_EXT_KRAM: i32 = 1604;
const ID_SET_EXT_KRM: i32 = 1605;
const ID_SET_UPD_ON: i32 = 1606;
const ID_SET_UPD_OFF: i32 = 1607;
const ID_SET_UPD_CHECK: i32 = 1608;
const ID_SET_COMP_OFF: i32 = 1609;
const ID_SET_COMP_ON: i32 = 1610;
const ID_SET_KEEP_ASSOC: i32 = 1611;
const ID_SET_REG: i32 = 1612;
const ID_SET_DEF_APPS: i32 = 1613;
const ID_SET_UNREG: i32 = 1614;
const ID_SET_CLOSE: i32 = 1615;

const SET_STATUS_INFO: i32 = 0;
const SET_STATUS_OK: i32 = 1;
const SET_STATUS_WARN: i32 = 2;
const SET_STATUS_ERR: i32 = 3;

unsafe fn post_upd_ev(
    dlg: *mut HWND__,
    kind: i32,
    finished: bool,
    version: *mut u16,
    msg: *mut u16,
    installer: PendingInstaller,
) {
    let ev: *mut SettingsUpdEv = calloc(1usize, size_of::<SettingsUpdEv>()).cast::<SettingsUpdEv>();
    if ev.is_null() {
        installer.discard();
        return;
    }
    (*ev).status_kind = kind;
    (*ev).finished = finished;
    if !version.is_null() {
        wcsncpy(&raw mut (*ev).version as *mut u16, version, 63usize);
    }
    if !msg.is_null() {
        wcsncpy(&raw mut (*ev).msg as *mut u16, msg, 319usize);
    }
    (*ev).installer = installer;
    if IsWindow(dlg) == 0 || PostMessageW(dlg, WM_KRAM_SET_UPD_MSG, 0usize, ev as isize) == 0 {
        installer.discard();
        free(ev.cast::<c_void>());
    }
}

unsafe extern "C" fn settings_upd_worker(arg: *mut c_void) -> u32 {
    let job: *mut SettingsUpdJob = arg.cast::<SettingsUpdJob>();
    let dlg: *mut HWND__ = (*job).dlg;
    free(job.cast::<c_void>());
    let mut info: GuiUpdateInfo = unsafe { core::mem::zeroed() };
    if !gui_updater_check(&raw mut info) {
        let mut we: [u16; 256] = [0; 256];
        let mut msg: [u16; 320] = [0; 320];
        gui_a2w(
            if info.error[0] != 0 {
                &raw mut info.error as *mut i8
            } else {
                cstr!("Could not check GitHub for updates.")
            },
            we.as_mut_ptr(),
            256,
        );
        let _ = swprintf!(
            &raw mut msg as *mut u16,
            320usize,
            wide!("Update check failed: %s"),
            &raw mut we as *mut u16
        );
        post_upd_ev(
            dlg,
            SET_STATUS_WARN,
            true,
            ptr::null_mut::<u16>(),
            msg.as_mut_ptr(),
            PendingInstaller::EMPTY,
        );
        return 0u32;
    }
    if !info.update_available {
        let mut wcur: [u16; 32] = [0; 32];
        let mut wlat: [u16; 64] = [0; 64];
        let mut msg: [u16; 320] = [0; 320];
        gui_a2w(VERSION, wcur.as_mut_ptr(), 32);
        gui_a2w(
            &raw mut info.latest_version as *mut i8,
            wlat.as_mut_ptr(),
            64,
        );
        let _ = swprintf!(
            &raw mut msg as *mut u16,
            320usize,
            wide!("KRAM v%s is up to date (latest GitHub release: v%s)."),
            &raw mut wcur as *mut u16,
            &raw mut wlat as *mut u16
        );
        post_upd_ev(
            dlg,
            SET_STATUS_OK,
            true,
            ptr::null_mut::<u16>(),
            msg.as_mut_ptr(),
            PendingInstaller::EMPTY,
        );
        return 0u32;
    }
    let mut wlat: [u16; 64] = [0; 64];
    let mut msg: [u16; 320] = [0; 320];
    gui_a2w(
        &raw mut info.latest_version as *mut i8,
        wlat.as_mut_ptr(),
        64,
    );
    if !gui_updates_can_install(&info) {
        let _ = swprintf!(
            msg.as_mut_ptr(),
            msg.len(),
            wide!("KRAM v%s is available. Use View release in the main window."),
            wlat.as_mut_ptr()
        );
        post_upd_ev(
            dlg,
            SET_STATUS_INFO,
            true,
            wlat.as_mut_ptr(),
            msg.as_mut_ptr(),
            PendingInstaller::EMPTY,
        );
        return 0;
    }
    let _ = swprintf!(
        &raw mut msg as *mut u16,
        320usize,
        wide!("New version KRAM v%s found! Downloading update from GitHub..."),
        &raw mut wlat as *mut u16
    );
    post_upd_ev(
        dlg,
        SET_STATUS_INFO,
        false,
        wlat.as_mut_ptr(),
        msg.as_mut_ptr(),
        PendingInstaller::EMPTY,
    );
    if IsWindow(dlg) == 0 {
        return 0;
    }
    let mut installer = PendingInstaller::EMPTY;
    let mut dl_err = [0i8; 256];
    if !gui_updater_download(
        &raw mut info,
        &mut installer,
        dl_err.as_mut_ptr(),
        dl_err.len(),
    ) {
        installer.discard();
        let mut we: [u16; 256] = [0; 256];
        gui_a2w(
            if dl_err[0] != 0 {
                dl_err.as_mut_ptr()
            } else {
                cstr!("Download failed.")
            },
            we.as_mut_ptr(),
            256,
        );
        let _ = swprintf!(
            &raw mut msg as *mut u16,
            320usize,
            wide!("Failed downloading KRAM v%s: %s"),
            &raw mut wlat as *mut u16,
            &raw mut we as *mut u16
        );
        post_upd_ev(
            dlg,
            SET_STATUS_ERR,
            true,
            wlat.as_mut_ptr(),
            msg.as_mut_ptr(),
            PendingInstaller::EMPTY,
        );
        return 0u32;
    }
    let _ = swprintf!(
        &raw mut msg as *mut u16,
        320usize,
        wide!("KRAM v%s is downloaded and ready to install."),
        &raw mut wlat as *mut u16
    );
    post_upd_ev(
        dlg,
        SET_STATUS_OK,
        true,
        wlat.as_mut_ptr(),
        msg.as_mut_ptr(),
        installer,
    );
    0u32
}

unsafe extern "C" fn settings_shell_worker(arg: *mut c_void) -> u32 {
    let job: *mut SettingsShellJob = arg.cast::<SettingsShellJob>();
    let dlg: *mut HWND__ = (*job).dlg;
    let is_reg: bool = (*job).is_register;
    let remove_assoc: bool = (*job).remove_assoc;
    let had_menus: bool = (*job).had_menus;
    free(job.cast::<c_void>());
    let ev: *mut SettingsShellEv =
        calloc(1usize, size_of::<SettingsShellEv>()).cast::<SettingsShellEv>();
    if ev.is_null() {
        return 0u32;
    }
    let mut err: [i8; 256] = [0; 256];
    if is_reg {
        let ok: bool = gui_shell_register(err.as_mut_ptr(), size_of::<[i8; 256]>());
        if ok {
            if err[0] != 0 {
                gui_a2w(err.as_mut_ptr(), &raw mut (*ev).msg as *mut u16, 320);
                (*ev).status_kind = SET_STATUS_WARN;
            } else {
                let mut cur: GuiShellStatus = unsafe { core::mem::zeroed() };
                gui_shell_get_status(&raw mut cur);
                let mut pending: [u16; 96] = [0; 96];
                if !cur.krm_assoc {
                    wcscat(pending.as_mut_ptr(), wide!(".kram/.krm"));
                }
                if !cur.zip_assoc {
                    if pending[0] != 0 {
                        wcscat(pending.as_mut_ptr(), wide!(", "));
                    }
                    wcscat(pending.as_mut_ptr(), wide!(".zip"));
                }
                if !cur.rar_assoc {
                    if pending[0] != 0 {
                        wcscat(pending.as_mut_ptr(), wide!(", "));
                    }
                    wcscat(pending.as_mut_ptr(), wide!(".rar"));
                }
                if !cur.arj_assoc {
                    if pending[0] != 0 {
                        wcscat(pending.as_mut_ptr(), wide!(", "));
                    }
                    wcscat(pending.as_mut_ptr(), wide!(".arj"));
                }
                if pending[0] != 0 {
                    let _ = swprintf!(&raw mut (*ev).msg as *mut u16, 320usize, wide!("Menus & associations registered. Click 'Default Apps...' to confirm %s in Windows Settings."), &raw mut pending as *mut u16);
                    (*ev).status_kind = SET_STATUS_INFO;
                } else {
                    wcscpy(&raw mut (*ev).msg as *mut u16, wide!("Explorer context menus & archive associations (.kram/.krm/.zip/.rar/.arj) installed."));
                    (*ev).status_kind = SET_STATUS_OK;
                }
            }
        } else {
            gui_a2w(
                if err[0] != 0 {
                    err.as_mut_ptr()
                } else {
                    cstr!("Failed to install Windows Explorer context menus.")
                },
                &raw mut (*ev).msg as *mut u16,
                320,
            );
            (*ev).status_kind = SET_STATUS_ERR;
        }
    } else {
        let ok: bool =
            gui_shell_unregister_ex(remove_assoc, err.as_mut_ptr(), size_of::<[i8; 256]>());
        if ok {
            if !had_menus && remove_assoc {
                wcscpy(
                    &raw mut (*ev).msg as *mut u16,
                    wide!("Archive file associations removed."),
                );
            } else if remove_assoc {
                wcscpy(
                    &raw mut (*ev).msg as *mut u16,
                    wide!("Windows Explorer context menus & archive file associations removed."),
                );
            } else {
                wcscpy(
                    &raw mut (*ev).msg as *mut u16,
                    wide!("Windows Explorer context menus removed (file associations kept)."),
                );
            }
            (*ev).status_kind = SET_STATUS_OK;
        } else {
            gui_a2w(
                if err[0] != 0 {
                    err.as_mut_ptr()
                } else {
                    cstr!("Failed to remove Windows Explorer context menus.")
                },
                &raw mut (*ev).msg as *mut u16,
                320,
            );
            (*ev).status_kind = SET_STATUS_ERR;
        }
    }
    if IsWindow(dlg) == 0 || PostMessageW(dlg, WM_KRAM_SET_SHELL_MSG, 0usize, ev as isize) == 0 {
        free(ev.cast::<c_void>());
    }
    0u32
}

unsafe fn settings_sync_shell_ui(hwnd: *mut HWND__, st: *mut SettingsDlgState) {
    gui_shell_get_status(&raw mut (*st).shell_status);
    let has_menus: bool = (*st).shell_status.modern_menu || (*st).shell_status.classic_menu;
    let has_assoc: bool = (*st).shell_status.assoc_registered || (*st).shell_status.krm_assoc;
    let fully_installed: bool = (*st).shell_status.modern_menu
        && (*st).shell_status.classic_menu
        && (*st).shell_status.assoc_registered;
    let can_remove: bool = has_menus || !(*st).keep_krm_assoc && has_assoc;
    if !(*st).h_reg.is_null() {
        SetWindowTextW(
            (*st).h_reg,
            if (*st).shell_busy && (*st).shell_busy_is_reg {
                wide!("Installing...")
            } else {
                if fully_installed {
                    wide!("Reinstall Menus")
                } else {
                    wide!("Install Menus")
                }
            },
        );
        EnableWindow((*st).h_reg, if (*st).shell_busy { 0 } else { 1 });
    }
    if !(*st).h_def_apps.is_null() {
        EnableWindow((*st).h_def_apps, if (*st).shell_busy { 0 } else { 1 });
    }
    if !(*st).h_unreg.is_null() {
        SetWindowTextW(
            (*st).h_unreg,
            if (*st).shell_busy && !(*st).shell_busy_is_reg {
                wide!("Removing...")
            } else {
                if !has_menus && !(*st).keep_krm_assoc && has_assoc {
                    wide!("Remove Assoc")
                } else {
                    wide!("Remove Menus")
                }
            },
        );
        EnableWindow(
            (*st).h_unreg,
            if !(*st).shell_busy && can_remove {
                1
            } else {
                0
            },
        );
    }
    if !(*st).h_upd_check.is_null() {
        SetWindowTextW(
            (*st).h_upd_check,
            if (*st).upd_busy {
                wide!("Checking...")
            } else {
                wide!("Check for Updates")
            },
        );
        EnableWindow((*st).h_upd_check, if (*st).upd_busy { 0 } else { 1 });
    }
    RedrawWindow(
        hwnd,
        ptr::null_mut::<tagRECT>(),
        ptr::null_mut::<HRGN__>(),
        (1 | 128 | 4) as u32,
    );
    if !(*st).owner.is_null() {
        InvalidateRect((*st).owner, ptr::null_mut::<tagRECT>(), 1);
    }
}

unsafe fn draw_status_chip(hdc: *mut HDC__, rc: *mut tagRECT, label: *mut u16, active: bool) {
    gui_fill_round_rect(
        hdc,
        rc,
        gui_dpi(6),
        g_theme.bg_input,
        if active {
            g_theme.success
        } else {
            g_theme.border
        },
    );
    let cy: i32 = ((*rc).top + (*rc).bottom) / 2;
    gui_draw_vector_icon(
        hdc,
        (*rc).left + gui_dpi(13),
        cy,
        gui_dpi(14),
        if active {
            VICON_CHECK_CIRCLE
        } else {
            VICON_ERROR_CIRCLE
        },
        if active {
            g_theme.success
        } else {
            g_theme.text_muted
        },
    );
    let mut tr: tagRECT = tagRECT {
        left: (*rc).left + gui_dpi(26),
        top: (*rc).top,
        right: (*rc).right - gui_dpi(6),
        bottom: (*rc).bottom,
    };
    SetBkMode(hdc, 1);
    SetTextColor(
        hdc,
        if active {
            g_theme.text_primary
        } else {
            g_theme.text_muted
        },
    );
    let of: *mut c_void = SelectObject(hdc, g_theme.font_ui_small.cast::<c_void>());
    DrawTextW(hdc, label, -1, &raw mut tr, (4 | 32 | 32768 | 2048) as u32);
    SelectObject(hdc, of);
}

unsafe extern "C" fn settings_dlg_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let mut st: *mut SettingsDlgState = GetWindowLongPtrW(hwnd, -21) as *mut SettingsDlgState;
    match msg {
        WM_CREATE => {
            st = (*(lp as *mut tagCREATESTRUCTW)).lpCreateParams as *mut SettingsDlgState;
            SetWindowLongPtrW(hwnd, -21, st as isize);
            gui_theme_apply_window(hwnd);
            SendMessageW(hwnd, 128u32, 1usize, g_hicon_big as isize);
            SendMessageW(hwnd, 128u32, 0usize, g_hicon_small as isize);
            make_btn(hwnd, ID_SET_TH_SYS, wide!("System (Auto)"), 20, 66, 172, 34);
            make_btn(hwnd, ID_SET_TH_LIGHT, wide!("Light Mode"), 204, 66, 172, 34);
            make_btn(hwnd, ID_SET_TH_DARK, wide!("Dark Mode"), 388, 66, 172, 34);
            make_btn(
                hwnd,
                ID_SET_EXT_KRAM,
                wide!(".kram  (Default)"),
                20,
                134,
                264,
                34,
            );
            make_btn(
                hwnd,
                ID_SET_EXT_KRM,
                wide!(".krm  (Short)"),
                296,
                134,
                264,
                34,
            );
            make_btn(
                hwnd,
                ID_SET_UPD_ON,
                wide!("On (Auto-Check)"),
                20,
                202,
                174,
                34,
            );
            make_btn(
                hwnd,
                ID_SET_UPD_OFF,
                wide!("Off (Manual)"),
                204,
                202,
                152,
                34,
            );
            (*st).h_upd_check = make_btn(
                hwnd,
                ID_SET_UPD_CHECK,
                wide!("Check for Updates"),
                368,
                202,
                192,
                34,
            );
            make_btn(
                hwnd,
                ID_SET_COMP_OFF,
                wide!("Off  (Auto-Close)"),
                20,
                270,
                264,
                34,
            );
            make_btn(
                hwnd,
                ID_SET_COMP_ON,
                wide!("On  (Show Window)"),
                296,
                270,
                264,
                34,
            );
            (*st).h_keep_assoc = make_btn(hwnd, ID_SET_KEEP_ASSOC, wide!(""), 20, 520, 540, 28);
            (*st).h_reg = make_btn(hwnd, ID_SET_REG, wide!("Install Menus"), 20, 556, 164, 36);
            (*st).h_def_apps = make_btn(
                hwnd,
                ID_SET_DEF_APPS,
                wide!("Default Apps..."),
                192,
                556,
                126,
                36,
            );
            (*st).h_unreg = make_btn(hwnd, ID_SET_UNREG, wide!("Remove Menus"), 326, 556, 144, 36);
            make_btn(hwnd, ID_SET_CLOSE, wide!("Done"), 478, 556, 82, 36);
            settings_sync_shell_ui(hwnd, st);
            return 0isize;
        }
        WM_ACTIVATE => {
            if (wp & 65535usize) as u16 != 0 && !st.is_null() && !(*st).shell_busy {
                settings_sync_shell_ui(hwnd, st);
            }
            return 0isize;
        }
        WM_ERASEBKGND => {
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            FillRect(wp as *mut HDC__, &raw mut rc, g_theme.br_window);
            return 1isize;
        }
        WM_PAINT => {
            let mut ps: tagPAINTSTRUCT = unsafe { core::mem::zeroed() };
            let hdc: *mut HDC__ = BeginPaint(hwnd, &raw mut ps);
            SetBkMode(hdc, 1);
            gui_draw_vector_icon(
                hdc,
                gui_dpi(32),
                gui_dpi(24),
                gui_dpi(22),
                VICON_SETTINGS,
                g_theme.accent,
            );
            let of: *mut c_void = SelectObject(hdc, g_theme.font_ui_title.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_primary);
            let mut r1: tagRECT = tagRECT {
                left: gui_dpi(50),
                top: gui_dpi(11),
                right: gui_dpi(460),
                bottom: gui_dpi(37),
            };
            DrawTextW(hdc, wide!("Settings"), -1, &raw mut r1, (32 | 2048) as u32);
            let mut wver: [u16; 32] = [0; 32];
            let mut wvp: [u16; 40] = [0; 40];
            gui_a2w(VERSION, wver.as_mut_ptr(), 32);
            let _ = swprintf!(
                &raw mut wvp as *mut u16,
                40usize,
                wide!("v%s"),
                &raw mut wver as *mut u16
            );
            let mut vpill: tagRECT = tagRECT {
                left: gui_dpi(486),
                top: gui_dpi(13),
                right: gui_dpi(560),
                bottom: gui_dpi(35),
            };
            gui_draw_pill(
                hdc,
                &raw mut vpill,
                wvp.as_mut_ptr(),
                g_theme.badge_krm,
                (255 | 255 << 8) as u32 | 255u32 << 16,
            );
            // Section 1: Theme
            SelectObject(hdc, g_theme.font_ui_bold.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_primary);
            let mut r2: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(44),
                right: gui_dpi(560),
                bottom: gui_dpi(62),
            };
            DrawTextW(
                hdc,
                wide!("Window Theme"),
                -1,
                &raw mut r2,
                (32 | 2048) as u32,
            );
            // Section 2: Default Extension
            let mut r_ext: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(112),
                right: gui_dpi(310),
                bottom: gui_dpi(130),
            };
            DrawTextW(
                hdc,
                wide!("Default KRAM Archive Extension"),
                -1,
                &raw mut r_ext,
                (32 | 2048) as u32,
            );
            SelectObject(hdc, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_muted);
            let mut r_exth: tagRECT = tagRECT {
                left: gui_dpi(310),
                top: gui_dpi(112),
                right: gui_dpi(560),
                bottom: gui_dpi(130),
            };
            DrawTextW(
                hdc,
                wide!("Used for new archives & Explorer menus"),
                -1,
                &raw mut r_exth,
                (2 | 4 | 32 | 2048) as u32,
            );
            // Section 3: Auto-Update
            SelectObject(hdc, g_theme.font_ui_bold.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_primary);
            let mut r_upd: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(180),
                right: gui_dpi(560),
                bottom: gui_dpi(198),
            };
            DrawTextW(
                hdc,
                wide!("Automatic updates from GitHub"),
                -1,
                &raw mut r_upd,
                (32 | 2048) as u32,
            );
            // Section 4: Show Completion Window
            let mut r_comp: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(248),
                right: gui_dpi(310),
                bottom: gui_dpi(266),
            };
            DrawTextW(
                hdc,
                wide!("Show Completion Window"),
                -1,
                &raw mut r_comp,
                (32 | 2048) as u32,
            );
            SelectObject(hdc, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_muted);
            let mut r_comph: tagRECT = tagRECT {
                left: gui_dpi(310),
                top: gui_dpi(248),
                right: gui_dpi(560),
                bottom: gui_dpi(266),
            };
            DrawTextW(
                hdc,
                wide!("After Explorer right-click extraction"),
                -1,
                &raw mut r_comph,
                (2 | 4 | 32 | 2048) as u32,
            );
            // Section 5: Explorer Context Menus
            SelectObject(hdc, g_theme.font_ui_bold.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_primary);
            let mut r3: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(318),
                right: gui_dpi(390),
                bottom: gui_dpi(338),
            };
            DrawTextW(
                hdc,
                wide!("Windows Explorer Context Menus"),
                -1,
                &raw mut r3,
                (32 | 2048) as u32,
            );
            let sh: *mut GuiShellStatus = &raw mut (*st).shell_status;
            let pill_txt: *mut u16 = if (*sh).modern_menu && (*sh).classic_menu {
                wide!("INSTALLED")
            } else {
                if (*sh).modern_menu {
                    wide!("WIN11 ONLY")
                } else {
                    if (*sh).classic_menu {
                        wide!("CLASSIC ONLY")
                    } else {
                        wide!("NOT INSTALLED")
                    }
                }
            };
            let pill_col: u32 = if (*sh).modern_menu && (*sh).classic_menu {
                g_theme.success
            } else {
                if (*sh).modern_menu || (*sh).classic_menu {
                    g_theme.info
                } else {
                    g_theme.warning
                }
            };
            let mut pill: tagRECT = tagRECT {
                left: gui_dpi(400),
                top: gui_dpi(316),
                right: gui_dpi(560),
                bottom: gui_dpi(338),
            };
            gui_draw_pill(
                hdc,
                &raw mut pill,
                pill_txt,
                pill_col,
                (255 | 255 << 8) as u32 | 255u32 << 16,
            );
            let mut card: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(344),
                right: gui_dpi(560),
                bottom: gui_dpi(512),
            };
            gui_fill_round_rect(
                hdc,
                &raw mut card,
                gui_dpi(8),
                g_theme.bg_elevated,
                g_theme.border,
            );
            // Live component status chips (2 rows x 3 chips)
            let mut c0: tagRECT = tagRECT {
                left: card.left + gui_dpi(12),
                top: card.top + gui_dpi(10),
                right: card.left + gui_dpi(178),
                bottom: card.top + gui_dpi(36),
            };
            let mut c1: tagRECT = tagRECT {
                left: card.left + gui_dpi(187),
                top: card.top + gui_dpi(10),
                right: card.left + gui_dpi(353),
                bottom: card.top + gui_dpi(36),
            };
            let mut c2: tagRECT = tagRECT {
                left: card.left + gui_dpi(362),
                top: card.top + gui_dpi(10),
                right: card.left + gui_dpi(528),
                bottom: card.top + gui_dpi(36),
            };
            draw_status_chip(
                hdc,
                &raw mut c0,
                wide!("Win11 Top-Level"),
                (*sh).modern_menu,
            );
            draw_status_chip(hdc, &raw mut c1, wide!("Classic Menu"), (*sh).classic_menu);
            draw_status_chip(hdc, &raw mut c2, wide!(".kram / .krm"), (*sh).krm_assoc);
            let mut c3: tagRECT = tagRECT {
                left: card.left + gui_dpi(12),
                top: card.top + gui_dpi(42),
                right: card.left + gui_dpi(178),
                bottom: card.top + gui_dpi(68),
            };
            let mut c4: tagRECT = tagRECT {
                left: card.left + gui_dpi(187),
                top: card.top + gui_dpi(42),
                right: card.left + gui_dpi(353),
                bottom: card.top + gui_dpi(68),
            };
            let mut c5: tagRECT = tagRECT {
                left: card.left + gui_dpi(362),
                top: card.top + gui_dpi(42),
                right: card.left + gui_dpi(528),
                bottom: card.top + gui_dpi(68),
            };
            draw_status_chip(hdc, &raw mut c3, wide!(".zip Default"), (*sh).zip_assoc);
            draw_status_chip(hdc, &raw mut c4, wide!(".rar Default"), (*sh).rar_assoc);
            draw_status_chip(hdc, &raw mut c5, wide!(".arj Default"), (*sh).arj_assoc);
            let div_pen: *mut HPEN__ = CreatePen(0, 1, g_theme.border);
            let op: *mut c_void = SelectObject(hdc, div_pen.cast::<c_void>());
            MoveToEx(
                hdc,
                card.left + gui_dpi(12),
                card.top + gui_dpi(76),
                ptr::null_mut::<tagPOINT>(),
            );
            LineTo(hdc, card.right - gui_dpi(12), card.top + gui_dpi(76));
            SelectObject(hdc, op);
            DeleteObject(div_pen.cast::<c_void>());
            SelectObject(hdc, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_secondary);
            let mut cr: tagRECT = tagRECT {
                left: card.left + gui_dpi(12),
                top: card.top + gui_dpi(84),
                right: card.right - gui_dpi(12),
                bottom: card.bottom - gui_dpi(6),
            };
            let mut desc: [u16; 512] = [0; 512];
            let _ = swprintf!(&raw mut desc as *mut u16, 512usize, wide!("• Right-click files or folders -> KRAM > Add to archive..., %s, .zip, .rar, .arj\n• Registers .kram, .krm, .zip, .rar, and .arj per-user (no Admin elevation needed).\n• Windows protects existing .zip/.rar defaults: click \"Default Apps...\" to confirm KRAM.\n• Click \"Remove Menus\" below to cleanly unregister Explorer right-click entries."), gui_kram_ext_w());
            DrawTextW(hdc, desc.as_mut_ptr(), -1, &raw mut cr, (16 | 2048) as u32);
            if (*st).status_msg[0] != 0 {
                let mut sm: tagRECT = tagRECT {
                    left: gui_dpi(20),
                    top: gui_dpi(598),
                    right: gui_dpi(560),
                    bottom: gui_dpi(640),
                };
                let mut sc: u32 = g_theme.info;
                if (*st).status_kind == SET_STATUS_OK {
                    sc = g_theme.success;
                } else if (*st).status_kind == SET_STATUS_WARN {
                    sc = g_theme.warning;
                } else if (*st).status_kind == SET_STATUS_ERR {
                    sc = g_theme.danger;
                }
                SelectObject(hdc, g_theme.font_ui_small.cast::<c_void>());
                SetTextColor(hdc, sc);
                DrawTextW(
                    hdc,
                    &raw mut (*st).status_msg as *mut u16,
                    -1,
                    &raw mut sm,
                    (16 | 2048) as u32,
                );
            }
            SelectObject(hdc, of);
            EndPaint(hwnd, &raw mut ps);
            return 0isize;
        }
        WM_DRAWITEM => {
            let dis: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
            let id: i32 = (*dis).CtlID as i32;
            if id == ID_SET_TH_SYS {
                draw_seg_button_icon(
                    dis,
                    g_theme_mode == GUI_THEME_SYSTEM,
                    g_theme.accent,
                    VICON_THEME,
                );
            } else if id == ID_SET_TH_LIGHT {
                draw_seg_button_icon(
                    dis,
                    g_theme_mode == GUI_THEME_LIGHT,
                    g_theme.warning,
                    VICON_THEME_LIGHT,
                );
            } else if id == ID_SET_TH_DARK {
                draw_seg_button_icon(
                    dis,
                    g_theme_mode == GUI_THEME_DARK,
                    g_theme.badge_krm,
                    VICON_THEME_DARK,
                );
            } else if id == ID_SET_EXT_KRAM {
                draw_seg_button_icon(
                    dis,
                    g_default_ext == GUI_EXT_KRAM,
                    g_theme.badge_krm,
                    VICON_ARCHIVE,
                );
            } else if id == ID_SET_EXT_KRM {
                draw_seg_button_icon(
                    dis,
                    g_default_ext == GUI_EXT_KRM,
                    g_theme.badge_krm,
                    VICON_ARCHIVE,
                );
            } else if id == ID_SET_UPD_ON {
                draw_seg_button_icon(
                    dis,
                    auto_update_enabled(),
                    g_theme.success,
                    VICON_CHECK_CIRCLE,
                );
            } else if id == ID_SET_UPD_OFF {
                draw_seg_button(dis, !auto_update_enabled(), g_theme.text_muted);
            } else if id == ID_SET_UPD_CHECK {
                gui_draw_button(dis, false, false);
            } else if id == ID_SET_COMP_OFF {
                draw_seg_button(dis, !g_show_extract_complete, g_theme.text_muted);
            } else if id == ID_SET_COMP_ON {
                draw_seg_button_icon(
                    dis,
                    g_show_extract_complete,
                    g_theme.success,
                    VICON_CHECK_CIRCLE,
                );
            } else if id == ID_SET_KEEP_ASSOC {
                let hdc: *mut HDC__ = (*dis).hDC;
                let mut rc: tagRECT = (*dis).rcItem;
                FillRect(hdc, &raw mut rc, g_theme.br_window);
                let bsz: i32 = gui_dpi(18);
                let by: i32 = (rc.top + rc.bottom - bsz) / 2;
                let mut r#box: tagRECT = tagRECT {
                    left: rc.left,
                    top: by,
                    right: rc.left + bsz,
                    bottom: by + bsz,
                };
                gui_fill_round_rect(
                    hdc,
                    &raw mut r#box,
                    gui_dpi(5),
                    if (*st).keep_krm_assoc {
                        g_theme.accent
                    } else {
                        g_theme.bg_input
                    },
                    if (*st).keep_krm_assoc {
                        g_theme.accent
                    } else {
                        g_theme.border_strong
                    },
                );
                if (*st).keep_krm_assoc {
                    gui_draw_vector_icon(
                        hdc,
                        (r#box.left + r#box.right) / 2,
                        (r#box.top + r#box.bottom) / 2,
                        gui_dpi(13),
                        VICON_CHECK,
                        (255 | 255 << 8) as u32 | 255u32 << 16,
                    );
                }
                let mut tr: tagRECT = tagRECT {
                    left: r#box.right + gui_dpi(10),
                    top: rc.top,
                    right: rc.right,
                    bottom: rc.bottom,
                };
                SetBkMode(hdc, 1);
                SetTextColor(hdc, g_theme.text_primary);
                let of: *mut c_void = SelectObject(hdc, g_theme.font_ui.cast::<c_void>());
                DrawTextW(
                    hdc,
                    wide!("Keep archive file associations when removing context menus"),
                    -1,
                    &raw mut tr,
                    (4 | 32 | 2048) as u32,
                );
                SelectObject(hdc, of);
            } else if id == ID_SET_REG {
                gui_draw_button(dis, true, false);
            } else if id == ID_SET_UNREG {
                gui_draw_danger_button(dis, false);
            } else {
                gui_draw_button(dis, false, false);
            }
            return 1isize;
        }
        WM_KRAM_SET_UPD_MSG => {
            let ev: *mut SettingsUpdEv = lp as *mut SettingsUpdEv;
            if ev.is_null() {
                return 0isize;
            }
            if st.is_null() || (*st).done {
                (*ev).installer.discard();
                free(ev.cast::<c_void>());
                return 0isize;
            }
            wcsncpy(
                &raw mut (*st).status_msg as *mut u16,
                &raw mut (*ev).msg as *mut u16,
                319usize,
            );
            (*st).status_msg[319] = 0u16;
            (*st).status_kind = (*ev).status_kind;
            if (*ev).finished {
                (*st).upd_busy = false;
            }
            if (*ev).finished
                && (*ev).status_kind == SET_STATUS_INFO
                && (*ev).installer.is_empty()
                && (*ev).version[0] != 0
            {
                gui_main_notify_update_ready(
                    (*st).owner,
                    (*ev).version,
                    PendingInstaller::EMPTY,
                    false,
                );
            }
            if !(*ev).installer.is_empty() {
                let installer = (*ev).installer;
                let mut ver_copy = (*ev).version;
                free(ev.cast::<c_void>());
                settings_sync_shell_ui(hwnd, st);
                if gui_show_update_prompt_dialog(hwnd, ver_copy.as_mut_ptr()) {
                    let mut lerr: [i8; 256] = [0; 256];
                    if gui_updater_launch_installer(
                        &installer,
                        lerr.as_mut_ptr(),
                        size_of::<[i8; 256]>(),
                    ) {
                        (*st).done = true;
                        gui_main_begin_update_exit((*st).owner);
                        return 0isize;
                    } else {
                        installer.discard();
                        gui_a2w(
                            if lerr[0] != 0 {
                                lerr.as_mut_ptr()
                            } else {
                                cstr!("Failed to launch downloaded update installer.")
                            },
                            &raw mut (*st).status_msg as *mut u16,
                            320,
                        );
                        (*st).status_kind = SET_STATUS_ERR;
                    }
                } else {
                    gui_main_notify_update_ready((*st).owner, ver_copy, installer, false);
                    let _ = swprintf!(&raw mut (*st).status_msg as *mut u16, 320usize, wide!("KRAM v%s is ready. Click 'Install Now' on the main screen whenever ready."), if ver_copy[0] as i32 != 0 { &raw mut ver_copy as *mut u16 } else { wide!("latest") });
                    (*st).status_kind = SET_STATUS_INFO;
                }
                settings_sync_shell_ui(hwnd, st);
                return 0isize;
            }
            free(ev.cast::<c_void>());
            settings_sync_shell_ui(hwnd, st);
            return 0isize;
        }
        WM_KRAM_SET_SHELL_MSG => {
            let ev: *mut SettingsShellEv = lp as *mut SettingsShellEv;
            if ev.is_null() {
                return 0isize;
            }
            if st.is_null() || (*st).done {
                free(ev.cast::<c_void>());
                return 0isize;
            }
            (*st).shell_busy = false;
            wcsncpy(
                &raw mut (*st).status_msg as *mut u16,
                &raw mut (*ev).msg as *mut u16,
                319usize,
            );
            (*st).status_msg[319] = 0u16;
            (*st).status_kind = (*ev).status_kind;
            free(ev.cast::<c_void>());
            settings_sync_shell_ui(hwnd, st);
            return 0isize;
        }
        WM_COMMAND => {
            let id: i32 = (wp & 65535usize) as u16 as i32;
            if id == ID_SET_TH_SYS || id == ID_SET_TH_LIGHT || id == ID_SET_TH_DARK {
                let nm: i32 = if id == ID_SET_TH_LIGHT {
                    GUI_THEME_LIGHT
                } else {
                    if id == ID_SET_TH_DARK {
                        GUI_THEME_DARK
                    } else {
                        GUI_THEME_SYSTEM
                    }
                };
                gui_theme_save_pref(nm);
                gui_theme_apply_mode(nm, g_theme.dpi);
                gui_theme_apply_window(hwnd);
                if (*st).on_theme_changed.is_some() && !(*st).owner.is_null() {
                    ((*st).on_theme_changed).unwrap()((*st).owner);
                }
                let _ = swprintf!(
                    &raw mut (*st).status_msg as *mut u16,
                    320usize,
                    wide!("Theme switched to %s (%s)."),
                    gui_theme_mode_label(nm),
                    if g_theme.is_dark as i32 != 0 {
                        wide!("Dark")
                    } else {
                        wide!("Light")
                    }
                );
                (*st).status_kind = SET_STATUS_INFO;
                RedrawWindow(
                    hwnd,
                    ptr::null_mut::<tagRECT>(),
                    ptr::null_mut::<HRGN__>(),
                    (1 | 128 | 4) as u32,
                );
            } else if id == ID_SET_EXT_KRAM || id == ID_SET_EXT_KRM {
                let ne: i32 = if id == ID_SET_EXT_KRM {
                    GUI_EXT_KRM
                } else {
                    GUI_EXT_KRAM
                };
                gui_pref_save_default_ext(ne);
                gui_shell_refresh_classic_menus();
                let _ = swprintf!(
                    &raw mut (*st).status_msg as *mut u16,
                    320usize,
                    wide!("Default KRAM archive extension set to %s."),
                    gui_kram_ext_w()
                );
                (*st).status_kind = SET_STATUS_OK;
                settings_sync_shell_ui(hwnd, st);
            } else if id == ID_SET_UPD_ON || id == ID_SET_UPD_OFF {
                let on: bool = id == ID_SET_UPD_ON;
                gui_pref_save_auto_update(on);
                if on {
                    gui_pref_save_next_update_check(0); // the next start looks again
                } else {
                    gui_forget_automatic_updates();
                }
                wcscpy(
                    &raw mut (*st).status_msg as *mut u16,
                    if on {
                        wide!("KRAM will check for updates, verify downloads and ask before installing.")
                    } else {
                        wide!("Use 'Check for Updates' to check manually.")
                    },
                );
                (*st).status_kind = SET_STATUS_INFO;
                settings_sync_shell_ui(hwnd, st);
            } else if id == ID_SET_COMP_OFF || id == ID_SET_COMP_ON {
                let on: bool = id == ID_SET_COMP_ON;
                gui_pref_save_show_extract_complete(on);
                wcscpy(
                    &raw mut (*st).status_msg as *mut u16,
                    if on {
                        wide!("Completion window enabled: right-click extractions will stay open when finished.")
                    } else {
                        wide!("Completion window disabled: right-click extractions close automatically when finished.")
                    },
                );
                (*st).status_kind = SET_STATUS_INFO;
                settings_sync_shell_ui(hwnd, st);
            } else if id == ID_SET_UPD_CHECK {
                if !(*st).upd_busy {
                    let job: *mut SettingsUpdJob =
                        calloc(1usize, size_of::<SettingsUpdJob>()).cast::<SettingsUpdJob>();
                    if !job.is_null() {
                        gui_cancel_startup_update();
                        (*job).dlg = hwnd;
                        (*st).upd_busy = true;
                        wcscpy(
                            &raw mut (*st).status_msg as *mut u16,
                            wide!("Checking github.com/bommerts/KRAM-Archiver for updates..."),
                        );
                        (*st).status_kind = SET_STATUS_INFO;
                        settings_sync_shell_ui(hwnd, st);
                        let ht: *mut c_void = CreateThread(
                            ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
                            0usize,
                            Some(settings_upd_worker),
                            job.cast::<c_void>(),
                            0u32,
                            ptr::null_mut::<u32>(),
                        );
                        if !ht.is_null() {
                            CloseHandle(ht);
                        } else {
                            free(job.cast::<c_void>());
                            (*st).upd_busy = false;
                            settings_sync_shell_ui(hwnd, st);
                        }
                    }
                }
            } else if id == ID_SET_KEEP_ASSOC {
                (*st).keep_krm_assoc = !(*st).keep_krm_assoc;
                settings_sync_shell_ui(hwnd, st);
            } else if id == ID_SET_REG {
                if !(*st).shell_busy {
                    let job: *mut SettingsShellJob =
                        calloc(1usize, size_of::<SettingsShellJob>()).cast::<SettingsShellJob>();
                    if !job.is_null() {
                        (*job).dlg = hwnd;
                        (*job).is_register = true;
                        (*st).shell_busy = true;
                        (*st).shell_busy_is_reg = true;
                        wcscpy(
                            &raw mut (*st).status_msg as *mut u16,
                            wide!("Installing Windows Explorer context menus..."),
                        );
                        (*st).status_kind = SET_STATUS_INFO;
                        settings_sync_shell_ui(hwnd, st);
                        let ht: *mut c_void = CreateThread(
                            ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
                            0usize,
                            Some(settings_shell_worker),
                            job.cast::<c_void>(),
                            0u32,
                            ptr::null_mut::<u32>(),
                        );
                        if !ht.is_null() {
                            CloseHandle(ht);
                        } else {
                            free(job.cast::<c_void>());
                            (*st).shell_busy = false;
                            settings_sync_shell_ui(hwnd, st);
                        }
                    }
                }
            } else if id == ID_SET_DEF_APPS {
                if gui_shell_open_default_apps(hwnd) {
                    wcscpy(&raw mut (*st).status_msg as *mut u16, wide!("Opened Windows Default Apps for KRAM. Select KRAM as default for .zip, .rar, and .arj."));
                    (*st).status_kind = SET_STATUS_INFO;
                } else {
                    wcscpy(
                        &raw mut (*st).status_msg as *mut u16,
                        wide!("Could not open Windows Default Apps settings."),
                    );
                    (*st).status_kind = SET_STATUS_WARN;
                }
                settings_sync_shell_ui(hwnd, st);
            } else if id == ID_SET_UNREG {
                if !(*st).shell_busy {
                    let job: *mut SettingsShellJob =
                        calloc(1usize, size_of::<SettingsShellJob>()).cast::<SettingsShellJob>();
                    if !job.is_null() {
                        (*job).dlg = hwnd;
                        (*job).is_register = false;
                        (*job).remove_assoc = !(*st).keep_krm_assoc;
                        (*job).had_menus =
                            (*st).shell_status.modern_menu || (*st).shell_status.classic_menu;
                        (*st).shell_busy = true;
                        (*st).shell_busy_is_reg = false;
                        wcscpy(
                            &raw mut (*st).status_msg as *mut u16,
                            wide!("Removing Windows Explorer context menus..."),
                        );
                        (*st).status_kind = SET_STATUS_INFO;
                        settings_sync_shell_ui(hwnd, st);
                        let ht: *mut c_void = CreateThread(
                            ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
                            0usize,
                            Some(settings_shell_worker),
                            job.cast::<c_void>(),
                            0u32,
                            ptr::null_mut::<u32>(),
                        );
                        if !ht.is_null() {
                            CloseHandle(ht);
                        } else {
                            free(job.cast::<c_void>());
                            (*st).shell_busy = false;
                            settings_sync_shell_ui(hwnd, st);
                        }
                    }
                }
            } else if id == ID_SET_CLOSE {
                (*st).done = true;
            }
            return 0isize;
        }
        WM_QUERYENDSESSION => {
            return 1isize;
        }
        WM_ENDSESSION => {
            if wp != 0 && !st.is_null() {
                (*st).done = true;
            }
            return 0isize;
        }
        WM_CLOSE => {
            (*st).done = true;
            return 0isize;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub(crate) unsafe fn gui_show_settings_dialog(
    owner: *mut HWND__,
    on_theme_changed: Option<unsafe extern "C" fn(*mut HWND__)>,
) {
    static mut reg: bool = false;
    if !reg {
        let mut wc: tagWNDCLASSW = unsafe { core::mem::zeroed() };
        wc.lpfnWndProc = Some(settings_dlg_proc);
        wc.hInstance = g_hinst;
        wc.hCursor = LoadCursorW(ptr::null_mut::<HINSTANCE__>(), 32512usize as *mut u16);
        wc.lpszClassName = wide!("KramSettingsDlg");
        RegisterClassW(&raw mut wc);
        reg = true;
    }
    let mut st: SettingsDlgState = unsafe { core::mem::zeroed() };
    memset(&raw mut st as *mut c_void, 0, size_of::<SettingsDlgState>());
    st.owner = owner;
    st.on_theme_changed = on_theme_changed;
    st.keep_krm_assoc = true;
    let mut wr: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: gui_dpi(580),
        bottom: gui_dpi(648),
    };
    let style: u32 = (12582912 | 524288 | 33554432) as u32;
    AdjustWindowRectEx(&raw mut wr, style, 0, 0u32);
    let hwnd: *mut HWND__ = CreateWindowExW(
        1u32,
        wide!("KramSettingsDlg"),
        wide!("KRAM - Settings"),
        style,
        -2147483648,
        -2147483648,
        wr.right - wr.left,
        wr.bottom - wr.top,
        owner,
        ptr::null_mut::<HMENU__>(),
        g_hinst,
        &raw mut st as *mut c_void,
    );
    center_window(hwnd, owner);
    run_modal_loop(hwnd, owner, &raw mut st.done);
}
const ID_ABT_CLOSE: i32 = 1701;

unsafe extern "C" fn abt_dlg_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let mut st: *mut AbtState = GetWindowLongPtrW(hwnd, -21) as *mut AbtState;
    match msg {
        WM_CREATE => {
            st = (*(lp as *mut tagCREATESTRUCTW)).lpCreateParams as *mut AbtState;
            SetWindowLongPtrW(hwnd, -21, st as isize);
            gui_theme_apply_window(hwnd);
            SendMessageW(hwnd, 128u32, 1usize, g_hicon_big as isize);
            SendMessageW(hwnd, 128u32, 0usize, g_hicon_small as isize);
            make_btn(hwnd, ID_ABT_CLOSE, wide!("OK"), 340, 210, 90, 32);
            return 0isize;
        }
        WM_ERASEBKGND => {
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            FillRect(wp as *mut HDC__, &raw mut rc, g_theme.br_window);
            return 1isize;
        }
        WM_PAINT => {
            let mut ps: tagPAINTSTRUCT = unsafe { core::mem::zeroed() };
            let hdc: *mut HDC__ = BeginPaint(hwnd, &raw mut ps);
            SetBkMode(hdc, 1);
            let h_abt: *mut HICON__ = if !g_hicon_about.is_null() {
                g_hicon_about
            } else {
                g_hicon_big
            };
            if !h_abt.is_null() {
                DrawIconEx(
                    hdc,
                    gui_dpi(20),
                    gui_dpi(18),
                    h_abt,
                    gui_dpi(56),
                    gui_dpi(56),
                    0u32,
                    ptr::null_mut::<HBRUSH__>(),
                    3u32,
                );
            }
            let of: *mut c_void = SelectObject(hdc, g_theme.font_ui_title.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_primary);
            let mut r1: tagRECT = tagRECT {
                left: gui_dpi(88),
                top: gui_dpi(22),
                right: gui_dpi(430),
                bottom: gui_dpi(48),
            };
            let mut wver: [u16; 32] = [0; 32];
            let mut whead: [u16; 96] = [0; 96];
            gui_a2w(VERSION, wver.as_mut_ptr(), 32);
            let _ = swprintf!(
                &raw mut whead as *mut u16,
                96usize,
                wide!("KRAM v%s - Multi-Format Archiver"),
                &raw mut wver as *mut u16
            );
            DrawTextW(hdc, whead.as_mut_ptr(), -1, &raw mut r1, 32_u32);
            SelectObject(hdc, g_theme.font_ui.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_secondary);
            let mut r2: tagRECT = tagRECT {
                left: gui_dpi(88),
                top: gui_dpi(50),
                right: gui_dpi(430),
                bottom: gui_dpi(70),
            };
            DrawTextW(
                hdc,
                wide!("Zero Runtime Dependencies • Bit-Exact Lossless"),
                -1,
                &raw mut r2,
                32_u32,
            );
            let mut card: tagRECT = tagRECT {
                left: gui_dpi(20),
                top: gui_dpi(88),
                right: gui_dpi(430),
                bottom: gui_dpi(200),
            };
            gui_fill_round_rect(
                hdc,
                &raw mut card,
                gui_dpi(8),
                g_theme.bg_elevated,
                g_theme.border,
            );
            SelectObject(hdc, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_primary);
            let mut body: [u16; 512] = [0; 512];
            let _ = swprintf!(&raw mut body as *mut u16, 512usize, wide!("Native Formats:  KRAM (.kram/.krm), ZIP/ZIP64, RAR5/RAR4, ARJ\nCore Engine:     Semantic Transforms + FastCDC/BLAKE3 + Zstd + LZMA2 + rANS\nNeural GPU:      %s\nPreferences:     Default: %s   •   Auto-Update: %s   •   Theme: %s"), if kram_neural_available() as i32 != 0 { wide!("CUDA Driver Detected (Qwen2.5 FP8/BF16 Ready)") } else { wide!("CPU Mode (CUDA Runtime Optional)") }, gui_kram_ext_w(), if auto_update_enabled() { wide!("On") } else { wide!("Off") }, gui_theme_mode_label(g_theme_mode));
            let mut cr: tagRECT = tagRECT {
                left: card.left + gui_dpi(12),
                top: card.top + gui_dpi(12),
                right: card.right - gui_dpi(12),
                bottom: card.bottom - gui_dpi(12),
            };
            DrawTextW(hdc, body.as_mut_ptr(), -1, &raw mut cr, 16_u32);
            SelectObject(hdc, of);
            EndPaint(hwnd, &raw mut ps);
            return 0isize;
        }
        WM_DRAWITEM => {
            gui_draw_button(lp as *mut tagDRAWITEMSTRUCT, true, false);
            return 1isize;
        }
        WM_COMMAND => {
            if (wp & 65535usize) as u16 as i32 == ID_ABT_CLOSE {
                (*st).done = true;
            }
            return 0isize;
        }
        WM_QUERYENDSESSION => {
            return 1isize;
        }
        WM_ENDSESSION => {
            if wp != 0 && !st.is_null() {
                (*st).done = true;
            }
            return 0isize;
        }
        WM_CLOSE => {
            (*st).done = true;
            return 0isize;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub(crate) unsafe fn gui_show_about_dialog(owner: *mut HWND__) {
    static mut reg: bool = false;
    if !reg {
        let mut wc: tagWNDCLASSW = unsafe { core::mem::zeroed() };
        wc.lpfnWndProc = Some(abt_dlg_proc);
        wc.hInstance = g_hinst;
        wc.hCursor = LoadCursorW(ptr::null_mut::<HINSTANCE__>(), 32512usize as *mut u16);
        wc.lpszClassName = wide!("KramAboutDlg");
        RegisterClassW(&raw mut wc);
        reg = true;
    }
    let mut st: AbtState = unsafe { core::mem::zeroed() };
    let mut wr: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: gui_dpi(450),
        bottom: gui_dpi(256),
    };
    let style: u32 = (12582912 | 524288) as u32;
    AdjustWindowRectEx(&raw mut wr, style, 0, 0u32);
    let hwnd: *mut HWND__ = CreateWindowExW(
        1u32,
        wide!("KramAboutDlg"),
        wide!("About KRAM"),
        style,
        -2147483648,
        -2147483648,
        wr.right - wr.left,
        wr.bottom - wr.top,
        owner,
        ptr::null_mut::<HMENU__>(),
        g_hinst,
        &raw mut st as *mut c_void,
    );
    center_window(hwnd, owner);
    run_modal_loop(hwnd, owner, &raw mut st.done);
}
const ID_UPD_INSTALL: i32 = 1751;
const ID_UPD_LATER: i32 = 1752;

unsafe extern "C" fn upd_prompt_dlg_proc(
    hwnd: *mut HWND__,
    msg: u32,
    wp: usize,
    lp: isize,
) -> isize {
    let mut st: *mut UpdPromptState = GetWindowLongPtrW(hwnd, -21) as *mut UpdPromptState;
    match msg {
        WM_CREATE => {
            st = (*(lp as *mut tagCREATESTRUCTW)).lpCreateParams as *mut UpdPromptState;
            SetWindowLongPtrW(hwnd, -21, st as isize);
            gui_theme_apply_window(hwnd);
            SendMessageW(hwnd, 128u32, 1usize, g_hicon_big as isize);
            SendMessageW(hwnd, 128u32, 0usize, g_hicon_small as isize);
            let h_later: *mut HWND__ =
                make_btn(hwnd, ID_UPD_LATER, wide!("Later"), 242, 146, 92, 34);
            let h_inst: *mut HWND__ = make_btn(
                hwnd,
                ID_UPD_INSTALL,
                wide!("Install Now"),
                342,
                146,
                114,
                34,
            );
            {
                let _ = h_later;
            };
            SetFocus(h_inst);
            return 0isize;
        }
        WM_ERASEBKGND => {
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            FillRect(wp as *mut HDC__, &raw mut rc, g_theme.br_window);
            return 1isize;
        }
        WM_PAINT => {
            let mut ps: tagPAINTSTRUCT = unsafe { core::mem::zeroed() };
            let hdc: *mut HDC__ = BeginPaint(hwnd, &raw mut ps);
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            let foot_y: i32 = gui_dpi(134);
            let mut foot: tagRECT = tagRECT {
                left: 0,
                top: foot_y,
                right: rc.right,
                bottom: rc.bottom,
            };
            FillRect(hdc, &raw mut foot, g_theme.br_surface);
            let pen: *mut HPEN__ = CreatePen(0, 1, g_theme.border);
            let op: *mut c_void = SelectObject(hdc, pen.cast::<c_void>());
            MoveToEx(hdc, 0, foot_y, ptr::null_mut::<tagPOINT>());
            LineTo(hdc, rc.right, foot_y);
            SelectObject(hdc, op);
            DeleteObject(pen.cast::<c_void>());
            SetBkMode(hdc, 1);
            gui_draw_vector_icon(
                hdc,
                gui_dpi(34),
                gui_dpi(34),
                gui_dpi(28),
                VICON_KRAM_MARK,
                g_theme.accent,
            );
            let of: *mut c_void = SelectObject(hdc, g_theme.font_ui_title.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_primary);
            let mut hr: tagRECT = tagRECT {
                left: gui_dpi(60),
                top: gui_dpi(18),
                right: gui_dpi(310),
                bottom: gui_dpi(46),
            };
            DrawTextW(
                hdc,
                wide!("Update Available"),
                -1,
                &raw mut hr,
                (4 | 32 | 2048) as u32,
            );
            let mut wcur: [u16; 32] = [0; 32];
            let mut pill_txt: [u16; 80] = [0; 80];
            gui_a2w(VERSION, wcur.as_mut_ptr(), 32);
            let nv: *mut u16 = if (*st).new_version[0] != 0 {
                &raw mut (*st).new_version as *mut u16
            } else {
                wide!("new")
            };
            let _ = swprintf!(
                &raw mut pill_txt as *mut u16,
                80usize,
                wide!("v%s -> v%s"),
                &raw mut wcur as *mut u16,
                nv
            );
            let mut pr: tagRECT = tagRECT {
                left: gui_dpi(318),
                top: gui_dpi(21),
                right: rc.right - gui_dpi(20),
                bottom: gui_dpi(43),
            };
            gui_draw_pill(
                hdc,
                &raw mut pr,
                pill_txt.as_mut_ptr(),
                g_theme.success,
                (255 | 255 << 8) as u32 | 255u32 << 16,
            );
            SelectObject(hdc, g_theme.font_ui.cast::<c_void>());
            SetTextColor(hdc, g_theme.text_primary);
            let mut body: [u16; 384] = [0; 384];
            let _ = swprintf!(&raw mut body as *mut u16, 384usize, wide!("KRAM v%s has been downloaded and is ready to install.\n\nInstall now? KRAM will update automatically and restart."), nv);
            let mut br: tagRECT = tagRECT {
                left: gui_dpi(60),
                top: gui_dpi(56),
                right: rc.right - gui_dpi(22),
                bottom: foot_y - gui_dpi(10),
            };
            DrawTextW(hdc, body.as_mut_ptr(), -1, &raw mut br, (16 | 2048) as u32);
            SelectObject(hdc, of);
            EndPaint(hwnd, &raw mut ps);
            return 0isize;
        }
        WM_DRAWITEM => {
            let dis: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
            let hdc: *mut HDC__ = (*dis).hDC;
            let mut rc: tagRECT = (*dis).rcItem;
            let is_primary: bool = (*dis).CtlID == ID_UPD_INSTALL as u32;
            let pressed: bool = (*dis).itemState & 1u32 != 0u32;
            let bg: u32 = if is_primary {
                g_theme.accent
            } else {
                if pressed {
                    g_theme.bg_selected
                } else {
                    g_theme.bg_elevated
                }
            };
            let fg: u32 = if is_primary {
                g_theme.accent_text
            } else {
                g_theme.text_primary
            };
            let brd: u32 = if is_primary {
                bg
            } else {
                if (*dis).itemState & 16u32 != 0 {
                    g_theme.accent
                } else {
                    g_theme.border_strong
                }
            };
            FillRect(hdc, &raw mut rc, g_theme.br_surface);
            gui_fill_round_rect(hdc, &raw mut rc, gui_dpi(6), bg, brd);
            let mut txt: [u16; 64] = [0; 64];
            GetWindowTextW((*dis).hwndItem, txt.as_mut_ptr(), 64);
            SetBkMode(hdc, 1);
            SetTextColor(hdc, fg);
            let of: *mut c_void = SelectObject(
                hdc,
                (if is_primary {
                    g_theme.font_ui_bold
                } else {
                    g_theme.font_ui
                })
                .cast::<c_void>(),
            );
            DrawTextW(hdc, txt.as_mut_ptr(), -1, &raw mut rc, (1 | 4 | 32) as u32);
            SelectObject(hdc, of);
            return 1isize;
        }
        WM_COMMAND => {
            let id: i32 = (wp & 65535usize) as u16 as i32;
            if id == ID_UPD_INSTALL || id == 1 {
                (*st).install_now = true;
                (*st).done = true;
            } else if id == ID_UPD_LATER || id == 2 {
                (*st).install_now = false;
                (*st).done = true;
            }
            return 0isize;
        }
        WM_QUERYENDSESSION => {
            return 1isize;
        }
        WM_ENDSESSION => {
            if wp != 0 && !st.is_null() {
                (*st).install_now = false;
                (*st).done = true;
            }
            return 0isize;
        }
        WM_CLOSE => {
            (*st).install_now = false;
            (*st).done = true;
            return 0isize;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub(crate) unsafe fn gui_show_update_prompt_dialog(
    owner: *mut HWND__,
    new_version: *mut u16,
) -> bool {
    static mut reg: bool = false;
    if !reg {
        let mut wc: tagWNDCLASSW = unsafe { core::mem::zeroed() };
        wc.lpfnWndProc = Some(upd_prompt_dlg_proc);
        wc.hInstance = g_hinst;
        wc.hCursor = LoadCursorW(ptr::null_mut::<HINSTANCE__>(), 32512usize as *mut u16);
        wc.lpszClassName = wide!("KramUpdatePromptDlg");
        RegisterClassW(&raw mut wc);
        reg = true;
    }
    let mut st: UpdPromptState = unsafe { core::mem::zeroed() };
    memset(&raw mut st as *mut c_void, 0, size_of::<UpdPromptState>());
    if !new_version.is_null() {
        wcsncpy(&raw mut st.new_version as *mut u16, new_version, 63usize);
    }
    let mut wr: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: gui_dpi(476),
        bottom: gui_dpi(194),
    };
    let style: u32 = (12582912 | 524288) as u32;
    AdjustWindowRectEx(&raw mut wr, style, 0, 0u32);
    let hwnd: *mut HWND__ = CreateWindowExW(
        1u32,
        wide!("KramUpdatePromptDlg"),
        wide!("Update Available"),
        style,
        -2147483648,
        -2147483648,
        wr.right - wr.left,
        wr.bottom - wr.top,
        owner,
        ptr::null_mut::<HMENU__>(),
        g_hinst,
        &raw mut st as *mut c_void,
    );
    center_window(hwnd, owner);
    if !owner.is_null() {
        EnableWindow(owner, 0);
    }
    ShowWindow(hwnd, 5);
    UpdateWindow(hwnd);
    let mut msg: tagMSG = unsafe { core::mem::zeroed() };
    'cycle1: while next_message(&mut msg, &raw const st.done) {
        if msg.message == 256u32 {
            if msg.wParam == 27usize {
                SendMessageW(hwnd, 16u32, 0usize, 0isize);
                continue 'cycle1;
            }
            if msg.wParam == 13usize {
                let hf: *mut HWND__ = GetFocus();
                let mut cid: i32 = if !hf.is_null() {
                    GetDlgCtrlID(hf)
                } else {
                    ID_UPD_INSTALL
                };
                if cid != ID_UPD_INSTALL && cid != ID_UPD_LATER {
                    cid = ID_UPD_INSTALL;
                }
                SendMessageW(hwnd, 273u32, cid as usize, 0isize);
                continue 'cycle1;
            }
        }
        if IsDialogMessageW(hwnd, &raw mut msg) == 0 {
            TranslateMessage(&raw mut msg);
            DispatchMessageW(&raw mut msg);
        }
    }
    if !owner.is_null() {
        EnableWindow(owner, 1);
        SetForegroundWindow(owner);
    }
    if IsWindow(hwnd) != 0 {
        DestroyWindow(hwnd);
    }
    st.install_now
}
const ID_MB_PRIMARY: i32 = 1801;
const ID_MB_SECONDARY: i32 = 1802;

unsafe extern "C" fn msgbox_dlg_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let mut st: *mut MsgboxState = GetWindowLongPtrW(hwnd, -21) as *mut MsgboxState;
    match msg {
        WM_CREATE => {
            st = (*(lp as *mut tagCREATESTRUCTW)).lpCreateParams as *mut MsgboxState;
            SetWindowLongPtrW(hwnd, -21, st as isize);
            gui_theme_apply_window(hwnd);
            SendMessageW(hwnd, 128u32, 1usize, g_hicon_big as isize);
            SendMessageW(hwnd, 128u32, 0usize, g_hicon_small as isize);
            let mut cr: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut cr);
            let bw: i32 = gui_dpi(88);
            let bh: i32 = gui_dpi(32);
            let pad: i32 = gui_dpi(18);
            let btn_type: u32 = (*st).flags & 15u32;
            if btn_type == 4u32 || btn_type == 1u32 {
                let p_lbl: *mut u16 = if btn_type == 4u32 {
                    wide!("Yes")
                } else {
                    wide!("OK")
                };
                let s_lbl: *mut u16 = if btn_type == 4u32 {
                    wide!("No")
                } else {
                    wide!("Cancel")
                };
                let hs: *mut HWND__ = CreateWindowExW(
                    0u32,
                    wide!("BUTTON"),
                    s_lbl,
                    (1073741824 | 268435456 | 65536 | 11) as u32,
                    cr.right - pad - bw,
                    (*st).btn_y,
                    bw,
                    bh,
                    hwnd,
                    ID_MB_SECONDARY as isize as *mut HMENU__,
                    g_hinst,
                    ptr::null_mut::<c_void>(),
                );
                SendMessageW(hs, 48u32, g_theme.font_ui as usize, 1isize);
                let hp: *mut HWND__ = CreateWindowExW(
                    0u32,
                    wide!("BUTTON"),
                    p_lbl,
                    (1073741824 | 268435456 | 65536 | 11) as u32,
                    cr.right - pad - bw * 2 - gui_dpi(8),
                    (*st).btn_y,
                    bw,
                    bh,
                    hwnd,
                    ID_MB_PRIMARY as isize as *mut HMENU__,
                    g_hinst,
                    ptr::null_mut::<c_void>(),
                );
                SendMessageW(hp, 48u32, g_theme.font_ui_bold as usize, 1isize);
                SetFocus(hp);
            } else {
                let hp: *mut HWND__ = CreateWindowExW(
                    0u32,
                    wide!("BUTTON"),
                    wide!("OK"),
                    (1073741824 | 268435456 | 65536 | 11) as u32,
                    cr.right - pad - bw,
                    (*st).btn_y,
                    bw,
                    bh,
                    hwnd,
                    ID_MB_PRIMARY as isize as *mut HMENU__,
                    g_hinst,
                    ptr::null_mut::<c_void>(),
                );
                SendMessageW(hp, 48u32, g_theme.font_ui_bold as usize, 1isize);
                SetFocus(hp);
            }
            return 0isize;
        }
        WM_ERASEBKGND => {
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            FillRect(wp as *mut HDC__, &raw mut rc, g_theme.br_window);
            return 1isize;
        }
        WM_PAINT => {
            let mut ps: tagPAINTSTRUCT = unsafe { core::mem::zeroed() };
            let hdc: *mut HDC__ = BeginPaint(hwnd, &raw mut ps);
            let mut rc: tagRECT = unsafe { core::mem::zeroed() };
            GetClientRect(hwnd, &raw mut rc);
            let div_y: i32 = (*st).btn_y - gui_dpi(12);
            let mut foot: tagRECT = tagRECT {
                left: 0,
                top: div_y,
                right: rc.right,
                bottom: rc.bottom,
            };
            FillRect(hdc, &raw mut foot, g_theme.br_surface);
            let pen: *mut HPEN__ = CreatePen(0, 1, g_theme.border);
            let op: *mut c_void = SelectObject(hdc, pen.cast::<c_void>());
            MoveToEx(hdc, 0, div_y, ptr::null_mut::<tagPOINT>());
            LineTo(hdc, rc.right, div_y);
            SelectObject(hdc, op);
            DeleteObject(pen.cast::<c_void>());
            let icon_type: u32 = (*st).flags & 240u32;
            let mut icon_id: i32 = VICON_INFO;
            let mut icon_col: u32 = g_theme.accent;
            if icon_type == 16u32 {
                icon_id = VICON_ERROR_CIRCLE;
                icon_col = g_theme.danger;
            } else if icon_type == 48u32 {
                icon_id = VICON_INFO;
                icon_col = g_theme.warning;
            } else if icon_type == 64u32 {
                icon_id = VICON_INFO;
                icon_col = g_theme.accent;
            }
            gui_draw_vector_icon(
                hdc,
                gui_dpi(34),
                gui_dpi(34),
                gui_dpi(28),
                icon_id,
                icon_col,
            );
            SetBkMode(hdc, 1);
            SetTextColor(hdc, g_theme.text_primary);
            let of: *mut c_void = SelectObject(hdc, g_theme.font_ui.cast::<c_void>());
            let mut tr: tagRECT = tagRECT {
                left: (*st).text_x,
                top: (*st).text_y,
                right: (*st).text_x + (*st).text_w,
                bottom: (*st).text_y + (*st).text_h + gui_dpi(6),
            };
            DrawTextW(
                hdc,
                if !(*st).text.is_null() {
                    (*st).text
                } else {
                    wide!("")
                },
                -1,
                &raw mut tr,
                (16 | 2048) as u32,
            );
            SelectObject(hdc, of);
            EndPaint(hwnd, &raw mut ps);
            return 0isize;
        }
        WM_DRAWITEM => {
            let dis: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
            let hdc: *mut HDC__ = (*dis).hDC;
            let mut rc: tagRECT = (*dis).rcItem;
            let is_primary: bool = (*dis).CtlID == ID_MB_PRIMARY as u32;
            let pressed: bool = (*dis).itemState & 1u32 != 0u32;
            let bg: u32 = if is_primary {
                g_theme.accent
            } else {
                if pressed {
                    g_theme.bg_selected
                } else {
                    g_theme.bg_elevated
                }
            };
            let fg: u32 = if is_primary {
                g_theme.accent_text
            } else {
                g_theme.text_primary
            };
            let brd: u32 = if is_primary {
                bg
            } else {
                if (*dis).itemState & 16u32 != 0 {
                    g_theme.accent
                } else {
                    g_theme.border_strong
                }
            };
            FillRect(hdc, &raw mut rc, g_theme.br_surface);
            gui_fill_round_rect(hdc, &raw mut rc, gui_dpi(6), bg, brd);
            let mut txt: [u16; 64] = [0; 64];
            GetWindowTextW((*dis).hwndItem, txt.as_mut_ptr(), 64);
            SetBkMode(hdc, 1);
            SetTextColor(hdc, fg);
            let of: *mut c_void = SelectObject(
                hdc,
                (if is_primary {
                    g_theme.font_ui_bold
                } else {
                    g_theme.font_ui
                })
                .cast::<c_void>(),
            );
            DrawTextW(hdc, txt.as_mut_ptr(), -1, &raw mut rc, (1 | 4 | 32) as u32);
            SelectObject(hdc, of);
            return 1isize;
        }
        WM_COMMAND => {
            let id: i32 = (wp & 65535usize) as u16 as i32;
            let btn_type: u32 = (*st).flags & 15u32;
            if id == ID_MB_PRIMARY || id == 1 {
                (*st).result = if btn_type == 4u32 { 6 } else { 1 };
                (*st).done = true;
            } else if id == ID_MB_SECONDARY || id == 2 {
                (*st).result = if btn_type == 4u32 { 7 } else { 2 };
                (*st).done = true;
            }
            return 0isize;
        }
        WM_QUERYENDSESSION => {
            return 1isize;
        }
        WM_ENDSESSION => {
            if wp != 0 && !st.is_null() {
                let btn_type: u32 = (*st).flags & 15u32;
                (*st).result = if btn_type == 4u32 {
                    7
                } else if btn_type == 1u32 {
                    2
                } else {
                    1
                };
                (*st).done = true;
            }
            return 0isize;
        }
        WM_CLOSE => {
            let btn_type: u32 = (*st).flags & 15u32;
            (*st).result = if btn_type == 4u32 {
                7
            } else {
                if btn_type == 1u32 {
                    2
                } else {
                    1
                }
            };
            (*st).done = true;
            return 0isize;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub(crate) unsafe fn gui_msgbox(
    owner: *mut HWND__,
    text: *mut u16,
    title: *mut u16,
    flags: u32,
) -> i32 {
    static mut reg: bool = false;
    if !reg {
        let mut wc: tagWNDCLASSW = unsafe { core::mem::zeroed() };
        wc.lpfnWndProc = Some(msgbox_dlg_proc);
        wc.hInstance = g_hinst;
        wc.hCursor = LoadCursorW(ptr::null_mut::<HINSTANCE__>(), 32512usize as *mut u16);
        wc.lpszClassName = wide!("KramMsgBoxDlg");
        RegisterClassW(&raw mut wc);
        reg = true;
    }
    let mut st: MsgboxState = unsafe { core::mem::zeroed() };
    memset(&raw mut st as *mut c_void, 0, size_of::<MsgboxState>());
    st.text = if !text.is_null() { text } else { wide!("") };
    st.flags = flags;
    st.result = 1;
    let client_w: i32 = gui_dpi(440);
    st.text_x = gui_dpi(60);
    st.text_y = gui_dpi(20);
    st.text_w = client_w - st.text_x - gui_dpi(22);
    let hdc: *mut HDC__ = GetDC(ptr::null_mut::<HWND__>());
    let of: *mut c_void = SelectObject(hdc, g_theme.font_ui.cast::<c_void>());
    let mut calc: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: st.text_w,
        bottom: 0,
    };
    DrawTextW(hdc, st.text, -1, &raw mut calc, (1024 | 16 | 2048) as u32);
    SelectObject(hdc, of);
    ReleaseDC(ptr::null_mut::<HWND__>(), hdc);
    st.text_h = calc.bottom - calc.top;
    if st.text_h < gui_dpi(34) {
        st.text_h = gui_dpi(34);
    }
    let body_bot: i32 = st.text_y + st.text_h + gui_dpi(22);
    st.btn_y = body_bot + gui_dpi(12);
    let client_h: i32 = st.btn_y + gui_dpi(32) + gui_dpi(14);
    let mut wr: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: client_w,
        bottom: client_h,
    };
    let style: u32 = (12582912 | 524288) as u32;
    AdjustWindowRectEx(&raw mut wr, style, 0, 0u32);
    let hwnd: *mut HWND__ = CreateWindowExW(
        1u32,
        wide!("KramMsgBoxDlg"),
        if !title.is_null() && *title != 0 {
            title
        } else {
            wide!("KRAM")
        },
        style,
        -2147483648,
        -2147483648,
        wr.right - wr.left,
        wr.bottom - wr.top,
        owner,
        ptr::null_mut::<HMENU__>(),
        g_hinst,
        &raw mut st as *mut c_void,
    );
    center_window(hwnd, owner);
    if !owner.is_null() {
        EnableWindow(owner, 0);
    }
    ShowWindow(hwnd, 5);
    UpdateWindow(hwnd);
    let mut msg: tagMSG = unsafe { core::mem::zeroed() };
    'cycle1: while next_message(&mut msg, &raw const st.done) {
        if msg.message == 256u32 {
            if msg.wParam == 27usize {
                SendMessageW(hwnd, 16u32, 0usize, 0isize);
                continue 'cycle1;
            }
            if msg.wParam == 13usize {
                let hf: *mut HWND__ = GetFocus();
                let mut cid: i32 = if !hf.is_null() {
                    GetDlgCtrlID(hf)
                } else {
                    ID_MB_PRIMARY
                };
                if cid != ID_MB_PRIMARY && cid != ID_MB_SECONDARY {
                    cid = ID_MB_PRIMARY;
                }
                SendMessageW(hwnd, 273u32, cid as usize, 0isize);
                continue 'cycle1;
            }
        }
        if IsDialogMessageW(hwnd, &raw mut msg) == 0 {
            TranslateMessage(&raw mut msg);
            DispatchMessageW(&raw mut msg);
        }
    }
    if !owner.is_null() {
        EnableWindow(owner, 1);
        SetForegroundWindow(owner);
    }
    if IsWindow(hwnd) != 0 {
        DestroyWindow(hwnd);
    }
    st.result
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" {
        fn FindWindowExW(
            parent: *mut HWND__,
            after: *mut HWND__,
            class: *mut u16,
            title: *mut u16,
        ) -> *mut HWND__;
        fn GetCurrentThreadId() -> u32;
        fn GetWindowThreadProcessId(window: *mut HWND__, process: *mut u32) -> u32;
    }

    // Windows never draws a dialog that belongs to HWND_MESSAGE. The rest works as usual.
    const UNSEEN: *mut HWND__ = -3isize as *mut HWND__;

    // The timer ends the wait when a dialog kept the quit message to itself.
    unsafe fn quit_reaches_the_main_loop() -> bool {
        let timer = SetTimer(ptr::null_mut(), 0, 10, None);
        let mut msg: tagMSG = core::mem::zeroed();
        let got = GetMessageW(&mut msg, ptr::null_mut(), 0, 0);
        KillTimer(ptr::null_mut(), timer);
        got == 0 && msg.wParam == 7
    }

    #[test]
    fn dialogs_pass_the_quit_message_on() {
        unsafe {
            PostQuitMessage(7);
            gui_show_about_dialog(UNSEEN);
            assert!(quit_reaches_the_main_loop());
            PostQuitMessage(7);
            assert!(!gui_show_update_prompt_dialog(UNSEEN, wide!("9.9.9")));
            assert!(quit_reaches_the_main_loop());
            PostQuitMessage(7);
            gui_msgbox(UNSEEN, wide!("Text"), wide!("KRAM"), 64);
            assert!(quit_reaches_the_main_loop());
        }
    }

    // Send a close or Restart Manager end-session request from another thread.
    // True if the dialog closed on its own.
    fn ask_to_close_with(class: &'static str, end_session: bool) -> std::thread::JoinHandle<bool> {
        let owner = unsafe { GetCurrentThreadId() };
        std::thread::spawn(move || unsafe {
            let class: Vec<u16> = class.encode_utf16().chain([0]).collect();
            let class = class.as_ptr().cast_mut();
            let mut dialog = ptr::null_mut();
            while GetWindowThreadProcessId(dialog, ptr::null_mut()) != owner {
                Sleep(1);
                dialog = FindWindowExW(UNSEEN, dialog, class, ptr::null_mut());
            }
            Sleep(100);
            if end_session {
                if SendMessageW(dialog, WM_QUERYENDSESSION, 0, 1) == 0 {
                    PostMessageW(dialog, WM_CLOSE, 0, 0);
                    return false;
                }
                SendMessageW(dialog, WM_ENDSESSION, 1, 1);
            } else {
                SendMessageW(dialog, WM_CLOSE, 0, 0);
            }
            for _ in 0..200 {
                if IsWindow(dialog) == 0 {
                    return true;
                }
                Sleep(10);
            }
            // No other message wakes an idle dialog. Fail here instead of hanging.
            PostMessageW(dialog, 0, 0, 0);
            false
        })
    }

    #[test]
    fn dialogs_notice_a_close_request_from_windows() {
        unsafe {
            for end_session in [false, true] {
                let left = ask_to_close_with("KramAboutDlg", end_session);
                gui_show_about_dialog(UNSEEN);
                assert!(left.join().unwrap());
                let left = ask_to_close_with("KramUpdatePromptDlg", end_session);
                assert!(!gui_show_update_prompt_dialog(UNSEEN, wide!("9.9.9")));
                assert!(left.join().unwrap());
                let left = ask_to_close_with("KramMsgBoxDlg", end_session);
                gui_msgbox(UNSEEN, wide!("Text"), wide!("KRAM"), 64);
                assert!(left.join().unwrap());
            }
        }
    }
}
