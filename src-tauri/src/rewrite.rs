//! History rewriting for the checked-out branch: rewording and squashing.
//!
//! Rather than running an interactive rebase (which needs a clean working
//! tree and touches files on disk), we rebuild the affected commits with
//! `git commit-tree`. Neither operation changes any commit's *content*, so
//! every rebuilt commit reuses its original tree, the final tree equals the
//! current HEAD's, and the working tree and index are left untouched.

use crate::git::{run, run_str, run_with};
use std::path::Path;

/// A commit as needed to recreate it.
struct Entry {
    sha: String,
    tree: String,
    author_name: String,
    author_email: String,
    author_date: String,
    message: String,
}

/// Read every commit of `chain` (oldest first, as from [`chain_to_head`],
/// ending at `head`) with one `git log`, rather than a `git show` each:
/// rewording a commit a few hundred deep would otherwise start hundreds of
/// git processes, which takes minutes on Windows.
fn read_entries(wt: &Path, head: &str, chain: &[String]) -> Result<Vec<Entry>, String> {
    let count = format!("--max-count={}", chain.len());
    let out = run_str(
        wt,
        &[
            "log",
            "--first-parent",
            "--date=raw",
            "--format=%H%x1f%T%x1f%an%x1f%ae%x1f%ad%x1f%B%x1e",
            &count,
            head,
            "--",
        ],
    )?;
    let mut entries: Vec<Entry> = out
        .split('\x1e')
        .map(|rec| rec.trim_start_matches('\n'))
        .filter(|rec| !rec.is_empty())
        .map(|rec| {
            let f: Vec<&str> = rec.splitn(6, '\x1f').collect();
            if f.len() < 6 {
                return Err("could not read the commits to rewrite".to_string());
            }
            Ok(Entry {
                sha: f[0].to_string(),
                tree: f[1].to_string(),
                author_name: f[2].to_string(),
                author_email: f[3].to_string(),
                author_date: f[4].to_string(),
                message: f[5].trim_end().to_string(),
            })
        })
        .collect::<Result<_, _>>()?;
    entries.reverse();
    // The same walk as chain_to_head, so this only fails if a message held the
    // record separator: refuse rather than rebuild the wrong commits.
    if entries.len() != chain.len() || entries.iter().zip(chain).any(|(e, c)| &e.sha != c) {
        return Err("could not read the commits to rewrite".into());
    }
    Ok(entries)
}

/// The first-parent chain from `oldest` up to HEAD (oldest first), checking
/// that it's linear and that HEAD is a branch we can safely move.
fn chain_to_head(wt: &Path, oldest: &str) -> Result<(String, Vec<String>, Option<String>), String> {
    run(wt, &["symbolic-ref", "-q", "HEAD"]).map_err(|_| "HEAD is detached; check out a branch first".to_string())?;
    let head = run_str(wt, &["rev-parse", "HEAD"])?.trim().to_string();

    // "sha parent..." lines, newest first.
    let out = run_str(wt, &["rev-list", "--first-parent", "--parents", "--max-count=5000", "HEAD"])?;
    let mut chain = Vec::new();
    let mut base_parent = None;
    let mut found = false;
    for line in out.lines() {
        let mut parts = line.split_whitespace();
        let sha = parts.next().unwrap_or_default().to_string();
        let parents: Vec<&str> = parts.collect();
        if parents.len() > 1 {
            return Err(format!(
                "{} is a merge commit; editing history across merges isn't supported",
                &sha[..8.min(sha.len())]
            ));
        }
        let is_oldest = sha.starts_with(oldest) || oldest.starts_with(&sha);
        chain.push(sha);
        if is_oldest {
            base_parent = parents.first().map(|p| p.to_string());
            found = true;
            break;
        }
    }
    if !found {
        return Err("that commit isn't on the current branch".into());
    }
    chain.reverse();
    Ok((head, chain, base_parent))
}

fn signs_commits(wt: &Path) -> bool {
    run_str(wt, &["config", "--bool", "commit.gpgsign"]).is_ok_and(|v| v.trim() == "true")
}

fn commit_tree(wt: &Path, e: &Entry, parent: Option<&str>, sign: bool) -> Result<String, String> {
    let mut args = vec!["commit-tree", e.tree.as_str()];
    if let Some(p) = parent {
        args.extend(["-p", p]);
    }
    // `git commit` signs when commit.gpgsign is set; commit-tree only does
    // when asked, so rewritten commits would otherwise lose signatures.
    if sign {
        args.push("-S");
    }
    let msg = format!("{}\n", e.message.trim_end());
    let out = run_with(
        wt,
        &args,
        &[
            ("GIT_AUTHOR_NAME", &e.author_name),
            ("GIT_AUTHOR_EMAIL", &e.author_email),
            ("GIT_AUTHOR_DATE", &e.author_date),
        ],
        Some(msg.as_bytes()),
    )?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Recreate `entries` on top of `parent`, then move HEAD's branch to the
/// result (failing if HEAD moved in the meantime). Returns the new SHA of
/// the entry at `mark`.
fn replay(
    wt: &Path,
    old_head: &str,
    parent: Option<String>,
    entries: &[Entry],
    mark: usize,
    reason: &str,
) -> Result<String, String> {
    let mut parent = parent;
    let mut marked = String::new();
    // Read once for the whole rewrite, not once per commit.
    let sign = signs_commits(wt);
    for (i, e) in entries.iter().enumerate() {
        let new = commit_tree(wt, e, parent.as_deref(), sign)?;
        if i == mark {
            marked = new.clone();
        }
        parent = Some(new);
    }
    let new_head = parent.ok_or("nothing to rewrite")?;
    // Updating through HEAD records the change in both reflogs, so it can be
    // undone with `git reset --soft HEAD@{1}` / the branch reflog.
    run(wt, &["update-ref", "-m", reason, "HEAD", &new_head, old_head])?;
    Ok(marked)
}

/// Change the message of `sha` (on the current branch). Returns its new SHA.
pub fn reword(wt: &Path, sha: &str, message: &str) -> Result<String, String> {
    if message.trim().is_empty() {
        return Err("the commit message can't be empty".into());
    }
    let (head, chain, base_parent) = chain_to_head(wt, sha)?;
    let mut entries = read_entries(wt, &head, &chain)?;
    entries[0].message = message.to_string();
    let short = &entries[0].sha[..8];
    replay(wt, &head, base_parent, &entries, 0, &format!("gyttrium: reword {short}"))
}

/// Squash the consecutive commits `oldest..=newest` into one commit with
/// `message`, keeping the oldest's author. Returns the new commit's SHA.
pub fn squash(wt: &Path, oldest: &str, newest: &str, message: &str) -> Result<String, String> {
    if message.trim().is_empty() {
        return Err("the commit message can't be empty".into());
    }
    let (head, chain, base_parent) = chain_to_head(wt, oldest)?;
    let end = chain
        .iter()
        .position(|c| c.starts_with(newest) || newest.starts_with(c.as_str()))
        .ok_or("the selected commits must be consecutive on the current branch")?;
    if end == 0 {
        return Err("select at least two commits to combine".into());
    }
    let mut all = read_entries(wt, &head, &chain)?.into_iter();
    let first = all.next().ok_or("nothing to rewrite")?;
    // The squashed commit takes the oldest's author and the newest's tree.
    let last = all.nth(end - 1).ok_or("nothing to rewrite")?;
    let mut entries = vec![Entry { tree: last.tree, message: message.to_string(), ..first }];
    entries.extend(all);
    let reason = format!("gyttrium: squash {} commits", end + 1);
    replay(wt, &head, base_parent, &entries, 0, &reason)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetInfo {
    /// Commits on HEAD after `sha` that the reset would take off the branch.
    pub commits: usize,
    /// Remote branches that already have some of those commits.
    pub pushed_to: Vec<String>,
}

pub fn reset_info(wt: &Path, sha: &str) -> Result<ResetInfo, String> {
    let range = format!("{sha}..HEAD");
    let out = run_str(wt, &["rev-list", "--reverse", &range, "--"])?;
    let list: Vec<&str> = out.lines().filter(|l| !l.is_empty()).collect();
    let pushed_to = list.first().map(|oldest| remotes_containing(wt, oldest)).unwrap_or_default();
    Ok(ResetInfo { commits: list.len(), pushed_to })
}

/// `git reset --soft|--mixed|--hard <sha>` on the current HEAD. When a soft
/// or mixed reset takes off just the last commit ("undo"), returns that
/// commit's message, so it can go back in the message box for the redo.
pub fn reset(wt: &Path, sha: &str, mode: &str) -> Result<Option<String>, String> {
    let flag = match mode {
        "soft" => "--soft",
        "mixed" => "--mixed",
        "hard" => "--hard",
        _ => return Err(format!("unknown reset mode: {mode}")),
    };
    if sha.starts_with('-') {
        return Err("invalid revision".into());
    }
    let undone = if mode == "hard" { None } else { undone_message(wt, sha) };
    run(wt, &["reset", "-q", flag, sha, "--"])?;
    Ok(undone)
}

/// HEAD's message, if `sha` is HEAD's (first) parent.
fn undone_message(wt: &Path, sha: &str) -> Option<String> {
    let parent = run_str(wt, &["rev-parse", "--verify", "-q", "HEAD^"]).ok()?;
    let target = run_str(wt, &["rev-parse", "--verify", "-q", &format!("{sha}^{{commit}}")]).ok()?;
    if parent.trim() != target.trim() {
        return None;
    }
    let message = run_str(wt, &["log", "-1", "--format=%B", "HEAD", "--"]).ok()?;
    let message = message.trim_end();
    (!message.is_empty()).then(|| message.to_string())
}

/// Remote branches that already contain `sha` (rewriting it will need a force push).
pub fn remotes_containing(wt: &Path, sha: &str) -> Vec<String> {
    run_str(wt, &["branch", "-r", "--contains", sha, "--format=%(refname:short)"])
        .map(|s| s.lines().filter(|l| !l.ends_with("/HEAD")).map(String::from).collect())
        .unwrap_or_default()
}

/// The commits on HEAD's first-parent line that no remote branch has, newest first: on a branch with no base of
/// its own (main), these are the ones safe to rewrite. Capped, since a repo with no remote has nothing pushed.
/// None when the repo has remotes but no remote branches (added and never fetched): what's on them is unknown.
pub fn unpushed(wt: &Path) -> Result<Vec<String>, String> {
    let has_remotes = !run_str(wt, &["remote"])?.trim().is_empty();
    if has_remotes && run_str(wt, &["for-each-ref", "--count=1", "--format=x", "refs/remotes"])?.trim().is_empty() {
        return Ok(Vec::new());
    }
    let out = run_str(wt, &["rev-list", "--first-parent", "--max-count=1000", "HEAD", "--not", "--remotes"])?;
    Ok(out.lines().map(String::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::log;
    use crate::testutil::{git, init_repo, scratch_dir};

    #[test]
    fn reword_and_squash_keep_tree_and_worktree() {
        let root = scratch_dir("rewrite");
        init_repo(&root);
        let g = |args: &[&str]| git(&root, args);
        for (i, name) in ["a", "b", "c", "d"].iter().enumerate() {
            std::fs::write(root.join(name), format!("{i}\n")).unwrap();
            g(&["add", "-A"]);
            g(&["commit", "-qm", &format!("commit {name}")]);
        }
        // Uncommitted work must survive.
        std::fs::write(root.join("a"), "dirty\n").unwrap();
        let tree_before = g(&["rev-parse", "HEAD^{tree}"]);

        let c = log(&root, "HEAD", 0, 10).unwrap();
        let new_b = reword(&root, &c[2].sha, "commit B (edited)\n\nbody").unwrap();
        let after = log(&root, "HEAD", 0, 10).unwrap();
        assert_eq!(after[2].sha, new_b);
        assert_eq!(after[2].subject, "commit B (edited)");
        assert_eq!(after[3].sha, c[3].sha, "commits before the edit are untouched");
        // Commits after it are rebuilt with their own message, author and date.
        for i in 0..2 {
            assert_eq!(after[i].subject, c[i].subject);
            assert_eq!((&after[i].author, &after[i].email, after[i].time), (&c[i].author, &c[i].email, c[i].time));
        }
        assert_eq!(g(&["rev-parse", "HEAD^{tree}"]), tree_before);

        // Squash b..c (indices 2 and 1) into one.
        let squashed = squash(&root, &after[2].sha, &after[1].sha, "b and c").unwrap();
        let after2 = log(&root, "HEAD", 0, 10).unwrap();
        assert_eq!(after2.len(), 3);
        assert_eq!(after2[1].sha, squashed);
        assert_eq!(after2[1].subject, "b and c");
        assert_eq!(after2[0].subject, "commit d");
        assert_eq!(g(&["rev-parse", "HEAD^{tree}"]), tree_before);
        assert_eq!(std::fs::read_to_string(root.join("a")).unwrap(), "dirty\n");

        // Rewording the root commit works too.
        reword(&root, &after2[2].sha, "root").unwrap();
        assert_eq!(log(&root, "HEAD", 0, 10).unwrap()[2].subject, "root");

        // Mixed reset keeps the files, removes the commits, leaves changes unstaged.
        let before = log(&root, "HEAD", 0, 10).unwrap();
        let info = reset_info(&root, &before[2].sha).unwrap();
        assert_eq!(info.commits, 2);
        assert_eq!(reset(&root, &before[2].sha, "mixed").unwrap(), None); // two commits: no single message
        assert_eq!(log(&root, "HEAD", 0, 10).unwrap()[0].sha, before[2].sha);
        assert_eq!(std::fs::read_to_string(root.join("d")).unwrap(), "3\n");
        assert!(g(&["status", "--porcelain"]).contains("?? d"));
        assert!(reset(&root, "HEAD", "bogus").is_err());

        // Undoing just the last commit gives back its message, unless hard.
        std::fs::write(root.join("e"), "4\n").unwrap();
        g(&["add", "e"]);
        g(&["commit", "-q", "-m", "add e\n\nwith a body"]);
        assert_eq!(reset(&root, "HEAD~1", "soft").unwrap().as_deref(), Some("add e\n\nwith a body"));
        g(&["commit", "-q", "-m", "add e"]);
        assert_eq!(reset(&root, "HEAD~1", "hard").unwrap(), None);

        let _ = std::fs::remove_dir_all(&root);
    }

    /// On main, the commits origin doesn't have are listed as unpushed, and rewording one leaves the pushed ones.
    #[test]
    fn unpushed_commits_on_main() {
        let root = scratch_dir("unpushed");
        let origin = root.join("origin.git");
        git(&root, &["init", "-q", "--bare", origin.to_str().unwrap()]);
        let repo = root.join("repo");
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);
        for m in ["one", "two"] {
            g(&["commit", "-q", "--allow-empty", "-m", m]);
        }
        assert_eq!(unpushed(&repo).unwrap().len(), 2, "no remote: nothing is pushed");
        // A remote with no remote branches (never fetched) may have anything: nothing is offered.
        g(&["remote", "add", "origin", origin.to_str().unwrap()]);
        assert!(unpushed(&repo).unwrap().is_empty());
        g(&["push", "-q", "-u", "origin", "main"]);
        for m in ["three", "four"] {
            g(&["commit", "-q", "--allow-empty", "-m", m]);
        }

        let c = log(&repo, "HEAD", 0, 10).unwrap();
        assert_eq!(unpushed(&repo).unwrap(), vec![c[0].sha.clone(), c[1].sha.clone()]);

        reword(&repo, &c[1].sha, "three (edited)").unwrap();
        let after = log(&repo, "HEAD", 0, 10).unwrap();
        assert_eq!(after[1].subject, "three (edited)");
        assert_eq!((&after[2].sha, &after[3].sha), (&c[2].sha, &c[3].sha), "pushed commits are untouched");
        assert_eq!(unpushed(&repo).unwrap().len(), 2);

        // Once pushed, nothing is.
        g(&["push", "-q", "origin", "main"]);
        assert!(unpushed(&repo).unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }
}
