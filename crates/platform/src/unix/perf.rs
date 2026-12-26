//! Process and thread samples are unavailable on Linux and macOS.

/// A thread's name. "" for now.
pub fn thread_name(_tid: u64) -> String {
    String::new()
}

/// One thread in [`ProcessSample`].
#[derive(Clone, Copy, Debug, Default)]
pub struct ThreadSample {
    pub id: u64,
    /// Its context switches so far: each one is the thread waking.
    pub switches: u64,
    /// Its CPU time so far, in 100 ns units.
    pub cpu: u64,
}

/// One look at this process.
#[derive(Clone, Debug, Default)]
pub struct ProcessSample {
    /// The CPU time so far, in 100 ns units.
    pub cpu: u64,
    /// The private bytes.
    pub private_bytes: u64,
    pub working_set_bytes: u64,
    /// Each thread.
    pub threads: Vec<ThreadSample>,
}

/// This process's counts. `None` for now.
pub fn process_sample() -> Option<ProcessSample> {
    None
}
