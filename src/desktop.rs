#![no_std]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
#![allow(dead_code, unused_imports, unused_assignments, unused_macros)]
#![no_main]

#[cfg(not(feature = "standalone"))]
include!("client.rs");
#[cfg(feature = "standalone")]
include!("engine.rs");
#[path = "gui/gui_internal.rs"]
mod gui_internal;
use gui_internal::*;
#[path = "gui/gui_theme.rs"]
mod gui_theme;
use gui_theme::*;
#[path = "gui/gui_icons.rs"]
mod gui_icons;
use gui_icons::*;
#[path = "gui/gui_shell.rs"]
mod gui_shell;
use gui_shell::*;
#[path = "gui/gui_updater.rs"]
mod gui_updater;
use gui_updater::*;
#[path = "gui/gui_dialogs.rs"]
mod gui_dialogs;
use gui_dialogs::*;
#[path = "gui/gui_main.rs"]
mod gui_main;
use gui_main::*;
