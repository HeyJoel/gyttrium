//! The process environment: the user's real PATH, and finding programs on it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Apps started from the Dock, Finder or a desktop launcher get a minimal
/// system PATH, not the one the user's shell sets up (Homebrew, nvm, `code`,
/// …). Ask the login shell for its PATH once at startup and put its entries
/// first. Skipped when started from a terminal (`TERM` is set), which already
/// passes the full PATH on. Must run before any other threads start.
pub fn import_login_shell_path() {
    if cfg!(windows) || std::env::var_os("TERM").is_some() {
        return;
    }
    let Some(shell_path) = login_shell_path() else { return };
    let mut entries: Vec<PathBuf> = std::env::split_paths(&shell_path).collect();
    if let Some(current) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&current) {
            if !entries.contains(&p) {
                entries.push(p);
            }
        }
    }
    if let Ok(joined) = std::env::join_paths(entries) {
        // SAFETY: called at the top of `run()`, before Tauri or anything else
        // has started a thread, so nothing can be reading the environment.
        unsafe { std::env::set_var("PATH", joined) };
    }
}

fn login_shell_path() -> Option<String> {
    let shell = std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into());
    const MARK: &str = "__GYTTRIUM_ENV__";
    // Interactive + login so both .zprofile and .zshrc (or bash/fish
    // equivalents) run. Markers fence off anything the rc files print.
    let mut child = Command::new(&shell)
        .args(["-l", "-i", "-c", &format!("echo {MARK}; /usr/bin/env; echo {MARK}")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // A broken rc file mustn't hang startup.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(child.stdout.as_mut()?, &mut out).ok()?;
    parse_env_path(&out, MARK)
}

fn parse_env_path(out: &str, mark: &str) -> Option<String> {
    let start = out.find(mark)? + mark.len();
    let end = start + out[start..].find(mark)?;
    out[start..end].lines().find_map(|l| l.strip_prefix("PATH=")).map(str::to_string).filter(|p| !p.is_empty())
}

/// Find a program on PATH (with Windows' executable extensions).
pub fn which(bin: &str) -> Option<PathBuf> {
    let exts: Vec<String> = if cfg!(windows) && Path::new(bin).extension().is_none() {
        std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT".into()).split(';').map(str::to_string).collect()
    } else {
        vec![String::new()]
    };
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .find_map(|dir| exts.iter().map(|e| dir.join(format!("{bin}{e}"))).find(|p| p.is_file()))
}

/// What double-clicking a window's title bar should do, from macOS's
/// "Double-click a window's title bar to" setting: "zoom", "minimize" or
/// "none". Zoom (the macOS default) everywhere else.
pub fn title_bar_double_click() -> String {
    if !cfg!(target_os = "macos") {
        return "zoom".into();
    }
    let out = Command::new("defaults").args(["read", "-g", "AppleActionOnDoubleClick"]).stderr(Stdio::null()).output();
    // An unset value (a non-zero exit) means the default, zoom.
    let value = out.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    double_click_action(value.as_deref().unwrap_or(""))
}

/// The longest gap between two clicks that makes a double-click, in
/// milliseconds: macOS's "Double-click speed" setting (half a second unless
/// changed), and the usual half second elsewhere.
pub fn double_click_interval() -> u32 {
    if !cfg!(target_os = "macos") {
        return 500;
    }
    let out = Command::new("defaults")
        .args(["read", "-g", "com.apple.mouse.doubleClickThreshold"])
        .stderr(Stdio::null())
        .output();
    let value = out.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    interval_ms(value.as_deref().unwrap_or(""))
}

fn interval_ms(setting: &str) -> u32 {
    match setting.trim().parse::<f64>() {
        Ok(secs) if secs > 0.0 && secs <= 5.0 => (secs * 1000.0).round() as u32,
        _ => 500,
    }
}

pub fn double_click_action(setting: &str) -> String {
    match setting.trim() {
        "Minimize" => "minimize",
        "None" | "No Action" => "none",
        // "Maximize", "Fill" (newer macOS) and unset all zoom.
        _ => "zoom",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_path_between_markers() {
        let out = "Welcome!\n@@\nHOME=/u\nPATH=/opt/homebrew/bin:/usr/bin\nX=1\n@@\nbye";
        assert_eq!(parse_env_path(out, "@@").as_deref(), Some("/opt/homebrew/bin:/usr/bin"));
        assert_eq!(parse_env_path("no markers", "@@"), None);
    }

    #[test]
    fn reads_double_click_setting() {
        assert_eq!(double_click_action("Minimize\n"), "minimize");
        assert_eq!(double_click_action("None"), "none");
        assert_eq!(double_click_action("Maximize"), "zoom");
        assert_eq!(double_click_action(""), "zoom");
    }

    #[test]
    fn reads_double_click_speed() {
        assert_eq!(interval_ms("0.25\n"), 250);
        assert_eq!(interval_ms("1"), 1000);
        assert_eq!(interval_ms(""), 500);
        assert_eq!(interval_ms("junk"), 500);
    }

    #[cfg(unix)]
    #[test]
    fn finds_sh() {
        assert!(which("sh").is_some());
        assert!(which("definitely-not-a-program-xyz").is_none());
    }
}
