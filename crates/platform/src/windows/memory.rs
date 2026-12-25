//! Private bytes, the heaps' size and their compaction; for the measurements, the commit
//! charge and the private allocations.

/// This process's private bytes (what Task Manager calls the commit size).
pub fn private_bytes() -> u64 {
    counters().map_or(0, |c| c.private as u64)
}

/// The part of them in memory, which is Task Manager's Memory column. 0 before Windows 10
/// 22H2, which doesn't say.
pub fn private_resident() -> u64 {
    counters().map_or(0, |c| c.private_working_set as u64)
}

/// `PROCESS_MEMORY_COUNTERS_EX2`. An older Windows takes only its first part, `_EX`.
#[repr(C)]
#[derive(Default)]
struct Counters {
    cb: u32,
    page_faults: u32,
    peak_working_set: usize,
    working_set: usize,
    quota_peak_paged: usize,
    quota_paged: usize,
    quota_peak_nonpaged: usize,
    quota_nonpaged: usize,
    pagefile: usize,
    peak_pagefile: usize,
    private: usize,
    private_working_set: usize,
    shared_commit: u64,
}

fn counters() -> Option<Counters> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    let whole = std::mem::size_of::<Counters>();
    [whole, std::mem::offset_of!(Counters, private_working_set)]
        .into_iter()
        .find_map(|size| {
            let mut c = Counters {
                cb: size as u32,
                ..Default::default()
            };
            // SAFETY: this process's pseudo-handle and a counters struct of at least that size.
            let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
            (ok != 0).then_some(c)
        })
}

/// This process's memory on the chip of that name: what is near the chip (its own, or its part
/// of the PC's if it has none) and the rest. DXGI counts it, without a device. Not known before
/// a device has loaded DXGI.
pub fn graphics(chip: &str) -> Option<[u64; 2]> {
    use std::ffi::c_void;
    use windows::Win32::Graphics::Dxgi::{
        DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
        DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIFactory1,
    };
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::core::{GUID, HRESULT, Interface, s, w};

    type Create = unsafe extern "system" fn(*const GUID, *mut *mut c_void) -> HRESULT;
    // SAFETY: a loaded library's documented function with its own signature, whose new factory
    // this owns, and plain queries on it and its adapters.
    unsafe {
        let dxgi = GetModuleHandleW(w!("dxgi.dll")).ok()?;
        let create = GetProcAddress(dxgi, s!("CreateDXGIFactory1"))?;
        let create = std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(create);
        let mut factory = std::ptr::null_mut();
        create(&IDXGIFactory1::IID, &mut factory).ok().ok()?;
        let factory = IDXGIFactory1::from_raw(factory);
        let adapter = (0..)
            .map_while(|n| factory.EnumAdapters1(n).ok())
            .find(|adapter| {
                adapter.GetDesc1().is_ok_and(|about| {
                    let name = about.Description.split(|&c| c == 0).next();
                    String::from_utf16_lossy(name.unwrap_or_default()) == chip
                })
            })?
            .cast::<IDXGIAdapter3>()
            .ok()?;
        let used = |group| {
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            adapter.QueryVideoMemoryInfo(0, group, &mut info).ok()?;
            Some(info.CurrentUsage)
        };
        Some([
            used(DXGI_MEMORY_SEGMENT_GROUP_LOCAL)?,
            used(DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL)?,
        ])
    }
}

/// The graphics drivers' libraries in this process: all that Windows' driver store has here.
pub fn graphics_drivers() -> Vec<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32EnumProcessModules(
            process: isize,
            modules: *mut isize,
            cb: u32,
            need: *mut u32,
        ) -> i32;
        fn GetModuleFileNameW(module: isize, name: *mut u16, len: u32) -> u32;
    }
    let mut modules = [0isize; 512];
    let mut need = 0;
    let cb = std::mem::size_of_val(&modules) as u32;
    // SAFETY: this process's pseudo-handle and a buffer of `cb` bytes.
    if unsafe { K32EnumProcessModules(GetCurrentProcess(), modules.as_mut_ptr(), cb, &mut need) }
        == 0
    {
        return Vec::new();
    }
    let count = need as usize / std::mem::size_of::<isize>();
    let paths = modules.iter().take(count).map(|&module| {
        let mut path = [0u16; 512];
        // SAFETY: a module of this process and a buffer of that many characters.
        let len = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) };
        String::from_utf16_lossy(&path[..(len as usize).min(path.len())]).to_lowercase()
    });
    paths
        .filter(|path| path.contains(r"\driverstore\filerepository\"))
        .filter_map(|path| Some(path.rsplit_once('\\')?.1.to_owned()))
        .collect()
}

/// Nothing to tune on Windows: the heap gives its big blocks back as they're freed (Linux's
/// version keeps glibc doing the same).
#[inline]
pub fn tune_allocator() {}

/// Hands the heaps' free pages back to Windows. What was just let go is mostly free blocks
/// inside the heaps (a cover is under the heap's 512 KB threshold for a block of its own), and
/// a heap keeps free pages committed, so they'd still count as private memory.
///
/// First the low-fragmentation heap's caches (`HeapOptimizeResources`): the small blocks freed
/// sit there, committed, where `HeapCompact` doesn't reach. How much varied from run to run,
/// 0 to ~14 MB at 4K (2026-11-19); let go, minimised was ~6 MB lower on average. Then
/// `HeapCompact` on each heap.
pub fn compact_heaps() {
    /// `HEAP_OPTIMIZE_RESOURCES_INFORMATION`.
    #[repr(C)]
    struct OptimizeResources {
        version: u32,
        flags: u32,
    }
    /// `HeapOptimizeResources` in `HEAP_INFORMATION_CLASS`.
    const HEAP_OPTIMIZE_RESOURCES: i32 = 3;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcessHeaps(count: u32, heaps: *mut isize) -> u32;
        fn HeapCompact(heap: isize, flags: u32) -> usize;
        fn HeapSetInformation(
            heap: isize,
            class: i32,
            info: *const OptimizeResources,
            len: usize,
        ) -> i32;
    }
    let info = OptimizeResources {
        // HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION
        version: 1,
        flags: 0,
    };
    // SAFETY: no heap (0) means every heap of the process with a low-fragmentation heap; the
    // structure is the one the class takes, of the size passed, and lives for the call.
    unsafe {
        HeapSetInformation(
            0,
            HEAP_OPTIMIZE_RESOURCES,
            &info,
            std::mem::size_of::<OptimizeResources>(),
        )
    };
    let mut heaps = [0isize; 32];
    // SAFETY: a buffer of `heaps.len()` handles; the call fills at most that many.
    let n = unsafe { GetProcessHeaps(heaps.len() as u32, heaps.as_mut_ptr()) } as usize;
    for &heap in &heaps[..n.min(heaps.len())] {
        // SAFETY: a heap of this process, from GetProcessHeaps.
        unsafe { HeapCompact(heap, 0) };
    }
}

/// The process's commit charge now and at its peak, in bytes. `None` if Windows didn't say.
#[cfg(feature = "perf")]
pub fn commit_charge() -> Option<(usize, usize)> {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut c = PROCESS_MEMORY_COUNTERS::default();
    // SAFETY: the pseudo-handle of the current process is always valid, and `c` is a live
    // local of the size passed.
    unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut c,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
    }
    .ok()?;
    Some((c.PagefileUsage, c.PeakPagefileUsage))
}

/// The process heaps' allocated and committed bytes, from their summaries (`HeapSummary`).
pub fn heap_summary() -> (usize, usize) {
    #[repr(C)]
    struct HeapSummary {
        cb: u32,
        allocated: usize,
        committed: usize,
        reserved: usize,
        max_reserve: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcessHeaps(n: u32, heaps: *mut isize) -> u32;
        fn HeapSummary(heap: isize, flags: u32, s: *mut HeapSummary) -> i32;
    }
    let mut heaps = [0isize; 64];
    // SAFETY: a buffer of 64 handles.
    let n = unsafe { GetProcessHeaps(64, heaps.as_mut_ptr()) } as usize;
    let (mut allocated, mut committed) = (0, 0);
    for &h in &heaps[..n.min(64)] {
        let mut s = HeapSummary {
            cb: std::mem::size_of::<HeapSummary>() as u32,
            allocated: 0,
            committed: 0,
            reserved: 0,
            max_reserve: 0,
        };
        // SAFETY: a heap handle from GetProcessHeaps and a sized summary.
        if unsafe { HeapSummary(h, 0, &mut s) } != 0 {
            allocated += s.allocated;
            committed += s.committed;
        }
    }
    (allocated, committed)
}

/// The committed private bytes of each allocation in the process's address space (its
/// regions summed by allocation base), in address order.
#[cfg(feature = "perf")]
pub fn private_allocations() -> Vec<usize> {
    // The `windows` crate's, as the harness's `perf::private_regions` declares its own.
    use windows::Win32::System::Memory::{
        MEM_COMMIT, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, VirtualQuery,
    };

    let mut by_base: std::collections::BTreeMap<usize, usize> = Default::default();
    let mut addr = 0usize;
    loop {
        let mut m = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: querying our own address space into a sized struct.
        let got = unsafe {
            VirtualQuery(
                Some(addr as *const std::ffi::c_void),
                &mut m,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if got == 0 {
            break;
        }
        if m.State == MEM_COMMIT && m.Type == MEM_PRIVATE {
            *by_base.entry(m.AllocationBase as usize).or_default() += m.RegionSize;
        }
        if m.RegionSize == 0 {
            break;
        }
        addr = m.BaseAddress as usize + m.RegionSize;
    }
    by_base.into_values().collect()
}
