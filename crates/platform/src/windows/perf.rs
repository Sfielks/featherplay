//! Process and thread samples for the audio measurements.

// Declared here as the harness always had them, rather than turning on more `windows`
// features for a build that's never published.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn OpenThread(access: u32, inherit: i32, thread_id: u32) -> isize;
    fn GetThreadDescription(thread: isize, description: *mut *mut u16) -> i32;
    fn LocalFree(memory: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn CloseHandle(handle: isize) -> i32;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: u32, info: *mut u8, len: u32, returned: *mut u32) -> i32;
}

const THREAD_QUERY_LIMITED_INFORMATION: u32 = 0x0800;

/// A thread's name (`GetThreadDescription`: Rust's thread names, tokio's workers), or "".
pub fn thread_name(tid: u64) -> String {
    // SAFETY: a thread id of this process; a null handle is checked before use.
    let h = unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, tid as u32) };
    if h == 0 {
        return String::new();
    }
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: a live thread handle and a valid out pointer; the string is freed below.
    let ok = unsafe { GetThreadDescription(h, &mut text) } >= 0;
    let mut name = String::new();
    if ok && !text.is_null() {
        // SAFETY: a NUL-terminated wide string from the system, read up to its NUL.
        let len = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
        // SAFETY: `len` wide characters before the NUL.
        name = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) });
        // SAFETY: allocated by GetThreadDescription with LocalAlloc.
        unsafe { LocalFree(text.cast()) };
    }
    // SAFETY: the handle opened above.
    unsafe { CloseHandle(h) };
    name
}

/// One thread in [`ProcessSample`].
#[derive(Clone, Copy, Debug, Default)]
pub struct ThreadSample {
    pub id: u64,
    /// Its context switches so far: each one is the thread waking.
    pub switches: u64,
    /// Its CPU time so far, in 100 ns units, as Windows charges it.
    pub cpu: u64,
}

/// One look at this process in the system's process list.
#[derive(Clone, Debug, Default)]
pub struct ProcessSample {
    /// The CPU time so far, in 100 ns units, as Windows charges it.
    pub cpu: u64,
    /// The commit charge (private bytes).
    pub private_bytes: u64,
    pub working_set_bytes: u64,
    /// Each thread, in the list's order.
    pub threads: Vec<ThreadSample>,
}

/// `SYSTEM_PROCESS_INFORMATION` (x64): the offsets read here.
const SPI_THREADS: usize = 4;
const SPI_USER: usize = 40;
const SPI_KERNEL: usize = 48;
const SPI_PID: usize = 80;
const SPI_WORKING_SET: usize = 144;
const SPI_PAGEFILE: usize = 184;
const SPI_SIZE: usize = 256;
/// `SYSTEM_THREAD_INFORMATION` (x64): its size and the context switches' offset.
const STI_SIZE: usize = 80;
const STI_SWITCHES: usize = 64;
/// Its `ClientId.UniqueThread`.
const STI_THREAD_ID: usize = 48;
/// Its kernel and user times.
const STI_KERNEL: usize = 0;
const STI_USER: usize = 8;

/// This process, from the system's process list. `None` if the list couldn't be read or
/// this process isn't in it.
pub fn process_sample() -> Option<ProcessSample> {
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let mut returned = 0u32;
        // SAFETY: a writable buffer of the length given; class 5 is SystemProcessInformation.
        let status = unsafe {
            NtQuerySystemInformation(5, buf.as_mut_ptr(), buf.len() as u32, &mut returned)
        };
        if status == 0xC000_0004_u32 as i32 {
            buf.resize(buf.len() * 2, 0);
            continue;
        }
        if status != 0 {
            return None;
        }
        break;
    }
    let u32_at =
        |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap_or_default());
    let u64_at =
        |b: &[u8], o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap_or_default());
    // SAFETY: no arguments.
    let me = u64::from(unsafe { GetCurrentProcessId() });
    let mut at = 0usize;
    loop {
        let entry = &buf[at..];
        if u64_at(entry, SPI_PID) == me {
            let threads = u32_at(entry, SPI_THREADS);
            let threads = (0..threads as usize)
                .map(|i| {
                    let t = SPI_SIZE + i * STI_SIZE;
                    ThreadSample {
                        id: u64_at(entry, t + STI_THREAD_ID),
                        switches: u64::from(u32_at(entry, t + STI_SWITCHES)),
                        cpu: u64_at(entry, t + STI_KERNEL) + u64_at(entry, t + STI_USER),
                    }
                })
                .collect();
            return Some(ProcessSample {
                cpu: u64_at(entry, SPI_USER) + u64_at(entry, SPI_KERNEL),
                private_bytes: u64_at(entry, SPI_PAGEFILE),
                working_set_bytes: u64_at(entry, SPI_WORKING_SET),
                threads,
            });
        }
        let next = u32_at(entry, 0) as usize;
        if next == 0 {
            return None;
        }
        at += next;
    }
}
