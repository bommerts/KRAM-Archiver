#![cfg_attr(not(test), no_std)]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
#![allow(dead_code, unused_imports, unused_assignments, unused_macros)]
#![cfg_attr(not(test), no_main)]
#![cfg_attr(
    all(windows, feature = "standalone", not(test)),
    windows_subsystem = "windows"
)]

#[cfg(all(windows, not(test), not(feature = "standalone")))]
include!("client.rs");
#[cfg(any(not(windows), test, feature = "standalone"))]
include!("engine.rs");
#[cfg(any(not(windows), test, feature = "standalone"))]
mod bench;
#[cfg(any(not(windows), test, feature = "standalone"))]
use bench::*;
#[cfg(all(windows, not(test), feature = "standalone"))]
include!("gui.rs");
#[cfg(not(test))]
mod cli;
