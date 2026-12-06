//! Native window menu. Custom items are forwarded to the frontend as a
//! `menu` event carrying the item id.

use tauri::menu::{Menu, MenuItemBuilder, SubmenuBuilder};
use tauri::{App, Emitter, Runtime};

pub fn install<R: Runtime>(app: &mut App<R>) -> tauri::Result<()> {
    let item = |id: &str, text: &str, accel: &str| MenuItemBuilder::with_id(id, text).accelerator(accel).build(app);

    // Our own About dialog, which also shows what the app is using (the system's panel can't).
    let about = MenuItemBuilder::with_id("about", "About Gyttrium").build(app)?;
    let updates = MenuItemBuilder::with_id("check_updates", "Check for Updates…").build(app)?;
    let settings =
        item("settings", if cfg!(target_os = "macos") { "Settings…" } else { "Preferences…" }, "CmdOrCtrl+,")?;

    // Tabs. Close Tab closes the window when tabs are off or none are open
    // (the frontend decides). Ctrl+Tab and ⌘1…9 are handled by the page.
    let new_tab = item("new_tab", "New Tab", "CmdOrCtrl+T")?;
    let reopen_tab = item("reopen_tab", "Reopen Closed Tab", "CmdOrCtrl+Shift+T")?;
    let close_tab = item("close_tab", "Close Tab", "CmdOrCtrl+W")?;
    let (prev_keys, next_keys) = if cfg!(target_os = "macos") {
        ("Cmd+Shift+BracketLeft", "Cmd+Shift+BracketRight")
    } else {
        ("Ctrl+PageUp", "Ctrl+PageDown")
    };
    let prev_tab = item("prev_tab", "Show Previous Tab", prev_keys)?;
    let next_tab = item("next_tab", "Show Next Tab", next_keys)?;

    let edit = SubmenuBuilder::new(app, "Edit").undo().redo().separator().cut().copy().paste().select_all().build()?;

    let view = SubmenuBuilder::new(app, "View")
        .item(&item("refresh", "Refresh", "CmdOrCtrl+R")?)
        .item(&item("reload", "Reload Interface", "CmdOrCtrl+Shift+R")?)
        .separator()
        .item(&item("toggle_sidebar", "Toggle Sidebar", "CmdOrCtrl+B")?)
        .item(&item("review_mode", "Review Mode", "CmdOrCtrl+Shift+Enter")?)
        .separator()
        .item(&item("ui_zoom_in", "Larger Text", "CmdOrCtrl+=")?)
        .item(&item("ui_zoom_out", "Smaller Text", "CmdOrCtrl+-")?)
        .item(&item("ui_zoom_reset", "Actual Text Size", "CmdOrCtrl+0")?)
        .separator()
        .item(&item("diff_zoom_in", "Larger Diff Text", "CmdOrCtrl+Alt+=")?)
        .item(&item("diff_zoom_out", "Smaller Diff Text", "CmdOrCtrl+Alt+-")?)
        .item(&item("diff_zoom_reset", "Actual Diff Text Size", "CmdOrCtrl+Alt+0")?)
        .build()?;

    #[cfg(target_os = "macos")]
    let menu = {
        let app_menu = SubmenuBuilder::new(app, "Gyttrium")
            .item(&about)
            .item(&updates)
            .separator()
            .item(&settings)
            .separator()
            .services()
            .separator()
            .hide()
            .hide_others()
            .show_all()
            .separator()
            .quit()
            .build()?;
        let file = SubmenuBuilder::new(app, "File")
            .item(&new_tab)
            .item(&reopen_tab)
            .separator()
            .item(&close_tab)
            .item(&item("close_window", "Close Window", "Cmd+Shift+W")?)
            .build()?;
        let window = SubmenuBuilder::new(app, "Window")
            .item(&prev_tab)
            .item(&next_tab)
            .separator()
            .minimize()
            .maximize()
            .build()?;
        Menu::with_items(app, &[&app_menu, &file, &edit, &view, &window])?
    };

    #[cfg(not(target_os = "macos"))]
    let menu = {
        let file = SubmenuBuilder::new(app, "File")
            .item(&new_tab)
            .item(&reopen_tab)
            .item(&close_tab)
            .separator()
            .item(&prev_tab)
            .item(&next_tab)
            .separator()
            .item(&settings)
            .item(&updates)
            .item(&about)
            .separator()
            .quit()
            .build()?;
        Menu::with_items(app, &[&file, &edit, &view])?
    };

    // Windows has no native title bar (tauri.windows.conf.json), so no menu
    // bar: the page draws this menu and handles its shortcuts (lib/appMenu.ts).
    #[cfg(not(windows))]
    app.set_menu(menu)?;
    #[cfg(windows)]
    let _ = menu;
    app.on_menu_event(|app, event| {
        let _ = app.emit("menu", event.id().0.clone());
    });
    Ok(())
}
