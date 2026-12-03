//! Finding repositories: scanning folders for them, and cloning.

use super::{ChildSlot, for_each_line};
use crate::git::{canonical, resolve_repo_root};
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
    cmd.args(["clone", "--progress", "--", url.trim()])
        .arg(dest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("failed to run git: {e}"))?;
    let stderr = child.stderr.take().ok_or("no stderr")?;
    *slot.lock().unwrap() = Some(child);

    let mut all = String::new();
    for_each_line(stderr, |line| {
        let line = line.trim();
        progress(line);
        all.push_str(line);
        all.push('\n');
    });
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
