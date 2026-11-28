//! Repository and worktree management: scanning folders for repos,
//! cloning, and adding / removing worktrees.

use crate::git::{list_worktrees, resolve_repo_root, run, run_str};
use serde::Serialize;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// Expand a leading `~` to the home folder (paths typed into dialogs).
pub fn expand_home(p: &str) -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    match (p.strip_prefix('~'), home) {
        (Some(rest), Some(h)) if rest.is_empty() || rest.starts_with('/') || rest.starts_with('\\') => {
            PathBuf::from(h).join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(p),
    }
}

// ---------------------------------------------------------------------------
// Scanning a folder for repositories
// ---------------------------------------------------------------------------

/// Folder names never worth descending into when looking for repos.
const SKIP: &[&str] = &["node_modules", "bin", "obj", "target", "dist", "build", ".git", "Library"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundRepo {
    pub path: String,
    pub name: String,
}

/// Repositories at `root` or up to `depth` folder levels below it. Only
/// checks for a `.git` entry per folder (no recursion into repos), so a
/// depth of 1–2 is effectively instant even for a big `~/dev`.
pub fn scan_repos(root: &Path, depth: usize) -> Vec<FoundRepo> {
    let mut found = BTreeSet::new();
    let mut frontier = vec![root.to_path_buf()];
    for level in 0..=depth {
        let mut next = Vec::new();
        for dir in frontier {
            let dot_git = dir.join(".git");
            if dot_git.is_dir() {
                // A normal checkout: the folder is the repo (no git call needed,
                // which keeps rescans of big folders fast, notably on Windows).
                found.insert(dir.canonicalize().unwrap_or(dir));
                continue; // don't look for repos inside repos
            }
            if dot_git.exists() {
                // A `.git` file: a linked worktree or submodule — resolve it to
                // its main repo, de-duplicating worktrees.
                if let Ok(r) = resolve_repo_root(&dir) {
                    found.insert(r);
                }
                continue;
            }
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
    found
        .into_iter()
        .map(|p| FoundRepo {
            name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            path: p.to_string_lossy().into_owned(),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Cloning
// ---------------------------------------------------------------------------

/// The running clone, so it can be cancelled.
pub type CloneSlot = Arc<Mutex<Option<Child>>>;

/// A folder name from a clone URL: `git@host:team/My.Repo.git` → `My.Repo`.
pub fn repo_name_from_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let last = trimmed.rsplit(['/', ':', '\\']).next().unwrap_or(trimmed);
    last.strip_suffix(".git").unwrap_or(last).to_string()
}

/// `git clone --progress <url> <dest>`, calling `progress` with each status
/// line. If the clone fails or is cancelled, a destination folder that
/// didn't exist beforehand is removed again.
pub fn clone(
    url: &str,
    dest: &Path,
    slot: CloneSlot,
    mut progress: impl FnMut(&str),
) -> Result<PathBuf, String> {
    if url.trim().is_empty() || url.starts_with('-') {
        return Err("enter a repository URL".into());
    }
    if dest.exists() && std::fs::read_dir(dest).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(format!("{} already exists and isn't empty", dest.display()));
    }
    let existed = dest.exists();
    let parent = dest.parent().ok_or("invalid destination")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;

    let mut cmd = Command::new(crate::git::binary());
    cmd.args(["clone", "--progress", "--", url.trim()])
        .arg(dest)
        .current_dir(parent)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("failed to run git: {e}"))?;
    let mut stderr = child.stderr.take().ok_or("no stderr")?;
    *slot.lock().unwrap() = Some(child);

    // git rewrites progress lines in place with \r; report each update.
    let mut all = String::new();
    let mut line = String::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = match stderr.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        for ch in String::from_utf8_lossy(&buf[..n]).chars() {
            if ch == '\r' || ch == '\n' {
                if !line.trim().is_empty() {
                    progress(line.trim());
                    all.push_str(line.trim());
                    all.push('\n');
                }
                line.clear();
            } else {
                line.push(ch);
            }
        }
    }
    let status = slot.lock().unwrap().take().map(|mut c| c.wait());
    let ok = matches!(status, Some(Ok(s)) if s.success());
    if ok {
        return Ok(dest.to_path_buf());
    }
    if !existed {
        let _ = std::fs::remove_dir_all(dest);
    }
    let last = all.lines().rev().find(|l| l.contains("fatal") || l.contains("error")).unwrap_or("");
    Err(if status.is_none() || last.is_empty() { "clone cancelled or failed".into() } else { last.to_string() })
}

// ---------------------------------------------------------------------------
// Worktrees
// ---------------------------------------------------------------------------

/// Create a worktree at `path`. With `new_branch`, a branch of that name is
/// created from `start` (or HEAD). Otherwise `start` is checked out: a local
/// branch directly, or a remote one (`origin/x`) as a new tracking branch.
pub fn add_worktree(repo: &Path, path: &str, new_branch: Option<&str>, start: Option<&str>) -> Result<String, String> {
    for v in [Some(path), new_branch, start].into_iter().flatten() {
        if v.starts_with('-') {
            return Err(format!("invalid value: {v}"));
        }
    }
    if Path::new(path).exists() && std::fs::read_dir(path).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(format!("{path} already exists and isn't empty"));
    }
    let mut args = vec!["worktree", "add"];
    let local_from_remote;
    match (new_branch, start) {
        (Some(b), s) => {
            args.extend(["-b", b, path]);
            if let Some(s) = s {
                args.push(s);
            }
        }
        (None, Some(s)) => {
            let is_local = run(repo, &["show-ref", "--verify", "-q", &format!("refs/heads/{s}")]).is_ok();
            if is_local {
                args.extend([path, s]);
            } else {
                // Remote branch: create a local tracking branch of the same name.
                local_from_remote = s.split_once('/').map(|(_, b)| b.to_string()).unwrap_or(s.to_string());
                args.extend(["--track", "-b", &local_from_remote, path, s]);
            }
        }
        (None, None) => return Err("choose a branch".into()),
    }
    run(repo, &args)?;
    Ok(std::fs::canonicalize(path)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_string()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveInfo {
    pub branch: Option<String>,
    /// Uncommitted + untracked files that removing would throw away.
    pub dirty: usize,
    pub locked: bool,
    pub lock_reason: Option<String>,
    /// Whether the branch is fully merged into HEAD of the main worktree.
    pub merged: bool,
}

pub fn remove_info(repo: &Path, path: &str) -> Result<RemoveInfo, String> {
    let wt = list_worktrees(repo)?
        .into_iter()
        .find(|w| w.path == path)
        .ok_or("worktree not found")?;
    let dirty = if Path::new(path).exists() { crate::git::status_count(Path::new(path)).unwrap_or(0) } else { 0 };
    let merged = match &wt.branch {
        Some(b) => run_str(repo, &["branch", "--merged", "HEAD", "--format=%(refname:short)"])
            .map(|s| s.lines().any(|l| l == b))
            .unwrap_or(false),
        None => true,
    };
    Ok(RemoveInfo { branch: wt.branch, dirty, locked: wt.locked, lock_reason: wt.lock_reason, merged })
}

/// Remove a linked worktree. `force` discards local changes (and overrides a
/// lock). `delete_branch` is "none", "safe" (`-d`, merged only) or "force".
pub fn remove_worktree(repo: &Path, path: &str, force: bool, delete_branch: &str) -> Result<(), String> {
    let wts = list_worktrees(repo)?;
    let wt = wts.iter().find(|w| w.path == path).ok_or("worktree not found")?;
    if wt.is_main {
        return Err("the main worktree can't be removed".into());
    }
    let branch = wt.branch.clone();
    if !Path::new(path).exists() {
        // Folder already gone: just clean up git's record of it.
        run(repo, &["worktree", "prune"])?;
    } else {
        let mut args = vec!["worktree", "remove"];
        if force {
            // Twice overrides a lock as well as local changes.
            args.extend(["--force", "--force"]);
        }
        args.push(path);
        run(repo, &args)?;
    }
    if let Some(b) = branch {
        let flag = match delete_branch {
            "safe" => Some("-d"),
            "force" => Some("-D"),
            _ => None,
        };
        if let Some(f) = flag {
            run(repo, &["branch", f, "--", &b]).map_err(|e| format!("worktree removed, but the branch wasn't deleted: {e}"))?;
        }
    }
    Ok(())
}

pub fn unlock_worktree(repo: &Path, path: &str) -> Result<(), String> {
    run(repo, &["worktree", "unlock", path]).map(|_| ())
}

pub fn prune_worktrees(repo: &Path) -> Result<(), String> {
    run(repo, &["worktree", "prune"]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_add_remove() {
        let root = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("gitwomble-manage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let g = |dir: &Path, args: &[&str]| run_str(dir, args).unwrap();
        for name in ["a", "group/b"] {
            let d = root.join(name);
            std::fs::create_dir_all(&d).unwrap();
            g(&d, &["init", "-q", "-b", "main"]);
            g(&d, &["config", "user.email", "t@t"]);
            g(&d, &["config", "user.name", "T"]);
            std::fs::write(d.join("f"), "1\n").unwrap();
            g(&d, &["add", "-A"]);
            g(&d, &["commit", "-qm", "init"]);
        }
        std::fs::create_dir_all(root.join("node_modules/x/.git")).unwrap();
        let a = root.join("a");

        // Depth 1 finds a; depth 2 also finds group/b; node_modules is skipped.
        let names = |d| scan_repos(&root, d).into_iter().map(|r| r.name).collect::<Vec<_>>();
        assert_eq!(names(1), ["a"]);
        assert_eq!(names(2), ["a", "b"]);

        // New-branch worktree, then one for an existing branch.
        let wt1 = root.join("a-wts/feat");
        let p1 = add_worktree(&a, wt1.to_str().unwrap(), Some("feat"), Some("main")).unwrap();
        g(&a, &["branch", "other"]);
        let wt2 = root.join("a-wts/other");
        add_worktree(&a, wt2.to_str().unwrap(), None, Some("other")).unwrap();
        assert_eq!(list_worktrees(&a).unwrap().len(), 3);
        // A worktree is found by scanning, de-duplicated to its main repo.
        assert_eq!(scan_repos(&root.join("a-wts"), 1).into_iter().map(|r| r.name).collect::<Vec<_>>(), ["a"]);

        // Dirty + locked worktree needs force; branch deleted with it.
        std::fs::write(wt1.join("new.txt"), "x").unwrap();
        g(&a, &["worktree", "lock", "--reason", "busy", &p1]);
        let info = remove_info(&a, &p1).unwrap();
        assert!(info.locked && info.dirty == 1 && info.merged);
        assert_eq!(info.lock_reason.as_deref(), Some("busy"));
        assert!(remove_worktree(&a, &p1, false, "none").is_err());
        remove_worktree(&a, &p1, true, "safe").unwrap();
        assert!(!wt1.exists());
        assert!(run(&a, &["show-ref", "--verify", "-q", "refs/heads/feat"]).is_err());

        // Missing folder: removal just prunes the entry.
        std::fs::remove_dir_all(&wt2).unwrap();
        let p2 = list_worktrees(&a).unwrap().into_iter().find(|w| w.branch.as_deref() == Some("other")).unwrap().path;
        remove_worktree(&a, &p2, false, "none").unwrap();
        assert_eq!(list_worktrees(&a).unwrap().len(), 1);
        assert!(remove_worktree(&a, a.to_str().unwrap(), true, "none").is_err(), "main can't be removed");

        // Clone from a local path; a failed clone leaves nothing behind.
        let dest = root.join("clones/a-copy");
        let mut lines = 0;
        clone(a.to_str().unwrap(), &dest, Default::default(), |_| lines += 1).unwrap();
        assert!(dest.join("f").exists());
        let bad = root.join("clones/nope");
        assert!(clone(root.join("missing").to_str().unwrap(), &bad, Default::default(), |_| {}).is_err());
        assert!(!bad.exists());
        assert!(clone(a.to_str().unwrap(), &dest, Default::default(), |_| {}).is_err(), "non-empty dest");

        assert_eq!(repo_name_from_url("git@github.com:team/My.Repo.git"), "My.Repo");
        assert_eq!(repo_name_from_url("https://host/x/y/"), "y");

        let _ = std::fs::remove_dir_all(&root);
    }
}
