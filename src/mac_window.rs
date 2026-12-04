//! macOS: what GPUI doesn't do for the main window.

use gpui_kit::Window;
use objc2::rc::Retained;
use objc2_app_kit::{NSView, NSWindow, NSWindowCollectionBehavior};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn ns_window(window: &Window) -> Option<Retained<NSWindow>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // SAFETY: GPUI's AppKit handle points at the window's live NSView.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    view.window()
}

/// Turns on the green button. The window can't be resized, which turns
/// full screen off unless asked for; it keeps its size there.
pub fn allow_full_screen(window: &Window) {
    if let Some(window) = ns_window(window) {
        window.setCollectionBehavior(
            window.collectionBehavior() | NSWindowCollectionBehavior::FullScreenPrimary,
        );
    }
}

/// Takes the window off screen without closing it, so its scan stays ready.
pub fn hide(window: &Window) {
    if let Some(window) = ns_window(window) {
        window.orderOut(None);
    }
}
