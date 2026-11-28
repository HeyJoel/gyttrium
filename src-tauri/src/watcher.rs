//! Push-based change detection for the selected repository.
//!
//! We watch every worktree of the selected repo plus the shared git dir and
//! emit a debounced `fs-change` event per worktree to the frontend:
//!
//! - `git: true`   HEAD / index / refs changed (commit, checkout, stage, fetch…)
//! - `files: true` a non-ignored file in the worktree changed
//!
//! `worktree` is empty for repo-wide ref changes (branches, packed-refs).
//!
//! macOS (FSEvents) and Windows (ReadDirectoryChangesW) watch a whole tree
//! with one handle, so we watch recursively. Linux (inotify) needs one watch
//! per directory, so there we walk the tree ourselves, skipping gitignored
//! and heavy folders, and add watches for new directories as they appear.

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Runtime};

use crate::git::run_str;

/// Folders that are almost always build output or dependencies. Changes in
/// them can't affect `git status` in any useful way and they can be huge.
const HEAVY_DIRS: &[&str] = &[
    ".git", "node_modules", "bin", "obj", ".vs", ".idea", "target", ".next", ".turbo",
    ".nuget", "packages", "__pycache__", ".gradle",
];

/// Quiet period before emitting, and the longest we'll hold events during a
/// continuous stream (e.g. a build). Process spawning is much slower on
/// Windows, so batch harder there.
#[cfg(windows)]
const DEBOUNCE: Duration = Duration::from_millis(750);
#[cfg(not(windows))]
const DEBOUNCE: Duration = Duration::from_millis(300);
const MAX_DELAY: Duration = Duration::from_millis(2000);

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct Change {
    worktree: String,
    git: bool,
    files: bool,
}

struct Tree {
    /// Path as the frontend knows it (from `git worktree list`).
    id: String,
    /// Canonical path, as the OS reports it in events.
    root: PathBuf,
    /// This worktree's private git dir (HEAD, index), canonical.
    git_dir: PathBuf,
    ignore: Gitignore,
}

struct Layout {
    common_dir: PathBuf,
    trees: Vec<Tree>,
}

enum Target {
    Repo,
    Tree(usize),
}

enum Kind {
    Git,
    Files,
}

fn canonical(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
}

fn git_path(wt: &Path, flag: &str) -> Option<PathBuf> {
    run_str(wt, &["rev-parse", "--path-format=absolute", flag])
        .ok()
        .map(|s| canonical(Path::new(s.trim())))
}

impl Layout {
    fn build(repo: &Path, worktrees: &[String]) -> Result<Self, String> {
        let common_dir = git_path(repo, "--git-common-dir").ok_or("not a git repository")?;
        let mut trees = Vec::new();
        for id in worktrees {
            let path = Path::new(id);
            if !path.exists() {
                continue;
            }
            let root = canonical(path);
            let git_dir = git_path(path, "--absolute-git-dir").unwrap_or_else(|| root.join(".git"));
            let mut gi = GitignoreBuilder::new(&root);
            gi.add(root.join(".gitignore"));
            let ignore = gi.build().unwrap_or_else(|_| Gitignore::empty());
            trees.push(Tree { id: id.clone(), root, git_dir, ignore });
        }
        Ok(Self { common_dir, trees })
    }

    fn classify(&self, path: &Path) -> Option<(Target, Kind)> {
        let ignorable = |p: &Path| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name.ends_with(".lock")
        };

        // A linked worktree's own git dir (common/worktrees/<name>/...).
        for (i, t) in self.trees.iter().enumerate() {
            if t.git_dir != self.common_dir && path.starts_with(&t.git_dir) {
                return (!ignorable(path)).then_some((Target::Tree(i), Kind::Git));
            }
        }

        if let Ok(rel) = path.strip_prefix(&self.common_dir) {
            let first = rel.components().next()?.as_os_str().to_str()?;
            return match first {
                "objects" | "logs" | "hooks" | "lfs" | "info" => None,
                _ if ignorable(path) => None,
                // The main worktree's HEAD/index live at the top of the common dir.
                "HEAD" | "index" | "ORIG_HEAD" | "MERGE_HEAD" | "REBASE_HEAD" => self
                    .trees
                    .iter()
                    .position(|t| t.git_dir == self.common_dir)
                    .map(|i| (Target::Tree(i), Kind::Git)),
                _ => Some((Target::Repo, Kind::Git)),
            };
        }

        // The deepest worktree containing the path (worktrees can be nested,
        // e.g. under the main checkout's .claude/worktrees/).
        let (i, t) = self
            .trees
            .iter()
            .enumerate()
            .filter(|(_, t)| path.starts_with(&t.root))
            .max_by_key(|(_, t)| t.root.as_os_str().len())?;
        let rel = path.strip_prefix(&t.root).ok()?;
        if rel.components().any(|c| HEAVY_DIRS.contains(&c.as_os_str().to_str().unwrap_or(""))) {
            return None;
        }
        let is_dir = path.is_dir();
        if t.ignore.matched_path_or_any_parents(rel, is_dir).is_ignore() {
            return None;
        }
        Some((Target::Tree(i), Kind::Files))
    }
}

/// The running watcher; dropping it stops watching.
pub struct Session {
    _watcher: Arc<Mutex<RecommendedWatcher>>,
    stop: mpsc::Sender<()>,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

/// Add watches for `root`. On Linux, walk directories ourselves (respecting
/// .gitignore and skipping heavy folders); elsewhere one recursive watch.
fn watch_tree(w: &mut RecommendedWatcher, root: &Path, filter: bool) -> Result<(), String> {
    if cfg!(target_os = "linux") {
        let walker = ignore::WalkBuilder::new(root)
            .hidden(false)
            .git_ignore(filter)
            .git_exclude(filter)
            .parents(filter)
            .filter_entry(move |e| {
                !filter
                    || !e
                        .file_name()
                        .to_str()
                        .is_some_and(|n| HEAVY_DIRS.contains(&n))
            })
            .build();
        for entry in walker.flatten() {
            if entry.file_type().is_some_and(|t| t.is_dir()) {
                w.watch(entry.path(), RecursiveMode::NonRecursive)
                    .map_err(|e| format!("watch limit reached ({e})"))?;
            }
        }
        Ok(())
    } else {
        w.watch(root, RecursiveMode::Recursive).map_err(|e| e.to_string())
    }
}

pub fn start<R: Runtime>(app: AppHandle<R>, repo: &Path, worktrees: &[String]) -> Result<(Session, Option<String>), String> {
    let layout = Arc::new(Layout::build(repo, worktrees)?);
    let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
    let watcher = notify::recommended_watcher(move |res| {
        let _ = tx.send(res);
    })
    .map_err(|e| e.to_string())?;
    let watcher = Arc::new(Mutex::new(watcher));

    // Register watches. Failure to watch working files (e.g. Linux's inotify
    // limit on a huge repo) degrades to git-dir-only watching.
    let mut warning = None;
    {
        let mut w = watcher.lock().unwrap();
        for t in &layout.trees {
            if let Err(e) = watch_tree(&mut w, &t.root, true) {
                warning = Some(format!(
                    "Live file updates are off for {} ({e}). Commits and staging still update live.",
                    t.root.display()
                ));
                break;
            }
        }
        // Git dirs: on macOS/Windows the main worktree's recursive watch
        // already covers .git, but watch explicitly in case it isn't nested.
        let covered = |p: &Path| !cfg!(target_os = "linux") && layout.trees.iter().any(|t| p.starts_with(&t.root));
        if !covered(&layout.common_dir) {
            let _ = w.watch(&layout.common_dir, RecursiveMode::NonRecursive);
            let refs = layout.common_dir.join("refs");
            let _ = watch_tree(&mut w, &refs, false);
            let wts = layout.common_dir.join("worktrees");
            if wts.exists() {
                let _ = w.watch(&wts, RecursiveMode::NonRecursive);
            }
        }
        for t in &layout.trees {
            if t.git_dir != layout.common_dir && !covered(&t.git_dir) {
                let _ = w.watch(&t.git_dir, RecursiveMode::NonRecursive);
            }
        }
    }

    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let watcher_for_thread = Arc::clone(&watcher);
    std::thread::spawn(move || {
        let mut pending: HashMap<String, Change> = HashMap::new();
        let mut first_at: Option<Instant> = None;
        loop {
            if stop_rx.try_recv().is_ok() {
                break;
            }
            let timeout = if pending.is_empty() { Duration::from_millis(500) } else { DEBOUNCE };
            match rx.recv_timeout(timeout) {
                Ok(Ok(event)) => {
                    if matches!(event.kind, EventKind::Access(_)) {
                        continue;
                    }
                    for path in &event.paths {
                        // Linux: start watching directories as they're created.
                        if cfg!(target_os = "linux")
                            && matches!(event.kind, EventKind::Create(_))
                            && path.is_dir()
                        {
                            if let Some((Target::Tree(_), Kind::Files)) = layout.classify(path) {
                                let _ = watch_tree(&mut watcher_for_thread.lock().unwrap(), path, true);
                            }
                        }
                        let Some((target, kind)) = layout.classify(path) else { continue };
                        let id = match target {
                            Target::Repo => String::new(),
                            Target::Tree(i) => layout.trees[i].id.clone(),
                        };
                        let c = pending.entry(id.clone()).or_insert_with(|| Change { worktree: id, ..Default::default() });
                        match kind {
                            Kind::Git => c.git = true,
                            Kind::Files => c.files = true,
                        }
                        first_at.get_or_insert_with(Instant::now);
                    }
                    // Keep batching unless a continuous stream has held events too long.
                    if !first_at.is_some_and(|t| t.elapsed() >= MAX_DELAY) {
                        continue;
                    }
                }
                Ok(Err(_)) => continue,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if !pending.is_empty() {
                for (_, change) in pending.drain() {
                    let _ = app.emit("fs-change", change);
                }
                first_at = None;
            }
        }
    });

    Ok((Session { _watcher: watcher, stop: stop_tx }, warning))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_paths() {
        let root = canonical(&std::env::temp_dir()).join(format!("gitwomble-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let repo = root.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let g = |dir: &Path, args: &[&str]| run_str(dir, args).unwrap();
        g(&repo, &["init", "-q", "-b", "main"]);
        g(&repo, &["config", "user.email", "t@t"]);
        g(&repo, &["config", "user.name", "T"]);
        std::fs::write(repo.join(".gitignore"), "dist/\n*.log\n").unwrap();
        g(&repo, &["add", "-A"]);
        g(&repo, &["commit", "-qm", "init"]);
        // A worktree nested inside the main checkout, as Claude Code does.
        let nested = repo.join(".claude/worktrees/feat");
        g(&repo, &["worktree", "add", "-q", "-b", "feat", nested.to_str().unwrap()]);

        let ids = vec![repo.to_string_lossy().into_owned(), nested.to_string_lossy().into_owned()];
        let l = Layout::build(&repo, &ids).unwrap();
        let who = |p: PathBuf| match l.classify(&p) {
            None => "ignored".to_string(),
            Some((Target::Repo, Kind::Git)) => "repo:git".into(),
            Some((Target::Tree(i), Kind::Git)) => format!("{i}:git"),
            Some((Target::Tree(i), Kind::Files)) => format!("{i}:files"),
            Some((Target::Repo, Kind::Files)) => "repo:files".into(),
        };
        let gd = repo.join(".git");
        assert_eq!(who(repo.join("src/a.cs")), "0:files");
        assert_eq!(who(nested.join("src/a.cs")), "1:files");
        assert_eq!(who(repo.join("node_modules/x/y.js")), "ignored");
        assert_eq!(who(repo.join("dist/out.js")), "ignored");
        assert_eq!(who(repo.join("debug.log")), "ignored");
        assert_eq!(who(gd.join("index")), "0:git");
        assert_eq!(who(gd.join("HEAD")), "0:git");
        assert_eq!(who(gd.join("index.lock")), "ignored");
        assert_eq!(who(gd.join("objects/ab/cdef")), "ignored");
        assert_eq!(who(gd.join("refs/heads/main")), "repo:git");
        assert_eq!(who(gd.join("packed-refs")), "repo:git");
        assert_eq!(who(gd.join("worktrees/feat/HEAD")), "1:git");
        assert_eq!(who(gd.join("worktrees/feat/index")), "1:git");

        let _ = std::fs::remove_dir_all(&root);
    }
}
