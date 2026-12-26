//! The Linux side of scratch.rs. A conversion here still unpacks every file to
//! its temporary folder and packs that folder.
use crate::*;

pub(crate) struct Scratch;

impl Scratch {
    pub(crate) unsafe fn new(_: *mut i8) -> Self {
        Self
    }

    pub(crate) fn start(&self) {}

    pub(crate) unsafe fn finish(&self, _: &mut KramInList) -> bool {
        true
    }
}

pub(crate) unsafe fn scratch_waiting(_: *mut i8) -> bool {
    false
}

pub(crate) unsafe fn scratch_names(
    _: *mut i8,
    _: &mut dyn Iterator<Item = (*mut i8, bool)>,
) -> bool {
    true
}

pub(crate) unsafe fn small_entry_limit(_: *mut i8) -> u64 {
    BUFFERED_ENTRY_LIMIT
}

pub(crate) unsafe fn make_entry_folder(dir: *mut i8, path: *mut i8) -> bool {
    dir.is_null() || kram_mkdirs_for_file(path) && kram_mkdir(path)
}

pub(crate) unsafe fn write_verified(_: *mut i8, path: *mut i8, bytes: &[u8]) -> bool {
    write_verified_file(path, bytes)
}
