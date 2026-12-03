//! Native window menu. Custom items are forwarded to the frontend as a
//! `menu` event carrying the item id.

use tauri::menu::{Menu, MenuItemBuilder, SubmenuBuilder};
use tauri::{App, Emitter, Runtime};

pub fn install<R: Runtime>(app: &mut App<R>) -> tauri::Result<()> {
    let item = |id: &str, text: &str, accel: &str| MenuItemBuilder::with_id(id, text).accelerator(accel).build(app);

    let updates = MenuItemBuilder::with_id("check_updates", "Check for Updates…").build(app)?;
    let settings =
        item("settings", if cfg!(target_os = "macos") { "Settings…" } else { "Preferences…" }, "CmdOrCtrl+,")?;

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
            .about(None)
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
        let window = SubmenuBuilder::new(app, "Window").minimize().maximize().separator().close_window().build()?;
        Menu::with_items(app, &[&app_menu, &edit, &view, &window])?
    };

    #[cfg(not(target_os = "macos"))]
    let menu = {
        let file = SubmenuBuilder::new(app, "File").item(&settings).item(&updates).separator().quit().build()?;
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
