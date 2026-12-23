//! This process's library search, and child processes: no console window, and the job that
//! ends them with the app.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::os::windows::process::CommandExt;
use std::process::Command;

use windows::Win32::Foundation::{ERROR_INVALID_PARAMETER, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::core::PCWSTR;

/// Has Windows look for every library this process loads by name in System32 alone, from now
/// on: not beside the exe, in the current folder or on the path. One loaded by its full path
/// (a graphics driver, WebView2) still loads. For the libraries the exe is linked to, which
/// load before any code runs, the linker's flag says the same (apps/featherplay/build.rs).
pub fn load_from_system_only() {
    // SAFETY: takes one flag and changes only this process's search path.
    // It fails only for a flag Windows doesn't know; the default search stays then.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Starts `cmd`'s process without a console window: a console program started from a GUI
/// app would open one.
pub fn no_console_window(cmd: &mut Command) {
    cmd.creation_flags(CREATE_NO_WINDOW);
}

/// Nothing to do on Windows, where a child is tied to the app after it starts, by
/// [`kill_on_close`]. (Linux ties it as it starts.)
pub fn end_with_app(_cmd: &mut Command) {}

/// Whether the process `pid` runs. One that can't be asked about does.
pub fn runs(pid: u32) -> bool {
    // SAFETY: plain values; the handle is this function's own.
    match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
        Ok(process) => {
            // SAFETY: the handle just opened, owned here alone.
            let process = unsafe { OwnedHandle::from_raw_handle(process.0) };
            // SAFETY: a live handle. A process that ended stays signalled while one is open.
            unsafe { WaitForSingleObject(HANDLE(process.as_raw_handle()), 0) != WAIT_OBJECT_0 }
        }
        // What Windows says of an id no process has.
        Err(e) => e.code() != ERROR_INVALID_PARAMETER.to_hresult(),
    }
}

/// Runs `spawn` here and returns what it returned. (Linux starts tied children on a thread
/// of their own.)
pub fn spawn_tied<T: Send + 'static>(spawn: impl FnOnce() -> T + Send + 'static) -> T {
    spawn()
}

/// What names a started child to [`kill_on_close`]: its process handle, as
/// `tokio::process::Child::raw_handle` gives it.
pub type ChildHandle = RawHandle;

/// A job that ends the process in it when the job's last handle closes.
pub struct Job {
    handle: OwnedHandle,
}

impl Job {
    /// Ends every process in the job now, as closing it would.
    pub(crate) fn end(&self) {
        // SAFETY: `handle` is a live job handle we own.
        unsafe {
            let _ = TerminateJobObject(HANDLE(self.handle.as_raw_handle()), 1);
        }
    }
}

/// A job that ends `process` when its last handle closes: when it's dropped, or when this
/// process ends, however it ends. `process` must be a live child's handle.
pub fn kill_on_close(process: ChildHandle) -> io::Result<Job> {
    // SAFETY: no security attributes (not inheritable) and no name.
    let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }?;
    // SAFETY: CreateJobObjectW succeeded; the handle is ours alone.
    let job = unsafe { OwnedHandle::from_raw_handle(job.0) };
    let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: `info` is the structure JobObjectExtendedLimitInformation expects, with its
    // size; `job` is ours, and `process` is the live child's handle, owned by its `Child`.
    unsafe {
        SetInformationJobObject(
            HANDLE(job.as_raw_handle()),
            JobObjectExtendedLimitInformation,
            (&raw const info).cast(),
            size_of_val(&info) as u32,
        )?;
        AssignProcessToJobObject(HANDLE(job.as_raw_handle()), HANDLE(process))?;
    }
    Ok(Job { handle: job })
}

#[cfg(test)]
mod tests {
    use std::os::windows::io::AsRawHandle;
    use std::time::Duration;

    #[test]
    fn a_process_runs_until_it_ends() {
        assert!(super::runs(std::process::id()));
        let mut child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(super::runs(child.id()));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!super::runs(child.id()));
    }

    /// A library beside the exe isn't found by its name. The file is a copy of one of Windows'
    /// own, under a name of its own.
    #[test]
    fn a_library_beside_the_exe_is_not_loaded() {
        use windows::Win32::Foundation::FreeLibrary;
        use windows::Win32::System::LibraryLoader::LoadLibraryW;
        use windows::core::HSTRING;

        let name = format!("beside-{}.dll", std::process::id());
        let beside = std::env::current_exe().unwrap().with_file_name(&name);
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        std::fs::copy(system.join("System32").join("avrt.dll"), &beside).unwrap();
        // SAFETY: a copy of Windows' own avrt.dll, or nothing; freed before the file goes.
        let loads = || unsafe {
            LoadLibraryW(&HSTRING::from(&name))
                .map(|library| FreeLibrary(library))
                .is_ok()
        };
        let before = loads();
        super::load_from_system_only();
        let after = loads();
        std::fs::remove_file(&beside).unwrap();
        assert!(before, "the test's own file loads by default");
        assert!(!after, "loaded from beside the exe");
    }

    /// The preprocessing child's job ends it when the job's handle closes, as it does when
    /// the app exits or crashes.
    #[test]
    fn the_preprocessor_ends_when_its_job_closes() {
        let mut child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let job = super::kill_on_close(child.as_raw_handle()).unwrap();
        assert!(child.try_wait().unwrap().is_none(), "running in its job");
        drop(job);
        for _ in 0..250 {
            if child.try_wait().unwrap().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = child.kill();
        panic!("the child outlived its job");
    }
}
