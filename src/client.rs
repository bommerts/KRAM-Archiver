// Keep argument handling, the native desktop and their local buffers in
// the executables. The Windows loader resolves archive operations once.
extern crate alloc;
mod heap;
const VERSION: *mut i8 = concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr() as *mut i8;
include!("runtime.rs");
mod types;
use types::*;
mod detector;
use detector::*;
mod util;
use util::{
    buf_append, buf_free, buf_init, buf_init_cap, buf_push, buf_reserve, kram_mkdir_new,
    kram_now_sec, kram_open_read, kram_read_file, kram_rmdir_empty, kram_wpath, ReadHandle,
};

macro_rules! engine_api {
    ($(fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*) => {
        #[link(name = "KramEngine", kind = "raw-dylib")]
        extern "C" {
            $(pub(crate) fn $name($($arg: $ty),*) $(-> $ret)?;)*
        }
    };
}
include!("engine_api.rs");

type Reader = c_void;
use kram_reader_close as kram_preview_close;
use kram_reader_current as kram_preview_current;
use kram_reader_preview as kram_preview_krm;

unsafe fn kram_arc_pack_multi(
    paths: &[*mut i8],
    output: *mut i8,
    format: i32,
    mode: i32,
    options: *mut KramNeuralOpts,
    stats: *mut KramPackStats,
    quiet: bool,
) -> bool {
    kram_pack_paths(
        paths.as_ptr(),
        paths.len(),
        output,
        format,
        mode,
        options,
        stats,
        quiet,
    )
}
