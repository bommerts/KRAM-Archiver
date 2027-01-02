use crate::*;
const MAX_PATH: i32 = 260;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramCmd {
    pub(crate) lpVtbl: *mut IExplorerCommandVtbl,
    pub(crate) r#ref: i32,
    pub(crate) cmd_id: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramEnum {
    pub(crate) lpVtbl: *mut IEnumExplorerCommandVtbl,
    pub(crate) r#ref: i32,
    pub(crate) index: u32,
    pub(crate) cmds: [*mut IExplorerCommand; CMD_CHILD_COUNT as usize],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramDragDrop {
    pub(crate) lpInitVtbl: *mut IShellExtInitVtbl,
    pub(crate) lpMenuVtbl: *mut IContextMenuVtbl,
    pub(crate) r#ref: i32,
    pub(crate) dest_dir: [u16; 520],
    pub(crate) archives: *mut *mut u16,
    pub(crate) arc_count: u32,
    // How many of the first archives are known to be files.
    pub(crate) arc_checked: u32,
    pub(crate) hbmp_app: *mut HBITMAP__,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KramFactory {
    pub(crate) lpVtbl: *mut IClassFactoryVtbl,
    pub(crate) r#ref: i32,
    pub(crate) kind: i32,
}
// {7E4A91B2-5C3D-4F8E-9A12-3B6D8E0F4C11} - Win11 top-level IExplorerCommand
static mut CLSID_KramExplorerCommand: _GUID = _GUID {
    Data1: 2118816178u32,
    Data2: 23613u16,
    Data3: 20366u16,
    Data4: [154u8, 18u8, 59u8, 109u8, 142u8, 15u8, 76u8, 17u8],
};
// {7E4A91B2-5C3D-4F8E-9A12-3B6D8E0F4C22} - Explorer right-drag IShellExtInit + IContextMenu
static mut CLSID_KramDragDropHandler: _GUID = _GUID {
    Data1: 2118816178u32,
    Data2: 23613u16,
    Data3: 20366u16,
    Data4: [154u8, 18u8, 59u8, 109u8, 142u8, 15u8, 76u8, 34u8],
};
const CMD_ROOT: i32 = 0;
const CMD_OPEN: i32 = 1;
const CMD_EXTRACT_DIALOG: i32 = 2;
const CMD_EXTRACT_HERE: i32 = 3;
const CMD_EXTRACT_FOLDER: i32 = 4;
const CMD_TEST: i32 = 5;
const CMD_CONVERT_KRM: i32 = 6;
const CMD_SEP: i32 = 7;
const CMD_ADD_DIALOG: i32 = 8;
const CMD_ADD_KRM: i32 = 9;
const CMD_ADD_ZIP: i32 = 10;
const CMD_ADD_RAR: i32 = 11;
const CMD_ADD_ARJ: i32 = 12;
const CMD_ADD_ISO: i32 = 13;
const CMD_CHILD_COUNT: i32 = 13;

// Distinct canonical GUIDs per subcommand
unsafe fn make_cmd_guid(cmd_id: i32) -> _GUID {
    let mut g: _GUID = CLSID_KramExplorerCommand;
    g.Data4[7] = (17 + cmd_id) as u8;
    g
}
static mut g_hModule: *mut HINSTANCE__ = ptr::null_mut::<HINSTANCE__>();
static mut g_cDllRef: i32 = 0;

// Path & Selection Helpers
unsafe fn get_kramgui_path(out: *mut u16, cap: usize) {
    let mut dir = [0u16; 520];
    let n = GetModuleFileNameW(g_hModule, dir.as_mut_ptr(), dir.len() as u32) as usize;
    if n == 0 || n >= dir.len() {
        return;
    }
    let Some(slash) = dir[..n].iter().rposition(|&c| c == b'\\' as u16) else {
        return;
    };
    dir[slash + 1] = 0;
    // Prefer the installer's GUI. In a portable folder the same icons and
    // Explorer commands are available in the combined executable.
    let len = swprintf!(out, cap, wide!("%skramgui.exe"), dir.as_mut_ptr());
    if len < 0 || len as usize >= cap {
        *out = 0;
        return;
    }
    if GetFileAttributesW(out) == u32::MAX {
        let _ = swprintf!(out, cap, wide!("%skram.exe"), dir.as_mut_ptr());
    }
}

unsafe fn has_ext_ci(path: *mut u16, ext: *mut u16) -> bool {
    let dot: *mut u16 = wcsrchr(path, b'.' as u16);
    let sl: *mut u16 = wcsrchr(path, b'\\' as u16);
    if dot.is_null() || !sl.is_null() && dot < sl {
        return false;
    }
    _wcsicmp(dot, ext) == 0
}

unsafe fn get_preferred_kram_ext() -> *mut u16 {
    let mut hk: *mut HKEY__ = ptr::null_mut::<HKEY__>();
    let mut buf: [u16; 32] = [0; 32];
    let mut r#type: u32 = 0u32;
    let mut cb: u32 = (size_of::<[u16; 32]>() - size_of::<u16>()) as u32;
    if RegOpenKeyExW(
        18446744071562067969usize as *mut HKEY__,
        wide!("Software\\KRAM"),
        0u32,
        ((131072 | 1 | 8 | 16) & !1048576) as u32,
        &raw mut hk,
    ) == 0
    {
        let rc: i32 = RegQueryValueExW(
            hk,
            wide!("DefaultExt"),
            ptr::null_mut::<u32>(),
            &raw mut r#type,
            buf.as_mut_ptr() as *mut u8,
            &raw mut cb,
        );
        RegCloseKey(hk);
        if rc == 0
            && (r#type == 1u32 || r#type == 2u32)
            && (_wcsicmp(buf.as_mut_ptr(), wide!("krm")) == 0
                || _wcsicmp(buf.as_mut_ptr(), wide!(".krm")) == 0)
        {
            return wide!(".krm");
        }
    }
    wide!(".kram")
}

unsafe fn is_folder(path: *mut u16) -> bool {
    let attr: u32 = GetFileAttributesW(path);
    attr != u32::MAX && attr & 16u32 != 0u32
}

unsafe fn is_archive_path(path: *mut u16) -> bool {
    has_ext_ci(path, wide!(".kram"))
        || has_ext_ci(path, wide!(".krm"))
        || has_ext_ci(path, wide!(".zip"))
        || has_ext_ci(path, wide!(".rar"))
        || has_ext_ci(path, wide!(".arj"))
        || has_ext_ci(path, wide!(".iso"))
}

unsafe fn extract_stem_for_selection(
    arr: *mut IShellItemArray,
    out_stem: *mut u16,
    cap: usize,
    out_single_archive: *mut bool,
    out_is_krm: *mut bool,
) {
    wcscpy(out_stem, wide!("archive"));
    *out_single_archive = false;
    *out_is_krm = false;
    if arr.is_null() {
        return;
    }
    let mut cnt: u32 = 0;
    if ((*(*arr).lpVtbl).GetCount).unwrap()(arr, &raw mut cnt) < 0 || cnt == 0u32 {
        return;
    }
    let mut item: *mut IShellItem = ptr::null_mut::<IShellItem>();
    if ((*(*arr).lpVtbl).GetItemAt).unwrap()(arr, 0u32, &raw mut item) < 0 || item.is_null() {
        return;
    }
    let mut fpath: *mut u16 = ptr::null_mut::<u16>();
    if ((*(*item).lpVtbl).GetDisplayName).unwrap()(item, SIGDN_FILESYSPATH, &raw mut fpath) >= 0
        && !fpath.is_null()
    {
        // Ask Explorer, which knows this already. Asking the disk would hold up
        // the menu for as long as a lost server takes to give up. Explorer also
        // opens files such as .zip like folders, but those have a stream.
        let kind: u32 = SFGAO_FOLDER | SFGAO_STREAM;
        let mut attr: u32 = 0;
        let is_dir: bool = cnt == 1u32
            && ((*(*item).lpVtbl).GetAttributes).unwrap()(item, kind, &raw mut attr) >= 0
            && attr & kind == SFGAO_FOLDER;
        if cnt == 1u32 {
            if !is_dir && is_archive_path(fpath) {
                *out_single_archive = true;
                *out_is_krm = has_ext_ci(fpath, wide!(".kram")) || has_ext_ci(fpath, wide!(".krm"));
            }
            // Use filename stem (or full folder name)
            let mut base: *mut u16 = wcsrchr(fpath, b'\\' as u16);
            base = if !base.is_null() {
                base.wrapping_add(1)
            } else {
                fpath
            };
            wcsncpy(out_stem, base, cap - 1usize);
            *out_stem.wrapping_add(cap - 1usize) = 0u16;
            let mut l: usize = wcslen(out_stem);
            while l > 0usize && *out_stem.wrapping_add(l - 1usize) as i32 == b'\\' as u16 as i32 {
                *out_stem.wrapping_add({
                    l -= 1;
                    l
                }) = 0u16;
            }
            if !is_dir {
                let dot: *mut u16 = wcsrchr(out_stem, b'.' as u16);
                if !dot.is_null() && dot > out_stem {
                    *dot = 0u16;
                }
            }
        } else {
            // Multiple items selected -> name archive after their parent directory (just like WinRAR!)
            let mut par: [u16; 520] = [0; 520];
            wcsncpy(par.as_mut_ptr(), fpath, (MAX_PATH * 2 - 1) as usize);
            *(par.as_mut_ptr()).wrapping_offset((MAX_PATH * 2 - 1) as isize) = 0u16;
            let sl: *mut u16 = wcsrchr(par.as_mut_ptr(), b'\\' as u16);
            if !sl.is_null() {
                *sl = 0u16;
                let mut pbase: *mut u16 = wcsrchr(par.as_mut_ptr(), b'\\' as u16);
                pbase = if !pbase.is_null() {
                    pbase.wrapping_add(1)
                } else {
                    par.as_mut_ptr()
                };
                if *pbase != 0 && *pbase.wrapping_add(1) as i32 != b':' as u16 as i32 {
                    wcsncpy(out_stem, pbase, cap - 1usize);
                    *out_stem.wrapping_add(cap - 1usize) = 0u16;
                }
            }
        }
        CoTaskMemFree(fpath.cast::<c_void>());
    }
    ((*(*item).lpVtbl).Release).unwrap()(item);
}

// Launch the desktop app with all selected paths.
unsafe fn launch_kramgui(flag: *mut u16, extra_arg: *mut u16, arr: *mut IShellItemArray) {
    if arr.is_null() {
        return;
    }
    let mut cnt: u32 = 0;
    if ((*(*arr).lpVtbl).GetCount).unwrap()(arr, &raw mut cnt) < 0 || cnt == 0u32 {
        return;
    }
    let mut exe: [u16; 520] = [0; 520];
    get_kramgui_path(exe.as_mut_ptr(), (MAX_PATH * 2) as usize);
    let cap: usize = 32760;
    let cmd: *mut u16 = calloc(cap, size_of::<u16>()).cast::<u16>();
    if cmd.is_null() {
        return;
    }
    let mut pos: usize = swprintf!(cmd, cap, wide!("\"%s\""), &raw mut exe as *mut u16) as usize;
    if !flag.is_null() && *flag != 0 {
        pos += swprintf!(cmd.wrapping_add(pos), cap - pos, wide!(" %s"), flag) as usize;
    }
    if !extra_arg.is_null() && *extra_arg != 0 {
        pos += swprintf!(cmd.wrapping_add(pos), cap - pos, wide!(" %s"), extra_arg) as usize;
    }
    let args_end: usize = pos;
    let max_items: u32 = if !flag.is_null()
        && (wcscmp(flag, wide!("--pack-dialog")) == 0 || wcscmp(flag, wide!("--quick-pack")) == 0)
    {
        cnt
    } else {
        1u32
    };
    let mut added: u32 = 0;
    let mut names: PathList = PathList::new();
    for i in 0u32..max_items {
        let mut it: *mut IShellItem = ptr::null_mut::<IShellItem>();
        if ((*(*arr).lpVtbl).GetItemAt).unwrap()(arr, i, &raw mut it) >= 0 && !it.is_null() {
            let mut p: *mut u16 = ptr::null_mut::<u16>();
            if ((*(*it).lpVtbl).GetDisplayName).unwrap()(it, SIGDN_FILESYSPATH, &raw mut p) >= 0
                && !p.is_null()
            {
                // Avoid trailing backslash before closing quote (Windows argv escaping rule!)
                let mut pl: usize = wcslen(p);
                while pl > 3usize && *p.wrapping_add(pl - 1usize) as i32 == b'\\' as u16 as i32 {
                    *p.wrapping_add({
                        pl -= 1;
                        pl
                    }) = 0u16;
                }
                if pos + pl + 8usize < cap {
                    added += 1u32;
                    pos +=
                        swprintf!(cmd.wrapping_add(pos), cap - pos, wide!(" \"%s\""), p) as usize;
                }
                names.add(p);
                CoTaskMemFree(p.cast::<c_void>());
            }
            ((*(*it).lpVtbl).Release).unwrap()(it);
        }
    }
    if added != max_items {
        // Too long for a command line. Pass all of them in shared memory.
        if names.count != max_items || !names.start(exe.as_mut_ptr(), cmd, cap, args_end) {
            MessageBoxW(
                ptr::null_mut::<HWND__>(),
                wide!("Windows could not pass all paths. Drop the selection directly into KRAM."),
                wide!("KRAM"),
                16u32,
            );
        }
        free(cmd.cast::<c_void>());
        return;
    }
    let mut si: _STARTUPINFOW = unsafe { core::mem::zeroed() };
    memset(&raw mut si as *mut c_void, 0, size_of::<_STARTUPINFOW>());
    si.cb = size_of::<_STARTUPINFOW>() as u32;
    let mut pi: _PROCESS_INFORMATION = unsafe { core::mem::zeroed() };
    memset(
        &raw mut pi as *mut c_void,
        0,
        size_of::<_PROCESS_INFORMATION>(),
    );
    if CreateProcessW(
        exe.as_mut_ptr(),
        cmd,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        0,
        CREATE_NO_WINDOW,
        ptr::null_mut::<c_void>(),
        ptr::null_mut::<u16>(),
        &raw mut si,
        &raw mut pi,
    ) != 0
    {
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
    }
    free(cmd.cast::<c_void>());
}

// --- KramCmd (IExplorerCommand) ---
unsafe extern "C" fn Cmd_QueryInterface(
    This: *mut IExplorerCommand,
    riid: *mut _GUID,
    ppv: *mut *mut c_void,
) -> i32 {
    if ppv.is_null() {
        return -2147467261;
    }
    if memcmp(
        riid.cast::<c_void>(),
        &raw mut IID_IUnknown as *mut c_void,
        size_of::<_GUID>(),
    ) == 0
        || memcmp(
            riid.cast::<c_void>(),
            &raw mut IID_IExplorerCommand as *mut c_void,
            size_of::<_GUID>(),
        ) == 0
    {
        *ppv = This.cast::<c_void>();
        ((*(*This).lpVtbl).AddRef).unwrap()(This);
        return 0;
    }
    *ppv = ptr::null_mut::<c_void>();
    -2147467262
}

unsafe extern "C" fn Cmd_AddRef(This: *mut IExplorerCommand) -> u32 {
    let self_: *mut KramCmd = This.cast::<KramCmd>();
    _InterlockedIncrement(&raw mut (*self_).r#ref) as u32
}

unsafe extern "C" fn Cmd_Release(This: *mut IExplorerCommand) -> u32 {
    let self_: *mut KramCmd = This.cast::<KramCmd>();
    let r: u32 = _InterlockedDecrement(&raw mut (*self_).r#ref) as u32;
    if r == 0u32 {
        free(self_.cast::<c_void>());
        _InterlockedDecrement(&raw mut g_cDllRef);
    }
    r
}

unsafe extern "C" fn Cmd_GetTitle(
    This: *mut IExplorerCommand,
    psiItemArray: *mut IShellItemArray,
    ppszName: *mut *mut u16,
) -> i32 {
    let self_: *mut KramCmd = This.cast::<KramCmd>();
    if ppszName.is_null() {
        return -2147467261;
    }
    *ppszName = ptr::null_mut::<u16>();
    if (*self_).cmd_id == CMD_SEP {
        return 1;
    }
    // Return static labels without touching the filesystem or registry
    match (*self_).cmd_id {
        CMD_ROOT => {
            return SHStrDupW(wide!("KRAM"), ppszName);
        }
        CMD_OPEN => {
            return SHStrDupW(wide!("Open with KRAM"), ppszName);
        }
        CMD_EXTRACT_DIALOG => {
            return SHStrDupW(wide!("Extract files..."), ppszName);
        }
        CMD_EXTRACT_HERE => {
            return SHStrDupW(wide!("Extract Here"), ppszName);
        }
        CMD_TEST => {
            return SHStrDupW(wide!("Test archive"), ppszName);
        }
        CMD_ADD_DIALOG => {
            return SHStrDupW(wide!("Add to archive..."), ppszName);
        }
        _ => {}
    }
    let mut stem: [u16; 260] = [0; 260];
    let mut is_arc: bool = false;
    let mut is_krm: bool = false;
    extract_stem_for_selection(
        psiItemArray,
        stem.as_mut_ptr(),
        260usize,
        &raw mut is_arc,
        &raw mut is_krm,
    );
    let mut buf: [u16; 384] = [0; 384];
    match (*self_).cmd_id {
        CMD_EXTRACT_FOLDER => {
            let _ = swprintf!(
                &raw mut buf as *mut u16,
                384usize,
                wide!("Extract to \"%s\\\""),
                &raw mut stem as *mut u16
            );
        }
        CMD_CONVERT_KRM => {
            let _ = swprintf!(
                &raw mut buf as *mut u16,
                384usize,
                wide!("Shrink to \"%s%s\""),
                &raw mut stem as *mut u16,
                get_preferred_kram_ext()
            );
        }
        CMD_ADD_KRM => {
            let _ = swprintf!(
                &raw mut buf as *mut u16,
                384usize,
                wide!("Add to \"%s%s\""),
                &raw mut stem as *mut u16,
                get_preferred_kram_ext()
            );
        }
        CMD_ADD_ZIP => {
            let _ = swprintf!(
                &raw mut buf as *mut u16,
                384usize,
                wide!("Add to \"%s.zip\""),
                &raw mut stem as *mut u16
            );
        }
        CMD_ADD_RAR => {
            let _ = swprintf!(
                &raw mut buf as *mut u16,
                384usize,
                wide!("Add to \"%s.rar\""),
                &raw mut stem as *mut u16
            );
        }
        CMD_ADD_ARJ => {
            let _ = swprintf!(
                &raw mut buf as *mut u16,
                384usize,
                wide!("Add to \"%s.arj\""),
                &raw mut stem as *mut u16
            );
        }
        CMD_ADD_ISO => {
            let _ = swprintf!(
                buf.as_mut_ptr(),
                buf.len(),
                wide!("Create \"%s.iso\""),
                stem.as_mut_ptr()
            );
        }
        _ => {
            wcscpy(buf.as_mut_ptr(), wide!("KRAM"));
        }
    }
    SHStrDupW(buf.as_mut_ptr(), ppszName)
}

unsafe extern "C" fn Cmd_GetIcon(
    This: *mut IExplorerCommand,
    psiItemArray: *mut IShellItemArray,
    ppszIcon: *mut *mut u16,
) -> i32 {
    {
        let _ = psiItemArray;
    };
    let self_: *mut KramCmd = This.cast::<KramCmd>();
    if ppszIcon.is_null() {
        return -2147467261;
    }
    *ppszIcon = ptr::null_mut::<u16>();
    if (*self_).cmd_id == CMD_SEP {
        return -2147467263;
    }
    let mut idx: i32 = 0;
    // Embedded desktop icon group index (matches kram.rc)
    match (*self_).cmd_id {
        CMD_ROOT | CMD_OPEN => {
            idx = 0;
        }
        CMD_ADD_KRM => {
            idx = 1;
        }
        CMD_ADD_DIALOG | CMD_ADD_ISO => {
            idx = 2;
        }
        CMD_EXTRACT_DIALOG | CMD_EXTRACT_HERE | CMD_EXTRACT_FOLDER => {
            idx = 3;
        }
        CMD_TEST => {
            idx = 4;
        }
        CMD_CONVERT_KRM => {
            idx = 5;
        }
        CMD_ADD_ZIP => {
            idx = 6;
        }
        CMD_ADD_RAR => {
            idx = 7;
        }
        CMD_ADD_ARJ => {
            idx = 8;
        }
        _ => {
            idx = 0;
        }
    }
    let mut exe: [u16; 520] = [0; 520];
    let mut icon: [u16; 536] = [0; 536];
    get_kramgui_path(exe.as_mut_ptr(), (MAX_PATH * 2) as usize);
    let _ = swprintf!(
        &raw mut icon as *mut u16,
        (MAX_PATH * 2 + 16) as usize,
        wide!("%s,%d"),
        &raw mut exe as *mut u16,
        idx
    );
    SHStrDupW(icon.as_mut_ptr(), ppszIcon)
}

unsafe extern "C" fn Cmd_GetToolTip(
    This: *mut IExplorerCommand,
    psiItemArray: *mut IShellItemArray,
    ppszInfotip: *mut *mut u16,
) -> i32 {
    {
        let _ = This;
    };
    {
        let _ = psiItemArray;
    };
    if ppszInfotip.is_null() {
        return -2147467261;
    }
    *ppszInfotip = ptr::null_mut::<u16>();
    -2147467263
}

unsafe extern "C" fn Cmd_GetCanonicalName(
    This: *mut IExplorerCommand,
    pguidCommandName: *mut _GUID,
) -> i32 {
    let self_: *mut KramCmd = This.cast::<KramCmd>();
    if pguidCommandName.is_null() {
        return -2147467261;
    }
    *pguidCommandName = make_cmd_guid((*self_).cmd_id);
    0
}

unsafe extern "C" fn Cmd_GetState(
    This: *mut IExplorerCommand,
    psiItemArray: *mut IShellItemArray,
    fOkToBeSlow: i32,
    pCmdState: *mut u32,
) -> i32 {
    {
        let _ = fOkToBeSlow;
    };
    let self_: *mut KramCmd = This.cast::<KramCmd>();
    if pCmdState.is_null() {
        return -2147467261;
    }
    if (*self_).cmd_id == CMD_ROOT {
        *pCmdState = ECS_ENABLED as u32;
        return 0;
    }
    let mut stem: [u16; 260] = [0; 260];
    let mut is_arc: bool = false;
    let mut is_krm: bool = false;
    extract_stem_for_selection(
        psiItemArray,
        stem.as_mut_ptr(),
        260usize,
        &raw mut is_arc,
        &raw mut is_krm,
    );
    match (*self_).cmd_id {
        CMD_OPEN | CMD_EXTRACT_DIALOG | CMD_EXTRACT_HERE | CMD_EXTRACT_FOLDER | CMD_TEST
        | CMD_SEP => {
            *pCmdState = (if is_arc { ECS_ENABLED } else { ECS_HIDDEN }) as u32;
        }
        CMD_CONVERT_KRM => {
            *pCmdState = (if is_arc && !is_krm {
                ECS_ENABLED
            } else {
                ECS_HIDDEN
            }) as u32;
        }
        CMD_ADD_DIALOG => {
            *pCmdState = ECS_ENABLED as u32;
        }
        CMD_ADD_KRM | CMD_ADD_ZIP | CMD_ADD_RAR | CMD_ADD_ARJ | CMD_ADD_ISO => {
            *pCmdState = (if is_arc { ECS_HIDDEN } else { ECS_ENABLED }) as u32;
        }
        _ => {
            *pCmdState = ECS_HIDDEN as u32;
        }
    }
    0
}

unsafe extern "C" fn Cmd_Invoke(
    This: *mut IExplorerCommand,
    psiItemArray: *mut IShellItemArray,
    pbc: *mut IBindCtx,
) -> i32 {
    {
        let _ = pbc;
    };
    let self_: *mut KramCmd = This.cast::<KramCmd>();
    match (*self_).cmd_id {
        CMD_OPEN => {
            launch_kramgui(ptr::null_mut::<u16>(), ptr::null_mut::<u16>(), psiItemArray);
        }
        CMD_EXTRACT_DIALOG => {
            launch_kramgui(
                wide!("--extract-dialog"),
                ptr::null_mut::<u16>(),
                psiItemArray,
            );
        }
        CMD_EXTRACT_HERE => {
            launch_kramgui(
                wide!("--extract-here"),
                ptr::null_mut::<u16>(),
                psiItemArray,
            );
        }
        CMD_EXTRACT_FOLDER => {
            launch_kramgui(
                wide!("--extract-folder"),
                ptr::null_mut::<u16>(),
                psiItemArray,
            );
        }
        CMD_TEST => {
            launch_kramgui(wide!("--verify"), ptr::null_mut::<u16>(), psiItemArray);
        }
        CMD_CONVERT_KRM => {
            launch_kramgui(wide!("--convert-krm"), ptr::null_mut::<u16>(), psiItemArray);
        }
        CMD_ADD_DIALOG => {
            launch_kramgui(wide!("--pack-dialog"), ptr::null_mut::<u16>(), psiItemArray);
        }
        CMD_ADD_KRM => {
            launch_kramgui(wide!("--quick-pack"), wide!("krm"), psiItemArray);
        }
        CMD_ADD_ZIP => {
            launch_kramgui(wide!("--quick-pack"), wide!("zip"), psiItemArray);
        }
        CMD_ADD_RAR => {
            launch_kramgui(wide!("--quick-pack"), wide!("rar"), psiItemArray);
        }
        CMD_ADD_ARJ => {
            launch_kramgui(wide!("--quick-pack"), wide!("arj"), psiItemArray);
        }
        CMD_ADD_ISO => {
            launch_kramgui(wide!("--quick-pack"), wide!("iso"), psiItemArray);
        }
        _ => {}
    }
    0
}

unsafe extern "C" fn Cmd_GetFlags(This: *mut IExplorerCommand, pFlags: *mut u32) -> i32 {
    let self_: *mut KramCmd = This.cast::<KramCmd>();
    if pFlags.is_null() {
        return -2147467261;
    }
    if (*self_).cmd_id == CMD_ROOT {
        *pFlags = ECF_HASSUBCOMMANDS as u32;
    } else if (*self_).cmd_id == CMD_SEP {
        *pFlags = ECF_ISSEPARATOR as u32;
    } else {
        *pFlags = ECF_DEFAULT as u32;
    }
    0
}

unsafe extern "C" fn Cmd_EnumSubCommands(
    This: *mut IExplorerCommand,
    ppEnum: *mut *mut IEnumExplorerCommand,
) -> i32 {
    let self_: *mut KramCmd = This.cast::<KramCmd>();
    if ppEnum.is_null() {
        return -2147467261;
    }
    *ppEnum = ptr::null_mut::<IEnumExplorerCommand>();
    if (*self_).cmd_id != CMD_ROOT {
        return -2147467263;
    }
    create_enum(ppEnum)
}
static mut g_CmdVtbl: IExplorerCommandVtbl = IExplorerCommandVtbl {
    QueryInterface: Some(Cmd_QueryInterface),
    AddRef: Some(Cmd_AddRef),
    Release: Some(Cmd_Release),
    GetTitle: Some(Cmd_GetTitle),
    GetIcon: Some(Cmd_GetIcon),
    GetToolTip: Some(Cmd_GetToolTip),
    GetCanonicalName: Some(Cmd_GetCanonicalName),
    GetState: Some(Cmd_GetState),
    Invoke: Some(Cmd_Invoke),
    GetFlags: Some(Cmd_GetFlags),
    EnumSubCommands: Some(Cmd_EnumSubCommands),
};

unsafe fn create_cmd(cmd_id: i32) -> *mut KramCmd {
    let c: *mut KramCmd = calloc(1usize, size_of::<KramCmd>()).cast::<KramCmd>();
    if c.is_null() {
        return ptr::null_mut::<KramCmd>();
    }
    (*c).lpVtbl = &raw mut g_CmdVtbl;
    (*c).r#ref = 1;
    (*c).cmd_id = cmd_id;
    _InterlockedIncrement(&raw mut g_cDllRef);
    c
}

// --- KramEnum (IEnumExplorerCommand) ---
unsafe extern "C" fn Enum_QueryInterface(
    This: *mut IEnumExplorerCommand,
    riid: *mut _GUID,
    ppv: *mut *mut c_void,
) -> i32 {
    if ppv.is_null() {
        return -2147467261;
    }
    if memcmp(
        riid.cast::<c_void>(),
        &raw mut IID_IUnknown as *mut c_void,
        size_of::<_GUID>(),
    ) == 0
        || memcmp(
            riid.cast::<c_void>(),
            &raw mut IID_IEnumExplorerCommand as *mut c_void,
            size_of::<_GUID>(),
        ) == 0
    {
        *ppv = This.cast::<c_void>();
        ((*(*This).lpVtbl).AddRef).unwrap()(This);
        return 0;
    }
    *ppv = ptr::null_mut::<c_void>();
    -2147467262
}

unsafe extern "C" fn Enum_AddRef(This: *mut IEnumExplorerCommand) -> u32 {
    let self_: *mut KramEnum = This.cast::<KramEnum>();
    _InterlockedIncrement(&raw mut (*self_).r#ref) as u32
}

unsafe extern "C" fn Enum_Release(This: *mut IEnumExplorerCommand) -> u32 {
    let self_: *mut KramEnum = This.cast::<KramEnum>();
    let r: u32 = _InterlockedDecrement(&raw mut (*self_).r#ref) as u32;
    if r == 0u32 {
        for i in 0..CMD_CHILD_COUNT {
            if !(*(&raw mut (*self_).cmds as *mut *mut IExplorerCommand)
                .wrapping_offset(i as isize))
            .is_null()
            {
                ((*(**(&raw mut (*self_).cmds as *mut *mut IExplorerCommand)
                    .wrapping_offset(i as isize))
                .lpVtbl)
                    .Release)
                    .unwrap()(
                    *(&raw mut (*self_).cmds as *mut *mut IExplorerCommand)
                        .wrapping_offset(i as isize),
                );
            }
        }
        free(self_.cast::<c_void>());
        _InterlockedDecrement(&raw mut g_cDllRef);
    }
    r
}

unsafe extern "C" fn Enum_Next(
    This: *mut IEnumExplorerCommand,
    celt: u32,
    pUICommand: *mut *mut IExplorerCommand,
    pceltFetched: *mut u32,
) -> i32 {
    let self_: *mut KramEnum = This.cast::<KramEnum>();
    if pUICommand.is_null() {
        return -2147467261;
    }
    let mut fetched: u32 = 0;
    while fetched < celt && (*self_).index < CMD_CHILD_COUNT as u32 {
        let c: *mut IExplorerCommand = *(&raw mut (*self_).cmds as *mut *mut IExplorerCommand)
            .wrapping_add(
                ({
                    let before = (*self_).index;
                    (*self_).index += 1;
                    before
                }) as usize,
            );
        ((*(*c).lpVtbl).AddRef).unwrap()(c);
        *pUICommand.wrapping_add(
            ({
                let before = fetched;
                fetched += 1;
                before
            }) as usize,
        ) = c;
    }
    if !pceltFetched.is_null() {
        *pceltFetched = fetched;
    }
    if fetched == celt {
        0
    } else {
        1
    }
}

unsafe extern "C" fn Enum_Skip(This: *mut IEnumExplorerCommand, celt: u32) -> i32 {
    let self_: *mut KramEnum = This.cast::<KramEnum>();
    (*self_).index += celt;
    if (*self_).index > CMD_CHILD_COUNT as u32 {
        (*self_).index = CMD_CHILD_COUNT as u32;
        return 1;
    }
    0
}

unsafe extern "C" fn Enum_Reset(This: *mut IEnumExplorerCommand) -> i32 {
    let self_: *mut KramEnum = This.cast::<KramEnum>();
    (*self_).index = 0u32;
    0
}

unsafe extern "C" fn Enum_Clone(
    This: *mut IEnumExplorerCommand,
    ppenum: *mut *mut IEnumExplorerCommand,
) -> i32 {
    {
        let _ = This;
    };
    if ppenum.is_null() {
        return -2147467261;
    }
    *ppenum = ptr::null_mut::<IEnumExplorerCommand>();
    -2147467263
}
static mut g_EnumVtbl: IEnumExplorerCommandVtbl = IEnumExplorerCommandVtbl {
    QueryInterface: Some(Enum_QueryInterface),
    AddRef: Some(Enum_AddRef),
    Release: Some(Enum_Release),
    Next: Some(Enum_Next),
    Skip: Some(Enum_Skip),
    Reset: Some(Enum_Reset),
    Clone: Some(Enum_Clone),
};

unsafe fn create_enum(ppEnum: *mut *mut IEnumExplorerCommand) -> i32 {
    let e: *mut KramEnum = calloc(1usize, size_of::<KramEnum>()).cast::<KramEnum>();
    if e.is_null() {
        return -2147024882;
    }
    (*e).lpVtbl = &raw mut g_EnumVtbl;
    (*e).r#ref = 1;
    (*e).index = 0u32;
    _InterlockedIncrement(&raw mut g_cDllRef);
    static mut order: [i32; CMD_CHILD_COUNT as usize] = [
        CMD_OPEN,
        CMD_EXTRACT_DIALOG,
        CMD_EXTRACT_HERE,
        CMD_EXTRACT_FOLDER,
        CMD_TEST,
        CMD_CONVERT_KRM,
        CMD_SEP,
        CMD_ADD_DIALOG,
        CMD_ADD_KRM,
        CMD_ADD_ZIP,
        CMD_ADD_RAR,
        CMD_ADD_ARJ,
        CMD_ADD_ISO,
    ];
    for i in 0..CMD_CHILD_COUNT {
        *(&raw mut (*e).cmds as *mut *mut IExplorerCommand).wrapping_offset(i as isize) =
            create_cmd(*(&raw mut order as *mut i32).wrapping_offset(i as isize))
                .cast::<IExplorerCommand>();
        if (*(&raw mut (*e).cmds as *mut *mut IExplorerCommand).wrapping_offset(i as isize))
            .is_null()
        {
            ((*(*e.cast::<IEnumExplorerCommand>()).lpVtbl).Release).unwrap()(
                e.cast::<IEnumExplorerCommand>(),
            );
            return -2147024882;
        }
    }
    *ppEnum = e.cast::<IEnumExplorerCommand>();
    0
}
const DD_EXTRACT_HERE: i32 = 0;
const DD_EXTRACT_SUB: i32 = 1;
const DD_EXTRACT_DIALOG: i32 = 2;
const DD_CMD_COUNT: i32 = 3;

static mut k_dd_verbs_a: [*mut i8; 3] = [
    cstr!("kram_extract_here"),
    cstr!("kram_extract_sub"),
    cstr!("kram_extract_dlg"),
];
static mut k_dd_verbs_w: [*mut u16; 3] = [
    wide!("kram_extract_here"),
    wide!("kram_extract_sub"),
    wide!("kram_extract_dlg"),
];
static mut k_dd_help_w: [*mut u16; 3] = [
    wide!("Extract archive contents directly into this folder using KRAM"),
    wide!("Extract archive contents into a new subfolder here using KRAM"),
    wide!("Choose extraction options and extract using KRAM"),
];

unsafe fn dd_from_init(p: *mut IShellExtInit) -> *mut KramDragDrop {
    p.cast::<i8>()
        .wrapping_sub(core::mem::offset_of!(KramDragDrop, lpInitVtbl))
        .cast::<KramDragDrop>()
}

unsafe fn dd_from_menu(p: *mut IContextMenu) -> *mut KramDragDrop {
    p.cast::<i8>()
        .wrapping_sub(core::mem::offset_of!(KramDragDrop, lpMenuVtbl))
        .cast::<KramDragDrop>()
}

unsafe fn dd_clear_archives(self_: *mut KramDragDrop) {
    if !(*self_).archives.is_null() {
        {
            let mut i: u32 = 0;
            while i < (*self_).arc_count {
                free((*(*self_).archives.wrapping_add(i as usize)).cast::<c_void>());
                i += 1u32;
            }
        }
        free((*self_).archives as *mut c_void);
        (*self_).archives = ptr::null_mut::<*mut u16>();
    }
    (*self_).arc_count = 0u32;
    (*self_).arc_checked = 0u32;
    (*self_).dest_dir[0] = 0u16;
}

unsafe fn dd_escape_menu_text(src: *mut u16, dst: *mut u16, cap: usize, max_chars: usize) {
    if dst.is_null() || cap == 0usize {
        return;
    }
    let mut o: usize = 0;
    let mut seen: usize = 0;
    let slen: usize = wcslen(src);
    let trunc: bool = max_chars > 4usize && slen > max_chars;
    let limit: usize = if trunc { max_chars - 3usize } else { slen };
    {
        let mut i: usize = 0;
        'cycle1: while i < limit && *src.wrapping_add(i) != 0 && o + 2usize < cap {
            if *src.wrapping_add(i) as i32 == b'&' as u16 as i32 {
                if o + 3usize >= cap {
                    break 'cycle1;
                }
                *dst.wrapping_add({
                    let before = o;
                    o += 1;
                    before
                }) = b'&' as u16;
                *dst.wrapping_add({
                    let before = o;
                    o += 1;
                    before
                }) = b'&' as u16;
            } else {
                *dst.wrapping_add({
                    let before = o;
                    o += 1;
                    before
                }) = *src.wrapping_add(i);
            }
            seen += 1usize;
            i += 1usize;
        }
    }
    if trunc && seen == limit && o + 4usize <= cap {
        *dst.wrapping_add({
            let before = o;
            o += 1;
            before
        }) = b'.' as u16;
        *dst.wrapping_add({
            let before = o;
            o += 1;
            before
        }) = b'.' as u16;
        *dst.wrapping_add({
            let before = o;
            o += 1;
            before
        }) = b'.' as u16;
    }
    *dst.wrapping_add(o) = 0u16;
}

// Append a Windows CommandLineToArgvW-safe quoted argument (handles drive roots like C:\)
unsafe fn dd_append_quoted_arg(buf: *mut u16, cap: usize, pos: *mut usize, arg: *mut u16) -> bool {
    let mut p: usize = *pos;
    if p + 4usize >= cap {
        return false;
    }
    *buf.wrapping_add({
        let before = p;
        p += 1;
        before
    }) = b' ' as u16;
    *buf.wrapping_add({
        let before = p;
        p += 1;
        before
    }) = b'"' as u16;
    let mut bs: usize = 0;
    {
        let mut s: *mut u16 = arg;
        while *s != 0 {
            if *s as i32 == b'\\' as u16 as i32 {
                bs += 1usize;
            } else if *s as i32 == b'"' as u16 as i32 {
                if p + bs * 2usize + 2usize >= cap {
                    return false;
                }
                {
                    let mut k: usize = 0;
                    while k < bs * 2usize + 1usize {
                        *buf.wrapping_add({
                            let before = p;
                            p += 1;
                            before
                        }) = b'\\' as u16;
                        k += 1usize;
                    }
                }
                *buf.wrapping_add({
                    let before = p;
                    p += 1;
                    before
                }) = b'"' as u16;
                bs = 0usize;
            } else {
                if p + bs + 1usize >= cap {
                    return false;
                }
                {
                    let mut k: usize = 0;
                    while k < bs {
                        *buf.wrapping_add({
                            let before = p;
                            p += 1;
                            before
                        }) = b'\\' as u16;
                        k += 1usize;
                    }
                }
                *buf.wrapping_add({
                    let before = p;
                    p += 1;
                    before
                }) = *s;
                bs = 0usize;
            }
            s = s.wrapping_add(1);
        }
    }
    if p + bs * 2usize + 2usize >= cap {
        return false;
    }
    {
        let mut k: usize = 0;
        while k < bs * 2usize {
            *buf.wrapping_add({
                let before = p;
                p += 1;
                before
            }) = b'\\' as u16;
            k += 1usize;
        }
    }
    *buf.wrapping_add({
        let before = p;
        p += 1;
        before
    }) = b'"' as u16;
    *buf.wrapping_add(p) = 0u16;
    *pos = p;
    true
}

// Convert an embedded desktop icon resource into a 32-bit PARGB menu bitmap.
unsafe fn dd_load_icon_pargb(exe_path: *mut u16, res_id: u16, mut sz: i32) -> *mut HBITMAP__ {
    if sz < 12 {
        sz = 16;
    }
    let hm: *mut HINSTANCE__ = LoadLibraryExW(exe_path, ptr::null_mut::<c_void>(), (2 | 32) as u32);
    if hm.is_null() {
        return ptr::null_mut::<HBITMAP__>();
    }
    let hi: *mut HICON__ =
        LoadImageW(hm, res_id as usize as *mut u16, 1u32, sz, sz, 0u32).cast::<HICON__>();
    FreeLibrary(hm);
    if hi.is_null() {
        return ptr::null_mut::<HBITMAP__>();
    }
    let mut bmi: tagBITMAPINFO = unsafe { core::mem::zeroed() };
    memset(&raw mut bmi as *mut c_void, 0, size_of::<tagBITMAPINFO>());
    bmi.bmiHeader.biSize = size_of::<tagBITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = sz;
    bmi.bmiHeader.biHeight = -sz;
    // top-down
    bmi.bmiHeader.biPlanes = 1u16;
    bmi.bmiHeader.biBitCount = 32u16;
    bmi.bmiHeader.biCompression = 0u32;
    let mut bits: *mut u32 = ptr::null_mut::<u32>();
    let hscr: *mut HDC__ = GetDC(ptr::null_mut::<HWND__>());
    let hbmp: *mut HBITMAP__ = CreateDIBSection(
        hscr,
        &raw mut bmi,
        0u32,
        &raw mut bits as *mut *mut c_void,
        ptr::null_mut::<c_void>(),
        0u32,
    );
    if hbmp.is_null() || bits.is_null() {
        if !hscr.is_null() {
            ReleaseDC(ptr::null_mut::<HWND__>(), hscr);
        }
        if !hbmp.is_null() {
            DeleteObject(hbmp.cast::<c_void>());
        }
        DestroyIcon(hi);
        return ptr::null_mut::<HBITMAP__>();
    }
    let npix: usize = sz as usize * sz as usize;
    memset(
        bits.cast::<c_void>(),
        0,
        (npix as u64 * size_of::<u32>() as u64) as usize,
    );
    let mut copied_argb: bool = false;
    let mut ii: _ICONINFO = unsafe { core::mem::zeroed() };
    memset(&raw mut ii as *mut c_void, 0, size_of::<_ICONINFO>());
    if GetIconInfo(hi, &raw mut ii) != 0 {
        if !ii.hbmColor.is_null() {
            let mut bm: tagBITMAP = unsafe { core::mem::zeroed() };
            memset(&raw mut bm as *mut c_void, 0, size_of::<tagBITMAP>());
            if GetObjectW(
                ii.hbmColor.cast::<c_void>(),
                size_of::<tagBITMAP>() as i32,
                &raw mut bm as *mut c_void,
            ) as usize
                == size_of::<tagBITMAP>()
                && bm.bmWidth == sz
                && bm.bmHeight == sz
                && GetDIBits(
                    hscr,
                    ii.hbmColor,
                    0u32,
                    sz as u32,
                    bits.cast::<c_void>(),
                    &raw mut bmi,
                    0u32,
                ) == sz
            {
                let mut has_alpha: bool = false;
                'cycle1: for i in 0..npix {
                    if *bits.wrapping_add(i) >> 24 != 0u32 {
                        has_alpha = true;
                        break 'cycle1;
                    }
                }
                if has_alpha {
                    for i in 0..npix {
                        let p: u32 = *bits.wrapping_add(i);
                        let a: u32 = p >> 24 & 255u32;
                        let r: u32 = ((p >> 16 & 255u32) * a + 127u32) / 255u32;
                        let g: u32 = ((p >> 8 & 255u32) * a + 127u32) / 255u32;
                        let b: u32 = ((p & 255u32) * a + 127u32) / 255u32;
                        *bits.wrapping_add(i) = a << 24 | r << 16 | g << 8 | b;
                    }
                    copied_argb = true;
                }
            }
        }
        if !ii.hbmColor.is_null() {
            DeleteObject(ii.hbmColor.cast::<c_void>());
        }
        if !ii.hbmMask.is_null() {
            DeleteObject(ii.hbmMask.cast::<c_void>());
        }
    }
    if !copied_argb {
        let hmem: *mut HDC__ = CreateCompatibleDC(hscr);
        if !hmem.is_null() {
            let old: *mut c_void = SelectObject(hmem, hbmp.cast::<c_void>());
            DrawIconEx(
                hmem,
                0,
                0,
                hi,
                sz,
                sz,
                0u32,
                ptr::null_mut::<HBRUSH__>(),
                3u32,
            );
            SelectObject(hmem, old);
            DeleteDC(hmem);
        }
    }
    if !hscr.is_null() {
        ReleaseDC(ptr::null_mut::<HWND__>(), hscr);
    }
    DestroyIcon(hi);
    hbmp
}

unsafe fn dd_menu_item_is_sep(hmenu: *mut HMENU__, pos: u32) -> bool {
    let mut mii: tagMENUITEMINFOW = unsafe { core::mem::zeroed() };
    memset(
        &raw mut mii as *mut c_void,
        0,
        size_of::<tagMENUITEMINFOW>(),
    );
    mii.cbSize = size_of::<tagMENUITEMINFOW>() as u32;
    mii.fMask = 256u32;
    if GetMenuItemInfoW(hmenu, pos, 1, &raw mut mii) == 0 {
        return false;
    }
    mii.fType & 2048u32 != 0u32
}

unsafe fn dd_qi_common(self_: *mut KramDragDrop, riid: *mut _GUID, ppv: *mut *mut c_void) -> i32 {
    if ppv.is_null() {
        return -2147467261;
    }
    if memcmp(
        riid.cast::<c_void>(),
        &raw mut IID_IUnknown as *mut c_void,
        size_of::<_GUID>(),
    ) == 0
        || memcmp(
            riid.cast::<c_void>(),
            &raw mut IID_IShellExtInit as *mut c_void,
            size_of::<_GUID>(),
        ) == 0
    {
        *ppv = &raw mut (*self_).lpInitVtbl as *mut c_void;
        _InterlockedIncrement(&raw mut (*self_).r#ref);
        return 0;
    }
    if memcmp(
        riid.cast::<c_void>(),
        &raw mut IID_IContextMenu as *mut c_void,
        size_of::<_GUID>(),
    ) == 0
    {
        *ppv = &raw mut (*self_).lpMenuVtbl as *mut c_void;
        _InterlockedIncrement(&raw mut (*self_).r#ref);
        return 0;
    }
    *ppv = ptr::null_mut::<c_void>();
    -2147467262
}

unsafe fn dd_addref_common(self_: *mut KramDragDrop) -> u32 {
    _InterlockedIncrement(&raw mut (*self_).r#ref) as u32
}

unsafe fn dd_release_common(self_: *mut KramDragDrop) -> u32 {
    let r: u32 = _InterlockedDecrement(&raw mut (*self_).r#ref) as u32;
    if r == 0u32 {
        dd_clear_archives(self_);
        if !(*self_).hbmp_app.is_null() {
            DeleteObject((*self_).hbmp_app);
        }
        free(self_.cast::<c_void>());
        _InterlockedDecrement(&raw mut g_cDllRef);
    }
    r
}

// --- IShellExtInit ---
unsafe extern "C" fn DDInit_QueryInterface(
    This: *mut IShellExtInit,
    riid: *mut _GUID,
    ppv: *mut *mut c_void,
) -> i32 {
    dd_qi_common(dd_from_init(This), riid, ppv)
}

unsafe extern "C" fn DDInit_AddRef(This: *mut IShellExtInit) -> u32 {
    dd_addref_common(dd_from_init(This))
}

unsafe extern "C" fn DDInit_Release(This: *mut IShellExtInit) -> u32 {
    dd_release_common(dd_from_init(This))
}

unsafe extern "C" fn DDInit_Initialize(
    This: *mut IShellExtInit,
    pidlFolder: *mut _ITEMIDLIST,
    pdtobj: *mut IDataObject,
    hkeyProgID: *mut HKEY__,
) -> i32 {
    {
        let _ = hkeyProgID;
    };
    let self_: *mut KramDragDrop = dd_from_init(This);
    dd_clear_archives(self_);
    if pidlFolder.is_null() || pdtobj.is_null() {
        return -2147024809;
    }
    if SHGetPathFromIDListW(pidlFolder, &raw mut (*self_).dest_dir as *mut u16) == 0
        || (*self_).dest_dir[0] == 0
    {
        (*self_).dest_dir[0] = 0u16;
        return -2147467259;
    }
    let mut dl: usize = wcslen(&raw mut (*self_).dest_dir as *mut u16);
    while dl > 3usize
        && *(&raw mut (*self_).dest_dir as *mut u16).wrapping_add(dl - 1usize) as i32
            == b'\\' as u16 as i32
    {
        *(&raw mut (*self_).dest_dir as *mut u16).wrapping_add({
            dl -= 1;
            dl
        }) = 0u16;
    }
    let dattr: u32 = GetFileAttributesW(&raw mut (*self_).dest_dir as *mut u16);
    if dattr == u32::MAX || dattr & 16u32 == 0u32 {
        (*self_).dest_dir[0] = 0u16;
        return -2147467259;
    }
    let mut fmt: tagFORMATETC = tagFORMATETC {
        cfFormat: 15u16,
        ptd: ptr::null_mut::<tagDVTARGETDEVICE>(),
        dwAspect: DVASPECT_CONTENT as u32,
        lindex: -1,
        tymed: TYMED_HGLOBAL as u32,
    };
    let mut stg: tagSTGMEDIUM = unsafe { core::mem::zeroed() };
    memset(&raw mut stg as *mut c_void, 0, size_of::<tagSTGMEDIUM>());
    let mut hr: i32 = ((*(*pdtobj).lpVtbl).GetData).unwrap()(pdtobj, &raw mut fmt, &raw mut stg);
    if hr < 0 {
        return hr;
    }
    let hdrop: *mut HDROP__ = stg.anon.hGlobal.cast::<HDROP__>();
    let total: u32 = if !hdrop.is_null() {
        DragQueryFileW(hdrop, u32::MAX, ptr::null_mut::<u16>(), 0u32)
    } else {
        0u32
    };
    if total > 0u32 {
        (*self_).archives = calloc(total as usize, size_of::<*mut u16>()).cast::<*mut u16>();
        if !(*self_).archives.is_null() {
            let all: bool = each_dropped_path(hdrop, total, |name| {
                let path: *mut u16 = name.as_ptr().cast_mut();
                // Look at the name first. Most files need no visit to the disk.
                if !is_archive_path(path) {
                    return true;
                }
                // A folder can be named like an archive. The menu reads the same
                // from two archives on, so the others can wait for the click.
                if (*self_).arc_checked < 2u32 {
                    if is_folder(path) {
                        return true;
                    }
                    (*self_).arc_checked += 1u32;
                }
                let copy: *mut u16 = malloc(size_of_val(name)).cast::<u16>();
                if copy.is_null() {
                    hr = -2147024882;
                    return false;
                }
                memcpy(
                    copy.cast::<c_void>(),
                    path.cast::<c_void>(),
                    size_of_val(name),
                );
                *(*self_).archives.wrapping_add((*self_).arc_count as usize) = copy;
                (*self_).arc_count += 1u32;
                true
            });
            if !all && hr >= 0 {
                hr = -2147467259;
            }
        }
    }
    ReleaseStgMedium(&raw mut stg);
    if hr < 0 {
        dd_clear_archives(self_);
        return hr;
    }
    if (*self_).arc_count == 0u32 {
        dd_clear_archives(self_);
        return 1;
    }
    0
}
static mut g_DDInitVtbl: IShellExtInitVtbl = IShellExtInitVtbl {
    QueryInterface: Some(DDInit_QueryInterface),
    AddRef: Some(DDInit_AddRef),
    Release: Some(DDInit_Release),
    Initialize: Some(DDInit_Initialize),
};

// --- IContextMenu ---
unsafe extern "C" fn DDMenu_QueryInterface(
    This: *mut IContextMenu,
    riid: *mut _GUID,
    ppv: *mut *mut c_void,
) -> i32 {
    dd_qi_common(dd_from_menu(This), riid, ppv)
}

unsafe extern "C" fn DDMenu_AddRef(This: *mut IContextMenu) -> u32 {
    dd_addref_common(dd_from_menu(This))
}

unsafe extern "C" fn DDMenu_Release(This: *mut IContextMenu) -> u32 {
    dd_release_common(dd_from_menu(This))
}

unsafe extern "C" fn DDMenu_QueryContextMenu(
    This: *mut IContextMenu,
    hmenu: *mut HMENU__,
    mut indexMenu: u32,
    idCmdFirst: u32,
    idCmdLast: u32,
    uFlags: u32,
) -> i32 {
    let self_: *mut KramDragDrop = dd_from_menu(This);
    if hmenu.is_null() || uFlags & 1u32 != 0 {
        return 0;
    }
    if (*self_).arc_count == 0u32 || (*self_).dest_dir[0] == 0 {
        return 0;
    }
    if idCmdLast < idCmdFirst || idCmdLast - idCmdFirst + 1u32 < DD_CMD_COUNT as u32 {
        return 0;
    }
    if (*self_).hbmp_app.is_null() {
        let mut exe: [u16; 520] = [0; 520];
        get_kramgui_path(exe.as_mut_ptr(), (MAX_PATH * 2) as usize);
        let mut sz: i32 = GetSystemMetrics(49);
        if sz < 16 {
            sz = 16;
        }
        // Resource ID 1 = kram.ico in kram.rc
        (*self_).hbmp_app = dd_load_icon_pargb(exe.as_mut_ptr(), 1u16, sz);
    }
    let mut cur_cnt: i32 = GetMenuItemCount(hmenu);
    if cur_cnt < 0 {
        cur_cnt = 0;
    }
    if indexMenu > cur_cnt as u32 {
        indexMenu = cur_cnt as u32;
    }
    let sep_before: bool = indexMenu > 0u32 && !dd_menu_item_is_sep(hmenu, indexMenu - 1u32);
    let sep_after: bool = indexMenu < cur_cnt as u32 && !dd_menu_item_is_sep(hmenu, indexMenu);
    let mut pos: u32 = indexMenu;
    if sep_before {
        let mut sep: tagMENUITEMINFOW = unsafe { core::mem::zeroed() };
        memset(
            &raw mut sep as *mut c_void,
            0,
            size_of::<tagMENUITEMINFOW>(),
        );
        sep.cbSize = size_of::<tagMENUITEMINFOW>() as u32;
        sep.fMask = 256u32;
        sep.fType = 2048u32;
        InsertMenuItemW(
            hmenu,
            {
                let before = pos;
                pos += 1;
                before
            },
            1,
            &raw mut sep,
        );
    }
    let mut sub_lbl: [u16; 256] = [0; 256];
    if (*self_).arc_count == 1u32 {
        let mut base: *mut u16 = wcsrchr(*(*self_).archives, b'\\' as u16);
        base = if !base.is_null() {
            base.wrapping_add(1)
        } else {
            *(*self_).archives
        };
        let mut stem: [u16; 260] = [0; 260];
        wcsncpy(stem.as_mut_ptr(), base, 259usize);
        stem[259] = 0u16;
        let dot: *mut u16 = wcsrchr(stem.as_mut_ptr(), b'.' as u16);
        if !dot.is_null() && dot > stem.as_mut_ptr() {
            *dot = 0u16;
        }
        let mut esc: [u16; 160] = [0; 160];
        dd_escape_menu_text(stem.as_mut_ptr(), esc.as_mut_ptr(), 160usize, 44usize);
        let _ = swprintf!(
            &raw mut sub_lbl as *mut u16,
            256usize,
            wide!("Extract to \"%s\\\" with KRAM"),
            &raw mut esc as *mut u16
        );
    } else {
        let _ = swprintf!(
            &raw mut sub_lbl as *mut u16,
            256usize,
            wide!("Extract each to subfolder\\ with KRAM")
        );
    }
    let mut labels: [*mut u16; 3] = [
        wide!("Extract here with KRAM"),
        sub_lbl.as_mut_ptr(),
        wide!("Extract files with KRAM..."),
    ];
    for i in 0u32..DD_CMD_COUNT as u32 {
        let mut mii: tagMENUITEMINFOW = unsafe { core::mem::zeroed() };
        memset(
            &raw mut mii as *mut c_void,
            0,
            size_of::<tagMENUITEMINFOW>(),
        );
        mii.cbSize = size_of::<tagMENUITEMINFOW>() as u32;
        mii.fMask = (2 | 64 | (if !(*self_).hbmp_app.is_null() { 128 } else { 0 })) as u32;
        mii.wID = idCmdFirst + i;
        mii.dwTypeData = *(&raw mut labels as *mut *mut u16).wrapping_add(i as usize);
        mii.hbmpItem = (*self_).hbmp_app;
        InsertMenuItemW(
            hmenu,
            {
                let before = pos;
                pos += 1;
                before
            },
            1,
            &raw mut mii,
        );
    }
    if sep_after {
        let mut sep: tagMENUITEMINFOW = unsafe { core::mem::zeroed() };
        memset(
            &raw mut sep as *mut c_void,
            0,
            size_of::<tagMENUITEMINFOW>(),
        );
        sep.cbSize = size_of::<tagMENUITEMINFOW>() as u32;
        sep.fMask = 256u32;
        sep.fType = 2048u32;
        InsertMenuItemW(
            hmenu,
            {
                let before = pos;
                pos += 1;
                before
            },
            1,
            &raw mut sep,
        );
    }
    DD_CMD_COUNT
}

unsafe extern "C" fn DDMenu_InvokeCommand(
    This: *mut IContextMenu,
    pici: *mut _CMINVOKECOMMANDINFO,
) -> i32 {
    let self_: *mut KramDragDrop = dd_from_menu(This);
    if pici.is_null() {
        return -2147024809;
    }
    if (*self_).arc_count == 0u32 || (*self_).dest_dir[0] == 0 {
        return -2147467259;
    }
    let mut cmd: i32 = -1;
    let is_unicode: bool = (*pici).cbSize as usize >= size_of::<_CMINVOKECOMMANDINFOEX>()
        && (*pici).fMask & 16384u32 != 0u32;
    if is_unicode && !((*pici.cast::<_CMINVOKECOMMANDINFOEX>()).lpVerbW as usize >> 16 == 0usize) {
        let vw: *mut u16 = (*pici.cast::<_CMINVOKECOMMANDINFOEX>()).lpVerbW;
        'cycle1: for i in 0..DD_CMD_COUNT {
            if _wcsicmp(
                vw,
                *(&raw mut k_dd_verbs_w as *mut *mut u16).wrapping_offset(i as isize),
            ) == 0
            {
                cmd = i;
                break 'cycle1;
            }
        }
    } else if !((*pici).lpVerb as usize >> 16 == 0usize) {
        'cycle2: for i in 0..DD_CMD_COUNT {
            if _stricmp(
                (*pici).lpVerb,
                *(&raw mut k_dd_verbs_a as *mut *mut i8).wrapping_offset(i as isize),
            ) == 0
            {
                cmd = i;
                break 'cycle2;
            }
        }
    } else {
        let id: u32 = ((*pici).lpVerb as usize & 65535usize) as u16 as u32;
        if id < DD_CMD_COUNT as u32 {
            cmd = id as i32;
        }
    }
    if cmd < 0 {
        return -2147024809;
    }
    let flag: *mut u16 = if cmd == DD_EXTRACT_HERE {
        wide!("--extract-here")
    } else {
        if cmd == DD_EXTRACT_SUB {
            wide!("--extract-folder")
        } else {
            wide!("--extract-dialog")
        }
    };
    let mut exe: [u16; 520] = [0; 520];
    get_kramgui_path(exe.as_mut_ptr(), (MAX_PATH * 2) as usize);
    let cap: usize = 32760;
    let cmdline: *mut u16 = calloc(cap, size_of::<u16>()).cast::<u16>();
    if cmdline.is_null() {
        return -2147024882;
    }
    let mut pos: usize = swprintf!(
        cmdline,
        cap,
        wide!("\"%s\" %s --dest"),
        &raw mut exe as *mut u16,
        flag
    ) as usize;
    if !dd_append_quoted_arg(
        cmdline,
        cap,
        &raw mut pos,
        &raw mut (*self_).dest_dir as *mut u16,
    ) {
        free(cmdline.cast::<c_void>());
        return -2147467259;
    }
    let count: u32 = if cmd == DD_EXTRACT_DIALOG {
        1u32
    } else {
        (*self_).arc_count
    };
    let mut names: PathList = PathList::new();
    for i in 0u32..count {
        names.add(*(*self_).archives.wrapping_add(i as usize));
    }
    // Each path takes a space and two quotes on a command line. If that is too
    // long, pass all of them in shared memory. KRAM leaves out folders then, so
    // Explorer never waits for the disk here.
    if pos + names.len + 2 * count as usize + 1 >= cap
        && names.count == count
        && names.start(exe.as_mut_ptr(), cmdline, cap, pos)
    {
        free(cmdline.cast::<c_void>());
        return 0;
    }
    let mut added: u32 = 0;
    'cycle3: for i in 0u32..count {
        let path: *mut u16 = *(*self_).archives.wrapping_add(i as usize);
        // Leave out folders among the names the menu did not have to check.
        let skip: bool = i >= (*self_).arc_checked && is_folder(path);
        if !skip && !dd_append_quoted_arg(cmdline, cap, &raw mut pos, path) {
            break 'cycle3;
        }
        added += 1u32;
    }
    if added != count {
        MessageBoxW(
            ptr::null_mut::<HWND__>(),
            wide!("Too many paths for Windows to pass at once. Select fewer archives."),
            wide!("KRAM"),
            16u32,
        );
        free(cmdline.cast::<c_void>());
        return -2147467259;
    }
    let mut si: _STARTUPINFOW = unsafe { core::mem::zeroed() };
    memset(&raw mut si as *mut c_void, 0, size_of::<_STARTUPINFOW>());
    si.cb = size_of::<_STARTUPINFOW>() as u32;
    let mut pi: _PROCESS_INFORMATION = unsafe { core::mem::zeroed() };
    memset(
        &raw mut pi as *mut c_void,
        0,
        size_of::<_PROCESS_INFORMATION>(),
    );
    let ok: i32 = CreateProcessW(
        exe.as_mut_ptr(),
        cmdline,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        0,
        CREATE_NO_WINDOW,
        ptr::null_mut::<c_void>(),
        ptr::null_mut::<u16>(),
        &raw mut si,
        &raw mut pi,
    );
    free(cmdline.cast::<c_void>());
    if ok == 0 {
        return HRESULT_FROM_WIN32(GetLastError());
    }
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    0
}

unsafe extern "C" fn DDMenu_GetCommandString(
    This: *mut IContextMenu,
    idCmd: usize,
    uType: u32,
    pReserved: *mut u32,
    pszName: *mut i8,
    cchMax: u32,
) -> i32 {
    {
        let _ = This;
    };
    {
        let _ = pReserved;
    };
    if idCmd >= DD_CMD_COUNT as usize {
        return -2147024809;
    }
    if uType == 2u32 || uType == 6u32 {
        return 0;
    }
    if pszName.is_null() || cchMax == 0u32 {
        return -2147024809;
    }
    match uType {
        0u32 => {
            snprintf!(
                pszName,
                cchMax as usize,
                cstr!("%s"),
                *(&raw mut k_dd_verbs_a as *mut *mut i8).wrapping_add(idCmd)
            );
            0
        }
        4u32 => {
            wcsncpy(
                pszName.cast::<u16>(),
                *(&raw mut k_dd_verbs_w as *mut *mut u16).wrapping_add(idCmd),
                (cchMax - 1u32) as usize,
            );
            *pszName.cast::<u16>().wrapping_add((cchMax - 1u32) as usize) = 0u16;
            0
        }
        1u32 => {
            WideCharToMultiByte(
                0u32,
                0u32,
                *(&raw mut k_dd_help_w as *mut *mut u16).wrapping_add(idCmd),
                -1,
                pszName,
                cchMax as i32,
                ptr::null_mut::<i8>(),
                ptr::null_mut::<i32>(),
            );
            *pszName.wrapping_add((cchMax - 1u32) as usize) = 0i8;
            0
        }
        5u32 => {
            wcsncpy(
                pszName.cast::<u16>(),
                *(&raw mut k_dd_help_w as *mut *mut u16).wrapping_add(idCmd),
                (cchMax - 1u32) as usize,
            );
            *pszName.cast::<u16>().wrapping_add((cchMax - 1u32) as usize) = 0u16;
            0
        }
        _ => -2147467263,
    }
}
static mut g_DDMenuVtbl: IContextMenuVtbl = IContextMenuVtbl {
    QueryInterface: Some(DDMenu_QueryInterface),
    AddRef: Some(DDMenu_AddRef),
    Release: Some(DDMenu_Release),
    QueryContextMenu: Some(DDMenu_QueryContextMenu),
    InvokeCommand: Some(DDMenu_InvokeCommand),
    GetCommandString: Some(DDMenu_GetCommandString),
};

unsafe fn create_drag_drop() -> *mut KramDragDrop {
    let d: *mut KramDragDrop = calloc(1usize, size_of::<KramDragDrop>()).cast::<KramDragDrop>();
    if d.is_null() {
        return ptr::null_mut::<KramDragDrop>();
    }
    (*d).lpInitVtbl = &raw mut g_DDInitVtbl;
    (*d).lpMenuVtbl = &raw mut g_DDMenuVtbl;
    (*d).r#ref = 1;
    _InterlockedIncrement(&raw mut g_cDllRef);
    d
}
const FAC_KIND_EXPLORER_CMD: i32 = 0;
const FAC_KIND_DRAG_DROP: i32 = 1;

unsafe extern "C" fn Fac_QueryInterface(
    This: *mut IClassFactory,
    riid: *mut _GUID,
    ppv: *mut *mut c_void,
) -> i32 {
    if ppv.is_null() {
        return -2147467261;
    }
    if memcmp(
        riid.cast::<c_void>(),
        &raw mut IID_IUnknown as *mut c_void,
        size_of::<_GUID>(),
    ) == 0
        || memcmp(
            riid.cast::<c_void>(),
            &raw mut IID_IClassFactory as *mut c_void,
            size_of::<_GUID>(),
        ) == 0
    {
        *ppv = This.cast::<c_void>();
        ((*(*This).lpVtbl).AddRef).unwrap()(This);
        return 0;
    }
    *ppv = ptr::null_mut::<c_void>();
    -2147467262
}

unsafe extern "C" fn Fac_AddRef(This: *mut IClassFactory) -> u32 {
    _InterlockedIncrement(&raw mut (*This.cast::<KramFactory>()).r#ref) as u32
}

unsafe extern "C" fn Fac_Release(This: *mut IClassFactory) -> u32 {
    let f: *mut KramFactory = This.cast::<KramFactory>();
    let r: u32 = _InterlockedDecrement(&raw mut (*f).r#ref) as u32;
    if r == 0u32 {
        free(f.cast::<c_void>());
        _InterlockedDecrement(&raw mut g_cDllRef);
    }
    r
}

unsafe extern "C" fn Fac_CreateInstance(
    This: *mut IClassFactory,
    pUnkOuter: *mut IUnknown,
    riid: *mut _GUID,
    ppv: *mut *mut c_void,
) -> i32 {
    let f: *mut KramFactory = This.cast::<KramFactory>();
    if ppv.is_null() {
        return -2147467261;
    }
    *ppv = ptr::null_mut::<c_void>();
    if !pUnkOuter.is_null() {
        return -2147221232;
    }
    if (*f).kind == FAC_KIND_DRAG_DROP {
        let dd: *mut KramDragDrop = create_drag_drop();
        if dd.is_null() {
            return -2147024882;
        }
        let hr: i32 = dd_qi_common(dd, riid, ppv);
        dd_release_common(dd);
        return hr;
    }
    let cmd: *mut KramCmd = create_cmd(CMD_ROOT);
    if cmd.is_null() {
        return -2147024882;
    }
    let hr: i32 = ((*(*cmd.cast::<IExplorerCommand>()).lpVtbl).QueryInterface).unwrap()(
        cmd.cast::<IExplorerCommand>(),
        riid,
        ppv,
    );
    ((*(*cmd.cast::<IExplorerCommand>()).lpVtbl).Release).unwrap()(cmd.cast::<IExplorerCommand>());
    hr
}

unsafe extern "C" fn Fac_LockServer(This: *mut IClassFactory, fLock: i32) -> i32 {
    {
        let _ = This;
    };
    if fLock != 0 {
        _InterlockedIncrement(&raw mut g_cDllRef);
    } else {
        _InterlockedDecrement(&raw mut g_cDllRef);
    }
    0
}
static mut g_FacVtbl: IClassFactoryVtbl = IClassFactoryVtbl {
    QueryInterface: Some(Fac_QueryInterface),
    AddRef: Some(Fac_AddRef),
    Release: Some(Fac_Release),
    CreateInstance: Some(Fac_CreateInstance),
    LockServer: Some(Fac_LockServer),
};

#[no_mangle]
pub unsafe extern "C" fn DllGetClassObject(
    rclsid: *mut _GUID,
    riid: *mut _GUID,
    ppv: *mut *mut c_void,
) -> i32 {
    if ppv.is_null() {
        return -2147467261;
    }
    *ppv = ptr::null_mut::<c_void>();
    let mut kind: i32 = -1;
    if memcmp(
        rclsid.cast::<c_void>(),
        &raw mut CLSID_KramExplorerCommand as *mut c_void,
        size_of::<_GUID>(),
    ) == 0
    {
        kind = FAC_KIND_EXPLORER_CMD;
    } else if memcmp(
        rclsid.cast::<c_void>(),
        &raw mut CLSID_KramDragDropHandler as *mut c_void,
        size_of::<_GUID>(),
    ) == 0
    {
        kind = FAC_KIND_DRAG_DROP;
    } else {
        return -2147221231;
    }
    let f: *mut KramFactory = calloc(1usize, size_of::<KramFactory>()).cast::<KramFactory>();
    if f.is_null() {
        return -2147024882;
    }
    (*f).lpVtbl = &raw mut g_FacVtbl;
    (*f).r#ref = 1;
    (*f).kind = kind;
    _InterlockedIncrement(&raw mut g_cDllRef);
    let hr: i32 = ((*(*f.cast::<IClassFactory>()).lpVtbl).QueryInterface).unwrap()(
        f.cast::<IClassFactory>(),
        riid,
        ppv,
    );
    ((*(*f.cast::<IClassFactory>()).lpVtbl).Release).unwrap()(f.cast::<IClassFactory>());
    hr
}

#[no_mangle]
pub unsafe extern "C" fn DllCanUnloadNow() -> i32 {
    if g_cDllRef == 0 {
        0
    } else {
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn DllMain(
    hinst: *mut HINSTANCE__,
    reason: u32,
    reserved: *mut c_void,
) -> i32 {
    {
        let _ = reserved;
    };
    if reason == 1u32 {
        g_hModule = hinst;
        DisableThreadLibraryCalls(hinst);
    }
    1
}
