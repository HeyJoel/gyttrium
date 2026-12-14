//! Finding repositories: scanning folders for them, cloning, and creating
//! new ones.

use super::{ChildSlot, branches::valid_branch_name, for_each_line};
use crate::git::{canonical, resolve_repo_root, run, run_str};
use crate::panics::Lock;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Stdio;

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
                found.insert(canonical(&dir));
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

/// The first watched folder (`(path as written in the config, depth)`)
/// whose scan finds `repo`. `picked` is the folder the user chose, which may
/// be a linked worktree inside a watched folder while its main repo is
/// elsewhere: the scan finds it through the worktree, as `scan_repos` does.
pub fn scanned_by<'a>(repo: &Path, picked: &Path, roots: impl IntoIterator<Item = (&'a str, usize)>) -> Option<String> {
    let target = repo.to_string_lossy();
    roots
        .into_iter()
        .find(|&(r, depth)| {
            let dir = canonical(&super::expand_home(r));
            (repo.starts_with(&dir) || canonical(picked).starts_with(&dir))
                && scan_repos(&dir, depth).iter().any(|f| f.path == target)
        })
        .map(|(r, _)| r.to_string())
}

// ---------------------------------------------------------------------------
// Cloning
// ---------------------------------------------------------------------------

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
pub fn clone(url: &str, dest: &Path, slot: ChildSlot, mut progress: impl FnMut(&str)) -> Result<PathBuf, String> {
    if url.trim().is_empty() || url.starts_with('-') {
        return Err("enter a repository URL".into());
    }
    if dest.exists() && std::fs::read_dir(dest).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(format!("{} already exists and isn't empty", dest.display()));
    }
    let existed = dest.exists();
    let parent = dest.parent().ok_or("invalid destination")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;

    let mut cmd = crate::git::command_in(parent);
    super::own_group(&mut cmd);
    cmd.args(["clone", "--progress", "--", url.trim()])
        .arg(dest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| crate::git::spawn_error(parent, e))?;
    let stderr = child.stderr.take().ok_or("no stderr")?;
    *slot.locked() = Some(child);

    let mut all = String::new();
    for_each_line(stderr, |line| {
        let line = line.trim();
        progress(line);
        all.push_str(line);
        all.push('\n');
    });
    let status = slot.locked().take().map(|mut c| c.wait());
    let ok = matches!(status, Some(Ok(s)) if s.success());
    if ok {
        return Ok(dest.to_path_buf());
    }
    if !existed {
        let _ = std::fs::remove_dir_all(dest);
    }
    let last = all.lines().rev().find(|l| l.contains("fatal") || l.contains("error")).unwrap_or("");
    Err(if status.is_none() || last.is_empty() {
        "clone cancelled or failed".into()
    } else {
        crate::git::explain_error(last.to_string())
    })
}

// ---------------------------------------------------------------------------
// Creating a new repository
// ---------------------------------------------------------------------------

/// The branch a new repository starts on: the user's `init.defaultBranch`,
/// or `main` (git's own default is still `master` without that setting).
pub fn default_branch() -> String {
    run_str(&super::expand_home("~"), &["config", "--get", "init.defaultBranch"])
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "main".into())
}

/// What creating a repository at a folder would do, for the dialog to say.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InitTarget {
    /// "new" (no such folder yet), "empty", "files" (a folder with files in
    /// it, made a repo in place), "repo" (already one: it's just added) or
    /// "file" (not a folder).
    pub kind: &'static str,
    /// The repository the folder is inside, if any, which would end up with
    /// a repository nested in it.
    pub inside: Option<String>,
}

pub fn init_target(dest: &Path) -> InitTarget {
    let kind = if dest.join(".git").exists() {
        "repo"
    } else if dest.is_file() {
        "file"
    } else if !dest.exists() {
        "new"
    } else if std::fs::read_dir(dest).map(|mut d| d.next().is_none()).unwrap_or(false) {
        "empty"
    } else {
        "files"
    };
    let inside = match kind {
        "repo" | "file" => None,
        _ => dest
            .ancestors()
            .find(|a| a.is_dir())
            .and_then(|a| run_str(a, &["rev-parse", "--show-toplevel"]).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            // git prints `/` on Windows; show the folder in the OS's own form.
            .map(|s| canonical(Path::new(&s)).to_string_lossy().into_owned()),
    };
    InitTarget { kind, inside }
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InitResult {
    pub path: String,
    /// False when the folder was already a repository, which is left as it is.
    pub created: bool,
    /// Something that went wrong after the repository was made.
    pub warning: Option<String>,
}

/// `git init` at `dest` (created if needed) on `branch`, with `remote` as
/// `origin` unless it's empty. Files already in the folder are left
/// uncommitted. A folder that's already a repository is returned as it is.
pub fn init(dest: &Path, branch: &str, remote: &str) -> Result<InitResult, String> {
    let remote = remote.trim();
    if remote.starts_with('-') || remote.chars().any(char::is_whitespace) {
        return Err(format!("“{remote}” isn't a remote URL"));
    }
    match init_target(dest).kind {
        "file" => return Err(format!("{} is a file, not a folder", dest.display())),
        "repo" => {
            let path = resolve_repo_root(dest)?.to_string_lossy().into_owned();
            return Ok(InitResult { path, created: false, warning: None });
        }
        _ => {}
    }
    // The outermost folder this makes (dest or a missing parent of it), so a
    // failure takes away everything made here and nothing that was there.
    let first_made = dest.ancestors().take_while(|a| !a.exists()).last().map(Path::to_path_buf);
    std::fs::create_dir_all(dest).map_err(|e| format!("couldn't create {}: {e}", dest.display()))?;
    let made = valid_branch_name(dest, branch)
        .and_then(|_| run(dest, &["init", "-q", &format!("--initial-branch={branch}")]).map(|_| ()));
    if let Err(e) = made {
        if let Some(dir) = first_made {
            let _ = std::fs::remove_dir_all(dir);
        }
        return Err(e);
    }
    let warning = (!remote.is_empty())
        .then(|| run(dest, &["remote", "add", "origin", remote]).err())
        .flatten()
        .map(|e| format!("Created the repository, but couldn't add the remote: {e}"));
    Ok(InitResult { path: canonical(dest).to_string_lossy().into_owned(), created: true, warning })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    #[test]
    fn scan_and_clone() {
        let root = scratch_dir("repos");
        for name in ["a", "group/b"] {
            let d = root.join(name);
            init_repo(&d);
            std::fs::write(d.join("f"), "1\n").unwrap();
            git(&d, &["add", "-A"]);
            git(&d, &["commit", "-qm", "init"]);
        }
        std::fs::create_dir_all(root.join("node_modules/x/.git")).unwrap();
        let a = root.join("a");

        // Depth 1 finds a; depth 2 also finds group/b; node_modules is skipped.
        let names = |dir: &Path, d| scan_repos(dir, d).into_iter().map(|r| r.name).collect::<Vec<_>>();
        assert_eq!(names(&root, 1), ["a"]);
        assert_eq!(names(&root, 2), ["a", "b"]);
        // A linked worktree is found by scanning, de-duplicated to its main repo.
        let wt = root.join("a-wts/feat");
        git(&a, &["worktree", "add", "-q", "-b", "feat", wt.to_str().unwrap()]);
        assert_eq!(names(&root.join("a-wts"), 1), ["a"]);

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

        // A repo belongs to a watched folder only if that folder's scan finds
        // it: within its depth, matched after resolving symlinks (the temp
        // dir is one on macOS), and not a folder that merely starts the same.
        let b = resolve_repo_root(&root.join("group/b")).unwrap();
        let outer = root.to_str().unwrap();
        let group = root.join("group");
        let group = group.to_str().unwrap();
        assert_eq!(scanned_by(&b, &b, [(outer, 1)]), None, "too deep");
        assert_eq!(scanned_by(&b, &b, [(outer, 2)]).as_deref(), Some(outer));
        assert_eq!(scanned_by(&b, &b, [(outer, 1), (group, 1)]).as_deref(), Some(group));
        let lookalike = format!("{outer}/gro");
        assert_eq!(scanned_by(&b, &b, [(lookalike.as_str(), 3)]), None);
        // A linked worktree picked inside a watched folder, its repo outside it.
        let a_main = resolve_repo_root(&a).unwrap();
        let wts = root.join("a-wts");
        let wts = wts.to_str().unwrap();
        assert_eq!(scanned_by(&a_main, &wt, [(wts, 1)]).as_deref(), Some(wts));

        let _ = std::fs::remove_dir_all(&root);
    }

    /// A new repository starts on the chosen branch with no commits, in a new
    /// or existing folder; one that's already a repository is left alone.
    #[test]
    fn creates_repos() {
        let root = scratch_dir("init");
        let branch = |d: &Path| git(d, &["symbolic-ref", "--short", "HEAD"]).trim().to_string();

        // A new folder (and its parents), with a remote.
        let fresh = root.join("a/fresh");
        assert_eq!(init_target(&fresh).kind, "new");
        let r = init(&fresh, "trunk", "git@example.com:me/fresh.git").unwrap();
        assert!(r.created && r.warning.is_none());
        assert_eq!(Path::new(&r.path), canonical(&fresh));
        assert_eq!(branch(&fresh), "trunk");
        assert_eq!(git(&fresh, &["remote", "get-url", "origin"]).trim(), "git@example.com:me/fresh.git");
        assert!(!crate::git::has_head(&fresh));

        // Again: it's a repo now, so it's only reported back.
        assert_eq!(init_target(&fresh).kind, "repo");
        assert!(!init(&fresh, "main", "").unwrap().created);

        // A folder with files: made a repo in place, files left uncommitted.
        let existing = root.join("existing");
        std::fs::create_dir_all(&existing).unwrap();
        std::fs::write(existing.join("notes.txt"), "hi\n").unwrap();
        assert_eq!(init_target(&existing).kind, "files");
        init(&existing, "main", "").unwrap();
        assert_eq!(branch(&existing), "main");
        assert_eq!(git(&existing, &["status", "--porcelain"]).trim(), "?? notes.txt");

        // A folder inside a repo is flagged, since it would nest one in it.
        assert_eq!(init_target(&fresh.join("sub")).inside.as_deref(), Some(canonical(&fresh).to_str().unwrap()));
        assert!(init_target(&root.join("b")).inside.is_none());

        // Bad branch names and remotes are refused, leaving nothing behind.
        // (Missing parents made on the way go too.)
        let bad = root.join("bad/deeper");
        assert!(init(&bad, "no..dots", "").unwrap_err().contains("isn't a valid branch name"));
        assert!(init(&bad, "main", "--upload-pack=x").is_err());
        assert!(!root.join("bad").exists());
        // A folder that was already there stays, even when nothing came of it.
        assert!(init(&existing.join("sub"), "no..dots", "").is_err());
        assert!(existing.join("notes.txt").exists() && !existing.join("sub").exists());
        assert!(init(&existing.join("notes.txt"), "main", "").unwrap_err().contains("is a file"));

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
}
