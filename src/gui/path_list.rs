//! Hand KRAM a selection that is too long for a command line.
//!
//! Windows ends a command line at 32,767 characters, which is about 500 paths.
//! The Explorer extension puts longer selections into unnamed shared memory
//! that only the new process inherits. The command line then ends with
//! `--path-list HANDLE BYTES` in place of the paths.
use crate::*;

// A list is UTF-16 text: every path ends with a zero, and one more zero ends
// the list. This is room for 400,000 paths of 80 characters.
const LONGEST_LIST: usize = 64 << 20;
const LONGEST_PATH: usize = 4096;

const PAGE_READONLY: u32 = 2;
const PAGE_READWRITE: u32 = 4;
const MEM_COMMIT: u32 = 0x1000;
const FILE_MAP_WRITE: u32 = 2;
const FILE_MAP_READ: u32 = 4;
const HANDLE_FLAG_INHERIT: u32 = 1;
const PROC_THREAD_ATTRIBUTE_HANDLE_LIST: usize = 0x20002;
const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x0008_0000;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) struct PathList {
    text: *mut u16,
    room: usize,
    // All characters so far, with the zero after each path.
    pub(crate) len: usize,
    pub(crate) count: u32,
}

impl Drop for PathList {
    fn drop(&mut self) {
        unsafe { free(self.text.cast::<c_void>()) };
    }
}

impl PathList {
    pub(crate) const fn new() -> Self {
        Self {
            text: ptr::null_mut::<u16>(),
            room: 0,
            len: 0,
            count: 0,
        }
    }

    // Returns false when the list gets too long or memory runs out.
    pub(crate) unsafe fn add(&mut self, path: *mut u16) -> bool {
        let n: usize = wcslen(path) + 1;
        let most: usize = LONGEST_LIST / size_of::<u16>();
        // Keep a place for the zero that ends the list.
        let need: usize = self.len + n + 1;
        if need > most {
            return false;
        }
        if need > self.room {
            // Double the room, so that a long list is not moved for every path.
            let room: usize = (self.room * 2).clamp(need, most);
            let text: *mut c_void = realloc(self.text.cast::<c_void>(), room * size_of::<u16>());
            if text.is_null() {
                return false;
            }
            (self.text, self.room) = (text.cast::<u16>(), room);
        }
        memcpy(
            self.text.add(self.len).cast::<c_void>(),
            path.cast::<c_void>(),
            n * size_of::<u16>(),
        );
        self.len += n;
        self.count += 1;
        *self.text.add(self.len) = 0;
        true
    }

    // Start `exe` with the arguments in `cmd` up to `pos` and then this list.
    pub(crate) unsafe fn start(
        &self,
        exe: *mut u16,
        cmd: *mut u16,
        cap: usize,
        pos: usize,
    ) -> bool {
        if self.count == 0 {
            return false;
        }
        let bytes: usize = (self.len + 1) * size_of::<u16>();
        let mut section: *mut c_void = share(self.text, bytes);
        if section.is_null() {
            return false;
        }
        let _ = swprintf!(
            cmd.add(pos),
            cap - pos,
            wide!(" --path-list %zu %zu"),
            section as usize,
            bytes
        );
        // Name the one handle that KRAM gets. Explorer has more that a new
        // process could inherit, and those must not stay open in KRAM.
        let mut attributes: [usize; 32] = [0; 32];
        let mut size: usize = size_of_val(&attributes);
        let mut si: _STARTUPINFOEXW = core::mem::zeroed();
        si.StartupInfo.cb = size_of::<_STARTUPINFOEXW>() as u32;
        si.lpAttributeList = attributes.as_mut_ptr().cast::<c_void>();
        let mut pi: _PROCESS_INFORMATION = core::mem::zeroed();
        let mut started: bool = false;
        if InitializeProcThreadAttributeList(si.lpAttributeList, 1, 0, &raw mut size) != 0 {
            started = UpdateProcThreadAttribute(
                si.lpAttributeList,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                (&raw mut section).cast::<c_void>(),
                size_of::<*mut c_void>(),
                ptr::null_mut::<c_void>(),
                ptr::null_mut::<usize>(),
            ) != 0
                && SetHandleInformation(section, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) != 0
                && CreateProcessW(
                    exe,
                    cmd,
                    ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
                    ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
                    1,
                    CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT,
                    ptr::null_mut::<c_void>(),
                    ptr::null_mut::<u16>(),
                    (&raw mut si).cast::<_STARTUPINFOW>(),
                    &raw mut pi,
                ) != 0;
            DeleteProcThreadAttributeList(si.lpAttributeList);
        }
        if started {
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        }
        // The new process has its own handle, which keeps the memory alive.
        CloseHandle(section);
        started
    }
}

// Copy a list into new shared memory.
unsafe fn share(text: *const u16, bytes: usize) -> *mut c_void {
    let section: *mut c_void = CreateFileMappingW(
        -1isize as *mut c_void,
        ptr::null_mut::<_SECURITY_ATTRIBUTES>(),
        PAGE_READWRITE,
        0,
        bytes as u32,
        ptr::null_mut::<u16>(),
    );
    if section.is_null() {
        return section;
    }
    let view: *mut c_void = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, bytes);
    if view.is_null() {
        CloseHandle(section);
        return view;
    }
    memcpy(view, text.cast::<c_void>(), bytes);
    UnmapViewOfFile(view);
    section
}

// Put the paths of a list in the place of `--path-list HANDLE BYTES`, so that
// every action finds them like the paths of a short selection. Other arguments
// stay as they are. Returns None for a list that is damaged or unreadable.
// The process ends after the action, so nothing frees the list.
pub(crate) unsafe fn take_path_list(
    argc: i32,
    argv: *mut *mut u16,
) -> Option<(i32, *mut *mut u16)> {
    if argc < 5 || wcscmp(*argv.add(argc as usize - 3), wide!("--path-list")) != 0 {
        return Some((argc, argv));
    }
    let first: usize = argc as usize - 3;
    let section: *mut c_void = number(*argv.add(first + 1))? as *mut c_void;
    let bytes: usize = number(*argv.add(first + 2))?;
    let text: *mut u16 = copy_shared(section, bytes)?;
    let count: usize = count_paths(core::slice::from_raw_parts(text, bytes / size_of::<u16>()))?;
    let all: *mut *mut u16 = calloc(first + count, size_of::<*mut u16>()).cast::<*mut u16>();
    if all.is_null() {
        return None;
    }
    memcpy(
        all.cast::<c_void>(),
        argv.cast::<c_void>(),
        first * size_of::<*mut u16>(),
    );
    let mut path: *mut u16 = text;
    for i in 0..count {
        *all.add(first + i) = path;
        path = path.add(wcslen(path) + 1);
    }
    CloseHandle(section);
    Some(((first + count) as i32, all))
}

unsafe fn number(text: *mut u16) -> Option<usize> {
    let mut value: usize = 0;
    for &c in core::slice::from_raw_parts(text, wcslen(text)) {
        let digit = char::from_u32(u32::from(c))?.to_digit(10)?;
        value = value.checked_mul(10)?.checked_add(digit as usize)?;
    }
    (value != 0).then_some(value)
}

// Copy the text first, so that nothing can change it after the checks.
unsafe fn copy_shared(section: *mut c_void, bytes: usize) -> Option<*mut u16> {
    if bytes > LONGEST_LIST || bytes % size_of::<u16>() != 0 {
        return None;
    }
    // Windows refuses a wrong handle, and a size larger than the memory behind it.
    let view: *mut c_void = MapViewOfFile(section, FILE_MAP_READ, 0, 0, bytes);
    if view.is_null() {
        return None;
    }
    let mut info: _MEMORY_BASIC_INFORMATION = core::mem::zeroed();
    let readable: bool = VirtualQuery(view, &raw mut info, size_of_val(&info)) != 0
        && info.State == MEM_COMMIT
        && info.Protect == PAGE_READONLY
        && info.RegionSize >= bytes;
    let mut text: *mut c_void = ptr::null_mut::<c_void>();
    if readable {
        text = malloc(bytes);
        if !text.is_null() {
            memcpy(text, view, bytes);
        }
    }
    UnmapViewOfFile(view);
    (!text.is_null()).then_some(text.cast::<u16>())
}

// Every path must end inside the list, and the list with the text.
fn count_paths(list: &[u16]) -> Option<usize> {
    let (mut rest, mut count) = (list, 0);
    loop {
        match rest.iter().position(|&c| c == 0)? {
            0 => break,
            n if n > LONGEST_PATH => return None,
            n => rest = &rest[n + 1..],
        }
        count += 1;
    }
    (count > 0 && rest.len() == 1).then_some(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    unsafe fn strings(argc: i32, argv: *mut *mut u16) -> Vec<String> {
        let args = core::slice::from_raw_parts(argv, argc as usize);
        args.iter()
            .map(|&a| String::from_utf16(core::slice::from_raw_parts(a, wcslen(a))).unwrap())
            .collect()
    }

    // The arguments as the actions of the desktop app see them.
    fn received(args: &[&str]) -> Option<Vec<String>> {
        let mut args: Vec<Vec<u16>> = args.iter().map(|a| wide(a)).collect();
        let mut argv: Vec<*mut u16> = args.iter_mut().map(|a| a.as_mut_ptr()).collect();
        unsafe {
            let (argc, argv) = take_path_list(argv.len() as i32, argv.as_mut_ptr())?;
            Some(strings(argc, argv))
        }
    }

    // Share this text and name another size than it has, if wanted.
    fn offered(text: &[u16], bytes: usize) -> Option<Vec<String>> {
        let section = unsafe { share(text.as_ptr(), size_of_val(text)) };
        assert!(!section.is_null());
        let (handle, bytes) = ((section as usize).to_string(), bytes.to_string());
        let list = received(&["kram", "--pack-dialog", "--path-list", &handle, &bytes]);
        if list.is_none() {
            unsafe { CloseHandle(section) };
        }
        list
    }

    fn text(paths: &[&str]) -> Vec<u16> {
        let mut list = PathList::new();
        for (i, path) in paths.iter().enumerate() {
            assert!(unsafe { list.add(wide(path).as_mut_ptr()) });
            assert_eq!(list.count as usize, i + 1);
        }
        unsafe { core::slice::from_raw_parts(list.text, list.len + 1) }.to_vec()
    }

    #[test]
    fn every_path_arrives_unchanged() {
        let longest = format!(r"\\?\C:\{}", "x".repeat(LONGEST_PATH - 7));
        let paths = [
            r"C:\Photos\IMG 0001.jpg",
            r"\\server\share\Łódź 本 🎵.zip",
            r"C:\",
            r"\\server\share\",
            &longest,
            "--path-list",
        ];
        for count in 1..=paths.len() {
            let text = text(&paths[..count]);
            let all = offered(&text, size_of_val(&text[..])).unwrap();
            assert_eq!(all[..2], ["kram", "--pack-dialog"]);
            assert_eq!(all[2..], paths[..count]);
        }
    }

    #[test]
    fn other_arguments_stay_as_they_are() {
        for args in [
            &["kram"][..],
            &["kram", "--quick-pack", "zip", r"C:\a.txt"],
            &["kram", "--path-list", "4", "8"],
            &["kram", "--extract-here", "--dest", r"C:\", "--path-list"],
        ] {
            assert_eq!(received(args).unwrap(), args);
        }
    }

    #[test]
    fn refuses_damaged_lists() {
        let refused = |text: &[u16]| offered(text, size_of_val(text)).is_none();
        let good = text(&[r"C:\a.zip", r"C:\folder\b.txt"]);
        assert!(!refused(&good));
        // Nothing at all, only empty paths, and no end after the last path.
        assert!(refused(&[0]));
        assert!(refused(&[0, 0, 0]));
        assert!(refused(&good[..good.len() - 1]));
        assert!(refused(&good[..good.len() - 2]));
        // An empty path in the middle, and text behind the end.
        let mut list = good.clone();
        list.insert(9, 0);
        assert!(refused(&list));
        list = good.clone();
        list.extend(wide("x"));
        assert!(refused(&list));
        let too_long = format!(r"C:\{}", "x".repeat(LONGEST_PATH - 2));
        assert!(refused(&text(&[r"C:\a.zip", &too_long, r"C:\b.zip"])));
    }

    #[test]
    fn refuses_a_wrong_size_or_handle() {
        let good = text(&[r"C:\a.zip", r"C:\folder\b.txt"]);
        let bytes = size_of_val(&good[..]);
        // Shorter, longer, outside of the shared memory, uneven and huge.
        for size in (0..bytes).chain([
            bytes + 1,
            bytes + 2,
            4096,
            4098,
            1 << 20,
            LONGEST_LIST + 2,
            1 << 40,
            usize::MAX,
        ]) {
            assert!(offered(&good, size).is_none(), "{size}");
        }
        assert!(offered(&good, bytes).is_some());

        let event = unsafe { CreateEventW(ptr::null_mut(), 1, 0, ptr::null_mut()) };
        let event_handle = (event as usize).to_string();
        for handle in [
            &event_handle,
            "0",
            "2",
            "-1",
            "",
            "4 ",
            "0x40",
            "99999999999999999999999",
            &usize::MAX.to_string(),
        ] {
            let args = ["kram", "--quick-pack", "zip", "--path-list", handle, "50"];
            assert!(received(&args).is_none(), "{handle}");
        }
        unsafe { CloseHandle(event) };
    }

    #[test]
    fn ends_at_a_fixed_size() {
        let mut path = wide(r"C:\a.zip");
        let mut list = PathList::new();
        unsafe {
            assert!(list.add(path.as_mut_ptr()));
            let (len, room) = (list.len, list.room);
            list.len = LONGEST_LIST / 2 - path.len();
            assert!(!list.add(path.as_mut_ptr()));
            assert_eq!((list.count, list.room), (1, room));
            list.len = len;
            assert!(list.add(path.as_mut_ptr()));
        }
    }

    // The new process in the next test: this test program again, with a list.
    #[test]
    #[ignore = "the next test starts it"]
    fn new_process() {
        let args = unsafe {
            let mut argc = 0;
            let argv = CommandLineToArgvW(GetCommandLineW(), &mut argc);
            let (argc, argv) = take_path_list(argc, argv).unwrap();
            strings(argc, argv)
        };
        let Some(at) = args.iter().position(|a| a == "--") else {
            return;
        };
        let (names, paths) = args[at + 1..].split_at(2);
        assert_eq!(paths.len(), 5000);
        for (i, path) in paths.iter().enumerate() {
            assert_eq!(*path, format!(r"C:\Łódź folder\file {i}.txt"));
        }
        let mut arrived = wide(&names[0]);
        unsafe {
            // Reaches the first process only if this one got the handle, too.
            SetEvent(names[1].parse::<usize>().unwrap() as *mut c_void);
            SetEvent(CreateEventW(ptr::null_mut(), 1, 0, arrived.as_mut_ptr()));
        }
    }

    #[test]
    fn a_new_process_gets_the_list_and_no_other_handle() {
        let name = format!("kram-path-list-{}", std::process::id());
        let mut exe = wide(std::env::current_exe().unwrap().to_str().unwrap());
        let (_, tests) = module_path!().split_once("::").unwrap();
        let mut cmd = wide(&format!("kram --ignored --exact {tests}::new_process --"));
        let pos = cmd.len() - 1;
        cmd.resize(pos + 100, 0);
        unsafe {
            let arrived = CreateEventW(ptr::null_mut(), 1, 0, wide(&name).as_mut_ptr());
            // Explorer has handles like this one.
            let other = CreateEventW(ptr::null_mut(), 1, 0, ptr::null_mut());
            SetHandleInformation(other, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
            let mut list = PathList::new();
            let paths = (0..5000).map(|i| format!(r"C:\Łódź folder\file {i}.txt"));
            for path in [name, (other as usize).to_string()]
                .into_iter()
                .chain(paths)
            {
                assert!(list.add(wide(&path).as_mut_ptr()));
            }
            assert!(list.start(exe.as_mut_ptr(), cmd.as_mut_ptr(), cmd.len(), pos));
            assert_eq!(WaitForSingleObject(arrived, 60_000), 0);
            assert_ne!(WaitForSingleObject(other, 0), 0);
            CloseHandle(arrived);
            CloseHandle(other);
        }
    }
}
