// Use the same process heap and file streams as the native compression libraries.
use core::{
    ffi::c_void,
    mem::{align_of, size_of},
    ptr,
    sync::atomic::{AtomicI32, AtomicI64, Ordering::SeqCst},
};
// Native structures here target the x64 platform ABI. Make changes to
// field width, padding and externally accessed offsets fail at build time.
macro_rules! native_layout {
    ($ty:ty, $bytes:literal, $alignment:literal $(, $field:ident = $offset:literal)* $(,)?) => {
        const _: () = {
            assert!(core::mem::size_of::<$ty>() == $bytes);
            assert!(core::mem::align_of::<$ty>() == $alignment);
            $(assert!(core::mem::offset_of!($ty, $field) == $offset);)*
        };
    };
}

mod ffi;
use ffi::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::*;

#[inline]
unsafe fn error_stream() -> *mut _iobuf {
    #[cfg(windows)]
    {
        __acrt_iob_func(2)
    }
    #[cfg(target_os = "linux")]
    {
        stderr
    }
}

#[inline]
unsafe fn output_stream() -> *mut _iobuf {
    #[cfg(windows)]
    {
        __acrt_iob_func(1)
    }
    #[cfg(target_os = "linux")]
    {
        stdout
    }
}

#[inline]
unsafe fn get_symbol(module: *mut c_void, name: *mut i8) -> *mut c_void {
    #[cfg(windows)]
    {
        core::mem::transmute(GetProcAddress(module, name))
    }
    #[cfg(target_os = "linux")]
    {
        dlsym(module, name)
    }
}

#[cfg(target_os = "linux")]
macro_rules! fprintf {
    ($($args:tt)*) => { fprintf($($args)*) };
}
#[cfg(target_os = "linux")]
macro_rules! printf {
    ($($args:tt)*) => { printf($($args)*) };
}
#[cfg(target_os = "linux")]
macro_rules! snprintf {
    ($($args:tt)*) => { snprintf($($args)*) };
}

extern "C" {
    fn abort() -> !;
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    unsafe { abort() }
}

macro_rules! cstr {
    ($text:literal) => {
        concat!($text, "\0").as_ptr() as *mut i8
    };
}

// Decode valid Rust literals at compile time. Unused space includes the
// terminator and any padding in a fixed-width Windows string field.
const fn utf16<const N: usize>(s: &str) -> [u16; N] {
    let bytes = s.as_bytes();
    let mut result = [0; N];
    let (mut i, mut j) = (0, 0);
    while i < bytes.len() {
        let lead = bytes[i];
        i += 1;
        let (mut cp, n) = match lead {
            0..=127 => (lead as u32, 0),
            128..=223 => ((lead & 31) as u32, 1),
            224..=239 => ((lead & 15) as u32, 2),
            _ => ((lead & 7) as u32, 3),
        };
        let end = i + n;
        while i < end {
            cp = (cp << 6) | (bytes[i] & 63) as u32;
            i += 1;
        }
        if cp > 0xffff {
            cp -= 0x10000;
            result[j] = 0xd800 + (cp >> 10) as u16;
            j += 1;
            cp = 0xdc00 + (cp & 1023);
        }
        result[j] = cp as u16;
        j += 1;
    }
    result
}

macro_rules! wide {
    ($text:literal) => {{
        static TEXT: [u16; $text.len() + 1] = utf16($text);
        TEXT.as_ptr() as *mut u16
    }};
}
macro_rules! wide_array {
    ($text:literal, $n:literal) => {
        utf16::<$n>($text)
    };
}

// MS x64 represents a va_list as a cursor over consecutive 8-byte slots.
// Integer and pointer arguments are already promoted at each call site.
// Keep the slot array alive through the UCRT call, including nested calls.
#[cfg(windows)]
trait ArgSlot {
    fn slot(self) -> u64;
}
#[cfg(windows)]
macro_rules! integer_slots {
    ($($t:ty),+) => {$(
        impl ArgSlot for $t {
            #[inline(always)]
            fn slot(self) -> u64 { self as u64 }
        }
    )+};
}
#[cfg(windows)]
integer_slots!(i8, u8, i16, u16, i32, u32, i64, u64, isize, usize);
#[cfg(windows)]
impl<T> ArgSlot for *mut T {
    #[inline(always)]
    fn slot(self) -> u64 {
        self as u64
    }
}
#[cfg(windows)]
impl ArgSlot for f64 {
    #[inline(always)]
    fn slot(self) -> u64 {
        self.to_bits()
    }
}

#[cfg(windows)]
extern "C" {
    fn __stdio_common_vfprintf(
        options: u64,
        stream: *mut _iobuf,
        fmt: *mut i8,
        locale: *mut c_void,
        args: *mut u64,
    ) -> i32;
    fn __stdio_common_vsprintf(
        options: u64,
        out: *mut i8,
        size: usize,
        fmt: *mut i8,
        locale: *mut c_void,
        args: *mut u64,
    ) -> i32;
    fn __stdio_common_vswprintf(
        options: u64,
        out: *mut u16,
        size: usize,
        fmt: *mut u16,
        locale: *mut c_void,
        args: *mut u64,
    ) -> i32;
}

#[cfg(windows)]
macro_rules! fprintf {
    ($fp:expr, $fmt:expr $(, $arg:expr)* $(,)?) => {{
        let args: &mut [u64] = &mut [$(ArgSlot::slot($arg)),*];
        __stdio_common_vfprintf(0, $fp, $fmt, ptr::null_mut(), args.as_mut_ptr())
    }};
}
#[cfg(windows)]
macro_rules! printf {
    ($($arg:tt)*) => { fprintf!(__acrt_iob_func(1), $($arg)*) };
}
#[cfg(windows)]
macro_rules! snprintf {
    ($dst:expr, $n:expr, $fmt:expr $(, $arg:expr)* $(,)?) => {{
        let args: &mut [u64] = &mut [$(ArgSlot::slot($arg)),*];
        __stdio_common_vsprintf(2, $dst, $n, $fmt, ptr::null_mut(), args.as_mut_ptr())
    }};
}
#[cfg(windows)]
macro_rules! swprintf {
    ($dst:expr, $n:expr, $fmt:expr $(, $arg:expr)* $(,)?) => {{
        let args: &mut [u64] = &mut [$(ArgSlot::slot($arg)),*];
        let n = __stdio_common_vswprintf(4, $dst, $n, $fmt, ptr::null_mut(), args.as_mut_ptr());
        n.max(-1)
    }};
}

#[inline]
unsafe fn _BitScanReverse(out: *mut u32, v: u32) -> u8 {
    if v == 0 {
        return 0;
    }
    *out = v.ilog2();
    1
}

#[inline]
unsafe fn _BitScanReverse64(out: *mut u32, v: u64) -> u8 {
    if v == 0 {
        return 0;
    }
    *out = v.ilog2();
    1
}

#[inline]
unsafe fn _InterlockedCompareExchange(p: *mut i32, v: i32, old: i32) -> i32 {
    match AtomicI32::from_ptr(p).compare_exchange(old, v, SeqCst, SeqCst) {
        Ok(prev) | Err(prev) => prev,
    }
}
#[inline]
unsafe fn _InterlockedExchange(p: *mut i32, v: i32) -> i32 {
    AtomicI32::from_ptr(p).swap(v, SeqCst)
}
#[inline]
unsafe fn _InterlockedIncrement(p: *mut i32) -> i32 {
    AtomicI32::from_ptr(p).fetch_add(1, SeqCst).wrapping_add(1)
}
#[inline]
unsafe fn _InterlockedDecrement(p: *mut i32) -> i32 {
    AtomicI32::from_ptr(p).fetch_sub(1, SeqCst).wrapping_sub(1)
}
#[inline]
unsafe fn _InterlockedExchangeAdd64(p: *mut i64, n: i64) -> i64 {
    AtomicI64::from_ptr(p).fetch_add(n, SeqCst)
}
#[inline]
fn HRESULT_FROM_WIN32(x: u32) -> i32 {
    if (x as i32) <= 0 {
        x as i32
    } else {
        (0x80070000 | (x & 65535)) as i32
    }
}
