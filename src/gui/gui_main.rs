use crate::*;

// Common controls use negative notification codes in an unsigned field.
const LVS_OWNERDATA: u32 = 0x1000;
const LVM_SETITEMCOUNT: u32 = 0x1000 + 47;
const LVM_SETUNICODEFORMAT: u32 = 0x2005;
const LVN_GETDISPINFOW: u32 = (-177i32) as u32;
const LVN_ODFINDITEMW: u32 = (-179i32) as u32;
const LVN_ODSTATECHANGED: u32 = (-115i32) as u32;
const WM_SELECTION_PREVIEW: u32 = 0x80da;
const LVNI_SELECTED: isize = 2;
const LVM_GETNEXTITEM: u32 = 0x1000 + 12;
const LVM_SETCOLUMNWIDTH: u32 = 0x1000 + 30;
const NM_CUSTOMDRAW: u32 = (-12i32) as u32;
const NM_DBLCLK: u32 = (-3i32) as u32;
const NM_RCLICK: u32 = (-5i32) as u32;
const LVN_COLUMNCLICK: u32 = (-108i32) as u32;
const LVN_ITEMCHANGED: u32 = (-101i32) as u32;
const LVN_KEYDOWN: u32 = (-155i32) as u32;
const KRAM_PATH_CAP: i32 = 4096;
const MAX_PATH: i32 = 260;
const PREVIEW_TIMER: usize = 1;
const PREVIEW_IDLE_TIMER: usize = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ViewRow {
    pub(crate) kind: i32,
    pub(crate) is_archive_entry: bool,
    pub(crate) name: *mut i8,
    pub(crate) full_path: *mut i8,
    pub(crate) type_str: [i8; 24],
    // Only archive files borrow strings from the current listing. Disk
    // rows and synthesized folders own their name and full path together.
    entry: *mut KramListEntry,
    pub(crate) raw_size: u64,
    pub(crate) packed_size: u64,
    pub(crate) checksum: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SidebarItem {
    pub(crate) label: [i8; 1024],
    pub(crate) path: [i8; 4096],
    pub(crate) icon: i32,
    pub(crate) is_header: bool,
    pub(crate) is_vdir: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct TbBtn {
    pub(crate) id: i32,
    pub(crate) icon: i32,
    pub(crate) label: *mut u16,
    pub(crate) right_align: bool,
    pub(crate) rc: tagRECT,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MenuTab {
    pub(crate) label: *mut u16,
    pub(crate) rc: tagRECT,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ArchivePreview {
    pub(crate) archive: [i8; 4096],
    pub(crate) entry: [i8; 4096],
    pub(crate) at: KramPreviewAt,
    pub(crate) session: *mut c_void,
    pub(crate) data: KramBuf,
    pub(crate) window: *mut HWND__,
    // The window signals wake to start a preview. The worker signals done
    // once and then leaves everything above to the window again.
    pub(crate) wake: *mut c_void,
    pub(crate) done: *mut c_void,
    pub(crate) clock: *mut c_void,
    pub(crate) stop: i32,
    pub(crate) ok: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MainState {
    pub(crate) hwnd: *mut HWND__,
    pub(crate) h_addr: *mut HWND__,
    pub(crate) h_filter: *mut HWND__,
    pub(crate) h_list: *mut HWND__,
    pub(crate) h_header: *mut HWND__,
    pub(crate) h_preview: *mut HWND__,
    pub(crate) h_popout: *mut HWND__,
    pub(crate) orig_header_proc:
        Option<unsafe extern "C" fn(*mut HWND__, u32, usize, isize) -> isize>,
    pub(crate) orig_addr_proc:
        Option<unsafe extern "C" fn(*mut HWND__, u32, usize, isize) -> isize>,
    pub(crate) cur_dir: [i8; 4096],
    pub(crate) in_archive: bool,
    pub(crate) arc_path: [i8; 4096],
    pub(crate) arc_subdir: [i8; 4096],
    pub(crate) listing: KramArcListing,
    pub(crate) hist: [[i8; 4096]; 32],
    pub(crate) hist_is_arc: [bool; 32],
    pub(crate) hist_len: i32,
    pub(crate) rows: *mut ViewRow,
    pub(crate) n_rows: usize,
    pub(crate) cap_rows: usize,
    pub(crate) sort_col: i32,
    pub(crate) sort_asc: bool,
    pub(crate) filter_text: [i8; 128],
    pub(crate) sb_items: [SidebarItem; 64],
    pub(crate) sb_count: i32,
    pub(crate) sb_hover: i32,
    pub(crate) menu_tabs: [MenuTab; 5],
    pub(crate) menu_hover: i32,
    pub(crate) tb_btns: [TbBtn; 9],
    pub(crate) tb_count: i32,
    pub(crate) tb_hover: i32,
    pub(crate) nav_rects: [tagRECT; 4],
    pub(crate) nav_hover: i32,
    pub(crate) rc_addr_box: tagRECT,
    pub(crate) rc_filter_box: tagRECT,
    pub(crate) insp_quick_rc: [tagRECT; 5],
    pub(crate) insp_quick_hover: i32,
    pub(crate) show_sidebar: bool,
    pub(crate) show_inspector: bool,
    pub(crate) rc_menubar: tagRECT,
    pub(crate) rc_toolbar: tagRECT,
    pub(crate) rc_nav: tagRECT,
    pub(crate) rc_sidebar: tagRECT,
    pub(crate) rc_inspector: tagRECT,
    pub(crate) rc_insp_card: tagRECT,
    pub(crate) rc_status: tagRECT,
    pub(crate) preview_name: [i8; 1024],
    pub(crate) preview: ArchivePreview,
    pub(crate) preview_thread: *mut c_void,
    pub(crate) preview_busy: bool,
    pub(crate) preview_timer: bool,
    pub(crate) discard_preview: bool,
    pub(crate) popout_pending: bool,
    pub(crate) refreshing_list: bool,
    selection_pending: bool,
    // Total size of the selected rows, and how many rows it covers (-1 after a change)
    sel_bytes: u64,
    sel_counted: i32,
    // Where the list header has each column, read once per repaint
    list_cols: [tagRECT; 7],
    pub(crate) upd_state: i32,
    pub(crate) upd_version: [u16; 64],
    pub(crate) pending_upd_installer: PendingInstaller,
    upd_automatic: bool,
    pub(crate) upd_prompt_pending: bool,
    pub(crate) upd_prompt_shown: bool,
    pub(crate) rc_upd_banner: tagRECT,
    pub(crate) rc_upd_btn_install: tagRECT,
    pub(crate) rc_upd_btn_dismiss: tagRECT,
    pub(crate) upd_hover: i32,
    pub(crate) upd_check_busy: bool,
    pub(crate) shell_busy: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MainShellJob {
    pub(crate) main_hwnd: *mut HWND__,
    pub(crate) is_register: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MainShellEv {
    pub(crate) is_register: bool,
    pub(crate) ok: bool,
    pub(crate) err: [i8; 256],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct StartupUpdReady {
    pub(crate) version: [u16; 64],
    automatic: bool,
    installer: PendingInstaller,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ManualUpdEv {
    pub(crate) ready: bool,
    pub(crate) icon: u32,
    pub(crate) version: [u16; 64],
    pub(crate) installer: PendingInstaller,
    pub(crate) msg: [u16; 320],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MenuIconPool {
    pub(crate) bmps: [*mut HBITMAP__; 24],
    pub(crate) count: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ColumnSpec {
    pub(crate) name: *mut u16,
    pub(crate) w: i32,
    pub(crate) fmt: i32,
}
const IDC_ADDR_EDIT: i32 = 2001;
const IDC_FILTER_EDIT: i32 = 2002;
const IDC_LISTVIEW: i32 = 2003;
const IDC_PREVIEW_EDIT: i32 = 2004;
const IDC_POPOUT_BTN: i32 = 2005;
const IDM_OPEN_ARCHIVE: i32 = 3001;
const IDM_ADD_ARCHIVE: i32 = 3002;
const IDM_QUICK_KRM: i32 = 3003;
const IDM_QUICK_ZIP: i32 = 3004;
const IDM_QUICK_RAR: i32 = 3005;
const IDM_QUICK_ARJ: i32 = 3006;
const IDM_EXTRACT_TO: i32 = 3007;
const IDM_EXTRACT_HERE: i32 = 3008;
const IDM_EXTRACT_SUB: i32 = 3009;
const IDM_TEST_ARCHIVE: i32 = 3010;
const IDM_QUICK_VIEW: i32 = 3011;
const IDM_CONVERT_ARC: i32 = 3012;
const IDM_ARCHIVE_INFO: i32 = 3013;
const IDM_TOGGLE_SIDEBAR: i32 = 3014;
const IDM_TOGGLE_INSPECTOR: i32 = 3015;
const IDM_THEME_SYSTEM: i32 = 3016;
const IDM_THEME_LIGHT: i32 = 3017;
const IDM_THEME_DARK: i32 = 3018;
const IDM_THEME_CYCLE: i32 = 3019;
const IDM_REFRESH: i32 = 3020;
const IDM_SETTINGS_SHELL: i32 = 3021;
const IDM_SHELL_REGISTER: i32 = 3022;
const IDM_SHELL_UNREGISTER: i32 = 3023;
const IDM_CHECK_UPDATES: i32 = 3024;
const IDM_ABOUT: i32 = 3025;
const IDM_EXIT: i32 = 3026;
const IDM_OPEN_ITEM: i32 = 3027;
const IDM_NAV_BACK: i32 = 3028;
const IDM_NAV_UP: i32 = 3029;
const IDM_NAV_HOME: i32 = 3030;
const IDM_QUICK_ISO: i32 = 3031;
const QUICK_COMMANDS: [i32; 5] = [
    IDM_QUICK_KRM,
    IDM_QUICK_ZIP,
    IDM_QUICK_RAR,
    IDM_QUICK_ARJ,
    IDM_QUICK_ISO,
];

const ROW_PARENT: i32 = 0;
const ROW_DIR: i32 = 1;
const ROW_ARCHIVE: i32 = 2;
const ROW_FILE: i32 = 3;

unsafe extern "C" fn main_shell_worker(arg: *mut c_void) -> u32 {
    let job: *mut MainShellJob = arg.cast::<MainShellJob>();
    let main_hwnd: *mut HWND__ = (*job).main_hwnd;
    let is_reg: bool = (*job).is_register;
    free(job.cast::<c_void>());
    let ev: *mut MainShellEv = calloc(1usize, size_of::<MainShellEv>()).cast::<MainShellEv>();
    if ev.is_null() {
        return 0u32;
    }
    (*ev).is_register = is_reg;
    (*ev).ok = (if is_reg {
        gui_shell_register(&raw mut (*ev).err as *mut i8, size_of::<[i8; 256]>()) as i32
    } else {
        gui_shell_unregister_ex(false, &raw mut (*ev).err as *mut i8, size_of::<[i8; 256]>()) as i32
    }) != 0;
    if IsWindow(main_hwnd) == 0
        || PostMessageW(main_hwnd, WM_KRAM_SHELL_DONE, 0usize, ev as isize) == 0
    {
        free(ev.cast::<c_void>());
    }
    0u32
}

// Switching off cancels this session's startup check even if the setting
// is turned back on while the worker is still downloading.
static STARTUP_CANCELLED: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);

pub(crate) fn startup_update_allowed() -> bool {
    auto_update_enabled() && !STARTUP_CANCELLED.load(core::sync::atomic::Ordering::Relaxed)
}

unsafe extern "C" fn startup_update_worker(arg: *mut c_void) -> u32 {
    let main_hwnd: *mut HWND__ = arg.cast::<HWND__>();
    // Brief delay so initial window paint & folder scan stay instant
    Sleep(1200u32);
    if IsWindow(main_hwnd) == 0 {
        return 0u32;
    }
    let mut info: GuiUpdateInfo = unsafe { core::mem::zeroed() };
    if !gui_updater_startup(&mut info) || !info.update_available || !startup_update_allowed() {
        return 0u32;
    }
    let can_install = gui_updates_can_install(&info);
    // A finished download goes straight to the offer, without the download banner.
    let found: *mut StartupUpdReady = if can_install && gui_updater_has_installer(&info) {
        ptr::null_mut()
    } else {
        calloc(1usize, size_of::<StartupUpdReady>()).cast::<StartupUpdReady>()
    };
    if !found.is_null() {
        (*found).automatic = true;
        gui_a2w(
            &raw mut info.latest_version as *mut i8,
            &raw mut (*found).version as *mut u16,
            64,
        );
        if IsWindow(main_hwnd) == 0
            || PostMessageW(
                main_hwnd,
                WM_KRAM_UPDATE_FOUND,
                if can_install { 1 } else { 2 },
                found as isize,
            ) == 0
        {
            free(found.cast::<c_void>());
            return 0u32;
        }
    }
    if !can_install || !startup_update_allowed() || IsWindow(main_hwnd) == 0 {
        return 0;
    }
    let ev = calloc(1, size_of::<StartupUpdReady>()).cast::<StartupUpdReady>();
    if ev.is_null() {
        PostMessageW(main_hwnd, WM_KRAM_UPDATE_FOUND, 0, 0);
        return 0;
    }
    let mut err = [0i8; 256];
    if !gui_updater_download(
        &raw mut info,
        &mut (*ev).installer,
        err.as_mut_ptr(),
        err.len(),
    ) || !startup_update_allowed()
        || IsWindow(main_hwnd) == 0
    {
        (*ev).installer.discard();
        free(ev.cast());
        if !auto_update_enabled() {
            gui_updater_forget(); // switched off during the download
        }
        if startup_update_allowed() && IsWindow(main_hwnd) != 0 {
            PostMessageW(main_hwnd, WM_KRAM_UPDATE_FOUND, 0, 0);
        }
        return 0;
    }
    gui_a2w(
        &raw mut info.latest_version as *mut i8,
        &raw mut (*ev).version as *mut u16,
        64,
    );
    if PostMessageW(main_hwnd, WM_KRAM_AUTO_UPDATE_READY, 0, ev as isize) == 0 {
        (*ev).installer.discard();
        free(ev.cast());
    }
    0u32
}

unsafe fn post_manual_upd_done(
    main_hwnd: *mut HWND__,
    ready: bool,
    icon: u32,
    version: *mut u16,
    installer: PendingInstaller,
    msg: *mut u16,
) {
    let ev: *mut ManualUpdEv = calloc(1usize, size_of::<ManualUpdEv>()).cast::<ManualUpdEv>();
    if ev.is_null() {
        installer.discard();
        return;
    }
    (*ev).ready = ready;
    (*ev).icon = icon;
    if !version.is_null() {
        wcsncpy(&raw mut (*ev).version as *mut u16, version, 63usize);
    }
    (*ev).installer = installer;
    if !msg.is_null() {
        wcsncpy(&raw mut (*ev).msg as *mut u16, msg, 319usize);
    }
    if IsWindow(main_hwnd) == 0
        || PostMessageW(main_hwnd, WM_KRAM_MANUAL_UPD_DONE, 0usize, ev as isize) == 0
    {
        installer.discard();
        free(ev.cast::<c_void>());
    }
}

unsafe extern "C" fn manual_update_worker(arg: *mut c_void) -> u32 {
    let main_hwnd: *mut HWND__ = arg.cast::<HWND__>();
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
        post_manual_upd_done(
            main_hwnd,
            false,
            48u32,
            ptr::null_mut::<u16>(),
            PendingInstaller::EMPTY,
            msg.as_mut_ptr(),
        );
        return 0u32;
    }
    if !info.update_available {
        let mut wcur = [0u16; 32];
        gui_a2w(VERSION, wcur.as_mut_ptr(), 32);
        let mut msg = [0u16; 320];
        let _ = swprintf!(
            msg.as_mut_ptr(),
            msg.len(),
            wide!("No newer Windows installer is available for KRAM v%s."),
            wcur.as_mut_ptr()
        );
        post_manual_upd_done(
            main_hwnd,
            false,
            64u32,
            ptr::null_mut::<u16>(),
            PendingInstaller::EMPTY,
            msg.as_mut_ptr(),
        );
        return 0u32;
    }
    let mut wlat: [u16; 64] = [0; 64];
    gui_a2w(
        &raw mut info.latest_version as *mut i8,
        wlat.as_mut_ptr(),
        64,
    );
    if !gui_updates_can_install(&info) {
        post_manual_upd_done(
            main_hwnd,
            true,
            64,
            wlat.as_mut_ptr(),
            PendingInstaller::EMPTY,
            ptr::null_mut(),
        );
        return 0;
    }
    // Show the existing main-window downloading banner while fetching the installer
    let found: *mut StartupUpdReady =
        calloc(1usize, size_of::<StartupUpdReady>()).cast::<StartupUpdReady>();
    if !found.is_null() {
        wcsncpy(
            &raw mut (*found).version as *mut u16,
            wlat.as_mut_ptr(),
            63usize,
        );
        if IsWindow(main_hwnd) == 0
            || PostMessageW(main_hwnd, WM_KRAM_UPDATE_FOUND, 1usize, found as isize) == 0
        {
            free(found.cast::<c_void>());
            return 0u32;
        }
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
        if IsWindow(main_hwnd) != 0 {
            PostMessageW(main_hwnd, WM_KRAM_UPDATE_FOUND, 0usize, 0isize);
        }
        let mut we: [u16; 256] = [0; 256];
        let mut msg: [u16; 320] = [0; 320];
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
        post_manual_upd_done(
            main_hwnd,
            false,
            16u32,
            wlat.as_mut_ptr(),
            PendingInstaller::EMPTY,
            msg.as_mut_ptr(),
        );
        return 0u32;
    }
    post_manual_upd_done(
        main_hwnd,
        true,
        64u32,
        wlat.as_mut_ptr(),
        installer,
        ptr::null_mut::<u16>(),
    );
    0u32
}
static mut g_main: *mut MainState = ptr::null_mut::<MainState>();

unsafe fn is_supported_archive_ext(path: *mut i8) -> bool {
    supported_archive_label(core::ffi::CStr::from_ptr(path).to_bytes()).is_some()
}

fn supported_extension(ext: &[u8]) -> bool {
    archive_label_for_ext(ext).is_some()
}

fn archive_label_for_ext(ext: &[u8]) -> Option<&'static [u8]> {
    if ext.eq_ignore_ascii_case(b"kram") || ext.eq_ignore_ascii_case(b"krm") {
        return Some(b"KRAM\0");
    }
    if ext.eq_ignore_ascii_case(b"zip")
        || (ext.len() >= 3
            && ext[0].eq_ignore_ascii_case(&b'z')
            && ext[1..].iter().all(|b| b.is_ascii_digit()))
    {
        return Some(b"ZIP\0");
    }
    if ext.eq_ignore_ascii_case(b"rar")
        || (ext.len() == 3
            && matches!(ext[0].to_ascii_lowercase(), b'r'..=b'y')
            && ext[1].is_ascii_digit()
            && ext[2].is_ascii_digit())
    {
        return Some(b"RAR\0");
    }
    if ext.eq_ignore_ascii_case(b"iso") {
        return Some(b"ISO\0");
    }
    if ext.eq_ignore_ascii_case(b"arj")
        || (ext.len() >= 3
            && ext[0].eq_ignore_ascii_case(&b'a')
            && ext[1..].iter().all(|b| b.is_ascii_digit()))
    {
        return Some(b"ARJ\0");
    }
    None
}

fn supported_archive_label(path: &[u8]) -> Option<&'static [u8]> {
    let ext = path_extension(path);
    if let Some(label) = archive_label_for_ext(ext) {
        return Some(label);
    }
    // Raw split volumes such as archive.zip.001, archive.kram.001, archive.arj.001.
    if ext.len() >= 3 && ext.iter().all(|b| b.is_ascii_digit()) {
        let stem_end = path.len().saturating_sub(ext.len() + 1);
        let inner = path_extension(&path[..stem_end]);
        return archive_label_for_ext(inner);
    }
    None
}

unsafe fn str_icontains(hay: *mut i8, needle: *mut i8) -> bool {
    if needle.is_null() || *needle == 0 {
        return true;
    }
    let nl: usize = strlen(needle);
    {
        let mut p: *mut i8 = hay;
        while *p != 0 {
            let mut k: usize = 0;
            while k < nl
                && *p.wrapping_add(k) != 0
                && tolower(*p.wrapping_add(k) as u8 as i32)
                    == tolower(*needle.wrapping_add(k) as u8 as i32)
            {
                k += 1usize;
            }
            if k == nl {
                return true;
            }
            p = p.wrapping_add(1);
        }
    }
    false
}

unsafe fn strip_ext_copy(path: *mut i8, out: *mut i8, cap: usize) {
    snprintf!(out, cap, cstr!("%s"), path);
    let dot: *mut i8 = strrchr(out, b'.' as i32);
    let sl1: *mut i8 = strrchr(out, b'\\' as i32);
    let sl2: *mut i8 = strrchr(out, b'/' as i32);
    let sl: *mut i8 = if sl1 > sl2 { sl1 } else { sl2 };
    if !dot.is_null() && (sl.is_null() || dot > sl) {
        *dot = 0i8;
    }
}

unsafe fn parent_dir_copy(path: *mut i8, out: *mut i8, cap: usize) {
    snprintf!(out, cap, cstr!("%s"), path);
    let mut l: usize = strlen(out);
    while l > 3usize
        && (*out.wrapping_add(l - 1usize) as i32 == b'\\' as i32
            || *out.wrapping_add(l - 1usize) as i32 == b'/' as i32)
    {
        *out.wrapping_add({
            l -= 1;
            l
        }) = 0i8;
    }
    let sl: *mut i8 = strrchr(out, b'\\' as i32);
    if !sl.is_null() {
        if sl == out.wrapping_add(2) && *out.wrapping_add(1) as i32 == b':' as i32 {
            *sl.wrapping_add(1) = 0i8;
        } else {
            *sl = 0i8;
        }
    }
}

// Row Collection, Filtering, Sorting & Preview
unsafe fn rows_clear(st: *mut MainState) {
    for i in 0..(*st).n_rows {
        let row = &*(*st).rows.add(i);
        if row.entry.is_null() {
            free(row.name.cast());
        }
    }
    (*st).n_rows = 0usize;
}

// A non-null entry is owned by the archive listing.
unsafe fn rows_push(st: *mut MainState, r: *mut ViewRow) -> bool {
    if (*st).n_rows == (*st).cap_rows {
        let cap: usize = if (*st).cap_rows != 0 {
            (*st).cap_rows * 2usize
        } else {
            128usize
        };
        let rows: *mut ViewRow = realloc(
            (*st).rows as *mut c_void,
            (cap as u64 * size_of::<ViewRow>() as u64) as usize,
        )
        .cast::<ViewRow>();
        if rows.is_null() {
            return false;
        }
        (*st).rows = rows;
        (*st).cap_rows = cap;
    }
    if !(*r).entry.is_null() {
        *(*st).rows.add((*st).n_rows) = *r;
        (*st).n_rows += 1;
        return true;
    }
    let name_len: usize = strlen((*r).name) + 1usize;
    let path: *mut i8 = if !(*r).full_path.is_null() {
        (*r).full_path
    } else {
        cstr!("")
    };
    let text: *mut i8 =
        malloc((name_len as u64 + strlen(path) as u64 + 1u64) as usize).cast::<i8>();
    if text.is_null() {
        return false;
    }
    let row: *mut ViewRow = (*st).rows.wrapping_add({
        let before = (*st).n_rows;
        (*st).n_rows += 1;
        before
    });
    *row = *r;
    (*row).name = strcpy(text, (*r).name);
    (*row).full_path = strcpy(text.wrapping_add(name_len), path);
    true
}
// Most names share a long, byte-identical prefix. Compare that prefix
// directly and let the CRT handle case and non-ASCII differences.
unsafe fn compare_labels(mut a: *mut i8, mut b: *mut i8) -> core::cmp::Ordering {
    while *a == *b {
        if *a == 0 {
            return core::cmp::Ordering::Equal;
        }
        a = a.add(1);
        b = b.add(1);
    }
    let (x, y) = (*a as u8, *b as u8);
    if x.is_ascii() && y.is_ascii() {
        let order = x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase());
        if !order.is_eq() {
            return order;
        }
    }
    _stricmp(a, b).cmp(&0)
}

unsafe fn sort_rows(st: *mut MainState, reverse_current: bool) {
    if (*st).n_rows < 2 {
        return;
    }
    let column = (*st).sort_col;
    let ascending = (*st).sort_asc;
    let rows = core::slice::from_raw_parts_mut((*st).rows, (*st).n_rows);
    let group = |row: &ViewRow| match row.kind {
        ROW_PARENT => 0,
        ROW_DIR => 1,
        _ => 2,
    };
    // A direction change also reverses the name tie-breaker. Keep the
    // parent first and reverse folders and files independently.
    if reverse_current {
        for section in rows.chunk_by_mut(|a, b| group(a) == group(b)) {
            section.reverse();
        }
        return;
    }
    let ratio = |row: &ViewRow| {
        if row.raw_size == 0 {
            1.0
        } else {
            row.packed_size as f64 / row.raw_size as f64
        }
    };
    let method = |row: &ViewRow| {
        if row.entry.is_null() {
            cstr!("")
        } else {
            (*row.entry).method.as_mut_ptr()
        }
    };
    // Sorting in place needs no temporary array and handles ordered lists
    // in one pass. Parent and directory rows stay first in both directions.
    rows.sort_unstable_by(|a, b| {
        let order = group(a).cmp(&group(b));
        if !order.is_eq() {
            return order;
        }
        let order = match column {
            1 => compare_labels(
                a.type_str.as_ptr().cast_mut(),
                b.type_str.as_ptr().cast_mut(),
            ),
            2 => a.raw_size.cmp(&b.raw_size),
            3 => a.packed_size.cmp(&b.packed_size),
            4 => ratio(a).total_cmp(&ratio(b)),
            5 => compare_labels(method(a), method(b)),
            _ => core::cmp::Ordering::Equal,
        }
        .then_with(|| compare_labels(a.name, b.name));
        if ascending {
            order
        } else {
            order.reverse()
        }
    });
}

unsafe fn populate_sidebar(st: *mut MainState) {
    (*st).sb_count = 0;
    if (*st).in_archive {
        {
            if (*st).sb_count < 64 {
                let it: *mut SidebarItem = (&raw mut (*st).sb_items as *mut SidebarItem)
                    .wrapping_offset(
                        ({
                            let before = (*st).sb_count;
                            (*st).sb_count += 1;
                            before
                        }) as isize,
                    );
                snprintf!(
                    &raw mut (*it).label as *mut i8,
                    size_of::<[i8; 1024]>(),
                    cstr!("%s"),
                    cstr!("ARCHIVE")
                );
                snprintf!(
                    &raw mut (*it).path as *mut i8,
                    size_of::<[i8; 4096]>(),
                    cstr!("%s"),
                    cstr!("")
                );
                (*it).icon = 0;
                (*it).is_header = true;
                (*it).is_vdir = false;
            }
        }
        {
            if (*st).sb_count < 64 {
                let it: *mut SidebarItem = (&raw mut (*st).sb_items as *mut SidebarItem)
                    .wrapping_offset(
                        ({
                            let before = (*st).sb_count;
                            (*st).sb_count += 1;
                            before
                        }) as isize,
                    );
                snprintf!(
                    &raw mut (*it).label as *mut i8,
                    size_of::<[i8; 1024]>(),
                    cstr!("%s"),
                    cstr!("Archive Root")
                );
                snprintf!(
                    &raw mut (*it).path as *mut i8,
                    size_of::<[i8; 4096]>(),
                    cstr!("%s"),
                    cstr!("")
                );
                (*it).icon = VICON_ARCHIVE;
                (*it).is_header = false;
                (*it).is_vdir = true;
            }
        }
        // Collect unique top-level virtual folders inside archive
        let mut seen: [[i8; 1024]; 16] = [[0; 1024]; 16];
        let mut nseen: i32 = 0;
        {
            let mut i: usize = 0;
            while i < (*st).listing.n_entries && nseen < 12 {
                'step3: {
                    let p: *mut i8 = (*(*st).listing.entries.wrapping_add(i)).path;
                    let sl: *mut i8 = strchr(p, b'/' as i32);
                    if !sl.is_null() && sl > p {
                        let dl: usize = sl.offset_from(p) as usize;
                        if dl >= 1024usize {
                            break 'step3;
                        }
                        let mut dn: [i8; 1024] = [0; 1024];
                        memcpy(dn.as_mut_ptr() as *mut c_void, p.cast::<c_void>(), dl);
                        *(dn.as_mut_ptr()).wrapping_add(dl) = 0i8;
                        let mut dup: bool = false;
                        {
                            let mut k: i32 = 0;
                            'cycle4: while k < nseen {
                                if _stricmp(
                                    (&raw mut seen as *mut [i8; 1024]).wrapping_offset(k as isize)
                                        as *mut i8,
                                    dn.as_mut_ptr(),
                                ) == 0
                                {
                                    dup = true;
                                    break 'cycle4;
                                }
                                k += 1;
                            }
                        }
                        if !dup {
                            strcpy(
                                (&raw mut seen as *mut [i8; 1024]).wrapping_offset(
                                    ({
                                        let before = nseen;
                                        nseen += 1;
                                        before
                                    }) as isize,
                                ) as *mut i8,
                                dn.as_mut_ptr(),
                            );
                            let mut vd: [i8; 1026] = [0; 1026];
                            snprintf!(
                                &raw mut vd as *mut i8,
                                size_of::<[i8; 1026]>(),
                                cstr!("%s/"),
                                &raw mut dn as *mut i8
                            );
                            {
                                if (*st).sb_count < 64 {
                                    let it: *mut SidebarItem = (&raw mut (*st).sb_items
                                        as *mut SidebarItem)
                                        .wrapping_offset(
                                            ({
                                                let before = (*st).sb_count;
                                                (*st).sb_count += 1;
                                                before
                                            }) as isize,
                                        );
                                    snprintf!(
                                        &raw mut (*it).label as *mut i8,
                                        size_of::<[i8; 1024]>(),
                                        cstr!("%s"),
                                        &raw mut dn as *mut i8
                                    );
                                    snprintf!(
                                        &raw mut (*it).path as *mut i8,
                                        size_of::<[i8; 4096]>(),
                                        cstr!("%s"),
                                        &raw mut vd as *mut i8
                                    );
                                    (*it).icon = VICON_FOLDER;
                                    (*it).is_header = false;
                                    (*it).is_vdir = true;
                                }
                            }
                        }
                    }
                }
                i += 1usize;
            }
        }
    }
    {
        if (*st).sb_count < 64 {
            let it: *mut SidebarItem = (&raw mut (*st).sb_items as *mut SidebarItem)
                .wrapping_offset(
                    ({
                        let before = (*st).sb_count;
                        (*st).sb_count += 1;
                        before
                    }) as isize,
                );
            snprintf!(
                &raw mut (*it).label as *mut i8,
                size_of::<[i8; 1024]>(),
                cstr!("%s"),
                cstr!("PLACES")
            );
            snprintf!(
                &raw mut (*it).path as *mut i8,
                size_of::<[i8; 4096]>(),
                cstr!("%s"),
                cstr!("")
            );
            (*it).icon = 0;
            (*it).is_header = true;
            (*it).is_vdir = false;
        }
    }
    let mut user: [i8; 4096] = [0; 4096];
    let user_len: u32 = GetEnvironmentVariableA(
        cstr!("USERPROFILE"),
        user.as_mut_ptr(),
        size_of::<[i8; 4096]>() as u32,
    );
    if user_len != 0 && (user_len as usize) < size_of::<[i8; 4096]>() {
        let mut p: [i8; 4096] = [0; 4096];
        snprintf!(
            &raw mut p as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%s\\Desktop"),
            &raw mut user as *mut i8
        );
        {
            if (*st).sb_count < 64 {
                let it: *mut SidebarItem = (&raw mut (*st).sb_items as *mut SidebarItem)
                    .wrapping_offset(
                        ({
                            let before = (*st).sb_count;
                            (*st).sb_count += 1;
                            before
                        }) as isize,
                    );
                snprintf!(
                    &raw mut (*it).label as *mut i8,
                    size_of::<[i8; 1024]>(),
                    cstr!("%s"),
                    cstr!("Desktop")
                );
                snprintf!(
                    &raw mut (*it).path as *mut i8,
                    size_of::<[i8; 4096]>(),
                    cstr!("%s"),
                    &raw mut p as *mut i8
                );
                (*it).icon = VICON_DESKTOP;
                (*it).is_header = false;
                (*it).is_vdir = false;
            }
        }
        snprintf!(
            &raw mut p as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%s\\Documents"),
            &raw mut user as *mut i8
        );
        {
            if (*st).sb_count < 64 {
                let it: *mut SidebarItem = (&raw mut (*st).sb_items as *mut SidebarItem)
                    .wrapping_offset(
                        ({
                            let before = (*st).sb_count;
                            (*st).sb_count += 1;
                            before
                        }) as isize,
                    );
                snprintf!(
                    &raw mut (*it).label as *mut i8,
                    size_of::<[i8; 1024]>(),
                    cstr!("%s"),
                    cstr!("Documents")
                );
                snprintf!(
                    &raw mut (*it).path as *mut i8,
                    size_of::<[i8; 4096]>(),
                    cstr!("%s"),
                    &raw mut p as *mut i8
                );
                (*it).icon = VICON_DOCUMENTS;
                (*it).is_header = false;
                (*it).is_vdir = false;
            }
        }
        snprintf!(
            &raw mut p as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%s\\Downloads"),
            &raw mut user as *mut i8
        );
        {
            if (*st).sb_count < 64 {
                let it: *mut SidebarItem = (&raw mut (*st).sb_items as *mut SidebarItem)
                    .wrapping_offset(
                        ({
                            let before = (*st).sb_count;
                            (*st).sb_count += 1;
                            before
                        }) as isize,
                    );
                snprintf!(
                    &raw mut (*it).label as *mut i8,
                    size_of::<[i8; 1024]>(),
                    cstr!("%s"),
                    cstr!("Downloads")
                );
                snprintf!(
                    &raw mut (*it).path as *mut i8,
                    size_of::<[i8; 4096]>(),
                    cstr!("%s"),
                    &raw mut p as *mut i8
                );
                (*it).icon = VICON_DOWNLOADS;
                (*it).is_header = false;
                (*it).is_vdir = false;
            }
        }
        {
            if (*st).sb_count < 64 {
                let it: *mut SidebarItem = (&raw mut (*st).sb_items as *mut SidebarItem)
                    .wrapping_offset(
                        ({
                            let before = (*st).sb_count;
                            (*st).sb_count += 1;
                            before
                        }) as isize,
                    );
                snprintf!(
                    &raw mut (*it).label as *mut i8,
                    size_of::<[i8; 1024]>(),
                    cstr!("%s"),
                    cstr!("Home")
                );
                snprintf!(
                    &raw mut (*it).path as *mut i8,
                    size_of::<[i8; 4096]>(),
                    cstr!("%s"),
                    &raw mut user as *mut i8
                );
                (*it).icon = VICON_HOME;
                (*it).is_header = false;
                (*it).is_vdir = false;
            }
        }
    }
    let mut cwd: [i8; 4096] = [0; 4096];
    let cwd_len: u32 = GetCurrentDirectoryA(size_of::<[i8; 4096]>() as u32, cwd.as_mut_ptr());
    if cwd_len != 0 && (cwd_len as usize) < size_of::<[i8; 4096]>() {
        {
            if (*st).sb_count < 64 {
                let it: *mut SidebarItem = (&raw mut (*st).sb_items as *mut SidebarItem)
                    .wrapping_offset(
                        ({
                            let before = (*st).sb_count;
                            (*st).sb_count += 1;
                            before
                        }) as isize,
                    );
                snprintf!(
                    &raw mut (*it).label as *mut i8,
                    size_of::<[i8; 1024]>(),
                    cstr!("%s"),
                    cstr!("Workspace")
                );
                snprintf!(
                    &raw mut (*it).path as *mut i8,
                    size_of::<[i8; 4096]>(),
                    cstr!("%s"),
                    &raw mut cwd as *mut i8
                );
                (*it).icon = VICON_WORKSPACE;
                (*it).is_header = false;
                (*it).is_vdir = false;
            }
        }
    }
    {
        if (*st).sb_count < 64 {
            let it: *mut SidebarItem = (&raw mut (*st).sb_items as *mut SidebarItem)
                .wrapping_offset(
                    ({
                        let before = (*st).sb_count;
                        (*st).sb_count += 1;
                        before
                    }) as isize,
                );
            snprintf!(
                &raw mut (*it).label as *mut i8,
                size_of::<[i8; 1024]>(),
                cstr!("%s"),
                cstr!("DRIVES")
            );
            snprintf!(
                &raw mut (*it).path as *mut i8,
                size_of::<[i8; 4096]>(),
                cstr!("%s"),
                cstr!("")
            );
            (*it).icon = 0;
            (*it).is_header = true;
            (*it).is_vdir = false;
        }
    }
    let mask: u32 = GetLogicalDrives();
    for d in 0..26 {
        if mask & 1u32 << d != 0 {
            let mut drv: [i8; 8] = [0; 8];
            snprintf!(
                &raw mut drv as *mut i8,
                size_of::<[i8; 8]>(),
                cstr!("%c:\\"),
                b'A' as i32 + d
            );
            let mut lbl: [i8; 32] = [0; 32];
            snprintf!(
                &raw mut lbl as *mut i8,
                size_of::<[i8; 32]>(),
                cstr!("Local Disk (%c:)"),
                b'A' as i32 + d
            );
            {
                if (*st).sb_count < 64 {
                    let it: *mut SidebarItem = (&raw mut (*st).sb_items as *mut SidebarItem)
                        .wrapping_offset(
                            ({
                                let before = (*st).sb_count;
                                (*st).sb_count += 1;
                                before
                            }) as isize,
                        );
                    snprintf!(
                        &raw mut (*it).label as *mut i8,
                        size_of::<[i8; 1024]>(),
                        cstr!("%s"),
                        &raw mut lbl as *mut i8
                    );
                    snprintf!(
                        &raw mut (*it).path as *mut i8,
                        size_of::<[i8; 4096]>(),
                        cstr!("%s"),
                        &raw mut drv as *mut i8
                    );
                    (*it).icon = VICON_DRIVE;
                    (*it).is_header = false;
                    (*it).is_vdir = false;
                }
            }
        }
    }
}

// With LVS_OWNERDATA the sorted rows are the only copy of the file list.
// The common control asks for text during paint and for keyboard searches.
#[repr(C)]
struct ListDisplay {
    hdr: tagNMHDR,
    item: tagLVITEMW,
}
#[repr(C)]
struct FindInfo {
    flags: u32,
    text: *mut u16,
    param: isize,
    point: tagPOINT,
    direction: u32,
}
#[repr(C)]
struct ListFind {
    hdr: tagNMHDR,
    start: i32,
    info: FindInfo,
}
#[repr(C)]
struct ListRange {
    hdr: tagNMHDR,
    first: i32,
    last: i32,
    new_state: u32,
    old_state: u32,
}
native_layout!(ListDisplay, 112, 8, item = 24);
native_layout!(FindInfo, 40, 8, text = 8, param = 16, direction = 32);
native_layout!(ListFind, 72, 8, info = 32);
native_layout!(ListRange, 40, 8, new_state = 32);

unsafe fn list_cell(st: *mut MainState, item: &mut tagLVITEMW) {
    if item.iItem as usize >= (*st).n_rows {
        return;
    }
    if item.mask & 4 != 0 {
        item.lParam = item.iItem as isize;
    }
    if item.mask & 2 != 0 {
        item.iImage = -2; // The custom draw handler supplies the icon.
    }
    if item.mask & 1 == 0 || item.pszText.is_null() || item.cchTextMax <= 0 {
        return;
    }
    let row = (*st).rows.add(item.iItem as usize);
    let mut cell = [0u16; 300];
    let cap = cell.len();
    let p = cell.as_mut_ptr();
    match item.iSubItem {
        0 => gui_a2w((*row).name, p, cap as i32),
        1 => gui_a2w((*row).type_str.as_mut_ptr(), p, cap as i32),
        _ if matches!((*row).kind, ROW_DIR | ROW_PARENT) => (),
        2 => gui_format_size((*row).raw_size, p, cap),
        col if !(*row).is_archive_entry => {
            let text = match col {
                3 | 4 | 6 => wide!("-"),
                5 if (*row).kind == ROW_ARCHIVE => wide!("Archive"),
                5 => wide!("File"),
                _ => wide!(""),
            };
            wcscpy(p, text);
        }
        3 => gui_format_size((*row).packed_size, p, cap),
        4 => {
            let pct = if (*row).raw_size == 0 {
                0.0
            } else {
                100.0 * (*row).packed_size as f64 / (*row).raw_size as f64
            };
            let _ = swprintf!(p, cap, wide!("%.1f%%"), pct);
        }
        5 if !(*row).entry.is_null() => {
            gui_a2w((*(*row).entry).method.as_mut_ptr(), p, cap as i32)
        }
        6 if (*st).listing.fmt == ARC_FMT_ISO && !(*row).entry.is_null()
            && (*(*row).entry).how & ISO_HAS_CRC == 0 => {
            wcscpy(p, wide!("-"));
        }
        6 if !(*row).entry.is_null() => {
            let _ = swprintf!(p, cap, wide!("%08X"), (*row).checksum);
        }
        _ => (),
    }
    // Never lend the control a pointer into a row or into this stack frame.
    let n = wcslen(p).min(item.cchTextMax as usize - 1);
    ptr::copy_nonoverlapping(p, item.pszText, n);
    *item.pszText.add(n) = 0;
}

unsafe fn list_find(st: *mut MainState, search: &ListFind) -> isize {
    let n = (*st).n_rows;
    let start = search.start.max(0) as usize;
    let flags = search.info.flags;
    let wrap = flags & 0x20 != 0;
    if flags & 1 != 0 {
        // Each item's parameter is its position in the sorted list.
        let pos = search.info.param as usize;
        return if pos < n && (wrap || pos >= start) {
            pos as isize
        } else {
            -1
        };
    }
    let needle = search.info.text;
    if needle.is_null() || flags & 0x0e == 0 || n == 0 {
        return -1;
    }
    let partial = flags & (4 | 8) != 0;
    let mut name = [0u16; 300];
    let len = wcslen(needle);
    if len >= name.len() {
        return -1;
    }
    let stop = if wrap { start.min(n) } else { 0 };
    for i in (start..n).chain(0..stop) {
        gui_a2w(
            (*(*st).rows.add(i)).name,
            name.as_mut_ptr(),
            name.len() as i32,
        );
        let size = wcslen(name.as_mut_ptr());
        if (size == len || (partial && size > len))
            && CompareStringOrdinal(needle, len as i32, name.as_mut_ptr(), len as i32, 1) == 2
        {
            return i as isize;
        }
    }
    -1
}

// Coalesce the notifications Windows emits when selecting a range. A posted
// message reads the final selection without retaining any row pointers.
unsafe fn selection_changed(st: *mut MainState) {
    (*st).sel_counted = -1;
    if !(*st).refreshing_list && !(*st).selection_pending {
        (*st).selection_pending = PostMessageW((*st).hwnd, WM_SELECTION_PREVIEW, 0, 0) != 0;
        if !(*st).selection_pending {
            update_live_preview(st);
        }
        InvalidateRect((*st).hwnd, &raw mut (*st).rc_status, 0);
        InvalidateRect((*st).hwnd, &raw mut (*st).rc_insp_card, 0);
    }
}

// Asking the list for each selected row is slow when there are many, and the total
// is shown on every repaint, so add the rows up once per change.
unsafe fn selected_bytes(st: *mut MainState, count: i32) -> u64 {
    if (*st).sel_counted != count {
        (*st).sel_bytes = 0;
        let mut idx: i32 = -1;
        while ({
            idx = SendMessageW((*st).h_list, LVM_GETNEXTITEM, idx as usize, LVNI_SELECTED) as i32;
            idx
        }) != -1
        {
            if (idx as usize) < (*st).n_rows {
                (*st).sel_bytes += (*(*st).rows.wrapping_offset(idx as isize)).raw_size;
            }
        }
        (*st).sel_counted = count;
    }
    (*st).sel_bytes
}

unsafe fn refresh_listview_ui(st: *mut MainState) {
    (*st).refreshing_list = true;
    (*st).selection_pending = false;
    (*st).sel_counted = -1;
    let list = (*st).h_list;
    SendMessageW(list, 11, 0, 0);
    // Dropping the old count first also clears selection and focus after sorting.
    SendMessageW(list, LVM_SETITEMCOUNT, 0, 0);
    SendMessageW(list, LVM_SETITEMCOUNT, (*st).n_rows, 0);
    SendMessageW(list, 11, 1, 0);
    // Auto-select first real file entry in archive view so Live Preview pops immediately
    if (*st).in_archive && (*st).n_rows > 1usize {
        {
            let mut i: usize = 0;
            'cycle2: while i < (*st).n_rows {
                if (*(*st).rows.wrapping_add(i)).kind != ROW_PARENT
                    && (*(*st).rows.wrapping_add(i)).kind != ROW_DIR
                {
                    {
                        let mut _macro_lvi: tagLVITEMW = unsafe { core::mem::zeroed() };
                        _macro_lvi.stateMask = (2 | 1) as u32;
                        _macro_lvi.state = (2 | 1) as u32;
                        SendMessageW(
                            (*st).h_list,
                            (4096 + 43) as u32,
                            i as i32 as usize,
                            &raw mut _macro_lvi as isize,
                        );
                    }
                    break 'cycle2;
                }
                i += 1usize;
            }
        }
    }
    (*st).refreshing_list = false;
    update_live_preview(st);
    InvalidateRect((*st).h_list, ptr::null_mut::<tagRECT>(), 1);
    InvalidateRect((*st).hwnd, &raw mut (*st).rc_status, 0);
    InvalidateRect((*st).hwnd, &raw mut (*st).rc_insp_card, 0);
}

unsafe fn update_address_bar(st: *mut MainState) {
    let mut disp: [i8; 8200] = [0; 8200];
    if (*st).in_archive {
        if (*st).arc_subdir[0] != 0 {
            snprintf!(
                &raw mut disp as *mut i8,
                size_of::<[i8; 8200]>(),
                cstr!("%s  >  %s"),
                &raw mut (*st).arc_path as *mut i8,
                &raw mut (*st).arc_subdir as *mut i8
            );
        } else {
            snprintf!(
                &raw mut disp as *mut i8,
                size_of::<[i8; 8200]>(),
                cstr!("%s"),
                &raw mut (*st).arc_path as *mut i8
            );
        }
    } else {
        snprintf!(
            &raw mut disp as *mut i8,
            size_of::<[i8; 8200]>(),
            cstr!("%s"),
            &raw mut (*st).cur_dir as *mut i8
        );
    }
    let mut wdisp: [u16; 8200] = [0; 8200];
    gui_a2w(disp.as_mut_ptr(), wdisp.as_mut_ptr(), KRAM_PATH_CAP * 2 + 8);
    SetWindowTextW((*st).h_addr, wdisp.as_mut_ptr());
    let mut wtitle: [u16; 320] = [0; 320];
    let mut wbase: [u16; 200] = [0; 200];
    gui_a2w(
        kram_get_basename(if (*st).in_archive {
            &raw mut (*st).arc_path as *mut i8
        } else {
            &raw mut (*st).cur_dir as *mut i8
        }),
        wbase.as_mut_ptr(),
        200,
    );
    if wbase[0] == 0
        || _wcsicmp(wbase.as_mut_ptr(), wide!("KRAM Archiver")) == 0
        || _wcsicmp(wbase.as_mut_ptr(), wide!("KRAM")) == 0
    {
        wcscpy(wtitle.as_mut_ptr(), wide!("KRAM Archiver"));
    } else {
        let _ = swprintf!(
            &raw mut wtitle as *mut u16,
            320usize,
            wide!("%s - KRAM Archiver"),
            &raw mut wbase as *mut u16
        );
    }
    SetWindowTextW((*st).hwnd, wtitle.as_mut_ptr());
}

unsafe fn reload_view(st: *mut MainState) {
    // Also when the list cannot be loaded: the open folder or archive has changed
    InvalidateRect((*st).hwnd, &raw mut (*st).rc_sidebar, 0);
    InvalidateRect((*st).hwnd, &raw mut (*st).rc_nav, 0);
    rows_clear(st);
    'list_error: {
        if (*st).in_archive {
            let mut up: ViewRow = unsafe { core::mem::zeroed() };
            up.kind = ROW_PARENT;
            up.name = cstr!("..");
            strcpy(&raw mut up.type_str as *mut i8, cstr!("Up"));
            if !rows_push(st, &raw mut up) {
                break 'list_error;
            }
            let plen: usize = strlen(&raw mut (*st).arc_subdir as *mut i8);
            // Archive listings are capped at 500,000 entries. Store one-based
            // row numbers and allocate the index only for visible folders.
            let slots = ((*st).listing.n_entries * 2).next_power_of_two();
            let mut dirs = ptr::null_mut::<u32>();
            {
                let mut i: usize = 0;
                while i < (*st).listing.n_entries {
                    'step2: {
                        let e: *mut KramListEntry = (*st).listing.entries.wrapping_add(i);
                        // ISO directories include a trailing slash, so even
                        // empty folders can be opened in the archive browser.
                        if (*e).is_dir && (*st).listing.fmt != ARC_FMT_ISO {
                            break 'step2;
                        }
                        if plen > 0usize
                            && _strnicmp((*e).path, &raw mut (*st).arc_subdir as *mut i8, plen) != 0
                        {
                            break 'step2;
                        }
                        let rem: *mut i8 = (*e).path.wrapping_add(plen);
                        if *rem == 0 {
                            break 'step2;
                        }
                        let sl: *mut i8 = strchr(rem, b'/' as i32);
                        if !sl.is_null() {
                            let dl: usize = sl.offset_from(rem) as usize;
                            let mut dname: [i8; 1024] = [0; 1024];
                            if dl >= size_of::<[i8; 1024]>() {
                                free(dirs.cast::<c_void>());
                                break 'list_error;
                            }
                            memcpy(dname.as_mut_ptr() as *mut c_void, rem.cast::<c_void>(), dl);
                            *(dname.as_mut_ptr()).wrapping_add(dl) = 0i8;
                            if !str_icontains(
                                dname.as_mut_ptr(),
                                &raw mut (*st).filter_text as *mut i8,
                            ) {
                                break 'step2;
                            }
                            if dirs.is_null() {
                                dirs = calloc(slots, size_of::<u32>()).cast();
                                if dirs.is_null() {
                                    break 'list_error;
                                }
                            }
                            let mut slot: usize = 0;
                            for k in 0..dl {
                                slot = (slot * 31usize
                                    + *(dname.as_mut_ptr()).wrapping_add(k) as u8 as usize)
                                    & (slots - 1usize);
                            }
                            while *dirs.add(slot) != 0
                                && strcmp(
                                    (*(*st).rows.add(*dirs.add(slot) as usize - 1)).name,
                                    dname.as_mut_ptr(),
                                ) != 0
                            {
                                slot = (slot + 1usize) & (slots - 1usize);
                            }
                            if *dirs.add(slot) == 0 {
                                *dirs.add(slot) = (*st).n_rows as u32 + 1;
                                let mut dr: ViewRow = unsafe { core::mem::zeroed() };
                                dr.kind = ROW_DIR;
                                let mut path: [i8; 4096] = [0; 4096];
                                dr.name = dname.as_mut_ptr();
                                dr.full_path = path.as_mut_ptr();
                                if snprintf!(
                                    &raw mut path as *mut i8,
                                    size_of::<[i8; 4096]>(),
                                    cstr!("%s%s/"),
                                    &raw mut (*st).arc_subdir as *mut i8,
                                    &raw mut dname as *mut i8
                                ) as usize
                                    >= size_of::<[i8; 4096]>()
                                {
                                    free(dirs.cast::<c_void>());
                                    break 'list_error;
                                }
                                strcpy(&raw mut dr.type_str as *mut i8, cstr!("Folder"));
                                dr.is_archive_entry = true;
                                if !rows_push(st, &raw mut dr) {
                                    free(dirs.cast::<c_void>());
                                    break 'list_error;
                                }
                            }
                        } else {
                            if !str_icontains(rem, &raw mut (*st).filter_text as *mut i8) {
                                break 'step2;
                            }
                            let mut fr: ViewRow = unsafe { core::mem::zeroed() };
                            let ext = path_extension(core::ffi::CStr::from_ptr(rem).to_bytes());
                            fr.kind = if supported_extension(ext) {
                                ROW_ARCHIVE
                            } else {
                                ROW_FILE
                            };
                            fr.name = rem;
                            fr.full_path = (*e).path;
                            if !ext.is_empty() {
                                fr.type_str[0] = b'.' as i8;
                                let len = ext.len().min(fr.type_str.len() - 2);
                                ptr::copy_nonoverlapping(
                                    ext.as_ptr().cast(),
                                    fr.type_str.as_mut_ptr().add(1),
                                    len,
                                );
                            } else {
                                strcpy(&raw mut fr.type_str as *mut i8, cstr!("File"));
                            }
                            fr.entry = e;
                            fr.raw_size = (*e).raw_size;
                            fr.packed_size = (*e).packed_size;
                            fr.checksum = (*e).checksum;
                            fr.is_archive_entry = true;
                            if !rows_push(st, &raw mut fr) {
                                free(dirs.cast::<c_void>());
                                break 'list_error;
                            }
                        }
                    }
                    i += 1usize;
                }
            }
            free(dirs.cast::<c_void>());
        } else {
            // Filesystem view
            if strlen(&raw mut (*st).cur_dir as *mut i8) > 3usize {
                let mut up: ViewRow = unsafe { core::mem::zeroed() };
                up.kind = ROW_PARENT;
                up.name = cstr!("..");
                strcpy(&raw mut up.type_str as *mut i8, cstr!("Up"));
                if !rows_push(st, &raw mut up) {
                    break 'list_error;
                }
            }
            let mut pat: [i8; 4096] = [0; 4096];
            let dl: usize = strlen(&raw mut (*st).cur_dir as *mut i8);
            if dl > 0usize
                && *(&raw mut (*st).cur_dir as *mut i8).wrapping_add(dl - 1usize) as i32
                    == b'\\' as i32
            {
                snprintf!(
                    &raw mut pat as *mut i8,
                    size_of::<[i8; 4096]>(),
                    cstr!("%s*"),
                    &raw mut (*st).cur_dir as *mut i8
                );
            } else {
                snprintf!(
                    &raw mut pat as *mut i8,
                    size_of::<[i8; 4096]>(),
                    cstr!("%s\\*"),
                    &raw mut (*st).cur_dir as *mut i8
                );
            }
            let mut pattern: [u16; 1024] = [0; 1024];
            let mut fd: _WIN32_FIND_DATAW = unsafe { core::mem::zeroed() };
            let h: *mut c_void = if kram_wpath(
                &raw mut pat as *mut i8,
                &raw mut pattern as *mut u16,
                1024usize,
            ) {
                FindFirstFileW(pattern.as_mut_ptr(), &raw mut fd)
            } else {
                -1isize as *mut c_void
            };
            if h != -1isize as *mut c_void {
                loop {
                    'step5: {
                        if wcscmp(&raw mut fd.cFileName as *mut u16, wide!(".")) == 0
                            || wcscmp(&raw mut fd.cFileName as *mut u16, wide!("..")) == 0
                        {
                            break 'step5;
                        }
                        let mut r: ViewRow = unsafe { core::mem::zeroed() };
                        let mut name: [i8; 1024] = [0; 1024];
                        let mut full: [i8; 4096] = [0; 4096];
                        r.name = name.as_mut_ptr();
                        r.full_path = full.as_mut_ptr();
                        gui_w2a(
                            &raw mut fd.cFileName as *mut u16,
                            name.as_mut_ptr(),
                            size_of::<[i8; 1024]>() as i32,
                        );
                        if !str_icontains(r.name, &raw mut (*st).filter_text as *mut i8) {
                            break 'step5;
                        }
                        let used: i32 = snprintf!(
                            r.full_path,
                            size_of::<[i8; 4096]>(),
                            cstr!("%s%s%s"),
                            &raw mut (*st).cur_dir as *mut i8,
                            if dl != 0
                                && *(&raw mut (*st).cur_dir as *mut i8).wrapping_add(dl - 1usize)
                                    as i32
                                    == b'\\' as i32
                            {
                                cstr!("")
                            } else {
                                cstr!("\\")
                            },
                            r.name
                        );
                        if *r.name == 0 || used < 0 || used as usize >= size_of::<[i8; 4096]>() {
                            FindClose(h);
                            break 'list_error;
                        }
                        if fd.dwFileAttributes & 16u32 != 0 {
                            r.kind = ROW_DIR;
                            strcpy(&raw mut r.type_str as *mut i8, cstr!("Folder"));
                        } else {
                            r.raw_size = (fd.nFileSizeHigh as u64) << 32 | fd.nFileSizeLow as u64;
                            let ext: *mut i8 = kram_get_ext(r.name);
                            let name_bytes = core::ffi::CStr::from_ptr(r.name).to_bytes();
                            if let Some(label) = supported_archive_label(name_bytes) {
                                r.kind = ROW_ARCHIVE;
                                snprintf!(
                                    &raw mut r.type_str as *mut i8,
                                    size_of::<[i8; 24]>(),
                                    cstr!("%s"),
                                    label.as_ptr().cast_mut().cast::<i8>()
                                );
                            } else {
                                r.kind = ROW_FILE;
                                if *ext != 0 {
                                    snprintf!(
                                        &raw mut r.type_str as *mut i8,
                                        size_of::<[i8; 24]>(),
                                        cstr!(".%s"),
                                        ext
                                    );
                                } else {
                                    strcpy(&raw mut r.type_str as *mut i8, cstr!("File"));
                                }
                            }
                        }
                        if !rows_push(st, &raw mut r) {
                            FindClose(h);
                            break 'list_error;
                        }
                    }
                    if FindNextFileW(h, &raw mut fd) == 0 {
                        break;
                    }
                }
                let error: u32 = GetLastError();
                FindClose(h);
                if error != 18u32 {
                    break 'list_error;
                }
            } else if GetLastError() != 2u32 {
                break 'list_error;
            }
        }
        sort_rows(st, false);
        populate_sidebar(st);
        update_address_bar(st);
        refresh_listview_ui(st);
        return;
    }
    rows_clear(st);
    refresh_listview_ui(st);
    gui_msgbox(
        (*st).hwnd,
        wide!("Could not load the full file list."),
        wide!("KRAM"),
        16u32,
    );
}

unsafe fn push_history(st: *mut MainState) {
    if (*st).hist_len >= 32 {
        memmove(
            &raw mut (*st).hist as *mut [i8; 4096] as *mut c_void,
            (&raw mut (*st).hist as *mut [i8; 4096]).wrapping_add(1) as *mut c_void,
            31usize * size_of::<[i8; 4096]>(),
        );
        memmove(
            &raw mut (*st).hist_is_arc as *mut bool as *mut c_void,
            (&raw mut (*st).hist_is_arc as *mut bool).wrapping_add(1) as *mut c_void,
            31usize * size_of::<bool>(),
        );
        (*st).hist_len = 31;
    }
    snprintf!(
        (&raw mut (*st).hist as *mut [i8; 4096]).wrapping_offset((*st).hist_len as isize)
            as *mut i8,
        size_of::<[i8; 4096]>(),
        cstr!("%s"),
        if (*st).in_archive as i32 != 0 {
            &raw mut (*st).arc_path as *mut i8
        } else {
            &raw mut (*st).cur_dir as *mut i8
        }
    );
    *(&raw mut (*st).hist_is_arc as *mut bool).wrapping_offset((*st).hist_len as isize) =
        (*st).in_archive;
    (*st).hist_len += 1;
}

unsafe fn clear_preview_file(p: *mut ArchivePreview) {
    buf_free(&raw mut (*p).data);
    (*p).entry[0] = 0i8;
    (*p).ok = false;
}

unsafe fn stop_preview_timer(st: *mut MainState) {
    if (*st).preview_timer {
        KillTimer((*st).hwnd, PREVIEW_TIMER);
    }
    (*st).preview_timer = false;
}

unsafe fn close_archive_preview(st: *mut MainState) {
    (*st).popout_pending = false;
    if (*st).preview_busy {
        (*st).discard_preview = true;
        cancel_preview(st);
        return;
    }
    stop_preview_timer(st);
    (*st).discard_preview = false;
    clear_preview_file(&raw mut (*st).preview);
    kram_preview_close(&raw mut (*st).preview.session);
}

unsafe fn nav_open_dir(st: *mut MainState, dir: *mut i8, record_hist: bool) {
    let attr: u32 = GetFileAttributesA(dir);
    if attr == u32::MAX || attr & 16u32 == 0 {
        return;
    }
    if record_hist {
        push_history(st);
    }
    close_archive_preview(st);
    (*st).in_archive = false;
    (*st).arc_path[0] = 0i8;
    (*st).arc_subdir[0] = 0i8;
    if dir != &raw mut (*st).cur_dir as *mut i8 {
        snprintf!(
            &raw mut (*st).cur_dir as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%s"),
            dir
        );
    }
    // Navigation arguments can themselves point into a row. Copy them
    // before clearing any rows, then release the listing they borrow.
    rows_clear(st);
    kram_arc_listing_free(&raw mut (*st).listing);
    (*st).filter_text[0] = 0i8;
    SetWindowTextW((*st).h_filter, wide!(""));
    reload_view(st);
}

unsafe fn nav_open_archive(st: *mut MainState, arc_path: *mut i8, record_hist: bool) {
    let mut lst: KramArcListing = unsafe { core::mem::zeroed() };
    if !kram_arc_list(arc_path, &raw mut lst) {
        gui_msgbox(
            (*st).hwnd,
            wide!("Could not read archive (unsupported or corrupted)."),
            wide!("KRAM"),
            16u32,
        );
        return;
    }
    if record_hist {
        push_history(st);
    }
    close_archive_preview(st);
    (*st).in_archive = true;
    if arc_path != &raw mut (*st).arc_path as *mut i8 {
        snprintf!(
            &raw mut (*st).arc_path as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%s"),
            arc_path
        );
    }
    (*st).arc_subdir[0] = 0i8;
    parent_dir_copy(
        arc_path,
        &raw mut (*st).cur_dir as *mut i8,
        size_of::<[i8; 4096]>(),
    );
    rows_clear(st);
    kram_arc_listing_free(&raw mut (*st).listing);
    (*st).listing = lst;
    (*st).filter_text[0] = 0i8;
    SetWindowTextW((*st).h_filter, wide!(""));
    reload_view(st);
}

unsafe fn nav_up(st: *mut MainState) {
    if (*st).in_archive {
        if (*st).arc_subdir[0] != 0 {
            // Strip trailing slash, then strip last component
            let mut l: usize = strlen(&raw mut (*st).arc_subdir as *mut i8);
            if l > 0usize
                && *(&raw mut (*st).arc_subdir as *mut i8).wrapping_add(l - 1usize) as i32
                    == b'/' as i32
            {
                *(&raw mut (*st).arc_subdir as *mut i8).wrapping_add({
                    l -= 1;
                    l
                }) = 0i8;
            }
            let sl: *mut i8 = strrchr(&raw mut (*st).arc_subdir as *mut i8, b'/' as i32);
            if !sl.is_null() {
                *sl.wrapping_add(1) = 0i8;
            } else {
                (*st).arc_subdir[0] = 0i8;
            }
            reload_view(st);
        } else {
            nav_open_dir(st, &raw mut (*st).cur_dir as *mut i8, true);
        }
    } else if strlen(&raw mut (*st).cur_dir as *mut i8) > 3usize {
        let mut par: [i8; 4096] = [0; 4096];
        parent_dir_copy(
            &raw mut (*st).cur_dir as *mut i8,
            par.as_mut_ptr(),
            size_of::<[i8; 4096]>(),
        );
        nav_open_dir(st, par.as_mut_ptr(), true);
    }
}

unsafe fn nav_back(st: *mut MainState) {
    if (*st).hist_len <= 0 {
        return;
    }
    (*st).hist_len -= 1;
    if *(&raw mut (*st).hist_is_arc as *mut bool).wrapping_offset((*st).hist_len as isize) {
        nav_open_archive(
            st,
            (&raw mut (*st).hist as *mut [i8; 4096]).wrapping_offset((*st).hist_len as isize)
                as *mut i8,
            false,
        );
    } else {
        nav_open_dir(
            st,
            (&raw mut (*st).hist as *mut [i8; 4096]).wrapping_offset((*st).hist_len as isize)
                as *mut i8,
            false,
        );
    }
}

unsafe fn inspector_visible(st: *mut MainState) -> bool {
    (*st).show_inspector && IsRectEmpty(&raw mut (*st).rc_inspector) == 0
}

// One thread serves all previews. Starting a thread takes longer than most
// previews do. The window waits for done, or gets the message later.
unsafe extern "C" fn preview_worker(arg: *mut c_void) -> u32 {
    let p: *mut ArchivePreview = arg.cast::<ArchivePreview>();
    while WaitForSingleObject((*p).wake, u32::MAX) == 0 {
        (*p).ok = kram_preview_read(
            &raw mut (*p).session,
            &raw mut (*p).archive as *mut i8,
            &raw const (*p).at,
            (*p).ok,
            &raw const (*p).stop,
            &raw mut (*p).data,
        );
        SetEvent((*p).done);
        PostMessageW((*p).window, WM_KRAM_PREVIEW_READY, 0usize, 0isize);
    }
    0u32
}

// Hand the worker its own copy of everything about a row. The window can
// replace the rows and the listing at any time.
unsafe fn start_preview(st: *mut MainState, r: *mut ViewRow) -> bool {
    let p: *mut ArchivePreview = &raw mut (*st).preview;
    if (*st).preview_thread.is_null() {
        (*p).window = (*st).hwnd;
        for event in [&raw mut (*p).wake, &raw mut (*p).done] {
            if (*event).is_null() {
                *event = CreateEventW(ptr::null_mut(), 0, 0, ptr::null_mut());
            }
            if (*event).is_null() {
                return false;
            }
        }
        if (*p).clock.is_null() {
            // High resolution, all access. Windows before 1803 has no such
            // timer. Previews then work without the short wait.
            (*p).clock =
                CreateWaitableTimerExW(ptr::null_mut(), ptr::null_mut(), 2u32, 0x1f0003u32);
        }
        (*st).preview_thread = CreateThread(
            ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
            0usize,
            Some(preview_worker),
            p.cast::<c_void>(),
            0u32,
            ptr::null_mut::<u32>(),
        );
    }
    if (*st).preview_thread.is_null() || strlen((*r).full_path) >= size_of::<[i8; 4096]>() {
        return false;
    }
    strcpy(
        &raw mut (*p).archive as *mut i8,
        &raw mut (*st).arc_path as *mut i8,
    );
    strcpy(&raw mut (*p).entry as *mut i8, (*r).full_path);
    (*p).at = KramPreviewAt {
        fmt: (*st).listing.fmt,
        stamp: (*st).listing.stamp,
        data_end: (*st).listing.data_end,
        entry: *(*r).entry,
    };
    (*p).at.entry.path = &raw mut (*p).entry as *mut i8;
    (*p).stop = 0;
    (*st).preview_busy = true;
    SetEvent((*p).wake);
    true
}

// Is the worker done? With wait it gets 8 ms to finish. A plain wait of 8 ms
// ends at the next tick of the Windows clock, up to 16 ms later.
unsafe fn preview_done(p: *mut ArchivePreview, wait: bool) -> bool {
    let mut due: _LARGE_INTEGER = unsafe { core::mem::zeroed() };
    due.QuadPart = -80_000i64; // from now, in units of 100 ns
    if wait
        && SetWaitableTimer((*p).clock, &raw mut due, 0, None, ptr::null_mut::<c_void>(), 0) != 0
    {
        let mut either: [*mut c_void; 2] = [(*p).done, (*p).clock];
        return WaitForMultipleObjects(2u32, either.as_mut_ptr(), 0, u32::MAX) == 0;
    }
    WaitForSingleObject((*p).done, 0) == 0
}

// Nobody waits for this archive any more. The flag works between two reads.
// The call also ends a read from a share that does not answer.
unsafe fn cancel_preview(st: *mut MainState) {
    _InterlockedExchange(&raw mut (*st).preview.stop, 1);
    CancelSynchronousIo((*st).preview_thread);
}

// Is this the row that the worker got last? Names can repeat in an archive,
// so the place of the entry has to match as well.
unsafe fn is_previewed(st: *mut MainState, r: *mut ViewRow) -> bool {
    let p: *mut ArchivePreview = &raw mut (*st).preview;
    let (last, e) = (&raw const (*p).at.entry, (*r).entry);
    !e.is_null()
        && (*last).offset == (*e).offset
        && (*last).raw_size == (*e).raw_size
        && (*last).checksum == (*e).checksum
        && strcmp(&raw mut (*p).entry as *mut i8, (*r).full_path) == 0
        && strcmp(
            &raw mut (*p).archive as *mut i8,
            &raw mut (*st).arc_path as *mut i8,
        ) == 0
}

// Only View reads a file of this size.
unsafe fn show_large_file(st: *mut MainState) {
    SetWindowTextW(
        (*st).h_preview,
        wide!("File is larger than 16 MB.\r\nClick 'View' to inspect on demand."),
    );
    InvalidateRect((*st).hwnd, &raw mut (*st).rc_inspector, 0);
}

unsafe fn preview_failed(st: *mut MainState) {
    let popout: bool = (*st).popout_pending;
    (*st).popout_pending = false;
    if inspector_visible(st) {
        SetWindowTextW((*st).h_preview, wide!("(Unable to preview file)"));
        InvalidateRect((*st).hwnd, &raw mut (*st).rc_inspector, 0);
    }
    if popout {
        gui_msgbox(
            (*st).hwnd,
            wide!("Unable to open file for preview."),
            wide!("KRAM"),
            48u32,
        );
    }
}

// Only the current selection is pending. The timer covers completion messages
// missed during a modal dialog.
unsafe fn service_preview(st: *mut MainState) {
    // Already queued timer messages can arrive after KillTimer.
    if !(*st).preview_timer || IsWindowEnabled((*st).hwnd) == 0 {
        return;
    }
    let p: *mut ArchivePreview = &raw mut (*st).preview;
    let mut wait: bool = false;
    let (r, valid) = loop {
        let mut finished: bool = false;
        if (*st).preview_busy {
            if !preview_done(p, wait) {
                if (*st).discard_preview {
                    cancel_preview(st);
                }
                return;
            }
            (*st).preview_busy = false;
            SetTimer((*st).hwnd, PREVIEW_IDLE_TIMER, 30000u32, None);
            if (*st).discard_preview {
                clear_preview_file(p);
                kram_preview_close(&raw mut (*p).session);
                (*st).discard_preview = false;
            } else {
                // A stopped preview says nothing about its entry.
                finished = (*p).ok || (*p).stop == 0;
            }
        }
        let sel: i32 =
            SendMessageW((*st).h_list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED) as i32;
        let r: *mut ViewRow = if sel >= 0 && (sel as usize) < (*st).n_rows {
            (*st).rows.wrapping_offset(sel as isize)
        } else {
            ptr::null_mut::<ViewRow>()
        };
        if r.is_null()
            || (*r).entry.is_null()
            || (*r).raw_size > (256u32 * 1024u32 * 1024u32) as u64
            || !(*st).popout_pending
                && (!inspector_visible(st)
                    || (*r).raw_size > (16u32 * 1024u32 * 1024u32) as u64)
        {
            stop_preview_timer(st);
            (*st).popout_pending = false;
            clear_preview_file(p);
            return;
        }
        // A failed decode for this selection must not automatically retry.
        let same: bool = is_previewed(st, r);
        if same && finished {
            break (r, (*p).ok);
        }
        if !same {
            clear_preview_file(p);
        }
        if !start_preview(st, r) {
            break (r, false);
        }
        // Most previews are ready in a few milliseconds. Wait that long, so
        // that the pane changes only once. Large files take longer anyway.
        wait = (*r).raw_size < (4u32 * 1024u32 * 1024u32) as u64;
    };
    stop_preview_timer(st);
    if !valid {
        clear_preview_file(p);
        preview_failed(st);
        return;
    }
    let popout: bool = (*st).popout_pending;
    (*st).popout_pending = false;
    if inspector_visible(st) {
        if (*r).raw_size <= (16u32 * 1024u32 * 1024u32) as u64 {
            render_live_preview(st, &raw mut (*p).data);
        } else {
            show_large_file(st);
        }
    }
    if popout {
        // Keep the dialog's bytes alive even if its modal message loop
        // processes a navigation or a refresh. Cache only small entries.
        let mut shown: KramBuf = (*p).data;
        buf_init(&raw mut (*p).data);
        (*p).ok = false;
        gui_show_preview_dialog((*st).hwnd, (*r).name, shown.data, shown.len);
        if !(*st).preview_busy
            && !(*p).ok
            && (*p).entry[0] != 0
            && shown.len <= (16u32 * 1024u32 * 1024u32) as usize
        {
            (*p).data = shown;
            (*p).ok = true;
        } else {
            buf_free(&raw mut shown);
        }
    }
}

unsafe fn request_preview(st: *mut MainState, popout: bool) {
    (*st).popout_pending = popout;
    if !(*st).preview_busy {
        (*st).preview_timer = SetTimer((*st).hwnd, PREVIEW_TIMER, 35u32, None) != 0usize;
        if !(*st).preview_timer {
            preview_failed(st);
            return;
        }
        service_preview(st);
        if !(*st).preview_timer {
            return;
        }
    }
    if inspector_visible(st) {
        SetWindowTextW((*st).h_preview, wide!("Loading preview..."));
        InvalidateRect((*st).hwnd, &raw mut (*st).rc_inspector, 0);
    }
}

unsafe fn update_live_preview(st: *mut MainState) {
    (*st).popout_pending = false;
    let sel: i32 = SendMessageW((*st).h_list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED) as i32;
    let same: bool = sel >= 0
        && (sel as usize) < (*st).n_rows
        && is_previewed(st, (*st).rows.wrapping_offset(sel as isize));
    if !(*st).preview_busy {
        stop_preview_timer(st);
        if !same {
            clear_preview_file(&raw mut (*st).preview);
        }
    } else if !same {
        _InterlockedExchange(&raw mut (*st).preview.stop, 1);
    }
    if !inspector_visible(st) {
        return;
    }
    (*st).preview_name[0] = 0i8;
    if sel < 0 || sel as usize >= (*st).n_rows {
        SetWindowTextW(
            (*st).h_preview,
            wide!(
                "Select any file (on disk or inside an archive) for instant zero-extract preview."
            ),
        );
        InvalidateRect((*st).hwnd, &raw mut (*st).rc_inspector, 0);
        return;
    }
    let r: *mut ViewRow = (*st).rows.wrapping_offset(sel as isize);
    if (*r).kind == ROW_DIR || (*r).kind == ROW_PARENT {
        SetWindowTextW(
            (*st).h_preview,
            wide!("Folder selected.\r\nDouble-click to browse, or click Add to compress."),
        );
        InvalidateRect((*st).hwnd, &raw mut (*st).rc_inspector, 0);
        return;
    }
    snprintf!(
        &raw mut (*st).preview_name as *mut i8,
        size_of::<[i8; 1024]>(),
        cstr!("%s"),
        (*r).name
    );
    if (*r).raw_size > (16u32 * 1024u32 * 1024u32) as u64 {
        show_large_file(st);
        return;
    }
    if (*r).is_archive_entry {
        request_preview(st, false);
        return;
    }
    let mut data: KramBuf = unsafe { core::mem::zeroed() };
    let mut ok: bool = false;
    // Read first 64 KB directly for instant disk preview
    let fp: *mut _iobuf = kram_open_read((*r).full_path);
    if !fp.is_null() {
        let cap: usize = if (*r).raw_size > 65536u64 {
            65536usize
        } else {
            (*r).raw_size as usize
        };
        buf_init_cap(&raw mut data, cap);
        if cap > 0usize {
            data.len = fread(data.data.cast::<c_void>(), 1usize, cap, fp);
        }
        fclose(fp);
        ok = true;
    }
    if ok {
        render_live_preview(st, &raw mut data);
    } else {
        SetWindowTextW((*st).h_preview, wide!("(Unable to preview file)"));
        InvalidateRect((*st).hwnd, &raw mut (*st).rc_inspector, 0);
    }
    buf_free(&raw mut data);
}

unsafe fn render_live_preview(st: *mut MainState, data: *mut KramBuf) {
    // Render concise UTF-8 text or hex snippet (up to 16 KB) into preview box
    let n: usize = (*data).len;
    let d: *mut u8 = (*data).data;
    let mut bin: bool = false;
    let chk: usize = if n > 2048usize { 2048usize } else { n };
    'cycle1: for i in 0..chk {
        if *d.wrapping_add(i) == 0 {
            bin = true;
            break 'cycle1;
        }
    }
    let mut out: KramBuf = unsafe { core::mem::zeroed() };
    buf_init_cap(&raw mut out, 4096usize);
    if !bin {
        let lim: usize = if n > 16384usize { 16384usize } else { n };
        for i in 0..lim {
            if *d.wrapping_add(i) as i32 == 10 {
                if i == 0usize || *d.wrapping_add(i - 1usize) as i32 != 13 {
                    buf_push(&raw mut out, 13u8);
                }
                buf_push(&raw mut out, 10u8);
            } else {
                buf_push(&raw mut out, *d.wrapping_add(i));
            }
        }
    } else {
        let lim: usize = if n > 2048usize { 2048usize } else { n };
        let mut line: [i8; 96] = [0; 96];
        {
            let mut off: usize = 0;
            while off < lim {
                let mut p: i32 = snprintf!(
                    &raw mut line as *mut i8,
                    size_of::<[i8; 96]>(),
                    cstr!("%04zX: "),
                    off
                );
                for k in 0..8usize {
                    if off + k < lim {
                        p += snprintf!(
                            (&raw mut line as *mut i8).wrapping_offset(p as isize),
                            size_of::<[i8; 96]>() - p as usize,
                            cstr!("%02X "),
                            *d.wrapping_add(off + k) as i32
                        );
                    } else {
                        p += snprintf!(
                            (&raw mut line as *mut i8).wrapping_offset(p as isize),
                            size_of::<[i8; 96]>() - p as usize,
                            cstr!("   ")
                        );
                    }
                }
                *(line.as_mut_ptr()).wrapping_offset(
                    ({
                        let before = p;
                        p += 1;
                        before
                    }) as isize,
                ) = b' ' as i32 as i8;
                {
                    let mut k: usize = 0;
                    while k < 8usize && off + k < lim {
                        let c: u8 = *d.wrapping_add(off + k);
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
                ) = 13i8;
                *(line.as_mut_ptr()).wrapping_offset(
                    ({
                        let before = p;
                        p += 1;
                        before
                    }) as isize,
                ) = 10i8;
                buf_append(&raw mut out, line.as_mut_ptr() as *mut c_void, p as usize);
                off += 8usize;
            }
        }
    }
    buf_push(&raw mut out, 0u8);
    let wlen: i32 = MultiByteToWideChar(
        65001u32,
        0u32,
        out.data.cast::<i8>(),
        -1,
        ptr::null_mut::<u16>(),
        0,
    );
    let wbuf: *mut u16 =
        malloc(((wlen + 2) as usize as u64 * size_of::<u16>() as u64) as usize).cast::<u16>();
    if !wbuf.is_null() {
        MultiByteToWideChar(65001u32, 0u32, out.data.cast::<i8>(), -1, wbuf, wlen + 1);
        SetWindowTextW((*st).h_preview, wbuf);
        free(wbuf.cast::<c_void>());
    }
    buf_free(&raw mut out);
    InvalidateRect((*st).hwnd, &raw mut (*st).rc_inspector, 0);
}

// High-Level Actions (Add, Quick-Pack, Extract, Test, View, Convert, Info)
pub(crate) unsafe fn collect_dropped_paths(hdrop: *mut HDROP__, cnt: u32) -> *mut *mut i8 {
    let paths: *mut *mut i8 = if cnt != 0 {
        calloc(cnt as usize, size_of::<*mut i8>()).cast::<*mut i8>()
    } else {
        ptr::null_mut::<*mut i8>()
    };
    if paths.is_null() {
        return paths;
    }
    let mut got: u32 = 0;
    let all: bool = each_dropped_path(hdrop, cnt, |name| {
        let mut path: [i8; 4096] = [0; 4096];
        if name.len() <= 1024 {
            gui_w2a(
                name.as_ptr().cast_mut(),
                path.as_mut_ptr(),
                size_of::<[i8; 4096]>() as i32,
            );
        }
        if path[0] == 0
            || ({
                let slot = paths.wrapping_add(got as usize);
                *slot = _strdup(path.as_mut_ptr());
                *slot
            })
            .is_null()
        {
            return false;
        }
        got += 1u32;
        true
    });
    if !all {
        {
            let mut i: u32 = 0;
            while i < got {
                free((*paths.wrapping_add(i as usize)).cast::<c_void>());
                i += 1u32;
            }
        }
        free(paths.cast::<c_void>());
        return ptr::null_mut::<*mut i8>();
    }
    paths
}

unsafe fn collect_selected_disk_paths(
    st: *mut MainState,
    out_paths: *mut *mut i8,
    max_out: usize,
) -> usize {
    if (*st).in_archive {
        return 0usize;
    }
    let mut n: usize = 0;
    let mut idx: i32 = -1;
    while ({
        idx = SendMessageW((*st).h_list, LVM_GETNEXTITEM, idx as usize, LVNI_SELECTED) as i32;
        idx
    }) != -1
        && n < max_out
    {
        if (idx as usize) < (*st).n_rows
            && (*(*st).rows.wrapping_offset(idx as isize)).kind != ROW_PARENT
        {
            *out_paths.wrapping_add({
                let before = n;
                n += 1;
                before
            }) = (*(*st).rows.wrapping_offset(idx as isize)).full_path;
        }
    }
    n
}

unsafe fn get_active_archive_path(st: *mut MainState, out: *mut i8, cap: usize) -> bool {
    if (*st).in_archive {
        snprintf!(out, cap, cstr!("%s"), &raw mut (*st).arc_path as *mut i8);
        return true;
    }
    let sel: i32 = SendMessageW((*st).h_list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED) as i32;
    if sel >= 0
        && (sel as usize) < (*st).n_rows
        && (*(*st).rows.wrapping_offset(sel as isize)).kind == ROW_ARCHIVE
    {
        snprintf!(
            out,
            cap,
            cstr!("%s"),
            (*(*st).rows.wrapping_offset(sel as isize)).full_path
        );
        return true;
    }
    false
}

unsafe fn action_pack_paths(
    owner: *mut HWND__,
    paths: *mut *mut i8,
    n_paths: usize,
    default_fmt: i32,
    mut quick: bool,
) -> bool {
    if n_paths == 0usize {
        return false;
    }
    for i in 0..n_paths {
        if (*paths.wrapping_add(i)).is_null()
            || **paths.wrapping_add(i) == 0
            || strlen(*paths.wrapping_add(i)) >= (KRAM_PATH_CAP - 16) as usize
        {
            gui_msgbox(
                owner,
                wide!("Could not read every selected path. No archive was created."),
                wide!("KRAM"),
                16u32,
            );
            return false;
        }
    }
    let mut cfg: GuiPackCfg = unsafe { core::mem::zeroed() };
    memset(&raw mut cfg as *mut c_void, 0, size_of::<GuiPackCfg>());
    cfg.fmt = if default_fmt == ARC_FMT_AUTO {
        ARC_FMT_KRM
    } else {
        default_fmt
    };
    cfg.mode = MODE_BALANCED;
    strcpy(
        &raw mut cfg.neural_model as *mut i8,
        cstr!("Qwen/Qwen2.5-0.5B"),
    );
    cfg.neural_fp8 = 1;
    cfg.neural_ctx = 512;
    let ext = match cfg.fmt {
        ARC_FMT_ZIP => cstr!(".zip"),
        ARC_FMT_RAR => cstr!(".rar"),
        ARC_FMT_ARJ => cstr!(".arj"),
        ARC_FMT_ISO => cstr!(".iso"),
        _ => gui_kram_ext_a(),
    };
    let mut out_len: i32 = 0;
    if n_paths == 1usize {
        let mut base: [i8; 4096] = [0; 4096];
        snprintf!(
            &raw mut base as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%s"),
            *paths
        );
        let mut l: usize = strlen(base.as_mut_ptr());
        while l > 0usize
            && (*(base.as_mut_ptr()).wrapping_add(l - 1usize) as i32 == b'\\' as i32
                || *(base.as_mut_ptr()).wrapping_add(l - 1usize) as i32 == b'/' as i32)
        {
            *(base.as_mut_ptr()).wrapping_add({
                l -= 1;
                l
            }) = 0i8;
        }
        let attr: u32 = GetFileAttributesA(base.as_mut_ptr());
        if attr != u32::MAX && attr & 16u32 == 0 {
            let mut stem: [i8; 4096] = [0; 4096];
            strip_ext_copy(
                base.as_mut_ptr(),
                stem.as_mut_ptr(),
                size_of::<[i8; 4096]>(),
            );
            out_len = snprintf!(
                &raw mut cfg.out_path as *mut i8,
                size_of::<[i8; 4096]>(),
                cstr!("%s%s"),
                &raw mut stem as *mut i8,
                ext
            );
        } else {
            out_len = snprintf!(
                &raw mut cfg.out_path as *mut i8,
                size_of::<[i8; 4096]>(),
                cstr!("%s%s"),
                &raw mut base as *mut i8,
                ext
            );
        }
    } else {
        let mut par: [i8; 4096] = [0; 4096];
        parent_dir_copy(*paths, par.as_mut_ptr(), size_of::<[i8; 4096]>());
        let pbase: *mut i8 = kram_get_basename(par.as_mut_ptr());
        if *pbase != 0 && *pbase.wrapping_add(1) as i32 != b':' as i32 {
            out_len = snprintf!(
                &raw mut cfg.out_path as *mut i8,
                size_of::<[i8; 4096]>(),
                cstr!("%s\\%s%s"),
                &raw mut par as *mut i8,
                pbase,
                ext
            );
        } else {
            out_len = snprintf!(
                &raw mut cfg.out_path as *mut i8,
                size_of::<[i8; 4096]>(),
                cstr!("%s\\archive%s"),
                &raw mut par as *mut i8,
                ext
            );
        }
    }
    if out_len < 0 || out_len as usize >= size_of::<[i8; 4096]>() {
        gui_msgbox(
            owner,
            wide!("The archive path is too long."),
            wide!("KRAM"),
            16u32,
        );
        return false;
    }
    if quick && GetFileAttributesA(&raw mut cfg.out_path as *mut i8) != u32::MAX {
        gui_msgbox(
            owner,
            wide!("That archive already exists. Choose a new file name."),
            wide!("KRAM"),
            64u32,
        );
        quick = false;
    }
    if !quick && !gui_show_pack_dialog(owner, paths, n_paths, &raw mut cfg) {
        return false;
    }
    let mut task: GuiOpTask = unsafe { core::mem::zeroed() };
    memset(&raw mut task as *mut c_void, 0, size_of::<GuiOpTask>());
    task.kind = OP_PACK_MULTI;
    task.in_paths = paths;
    task.n_in_paths = n_paths;
    snprintf!(
        &raw mut task.out_path as *mut i8,
        size_of::<[i8; 4096]>(),
        cstr!("%s"),
        &raw mut cfg.out_path as *mut i8
    );
    task.fmt = cfg.fmt;
    task.mode = cfg.mode;
    task.split_bytes = cfg.split_bytes;
    task.nopts.model_spec = &raw mut cfg.neural_model as *mut i8;
    task.nopts.use_fp8 = cfg.neural_fp8;
    task.nopts.chunk_len = cfg.neural_ctx;
    task.nopts.top_k = 512;
    gui_run_progress_dialog(owner, &raw mut task)
}

unsafe fn action_extract_archive_to(
    owner: *mut HWND__,
    arc_path: *mut i8,
    mode_kind: i32,
    dest_dir_override: *mut i8,
) -> bool {
    let mut par: [i8; 4096] = [0; 4096];
    if !dest_dir_override.is_null() && *dest_dir_override != 0 {
        snprintf!(
            &raw mut par as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%s"),
            dest_dir_override
        );
        let mut l: usize = strlen(par.as_mut_ptr());
        while l > 3usize
            && (*(par.as_mut_ptr()).wrapping_add(l - 1usize) as i32 == b'\\' as i32
                || *(par.as_mut_ptr()).wrapping_add(l - 1usize) as i32 == b'/' as i32)
        {
            *(par.as_mut_ptr()).wrapping_add({
                l -= 1;
                l
            }) = 0i8;
        }
    } else {
        parent_dir_copy(arc_path, par.as_mut_ptr(), size_of::<[i8; 4096]>());
    }
    let mut cfg: GuiExtractCfg = unsafe { core::mem::zeroed() };
    memset(&raw mut cfg as *mut c_void, 0, size_of::<GuiExtractCfg>());
    snprintf!(
        &raw mut cfg.out_dir as *mut i8,
        size_of::<[i8; 4096]>(),
        cstr!("%s"),
        &raw mut par as *mut i8
    );
    cfg.create_subfolder = mode_kind != 1;
    cfg.open_after = mode_kind == 0;
    if mode_kind == 0 && !gui_show_extract_dialog(owner, arc_path, &raw mut cfg) {
        return false;
    }
    let mut task: GuiOpTask = unsafe { core::mem::zeroed() };
    memset(&raw mut task as *mut c_void, 0, size_of::<GuiOpTask>());
    task.kind = OP_UNPACK;
    snprintf!(
        &raw mut task.archive_path as *mut i8,
        size_of::<[i8; 4096]>(),
        cstr!("%s"),
        arc_path
    );
    if cfg.create_subfolder {
        let mut base_stem: [i8; 1024] = [0; 1024];
        strip_ext_copy(
            kram_get_basename(arc_path),
            base_stem.as_mut_ptr(),
            size_of::<[i8; 1024]>(),
        );
        let dl: usize = strlen(&raw mut cfg.out_dir as *mut i8);
        if dl as u64 + strlen(base_stem.as_mut_ptr()) as u64 + 2u64 > size_of::<[i8; 4096]>() as u64
        {
            return false;
        }
        if dl > 0usize
            && (*(&raw mut cfg.out_dir as *mut i8).wrapping_add(dl - 1usize) as i32 == b'\\' as i32
                || *(&raw mut cfg.out_dir as *mut i8).wrapping_add(dl - 1usize) as i32
                    == b'/' as i32)
        {
            snprintf!(
                &raw mut task.out_path as *mut i8,
                size_of::<[i8; 4096]>(),
                cstr!("%s%s"),
                &raw mut cfg.out_dir as *mut i8,
                &raw mut base_stem as *mut i8
            );
        } else {
            snprintf!(
                &raw mut task.out_path as *mut i8,
                size_of::<[i8; 4096]>(),
                cstr!("%s\\%s"),
                &raw mut cfg.out_dir as *mut i8,
                &raw mut base_stem as *mut i8
            );
        }
    } else {
        snprintf!(
            &raw mut task.out_path as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%s"),
            &raw mut cfg.out_dir as *mut i8
        );
    }
    task.open_dest_after = cfg.open_after;
    task.auto_close_on_ok = owner.is_null() && !g_show_extract_complete;
    gui_run_progress_dialog(owner, &raw mut task)
}

unsafe fn action_extract_archive(owner: *mut HWND__, arc_path: *mut i8, mode_kind: i32) {
    action_extract_archive_to(owner, arc_path, mode_kind, ptr::null_mut::<i8>());
}

unsafe fn action_verify_archive(owner: *mut HWND__, arc_path: *mut i8) -> bool {
    let mut task: GuiOpTask = unsafe { core::mem::zeroed() };
    memset(&raw mut task as *mut c_void, 0, size_of::<GuiOpTask>());
    task.kind = OP_VERIFY;
    snprintf!(
        &raw mut task.archive_path as *mut i8,
        size_of::<[i8; 4096]>(),
        cstr!("%s"),
        arc_path
    );
    gui_run_progress_dialog(owner, &raw mut task)
}

unsafe fn action_convert_archive(
    owner: *mut HWND__,
    arc_path: *mut i8,
    mut quick_krm: bool,
) -> bool {
    let mut stem: [i8; 4096] = [0; 4096];
    strip_ext_copy(arc_path, stem.as_mut_ptr(), size_of::<[i8; 4096]>());
    let mut cfg: GuiConvertCfg = unsafe { core::mem::zeroed() };
    memset(&raw mut cfg as *mut c_void, 0, size_of::<GuiConvertCfg>());
    cfg.fmt = ARC_FMT_KRM;
    cfg.mode = MODE_MAX;
    let kext: *mut i8 = gui_kram_ext_a();
    snprintf!(
        &raw mut cfg.out_path as *mut i8,
        size_of::<[i8; 4096]>(),
        cstr!("%s%s"),
        &raw mut stem as *mut i8,
        kext
    );
    if _stricmp(&raw mut cfg.out_path as *mut i8, arc_path) == 0 {
        snprintf!(
            &raw mut cfg.out_path as *mut i8,
            size_of::<[i8; 4096]>(),
            cstr!("%s_converted%s"),
            &raw mut stem as *mut i8,
            kext
        );
    }
    if quick_krm && GetFileAttributesA(&raw mut cfg.out_path as *mut i8) != u32::MAX {
        gui_msgbox(
            owner,
            wide!("That archive already exists. Choose a new file name."),
            wide!("KRAM"),
            64u32,
        );
        quick_krm = false;
    }
    if !quick_krm && !gui_show_convert_dialog(owner, arc_path, &raw mut cfg) {
        return false;
    }
    let mut task: GuiOpTask = unsafe { core::mem::zeroed() };
    memset(&raw mut task as *mut c_void, 0, size_of::<GuiOpTask>());
    task.kind = OP_CONVERT;
    snprintf!(
        &raw mut task.archive_path as *mut i8,
        size_of::<[i8; 4096]>(),
        cstr!("%s"),
        arc_path
    );
    snprintf!(
        &raw mut task.out_path as *mut i8,
        size_of::<[i8; 4096]>(),
        cstr!("%s"),
        &raw mut cfg.out_path as *mut i8
    );
    task.fmt = cfg.fmt;
    task.mode = cfg.mode;
    task.split_bytes = cfg.split_bytes;
    task.nopts.model_spec = cstr!("Qwen/Qwen2.5-0.5B");
    task.nopts.use_fp8 = 1;
    task.nopts.chunk_len = 512;
    task.nopts.top_k = 512;
    gui_run_progress_dialog(owner, &raw mut task)
}

unsafe fn action_quick_view_selected(st: *mut MainState) {
    let sel: i32 = SendMessageW((*st).h_list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED) as i32;
    if sel < 0 || sel as usize >= (*st).n_rows {
        return;
    }
    let r: *mut ViewRow = (*st).rows.wrapping_offset(sel as isize);
    if (*r).kind == ROW_DIR || (*r).kind == ROW_PARENT {
        return;
    }
    if (*r).raw_size > (256u32 * 1024u32 * 1024u32) as u64 {
        gui_msgbox(
            (*st).hwnd,
            wide!("Files over 256 MB are too large for preview."),
            wide!("KRAM"),
            64u32,
        );
        return;
    }
    if (*r).is_archive_entry {
        request_preview(st, true);
        return;
    }
    let mut data: KramBuf = unsafe { core::mem::zeroed() };
    buf_init(&raw mut data);
    if !kram_read_file((*r).full_path, &raw mut data) {
        buf_free(&raw mut data);
        gui_msgbox(
            (*st).hwnd,
            wide!("Unable to open file for preview."),
            wide!("KRAM"),
            48u32,
        );
        return;
    }
    gui_show_preview_dialog((*st).hwnd, (*r).name, data.data, data.len);
    buf_free(&raw mut data);
}

// Subclassed ListView Header (Full Dark/Light Custom Painting!)
unsafe extern "C" fn header_sub_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let st: *mut MainState = g_main;
    if msg == 20u32 {
        return 1isize;
    }
    if msg == 15u32 && !st.is_null() {
        let mut ps: tagPAINTSTRUCT = unsafe { core::mem::zeroed() };
        let hdc: *mut HDC__ = BeginPaint(hwnd, &raw mut ps);
        let mut rc: tagRECT = unsafe { core::mem::zeroed() };
        GetClientRect(hwnd, &raw mut rc);
        let mem: *mut HDC__ = CreateCompatibleDC(hdc);
        let bmp: *mut HBITMAP__ = CreateCompatibleBitmap(hdc, rc.right, rc.bottom);
        let ob: *mut c_void = SelectObject(mem, bmp.cast::<c_void>());
        FillRect(mem, &raw mut rc, g_theme.br_elevated);
        let pen: *mut HPEN__ = CreatePen(0, 1, g_theme.border);
        let op: *mut c_void = SelectObject(mem, pen.cast::<c_void>());
        MoveToEx(mem, 0, rc.bottom - 1, ptr::null_mut::<tagPOINT>());
        LineTo(mem, rc.right, rc.bottom - 1);
        SetBkMode(mem, 1);
        let of: *mut c_void = SelectObject(mem, g_theme.font_ui_bold.cast::<c_void>());
        let cnt: i32 = SendMessageW(hwnd, 4608_u32, 0usize, 0isize) as i32;
        for i in 0..cnt {
            let mut ir: tagRECT = unsafe { core::mem::zeroed() };
            SendMessageW(hwnd, (4608 + 7) as u32, i as usize, &raw mut ir as isize);
            let mut txt: [u16; 64] = [0; 64];
            let mut hdi: _HD_ITEMW = unsafe { core::mem::zeroed() };
            hdi.mask = 2u32;
            hdi.pszText = txt.as_mut_ptr();
            hdi.cchTextMax = 64;
            SendMessageW(hwnd, (4608 + 11) as u32, i as usize, &raw mut hdi as isize);
            let is_sorted: bool = i == (*st).sort_col;
            SetTextColor(
                mem,
                if is_sorted {
                    g_theme.accent
                } else {
                    g_theme.text_secondary
                },
            );
            let right_align: bool = i == 2 || i == 3;
            let pad_r: i32 = if is_sorted { gui_dpi(20) } else { gui_dpi(6) };
            let mut tr: tagRECT = tagRECT {
                left: ir.left + gui_dpi(8),
                top: ir.top,
                right: ir.right - pad_r,
                bottom: ir.bottom,
            };
            let fmt: u32 = (if right_align { 2 | 4 | 32 } else { 4 | 32 }) as u32;
            DrawTextW(mem, txt.as_mut_ptr(), -1, &raw mut tr, fmt | 32768u32);
            if is_sorted {
                let chev_x: i32 = ir.right - gui_dpi(12);
                let chev_y: i32 = (ir.top + ir.bottom) / 2;
                gui_draw_vector_icon(
                    mem,
                    chev_x,
                    chev_y,
                    gui_dpi(12),
                    if (*st).sort_asc {
                        VICON_CHEVRON_UP
                    } else {
                        VICON_CHEVRON_DOWN
                    },
                    g_theme.accent,
                );
            }
            MoveToEx(
                mem,
                ir.right - 1,
                ir.top + gui_dpi(5),
                ptr::null_mut::<tagPOINT>(),
            );
            LineTo(mem, ir.right - 1, ir.bottom - gui_dpi(5));
        }
        SelectObject(mem, of);
        SelectObject(mem, op);
        DeleteObject(pen.cast::<c_void>());
        BitBlt(hdc, 0, 0, rc.right, rc.bottom, mem, 0, 0, 13369376u32);
        SelectObject(mem, ob);
        DeleteObject(bmp.cast::<c_void>());
        DeleteDC(mem);
        EndPaint(hwnd, &raw mut ps);
        return 0isize;
    }
    CallWindowProcW((*st).orig_header_proc, hwnd, msg, wp, lp)
}

unsafe extern "C" fn addr_sub_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let st: *mut MainState = g_main;
    if msg == 256u32 && wp == 13usize && !st.is_null() {
        let mut wt: [u16; 520] = [0; 520];
        GetWindowTextW(hwnd, wt.as_mut_ptr(), MAX_PATH * 2);
        let mut path: [i8; 4096] = [0; 4096];
        gui_w2a(
            wt.as_mut_ptr(),
            path.as_mut_ptr(),
            size_of::<[i8; 4096]>() as i32,
        );
        // Strip virtual " > " suffix if present
        let gt: *mut i8 = strstr(path.as_mut_ptr(), cstr!("  >  "));
        if !gt.is_null() {
            *gt = 0i8;
        }
        let attr: u32 = GetFileAttributesA(path.as_mut_ptr());
        if attr != u32::MAX {
            if attr & 16u32 != 0 {
                nav_open_dir(st, path.as_mut_ptr(), true);
            } else if is_supported_archive_ext(path.as_mut_ptr()) {
                nav_open_archive(st, path.as_mut_ptr(), true);
            }
        }
        return 0isize;
    }
    CallWindowProcW((*st).orig_addr_proc, hwnd, msg, wp, lp)
}

// Main Window Theme Refresh & Layout Engine
pub(crate) unsafe extern "C" fn gui_main_refresh_theme(hwnd: *mut HWND__) {
    let st: *mut MainState = g_main;
    if st.is_null() {
        return;
    }
    gui_theme_apply_window(hwnd);
    gui_theme_apply_control((*st).h_list);
    gui_theme_apply_control((*st).h_addr);
    gui_theme_apply_control((*st).h_filter);
    gui_theme_apply_control((*st).h_preview);
    SendMessageW(
        (*st).h_list,
        (4096 + 1) as u32,
        0usize,
        g_theme.bg_list as isize,
    );
    SendMessageW(
        (*st).h_list,
        (4096 + 38) as u32,
        0usize,
        g_theme.bg_list as isize,
    );
    SendMessageW(
        (*st).h_list,
        (4096 + 36) as u32,
        0usize,
        g_theme.text_primary as isize,
    );
    SendMessageW((*st).h_list, 48u32, g_theme.font_ui as usize, 1isize);
    SendMessageW((*st).h_addr, 48u32, g_theme.font_ui as usize, 1isize);
    SendMessageW((*st).h_filter, 48u32, g_theme.font_ui as usize, 1isize);
    SendMessageW((*st).h_preview, 48u32, g_theme.font_mono as usize, 1isize);
    RedrawWindow(
        hwnd,
        ptr::null_mut::<tagRECT>(),
        ptr::null_mut::<HRGN__>(),
        (1 | 128 | 4 | 1024) as u32,
    );
}

unsafe fn layout_main(st: *mut MainState, cw: i32, ch: i32) {
    let h_menu: i32 = gui_dpi(28);
    let h_tb: i32 = gui_dpi(58);
    let h_nav: i32 = gui_dpi(38);
    let h_stat: i32 = gui_dpi(26);
    SetRect(&raw mut (*st).rc_menubar, 0, 0, cw, h_menu);
    SetRect(&raw mut (*st).rc_toolbar, 0, h_menu, cw, h_menu + h_tb);
    SetRect(
        &raw mut (*st).rc_nav,
        0,
        h_menu + h_tb,
        cw,
        h_menu + h_tb + h_nav,
    );
    SetRect(&raw mut (*st).rc_status, 0, ch - h_stat, cw, ch);
    // Menu bar tabs
    let mut mx: i32 = gui_dpi(10);
    for i in 0..5 {
        let tw: i32 = gui_dpi(if i == 1 { 74 } else { 52 });
        SetRect(
            &raw mut (*(&raw mut (*st).menu_tabs as *mut MenuTab).wrapping_offset(i as isize)).rc,
            mx,
            gui_dpi(3),
            mx + tw,
            h_menu - gui_dpi(3),
        );
        mx += tw + gui_dpi(2);
    }
    // Toolbar buttons
    let mut lx: i32 = gui_dpi(10);
    let mut rx: i32 = cw - gui_dpi(10);
    {
        let mut i: i32 = 0;
        while i < (*st).tb_count {
            let bw: i32 = gui_dpi(
                if (*(&raw mut (*st).tb_btns as *mut TbBtn).wrapping_offset(i as isize)).right_align
                {
                    86
                } else {
                    66
                },
            );
            if !(*(&raw mut (*st).tb_btns as *mut TbBtn).wrapping_offset(i as isize)).right_align {
                SetRect(
                    &raw mut (*(&raw mut (*st).tb_btns as *mut TbBtn).wrapping_offset(i as isize))
                        .rc,
                    lx,
                    (*st).rc_toolbar.top + gui_dpi(5),
                    lx + bw,
                    (*st).rc_toolbar.bottom - gui_dpi(5),
                );
                lx += bw + gui_dpi(4);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = (*st).tb_count - 1;
        while i >= 0 {
            if (*(&raw mut (*st).tb_btns as *mut TbBtn).wrapping_offset(i as isize)).right_align {
                let bw: i32 = gui_dpi(94);
                SetRect(
                    &raw mut (*(&raw mut (*st).tb_btns as *mut TbBtn).wrapping_offset(i as isize))
                        .rc,
                    rx - bw,
                    (*st).rc_toolbar.top + gui_dpi(5),
                    rx,
                    (*st).rc_toolbar.bottom - gui_dpi(5),
                );
                rx -= bw + gui_dpi(6);
            }
            i -= 1;
        }
    }
    // Nav strip: Back, Up, Home, Refresh, Address edit, Filter search box
    let ny: i32 = (*st).rc_nav.top + gui_dpi(5);
    let nh: i32 = h_nav - gui_dpi(10);
    let mut nx: i32 = gui_dpi(10);
    for i in 0..4 {
        SetRect(
            (&raw mut (*st).nav_rects as *mut tagRECT).wrapping_offset(i as isize),
            nx,
            ny,
            nx + gui_dpi(30),
            ny + nh,
        );
        nx += gui_dpi(34);
    }
    nx += gui_dpi(6);
    let filt_w: i32 = gui_dpi(220);
    let mut addr_w: i32 = cw - nx - filt_w - gui_dpi(22);
    if addr_w < gui_dpi(120) {
        addr_w = gui_dpi(120);
    }
    SetRect(&raw mut (*st).rc_addr_box, nx, ny, nx + addr_w, ny + nh);
    let edit_h: i32 = gui_dpi(16);
    let edit_y: i32 = ny + (nh - edit_h) / 2;
    MoveWindow(
        (*st).h_addr,
        nx + gui_dpi(28),
        edit_y,
        addr_w - gui_dpi(34),
        edit_h,
        1,
    );
    let fx: i32 = nx + addr_w + gui_dpi(10);
    SetRect(&raw mut (*st).rc_filter_box, fx, ny, fx + filt_w, ny + nh);
    MoveWindow(
        (*st).h_filter,
        fx + gui_dpi(26),
        edit_y,
        filt_w - gui_dpi(32),
        edit_h,
        1,
    );
    // Optional Update Available Banner Strip
    let h_upd: i32 = if (*st).upd_state > 0 { gui_dpi(36) } else { 0 };
    if h_upd > 0 {
        SetRect(
            &raw mut (*st).rc_upd_banner,
            0,
            (*st).rc_nav.bottom,
            cw,
            (*st).rc_nav.bottom + h_upd,
        );
        if (*st).upd_state == 2 {
            let bh: i32 = gui_dpi(24);
            let by: i32 = (*st).rc_upd_banner.top + (h_upd - bh) / 2;
            let dw: i32 = gui_dpi(72);
            let iw: i32 = gui_dpi(104);
            let rx_b: i32 = cw - gui_dpi(12);
            SetRect(
                &raw mut (*st).rc_upd_btn_dismiss,
                rx_b - dw,
                by,
                rx_b,
                by + bh,
            );
            SetRect(
                &raw mut (*st).rc_upd_btn_install,
                rx_b - dw - gui_dpi(8) - iw,
                by,
                rx_b - dw - gui_dpi(8),
                by + bh,
            );
        } else {
            SetRectEmpty(&raw mut (*st).rc_upd_btn_install);
            SetRectEmpty(&raw mut (*st).rc_upd_btn_dismiss);
        }
    } else {
        SetRectEmpty(&raw mut (*st).rc_upd_banner);
        SetRectEmpty(&raw mut (*st).rc_upd_btn_install);
        SetRectEmpty(&raw mut (*st).rc_upd_btn_dismiss);
    }
    // 3-Pane Body
    let body_top: i32 = (*st).rc_nav.bottom + h_upd;
    let body_bot: i32 = (*st).rc_status.top;
    let mut body_h: i32 = body_bot - body_top;
    if body_h < 10 {
        body_h = 10;
    }
    let sb_w: i32 = if (*st).show_sidebar { gui_dpi(196) } else { 0 };
    let in_w: i32 = if (*st).show_inspector && cw >= gui_dpi(760) {
        gui_dpi(316)
    } else {
        0
    };
    SetRect(&raw mut (*st).rc_sidebar, 0, body_top, sb_w, body_bot);
    SetRect(
        &raw mut (*st).rc_inspector,
        cw - in_w,
        body_top,
        cw,
        body_bot,
    );
    let list_x: i32 = sb_w;
    let list_w: i32 = cw - sb_w - in_w;
    MoveWindow((*st).h_list, list_x, body_top, list_w, body_h, 1);
    // Auto-fit Name column so all 7 columns stay cleanly visible without horizontal scroll
    let fixed_w: i32 = gui_dpi(58 + 72 + 72 + 100 + 82 + 74 + 18);
    let mut name_w: i32 = list_w - fixed_w;
    if name_w < gui_dpi(160) {
        name_w = gui_dpi(160);
    }
    SendMessageW(
        (*st).h_list,
        LVM_SETCOLUMNWIDTH,
        0usize,
        name_w as u16 as isize,
    );
    if in_w > 0 {
        let mut card_h: i32 = body_h * 50 / 100;
        let minimum = gui_dpi(if (*st).in_archive { 180 } else { 210 });
        card_h = card_h.max(minimum);
        if card_h > gui_dpi(290) {
            card_h = gui_dpi(290);
        }
        SetRect(
            &raw mut (*st).rc_insp_card,
            (*st).rc_inspector.left,
            body_top,
            cw,
            body_top + card_h,
        );
        let pv_hdr: i32 = gui_dpi(32);
        let pad: i32 = gui_dpi(10);
        MoveWindow(
            (*st).h_popout,
            cw - pad - gui_dpi(68),
            body_top + card_h + gui_dpi(4),
            gui_dpi(68),
            gui_dpi(22),
            1,
        );
        MoveWindow(
            (*st).h_preview,
            (*st).rc_inspector.left + pad,
            body_top + card_h + pv_hdr,
            in_w - pad * 2,
            body_bot - (body_top + card_h + pv_hdr) - pad,
            1,
        );
        ShowWindow((*st).h_preview, 5);
        ShowWindow((*st).h_popout, 5);
    } else {
        SetRectEmpty(&raw mut (*st).rc_insp_card);
        ShowWindow((*st).h_preview, 0);
        ShowWindow((*st).h_popout, 0);
    }
}

// Where paint_sidebar draws an item: the rows are stacked, and headings are shorter.
unsafe fn sidebar_row(st: *mut MainState, item: i32) -> tagRECT {
    let mut y: i32 = (*st).rc_sidebar.top + gui_dpi(8);
    for i in 0..item {
        if !(*st).sb_items[i as usize].is_header {
            y += gui_dpi(28) + gui_dpi(2);
        } else if i > 0 {
            y += gui_dpi(8) + gui_dpi(20);
        } else {
            y += gui_dpi(20);
        }
    }
    tagRECT {
        left: gui_dpi(8),
        top: y,
        right: (*st).rc_sidebar.right - gui_dpi(8),
        bottom: y + gui_dpi(28),
    }
}

// The buttons that are lit because the mouse is on them. Unlit ones are empty (-1 is
// past the end of every list).
unsafe fn hover_rects(st: *mut MainState) -> [tagRECT; 6] {
    let s: &MainState = &*st;
    let none: tagRECT = unsafe { core::mem::zeroed() };
    let banner: [tagRECT; 2] = [s.rc_upd_btn_install, s.rc_upd_btn_dismiss];
    let quick = s.insp_quick_rc.get(s.insp_quick_hover as usize);
    [
        s.menu_tabs
            .get(s.menu_hover as usize)
            .map_or(none, |tab| tab.rc),
        s.tb_btns.get(s.tb_hover as usize).map_or(none, |btn| btn.rc),
        *s.nav_rects.get(s.nav_hover as usize).unwrap_or(&none),
        if s.sb_hover >= 0 {
            sidebar_row(st, s.sb_hover)
        } else {
            none
        },
        *quick.unwrap_or(&none),
        *banner.get(s.upd_hover as usize).unwrap_or(&none),
    ]
}

// Moving the mouse redraws two buttons, so the others need not be drawn at all.
fn overlaps(a: &tagRECT, b: &tagRECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

// Custom Painting (Menu Bar, Toolbar, Nav, Sidebar, Inspector, Status Bar)
// Each strip gets its own picture, no larger than the part Windows wants redrawn,
// so pointing at a button does not redraw the whole window.
unsafe fn paint_main_chrome(st: *mut MainState, hdc: *mut HDC__, dirty: *mut tagRECT) {
    let strips: [(tagRECT, unsafe fn(*mut MainState, *mut HDC__, &tagRECT)); 7] = [
        ((*st).rc_menubar, paint_menu_bar),
        ((*st).rc_toolbar, paint_toolbar),
        ((*st).rc_nav, paint_nav_strip),
        ((*st).rc_upd_banner, paint_update_banner),
        ((*st).rc_sidebar, paint_sidebar),
        ((*st).rc_inspector, paint_inspector),
        ((*st).rc_status, paint_status_bar),
    ];
    for (mut strip, paint) in strips {
        let mut part: tagRECT = unsafe { core::mem::zeroed() };
        if IntersectRect(&raw mut part, &raw mut strip, dirty) == 0
            || RectVisible(hdc, &raw mut strip) == 0
        {
            continue;
        }
        let w: i32 = part.right - part.left;
        let h: i32 = part.bottom - part.top;
        let mem: *mut HDC__ = CreateCompatibleDC(hdc);
        let bmp: *mut HBITMAP__ = CreateCompatibleBitmap(hdc, w, h);
        let ob: *mut c_void = SelectObject(mem, bmp.cast::<c_void>());
        // The strips draw at their place in the window
        SetViewportOrgEx(mem, -part.left, -part.top, ptr::null_mut::<tagPOINT>());
        FillRect(mem, &raw mut part, g_theme.br_window);
        SetBkMode(mem, 1);
        let p_brd: *mut HPEN__ = CreatePen(0, 1, g_theme.border);
        let op: *mut c_void = SelectObject(mem, p_brd.cast::<c_void>());
        let of: *mut c_void = SelectObject(mem, g_theme.font_ui.cast::<c_void>());
        paint(st, mem, &part);
        SelectObject(mem, of);
        SelectObject(mem, op);
        DeleteObject(p_brd.cast::<c_void>());
        BitBlt(
            hdc,
            part.left,
            part.top,
            w,
            h,
            mem,
            part.left,
            part.top,
            13369376u32,
        );
        SelectObject(mem, ob);
        DeleteObject(bmp.cast::<c_void>());
        DeleteDC(mem);
    }
}

unsafe fn paint_menu_bar(st: *mut MainState, mem: *mut HDC__, _part: &tagRECT) {
    let cw: i32 = (*st).rc_menubar.right;
    // 1. Custom Slim Menu Bar
    FillRect(mem, &raw mut (*st).rc_menubar, g_theme.br_surface);
    for i in 0..5 {
        if i == (*st).menu_hover {
            gui_fill_round_rect(
                mem,
                &raw mut (*(&raw mut (*st).menu_tabs as *mut MenuTab).wrapping_offset(i as isize))
                    .rc,
                gui_dpi(4),
                g_theme.bg_hover,
                u32::MAX,
            );
        }
        SetTextColor(mem, g_theme.text_primary);
        let mut tr: tagRECT =
            (*(&raw mut (*st).menu_tabs as *mut MenuTab).wrapping_offset(i as isize)).rc;
        DrawTextW(
            mem,
            (*(&raw mut (*st).menu_tabs as *mut MenuTab).wrapping_offset(i as isize)).label,
            -1,
            &raw mut tr,
            (1 | 4 | 32) as u32,
        );
    }
    // Right-side brand badge with mini KRAM emblem
    SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
    SetTextColor(mem, g_theme.text_muted);
    let mut wver_b: [u16; 32] = [0; 32];
    let mut brand_txt: [u16; 128] = [0; 128];
    gui_a2w(VERSION, wver_b.as_mut_ptr(), 32);
    let _ = swprintf!(
        &raw mut brand_txt as *mut u16,
        128usize,
        wide!("KRAM v%s  •  .kram / .krm / .zip / .rar / .arj / .iso"),
        &raw mut wver_b as *mut u16
    );
    let mut bsz: tagSIZE = unsafe { core::mem::zeroed() };
    GetTextExtentPoint32W(
        mem,
        brand_txt.as_mut_ptr(),
        wcslen(brand_txt.as_mut_ptr()) as i32,
        &raw mut bsz,
    );
    let mut br: tagRECT = tagRECT {
        left: cw - gui_dpi(340),
        top: 0,
        right: cw - gui_dpi(12),
        bottom: (*st).rc_menubar.bottom,
    };
    DrawTextW(
        mem,
        brand_txt.as_mut_ptr(),
        -1,
        &raw mut br,
        (2 | 4 | 32) as u32,
    );
    gui_draw_vector_icon(
        mem,
        cw - gui_dpi(12) - bsz.cx - gui_dpi(13),
        (*st).rc_menubar.bottom / 2,
        gui_dpi(16),
        VICON_KRAM_MARK,
        g_theme.accent,
    );
    MoveToEx(
        mem,
        0,
        (*st).rc_menubar.bottom - 1,
        ptr::null_mut::<tagPOINT>(),
    );
    LineTo(mem, cw, (*st).rc_menubar.bottom - 1);
}

unsafe fn paint_toolbar(st: *mut MainState, mem: *mut HDC__, part: &tagRECT) {
    let cw: i32 = (*st).rc_toolbar.right;
    // 2. Action Toolbar
    FillRect(mem, &raw mut (*st).rc_toolbar, g_theme.br_surface);
    {
        let mut i: i32 = 0;
        while i < (*st).tb_count {
            let b: *mut TbBtn = (&raw mut (*st).tb_btns as *mut TbBtn).wrapping_offset(i as isize);
            if !overlaps(&(*b).rc, part) {
                i += 1;
                continue;
            }
            let hov: bool = i == (*st).tb_hover;
            let active_toggle: bool = (*b).id == IDM_TOGGLE_INSPECTOR && (*st).show_inspector;
            if hov || active_toggle {
                gui_fill_round_rect(
                    mem,
                    &raw mut (*b).rc,
                    gui_dpi(7),
                    if hov {
                        g_theme.bg_hover
                    } else {
                        g_theme.bg_elevated
                    },
                    if active_toggle {
                        g_theme.accent
                    } else {
                        g_theme.border
                    },
                );
            }
            let mut draw_icon: i32 = (*b).icon;
            let mut ic_col: u32 = g_theme.text_primary;
            if (*b).id == IDM_ADD_ARCHIVE {
                ic_col = g_theme.accent;
            } else if (*b).id == IDM_EXTRACT_TO {
                ic_col = g_theme.success;
            } else if (*b).id == IDM_TEST_ARCHIVE {
                ic_col = g_theme.info;
            } else if (*b).id == IDM_QUICK_VIEW {
                ic_col = if g_theme.is_dark {
                    (203 | 213 << 8) as u32 | 225u32 << 16
                } else {
                    (51 | 65 << 8) as u32 | 85u32 << 16
                };
            } else if (*b).id == IDM_CONVERT_ARC {
                ic_col = g_theme.badge_krm;
            } else if (*b).id == IDM_ARCHIVE_INFO {
                ic_col = if g_theme.is_dark {
                    (148 | 163 << 8) as u32 | 184u32 << 16
                } else {
                    (71 | 85 << 8) as u32 | 105u32 << 16
                };
            } else if (*b).id == IDM_TOGGLE_INSPECTOR {
                ic_col = if (*st).show_inspector {
                    g_theme.accent
                } else {
                    g_theme.text_secondary
                };
            } else if (*b).id == IDM_SETTINGS_SHELL {
                ic_col = g_theme.accent;
            } else if (*b).id == IDM_THEME_CYCLE {
                if g_theme_mode == GUI_THEME_LIGHT {
                    draw_icon = VICON_THEME_LIGHT;
                    ic_col = g_theme.warning;
                } else if g_theme_mode == GUI_THEME_DARK {
                    draw_icon = VICON_THEME_DARK;
                    ic_col = g_theme.badge_krm;
                } else {
                    draw_icon = VICON_THEME;
                    ic_col = g_theme.accent;
                }
            }
            let cx: i32 = ((*b).rc.left + (*b).rc.right) / 2;
            let cy: i32 = (*b).rc.top + gui_dpi(18);
            gui_draw_vector_icon(mem, cx, cy, gui_dpi(21), draw_icon, ic_col);
            SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(
                mem,
                if hov {
                    g_theme.text_primary
                } else {
                    g_theme.text_secondary
                },
            );
            let mut lr: tagRECT = tagRECT {
                left: (*b).rc.left,
                top: (*b).rc.top + gui_dpi(32),
                right: (*b).rc.right,
                bottom: (*b).rc.bottom - gui_dpi(2),
            };
            if (*b).id == IDM_THEME_CYCLE {
                let mut tlbl: [u16; 32] = [0; 32];
                let _ = swprintf!(
                    &raw mut tlbl as *mut u16,
                    32usize,
                    wide!("Theme: %s"),
                    gui_theme_mode_label(g_theme_mode)
                );
                DrawTextW(mem, tlbl.as_mut_ptr(), -1, &raw mut lr, (1 | 4 | 32) as u32);
            } else {
                DrawTextW(mem, (*b).label, -1, &raw mut lr, (1 | 4 | 32) as u32);
            }
            i += 1;
        }
    }
    MoveToEx(
        mem,
        0,
        (*st).rc_toolbar.bottom - 1,
        ptr::null_mut::<tagPOINT>(),
    );
    LineTo(mem, cw, (*st).rc_toolbar.bottom - 1);
}

unsafe fn paint_nav_strip(st: *mut MainState, mem: *mut HDC__, part: &tagRECT) {
    let cw: i32 = (*st).rc_nav.right;
    // 3. Navigation Strip + Styled Search Filter Box
    FillRect(mem, &raw mut (*st).rc_nav, g_theme.br_window);
    let mut nav_ic: [i32; 4] = [VICON_BACK, VICON_UP, VICON_HOME, VICON_REFRESH];
    for i in 0..4 {
        if !overlaps(&(*st).nav_rects[i as usize], part) {
            continue;
        }
        gui_fill_round_rect(
            mem,
            (&raw mut (*st).nav_rects as *mut tagRECT).wrapping_offset(i as isize),
            gui_dpi(6),
            if i == (*st).nav_hover {
                g_theme.bg_hover
            } else {
                g_theme.bg_elevated
            },
            g_theme.border,
        );
        let cx: i32 = ((*(&raw mut (*st).nav_rects as *mut tagRECT).wrapping_offset(i as isize))
            .left
            + (*(&raw mut (*st).nav_rects as *mut tagRECT).wrapping_offset(i as isize)).right)
            / 2;
        let cy: i32 = ((*(&raw mut (*st).nav_rects as *mut tagRECT).wrapping_offset(i as isize))
            .top
            + (*(&raw mut (*st).nav_rects as *mut tagRECT).wrapping_offset(i as isize)).bottom)
            / 2;
        gui_draw_vector_icon(
            mem,
            cx,
            cy,
            gui_dpi(15),
            *(nav_ic.as_mut_ptr()).wrapping_offset(i as isize),
            g_theme.text_primary,
        );
    }
    // Rounded address bar container + live location icon (Archive or Folder)
    gui_fill_round_rect(
        mem,
        &raw mut (*st).rc_addr_box,
        gui_dpi(6),
        g_theme.bg_input,
        g_theme.border,
    );
    gui_draw_vector_icon(
        mem,
        (*st).rc_addr_box.left + gui_dpi(14),
        ((*st).rc_addr_box.top + (*st).rc_addr_box.bottom) / 2,
        gui_dpi(15),
        if (*st).in_archive {
            VICON_ARCHIVE
        } else {
            VICON_FOLDER
        },
        if (*st).in_archive {
            gui_color_for_archive(&raw mut (*st).arc_path as *mut i8)
        } else {
            g_theme.warning
        },
    );
    // Rounded filter container + crisp magnifying glass icon
    gui_fill_round_rect(
        mem,
        &raw mut (*st).rc_filter_box,
        gui_dpi(6),
        g_theme.bg_input,
        g_theme.border,
    );
    gui_draw_vector_icon(
        mem,
        (*st).rc_filter_box.left + gui_dpi(13),
        ((*st).rc_filter_box.top + (*st).rc_filter_box.bottom) / 2,
        gui_dpi(14),
        VICON_SEARCH,
        g_theme.text_muted,
    );
    MoveToEx(mem, 0, (*st).rc_nav.bottom - 1, ptr::null_mut::<tagPOINT>());
    LineTo(mem, cw, (*st).rc_nav.bottom - 1);
}

unsafe fn paint_update_banner(st: *mut MainState, mem: *mut HDC__, _part: &tagRECT) {
    let cw: i32 = (*st).rc_upd_banner.right;
    // 3b. Update Available Notification Banner (when a newer release is detected)
    if (*st).upd_state > 0 && IsRectEmpty(&raw mut (*st).rc_upd_banner) == 0 {
        let br_ub: *mut HBRUSH__ = CreateSolidBrush(g_theme.bg_selected);
        FillRect(mem, &raw mut (*st).rc_upd_banner, br_ub);
        DeleteObject(br_ub.cast::<c_void>());
        // Left accent stripe
        let br_ac: *mut HBRUSH__ = CreateSolidBrush(g_theme.accent);
        let mut stripe: tagRECT = tagRECT {
            left: 0,
            top: (*st).rc_upd_banner.top,
            right: gui_dpi(4),
            bottom: (*st).rc_upd_banner.bottom,
        };
        FillRect(mem, &raw mut stripe, br_ac);
        DeleteObject(br_ac.cast::<c_void>());
        let ucy: i32 = ((*st).rc_upd_banner.top + (*st).rc_upd_banner.bottom) / 2;
        gui_draw_vector_icon(
            mem,
            gui_dpi(20),
            ucy,
            gui_dpi(16),
            if (*st).upd_state == 2 {
                VICON_CHECK_CIRCLE
            } else {
                VICON_INFO
            },
            if (*st).upd_state == 2 {
                g_theme.success
            } else {
                g_theme.accent
            },
        );
        let mut upill: tagRECT = tagRECT {
            left: gui_dpi(34),
            top: ucy - gui_dpi(10),
            right: gui_dpi(156),
            bottom: ucy + gui_dpi(10),
        };
        gui_draw_pill(
            mem,
            &raw mut upill,
            wide!("UPDATE AVAILABLE"),
            g_theme.accent,
            (255 | 255 << 8) as u32 | 255u32 << 16,
        );
        let mut umsg: [u16; 256] = [0; 256];
        let mut wcur: [u16; 32] = [0; 32];
        gui_a2w(VERSION, wcur.as_mut_ptr(), 32);
        let uv: *mut u16 = if (*st).upd_version[0] != 0 {
            &raw mut (*st).upd_version as *mut u16
        } else {
            wide!("new")
        };
        if (*st).upd_state == 1 {
            let _ = swprintf!(
                &raw mut umsg as *mut u16,
                256usize,
                wide!("KRAM v%s is available  -  Downloading update..."),
                uv
            );
        } else if (*st).upd_state == 2 {
            let _ = swprintf!(
                &raw mut umsg as *mut u16,
                256usize,
                if (*st).pending_upd_installer.is_empty() {
                    wide!("KRAM v%s is available on GitHub (currently v%s)")
                } else {
                    wide!("KRAM v%s is ready to install  (currently v%s)")
                },
                uv,
                &raw mut wcur as *mut u16
            );
        } else {
            let _ = swprintf!(
                &raw mut umsg as *mut u16,
                256usize,
                wide!("Installing KRAM v%s...  KRAM will restart automatically."),
                uv
            );
        }
        let text_right: i32 = if (*st).upd_state == 2 {
            (*st).rc_upd_btn_install.left - gui_dpi(12)
        } else {
            cw - gui_dpi(16)
        };
        let mut utr: tagRECT = tagRECT {
            left: gui_dpi(166),
            top: (*st).rc_upd_banner.top,
            right: text_right,
            bottom: (*st).rc_upd_banner.bottom,
        };
        SelectObject(mem, g_theme.font_ui_bold.cast::<c_void>());
        SetTextColor(mem, g_theme.text_primary);
        DrawTextW(
            mem,
            umsg.as_mut_ptr(),
            -1,
            &raw mut utr,
            (4 | 32 | 32768 | 2048) as u32,
        );
        if (*st).upd_state == 2 {
            // Primary update action
            gui_fill_round_rect(
                mem,
                &raw mut (*st).rc_upd_btn_install,
                gui_dpi(5),
                if (*st).upd_hover == 0 {
                    g_theme.accent_hover
                } else {
                    g_theme.accent
                },
                u32::MAX,
            );
            SelectObject(mem, g_theme.font_ui_bold.cast::<c_void>());
            SetTextColor(mem, g_theme.accent_text);
            DrawTextW(
                mem,
                if (*st).pending_upd_installer.is_empty() {
                    wide!("View release")
                } else {
                    wide!("Install Now")
                },
                -1,
                &raw mut (*st).rc_upd_btn_install,
                (1 | 4 | 32) as u32,
            );
            // Secondary "Dismiss" button
            gui_fill_round_rect(
                mem,
                &raw mut (*st).rc_upd_btn_dismiss,
                gui_dpi(5),
                if (*st).upd_hover == 1 {
                    g_theme.bg_hover
                } else {
                    g_theme.bg_elevated
                },
                g_theme.border_strong,
            );
            SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(mem, g_theme.text_primary);
            DrawTextW(
                mem,
                wide!("Dismiss"),
                -1,
                &raw mut (*st).rc_upd_btn_dismiss,
                (1 | 4 | 32) as u32,
            );
        }
        MoveToEx(
            mem,
            0,
            (*st).rc_upd_banner.bottom - 1,
            ptr::null_mut::<tagPOINT>(),
        );
        LineTo(mem, cw, (*st).rc_upd_banner.bottom - 1);
    }
}

unsafe fn paint_sidebar(st: *mut MainState, mem: *mut HDC__, part: &tagRECT) {
    // 4. Left Sidebar
    if (*st).show_sidebar {
        FillRect(mem, &raw mut (*st).rc_sidebar, g_theme.br_surface);
        let mut y: i32 = (*st).rc_sidebar.top + gui_dpi(8);
        let item_h: i32 = gui_dpi(28);
        {
            let mut i: i32 = 0;
            while i < (*st).sb_count && y + item_h < (*st).rc_sidebar.bottom {
                let it: *mut SidebarItem =
                    (&raw mut (*st).sb_items as *mut SidebarItem).wrapping_offset(i as isize);
                if (*it).is_header {
                    if i > 0 {
                        y += gui_dpi(8);
                    }
                    SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
                    SetTextColor(mem, g_theme.text_muted);
                    let mut hr: tagRECT = tagRECT {
                        left: gui_dpi(14),
                        top: y,
                        right: (*st).rc_sidebar.right - gui_dpi(10),
                        bottom: y + gui_dpi(18),
                    };
                    let mut wl: [u16; 64] = [0; 64];
                    gui_a2w(&raw mut (*it).label as *mut i8, wl.as_mut_ptr(), 64);
                    DrawTextW(mem, wl.as_mut_ptr(), -1, &raw mut hr, (4 | 32) as u32);
                    y += gui_dpi(20);
                } else {
                    let mut ir: tagRECT = tagRECT {
                        left: gui_dpi(8),
                        top: y,
                        right: (*st).rc_sidebar.right - gui_dpi(8),
                        bottom: y + item_h,
                    };
                    if !overlaps(&ir, part) {
                        y += item_h + gui_dpi(2);
                        i += 1;
                        continue;
                    }
                    let active: bool = !(*it).is_vdir
                        && !(*st).in_archive
                        && _stricmp(
                            &raw mut (*it).path as *mut i8,
                            &raw mut (*st).cur_dir as *mut i8,
                        ) == 0
                        || (*it).is_vdir
                            && (*st).in_archive
                            && _stricmp(
                                &raw mut (*it).path as *mut i8,
                                &raw mut (*st).arc_subdir as *mut i8,
                            ) == 0;
                    if active || i == (*st).sb_hover {
                        gui_fill_round_rect(
                            mem,
                            &raw mut ir,
                            gui_dpi(6),
                            if active {
                                g_theme.bg_selected
                            } else {
                                g_theme.bg_hover
                            },
                            u32::MAX,
                        );
                    }
                    let mut ic: u32 = g_theme.warning;
                    if (*it).icon == VICON_ARCHIVE {
                        ic = gui_color_for_archive(&raw mut (*st).arc_path as *mut i8);
                    } else if matches!((*it).icon, VICON_DRIVE | VICON_DESKTOP) {
                        ic = g_theme.info;
                    } else if (*it).icon == VICON_DOCUMENTS {
                        ic = g_theme.accent;
                    } else if (*it).icon == VICON_DOWNLOADS {
                        ic = g_theme.success;
                    } else if (*it).icon == VICON_HOME {
                        ic = g_theme.badge_krm;
                    } else if (*it).icon == VICON_WORKSPACE {
                        ic = g_theme.badge_rar;
                    }
                    gui_draw_vector_icon(
                        mem,
                        ir.left + gui_dpi(15),
                        (ir.top + ir.bottom) / 2,
                        gui_dpi(16),
                        (*it).icon,
                        ic,
                    );
                    SelectObject(
                        mem,
                        (if active {
                            g_theme.font_ui_bold
                        } else {
                            g_theme.font_ui
                        })
                        .cast::<c_void>(),
                    );
                    SetTextColor(
                        mem,
                        if active {
                            g_theme.accent
                        } else {
                            g_theme.text_primary
                        },
                    );
                    let mut tr: tagRECT = tagRECT {
                        left: ir.left + gui_dpi(30),
                        top: ir.top,
                        right: ir.right - gui_dpi(6),
                        bottom: ir.bottom,
                    };
                    let mut wl: [u16; 64] = [0; 64];
                    gui_a2w(&raw mut (*it).label as *mut i8, wl.as_mut_ptr(), 64);
                    DrawTextW(
                        mem,
                        wl.as_mut_ptr(),
                        -1,
                        &raw mut tr,
                        (4 | 32 | 32768) as u32,
                    );
                    y += item_h + gui_dpi(2);
                }
                i += 1;
            }
        }
        MoveToEx(
            mem,
            (*st).rc_sidebar.right - 1,
            (*st).rc_sidebar.top,
            ptr::null_mut::<tagPOINT>(),
        );
        LineTo(mem, (*st).rc_sidebar.right - 1, (*st).rc_sidebar.bottom);
    }
}

unsafe fn paint_inspector(st: *mut MainState, mem: *mut HDC__, part: &tagRECT) {
    // 5. Right Live Inspector & Preview Header
    if IsRectEmpty(&raw mut (*st).rc_inspector) == 0 {
        FillRect(mem, &raw mut (*st).rc_inspector, g_theme.br_surface);
        MoveToEx(
            mem,
            (*st).rc_inspector.left,
            (*st).rc_inspector.top,
            ptr::null_mut::<tagPOINT>(),
        );
        LineTo(mem, (*st).rc_inspector.left, (*st).rc_inspector.bottom);
        let pad: i32 = gui_dpi(12);
        let x0: i32 = (*st).rc_inspector.left + pad;
        let x1: i32 = (*st).rc_inspector.right - pad;
        let mut y: i32 = (*st).rc_insp_card.top + pad;
        if (*st).in_archive {
            let l: *mut KramArcListing = &raw mut (*st).listing;
            let mut wfmt: [u16; 32] = [0; 32];
            let mut wraw: [u16; 32] = [0; 32];
            let mut warc: [u16; 32] = [0; 32];
            gui_a2w(
                &raw mut (*l).format_detail as *mut i8,
                wfmt.as_mut_ptr(),
                32,
            );
            gui_format_size((*l).total_raw_bytes, wraw.as_mut_ptr(), 32usize);
            gui_format_size((*l).archive_bytes, warc.as_mut_ptr(), 32usize);
            let ratio: f64 = if (*l).total_raw_bytes != 0 {
                100.0f64 * (*l).archive_bytes as f64 / (*l).total_raw_bytes as f64
            } else {
                0.0f64
            };
            let saved: f64 = 100.0f64 - ratio;
            SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(mem, g_theme.text_muted);
            let mut h1: tagRECT = tagRECT {
                left: x0,
                top: y,
                right: x0 + gui_dpi(150),
                bottom: y + gui_dpi(18),
            };
            DrawTextW(
                mem,
                wide!("ARCHIVE INSPECTOR"),
                -1,
                &raw mut h1,
                (4 | 32) as u32,
            );
            let bc = gui_format_color((*l).fmt);
            let iso = (*l).fmt == ARC_FMT_ISO;
            let mut pill: tagRECT = tagRECT {
                left: x1 - gui_dpi(84),
                top: y - gui_dpi(1),
                right: x1,
                bottom: y + gui_dpi(19),
            };
            gui_draw_pill(
                mem,
                &raw mut pill,
                if iso { wide!("ISO") } else { wfmt.as_mut_ptr() },
                bc,
                (255 | 255 << 8) as u32 | 255u32 << 16,
            );
            y += gui_dpi(26);
            let mut big = [0u16; 64];
            if iso {
                wcscpy(big.as_mut_ptr(), wfmt.as_mut_ptr());
            } else {
                let _ = swprintf!(
                    big.as_mut_ptr(),
                    big.len(),
                    wide!("%.1f%% Smaller"),
                    saved.max(0.0)
                );
            }
            SelectObject(mem, g_theme.font_ui_title.cast::<c_void>());
            SetTextColor(
                mem,
                if iso {
                    g_theme.text_primary
                } else if saved >= 60.0f64 {
                    g_theme.success
                } else {
                    if saved >= 30.0f64 {
                        g_theme.info
                    } else {
                        g_theme.warning
                    }
                },
            );
            let mut br2: tagRECT = tagRECT {
                left: x0,
                top: y,
                right: x1,
                bottom: y + gui_dpi(26),
            };
            DrawTextW(mem, big.as_mut_ptr(), -1, &raw mut br2, 32_u32);
            y += gui_dpi(28);
            // Stacked savings bar
            let mut bar: tagRECT = tagRECT {
                left: x0,
                top: y,
                right: x1,
                bottom: y + gui_dpi(14),
            };
            gui_fill_round_rect(
                mem,
                &raw mut bar,
                gui_dpi(5),
                g_theme.bg_elevated,
                g_theme.border,
            );
            let bw: i32 = bar.right - bar.left - 2;
            let mut fw: i32 = (bw as f64
                * (if ratio > 100.0f64 {
                    1.0f64
                } else {
                    ratio / 100.0f64
                })) as i32;
            if fw < gui_dpi(6) {
                fw = gui_dpi(6);
            }
            let mut bf: tagRECT = tagRECT {
                left: bar.left + 1,
                top: bar.top + 1,
                right: bar.left + 1 + fw,
                bottom: bar.bottom - 1,
            };
            gui_fill_round_rect(mem, &raw mut bf, gui_dpi(4), bc, u32::MAX);
            y += gui_dpi(22);
            SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(mem, g_theme.text_secondary);
            let mut meta: [u16; 160] = [0; 160];
            let _ = swprintf!(
                &raw mut meta as *mut u16,
                160usize,
                if iso {
                    wide!("%s data  |  %s image  |  %zu items")
                } else {
                    wide!("%s  ->  %s  (%zu files)")
                },
                &raw mut wraw as *mut u16,
                &raw mut warc as *mut u16,
                (*l).n_entries
            );
            let mut mr: tagRECT = tagRECT {
                left: x0,
                top: y,
                right: x1,
                bottom: y + gui_dpi(18),
            };
            DrawTextW(mem, meta.as_mut_ptr(), -1, &raw mut mr, 32_u32);
            y += gui_dpi(22);
            if (*l).n_buckets > 0usize {
                SelectObject(mem, g_theme.font_ui_bold.cast::<c_void>());
                SetTextColor(mem, g_theme.text_primary);
                let mut bh: tagRECT = tagRECT {
                    left: x0,
                    top: y,
                    right: x1,
                    bottom: y + gui_dpi(18),
                };
                DrawTextW(mem, wide!("KRAM Semantic Buckets"), -1, &raw mut bh, 32_u32);
                y += gui_dpi(20);
                SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
                let nb: usize = if (*l).n_buckets > 5usize {
                    5usize
                } else {
                    (*l).n_buckets
                };
                {
                    let mut i: usize = 0;
                    while i < nb && y + gui_dpi(18) < (*st).rc_insp_card.bottom - gui_dpi(4) {
                        let b: *mut KramListBucket = (*l).buckets.wrapping_add(i);
                        let mut wsc: [u16; 24] = [0; 24];
                        let mut wcd: [u16; 16] = [0; 16];
                        let mut bl: [u16; 96] = [0; 96];
                        gui_a2w(&raw mut (*b).sclass as *mut i8, wsc.as_mut_ptr(), 24);
                        gui_a2w(&raw mut (*b).codec as *mut i8, wcd.as_mut_ptr(), 16);
                        let p: f64 = if (*b).raw_size != 0 {
                            100.0f64 * (*b).comp_size as f64 / (*b).raw_size as f64
                        } else {
                            0.0f64
                        };
                        let _ = swprintf!(
                            &raw mut bl as *mut u16,
                            96usize,
                            wide!("%s (%s) - %.1f%%"),
                            &raw mut wsc as *mut u16,
                            &raw mut wcd as *mut u16,
                            p
                        );
                        SetTextColor(mem, g_theme.text_secondary);
                        let mut lr: tagRECT = tagRECT {
                            left: x0,
                            top: y,
                            right: x1,
                            bottom: y + gui_dpi(16),
                        };
                        DrawTextW(mem, bl.as_mut_ptr(), -1, &raw mut lr, (32 | 32768) as u32);
                        y += gui_dpi(18);
                        i += 1usize;
                    }
                }
            }
        } else {
            // Disk Mode Inspector: Selection summary + Instant Quick-Compress buttons!
            SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(mem, g_theme.text_muted);
            let mut h1: tagRECT = tagRECT {
                left: x0,
                top: y,
                right: x1,
                bottom: y + gui_dpi(18),
            };
            DrawTextW(
                mem,
                wide!("QUICK ARCHIVE & INSPECTOR"),
                -1,
                &raw mut h1,
                (32 | 2048) as u32,
            );
            y += gui_dpi(24);
            let sel_cnt: i32 =
                SendMessageW((*st).h_list, (4096 + 50) as u32, 0usize, 0isize) as u32 as i32;
            let mut wsz: [u16; 32] = [0; 32];
            let mut wsum: [u16; 128] = [0; 128];
            gui_format_size(selected_bytes(st, sel_cnt), wsz.as_mut_ptr(), 32usize);
            if sel_cnt > 0 {
                let _ = swprintf!(
                    &raw mut wsum as *mut u16,
                    128usize,
                    wide!("%d item(s) selected (%s)"),
                    sel_cnt,
                    &raw mut wsz as *mut u16
                );
            } else {
                let _ = swprintf!(
                    &raw mut wsum as *mut u16,
                    128usize,
                    wide!("Current folder (%zu items)"),
                    (*st).n_rows
                );
            }
            SelectObject(mem, g_theme.font_ui_bold.cast::<c_void>());
            SetTextColor(mem, g_theme.text_primary);
            let mut sr: tagRECT = tagRECT {
                left: x0,
                top: y,
                right: x1,
                bottom: y + gui_dpi(22),
            };
            DrawTextW(mem, wsum.as_mut_ptr(), -1, &raw mut sr, 32_u32);
            y += gui_dpi(28);
            SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(mem, g_theme.text_secondary);
            let mut h2: tagRECT = tagRECT {
                left: x0,
                top: y,
                right: x1,
                bottom: y + gui_dpi(18),
            };
            DrawTextW(
                mem,
                wide!("Create an archive from the selection"),
                -1,
                &raw mut h2,
                32_u32,
            );
            y += gui_dpi(22);
            let mut kram_qlbl: [u16; 32] = [0; 32];
            let _ = swprintf!(
                &raw mut kram_qlbl as *mut u16,
                32usize,
                wide!("KRAM (%s)"),
                gui_kram_ext_w()
            );
            let qlbl = [
                kram_qlbl.as_mut_ptr(),
                wide!("ZIP (.zip)"),
                wide!("RAR5 (.rar)"),
                wide!("ARJ (.arj)"),
                wide!("ISO disc image (.iso)"),
            ];
            let half = (x1 - x0 - gui_dpi(8)) / 2;
            let bh = gui_dpi(32);
            for (i, &label) in qlbl.iter().enumerate() {
                let k = i as i32;
                let color = gui_format_color(k + 1);
                let bw = if i == 4 { x1 - x0 } else { half };
                let rx: i32 = x0 + k % 2 * (bw + gui_dpi(8));
                let ry: i32 = y + k / 2 * (bh + gui_dpi(8));
                let qhov: bool = k == (*st).insp_quick_hover;
                SetRect(
                    (&raw mut (*st).insp_quick_rc as *mut tagRECT).wrapping_offset(k as isize),
                    rx,
                    ry,
                    rx + bw,
                    ry + bh,
                );
                if !overlaps(&(*st).insp_quick_rc[k as usize], part) {
                    continue;
                }
                gui_fill_round_rect(
                    mem,
                    (&raw mut (*st).insp_quick_rc as *mut tagRECT).wrapping_offset(k as isize),
                    gui_dpi(6),
                    if qhov {
                        color
                    } else {
                        g_theme.bg_elevated
                    },
                    color,
                );
                gui_draw_vector_icon(
                    mem,
                    rx + gui_dpi(16),
                    ry + bh / 2,
                    gui_dpi(15),
                    VICON_ARCHIVE,
                    if qhov {
                        (255 | 255 << 8) as u32 | 255u32 << 16
                    } else {
                        color
                    },
                );
                SelectObject(mem, g_theme.font_ui_bold.cast::<c_void>());
                SetTextColor(
                    mem,
                    if qhov {
                        (255 | 255 << 8) as u32 | 255u32 << 16
                    } else {
                        g_theme.text_primary
                    },
                );
                let mut qtr: tagRECT = tagRECT {
                    left: rx + gui_dpi(28),
                    top: ry,
                    right: rx + bw - gui_dpi(6),
                    bottom: ry + bh,
                };
                DrawTextW(
                    mem,
                    label,
                    -1,
                    &raw mut qtr,
                    (4 | 32) as u32,
                );
            }
        }
        // Divider + Quick Preview header
        MoveToEx(
            mem,
            (*st).rc_inspector.left,
            (*st).rc_insp_card.bottom,
            ptr::null_mut::<tagPOINT>(),
        );
        LineTo(mem, (*st).rc_inspector.right, (*st).rc_insp_card.bottom);
        SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
        SetTextColor(mem, g_theme.text_muted);
        let mut pv_hdr: [u16; 300] = [0; 300];
        let mut wpn: [u16; 200] = [0; 200];
        if (*st).preview_name[0] != 0 {
            gui_a2w(
                &raw mut (*st).preview_name as *mut i8,
                wpn.as_mut_ptr(),
                200,
            );
            let _ = swprintf!(
                &raw mut pv_hdr as *mut u16,
                300usize,
                wide!("PREVIEW: %s"),
                &raw mut wpn as *mut u16
            );
        } else {
            wcscpy(pv_hdr.as_mut_ptr(), wide!("QUICK PREVIEW"));
        }
        let mut pr: tagRECT = tagRECT {
            left: x0,
            top: (*st).rc_insp_card.bottom + gui_dpi(6),
            right: x1 - gui_dpi(74),
            bottom: (*st).rc_insp_card.bottom + gui_dpi(26),
        };
        DrawTextW(
            mem,
            pv_hdr.as_mut_ptr(),
            -1,
            &raw mut pr,
            (4 | 32 | 32768) as u32,
        );
    }
}

unsafe fn paint_status_bar(st: *mut MainState, mem: *mut HDC__, _part: &tagRECT) {
    let cw: i32 = (*st).rc_status.right;
    // 6. Bottom Status Bar
    FillRect(mem, &raw mut (*st).rc_status, g_theme.br_surface);
    MoveToEx(mem, 0, (*st).rc_status.top, ptr::null_mut::<tagPOINT>());
    LineTo(mem, cw, (*st).rc_status.top);
    SelectObject(mem, g_theme.font_ui_small.cast::<c_void>());
    SetTextColor(mem, g_theme.text_secondary);
    let mut sleft: [u16; 256] = [0; 256];
    let mut sright: [u16; 160] = [0; 160];
    let scnt: i32 = SendMessageW((*st).h_list, (4096 + 50) as u32, 0usize, 0isize) as u32 as i32;
    if (*st).upd_check_busy && (*st).upd_state == 0 {
        wcscpy(
            sleft.as_mut_ptr(),
            wide!("  Checking for updates on GitHub..."),
        );
    } else if (*st).in_archive {
        let mut wfmt: [u16; 32] = [0; 32];
        let mut wr: [u16; 32] = [0; 32];
        let mut wa: [u16; 32] = [0; 32];
        gui_a2w(
            &raw mut (*st).listing.format_detail as *mut i8,
            wfmt.as_mut_ptr(),
            32,
        );
        gui_format_size((*st).listing.total_raw_bytes, wr.as_mut_ptr(), 32usize);
        gui_format_size((*st).listing.archive_bytes, wa.as_mut_ptr(), 32usize);
        let _ = swprintf!(
            &raw mut sleft as *mut u16,
            256usize,
            wide!("  %s  |  %zu visible  |  %d selected  |  Archive: %s -> %s"),
            &raw mut wfmt as *mut u16,
            (*st).n_rows,
            scnt,
            &raw mut wr as *mut u16,
            &raw mut wa as *mut u16
        );
    } else {
        let _ = swprintf!(&raw mut sleft as *mut u16, 256usize, wide!("  %zu items  |  %d selected  |  Drop files to pack or open a .kram / .krm / .zip / .rar / .arj / .iso file"), (*st).n_rows, scnt);
    }
    let (modern_menu, classic_menu) = gui_shell_explorer_menus();
    let menu_st: *mut u16 = if (*st).shell_busy {
        wide!("Updating...")
    } else {
        if modern_menu && classic_menu {
            wide!("Active")
        } else {
            if modern_menu {
                wide!("Win11 Only")
            } else {
                if classic_menu {
                    wide!("Classic Only")
                } else {
                    wide!("Not Installed")
                }
            }
        }
    };
    let _ = swprintf!(
        &raw mut sright as *mut u16,
        160usize,
        wide!("Explorer Menu: %s   |   Theme: %s (%s)  "),
        menu_st,
        gui_theme_mode_label(g_theme_mode),
        if g_theme.is_dark as i32 != 0 {
            wide!("Dark")
        } else {
            wide!("Light")
        }
    );
    let mut slr: tagRECT = tagRECT {
        left: 0,
        top: (*st).rc_status.top,
        right: cw - gui_dpi(360),
        bottom: (*st).rc_status.bottom,
    };
    let mut srr: tagRECT = tagRECT {
        left: cw - gui_dpi(360),
        top: (*st).rc_status.top,
        right: cw,
        bottom: (*st).rc_status.bottom,
    };
    DrawTextW(
        mem,
        sleft.as_mut_ptr(),
        -1,
        &raw mut slr,
        (4 | 32 | 32768 | 2048) as u32,
    );
    DrawTextW(
        mem,
        sright.as_mut_ptr(),
        -1,
        &raw mut srr,
        (2 | 4 | 32 | 2048) as u32,
    );
}

// Fill one cell and write its text between `left` and `right`
unsafe fn draw_list_text(
    hdc: *mut HDC__,
    cell: *mut tagRECT,
    left: i32,
    right: i32,
    text: *mut u16,
    flags: u32,
) {
    let len: usize = wcslen(text);
    // DrawTextW takes several times as long. Plain letters look exactly the same when they are
    // placed by the font's own spacing, unless the text has to end before the edge of the cell.
    if (0..len).all(|i| (32..127).contains(&*text.add(i))) {
        let mut dx: [i32; 300] = [0; 300];
        let mut place: tagGCP_RESULTSW = unsafe { core::mem::zeroed() };
        place.lStructSize = size_of::<tagGCP_RESULTSW>() as u32;
        place.lpDx = dx.as_mut_ptr();
        place.nGlyphs = dx.len() as u32;
        let size: u32 = GetCharacterPlacementW(hdc, text, len as i32, 0, &raw mut place, 8);
        let (w, h) = ((size & 65535) as i32, (size >> 16) as i32);
        if (size != 0 || len == 0) && (w <= right - left || right == (*cell).right) {
            let x: i32 = if flags & 2 != 0 { right - w } else { left };
            let y: i32 = (*cell).top + ((*cell).bottom - (*cell).top - h) / 2;
            // Opaque and clipped: background and text in one call
            ExtTextOutW(hdc, x, y, 2 | 4, cell, text, len as u32, place.lpDx);
            return;
        }
    }
    ExtTextOutW(hdc, 0, 0, 2, cell, text, 0, ptr::null_mut::<i32>());
    let mut tr: tagRECT = tagRECT {
        left,
        right,
        ..*cell
    };
    DrawTextW(hdc, text, len as i32, &raw mut tr, flags);
}

// Custom-Drawn ListView Rows (Icons + Inline Visual Compression Ratio Bars!)
// The whole row is drawn here. Asking and answering cell by cell took most of the time.
unsafe fn draw_list_row(
    st: *mut MainState,
    hdc: *mut HDC__,
    idx: usize,
    rc: &tagRECT,
    sel: bool,
    focus: bool,
) {
    // The list also asks for a row next to the repainted part, and with an empty rectangle
    // when it only measures a row
    let mut part: tagRECT = unsafe { core::mem::zeroed() };
    GetClipBox(hdc, &raw mut part);
    if !overlaps(rc, &part) {
        return;
    }
    let r: *mut ViewRow = (*st).rows.wrapping_add(idx);
    let is_dir: bool = (*r).kind == ROW_DIR || (*r).kind == ROW_PARENT;
    let bg: u32 = if sel {
        g_theme.bg_selected
    } else if idx & 1 != 0 {
        g_theme.bg_list_alt
    } else {
        g_theme.bg_list
    };
    let name_color: u32 = if (*r).kind == ROW_ARCHIVE {
        g_theme.accent
    } else {
        g_theme.text_primary
    };
    let old_font: *mut c_void = SelectObject(hdc, g_theme.font_ui.cast::<c_void>());
    SetBkMode(hdc, 2);
    SetBkColor(hdc, bg);
    for i in 0..7 {
        let mut cell: tagRECT = tagRECT {
            left: rc.left + (*st).list_cols[i as usize].left,
            top: rc.top,
            right: rc.left + (*st).list_cols[i as usize].right,
            bottom: rc.bottom,
        };
        if !overlaps(&cell, &part) {
            continue;
        }
        let mut text: [u16; 300] = [0; 300];
        let mut item: tagLVITEMW = unsafe { core::mem::zeroed() };
        item.mask = 1;
        item.iItem = idx as i32;
        item.iSubItem = i;
        item.pszText = text.as_mut_ptr();
        item.cchTextMax = text.len() as i32;
        list_cell(st, &mut item);
        if i == 0 {
            // Crisp vector icon + name, cut off where the next column starts
            SelectObject(
                hdc,
                (if (*r).kind == ROW_ARCHIVE || (*r).kind == ROW_DIR {
                    g_theme.font_ui_bold
                } else {
                    g_theme.font_ui
                })
                .cast::<c_void>(),
            );
            SetTextColor(hdc, name_color);
            let (left, right) = (cell.left + gui_dpi(34), cell.right);
            draw_list_text(hdc, &raw mut cell, left, right, text.as_mut_ptr(), 4 | 32 | 2048);
            let mut col: u32 = g_theme.warning;
            let icon: i32 = match (*r).kind {
                ROW_PARENT => VICON_FOLDER_UP,
                ROW_DIR => VICON_FOLDER,
                ROW_ARCHIVE => {
                    col = gui_color_for_archive((*r).name);
                    VICON_ARCHIVE
                }
                _ => gui_icon_for_filename((*r).name, &raw mut col),
            };
            gui_draw_vector_icon(
                hdc,
                cell.left + gui_dpi(17),
                (cell.top + cell.bottom) / 2,
                gui_dpi(16),
                icon,
                col,
            );
            SelectObject(hdc, g_theme.font_ui.cast::<c_void>());
        } else if i == 4 && (*r).is_archive_entry && !is_dir {
            // Inline Color-Coded Visual Ratio Bar!
            let ratio: f64 = if (*r).raw_size != 0 {
                100.0f64 * (*r).packed_size as f64 / (*r).raw_size as f64
            } else {
                0.0f64
            };
            let saved: f64 = 100.0f64 - ratio;
            let bcol: u32 = if saved >= 60.0f64 {
                g_theme.success
            } else if saved >= 30.0f64 {
                g_theme.info
            } else {
                g_theme.warning
            };
            let bar_w: i32 = gui_dpi(48);
            let by: i32 = (cell.top + cell.bottom - gui_dpi(8)) / 2;
            let mut track: tagRECT = tagRECT {
                left: cell.left + gui_dpi(6),
                top: by,
                right: cell.left + gui_dpi(6) + bar_w,
                bottom: by + gui_dpi(8),
            };
            let mut fw: i32 = ((bar_w - 2) as f64 * (ratio / 100.0f64).clamp(0.0f64, 1.0f64)) as i32;
            if fw < 3 && (*r).packed_size > 0u64 {
                fw = 3;
            }
            SelectObject(hdc, g_theme.font_ui_small.cast::<c_void>());
            SetTextColor(hdc, bcol);
            let left: i32 = track.right + gui_dpi(6);
            let right: i32 = cell.right - gui_dpi(4);
            draw_list_text(hdc, &raw mut cell, left, right, text.as_mut_ptr(), 4 | 32);
            gui_draw_ratio_bar(hdc, &raw mut track, fw, bcol, bg);
            SelectObject(hdc, g_theme.font_ui.cast::<c_void>());
        } else {
            // Margins and dots like the list control's own cells
            SetTextColor(
                hdc,
                if i == 4 {
                    name_color
                } else if sel {
                    g_theme.text_primary
                } else {
                    g_theme.text_secondary
                },
            );
            let align: u32 = if i == 2 || i == 3 { 2 } else { 0 };
            let left: i32 = cell.left + 6;
            let right: i32 = cell.right - if align != 0 { 8 } else { 6 };
            let flags: u32 = align | 4 | 32 | 2048 | 32768;
            draw_list_text(hdc, &raw mut cell, left, right, text.as_mut_ptr(), flags);
        }
    }
    if sel {
        let mut bar: tagRECT = tagRECT {
            left: rc.left,
            top: rc.top + 1,
            right: rc.left + gui_dpi(3),
            bottom: rc.bottom - 1,
        };
        gui_fill_rect(hdc, &raw mut bar, g_theme.accent);
    }
    if focus {
        let mut frame: tagRECT = tagRECT {
            left: rc.left + 1,
            top: rc.top + 1,
            right: rc.right - 1,
            bottom: rc.bottom - 1,
        };
        SetTextColor(hdc, name_color);
        SetBkColor(hdc, 0xFFFFFF);
        DrawFocusRect(hdc, &raw mut frame);
    }
    SelectObject(hdc, old_font);
}

unsafe fn handle_lv_customdraw(st: *mut MainState, cd: *mut tagNMLVCUSTOMDRAW) -> isize {
    let idx: usize = (*cd).nmcd.dwItemSpec;
    match (*cd).nmcd.dwDrawStage {
        1u32 => {
            // Users can drag the columns to another order
            for i in 0..7 {
                let col: *mut tagRECT = &raw mut (*st).list_cols[i];
                SendMessageW((*st).h_header, (4608 + 7) as u32, i, col as isize);
            }
            32isize
        }
        case_val if case_val == (65536 | 1) as u32 && idx < (*st).n_rows => {
            let state: isize = SendMessageW((*st).h_list, (4096 + 44) as u32, idx, 3isize);
            // Windows hides the frame around the current row until the keyboard is used
            let focus: bool = state & 1 != 0
                && GetFocus() == (*st).h_list
                && SendMessageW((*st).h_list, WM_QUERYUISTATE, 0, 0) & 1 == 0;
            let sel: bool = state & 2 != 0;
            draw_list_row(st, (*cd).nmcd.hdc, idx, &(*cd).nmcd.rc, sel, focus);
            4isize
        }
        _ => 0isize,
    }
}

unsafe fn menu_add_item(
    m: *mut HMENU__,
    pool: *mut MenuIconPool,
    flags: u32,
    id: u32,
    text: *mut u16,
    icon_id: i32,
    col: u32,
) {
    AppendMenuW(m, flags, id as usize, text);
    if icon_id > 0 && flags & 8u32 == 0 && !pool.is_null() && (*pool).count < 24 {
        let mut msz: i32 = GetSystemMetrics(49);
        if msz < 16 {
            msz = gui_dpi(16);
        }
        let hb: *mut HBITMAP__ = gui_icon_create_menu_bitmap(icon_id, msz, col);
        if !hb.is_null() {
            let mut mii: tagMENUITEMINFOW = unsafe { core::mem::zeroed() };
            memset(
                &raw mut mii as *mut c_void,
                0,
                size_of::<tagMENUITEMINFOW>(),
            );
            mii.cbSize = size_of::<tagMENUITEMINFOW>() as u32;
            mii.fMask = 128u32;
            mii.hbmpItem = hb;
            SetMenuItemInfoW(m, id, 0, &raw mut mii);
            *(&raw mut (*pool).bmps as *mut *mut HBITMAP__).wrapping_offset(
                ({
                    let before = (*pool).count;
                    (*pool).count += 1;
                    before
                }) as isize,
            ) = hb;
        }
    }
}

unsafe fn menu_pool_free(pool: *mut MenuIconPool) {
    {
        let mut i: i32 = 0;
        while i < (*pool).count {
            if !(*(&raw mut (*pool).bmps as *mut *mut HBITMAP__).wrapping_offset(i as isize))
                .is_null()
            {
                DeleteObject(
                    (*(&raw mut (*pool).bmps as *mut *mut HBITMAP__).wrapping_offset(i as isize))
                        .cast::<c_void>(),
                );
            }
            i += 1;
        }
    }
    (*pool).count = 0;
}

unsafe fn show_menubar_popup(st: *mut MainState, tab_idx: i32) {
    let m: *mut HMENU__ = CreatePopupMenu();
    let mut pool: MenuIconPool = unsafe { core::mem::zeroed() };
    if tab_idx == 0 {
        // File
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_OPEN_ARCHIVE as u32,
            wide!("Open Archive...\tCtrl+O"),
            VICON_FOLDER,
            g_theme.warning,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_ADD_ARCHIVE as u32,
            wide!("New / Add to Archive...\tCtrl+N"),
            VICON_ADD,
            g_theme.accent,
        );
        AppendMenuW(m, 2048u32, 0usize, ptr::null_mut::<u16>());
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_EXTRACT_TO as u32,
            wide!("Extract Archive To...\tCtrl+E"),
            VICON_EXTRACT,
            g_theme.success,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_CONVERT_ARC as u32,
            wide!("Convert / Shrink Archive..."),
            VICON_CONVERT,
            g_theme.badge_krm,
        );
        AppendMenuW(m, 2048u32, 0usize, ptr::null_mut::<u16>());
        AppendMenuW(m, 0u32, IDM_EXIT as usize, wide!("Exit\tAlt+F4"));
    } else if tab_idx == 1 {
        // Commands
        let mut qk_lbl: [u16; 64] = [0; 64];
        let _ = swprintf!(
            &raw mut qk_lbl as *mut u16,
            64usize,
            wide!("Quick Compress to %s"),
            gui_kram_ext_w()
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_ADD_ARCHIVE as u32,
            wide!("Add to Archive..."),
            VICON_ADD,
            g_theme.accent,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_QUICK_KRM as u32,
            qk_lbl.as_mut_ptr(),
            VICON_ARCHIVE,
            g_theme.badge_krm,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_QUICK_ZIP as u32,
            wide!("Quick Compress to .zip"),
            VICON_ARCHIVE,
            g_theme.badge_zip,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_QUICK_RAR as u32,
            wide!("Quick Compress to .rar (RAR5)"),
            VICON_ARCHIVE,
            g_theme.badge_rar,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_QUICK_ARJ as u32,
            wide!("Quick Compress to .arj"),
            VICON_ARCHIVE,
            g_theme.badge_arj,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0,
            IDM_QUICK_ISO as u32,
            wide!("Create ISO disc image"),
            VICON_ARCHIVE,
            gui_format_color(ARC_FMT_ISO),
        );
        AppendMenuW(m, 2048u32, 0usize, ptr::null_mut::<u16>());
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_EXTRACT_HERE as u32,
            wide!("Extract Here"),
            VICON_EXTRACT,
            g_theme.success,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_EXTRACT_SUB as u32,
            wide!("Extract to Subfolder\\"),
            VICON_EXTRACT,
            g_theme.success,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_TEST_ARCHIVE as u32,
            wide!("Test Integrity\tCtrl+T"),
            VICON_TEST,
            g_theme.info,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_QUICK_VIEW as u32,
            wide!("Quick View File\tF3"),
            VICON_VIEW,
            g_theme.text_primary,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_ARCHIVE_INFO as u32,
            wide!("Archive Info & Buckets"),
            VICON_INFO,
            g_theme.info,
        );
    } else if tab_idx == 2 {
        // View
        AppendMenuW(
            m,
            (if (*st).show_sidebar { 8 } else { 0 }) as u32,
            IDM_TOGGLE_SIDEBAR as usize,
            wide!("Show Places Sidebar"),
        );
        AppendMenuW(
            m,
            (if (*st).show_inspector { 8 } else { 0 }) as u32,
            IDM_TOGGLE_INSPECTOR as usize,
            wide!("Show Inspector & Preview\tCtrl+I"),
        );
        AppendMenuW(m, 2048u32, 0usize, ptr::null_mut::<u16>());
        menu_add_item(
            m,
            &raw mut pool,
            (if g_theme_mode == GUI_THEME_SYSTEM {
                8
            } else {
                0
            }) as u32,
            IDM_THEME_SYSTEM as u32,
            wide!("Theme: System (Auto)"),
            VICON_THEME,
            g_theme.accent,
        );
        menu_add_item(
            m,
            &raw mut pool,
            (if g_theme_mode == GUI_THEME_LIGHT {
                8
            } else {
                0
            }) as u32,
            IDM_THEME_LIGHT as u32,
            wide!("Theme: Light"),
            VICON_THEME_LIGHT,
            g_theme.warning,
        );
        menu_add_item(
            m,
            &raw mut pool,
            (if g_theme_mode == GUI_THEME_DARK { 8 } else { 0 }) as u32,
            IDM_THEME_DARK as u32,
            wide!("Theme: Dark"),
            VICON_THEME_DARK,
            g_theme.badge_krm,
        );
        AppendMenuW(m, 2048u32, 0usize, ptr::null_mut::<u16>());
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_REFRESH as u32,
            wide!("Refresh\tF5"),
            VICON_REFRESH,
            g_theme.text_primary,
        );
    } else if tab_idx == 3 {
        // Tools
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_SETTINGS_SHELL as u32,
            wide!("Settings...\tCtrl+,"),
            VICON_SETTINGS,
            g_theme.accent,
        );
        AppendMenuW(m, 2048u32, 0usize, ptr::null_mut::<u16>());
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_SHELL_REGISTER as u32,
            wide!("Install Windows Explorer Context Menus"),
            VICON_CHECK_CIRCLE,
            g_theme.success,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_SHELL_UNREGISTER as u32,
            wide!("Remove Windows Explorer Context Menus"),
            VICON_ERROR_CIRCLE,
            g_theme.danger,
        );
    } else {
        let upd_busy: bool = (*st).upd_check_busy || (*st).upd_state == 1 || (*st).upd_state == 3;
        let upd_lbl: *mut u16 = if (*st).upd_state == 3 {
            wide!("Installing Update...")
        } else {
            if (*st).upd_state == 1 {
                wide!("Downloading Update...")
            } else {
                if (*st).upd_check_busy {
                    wide!("Checking for Updates...")
                } else {
                    wide!("Check for Updates...")
                }
            }
        };
        menu_add_item(
            m,
            &raw mut pool,
            (if upd_busy { 1 } else { 0 }) as u32,
            IDM_CHECK_UPDATES as u32,
            upd_lbl,
            VICON_REFRESH,
            if upd_busy {
                g_theme.text_muted
            } else {
                g_theme.accent
            },
        );
        AppendMenuW(m, 2048u32, 0usize, ptr::null_mut::<u16>());
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_ABOUT as u32,
            wide!("About KRAM..."),
            VICON_KRAM_MARK,
            g_theme.accent,
        );
    }
    let mut pt: tagPOINT = tagPOINT {
        x: (*(&raw mut (*st).menu_tabs as *mut MenuTab).wrapping_offset(tab_idx as isize))
            .rc
            .left,
        y: (*(&raw mut (*st).menu_tabs as *mut MenuTab).wrapping_offset(tab_idx as isize))
            .rc
            .bottom,
    };
    ClientToScreen((*st).hwnd, &raw mut pt);
    TrackPopupMenuEx(
        m,
        0,
        pt.x,
        pt.y,
        (*st).hwnd,
        ptr::null_mut::<tagTPMPARAMS>(),
    );
    DestroyMenu(m);
    menu_pool_free(&raw mut pool);
}

unsafe fn show_list_context_menu(st: *mut MainState, screen_pt: tagPOINT) {
    let m: *mut HMENU__ = CreatePopupMenu();
    let mut pool: MenuIconPool = unsafe { core::mem::zeroed() };
    let mut arc_path: [i8; 4096] = [0; 4096];
    let has_arc: bool = get_active_archive_path(st, arc_path.as_mut_ptr(), size_of::<[i8; 4096]>());
    let sel: i32 = SendMessageW((*st).h_list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED) as i32;
    if (*st).in_archive {
        if sel >= 0
            && (sel as usize) < (*st).n_rows
            && (*(*st).rows.wrapping_offset(sel as isize)).kind != ROW_DIR
            && (*(*st).rows.wrapping_offset(sel as isize)).kind != ROW_PARENT
        {
            menu_add_item(
                m,
                &raw mut pool,
                0u32,
                IDM_QUICK_VIEW as u32,
                wide!("Quick View File"),
                VICON_VIEW,
                g_theme.text_primary,
            );
            AppendMenuW(m, 2048u32, 0usize, ptr::null_mut::<u16>());
        }
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_EXTRACT_TO as u32,
            wide!("Extract Archive To..."),
            VICON_EXTRACT,
            g_theme.success,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_EXTRACT_HERE as u32,
            wide!("Extract Here"),
            VICON_EXTRACT,
            g_theme.success,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_EXTRACT_SUB as u32,
            wide!("Extract to Subfolder\\"),
            VICON_EXTRACT,
            g_theme.success,
        );
        AppendMenuW(m, 2048u32, 0usize, ptr::null_mut::<u16>());
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_TEST_ARCHIVE as u32,
            wide!("Test Integrity"),
            VICON_TEST,
            g_theme.info,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_CONVERT_ARC as u32,
            wide!("Convert / Shrink Archive..."),
            VICON_CONVERT,
            g_theme.badge_krm,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_ARCHIVE_INFO as u32,
            wide!("Archive Info & Buckets"),
            VICON_INFO,
            g_theme.info,
        );
    } else {
        if sel >= 0 {
            menu_add_item(
                m,
                &raw mut pool,
                0u32,
                IDM_OPEN_ITEM as u32,
                wide!("Open"),
                VICON_FOLDER,
                g_theme.warning,
            );
            if (sel as usize) < (*st).n_rows
                && (*(*st).rows.wrapping_offset(sel as isize)).kind != ROW_DIR
                && (*(*st).rows.wrapping_offset(sel as isize)).kind != ROW_PARENT
            {
                menu_add_item(
                    m,
                    &raw mut pool,
                    0u32,
                    IDM_QUICK_VIEW as u32,
                    wide!("Quick View"),
                    VICON_VIEW,
                    g_theme.text_primary,
                );
            }
            AppendMenuW(m, 2048u32, 0usize, ptr::null_mut::<u16>());
        }
        if has_arc {
            let mut conv_lbl: [u16; 64] = [0; 64];
            let _ = swprintf!(
                &raw mut conv_lbl as *mut u16,
                64usize,
                wide!("Convert / Shrink to %s..."),
                gui_kram_ext_w()
            );
            menu_add_item(
                m,
                &raw mut pool,
                0u32,
                IDM_EXTRACT_TO as u32,
                wide!("Extract files..."),
                VICON_EXTRACT,
                g_theme.success,
            );
            menu_add_item(
                m,
                &raw mut pool,
                0u32,
                IDM_EXTRACT_HERE as u32,
                wide!("Extract Here"),
                VICON_EXTRACT,
                g_theme.success,
            );
            menu_add_item(
                m,
                &raw mut pool,
                0u32,
                IDM_EXTRACT_SUB as u32,
                wide!("Extract to Subfolder\\"),
                VICON_EXTRACT,
                g_theme.success,
            );
            menu_add_item(
                m,
                &raw mut pool,
                0u32,
                IDM_TEST_ARCHIVE as u32,
                wide!("Test Archive Integrity"),
                VICON_TEST,
                g_theme.info,
            );
            menu_add_item(
                m,
                &raw mut pool,
                0u32,
                IDM_CONVERT_ARC as u32,
                conv_lbl.as_mut_ptr(),
                VICON_CONVERT,
                g_theme.badge_krm,
            );
            AppendMenuW(m, 2048u32, 0usize, ptr::null_mut::<u16>());
        }
        let mut pack_lbl: [u16; 64] = [0; 64];
        let _ = swprintf!(
            &raw mut pack_lbl as *mut u16,
            64usize,
            wide!("Compress to %s"),
            gui_kram_ext_w()
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_ADD_ARCHIVE as u32,
            wide!("Add to Archive..."),
            VICON_ADD,
            g_theme.accent,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_QUICK_KRM as u32,
            pack_lbl.as_mut_ptr(),
            VICON_ARCHIVE,
            g_theme.badge_krm,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_QUICK_ZIP as u32,
            wide!("Compress to .zip"),
            VICON_ARCHIVE,
            g_theme.badge_zip,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_QUICK_RAR as u32,
            wide!("Compress to .rar (RAR5)"),
            VICON_ARCHIVE,
            g_theme.badge_rar,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0u32,
            IDM_QUICK_ARJ as u32,
            wide!("Compress to .arj"),
            VICON_ARCHIVE,
            g_theme.badge_arj,
        );
        menu_add_item(
            m,
            &raw mut pool,
            0,
            IDM_QUICK_ISO as u32,
            wide!("Create ISO disc image"),
            VICON_ARCHIVE,
            gui_format_color(ARC_FMT_ISO),
        );
    }
    TrackPopupMenuEx(
        m,
        0,
        screen_pt.x,
        screen_pt.y,
        (*st).hwnd,
        ptr::null_mut::<tagTPMPARAMS>(),
    );
    DestroyMenu(m);
    menu_pool_free(&raw mut pool);
}

// Main Window Procedure
unsafe fn activate_selected_row(st: *mut MainState) {
    let sel: i32 = SendMessageW((*st).h_list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED) as i32;
    if sel < 0 || sel as usize >= (*st).n_rows {
        return;
    }
    let r: *mut ViewRow = (*st).rows.wrapping_offset(sel as isize);
    if (*r).kind == ROW_PARENT {
        nav_up(st);
    } else if (*r).kind == ROW_DIR {
        if (*st).in_archive {
            snprintf!(
                &raw mut (*st).arc_subdir as *mut i8,
                size_of::<[i8; 4096]>(),
                cstr!("%s"),
                (*r).full_path
            );
            reload_view(st);
        } else {
            nav_open_dir(st, (*r).full_path, true);
        }
    } else if (*r).kind == ROW_ARCHIVE && !(*st).in_archive {
        nav_open_archive(st, (*r).full_path, true);
    } else if (*st).in_archive {
        action_quick_view_selected(st);
    } else {
        gui_shell_open((*st).hwnd, (*r).full_path);
    }
}

unsafe fn handle_command(st: *mut MainState, id: i32) {
    'choice1: {
        match id {
            IDM_OPEN_ARCHIVE => {
                let mut fbuf: [u16; 520] = [0; 520];
                let mut ofn: tagOFNW = unsafe { core::mem::zeroed() };
                ofn.lStructSize = size_of::<tagOFNW>() as u32;
                ofn.hwndOwner = (*st).hwnd;
                ofn.lpstrFilter = wide!("All Supported Archives (*.kram;*.krm;*.zip;*.z01;*.rar;*.r00;*.arj;*.a01;*.iso;*.001)\0*.kram;*.krm;*.zip;*.z01;*.rar;*.r00;*.arj;*.a01;*.iso;*.001\0KRAM (*.kram;*.krm;*.001)\0*.kram;*.krm;*.001\0ZIP (*.zip;*.z01;*.001)\0*.zip;*.z01;*.001\0RAR (*.rar;*.r00;*.001)\0*.rar;*.r00;*.001\0ARJ (*.arj;*.a01;*.001)\0*.arj;*.a01;*.001\0ISO disc image (*.iso)\0*.iso\0All Files (*.*)\0*.*\0");
                ofn.lpstrFile = fbuf.as_mut_ptr();
                ofn.nMaxFile = (MAX_PATH * 2) as u32;
                ofn.Flags = (524288 | 4096 | 2048) as u32;
                if GetOpenFileNameW(&raw mut ofn) != 0 {
                    let mut p: [i8; 4096] = [0; 4096];
                    gui_w2a(
                        fbuf.as_mut_ptr(),
                        p.as_mut_ptr(),
                        size_of::<[i8; 4096]>() as i32,
                    );
                    nav_open_archive(st, p.as_mut_ptr(), true);
                }
            }
            IDM_ADD_ARCHIVE | IDM_QUICK_KRM | IDM_QUICK_ZIP | IDM_QUICK_RAR | IDM_QUICK_ARJ
            | IDM_QUICK_ISO => {
                let selected: usize =
                    SendMessageW((*st).h_list, (4096 + 50) as u32, 0usize, 0isize) as u32 as usize;
                let paths: *mut *mut i8 = calloc(
                    if selected != 0 { selected } else { 1usize },
                    size_of::<*mut i8>(),
                )
                .cast::<*mut i8>();
                if paths.is_null() {
                    gui_msgbox(
                        (*st).hwnd,
                        wide!("Not enough memory to collect the selection."),
                        wide!("KRAM"),
                        16u32,
                    );
                    break 'choice1;
                }
                let mut n: usize = collect_selected_disk_paths(st, paths, selected);
                if n == 0usize {
                    if (*st).in_archive {
                        free(paths.cast::<c_void>());
                        gui_msgbox((*st).hwnd, wide!("Navigate to a disk folder (or drop files here) to create a new archive."), wide!("KRAM"), 64u32);
                        break 'choice1;
                    }
                    *paths = &raw mut (*st).cur_dir as *mut i8;
                    n = 1usize;
                }
                let dfmt = match id {
                    IDM_QUICK_ZIP => ARC_FMT_ZIP,
                    IDM_QUICK_RAR => ARC_FMT_RAR,
                    IDM_QUICK_ARJ => ARC_FMT_ARJ,
                    IDM_QUICK_ISO => ARC_FMT_ISO,
                    _ => ARC_FMT_KRM,
                };
                action_pack_paths((*st).hwnd, paths, n, dfmt, id != IDM_ADD_ARCHIVE);
                free(paths.cast::<c_void>());
                reload_view(st);
            }
            IDM_EXTRACT_TO | IDM_EXTRACT_HERE | IDM_EXTRACT_SUB => {
                let mut arc: [i8; 4096] = [0; 4096];
                if !get_active_archive_path(st, arc.as_mut_ptr(), size_of::<[i8; 4096]>()) {
                    gui_msgbox(
                        (*st).hwnd,
                        wide!(
                            "Open or select a .kram, .krm, .zip, .rar, .arj, or .iso file first."
                        ),
                        wide!("KRAM"),
                        64u32,
                    );
                    break 'choice1;
                }
                let mk: i32 = if id == IDM_EXTRACT_HERE {
                    1
                } else {
                    if id == IDM_EXTRACT_SUB {
                        2
                    } else {
                        0
                    }
                };
                action_extract_archive((*st).hwnd, arc.as_mut_ptr(), mk);
                if !(*st).in_archive {
                    reload_view(st);
                }
            }
            IDM_TEST_ARCHIVE => {
                let mut arc: [i8; 4096] = [0; 4096];
                if !get_active_archive_path(st, arc.as_mut_ptr(), size_of::<[i8; 4096]>()) {
                    gui_msgbox(
                        (*st).hwnd,
                        wide!("Open or select an archive to verify."),
                        wide!("KRAM"),
                        64u32,
                    );
                    break 'choice1;
                }
                action_verify_archive((*st).hwnd, arc.as_mut_ptr());
            }
            IDM_QUICK_VIEW => {
                action_quick_view_selected(st);
            }
            IDM_CONVERT_ARC => {
                let mut arc: [i8; 4096] = [0; 4096];
                if !get_active_archive_path(st, arc.as_mut_ptr(), size_of::<[i8; 4096]>()) {
                    gui_msgbox(
                        (*st).hwnd,
                        wide!("Open or select an archive to convert."),
                        wide!("KRAM"),
                        64u32,
                    );
                    break 'choice1;
                }
                action_convert_archive((*st).hwnd, arc.as_mut_ptr(), false);
                if !(*st).in_archive {
                    reload_view(st);
                }
            }
            IDM_ARCHIVE_INFO => {
                let mut arc: [i8; 4096] = [0; 4096];
                if !get_active_archive_path(st, arc.as_mut_ptr(), size_of::<[i8; 4096]>()) {
                    gui_msgbox(
                        (*st).hwnd,
                        wide!("Open or select an archive to inspect."),
                        wide!("KRAM"),
                        64u32,
                    );
                    break 'choice1;
                }
                if (*st).in_archive
                    && _stricmp(arc.as_mut_ptr(), &raw mut (*st).arc_path as *mut i8) == 0
                {
                    gui_show_info_dialog((*st).hwnd, arc.as_mut_ptr(), &raw mut (*st).listing);
                } else {
                    let mut tmp: KramArcListing = unsafe { core::mem::zeroed() };
                    if kram_arc_list(arc.as_mut_ptr(), &raw mut tmp) {
                        gui_show_info_dialog((*st).hwnd, arc.as_mut_ptr(), &raw mut tmp);
                        kram_arc_listing_free(&raw mut tmp);
                    }
                }
            }
            IDM_TOGGLE_SIDEBAR => {
                (*st).show_sidebar = !(*st).show_sidebar;
                {
                    let mut rc: tagRECT = unsafe { core::mem::zeroed() };
                    GetClientRect((*st).hwnd, &raw mut rc);
                    layout_main(st, rc.right, rc.bottom);
                    InvalidateRect((*st).hwnd, ptr::null_mut::<tagRECT>(), 1);
                }
            }
            IDM_TOGGLE_INSPECTOR => {
                (*st).show_inspector = !(*st).show_inspector;
                {
                    let mut rc: tagRECT = unsafe { core::mem::zeroed() };
                    GetClientRect((*st).hwnd, &raw mut rc);
                    layout_main(st, rc.right, rc.bottom);
                    update_live_preview(st);
                    InvalidateRect((*st).hwnd, ptr::null_mut::<tagRECT>(), 1);
                }
            }
            IDM_THEME_SYSTEM | IDM_THEME_LIGHT | IDM_THEME_DARK | IDM_THEME_CYCLE => {
                let mut nm: i32 = g_theme_mode;
                if id == IDM_THEME_SYSTEM {
                    nm = GUI_THEME_SYSTEM;
                } else if id == IDM_THEME_LIGHT {
                    nm = GUI_THEME_LIGHT;
                } else if id == IDM_THEME_DARK {
                    nm = GUI_THEME_DARK;
                } else {
                    nm = (g_theme_mode + 1) % 3;
                }
                gui_theme_save_pref(nm);
                gui_theme_apply_mode(nm, g_theme.dpi);
                gui_main_refresh_theme((*st).hwnd);
            }
            IDM_REFRESH => {
                if (*st).in_archive {
                    nav_open_archive(st, &raw mut (*st).arc_path as *mut i8, false);
                } else {
                    reload_view(st);
                }
            }
            IDM_SETTINGS_SHELL => {
                gui_show_settings_dialog((*st).hwnd, Some(gui_main_refresh_theme));
                InvalidateRect((*st).hwnd, ptr::null_mut::<tagRECT>(), 1);
            }
            IDM_SHELL_REGISTER | IDM_SHELL_UNREGISTER => {
                if !(*st).shell_busy {
                    let job: *mut MainShellJob =
                        calloc(1usize, size_of::<MainShellJob>()).cast::<MainShellJob>();
                    if !job.is_null() {
                        (*job).main_hwnd = (*st).hwnd;
                        (*job).is_register = id == IDM_SHELL_REGISTER;
                        (*st).shell_busy = true;
                        InvalidateRect((*st).hwnd, &raw mut (*st).rc_status, 0);
                        let ht: *mut c_void = CreateThread(
                            ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
                            0usize,
                            Some(main_shell_worker),
                            job.cast::<c_void>(),
                            0u32,
                            ptr::null_mut::<u32>(),
                        );
                        if !ht.is_null() {
                            CloseHandle(ht);
                        } else {
                            free(job.cast::<c_void>());
                            (*st).shell_busy = false;
                            InvalidateRect((*st).hwnd, &raw mut (*st).rc_status, 0);
                        }
                    }
                }
            }
            IDM_CHECK_UPDATES => {
                if (*st).upd_state == 2 && (*st).pending_upd_installer.is_empty() {
                    main_launch_pending_update(st);
                } else if (*st).upd_state == 2 {
                    (*st).upd_prompt_pending = true;
                    (*st).upd_prompt_shown = false;
                    PostMessageW((*st).hwnd, WM_KRAM_SHOW_UPDATE_PROMPT, 0usize, 0isize);
                } else if !(*st).upd_check_busy && (*st).upd_state == 0 {
                    gui_cancel_startup_update();
                    (*st).upd_check_busy = true;
                    InvalidateRect((*st).hwnd, &raw mut (*st).rc_status, 0);
                    let ht: *mut c_void = CreateThread(
                        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
                        0usize,
                        Some(manual_update_worker),
                        (*st).hwnd,
                        0u32,
                        ptr::null_mut::<u32>(),
                    );
                    if !ht.is_null() {
                        CloseHandle(ht);
                    } else {
                        (*st).upd_check_busy = false;
                        InvalidateRect((*st).hwnd, &raw mut (*st).rc_status, 0);
                    }
                }
            }
            IDM_ABOUT => {
                gui_show_about_dialog((*st).hwnd);
            }
            IDM_EXIT => {
                PostMessageW((*st).hwnd, 16u32, 0usize, 0isize);
            }
            IDM_OPEN_ITEM => {
                activate_selected_row(st);
            }
            IDM_NAV_BACK => {
                nav_back(st);
            }
            IDM_NAV_UP => {
                nav_up(st);
            }
            IDM_NAV_HOME => {
                let mut user: [i8; 4096] = [0; 4096];
                let user_len: u32 = GetEnvironmentVariableA(
                    cstr!("USERPROFILE"),
                    user.as_mut_ptr(),
                    size_of::<[i8; 4096]>() as u32,
                );
                if user_len != 0 && (user_len as usize) < size_of::<[i8; 4096]>() {
                    nav_open_dir(st, user.as_mut_ptr(), true);
                }
            }
            _ => {}
        }
    }
}

unsafe fn main_relayout_and_paint(st: *mut MainState) {
    if st.is_null() || IsWindow((*st).hwnd) == 0 {
        return;
    }
    let mut rc: tagRECT = unsafe { core::mem::zeroed() };
    GetClientRect((*st).hwnd, &raw mut rc);
    layout_main(st, rc.right, rc.bottom);
    InvalidateRect((*st).hwnd, ptr::null_mut::<tagRECT>(), 0);
}

unsafe fn main_launch_pending_update(st: *mut MainState) {
    if st.is_null() || (*st).upd_state != 2 {
        return;
    }
    if (*st).pending_upd_installer.is_empty() {
        // A user click opens only the project's release page. Never run unsigned files.
        let url = wide!("https://github.com/bommerts/KRAM-Archiver/releases/latest");
        if (ShellExecuteW(
            (*st).hwnd,
            wide!("open"),
            url,
            ptr::null_mut(),
            ptr::null_mut(),
            1,
        ) as isize)
            <= 32
        {
            gui_msgbox((*st).hwnd, url, wide!("KRAM releases"), 64);
        }
        return;
    }
    (*st).upd_state = 3;
    main_relayout_and_paint(st);
    UpdateWindow((*st).hwnd);
    let mut err: [i8; 256] = [0; 256];
    if gui_updater_launch_installer(
        &(*st).pending_upd_installer,
        err.as_mut_ptr(),
        size_of::<[i8; 256]>(),
    ) {
        gui_main_begin_update_exit((*st).hwnd);
    } else {
        clear_pending_update(st);
        main_relayout_and_paint(st);
        let mut we: [u16; 320] = [0; 320];
        gui_a2w(
            if err[0] != 0 {
                err.as_mut_ptr()
            } else {
                cstr!("Failed to launch update installer.")
            },
            we.as_mut_ptr(),
            320,
        );
        gui_msgbox((*st).hwnd, we.as_mut_ptr(), wide!("KRAM Updater"), 16u32);
    }
}

// Mark this window as exiting for an update so re-enabling it or destroying it
// never re-opens the update prompt or deletes the installer that was just started.
pub(crate) unsafe fn gui_main_begin_update_exit(owner: *mut HWND__) {
    if !g_main.is_null() && (*g_main).hwnd == owner {
        (*g_main).upd_state = 3;
        (*g_main).upd_prompt_pending = false;
        (*g_main).upd_prompt_shown = true;
        (*g_main).pending_upd_installer = PendingInstaller::EMPTY;
    }
    if !owner.is_null() {
        PostMessageW(owner, WM_CLOSE, 0usize, 0isize);
    }
}

unsafe fn clear_pending_update(st: *mut MainState) {
    (*st).pending_upd_installer.discard();
    (*st).pending_upd_installer = PendingInstaller::EMPTY;
    (*st).upd_prompt_pending = false;
    (*st).upd_automatic = false;
    (*st).upd_state = 0;
}

pub(crate) unsafe fn gui_cancel_startup_update() {
    STARTUP_CANCELLED.store(true, core::sync::atomic::Ordering::Relaxed);
    if !g_main.is_null() && (*g_main).upd_automatic && (*g_main).upd_state != 3 {
        clear_pending_update(g_main);
        main_relayout_and_paint(g_main);
    }
}

// Automatic updates were switched off. Nothing stays in the temporary folder, except
// an update the user asked for while this window still offers it.
pub(crate) unsafe fn gui_forget_automatic_updates() {
    gui_cancel_startup_update();
    if g_main.is_null() || (*g_main).pending_upd_installer.is_empty() {
        gui_updater_forget();
    }
}

// An empty installer is a release link. Only a verified download can prompt.
pub(crate) unsafe fn gui_main_notify_update_ready(
    main_hwnd: *mut HWND__,
    version: [u16; 64],
    installer: PendingInstaller,
    prompt: bool,
) {
    if g_main.is_null()
        || (*g_main).hwnd != main_hwnd
        || IsWindow(main_hwnd) == 0
        || version[0] == 0
        || (*g_main).upd_state == 3
    {
        installer.discard();
        return;
    }
    // The new offer uses the same file, so the old one must not delete it.
    (*g_main).pending_upd_installer = PendingInstaller::EMPTY;
    clear_pending_update(g_main);
    (*g_main).pending_upd_installer = installer;
    (*g_main).upd_state = 2;
    (*g_main).upd_prompt_pending = prompt && !installer.is_empty();
    (*g_main).upd_prompt_shown = !(*g_main).upd_prompt_pending;
    (*g_main).upd_version = version;
    main_relayout_and_paint(g_main);
    if (*g_main).upd_prompt_pending && IsWindowEnabled(main_hwnd) != 0 {
        PostMessageW(main_hwnd, WM_KRAM_SHOW_UPDATE_PROMPT, 0, 0);
    }
}

unsafe extern "C" fn main_wnd_proc(hwnd: *mut HWND__, msg: u32, wp: usize, lp: isize) -> isize {
    let st: *mut MainState = g_main;
    match msg {
        WM_CREATE => {
            (*st).hwnd = hwnd;
            (*st).show_sidebar = true;
            (*st).show_inspector = true;
            (*st).sort_col = 0;
            (*st).sort_asc = true;
            (*st).menu_hover = -1;
            (*st).tb_hover = -1;
            (*st).nav_hover = -1;
            (*st).sb_hover = -1;
            (*st).insp_quick_hover = -1;
            (*st).upd_hover = -1;
            (*st).menu_tabs[0].label = wide!("File");
            (*st).menu_tabs[1].label = wide!("Commands");
            (*st).menu_tabs[2].label = wide!("View");
            (*st).menu_tabs[3].label = wide!("Tools");
            (*st).menu_tabs[4].label = wide!("Help");
            let mut init_tb: [TbBtn; 9] = [
                TbBtn {
                    id: IDM_ADD_ARCHIVE,
                    icon: VICON_ADD,
                    label: wide!("Add"),
                    right_align: false,
                    rc: unsafe { core::mem::zeroed() },
                },
                TbBtn {
                    id: IDM_EXTRACT_TO,
                    icon: VICON_EXTRACT,
                    label: wide!("Extract"),
                    right_align: false,
                    rc: unsafe { core::mem::zeroed() },
                },
                TbBtn {
                    id: IDM_TEST_ARCHIVE,
                    icon: VICON_TEST,
                    label: wide!("Test"),
                    right_align: false,
                    rc: unsafe { core::mem::zeroed() },
                },
                TbBtn {
                    id: IDM_QUICK_VIEW,
                    icon: VICON_VIEW,
                    label: wide!("View"),
                    right_align: false,
                    rc: unsafe { core::mem::zeroed() },
                },
                TbBtn {
                    id: IDM_CONVERT_ARC,
                    icon: VICON_CONVERT,
                    label: wide!("Convert"),
                    right_align: false,
                    rc: unsafe { core::mem::zeroed() },
                },
                TbBtn {
                    id: IDM_ARCHIVE_INFO,
                    icon: VICON_INFO,
                    label: wide!("Info"),
                    right_align: false,
                    rc: unsafe { core::mem::zeroed() },
                },
                TbBtn {
                    id: IDM_TOGGLE_INSPECTOR,
                    icon: VICON_INSPECTOR,
                    label: wide!("Inspector"),
                    right_align: true,
                    rc: unsafe { core::mem::zeroed() },
                },
                TbBtn {
                    id: IDM_SETTINGS_SHELL,
                    icon: VICON_SETTINGS,
                    label: wide!("Settings"),
                    right_align: true,
                    rc: unsafe { core::mem::zeroed() },
                },
                TbBtn {
                    id: IDM_THEME_CYCLE,
                    icon: VICON_THEME,
                    label: wide!("Theme"),
                    right_align: true,
                    rc: unsafe { core::mem::zeroed() },
                },
            ];
            memcpy(
                &raw mut (*st).tb_btns as *mut TbBtn as *mut c_void,
                &raw mut init_tb as *mut TbBtn as *mut c_void,
                size_of::<[TbBtn; 9]>(),
            );
            (*st).tb_count = 9;
            SendMessageW(hwnd, 128u32, 1usize, g_hicon_big as isize);
            SendMessageW(hwnd, 128u32, 0usize, g_hicon_small as isize);
            DragAcceptFiles(hwnd, 1);
            // Address Bar & Live Filter (borderless inside smooth rounded containers)
            (*st).h_addr = CreateWindowExW(
                0u32,
                wide!("EDIT"),
                wide!(""),
                (1073741824 | 268435456 | 128) as u32,
                0,
                0,
                100,
                20,
                hwnd,
                IDC_ADDR_EDIT as isize as *mut HMENU__,
                g_hinst,
                ptr::null_mut::<c_void>(),
            );
            (*st).orig_addr_proc = core::mem::transmute::<
                isize,
                Option<unsafe extern "C" fn(*mut HWND__, u32, usize, isize) -> isize>,
            >(SetWindowLongPtrW(
                (*st).h_addr,
                -4,
                core::mem::transmute::<
                    Option<unsafe extern "C" fn(*mut HWND__, u32, usize, isize) -> isize>,
                    isize,
                >(Some(addr_sub_proc)),
            ));
            (*st).h_filter = CreateWindowExW(
                0u32,
                wide!("EDIT"),
                wide!(""),
                (1073741824 | 268435456 | 128) as u32,
                0,
                0,
                100,
                20,
                hwnd,
                IDC_FILTER_EDIT as isize as *mut HMENU__,
                g_hinst,
                ptr::null_mut::<c_void>(),
            );
            SendMessageW(
                (*st).h_filter,
                (5376 + 1) as u32,
                1usize,
                wide!("Filter files...") as isize,
            );
            // Main Report ListView
            (*st).h_list = CreateWindowExW(
                0u32,
                wide!("SysListView32"),
                wide!(""),
                1073741824 | 268435456 | 1 | 8 | LVS_OWNERDATA,
                0,
                0,
                100,
                100,
                hwnd,
                IDC_LISTVIEW as isize as *mut HMENU__,
                g_hinst,
                ptr::null_mut::<c_void>(),
            );
            SendMessageW((*st).h_list, LVM_SETUNICODEFORMAT, 1, 0);
            SendMessageW(
                (*st).h_list,
                (4096 + 54) as u32,
                0usize,
                (32 | 65536 | 16) as isize,
            );
            let mut cols: [ColumnSpec; 7] = [
                ColumnSpec {
                    name: wide!("Name"),
                    w: 200,
                    fmt: 0,
                },
                ColumnSpec {
                    name: wide!("Type"),
                    w: 58,
                    fmt: 0,
                },
                ColumnSpec {
                    name: wide!("Size"),
                    w: 72,
                    fmt: 1,
                },
                ColumnSpec {
                    name: wide!("Packed"),
                    w: 72,
                    fmt: 1,
                },
                ColumnSpec {
                    name: wide!("Ratio"),
                    w: 100,
                    fmt: 0,
                },
                ColumnSpec {
                    name: wide!("Method"),
                    w: 82,
                    fmt: 0,
                },
                ColumnSpec {
                    name: wide!("Checksum"),
                    w: 74,
                    fmt: 0,
                },
            ];
            for i in 0..7 {
                let mut c: tagLVCOLUMNW = unsafe { core::mem::zeroed() };
                c.mask = (4 | 2 | 1) as u32;
                c.pszText = (*(&raw mut cols as *mut ColumnSpec).wrapping_offset(i as isize)).name;
                c.cx = gui_dpi((*(&raw mut cols as *mut ColumnSpec).wrapping_offset(i as isize)).w);
                c.fmt = (*(&raw mut cols as *mut ColumnSpec).wrapping_offset(i as isize)).fmt;
                SendMessageW(
                    (*st).h_list,
                    (4096 + 97) as u32,
                    i as usize,
                    &raw mut c as isize,
                );
            }
            (*st).h_header =
                SendMessageW((*st).h_list, (4096 + 31) as u32, 0usize, 0isize) as *mut HWND__;
            if !(*st).h_header.is_null() {
                (*st).orig_header_proc = core::mem::transmute::<
                    isize,
                    Option<unsafe extern "C" fn(*mut HWND__, u32, usize, isize) -> isize>,
                >(SetWindowLongPtrW(
                    (*st).h_header,
                    -4,
                    core::mem::transmute::<
                        Option<unsafe extern "C" fn(*mut HWND__, u32, usize, isize) -> isize>,
                        isize,
                    >(Some(header_sub_proc)),
                ));
            }
            // Inspector Quick-Preview Edit & Pop-Out button
            (*st).h_preview = CreateWindowExW(
                0u32,
                wide!("EDIT"),
                wide!(""),
                (1073741824 | 268435456 | 8388608 | 2097152 | 4 | 2048 | 64) as u32,
                0,
                0,
                100,
                100,
                hwnd,
                IDC_PREVIEW_EDIT as isize as *mut HMENU__,
                g_hinst,
                ptr::null_mut::<c_void>(),
            );
            (*st).h_popout = CreateWindowExW(
                0u32,
                wide!("BUTTON"),
                wide!("Pop Out"),
                (1073741824 | 268435456 | 11) as u32,
                0,
                0,
                68,
                22,
                hwnd,
                IDC_POPOUT_BTN as isize as *mut HMENU__,
                g_hinst,
                ptr::null_mut::<c_void>(),
            );
            gui_main_refresh_theme(hwnd);
            // With automatic updates off this only clears away old update files.
            let hupd: *mut c_void = CreateThread(
                ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
                0usize,
                Some(startup_update_worker),
                hwnd.cast::<c_void>(),
                0u32,
                ptr::null_mut::<u32>(),
            );
            if !hupd.is_null() {
                CloseHandle(hupd);
            }
            return 0isize;
        }
        WM_KRAM_UPDATE_FOUND => {
            let ev = lp as *mut StartupUpdReady;
            if !ev.is_null() {
                if !(*ev).automatic || startup_update_allowed() {
                    if wp == 2 {
                        gui_main_notify_update_ready(
                            hwnd,
                            (*ev).version,
                            PendingInstaller::EMPTY,
                            false,
                        );
                    } else if wp == 1 && (*st).upd_state != 3 {
                        clear_pending_update(st);
                        (*st).upd_state = 1;
                        (*st).upd_version = (*ev).version;
                        main_relayout_and_paint(st);
                    }
                    (*st).upd_automatic = (*ev).automatic;
                }
                free(ev.cast());
            } else if wp == 0 && (*st).upd_state == 1 {
                clear_pending_update(st);
                main_relayout_and_paint(st);
            }
            return 0;
        }
        WM_KRAM_AUTO_UPDATE_READY => {
            let ev = lp as *mut StartupUpdReady;
            if !ev.is_null() {
                if startup_update_allowed() {
                    gui_main_notify_update_ready(hwnd, (*ev).version, (*ev).installer, true);
                    (*st).upd_automatic = true;
                } else {
                    (*ev).installer.discard();
                }
                free(ev.cast());
            }
            return 0;
        }
        WM_KRAM_SHOW_UPDATE_PROMPT => {
            if (*st).upd_prompt_pending
                && !(*st).upd_prompt_shown
                && (*st).upd_state == 2
                && !(*st).pending_upd_installer.is_empty()
                && IsWindowEnabled(hwnd) != 0
            {
                (*st).upd_prompt_pending = false;
                (*st).upd_prompt_shown = true;
                // The modal loop also dispatches worker results. Only launch the file offered.
                let offered = (*st).pending_upd_installer;
                if gui_show_update_prompt_dialog(hwnd, &raw mut (*st).upd_version as *mut u16)
                    && (*st).pending_upd_installer == offered
                {
                    main_launch_pending_update(st);
                }
            }
            return 0isize;
        }
        WM_KRAM_SHELL_DONE => {
            let ev: *mut MainShellEv = lp as *mut MainShellEv;
            if ev.is_null() {
                return 0isize;
            }
            (*st).shell_busy = false;
            gui_shell_check_menus_again();
            InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 1);
            if (*ev).is_register {
                if (*ev).ok {
                    if (*ev).err[0] != 0 {
                        let mut we: [u16; 256] = [0; 256];
                        gui_a2w(&raw mut (*ev).err as *mut i8, we.as_mut_ptr(), 256);
                        gui_msgbox(hwnd, we.as_mut_ptr(), wide!("KRAM Settings"), 48u32);
                    } else {
                        let mut sh: GuiShellStatus = unsafe { core::mem::zeroed() };
                        gui_shell_get_status(&raw mut sh);
                        let mut pending: [u16; 96] = [0; 96];
                        if !sh.krm_assoc {
                            wcscat(pending.as_mut_ptr(), wide!(".kram/.krm"));
                        }
                        if !sh.zip_assoc {
                            if pending[0] != 0 {
                                wcscat(pending.as_mut_ptr(), wide!(", "));
                            }
                            wcscat(pending.as_mut_ptr(), wide!(".zip"));
                        }
                        if !sh.rar_assoc {
                            if pending[0] != 0 {
                                wcscat(pending.as_mut_ptr(), wide!(", "));
                            }
                            wcscat(pending.as_mut_ptr(), wide!(".rar"));
                        }
                        if !sh.arj_assoc {
                            if pending[0] != 0 {
                                wcscat(pending.as_mut_ptr(), wide!(", "));
                            }
                            wcscat(pending.as_mut_ptr(), wide!(".arj"));
                        }
                        if pending[0] != 0 {
                            let mut msg: [u16; 512] = [0; 512];
                            let _ = swprintf!(&raw mut msg as *mut u16, 512usize, wide!("KRAM Explorer context menus & archive associations have been registered!\n\nWindows requires your confirmation in Default Apps to switch %s to KRAM.\n\nOpen Windows Default Apps for KRAM now?"), &raw mut pending as *mut u16);
                            if gui_msgbox(
                                hwnd,
                                msg.as_mut_ptr(),
                                wide!("KRAM Settings"),
                                (4 | 64) as u32,
                            ) == 6
                            {
                                gui_shell_open_default_apps(hwnd);
                            }
                        } else {
                            gui_msgbox(hwnd, wide!("KRAM Windows Explorer context menus & archive associations (.kram/.krm/.zip/.rar/.arj) installed!\n\nRight-click any file, folder, or archive in Explorer.\n(Installed for both the Windows 11 top-level menu and classic 'Show more options'.)"), wide!("KRAM Settings"), 64u32);
                        }
                    }
                } else {
                    let mut we: [u16; 256] = [0; 256];
                    gui_a2w(
                        if (*ev).err[0] != 0 {
                            &raw mut (*ev).err as *mut i8
                        } else {
                            cstr!("Failed to install Explorer context menus.")
                        },
                        we.as_mut_ptr(),
                        256,
                    );
                    gui_msgbox(hwnd, we.as_mut_ptr(), wide!("KRAM Error"), 16u32);
                }
            } else {
                if (*ev).ok {
                    gui_msgbox(hwnd, wide!("KRAM Windows Explorer context menus have been removed.\n\n(.kram / .krm file associations were kept; open Settings if you also want to remove them.)"), wide!("KRAM Settings"), 64u32);
                } else {
                    let mut we: [u16; 256] = [0; 256];
                    gui_a2w(
                        if (*ev).err[0] != 0 {
                            &raw mut (*ev).err as *mut i8
                        } else {
                            cstr!("Failed to remove Explorer context menus.")
                        },
                        we.as_mut_ptr(),
                        256,
                    );
                    gui_msgbox(hwnd, we.as_mut_ptr(), wide!("KRAM Error"), 16u32);
                }
            }
            free(ev.cast::<c_void>());
            return 0isize;
        }
        WM_KRAM_MANUAL_UPD_DONE => {
            let ev: *mut ManualUpdEv = lp as *mut ManualUpdEv;
            if ev.is_null() {
                return 0isize;
            }
            (*st).upd_check_busy = false;
            InvalidateRect(hwnd, &raw mut (*st).rc_status, 0);
            if (*ev).ready {
                gui_main_notify_update_ready(hwnd, (*ev).version, (*ev).installer, true);
            } else if (*ev).msg[0] != 0 {
                gui_msgbox(
                    hwnd,
                    &raw mut (*ev).msg as *mut u16,
                    wide!("KRAM Updater"),
                    if (*ev).icon != 0 { (*ev).icon } else { 64u32 },
                );
            }
            free(ev.cast::<c_void>());
            return 0isize;
        }
        WM_ENABLE => {
            if wp != 0
                && (*st).upd_prompt_pending
                && !(*st).upd_prompt_shown
                && (*st).upd_state == 2
                && !(*st).pending_upd_installer.is_empty()
            {
                PostMessageW(hwnd, WM_KRAM_SHOW_UPDATE_PROMPT, 0usize, 0isize);
            }
            return 0isize;
        }
        WM_KRAM_PREVIEW_READY => {
            if (*st).preview_busy {
                service_preview(st);
            }
            return 0isize;
        }
        WM_TIMER => {
            if wp == PREVIEW_TIMER {
                service_preview(st);
            } else if wp == PREVIEW_IDLE_TIMER {
                // Nobody looked at another file for 30 seconds.
                KillTimer(hwnd, PREVIEW_IDLE_TIMER);
                if !(*st).preview_busy {
                    kram_preview_trim(&raw mut (*st).preview.session);
                }
            }
        }
        WM_SIZE => {
            let was_visible: bool = inspector_visible(st);
            layout_main(
                st,
                (lp as usize & 65535usize) as u16 as i32,
                (lp as usize >> 16 & 65535usize) as u16 as i32,
            );
            if !was_visible && inspector_visible(st) && !(*st).popout_pending {
                update_live_preview(st);
            }
            InvalidateRect(hwnd, ptr::null_mut::<tagRECT>(), 0);
            return 0isize;
        }
        WM_ERASEBKGND => {
            return 1isize;
        }
        WM_ACTIVATE => {
            // The Explorer menus may have been changed while another window was in front
            if (wp & 65535usize) as u16 != 0 {
                gui_shell_check_menus_again();
                InvalidateRect(hwnd, &raw mut (*st).rc_status, 0);
            }
        }
        WM_PAINT => {
            let mut ps: tagPAINTSTRUCT = unsafe { core::mem::zeroed() };
            let hdc: *mut HDC__ = BeginPaint(hwnd, &raw mut ps);
            paint_main_chrome(st, hdc, &raw mut ps.rcPaint);
            EndPaint(hwnd, &raw mut ps);
            return 0isize;
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let hdc: *mut HDC__ = wp as *mut HDC__;
            SetTextColor(hdc, g_theme.text_primary);
            SetBkColor(hdc, g_theme.bg_input);
            return g_theme.br_input as isize;
        }
        WM_DRAWITEM => {
            let dis: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
            if (*dis).CtlID == IDC_POPOUT_BTN as u32 {
                gui_draw_button(dis, false, false);
            }
            return 1isize;
        }
        WM_SETTINGCHANGE => {
            if g_theme_mode == GUI_THEME_SYSTEM {
                gui_theme_apply_mode(GUI_THEME_SYSTEM, g_theme.dpi);
                gui_main_refresh_theme(hwnd);
            }
            return 0isize;
        }
        WM_MOUSEMOVE => {
            let pt: tagPOINT = tagPOINT {
                x: (lp as usize & 65535usize) as u16 as i16 as i32,
                y: (lp as usize >> 16 & 65535usize) as u16 as i16 as i32,
            };
            let before: [tagRECT; 6] = hover_rects(st);
            (*st).menu_hover = {
                let slot = &raw mut (*st).tb_hover;
                *slot = {
                    let slot = &raw mut (*st).nav_hover;
                    *slot = {
                        let slot = &raw mut (*st).sb_hover;
                        *slot = {
                            let slot = &raw mut (*st).insp_quick_hover;
                            *slot = {
                                (*st).upd_hover = -1;
                                (*st).upd_hover
                            };
                            *slot
                        };
                        *slot
                    };
                    *slot
                };
                *slot
            };
            for i in 0..5 {
                if PtInRect(
                    &raw mut (*(&raw mut (*st).menu_tabs as *mut MenuTab)
                        .wrapping_offset(i as isize))
                    .rc,
                    pt,
                ) != 0
                {
                    (*st).menu_hover = i;
                }
            }
            {
                let mut i: i32 = 0;
                while i < (*st).tb_count {
                    if PtInRect(
                        &raw mut (*(&raw mut (*st).tb_btns as *mut TbBtn)
                            .wrapping_offset(i as isize))
                        .rc,
                        pt,
                    ) != 0
                    {
                        (*st).tb_hover = i;
                    }
                    i += 1;
                }
            }
            for i in 0..4 {
                if PtInRect(
                    (&raw mut (*st).nav_rects as *mut tagRECT).wrapping_offset(i as isize),
                    pt,
                ) != 0
                {
                    (*st).nav_hover = i;
                }
            }
            if (*st).upd_state == 2 {
                if PtInRect(&raw mut (*st).rc_upd_btn_install, pt) != 0 {
                    (*st).upd_hover = 0;
                } else if PtInRect(&raw mut (*st).rc_upd_btn_dismiss, pt) != 0 {
                    (*st).upd_hover = 1;
                }
            }
            if !(*st).in_archive && IsRectEmpty(&raw mut (*st).rc_insp_card) == 0 {
                for i in 0..QUICK_COMMANDS.len() as i32 {
                    if PtInRect(
                        (&raw mut (*st).insp_quick_rc as *mut tagRECT).wrapping_offset(i as isize),
                        pt,
                    ) != 0
                    {
                        (*st).insp_quick_hover = i;
                    }
                }
            }
            if (*st).show_sidebar && PtInRect(&raw mut (*st).rc_sidebar, pt) != 0 {
                for i in 0..(*st).sb_count {
                    let row: tagRECT = sidebar_row(st, i);
                    if !(*st).sb_items[i as usize].is_header && pt.y >= row.top && pt.y < row.bottom
                    {
                        (*st).sb_hover = i;
                    }
                }
            }
            // Redraw only the button the mouse left and the one it is on now
            for (mut old, mut new) in before.into_iter().zip(hover_rects(st)) {
                if old.left != new.left || old.top != new.top {
                    InvalidateRect(hwnd, &raw mut old, 0);
                    InvalidateRect(hwnd, &raw mut new, 0);
                }
            }
            return 0isize;
        }
        WM_LBUTTONDOWN => {
            let pt: tagPOINT = tagPOINT {
                x: (lp as usize & 65535usize) as u16 as i16 as i32,
                y: (lp as usize >> 16 & 65535usize) as u16 as i16 as i32,
            };
            for i in 0..5 {
                if PtInRect(
                    &raw mut (*(&raw mut (*st).menu_tabs as *mut MenuTab)
                        .wrapping_offset(i as isize))
                    .rc,
                    pt,
                ) != 0
                {
                    show_menubar_popup(st, i);
                    return 0isize;
                }
            }
            {
                let mut i: i32 = 0;
                while i < (*st).tb_count {
                    if PtInRect(
                        &raw mut (*(&raw mut (*st).tb_btns as *mut TbBtn)
                            .wrapping_offset(i as isize))
                        .rc,
                        pt,
                    ) != 0
                    {
                        handle_command(
                            st,
                            (*(&raw mut (*st).tb_btns as *mut TbBtn).wrapping_offset(i as isize))
                                .id,
                        );
                        return 0isize;
                    }
                    i += 1;
                }
            }
            if (*st).upd_state == 2 {
                if PtInRect(&raw mut (*st).rc_upd_btn_install, pt) != 0 {
                    handle_command(st, IDM_CHECK_UPDATES);
                    return 0isize;
                }
                if PtInRect(&raw mut (*st).rc_upd_btn_dismiss, pt) != 0 {
                    clear_pending_update(st);
                    (*st).upd_hover = -1;
                    main_relayout_and_paint(st);
                    return 0isize;
                }
            }
            if PtInRect(&raw mut (*st).nav_rects[0], pt) != 0 {
                nav_back(st);
                return 0isize;
            }
            if PtInRect(&raw mut (*st).nav_rects[1], pt) != 0 {
                nav_up(st);
                return 0isize;
            }
            if PtInRect(&raw mut (*st).nav_rects[2], pt) != 0 {
                handle_command(st, IDM_NAV_HOME);
                return 0isize;
            }
            if PtInRect(&raw mut (*st).nav_rects[3], pt) != 0 {
                handle_command(st, IDM_REFRESH);
                return 0isize;
            }
            if PtInRect(&raw mut (*st).rc_addr_box, pt) != 0 {
                SetFocus((*st).h_addr);
                return 0isize;
            }
            if PtInRect(&raw mut (*st).rc_filter_box, pt) != 0 {
                SetFocus((*st).h_filter);
                return 0isize;
            }
            if !(*st).in_archive && IsRectEmpty(&raw mut (*st).rc_insp_card) == 0 {
                for (i, &cmd) in QUICK_COMMANDS.iter().enumerate() {
                    if PtInRect(&raw mut (*st).insp_quick_rc[i], pt) != 0 {
                        handle_command(st, cmd);
                        return 0isize;
                    }
                }
            }
            if (*st).show_sidebar
                && PtInRect(&raw mut (*st).rc_sidebar, pt) != 0
                && (*st).sb_hover >= 0
            {
                let it: *mut SidebarItem = (&raw mut (*st).sb_items as *mut SidebarItem)
                    .wrapping_offset((*st).sb_hover as isize);
                if !(*it).is_header {
                    if (*it).is_vdir && (*st).in_archive {
                        snprintf!(
                            &raw mut (*st).arc_subdir as *mut i8,
                            size_of::<[i8; 4096]>(),
                            cstr!("%s"),
                            &raw mut (*it).path as *mut i8
                        );
                        reload_view(st);
                    } else if !(*it).is_vdir {
                        nav_open_dir(st, &raw mut (*it).path as *mut i8, true);
                    }
                }
                return 0isize;
            }
            return 0isize;
        }
        WM_DROPFILES => {
            let hdrop: *mut HDROP__ = wp as *mut HDROP__;
            let cnt: u32 = DragQueryFileW(hdrop, u32::MAX, ptr::null_mut::<u16>(), 0u32);
            let paths: *mut *mut i8 = collect_dropped_paths(hdrop, cnt);
            if cnt != 0 && paths.is_null() {
                gui_msgbox(
                    hwnd,
                    wide!("Could not read every dropped path. No archive was created."),
                    wide!("KRAM"),
                    16u32,
                );
            } else if cnt == 1u32
                && is_supported_archive_ext(*paths)
                && GetFileAttributesA(*paths) & 16u32 == 0
            {
                nav_open_archive(st, *paths, true);
            } else if cnt != 0 {
                action_pack_paths(hwnd, paths, cnt as usize, ARC_FMT_KRM, false);
                if !(*st).in_archive {
                    reload_view(st);
                }
            }
            if !paths.is_null() {
                for i in 0u32..cnt {
                    free((*paths.wrapping_add(i as usize)).cast::<c_void>());
                }
            }
            free(paths.cast::<c_void>());
            DragFinish(hdrop);
            return 0isize;
        }
        WM_COMMAND => {
            let id: i32 = (wp & 65535usize) as u16 as i32;
            let code: i32 = (wp >> 16 & 65535usize) as u16 as i32;
            if id == IDC_FILTER_EDIT && code == 768 {
                let mut wf: [u16; 128] = [0; 128];
                let mut filter: [i8; 128] = [0; 128];
                GetWindowTextW((*st).h_filter, wf.as_mut_ptr(), 128);
                gui_w2a(
                    wf.as_mut_ptr(),
                    filter.as_mut_ptr(),
                    size_of::<[i8; 128]>() as i32,
                );
                if strcmp(filter.as_mut_ptr(), &raw mut (*st).filter_text as *mut i8) != 0 {
                    strcpy(&raw mut (*st).filter_text as *mut i8, filter.as_mut_ptr());
                    reload_view(st);
                }
                return 0isize;
            }
            if id == IDC_POPOUT_BTN {
                action_quick_view_selected(st);
                return 0isize;
            }
            handle_command(st, id);
            return 0isize;
        }
        WM_SELECTION_PREVIEW => {
            if (*st).selection_pending {
                (*st).selection_pending = false;
                update_live_preview(st);
            }
            return 0;
        }
        WM_NOTIFY => {
            let nm: *mut tagNMHDR = lp as *mut tagNMHDR;
            if (*nm).idFrom == IDC_LISTVIEW as usize {
                if (*nm).code == LVN_GETDISPINFOW {
                    list_cell(st, &mut (*(lp as *mut ListDisplay)).item);
                } else if (*nm).code == LVN_ODFINDITEMW {
                    return list_find(st, &*(lp as *const ListFind));
                } else if (*nm).code == LVN_ODSTATECHANGED {
                    let event = &*(lp as *const ListRange);
                    if (event.new_state ^ event.old_state) & 2 != 0 {
                        selection_changed(st);
                    }
                } else if (*nm).code == NM_CUSTOMDRAW {
                    return handle_lv_customdraw(st, lp as *mut tagNMLVCUSTOMDRAW);
                } else if (*nm).code == NM_DBLCLK {
                    activate_selected_row(st);
                } else if (*nm).code == NM_RCLICK {
                    let mut pt: tagPOINT = unsafe { core::mem::zeroed() };
                    GetCursorPos(&raw mut pt);
                    show_list_context_menu(st, pt);
                } else if (*nm).code == LVN_COLUMNCLICK {
                    let lv: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
                    let reverse_current = (*st).sort_col == (*lv).iSubItem;
                    if reverse_current {
                        (*st).sort_asc = !(*st).sort_asc;
                    } else {
                        (*st).sort_col = (*lv).iSubItem;
                        (*st).sort_asc = true;
                    }
                    if (*st).in_archive {
                        sort_rows(st, reverse_current);
                        refresh_listview_ui(st);
                    } else {
                        reload_view(st);
                    }
                    InvalidateRect((*st).h_header, ptr::null_mut::<tagRECT>(), 1);
                } else if (*nm).code == LVN_ITEMCHANGED && !(*st).refreshing_list {
                    let lv: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
                    if (*lv).uChanged & 8u32 != 0 && ((*lv).uNewState ^ (*lv).uOldState) & 2u32 != 0
                    {
                        selection_changed(st);
                    }
                } else if (*nm).code == LVN_KEYDOWN {
                    let kd: *mut tagLVKEYDOWN = lp as *mut tagLVKEYDOWN;
                    let ctrl: bool = GetKeyState(17) as i32 & 32768 != 0;
                    if ctrl && (*kd).wVKey as i32 == 188 {
                        handle_command(st, IDM_SETTINGS_SHELL);
                    } else if (*kd).wVKey as i32 == 13 {
                        activate_selected_row(st);
                    } else if (*kd).wVKey as i32 == 8 {
                        nav_up(st);
                    } else if (*kd).wVKey as i32 == 116 {
                        handle_command(st, IDM_REFRESH);
                    } else if (*kd).wVKey as i32 == 114 {
                        action_quick_view_selected(st);
                    }
                }
            }
            return 0isize;
        }
        WM_KEYDOWN => {
            let ctrl: bool = GetKeyState(17) as i32 & 32768 != 0;
            if ctrl && wp == b'O' as i32 as usize {
                handle_command(st, IDM_OPEN_ARCHIVE);
            } else if ctrl && wp == b'N' as i32 as usize {
                handle_command(st, IDM_ADD_ARCHIVE);
            } else if ctrl && wp == b'E' as i32 as usize {
                handle_command(st, IDM_EXTRACT_TO);
            } else if ctrl && wp == b'T' as i32 as usize {
                handle_command(st, IDM_TEST_ARCHIVE);
            } else if ctrl && wp == b'I' as i32 as usize {
                handle_command(st, IDM_TOGGLE_INSPECTOR);
            } else if ctrl && wp == b'F' as i32 as usize {
                SetFocus((*st).h_filter);
            } else if ctrl && wp == 188usize {
                handle_command(st, IDM_SETTINGS_SHELL);
            } else if wp == 116usize {
                handle_command(st, IDM_REFRESH);
            }
            return 0isize;
        }
        WM_QUERYENDSESSION => {
            return 1isize;
        }
        WM_ENDSESSION => {
            if wp != 0 {
                DestroyWindow(hwnd);
            }
            return 0isize;
        }
        WM_DESTROY => {
            STARTUP_CANCELLED.store(true, core::sync::atomic::Ordering::Relaxed);
            clear_pending_update(st);
            stop_preview_timer(st);
            PostQuitMessage(0);
            return 0isize;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

// The combined executable borrows the CRT's wide arguments directly.
pub(crate) unsafe fn run_desktop(
    hInstance: *mut HINSTANCE__,
    nCmdShow: i32,
    argc: i32,
    wargv: *mut *mut u16,
    explicit_gui: bool,
) -> i32 {
    g_hinst = hInstance;
    CoInitializeEx(ptr::null_mut::<c_void>(), COINIT_APARTMENTTHREADED as u32);
    let mut icc: tagINITCOMMONCONTROLSEX = tagINITCOMMONCONTROLSEX {
        dwSize: size_of::<tagINITCOMMONCONTROLSEX>() as u32,
        dwICC: (1 | 16384) as u32,
    };
    InitCommonControlsEx(&raw mut icc);
    gui_theme_init();
    gui_icons_load_app_icons(hInstance);
    // An argument following "gui" is a path, never an Explorer action.
    if argc >= 2 && !explicit_gui {
        let mut cmd: [i8; 128] = [0; 128];
        gui_w2a(
            *wargv.wrapping_add(1),
            cmd.as_mut_ptr(),
            size_of::<[i8; 128]>() as i32,
        );
        if _stricmp(cmd.as_mut_ptr(), cstr!("--check-update")) == 0 {
            let mut silent: bool = false;
            let mut install: bool = false;
            {
                let mut i: i32 = 2;
                while i < argc {
                    if _wcsicmp(*wargv.wrapping_offset(i as isize), wide!("--silent")) == 0 {
                        silent = true;
                    } else if _wcsicmp(*wargv.wrapping_offset(i as isize), wide!("--install")) == 0
                    {
                        install = true;
                    }
                    i += 1;
                }
            }
            let mut info: GuiUpdateInfo = unsafe { core::mem::zeroed() };
            let ok: bool = gui_updater_check(&raw mut info);
            let mut exit_code: i32 = if ok { 0 } else { 1 };
            if ok && info.update_available && install {
                let mut installer = PendingInstaller::EMPTY;
                let mut err = [0i8; 256];
                if !gui_updates_can_install(&info)
                    || !gui_updater_download(
                        &raw mut info,
                        &mut installer,
                        err.as_mut_ptr(),
                        err.len(),
                    )
                    || !gui_updater_launch_installer(&installer, err.as_mut_ptr(), err.len())
                {
                    installer.discard();
                    exit_code = 1;
                    if !silent {
                        let mut we: [u16; 256] = [0; 256];
                        gui_a2w(
                            if err[0] != 0 {
                                err.as_mut_ptr()
                            } else {
                                cstr!("A verified Windows update could not be installed.")
                            },
                            we.as_mut_ptr(),
                            256,
                        );
                        gui_msgbox(
                            ptr::null_mut::<HWND__>(),
                            we.as_mut_ptr(),
                            wide!("KRAM Updater"),
                            16u32,
                        );
                    }
                }
            } else if !silent {
                let mut wmsg: [u16; 384] = [0; 384];
                let mut wcur: [u16; 32] = [0; 32];
                let mut wlat: [u16; 64] = [0; 64];
                gui_a2w(VERSION, wcur.as_mut_ptr(), 32);
                if !ok {
                    gui_a2w(
                        if info.error[0] != 0 {
                            &raw mut info.error as *mut i8
                        } else {
                            cstr!("Update check failed.")
                        },
                        wmsg.as_mut_ptr(),
                        384,
                    );
                } else if info.update_available {
                    gui_a2w(
                        &raw mut info.latest_version as *mut i8,
                        wlat.as_mut_ptr(),
                        64,
                    );
                    let _ = swprintf!(
                        &raw mut wmsg as *mut u16,
                        384usize,
                        wide!("New version KRAM v%s is available (installed: v%s)."),
                        &raw mut wlat as *mut u16,
                        &raw mut wcur as *mut u16
                    );
                } else {
                    let _ = swprintf!(
                        &raw mut wmsg as *mut u16,
                        384usize,
                        wide!("No newer Windows installer is available for KRAM v%s."),
                        &raw mut wcur as *mut u16
                    );
                }
                gui_msgbox(
                    ptr::null_mut::<HWND__>(),
                    wmsg.as_mut_ptr(),
                    wide!("KRAM Updater"),
                    (if ok { 64 } else { 48 }) as u32,
                );
            }
            gui_theme_shutdown();
            CoUninitialize();
            return exit_code;
        }
        if _stricmp(cmd.as_mut_ptr(), cstr!("--register-shell")) == 0 {
            let mut silent: bool = false;
            {
                let mut i: i32 = 2;
                while i < argc {
                    if _wcsicmp(*wargv.wrapping_offset(i as isize), wide!("--silent")) == 0 {
                        silent = true;
                    }
                    i += 1;
                }
            }
            let mut err: [i8; 256] = [0; 256];
            let ok: bool = gui_shell_register(err.as_mut_ptr(), size_of::<[i8; 256]>());
            if !silent {
                let mut wmsg: [u16; 384] = [0; 384];
                if ok && err[0] == 0 {
                    wcscpy(
                        wmsg.as_mut_ptr(),
                        wide!("KRAM Windows Explorer context menus & .krm association installed!"),
                    );
                } else {
                    gui_a2w(
                        if err[0] != 0 {
                            err.as_mut_ptr()
                        } else {
                            cstr!("Failed to install Explorer context menus.")
                        },
                        wmsg.as_mut_ptr(),
                        384,
                    );
                }
                gui_msgbox(
                    ptr::null_mut::<HWND__>(),
                    wmsg.as_mut_ptr(),
                    wide!("KRAM"),
                    (if ok {
                        if err[0] != 0 {
                            48
                        } else {
                            64
                        }
                    } else {
                        16
                    }) as u32,
                );
            }
            gui_theme_shutdown();
            CoUninitialize();
            return if ok { 0 } else { 1 };
        }
        if _stricmp(cmd.as_mut_ptr(), cstr!("--unregister-shell")) == 0 {
            let mut silent: bool = false;
            let mut remove_assoc: bool = true;
            {
                let mut i: i32 = 2;
                while i < argc {
                    if _wcsicmp(*wargv.wrapping_offset(i as isize), wide!("--silent")) == 0 {
                        silent = true;
                    } else if _wcsicmp(*wargv.wrapping_offset(i as isize), wide!("--keep-assoc"))
                        == 0
                    {
                        remove_assoc = false;
                    }
                    i += 1;
                }
            }
            let mut err: [i8; 256] = [0; 256];
            let ok: bool =
                gui_shell_unregister_ex(remove_assoc, err.as_mut_ptr(), size_of::<[i8; 256]>());
            if !silent {
                let mut wmsg: [u16; 384] = [0; 384];
                if ok {
                    wcscpy(
                        wmsg.as_mut_ptr(),
                        if remove_assoc {
                            wide!("KRAM Windows Explorer context menus & .krm association removed.")
                        } else {
                            wide!("KRAM Windows Explorer context menus removed (.krm association kept).")
                        },
                    );
                } else {
                    gui_a2w(
                        if err[0] != 0 {
                            err.as_mut_ptr()
                        } else {
                            cstr!("Failed to remove Explorer context menus.")
                        },
                        wmsg.as_mut_ptr(),
                        384,
                    );
                }
                gui_msgbox(
                    ptr::null_mut::<HWND__>(),
                    wmsg.as_mut_ptr(),
                    wide!("KRAM"),
                    (if ok { 64 } else { 16 }) as u32,
                );
            }
            gui_theme_shutdown();
            CoUninitialize();
            return if ok { 0 } else { 1 };
        }
        // A long selection comes in shared memory instead of on the command line.
        let Some((argc, all_args)) = take_path_list(argc, wargv) else {
            gui_msgbox(
                ptr::null_mut::<HWND__>(),
                wide!("Could not read every selected path. Nothing was changed."),
                wide!("KRAM"),
                16u32,
            );
            gui_theme_shutdown();
            CoUninitialize();
            return 1;
        };
        let long_list: bool = all_args != wargv;
        let wargv: *mut *mut u16 = all_args;
        let quick: bool = _stricmp(cmd.as_mut_ptr(), cstr!("--quick-pack")) == 0;
        if quick && argc >= 4
            || !quick && _stricmp(cmd.as_mut_ptr(), cstr!("--pack-dialog")) == 0 && argc >= 3
        {
            let first: i32 = if quick { 3 } else { 2 };
            let n: i32 = argc - first;
            let mut fmt: [i8; 32] = core::mem::transmute::<[u8; 32], [i8; 32]>(*b"kram\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00");
            if quick {
                gui_w2a(
                    *wargv.wrapping_add(2),
                    fmt.as_mut_ptr(),
                    size_of::<[i8; 32]>() as i32,
                );
            }
            let paths: *mut *mut i8 = calloc(n as usize, size_of::<*mut i8>()).cast::<*mut i8>();
            if !paths.is_null() {
                for i in 0..n {
                    let mut p: [i8; 4096] = [0; 4096];
                    gui_w2a(
                        *wargv.wrapping_offset((first + i) as isize),
                        p.as_mut_ptr(),
                        size_of::<[i8; 4096]>() as i32,
                    );
                    *paths.wrapping_offset(i as isize) = _strdup(p.as_mut_ptr());
                }
            }
            let ok: bool = !paths.is_null()
                && action_pack_paths(
                    ptr::null_mut::<HWND__>(),
                    paths,
                    n as usize,
                    arc_fmt_parse(&raw mut fmt as *mut i8),
                    quick,
                );
            if !paths.is_null() {
                for i in 0..n {
                    free((*paths.wrapping_offset(i as isize)).cast::<c_void>());
                }
            }
            free(paths.cast::<c_void>());
            kram_neural_shutdown();
            gui_theme_shutdown();
            CoUninitialize();
            return if ok { 0 } else { 1 };
        }
        if (_stricmp(cmd.as_mut_ptr(), cstr!("--extract-dialog")) == 0
            || _stricmp(cmd.as_mut_ptr(), cstr!("--extract-here")) == 0
            || _stricmp(cmd.as_mut_ptr(), cstr!("--extract-folder")) == 0)
            && argc >= 3
        {
            let mode_kind: i32 = if _stricmp(cmd.as_mut_ptr(), cstr!("--extract-dialog")) == 0 {
                0
            } else {
                if _stricmp(cmd.as_mut_ptr(), cstr!("--extract-here")) == 0 {
                    1
                } else {
                    2
                }
            };
            let mut dest_dir: [i8; 4096] = [0; 4096];
            let mut first_arc: i32 = 2;
            if argc >= 5 && _wcsicmp(*wargv.wrapping_add(2), wide!("--dest")) == 0 {
                gui_w2a(
                    *wargv.wrapping_add(3),
                    dest_dir.as_mut_ptr(),
                    size_of::<[i8; 4096]>() as i32,
                );
                first_arc = 4;
            }
            let mut last_arc: i32 = if mode_kind == 0 { first_arc + 1 } else { argc };
            if last_arc > argc {
                last_arc = argc;
            }
            let mut ok: bool = first_arc != 4 || dest_dir[0] != 0;
            {
                let mut i: i32 = first_arc;
                while ok && i < last_arc {
                    let mut arc: [i8; 4096] = [0; 4096];
                    gui_w2a(
                        *wargv.wrapping_offset(i as isize),
                        arc.as_mut_ptr(),
                        size_of::<[i8; 4096]>() as i32,
                    );
                    // Leave out folders with a name like an archive, as Explorer
                    // does itself for a short selection.
                    if long_list {
                        let attr: u32 = GetFileAttributesW(*wargv.wrapping_offset(i as isize));
                        if attr != u32::MAX && attr & 16u32 != 0u32 {
                            i += 1;
                            continue;
                        }
                    }
                    ok = arc[0] != 0
                        && action_extract_archive_to(
                            ptr::null_mut::<HWND__>(),
                            &raw mut arc as *mut i8,
                            mode_kind,
                            if dest_dir[0] as i32 != 0 {
                                &raw mut dest_dir as *mut i8
                            } else {
                                ptr::null_mut::<i8>()
                            },
                        );
                    i += 1;
                }
            }
            kram_neural_shutdown();
            gui_theme_shutdown();
            CoUninitialize();
            return if ok { 0 } else { 1 };
        }
        if _stricmp(cmd.as_mut_ptr(), cstr!("--verify")) == 0 && argc >= 3 {
            let mut arc: [i8; 4096] = [0; 4096];
            gui_w2a(
                *wargv.wrapping_add(2),
                arc.as_mut_ptr(),
                size_of::<[i8; 4096]>() as i32,
            );
            let ok: bool = arc[0] != 0
                && action_verify_archive(ptr::null_mut::<HWND__>(), &raw mut arc as *mut i8);
            kram_neural_shutdown();
            gui_theme_shutdown();
            CoUninitialize();
            return if ok { 0 } else { 1 };
        }
        if _stricmp(cmd.as_mut_ptr(), cstr!("--convert-krm")) == 0 && argc >= 3 {
            let mut arc: [i8; 4096] = [0; 4096];
            gui_w2a(
                *wargv.wrapping_add(2),
                arc.as_mut_ptr(),
                size_of::<[i8; 4096]>() as i32,
            );
            let ok: bool = arc[0] != 0
                && action_convert_archive(ptr::null_mut::<HWND__>(), &raw mut arc as *mut i8, true);
            kram_neural_shutdown();
            gui_theme_shutdown();
            CoUninitialize();
            return if ok { 0 } else { 1 };
        }
    }
    // Launch Main KRAM Explorer Window
    let mut wc: tagWNDCLASSEXW = unsafe { core::mem::zeroed() };
    wc.cbSize = size_of::<tagWNDCLASSEXW>() as u32;
    wc.lpfnWndProc = Some(main_wnd_proc);
    wc.hInstance = hInstance;
    wc.hIcon = g_hicon_big;
    wc.hIconSm = g_hicon_small;
    wc.hCursor = LoadCursorW(ptr::null_mut::<HINSTANCE__>(), 32512usize as *mut u16);
    wc.lpszClassName = wide!("KramMainWindow");
    RegisterClassExW(&raw mut wc);
    static mut state: MainState = unsafe { core::mem::zeroed() };
    memset(&raw mut state as *mut c_void, 0, size_of::<MainState>());
    g_main = &raw mut state;
    let mut wa: tagRECT = unsafe { core::mem::zeroed() };
    SystemParametersInfoW(48u32, 0u32, &raw mut wa as *mut c_void, 0u32);
    let mut init_w: i32 = gui_dpi(1180);
    let mut init_h: i32 = gui_dpi(740);
    let max_w: i32 = (wa.right - wa.left) * 92 / 100;
    let max_h: i32 = (wa.bottom - wa.top) * 92 / 100;
    if init_w > max_w {
        init_w = max_w;
    }
    if init_h > max_h {
        init_h = max_h;
    }
    let hwnd: *mut HWND__ = CreateWindowExW(
        0u32,
        wide!("KramMainWindow"),
        wide!("KRAM Archiver"),
        (12582912 | 524288 | 262144 | 131072 | 65536 | 33554432) as u32,
        -2147483648,
        -2147483648,
        init_w,
        init_h,
        ptr::null_mut::<HWND__>(),
        ptr::null_mut::<HMENU__>(),
        hInstance,
        ptr::null_mut::<c_void>(),
    );
    // Initial location: argument archive/folder, or current directory
    let mut init_path: [i8; 4096] = [0; 4096];
    let path_index = if explicit_gui { 2 } else { 1 };
    if argc > path_index {
        gui_w2a(
            *wargv.add(path_index as usize),
            init_path.as_mut_ptr(),
            size_of::<[i8; 4096]>() as i32,
        );
    }
    let iattr: u32 = if init_path[0] != 0 {
        GetFileAttributesA(init_path.as_mut_ptr())
    } else {
        u32::MAX
    };
    if iattr != u32::MAX {
        if iattr & 16u32 != 0 {
            nav_open_dir(&raw mut state, init_path.as_mut_ptr(), false);
        } else if is_supported_archive_ext(init_path.as_mut_ptr()) {
            nav_open_archive(&raw mut state, init_path.as_mut_ptr(), false);
        } else {
            let mut par: [i8; 4096] = [0; 4096];
            parent_dir_copy(
                init_path.as_mut_ptr(),
                par.as_mut_ptr(),
                size_of::<[i8; 4096]>(),
            );
            nav_open_dir(&raw mut state, par.as_mut_ptr(), false);
        }
    } else {
        let mut cwd: [i8; 4096] = [0; 4096];
        let cwd_len: u32 = GetCurrentDirectoryA(size_of::<[i8; 4096]>() as u32, cwd.as_mut_ptr());
        if cwd_len != 0 && (cwd_len as usize) < size_of::<[i8; 4096]>() {
            nav_open_dir(&raw mut state, cwd.as_mut_ptr(), false);
        } else {
            nav_open_dir(&raw mut state, cstr!("C:\\"), false);
        }
    }
    ShowWindow(hwnd, nCmdShow);
    UpdateWindow(hwnd);
    let mut msg: tagMSG = unsafe { core::mem::zeroed() };
    while GetMessageW(&raw mut msg, ptr::null_mut::<HWND__>(), 0u32, 0u32) > 0 {
        TranslateMessage(&raw mut msg);
        DispatchMessageW(&raw mut msg);
    }
    // Give a running preview a moment to stop. It can also hang on a share
    // that is gone, or still decode one large block. End the process then:
    // the worker is using memory and stdio locks, so a normal exit is unsafe.
    let mut tries = 0;
    while state.preview_busy {
        cancel_preview(&raw mut state);
        if WaitForSingleObject(state.preview.done, 25) == 0 {
            state.preview_busy = false;
        } else if tries == 10 {
            TerminateProcess(GetCurrentProcess(), 0);
        }
        tries += 1;
    }
    close_archive_preview(&raw mut state);
    rows_clear(&raw mut state);
    free(state.rows.cast::<c_void>());
    kram_arc_listing_free(&raw mut state.listing);
    kram_neural_shutdown();
    gui_icons_free_app_icons();
    gui_theme_shutdown();
    CoUninitialize();
    0
}

#[cfg(test)]
mod paint_tests {
    use super::*;
    use crate::gui_icons::picture_tests::{drawn, one_at_a_time};
    const W: i32 = 1100;
    const H: i32 = 640;
    // Not a color of either theme: marks pixels that the painting left alone.
    const UNTOUCHED: u32 = 0x00FE01FD;

    // The painting needs a layout and some contents, but no window.
    unsafe fn sample_window() -> *mut MainState {
        let st = calloc(1, size_of::<MainState>()).cast::<MainState>();
        (*st).show_sidebar = true;
        (*st).show_inspector = true;
        (*st).upd_state = 2;
        // Do not depend on the Explorer menus of the computer that runs the test.
        (*st).shell_busy = true;
        for tab in &mut (*st).menu_tabs {
            tab.label = wide!("Menu");
        }
        (*st).tb_count = 9;
        for (i, btn) in (*st).tb_btns.iter_mut().enumerate() {
            btn.id = IDM_ADD_ARCHIVE;
            btn.icon = VICON_ADD;
            btn.label = wide!("Button");
            btn.right_align = i > 5;
        }
        (*st).sb_count = 7;
        for i in 0..7 {
            (*st).sb_items[i].is_header = i == 0 || i == 3;
            (*st).sb_items[i].icon = VICON_FOLDER;
            strcpy(&raw mut (*st).sb_items[i].label as *mut i8, cstr!("Place"));
            // The first folder is the open one.
            (*st).sb_items[i].path[0] = (b'0' + i as u8) as i8;
        }
        (*st).cur_dir[0] = b'1' as i8;
        hover_nothing(st);
        layout_main(st, W, H);
        st
    }

    unsafe fn hover_nothing(st: *mut MainState) {
        (*st).menu_hover = -1;
        (*st).tb_hover = -1;
        (*st).nav_hover = -1;
        (*st).sb_hover = -1;
        (*st).insp_quick_hover = -1;
        (*st).upd_hover = -1;
    }

    // The window's pixels after a repaint of one part.
    unsafe fn painted(st: *mut MainState, mut part: tagRECT) -> Vec<u32> {
        drawn(W, H, UNTOUCHED, |dc| {
            paint_main_chrome(st, dc, &raw mut part)
        })
    }

    fn inside(rc: &tagRECT, at: usize) -> bool {
        let (x, y) = (at as i32 % W, at as i32 / W);
        x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
    }

    #[test]
    fn a_partial_repaint_looks_like_a_full_one() {
        let _one = one_at_a_time();
        unsafe {
            gui_icons_init();
            let whole = tagRECT {
                left: 0,
                top: 0,
                right: W,
                bottom: H,
            };
            for mode in [GUI_THEME_DARK, GUI_THEME_LIGHT] {
                gui_theme_apply_mode(mode, 96);
                let st = sample_window();
                let plain = painted(st, whole);
                // Everything around the file list is covered, and nothing inside it.
                let list = tagRECT {
                    left: (*st).rc_sidebar.right,
                    top: (*st).rc_sidebar.top,
                    right: (*st).rc_inspector.left,
                    bottom: (*st).rc_sidebar.bottom,
                };
                assert!((0..plain.len()).all(|i| (plain[i] == UNTOUCHED) == inside(&list, i)));

                // Each button lights up only inside the part that a mouse move redraws.
                let places: [(*mut i32, i32); 6] = [
                    (&raw mut (*st).menu_hover, 5),
                    (&raw mut (*st).tb_hover, 9),
                    (&raw mut (*st).nav_hover, 4),
                    (&raw mut (*st).sb_hover, 7),
                    (&raw mut (*st).insp_quick_hover, QUICK_COMMANDS.len() as i32),
                    (&raw mut (*st).upd_hover, 2),
                ];
                for (kind, (hover, count)) in places.into_iter().enumerate() {
                    for i in 0..count {
                        // Headings and the open folder do not light up.
                        if kind == 3 && matches!(i, 0 | 1 | 3) {
                            continue;
                        }
                        *hover = i;
                        let part = hover_rects(st)[kind];
                        let lit = painted(st, whole);
                        let mut changed = (0..lit.len()).filter(|&i| lit[i] != plain[i]).peekable();
                        assert!(changed.peek().is_some(), "{kind} {i} does not light up");
                        assert!(changed.all(|at| inside(&part, at)), "{kind} {i}");
                        // Painting that part alone gives the same pixels and touches no others.
                        let alone = painted(st, part);
                        assert!((0..lit.len()).all(|at| {
                            alone[at] == if inside(&part, at) { lit[at] } else { UNTOUCHED }
                        }));
                        hover_nothing(st);
                    }
                }
                free(st.cast());
            }
        }
    }

    #[test]
    fn a_list_row_keeps_every_text_in_its_column() {
        let _one = one_at_a_time();
        const HIGH: i32 = 24;
        const WIDTHS: [i32; 7] = [120, 58, 72, 72, 100, 82, 74];
        unsafe {
            gui_icons_init();
            gui_theme_apply_mode(GUI_THEME_DARK, 96);
            let st = calloc(1, size_of::<MainState>()).cast::<MainState>();
            let mut row: ViewRow = core::mem::zeroed();
            row.kind = ROW_FILE;
            strcpy(&raw mut row.type_str as *mut i8, cstr!("Text"));
            (row.raw_size, row.packed_size) = (5000, 2500);
            (*st).rows = &raw mut row;
            (*st).n_rows = 1;
            let rc = tagRECT {
                left: 0,
                top: 0,
                right: WIDTHS.iter().sum(),
                bottom: HIGH,
            };
            let look = |rc: tagRECT, sel: bool, focus: bool| {
                drawn(W, HIGH, UNTOUCHED, |dc| {
                    draw_list_row(st, dc, 0, &rc, sel, focus)
                })
            };
            // The pixels of each column, with the columns in this order on the screen.
            let cells = |order: [usize; 7], sel: bool| -> [Vec<u32>; 7] {
                let mut x: i32 = 0;
                for i in order {
                    (*st).list_cols[i] = tagRECT {
                        left: x,
                        right: x + WIDTHS[i],
                        ..rc
                    };
                    x += WIDTHS[i];
                }
                let all = look(rc, sel, false);
                for (at, pixel) in all.iter().enumerate() {
                    assert_eq!(*pixel == UNTOUCHED, !inside(&rc, at), "pixel {at}");
                }
                core::array::from_fn(|i| {
                    let col = (*st).list_cols[i];
                    let mine = (0..all.len()).filter(|&at| inside(&col, at));
                    mine.map(|at| all[at]).collect()
                })
            };
            // Files in archives have a ratio bar, files on disk have text in all seven columns.
            for (archive, sel) in [(true, false), (true, true), (false, false), (false, true)] {
                row.is_archive_entry = archive;
                row.name = cstr!("short.txt");
                let short = cells([0, 1, 2, 3, 4, 5, 6], sel);
                row.name = cstr!("a very long name that needs much more than its column.txt");
                let long = cells([0, 1, 2, 3, 4, 5, 6], sel);
                for cell in &long[..if archive { 5 } else { 7 }] {
                    assert!(cell.iter().any(|p| *p != cell[0]), "an empty cell");
                }
                assert!(short[0] != long[0]);
                assert!(short[1..] == long[1..], "the name runs into another column");
                // Dragging a column takes its contents along. The selection mark stays at the left.
                let moved = cells([0, 4, 6, 1, 5, 3, 2], sel);
                assert!(moved == long);
                let name_last = cells([4, 6, 1, 5, 3, 2, 0], false);
                assert!(sel || name_last == long);

                // Scrolled sideways, everything moves along with the row.
                let whole = look(rc, sel, false);
                let by: i32 = 150;
                let scrolled = tagRECT {
                    left: -by,
                    right: rc.right - by,
                    ..rc
                };
                for (line, old) in look(scrolled, sel, false)
                    .chunks(W as usize)
                    .zip(whole.chunks(W as usize))
                {
                    let seen = (rc.right - by) as usize;
                    assert!(line[..seen] == old[by as usize..][..seen]);
                }
                // The keyboard frame is one pixel wide and just inside the row.
                let within = |n: i32, at: usize| {
                    let frame = tagRECT {
                        left: n,
                        top: n,
                        right: rc.right - n,
                        bottom: HIGH - n,
                    };
                    inside(&frame, at)
                };
                for (at, (a, b)) in whole.iter().zip(&look(rc, sel, true)).enumerate() {
                    assert_eq!(a != b, within(1, at) && !within(2, at), "pixel {at}");
                }
                // The list asks like this when it only measures a row.
                let nothing = look(tagRECT { bottom: 0, ..rc }, sel, true);
                assert!(nothing.iter().all(|&p| p == UNTOUCHED));
            }
            free(st.cast());
        }
    }

    #[test]
    fn list_text_looks_as_if_windows_wrote_it() {
        let _one = one_at_a_time();
        unsafe {
            gui_theme_apply_mode(GUI_THEME_LIGHT, 120);
            let (text_color, bg) = (g_theme.text_primary, g_theme.bg_list);
            let mut cell = tagRECT {
                left: 5,
                top: 2,
                right: 165,
                bottom: 27,
            };
            for name in [
                "",
                "12.3 KB",
                "a & b.txt",
                "LAVA To 2FA7.TXT",
                "\u{e9}t\u{e9} \u{4e2d}\u{6587}.txt",
                "a name that needs much more room",
            ] {
                let mut text: Vec<u16> = name.encode_utf16().chain([0]).collect();
                let text = text.as_mut_ptr();
                // Up to the edge of the cell, with dots, right-aligned, and hardly any room.
                for (right, more) in [(165, 0), (157, 32768), (157, 32768 | 2), (40, 32768), (9, 2)] {
                    let flags: u32 = 4 | 32 | 2048 | more;
                    let mut look = |ours: bool| {
                        drawn(170, 30, UNTOUCHED, |dc| {
                            SelectObject(dc, g_theme.font_ui.cast());
                            SetTextColor(dc, text_color);
                            SetBkColor(dc, bg);
                            if ours {
                                draw_list_text(dc, &raw mut cell, 11, right, text, flags);
                                return;
                            }
                            gui_fill_rect(dc, &raw mut cell, bg);
                            let mut tr = tagRECT {
                                left: 11,
                                right,
                                ..cell
                            };
                            DrawTextW(dc, text, -1, &raw mut tr, flags);
                        })
                    };
                    assert!(look(true) == look(false), "{name:?} up to {right}");
                }
            }
        }
    }
}
