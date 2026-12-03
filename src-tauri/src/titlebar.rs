//! macOS: double-clicking the title bar.
//!
//! The window uses an overlay title bar (tauri.macos.conf.json): the page
//! draws the title strip under the traffic lights, so AppKit never sees a
//! click on the title bar. The page spots a double-click on the strip's empty
//! space and calls `double_click`, which does what macOS's "Double-click a
//! window's title bar to" setting says.

use objc2::MainThreadMarker;
use objc2_app_kit::NSWindow;
use objc2_foundation::{NSUserDefaults, ns_string};

/// Zoom, minimise or do nothing, per the system setting.
pub fn double_click(window: &tauri::Window) -> Result<(), String> {
    // The raw pointer isn't Send; carry it to the main thread as an address.
    let ns_window = window.ns_window().map_err(|e| e.to_string())? as usize;
    window
        .run_on_main_thread(move || {
            if MainThreadMarker::new().is_none() {
                return;
            }
            // SAFETY: Tauri's window owns the NSWindow and outlives this call,
            // which runs on the main thread as AppKit requires.
            let win = unsafe { &*(ns_window as *const NSWindow) };
            let setting = NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleActionOnDoubleClick"));
            match double_click_action(&setting.map(|s| s.to_string()).unwrap_or_default()) {
                Action::Minimize => win.performMiniaturize(None),
                Action::None => {}
                Action::Zoom => win.performZoom(None),
            }
        })
        .map_err(|e| e.to_string())
}

#[derive(Debug, PartialEq)]
enum Action {
    Zoom,
    Minimize,
    None,
}

/// macOS's "Double-click a window's title bar to" setting.
fn double_click_action(setting: &str) -> Action {
    match setting.trim() {
        "Minimize" => Action::Minimize,
        "None" | "No Action" => Action::None,
        // "Maximize", "Fill" (newer macOS) and unset all zoom.
        _ => Action::Zoom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_double_click_setting() {
        assert_eq!(double_click_action("Minimize\n"), Action::Minimize);
        assert_eq!(double_click_action("None"), Action::None);
        assert_eq!(double_click_action("Maximize"), Action::Zoom);
        assert_eq!(double_click_action(""), Action::Zoom);
    }
}
