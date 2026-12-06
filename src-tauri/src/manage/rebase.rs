//! A non-interactive rebase, with conflicts resolved outside the app (in the
//! user's editor). The banner in the UI reads `rebase_state` to show progress.

use super::{ChildSlot, run_streaming};
use crate::git::{run, run_str};
use serde::Serialize;
use std::path::Path;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub path: String,
    /// The file no longer contains conflict markers (ready to continue).
    pub resolved: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RebaseState {
    /// The branch being rebased, e.g. "feature/x".
    pub branch: String,
    /// What it's being rebased onto (a branch name if one points there).
    pub onto: String,
    pub step: usize,
    pub total: usize,
    pub conflicts: Vec<Conflict>,
}

fn has_conflict_markers(path: &Path) -> bool {
    std::fs::read(path)
        .map(|b| {
            String::from_utf8_lossy(&b)
                .lines()
                .any(|l| l.starts_with("<<<<<<< ") || l.starts_with(">>>>>>> ") || l == "=======")
        })
        .unwrap_or(false)
}

/// The in-progress rebase in `worktree`, if any.
pub fn rebase_state(worktree: &Path) -> Option<RebaseState> {
    let gd = crate::git::worktree_git_dir(worktree)?;
    let dir = ["rebase-merge", "rebase-apply"].iter().map(|d| gd.join(d)).find(|d| d.exists())?;
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok().map(|s| s.trim().to_string());
    let num = |f: &str| read(f).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
    let (step, total) =
        if dir.ends_with("rebase-merge") { (num("msgnum"), num("end")) } else { (num("next"), num("last")) };
    let branch = read("head-name").unwrap_or_default();
    let branch = branch.strip_prefix("refs/heads/").unwrap_or(&branch).to_string();
    let onto_sha = read("onto").unwrap_or_default();
    let onto = run_str(
        worktree,
        &["for-each-ref", "--points-at", &onto_sha, "--format=%(refname:short)", "refs/heads", "refs/remotes"],
    )
    .ok()
    .and_then(|s| s.lines().find(|l| !l.ends_with("/HEAD")).map(String::from))
    .unwrap_or_else(|| onto_sha.chars().take(8).collect());
    Some(RebaseState { branch, onto, step, total, conflicts: conflicts(worktree) })
}

/// The files git has as conflicted (unmerged) in `worktree`, and whether
/// each is resolved yet (no conflict markers left). Shared with merging.
pub(super) fn conflicts(worktree: &Path) -> Vec<Conflict> {
    run_str(worktree, &["diff", "--name-only", "--diff-filter=U"])
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty())
        .map(|p| Conflict { path: p.to_string(), resolved: !has_conflict_markers(&worktree.join(p)) })
        .collect()
}

/// Stage `files` (resolved conflicts), a chunk at a time. Shared with merging.
pub(super) fn stage(worktree: &Path, files: &[Conflict]) -> Result<(), String> {
    for chunk in files.chunks(200) {
        let mut args = vec!["add", "--"];
        args.extend(chunk.iter().map(|c| c.path.as_str()));
        run(worktree, &args)?;
    }
    Ok(())
}

/// Start `git rebase [--autostash] <onto>` (or `--onto <onto> <since>`),
/// streaming its output. Returns "done" when it completes, or "stopped" when
/// it stops on conflicts.
pub fn rebase_start(
    worktree: &Path,
    onto: &str,
    since: Option<&str>,
    autostash: bool,
    slot: ChildSlot,
    on_line: impl Fn(&str) + Send + Sync + 'static,
) -> Result<String, String> {
    if onto.starts_with('-') || onto.is_empty() {
        return Err("choose a branch to rebase onto".into());
    }
    if since.is_some_and(|s| s.starts_with('-') || s.is_empty()) {
        return Err("invalid commit".into());
    }
    let mut args = vec!["rebase"];
    if autostash {
        args.push("--autostash");
    }
    // `since`: replay only the commits after it (`--onto onto since`), as
    // after the upstream was rewritten, when the older ones are its old version.
    match since {
        Some(s) => args.extend(["--onto", onto, s]),
        None => args.push(onto),
    }
    match run_streaming(worktree, &args, &[], slot, on_line) {
        Ok(_) => Ok("done".into()),
        Err(_) if rebase_state(worktree).is_some() => Ok("stopped".into()),
        Err(e) => Err(e),
    }
}

/// Stage files whose conflicts have been resolved, then continue.
pub fn rebase_continue(
    worktree: &Path,
    slot: ChildSlot,
    on_line: impl Fn(&str) + Send + Sync + 'static,
) -> Result<String, String> {
    let state = rebase_state(worktree).ok_or("no rebase in progress")?;
    if let Some(c) = state.conflicts.iter().find(|c| !c.resolved) {
        return Err(format!("{} still has conflict markers", c.path));
    }
    stage(worktree, &state.conflicts)?;
    match run_streaming(worktree, &["rebase", "--continue"], &[], slot, on_line) {
        Ok(_) if rebase_state(worktree).is_none() => Ok("done".into()),
        Ok(_) => Ok("stopped".into()),
        Err(_) if rebase_state(worktree).is_some() => Ok("stopped".into()),
        Err(e) => Err(e),
    }
}

pub fn rebase_skip(worktree: &Path) -> Result<String, String> {
    match run(worktree, &["rebase", "--skip"]) {
        _ if rebase_state(worktree).is_some() => Ok("stopped".into()),
        Ok(_) => Ok("done".into()),
        Err(e) => Err(e),
    }
}

pub fn rebase_abort(worktree: &Path) -> Result<(), String> {
    run(worktree, &["rebase", "--abort"]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{init_repo, scratch_dir};

    #[test]
    fn rebase_clean_and_with_conflicts() {
        let root = scratch_dir("rebase");
        let g = |args: &[&str]| crate::testutil::git(&root, args);
        init_repo(&root);
        std::fs::write(root.join("a"), "1\n").unwrap();
        std::fs::write(root.join("b"), "x\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "base"]);
        g(&["checkout", "-q", "-b", "feat"]);
        std::fs::write(root.join("a"), "feat\n").unwrap();
        g(&["commit", "-qam", "feat change a"]);
        std::fs::write(root.join("c"), "c\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "feat add c"]);
        g(&["checkout", "-q", "main"]);
        std::fs::write(root.join("a"), "main\n").unwrap();
        g(&["commit", "-qam", "main change a"]);
        g(&["checkout", "-q", "feat"]);

        // Conflict on the first commit: state shows step 1/2 and the file.
        std::fs::write(root.join("b"), "dirty\n").unwrap(); // autostash keeps this safe
        assert_eq!(rebase_start(&root, "main", None, true, Default::default(), |_| {}).unwrap(), "stopped");
        let st = rebase_state(&root).unwrap();
        assert_eq!((st.branch.as_str(), st.onto.as_str(), st.step, st.total), ("feat", "main", 1, 2));
        assert_eq!(st.conflicts.len(), 1);
        assert!(!st.conflicts[0].resolved);
        assert!(rebase_continue(&root, Default::default(), |_| {}).is_err(), "markers still present");

        // Resolve in "the editor", then continue to the end.
        std::fs::write(root.join("a"), "merged\n").unwrap();
        assert!(rebase_state(&root).unwrap().conflicts[0].resolved);
        assert_eq!(rebase_continue(&root, Default::default(), |_| {}).unwrap(), "done");
        assert!(rebase_state(&root).is_none());
        assert_eq!(g(&["log", "--format=%s", "-3"]).trim(), "feat add c\nfeat change a\nmain change a");
        assert_eq!(std::fs::read_to_string(root.join("b")).unwrap(), "dirty\n", "autostash restored");

        // Abort returns everything to how it was.
        g(&["checkout", "-q", "-b", "feat2", "main~1"]); // the original base, so main conflicts
        std::fs::write(root.join("a"), "again\n").unwrap();
        g(&["commit", "-qam", "feat2 change a"]);
        let before = g(&["rev-parse", "HEAD"]);
        assert_eq!(rebase_start(&root, "main", None, false, Default::default(), |_| {}).unwrap(), "stopped");
        rebase_abort(&root).unwrap();
        assert!(rebase_state(&root).is_none());
        assert_eq!(g(&["rev-parse", "HEAD"]), before);

        let _ = std::fs::remove_dir_all(&root);
    }
}
