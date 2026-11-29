//! Watching "root" folders (e.g. ~/dev) for repositories appearing or
//! disappearing. Only the folder structure above the repos is watched —
//! never anything inside a repo — so this is a handful of cheap,
//! non-recursive OS watches. Emits a debounced `repos-changed` event.

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Runtime};

const SKIP: &[&str] = &["node_modules", "bin", "obj", "target", "dist", "build", "Library"];

/// Dropping this stops watching (the event thread exits with it).
pub struct RootWatch {
    _watcher: RecommendedWatcher,
}

/// Non-repo folders from `root` down to `depth` levels: a new repo appears
/// as a `.git` inside one of these, so they're all we need to watch.
fn folders_to_watch(root: &Path, depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut frontier = vec![root.to_path_buf()];
    for level in 0..=depth {
        let mut next = Vec::new();
        for dir in frontier {
            if dir.join(".git").exists() {
                continue;
            }
            out.push(dir.clone());
            if level == depth {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || SKIP.contains(&name.as_str()) {
                    continue;
                }
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    next.push(e.path());
                }
            }
        }
        frontier = next;
    }
    out
}

pub fn start<R: Runtime>(app: AppHandle<R>, roots: &[(PathBuf, usize)]) -> Option<RootWatch> {
    if roots.is_empty() {
        return None;
    }
    let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = tx.send(res);
    })
    .ok()?;
    for (root, depth) in roots {
        for dir in folders_to_watch(root, *depth) {
            let _ = watcher.watch(&dir, RecursiveMode::NonRecursive);
        }
    }
    std::thread::spawn(move || {
        let mut pending = false;
        loop {
            match rx.recv_timeout(if pending { Duration::from_millis(600) } else { Duration::from_secs(3600) }) {
                Ok(Ok(e)) => {
                    if matches!(
                        e.kind,
                        EventKind::Create(_)
                            | EventKind::Remove(_)
                            | EventKind::Modify(notify::event::ModifyKind::Name(_))
                    ) {
                        pending = true;
                    }
                }
                Ok(Err(_)) => {}
                Err(RecvTimeoutError::Timeout) => {
                    if pending {
                        pending = false;
                        let _ = app.emit("repos-changed", ());
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    Some(RootWatch { _watcher: watcher })
}
