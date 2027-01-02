use crate::*;
const MAX_PATH: i32 = 260;

// The combined program is kram.exe. The installer and the separate desktop
// target use kramgui.exe, even if both targets were built with standalone.
macro_rules! open_with_key {
    ($suffix:literal) => {{
        const KEY: &str = concat!(
            "Software\\Classes\\Applications\\",
            env!("CARGO_BIN_NAME"),
            ".exe",
            $suffix
        );
        static TEXT: [u16; KEY.len() + 1] = utf16(KEY);
        TEXT.as_ptr().cast_mut()
    }};
}

fn combined_app() -> bool {
    env!("CARGO_BIN_NAME") == "kram"
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct WinrtApi {
    pub(crate) h_combase: *mut HINSTANCE__,
    pub(crate) loaded_combase: bool,
    pub(crate) RoInitialize: Option<unsafe extern "C" fn(i32) -> i32>,
    pub(crate) RoUninitialize: Option<unsafe extern "C" fn()>,
    pub(crate) RoActivateInstance:
        Option<unsafe extern "C" fn(*mut HSTRING__, *mut *mut IInspectable) -> i32>,
    pub(crate) RoGetActivationFactory:
        Option<unsafe extern "C" fn(*mut HSTRING__, *mut _GUID, *mut *mut c_void) -> i32>,
    pub(crate) WindowsCreateString:
        Option<unsafe extern "C" fn(*mut u16, u32, *mut *mut HSTRING__) -> i32>,
    pub(crate) WindowsDeleteString: Option<unsafe extern "C" fn(*mut HSTRING__) -> i32>,
    pub(crate) WindowsGetStringRawBuffer:
        Option<unsafe extern "C" fn(*mut HSTRING__, *mut u32) -> *mut u16>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct DeployCb {
pub(crate) lpVtbl: *mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgressVtbl,
pub(crate) r#ref: i32,
pub(crate) h_event: *mut c_void,
pub(crate) status: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramPkgInfo {
    pub(crate) full_name: [u16; 256],
    pub(crate) inst_path: [u16; 520],
    pub(crate) ext_path: [u16; 520],
    pub(crate) status_ok: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct AppxTask {
    pub(crate) is_register: bool,
    pub(crate) exe_dir: [u16; 520],
    pub(crate) manifest: [u16; 520],
    pub(crate) ok: bool,
    pub(crate) unsupported_os: bool,
    pub(crate) err: [i8; 256],
}

const HKCU: *mut HKEY__ = 18446744071562067969usize as *mut HKEY__;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Association {
    Native,
    Shared,
    OpenWithOnly,
}

#[derive(Clone, Copy)]
struct KramAssocDef {
    ext: *mut u16,
    progid: *mut u16,
    desc: *mut u16,
    icon_idx: i32,
    mode: Association,
}
// Which Explorer menus the last check found, or 0 to check again
static EXPLORER_MENUS: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);
static mut k_repo_packages_key: *mut u16 = wide!("Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\Repository\\Packages");
static mut k_packaged_com_key: *mut u16 = wide!("Software\\Classes\\PackagedCom\\Package");
static mut k_classic_menu_keys: [*mut u16; 8] = [
    wide!("Software\\Classes\\*\\shell\\KRAM"),
    wide!("Software\\Classes\\Directory\\shell\\KRAM"),
    wide!("Software\\Classes\\SystemFileAssociations\\.kram\\shell\\KRAM_Extract"),
    wide!("Software\\Classes\\SystemFileAssociations\\.krm\\shell\\KRAM_Extract"),
    wide!("Software\\Classes\\SystemFileAssociations\\.zip\\shell\\KRAM_Extract"),
    wide!("Software\\Classes\\SystemFileAssociations\\.rar\\shell\\KRAM_Extract"),
    wide!("Software\\Classes\\SystemFileAssociations\\.arj\\shell\\KRAM_Extract"),
    wide!("Software\\Classes\\SystemFileAssociations\\.iso\\shell\\KRAM_Extract"),
];
// Exact WinRT / COM Interface GUIDs (avoids linking runtimeobject.lib/uuid.lib)
static mut KRAM_IID_IUnknown: _GUID = _GUID {
    Data1: 0u32,
    Data2: 0u16,
    Data3: 0u16,
    Data4: [192u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 70u8],
};
static mut KRAM_IID_IAgileObject: _GUID = _GUID {
    Data1: 2498374548u32,
    Data2: 59852u16,
    Data3: 18912u16,
    Data4: [192u8, 255u8, 238u8, 100u8, 202u8, 143u8, 91u8, 144u8],
};
static mut KRAM_IID_IAsyncInfo: _GUID = _GUID {
    Data1: 54u32,
    Data2: 0u16,
    Data3: 0u16,
    Data4: [192u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 70u8],
};
static mut KRAM_IID_IUriRuntimeClassFactory: _GUID = _GUID {
    Data1: 1151957359u32,
    Data2: 29246u16,
    Data3: 20447u16,
    Data4: [162u8, 24u8, 3u8, 62u8, 117u8, 176u8, 192u8, 132u8],
};
static mut KRAM_IID_IPackageManager: _GUID = _GUID {
    Data1: 2591902565u32,
    Data2: 24207u16,
    Data3: 20423u16,
    Data4: [162u8, 229u8, 127u8, 105u8, 37u8, 203u8, 139u8, 83u8],
};
static mut KRAM_IID_IPackageManager2: _GUID = _GUID {
    Data1: 4155166861u32,
    Data2: 2112u16,
    Data3: 18162u16,
    Data4: [181u8, 216u8, 202u8, 212u8, 118u8, 147u8, 160u8, 149u8],
};
static mut KRAM_IID_IPackageManager9: _GUID = _GUID {
    Data1: 447189045u32,
    Data2: 52337u16,
    Data3: 19246u16,
    Data4: [128u8, 166u8, 199u8, 4u8, 29u8, 133u8, 121u8, 167u8],
};
static mut KRAM_IID_IRegisterPackageOptions: _GUID = _GUID {
    Data1: 1735463591u32,
    Data2: 20692u16,
    Data3: 18796u16,
    Data4: [132u8, 21u8, 6u8, 2u8, 180u8, 198u8, 211u8, 191u8],
};
static mut KRAM_IID_DeployCompletedHandler: _GUID = _GUID {
    Data1: 1847357737u32,
    Data2: 25056u16,
    Data3: 23944u16,
    Data4: [159u8, 212u8, 243u8, 206u8, 101u8, 160u8, 87u8, 25u8],
};
static mut KRAM_IID_IPackage3: _GUID = _GUID {
    Data1: 1601407841u32,
    Data2: 63594u16,
    Data3: 18711u16,
    Data4: [147u8, 209u8, 241u8, 238u8, 157u8, 59u8, 53u8, 217u8],
};
static mut KRAM_IID_IPackage8: _GUID = _GUID {
    Data1: 743985019u32,
    Data2: 52778u16,
    Data3: 19430u16,
    Data4: [160u8, 147u8, 119u8, 207u8, 187u8, 42u8, 126u8, 161u8],
};

unsafe fn guid_eq(a: *mut _GUID, b: *mut _GUID) -> bool {
    memcmp(a.cast::<c_void>(), b.cast::<c_void>(), size_of::<_GUID>()) == 0
}

unsafe fn winrt_load(api: *mut WinrtApi) -> bool {
    memset(api.cast::<c_void>(), 0, size_of::<WinrtApi>());
    (*api).h_combase = GetModuleHandleW(wide!("combase.dll"));
    if (*api).h_combase.is_null() {
        (*api).h_combase = gui_system_library(wide!("combase.dll"));
        (*api).loaded_combase = !(*api).h_combase.is_null();
    }
    if (*api).h_combase.is_null() {
        return false;
    }
    (*api).RoInitialize = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(i32) -> i32>,
    >(GetProcAddress((*api).h_combase, cstr!("RoInitialize")));
    (*api).RoUninitialize = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn()>,
    >(GetProcAddress((*api).h_combase, cstr!("RoUninitialize")));
    (*api).RoActivateInstance = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut HSTRING__, *mut *mut IInspectable) -> i32>,
    >(GetProcAddress(
        (*api).h_combase,
        cstr!("RoActivateInstance"),
    ));
    (*api).RoGetActivationFactory = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut HSTRING__, *mut _GUID, *mut *mut c_void) -> i32>,
    >(GetProcAddress(
        (*api).h_combase,
        cstr!("RoGetActivationFactory"),
    ));
    (*api).WindowsCreateString = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut u16, u32, *mut *mut HSTRING__) -> i32>,
    >(GetProcAddress(
        (*api).h_combase,
        cstr!("WindowsCreateString"),
    ));
    (*api).WindowsDeleteString = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut HSTRING__) -> i32>,
    >(GetProcAddress(
        (*api).h_combase,
        cstr!("WindowsDeleteString"),
    ));
    (*api).WindowsGetStringRawBuffer = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut HSTRING__, *mut u32) -> *mut u16>,
    >(GetProcAddress(
        (*api).h_combase,
        cstr!("WindowsGetStringRawBuffer"),
    ));
    if (*api).RoInitialize.is_none()
        || (*api).RoUninitialize.is_none()
        || (*api).RoActivateInstance.is_none()
        || (*api).RoGetActivationFactory.is_none()
        || (*api).WindowsCreateString.is_none()
        || (*api).WindowsDeleteString.is_none()
        || (*api).WindowsGetStringRawBuffer.is_none()
    {
        if (*api).loaded_combase {
            FreeLibrary((*api).h_combase);
        }
        memset(api.cast::<c_void>(), 0, size_of::<WinrtApi>());
        return false;
    }
    true
}

unsafe fn winrt_unload(api: *mut WinrtApi) {
    if !api.is_null() && (*api).loaded_combase && !(*api).h_combase.is_null() {
        FreeLibrary((*api).h_combase);
    }
    if !api.is_null() {
        memset(api.cast::<c_void>(), 0, size_of::<WinrtApi>());
    }
}

unsafe fn winrt_hstr(api: *mut WinrtApi, ws: *mut u16) -> *mut HSTRING__ {
    let mut hs: *mut HSTRING__ = ptr::null_mut::<HSTRING__>();
    if ws.is_null() || *ws == 0 {
        return ptr::null_mut::<HSTRING__>();
    }
    if ((*api).WindowsCreateString).unwrap()(ws, wcslen(ws) as u32, &raw mut hs) < 0 {
        return ptr::null_mut::<HSTRING__>();
    }
    hs
}

unsafe fn winrt_hstr_copy(api: *mut WinrtApi, hs: *mut HSTRING__, out: *mut u16, cap: usize) {
    if out.is_null() || cap == 0usize {
        return;
    }
    *out = 0u16;
    if hs.is_null() {
        return;
    }
    let mut len: u32 = 0;
    let raw: *mut u16 = ((*api).WindowsGetStringRawBuffer).unwrap()(hs, &raw mut len);
    if raw.is_null() || len == 0u32 {
        return;
    }
    let n: usize = if (len as usize) < cap - 1usize {
        len as usize
    } else {
        cap - 1usize
    };
    memcpy(
        out.cast::<c_void>(),
        raw.cast::<c_void>(),
        (n as u64 * size_of::<u16>() as u64) as usize,
    );
    *out.wrapping_add(n) = 0u16;
}

// Registry & String Helpers
unsafe fn reg_set_str(root: *mut HKEY__, subkey: *mut u16, name: *mut u16, val: *mut u16) -> bool {
    let mut hk: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegCreateKeyExW(
        root,
        subkey,
        0u32,
        ptr::null_mut::<u16>(),
        0u32,
        (1 | 2) as u32,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        &raw mut hk,
        ptr::null_mut::<u32>(),
    ) != 0
    {
        return false;
    }
    let bytes: u32 = ((wcslen(val) + 1usize) * size_of::<u16>()) as u32;
    // Skip redundant writes when the exact REG_SZ value is already set
    let mut cur: [u16; 1024] = [0; 1024];
    let mut cur_type: u32 = 0;
    let mut cur_cb: u32 = size_of::<[u16; 1024]>() as u32;
    if (bytes as usize) <= size_of::<[u16; 1024]>()
        && RegQueryValueExW(
            hk,
            name,
            ptr::null_mut::<u32>(),
            &raw mut cur_type,
            cur.as_mut_ptr() as *mut u8,
            &raw mut cur_cb,
        ) == 0
        && cur_type == 1u32
        && cur_cb == bytes
        && memcmp(
            cur.as_mut_ptr() as *mut c_void,
            val.cast::<c_void>(),
            bytes as usize,
        ) == 0
    {
        RegCloseKey(hk);
        return true;
    }
    let rc: i32 = RegSetValueExW(hk, name, 0u32, 1u32, val.cast::<u8>(), bytes);
    RegCloseKey(hk);
    rc == 0
}

unsafe fn reg_get_str(
    root: *mut HKEY__,
    subkey: *mut u16,
    name: *mut u16,
    out: *mut u16,
    cap: usize,
) -> bool {
    if out.is_null() || cap == 0usize {
        return false;
    }
    *out = 0u16;
    let mut hk: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegOpenKeyExW(
        root,
        subkey,
        0u32,
        ((131072 | 1 | 8 | 16) & !1048576) as u32,
        &raw mut hk,
    ) != 0
    {
        return false;
    }
    let mut r#type: u32 = 0u32;
    let mut cb: u32 = ((cap - 1usize) as u64 * size_of::<u16>() as u64) as u32;
    let rc: i32 = RegQueryValueExW(
        hk,
        name,
        ptr::null_mut::<u32>(),
        &raw mut r#type,
        out.cast::<u8>(),
        &raw mut cb,
    );
    RegCloseKey(hk);
    if rc != 0 || r#type != 1u32 && r#type != 2u32 {
        *out = 0u16;
        return false;
    }
    *out.wrapping_add(cap - 1usize) = 0u16;
    true
}

unsafe fn reg_key_exists(root: *mut HKEY__, subkey: *mut u16) -> bool {
    let mut hk: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegOpenKeyExW(
        root,
        subkey,
        0u32,
        ((131072 | 1 | 8 | 16) & !1048576) as u32,
        &raw mut hk,
    ) == 0
    {
        RegCloseKey(hk);
        return true;
    }
    false
}

unsafe fn reg_default_equals(root: *mut HKEY__, subkey: *mut u16, expected: *mut u16) -> bool {
    let mut buf: [u16; 128] = [0; 128];
    if !reg_get_str(
        root,
        subkey,
        ptr::null_mut::<u16>(),
        buf.as_mut_ptr(),
        128usize,
    ) {
        return false;
    }
    _wcsicmp(buf.as_mut_ptr(), expected) == 0
}

unsafe fn reg_has_subkey_prefix(root: *mut HKEY__, subkey: *mut u16, prefix: *mut u16) -> bool {
    let mut hk: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegOpenKeyExW(root, subkey, 0u32, 8u32, &raw mut hk) != 0 {
        return false;
    }
    let plen: usize = wcslen(prefix);
    let mut found: bool = false;
    {
        let mut idx: u32 = 0;
        'cycle1: loop {
            let mut name: [u16; 256] = [0; 256];
            let mut cch: u32 = 256;
            let rc: i32 = RegEnumKeyExW(
                hk,
                idx,
                name.as_mut_ptr(),
                &raw mut cch,
                ptr::null_mut::<u32>(),
                ptr::null_mut::<u16>(),
                ptr::null_mut::<u32>(),
                ptr::null_mut::<_FILETIME>(),
            );
            if rc == 259 {
                break 'cycle1;
            }
            if rc == 0 && cch as usize >= plen && _wcsnicmp(name.as_mut_ptr(), prefix, plen) == 0 {
                found = true;
                break 'cycle1;
            }
            if rc != 0 && rc != 234 {
                break 'cycle1;
            }
            idx += 1u32;
        }
    }
    RegCloseKey(hk);
    found
}

unsafe fn reg_delete_tree_ok(root: *mut HKEY__, subkey: *mut u16) -> bool {
    let rc: i32 = RegDeleteTreeW(root, subkey);
    rc == 0 || rc == 2 || rc == 3
}

// Remove a registry key only when it has no values and no subkeys left.
unsafe fn reg_delete_empty_key(root: *mut HKEY__, subkey: *mut u16) {
    let mut hk: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegOpenKeyExW(root, subkey, 0u32, 1u32, &raw mut hk) != 0 {
        return;
    }
    let mut subkeys: u32 = 0u32;
    let mut values: u32 = 0u32;
    let rc: i32 = RegQueryInfoKeyW(
        hk,
        ptr::null_mut::<u16>(),
        ptr::null_mut::<u32>(),
        ptr::null_mut::<u32>(),
        &raw mut subkeys,
        ptr::null_mut::<u32>(),
        ptr::null_mut::<u32>(),
        &raw mut values,
        ptr::null_mut::<u32>(),
        ptr::null_mut::<u32>(),
        ptr::null_mut::<u32>(),
        ptr::null_mut::<_FILETIME>(),
    );
    RegCloseKey(hk);
    if rc == 0 && subkeys == 0 && values == 0 {
        RegDeleteKeyW(root, subkey);
    }
}

// Remove empty SystemFileAssociations parent keys left after removing KRAM_Extract.
unsafe fn prune_empty_archive_menu_parents(root: *mut HKEY__, classes_key: *mut u16) {
    let mut sfa: [u16; 256] = [0; 256];
    let _ = swprintf!(
        &raw mut sfa as *mut u16,
        256usize,
        wide!("%s\\SystemFileAssociations"),
        classes_key
    );
    for d in ASSOCIATIONS {
        let mut sfa_ext: [u16; 256] = [0; 256];
        let mut sfa_shell: [u16; 256] = [0; 256];
        let _ = swprintf!(
            &raw mut sfa_ext as *mut u16,
            256usize,
            wide!("%s\\%s"),
            &raw mut sfa as *mut u16,
            d.ext
        );
        let _ = swprintf!(
            &raw mut sfa_shell as *mut u16,
            256usize,
            wide!("%s\\shell"),
            &raw mut sfa_ext as *mut u16
        );
        reg_delete_empty_key(root, sfa_shell.as_mut_ptr());
        reg_delete_empty_key(root, sfa_ext.as_mut_ptr());
    }
    reg_delete_empty_key(root, sfa.as_mut_ptr());
}

unsafe fn reg_set_none(root: *mut HKEY__, subkey: *mut u16, name: *mut u16) -> bool {
    let mut hk: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegCreateKeyExW(
        root,
        subkey,
        0u32,
        ptr::null_mut::<u16>(),
        0u32,
        (1 | 2) as u32,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        &raw mut hk,
        ptr::null_mut::<u32>(),
    ) != 0
    {
        return false;
    }
    let mut cur_type: u32 = 0;
    let mut cur_cb: u32 = 0;
    if RegQueryValueExW(
        hk,
        name,
        ptr::null_mut::<u32>(),
        &raw mut cur_type,
        ptr::null_mut::<u8>(),
        &raw mut cur_cb,
    ) == 0
        && cur_type == 0u32
        && cur_cb == 0u32
    {
        RegCloseKey(hk);
        return true;
    }
    let rc: i32 = RegSetValueExW(hk, name, 0u32, 0u32, ptr::null_mut::<u8>(), 0u32);
    RegCloseKey(hk);
    rc == 0
}

unsafe fn reg_delete_value_ok(root: *mut HKEY__, subkey: *mut u16, name: *mut u16) -> bool {
    let mut hk: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    let mut rc: i32 = RegOpenKeyExW(root, subkey, 0u32, 2u32, &raw mut hk);
    if rc == 2 || rc == 3 {
        return true;
    }
    if rc != 0 {
        return false;
    }
    rc = RegDeleteValueW(hk, name);
    RegCloseKey(hk);
    rc == 0 || rc == 2 || rc == 3
}

// Query Windows' actual effective default handler via shlwapi!AssocQueryStringW
unsafe fn is_ext_effective_kram(ext: *mut u16, expected_progid: *mut u16) -> bool {
    static mut s_fn: Option<
        unsafe extern "C" fn(u32, u32, *mut u16, *mut u16, *mut u16, *mut u32) -> i32,
    > = None;
    static mut s_resolved: bool = false;
    if !s_resolved {
        let mut h_sh: *mut HINSTANCE__ = GetModuleHandleW(wide!("shlwapi.dll"));
        if h_sh.is_null() {
            h_sh = gui_system_library(wide!("shlwapi.dll"));
        }
        if !h_sh.is_null() {
            s_fn = core::mem::transmute::<
                Option<unsafe extern "C" fn() -> isize>,
                Option<
                    unsafe extern "C" fn(u32, u32, *mut u16, *mut u16, *mut u16, *mut u32) -> i32,
                >,
            >(GetProcAddress(h_sh, cstr!("AssocQueryStringW")));
        }
        s_resolved = true;
    }
    let Some(query) = s_fn else {
        let mut key: [u16; 128] = [0; 128];
        let _ = swprintf!(
            &raw mut key as *mut u16,
            128usize,
            wide!("Software\\Classes\\%s"),
            ext
        );
        return reg_default_equals(
            18446744071562067969usize as *mut HKEY__,
            key.as_mut_ptr(),
            expected_progid,
        );
    };
    // ASSOCF_NOFIXUPS (0x100) | ASSOCF_INIT_IGNOREUNKNOWN (0x400); ASSOCSTR_PROGID = 20
    let flags: u32 = 256u32 | 1024u32;
    let mut buf: [u16; 520] = [0; 520];
    let mut cch: u32 = (MAX_PATH * 2) as u32;
    if query(
        flags,
        20u32,
        ext,
        wide!("open"),
        buf.as_mut_ptr(),
        &raw mut cch,
    ) >= 0
        && buf[0] != 0
        && _wcsicmp(buf.as_mut_ptr(), expected_progid) == 0
    {
        return true;
    }
    // Also recognize a direct Open With selection.
    cch = (MAX_PATH * 2) as u32;
    if query(
        flags,
        2u32,
        ext,
        wide!("open"),
        buf.as_mut_ptr(),
        &raw mut cch,
    ) >= 0
        && buf[0] != 0
    {
        let mut base: *mut u16 = wcsrchr(buf.as_mut_ptr(), b'\\' as u16);
        base = if !base.is_null() {
            base.wrapping_add(1)
        } else {
            buf.as_mut_ptr()
        };
        if _wcsicmp(base, wide!("kramgui.exe")) == 0
            || combined_app() && _wcsicmp(base, wide!("kram.exe")) == 0
        {
            return true;
        }
    }
    false
}

unsafe fn reg_add_subcmd(
    base_key: *mut u16,
    id: *mut u16,
    label: *mut u16,
    icon: *mut u16,
    cmd: *mut u16,
) -> bool {
    let mut key: [u16; 512] = [0; 512];
    let mut cmd_key: [u16; 512] = [0; 512];
    let _ = swprintf!(
        &raw mut key as *mut u16,
        512usize,
        wide!("%s\\shell\\%s"),
        base_key,
        id
    );
    let _ = swprintf!(
        &raw mut cmd_key as *mut u16,
        512usize,
        wide!("%s\\command"),
        &raw mut key as *mut u16
    );
    if !reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        key.as_mut_ptr(),
        wide!("MUIVerb"),
        label,
    ) {
        return false;
    }
    if !icon.is_null() && *icon != 0 {
        reg_set_str(
            18446744071562067969usize as *mut HKEY__,
            key.as_mut_ptr(),
            wide!("Icon"),
            icon,
        );
    }
    reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        cmd_key.as_mut_ptr(),
        ptr::null_mut::<u16>(),
        cmd,
    )
}

unsafe fn sanitize_single_line(s: *mut i8) {
    if s.is_null() {
        return;
    }
    let mut w: usize = 0;
    let mut in_ws: bool = true;
    {
        let mut r: usize = 0;
        while *s.wrapping_add(r) != 0 {
            let c: u8 = *s.wrapping_add(r) as u8;
            if c as i32 == 13 || c as i32 == 10 || c as i32 == 9 || c as i32 == b' ' as i32 {
                if !in_ws {
                    *s.wrapping_add({
                        let before = w;
                        w += 1;
                        before
                    }) = b' ' as i32 as i8;
                    in_ws = true;
                }
            } else if c as i32 >= 32 {
                *s.wrapping_add({
                    let before = w;
                    w += 1;
                    before
                }) = c as i8;
                in_ws = false;
            }
            r += 1usize;
        }
    }
    while w > 0usize && *s.wrapping_add(w - 1usize) as i32 == b' ' as i32 {
        w -= 1usize;
    }
    *s.wrapping_add(w) = 0i8;
}

unsafe fn path_eq_norm_w(mut a: *mut u16, mut b: *mut u16) -> bool {
    if a.is_null() || b.is_null() || *a == 0 || *b == 0 {
        return false;
    }
    if _wcsnicmp(a, wide!("\\\\?\\"), 4usize) == 0 {
        a = a.wrapping_add(4);
    }
    if _wcsnicmp(b, wide!("\\\\?\\"), 4usize) == 0 {
        b = b.wrapping_add(4);
    }
    let mut la: usize = wcslen(a);
    let mut lb: usize = wcslen(b);
    while la > 3usize
        && (*a.wrapping_add(la - 1usize) as i32 == b'\\' as u16 as i32
            || *a.wrapping_add(la - 1usize) as i32 == b'/' as u16 as i32)
    {
        la -= 1usize;
    }
    while lb > 3usize
        && (*b.wrapping_add(lb - 1usize) as i32 == b'\\' as u16 as i32
            || *b.wrapping_add(lb - 1usize) as i32 == b'/' as u16 as i32)
    {
        lb -= 1usize;
    }
    if la != lb {
        return false;
    }
    {
        let mut i: usize = 0;
        while i < la {
            let ca: u16 = (if *a.wrapping_add(i) as i32 == b'/' as u16 as i32 {
                b'\\' as u16 as i32
            } else {
                towlower(*a.wrapping_add(i)) as i32
            }) as u16;
            let cb: u16 = (if *b.wrapping_add(i) as i32 == b'/' as u16 as i32 {
                b'\\' as u16 as i32
            } else {
                towlower(*b.wrapping_add(i)) as i32
            }) as u16;
            if ca as i32 != cb as i32 {
                return false;
            }
            i += 1usize;
        }
    }
    true
}

unsafe fn is_windows_11_or_later() -> bool {
    let h_nt: *mut HINSTANCE__ = GetModuleHandleW(wide!("ntdll.dll"));
    if h_nt.is_null() {
        return true;
    }
    let r#fn: Option<unsafe extern "C" fn(*mut _OSVERSIONINFOW) -> i32> =
        core::mem::transmute::<
            Option<unsafe extern "C" fn() -> isize>,
            Option<unsafe extern "C" fn(*mut _OSVERSIONINFOW) -> i32>,
        >(GetProcAddress(h_nt, cstr!("RtlGetVersion")));
    if r#fn.is_none() {
        return true;
    }
    let mut osv: _OSVERSIONINFOW = unsafe { core::mem::zeroed() };
    memset(&raw mut osv as *mut c_void, 0, size_of::<_OSVERSIONINFOW>());
    osv.dwOSVersionInfoSize = size_of::<_OSVERSIONINFOW>() as u32;
    if (r#fn).unwrap()(&raw mut osv) != 0 {
        return true;
    }
    osv.dwMajorVersion > 10u32 || osv.dwMajorVersion == 10u32 && osv.dwBuildNumber >= 22000u32
}

// Parse Identity Version="x.y.z.w" from AppxManifest.xml
unsafe fn parse_manifest_version(manifest_path: *mut u16, out_ver: *mut u16, cap: usize) -> bool {
    if out_ver.is_null() || cap == 0usize {
        return false;
    }
    *out_ver = 0u16;
    let hf: *mut c_void = CreateFileW(
        manifest_path,
        2147483648u32,
        (1 | 2) as u32,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        3u32,
        128u32,
        ptr::null_mut::<c_void>(),
    );
    if hf == -1isize as *mut c_void {
        return false;
    }
    let mut buf: [i8; 4096] = [0; 4096];
    let mut got: u32 = 0;
    let ok: i32 = ReadFile(
        hf,
        buf.as_mut_ptr() as *mut c_void,
        (size_of::<[i8; 4096]>() - 1usize) as u32,
        &raw mut got,
        ptr::null_mut::<_OVERLAPPED>(),
    );
    CloseHandle(hf);
    if ok == 0 || got == 0u32 {
        return false;
    }
    *(buf.as_mut_ptr()).wrapping_add(got as usize) = 0i8;
    let id: *mut i8 = strstr(buf.as_mut_ptr(), cstr!("<Identity"));
    if id.is_null() {
        return false;
    }
    let end: *mut i8 = strchr(id, b'>' as i32);
    let mut v: *mut i8 = strstr(id, cstr!("Version=\""));
    if v.is_null() || !end.is_null() && v > end {
        return false;
    }
    v = v.wrapping_add(9);
    let mut o: usize = 0;
    'cycle1: while *v != 0 && *v as i32 != b'"' as i32 && o + 1usize < cap {
        let c: u8 = *({
            let before = v;
            v = v.wrapping_add(1);
            before
        }) as u8;
        if c as i32 >= b'0' as i32 && (c as i32) <= b'9' as i32 || c as i32 == b'.' as i32 {
            *out_ver.wrapping_add({
                let before = o;
                o += 1;
                before
            }) = c as u16;
        } else {
            break 'cycle1;
        }
    }
    *out_ver.wrapping_add(o) = 0u16;
    o > 0usize
}

// Convert local/UNC Windows filesystem path to RFC 3986 file:// URI (UTF-8 percent-encoded)
unsafe fn path_to_file_uri_w(mut path: *mut u16, out: *mut u16, cap: usize) -> bool {
    if path.is_null() || *path == 0 || out.is_null() || cap < 16usize {
        return false;
    }
    if _wcsnicmp(path, wide!("\\\\?\\"), 4usize) == 0 {
        path = path.wrapping_add(4);
    }
    let is_unc: bool =
        *path as i32 == b'\\' as u16 as i32 && *path.wrapping_add(1) as i32 == b'\\' as u16 as i32;
    let body: *mut u16 = if is_unc { path.wrapping_add(2) } else { path };
    let prefix: *mut u16 = if is_unc {
        wide!("file://")
    } else {
        wide!("file:///")
    };
    let u8_len: i32 = WideCharToMultiByte(
        65001u32,
        0u32,
        body,
        -1,
        ptr::null_mut::<i8>(),
        0,
        ptr::null_mut::<i8>(),
        ptr::null_mut::<i32>(),
    );
    if u8_len <= 1 {
        return false;
    }
    let u8: *mut i8 = malloc(u8_len as usize).cast::<i8>();
    if u8.is_null() {
        return false;
    }
    WideCharToMultiByte(
        65001u32,
        0u32,
        body,
        -1,
        u8,
        u8_len,
        ptr::null_mut::<i8>(),
        ptr::null_mut::<i32>(),
    );
    static mut hex: [u16; 17] = wide_array!("0123456789ABCDEF", 17);
    let mut o: usize = wcslen(prefix);
    if o + 1usize >= cap {
        free(u8.cast::<c_void>());
        return false;
    }
    memcpy(
        out.cast::<c_void>(),
        prefix.cast::<c_void>(),
        (o as u64 * size_of::<u16>() as u64) as usize,
    );
    {
        let mut i: i32 = 0;
        while *u8.wrapping_offset(i as isize) != 0 {
            let c: u8 = *u8.wrapping_offset(i as isize) as u8;
            if c as i32 == b'\\' as i32 || c as i32 == b'/' as i32 {
                if o + 1usize >= cap {
                    free(u8.cast::<c_void>());
                    return false;
                }
                *out.wrapping_add({
                    let before = o;
                    o += 1;
                    before
                }) = b'/' as u16;
            } else if c as i32 >= b'A' as i32 && (c as i32) <= b'Z' as i32
                || c as i32 >= b'a' as i32 && (c as i32) <= b'z' as i32
                || c as i32 >= b'0' as i32 && (c as i32) <= b'9' as i32
                || c as i32 == b'-' as i32
                || c as i32 == b'_' as i32
                || c as i32 == b'.' as i32
                || c as i32 == b'~' as i32
                || c as i32 == b':' as i32
                || c as i32 == b'!' as i32
                || c as i32 == b'$' as i32
                || c as i32 == b'&' as i32
                || c as i32 == b'\'' as i32
                || c as i32 == b'(' as i32
                || c as i32 == b')' as i32
                || c as i32 == b'*' as i32
                || c as i32 == b'+' as i32
                || c as i32 == b',' as i32
                || c as i32 == b';' as i32
                || c as i32 == b'=' as i32
                || c as i32 == b'@' as i32
            {
                if o + 1usize >= cap {
                    free(u8.cast::<c_void>());
                    return false;
                }
                *out.wrapping_add({
                    let before = o;
                    o += 1;
                    before
                }) = c as u16;
            } else {
                if o + 3usize >= cap {
                    free(u8.cast::<c_void>());
                    return false;
                }
                *out.wrapping_add({
                    let before = o;
                    o += 1;
                    before
                }) = b'%' as u16;
                *out.wrapping_add({
                    let before = o;
                    o += 1;
                    before
                }) = *(&raw mut hex as *mut u16).wrapping_offset((c as i32 >> 4 & 15) as isize);
                *out.wrapping_add({
                    let before = o;
                    o += 1;
                    before
                }) = *(&raw mut hex as *mut u16).wrapping_offset((c as i32 & 15) as isize);
            }
            i += 1;
        }
    }
    *out.wrapping_add(o) = 0u16;
    free(u8.cast::<c_void>());
    true
}

// Stop Idle KRAM.ShellExtension COM Surrogate (dllhost.exe)
// When Windows removes or updates a sparse package whose <com:SurrogateServer>
// dllhost.exe is alive, Windows PLM waits 30 seconds for Quiesce before
// forcibly killing dllhost.exe (Application Hang Event 1002). Stopping only
// our own stateless dllhost.exe surrogate beforehand eliminates the 30s stall
// and immediately unlocks KramShellExt.dll for reloads and updates.
unsafe fn stop_kram_shell_surrogates() {
    let h_k32: *mut HINSTANCE__ = GetModuleHandleW(wide!("kernel32.dll"));
    if h_k32.is_null() {
        return;
    }
    let fn_get_pkg: Option<unsafe extern "C" fn(*mut c_void, *mut u32, *mut u16) -> i32> =
        core::mem::transmute::<
            Option<unsafe extern "C" fn() -> isize>,
            Option<unsafe extern "C" fn(*mut c_void, *mut u32, *mut u16) -> i32>,
        >(GetProcAddress(h_k32, cstr!("GetPackageFullName")));
    if fn_get_pkg.is_none() {
        return;
    }
    let snap: *mut c_void = CreateToolhelp32Snapshot(2u32, 0u32);
    if snap == -1isize as *mut c_void {
        return;
    }
    let self_pid: u32 = GetCurrentProcessId();
    let mut killed: [*mut c_void; 32] = [ptr::null_mut::<c_void>(); 32];
    let mut killed_cnt: u32 = 0;
    let mut pe: tagPROCESSENTRY32W = unsafe { core::mem::zeroed() };
    memset(
        &raw mut pe as *mut c_void,
        0,
        size_of::<tagPROCESSENTRY32W>(),
    );
    pe.dwSize = size_of::<tagPROCESSENTRY32W>() as u32;
    if Process32FirstW(snap, &raw mut pe) != 0 {
        loop {
            'step1: {
                if pe.th32ProcessID == 0u32 || pe.th32ProcessID == self_pid {
                    break 'step1;
                }
                if _wcsicmp(&raw mut pe.szExeFile as *mut u16, wide!("dllhost.exe")) != 0 {
                    break 'step1;
                }
                let mut hp: *mut c_void =
                    OpenProcess((4096 | 1 | 1048576) as u32, 0, pe.th32ProcessID);
                if hp.is_null() {
                    break 'step1;
                }
                let mut full_name: [u16; 256] = [0; 256];
                let mut len: u32 = 256;
                let rc: i32 = (fn_get_pkg).unwrap()(hp, &raw mut len, full_name.as_mut_ptr());
                if rc == 0
                    && _wcsnicmp(
                        full_name.as_mut_ptr(),
                        wide!("KRAM.ShellExtension_"),
                        20usize,
                    ) == 0
                {
                    TerminateProcess(hp, 0u32);
                    if killed_cnt < 32u32 {
                        *(&raw mut killed as *mut *mut c_void).wrapping_add(
                            ({
                                let before = killed_cnt;
                                killed_cnt += 1;
                                before
                            }) as usize,
                        ) = hp;
                        hp = ptr::null_mut::<c_void>();
                    } else {
                        WaitForSingleObject(hp, 1000u32);
                    }
                }
                if !hp.is_null() {
                    CloseHandle(hp);
                }
            }
            if Process32NextW(snap, &raw mut pe) == 0 {
                break;
            }
        }
    }
    CloseHandle(snap);
    if killed_cnt > 0u32 {
        WaitForMultipleObjects(killed_cnt, &raw mut killed as *mut *mut c_void, 1, 2000u32);
        {
            let mut i: u32 = 0;
            while i < killed_cnt {
                CloseHandle(*(&raw mut killed as *mut *mut c_void).wrapping_add(i as usize));
                i += 1u32;
            }
        }
    }
}

unsafe extern "C" fn deploy_cb_qi(
    This: *mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress,
    riid: *mut _GUID,
    ppv: *mut *mut c_void,
) -> i32 {
    if ppv.is_null() {
        return -2147467261;
    }
    if guid_eq(riid, &raw mut KRAM_IID_IUnknown)
        || guid_eq(riid, &raw mut KRAM_IID_IAgileObject)
        || guid_eq(riid, &raw mut KRAM_IID_DeployCompletedHandler)
    {
        *ppv = This.cast::<c_void>();
        ((*(*This).lpVtbl).AddRef).unwrap()(This);
        return 0;
    }
    *ppv = ptr::null_mut::<c_void>();
    -2147467262
}

unsafe extern "C" fn deploy_cb_addref(
    This: *mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress,
) -> u32 {
    let self_: *mut DeployCb = This.cast::<DeployCb>();
    _InterlockedIncrement(&raw mut (*self_).r#ref) as u32
}

unsafe extern "C" fn deploy_cb_release(
    This: *mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress,
) -> u32 {
    let self_: *mut DeployCb = This.cast::<DeployCb>();
    let r: u32 = _InterlockedDecrement(&raw mut (*self_).r#ref) as u32;
    if r == 0u32 {
        if !(*self_).h_event.is_null() {
            CloseHandle((*self_).h_event);
        }
        free(self_.cast::<c_void>());
    }
    r
}

unsafe extern "C" fn deploy_cb_invoke(
    This: *mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress,
    op: *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress,
    status: i32,
) -> i32 {
    {
        let _ = op;
    };
    let self_: *mut DeployCb = This.cast::<DeployCb>();
    _InterlockedExchange(&raw mut (*self_).status, status);
    if !(*self_).h_event.is_null() {
        SetEvent((*self_).h_event);
    }
    0
}
static mut g_deploy_cb_vtbl: __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgressVtbl = __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgressVtbl { QueryInterface: Some(deploy_cb_qi), AddRef: Some(deploy_cb_addref), Release: Some(deploy_cb_release), Invoke: Some(deploy_cb_invoke) };

unsafe fn format_hr_error(hr: i32, out: *mut i8, cap: usize) {
    if out.is_null() || cap == 0usize {
        return;
    }
    let mut wbuf: [u16; 256] = [0; 256];
    let n: u32 = FormatMessageW(
        (4096 | 512) as u32,
        ptr::null_mut::<c_void>(),
        hr as u32,
        0u32,
        wbuf.as_mut_ptr(),
        255u32,
        ptr::null_mut::<*mut i8>(),
    );
    if n > 0u32 {
        let mut abuf: [i8; 256] = [0; 256];
        WideCharToMultiByte(
            65001u32,
            0u32,
            wbuf.as_mut_ptr(),
            -1,
            abuf.as_mut_ptr(),
            size_of::<[i8; 256]>() as i32,
            ptr::null_mut::<i8>(),
            ptr::null_mut::<i32>(),
        );
        sanitize_single_line(abuf.as_mut_ptr());
        if abuf[0] != 0 {
            snprintf!(
                out,
                cap,
                cstr!("%s (0x%08lX)"),
                &raw mut abuf as *mut i8,
                hr as u32
            );
            return;
        }
    }
    snprintf!(out, cap, cstr!("Windows AppX error 0x%08lX"), hr as u32);
}

unsafe fn await_deploy_op(
    api: *mut WinrtApi,
    op: *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress,
    out_ext_hr: *mut i32,
    err_out: *mut i8,
    err_cap: usize,
) -> bool {
    if !out_ext_hr.is_null() {
        *out_ext_hr = 0;
    }
    if !err_out.is_null() && err_cap > 0usize {
        *err_out = 0i8;
    }
    if op.is_null() {
        if !err_out.is_null() {
            snprintf!(err_out, err_cap, cstr!("AppX deployment did not start."));
        }
        return false;
    }
    let cb: *mut DeployCb = calloc(1usize, size_of::<DeployCb>()).cast::<DeployCb>();
    if cb.is_null() {
        if !err_out.is_null() {
            snprintf!(
                err_out,
                err_cap,
                cstr!("Out of memory waiting for AppX deployment.")
            );
        }
        return false;
    }
    (*cb).lpVtbl = &raw mut g_deploy_cb_vtbl;
    (*cb).r#ref = 1;
    (*cb).status = Started;
    (*cb).h_event = CreateEventW(
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        1,
        0,
        ptr::null_mut::<u16>(),
    );
    if (*cb).h_event.is_null() {
        free(cb.cast::<c_void>());
        if !err_out.is_null() {
            snprintf!(err_out, err_cap, cstr!("Failed to create AppX wait event."));
        }
        return false;
    }
    let hr: i32 = ((*(*op).lpVtbl).put_Completed).unwrap()(op, cb.cast::<__FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress>());
    if hr < 0 {
        ((*(*cb).lpVtbl).Release).unwrap()(cb.cast::<__FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress>());
        if !out_ext_hr.is_null() {
            *out_ext_hr = hr;
        }
        format_hr_error(hr, err_out, err_cap);
        return false;
    }
    let w: u32 = WaitForSingleObject((*cb).h_event, 60000u32);
    let mut st: i32 = _InterlockedCompareExchange(&raw mut (*cb).status, 0, 0);
    ((*(*cb).lpVtbl).Release).unwrap()(cb.cast::<__FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress>());
    let mut info: *mut IAsyncInfo = ptr::null_mut::<IAsyncInfo>();
    if w == 258u32 {
        if ((*(*op).lpVtbl).QueryInterface).unwrap()(
            op,
            &raw mut KRAM_IID_IAsyncInfo,
            &raw mut info as *mut *mut c_void,
        ) >= 0
            && !info.is_null()
        {
            ((*(*info).lpVtbl).Cancel).unwrap()(info);
            ((*(*info).lpVtbl).Close).unwrap()(info);
            ((*(*info).lpVtbl).Release).unwrap()(info);
        }
        if !out_ext_hr.is_null() {
            *out_ext_hr = HRESULT_FROM_WIN32(1460u32);
        }
        if !err_out.is_null() {
            snprintf!(
                err_out,
                err_cap,
                cstr!("Timed out waiting for Windows AppX shell registration.")
            );
        }
        return false;
    }
    let mut info_hr: i32 = 0;
    if ((*(*op).lpVtbl).QueryInterface).unwrap()(
        op,
        &raw mut KRAM_IID_IAsyncInfo,
        &raw mut info as *mut *mut c_void,
    ) >= 0
        && !info.is_null()
    {
        let mut cur_st: i32 = st;
        if ((*(*info).lpVtbl).get_Status).unwrap()(info, &raw mut cur_st) >= 0 {
            st = cur_st;
        }
        ((*(*info).lpVtbl).get_ErrorCode).unwrap()(info, &raw mut info_hr);
    }
    let mut res: *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult =
        ptr::null_mut::<__x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult>();
    let res_hr: i32 = ((*(*op).lpVtbl).GetResults).unwrap()(op, &raw mut res);
    let mut ext_hr: i32 = 0;
    let mut text_buf: [i8; 256] = [0; 256];
    if !res.is_null() {
        ((*(*res).lpVtbl).get_ExtendedErrorCode).unwrap()(res, &raw mut ext_hr);
        let mut hs_err: *mut HSTRING__ = ptr::null_mut::<HSTRING__>();
        if ((*(*res).lpVtbl).get_ErrorText).unwrap()(res, &raw mut hs_err) >= 0 && !hs_err.is_null()
        {
            let mut len: u32 = 0;
            let raw: *mut u16 = ((*api).WindowsGetStringRawBuffer).unwrap()(hs_err, &raw mut len);
            if !raw.is_null() && len > 0u32 {
                WideCharToMultiByte(
                    65001u32,
                    0u32,
                    raw,
                    len as i32,
                    text_buf.as_mut_ptr(),
                    size_of::<[i8; 256]>() as i32 - 1,
                    ptr::null_mut::<i8>(),
                    ptr::null_mut::<i32>(),
                );
                *(text_buf.as_mut_ptr()).wrapping_add(size_of::<[i8; 256]>() - 1usize) = 0i8;
                sanitize_single_line(text_buf.as_mut_ptr());
            }
            ((*api).WindowsDeleteString).unwrap()(hs_err);
        }
        ((*(*res).lpVtbl).Release).unwrap()(res);
    }
    if !info.is_null() {
        ((*(*info).lpVtbl).Close).unwrap()(info);
        ((*(*info).lpVtbl).Release).unwrap()(info);
    }
    if st == Completed && res_hr >= 0 && ext_hr >= 0 {
        return true;
    }
    let mut final_hr: i32 = if ext_hr < 0 {
        ext_hr
    } else {
        if info_hr < 0 {
            info_hr
        } else {
            res_hr
        }
    };
    if final_hr >= 0 {
        final_hr = -2147467259;
    }
    if !out_ext_hr.is_null() {
        *out_ext_hr = final_hr;
    }
    if !err_out.is_null() && err_cap > 0usize {
        if text_buf[0] != 0 {
            snprintf!(err_out, err_cap, cstr!("%s"), &raw mut text_buf as *mut i8);
        } else {
            format_hr_error(final_hr, err_out, err_cap);
        }
    }
    false
}

unsafe fn winrt_make_file_uri(
    api: *mut WinrtApi,
    uf: *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory,
    path: *mut u16,
) -> *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass {
    let mut uri_w: [u16; 1560] = [0; 1560];
    if !path_to_file_uri_w(path, uri_w.as_mut_ptr(), (MAX_PATH * 6) as usize) {
        return ptr::null_mut::<__x_ABI_CWindows_CFoundation_CIUriRuntimeClass>();
    }
    let hs: *mut HSTRING__ = winrt_hstr(api, uri_w.as_mut_ptr());
    if hs.is_null() {
        return ptr::null_mut::<__x_ABI_CWindows_CFoundation_CIUriRuntimeClass>();
    }
    let mut uri: *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass =
        ptr::null_mut::<__x_ABI_CWindows_CFoundation_CIUriRuntimeClass>();
    let hr: i32 = ((*(*uf).lpVtbl).CreateUri).unwrap()(uf, hs, &raw mut uri);
    ((*api).WindowsDeleteString).unwrap()(hs);
    if hr >= 0 {
        uri
    } else {
        ptr::null_mut::<__x_ABI_CWindows_CFoundation_CIUriRuntimeClass>()
    }
}

unsafe fn append_unique_pkg(list: *mut KramPkgInfo, count: *mut i32, item: *mut KramPkgInfo) {
    if *count >= 16 || (*item).full_name[0] == 0 {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < *count {
            if _wcsicmp(
                &raw mut (*list.wrapping_offset(i as isize)).full_name as *mut u16,
                &raw mut (*item).full_name as *mut u16,
            ) == 0
            {
                return;
            }
            i += 1;
        }
    }
    *list.wrapping_offset(
        ({
            let slot = count;
            let prev = *slot;
            *slot = prev + 1;
            prev
        }) as isize,
    ) = *item;
}

unsafe fn find_installed_kram_pkgs(
    api: *mut WinrtApi,
    pm: *mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager,
    out: *mut KramPkgInfo,
    mut max_out: i32,
) -> i32 {
    let mut cnt: i32 = 0;
    if max_out > 16 {
        max_out = 16;
    }
    if !pm.is_null() {
        let hs_name: *mut HSTRING__ = winrt_hstr(api, wide!("KRAM.ShellExtension"));
        let hs_pub: *mut HSTRING__ = winrt_hstr(api, wide!("CN=KRAM"));
        let mut iter_able: *mut __FIIterable_1_Windows__CApplicationModel__CPackage =
            ptr::null_mut::<__FIIterable_1_Windows__CApplicationModel__CPackage>();
        // Empty userSecurityId (NULL HSTRING) queries packages for the current user
        let hr: i32 = ((*(*pm).lpVtbl).FindPackagesByUserSecurityIdNamePublisher).unwrap()(
            pm,
            ptr::null_mut::<HSTRING__>(),
            hs_name,
            hs_pub,
            &raw mut iter_able,
        );
        if !hs_name.is_null() {
            ((*api).WindowsDeleteString).unwrap()(hs_name);
        }
        if !hs_pub.is_null() {
            ((*api).WindowsDeleteString).unwrap()(hs_pub);
        }
        if hr >= 0 && !iter_able.is_null() {
            let mut it: *mut __FIIterator_1_Windows__CApplicationModel__CPackage =
                ptr::null_mut::<__FIIterator_1_Windows__CApplicationModel__CPackage>();
            if ((*(*iter_able).lpVtbl).First).unwrap()(iter_able, &raw mut it) >= 0 && !it.is_null()
            {
                let mut has_cur: u8 = 0;
                'cycle1: while cnt < max_out
                    && ((*(*it).lpVtbl).get_HasCurrent).unwrap()(it, &raw mut has_cur) >= 0
                    && has_cur != 0
                {
                    let mut pkg: *mut __x_ABI_CWindows_CApplicationModel_CIPackage =
                        ptr::null_mut::<__x_ABI_CWindows_CApplicationModel_CIPackage>();
                    if ((*(*it).lpVtbl).get_Current).unwrap()(it, &raw mut pkg) >= 0
                        && !pkg.is_null()
                    {
                        let mut info: KramPkgInfo = unsafe { core::mem::zeroed() };
                        memset(&raw mut info as *mut c_void, 0, size_of::<KramPkgInfo>());
                        let mut pid: *mut __x_ABI_CWindows_CApplicationModel_CIPackageId =
                            ptr::null_mut::<__x_ABI_CWindows_CApplicationModel_CIPackageId>();
                        if ((*(*pkg).lpVtbl).get_Id).unwrap()(pkg, &raw mut pid) >= 0
                            && !pid.is_null()
                        {
                            let mut hs_fn: *mut HSTRING__ = ptr::null_mut::<HSTRING__>();
                            if ((*(*pid).lpVtbl).get_FullName).unwrap()(pid, &raw mut hs_fn) >= 0
                                && !hs_fn.is_null()
                            {
                                winrt_hstr_copy(
                                    api,
                                    hs_fn,
                                    &raw mut info.full_name as *mut u16,
                                    256usize,
                                );
                                ((*api).WindowsDeleteString).unwrap()(hs_fn);
                            }
                            ((*(*pid).lpVtbl).Release).unwrap()(pid);
                        }
                        let mut pkg3: *mut __x_ABI_CWindows_CApplicationModel_CIPackage3 =
                            ptr::null_mut::<__x_ABI_CWindows_CApplicationModel_CIPackage3>();
                        if ((*(*pkg).lpVtbl).QueryInterface).unwrap()(
                            pkg,
                            &raw mut KRAM_IID_IPackage3,
                            &raw mut pkg3 as *mut *mut c_void,
                        ) >= 0
                            && !pkg3.is_null()
                        {
                            let mut ps: *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus =
                                ptr::null_mut::<__x_ABI_CWindows_CApplicationModel_CIPackageStatus>(
                                );
                            if ((*(*pkg3).lpVtbl).get_Status).unwrap()(pkg3, &raw mut ps) >= 0
                                && !ps.is_null()
                            {
                                let mut ok: u8 = 0;
                                if ((*(*ps).lpVtbl).VerifyIsOK).unwrap()(ps, &raw mut ok) >= 0 {
                                    info.status_ok = ok != 0;
                                }
                                ((*(*ps).lpVtbl).Release).unwrap()(ps);
                            }
                            ((*(*pkg3).lpVtbl).Release).unwrap()(pkg3);
                        }
                        let mut pkg8: *mut __x_ABI_CWindows_CApplicationModel_CIPackage8 =
                            ptr::null_mut::<__x_ABI_CWindows_CApplicationModel_CIPackage8>();
                        if ((*(*pkg).lpVtbl).QueryInterface).unwrap()(
                            pkg,
                            &raw mut KRAM_IID_IPackage8,
                            &raw mut pkg8 as *mut *mut c_void,
                        ) >= 0
                            && !pkg8.is_null()
                        {
                            let mut hs_p: *mut HSTRING__ = ptr::null_mut::<HSTRING__>();
                            if ((*(*pkg8).lpVtbl).get_InstalledPath).unwrap()(pkg8, &raw mut hs_p)
                                >= 0
                                && !hs_p.is_null()
                            {
                                winrt_hstr_copy(
                                    api,
                                    hs_p,
                                    &raw mut info.inst_path as *mut u16,
                                    (MAX_PATH * 2) as usize,
                                );
                                ((*api).WindowsDeleteString).unwrap()(hs_p);
                            }
                            hs_p = ptr::null_mut::<HSTRING__>();
                            if ((*(*pkg8).lpVtbl).get_EffectiveExternalPath).unwrap()(
                                pkg8,
                                &raw mut hs_p,
                            ) >= 0
                                && !hs_p.is_null()
                            {
                                winrt_hstr_copy(
                                    api,
                                    hs_p,
                                    &raw mut info.ext_path as *mut u16,
                                    (MAX_PATH * 2) as usize,
                                );
                                ((*api).WindowsDeleteString).unwrap()(hs_p);
                            }
                            ((*(*pkg8).lpVtbl).Release).unwrap()(pkg8);
                        }
                        if info.ext_path[0] == 0 && info.full_name[0] != 0 {
                            let mut rkey: [u16; 512] = [0; 512];
                            let _ = swprintf!(
                                &raw mut rkey as *mut u16,
                                512usize,
                                wide!("%s\\%s"),
                                k_repo_packages_key,
                                &raw mut info.full_name as *mut u16
                            );
                            reg_get_str(
                                18446744071562067969usize as *mut HKEY__,
                                rkey.as_mut_ptr(),
                                wide!("PackageRootFolder"),
                                &raw mut info.ext_path as *mut u16,
                                (MAX_PATH * 2) as usize,
                            );
                        }
                        append_unique_pkg(out, &raw mut cnt, &raw mut info);
                        ((*(*pkg).lpVtbl).Release).unwrap()(pkg);
                    }
                    let mut moved: u8 = 0;
                    if ((*(*it).lpVtbl).MoveNext).unwrap()(it, &raw mut moved) < 0 || moved == 0 {
                        break 'cycle1;
                    }
                }
                ((*(*it).lpVtbl).Release).unwrap()(it);
            }
            ((*(*iter_able).lpVtbl).Release).unwrap()(iter_able);
        }
    }
    // Also catch any stale HKCU repository entry (e.g. if publisher ever differed)
    let mut hk: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    if RegOpenKeyExW(
        18446744071562067969usize as *mut HKEY__,
        k_repo_packages_key,
        0u32,
        8u32,
        &raw mut hk,
    ) == 0
    {
        {
            let mut idx: u32 = 0;
            'cycle2: while cnt < max_out {
                let mut name: [u16; 256] = [0; 256];
                let mut cch: u32 = 256;
                let rc: i32 = RegEnumKeyExW(
                    hk,
                    idx,
                    name.as_mut_ptr(),
                    &raw mut cch,
                    ptr::null_mut::<u32>(),
                    ptr::null_mut::<u16>(),
                    ptr::null_mut::<u32>(),
                    ptr::null_mut::<_FILETIME>(),
                );
                if rc == 259 {
                    break 'cycle2;
                }
                if rc == 0
                    && cch >= 20u32
                    && _wcsnicmp(name.as_mut_ptr(), wide!("KRAM.ShellExtension_"), 20usize) == 0
                {
                    let mut info: KramPkgInfo = unsafe { core::mem::zeroed() };
                    memset(&raw mut info as *mut c_void, 0, size_of::<KramPkgInfo>());
                    wcsncpy(
                        &raw mut info.full_name as *mut u16,
                        name.as_mut_ptr(),
                        255usize,
                    );
                    let mut rkey: [u16; 512] = [0; 512];
                    let _ = swprintf!(
                        &raw mut rkey as *mut u16,
                        512usize,
                        wide!("%s\\%s"),
                        k_repo_packages_key,
                        &raw mut name as *mut u16
                    );
                    reg_get_str(
                        18446744071562067969usize as *mut HKEY__,
                        rkey.as_mut_ptr(),
                        wide!("PackageRootFolder"),
                        &raw mut info.ext_path as *mut u16,
                        (MAX_PATH * 2) as usize,
                    );
                    append_unique_pkg(out, &raw mut cnt, &raw mut info);
                }
                if rc != 0 && rc != 234 {
                    break 'cycle2;
                }
                idx += 1u32;
            }
        }
        RegCloseKey(hk);
    }
    cnt
}

unsafe fn winrt_remove_pkg(
    api: *mut WinrtApi,
    pm2: *mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2,
    full_name: *mut u16,
    err_out: *mut i8,
    err_cap: usize,
) -> bool {
    let hs_fn: *mut HSTRING__ = winrt_hstr(api, full_name);
    if hs_fn.is_null() {
        if !err_out.is_null() {
            snprintf!(
                err_out,
                err_cap,
                cstr!("Out of memory allocating package name.")
            );
        }
        return false;
    }
    let mut op: *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress = ptr::null_mut::<__FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress>();
    let hr: i32 = ((*(*pm2).lpVtbl).RemovePackageWithOptionsAsync).unwrap()(
        pm2,
        hs_fn,
        RemovalOptions_None,
        &raw mut op,
    );
    ((*api).WindowsDeleteString).unwrap()(hs_fn);
    if hr < 0 || op.is_null() {
        format_hr_error(hr, err_out, err_cap);
        return false;
    }
    let ok: bool = await_deploy_op(api, op, ptr::null_mut::<i32>(), err_out, err_cap);
    ((*(*op).lpVtbl).Release).unwrap()(op);
    ok
}

enum RegistrationMode {
    Development,
    Unsigned,
}

unsafe fn winrt_register_pkg(
    api: *mut WinrtApi,
    pm9: *mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9,
    manifest_uri: *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
    ext_uri: *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
    mode: RegistrationMode,
    out_ext_hr: *mut i32,
    error: &mut [i8],
) -> bool {
    let (err_out, err_cap) = (error.as_mut_ptr(), error.len());
    if !out_ext_hr.is_null() {
        *out_ext_hr = 0;
    }
    let hs_cls: *mut HSTRING__ = winrt_hstr(
        api,
        wide!("Windows.Management.Deployment.RegisterPackageOptions"),
    );
    if hs_cls.is_null() {
        if !err_out.is_null() {
            snprintf!(
                err_out,
                err_cap,
                cstr!("Out of memory creating WinRT options class name.")
            );
        }
        return false;
    }
    let mut insp: *mut IInspectable = ptr::null_mut::<IInspectable>();
    let mut hr: i32 = ((*api).RoActivateInstance).unwrap()(hs_cls, &raw mut insp);
    ((*api).WindowsDeleteString).unwrap()(hs_cls);
    if hr < 0 || insp.is_null() {
        if !out_ext_hr.is_null() {
            *out_ext_hr = hr;
        }
        format_hr_error(hr, err_out, err_cap);
        return false;
    }
    let mut opts: *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions =
        ptr::null_mut::<__x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions>();
    hr = ((*(*insp).lpVtbl).QueryInterface).unwrap()(
        insp,
        &raw mut KRAM_IID_IRegisterPackageOptions,
        &raw mut opts as *mut *mut c_void,
    );
    ((*(*insp).lpVtbl).Release).unwrap()(insp);
    if hr < 0 || opts.is_null() {
        if !out_ext_hr.is_null() {
            *out_ext_hr = hr;
        }
        format_hr_error(hr, err_out, err_cap);
        return false;
    }
    ((*(*opts).lpVtbl).put_ExternalLocationUri).unwrap()(opts, ext_uri);
    ((*(*opts).lpVtbl).put_DeveloperMode).unwrap()(
        opts,
        u8::from(matches!(mode, RegistrationMode::Development)),
    );
    ((*(*opts).lpVtbl).put_ForceAppShutdown).unwrap()(opts, 1u8);
    ((*(*opts).lpVtbl).put_ForceTargetAppShutdown).unwrap()(opts, 1u8);
    ((*(*opts).lpVtbl).put_ForceUpdateFromAnyVersion).unwrap()(opts, 1u8);
    if matches!(mode, RegistrationMode::Unsigned) {
        ((*(*opts).lpVtbl).put_AllowUnsigned).unwrap()(opts, 1u8);
    }
    let mut op: *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress = ptr::null_mut::<__FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress>();
    hr =
        ((*(*pm9).lpVtbl).RegisterPackageByUriAsync).unwrap()(pm9, manifest_uri, opts, &raw mut op);
    ((*(*opts).lpVtbl).Release).unwrap()(opts);
    if hr < 0 || op.is_null() {
        if !out_ext_hr.is_null() {
            *out_ext_hr = hr;
        }
        format_hr_error(hr, err_out, err_cap);
        return false;
    }
    let ok: bool = await_deploy_op(api, op, out_ext_hr, err_out, err_cap);
    ((*(*op).lpVtbl).Release).unwrap()(op);
    ok
}

unsafe extern "C" fn appx_mta_worker(arg: *mut c_void) -> u32 {
    let task: *mut AppxTask = arg.cast::<AppxTask>();
    (*task).ok = false;
    (*task).unsupported_os = false;
    (*task).err[0] = 0i8;
    let mut api: WinrtApi = unsafe { core::mem::zeroed() };
    if !winrt_load(&raw mut api) {
        (*task).unsupported_os = true;
        snprintf!(
            &raw mut (*task).err as *mut i8,
            size_of::<[i8; 256]>(),
            cstr!("Windows Runtime (combase.dll) is unavailable.")
        );
        return 0u32;
    }
    let ro_hr: i32 = (api.RoInitialize).unwrap()(RO_INIT_MULTITHREADED);
    let did_ro_init: bool = ro_hr == 0 || ro_hr == 1;
    let mut pm_insp: *mut IInspectable = ptr::null_mut::<IInspectable>();
    let mut pm: *mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager =
        ptr::null_mut::<__x_ABI_CWindows_CManagement_CDeployment_CIPackageManager>();
    let mut pm2: *mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2 =
        ptr::null_mut::<__x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2>();
    let mut pm9: *mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9 =
        ptr::null_mut::<__x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9>();
    let mut uf: *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory =
        ptr::null_mut::<__x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory>();
    let mut manifest_uri: *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass =
        ptr::null_mut::<__x_ABI_CWindows_CFoundation_CIUriRuntimeClass>();
    let mut ext_uri: *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass =
        ptr::null_mut::<__x_ABI_CWindows_CFoundation_CIUriRuntimeClass>();
    let hs_pm: *mut HSTRING__ = winrt_hstr(
        &raw mut api,
        wide!("Windows.Management.Deployment.PackageManager"),
    );
    let mut hr: i32 = if !hs_pm.is_null() {
        (api.RoActivateInstance).unwrap()(hs_pm, &raw mut pm_insp)
    } else {
        -2147024882
    };
    if !hs_pm.is_null() {
        (api.WindowsDeleteString).unwrap()(hs_pm);
    }
    'cleanup: {
        if hr < 0 || pm_insp.is_null() {
            format_hr_error(hr, &raw mut (*task).err as *mut i8, size_of::<[i8; 256]>());
            break 'cleanup;
        }
        hr = ((*(*pm_insp).lpVtbl).QueryInterface).unwrap()(
            pm_insp,
            &raw mut KRAM_IID_IPackageManager,
            &raw mut pm as *mut *mut c_void,
        );
        if hr < 0 || pm.is_null() {
            format_hr_error(hr, &raw mut (*task).err as *mut i8, size_of::<[i8; 256]>());
            break 'cleanup;
        }
        hr = ((*(*pm_insp).lpVtbl).QueryInterface).unwrap()(
            pm_insp,
            &raw mut KRAM_IID_IPackageManager2,
            &raw mut pm2 as *mut *mut c_void,
        );
        if hr < 0 || pm2.is_null() {
            format_hr_error(hr, &raw mut (*task).err as *mut i8, size_of::<[i8; 256]>());
            break 'cleanup;
        }
        let mut pkgs: [KramPkgInfo; 16] = [unsafe { core::mem::zeroed() }; 16];
        let pkg_cnt: i32 =
            find_installed_kram_pkgs(&raw mut api, pm, &raw mut pkgs as *mut KramPkgInfo, 16);
        if !(*task).is_register {
            if pkg_cnt == 0 {
                (*task).ok = true;
                break 'cleanup;
            }
            stop_kram_shell_surrogates();
            let mut all_ok: bool = true;
            for i in 0..pkg_cnt {
                let mut rerr: [i8; 256] = [0; 256];
                if !winrt_remove_pkg(
                    &raw mut api,
                    pm2,
                    &raw mut (*(&raw mut pkgs as *mut KramPkgInfo).wrapping_offset(i as isize))
                        .full_name as *mut u16,
                    rerr.as_mut_ptr(),
                    size_of::<[i8; 256]>(),
                ) {
                    all_ok = false;
                    if (*task).err[0] == 0 {
                        snprintf!(
                            &raw mut (*task).err as *mut i8,
                            size_of::<[i8; 256]>(),
                            cstr!("%s"),
                            &raw mut rerr as *mut i8
                        );
                    }
                }
            }
            (*task).ok = all_ok;
            break 'cleanup;
        }
        // Register flow
        hr = ((*(*pm_insp).lpVtbl).QueryInterface).unwrap()(
            pm_insp,
            &raw mut KRAM_IID_IPackageManager9,
            &raw mut pm9 as *mut *mut c_void,
        );
        if hr < 0 || pm9.is_null() {
            (*task).unsupported_os = true;
            snprintf!(
                &raw mut (*task).err as *mut i8,
                size_of::<[i8; 256]>(),
                cstr!("Sparse AppX packages require Windows 10 2004+ / Windows 11.")
            );
            break 'cleanup;
        }
        let mut expected_inst: [u16; 520] = [0; 520];
        let _ = swprintf!(
            &raw mut expected_inst as *mut u16,
            (MAX_PATH * 2) as usize,
            wide!("%s\\shell_pkg"),
            &raw mut (*task).exe_dir as *mut u16
        );
        let mut manifest_ver: [u16; 64] = [0; 64];
        parse_manifest_version(
            &raw mut (*task).manifest as *mut u16,
            manifest_ver.as_mut_ptr(),
            64usize,
        );
        // Fast path: if the exact version & install paths are already registered and healthy,
        // only recycle any idle dllhost.exe surrogate so updated DLLs reload cleanly.
        if pkg_cnt == 1 && manifest_ver[0] != 0 && pkgs[0].status_ok {
            let mut ver_prefix: [u16; 128] = [0; 128];
            let _ = swprintf!(
                &raw mut ver_prefix as *mut u16,
                128usize,
                wide!("%s%s_"),
                wide!("KRAM.ShellExtension_"),
                &raw mut manifest_ver as *mut u16
            );
            let vplen: usize = wcslen(ver_prefix.as_mut_ptr());
            let mut pcom_key: [u16; 512] = [0; 512];
            let _ = swprintf!(
                &raw mut pcom_key as *mut u16,
                512usize,
                wide!("%s\\%s"),
                k_packaged_com_key,
                &raw mut pkgs[0].full_name as *mut u16
            );
            if _wcsnicmp(
                &raw mut pkgs[0].full_name as *mut u16,
                ver_prefix.as_mut_ptr(),
                vplen,
            ) == 0
                && path_eq_norm_w(
                    &raw mut pkgs[0].ext_path as *mut u16,
                    &raw mut (*task).exe_dir as *mut u16,
                )
                && (pkgs[0].inst_path[0] == 0
                    || path_eq_norm_w(
                        &raw mut pkgs[0].inst_path as *mut u16,
                        &raw mut expected_inst as *mut u16,
                    ))
                && reg_key_exists(
                    18446744071562067969usize as *mut HKEY__,
                    &raw mut pcom_key as *mut u16,
                )
            {
                stop_kram_shell_surrogates();
                (*task).ok = true;
                break 'cleanup;
            }
        }
        let hs_uri_cls: *mut HSTRING__ = winrt_hstr(&raw mut api, wide!("Windows.Foundation.Uri"));
        hr = if !hs_uri_cls.is_null() {
            (api.RoGetActivationFactory).unwrap()(
                hs_uri_cls,
                &raw mut KRAM_IID_IUriRuntimeClassFactory,
                &raw mut uf as *mut *mut c_void,
            )
        } else {
            -2147024882
        };
        if !hs_uri_cls.is_null() {
            (api.WindowsDeleteString).unwrap()(hs_uri_cls);
        }
        if hr < 0 || uf.is_null() {
            format_hr_error(hr, &raw mut (*task).err as *mut i8, size_of::<[i8; 256]>());
            break 'cleanup;
        }
        manifest_uri = winrt_make_file_uri(&raw mut api, uf, &raw mut (*task).manifest as *mut u16);
        ext_uri = winrt_make_file_uri(&raw mut api, uf, &raw mut (*task).exe_dir as *mut u16);
        if manifest_uri.is_null() || ext_uri.is_null() {
            snprintf!(
                &raw mut (*task).err as *mut i8,
                size_of::<[i8; 256]>(),
                cstr!("Failed to construct file URI for shell package.")
            );
            break 'cleanup;
        }
        // Always stop any active KRAM.ShellExtension dllhost.exe BEFORE AppX deployment
        // so Windows PLM never stalls 30s waiting on Quiesce.
        stop_kram_shell_surrogates();
        let mut kept_existing: bool = false;
        'cycle2: for i in 0..pkg_cnt {
            let same_loc: bool = pkg_cnt == 1
                && path_eq_norm_w(
                    &raw mut (*(&raw mut pkgs as *mut KramPkgInfo).wrapping_offset(i as isize))
                        .ext_path as *mut u16,
                    &raw mut (*task).exe_dir as *mut u16,
                )
                && ((*(&raw mut pkgs as *mut KramPkgInfo).wrapping_offset(i as isize)).inst_path
                    [0]
                    == 0
                    || path_eq_norm_w(
                        &raw mut (*(&raw mut pkgs as *mut KramPkgInfo).wrapping_offset(i as isize))
                            .inst_path as *mut u16,
                        &raw mut expected_inst as *mut u16,
                    ));
            if same_loc {
                kept_existing = true;
                continue 'cycle2;
            }
            let mut rerr: [i8; 256] = [0; 256];
            if !winrt_remove_pkg(
                &raw mut api,
                pm2,
                &raw mut (*(&raw mut pkgs as *mut KramPkgInfo).wrapping_offset(i as isize))
                    .full_name as *mut u16,
                rerr.as_mut_ptr(),
                size_of::<[i8; 256]>(),
            ) {
                snprintf!(
                    &raw mut (*task).err as *mut i8,
                    size_of::<[i8; 256]>(),
                    cstr!("%s"),
                    &raw mut rerr as *mut i8
                );
                break 'cleanup;
            }
        }
        let mut ext_hr: i32 = 0;
        if winrt_register_pkg(
            &raw mut api,
            pm9,
            manifest_uri,
            ext_uri,
            RegistrationMode::Development,
            &raw mut ext_hr,
            &mut (*task).err,
        ) {
            (*task).ok = true;
            break 'cleanup;
        }
        // If an in-place update collided with an existing package (e.g. 0x80073D0B),
        // remove existing entries cleanly and retry once.
        if kept_existing {
            stop_kram_shell_surrogates();
            let cur_cnt: i32 =
                find_installed_kram_pkgs(&raw mut api, pm, &raw mut pkgs as *mut KramPkgInfo, 16);
            let mut rm_ok: bool = true;
            'cycle3: for i in 0..cur_cnt {
                let mut rerr: [i8; 256] = [0; 256];
                if !winrt_remove_pkg(
                    &raw mut api,
                    pm2,
                    &raw mut (*(&raw mut pkgs as *mut KramPkgInfo).wrapping_offset(i as isize))
                        .full_name as *mut u16,
                    rerr.as_mut_ptr(),
                    size_of::<[i8; 256]>(),
                ) {
                    rm_ok = false;
                    snprintf!(
                        &raw mut (*task).err as *mut i8,
                        size_of::<[i8; 256]>(),
                        cstr!("%s"),
                        &raw mut rerr as *mut i8
                    );
                    break 'cycle3;
                }
            }
            if rm_ok
                && winrt_register_pkg(
                    &raw mut api,
                    pm9,
                    manifest_uri,
                    ext_uri,
                    RegistrationMode::Development,
                    &raw mut ext_hr,
                    &mut (*task).err,
                )
            {
                (*task).ok = true;
                break 'cleanup;
            }
        }
        // If DeveloperMode registration was blocked (ERROR_INSTALL_OPEN_PACKAGE_FAILED / 0x80073CFF),
        // try once with AllowUnsigned=true before returning a clear message.
        if ext_hr as u32 == 2147958015u32 {
            let mut retry_err: [i8; 256] = [0; 256];
            if winrt_register_pkg(
                &raw mut api,
                pm9,
                manifest_uri,
                ext_uri,
                RegistrationMode::Unsigned,
                &raw mut ext_hr,
                &mut retry_err,
            ) {
                (*task).ok = true;
                (*task).err[0] = 0i8;
                break 'cleanup;
            }
            snprintf!(&raw mut (*task).err as *mut i8, size_of::<[i8; 256]>(), cstr!("Enable Developer Mode in Windows Settings to register the Win11 top-level menu."));
        }
    }
    if !ext_uri.is_null() {
        ((*(*ext_uri).lpVtbl).Release).unwrap()(ext_uri);
    }
    if !manifest_uri.is_null() {
        ((*(*manifest_uri).lpVtbl).Release).unwrap()(manifest_uri);
    }
    if !uf.is_null() {
        ((*(*uf).lpVtbl).Release).unwrap()(uf);
    }
    if !pm9.is_null() {
        ((*(*pm9).lpVtbl).Release).unwrap()(pm9);
    }
    if !pm2.is_null() {
        ((*(*pm2).lpVtbl).Release).unwrap()(pm2);
    }
    if !pm.is_null() {
        ((*(*pm).lpVtbl).Release).unwrap()(pm);
    }
    if !pm_insp.is_null() {
        ((*(*pm_insp).lpVtbl).Release).unwrap()(pm_insp);
    }
    if did_ro_init {
        (api.RoUninitialize).unwrap()();
    }
    winrt_unload(&raw mut api);
    0u32
}

unsafe fn run_appx_task(task: *mut AppxTask) -> bool {
    // Run inside a dedicated MTA thread so callers on the Win32 STA UI thread
    // never collide with apartment state or block WinRT completion dispatch.
    let ht: *mut c_void = CreateThread(
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        0usize,
        Some(appx_mta_worker),
        task.cast::<c_void>(),
        0u32,
        ptr::null_mut::<u32>(),
    );
    if ht.is_null() {
        appx_mta_worker(task.cast::<c_void>());
        return (*task).ok;
    }
    WaitForSingleObject(ht, u32::MAX);
    CloseHandle(ht);
    (*task).ok
}

// Classic HKCU Cascading Menus & .kram / .krm File Associations
unsafe fn fmt_icon_ref(exe_path: *mut u16, idx: i32, out: *mut u16, cap: usize) {
    let _ = swprintf!(out, cap, wide!("\"%s\",%d"), exe_path, idx);
}

unsafe fn register_pack_menu(root_key: *mut u16, exe_path: *mut u16) -> bool {
    let mut ic: [u16; 536] = [0; 536];
    fmt_icon_ref(
        exe_path,
        KRAM_ICO_APP,
        ic.as_mut_ptr(),
        (MAX_PATH * 2 + 16) as usize,
    );
    if !reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        root_key,
        wide!("MUIVerb"),
        wide!("KRAM"),
    ) {
        return false;
    }
    if !reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        root_key,
        wide!("Icon"),
        ic.as_mut_ptr(),
    ) {
        return false;
    }
    if !reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        root_key,
        wide!("SubCommands"),
        wide!(""),
    ) {
        return false;
    }
    let mut cmd: [u16; 1024] = [0; 1024];
    let _ = swprintf!(
        &raw mut cmd as *mut u16,
        1024usize,
        wide!("\"%s\" --pack-dialog \"%%1\""),
        exe_path
    );
    fmt_icon_ref(
        exe_path,
        KRAM_ICO_ADD,
        ic.as_mut_ptr(),
        (MAX_PATH * 2 + 16) as usize,
    );
    if !reg_add_subcmd(
        root_key,
        wide!("01_add"),
        wide!("Add to archive..."),
        ic.as_mut_ptr(),
        cmd.as_mut_ptr(),
    ) {
        return false;
    }
    let mut lbl: [u16; 64] = [0; 64];
    let _ = swprintf!(
        &raw mut cmd as *mut u16,
        1024usize,
        wide!("\"%s\" --quick-pack kram \"%%1\""),
        exe_path
    );
    let _ = swprintf!(
        &raw mut lbl as *mut u16,
        64usize,
        wide!("Add to %s (KRAM)"),
        gui_kram_ext_w()
    );
    fmt_icon_ref(
        exe_path,
        KRAM_ICO_KRM,
        ic.as_mut_ptr(),
        (MAX_PATH * 2 + 16) as usize,
    );
    if !reg_add_subcmd(
        root_key,
        wide!("02_krm"),
        lbl.as_mut_ptr(),
        ic.as_mut_ptr(),
        cmd.as_mut_ptr(),
    ) {
        return false;
    }
    let _ = swprintf!(
        &raw mut cmd as *mut u16,
        1024usize,
        wide!("\"%s\" --quick-pack zip \"%%1\""),
        exe_path
    );
    fmt_icon_ref(
        exe_path,
        KRAM_ICO_ZIP,
        ic.as_mut_ptr(),
        (MAX_PATH * 2 + 16) as usize,
    );
    if !reg_add_subcmd(
        root_key,
        wide!("03_zip"),
        wide!("Add to .zip (ZIP)"),
        ic.as_mut_ptr(),
        cmd.as_mut_ptr(),
    ) {
        return false;
    }
    let _ = swprintf!(
        &raw mut cmd as *mut u16,
        1024usize,
        wide!("\"%s\" --quick-pack rar \"%%1\""),
        exe_path
    );
    fmt_icon_ref(
        exe_path,
        KRAM_ICO_RAR,
        ic.as_mut_ptr(),
        (MAX_PATH * 2 + 16) as usize,
    );
    if !reg_add_subcmd(
        root_key,
        wide!("04_rar"),
        wide!("Add to .rar (RAR5)"),
        ic.as_mut_ptr(),
        cmd.as_mut_ptr(),
    ) {
        return false;
    }
    let _ = swprintf!(
        &raw mut cmd as *mut u16,
        1024usize,
        wide!("\"%s\" --quick-pack arj \"%%1\""),
        exe_path
    );
    fmt_icon_ref(
        exe_path,
        KRAM_ICO_ARJ,
        ic.as_mut_ptr(),
        (MAX_PATH * 2 + 16) as usize,
    );
    if !reg_add_subcmd(
        root_key,
        wide!("05_arj"),
        wide!("Add to .arj (ARJ)"),
        ic.as_mut_ptr(),
        cmd.as_mut_ptr(),
    ) {
        return false;
    }
    let _ = swprintf!(
        cmd.as_mut_ptr(),
        cmd.len(),
        wide!("\"%s\" --quick-pack iso \"%%1\""),
        exe_path
    );
    fmt_icon_ref(exe_path, KRAM_ICO_ADD, ic.as_mut_ptr(), ic.len());
    reg_add_subcmd(
        root_key,
        wide!("06_iso"),
        wide!("Create ISO disc image"),
        ic.as_mut_ptr(),
        cmd.as_mut_ptr(),
    )
}

unsafe fn register_archive_menus(exe: *mut u16) -> bool {
    ASSOCIATIONS
        .into_iter()
        .all(|d| register_archive_menu(d.ext, exe, d.mode != Association::Native))
}

unsafe fn register_archive_menu(ext: *mut u16, exe_path: *mut u16, can_convert: bool) -> bool {
    let mut root_key: [u16; 512] = [0; 512];
    let mut ic: [u16; 536] = [0; 536];
    let _ = swprintf!(
        &raw mut root_key as *mut u16,
        512usize,
        wide!("Software\\Classes\\SystemFileAssociations\\%s\\shell\\KRAM_Extract"),
        ext
    );
    fmt_icon_ref(
        exe_path,
        KRAM_ICO_APP,
        ic.as_mut_ptr(),
        (MAX_PATH * 2 + 16) as usize,
    );
    if !reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        root_key.as_mut_ptr(),
        wide!("MUIVerb"),
        wide!("KRAM Archive"),
    ) {
        return false;
    }
    if !reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        root_key.as_mut_ptr(),
        wide!("Icon"),
        ic.as_mut_ptr(),
    ) {
        return false;
    }
    if !reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        root_key.as_mut_ptr(),
        wide!("SubCommands"),
        wide!(""),
    ) {
        return false;
    }
    let mut cmd: [u16; 1024] = [0; 1024];
    let _ = swprintf!(
        &raw mut cmd as *mut u16,
        1024usize,
        wide!("\"%s\" \"%%1\""),
        exe_path
    );
    if !reg_add_subcmd(
        root_key.as_mut_ptr(),
        wide!("01_open"),
        wide!("Open with KRAM"),
        ic.as_mut_ptr(),
        cmd.as_mut_ptr(),
    ) {
        return false;
    }
    fmt_icon_ref(
        exe_path,
        KRAM_ICO_EXTRACT,
        ic.as_mut_ptr(),
        (MAX_PATH * 2 + 16) as usize,
    );
    let _ = swprintf!(
        &raw mut cmd as *mut u16,
        1024usize,
        wide!("\"%s\" --extract-dialog \"%%1\""),
        exe_path
    );
    if !reg_add_subcmd(
        root_key.as_mut_ptr(),
        wide!("02_extract_to"),
        wide!("Extract files..."),
        ic.as_mut_ptr(),
        cmd.as_mut_ptr(),
    ) {
        return false;
    }
    let _ = swprintf!(
        &raw mut cmd as *mut u16,
        1024usize,
        wide!("\"%s\" --extract-here \"%%1\""),
        exe_path
    );
    if !reg_add_subcmd(
        root_key.as_mut_ptr(),
        wide!("03_extract_here"),
        wide!("Extract Here"),
        ic.as_mut_ptr(),
        cmd.as_mut_ptr(),
    ) {
        return false;
    }
    let _ = swprintf!(
        &raw mut cmd as *mut u16,
        1024usize,
        wide!("\"%s\" --extract-folder \"%%1\""),
        exe_path
    );
    if !reg_add_subcmd(
        root_key.as_mut_ptr(),
        wide!("04_extract_sub"),
        wide!("Extract to subfolder\\"),
        ic.as_mut_ptr(),
        cmd.as_mut_ptr(),
    ) {
        return false;
    }
    fmt_icon_ref(
        exe_path,
        KRAM_ICO_TEST,
        ic.as_mut_ptr(),
        (MAX_PATH * 2 + 16) as usize,
    );
    let _ = swprintf!(
        &raw mut cmd as *mut u16,
        1024usize,
        wide!("\"%s\" --verify \"%%1\""),
        exe_path
    );
    if !reg_add_subcmd(
        root_key.as_mut_ptr(),
        wide!("05_test"),
        wide!("Test archive"),
        ic.as_mut_ptr(),
        cmd.as_mut_ptr(),
    ) {
        return false;
    }
    if can_convert {
        let mut lbl: [u16; 64] = [0; 64];
        let _ = swprintf!(
            &raw mut lbl as *mut u16,
            64usize,
            wide!("Shrink to %s (KRAM Max)"),
            gui_kram_ext_w()
        );
        fmt_icon_ref(
            exe_path,
            KRAM_ICO_CONVERT,
            ic.as_mut_ptr(),
            (MAX_PATH * 2 + 16) as usize,
        );
        let _ = swprintf!(
            &raw mut cmd as *mut u16,
            1024usize,
            wide!("\"%s\" --convert-krm \"%%1\""),
            exe_path
        );
        if !reg_add_subcmd(
            root_key.as_mut_ptr(),
            wide!("06_convert"),
            lbl.as_mut_ptr(),
            ic.as_mut_ptr(),
            cmd.as_mut_ptr(),
        ) {
            return false;
        }
    }
    true
}
const ASSOCIATIONS: [KramAssocDef; 6] = [
    KramAssocDef {
        ext: wide!(".kram"),
        progid: wide!("KRAM.Archive"),
        desc: wide!("KRAM Compressed Archive"),
        icon_idx: KRAM_ICO_KRM,
        mode: Association::Native,
    },
    KramAssocDef {
        ext: wide!(".krm"),
        progid: wide!("KRAM.Archive"),
        desc: wide!("KRAM Compressed Archive"),
        icon_idx: KRAM_ICO_KRM,
        mode: Association::Native,
    },
    KramAssocDef {
        ext: wide!(".zip"),
        progid: wide!("KRAM.ZIP"),
        desc: wide!("ZIP Archive"),
        icon_idx: KRAM_ICO_ZIP,
        mode: Association::Shared,
    },
    KramAssocDef {
        ext: wide!(".rar"),
        progid: wide!("KRAM.RAR"),
        desc: wide!("RAR Archive"),
        icon_idx: KRAM_ICO_RAR,
        mode: Association::Shared,
    },
    KramAssocDef {
        ext: wide!(".arj"),
        progid: wide!("KRAM.ARJ"),
        desc: wide!("ARJ Archive"),
        icon_idx: KRAM_ICO_ARJ,
        mode: Association::Shared,
    },
    KramAssocDef {
        ext: wide!(".iso"),
        progid: wide!("KRAM.ISO"),
        desc: wide!("ISO Disc Image"),
        icon_idx: KRAM_ICO_APP,
        mode: Association::OpenWithOnly,
    },
];

unsafe fn class_key(name: *mut u16) -> [u16; 256] {
    let mut path = [0; 256];
    let _ = swprintf!(
        path.as_mut_ptr(),
        path.len(),
        wide!("Software\\Classes\\%s"),
        name
    );
    path
}

unsafe fn open_with_progids(extension_key: *mut u16) -> [u16; 256] {
    let mut path = [0; 256];
    let _ = swprintf!(
        path.as_mut_ptr(),
        path.len(),
        wide!("%s\\OpenWithProgids"),
        extension_key
    );
    path
}

unsafe fn register_all_file_associations(root: *mut HKEY__, exe_path: *mut u16) -> bool {
    let mut open_cmd = [0u16; 1024];
    let mut app_icon = [0u16; 536];
    let mut icon_ref = [0u16; 536];
    let _ = swprintf!(
        open_cmd.as_mut_ptr(),
        open_cmd.len(),
        wide!("\"%s\" \"%%1\""),
        exe_path
    );
    fmt_icon_ref(
        exe_path,
        KRAM_ICO_APP,
        app_icon.as_mut_ptr(),
        app_icon.len(),
    );
    let default = ptr::null_mut();
    for d in ASSOCIATIONS {
        let mut pk = class_key(d.progid);
        let mut pk_ico = [0u16; 256];
        let mut pk_open = [0u16; 256];
        let mut pk_cmd = [0u16; 256];
        let mut ek = class_key(d.ext);
        let mut ek_owp = open_with_progids(ek.as_mut_ptr());
        let _ = swprintf!(
            pk_ico.as_mut_ptr(),
            pk_ico.len(),
            wide!("%s\\DefaultIcon"),
            pk.as_mut_ptr()
        );
        let _ = swprintf!(
            pk_open.as_mut_ptr(),
            pk_open.len(),
            wide!("%s\\shell\\open"),
            pk.as_mut_ptr()
        );
        let _ = swprintf!(
            pk_cmd.as_mut_ptr(),
            pk_cmd.len(),
            wide!("%s\\command"),
            pk_open.as_mut_ptr()
        );
        fmt_icon_ref(exe_path, d.icon_idx, icon_ref.as_mut_ptr(), icon_ref.len());
        if !reg_set_str(root, pk.as_mut_ptr(), default, d.desc)
            || !reg_set_str(root, pk_ico.as_mut_ptr(), default, icon_ref.as_mut_ptr())
            || !reg_set_str(
                root,
                pk_open.as_mut_ptr(),
                wide!("FriendlyAppName"),
                wide!("KRAM Archiver"),
            )
            || !reg_set_str(root, pk_cmd.as_mut_ptr(), default, open_cmd.as_mut_ptr())
            || !reg_set_none(root, ek_owp.as_mut_ptr(), d.progid)
        {
            return false;
        }
        // Offer KRAM for ISO images without changing the Windows Mount handler
        // or the user's preferred application, even on a fresh installation.
        if d.mode != Association::OpenWithOnly
            && !reg_set_str(root, ek.as_mut_ptr(), default, d.progid)
        {
            return false;
        }
    }

    // Explorer uses the running client's executable name for Open with.
    if !reg_set_str(
        root,
        open_with_key!(""),
        wide!("FriendlyAppName"),
        wide!("KRAM Archiver"),
    ) || !reg_set_str(
        root,
        open_with_key!("\\DefaultIcon"),
        default,
        app_icon.as_mut_ptr(),
    ) || !reg_set_str(
        root,
        open_with_key!("\\shell\\open\\command"),
        default,
        open_cmd.as_mut_ptr(),
    ) {
        return false;
    }
    let capabilities = wide!("Software\\KRAM\\Capabilities");
    if !reg_set_str(
        root,
        capabilities,
        wide!("ApplicationName"),
        wide!("KRAM Archiver"),
    ) || !reg_set_str(
        root,
        capabilities,
        wide!("ApplicationDescription"),
        wide!("Multi-format archiver and ISO disc image tool"),
    ) || !reg_set_str(
        root,
        capabilities,
        wide!("ApplicationIcon"),
        app_icon.as_mut_ptr(),
    ) {
        return false;
    }
    for d in ASSOCIATIONS {
        if !reg_set_str(root, open_with_key!("\\SupportedTypes"), d.ext, wide!(""))
            || !reg_set_str(
                root,
                wide!("Software\\KRAM\\Capabilities\\FileAssociations"),
                d.ext,
                d.progid,
            )
        {
            return false;
        }
    }
    reg_set_str(
        root,
        wide!("Software\\RegisteredApplications"),
        wide!("KRAM Archiver"),
        capabilities,
    )
}

unsafe fn unregister_all_file_associations(root: *mut HKEY__) -> bool {
    let mut ok = true;
    for d in ASSOCIATIONS {
        let mut ek = class_key(d.ext);
        let mut ek_owp = open_with_progids(ek.as_mut_ptr());
        ok &= reg_delete_value_ok(root, ek_owp.as_mut_ptr(), d.progid);
        if d.mode != Association::OpenWithOnly
            && reg_default_equals(root, ek.as_mut_ptr(), d.progid)
        {
            if d.mode == Association::Native {
                ok &= reg_delete_tree_ok(root, ek.as_mut_ptr());
            } else {
                ok &= reg_delete_value_ok(root, ek.as_mut_ptr(), ptr::null_mut());
            }
        }
        reg_delete_empty_key(root, ek_owp.as_mut_ptr());
        reg_delete_empty_key(root, ek.as_mut_ptr());
        ok &= reg_delete_tree_ok(root, class_key(d.progid).as_mut_ptr());
    }
    ok &= reg_delete_tree_ok(root, open_with_key!(""));
    ok &= reg_delete_tree_ok(root, wide!("Software\\KRAM\\Capabilities"));
    ok &= reg_delete_value_ok(
        root,
        wide!("Software\\RegisteredApplications"),
        wide!("KRAM Archiver"),
    );
    ok
}

/// The ordinary form of a path that starts with `\\?\`: `C:\x` or `\\server\share\x`.
pub(crate) fn plain_path(path: &mut [u16]) -> &mut [u16] {
    const SEP: u16 = b'\\' as u16;
    if path.len() < 8 || path[..4] != [SEP, SEP, b'?' as u16, SEP] {
        return path;
    }
    if path[5] == b':' as u16 {
        return &mut path[4..];
    }
    if path[4..8] == [b'U' as u16, b'N' as u16, b'C' as u16, SEP] {
        path[6] = SEP;
        return &mut path[6..];
    }
    path
}

#[cfg(test)]
#[test]
fn complete_paths_get_their_ordinary_form() {
    for (path, plain) in [
        ("\\\\?\\C:\\new folder\\x", "C:\\new folder\\x"),
        ("\\\\?\\UNC\\server\\share\\x", "\\\\server\\share\\x"),
        ("\\\\?\\Volume{1}\\x", "\\\\?\\Volume{1}\\x"),
        ("\\\\server\\share\\x", "\\\\server\\share\\x"),
        ("C:\\x", "C:\\x"),
        ("\\\\?\\", "\\\\?\\"),
        ("", ""),
    ] {
        let mut wide: std::vec::Vec<u16> = path.encode_utf16().collect();
        assert_eq!(
            std::string::String::from_utf16_lossy(plain_path(&mut wide)),
            plain
        );
    }
}

#[cfg(test)]
#[test]
fn iso_open_with_preserves_defaults_and_other_handlers() {
    // Run the complete registration under a disposable subkey, never the
    // real file associations of the account running the tests.
    struct Sandbox(*mut HKEY__, std::vec::Vec<u16>);
    impl Drop for Sandbox {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.0);
                reg_delete_tree_ok(HKCU, self.1.as_mut_ptr());
            }
        }
    }
    let mut name: std::vec::Vec<u16> = format!("Software\\KRAM_AssocTest_{}\0", std::process::id())
        .encode_utf16()
        .collect();
    let mut root = ptr::null_mut();
    let mut created = 0;
    unsafe {
        assert_eq!(
            RegCreateKeyExW(
                HKCU,
                name.as_mut_ptr(),
                0,
                ptr::null_mut(),
                0,
                0xf003f,
                ptr::null_mut(),
                &mut root,
                &mut created
            ),
            0
        );
        assert_eq!(created, 1);
        let _sandbox = Sandbox(root, name);
        let iso = wide!("Software\\Classes\\.iso");
        let others = wide!("Software\\Classes\\.iso\\OpenWithProgids");
        let progid = wide!("Software\\Classes\\KRAM.ISO");
        let command = wide!("Software\\Classes\\KRAM.ISO\\shell\\open\\command");
        let exe = wide!("C:\\Test Folder\\KRAM\\kram.exe");
        let expected = wide!("\"C:\\Test Folder\\KRAM\\kram.exe\" \"%1\"");
        let get = |key, value| {
            let mut buf = [0u16; 512];
            reg_get_str(root, key, value, buf.as_mut_ptr(), buf.len()).then(|| {
                let n = wcslen(buf.as_mut_ptr());
                std::string::String::from_utf16_lossy(&buf[..n])
            })
        };
        for existing in [false, true] {
            if existing {
                assert!(reg_set_str(root, iso, ptr::null_mut(), wide!("Other.ISO")));
                assert!(reg_set_str(root, others, wide!("Other.ISO"), wide!("")));
            }
            for _ in 0..2 {
                assert!(register_all_file_associations(root, exe));
                assert_eq!(
                    get(iso, ptr::null_mut()).as_deref(),
                    existing.then_some("Other.ISO")
                );
                assert!(reg_default_equals(root, command, expected));
                assert!(reg_default_equals(
                    root,
                    open_with_key!("\\shell\\open\\command"),
                    expected
                ));
                assert_eq!(
                    get(open_with_key!("\\SupportedTypes"), wide!(".iso")).as_deref(),
                    Some("")
                );
                assert_eq!(
                    get(
                        wide!("Software\\KRAM\\Capabilities\\FileAssociations"),
                        wide!(".iso")
                    )
                    .as_deref(),
                    Some("KRAM.ISO")
                );
                assert!(reg_default_equals(
                    root,
                    wide!("Software\\Classes\\.krm"),
                    wide!("KRAM.Archive")
                ));
                assert!(reg_default_equals(
                    root,
                    wide!("Software\\Classes\\.zip"),
                    wide!("KRAM.ZIP")
                ));
                let mut handlers = ptr::null_mut();
                assert_eq!(RegOpenKeyExW(root, others, 0, 1, &mut handlers), 0);
                let (mut kind, mut bytes) = (u32::MAX, u32::MAX);
                let rc = RegQueryValueExW(
                    handlers,
                    wide!("KRAM.ISO"),
                    ptr::null_mut(),
                    &mut kind,
                    ptr::null_mut(),
                    &mut bytes,
                );
                RegCloseKey(handlers);
                assert_eq!((rc, kind, bytes), (0, 0, 0));
            }
            assert!(unregister_all_file_associations(root));
            assert!(!reg_key_exists(root, progid));
            assert!(!reg_key_exists(root, open_with_key!("")));
            assert!(!reg_key_exists(root, wide!("Software\\KRAM\\Capabilities")));
            assert_eq!(reg_key_exists(root, iso), existing);
            assert_eq!(
                get(iso, ptr::null_mut()).as_deref(),
                existing.then_some("Other.ISO")
            );
            assert_eq!(
                get(others, wide!("Other.ISO")).as_deref(),
                existing.then_some("")
            );
        }
    }
}

#[cfg(test)]
#[test]
fn empty_archive_menu_parents_are_pruned_safely() {
    let hkcu = 18446744071562067969usize as *mut HKEY__;
    let root = format!(
        "Software\\KRAM_UnitTest_{}",
        std::process::id()
    );
    let to_wide = |s: &str| -> std::vec::Vec<u16> {
        s.encode_utf16().chain(core::iter::once(0u16)).collect()
    };
    let mut root_w = to_wide(&root);
    let mut classes_w = to_wide(&format!("{root}\\Classes"));
    let mut kram_extract_w = to_wide(&format!(
        "{root}\\Classes\\SystemFileAssociations\\.kram\\shell\\KRAM_Extract"
    ));
    let mut kram_sfa_w = to_wide(&format!(
        "{root}\\Classes\\SystemFileAssociations\\.kram"
    ));
    let mut krm_extract_w = to_wide(&format!(
        "{root}\\Classes\\SystemFileAssociations\\.krm\\shell\\KRAM_Extract"
    ));
    let mut krm_sfa_w = to_wide(&format!(
        "{root}\\Classes\\SystemFileAssociations\\.krm"
    ));
    let mut sfa_w = to_wide(&format!("{root}\\Classes\\SystemFileAssociations"));
    let mut zip_other_w = to_wide(&format!(
        "{root}\\Classes\\SystemFileAssociations\\.zip\\shell\\OtherApp"
    ));
    let mut zip_sfa_w = to_wide(&format!(
        "{root}\\Classes\\SystemFileAssociations\\.zip"
    ));
    let mut valued_w = to_wide(&format!("{root}\\ValuedKey"));

    unsafe {
        let _ = reg_delete_tree_ok(hkcu, root_w.as_mut_ptr());

        // Case 1: only KRAM_Extract existed under .kram and .krm -> empty parents and SFA are removed.
        assert!(reg_set_str(
            hkcu,
            kram_extract_w.as_mut_ptr(),
            wide!("MUIVerb"),
            wide!("KRAM Archive")
        ));
        assert!(reg_set_str(
            hkcu,
            krm_extract_w.as_mut_ptr(),
            wide!("MUIVerb"),
            wide!("KRAM Archive")
        ));
        assert!(reg_delete_tree_ok(hkcu, kram_extract_w.as_mut_ptr()));
        assert!(reg_delete_tree_ok(hkcu, krm_extract_w.as_mut_ptr()));
        assert!(reg_key_exists(hkcu, kram_sfa_w.as_mut_ptr()));
        prune_empty_archive_menu_parents(hkcu, classes_w.as_mut_ptr());
        assert!(!reg_key_exists(hkcu, kram_sfa_w.as_mut_ptr()));
        assert!(!reg_key_exists(hkcu, krm_sfa_w.as_mut_ptr()));
        assert!(!reg_key_exists(hkcu, sfa_w.as_mut_ptr()));

        // Case 2: another app has a sibling key under .zip -> .kram is removed, .zip and SFA stay.
        assert!(reg_set_str(
            hkcu,
            kram_extract_w.as_mut_ptr(),
            wide!("MUIVerb"),
            wide!("KRAM Archive")
        ));
        assert!(reg_set_str(
            hkcu,
            zip_other_w.as_mut_ptr(),
            wide!("MUIVerb"),
            wide!("Other")
        ));
        assert!(reg_delete_tree_ok(hkcu, kram_extract_w.as_mut_ptr()));
        prune_empty_archive_menu_parents(hkcu, classes_w.as_mut_ptr());
        assert!(!reg_key_exists(hkcu, kram_sfa_w.as_mut_ptr()));
        assert!(reg_key_exists(hkcu, zip_sfa_w.as_mut_ptr()));
        assert!(reg_key_exists(hkcu, zip_other_w.as_mut_ptr()));
        assert!(reg_key_exists(hkcu, sfa_w.as_mut_ptr()));

        // Case 3: a key that still has a value is never deleted by reg_delete_empty_key.
        assert!(reg_set_str(
            hkcu,
            valued_w.as_mut_ptr(),
            ptr::null_mut::<u16>(),
            wide!("KeepMe")
        ));
        reg_delete_empty_key(hkcu, valued_w.as_mut_ptr());
        assert!(reg_key_exists(hkcu, valued_w.as_mut_ptr()));
        assert!(reg_delete_value_ok(
            hkcu,
            valued_w.as_mut_ptr(),
            ptr::null_mut::<u16>()
        ));
        reg_delete_empty_key(hkcu, valued_w.as_mut_ptr());
        assert!(!reg_key_exists(hkcu, valued_w.as_mut_ptr()));

        assert!(reg_delete_tree_ok(hkcu, root_w.as_mut_ptr()));
    }
}

/// Opens exactly this file or folder. By its name alone Windows prefers a program
/// beside it: `out.exe` for the folder `out`, `README.exe` for the file `README`.
pub(crate) unsafe fn gui_shell_open(owner: *mut HWND__, path: *mut i8) {
    let mut name = [0u16; 4096];
    let mut full = [0u16; 4096];
    let cap = full.len() as u32;
    gui_a2w(path, name.as_mut_ptr(), cap as i32);
    let n = GetFullPathNameW(name.as_mut_ptr(), cap, full.as_mut_ptr(), ptr::null_mut());
    if n == 0 || n >= cap {
        return;
    }
    let item = ILCreateFromPathW(plain_path(&mut full).as_mut_ptr());
    if item.is_null() {
        return;
    }
    let mut open: _SHELLEXECUTEINFOW = core::mem::zeroed();
    open.cbSize = size_of::<_SHELLEXECUTEINFOW>() as u32;
    open.fMask = 0x4 | 0x100 | 0x400; // use lpIDList, finish before returning, no error box
    open.hwnd = owner;
    open.lpVerb = wide!("open");
    open.nShow = 1;
    open.lpIDList = item;
    ShellExecuteExW(&raw mut open);
    ILFree(item);
}

/// Shows this file in its folder, with the Explorer that belongs to Windows.
pub(crate) unsafe fn gui_shell_show_in_folder(path: *mut i8) {
    let mut windows = [0i8; 260];
    let mut explorer = [0i8; 280];
    let mut select = [0i8; 4112];
    let n = GetSystemWindowsDirectoryA(windows.as_mut_ptr(), windows.len() as u32);
    if n == 0 || n >= windows.len() as u32 {
        return;
    }
    snprintf!(
        explorer.as_mut_ptr(),
        explorer.len(),
        cstr!("%s\\explorer.exe"),
        windows.as_mut_ptr()
    );
    snprintf!(
        select.as_mut_ptr(),
        select.len(),
        cstr!("/select,\"%s\""),
        path
    );
    ShellExecuteA(
        ptr::null_mut(),
        cstr!("open"),
        explorer.as_mut_ptr(),
        select.as_mut_ptr(),
        ptr::null_mut(),
        1,
    );
}

pub(crate) unsafe fn gui_shell_open_default_apps(owner: *mut HWND__) -> bool {
    let mut exe_path: [u16; 520] = [0; 520];
    if GetModuleFileNameW(
        ptr::null_mut::<HINSTANCE__>(),
        exe_path.as_mut_ptr(),
        (MAX_PATH * 2) as u32,
    ) > 0u32
    {
        register_all_file_associations(HKCU, exe_path.as_mut_ptr());
        SHChangeNotify(
            134217728,
            0u32,
            ptr::null_mut::<c_void>(),
            ptr::null_mut::<c_void>(),
        );
    }
    let uri: *mut u16 = if is_windows_11_or_later() {
        wide!("ms-settings:defaultapps?registeredAppUser=KRAM%20Archiver")
    } else {
        wide!("ms-settings:defaultapps")
    };
    let mut hi: *mut HINSTANCE__ = ShellExecuteW(
        owner,
        wide!("open"),
        uri,
        ptr::null_mut::<u16>(),
        ptr::null_mut::<u16>(),
        1,
    );
    if (hi as isize) <= 32isize {
        hi = ShellExecuteW(
            owner,
            wide!("open"),
            wide!("ms-settings:defaultapps"),
            ptr::null_mut::<u16>(),
            ptr::null_mut::<u16>(),
            1,
        );
    }
    hi as isize > 32isize
}
static mut k_dragdrop_clsid: *mut u16 = wide!("{7E4A91B2-5C3D-4F8E-9A12-3B6D8E0F4C22}");
static mut k_dragdrop_clsid_key: *mut u16 =
    wide!("Software\\Classes\\CLSID\\{7E4A91B2-5C3D-4F8E-9A12-3B6D8E0F4C22}");
static mut k_dragdrop_handler_key: *mut u16 =
    wide!("Software\\Classes\\Folder\\shellex\\DragDropHandlers\\KRAM");
static mut k_approved_ext_key: *mut u16 =
    wide!("Software\\Microsoft\\Windows\\CurrentVersion\\Shell Extensions\\Approved");

unsafe fn register_dragdrop_handler(dll_path: *mut u16) -> bool {
    if dll_path.is_null() || GetFileAttributesW(dll_path) == u32::MAX {
        return true;
    }
    let mut inproc_key: [u16; 256] = [0; 256];
    let _ = swprintf!(
        &raw mut inproc_key as *mut u16,
        256usize,
        wide!("%s\\InProcServer32"),
        k_dragdrop_clsid_key
    );
    if !reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        k_dragdrop_clsid_key,
        ptr::null_mut::<u16>(),
        wide!("KRAM Archiver Drag-and-Drop Handler"),
    ) || !reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        inproc_key.as_mut_ptr(),
        ptr::null_mut::<u16>(),
        dll_path,
    ) || !reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        inproc_key.as_mut_ptr(),
        wide!("ThreadingModel"),
        wide!("Apartment"),
    ) || !reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        k_dragdrop_handler_key,
        ptr::null_mut::<u16>(),
        k_dragdrop_clsid,
    ) {
        return false;
    }
    reg_set_str(
        18446744071562067969usize as *mut HKEY__,
        k_approved_ext_key,
        k_dragdrop_clsid,
        wide!("KRAM Archiver Drag-and-Drop Handler"),
    );
    true
}

unsafe fn unregister_dragdrop_handler() -> bool {
    let mut ok: bool = true;
    if !reg_delete_tree_ok(
        18446744071562067969usize as *mut HKEY__,
        k_dragdrop_handler_key,
    ) {
        ok = false;
    }
    if !reg_delete_tree_ok(
        18446744071562067969usize as *mut HKEY__,
        k_dragdrop_clsid_key,
    ) {
        ok = false;
    }
    reg_delete_value_ok(
        18446744071562067969usize as *mut HKEY__,
        k_approved_ext_key,
        k_dragdrop_clsid,
    );
    ok
}

pub(crate) unsafe fn gui_shell_get_status(out: *mut GuiShellStatus) {
    if out.is_null() {
        return;
    }
    memset(out.cast::<c_void>(), 0, size_of::<GuiShellStatus>());
    // A portable copy must not claim or remove an installer's sparse package.
    if !combined_app() {
        (*out).modern_menu = reg_has_subkey_prefix(
            18446744071562067969usize as *mut HKEY__,
            k_packaged_com_key,
            wide!("KRAM.ShellExtension_"),
        ) || reg_has_subkey_prefix(
            18446744071562067969usize as *mut HKEY__,
            k_repo_packages_key,
            wide!("KRAM.ShellExtension_"),
        );
    }
    // Check all classic HKCU context menu & right-drag handler keys
    'cycle1: for key in k_classic_menu_keys {
        if reg_key_exists(
            18446744071562067969usize as *mut HKEY__,
            key,
        ) {
            (*out).classic_menu = true;
            break 'cycle1;
        }
    }
    if !(*out).classic_menu
        && reg_key_exists(
            18446744071562067969usize as *mut HKEY__,
            k_dragdrop_handler_key,
        )
    {
        (*out).classic_menu = true;
    }
    (*out).assoc_registered = reg_key_exists(HKCU, wide!("Software\\KRAM\\Capabilities"))
        || ASSOCIATIONS
            .into_iter()
            .any(|d| reg_key_exists(HKCU, class_key(d.progid).as_mut_ptr()));
    // Check actual effective default handlers reported by Windows
    (*out).krm_assoc = is_ext_effective_kram(wide!(".kram"), wide!("KRAM.Archive"))
        && is_ext_effective_kram(wide!(".krm"), wide!("KRAM.Archive"));
    (*out).zip_assoc = is_ext_effective_kram(wide!(".zip"), wide!("KRAM.ZIP"));
    (*out).rar_assoc = is_ext_effective_kram(wide!(".rar"), wide!("KRAM.RAR"));
    (*out).arj_assoc = is_ext_effective_kram(wide!(".arj"), wide!("KRAM.ARJ"));
    EXPLORER_MENUS.store(
        1 | ((*out).modern_menu as u8) << 1 | ((*out).classic_menu as u8) << 2,
        core::sync::atomic::Ordering::Relaxed,
    );
}

// The status bar shows the Windows 11 and the classic menu on every repaint. A full
// check takes longer than the drawing, so use the last answer until something changes.
pub(crate) unsafe fn gui_shell_explorer_menus() -> (bool, bool) {
    if EXPLORER_MENUS.load(core::sync::atomic::Ordering::Relaxed) == 0 {
        let mut st: GuiShellStatus = unsafe { core::mem::zeroed() };
        gui_shell_get_status(&raw mut st);
    }
    let kept: u8 = EXPLORER_MENUS.load(core::sync::atomic::Ordering::Relaxed);
    (kept & 2 != 0, kept & 4 != 0)
}

pub(crate) fn gui_shell_check_menus_again() {
    EXPLORER_MENUS.store(0, core::sync::atomic::Ordering::Relaxed);
}

pub(crate) unsafe fn gui_shell_is_registered() -> bool {
    let mut st: GuiShellStatus = unsafe { core::mem::zeroed() };
    gui_shell_get_status(&raw mut st);
    st.modern_menu || st.classic_menu
}

pub(crate) unsafe fn gui_shell_register(err_buf: *mut i8, err_cap: usize) -> bool {
    if !err_buf.is_null() && err_cap > 0usize {
        *err_buf = 0i8;
    }
    let mut exe_path: [u16; 520] = [0; 520];
    if GetModuleFileNameW(
        ptr::null_mut::<HINSTANCE__>(),
        exe_path.as_mut_ptr(),
        (MAX_PATH * 2) as u32,
    ) == 0u32
    {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed to resolve the Kram executable path.")
            );
        }
        return false;
    }
    let mut exe_dir: [u16; 520] = [0; 520];
    wcsncpy(
        exe_dir.as_mut_ptr(),
        exe_path.as_mut_ptr(),
        (MAX_PATH * 2 - 1) as usize,
    );
    *(exe_dir.as_mut_ptr()).wrapping_offset((MAX_PATH * 2 - 1) as isize) = 0u16;
    let sl: *mut u16 = wcsrchr(exe_dir.as_mut_ptr(), b'\\' as u16);
    if !sl.is_null() {
        *sl = 0u16;
    }
    // 1. Register classic HKCU cascading menus first (<1ms; works immediately on Win10 & Win11)
    if !register_pack_menu(
        wide!("Software\\Classes\\*\\shell\\KRAM"),
        exe_path.as_mut_ptr(),
    ) || !register_pack_menu(
        wide!("Software\\Classes\\Directory\\shell\\KRAM"),
        exe_path.as_mut_ptr(),
    ) {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed writing HKCU file/folder shell keys.")
            );
        }
        return false;
    }
    if !register_archive_menus(exe_path.as_mut_ptr()) {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed writing archive association shell keys.")
            );
        }
        return false;
    }
    let mut manifest: [u16; 520] = [0; 520];
    let mut dll_path: [u16; 520] = [0; 520];
    let _ = swprintf!(
        &raw mut manifest as *mut u16,
        (MAX_PATH * 2) as usize,
        wide!("%s\\shell_pkg\\AppxManifest.xml"),
        &raw mut exe_dir as *mut u16
    );
    let _ = swprintf!(
        &raw mut dll_path as *mut u16,
        (MAX_PATH * 2) as usize,
        wide!("%s\\KramShellExt.dll"),
        &raw mut exe_dir as *mut u16
    );
    // 1b. Register Explorer right-click drag-and-drop handler (Extract with KRAM on drop menu)
    if !register_dragdrop_handler(dll_path.as_mut_ptr()) {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed writing HKCU Explorer drag-and-drop handler keys.")
            );
        }
        return false;
    }
    // 2. Archive file associations, Open with and Windows Default Apps.
    if !register_all_file_associations(HKCU, exe_path.as_mut_ptr()) {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed writing archive file association keys.")
            );
        }
        return false;
    }
    let mut modern_attempted: bool = false;
    let mut modern_ok: bool = false;
    let mut modern_unsupported: bool = false;
    let mut modern_err: [i8; 256] = [0; 256];
    // The installer's Windows 11 sparse package explicitly names kramgui.exe.
    if !combined_app()
        && GetFileAttributesW(manifest.as_mut_ptr()) != u32::MAX
        && GetFileAttributesW(dll_path.as_mut_ptr()) != u32::MAX
    {
        modern_attempted = true;
        let mut task: AppxTask = unsafe { core::mem::zeroed() };
        memset(&raw mut task as *mut c_void, 0, size_of::<AppxTask>());
        task.is_register = true;
        wcsncpy(
            &raw mut task.exe_dir as *mut u16,
            exe_dir.as_mut_ptr(),
            (MAX_PATH * 2 - 1) as usize,
        );
        wcsncpy(
            &raw mut task.manifest as *mut u16,
            manifest.as_mut_ptr(),
            (MAX_PATH * 2 - 1) as usize,
        );
        modern_ok = run_appx_task(&raw mut task);
        modern_unsupported = task.unsupported_os;
        snprintf!(
            &raw mut modern_err as *mut i8,
            size_of::<[i8; 256]>(),
            cstr!("%s"),
            &raw mut task.err as *mut i8
        );
    }
    SHChangeNotify(
        134217728,
        0u32,
        ptr::null_mut::<c_void>(),
        ptr::null_mut::<c_void>(),
    );
    if modern_attempted && !modern_ok && !err_buf.is_null() {
        // On Windows 10, classic HKCU menus are already shown at the top level
        if !modern_unsupported || is_windows_11_or_later() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Classic menus installed; Win11 top-level menu skipped (%s)."),
                if modern_err[0] as i32 != 0 {
                    &raw mut modern_err as *mut i8
                } else {
                    cstr!("AppX registration failed")
                }
            );
        }
    }
    true
}

pub(crate) unsafe fn gui_shell_refresh_classic_menus() -> bool {
    let mut exe_path: [u16; 520] = [0; 520];
    let len = GetModuleFileNameW(
        ptr::null_mut::<HINSTANCE__>(),
        exe_path.as_mut_ptr(),
        exe_path.len() as u32,
    ) as usize;
    if len == 0 || len >= exe_path.len() {
        return false;
    }
    // Each menu's Icon contains the full path of the registering executable.
    // Leave partial registrations and other installations to explicit setup.
    let mut expected = [0u16; 536];
    fmt_icon_ref(
        exe_path.as_mut_ptr(),
        KRAM_ICO_APP,
        expected.as_mut_ptr(),
        expected.len(),
    );
    for key in k_classic_menu_keys {
        let mut icon = [0u16; 536];
        if !reg_get_str(
            18446744071562067969usize as *mut HKEY__,
            key,
            wide!("Icon"),
            icon.as_mut_ptr(),
            icon.len(),
        ) || _wcsicmp(icon.as_mut_ptr(), expected.as_mut_ptr()) != 0
        {
            return true;
        }
    }
    if !register_pack_menu(
        wide!("Software\\Classes\\*\\shell\\KRAM"),
        exe_path.as_mut_ptr(),
    ) || !register_pack_menu(
        wide!("Software\\Classes\\Directory\\shell\\KRAM"),
        exe_path.as_mut_ptr(),
    ) {
        return false;
    }
    if !register_archive_menus(exe_path.as_mut_ptr()) {
        return false;
    }
    SHChangeNotify(
        134217728,
        0u32,
        ptr::null_mut::<c_void>(),
        ptr::null_mut::<c_void>(),
    );
    true
}

pub(crate) unsafe fn gui_shell_unregister_ex(
    remove_krm_assoc: bool,
    err_buf: *mut i8,
    err_cap: usize,
) -> bool {
    if !err_buf.is_null() && err_cap > 0usize {
        *err_buf = 0i8;
    }
    let mut before: GuiShellStatus = unsafe { core::mem::zeroed() };
    gui_shell_get_status(&raw mut before);
    let mut classic_ok: bool = true;
    for key in k_classic_menu_keys {
        if !reg_delete_tree_ok(
            18446744071562067969usize as *mut HKEY__,
            key,
        ) {
            classic_ok = false;
        }
    }
    prune_empty_archive_menu_parents(
        18446744071562067969usize as *mut HKEY__,
        wide!("Software\\Classes"),
    );
    if !unregister_dragdrop_handler() {
        classic_ok = false;
    }
    let mut assoc_ok: bool = true;
    if remove_krm_assoc {
        assoc_ok = unregister_all_file_associations(HKCU);
    }
    let mut appx_ok: bool = true;
    let mut appx_err: [i8; 256] = [0; 256];
    if before.modern_menu {
        let mut task: AppxTask = unsafe { core::mem::zeroed() };
        memset(&raw mut task as *mut c_void, 0, size_of::<AppxTask>());
        task.is_register = false;
        appx_ok = run_appx_task(&raw mut task);
        snprintf!(
            &raw mut appx_err as *mut i8,
            size_of::<[i8; 256]>(),
            cstr!("%s"),
            &raw mut task.err as *mut i8
        );
    }
    SHChangeNotify(
        134217728,
        0u32,
        ptr::null_mut::<c_void>(),
        ptr::null_mut::<c_void>(),
    );
    // 4. Verify actual post-removal state
    let mut after: GuiShellStatus = unsafe { core::mem::zeroed() };
    gui_shell_get_status(&raw mut after);
    if after.modern_menu || before.modern_menu && !appx_ok {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed to remove Windows 11 context menu (%s)."),
                if appx_err[0] as i32 != 0 {
                    &raw mut appx_err as *mut i8
                } else {
                    cstr!("KRAM.ShellExtension still registered")
                }
            );
        }
        return false;
    }
    if !classic_ok || after.classic_menu {
        if !err_buf.is_null() {
            snprintf!(
                err_buf,
                err_cap,
                cstr!("Failed to remove one or more classic HKCU context menu registry keys.")
            );
        }
        return false;
    }
    if remove_krm_assoc && (!assoc_ok || after.assoc_registered) {
        if !err_buf.is_null() {
            snprintf!(err_buf, err_cap, cstr!("Context menus removed, but failed to remove one or more archive file association keys."));
        }
        return false;
    }
    true
}

pub(crate) unsafe fn gui_shell_unregister(err_buf: *mut i8, err_cap: usize) -> bool {
    gui_shell_unregister_ex(true, err_buf, err_cap)
}
