//! Opening a folder in the user's terminal app.

use serde::Serialize;
use std::path::Path;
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
pub(crate) fn split_template(template: &str, path: &str) -> Vec<String> {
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
            "default" | "powershell" => v(&[
                "cmd",
                "/c",
                "start",
                "",
                "powershell",
                "-NoExit",
                "-Command",
                &format!("Set-Location -LiteralPath '{}'", path.replace('\'', "''")),
            ]),
            // The new window starts in the folder `open` runs it in. Passing
            // `cd /d "<path>"` instead fails for every path: the quotes reach
            // cmd escaped as \", which it doesn't understand.
            "cmd" => v(&["cmd", "/c", "start", "", "cmd"]),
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
        &[
            "x-terminal-emulator",
            "gnome-terminal",
            "konsole",
            "xfce4-terminal",
            "kitty",
            "alacritty",
            "wezterm",
            "xterm",
        ]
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
    let argv = if custom.trim().is_empty() { preset_command(preset, &p)? } else { split_template(custom, &p) };
    let (bin, rest) = argv.split_first().ok_or("empty terminal command")?;
    let mut cmd = Command::new(bin);
    cmd.args(rest).current_dir(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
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

    /// Runs each Windows preset's command line with `start ""` taken out, so
    /// it prints the folder it ends up in instead of opening a window.
    #[cfg(windows)]
    #[test]
    fn windows_presets_reach_awkward_folders() {
        let base = std::env::temp_dir().join(format!("gyttrium-term-{}", std::process::id()));
        for name in ["plain", "with space", "R&D", "it's", "100%", "a^b", "x (1)"] {
            let dir = base.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let p = dir.to_string_lossy().into_owned();
            for preset in ["powershell", "cmd"] {
                let mut argv = preset_command(preset, &p).unwrap();
                let i = argv.iter().position(|a| a == "start").unwrap();
                argv.drain(i..i + 2);
                argv.retain(|a| a != "-NoExit");
                if preset == "powershell" {
                    argv.last_mut().unwrap().push_str("; (Get-Location).Path");
                } else {
                    argv.extend(["/c".into(), "cd".into()]);
                }
                let mut cmd = Command::new(&argv[0]);
                // As `open` does: the terminal starts in the folder.
                cmd.args(&argv[1..]).current_dir(&dir).stdin(Stdio::null());
                let out = cmd.output().unwrap();
                let text = String::from_utf8_lossy(&out.stdout);
                let err = String::from_utf8_lossy(&out.stderr);
                assert!(text.trim().ends_with(name), "{preset} in {name}: {text:?} {err:?}");
                assert!(err.trim().is_empty(), "{preset} in {name} printed an error: {err:?}");
            }
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_presets() {
        assert_eq!(preset_command("iterm", "/x").unwrap(), ["open", "-a", "iTerm", "/x"]);
        assert_eq!(preset_command("default", "/x").unwrap(), ["open", "-a", "Terminal", "/x"]);
        assert!(preset_command("nope", "/x").is_err());
        assert!(presets().iter().any(|p| p.id == "iterm"));
    }
}

// ---------------------------------------------------------------------------
// Opening files and folders in other apps
// ---------------------------------------------------------------------------

/// Open a file with the OS's default app for its type (Launch Services,
/// ShellExecute or xdg-open, via the opener plugin, which handles quoting
/// and special characters properly).
pub fn open_default(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("{} doesn't exist", path.display()));
    }
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| e.to_string())
}

pub(crate) fn spawn_detached(argv: &[String], cwd: &Path) -> Result<(), String> {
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
