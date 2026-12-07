//! The About dialog's facts: what the app is and runs on, and what it's using right now.
//!
//! `info` is read once when the dialog opens. `usage` is polled while it stays open (and only then), so
//! nothing here runs in the background.

use serde::Serialize;
use std::collections::HashSet;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    /// "debug" or "release".
    pub build: &'static str,
    pub os: String,
    pub arch: &'static str,
    pub tauri: &'static str,
    /// The system webview's version, if it can be found.
    pub webview: Option<String>,
    pub config_dir: String,
}

pub fn info(version: String, config_dir: String) -> AppInfo {
    AppInfo {
        version,
        build: if cfg!(debug_assertions) { "debug" } else { "release" },
        os: System::long_os_version().unwrap_or_else(|| std::env::consts::OS.to_string()),
        arch: std::env::consts::ARCH,
        tauri: tauri::VERSION,
        webview: tauri::webview_version().ok(),
        config_dir,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcUsage {
    pub pid: u32,
    pub name: String,
    /// "app", "webview", "git" or "other".
    pub kind: &'static str,
    /// Percent of one core, so it can pass 100 on a busy multi-threaded process.
    pub cpu: f32,
    /// Resident memory in bytes.
    pub memory: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub processes: Vec<ProcUsage>,
    pub cpu: f32,
    pub memory: u64,
    pub cores: usize,
}

/// What a process is, from its name. `own` is the app's own process.
fn kind(name: &str, own: bool) -> &'static str {
    let n = name.to_lowercase();
    if own {
        "app"
    } else if n.contains("webview") || n.contains("webkit") || n.contains("webcontent") {
        "webview"
    } else if n == "git" || n == "git.exe" || n.starts_with("git-") {
        "git"
    } else {
        "other"
    }
}

/// On macOS the webview runs in system helper processes that aren't children of the app, but the system records
/// which app each one is working for (the "responsible" process Activity Monitor groups by).
#[cfg(target_os = "macos")]
fn responsible_pid(pid: u32) -> Option<u32> {
    unsafe extern "C" {
        fn responsibility_get_pid_responsible_for_pid(pid: i32) -> i32;
    }
    // SAFETY: a plain lookup by pid; it returns -1 for a process it can't resolve.
    let r = unsafe { responsibility_get_pid_responsible_for_pid(pid as i32) };
    (r > 0).then_some(r as u32)
}

#[cfg(not(target_os = "macos"))]
fn responsible_pid(_pid: u32) -> Option<u32> {
    None
}

/// Sample the app and everything it started or that works for it. The `System` is kept between calls: CPU use is
/// the change since the last refresh, so the first sample reads 0.
pub fn usage(sys: &mut System) -> Usage {
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        // Without tasks: on Linux each thread is otherwise listed as a process of its own, a child of the app,
        // with the whole process's memory.
        ProcessRefreshKind::nothing().with_cpu().with_memory().without_tasks(),
    );
    let own = std::process::id();

    // The app, then anything under it (git, and on Windows and Linux the webview).
    let mut mine: HashSet<u32> = HashSet::from([own]);
    loop {
        let before = mine.len();
        for (pid, p) in sys.processes() {
            if p.thread_kind().is_some() {
                continue;
            }
            let pid = pid.as_u32();
            if !mine.contains(&pid) && p.parent().is_some_and(|pp| mine.contains(&pp.as_u32())) {
                mine.insert(pid);
            }
        }
        if mine.len() == before {
            break;
        }
    }
    // Then macOS's helpers.
    if cfg!(target_os = "macos") {
        let helpers: Vec<u32> = sys
            .processes()
            .keys()
            .map(|p| p.as_u32())
            .filter(|p| !mine.contains(p) && responsible_pid(*p) == Some(own))
            .collect();
        mine.extend(helpers);
    }

    let mut processes: Vec<ProcUsage> = mine
        .iter()
        .filter_map(|pid| {
            let p = sys.process(Pid::from_u32(*pid))?;
            let name = p.name().to_string_lossy().to_string();
            Some(ProcUsage { pid: *pid, kind: kind(&name, *pid == own), name, cpu: p.cpu_usage(), memory: p.memory() })
        })
        .collect();
    // The app first, then the biggest.
    processes.sort_by(|a, b| (b.pid == own).cmp(&(a.pid == own)).then(b.memory.cmp(&a.memory)));
    Usage {
        cpu: processes.iter().map(|p| p.cpu).sum(),
        memory: processes.iter().map(|p| p.memory).sum(),
        cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
        processes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(kind("gyttrium", true), "app");
        assert_eq!(kind("git", false), "git");
        assert_eq!(kind("git.exe", false), "git");
        assert_eq!(kind("com.apple.WebKit.WebContent", false), "webview");
        assert_eq!(kind("msedgewebview2.exe", false), "webview");
        assert_eq!(kind("ssh", false), "other");
    }

    #[test]
    fn counts_itself_and_children() {
        let mut sys = System::new();
        let mut child = std::process::Command::new(if cfg!(windows) { "ping" } else { "sleep" })
            .args(if cfg!(windows) { vec!["-n", "5", "127.0.0.1"] } else { vec!["5"] })
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let u = usage(&mut sys);
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(u.processes[0].kind, "app");
        assert!(u.processes[0].memory > 0);
        assert!(u.processes.iter().any(|p| p.pid == child.id()), "the child process is listed");
        assert_eq!(u.memory, u.processes.iter().map(|p| p.memory).sum::<u64>());
    }

    #[test]
    fn threads_are_not_processes() {
        let mut sys = System::new();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let t = std::thread::spawn(move || rx.recv());
        let u = usage(&mut sys);
        tx.send(()).unwrap();
        let _ = t.join();
        // Only Linux lists threads (with their own pids); CI runs this there.
        assert!(
            u.processes.iter().all(|p| sys.process(Pid::from_u32(p.pid)).is_some_and(|p| p.thread_kind().is_none())),
            "no thread is listed as a process"
        );
    }
}
