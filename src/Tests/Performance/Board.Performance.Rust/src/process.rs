//! Process memory sampled in the measured process. Never substitute the
//! launcher's footprint or a guessed value for a missing platform counter.
use serde_json::{Value, json};

pub fn descriptors() -> Option<usize> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    // Exclude the directory descriptor opened for this enumeration.
    let open = std::fs::read_dir("/proc/self/fd")
        .expect("descriptor listing")
        .try_fold(0, |n, entry| entry.map(|_| n + 1))
        .expect("file descriptor");
    Some(open - 1)
}

#[cfg(target_os = "linux")]
pub fn footprint() -> Value {
    let status = std::fs::read_to_string("/proc/self/status").expect("Linux process status");
    let bytes = |field| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(field))
            .and_then(|line| line.split_whitespace().next())
            .and_then(|kb| kb.parse::<u64>().ok())
            .expect("process memory")
            * 1024
    };
    json!({"workingSetBytes":bytes("VmRSS:"),"processPeakBytes":bytes("VmHWM:")})
}

#[cfg(target_os = "windows")]
pub fn footprint() -> Value {
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::{GetCurrentProcess, GetProcessHandleCount},
    };
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let mut memory = PROCESS_MEMORY_COUNTERS {
        cb: size,
        ..Default::default()
    };
    let mut handles = 0;
    // SAFETY: the current process pseudo-handle is borrowed. The two calls
    // synchronously fill appropriately sized local variables without retaining them.
    let ok = unsafe {
        let current = GetCurrentProcess();
        GetProcessMemoryInfo(current, &mut memory, size) != 0
            && GetProcessHandleCount(current, &mut handles) != 0
    };
    assert!(
        ok,
        "Windows process counters: {}",
        std::io::Error::last_os_error()
    );
    // Some environments implement the query but return no peak or handle count.
    json!({"workingSetBytes": memory.WorkingSetSize,
        "processPeakBytes": (memory.PeakWorkingSetSize > 0).then_some(memory.PeakWorkingSetSize),
        "handles":(handles > 0).then_some(handles)})
}

#[cfg(target_os = "macos")]
pub fn footprint() -> Value {
    use std::mem::MaybeUninit;
    let mut info = MaybeUninit::<libc::proc_taskinfo>::uninit();
    let mut usage = MaybeUninit::<libc::rusage>::uninit();
    let size = size_of::<libc::proc_taskinfo>() as i32;
    // SAFETY: both calls receive the address of the exact native output
    // type. Check the returned byte count and success before reading fields.
    // Neither system call retains the pointer.
    let (working, peak) = unsafe {
        let read = libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        );
        assert_eq!(read, size, "Darwin task information");
        assert_eq!(
            libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()),
            0,
            "Darwin resource usage"
        );
        (
            info.assume_init().pti_resident_size,
            usage.assume_init().ru_maxrss,
        )
    };
    // ru_maxrss is already in bytes on Darwin.
    json!({"workingSetBytes":working, "processPeakBytes":(peak>0).then_some(peak)})
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub fn footprint() -> Value {
    json!({"workingSetBytes": null, "processPeakBytes": null})
}

#[test]
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn observes_current_process_in_bytes() {
    let mut memory = vec![0u8; 1024 * 1024];
    for byte in memory.iter_mut().step_by(4096) {
        *byte = std::hint::black_box(1);
    }
    let result = footprint();
    assert!(
        result["workingSetBytes"].as_u64().unwrap() >= memory.len() as u64,
        "{result}"
    );
    if cfg!(target_os = "linux") || !result["processPeakBytes"].is_null() {
        assert!(
            result["processPeakBytes"].as_u64().unwrap() >= memory.len() as u64,
            "{result}"
        );
    }
    if result.get("handles").is_some_and(|n| !n.is_null()) {
        assert!(result["handles"].as_u64().unwrap() > 0);
    }
    std::hint::black_box(memory);
}
