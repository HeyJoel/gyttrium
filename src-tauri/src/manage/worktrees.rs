//! Adding and removing worktrees.

use super::check_name_clash;
use crate::git::{canonical, list_worktrees, ref_exists, run, run_str, status_count};
use serde::Serialize;
use std::path::Path;

/// Create a worktree at `path`. With `new_branch`, a branch of that name is
/// created from `start` (or HEAD), and tracks nothing, as with
/// `create_branch`: from `origin/main`, git would make that its upstream, and
/// pushes would go there. Otherwise `start` is checked out: a local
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
    if let Some(b) = new_branch {
        check_name_clash(repo, "branch", b, None)?;
        if start.is_none() && !crate::git::has_head(repo) {
            return Err(super::NO_COMMITS.into());
        }
    }
    let mut args = vec!["worktree", "add"];
    let local_from_remote;
    match (new_branch, start) {
        (Some(b), s) => {
            args.extend(["--no-track", "-b", b, path]);
            if let Some(s) = s {
                args.push(s);
            }
        }
        (None, Some(s)) => {
            if ref_exists(repo, &format!("refs/heads/{s}")) {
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
    Ok(canonical(Path::new(path)).to_string_lossy().into_owned())
}

/// What removing a worktree would affect, for the confirmation dialog.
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
    let wt = list_worktrees(repo)?.into_iter().find(|w| w.path == path).ok_or("worktree not found")?;
    let dirty = if Path::new(path).exists() { status_count(Path::new(path)).unwrap_or(0) } else { 0 };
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
        // Folder already gone: just clean up git's record of it (and not other missing worktrees' records).
        if !prune_one(repo, path)? {
            return Err("couldn't find git's record of this worktree".into());
        }
    } else {
        let mut args = vec!["worktree", "remove"];
        if force {
            // Twice overrides a lock as well as local changes.
            args.extend(["--force", "--force"]);
        }
        args.push(path);
        run(repo, &args)?;
    }
    let flag = match delete_branch {
        "safe" => Some("-d"),
        "force" => Some("-D"),
        _ => None,
    };
    if let (Some(b), Some(f)) = (branch, flag) {
        run(repo, &["branch", f, "--", &b])
            .map_err(|e| format!("worktree removed, but the branch wasn't deleted: {e}"))?;
    }
    Ok(())
}

/// Remove several linked worktrees, leaving their branches alone. Ones with
/// changes or a lock are refused by git rather than forced. Returns how many
/// went, or an error naming each that didn't.
pub fn clean_up_worktrees(repo: &Path, paths: &[String]) -> Result<usize, String> {
    let wts = list_worktrees(repo)?;
    let mut removed = 0;
    let mut failed = Vec::new();
    for path in paths {
        let Some(wt) = wts.iter().find(|w| &w.path == path && !w.is_main) else {
            failed.push(format!("{path}: not a linked worktree"));
            continue;
        };
        match run(repo, &["worktree", "remove", "--", path]) {
            Ok(_) => removed += 1,
            // Older git can't remove a worktree whose folder is gone; clear its record as pruning would.
            Err(e) if wt.prunable && !wt.locked => match prune_one(repo, path) {
                Ok(true) => removed += 1,
                Ok(false) => failed.push(format!("{path}: {e}")),
                Err(e) => failed.push(format!("{path}: {e}")),
            },
            Err(e) => failed.push(format!("{path}: {e}")),
        }
    }
    if failed.is_empty() {
        Ok(removed)
    } else {
        let done = if removed > 0 { format!("Removed {removed}, but not these:\n") } else { String::new() };
        Err(format!("{done}{}", failed.join("\n")))
    }
}

pub fn unlock_worktree(repo: &Path, path: &str) -> Result<(), String> {
    run(repo, &["worktree", "unlock", path]).map(|_| ())
}

/// Clear git's record of one linked worktree whose folder is gone, as `git worktree prune` would, but
/// leaving other missing worktrees' records alone. Returns whether a record was found.
fn prune_one(repo: &Path, path: &str) -> Result<bool, String> {
    if Path::new(path).exists() {
        return Ok(false);
    }
    let common = run_str(repo, &["rev-parse", "--git-common-dir"])?;
    let admin = repo.join(common.trim()).join("worktrees");
    let norm = |p: &str| {
        let p = p.trim().replace('\\', "/");
        let p = p.strip_suffix("/.git").unwrap_or(&p).trim_end_matches('/').to_string();
        if cfg!(windows) { p.to_lowercase() } else { p }
    };
    let want = norm(path);
    let Ok(entries) = std::fs::read_dir(&admin) else { return Ok(false) };
    for entry in entries.flatten() {
        let Ok(gitdir) = std::fs::read_to_string(entry.path().join("gitdir")) else { continue };
        if norm(&gitdir) == want {
            std::fs::remove_dir_all(entry.path()).map_err(|e| format!("couldn't clear the worktree's record: {e}"))?;
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    #[test]
    fn add_and_remove() {
        let root = scratch_dir("worktrees");
        let a = root.join("a");
        init_repo(&a);
        std::fs::write(a.join("f"), "1\n").unwrap();
        git(&a, &["add", "-A"]);
        git(&a, &["commit", "-qm", "init"]);

        // New-branch worktree, then one for an existing branch.
        let wt1 = root.join("a-wts/feat");
        let p1 = add_worktree(&a, wt1.to_str().unwrap(), Some("feat"), Some("main")).unwrap();
        git(&a, &["branch", "other"]);
        let wt2 = root.join("a-wts/other");
        add_worktree(&a, wt2.to_str().unwrap(), None, Some("other")).unwrap();
        assert_eq!(list_worktrees(&a).unwrap().len(), 3);

        // A new branch from a remote branch doesn't track it.
        git(&a, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(&a, &["config", "remote.origin.url", "unused"]);
        git(&a, &["config", "remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*"]);
        let wt3 = root.join("a-wts/from-remote");
        let p3 = add_worktree(&a, wt3.to_str().unwrap(), Some("from-remote"), Some("origin/main")).unwrap();
        assert!(run_str(&a, &["config", "branch.from-remote.merge"]).is_err(), "no upstream");
        remove_worktree(&a, &p3, true, "none").unwrap();

        // Dirty + locked worktree needs force; branch deleted with it.
        std::fs::write(wt1.join("new.txt"), "x").unwrap();
        git(&a, &["worktree", "lock", "--reason", "busy", &p1]);
        let info = remove_info(&a, &p1).unwrap();
        assert!(info.locked && info.dirty == 1 && info.merged);
        assert_eq!(info.lock_reason.as_deref(), Some("busy"));
        assert!(remove_worktree(&a, &p1, false, "none").is_err());
        remove_worktree(&a, &p1, true, "safe").unwrap();
        assert!(!wt1.exists());
        assert!(!ref_exists(&a, "refs/heads/feat"));

        // Missing folder: removal just prunes the entry.
        std::fs::remove_dir_all(&wt2).unwrap();
        let p2 = list_worktrees(&a).unwrap().into_iter().find(|w| w.branch.as_deref() == Some("other")).unwrap().path;
        remove_worktree(&a, &p2, false, "none").unwrap();
        assert_eq!(list_worktrees(&a).unwrap().len(), 1);
        assert!(remove_worktree(&a, a.to_str().unwrap(), true, "none").is_err(), "main can't be removed");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn clean_up_several() {
        let root = scratch_dir("wt-cleanup");
        let a = root.join("a");
        init_repo(&a);
        git(&a, &["commit", "-q", "--allow-empty", "-m", "init"]);
        let add = |name: &str| {
            let p = root.join(name);
            git(&a, &["worktree", "add", "-q", "--detach", p.to_str().unwrap()]);
            canonical(&p).to_string_lossy().into_owned()
        };
        let (gone1, gone2, clean, dirty, kept) = (add("g1"), add("g2"), add("c"), add("d"), add("k"));
        std::fs::remove_dir_all(&gone1).unwrap();
        std::fs::remove_dir_all(&gone2).unwrap();
        std::fs::write(Path::new(&dirty).join("x"), "x").unwrap();

        // The dirty one is refused, and the rest go; untouched ones stay, missing or not.
        let err = clean_up_worktrees(&a, &[gone1.clone(), clean.clone(), dirty.clone()]).unwrap_err();
        assert!(err.starts_with("Removed 2, but not these:") && err.contains(&dirty), "{err}");
        let mut left: Vec<String> = list_worktrees(&a).unwrap().into_iter().skip(1).map(|w| w.path).collect();
        left.sort();
        let mut want = vec![gone2.clone(), dirty.clone(), kept.clone()];
        want.sort();
        assert_eq!(left, want);
        assert!(Path::new(&dirty).exists());

        assert_eq!(clean_up_worktrees(&a, &[gone2]).unwrap(), 1);

        // Clearing one missing worktree's record leaves another's alone (unlike `git worktree prune`).
        let (gone3, gone4) = (add("g3"), add("g4"));
        std::fs::remove_dir_all(&gone3).unwrap();
        std::fs::remove_dir_all(&gone4).unwrap();
        assert!(prune_one(&a, &gone3).unwrap());
        assert!(!prune_one(&a, &kept).unwrap(), "a worktree whose folder is there isn't pruned");
        let left: Vec<String> = list_worktrees(&a).unwrap().into_iter().map(|w| w.path).collect();
        assert!(!left.contains(&gone3) && left.contains(&gone4) && left.contains(&kept), "{left:?}");
        assert!(clean_up_worktrees(&a, &[a.to_string_lossy().into_owned()]).is_err(), "main can't be removed");
        let _ = std::fs::remove_dir_all(&root);
    }
}
