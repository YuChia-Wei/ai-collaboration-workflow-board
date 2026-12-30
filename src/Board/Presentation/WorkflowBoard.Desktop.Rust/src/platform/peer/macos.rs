use super::Callback;
pub(super) use accesskit_macos::SubclassingAdapter as Adapter;
use objc2::rc::Retained;
use objc2_app_kit::NSApplication;
use objc2_foundation::MainThreadMarker;

pub(super) fn attach(marker: &str, callback: Callback) -> Option<Adapter> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    let windows = app.windows();
    let mut matches = windows
        .iter()
        .filter(|window| !window.isVisible() && window.title().to_string() == marker);
    let window = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let view = window.contentView()?;
    // SAFETY: On AppKit's main thread we retain the hidden window's NSView
    // for this call. AccessKit retains the view until the adapter is dropped.
    Some(unsafe {
        Adapter::new(
            Retained::as_ptr(&view).cast_mut().cast(),
            callback.clone(),
            callback,
        )
    })
}
