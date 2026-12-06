//! Merging one branch into another: a fast-forward, a merge commit, or a
//! squash left staged for the commit box. Conflicts are resolved outside the
//! app (in the user's editor), as for rebase; `merge_state` feeds the banner,
//! for a squash too (git leaves no MERGE_HEAD then, but does leave SQUASH_MSG
//! and the unmerged files).

use super::rebase::{Conflict, conflicts, stage};
use super::{ChildSlot, run_streaming};
use crate::git::{list_worktrees, run, run_str};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergePreview {
    /// Commits `from` has that `into` doesn't: what the merge brings in.
    pub incoming: usize,
    /// Commits `into` has that `from` doesn't. With none, it can fast-forward.
    pub own: usize,
    /// The worktree `into` is checked out in. Without one, only a
    /// fast-forward can be done (there's nowhere to make a merge commit).
    pub worktree: Option<String>,
    /// Whether that worktree has uncommitted changes to tracked files, which
    /// git won't merge over (unless stashed).
    pub dirty: bool,
    /// The worktree `from` is checked out in, if it's a local branch: it
    /// can't be deleted afterwards while it is.
    pub from_worktree: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MergeMode {
    /// Fast-forward if possible, else a merge commit (git's default).
    Ff,
    /// Always a merge commit.
    NoFf,
    /// The changes staged as one new commit, for the commit box.
    Squash,
}

fn count(repo: &Path, range: &str) -> usize {
    run_str(repo, &["rev-list", "--count", range, "--"]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

/// The commit `rev` names, checked.
fn commit_of(repo: &Path, rev: &str) -> Result<String, String> {
    if rev.starts_with('-') || rev.is_empty() {
        return Err("invalid branch".into());
    }
    run_str(repo, &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")])
        .map(|s| s.trim().to_string())
        .map_err(|_| format!("There's no branch {rev}"))
}

/// What merging `from` (any branch, local or remote) into local branch `into` would do.
pub fn merge_preview(repo: &Path, into: &str, from: &str) -> Result<MergePreview, String> {
    let (into_sha, from_sha) = (commit_of(repo, &format!("refs/heads/{into}"))?, commit_of(repo, from)?);
    let wts = list_worktrees(repo)?;
    let checked_out =
        |b: &str| wts.iter().find(|w| w.branch.as_deref() == Some(b) && !w.prunable).map(|w| w.path.clone());
    let worktree = checked_out(into);
    let dirty = worktree.as_ref().is_some_and(|w| {
        run_str(Path::new(w), &["status", "--porcelain", "--untracked-files=no"]).is_ok_and(|s| !s.trim().is_empty())
    });
    Ok(MergePreview {
        incoming: count(repo, &format!("{into_sha}..{from_sha}")),
        own: count(repo, &format!("{from_sha}..{into_sha}")),
        worktree,
        dirty,
        from_worktree: checked_out(from),
    })
}

/// Merge `from` into `into`. In `into`'s worktree this is `git merge`
/// (`autostash` stashes uncommitted changes there first); with no worktree
/// only a fast-forward is possible, done by moving the branch. Returns
/// "done", "stopped" (conflicts, for the banner) or "squashed" (the changes
/// are staged for the commit box).
pub fn merge_start(
    repo: &Path,
    into: &str,
    from: &str,
    mode: MergeMode,
    autostash: bool,
    slot: ChildSlot,
    on_line: impl Fn(&str) + Send + Sync + 'static,
) -> Result<String, String> {
    let p = merge_preview(repo, into, from)?;
    if p.incoming == 0 {
        return Err(format!("{into} already has everything in {from}"));
    }
    let Some(wt) = p.worktree else {
        if p.own > 0 || mode != MergeMode::Ff {
            return Err(format!(
                "{into} isn't checked out in a worktree, so it can only be fast-forwarded. Open it in a worktree to merge."
            ));
        }
        let (old, new) = (commit_of(repo, &format!("refs/heads/{into}"))?, commit_of(repo, from)?);
        on_line(&format!("Fast-forwarding {into} to {from}"));
        // With the old value, so it fails rather than lose a commit made meanwhile.
        run(repo, &["update-ref", &format!("refs/heads/{into}"), &new, &old])?;
        return Ok("done".into());
    };
    let wt = Path::new(&wt);
    if let Some(s) = merge_state(wt) {
        let what = if s.squash { "A squash" } else { "A merge" };
        return Err(format!("{what} is already under way in {into}. Finish or abort it first (see the banner)."));
    }
    let squash = mode == MergeMode::Squash;
    // A squash stashes the changes itself (see `stash_aside`); a merge leaves it to git.
    let aside = if squash && autostash { stash_aside(wt)? } else { None };
    let mut args = vec!["merge", "--no-edit"];
    args.push(match mode {
        MergeMode::Ff => "--ff",
        MergeMode::NoFf => "--no-ff",
        MergeMode::Squash => "--squash",
    });
    if autostash && !squash {
        args.push("--autostash");
    }
    args.push(from);
    let result = run_streaming(wt, &args, &[], slot, on_line);
    // Stopped on conflicts (a staged squash with none is only a stop if this one made it, which `result` says).
    let stopped = || merge_state(wt).is_some_and(|s| !s.squash || !s.conflicts.is_empty());
    if let Some(sha) = &aside {
        if result.is_ok() || stopped() {
            // Kept until the squash is committed (git applies it then) or cancelled (`squash_abort`).
            run(wt, &["update-ref", "-m", "autostash", AUTOSTASH_REF, sha])?;
        } else {
            // Nothing was merged: put the changes straight back.
            restore_aside(wt, sha)?;
        }
    }
    match result {
        Ok(_) if squash => Ok("squashed".into()),
        Ok(_) => Ok("done".into()),
        Err(_) if stopped() => Ok("stopped".into()),
        Err(e) if e.contains("would be overwritten by merge") => {
            Err(format!("{into} has uncommitted changes to files the merge changes. Commit or stash them first."))
        }
        Err(e) if e.contains("untracked working tree files would be") => {
            Err(format!("{into} has untracked files the merge would overwrite. Move or delete them first."))
        }
        Err(e) => Err(e),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Deletable {
    /// Its remote copy (`origin/feature`), to offer deleting too.
    pub upstream: Option<String>,
}

/// Whether `branch` can be deleted after a merge: a local branch that isn't
/// checked out in any worktree.
pub fn deletable(repo: &Path, branch: &str) -> Option<Deletable> {
    commit_of(repo, &format!("refs/heads/{branch}")).ok()?;
    if list_worktrees(repo).ok()?.iter().any(|w| w.branch.as_deref() == Some(branch)) {
        return None;
    }
    let up = run_str(
        repo,
        &["for-each-ref", "--format=%(upstream:short)%00%(upstream:track)", &format!("refs/heads/{branch}")],
    )
    .unwrap_or_default();
    let (name, track) = up.trim().split_once('\0').unwrap_or_default();
    let upstream = (!name.is_empty() && track != "[gone]").then(|| name.to_string());
    Some(Deletable { upstream })
}

/// Delete `branch` after merging it into `into`, and its remote copy if
/// asked. Unless `squashed` (whose commits never reach `into`), only if it's
/// fully merged, so nothing is lost.
pub fn delete_merged(repo: &Path, branch: &str, into: &str, squashed: bool, remote_too: bool) -> Result<(), String> {
    let (b, i) = (commit_of(repo, &format!("refs/heads/{branch}"))?, commit_of(repo, &format!("refs/heads/{into}"))?);
    if !squashed && run(repo, &["merge-base", "--is-ancestor", &b, &i]).is_err() {
        return Err(format!("{branch} isn't fully merged into {into}, so it was kept"));
    }
    super::branches::delete_branch(repo, branch, remote_too)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeState {
    /// The branch being merged into (checked out here).
    pub branch: String,
    /// What's being merged, as git's merge message names it (`feature`, `origin/main`).
    pub from: String,
    /// A squash: Continue stages the files, then asks for the commit message.
    /// With no conflicts it's staged, waiting to be committed.
    pub squash: bool,
    pub conflicts: Vec<Conflict>,
}

/// The merge in progress in `worktree` (stopped on conflicts, or a squash
/// staged and waiting to be committed), if any.
pub fn merge_state(worktree: &Path) -> Option<MergeState> {
    let gd = crate::git::worktree_git_dir(worktree)?;
    let branch =
        || run_str(worktree, &["symbolic-ref", "--short", "-q", "HEAD"]).unwrap_or_default().trim().to_string();
    if !gd.join("MERGE_HEAD").exists() {
        // A squash, stopped on conflicts or staged waiting to be committed: git
        // leaves SQUASH_MSG until it's committed or reset. Its message lists the
        // commits, not the branch, so name the first commit's branch.
        let msg = std::fs::read_to_string(gd.join("SQUASH_MSG")).ok()?;
        let conflicts = conflicts(worktree);
        let sha = msg.lines().find_map(|l| l.strip_prefix("commit ")).unwrap_or_default().trim().to_string();
        let from =
            run_str(worktree, &["name-rev", "--name-only", "--no-undefined", "--exclude=refs/tags/*", "--", &sha])
                .map(|n| n.trim().split(['~', '^']).next().unwrap_or_default().to_string())
                .unwrap_or_else(|_| sha.chars().take(8).collect());
        return Some(MergeState { branch: branch(), from, squash: true, conflicts });
    }
    // "Merge branch 'feature' into main", "Merge remote-tracking branch 'origin/x'".
    let msg = std::fs::read_to_string(gd.join("MERGE_MSG")).unwrap_or_default();
    let from = msg.lines().next().and_then(|l| l.split('\'').nth(1)).map(String::from).unwrap_or_else(|| {
        std::fs::read_to_string(gd.join("MERGE_HEAD")).unwrap_or_default().chars().take(8).collect()
    });
    Some(MergeState { branch: branch(), from, squash: false, conflicts: conflicts(worktree) })
}

/// Stage the resolved files and make the merge commit, with git's message.
/// For a squash, just stage them: the app then asks for the commit message.
/// Returns "done" or "squashed".
pub fn merge_continue(worktree: &Path) -> Result<String, String> {
    let state = merge_state(worktree).ok_or("no merge in progress")?;
    if let Some(c) = state.conflicts.iter().find(|c| !c.resolved) {
        return Err(format!("{} still has conflict markers", c.path));
    }
    stage(worktree, &state.conflicts)?;
    if state.squash {
        return Ok("squashed".into());
    }
    run(worktree, &["commit", "--no-edit"]).map(|_| "done".into())
}

/// Undo the merge. A squash has no merge to abort: put back what it changed.
pub fn merge_abort(worktree: &Path) -> Result<(), String> {
    if merge_state(worktree).is_some_and(|s| s.squash) {
        return squash_abort(worktree);
    }
    run(worktree, &["merge", "--abort"]).map(|_| ())
}

/// Where a squash keeps the changes it stashed: the ref `git merge --autostash` uses, which `git commit` applies
/// once the squash is committed.
const AUTOSTASH_REF: &str = "MERGE_AUTOSTASH";

/// Stash the worktree's uncommitted changes to tracked files for a squash, as `git merge --autostash` does, but
/// without git's own autostash. That puts the changes back as soon as a clean squash is staged, mixed in with
/// it, so cancelling it (`reset --merge`) fails on any file both touch. Kept aside, they come back when the squash
/// is committed or cancelled. Returns the stash commit, or `None` if there was nothing to stash.
fn stash_aside(worktree: &Path) -> Result<Option<String>, String> {
    let sha = run_str(worktree, &["stash", "create", "autostash"])?.trim().to_string();
    if sha.is_empty() {
        return Ok(None);
    }
    run(worktree, &["reset", "-q", "--hard"])?;
    Ok(Some(sha))
}

/// Put stashed changes back on the worktree. If they don't apply, keep them in the stash list rather than lose them.
fn restore_aside(worktree: &Path, sha: &str) -> Result<(), String> {
    if run(worktree, &["stash", "apply", "-q", sha]).is_ok() {
        return Ok(());
    }
    run(worktree, &["stash", "store", "-m", "autostash", sha])?;
    Err("Your uncommitted changes couldn't be put back, so they're kept in the git stash (git stash pop)".into())
}

/// Undo a squash, staged or stopped on conflicts. Changes it stashed are put back; other uncommitted changes
/// are kept, as `merge --abort` keeps them.
pub fn squash_abort(worktree: &Path) -> Result<(), String> {
    // Taken off the ref first: the reset would otherwise move it to the stash list without applying it.
    let aside = run_str(worktree, &["rev-parse", "-q", "--verify", AUTOSTASH_REF]).ok().map(|s| s.trim().to_string());
    if aside.is_some() {
        run(worktree, &["update-ref", "-d", AUTOSTASH_REF])?;
    }
    let reset = run(worktree, &["reset", "-q", "--merge"]);
    if let Err(e) = reset {
        // Leave things as they were, stash included.
        if let Some(sha) = &aside {
            let _ = run(worktree, &["update-ref", "-m", "autostash", AUTOSTASH_REF, sha]);
        }
        return Err(e);
    }
    if let Some(gd) = crate::git::worktree_git_dir(worktree) {
        let _ = std::fs::remove_file(gd.join("SQUASH_MSG"));
    }
    match aside {
        Some(sha) => restore_aside(worktree, &sha),
        None => Ok(()),
    }
}

/// A message for a squash's commit: the squashed commits' messages, oldest
/// first, as `git rebase -i` does when squashing, from the list git wrote to
/// SQUASH_MSG. "Squash <from> into <into>" if there are none.
pub fn squash_message(worktree: &Path, from: &str, into: &str) -> String {
    let msg = crate::git::worktree_git_dir(worktree)
        .and_then(|gd| std::fs::read_to_string(gd.join("SQUASH_MSG")).ok())
        .unwrap_or_default();
    // Each commit is "commit <sha>", headers, a blank line, then the message indented 4 spaces.
    let mut commits: Vec<Vec<&str>> = Vec::new();
    let mut in_body = false;
    for line in msg.lines() {
        if line.starts_with("commit ") {
            commits.push(Vec::new());
            in_body = false;
        } else if line.is_empty() && !commits.is_empty() {
            in_body = true;
            if let Some(c) = commits.last_mut().filter(|c| !c.is_empty()) {
                c.push("");
            }
        } else if let (true, Some(c), Some(text)) = (in_body, commits.last_mut(), line.strip_prefix("    ")) {
            c.push(text);
        }
    }
    commits.reverse();
    let messages: Vec<String> =
        commits.iter().map(|c| c.join("\n").trim().to_string()).filter(|m| !m.is_empty()).collect();
    if messages.is_empty() {
        return format!("Squash {from} into {into}");
    }
    messages.join("\n\n")
}

/// Commit a staged squash with `message`, finishing it. git then puts back changes it stashed; if they clash,
/// returns a note saying where (otherwise `None`).
pub fn squash_commit(worktree: &Path, message: &str) -> Result<Option<String>, String> {
    if message.trim().is_empty() {
        return Err("Write a commit message".into());
    }
    crate::git::run_with(worktree, &["commit", "-q", "-F", "-"], &[], Some(message.as_bytes()))?;
    // Nothing is unmerged after a commit unless putting the stashed changes back conflicted.
    let unmerged = conflicts(worktree);
    Ok((!unmerged.is_empty()).then(|| super::unstage_autostash_conflicts(worktree)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    fn start(repo: &Path, into: &str, from: &str, mode: MergeMode) -> Result<String, String> {
        merge_start(repo, into, from, mode, false, Default::default(), |_| {})
    }

    #[test]
    fn merge_modes_and_conflicts() {
        let root = scratch_dir("merge");
        init_repo(&root);
        let g = |args: &[&str]| git(&root, args);
        std::fs::write(root.join("a"), "1\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "base"]);
        g(&["branch", "feat"]);
        g(&["checkout", "-q", "feat"]);
        std::fs::write(root.join("b"), "feat\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "feat adds b"]);
        g(&["checkout", "-q", "main"]);
        let parents = |rev: &str| g(&["rev-list", "--parents", "-n", "1", rev]).split_whitespace().count() - 1;

        // Not checked out (main is; feat isn't): only a fast-forward, by moving the branch.
        g(&["branch", "other", "main"]);
        let p = merge_preview(&root, "other", "feat").unwrap();
        assert_eq!((p.incoming, p.own, p.worktree), (1, 0, None));
        assert!(start(&root, "other", "feat", MergeMode::NoFf).is_err());
        assert_eq!(start(&root, "other", "feat", MergeMode::Ff).unwrap(), "done");
        assert_eq!(g(&["rev-parse", "other"]), g(&["rev-parse", "feat"]));
        assert!(start(&root, "other", "feat", MergeMode::Ff).unwrap_err().contains("already has"));

        // In main's worktree: --no-ff makes a merge commit even though it could fast-forward.
        assert!(merge_preview(&root, "main", "feat").unwrap().worktree.is_some());
        assert_eq!(start(&root, "main", "feat", MergeMode::NoFf).unwrap(), "done");
        assert_eq!(parents("main"), 2);

        // Squash: the changes staged, nothing committed.
        g(&["checkout", "-q", "-b", "sq", "main~1"]);
        assert_eq!(start(&root, "sq", "feat", MergeMode::Squash).unwrap(), "squashed");
        assert_eq!(g(&["diff", "--cached", "--name-only"]).trim(), "b");
        g(&["commit", "-qm", "squashed feat"]);
        assert_eq!(parents("sq"), 1);

        // A conflict stops, with the file listed; abort puts things back.
        g(&["checkout", "-q", "-b", "left", "main"]);
        std::fs::write(root.join("a"), "left\n").unwrap();
        g(&["commit", "-qam", "left a"]);
        g(&["checkout", "-q", "-b", "right", "main"]);
        std::fs::write(root.join("a"), "right\n").unwrap();
        g(&["commit", "-qam", "right a"]);
        assert_eq!(start(&root, "right", "left", MergeMode::Ff).unwrap(), "stopped");
        let st = merge_state(&root).unwrap();
        assert_eq!((st.branch.as_str(), st.from.as_str()), ("right", "left"));
        assert!(st.conflicts.len() == 1 && !st.conflicts[0].resolved);
        assert!(merge_continue(&root).unwrap_err().contains("conflict markers"));
        merge_abort(&root).unwrap();
        assert!(merge_state(&root).is_none());

        // Again, resolved this time: continue makes the merge commit.
        assert_eq!(start(&root, "right", "left", MergeMode::Ff).unwrap(), "stopped");
        std::fs::write(root.join("a"), "both\n").unwrap();
        assert!(merge_state(&root).unwrap().conflicts[0].resolved);
        merge_continue(&root).unwrap();
        assert!(merge_state(&root).is_none());
        assert_eq!(parents("right"), 2);

        // A squash that conflicts stops too, and the banner sees it; abort undoes it.
        g(&["checkout", "-q", "-b", "sq2", "right~1"]);
        let head = g(&["rev-parse", "HEAD"]);
        assert_eq!(start(&root, "sq2", "left", MergeMode::Squash).unwrap(), "stopped");
        let st = merge_state(&root).unwrap();
        assert!(st.squash && st.from == "left" && st.conflicts.len() == 1);
        merge_abort(&root).unwrap();
        assert!(merge_state(&root).is_none());
        assert_eq!(g(&["status", "--porcelain"]).trim(), "");
        // Resolved, Continue stages it and leaves the commit to the user.
        assert_eq!(start(&root, "sq2", "left", MergeMode::Squash).unwrap(), "stopped");
        std::fs::write(root.join("a"), "both\n").unwrap();
        assert_eq!(merge_continue(&root).unwrap(), "squashed");
        // Still shown, as a squash staged and waiting to be committed; another merge waits for it.
        let st = merge_state(&root).unwrap();
        assert!(st.squash && st.conflicts.is_empty() && st.from == "left");
        assert!(start(&root, "sq2", "left", MergeMode::Ff).unwrap_err().contains("already under way"));
        assert_eq!(g(&["rev-parse", "HEAD"]), head);
        assert_eq!(g(&["diff", "--cached", "--name-only"]).trim(), "a");
        assert_eq!(squash_message(&root, "left", "sq2"), "left a");
        assert!(squash_commit(&root, "  ").is_err());
        squash_commit(&root, "squash left").unwrap();
        assert_eq!(g(&["log", "-1", "--format=%s"]).trim(), "squash left");
        assert!(merge_state(&root).is_none());

        // A staged squash can be cancelled; its message lists the commits.
        g(&["checkout", "-q", "-b", "sq3", "main~1"]);
        g(&["checkout", "-q", "-b", "two", "main~1"]);
        std::fs::write(root.join("c"), "1\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "first", "-m", "Its body."]);
        std::fs::write(root.join("c"), "2\n").unwrap();
        g(&["commit", "-qam", "second"]);
        g(&["checkout", "-q", "sq3"]);
        assert_eq!(start(&root, "sq3", "two", MergeMode::Squash).unwrap(), "squashed");
        assert_eq!(squash_message(&root, "two", "sq3"), "first\n\nIts body.\n\nsecond");
        squash_abort(&root).unwrap();
        assert_eq!(g(&["status", "--porcelain"]).trim(), "");

        // Uncommitted changes in the way: a plain message, and the preview knows.
        std::fs::write(root.join("a"), "edit\n").unwrap();
        assert!(merge_preview(&root, "sq3", "feat").unwrap().dirty);
        g(&["checkout", "-q", "--", "a"]);
        g(&["checkout", "-q", "-b", "edits", "left"]);
        std::fs::write(root.join("a"), "edit\n").unwrap();
        let e = start(&root, "edits", "right", MergeMode::Ff).unwrap_err();
        assert!(e.contains("uncommitted changes"), "{e}");
        g(&["checkout", "-q", "--", "a"]);

        // Deleting afterwards: only once it's merged, unless it was squashed.
        assert!(deletable(&root, "edits").is_none()); // checked out here
        assert!(deletable(&root, "feat").unwrap().upstream.is_none());
        assert!(delete_merged(&root, "feat", "sq", false, false).is_err()); // squashed in, not merged
        g(&["branch", "feat2", "feat"]);
        delete_merged(&root, "feat2", "sq", true, false).unwrap();
        delete_merged(&root, "feat", "main", false, false).unwrap();
        assert!(g(&["branch", "--list", "feat"]).trim().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A squash over uncommitted changes keeps them aside until it's finished: cancelling puts them back even
    /// when they touch the same file as the squash, or it stopped on conflicts, and committing restores them.
    #[test]
    fn squash_keeps_uncommitted_changes() {
        let root = scratch_dir("merge-squash-stash");
        init_repo(&root);
        let g = |args: &[&str]| git(&root, args);
        let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap();
        std::fs::write(root.join("a"), "1\n2\n3\n4\n5\n").unwrap();
        std::fs::write(root.join("b"), "1\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "base"]);
        g(&["checkout", "-q", "-b", "feat"]);
        std::fs::write(root.join("a"), "1\n2\n3\n4\nfeat\n").unwrap();
        g(&["commit", "-qam", "feat"]);
        g(&["checkout", "-q", "main"]);
        let squash = || merge_start(&root, "main", "feat", MergeMode::Squash, true, Default::default(), |_| {});
        let mine = "mine\n2\n3\n4\n5\n";

        // Staged cleanly, with your edit to the same file aside: only the squash is staged, and cancelling
        // gives the edit back.
        std::fs::write(root.join("a"), mine).unwrap();
        std::fs::write(root.join("b"), "mine\n").unwrap();
        assert_eq!(squash().unwrap(), "squashed");
        assert_eq!(read("a"), "1\n2\n3\n4\nfeat\n");
        squash_abort(&root).unwrap();
        assert_eq!((read("a").as_str(), read("b").as_str()), (mine, "mine\n"));
        assert_eq!(g(&["stash", "list"]).trim(), "");

        // Stopped on conflicts: aborting from the banner gives it back too.
        let main_a = "1\n2\n3\n4\nmain\n";
        std::fs::write(root.join("a"), main_a).unwrap();
        g(&["commit", "-qam", "main edits a and b"]);
        std::fs::write(root.join("b"), "mine again\n").unwrap();
        assert_eq!(squash().unwrap(), "stopped");
        assert!(merge_state(&root).unwrap().squash);
        merge_abort(&root).unwrap();
        assert!(merge_state(&root).is_none());
        assert_eq!((read("a").as_str(), read("b").as_str()), (main_a, "mine again\n"));
        assert_eq!(g(&["status", "--porcelain"]).trim(), "M b");

        // Committed: git puts the changes back.
        g(&["reset", "-q", "--hard", "HEAD~1"]);
        std::fs::write(root.join("b"), "mine\n").unwrap();
        assert_eq!(squash().unwrap(), "squashed");
        assert_eq!(squash_commit(&root, "squash feat").unwrap(), None);
        assert_eq!(read("b"), "mine\n");
        assert_eq!(read("a"), "1\n2\n3\n4\nfeat\n");

        // Changes that clash with what was squashed: committed, and left as an edit with markers.
        g(&["reset", "-q", "--hard", "HEAD~1"]);
        std::fs::write(root.join("a"), "1\n2\n3\n4\nmine\n").unwrap();
        assert_eq!(squash().unwrap(), "squashed");
        let note = squash_commit(&root, "squash feat").unwrap().expect("a clash");
        assert!(note.contains("clash with it in a"), "{note}");
        assert!(read("a").contains("<<<<<<<"));
        assert_eq!(g(&["status", "--porcelain"]).trim(), "M a");
        let _ = std::fs::remove_dir_all(&root);
    }
}
