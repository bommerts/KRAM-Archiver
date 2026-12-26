#![no_std]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
#![allow(dead_code, unused_imports, unused_assignments, unused_macros)]
include!("runtime.rs");
#[path = "gui/drop_list.rs"]
mod drop_list;
use drop_list::*;
#[path = "gui/shell_ext.rs"]
mod shell_ext;

#[path = "gui/path_list.rs"]
mod path_list;
use path_list::*;
