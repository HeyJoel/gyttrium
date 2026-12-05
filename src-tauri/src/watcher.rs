//! Push-based change detection for the selected repository.
//!
//! We watch every worktree of the selected repo plus the shared git dir and
//! emit a debounced `fs-change` event per worktree to the frontend:
//!
//! - `git: true`   HEAD / index / refs changed (commit, checkout, stage, fetch…)
//! - `files: true` a non-ignored file in the worktree changed
//! - `config: true` the repo's config file changed (remotes, for web links)
//!
//! `worktree` is empty for repo-wide ref changes (branches, packed-refs).
//!
//! macOS (FSEvents) and Windows (ReadDirectoryChangesW) watch a whole tree
//! with one handle, so we watch recursively. Linux (inotify) needs one watch
//! per directory, so there we walk the tree ourselves, skipping gitignored
//! and heavy folders, and add watches for new directories as they appear.

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Runtime};

use crate::git::{canonical, run_str};

/// Folders of dependencies and tool caches, never a project's own files:
/// changes in them are skipped (and Linux doesn't spend watches on them)
/// even where no .gitignore covers them, as they can be huge. Everything
/// else follows git's ignore rules (see `Ignores`), so folders that are
/// often tracked, such as `bin/` or a monorepo's `packages/`, aren't here.
const HEAVY_DIRS: &[&str] =
    &[".git", "node_modules", ".vs", ".idea", ".next", ".turbo", ".nuget", "__pycache__", ".gradle"];

/// Quiet period before emitting, and the longest we'll hold events during a
/// continuous stream (e.g. a build).
const DEBOUNCE: Duration = Duration::from_millis(300);
const MAX_DELAY: Duration = Duration::from_millis(2000);

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct Change {
    worktree: String,
    git: bool,
    files: bool,
    /// The repo's config file changed (its remotes may have).
    config: bool,
}

struct Tree {
    /// Path as the frontend knows it (from `git worktree list`).
    id: String,
    /// Canonical path, as the OS reports it in events.
    root: PathBuf,
    /// This worktree's private git dir (HEAD, index), canonical.
    git_dir: PathBuf,
    ignore: Ignores,
}

/// Which working files git ignores, by git's rules: every folder's own
/// `.gitignore` (the nearest one with a matching rule decides, so `!` can
/// re-include), then `.git/info/exclude`, then the global excludes file.
/// Changes to ignored files (build output, say) don't reach the app, which
/// would otherwise re-run `git status` for each.
struct Ignores {
    root: PathBuf,
    /// info/exclude and the global excludes file, relative to the worktree root.
    excludes: Gitignore,
    /// Each folder's `.gitignore` matcher (None: it has none), by
    /// repo-relative folder, read when first needed.
    dirs: Mutex<HashMap<PathBuf, Option<Arc<Gitignore>>>>,
}

impl Ignores {
    fn new(root: &Path, common_dir: &Path) -> Self {
        let mut b = GitignoreBuilder::new(root);
        if let Some(global) = ignore::gitignore::gitconfig_excludes_path() {
            b.add(global);
        }
        // Added last, so it wins over the global file, as in git.
        b.add(common_dir.join("info").join("exclude"));
        let excludes = b.build().unwrap_or_else(|_| Gitignore::empty());
        Ignores { root: root.to_path_buf(), excludes, dirs: Default::default() }
    }

    /// The matcher for `dir`'s own `.gitignore` (repo-relative folder).
    fn for_dir(&self, dir: &Path) -> Option<Arc<Gitignore>> {
        let mut dirs = self.dirs.lock().unwrap();
        dirs.entry(dir.to_path_buf())
            .or_insert_with(|| {
                let file = self.root.join(dir).join(".gitignore");
                file.is_file().then(|| Arc::new(Gitignore::new(&file).0))
            })
            .clone()
    }

    /// A `.gitignore` changed: read it again when next needed.
    fn forget(&self, dir: &Path) {
        self.dirs.lock().unwrap().remove(dir);
    }

    /// Whether git ignores `rel` (repo-relative).
    fn ignored(&self, rel: &Path, is_dir: bool) -> bool {
        // From the file's own folder up to the root: the nearest rule decides.
        for dir in rel.ancestors().skip(1) {
            let Some(gi) = self.for_dir(dir) else { continue };
            let Ok(under) = rel.strip_prefix(dir) else { continue };
            match gi.matched_path_or_any_parents(under, is_dir) {
                Match::Ignore(_) => return true,
                Match::Whitelist(_) => return false,
                Match::None => {}
            }
        }
        self.excludes.matched_path_or_any_parents(rel, is_dir).is_ignore()
    }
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

fn git_path(wt: &Path, flag: &str) -> Option<PathBuf> {
    run_str(wt, &["rev-parse", "--path-format=absolute", flag]).ok().map(|s| canonical(Path::new(s.trim())))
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
            let ignore = Ignores::new(&root, &common_dir);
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
                "HEAD" | "index" | "ORIG_HEAD" | "MERGE_HEAD" | "REBASE_HEAD" => {
                    self.trees.iter().position(|t| t.git_dir == self.common_dir).map(|i| (Target::Tree(i), Kind::Git))
                }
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
        if rel.file_name().is_some_and(|n| n == ".gitignore") {
            t.ignore.forget(rel.parent().unwrap_or(Path::new("")));
        }
        if t.ignore.ignored(rel, path.is_dir()) {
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
            .filter_entry(move |e| !filter || !e.file_name().to_str().is_some_and(|n| HEAVY_DIRS.contains(&n)))
            .build();
        for entry in walker.flatten() {
            if entry.file_type().is_some_and(|t| t.is_dir()) {
                w.watch(entry.path(), RecursiveMode::NonRecursive).map_err(|e| format!("watch limit reached ({e})"))?;
            }
        }
        Ok(())
    } else {
        w.watch(root, RecursiveMode::Recursive).map_err(|e| e.to_string())
    }
}

pub fn start<R: Runtime>(
    app: AppHandle<R>,
    repo: &Path,
    worktrees: &[String],
) -> Result<(Session, Option<String>), String> {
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
        let config_path = layout.common_dir.join("config");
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
                            && let Some((Target::Tree(_), Kind::Files)) = layout.classify(path)
                        {
                            let _ = watch_tree(&mut watcher_for_thread.lock().unwrap(), path, true);
                        }
                        let Some((target, kind)) = layout.classify(path) else { continue };
                        let id = match target {
                            Target::Repo => String::new(),
                            Target::Tree(i) => layout.trees[i].id.clone(),
                        };
                        let c =
                            pending.entry(id.clone()).or_insert_with(|| Change { worktree: id, ..Default::default() });
                        match kind {
                            Kind::Git => c.git = true,
                            Kind::Files => c.files = true,
                        }
                        if *path == config_path {
                            c.config = true;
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
    use crate::testutil::{git, init_repo, scratch_dir};

    #[test]
    fn classifies_paths() {
        let root = scratch_dir("watch");
        let repo = root.join("repo");
        init_repo(&repo);
        std::fs::write(repo.join(".gitignore"), "dist/\n*.log\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "init"]);
        // A worktree nested inside the main checkout, as Claude Code does.
        let nested = repo.join(".claude/worktrees/feat");
        git(&repo, &["worktree", "add", "-q", "-b", "feat", nested.to_str().unwrap()]);

        let ids = vec![repo.to_string_lossy().into_owned(), nested.to_string_lossy().into_owned()];
        // Read when the watch starts, like the root rules.
        std::fs::create_dir_all(repo.join(".git/info")).unwrap();
        std::fs::write(repo.join(".git/info/exclude"), "scratch.txt\n").unwrap();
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
        // Folders that are often tracked are watched unless git ignores them.
        assert_eq!(who(repo.join("bin/deploy.sh")), "0:files");
        assert_eq!(who(repo.join("packages/web/src/app.js")), "0:files");
        assert_eq!(who(repo.join("dist/out.js")), "ignored");
        assert_eq!(who(repo.join("debug.log")), "ignored");
        // Nested .gitignore files and info/exclude count too, and the nearest
        // rule wins (a deeper `!` re-includes).
        std::fs::create_dir_all(repo.join("packages/web/build")).unwrap();
        std::fs::write(repo.join("packages/web/.gitignore"), "build/\n!debug.log\n").unwrap();
        // The new file's own event, as the watcher would report it, clears the
        // "no rules here" read for that folder earlier.
        assert_eq!(who(repo.join("packages/web/.gitignore")), "0:files");
        assert_eq!(who(repo.join("packages/web/build/out.js")), "ignored");
        assert_eq!(who(repo.join("packages/web/src/app.js")), "0:files");
        assert_eq!(who(repo.join("packages/web/debug.log")), "0:files");
        assert_eq!(who(repo.join("packages/other/debug.log")), "ignored");
        assert_eq!(who(repo.join("scratch.txt")), "ignored");
        // Editing a .gitignore takes effect: its own event clears the cached rules.
        std::fs::write(repo.join("packages/web/.gitignore"), "").unwrap();
        assert_eq!(who(repo.join("packages/web/.gitignore")), "0:files");
        assert_eq!(who(repo.join("packages/web/build/out.js")), "0:files");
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
