#![cfg_attr(not(test), no_std)]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
#![allow(dead_code, unused_imports, unused_assignments, unused_macros)]
#![cfg_attr(not(test), no_main)]

#[cfg(all(windows, not(test), not(feature = "standalone")))]
include!("client.rs");
#[cfg(any(not(windows), test, feature = "standalone"))]
include!("engine.rs");
#[cfg(any(not(windows), test, feature = "standalone"))]
mod bench;
#[cfg(any(not(windows), test, feature = "standalone"))]
use bench::*;
#[cfg(all(windows, feature = "standalone"))]
include!("gui.rs");
#[cfg(not(test))]
mod cli;
#[cfg(all(windows, test, not(feature = "standalone")))]
#[path = "gui/update_manifest.rs"]
mod update_manifest;
