//! macOS 27 stopped acting on double-clicks in the empty part of a
//! transparent title bar (ours is, so it can take the header bars' colour):
//! AppKit starts a window move on the first click and ignores the second,
//! logging "Window move completed without beginning". Double-clicking the
//! title text still works. A plain AppKit window with
//! `titlebarAppearsTransparent` does the same, so it isn't Tauri.
//!
//! So we watch for the second click of a double-click on the title bar and
//! carry out the system's "double-click a window's title bar" action
//! ourselves. Buttons and the title (both controls) are left to AppKit.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::runtime::NSObjectProtocol;
use objc2::{ClassType, MainThreadMarker};
use objc2_app_kit::{NSControl, NSEvent, NSEventMask};
use objc2_foundation::{NSUserDefaults, ns_string};

/// Install the handler. Call once, on the main thread.
pub fn install() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let handler = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        let ev = unsafe { event.as_ref() };
        if handle_double_click(ev, mtm) { std::ptr::null_mut() } else { event.as_ptr() }
    });
    let monitor =
        unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown, &handler) };
    // The monitor lasts as long as the app.
    std::mem::forget(monitor);
}

/// Act on a double-click in a title bar's empty space; true if we did.
fn handle_double_click(ev: &NSEvent, mtm: MainThreadMarker) -> bool {
    if ev.clickCount() != 2 {
        return false;
    }
    let Some(win) = ev.window(mtm) else { return false };
    let at = ev.locationInWindow();
    // The title bar is the part of the window above the content.
    let content = win.contentLayoutRect();
    if at.y < content.origin.y + content.size.height {
        return false;
    }
    let frame_view = win.contentView().and_then(|v| unsafe { v.superview() });
    if let Some(hit) = frame_view.and_then(|v| v.hitTest(at)) {
        if hit.isKindOfClass(NSControl::class()) {
            return false;
        }
    }
    let setting = NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleActionOnDoubleClick"));
    match crate::sysenv::double_click_action(&setting.map(|s| s.to_string()).unwrap_or_default()).as_str() {
        "minimize" => win.performMiniaturize(None),
        "none" => {}
        _ => win.performZoom(None),
    }
    true
}
