#![no_std]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
#![allow(dead_code, unused_imports, unused_assignments, unused_macros)]
#![no_main]

#[cfg(not(feature = "standalone"))]
include!("client.rs");
#[cfg(feature = "standalone")]
include!("engine.rs");
include!("gui.rs");

#[no_mangle]
unsafe extern "C" fn WinMain(
    instance: *mut HINSTANCE__,
    _: *mut HINSTANCE__,
    _: *mut i8,
    show: i32,
) -> i32 {
    SetDefaultDllDirectories(0x800 | 0x400); // see wmain in cli.rs
    let mut argc = 0;
    let argv = CommandLineToArgvW(GetCommandLineW(), &mut argc);
    if argv.is_null() {
        return 1;
    }
    let result = run_desktop(instance, show, argc, argv, false);
    LocalFree(argv.cast());
    result
}
