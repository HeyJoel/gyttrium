//! Merging one branch into another: a fast-forward, a merge commit, or a
//! squash left staged for the commit box. Conflicts are resolved outside the
//! app (in the user's editor), as for rebase; `merge_state` feeds the banner.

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
    let worktree =
        list_worktrees(repo)?.into_iter().find(|w| w.branch.as_deref() == Some(into) && !w.prunable).map(|w| w.path);
    Ok(MergePreview {
        incoming: count(repo, &format!("{into_sha}..{from_sha}")),
        own: count(repo, &format!("{from_sha}..{into_sha}")),
        worktree,
    })
}

/// Merge `from` into `into`. In `into`'s worktree this is `git merge`
/// (`autostash` stashes uncommitted changes there first); with no worktree
/// only a fast-forward is possible, done by moving the branch. Returns
/// "done", "stopped" (conflicts, for the banner) or "squashed" (the changes
/// are staged for the commit box; any conflicting files are left as edits
/// with conflict markers, since a squash isn't a merge in progress).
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
    let mut args = vec!["merge", "--no-edit"];
    args.push(match mode {
        MergeMode::Ff => "--ff",
        MergeMode::NoFf => "--no-ff",
        MergeMode::Squash => "--squash",
    });
    if autostash {
        args.push("--autostash");
    }
    args.push(from);
    let result = run_streaming(wt, &args, &[], slot, on_line);
    let conflicted = conflicts(wt);
    match result {
        Ok(_) if mode == MergeMode::Squash => Ok("squashed".into()),
        Ok(_) => Ok("done".into()),
        Err(_) if merge_state(wt).is_some() => Ok("stopped".into()),
        Err(_) if mode == MergeMode::Squash && !conflicted.is_empty() => {
            // No merge in progress to continue: leave the files as edits with markers.
            let mut args = vec!["reset", "-q", "--"];
            args.extend(conflicted.iter().map(|c| c.path.as_str()));
            run(wt, &args)?;
            Ok("squashed".into())
        }
        Err(e) => Err(e),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeState {
    /// The branch being merged into (checked out here).
    pub branch: String,
    /// What's being merged, as git's merge message names it (`feature`, `origin/main`).
    pub from: String,
    pub conflicts: Vec<Conflict>,
}

/// The merge in progress in `worktree` (stopped on conflicts), if any.
pub fn merge_state(worktree: &Path) -> Option<MergeState> {
    let gd = crate::git::worktree_git_dir(worktree)?;
    if !gd.join("MERGE_HEAD").exists() {
        return None;
    }
    // "Merge branch 'feature' into main", "Merge remote-tracking branch 'origin/x'".
    let msg = std::fs::read_to_string(gd.join("MERGE_MSG")).unwrap_or_default();
    let from = msg.lines().next().and_then(|l| l.split('\'').nth(1)).map(String::from).unwrap_or_else(|| {
        std::fs::read_to_string(gd.join("MERGE_HEAD")).unwrap_or_default().chars().take(8).collect()
    });
    let branch = run_str(worktree, &["symbolic-ref", "--short", "-q", "HEAD"]).unwrap_or_default().trim().to_string();
    Some(MergeState { branch, from, conflicts: conflicts(worktree) })
}

/// Stage the resolved files and make the merge commit, with git's message.
pub fn merge_continue(worktree: &Path) -> Result<(), String> {
    let state = merge_state(worktree).ok_or("no merge in progress")?;
    if let Some(c) = state.conflicts.iter().find(|c| !c.resolved) {
        return Err(format!("{} still has conflict markers", c.path));
    }
    stage(worktree, &state.conflicts)?;
    run(worktree, &["commit", "--no-edit"]).map(|_| ())
}

pub fn merge_abort(worktree: &Path) -> Result<(), String> {
    run(worktree, &["merge", "--abort"]).map(|_| ())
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
        let _ = std::fs::remove_dir_all(&root);
    }
}
