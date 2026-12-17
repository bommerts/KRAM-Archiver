//! Use one heap for Rust-owned buffers and the platform codecs.
use crate::*;
use core::alloc::{GlobalAlloc, Layout};

struct ProcessHeap;
#[global_allocator]
static HEAP: ProcessHeap = ProcessHeap;

#[cfg(windows)]
extern "C" {
    fn _aligned_malloc(size: usize, alignment: usize) -> *mut c_void;
    fn _aligned_free(p: *mut c_void);
    fn _aligned_realloc(p: *mut c_void, size: usize, alignment: usize) -> *mut c_void;
}

// Both supported 64-bit runtimes guarantee at least 16-byte alignment
// for malloc. Higher alignments must also be paired with the right free.
unsafe impl GlobalAlloc for ProcessHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.align() <= 16 {
            return malloc(layout.size()).cast();
        }
        #[cfg(windows)]
        {
            _aligned_malloc(layout.size(), layout.align()).cast()
        }
        #[cfg(target_os = "linux")]
        {
            let mut p = ptr::null_mut();
            if libc::posix_memalign(&mut p, layout.align(), layout.size()) != 0 {
                return ptr::null_mut();
            }
            p.cast()
        }
    }

    unsafe fn dealloc(&self, p: *mut u8, _layout: Layout) {
        #[cfg(windows)]
        if _layout.align() > 16 {
            _aligned_free(p.cast());
            return;
        }
        free(p.cast());
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if layout.align() <= 16 {
            return realloc(p.cast(), new_size).cast();
        }
        #[cfg(windows)]
        {
            _aligned_realloc(p.cast(), new_size, layout.align()).cast()
        }
        #[cfg(target_os = "linux")]
        {
            let next = self.alloc(Layout::from_size_align_unchecked(new_size, layout.align()));
            if !next.is_null() {
                ptr::copy_nonoverlapping(p, next, layout.size().min(new_size));
                self.dealloc(p, layout);
            }
            next
        }
    }
}
