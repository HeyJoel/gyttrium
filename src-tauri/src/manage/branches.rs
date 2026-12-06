//! Branches: creating, renaming, switching and deleting them.

use super::check_name_clash;
use crate::git::{ref_exists, run, run_str};
use std::path::Path;

/// Check a new branch name with git's own rules.
pub(super) fn valid_branch_name(repo: &Path, name: &str) -> Result<(), String> {
    if name.trim().is_empty() || name.starts_with('-') {
        return Err("enter a branch name".into());
    }
    run(repo, &["check-ref-format", "--branch", name])
        .map(|_| ())
        .map_err(|_| format!("“{name}” isn't a valid branch name"))
}

/// Rename a local branch (works even if it's checked out in a worktree).
/// With `unset_upstream`, stop tracking the old remote branch so the next
/// push creates one under the new name.
pub fn rename_branch(repo: &Path, old: &str, new: &str, unset_upstream: bool) -> Result<(), String> {
    if old.starts_with('-') {
        return Err("invalid branch".into());
    }
    valid_branch_name(repo, new)?;
    // The branch being renamed doesn't count (main → Main is allowed), but
    // its remote copy does, since pushing would then add a second branch.
    check_name_clash(repo, "branch", new, Some(&format!("refs/heads/{old}")))?;
    if ref_exists(repo, &format!("refs/heads/{new}")) {
        return Err(format!("a branch named “{new}” already exists"));
    }
    run(repo, &["branch", "-m", old, new])?;
    if unset_upstream {
        let _ = run(repo, &["branch", "--unset-upstream", new]);
    }
    Ok(())
}

/// Switch a worktree to another branch. `branch` may be local, or remote
/// (`origin/x`, which checks out a tracking branch `x`). With `create`, a new
/// branch of that name is made from the current HEAD instead.
pub fn switch_branch(worktree: &Path, branch: Option<&str>, create: Option<&str>) -> Result<(), String> {
    if let Some(name) = create {
        valid_branch_name(worktree, name)?;
        check_name_clash(worktree, "branch", name, None)?;
        return run(worktree, &["switch", "-c", name]).map(|_| ());
    }
    let b = branch.ok_or("choose a branch")?;
    if b.starts_with('-') {
        return Err("invalid branch".into());
    }
    if ref_exists(worktree, &format!("refs/heads/{b}")) {
        return run(worktree, &["switch", b]).map(|_| ());
    }
    if ref_exists(worktree, &format!("refs/remotes/{b}")) {
        // A remote branch: switch to its local namesake if there is one,
        // else create a branch tracking it.
        let short = b.split_once('/').map(|(_, r)| r).unwrap_or(b);
        if ref_exists(worktree, &format!("refs/heads/{short}")) {
            return run(worktree, &["switch", short]).map(|_| ());
        }
        return run(worktree, &["switch", "--track", b]).map(|_| ());
    }
    Err(format!("no branch named “{b}”"))
}

/// Make a branch `name` at `start` (a branch, remote branch or commit; the
/// worktree's HEAD if None), and with `switch` check it out in `worktree`.
/// The new branch never tracks `start`: starting from `origin/main` shouldn't
/// make a later push go to main.
pub fn create_branch(worktree: &Path, name: &str, start: Option<&str>, switch: bool) -> Result<(), String> {
    valid_branch_name(worktree, name)?;
    check_name_clash(worktree, "branch", name, None)?;
    if ref_exists(worktree, &format!("refs/heads/{name}")) {
        return Err(format!("a branch named “{name}” already exists"));
    }
    if start.is_none() && !crate::git::has_head(worktree) {
        return Err(super::NO_COMMITS.into());
    }
    let start = start.unwrap_or("HEAD");
    if start.starts_with('-')
        || run(worktree, &["rev-parse", "--verify", "--quiet", &format!("{start}^{{commit}}")]).is_err()
    {
        return Err(format!("“{start}” isn't a branch or commit"));
    }
    if switch {
        run(worktree, &["switch", "--no-track", "-c", name, start])?;
    } else {
        run(worktree, &["branch", "--no-track", name, start])?;
    }
    Ok(())
}

/// Delete a local branch, even if it isn't merged (the UI warns first). With
/// `remote_too`, delete the branch it tracks on its remote as well.
pub fn delete_branch(repo: &Path, name: &str, remote_too: bool) -> Result<(), String> {
    if name.starts_with('-') || !ref_exists(repo, &format!("refs/heads/{name}")) {
        return Err(format!("no branch named “{name}”"));
    }
    if remote_too {
        let up = run_str(
            repo,
            &["for-each-ref", "--format=%(upstream:remotename)%00%(upstream:remoteref)", &format!("refs/heads/{name}")],
        )?;
        match up.trim().split_once('\0') {
            Some((remote, rref)) if !remote.is_empty() && !rref.is_empty() => {
                run(repo, &["push", remote, "--delete", rref])?;
            }
            _ => return Err(format!("{name} doesn't track a remote branch")),
        }
    }
    run(repo, &["branch", "-D", "--", name]).map(|_| ())
}

/// Put back a deleted local branch (Undo after a clean-up): at `sha`, with
/// the upstream it had. Fails if a branch of that name exists again.
pub fn restore_branch(
    repo: &Path,
    name: &str,
    sha: &str,
    upstream_remote: Option<&str>,
    upstream_ref: Option<&str>,
) -> Result<(), String> {
    valid_branch_name(repo, name)?;
    if !sha.bytes().all(|b| b.is_ascii_hexdigit()) || sha.len() < 40 {
        return Err("invalid commit".into());
    }
    // An empty old value: only if the branch doesn't exist (again).
    run(repo, &["update-ref", "-m", "branch: restored", &format!("refs/heads/{name}"), sha, ""])
        .map_err(|_| format!("couldn't restore {name}: a branch of that name exists"))?;
    if let (Some(remote), Some(merge)) = (upstream_remote, upstream_ref) {
        if remote.starts_with('-') || merge.starts_with('-') {
            return Err("invalid upstream".into());
        }
        run(repo, &["config", &format!("branch.{name}.remote"), remote])?;
        run(repo, &["config", &format!("branch.{name}.merge"), merge])?;
    }
    Ok(())
}

/// Delete a branch from its remote: `origin/feature` → push origin --delete.
pub fn delete_remote_branch(repo: &Path, remote_branch: &str) -> Result<(), String> {
    // Remote names can contain '/', so match against the real remotes.
    let remotes = run_str(repo, &["remote"])?;
    let (remote, branch) = remotes
        .lines()
        .filter_map(|r| remote_branch.strip_prefix(r).and_then(|b| b.strip_prefix('/')).map(|b| (r, b)))
        .max_by_key(|(r, _)| r.len())
        .ok_or_else(|| format!("“{remote_branch}” isn't a remote branch"))?;
    if branch.is_empty() || branch.starts_with('-') {
        return Err(format!("“{remote_branch}” isn't a remote branch"));
    }
    run(repo, &["push", remote, "--delete", &format!("refs/heads/{branch}")]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    /// Before the first commit there's nothing to branch from; say so plainly.
    #[test]
    fn branching_needs_a_commit() {
        let root = scratch_dir("nocommits");
        let repo = root.join("repo");
        init_repo(&repo);
        assert_eq!(create_branch(&repo, "feat", None, false).unwrap_err(), super::super::NO_COMMITS);
        let wt = root.join("wt").to_string_lossy().into_owned();
        let err = super::super::worktrees::add_worktree(&repo, &wt, Some("feat"), None).unwrap_err();
        assert_eq!(err, super::super::NO_COMMITS);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "first"]);
        create_branch(&repo, "feat", None, false).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn create_branch_at_a_start_point() {
        let root = scratch_dir("newbr");
        let g = |args: &[&str]| git(&root, args).trim().to_string();
        init_repo(&root);
        g(&["commit", "-q", "--allow-empty", "-m", "one"]);
        let first = g(&["rev-parse", "HEAD"]);
        g(&["commit", "-q", "--allow-empty", "-m", "two"]);
        let second = g(&["rev-parse", "HEAD"]);
        g(&["update-ref", "refs/remotes/origin/main", &first]);

        // From HEAD, staying on main.
        create_branch(&root, "here", None, false).unwrap();
        assert_eq!(g(&["rev-parse", "here"]), second);
        assert_eq!(g(&["branch", "--show-current"]), "main");
        // From a remote branch: no upstream is set.
        create_branch(&root, "from-remote", Some("origin/main"), false).unwrap();
        assert_eq!(g(&["rev-parse", "from-remote"]), first);
        assert!(run_str(&root, &["rev-parse", "--abbrev-ref", "from-remote@{upstream}"]).is_err());
        // And switching to it.
        create_branch(&root, "topic", Some(&first), true).unwrap();
        assert_eq!(g(&["branch", "--show-current"]), "topic");
        assert_eq!(g(&["rev-parse", "HEAD"]), first);

        assert!(create_branch(&root, "here", None, false).unwrap_err().contains("already exists"));
        assert!(create_branch(&root, "x", Some("no-such-thing"), false).is_err());
        assert!(create_branch(&root, "x", Some("-d"), false).is_err());
        assert!(create_branch(&root, "bad..name", None, false).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rename_and_switch() {
        let root = scratch_dir("br");
        let g = |args: &[&str]| git(&root, args);
        init_repo(&root);
        std::fs::write(root.join("f"), "1\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "one"]);
        g(&["branch", "old"]);

        assert!(rename_branch(&root, "old", "bad name", false).is_err());
        assert!(rename_branch(&root, "old", "main", false).is_err(), "existing name");
        rename_branch(&root, "old", "feature/new", false).unwrap();
        assert!(ref_exists(&root, "refs/heads/feature/new"));
        // Renaming the checked-out branch works too.
        rename_branch(&root, "main", "trunk", false).unwrap();
        assert_eq!(g(&["branch", "--show-current"]).trim(), "trunk");

        // Switch: existing, new, and uncommitted changes carried over.
        std::fs::write(root.join("g"), "dirty\n").unwrap();
        switch_branch(&root, Some("feature/new"), None).unwrap();
        assert_eq!(g(&["branch", "--show-current"]).trim(), "feature/new");
        assert!(root.join("g").exists(), "uncommitted file carried over");
        switch_branch(&root, None, Some("spike")).unwrap();
        assert_eq!(g(&["branch", "--show-current"]).trim(), "spike");
        assert!(switch_branch(&root, Some("nope"), None).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn delete_local_and_remote_branches() {
        let root = scratch_dir("delbr");
        let origin = root.join("origin.git");
        git(&root, &["init", "-q", "--bare", origin.to_str().unwrap()]);
        let repo = root.join("repo");
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);
        g(&["remote", "add", "origin", origin.to_str().unwrap()]);
        g(&["commit", "-q", "--allow-empty", "-m", "one"]);
        g(&["push", "-q", "-u", "origin", "main"]);
        // An unmerged, pushed branch, and one that only exists on the remote.
        g(&["switch", "-q", "-c", "topic"]);
        g(&["commit", "-q", "--allow-empty", "-m", "two"]);
        g(&["push", "-q", "-u", "origin", "topic"]);
        g(&["push", "-q", "origin", "main:refs/heads/elsewhere"]);
        g(&["switch", "-q", "main"]);
        g(&["branch", "local-only"]);

        assert!(delete_branch(&repo, "local-only", true).unwrap_err().contains("doesn't track"));
        delete_branch(&repo, "local-only", false).unwrap();
        assert!(!ref_exists(&repo, "refs/heads/local-only"));
        // Unmerged, and the remote copy too.
        delete_branch(&repo, "topic", true).unwrap();
        assert!(!ref_exists(&repo, "refs/heads/topic"));
        assert!(!ref_exists(&origin, "refs/heads/topic"));
        // The checked-out branch can't go.
        assert!(delete_branch(&repo, "main", false).is_err());
        assert!(delete_branch(&repo, "-D", false).is_err());

        delete_remote_branch(&repo, "origin/elsewhere").unwrap();
        assert!(!ref_exists(&origin, "refs/heads/elsewhere"));
        assert!(!ref_exists(&repo, "refs/remotes/origin/elsewhere"));
        assert!(delete_remote_branch(&repo, "nope/elsewhere").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Undo after a clean-up: the branch comes back where it was, with its upstream.
    #[test]
    fn restore_deleted_branch() {
        let root = scratch_dir("restore");
        let repo = root.join("repo");
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);
        g(&["commit", "-q", "--allow-empty", "-m", "one"]);
        g(&["branch", "topic"]);
        g(&["config", "branch.topic.remote", "origin"]);
        g(&["config", "branch.topic.merge", "refs/heads/topic"]);
        let sha = g(&["rev-parse", "topic"]).trim().to_string();
        delete_branch(&repo, "topic", false).unwrap();
        assert!(!ref_exists(&repo, "refs/heads/topic"));

        restore_branch(&repo, "topic", &sha, Some("origin"), Some("refs/heads/topic")).unwrap();
        assert_eq!(g(&["rev-parse", "topic"]).trim(), sha);
        assert_eq!(g(&["config", "branch.topic.merge"]).trim(), "refs/heads/topic");
        // Not over a branch that's there again.
        assert!(restore_branch(&repo, "topic", &sha, None, None).is_err());
        assert!(restore_branch(&repo, "other", "HEAD", None, None).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
