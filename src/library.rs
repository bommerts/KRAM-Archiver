#![no_std]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
#![allow(dead_code, unused_imports, unused_assignments, unused_macros)]

include!("engine.rs");
mod bench;
use bench::*;

// Keep Rust slices on this side of the ABI.
#[allow(clippy::too_many_arguments)]
unsafe fn kram_pack_paths(
    paths: *const *mut i8,
    count: usize,
    output: *mut i8,
    format: i32,
    mode: i32,
    options: *mut KramNeuralOpts,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    if paths.is_null() || count == 0 || count > 500_000 {
        return false;
    }
    let paths = core::slice::from_raw_parts(paths, count);
    kram_arc_pack_multi(paths, output, format, mode, options, stats, quiet)
}

mod exports {
    use super::*;
    macro_rules! engine_api {
        ($(fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*) => {
            $(
                #[no_mangle]
                pub unsafe extern "C" fn $name($($arg: $ty),*) $(-> $ret)? {
                    super::$name($($arg),*)
                }
            )*
        };
    }
    include!("engine_api.rs");
}
