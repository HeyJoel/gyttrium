//! Opening a folder in the user's terminal app.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
}

/// Terminal choices offered on this OS ("default" first).
pub fn presets() -> Vec<Preset> {
    let list: &[(&str, &str)] = if cfg!(target_os = "macos") {
        &[
            ("default", "Terminal (macOS default)"),
            ("iterm", "iTerm2"),
            ("warp", "Warp"),
            ("ghostty", "Ghostty"),
            ("wezterm", "WezTerm"),
            ("kitty", "kitty"),
            ("alacritty", "Alacritty"),
        ]
    } else if cfg!(windows) {
        &[
            ("default", "Windows Terminal (falls back to PowerShell)"),
            ("powershell", "PowerShell"),
            ("cmd", "Command Prompt"),
        ]
    } else {
        &[
            ("default", "System default (x-terminal-emulator)"),
            ("gnome-terminal", "GNOME Terminal"),
            ("konsole", "Konsole"),
            ("xfce4-terminal", "Xfce Terminal"),
            ("kitty", "kitty"),
            ("alacritty", "Alacritty"),
            ("wezterm", "WezTerm"),
            ("xterm", "xterm"),
        ]
    };
    list.iter().map(|&(id, label)| Preset { id, label }).collect()
}

/// Split a command template like a shell would (quotes group words) and
/// substitute `{path}`.
fn split_template(template: &str, path: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for c in template.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (_, c) => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        args.push(cur);
    }
    let has_placeholder = args.iter().any(|a| a.contains("{path}"));
    let mut out: Vec<String> = args.into_iter().map(|a| a.replace("{path}", path)).collect();
    if !has_placeholder {
        out.push(path.to_string());
    }
    out
}

fn on_path(bin: &str) -> bool {
    crate::sysenv::which(bin).is_some()
}

/// The command line for a preset on this OS.
fn preset_command(preset: &str, path: &str) -> Result<Vec<String>, String> {
    let v = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    if cfg!(target_os = "macos") {
        let app = match preset {
            "default" => "Terminal",
            "iterm" => "iTerm",
            "warp" => "Warp",
            "ghostty" => "Ghostty",
            "wezterm" => "WezTerm",
            "kitty" => "kitty",
            "alacritty" => "Alacritty",
            other => return Err(format!("unknown terminal: {other}")),
        };
        // `open -a App <folder>` opens a new window in that folder.
        return Ok(v(&["open", "-a", app, path]));
    }
    if cfg!(windows) {
        return Ok(match preset {
            "default" if on_path("wt.exe") => v(&["wt.exe", "-d", path]),
            "default" | "powershell" => v(&["cmd", "/c", "start", "", "powershell", "-NoExit", "-Command", &format!("Set-Location -LiteralPath '{}'", path.replace('\'', "''"))]),
            "cmd" => v(&["cmd", "/c", "start", "", "cmd", "/k", &format!("cd /d \"{path}\"")]),
            other => return Err(format!("unknown terminal: {other}")),
        });
    }
    // Linux / other Unix: each terminal names its "start in this folder" flag differently.
    let pick = |name: &str| -> Option<Vec<String>> {
        if !on_path(name) {
            return None;
        }
        Some(match name {
            "gnome-terminal" | "xfce4-terminal" | "alacritty" => v(&[name, "--working-directory", path]),
            "konsole" => v(&[name, "--workdir", path]),
            "kitty" => v(&[name, "--directory", path]),
            "wezterm" => v(&[name, "start", "--cwd", path]),
            _ => v(&[name]), // started with its working directory set below
        })
    };
    let candidates: &[&str] = if preset == "default" {
        &["x-terminal-emulator", "gnome-terminal", "konsole", "xfce4-terminal", "kitty", "alacritty", "wezterm", "xterm"]
    } else {
        std::slice::from_ref(&preset)
    };
    candidates
        .iter()
        .find_map(|c| pick(c))
        .ok_or_else(|| format!("couldn't find {}", if preset == "default" { "a terminal" } else { preset }))
}

/// Open `path` in the chosen terminal. `custom` (when non-empty) is a
/// command template using `{path}`; otherwise `preset` picks a known app.
pub fn open(path: &Path, preset: &str, custom: &str) -> Result<(), String> {
    if !path.is_dir() {
        return Err(format!("{} doesn't exist", path.display()));
    }
    let p = path.to_string_lossy();
    let argv = if custom.trim().is_empty() {
        preset_command(preset, &p)?
    } else {
        split_template(custom, &p)
    };
    let (bin, rest) = argv.split_first().ok_or("empty terminal command")?;
    let mut cmd = Command::new(bin);
    cmd.args(rest)
        .current_dir(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    // Detached: we don't wait for the terminal to exit.
    cmd.spawn().map_err(|e| format!("couldn't start {bin}: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates() {
        assert_eq!(split_template("open -a iTerm {path}", "/a b"), ["open", "-a", "iTerm", "/a b"]);
        assert_eq!(split_template("open -a \"My Term\"", "/x"), ["open", "-a", "My Term", "/x"]);
        assert_eq!(split_template("kitty --directory={path}", "/x"), ["kitty", "--directory=/x"]);
        assert_eq!(split_template("wt -d '{path}' -p ''", "/x"), ["wt", "-d", "/x", "-p", ""]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_presets() {
        assert_eq!(preset_command("iterm", "/x").unwrap(), ["open", "-a", "iTerm", "/x"]);
        assert_eq!(preset_command("default", "/x").unwrap(), ["open", "-a", "Terminal", "/x"]);
        assert!(preset_command("nope", "/x").is_err());
        assert!(presets().iter().any(|p| p.id == "iterm"));
    }

    /// Finds VS Code on this machine without opening it (dev machines only).
    #[cfg(target_os = "macos")]
    #[test]
    fn finds_vscode_if_installed() {
        if Path::new("/Applications/Visual Studio Code.app").exists() {
            let cmd = vscode_command().expect("VS Code is installed");
            assert!(cmd[0].ends_with("/bin/code"), "{cmd:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// Opening files and folders in other apps
// ---------------------------------------------------------------------------

/// Open a file with the OS's default app for its type.
pub fn open_default(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("{} doesn't exist", path.display()));
    }
    let p = path.to_string_lossy().into_owned();
    let argv: Vec<String> = if cfg!(target_os = "macos") {
        vec!["open".into(), p]
    } else if cfg!(windows) {
        vec!["cmd".into(), "/c".into(), "start".into(), "".into(), p]
    } else {
        vec!["xdg-open".into(), p]
    };
    spawn_detached(&argv, path.parent().unwrap_or(path))
}

/// How to launch VS Code here: a command line to which the path is added.
fn vscode_command() -> Option<Vec<String>> {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    // The `code` command, if the user has it (PATH includes the login
    // shell's; see sysenv).
    if let Some(p) = crate::sysenv::which("code") {
        return Some(vec![s(&p)]);
    }
    if cfg!(target_os = "macos") {
        // Find the app wherever it's installed via its bundle id, and use the
        // `code` script it ships (Spotlight first; then the usual folders).
        let mut apps: Vec<PathBuf> = Command::new("mdfind")
            .arg("kMDItemCFBundleIdentifier == 'com.microsoft.VSCode'")
            .stderr(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(PathBuf::from).collect())
            .unwrap_or_default();
        apps.push("/Applications/Visual Studio Code.app".into());
        if let Some(home) = std::env::var_os("HOME") {
            apps.push(Path::new(&home).join("Applications/Visual Studio Code.app"));
        }
        if let Some(cli) = apps.iter().map(|a| a.join("Contents/Resources/app/bin/code")).find(|c| c.is_file()) {
            return Some(vec![s(&cli)]);
        }
        // Spotlight off and an unusual location: Launch Services still knows it.
        let known = Command::new("open").args(["-Ra", "Visual Studio Code"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        return known.is_ok_and(|st| st.success()).then(|| ["open", "-b", "com.microsoft.VSCode"].map(String::from).to_vec());
    }
    if cfg!(windows) {
        let mut dirs = Vec::new();
        if let Some(d) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(Path::new(&d).join(r"Programs\Microsoft VS Code"));
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(d) = std::env::var_os(var) {
                dirs.push(Path::new(&d).join("Microsoft VS Code"));
            }
        }
        return dirs.iter().map(|d| d.join(r"bin\code.cmd")).find(|c| c.is_file()).map(|c| vec![s(&c)]);
    }
    // Linux: snap / .deb / .rpm locations, then Flatpak.
    for p in ["/snap/bin/code", "/usr/share/code/bin/code", "/usr/bin/code", "/opt/visual-studio-code/bin/code"] {
        if Path::new(p).is_file() {
            return Some(vec![p.into()]);
        }
    }
    let flatpak = crate::sysenv::which("flatpak")?;
    let installed = Command::new(&flatpak).args(["info", "com.visualstudio.code"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    installed.is_ok_and(|st| st.success()).then(|| vec![s(&flatpak), "run".into(), "com.visualstudio.code".into()])
}

/// Open a folder or file in VS Code.
pub fn open_vscode(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("{} doesn't exist", path.display()));
    }
    let mut argv = vscode_command().ok_or("couldn't find VS Code; is it installed?")?;
    argv.push(path.to_string_lossy().into_owned());
    let cwd = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    spawn_detached(&argv, cwd)
}

fn spawn_detached(argv: &[String], cwd: &Path) -> Result<(), String> {
    let (bin, rest) = argv.split_first().ok_or("empty command")?;
    let mut cmd = Command::new(bin);
    cmd.args(rest).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().map(|_| ()).map_err(|e| format!("couldn't start {bin}: {e}"))
}
