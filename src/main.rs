#![cfg_attr(not(test), no_std)]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
#![allow(dead_code, unused_imports, unused_assignments, unused_macros)]
#![cfg_attr(not(test), no_main)]

include!("engine.rs");
mod bench;
use bench::*;
#[cfg(not(test))]
mod cli;
