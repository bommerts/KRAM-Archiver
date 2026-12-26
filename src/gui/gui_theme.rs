use crate::*;
// KRAM Theme Engine (System / Light / Dark) + Vector GDI Primitives
pub(crate) static mut g_theme: GuiTheme = unsafe { core::mem::zeroed() };
pub(crate) static mut g_theme_mode: i32 = GUI_THEME_SYSTEM;
pub(crate) static mut g_default_ext: i32 = GUI_EXT_KRAM;
// The startup worker also reads this preference. Keep it independent of
// the desktop edition in the neighboring C checkout.
static AUTO_UPDATE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub(crate) fn auto_update_enabled() -> bool {
    AUTO_UPDATE.load(core::sync::atomic::Ordering::Relaxed)
}
const PREF_KEY: *mut u16 = wide!("Software\\KRAM");
pub(crate) static mut g_show_extract_complete: bool = false;
pub(crate) static mut g_hinst: *mut HINSTANCE__ = ptr::null_mut::<HINSTANCE__>();
static mut s_dwmapi: *mut HINSTANCE__ = ptr::null_mut::<HINSTANCE__>();
static mut s_uxtheme: *mut HINSTANCE__ = ptr::null_mut::<HINSTANCE__>();
static mut s_dwm_set_attr: Option<unsafe extern "C" fn(*mut HWND__, u32, *mut c_void, u32) -> i32> =
    None;
static mut s_set_win_theme: Option<unsafe extern "C" fn(*mut HWND__, *mut u16, *mut u16) -> i32> =
    None;
static mut s_allow_dark_win: Option<unsafe extern "C" fn(*mut HWND__, i32) -> i32> = None;
static mut s_set_app_mode: Option<unsafe extern "C" fn(i32) -> i32> = None;
static mut s_flush_menus: Option<unsafe extern "C" fn()> = None;

pub(crate) unsafe fn gui_dpi(px: i32) -> i32 {
    let d: i32 = if g_theme.dpi > 0 { g_theme.dpi } else { 96 };
    MulDiv(px, d, 96)
}

pub(crate) unsafe fn gui_a2w(src: *mut i8, dst: *mut u16, dst_cap: i32) {
    if dst.is_null() || dst_cap <= 0 {
        return;
    }
    if src.is_null() || *src == 0 {
        *dst = 0u16;
        return;
    }
    let n: i32 = MultiByteToWideChar(65001u32, 8u32, src, -1, dst, dst_cap);
    if n == 0 {
        *dst = 0u16;
    }
    *dst.wrapping_offset((dst_cap - 1) as isize) = 0u16;
}

pub(crate) unsafe fn gui_w2a(src: *mut u16, dst: *mut i8, dst_cap: i32) {
    if dst.is_null() || dst_cap <= 0 {
        return;
    }
    if src.is_null() || *src == 0 {
        *dst = 0i8;
        return;
    }
    if WideCharToMultiByte(
        65001u32,
        128u32,
        src,
        -1,
        dst,
        dst_cap,
        ptr::null_mut::<i8>(),
        ptr::null_mut::<i32>(),
    ) == 0
    {
        *dst = 0i8;
    }
    *dst.wrapping_offset((dst_cap - 1) as isize) = 0i8;
}

pub(crate) unsafe fn gui_format_size(bytes: u64, out: *mut u16, cap: usize) {
    if bytes < 1024u64 {
        let _ = swprintf!(out, cap, wide!("%llu B"), bytes);
    } else if bytes < 1024u64 * 1024u64 {
        let _ = swprintf!(out, cap, wide!("%.1f KB"), bytes as f64 / 1024.0f64);
    } else if bytes < 1024u64 * 1024u64 * 1024u64 {
        let _ = swprintf!(
            out,
            cap,
            wide!("%.2f MB"),
            bytes as f64 / (1024.0f64 * 1024.0f64)
        );
    } else {
        let _ = swprintf!(
            out,
            cap,
            wide!("%.2f GB"),
            bytes as f64 / (1024.0f64 * 1024.0f64 * 1024.0f64)
        );
    }
}

pub(crate) unsafe fn gui_theme_system_is_dark() -> bool {
    let mut hkey: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    let mut val: u32 = 1;
    let mut sz: u32 = size_of::<u32>() as u32;
    if RegOpenKeyExW(
        18446744071562067969usize as *mut HKEY__,
        wide!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        0u32,
        ((131072 | 1 | 8 | 16) & !1048576) as u32,
        &raw mut hkey,
    ) == 0
    {
        RegQueryValueExW(
            hkey,
            wide!("AppsUseLightTheme"),
            ptr::null_mut::<u32>(),
            ptr::null_mut::<u32>(),
            &raw mut val as *mut u8,
            &raw mut sz,
        );
        RegCloseKey(hkey);
    }
    val == 0u32
}

pub(crate) unsafe fn gui_theme_load_pref() -> i32 {
    let mut hkey: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    let mut val: u32 = 0;
    let mut sz: u32 = size_of::<u32>() as u32;
    if RegOpenKeyExW(
        18446744071562067969usize as *mut HKEY__,
        PREF_KEY,
        0u32,
        ((131072 | 1 | 8 | 16) & !1048576) as u32,
        &raw mut hkey,
    ) == 0
    {
        RegQueryValueExW(
            hkey,
            wide!("Theme"),
            ptr::null_mut::<u32>(),
            ptr::null_mut::<u32>(),
            &raw mut val as *mut u8,
            &raw mut sz,
        );
        RegCloseKey(hkey);
    }
    if val > 2u32 {
        val = 0u32;
    }
    val as i32
}

pub(crate) unsafe fn gui_theme_save_pref(mode: i32) {
    let mut hkey: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegCreateKeyExW(
        18446744071562067969usize as *mut HKEY__,
        PREF_KEY,
        0u32,
        ptr::null_mut::<u16>(),
        0u32,
        ((131072 | 2 | 4) & !1048576) as u32,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        &raw mut hkey,
        ptr::null_mut::<u32>(),
    ) == 0
    {
        let mut val: u32 = mode as u32;
        RegSetValueExW(
            hkey,
            wide!("Theme"),
            0u32,
            4u32,
            &raw mut val as *mut u8,
            size_of::<u32>() as u32,
        );
        RegCloseKey(hkey);
    }
}

pub(crate) unsafe fn gui_pref_load_default_ext() -> i32 {
    let mut hkey: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    let mut buf: [u16; 32] = [0; 32];
    let mut r#type: u32 = 0u32;
    let mut cb: u32 = (size_of::<[u16; 32]>() - size_of::<u16>()) as u32;
    if RegOpenKeyExW(
        18446744071562067969usize as *mut HKEY__,
        PREF_KEY,
        0u32,
        ((131072 | 1 | 8 | 16) & !1048576) as u32,
        &raw mut hkey,
    ) == 0
    {
        let rc: i32 = RegQueryValueExW(
            hkey,
            wide!("DefaultExt"),
            ptr::null_mut::<u32>(),
            &raw mut r#type,
            buf.as_mut_ptr() as *mut u8,
            &raw mut cb,
        );
        RegCloseKey(hkey);
        if rc == 0
            && (r#type == 1u32 || r#type == 2u32)
            && (_wcsicmp(buf.as_mut_ptr(), wide!("krm")) == 0
                || _wcsicmp(buf.as_mut_ptr(), wide!(".krm")) == 0)
        {
            return GUI_EXT_KRM;
        }
    }
    GUI_EXT_KRAM
}

pub(crate) unsafe fn gui_pref_save_default_ext(ext: i32) {
    g_default_ext = if ext == GUI_EXT_KRM {
        GUI_EXT_KRM
    } else {
        GUI_EXT_KRAM
    };
    let mut hkey: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegCreateKeyExW(
        18446744071562067969usize as *mut HKEY__,
        PREF_KEY,
        0u32,
        ptr::null_mut::<u16>(),
        0u32,
        ((131072 | 2 | 4) & !1048576) as u32,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        &raw mut hkey,
        ptr::null_mut::<u32>(),
    ) == 0
    {
        let val: *mut u16 = if g_default_ext == GUI_EXT_KRM {
            wide!("krm")
        } else {
            wide!("kram")
        };
        let bytes: u32 = ((wcslen(val) + 1usize) * size_of::<u16>()) as u32;
        RegSetValueExW(
            hkey,
            wide!("DefaultExt"),
            0u32,
            1u32,
            val.cast::<u8>(),
            bytes,
        );
        RegCloseKey(hkey);
    }
}

pub(crate) unsafe fn gui_kram_ext_a() -> *mut i8 {
    if g_default_ext == GUI_EXT_KRM {
        cstr!(".krm")
    } else {
        cstr!(".kram")
    }
}

pub(crate) unsafe fn gui_kram_ext_w() -> *mut u16 {
    if g_default_ext == GUI_EXT_KRM {
        wide!(".krm")
    } else {
        wide!(".kram")
    }
}

pub(crate) unsafe fn gui_kram_ext_bare_a() -> *mut i8 {
    if g_default_ext == GUI_EXT_KRM {
        cstr!("krm")
    } else {
        cstr!("kram")
    }
}

pub(crate) unsafe fn gui_pref_load_auto_update() -> bool {
    let mut hkey: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    let mut val: u32 = 1;
    let mut sz: u32 = size_of::<u32>() as u32;
    if RegOpenKeyExW(
        18446744071562067969usize as *mut HKEY__,
        PREF_KEY,
        0u32,
        ((131072 | 1 | 8 | 16) & !1048576) as u32,
        &raw mut hkey,
    ) == 0
    {
        RegQueryValueExW(
            hkey,
            wide!("AutoUpdate"),
            ptr::null_mut::<u32>(),
            ptr::null_mut::<u32>(),
            &raw mut val as *mut u8,
            &raw mut sz,
        );
        RegCloseKey(hkey);
    }
    val != 0u32
}

pub(crate) unsafe fn gui_pref_save_auto_update(enabled: bool) {
    AUTO_UPDATE.store(enabled, core::sync::atomic::Ordering::Relaxed);
    let mut hkey: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegCreateKeyExW(
        18446744071562067969usize as *mut HKEY__,
        PREF_KEY,
        0u32,
        ptr::null_mut::<u16>(),
        0u32,
        ((131072 | 2 | 4) & !1048576) as u32,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        &raw mut hkey,
        ptr::null_mut::<u32>(),
    ) == 0
    {
        let mut val: u32 = if enabled { 1u32 } else { 0u32 };
        RegSetValueExW(
            hkey,
            wide!("AutoUpdate"),
            0u32,
            4u32,
            &raw mut val as *mut u8,
            size_of::<u32>() as u32,
        );
        RegCloseKey(hkey);
    }
}

/// When the next automatic update check may run, as a Windows file time. Zero is now.
pub(crate) unsafe fn gui_pref_load_next_update_check() -> u64 {
    let mut hkey: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    let mut val: u64 = 0;
    let mut r#type: u32 = 0;
    let mut sz: u32 = size_of::<u64>() as u32;
    if RegOpenKeyExW(
        18446744071562067969usize as *mut HKEY__,
        PREF_KEY,
        0u32,
        ((131072 | 1 | 8 | 16) & !1048576) as u32,
        &raw mut hkey,
    ) == 0
    {
        let rc: i32 = RegQueryValueExW(
            hkey,
            wide!("NextUpdateCheck"),
            ptr::null_mut::<u32>(),
            &raw mut r#type,
            &raw mut val as *mut u8,
            &raw mut sz,
        );
        RegCloseKey(hkey);
        if rc != 0 || r#type != 11u32 || sz != size_of::<u64>() as u32 {
            val = 0;
        }
    }
    val
}

pub(crate) unsafe fn gui_pref_save_next_update_check(time: u64) {
    let mut hkey: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegCreateKeyExW(
        18446744071562067969usize as *mut HKEY__,
        PREF_KEY,
        0u32,
        ptr::null_mut::<u16>(),
        0u32,
        ((131072 | 2 | 4) & !1048576) as u32,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        &raw mut hkey,
        ptr::null_mut::<u32>(),
    ) == 0
    {
        let mut val: u64 = time;
        RegSetValueExW(
            hkey,
            wide!("NextUpdateCheck"),
            0u32,
            11u32,
            &raw mut val as *mut u8,
            size_of::<u64>() as u32,
        );
        RegCloseKey(hkey);
    }
}

pub(crate) unsafe fn gui_pref_load_show_extract_complete() -> bool {
    let mut hkey: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    let mut val: u32 = 0;
    let mut sz: u32 = size_of::<u32>() as u32;
    if RegOpenKeyExW(
        18446744071562067969usize as *mut HKEY__,
        PREF_KEY,
        0u32,
        ((131072 | 1 | 8 | 16) & !1048576) as u32,
        &raw mut hkey,
    ) == 0
    {
        RegQueryValueExW(
            hkey,
            wide!("ShowExtractComplete"),
            ptr::null_mut::<u32>(),
            ptr::null_mut::<u32>(),
            &raw mut val as *mut u8,
            &raw mut sz,
        );
        RegCloseKey(hkey);
    }
    val != 0u32
}

pub(crate) unsafe fn gui_pref_save_show_extract_complete(enabled: bool) {
    g_show_extract_complete = enabled;
    let mut hkey: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegCreateKeyExW(
        18446744071562067969usize as *mut HKEY__,
        PREF_KEY,
        0u32,
        ptr::null_mut::<u16>(),
        0u32,
        ((131072 | 2 | 4) & !1048576) as u32,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        &raw mut hkey,
        ptr::null_mut::<u32>(),
    ) == 0
    {
        let mut val: u32 = if enabled { 1u32 } else { 0u32 };
        RegSetValueExW(
            hkey,
            wide!("ShowExtractComplete"),
            0u32,
            4u32,
            &raw mut val as *mut u8,
            size_of::<u32>() as u32,
        );
        RegCloseKey(hkey);
    }
}

pub(crate) unsafe fn gui_theme_mode_label(mode: i32) -> *mut u16 {
    match mode {
        GUI_THEME_LIGHT => {
            wide!("Light")
        }
        GUI_THEME_DARK => {
            wide!("Dark")
        }
        _ => {
            wide!("System")
        }
    }
}

unsafe fn free_theme_gdi() {
    if !g_theme.br_window.is_null() {
        DeleteObject(g_theme.br_window.cast::<c_void>());
        g_theme.br_window = ptr::null_mut::<HBRUSH__>();
    }
    if !g_theme.br_surface.is_null() {
        DeleteObject(g_theme.br_surface.cast::<c_void>());
        g_theme.br_surface = ptr::null_mut::<HBRUSH__>();
    }
    if !g_theme.br_elevated.is_null() {
        DeleteObject(g_theme.br_elevated.cast::<c_void>());
        g_theme.br_elevated = ptr::null_mut::<HBRUSH__>();
    }
    if !g_theme.br_input.is_null() {
        DeleteObject(g_theme.br_input.cast::<c_void>());
        g_theme.br_input = ptr::null_mut::<HBRUSH__>();
    }
    if !g_theme.br_list.is_null() {
        DeleteObject(g_theme.br_list.cast::<c_void>());
        g_theme.br_list = ptr::null_mut::<HBRUSH__>();
    }
    if !g_theme.font_ui.is_null() {
        DeleteObject(g_theme.font_ui.cast::<c_void>());
        g_theme.font_ui = ptr::null_mut::<HFONT__>();
    }
    if !g_theme.font_ui_bold.is_null() {
        DeleteObject(g_theme.font_ui_bold.cast::<c_void>());
        g_theme.font_ui_bold = ptr::null_mut::<HFONT__>();
    }
    if !g_theme.font_ui_small.is_null() {
        DeleteObject(g_theme.font_ui_small.cast::<c_void>());
        g_theme.font_ui_small = ptr::null_mut::<HFONT__>();
    }
    if !g_theme.font_ui_title.is_null() {
        DeleteObject(g_theme.font_ui_title.cast::<c_void>());
        g_theme.font_ui_title = ptr::null_mut::<HFONT__>();
    }
    if !g_theme.font_mono.is_null() {
        DeleteObject(g_theme.font_mono.cast::<c_void>());
        g_theme.font_mono = ptr::null_mut::<HFONT__>();
    }
}

/// Opens one of Windows' own libraries, from the Windows system folder only.
pub(crate) unsafe fn gui_system_library(name: *mut u16) -> *mut HINSTANCE__ {
    LoadLibraryExW(name, ptr::null_mut(), 0x800)
}

pub(crate) unsafe fn gui_theme_init() {
    memset(&raw mut g_theme as *mut c_void, 0, size_of::<GuiTheme>());
    s_dwmapi = gui_system_library(wide!("dwmapi.dll"));
    if !s_dwmapi.is_null() {
        s_dwm_set_attr = core::mem::transmute::<
            Option<unsafe extern "C" fn() -> isize>,
            Option<unsafe extern "C" fn(*mut HWND__, u32, *mut c_void, u32) -> i32>,
        >(GetProcAddress(s_dwmapi, cstr!("DwmSetWindowAttribute")));
    }
    s_uxtheme = gui_system_library(wide!("uxtheme.dll"));
    if !s_uxtheme.is_null() {
        s_set_win_theme = core::mem::transmute::<
            Option<unsafe extern "C" fn() -> isize>,
            Option<unsafe extern "C" fn(*mut HWND__, *mut u16, *mut u16) -> i32>,
        >(GetProcAddress(s_uxtheme, cstr!("SetWindowTheme")));
        s_allow_dark_win = core::mem::transmute::<
            Option<unsafe extern "C" fn() -> isize>,
            Option<unsafe extern "C" fn(*mut HWND__, i32) -> i32>,
        >(GetProcAddress(s_uxtheme, 133usize as *mut i8));
        s_set_app_mode = core::mem::transmute::<
            Option<unsafe extern "C" fn() -> isize>,
            Option<unsafe extern "C" fn(i32) -> i32>,
        >(GetProcAddress(s_uxtheme, 135usize as *mut i8));
        s_flush_menus = core::mem::transmute::<
            Option<unsafe extern "C" fn() -> isize>,
            Option<unsafe extern "C" fn()>,
        >(GetProcAddress(s_uxtheme, 136usize as *mut i8));
    }
    let mut dpi: i32 = 96;
    let u32: *mut HINSTANCE__ = GetModuleHandleW(wide!("user32.dll"));
    if !u32.is_null() {
        let r#fn: Option<unsafe extern "C" fn() -> u32> =
            core::mem::transmute::<
                Option<unsafe extern "C" fn() -> isize>,
                Option<unsafe extern "C" fn() -> u32>,
            >(GetProcAddress(u32, cstr!("GetDpiForSystem")));
        if let Some(get_dpi) = r#fn {
            dpi = get_dpi() as i32;
        }
    }
    gui_icons_init();
    g_theme_mode = gui_theme_load_pref();
    g_default_ext = gui_pref_load_default_ext();
    AUTO_UPDATE.store(
        gui_pref_load_auto_update(),
        core::sync::atomic::Ordering::Relaxed,
    );
    g_show_extract_complete = gui_pref_load_show_extract_complete();
    gui_theme_apply_mode(g_theme_mode, dpi);
}

pub(crate) unsafe fn gui_theme_shutdown() {
    gui_icons_shutdown();
    free_theme_gdi();
    if !s_uxtheme.is_null() {
        FreeLibrary(s_uxtheme);
        s_uxtheme = ptr::null_mut::<HINSTANCE__>();
    }
    if !s_dwmapi.is_null() {
        FreeLibrary(s_dwmapi);
        s_dwmapi = ptr::null_mut::<HINSTANCE__>();
    }
}

pub(crate) unsafe fn gui_theme_apply_mode(mode: i32, mut dpi: i32) {
    g_theme_mode = mode;
    if dpi <= 0 {
        dpi = if g_theme.dpi > 0 { g_theme.dpi } else { 96 };
    }
    gui_icons_clear_cache();
    free_theme_gdi();
    g_theme.dpi = dpi;
    let dark: bool =
        mode == GUI_THEME_DARK || mode == GUI_THEME_SYSTEM && gui_theme_system_is_dark();
    g_theme.is_dark = dark;
    if let Some(set_app_mode) = s_set_app_mode {
        // 2 = ForceDark, 3 = ForceLight -> themes native Win32 popup menus & scrollbars
        set_app_mode(if dark { 2 } else { 3 });
        if let Some(flush_menus) = s_flush_menus {
            flush_menus();
        }
    }
    if dark {
        g_theme.bg_window = (20 | 23 << 8) as u32 | 29u32 << 16;
        g_theme.bg_surface = (27 | 32 << 8) as u32 | 41u32 << 16;
        g_theme.bg_elevated = (35 | 41 << 8) as u32 | 54u32 << 16;
        g_theme.bg_input = (22 | 26 << 8) as u32 | 34u32 << 16;
        g_theme.bg_list = (22 | 26 << 8) as u32 | 34u32 << 16;
        g_theme.bg_list_alt = (26 | 31 << 8) as u32 | 41u32 << 16;
        g_theme.bg_hover = (42 | 50 << 8) as u32 | 66u32 << 16;
        g_theme.bg_selected = (33 | 58 << 8) as u32 | 92u32 << 16;
        g_theme.border = (45 | 53 << 8) as u32 | 70u32 << 16;
        g_theme.border_strong = (66 | 78 << 8) as u32 | 102u32 << 16;
        g_theme.text_primary = (232 | 236 << 8) as u32 | 244u32 << 16;
        g_theme.text_secondary = (160 | 172 << 8) as u32 | 194u32 << 16;
        g_theme.text_muted = (114 | 126 << 8) as u32 | 148u32 << 16;
        g_theme.accent = (79 | 140 << 8) as u32 | 255u32 << 16;
        g_theme.accent_hover = (107 | 160 << 8) as u32 | 255u32 << 16;
        g_theme.accent_text = (255 | 255 << 8) as u32 | 255u32 << 16;
        g_theme.success = (46 | 204 << 8) as u32 | 113u32 << 16;
        g_theme.info = (56 | 189 << 8) as u32 | 248u32 << 16;
        g_theme.warning = (245 | 158 << 8) as u32 | 11u32 << 16;
        g_theme.danger = (239 | 68 << 8) as u32 | 68u32 << 16;
        g_theme.badge_krm = (99 | 102 << 8) as u32 | 241u32 << 16;
        g_theme.badge_zip = (14 | 165 << 8) as u32 | 233u32 << 16;
        g_theme.badge_rar = (168 | 85 << 8) as u32 | 247u32 << 16;
        g_theme.badge_arj = (234 | 88 << 8) as u32 | 12u32 << 16;
    } else {
        g_theme.bg_window = (243 | 245 << 8) as u32 | 249u32 << 16;
        g_theme.bg_surface = (255 | 255 << 8) as u32 | 255u32 << 16;
        g_theme.bg_elevated = (238 | 241 << 8) as u32 | 246u32 << 16;
        g_theme.bg_input = (255 | 255 << 8) as u32 | 255u32 << 16;
        g_theme.bg_list = (255 | 255 << 8) as u32 | 255u32 << 16;
        g_theme.bg_list_alt = (248 | 250 << 8) as u32 | 252u32 << 16;
        g_theme.bg_hover = (232 | 238 << 8) as u32 | 248u32 << 16;
        g_theme.bg_selected = (219 | 234 << 8) as u32 | 254u32 << 16;
        g_theme.border = (213 | 220 << 8) as u32 | 232u32 << 16;
        g_theme.border_strong = (180 | 192 << 8) as u32 | 212u32 << 16;
        g_theme.text_primary = (15 | 23 << 8) as u32 | 42u32 << 16;
        g_theme.text_secondary = (71 | 85 << 8) as u32 | 105u32 << 16;
        g_theme.text_muted = (100 | 116 << 8) as u32 | 139u32 << 16;
        g_theme.accent = (37 | 99 << 8) as u32 | 235u32 << 16;
        g_theme.accent_hover = (29 | 78 << 8) as u32 | 216u32 << 16;
        g_theme.accent_text = (255 | 255 << 8) as u32 | 255u32 << 16;
        g_theme.success = (22 | 163 << 8) as u32 | 74u32 << 16;
        g_theme.info = (2 | 132 << 8) as u32 | 199u32 << 16;
        g_theme.warning = (217 | 119 << 8) as u32 | 6u32 << 16;
        g_theme.danger = (220 | 38 << 8) as u32 | 38u32 << 16;
        g_theme.badge_krm = (79 | 70 << 8) as u32 | 229u32 << 16;
        g_theme.badge_zip = (2 | 132 << 8) as u32 | 199u32 << 16;
        g_theme.badge_rar = (147 | 51 << 8) as u32 | 234u32 << 16;
        g_theme.badge_arj = (194 | 65 << 8) as u32 | 12u32 << 16;
    }
    g_theme.br_window = CreateSolidBrush(g_theme.bg_window);
    g_theme.br_surface = CreateSolidBrush(g_theme.bg_surface);
    g_theme.br_elevated = CreateSolidBrush(g_theme.bg_elevated);
    g_theme.br_input = CreateSolidBrush(g_theme.bg_input);
    g_theme.br_list = CreateSolidBrush(g_theme.bg_list);
    g_theme.font_ui = CreateFontW(
        -MulDiv(9, dpi, 72),
        0,
        0,
        0,
        400,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        5u32,
        0u32,
        wide!("Segoe UI"),
    );
    g_theme.font_ui_bold = CreateFontW(
        -MulDiv(9, dpi, 72),
        0,
        0,
        0,
        600,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        5u32,
        0u32,
        wide!("Segoe UI"),
    );
    g_theme.font_ui_small = CreateFontW(
        -MulDiv(8, dpi, 72),
        0,
        0,
        0,
        400,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        5u32,
        0u32,
        wide!("Segoe UI"),
    );
    g_theme.font_ui_title = CreateFontW(
        -MulDiv(12, dpi, 72),
        0,
        0,
        0,
        700,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        5u32,
        0u32,
        wide!("Segoe UI"),
    );
    g_theme.font_mono = CreateFontW(
        -MulDiv(9, dpi, 72),
        0,
        0,
        0,
        400,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        5u32,
        1u32,
        wide!("Consolas"),
    );
}

pub(crate) unsafe fn gui_theme_apply_window(hwnd: *mut HWND__) {
    if hwnd.is_null() {
        return;
    }
    let mut dark: i32 = if g_theme.is_dark { 1 } else { 0 };
    if let Some(allow_dark_win) = s_allow_dark_win {
        allow_dark_win(hwnd, dark);
    }
    if let Some(dwm_set_attr) = s_dwm_set_attr {
        // Attr 20 (Win10 20H1+ / Win11) and fallback Attr 19
        if dwm_set_attr(
            hwnd,
            20u32,
            &raw mut dark as *mut c_void,
            size_of::<i32>() as u32,
        ) < 0
        {
            dwm_set_attr(
                hwnd,
                19u32,
                &raw mut dark as *mut c_void,
                size_of::<i32>() as u32,
            );
        }
        // Windows 11 seamless caption, text & border colors
        let mut cap: u32 = g_theme.bg_surface;
        let mut txt: u32 = g_theme.text_primary;
        let mut brd: u32 = g_theme.border;
        dwm_set_attr(
            hwnd,
            35u32,
            &raw mut cap as *mut c_void,
            size_of::<u32>() as u32,
        );
        dwm_set_attr(
            hwnd,
            36u32,
            &raw mut txt as *mut c_void,
            size_of::<u32>() as u32,
        );
        dwm_set_attr(
            hwnd,
            34u32,
            &raw mut brd as *mut c_void,
            size_of::<u32>() as u32,
        );
    }
    if IsWindowVisible(hwnd) != 0 {
        SetWindowPos(
            hwnd,
            ptr::null_mut::<HWND__>(),
            0,
            0,
            0,
            0,
            (2 | 1 | 4 | 16 | 32) as u32,
        );
    }
}

pub(crate) unsafe fn gui_theme_apply_control(hwnd: *mut HWND__) {
    if hwnd.is_null() {
        return;
    }
    let dark: i32 = if g_theme.is_dark { 1 } else { 0 };
    if let Some(allow_dark_win) = s_allow_dark_win {
        allow_dark_win(hwnd, dark);
    }
    let Some(set_win_theme) = s_set_win_theme else {
        return;
    };
    let mut cls: [u16; 64] = [0; 64];
    GetClassNameW(hwnd, cls.as_mut_ptr(), 64);
    if _wcsicmp(cls.as_mut_ptr(), wide!("ComboBox")) == 0 {
        set_win_theme(
            hwnd,
            if dark != 0 {
                wide!("DarkMode_CFD")
            } else {
                wide!("Explorer")
            },
            ptr::null_mut::<u16>(),
        );
        let mut cbi: tagCOMBOBOXINFO = unsafe { core::mem::zeroed() };
        memset(&raw mut cbi as *mut c_void, 0, size_of::<tagCOMBOBOXINFO>());
        cbi.cbSize = size_of::<tagCOMBOBOXINFO>() as u32;
        if GetComboBoxInfo(hwnd, &raw mut cbi) != 0 && !cbi.hwndList.is_null() {
            if let Some(allow_dark_win) = s_allow_dark_win {
                allow_dark_win(cbi.hwndList, dark);
            }
            set_win_theme(
                cbi.hwndList,
                if dark != 0 {
                    wide!("DarkMode_Explorer")
                } else {
                    wide!("Explorer")
                },
                ptr::null_mut::<u16>(),
            );
        }
    } else {
        set_win_theme(
            hwnd,
            if dark != 0 {
                wide!("DarkMode_Explorer")
            } else {
                wide!("Explorer")
            },
            ptr::null_mut::<u16>(),
        );
    }
}

// Modern Antialiased Rounded Primitives & Buttons
pub(crate) unsafe fn gui_fill_round_rect(
    hdc: *mut HDC__,
    rc: *mut tagRECT,
    rad: i32,
    fill: u32,
    border: u32,
) {
    if gui_gdip_fill_round_rect(hdc, rc, rad as f32, fill, border) {
        return;
    }
    let br: *mut HBRUSH__ = if fill == u32::MAX {
        GetStockObject(5).cast::<HBRUSH__>()
    } else {
        CreateSolidBrush(fill)
    };
    let pen: *mut HPEN__ = if border == u32::MAX {
        GetStockObject(8).cast::<HPEN__>()
    } else {
        CreatePen(0, 1, border)
    };
    let old_b: *mut c_void = SelectObject(hdc, br.cast::<c_void>());
    let old_p: *mut c_void = SelectObject(hdc, pen.cast::<c_void>());
    RoundRect(
        hdc,
        (*rc).left,
        (*rc).top,
        (*rc).right,
        (*rc).bottom,
        rad * 2,
        rad * 2,
    );
    SelectObject(hdc, old_b);
    SelectObject(hdc, old_p);
    if fill != u32::MAX {
        DeleteObject(br.cast::<c_void>());
    }
    if border != u32::MAX {
        DeleteObject(pen.cast::<c_void>());
    }
}

// A plain rectangle, without making a brush for it
pub(crate) unsafe fn gui_fill_rect(hdc: *mut HDC__, rc: *mut tagRECT, color: u32) {
    let old: u32 = SetBkColor(hdc, color);
    ExtTextOutW(hdc, 0, 0, 2u32, rc, ptr::null_mut::<u16>(), 0u32, ptr::null_mut::<i32>());
    SetBkColor(hdc, old);
}

pub(crate) unsafe fn gui_draw_pill(
    hdc: *mut HDC__,
    rc: *mut tagRECT,
    text: *mut u16,
    bg: u32,
    fg: u32,
) {
    let rad: i32 = ((*rc).bottom - (*rc).top) / 2;
    gui_fill_round_rect(hdc, rc, rad, bg, u32::MAX);
    SetBkMode(hdc, 1);
    SetTextColor(hdc, fg);
    let old_f: *mut c_void = SelectObject(hdc, g_theme.font_ui_bold.cast::<c_void>());
    let mut tr: tagRECT = *rc;
    DrawTextW(hdc, text, -1, &raw mut tr, (1 | 4 | 32) as u32);
    SelectObject(hdc, old_f);
}

pub(crate) unsafe fn gui_draw_button(
    dis: *mut tagDRAWITEMSTRUCT,
    is_primary: bool,
    is_hovered: bool,
) {
    let hdc: *mut HDC__ = (*dis).hDC;
    let mut rc: tagRECT = (*dis).rcItem;
    let pressed: bool = (*dis).itemState & 1u32 != 0u32;
    let disabled: bool = (*dis).itemState & 4u32 != 0u32;
    let mut bg: u32 = 0;
    let mut fg: u32 = 0;
    let mut brd: u32 = 0;
    if disabled {
        bg = g_theme.bg_elevated;
        fg = g_theme.text_muted;
        brd = g_theme.border;
    } else if is_primary {
        bg = if pressed {
            g_theme.accent
        } else {
            if is_hovered {
                g_theme.accent_hover
            } else {
                g_theme.accent
            }
        };
        fg = g_theme.accent_text;
        brd = bg;
    } else {
        bg = if pressed {
            g_theme.bg_selected
        } else {
            if is_hovered {
                g_theme.bg_hover
            } else {
                g_theme.bg_elevated
            }
        };
        fg = g_theme.text_primary;
        brd = if (*dis).itemState & 16u32 != 0 {
            g_theme.accent
        } else {
            g_theme.border_strong
        };
    }
    // Clear parent background behind rounded corners
    FillRect(hdc, &raw mut rc, g_theme.br_window);
    gui_fill_round_rect(hdc, &raw mut rc, gui_dpi(6), bg, brd);
    let mut txt: [u16; 128] = [0; 128];
    GetWindowTextW((*dis).hwndItem, txt.as_mut_ptr(), 128);
    SetBkMode(hdc, 1);
    SetTextColor(hdc, fg);
    let old_f: *mut c_void = SelectObject(
        hdc,
        (if is_primary {
            g_theme.font_ui_bold
        } else {
            g_theme.font_ui
        })
        .cast::<c_void>(),
    );
    DrawTextW(hdc, txt.as_mut_ptr(), -1, &raw mut rc, (1 | 4 | 32) as u32);
    SelectObject(hdc, old_f);
}

pub(crate) unsafe fn gui_draw_danger_button(dis: *mut tagDRAWITEMSTRUCT, is_hovered: bool) {
    let hdc: *mut HDC__ = (*dis).hDC;
    let mut rc: tagRECT = (*dis).rcItem;
    let pressed: bool = (*dis).itemState & 1u32 != 0u32;
    let disabled: bool = (*dis).itemState & 4u32 != 0u32;
    let mut bg: u32 = 0;
    let mut fg: u32 = 0;
    let mut brd: u32 = 0;
    if disabled {
        bg = g_theme.bg_elevated;
        fg = g_theme.text_muted;
        brd = g_theme.border;
    } else if pressed || is_hovered {
        bg = g_theme.danger;
        fg = (255 | 255 << 8) as u32 | 255u32 << 16;
        brd = g_theme.danger;
    } else {
        bg = g_theme.bg_elevated;
        fg = g_theme.danger;
        brd = g_theme.danger;
    }
    FillRect(hdc, &raw mut rc, g_theme.br_window);
    gui_fill_round_rect(hdc, &raw mut rc, gui_dpi(6), bg, brd);
    let mut txt: [u16; 128] = [0; 128];
    GetWindowTextW((*dis).hwndItem, txt.as_mut_ptr(), 128);
    SetBkMode(hdc, 1);
    SetTextColor(hdc, fg);
    let old_f: *mut c_void = SelectObject(
        hdc,
        (if disabled {
            g_theme.font_ui
        } else {
            g_theme.font_ui_bold
        })
        .cast::<c_void>(),
    );
    DrawTextW(hdc, txt.as_mut_ptr(), -1, &raw mut rc, (1 | 4 | 32) as u32);
    SelectObject(hdc, old_f);
}
