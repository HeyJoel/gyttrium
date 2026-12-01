//! Repository and worktree management: scanning folders for repos,
//! cloning, and adding / removing worktrees.

use crate::git::{list_worktrees, resolve_repo_root, run, run_str};
use serde::Serialize;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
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
                found.insert(crate::git::canonical(&dir));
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

/// The clone URL in `text` (e.g. the clipboard), if it holds one and nothing
/// else: `https://…` / `http://…` on a known host or ending in `.git`,
/// `ssh://…`, `git://…`, or scp-style `user@host:path`.
pub fn git_url_in(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.len() > 500 || t.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    let ok = if let Some(rest) = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")) {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = host.rsplit('@').next().unwrap_or(host);
        const HOSTS: [&str; 6] =
            ["github.com", "gitlab.com", "bitbucket.org", "codeberg.org", "dev.azure.com", "visualstudio.com"];
        let known = HOSTS.iter().any(|h| host == *h || host.ends_with(&format!(".{h}")));
        let looks_like_repo = path.trim_end_matches('/').ends_with(".git") || path.contains("/_git/");
        // A repo path has at least owner/name; a bare host or a profile page isn't one.
        !path.is_empty() && (looks_like_repo || (known && path.trim_end_matches('/').contains('/')))
    } else if lower.starts_with("ssh://") || lower.starts_with("git://") {
        lower.len() > "ssh://".len()
    } else {
        // scp-style: user@host:path. (The @ rules out a Windows drive like C:\….)
        match t.split_once(':') {
            Some((user_host, path)) => {
                user_host.contains('@')
                    && !path.is_empty()
                    && user_host.chars().all(|c| c.is_ascii_alphanumeric() || "@.-_".contains(c))
            }
            None => false,
        }
    };
    ok.then(|| t.to_string())
}

/// `git clone --progress <url> <dest>`, calling `progress` with each status
/// line. If the clone fails or is cancelled, a destination folder that
/// didn't exist beforehand is removed again.
pub fn clone(url: &str, dest: &Path, slot: CloneSlot, mut progress: impl FnMut(&str)) -> Result<PathBuf, String> {
    if url.trim().is_empty() || url.starts_with('-') {
        return Err("enter a repository URL".into());
    }
    if dest.exists() && std::fs::read_dir(dest).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(format!("{} already exists and isn't empty", dest.display()));
    }
    let existed = dest.exists();
    let parent = dest.parent().ok_or("invalid destination")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;

    let mut cmd = crate::git::command();
    cmd.args(["clone", "--progress", "--", url.trim()])
        .arg(dest)
        .current_dir(parent)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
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
    if let Some(b) = new_branch {
        check_case_clash(repo, "branch", b, None)?;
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
    Ok(crate::git::canonical(Path::new(path)).to_string_lossy().into_owned())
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
    let wt = list_worktrees(repo)?.into_iter().find(|w| w.path == path).ok_or("worktree not found")?;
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
            run(repo, &["branch", f, "--", &b])
                .map_err(|e| format!("worktree removed, but the branch wasn't deleted: {e}"))?;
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

// ---------------------------------------------------------------------------
// Rebase (non-interactive), with conflicts resolved outside the app
// ---------------------------------------------------------------------------

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub path: String,
    /// The file no longer contains conflict markers (ready to continue).
    pub resolved: bool,
}

#[derive(serde::Serialize)]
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
    let conflicts = run_str(worktree, &["diff", "--name-only", "--diff-filter=U"])
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty())
        .map(|p| Conflict { path: p.to_string(), resolved: !has_conflict_markers(&worktree.join(p)) })
        .collect();
    Some(RebaseState { branch, onto, step, total, conflicts })
}

/// Start `git rebase [--autostash] <onto>`, streaming its output. Returns
/// "done" when it completes, or "stopped" when it stops on conflicts.
pub fn rebase_start(
    worktree: &Path,
    onto: &str,
    autostash: bool,
    slot: CloneSlot,
    on_line: impl Fn(&str) + Send + Sync + 'static,
) -> Result<String, String> {
    if onto.starts_with('-') || onto.is_empty() {
        return Err("choose a branch to rebase onto".into());
    }
    let mut args = vec!["rebase"];
    if autostash {
        args.push("--autostash");
    }
    args.push(onto);
    match run_streaming(worktree, &args, slot, on_line) {
        Ok(_) => Ok("done".into()),
        Err(_) if rebase_state(worktree).is_some() => Ok("stopped".into()),
        Err(e) => Err(e),
    }
}

/// Stage files whose conflicts have been resolved, then continue.
pub fn rebase_continue(
    worktree: &Path,
    slot: CloneSlot,
    on_line: impl Fn(&str) + Send + Sync + 'static,
) -> Result<String, String> {
    let state = rebase_state(worktree).ok_or("no rebase in progress")?;
    if let Some(c) = state.conflicts.iter().find(|c| !c.resolved) {
        return Err(format!("{} still has conflict markers", c.path));
    }
    for chunk in state.conflicts.chunks(200) {
        let mut args = vec!["add", "--"];
        args.extend(chunk.iter().map(|c| c.path.as_str()));
        run(worktree, &args)?;
    }
    match run_streaming(worktree, &["rebase", "--continue"], slot, on_line) {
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
mod rebase_tests {
    use super::*;

    #[test]
    fn rebase_clean_and_with_conflicts() {
        let root =
            dunce::canonicalize(std::env::temp_dir()).unwrap().join(format!("gyttrium-rebase-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let g = |args: &[&str]| run_str(&root, args).unwrap();
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.email", "t@t"]);
        g(&["config", "user.name", "T"]);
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
        assert_eq!(rebase_start(&root, "main", true, Default::default(), |_| {}).unwrap(), "stopped");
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
        assert_eq!(rebase_start(&root, "main", false, Default::default(), |_| {}).unwrap(), "stopped");
        rebase_abort(&root).unwrap();
        assert!(rebase_state(&root).is_none());
        assert_eq!(g(&["rev-parse", "HEAD"]), before);

        let _ = std::fs::remove_dir_all(&root);
    }
}

// ---------------------------------------------------------------------------
// Tags
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub name: String,
    /// The commit it points at (annotated tags are peeled).
    pub sha: String,
    /// Tagger date for annotated tags, otherwise the commit date.
    pub time: i64,
    pub annotated: bool,
    /// The tag message's first line (annotated), or the commit's subject.
    pub subject: String,
}

/// All tags, newest first.
pub fn list_tags(repo: &Path) -> Result<Vec<Tag>, String> {
    let out = run_str(
        repo,
        &[
            "for-each-ref",
            "--sort=-creatordate",
            "--format=%(refname:short)%00%(objecttype)%00%(objectname)%00%(*objectname)%00%(creatordate:unix)%00%(contents:subject)%00%(*contents:subject)",
            "refs/tags",
        ],
    )?;
    Ok(out
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\0').collect();
            if f.len() < 7 {
                return None;
            }
            let annotated = f[1] == "tag";
            Some(Tag {
                name: f[0].to_string(),
                sha: if annotated { f[3] } else { f[2] }.to_string(),
                time: f[4].parse().unwrap_or(0),
                annotated,
                subject: if annotated && !f[5].is_empty() {
                    f[5]
                } else if annotated {
                    f[6]
                } else {
                    f[5]
                }
                .to_string(),
            })
        })
        .collect())
}

fn check_tag_name(repo: &Path, name: &str) -> Result<(), String> {
    if name.is_empty() || name.starts_with('-') {
        return Err("enter a tag name".into());
    }
    run(repo, &["check-ref-format", &format!("refs/tags/{name}")])
        .map(|_| ())
        .map_err(|_| format!("\"{name}\" isn't a valid tag name"))
}

/// Refuse a new tag or branch name that differs only in capitals from an
/// existing one (`V1.0` beside `v1.0`). Git keeps each ref as a file, and
/// Windows and macOS file systems ignore case, so once both names reach a
/// remote, fetching on those systems fails. Branches are compared with
/// remote branches too (`Feature` against `origin/feature`). `except` is a
/// full ref name to leave out, e.g. the branch being renamed.
fn check_case_clash(repo: &Path, kind: &str, name: &str, except: Option<&str>) -> Result<(), String> {
    let patterns: &[&str] = if kind == "tag" { &["refs/tags"] } else { &["refs/heads", "refs/remotes"] };
    let mut args = vec!["for-each-ref", "--format=%(refname)"];
    args.extend(patterns);
    let refs = run_str(repo, &args)?;
    let lower = name.to_lowercase();
    let clash = refs.lines().filter(|r| Some(*r) != except).find_map(|r| {
        let short = if let Some(t) = r.strip_prefix("refs/tags/") {
            t
        } else if let Some(b) = r.strip_prefix("refs/heads/") {
            b
        } else {
            r.strip_prefix("refs/remotes/")?.split_once('/')?.1
        };
        (short != name && short != "HEAD" && short.to_lowercase() == lower).then(|| short.to_string())
    });
    match clash {
        Some(other) => Err(format!(
            "“{name}” differs from the existing {kind} “{other}” only in capitals. Windows and macOS can't store both, so fetching would fail there; pick another name."
        )),
        None => Ok(()),
    }
}

/// Tag `sha`: annotated when there's a message, lightweight otherwise.
pub fn create_tag(repo: &Path, name: &str, sha: &str, message: &str) -> Result<(), String> {
    check_tag_name(repo, name)?;
    check_case_clash(repo, "tag", name, None)?;
    if sha.starts_with('-') {
        return Err("invalid commit".into());
    }
    if run(repo, &["rev-parse", "--verify", "--quiet", &format!("refs/tags/{name}")]).is_ok() {
        return Err(format!("a tag called {name} already exists"));
    }
    if message.trim().is_empty() {
        run(repo, &["tag", name, sha])?;
    } else {
        crate::git::run_with(repo, &["tag", "-a", name, sha, "-F", "-"], &[], Some(message.as_bytes()))?;
    }
    Ok(())
}

/// The remote tags are pushed to: origin if there is one, else the first.
pub fn tag_remote(repo: &Path) -> Result<String, String> {
    let remotes = run_str(repo, &["remote"])?;
    let list: Vec<&str> = remotes.lines().filter(|l| !l.is_empty()).collect();
    list.iter()
        .find(|r| **r == "origin")
        .or(list.first())
        .map(|r| r.to_string())
        .ok_or_else(|| "this repository has no remote".into())
}

pub fn push_tag(repo: &Path, name: &str) -> Result<String, String> {
    check_tag_name(repo, name)?;
    let remote = tag_remote(repo)?;
    run(repo, &["push", &remote, &format!("refs/tags/{name}")])?;
    Ok(remote)
}

/// Delete a tag locally, and from the remote too when asked.
pub fn delete_tag(repo: &Path, name: &str, remote_too: bool) -> Result<(), String> {
    check_tag_name(repo, name)?;
    if remote_too {
        let remote = tag_remote(repo)?;
        run(repo, &["push", &remote, "--delete", &format!("refs/tags/{name}")])?;
    }
    run(repo, &["tag", "-d", name]).map(|_| ())
}

#[cfg(test)]
mod tag_tests {
    use super::*;

    #[test]
    fn create_list_push_delete() {
        let base =
            dunce::canonicalize(std::env::temp_dir()).unwrap().join(format!("gyttrium-tags-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (origin, root) = (base.join("origin.git"), base.join("work"));
        std::fs::create_dir_all(&root).unwrap();
        run_str(&base, &["init", "-q", "--bare", origin.to_str().unwrap()]).unwrap();
        let g = |args: &[&str]| run_str(&root, args).unwrap();
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.email", "t@t"]);
        g(&["config", "user.name", "T"]);
        g(&["remote", "add", "origin", origin.to_str().unwrap()]);
        std::fs::write(root.join("a"), "1").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "first"]);
        let head = g(&["rev-parse", "HEAD"]).trim().to_string();

        create_tag(&root, "v1", &head, "").unwrap();
        create_tag(&root, "v2", &head, "Release two\n\nNotes").unwrap();
        assert!(create_tag(&root, "v1", &head, "").is_err(), "duplicate");
        assert!(create_tag(&root, "bad..name", &head, "").is_err(), "invalid");
        let tags = list_tags(&root).unwrap();
        let v1 = tags.iter().find(|t| t.name == "v1").unwrap();
        let v2 = tags.iter().find(|t| t.name == "v2").unwrap();
        assert_eq!((v1.sha.as_str(), v1.annotated, v1.subject.as_str()), (head.as_str(), false, "first"));
        assert_eq!((v2.sha.as_str(), v2.annotated, v2.subject.as_str()), (head.as_str(), true, "Release two"));

        assert_eq!(push_tag(&root, "v2").unwrap(), "origin");
        assert!(run_str(&origin, &["rev-parse", "refs/tags/v2"]).is_ok());
        delete_tag(&root, "v2", true).unwrap();
        assert!(run_str(&origin, &["rev-parse", "--verify", "--quiet", "refs/tags/v2"]).is_err());
        delete_tag(&root, "v1", false).unwrap();
        assert!(list_tags(&root).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }
}

// ---------------------------------------------------------------------------
// Branch rename / switch
// ---------------------------------------------------------------------------

/// Check a new branch name with git's own rules.
fn valid_branch_name(repo: &Path, name: &str) -> Result<(), String> {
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
    check_case_clash(repo, "branch", new, Some(&format!("refs/heads/{old}")))?;
    if run(repo, &["show-ref", "--verify", "-q", &format!("refs/heads/{new}")]).is_ok() {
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
        check_case_clash(worktree, "branch", name, None)?;
        return run(worktree, &["switch", "-c", name]).map(|_| ());
    }
    let b = branch.ok_or("choose a branch")?;
    if b.starts_with('-') {
        return Err("invalid branch".into());
    }
    let local = run(worktree, &["show-ref", "--verify", "-q", &format!("refs/heads/{b}")]).is_ok();
    if local {
        return run(worktree, &["switch", b]).map(|_| ());
    }
    let remote = run(worktree, &["show-ref", "--verify", "-q", &format!("refs/remotes/{b}")]).is_ok();
    if remote {
        let short = b.split_once('/').map(|(_, r)| r).unwrap_or(b);
        if run(worktree, &["show-ref", "--verify", "-q", &format!("refs/heads/{short}")]).is_ok() {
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
    check_case_clash(worktree, "branch", name, None)?;
    if run(worktree, &["show-ref", "--verify", "-q", &format!("refs/heads/{name}")]).is_ok() {
        return Err(format!("a branch named “{name}” already exists"));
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
    if name.starts_with('-') || run(repo, &["show-ref", "--verify", "-q", &format!("refs/heads/{name}")]).is_err() {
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
mod branch_tests {
    use super::*;

    /// New tags and branches can't differ from existing ones only in
    /// capitals, which would break fetching on Windows and macOS.
    #[test]
    fn refuses_names_differing_only_in_case() {
        let root =
            dunce::canonicalize(std::env::temp_dir()).unwrap().join(format!("gyttrium-case-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let repo = root.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let g = |args: &[&str]| run_str(&repo, args).unwrap();
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.email", "t@t"]);
        g(&["config", "user.name", "T"]);
        g(&["commit", "-q", "--allow-empty", "-m", "one"]);
        let head = g(&["rev-parse", "HEAD"]).trim().to_string();
        g(&["branch", "feature"]);
        g(&["tag", "v1.0"]);
        g(&["update-ref", "refs/remotes/origin/shared", &head]);

        let err = create_tag(&repo, "V1.0", &head, "").unwrap_err();
        assert!(err.contains("only in capitals") && err.contains("v1.0"), "{err}");
        create_tag(&repo, "v1.1", &head, "").unwrap();
        assert!(switch_branch(&repo, None, Some("Feature")).unwrap_err().contains("only in capitals"));
        let wt = root.join("wt").to_string_lossy().into_owned();
        // A remote branch counts too: pushing would put both on the remote.
        let err = add_worktree(&repo, &wt, Some("Shared"), None).unwrap_err();
        assert!(err.contains("only in capitals") && err.contains("“shared”"), "{err}");
        // Renaming a branch is only checked against the others.
        assert!(check_case_clash(&repo, "branch", "Feature", Some("refs/heads/feature")).is_ok());
        g(&["branch", "shared", "origin/shared"]);
        assert!(check_case_clash(&repo, "branch", "Shared", Some("refs/heads/shared")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_clone_urls() {
        for url in [
            "https://github.com/owner/repo",
            "https://github.com/owner/repo.git",
            "https://gitlab.com/group/sub/repo/",
            "https://dev.azure.com/org/project/_git/repo",
            "https://git.example.com/team/repo.git",
            "git@github.com:owner/repo.git",
            "git@host:/srv/repo.git",
            "ssh://git@host:2222/repo.git",
            "  https://github.com/owner/repo\n",
        ] {
            assert_eq!(git_url_in(url).as_deref(), Some(url.trim()), "{url}");
        }
        for text in [
            "",
            "https://github.com",
            "https://github.com/owner",
            "https://example.com/page",
            "see https://github.com/owner/repo",
            "C:\\dev\\repo",
            "hello world",
            "user@example.com",
        ] {
            assert_eq!(git_url_in(text), None, "{text}");
        }
    }

    #[test]
    fn create_branch_at_a_start_point() {
        let root =
            dunce::canonicalize(std::env::temp_dir()).unwrap().join(format!("gyttrium-newbr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let g = |args: &[&str]| run_str(&root, args).unwrap().trim().to_string();
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.email", "t@t"]);
        g(&["config", "user.name", "T"]);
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
        let root =
            dunce::canonicalize(std::env::temp_dir()).unwrap().join(format!("gyttrium-br-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let g = |args: &[&str]| run_str(&root, args).unwrap();
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.email", "t@t"]);
        g(&["config", "user.name", "T"]);
        std::fs::write(root.join("f"), "1\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "one"]);
        g(&["branch", "old"]);

        assert!(rename_branch(&root, "old", "bad name", false).is_err());
        assert!(rename_branch(&root, "old", "main", false).is_err(), "existing name");
        rename_branch(&root, "old", "feature/new", false).unwrap();
        assert!(run(&root, &["show-ref", "--verify", "-q", "refs/heads/feature/new"]).is_ok());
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_add_remove() {
        let root =
            dunce::canonicalize(std::env::temp_dir()).unwrap().join(format!("gyttrium-manage-{}", std::process::id()));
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

// ---------------------------------------------------------------------------
// Fetch / pull
// ---------------------------------------------------------------------------

/// A short, human summary of git's (stderr) output for a network command.
fn summarize(out: &str, fallback: &str) -> String {
    let lines: Vec<&str> = out.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.is_empty() { fallback.to_string() } else { crate::git::explain_error(lines.join("\n")) }
}

/// Run a network-touching git command, capturing stderr (where git reports).
fn run_net(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = crate::git::command();
    cmd.args(args).current_dir(dir).stdin(Stdio::null());
    let out = cmd.output().map_err(|e| format!("failed to run git: {e}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if out.status.success() { Ok(text) } else { Err(summarize(&text, "git failed")) }
}

/// Turn `git fetch` output into "Up to date" / "3 branches updated, 1 removed".
fn fetch_summary(out: &str) -> String {
    let updated = out.lines().filter(|l| l.contains(" -> ") && !l.contains("[deleted]")).count();
    let deleted = out.lines().filter(|l| l.contains("[deleted]")).count();
    match (updated, deleted) {
        (0, 0) => "up to date".into(),
        (u, 0) => format!("{u} branch{} updated", if u == 1 { "" } else { "es" }),
        (0, d) => format!("{d} deleted branch{} removed", if d == 1 { "" } else { "es" }),
        (u, d) => format!("{u} updated, {d} removed"),
    }
}

/// `git fetch --all --prune`.
pub fn fetch_all(repo: &Path) -> Result<String, String> {
    run_net(repo, &["fetch", "--all", "--prune"]).map(|o| fetch_summary(&o))
}

/// Turn `git pull` / ref-update output into "up to date" / "fast-forwarded a → b".
fn pull_summary(out: &str) -> String {
    if out.contains("Already up to date") || out.contains("up to date") && !out.contains("..") {
        return "already up to date".into();
    }
    out.lines()
        .find_map(|l| {
            let l = l.trim();
            let range =
                l.strip_prefix("Updating ").or_else(|| l.split_whitespace().next().filter(|w| w.contains("..")))?;
            let (a, b) = range.split_once("..")?;
            Some(format!(
                "fast-forwarded {} → {}",
                &a[..a.len().min(7)],
                &b.trim_matches('.')[..b.trim_matches('.').len().min(7)]
            ))
        })
        .unwrap_or_else(|| "updated".into())
}

/// Fast-forward-only pull in a worktree.
pub fn pull_worktree(worktree: &Path) -> Result<String, String> {
    run_net(worktree, &["pull", "--ff-only"]).map_err(|e| {
        if e.contains("Not possible to fast-forward") || e.contains("diverging") {
            "This branch and its upstream have diverged, so it can't be fast-forwarded. Merge or rebase it in a terminal.".into()
        } else {
            e
        }
    }).map(|o| pull_summary(&o))
}

/// Fast-forward a local branch that isn't checked out to its upstream:
/// `git fetch <remote> <merge>:refs/heads/<branch>` (refuses non-fast-forward).
pub fn update_branch(repo: &Path, branch: &str) -> Result<String, String> {
    if branch.starts_with('-') {
        return Err("invalid branch".into());
    }
    let remote = run_str(repo, &["config", &format!("branch.{branch}.remote")])
        .map(|s| s.trim().to_string())
        .map_err(|_| format!("{branch} has no upstream branch to pull from"))?;
    let merge = run_str(repo, &["config", &format!("branch.{branch}.merge")])
        .map(|s| s.trim().to_string())
        .map_err(|_| format!("{branch} has no upstream branch to pull from"))?;
    let spec = format!("{merge}:refs/heads/{branch}");
    run_net(repo, &["fetch", &remote, &spec]).map(|o| pull_summary(&o)).map_err(|e| {
        if e.contains("non-fast-forward") || e.contains("rejected") {
            format!("{branch} has diverged from its upstream, so it can't be fast-forwarded")
        } else {
            e
        }
    })
}

/// Fetch a single remote branch, e.g. `origin/feature/x`.
pub fn fetch_remote_branch(repo: &Path, remote_branch: &str) -> Result<String, String> {
    let (remote, branch) = remote_branch.split_once('/').ok_or("not a remote branch")?;
    if remote.starts_with('-') || branch.starts_with('-') {
        return Err("invalid branch".into());
    }
    run_net(repo, &["fetch", remote, &format!("refs/heads/{branch}:refs/remotes/{remote}/{branch}")])
        .map(|o| fetch_summary(&o))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushInfo {
    pub remote: String,
    pub remote_branch: String,
    /// False if the branch has no upstream yet (push will set it).
    pub has_upstream: bool,
    /// Commits to push, and commits on the remote branch we don't have.
    pub ahead: usize,
    pub behind: usize,
    /// Tags on the commits being pushed (commits no branch on the remote
    /// has yet), which the push can include.
    pub tags: Vec<String>,
}

fn count_range(repo: &Path, range: &str) -> usize {
    run_str(repo, &["rev-list", "--count", range, "--"]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

/// Where `branch` would be pushed to, and how it compares with what's there.
pub fn push_info(repo: &Path, branch: &str) -> Result<PushInfo, String> {
    if branch.starts_with('-') {
        return Err("invalid branch".into());
    }
    let cfg = |k: &str| run_str(repo, &["config", &format!("branch.{branch}.{k}")]).ok().map(|s| s.trim().to_string());
    let (remote, merge) = (cfg("remote"), cfg("merge"));
    let has_upstream = remote.is_some() && merge.is_some();
    let remote = remote.unwrap_or_else(|| {
        // No upstream yet: origin if it exists, else the first remote.
        let remotes = run_str(repo, &["remote"]).unwrap_or_default();
        if remotes.lines().any(|r| r == "origin") {
            "origin".into()
        } else {
            remotes.lines().next().unwrap_or("origin").to_string()
        }
    });
    let remote_branch = merge.as_deref().and_then(|m| m.strip_prefix("refs/heads/")).unwrap_or(branch).to_string();
    let tracking = format!("refs/remotes/{remote}/{remote_branch}");
    let exists = run(repo, &["rev-parse", "--verify", "-q", &tracking]).is_ok();
    let (ahead, behind) = if exists {
        (count_range(repo, &format!("{tracking}..{branch}")), count_range(repo, &format!("{branch}..{tracking}")))
    } else {
        (count_range(repo, branch), 0)
    };
    let tags = tags_on_unpushed(repo, branch, &remote);
    Ok(PushInfo { remote, remote_branch, has_upstream, ahead, behind, tags })
}

/// Tags pointing at commits on `branch` that no branch on `remote` has yet.
fn tags_on_unpushed(repo: &Path, branch: &str, remote: &str) -> Vec<String> {
    let Ok(list) = run_str(repo, &["rev-list", branch, "--not", &format!("--remotes={remote}"), "--"]) else {
        return Vec::new();
    };
    let unpushed: std::collections::HashSet<&str> = list.lines().collect();
    if unpushed.is_empty() {
        return Vec::new();
    }
    // %(*objectname) is the commit an annotated tag points at (empty for
    // lightweight tags, whose objectname is already the commit).
    let refs = run_str(repo, &["for-each-ref", "refs/tags", "--format=%(objectname) %(*objectname) %(refname:short)"])
        .unwrap_or_default();
    refs.lines()
        .filter_map(|l| {
            let mut it = l.splitn(3, ' ');
            let (obj, peeled, name) = (it.next()?, it.next()?, it.next()?);
            let commit = if peeled.is_empty() { obj } else { peeled };
            unpushed.contains(commit).then(|| name.to_string())
        })
        .collect()
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagPushInfo {
    pub remote: String,
    /// Some branch on the remote already has the tagged commit.
    pub on_remote: bool,
    /// The branch checked out in this worktree, if it has the tagged commit
    /// (so pushing it first puts the commit on the remote).
    pub branch: Option<String>,
}

/// Before pushing tag `name`: is its commit on the remote yet?
pub fn tag_push_info(worktree: &Path, name: &str) -> Result<TagPushInfo, String> {
    check_tag_name(worktree, name)?;
    let remote = tag_remote(worktree)?;
    let commit =
        run_str(worktree, &["rev-parse", "--verify", &format!("refs/tags/{name}^{{commit}}")])?.trim().to_string();
    let on_remote =
        !run_str(worktree, &["for-each-ref", "--count=1", "--contains", &commit, &format!("refs/remotes/{remote}/")])?
            .trim()
            .is_empty();
    let branch = run_str(worktree, &["symbolic-ref", "--short", "-q", "HEAD"])
        .ok()
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty() && run(worktree, &["merge-base", "--is-ancestor", &commit, "HEAD"]).is_ok());
    Ok(TagPushInfo { remote, on_remote, branch })
}

/// Run a long git command, calling `on_line` with every line it prints on
/// stdout or stderr as it arrives (hook output included). `slot` holds the
/// child so it can be cancelled. Returns all output, or an error summary.
fn run_streaming(
    dir: &Path,
    args: &[&str],
    slot: CloneSlot,
    on_line: impl Fn(&str) + Send + Sync + 'static,
) -> Result<String, String> {
    use std::sync::mpsc;
    let mut cmd = crate::git::command();
    cmd.args(args)
        .current_dir(dir)
        // Never open an editor (rebase continue, merges): we're not a terminal.
        .env("GIT_EDITOR", "true")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("failed to run git: {e}"))?;
    let (tx, rx) = mpsc::channel::<String>();
    // One reader thread per pipe; git rewrites progress lines with \r.
    let spawn_reader = |mut pipe: Box<dyn Read + Send>, tx: mpsc::Sender<String>| {
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut line = String::new();
            loop {
                let n = match pipe.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                for ch in String::from_utf8_lossy(&buf[..n]).chars() {
                    if ch == '\r' || ch == '\n' {
                        if !line.trim().is_empty() {
                            let _ = tx.send(std::mem::take(&mut line));
                        }
                        line.clear();
                    } else {
                        line.push(ch);
                    }
                }
            }
            if !line.trim().is_empty() {
                let _ = tx.send(line);
            }
        })
    };
    let out_reader = spawn_reader(Box::new(child.stdout.take().ok_or("no stdout")?), tx.clone());
    let err_reader = spawn_reader(Box::new(child.stderr.take().ok_or("no stderr")?), tx);
    *slot.lock().unwrap() = Some(child);

    let mut all = String::new();
    for line in rx {
        on_line(line.trim_end());
        all.push_str(line.trim_end());
        all.push('\n');
    }
    let _ = out_reader.join();
    let _ = err_reader.join();
    let status = slot.lock().unwrap().take().map(|mut c| c.wait());
    match status {
        Some(Ok(s)) if s.success() => Ok(all),
        None => Err("cancelled".into()),
        _ => Err(summarize(&all, "git failed")),
    }
}

/// Push a local branch to its upstream (setting one on `remote` if missing).
#[cfg_attr(not(test), allow(dead_code))] // tests use it; the app calls the streaming / ordered variant
pub fn push(repo: &Path, branch: &str, force_with_lease: bool, no_verify: bool) -> Result<String, String> {
    push_streaming(repo, branch, force_with_lease, no_verify, &[], Default::default(), |_| {})
}

/// [`push`], streaming git's and the hooks' output line by line.
pub fn push_streaming(
    repo: &Path,
    branch: &str,
    force_with_lease: bool,
    no_verify: bool,
    tags: &[String],
    slot: CloneSlot,
    on_line: impl Fn(&str) + Send + Sync + 'static,
) -> Result<String, String> {
    let info = push_info(repo, branch)?;
    for t in tags {
        check_tag_name(repo, t)?;
    }
    let spec = format!("refs/heads/{branch}:refs/heads/{}", info.remote_branch);
    let tag_specs: Vec<String> = tags.iter().map(|t| format!("refs/tags/{t}")).collect();
    let mut args = vec!["push", "--progress"];
    if force_with_lease {
        args.push("--force-with-lease");
    }
    if no_verify {
        args.push("--no-verify");
    }
    if !info.has_upstream {
        args.push("--set-upstream");
    }
    args.extend([info.remote.as_str(), spec.as_str()]);
    args.extend(tag_specs.iter().map(String::as_str));
    let with_tags = match tags.len() {
        0 => String::new(),
        1 => format!(" with tag {}", tags[0]),
        n => format!(" with {n} tags"),
    };
    run_streaming(repo, &args, slot, on_line)
        .map(|out| {
            if out.contains("Everything up-to-date") {
                "already up to date".into()
            } else if let Some(l) = out
                .lines()
                .find(|l| l.contains(&format!("-> {}", info.remote_branch)))
                .or_else(|| out.lines().find(|l| l.contains("->")))
            {
                let l = l.trim();
                if l.starts_with('+') || l.contains("(forced update)") {
                    format!("force-pushed to {}/{}{}", info.remote, info.remote_branch, with_tags)
                } else if l.contains("[new branch]") {
                    format!("created {}/{}{}", info.remote, info.remote_branch, with_tags)
                } else {
                    format!("pushed to {}/{}{}", info.remote, info.remote_branch, with_tags)
                }
            } else {
                "pushed".into()
            }
        })
        .map_err(|e| {
            if e.contains("[rejected]") || e.contains("non-fast-forward") || e.contains("fetch first") {
                "The remote has commits you don't have. Pull first, or push with --force-with-lease to overwrite them.".into()
            } else if e.contains("stale info") {
                "Someone else pushed since your last fetch, so --force-with-lease refused. Fetch and check before forcing.".into()
            } else {
                e
            }
        })
}

#[cfg(test)]
mod net_tests {
    use super::*;

    #[test]
    fn delete_local_and_remote_branches() {
        let root =
            dunce::canonicalize(std::env::temp_dir()).unwrap().join(format!("gyttrium-delbr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let g = |dir: &Path, args: &[&str]| run_str(dir, args).unwrap();
        let origin = root.join("origin.git");
        g(&root, &["init", "-q", "--bare", origin.to_str().unwrap()]);
        let repo = root.join("repo");
        g(&root, &["init", "-q", "-b", "main", repo.to_str().unwrap()]);
        g(&repo, &["config", "user.email", "t@t"]);
        g(&repo, &["config", "user.name", "T"]);
        g(&repo, &["remote", "add", "origin", origin.to_str().unwrap()]);
        g(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
        g(&repo, &["push", "-q", "-u", "origin", "main"]);
        // An unmerged, pushed branch, and one that only exists on the remote.
        g(&repo, &["switch", "-q", "-c", "topic"]);
        g(&repo, &["commit", "-q", "--allow-empty", "-m", "two"]);
        g(&repo, &["push", "-q", "-u", "origin", "topic"]);
        g(&repo, &["push", "-q", "origin", "main:refs/heads/elsewhere"]);
        g(&repo, &["switch", "-q", "main"]);
        g(&repo, &["branch", "local-only"]);
        let exists = |dir: &Path, r: &str| run_str(dir, &["show-ref", "--verify", "-q", r]).is_ok();

        assert!(delete_branch(&repo, "local-only", true).unwrap_err().contains("doesn't track"));
        delete_branch(&repo, "local-only", false).unwrap();
        assert!(!exists(&repo, "refs/heads/local-only"));
        // Unmerged, and the remote copy too.
        delete_branch(&repo, "topic", true).unwrap();
        assert!(!exists(&repo, "refs/heads/topic"));
        assert!(!exists(&origin, "refs/heads/topic"));
        // The checked-out branch can't go.
        assert!(delete_branch(&repo, "main", false).is_err());
        assert!(delete_branch(&repo, "-D", false).is_err());

        delete_remote_branch(&repo, "origin/elsewhere").unwrap();
        assert!(!exists(&origin, "refs/heads/elsewhere"));
        assert!(!exists(&repo, "refs/remotes/origin/elsewhere"));
        assert!(delete_remote_branch(&repo, "nope/elsewhere").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Tags on unpushed commits: listed by push_info, flagged by
    /// tag_push_info, and pushed along with the branch when asked.
    #[test]
    fn tags_on_unpushed_commits() {
        let root =
            dunce::canonicalize(std::env::temp_dir()).unwrap().join(format!("gyttrium-ptags-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let g = |dir: &Path, args: &[&str]| run_str(dir, args).unwrap();
        let origin = root.join("origin.git");
        g(&root, &["init", "-q", "--bare", origin.to_str().unwrap()]);
        let repo = root.join("repo");
        g(&root, &["init", "-q", "-b", "main", repo.to_str().unwrap()]);
        g(&repo, &["config", "user.email", "t@t"]);
        g(&repo, &["config", "user.name", "T"]);
        g(&repo, &["remote", "add", "origin", origin.to_str().unwrap()]);
        g(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
        g(&repo, &["tag", "v0.1.0"]);
        g(&repo, &["push", "-q", "-u", "origin", "main", "refs/tags/v0.1.0"]);
        g(&repo, &["commit", "-q", "--allow-empty", "-m", "two"]);
        g(&repo, &["tag", "v0.2.0"]); // lightweight
        g(&repo, &["tag", "-a", "v0.2.0-notes", "-m", "notes"]); // annotated

        // Only tags on the commit origin doesn't have yet.
        let mut tags = push_info(&repo, "main").unwrap().tags;
        tags.sort();
        assert_eq!(tags, ["v0.2.0", "v0.2.0-notes"]);

        let info = tag_push_info(&repo, "v0.2.0").unwrap();
        assert!(!info.on_remote);
        assert_eq!(info.branch.as_deref(), Some("main"));
        assert!(tag_push_info(&repo, "v0.1.0").unwrap().on_remote);

        let out = push_streaming(&repo, "main", false, false, &tags, Default::default(), |_| {}).unwrap();
        assert_eq!(out, "pushed to origin/main with 2 tags");
        let remote_tags = g(&repo, &["ls-remote", "--tags", "origin"]);
        assert!(remote_tags.contains("refs/tags/v0.2.0\n") && remote_tags.contains("refs/tags/v0.2.0-notes"));
        assert!(push_info(&repo, "main").unwrap().tags.is_empty());
        assert!(tag_push_info(&repo, "v0.2.0").unwrap().on_remote);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fetch_pull_and_update() {
        let root =
            dunce::canonicalize(std::env::temp_dir()).unwrap().join(format!("gyttrium-net-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let g = |dir: &Path, args: &[&str]| run_str(dir, args).unwrap();
        // An "upstream" repo, and a clone of it.
        let up = root.join("up");
        std::fs::create_dir_all(&up).unwrap();
        g(&up, &["init", "-q", "-b", "main"]);
        g(&up, &["config", "user.email", "t@t"]);
        g(&up, &["config", "user.name", "T"]);
        std::fs::write(up.join("f"), "1\n").unwrap();
        g(&up, &["add", "-A"]);
        g(&up, &["commit", "-qm", "one"]);
        g(&up, &["branch", "other"]);
        let clone = root.join("clone");
        g(&root, &["clone", "-q", up.to_str().unwrap(), clone.to_str().unwrap()]);
        g(&clone, &["branch", "--track", "other", "origin/other"]);

        // New upstream commits on both branches.
        std::fs::write(up.join("f"), "2\n").unwrap();
        g(&up, &["commit", "-qam", "two"]);
        g(&up, &["checkout", "-q", "other"]);
        std::fs::write(up.join("g"), "x\n").unwrap();
        g(&up, &["add", "-A"]);
        g(&up, &["commit", "-qm", "other two"]);
        g(&up, &["checkout", "-q", "main"]);

        assert_eq!(fetch_all(&clone).unwrap(), "2 branches updated");
        assert_eq!(g(&clone, &["log", "-1", "--format=%s", "origin/main"]).trim(), "two");
        assert!(pull_worktree(&clone).unwrap().starts_with("fast-forwarded"));
        assert_eq!(pull_worktree(&clone).unwrap(), "already up to date");
        assert_eq!(g(&clone, &["log", "-1", "--format=%s", "HEAD"]).trim(), "two");
        // A local branch that isn't checked out fast-forwards in place.
        assert!(update_branch(&clone, "other").unwrap().starts_with("fast-forwarded"));
        assert_eq!(g(&clone, &["log", "-1", "--format=%s", "other"]).trim(), "other two");
        assert!(update_branch(&clone, "main-nope").is_err());
        fetch_remote_branch(&clone, "origin/main").unwrap();

        // Push: a new branch gets an upstream; a diverged branch is rejected
        // unless forced with lease. (The upstream "up" has main checked out,
        // so push a different branch.)
        g(&clone, &["checkout", "-q", "-b", "topic"]);
        std::fs::write(clone.join("t"), "t\n").unwrap();
        g(&clone, &["add", "-A"]);
        g(&clone, &["commit", "-qm", "topic one"]);
        let pi = push_info(&clone, "topic").unwrap();
        assert!(!pi.has_upstream && pi.remote == "origin" && pi.ahead >= 1);
        assert!(push(&clone, "topic", false, false).unwrap().starts_with("created origin/topic"));
        assert!(push_info(&clone, "topic").unwrap().has_upstream);
        assert_eq!(push(&clone, "topic", false, false).unwrap(), "already up to date");
        g(&clone, &["commit", "-q", "--amend", "-m", "topic one (rewritten)"]);
        assert!(push(&clone, "topic", false, false).unwrap_err().contains("--force-with-lease"));
        assert!(push(&clone, "topic", true, true).unwrap().starts_with("force-pushed"));

        // Hook output streams through as it happens; --no-verify skips hooks.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let hook = clone.join(".git/hooks/pre-push");
            std::fs::write(&hook, "#!/bin/sh\necho 'hook: checking'\nsleep 0.3\necho 'hook: all good' >&2\n").unwrap();
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::write(clone.join("t"), "t2\n").unwrap();
            g(&clone, &["commit", "-qam", "topic two"]);
            let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(std::time::Instant, String)>::new()));
            let s2 = seen.clone();
            push_streaming(&clone, "topic", false, false, &[], Default::default(), move |l| {
                s2.lock().unwrap().push((std::time::Instant::now(), l.to_string()))
            })
            .unwrap();
            let lines = seen.lock().unwrap();
            let first = lines.iter().position(|(_, l)| l == "hook: checking").expect("hook stdout streamed");
            let second = lines.iter().position(|(_, l)| l == "hook: all good").expect("hook stderr streamed");
            assert!(lines[second].0.duration_since(lines[first].0).as_millis() >= 250, "lines arrive as printed");
            std::fs::write(clone.join("t"), "t3\n").unwrap();
            g(&clone, &["commit", "-qam", "topic three"]);
            let seen2 = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
            let s3 = seen2.clone();
            push_streaming(&clone, "topic", false, true, &[], Default::default(), move |l| {
                s3.lock().unwrap().push(l.into())
            })
            .unwrap();
            assert!(!seen2.lock().unwrap().iter().any(|l| l.starts_with("hook:")), "--no-verify skips the hook");
        }

        let _ = std::fs::remove_dir_all(&root);
    }
}
