use super::Callback;
pub(super) use accesskit_windows::SubclassingAdapter as Adapter;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{
            EnumThreadWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
        },
    },
    core::BOOL,
};

// EnumThreadWindows only inspects our own GUI thread's non-child windows.
// Collect the handles before querying their titles (WM_GETTEXT can reenter).
unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: enumerate() passes the live, exclusively borrowed vector below
    // to a synchronous Win32 callback on this thread.
    let candidates = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
    candidates.push(window);
    BOOL(1)
}

fn enumerate() -> Vec<HWND> {
    let mut candidates = Vec::<HWND>::new();
    let data = LPARAM(std::ptr::from_mut(&mut candidates) as isize);
    // SAFETY: Windows stops calling collect before this function returns.
    let complete = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(collect), data) };
    if !complete.as_bool() {
        candidates.clear();
    }
    candidates
}

fn hidden_here(window: HWND) -> bool {
    // SAFETY: Win32 validates a candidate handle. Reject destroyed, moved
    // or visible windows, including any that are no longer owned by us.
    unsafe {
        GetWindowThreadProcessId(window, None) == GetCurrentThreadId()
            && !IsWindowVisible(window).as_bool()
    }
}

pub(super) fn attach(marker: &str, callback: Callback) -> Option<Adapter> {
    let mut matches = enumerate().into_iter().filter(|&window| {
        if !hidden_here(window) {
            return false;
        }
        let mut title = [0u16; 128];
        // SAFETY: GetWindowTextW receives a writable buffer with its length.
        let len = unsafe { GetWindowTextW(window, &mut title) };
        len > 0
            && title[..len as usize]
                .iter()
                .copied()
                .eq(marker.encode_utf16())
    });
    let window = matches.next()?;
    if matches.next().is_some() || !hidden_here(window) {
        return None;
    }
    Some(Adapter::new(window, callback.clone(), callback))
}
