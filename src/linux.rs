//! POSIX I/O and threading. Use libc's layouts for the target platform.
use crate::*;
pub(crate) use libc::{
    dirent, pthread_cond_t, pthread_mutex_t, timespec, tm, _SC_AVPHYS_PAGES, _SC_NPROCESSORS_ONLN,
    _SC_PAGESIZE,
};
pub(crate) type stat = libc::stat;
pub(crate) type pthread_attr_t = c_void;
pub(crate) type pthread_mutexattr_t = c_void;
pub(crate) type pthread_condattr_t = c_void;
pub(crate) type HINSTANCE__ = c_void;

extern "C" {
    pub(crate) static mut stderr: *mut _iobuf;
    pub(crate) static mut stdout: *mut _iobuf;
    pub(crate) fn snprintf(out: *mut i8, n: usize, fmt: *mut i8, ...) -> i32;
    pub(crate) fn fprintf(stream: *mut _iobuf, fmt: *mut i8, ...) -> i32;
    pub(crate) fn printf(fmt: *mut i8, ...) -> i32;
}

extern "C" {
    pub(crate) fn __errno_location() -> *mut i32;
    pub(crate) fn clock_gettime(arg0: i32, arg1: *mut timespec) -> i32;
    pub(crate) fn close(arg0: i32) -> i32;
    pub(crate) fn closedir(arg0: *mut c_void) -> i32;
    pub(crate) fn dlopen(arg0: *mut i8, arg1: i32) -> *mut c_void;
    pub(crate) fn dlsym(arg0: *mut c_void, arg1: *mut i8) -> *mut c_void;
    pub(crate) fn fdopen(arg0: i32, arg1: *mut i8) -> *mut _iobuf;
    pub(crate) fn fileno(arg0: *mut _iobuf) -> i32;
    pub(crate) fn flockfile(arg0: *mut _iobuf);
    pub(crate) fn fseeko(arg0: *mut _iobuf, arg1: i64, arg2: i32) -> i32;
    pub(crate) fn fstat(arg0: i32, arg1: *mut stat) -> i32;
    pub(crate) fn ftello(arg0: *mut _iobuf) -> i64;
    pub(crate) fn funlockfile(arg0: *mut _iobuf);
    pub(crate) fn getpid() -> i32;
    pub(crate) fn isatty(arg0: i32) -> i32;
    pub(crate) fn link(arg0: *mut i8, arg1: *mut i8) -> i32;
    pub(crate) fn localtime_r(arg0: *mut i64, arg1: *mut tm) -> *mut tm;
    pub(crate) fn lstat(arg0: *mut i8, arg1: *mut stat) -> i32;
    pub(crate) fn mkdir(arg0: *mut i8, arg1: u32) -> i32;
    pub(crate) fn mkstemp(arg0: *mut i8) -> i32;
    pub(crate) fn opendir(arg0: *mut i8) -> *mut c_void;
    pub(crate) fn pread(arg0: i32, arg1: *mut c_void, arg2: usize, arg3: i64) -> isize;
    pub(crate) fn pthread_cond_broadcast(arg0: *mut pthread_cond_t) -> i32;
    pub(crate) fn pthread_cond_destroy(arg0: *mut pthread_cond_t) -> i32;
    pub(crate) fn pthread_cond_init(
        arg0: *mut pthread_cond_t,
        arg1: *mut pthread_condattr_t,
    ) -> i32;
    pub(crate) fn pthread_cond_signal(arg0: *mut pthread_cond_t) -> i32;
    pub(crate) fn pthread_cond_wait(arg0: *mut pthread_cond_t, arg1: *mut pthread_mutex_t) -> i32;
    pub(crate) fn pthread_create(
        arg0: *mut u64,
        arg1: *mut pthread_attr_t,
        arg2: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
        arg3: *mut c_void,
    ) -> i32;
    pub(crate) fn pthread_join(arg0: u64, arg1: *mut *mut c_void) -> i32;
    pub(crate) fn pthread_mutex_destroy(arg0: *mut pthread_mutex_t) -> i32;
    pub(crate) fn pthread_mutex_init(
        arg0: *mut pthread_mutex_t,
        arg1: *mut pthread_mutexattr_t,
    ) -> i32;
    pub(crate) fn pthread_mutex_lock(arg0: *mut pthread_mutex_t) -> i32;
    pub(crate) fn pthread_mutex_unlock(arg0: *mut pthread_mutex_t) -> i32;
    pub(crate) fn readdir(arg0: *mut c_void) -> *mut dirent;
    pub(crate) fn rmdir(arg0: *mut i8) -> i32;
    pub(crate) fn stat(arg0: *mut i8, arg1: *mut stat) -> i32;
    pub(crate) fn sysconf(arg0: i32) -> i64;
    pub(crate) fn unlink(arg0: *mut i8) -> i32;
    pub(crate) fn usleep(arg0: u32) -> i32;
    #[link_name = "strcasecmp"]
    pub(crate) fn _stricmp(arg0: *mut i8, arg1: *mut i8) -> i32;
    #[link_name = "strncasecmp"]
    pub(crate) fn _strnicmp(arg0: *mut i8, arg1: *mut i8, arg2: usize) -> i32;
    #[link_name = "strdup"]
    pub(crate) fn _strdup(arg0: *mut i8) -> *mut i8;
    #[link_name = "fseeko"]
    pub(crate) fn _fseeki64(arg0: *mut _iobuf, arg1: i64, arg2: i32) -> i32;
    #[link_name = "ftello"]
    pub(crate) fn _ftelli64(arg0: *mut _iobuf) -> i64;
    #[link_name = "fileno"]
    pub(crate) fn _fileno(arg0: *mut _iobuf) -> i32;
    #[link_name = "flockfile"]
    pub(crate) fn _lock_file(arg0: *mut _iobuf);
    #[link_name = "funlockfile"]
    pub(crate) fn _unlock_file(arg0: *mut _iobuf);
    #[link_name = "fread"]
    pub(crate) fn _fread_nolock(
        arg0: *mut c_void,
        arg1: usize,
        arg2: usize,
        arg3: *mut _iobuf,
    ) -> usize;
    #[link_name = "fseeko"]
    pub(crate) fn _fseeki64_nolock(arg0: *mut _iobuf, arg1: i64, arg2: i32) -> i32;
    #[link_name = "isatty"]
    pub(crate) fn _isatty(arg0: i32) -> i32;
    #[link_name = "__errno_location"]
    pub(crate) fn _errno() -> *mut i32;
}
