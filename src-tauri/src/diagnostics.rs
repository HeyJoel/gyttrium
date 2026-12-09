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
    /// Memory in bytes, as the system's own monitor counts it (see [`memory`]).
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

/// A process's memory as the system's own monitor shows it, where that differs from resident size (RSS). RSS
/// overstates a webview badly: it counts memory the allocator has freed but not yet given back, graphics
/// buffers shared with the GPU process, and shared libraries, so the webview's 170 MB read as 415.
///
/// - macOS: the physical footprint, which Activity Monitor shows.
/// - Linux: the proportional set size (PSS), where pages shared between processes are split among them, so
///   the webview's processes don't each count the same libraries.
/// - Windows: None, so the caller keeps sysinfo's working set.
#[cfg(target_os = "macos")]
fn memory(pid: u32) -> Option<u64> {
    /// `struct rusage_info_v2` from <sys/resource.h>: a uuid, then 18 counters.
    #[repr(C)]
    struct RusageInfoV2 {
        uuid: [u8; 16],
        counters: [u64; 18],
    }
    const RUSAGE_INFO_V2: i32 = 2;
    const PHYS_FOOTPRINT: usize = 7; // after user/system time, wakeups (2), pageins, wired and resident size
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut RusageInfoV2) -> i32;
    }
    let mut info = RusageInfoV2 { uuid: [0; 16], counters: [0; 18] };
    // SAFETY: the buffer is a rusage_info_v2, the struct this flavor fills in.
    let r = unsafe { proc_pid_rusage(pid as i32, RUSAGE_INFO_V2, &mut info) };
    (r == 0).then_some(info.counters[PHYS_FOOTPRINT])
}

#[cfg(target_os = "linux")]
fn memory(pid: u32) -> Option<u64> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    pss_bytes(&text)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn memory(_pid: u32) -> Option<u64> {
    None
}

/// The `Pss:` line of `/proc/<pid>/smaps_rollup` (in kB), in bytes.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn pss_bytes(smaps_rollup: &str) -> Option<u64> {
    let line = smaps_rollup.lines().find(|l| l.starts_with("Pss:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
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
            let memory = memory(*pid).unwrap_or_else(|| p.memory());
            Some(ProcUsage { pid: *pid, kind: kind(&name, *pid == own), name, cpu: p.cpu_usage(), memory })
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
    fn reads_pss() {
        let rollup = "55d0-7ffd ---p 00000000 00:00 0  [rollup]\nRss:              204800 kB\nPss:               81920 kB\nPss_Anon:          40960 kB\n";
        assert_eq!(pss_bytes(rollup), Some(81920 * 1024));
        assert_eq!(pss_bytes("Rss: 1 kB\n"), None);
    }

    /// On macOS and Linux memory comes from the system's own measure, not RSS.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn measures_own_memory() {
        let m = memory(std::process::id()).expect("a reading for this process");
        assert!(m > 0);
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
