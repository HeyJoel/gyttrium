//! Opening a folder or file in the user's code editor.

use crate::terminal::{spawn_detached, split_template};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A known editor and where its command-line launcher lives on each OS.
struct Editor {
    id: &'static str,
    label: &'static str,
    /// The launcher's name on PATH.
    cli: &'static str,
    /// macOS: bundle id, and the launcher's path inside the .app.
    mac_bundle: &'static str,
    mac_cli: &'static str,
    /// Windows: launcher paths under %LOCALAPPDATA% / %ProgramFiles%.
    win: &'static [&'static str],
    /// Linux: absolute launcher paths to try when it isn't on PATH.
    linux: &'static [&'static str],
    /// Linux: Flatpak app id, if it's distributed that way.
    flatpak: &'static str,
}

const EDITORS: &[Editor] = &[
    Editor {
        id: "vscode",
        label: "VS Code",
        cli: "code",
        mac_bundle: "com.microsoft.VSCode",
        mac_cli: "Contents/Resources/app/bin/code",
        win: &[r"Programs\Microsoft VS Code\bin\code.cmd", r"Microsoft VS Code\bin\code.cmd"],
        linux: &["/snap/bin/code", "/usr/share/code/bin/code", "/usr/bin/code", "/opt/visual-studio-code/bin/code"],
        flatpak: "com.visualstudio.code",
    },
    Editor {
        id: "cursor",
        label: "Cursor",
        cli: "cursor",
        mac_bundle: "com.todesktop.230313mzl4w4u92",
        mac_cli: "Contents/Resources/app/bin/cursor",
        win: &[r"Programs\cursor\resources\app\bin\cursor.cmd"],
        linux: &["/usr/bin/cursor", "/opt/cursor/cursor"],
        flatpak: "",
    },
    Editor {
        id: "zed",
        label: "Zed",
        cli: "zed",
        mac_bundle: "dev.zed.Zed",
        mac_cli: "Contents/MacOS/cli",
        win: &[r"Programs\Zed\bin\zed.exe"],
        linux: &["/usr/bin/zed", "/usr/local/bin/zed"],
        flatpak: "dev.zed.Zed",
    },
    Editor {
        id: "sublime",
        label: "Sublime Text",
        cli: "subl",
        mac_bundle: "com.sublimetext.4",
        mac_cli: "Contents/SharedSupport/bin/subl",
        win: &[r"Sublime Text\subl.exe"],
        linux: &["/opt/sublime_text/sublime_text", "/snap/bin/subl"],
        flatpak: "com.sublimetext.three",
    },
];

#[derive(Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
}

pub fn presets() -> Vec<Preset> {
    EDITORS.iter().map(|e| Preset { id: e.id, label: e.label }).collect()
}

fn lossy(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// How to launch `e` here: a command line the path is appended to.
fn command_for(e: &Editor) -> Option<Vec<String>> {
    // Its command-line launcher, if installed (PATH includes the login
    // shell's; see sysenv).
    if let Some(p) = crate::sysenv::which(e.cli) {
        return Some(vec![lossy(&p)]);
    }
    if cfg!(target_os = "macos") {
        // Find the app wherever it's installed by bundle id (Spotlight), then
        // the usual folders, and use the launcher it ships.
        let mut apps: Vec<PathBuf> = Command::new("mdfind")
            .arg(format!("kMDItemCFBundleIdentifier == '{}'", e.mac_bundle))
            .stderr(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(PathBuf::from).collect())
            .unwrap_or_default();
        let app_name = format!("{}.app", if e.id == "vscode" { "Visual Studio Code" } else { e.label });
        apps.push(Path::new("/Applications").join(&app_name));
        if let Some(home) = std::env::var_os("HOME") {
            apps.push(Path::new(&home).join("Applications").join(&app_name));
        }
        if let Some(cli) = apps.iter().map(|a| a.join(e.mac_cli)).find(|c| c.is_file()) {
            return Some(vec![lossy(&cli)]);
        }
        // Spotlight off and an unusual location: Launch Services may still know it.
        let known = Command::new("open")
            .args(["-Rb", e.mac_bundle])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        return known.then(|| vec!["open".into(), "-b".into(), e.mac_bundle.into()]);
    }
    if cfg!(windows) {
        let roots: Vec<PathBuf> = ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"]
            .iter()
            .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
            .collect();
        return roots
            .iter()
            .flat_map(|r| e.win.iter().map(move |rel| r.join(rel)))
            .find(|p| p.is_file())
            .map(|p| vec![lossy(&p)]);
    }
    if let Some(p) = e.linux.iter().find(|p| Path::new(p).is_file()) {
        return Some(vec![p.to_string()]);
    }
    if e.flatpak.is_empty() {
        return None;
    }
    let flatpak = crate::sysenv::which("flatpak")?;
    let installed = Command::new(&flatpak)
        .args(["info", e.flatpak])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    installed.then(|| vec![lossy(&flatpak), "run".into(), e.flatpak.into()])
}

/// Open `path` in the chosen editor. `custom` (when non-empty) is a command
/// template using `{path}`; otherwise `preset` picks a known editor.
pub fn open(path: &Path, preset: &str, custom: &str) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("{} doesn't exist", path.display()));
    }
    let p = lossy(path);
    let argv = if !custom.trim().is_empty() {
        split_template(custom, &p)
    } else {
        let e = EDITORS.iter().find(|e| e.id == preset).ok_or_else(|| format!("unknown editor: {preset}"))?;
        let mut argv = command_for(e).ok_or_else(|| format!("couldn't find {}; is it installed?", e.label))?;
        argv.push(p);
        argv
    };
    let cwd = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    spawn_detached(&argv, cwd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_listed() {
        assert_eq!(presets()[0].id, "vscode");
        assert!(open(Path::new("/"), "nope", "").is_err());
    }

    /// Finds VS Code on this machine without opening it (dev machines only).
    #[cfg(target_os = "macos")]
    #[test]
    fn finds_vscode_if_installed() {
        if Path::new("/Applications/Visual Studio Code.app").exists() {
            let cmd = command_for(&EDITORS[0]).expect("VS Code is installed");
            assert!(cmd[0].ends_with("/bin/code"), "{cmd:?}");
        }
    }
}
