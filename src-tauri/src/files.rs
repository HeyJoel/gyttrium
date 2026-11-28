//! Per-path operations: browsing the worktree, a path's history, and
//! reverting uncommitted changes.

use crate::git::{parse_refs, run, run_str, Commit};
use serde::Serialize;
use std::path::{Component, Path};

/// Reject anything that could escape the worktree or be read as an option.
fn check_rel(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if path.starts_with('-')
        || p.is_absolute()
        || p.components().any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
    {
        return Err(format!("invalid path: {path}"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Browsing
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEntry {
    pub name: String,
    /// Repo-relative path with forward slashes.
    pub path: String,
    pub is_dir: bool,
}

/// Immediate children of `dir` (repo-relative, "" for the root), honouring
/// .gitignore. Directories first, then files, each alphabetical.
pub fn list_dir(worktree: &Path, dir: &str) -> Result<Vec<DirEntry>, String> {
    if !dir.is_empty() {
        check_rel(dir)?;
    }
    let base = worktree.join(dir);
    let walker = ignore::WalkBuilder::new(&base)
        .max_depth(Some(1))
        .hidden(false)
        .git_ignore(true)
        .git_exclude(true)
        .parents(true)
        .require_git(false)
        .filter_entry(|e| e.file_name() != ".git")
        .build();
    let mut out = Vec::new();
    for entry in walker.flatten() {
        if entry.depth() == 0 {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
        let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
        out.push(DirEntry { name, path, is_dir });
    }
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirtyPath {
    /// Porcelain XY status, e.g. " M", "A ", "??".
    pub status: String,
    pub path: String,
}

/// Every path with uncommitted changes (for decorating the file browser).
pub fn dirty_paths(worktree: &Path) -> Result<Vec<DirtyPath>, String> {
    let out = run(worktree, &["status", "--porcelain=v1", "-z", "--untracked-files=all"])?;
    let text = String::from_utf8_lossy(&out);
    let mut result = Vec::new();
    let mut it = text.split('\0');
    while let Some(entry) = it.next() {
        if entry.len() < 4 {
            continue;
        }
        let status = entry[..2].to_string();
        if status.contains('R') || status.contains('C') {
            it.next(); // the original path
        }
        result.push(DirtyPath { status, path: entry[3..].to_string() });
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// History of a path
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathChange {
    pub status: String,
    pub path: String,
    pub old_path: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub commit: Commit,
    /// The files under the path that this commit changed (for a file: just
    /// that file, under whatever name it had then).
    pub files: Vec<PathChange>,
}

/// Commits on HEAD that touched `path` (a file is followed across renames).
pub fn path_history(
    worktree: &Path,
    path: &str,
    is_dir: bool,
    skip: usize,
    limit: usize,
) -> Result<Vec<HistoryEntry>, String> {
    if !path.is_empty() {
        check_rel(path)?;
    }
    let skip_arg = format!("--skip={skip}");
    let limit_arg = format!("--max-count={limit}");
    let mut args = vec![
        "log",
        "--decorate=full",
        "--name-status",
        "-M",
        "--format=%x1e%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s%x1f",
        &skip_arg,
        &limit_arg,
    ];
    if !is_dir {
        args.push("--follow");
    }
    args.extend(["HEAD", "--"]);
    let spec = if path.is_empty() { "." } else { path };
    args.push(spec);

    let out = match run(worktree, &args) {
        Ok(o) => o,
        Err(e) if e.contains("does not have any commits") || e.contains("unknown revision") => {
            return Ok(Vec::new())
        }
        Err(e) => return Err(e),
    };
    let text = String::from_utf8_lossy(&out);
    let mut entries = Vec::new();
    for rec in text.split('\x1e').filter(|r| !r.trim().is_empty()) {
        let f: Vec<&str> = rec.splitn(8, '\x1f').collect();
        if f.len() < 8 {
            continue;
        }
        let commit = Commit {
            sha: f[0].to_string(),
            parents: f[1].split_whitespace().map(String::from).collect(),
            author: f[2].to_string(),
            email: f[3].to_string(),
            time: f[4].parse().unwrap_or(0),
            refs: parse_refs(f[5]),
            subject: f[6].to_string(),
        };
        let mut files = Vec::new();
        for line in f[7].lines().filter(|l| !l.trim().is_empty()) {
            let cols: Vec<&str> = line.split('\t').collect();
            let status = cols[0].chars().next().unwrap_or('M').to_string();
            match cols.len() {
                3 => files.push(PathChange {
                    status,
                    old_path: Some(cols[1].to_string()),
                    path: cols[2].to_string(),
                }),
                2 => files.push(PathChange { status, path: cols[1].to_string(), old_path: None }),
                _ => {}
            }
        }
        entries.push(HistoryEntry { commit, files });
    }
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Revert
// ---------------------------------------------------------------------------

/// Discard uncommitted changes to `paths` (files or folders). Tracked paths
/// are restored from HEAD (index and working tree); files that don't exist
/// in HEAD (new/untracked) are unstaged and moved to the OS trash so they
/// can be recovered.
pub fn revert_paths(worktree: &Path, paths: &[String]) -> Result<usize, String> {
    for p in paths {
        check_rel(p)?;
    }
    let dirty = dirty_paths(worktree)?;
    let under = |d: &DirtyPath, p: &str| d.path == p || d.path.starts_with(&format!("{}/", p.trim_end_matches('/')));
    let targets: Vec<&DirtyPath> = dirty.iter().filter(|d| paths.iter().any(|p| under(d, p))).collect();
    if targets.is_empty() {
        return Ok(0);
    }

    let has_head = run(worktree, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok();
    let mut tracked = Vec::new();
    let mut fresh = Vec::new();
    for d in &targets {
        let in_head = has_head
            && run(worktree, &["cat-file", "-e", &format!("HEAD:{}", d.path)]).is_ok();
        if in_head { tracked.push(d.path.as_str()) } else { fresh.push(d.path.as_str()) }
    }
    // For renames, git status reports the new path; restoring the old one
    // from HEAD is covered when the user reverts the folder or old path.

    for chunk in tracked.chunks(200) {
        let mut args = vec!["restore", "--source=HEAD", "--staged", "--worktree", "--"];
        args.extend(chunk.iter().copied());
        run(worktree, &args)?;
    }
    for chunk in fresh.chunks(200) {
        let mut args = vec!["rm", "--cached", "-q", "--ignore-unmatch", "--"];
        args.extend(chunk.iter().copied());
        let _ = run(worktree, &args);
    }
    let fresh_abs: Vec<_> = fresh.iter().map(|p| worktree.join(p)).filter(|p| p.exists()).collect();
    if !fresh_abs.is_empty() {
        trash::delete_all(&fresh_abs).map_err(|e| format!("couldn't move new files to the trash: {e}"))?;
    }
    Ok(targets.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_browse_and_revert() {
        let root = std::env::temp_dir().join(format!("gitwomble-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src/sub")).unwrap();
        let g = |args: &[&str]| run_str(&root, args).unwrap();
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.email", "t@t"]);
        g(&["config", "user.name", "T"]);
        std::fs::write(root.join(".gitignore"), "out/\n").unwrap();
        std::fs::write(root.join("src/a.cs"), "one\n").unwrap();
        std::fs::write(root.join("src/sub/b.cs"), "b\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "first"]);
        std::fs::write(root.join("src/a.cs"), "one\ntwo\n").unwrap();
        g(&["commit", "-qam", "second"]);
        g(&["mv", "src/a.cs", "src/renamed.cs"]);
        g(&["commit", "-qm", "rename"]);

        // File history follows the rename.
        let h = path_history(&root, "src/renamed.cs", false, 0, 50).unwrap();
        assert_eq!(h.iter().map(|e| e.commit.subject.as_str()).collect::<Vec<_>>(), ["rename", "second", "first"]);
        assert_eq!(h[0].files[0].old_path.as_deref(), Some("src/a.cs"));
        assert_eq!(h[1].files[0].path, "src/a.cs");
        // Folder history lists changed files inside it.
        let fh = path_history(&root, "src", true, 0, 50).unwrap();
        assert_eq!(fh.len(), 3);
        assert_eq!(fh[2].files.len(), 2);

        // Browsing honours .gitignore and hides .git.
        std::fs::create_dir_all(root.join("out")).unwrap();
        let top: Vec<_> = list_dir(&root, "").unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(top, ["src", ".gitignore"]);
        let src: Vec<_> = list_dir(&root, "src").unwrap().into_iter().map(|e| (e.path, e.is_dir)).collect();
        assert_eq!(src, [("src/sub".to_string(), true), ("src/renamed.cs".to_string(), false)]);
        assert!(list_dir(&root, "../x").is_err());

        // Revert: a modified tracked file is restored; folders work too.
        std::fs::write(root.join("src/renamed.cs"), "changed\n").unwrap();
        std::fs::write(root.join("src/sub/b.cs"), "changed\n").unwrap();
        g(&["add", "src/sub/b.cs"]);
        assert_eq!(dirty_paths(&root).unwrap().len(), 2);
        assert_eq!(revert_paths(&root, &["src/renamed.cs".into()]).unwrap(), 1);
        assert_eq!(std::fs::read_to_string(root.join("src/renamed.cs")).unwrap(), "one\ntwo\n");
        assert_eq!(revert_paths(&root, &["src".into()]).unwrap(), 1);
        assert_eq!(std::fs::read_to_string(root.join("src/sub/b.cs")).unwrap(), "b\n");
        assert!(dirty_paths(&root).unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }
}
