use crate::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GuiTheme {
    pub(crate) is_dark: bool,
    pub(crate) bg_window: u32,
    pub(crate) bg_surface: u32,
    pub(crate) bg_elevated: u32,
    pub(crate) bg_input: u32,
    pub(crate) bg_list: u32,
    pub(crate) bg_list_alt: u32,
    pub(crate) bg_hover: u32,
    pub(crate) bg_selected: u32,
    pub(crate) border: u32,
    pub(crate) border_strong: u32,
    pub(crate) text_primary: u32,
    pub(crate) text_secondary: u32,
    pub(crate) text_muted: u32,
    pub(crate) accent: u32,
    pub(crate) accent_hover: u32,
    pub(crate) accent_text: u32,
    pub(crate) success: u32,
    pub(crate) info: u32,
    pub(crate) warning: u32,
    pub(crate) danger: u32,
    pub(crate) badge_krm: u32,
    pub(crate) badge_zip: u32,
    pub(crate) badge_rar: u32,
    pub(crate) badge_arj: u32,
    pub(crate) br_window: *mut HBRUSH__,
    pub(crate) br_surface: *mut HBRUSH__,
    pub(crate) br_elevated: *mut HBRUSH__,
    pub(crate) br_input: *mut HBRUSH__,
    pub(crate) br_list: *mut HBRUSH__,
    pub(crate) font_ui: *mut HFONT__,
    pub(crate) font_ui_bold: *mut HFONT__,
    pub(crate) font_ui_small: *mut HFONT__,
    pub(crate) font_ui_title: *mut HFONT__,
    pub(crate) font_mono: *mut HFONT__,
    pub(crate) dpi: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GuiShellStatus {
    pub(crate) modern_menu: bool,
    pub(crate) classic_menu: bool,
    pub(crate) krm_assoc: bool,
    pub(crate) zip_assoc: bool,
    pub(crate) rar_assoc: bool,
    pub(crate) arj_assoc: bool,
    pub(crate) assoc_registered: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GuiUpdateInfo {
    pub(crate) checked: bool,
    pub(crate) update_available: bool,
    pub(crate) has_installer_asset: bool,
    pub(crate) latest_tag: [i8; 64],
    pub(crate) latest_version: [i8; 64],
    pub(crate) asset_name: [i8; 160],
    pub(crate) download_url: [i8; 512],
    pub(crate) api_asset_url: [i8; 512],
    pub(crate) release_url: [i8; 512],
    pub(crate) asset_size: u64,
    pub(crate) error: [i8; 256],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GuiPackCfg {
    pub(crate) out_path: [i8; 4096],
    pub(crate) fmt: i32,
    pub(crate) mode: i32,
    pub(crate) neural_model: [i8; 128],
    pub(crate) neural_fp8: i32,
    pub(crate) neural_ctx: i32,
    pub(crate) confirmed: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GuiExtractCfg {
    pub(crate) out_dir: [i8; 4096],
    pub(crate) create_subfolder: bool,
    pub(crate) open_after: bool,
    pub(crate) confirmed: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GuiConvertCfg {
    pub(crate) out_path: [i8; 4096],
    pub(crate) fmt: i32,
    pub(crate) mode: i32,
    pub(crate) confirmed: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GuiOpTask {
    pub(crate) kind: i32,
    pub(crate) in_paths: *mut *mut i8,
    pub(crate) n_in_paths: usize,
    pub(crate) archive_path: [i8; 4096],
    pub(crate) out_path: [i8; 4096],
    pub(crate) fmt: i32,
    pub(crate) mode: i32,
    pub(crate) nopts: KramNeuralOpts,
    pub(crate) open_dest_after: bool,
    pub(crate) auto_close_on_ok: bool,
    pub(crate) ok: bool,
    pub(crate) summary: [i8; 512],
}
pub(crate) const GUI_THEME_SYSTEM: i32 = 0;
pub(crate) const GUI_THEME_LIGHT: i32 = 1;
pub(crate) const GUI_THEME_DARK: i32 = 2;

pub(crate) const GUI_EXT_KRAM: i32 = 0;
pub(crate) const GUI_EXT_KRM: i32 = 1;

pub(crate) const KRAM_ICO_APP: i32 = 0;
pub(crate) const KRAM_ICO_KRM: i32 = 1;
pub(crate) const KRAM_ICO_ADD: i32 = 2;
pub(crate) const KRAM_ICO_EXTRACT: i32 = 3;
pub(crate) const KRAM_ICO_TEST: i32 = 4;
pub(crate) const KRAM_ICO_CONVERT: i32 = 5;
pub(crate) const KRAM_ICO_ZIP: i32 = 6;
pub(crate) const KRAM_ICO_RAR: i32 = 7;
pub(crate) const KRAM_ICO_ARJ: i32 = 8;

pub(crate) const VICON_ADD: i32 = 1;
pub(crate) const VICON_EXTRACT: i32 = 2;
pub(crate) const VICON_TEST: i32 = 3;
pub(crate) const VICON_VIEW: i32 = 4;
pub(crate) const VICON_CONVERT: i32 = 5;
pub(crate) const VICON_INFO: i32 = 6;
pub(crate) const VICON_INSPECTOR: i32 = 7;
pub(crate) const VICON_SHELL: i32 = 8;
pub(crate) const VICON_SETTINGS: i32 = 9;
pub(crate) const VICON_THEME: i32 = 10;
pub(crate) const VICON_THEME_LIGHT: i32 = 11;
pub(crate) const VICON_THEME_DARK: i32 = 12;
pub(crate) const VICON_BACK: i32 = 13;
pub(crate) const VICON_UP: i32 = 14;
pub(crate) const VICON_HOME: i32 = 15;
pub(crate) const VICON_REFRESH: i32 = 16;
pub(crate) const VICON_FOLDER: i32 = 17;
pub(crate) const VICON_FOLDER_UP: i32 = 18;
pub(crate) const VICON_DESKTOP: i32 = 19;
pub(crate) const VICON_DOCUMENTS: i32 = 20;
pub(crate) const VICON_DOWNLOADS: i32 = 21;
pub(crate) const VICON_WORKSPACE: i32 = 22;
pub(crate) const VICON_FILE: i32 = 23;
pub(crate) const VICON_FILE_TEXT: i32 = 24;
pub(crate) const VICON_FILE_CODE: i32 = 25;
pub(crate) const VICON_FILE_IMAGE: i32 = 26;
pub(crate) const VICON_FILE_AUDIO: i32 = 27;
pub(crate) const VICON_FILE_BIN: i32 = 28;
pub(crate) const VICON_ARCHIVE: i32 = 29;
pub(crate) const VICON_DRIVE: i32 = 30;
pub(crate) const VICON_SEARCH: i32 = 31;
pub(crate) const VICON_CHECK: i32 = 32;
pub(crate) const VICON_CHECK_CIRCLE: i32 = 33;
pub(crate) const VICON_ERROR_CIRCLE: i32 = 34;
pub(crate) const VICON_CHEVRON_UP: i32 = 35;
pub(crate) const VICON_CHEVRON_DOWN: i32 = 36;
pub(crate) const VICON_KRAM_MARK: i32 = 37;

pub(crate) const OP_PACK_MULTI: i32 = 1;
pub(crate) const OP_UNPACK: i32 = 2;
pub(crate) const OP_VERIFY: i32 = 3;
pub(crate) const OP_CONVERT: i32 = 4;

// Window messages used by the desktop and dialog procedures.
pub(crate) const WM_CREATE: u32 = 0x0001;
pub(crate) const WM_DESTROY: u32 = 0x0002;
pub(crate) const WM_SIZE: u32 = 0x0005;
pub(crate) const WM_ACTIVATE: u32 = 0x0006;
pub(crate) const WM_ENABLE: u32 = 0x000a;
pub(crate) const WM_PAINT: u32 = 0x000f;
pub(crate) const WM_CLOSE: u32 = 0x0010;
pub(crate) const WM_ERASEBKGND: u32 = 0x0014;
pub(crate) const WM_SETTINGCHANGE: u32 = 0x001a;
pub(crate) const WM_DRAWITEM: u32 = 0x002b;
pub(crate) const WM_NOTIFY: u32 = 0x004e;
pub(crate) const WM_KEYDOWN: u32 = 0x0100;
pub(crate) const WM_COMMAND: u32 = 0x0111;
pub(crate) const WM_TIMER: u32 = 0x0113;
pub(crate) const WM_CTLCOLOREDIT: u32 = 0x0133;
pub(crate) const WM_CTLCOLORLISTBOX: u32 = 0x0134;
pub(crate) const WM_CTLCOLORBTN: u32 = 0x0135;
pub(crate) const WM_CTLCOLORSTATIC: u32 = 0x0138;
pub(crate) const WM_MOUSEMOVE: u32 = 0x0200;
pub(crate) const WM_LBUTTONDOWN: u32 = 0x0201;
pub(crate) const WM_DROPFILES: u32 = 0x0233;

const WM_APP: u32 = 0x8000;
pub(crate) const WM_KRAM_OP_DONE: u32 = WM_APP + 10;
pub(crate) const WM_KRAM_SET_UPD_MSG: u32 = WM_APP + 21;
pub(crate) const WM_KRAM_SET_SHELL_MSG: u32 = WM_APP + 22;
pub(crate) const WM_KRAM_AUTO_UPDATE_READY: u32 = WM_APP + 30;
pub(crate) const WM_KRAM_UPDATE_FOUND: u32 = WM_APP + 31;
pub(crate) const WM_KRAM_SHOW_UPDATE_PROMPT: u32 = WM_APP + 32;
pub(crate) const WM_KRAM_SHELL_DONE: u32 = WM_APP + 33;
pub(crate) const WM_KRAM_MANUAL_UPD_DONE: u32 = WM_APP + 34;
pub(crate) const WM_KRAM_PREVIEW_READY: u32 = WM_APP + 35;
