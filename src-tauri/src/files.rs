//! Per-path operations: browsing the worktree, a path's history, quick edits,
//! and reverting uncommitted changes.

use crate::git::{self, Commit, parse_refs, run, run_str, run_with};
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
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

/// Every file in the worktree that git would consider: tracked, plus
/// untracked files that aren't ignored. Reads git's index rather than
/// walking the disk, so it's fast even for very large repos.
pub fn all_files(worktree: &Path) -> Result<Vec<String>, String> {
    let out = run(worktree, &["ls-files", "--cached", "--others", "--exclude-standard", "-z"])?;
    let mut files: Vec<String> =
        String::from_utf8_lossy(&out).split('\0').filter(|p| !p.is_empty()).map(String::from).collect();
    files.sort_unstable();
    files.dedup();
    Ok(files)
}

/// Largest icon file `repo_icon` will use.
const ICON_MAX_BYTES: u64 = 256 * 1024;

/// Folders whose icons aren't the project's own: tests, other people's code,
/// sample apps and (committed) build output.
const ICON_SKIP_DIRS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "fixtures",
    "__fixtures__",
    "e2e",
    "vendor",
    "third_party",
    "node_modules",
    "sample",
    "samples",
    "example",
    "examples",
    "demo",
    "demos",
    "dist",
    "build",
    "out",
];

/// How many folders deep an icon may be: a project's own isn't buried deeper.
const ICON_MAX_DEPTH: usize = 4;

/// The repo's own icon, guessed from its files, as a data URL: the
/// `favicon.svg/png/ico` (or `apple-touch-icon.png`) nearest the root, among
/// files git tracks or doesn't ignore (so not build output). `None` if there
/// isn't one.
pub fn repo_icon(worktree: &Path) -> Result<Option<String>, String> {
    use base64::Engine;
    let out = run(
        worktree,
        &[
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
            ":(glob,icase)**/favicon.svg",
            ":(glob,icase)**/favicon.png",
            ":(glob,icase)**/favicon.ico",
            ":(glob,icase)**/apple-touch-icon.png",
        ],
    )?;
    let text = String::from_utf8_lossy(&out);
    let mut found: Vec<&str> = text
        .split('\0')
        .filter(|p| !p.is_empty() && p.matches('/').count() <= ICON_MAX_DEPTH)
        .filter(|p| !p.split('/').any(|seg| ICON_SKIP_DIRS.contains(&seg.to_ascii_lowercase().as_str())))
        .collect();
    // Nearest the root first; then SVG (sharpest), PNG, ICO, touch icon.
    let rank = |p: &str| {
        let name = p.rsplit('/').next().unwrap_or(p).to_ascii_lowercase();
        let kind = ["favicon.svg", "favicon.png", "favicon.ico"].iter().position(|n| *n == name).unwrap_or(3);
        (p.matches('/').count(), kind, p.to_string())
    };
    found.sort_by_key(|p| rank(p));
    for rel in found {
        let path = worktree.join(rel);
        match std::fs::metadata(&path) {
            Ok(m) if m.is_file() && m.len() > 0 && m.len() <= ICON_MAX_BYTES => {}
            _ => continue,
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let mime = image_mime(rel).unwrap_or("image/x-icon");
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        return Ok(Some(format!("data:{mime};base64,{b64}")));
    }
    Ok(None)
}

/// The MIME type of an image file, from its extension; None if it isn't one.
fn image_mime(path: &str) -> Option<&'static str> {
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        _ => return None,
    })
}

/// Larger images in a Markdown preview are left out.
const PREVIEW_IMAGE_MAX_BYTES: u64 = 10 * 1024 * 1024;

/// An image in the worktree as a data URL, for a Markdown preview (the page
/// can't load files from disk itself). Only image files are read, and not
/// through symlinks.
/// With `rev`, the image is read as it was in that commit instead.
pub fn image_data_url(worktree: &Path, path: &str, rev: Option<&str>) -> Result<String, String> {
    use base64::Engine;
    let mime = image_mime(path).ok_or_else(|| format!("{path} isn't an image"))?;
    let too_large = || format!("{path} is too large to preview");
    let bytes = if let Some(rev) = rev {
        check_rel(path)?;
        check_commit_rev(rev)?;
        let bytes = git::read_many(worktree, &[(rev, path)]).pop().flatten();
        let bytes = bytes.ok_or_else(|| format!("{path} isn't in {}", short_rev(rev)))?;
        if bytes.len() as u64 > PREVIEW_IMAGE_MAX_BYTES {
            return Err(too_large());
        }
        bytes
    } else {
        let full = editable_path(worktree, path)?;
        let len = std::fs::metadata(&full).map_err(|e| format!("Couldn't read {path}: {e}"))?.len();
        if len > PREVIEW_IMAGE_MAX_BYTES {
            return Err(too_large());
        }
        std::fs::read(&full).map_err(|e| format!("Couldn't read {path}: {e}"))?
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}

/// A revision for reading a file as committed: not an option, and not the
/// working copy (which `git::read_many` would read from disk unchecked).
fn check_commit_rev(rev: &str) -> Result<(), String> {
    if rev.is_empty() || rev.starts_with('-') || rev == git::WORKTREE {
        return Err(format!("invalid revision: {rev}"));
    }
    Ok(())
}

/// A commit id shortened for messages; names such as HEAD are kept.
fn short_rev(rev: &str) -> &str {
    if rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()) { &rev[..8] } else { rev }
}

/// A text file as it was in commit `rev`, for a Markdown preview of a file
/// that isn't on disk (or not in that version).
pub fn text_at(worktree: &Path, rev: &str, path: &str) -> Result<String, String> {
    check_rel(path)?;
    check_commit_rev(rev)?;
    let blob = git::read_blob(worktree, rev, path);
    if blob.missing {
        return Err(format!("{path} isn't in {}", short_rev(rev)));
    }
    if blob.binary {
        return Err(binary_file(path));
    }
    if blob.too_large {
        return Err(format!("{path} is too large to preview"));
    }
    Ok(blob.text.unwrap_or_default())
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
    rev: &str,
    path: &str,
    is_dir: bool,
    skip: usize,
    limit: usize,
) -> Result<Vec<HistoryEntry>, String> {
    if !path.is_empty() {
        check_rel(path)?;
    }
    if rev.starts_with('-') {
        return Err("invalid revision".into());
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
    args.extend([rev, "--"]);
    let spec = if path.is_empty() { "." } else { path };
    args.push(spec);

    let out = match run(worktree, &args) {
        Ok(o) => o,
        Err(e) if e.contains("does not have any commits") || e.contains("unknown revision") => return Ok(Vec::new()),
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
                3 => files.push(PathChange { status, old_path: Some(cols[1].to_string()), path: cols[2].to_string() }),
                2 => files.push(PathChange { status, path: cols[1].to_string(), old_path: None }),
                _ => {}
            }
        }
        entries.push(HistoryEntry { commit, files });
    }
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Blame
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BlameCommit {
    pub sha: String,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub summary: String,
    /// Uncommitted lines (git reports them as an all-zero commit).
    pub uncommitted: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blame {
    /// The file's text as blamed.
    pub text: String,
    /// For each line, an index into `commits`.
    pub lines: Vec<usize>,
    pub commits: Vec<BlameCommit>,
}

/// `git blame --porcelain` for `path` at `rev` (None = the working copy,
/// including uncommitted lines).
pub fn blame(worktree: &Path, rev: Option<&str>, path: &str) -> Result<Blame, String> {
    check_rel(path)?;
    let mut args = vec!["blame", "--porcelain"];
    if let Some(r) = rev {
        if r.starts_with('-') {
            return Err("invalid revision".into());
        }
        args.push(r);
    }
    args.extend(["--", path]);
    let out = run(worktree, &args)?;
    let text = String::from_utf8_lossy(&out);

    let mut commits: Vec<BlameCommit> = Vec::new();
    let mut index: std::collections::HashMap<String, usize> = Default::default();
    let mut lines = Vec::new();
    let mut body = String::new();
    let mut current: Option<usize> = None;
    for line in text.lines() {
        if let Some(content) = line.strip_prefix('\t') {
            body.push_str(content);
            body.push('\n');
            lines.push(current.unwrap_or(0));
            continue;
        }
        let mut parts = line.splitn(2, ' ');
        let key = parts.next().unwrap_or("");
        let val = parts.next().unwrap_or("");
        if key.len() == 40 && key.chars().all(|c| c.is_ascii_hexdigit()) {
            // "<sha> <orig> <final> [<count>]": start of a line's entry.
            let i = *index.entry(key.to_string()).or_insert_with(|| {
                commits.push(BlameCommit {
                    sha: key.to_string(),
                    author: String::new(),
                    email: String::new(),
                    time: 0,
                    summary: String::new(),
                    uncommitted: key.chars().all(|c| c == '0'),
                });
                commits.len() - 1
            });
            current = Some(i);
            continue;
        }
        let Some(i) = current else { continue };
        let c = &mut commits[i];
        match key {
            "author" => c.author = val.to_string(),
            "author-mail" => c.email = val.trim_matches(|ch| ch == '<' || ch == '>').to_string(),
            "author-time" => c.time = val.parse().unwrap_or(0),
            "summary" => c.summary = val.to_string(),
            _ => {}
        }
    }
    Ok(Blame { text: body, lines, commits })
}

/// Where a line came from: the commit that last changed it, and its number and file there.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineOrigin {
    pub commit: String,
    /// 1-based, in that commit's version of `path`.
    pub line: u32,
    pub path: String,
}

/// For each of `lines` (1-based) of `path` at commit `rev`, the commit that last changed it (None for one the
/// file doesn't have). One `git blame` for them all, or one each if some are past the end of the file.
pub fn line_origins(worktree: &Path, rev: &str, path: &str, lines: &[u32]) -> Result<Vec<Option<LineOrigin>>, String> {
    check_rel(path)?;
    if rev.len() < 7 || !rev.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Not a commit.".into());
    }
    let blame = |want: &[u32]| -> Result<Vec<(u32, LineOrigin)>, String> {
        let ranges: Vec<String> = want.iter().map(|n| format!("-L{n},{n}")).collect();
        let mut args = vec!["blame", "--line-porcelain"];
        args.extend(ranges.iter().map(String::as_str));
        args.extend([rev, "--", path]);
        let out = run_str(worktree, &args)?;
        // Each line's entry: "<sha> <orig> <final> [<count>]", its details (one is "filename <path>"), then
        // the line's text after a tab.
        let mut found = Vec::new();
        let mut at: Option<(u32, String, u32)> = None;
        for l in out.lines() {
            if l.starts_with('\t') {
                at = None;
            } else if let Some(name) = l.strip_prefix("filename ") {
                if let Some((final_line, commit, line)) = at.take() {
                    found.push((final_line, LineOrigin { commit, line, path: name.to_string() }));
                }
            } else {
                let mut f = l.split(' ');
                if let (Some(sha), Some(orig), Some(fin)) = (f.next(), f.next(), f.next())
                    && sha.len() == 40
                    && sha.bytes().all(|b| b.is_ascii_hexdigit())
                    && let (Ok(orig), Ok(fin)) = (orig.parse(), fin.parse())
                {
                    at = Some((fin, sha.to_string(), orig));
                }
            }
        }
        Ok(found)
    };
    let wanted: Vec<u32> = lines.iter().copied().filter(|&n| n > 0).collect();
    let found = if wanted.is_empty() {
        vec![]
    } else {
        match blame(&wanted) {
            Ok(f) => f,
            // A line past the end fails them all, so ask for each on its own. But a commit or file that isn't
            // here (not fetched yet) is an error, so the caller asks again later rather than keeping "none".
            Err(e) => {
                run_str(worktree, &["cat-file", "-e", &format!("{rev}:{path}")]).map_err(|_| e)?;
                wanted.iter().filter_map(|n| blame(&[*n]).ok()).flatten().collect()
            }
        }
    };
    Ok(lines.iter().map(|n| found.iter().find(|(l, _)| l == n).map(|(_, o)| o.clone())).collect())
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

    // Paths are passed literally, so a name like `app/[id]/page.tsx` is that
    // file and not a pattern that could match others (as in commit and rename).
    let literal = [("GIT_LITERAL_PATHSPECS", "1")];

    // Which targets HEAD has, from one `ls-tree` per chunk of paths rather
    // than a `cat-file -e` per file: reverting a folder of thousands of
    // changes would otherwise start thousands of git processes. A path that
    // is a folder in HEAD (now a file) counts too, as `restore` brings the
    // folder back.
    let mut in_head = std::collections::HashSet::new();
    if crate::git::has_head(worktree) {
        for chunk in targets.chunks(200) {
            let mut args = vec!["ls-tree", "-r", "--name-only", "-z", "HEAD", "--"];
            args.extend(chunk.iter().map(|d| d.path.as_str()));
            let out = run_with(worktree, &args, &literal, None)?;
            for name in String::from_utf8_lossy(&out).split('\0').filter(|n| !n.is_empty()) {
                in_head.insert(name.to_string());
                // Its folders, for the folder-became-a-file case.
                let mut dir = name;
                while let Some((parent, _)) = dir.rsplit_once('/') {
                    if !in_head.insert(parent.to_string()) {
                        break;
                    }
                    dir = parent;
                }
            }
        }
    }
    let (tracked, fresh): (Vec<&str>, Vec<&str>) =
        targets.iter().map(|d| d.path.as_str()).partition(|p| in_head.contains(*p));
    // For renames, git status reports the new path; restoring the old one
    // from HEAD is covered when the user reverts the folder or old path.

    for chunk in tracked.chunks(200) {
        let mut args = vec!["restore", "--source=HEAD", "--staged", "--worktree", "--"];
        args.extend(chunk.iter().copied());
        run_with(worktree, &args, &literal, None)?;
    }
    for chunk in fresh.chunks(200) {
        let mut args = vec!["rm", "--cached", "-q", "--ignore-unmatch", "--"];
        args.extend(chunk.iter().copied());
        let _ = run_with(worktree, &args, &literal, None);
    }
    let fresh_abs: Vec<_> = fresh.iter().map(|p| worktree.join(p)).filter(|p| p.exists()).collect();
    if !fresh_abs.is_empty() {
        trash::delete_all(&fresh_abs).map_err(|e| format!("couldn't move new files to the trash: {e}"))?;
    }
    Ok(targets.len())
}

/// Whether something (a file, folder or link) is at `path` (repo-relative) in
/// the worktree now, as when a file seen in an older commit is still there.
pub fn path_exists(worktree: &Path, path: &str) -> Result<bool, String> {
    check_rel(path)?;
    let path = path.trim_end_matches('/');
    Ok(!path.is_empty() && worktree.join(path).symlink_metadata().is_ok())
}

// ---------------------------------------------------------------------------
// Delete
// ---------------------------------------------------------------------------

/// Move files or folders (repo-relative) to the OS trash, so they can be
/// restored from there. What the index holds for them that HEAD doesn't (a
/// new file that was staged, or a tracked file's staged edits) is unstaged
/// too, so a new file is gone rather than left as a staged file that's
/// missing, and a deleted tracked file shows as deleted.
/// Returns how many were moved.
pub fn delete_paths(worktree: &Path, paths: &[String]) -> Result<usize, String> {
    delete_paths_with(worktree, paths, |abs| {
        trash::delete_all(abs).map_err(|e| format!("couldn't move to the trash: {e}"))
    })
}

/// `path` (repo-relative) in a plain form, `a/b`, if it may be deleted or
/// moved (`verb`): neither the worktree itself nor git's own data at any
/// depth (a submodule's too), however it's spelled. Windows ignores trailing
/// dots and spaces, reads `\` as a separator, `:` as the start of a stream
/// and `GIT~1` as `.git`'s short name, so those are refused everywhere (`\`
/// separates only on Windows).
fn plain_path(path: &str, verb: &str) -> Result<String, String> {
    check_rel(path)?;
    let separators: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };
    let mut parts = Vec::new();
    for part in path.split(separators) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(format!("invalid path: {path}"));
        }
        let git_data = part.split('\\').any(|name| {
            let name = name.split(':').next().unwrap_or(name).trim_end_matches(['.', ' ']);
            name.eq_ignore_ascii_case(".git") || name.eq_ignore_ascii_case("git~1")
        });
        if git_data {
            return Err(format!("{path} is git's own data and can't be {verb} here"));
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return Err(format!("the whole worktree can't be {verb}"));
    }
    Ok(parts.join("/"))
}

/// The worktree's real path, for `check_folder_inside`.
fn real_worktree(worktree: &Path) -> Result<std::path::PathBuf, String> {
    worktree.canonicalize().map_err(|e| format!("Couldn't read the worktree: {e}"))
}

/// Refuse `rel` (a plain repo-relative path) if the folder it's in leads out
/// of the worktree (`root`, its real path) through a symbolic link, as
/// moving or trashing it would then change something outside. For a path
/// whose folders don't exist yet, the nearest one that does is checked.
fn check_folder_inside(worktree: &Path, root: &Path, rel: &str) -> Result<(), String> {
    let mut dir = worktree.join(rel);
    dir.pop();
    while dir != worktree && dir.symlink_metadata().is_err() && dir.pop() {}
    let real = dir.canonicalize().map_err(|e| format!("Couldn't read {rel}: {e}"))?;
    if !real.starts_with(root) {
        return Err(format!("{rel} is outside the worktree (through a symbolic link)"));
    }
    Ok(())
}

/// `delete_paths`, with `remove` doing the removing (tests delete outright,
/// rather than filling the trash).
fn delete_paths_with(
    worktree: &Path,
    paths: &[String],
    remove: impl FnOnce(&[std::path::PathBuf]) -> Result<(), String>,
) -> Result<usize, String> {
    let mut rel: Vec<String> = Vec::new();
    let mut root = None;
    for p in paths {
        let p = plain_path(p, "deleted")?;
        if worktree.join(&p).symlink_metadata().is_err() {
            continue;
        }
        // The trash resolves the folder a path is in, following links, so a
        // symlinked folder on the way would send what it points at instead.
        let root = match &root {
            Some(r) => r,
            None => root.insert(real_worktree(worktree)?),
        };
        check_folder_inside(worktree, root, &p)?;
        rel.push(p);
    }
    let rel: Vec<&str> = rel.iter().map(String::as_str).collect();
    if rel.is_empty() {
        return Err(if paths.len() == 1 {
            format!("{} no longer exists", paths[0])
        } else {
            "they no longer exist".into()
        });
    }

    // Read what the index has before the files go; unstage it after, so a
    // failed move changes nothing.
    let literal = [("GIT_LITERAL_PATHSPECS", "1")];
    let list = |args: &[&str]| -> Result<std::collections::HashSet<String>, String> {
        let mut found = std::collections::HashSet::new();
        for chunk in rel.chunks(200) {
            let mut a = args.to_vec();
            a.push("--");
            a.extend(chunk.iter().copied());
            let out = run_with(worktree, &a, &literal, None)?;
            found.extend(String::from_utf8_lossy(&out).split('\0').filter(|n| !n.is_empty()).map(String::from));
        }
        Ok(found)
    };
    let staged = list(&["ls-files", "-z"])?;
    let in_head = if crate::git::has_head(worktree) {
        list(&["ls-tree", "-r", "--name-only", "-z", "HEAD"])?
    } else {
        Default::default()
    };
    let fresh: Vec<&str> = staged.iter().filter(|p| !in_head.contains(*p)).map(String::as_str).collect();
    // Tracked files with staged edits go back to HEAD's version in the index,
    // or the next commit would bring the edited file back.
    let edited =
        if in_head.is_empty() { Default::default() } else { list(&["diff", "--cached", "--name-only", "-z", "HEAD"])? };
    let edited: Vec<&str> = edited.iter().filter(|p| in_head.contains(*p)).map(String::as_str).collect();

    let abs: Vec<_> = rel.iter().map(|p| worktree.join(p)).collect();
    remove(&abs)?;
    for chunk in fresh.chunks(200) {
        let mut args = vec!["rm", "--cached", "-q", "--ignore-unmatch", "--"];
        args.extend(chunk.iter().copied());
        let _ = run_with(worktree, &args, &literal, None);
    }
    for chunk in edited.chunks(200) {
        let mut args = vec!["reset", "-q", "HEAD", "--"];
        args.extend(chunk.iter().copied());
        let _ = run_with(worktree, &args, &literal, None);
    }
    Ok(rel.len())
}

// ---------------------------------------------------------------------------
// Rename
// ---------------------------------------------------------------------------

/// Rename or move a file or folder to `new_path` (repo-relative), creating
/// any folders it needs. Paths git knows about go through `git mv`, so the
/// index follows (and a folder's untracked files move with it); anything
/// else is moved on disk. A change of case only works on case-insensitive
/// file systems too. Returns the new path.
pub fn rename_path(worktree: &Path, path: &str, new_path: &str) -> Result<String, String> {
    let path = &plain_path(path, "moved")?;
    // Either separator, as people type paths on Windows.
    let to = new_path.trim().replace('\\', "/");
    let to = to.trim_matches('/');
    if to.is_empty() {
        return Err("enter a name".into());
    }
    if to.split('/').any(|s| s.is_empty() || s == "." || s == "..") || check_rel(to).is_err() {
        return Err(format!("“{to}” isn't a valid path inside the repository"));
    }
    plain_path(to, "moved")?;
    if to == path {
        return Ok(to.to_string());
    }
    if to.starts_with(&format!("{path}/")) {
        return Err(format!("can't move {path} into itself"));
    }
    let src = worktree.join(path);
    if src.symlink_metadata().is_err() {
        return Err(format!("{path} no longer exists"));
    }
    // Neither end may be reached through a symbolic link that leads out of
    // the worktree, or the move would take a file from outside, or put one there.
    let root = real_worktree(worktree)?;
    check_folder_inside(worktree, &root, path)?;
    check_folder_inside(worktree, &root, to)?;
    let dest = worktree.join(to);
    let (to_dir, to_name) = to.rsplit_once('/').map_or(("", to), |(d, n)| (d, n));
    // On a case-insensitive file system the new path "exists" when only its
    // case differs, so look for an entry with exactly that name instead.
    let exact = std::fs::read_dir(worktree.join(to_dir))
        .map(|rd| rd.flatten().any(|e| e.file_name() == to_name))
        .unwrap_or(false);
    let case_only = to.to_lowercase() == path.to_lowercase();
    if exact || (!case_only && dest.symlink_metadata().is_ok()) {
        return Err(format!("{to} already exists"));
    }

    // Make the folders it goes into, and remove them again if the move fails.
    let mut made = Vec::new();
    let mut dir = dest.parent();
    while let Some(d) = dir.filter(|d| *d != worktree && d.symlink_metadata().is_err()) {
        made.push(d.to_path_buf());
        dir = d.parent();
    }
    if let Some(top) = made.first() {
        std::fs::create_dir_all(top).map_err(|e| format!("couldn't create {to_dir}: {e}"))?;
    }

    let literal = [("GIT_LITERAL_PATHSPECS", "1")];
    let result = run_with(worktree, &["ls-files", "-z", "--", path], &literal, None).and_then(|tracked| {
        if tracked.is_empty() {
            std::fs::rename(&src, &dest).map_err(|e| format!("couldn't move {path}: {e}"))
        } else if case_only {
            // On a case-insensitive file system git takes the new name for the
            // folder itself and tries to move it inside itself ("Invalid
            // argument"), so go through a temporary name.
            let tmp = (0..100)
                .map(|i| format!("{path}.gyttrium-rename-{i}"))
                .find(|t| worktree.join(t).symlink_metadata().is_err())
                .ok_or_else(|| format!("couldn't rename {path}"))?;
            run(worktree, &["mv", "--", path, &tmp])?;
            run(worktree, &["mv", "--", &tmp, to]).map(|_| ()).inspect_err(|_| {
                let _ = run(worktree, &["mv", "--", &tmp, path]);
            })
        } else {
            run(worktree, &["mv", "--", path, to]).map(|_| ())
        }
    });
    if let Err(e) = result {
        for d in &made {
            let _ = std::fs::remove_dir(d);
        }
        return Err(e);
    }
    Ok(to.to_string())
}

// ---------------------------------------------------------------------------
// Commit
// ---------------------------------------------------------------------------

/// Who a commit made here would be by, as "Name <email>": what git itself
/// works out, from any config (global, the repo's, conditional includes) or
/// the environment. Errs, with git's own message, when it can't tell.
pub fn commit_identity(worktree: &Path) -> Result<String, String> {
    let ident = run_str(worktree, &["var", "GIT_AUTHOR_IDENT"])?;
    // "Name <email> 1700000000 +0100": drop the timestamp and zone.
    let ident = ident.trim();
    let mut parts = ident.rsplitn(3, ' ');
    let (_, _, who) = (parts.next(), parts.next(), parts.next());
    Ok(who.unwrap_or(ident).to_string())
}

/// Commit exactly `paths` with their working-tree contents (`git commit
/// --only`), leaving anything else that's staged untouched. New files are
/// added first. With `amend` and no paths, only the message changes.
/// Hooks run as they would on the command line. Returns the new HEAD.
pub fn commit(worktree: &Path, message: &str, paths: &[String], amend: bool) -> Result<String, String> {
    if message.trim().is_empty() {
        return Err("enter a commit message".into());
    }
    if paths.is_empty() && !amend {
        return Err("select at least one file to commit".into());
    }
    for p in paths {
        check_rel(p)?;
    }
    // Pathspecs go via stdin (NUL-separated) so huge selections don't hit
    // command-line length limits (notably on Windows).
    let mut spec = Vec::new();
    for p in paths {
        spec.extend_from_slice(p.as_bytes());
        spec.push(0);
    }
    let literal = [("GIT_LITERAL_PATHSPECS", "1")];

    // Make new files known to git. Only paths that exist on disk: a deleted
    // path would be a non-matching pathspec, which makes `git add` abort.
    let mut existing = Vec::new();
    for p in paths.iter().filter(|p| worktree.join(p).exists()) {
        existing.extend_from_slice(p.as_bytes());
        existing.push(0);
    }
    if !existing.is_empty() {
        run_with(
            worktree,
            &["add", "--intent-to-add", "--pathspec-from-file=-", "--pathspec-file-nul"],
            &literal,
            Some(&existing),
        )?;
    }

    let mut args = vec!["commit", "--only", "-m", message];
    if amend {
        args.push("--amend");
    }
    if !paths.is_empty() {
        args.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
    }
    run_with(worktree, &args, &literal, (!paths.is_empty()).then_some(spec.as_slice()))?;
    Ok(run_str(worktree, &["rev-parse", "HEAD"])?.trim().to_string())
}

// ---------------------------------------------------------------------------
// Quick edit
// ---------------------------------------------------------------------------

/// Larger files are left to a real editor.
const EDIT_MAX_BYTES: usize = 5 * 1024 * 1024;

/// A working file's text, for editing in the app.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct EditableFile {
    /// The text, without a UTF-8 byte order mark.
    pub text: String,
    /// Whether the file starts with a byte order mark (put back on save).
    pub bom: bool,
    /// Identifies the file's bytes, so a save can tell if it changed on disk.
    pub version: String,
}

fn content_version(bytes: &[u8]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    format!("{:x}-{}", h.finish(), bytes.len())
}

/// The full path of an existing regular file in the worktree. Symlinks are
/// refused, since writing through one could change a file outside the repo:
/// the file itself mustn't be one, and a symlinked folder on the way mustn't
/// lead out of the worktree.
fn editable_path(worktree: &Path, path: &str) -> Result<std::path::PathBuf, String> {
    check_rel(path)?;
    let full = worktree.join(path);
    let meta = std::fs::symlink_metadata(&full).map_err(|e| format!("Couldn't read {path}: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err(format!("{path} is a symbolic link; open it in an editor instead"));
    }
    if !meta.is_file() {
        return Err(format!("{path} isn't a file"));
    }
    let root = worktree.canonicalize().map_err(|e| format!("Couldn't read the worktree: {e}"))?;
    let real = full.canonicalize().map_err(|e| format!("Couldn't read {path}: {e}"))?;
    if !real.starts_with(&root) {
        return Err(format!("{path} is outside the worktree (through a symbolic link)"));
    }
    Ok(full)
}

/// How much of a file is looked at to tell binary from text (as git does).
const BINARY_SNIFF_BYTES: usize = 8000;

fn too_large(path: &str) -> String {
    format!("{path} is too large to edit here; open it in an editor instead")
}

fn binary_file(path: &str) -> String {
    format!("{path} is a binary file")
}

fn not_utf8(path: &str) -> String {
    format!("{path} isn't UTF-8 text; open it in an editor so its encoding is kept")
}

/// The full path of a working file small enough to edit here.
fn editable_sized(worktree: &Path, path: &str) -> Result<std::path::PathBuf, String> {
    let full = editable_path(worktree, path)?;
    // Check the size before reading, so a huge file isn't read only to be refused.
    let len = std::fs::metadata(&full).map_err(|e| format!("Couldn't read {path}: {e}"))?.len();
    if len > EDIT_MAX_BYTES as u64 {
        return Err(too_large(path));
    }
    Ok(full)
}

/// Why a working file can't be quick-edited, or None if it looks like it can.
/// Cheap enough to run as a right-click menu opens: it reads only the start of
/// the file, so a file that turns out not to be UTF-8 further in is still
/// refused by [`read_text`].
pub fn edit_refusal(worktree: &Path, path: &str) -> Option<String> {
    use std::io::Read;
    let full = match editable_sized(worktree, path) {
        Ok(full) => full,
        Err(e) => return Some(e),
    };
    let mut head = Vec::with_capacity(BINARY_SNIFF_BYTES);
    let read = std::fs::File::open(&full).and_then(|f| f.take(BINARY_SNIFF_BYTES as u64).read_to_end(&mut head));
    if let Err(e) = read {
        return Some(format!("Couldn't read {path}: {e}"));
    }
    if head.contains(&0) {
        return Some(binary_file(path));
    }
    // The sample may end partway through a character; only an invalid byte counts.
    match std::str::from_utf8(&head) {
        Err(e) if e.error_len().is_some() => Some(not_utf8(path)),
        _ => None,
    }
}

/// Like [`edit_refusal`], for editing a file from commit `rev` (the latest
/// commit, shown in the history): the file on disk must still be that
/// commit's version, so editing it changes what's on screen and nothing else.
pub fn edit_refusal_at(worktree: &Path, path: &str, rev: &str) -> Option<String> {
    if rev.starts_with('-') {
        return Some(format!("Invalid revision: {rev}"));
    }
    // Compares the commit with the working copy, staged changes included.
    let literal = [("GIT_LITERAL_PATHSPECS", "1")];
    match run_with(worktree, &["diff", "--name-only", "-z", rev, "--", path], &literal, None) {
        Ok(out) if !out.is_empty() => {
            Some("This file has uncommitted changes: edit it from Uncommitted changes".to_string())
        }
        Ok(_) => edit_refusal(worktree, path),
        Err(e) => Some(e),
    }
}

/// Read a working file for editing: it must be UTF-8 text of a modest size.
pub fn read_text(worktree: &Path, path: &str) -> Result<EditableFile, String> {
    let full = editable_sized(worktree, path)?;
    let bytes = std::fs::read(&full).map_err(|e| format!("Couldn't read {path}: {e}"))?;
    if bytes.len() > EDIT_MAX_BYTES {
        return Err(too_large(path));
    }
    if bytes[..bytes.len().min(BINARY_SNIFF_BYTES)].contains(&0) {
        return Err(binary_file(path));
    }
    let version = content_version(&bytes);
    let (bom, body) = match bytes.strip_prefix(b"\xEF\xBB\xBF") {
        Some(rest) => (true, rest.to_vec()),
        None => (false, bytes),
    };
    let text = String::from_utf8(body).map_err(|_| not_utf8(path))?;
    Ok(EditableFile { text, bom, version })
}

/// Save edited text over a working file, unless it changed on disk since it
/// was read (`expected`, from [`read_text`]; None overwrites regardless).
/// The file is written in place, so its permissions stay as they were.
/// Returns the new version.
pub fn write_text(
    worktree: &Path,
    path: &str,
    text: &str,
    bom: bool,
    expected: Option<&str>,
) -> Result<String, String> {
    let full = editable_path(worktree, path)?;
    if let Some(expected) = expected {
        let current = std::fs::read(&full).map_err(|e| format!("Couldn't read {path}: {e}"))?;
        if content_version(&current) != expected {
            return Err(CHANGED_ON_DISK.to_string());
        }
    }
    let mut bytes = Vec::with_capacity(text.len() + 3);
    if bom {
        bytes.extend_from_slice(b"\xEF\xBB\xBF");
    }
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(&full, &bytes).map_err(|e| format!("Couldn't save {path}: {e}"))?;
    Ok(content_version(&bytes))
}

/// The error [`write_text`] returns when the file changed since it was read;
/// the app matches it to offer overwriting.
pub const CHANGED_ON_DISK: &str = "The file has changed on disk since it was opened.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    #[test]
    fn commit_identity_is_what_git_would_use() {
        let root = scratch_dir("commit-identity");
        init_repo(&root);
        assert_eq!(commit_identity(&root).unwrap(), "T <t@t>");
        git(&root, &["config", "user.name", "Ada Lovelace"]);
        assert_eq!(commit_identity(&root).unwrap(), "Ada Lovelace <t@t>");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn repo_icon_prefers_the_nearest_unignored_favicon() {
        let root = scratch_dir("repo-icon");
        init_repo(&root);
        assert_eq!(repo_icon(&root).unwrap(), None);
        for dir in ["web/public", "dist", "tests/fixtures", "app", "samples/site", "a/b/c/d/e"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join(".gitignore"), "dist/\n").unwrap();
        std::fs::write(root.join("dist/favicon.svg"), "<svg/>").unwrap(); // ignored: build output
        std::fs::write(root.join("tests/fixtures/favicon.png"), "png").unwrap(); // a test's, not the project's
        std::fs::write(root.join("samples/site/favicon.svg"), "<svg/>").unwrap(); // a sample app's
        std::fs::write(root.join("a/b/c/d/e/favicon.svg"), "<svg/>").unwrap(); // too deep
        std::fs::write(root.join("web/public/favicon.ico"), "ico").unwrap();
        std::fs::write(root.join("app/Favicon.PNG"), "png!").unwrap();
        let icon = repo_icon(&root).unwrap().unwrap();
        assert_eq!(icon, "data:image/png;base64,cG5nIQ=="); // app/ is nearer the root than web/public/
        std::fs::remove_file(root.join("app/Favicon.PNG")).unwrap();
        assert!(repo_icon(&root).unwrap().unwrap().starts_with("data:image/x-icon;base64,"));
    }

    #[test]
    fn path_exists_in_worktree() {
        let root = scratch_dir("path-exists");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.txt"), "a\n").unwrap();
        assert!(path_exists(&root, "src/a.txt").unwrap());
        assert!(path_exists(&root, "src/").unwrap());
        assert!(!path_exists(&root, "src/gone.txt").unwrap());
        assert!(!path_exists(&root, "").unwrap());
        assert!(path_exists(&root, "../x").is_err());
    }

    #[test]
    fn delete_files_and_folders() {
        let root = scratch_dir("delete");
        init_repo(&root);
        std::fs::create_dir_all(root.join("src/sub")).unwrap();
        std::fs::write(root.join("src/a.txt"), "a\n").unwrap();
        std::fs::write(root.join("src/sub/b.txt"), "b\n").unwrap();
        std::fs::write(root.join("[id].txt"), "id\n").unwrap();
        std::fs::write(root.join("i.txt"), "i\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "init"]);
        let remove = |abs: &[std::path::PathBuf]| -> Result<(), String> {
            for p in abs {
                if p.is_dir() {
                    std::fs::remove_dir_all(p).unwrap();
                } else {
                    std::fs::remove_file(p).unwrap();
                }
            }
            Ok(())
        };
        let del =
            |paths: &[&str]| delete_paths_with(&root, &paths.iter().map(|p| p.to_string()).collect::<Vec<_>>(), remove);

        // A tracked file is gone from disk and shows as deleted; a literal name leaves its look-alike.
        assert_eq!(del(&["[id].txt"]).unwrap(), 1);
        assert!(!root.join("[id].txt").exists() && root.join("i.txt").exists());
        assert!(git(&root, &["status", "--porcelain"]).contains(" D [id].txt"));

        // A staged new file is unstaged as well, so nothing is left of it.
        std::fs::write(root.join("src/sub/new.txt"), "n\n").unwrap();
        git(&root, &["add", "src/sub/new.txt"]);
        assert_eq!(del(&["src/sub/"]).unwrap(), 1);
        assert!(!root.join("src/sub").exists());
        let status = git(&root, &["status", "--porcelain"]);
        assert!(!status.contains("new.txt"), "{status}");
        assert!(status.contains(" D src/sub/b.txt"), "{status}");

        // A tracked file's staged edits are unstaged, so it shows as deleted, not modified.
        std::fs::write(root.join("i.txt"), "edited\n").unwrap();
        git(&root, &["add", "i.txt"]);
        assert_eq!(del(&["i.txt"]).unwrap(), 1);
        let status = git(&root, &["status", "--porcelain"]);
        assert!(status.contains(" D i.txt") && !status.contains("MD i.txt"), "{status}");

        // Missing paths are skipped among others, and an error alone.
        assert_eq!(del(&["src/a.txt", "nope.txt"]).unwrap(), 1);
        assert!(del(&["nope.txt"]).unwrap_err().contains("no longer exists"));
        // Never the worktree itself, git's data or anything outside.
        assert!(del(&[""]).is_err());
        assert!(del(&[".git"]).is_err());
        assert!(del(&[".git/config"]).is_err());
        assert!(del(&["../x"]).is_err());
        for p in
            [".", "./.", "./", ".//", "./.git", ".git\\config", ".git.", ".GIT ", ".git::$INDEX_ALLOCATION", "GIT~1"]
        {
            assert!(del(&[p]).is_err(), "{p}");
        }
        assert!(root.join(".git").exists());
        // A submodule's (or any nested) .git too.
        std::fs::create_dir_all(root.join("sub/.git")).unwrap();
        assert!(del(&["sub/.git"]).is_err());
        assert!(del(&["sub/./.git/"]).is_err());
        assert!(root.join("sub/.git").exists());
        // Spelled loosely, a path still works.
        std::fs::write(root.join("src/c.txt"), "c\n").unwrap();
        assert_eq!(del(&["./src//c.txt"]).unwrap(), 1);
        assert!(!root.join("src/c.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn delete_refuses_paths_through_symlinked_folders() {
        let root = scratch_dir("delete-link");
        init_repo(&root);
        let outside = scratch_dir("delete-link-outside");
        std::fs::write(outside.join("keep.txt"), "k\n").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("shared")).unwrap();
        std::fs::create_dir_all(root.join("dir")).unwrap();
        std::fs::write(root.join("dir/f.txt"), "f\n").unwrap();
        std::os::unix::fs::symlink(root.join("dir"), root.join("inside")).unwrap();
        let remove = |abs: &[std::path::PathBuf]| -> Result<(), String> {
            for p in abs {
                std::fs::remove_file(p).unwrap();
            }
            Ok(())
        };
        let del = |p: &str| delete_paths_with(&root, &[p.to_string()], remove);

        assert!(del("shared/keep.txt").unwrap_err().contains("outside the worktree"));
        assert!(outside.join("keep.txt").exists());
        // A link to a folder inside the repo is fine, and so is the link itself.
        assert_eq!(del("inside/f.txt").unwrap(), 1);
        assert_eq!(del("shared").unwrap(), 1);
        assert!(outside.join("keep.txt").exists());
    }

    #[test]
    fn rename_tracked_untracked_and_folders() {
        let root = scratch_dir("rename");
        std::fs::create_dir_all(root.join("src/sub")).unwrap();
        init_repo(&root);
        std::fs::write(root.join("src/a.txt"), "a\n").unwrap();
        std::fs::write(root.join("src/sub/b.txt"), "b\n").unwrap();
        std::fs::write(root.join("src/other.txt"), "o\n").unwrap();
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-qm", "first"]);
        std::fs::write(root.join("src/sub/new.txt"), "n\n").unwrap();
        std::fs::write(root.join("loose.txt"), "l\n").unwrap();
        std::fs::create_dir(root.join("empty")).unwrap();
        std::fs::write(root.join("empty/x.txt"), "x\n").unwrap();

        // A tracked file goes through git, so status shows a rename.
        assert_eq!(rename_path(&root, "src/a.txt", "src/c.txt").unwrap(), "src/c.txt");
        assert!(root.join("src/c.txt").exists() && !root.join("src/a.txt").exists());
        assert!(git(&root, &["status", "--porcelain"]).contains("R  src/a.txt -> src/c.txt"));
        // Untracked files and folders are renamed on disk.
        assert_eq!(rename_path(&root, "loose.txt", "tight.txt").unwrap(), "tight.txt");
        assert!(root.join("tight.txt").exists());
        assert_eq!(rename_path(&root, "empty", "full").unwrap(), "full");
        assert!(root.join("full/x.txt").exists());
        // A folder's untracked files move along with its tracked ones.
        assert_eq!(rename_path(&root, "src/sub", "src/deeper").unwrap(), "src/deeper");
        assert!(root.join("src/deeper/b.txt").exists() && root.join("src/deeper/new.txt").exists());
        // A change of case only.
        assert_eq!(rename_path(&root, "src/c.txt", "src/C.txt").unwrap(), "src/C.txt");
        assert!(std::fs::read_dir(root.join("src")).unwrap().flatten().any(|e| e.file_name() == "C.txt"));
        // And of a tracked folder, which git alone can't do on a case-insensitive file system.
        std::fs::create_dir(root.join("case")).unwrap();
        std::fs::write(root.join("case/k.txt"), "k\n").unwrap();
        git(&root, &["add", "case"]);
        assert_eq!(rename_path(&root, "case", "Case").unwrap(), "Case");
        assert!(std::fs::read_dir(&root).unwrap().flatten().any(|e| e.file_name() == "Case"));
        assert!(git(&root, &["ls-files"]).contains("Case/k.txt"));
        assert_eq!(rename_path(&root, "Case", "case").unwrap(), "case");

        // Moves: into new folders (made as needed), back up to the top, and
        // with Windows separators.
        assert_eq!(rename_path(&root, "src/C.txt", "docs/old\\c.md").unwrap(), "docs/old/c.md");
        assert!(git(&root, &["status", "--porcelain"]).contains("R  src/a.txt -> docs/old/c.md"));
        assert_eq!(rename_path(&root, "docs/old/c.md", "/c.md/").unwrap(), "c.md");
        assert_eq!(rename_path(&root, "src/deeper", "lib/deeper").unwrap(), "lib/deeper");
        assert!(root.join("lib/deeper/b.txt").exists() && root.join("lib/deeper/new.txt").exists());

        // Refused: taken paths, missing sources, paths outside, a folder into
        // itself, and a folder path through a file. Nothing is created for a refused move.
        assert!(rename_path(&root, "c.md", "src/other.txt").unwrap_err().contains("already exists"));
        assert!(rename_path(&root, "c.md", "../x.txt").is_err());
        assert!(rename_path(&root, "c.md", "a/./x.txt").is_err());
        assert!(rename_path(&root, "c.md", "  ").is_err());
        assert!(rename_path(&root, "nope.txt", "x.txt").unwrap_err().contains("no longer exists"));
        assert!(rename_path(&root, "../x", "y").is_err());
        assert!(rename_path(&root, "lib", "lib/inner/lib").unwrap_err().contains("into itself"));
        assert!(rename_path(&root, "c.md", "tight.txt/x/c.md").is_err());
        assert!(rename_path(&root, "nope", "made/here/nope").is_err());
        assert!(!root.join("made").exists());

        // Never git's own data, either end, however it's spelled.
        for p in [".git", "./.git", ".git/config", ".GIT.", "GIT~1", ".", "./."] {
            assert!(rename_path(&root, p, "moved").is_err(), "{p}");
        }
        for p in [".git", ".git/x.md", "sub/.git", "sub\\.git\\x.md", ".git ", ".git::$INDEX_ALLOCATION"] {
            assert!(rename_path(&root, "c.md", p).is_err(), "{p}");
        }
        assert!(root.join("c.md").exists() && root.join(".git/HEAD").exists());
        // A loosely spelled source still works.
        assert_eq!(rename_path(&root, "./c.md", "d.md").unwrap(), "d.md");
    }

    #[cfg(unix)]
    #[test]
    fn rename_refuses_paths_through_symlinked_folders() {
        let root = scratch_dir("rename-link");
        init_repo(&root);
        let outside = scratch_dir("rename-link-outside");
        std::fs::write(outside.join("theirs.txt"), "t\n").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("shared")).unwrap();
        std::fs::create_dir_all(root.join("dir")).unwrap();
        std::os::unix::fs::symlink(root.join("dir"), root.join("inside")).unwrap();
        std::fs::write(root.join("mine.txt"), "m\n").unwrap();

        // Out of, or into, a folder outside through the link: refused, nothing moves.
        assert!(rename_path(&root, "shared/theirs.txt", "theirs.txt").unwrap_err().contains("outside the worktree"));
        assert!(rename_path(&root, "mine.txt", "shared/mine.txt").unwrap_err().contains("outside the worktree"));
        assert!(rename_path(&root, "mine.txt", "shared/new/mine.txt").unwrap_err().contains("outside the worktree"));
        assert!(outside.join("theirs.txt").exists() && root.join("mine.txt").exists());
        assert!(!outside.join("mine.txt").exists() && !outside.join("new").exists());
        // A link to a folder inside the repo is fine, and so is moving the link itself.
        assert_eq!(rename_path(&root, "mine.txt", "inside/mine.txt").unwrap(), "inside/mine.txt");
        assert!(root.join("dir/mine.txt").exists());
        assert_eq!(rename_path(&root, "shared", "elsewhere").unwrap(), "elsewhere");
        assert!(outside.join("theirs.txt").exists());
    }

    #[test]
    fn history_browse_and_revert() {
        let root = scratch_dir("files");
        std::fs::create_dir_all(root.join("src/sub")).unwrap();
        init_repo(&root);
        let g = |args: &[&str]| git(&root, args);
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
        let h = path_history(&root, "HEAD", "src/renamed.cs", false, 0, 50).unwrap();
        assert_eq!(h.iter().map(|e| e.commit.subject.as_str()).collect::<Vec<_>>(), ["rename", "second", "first"]);
        assert_eq!(h[0].files[0].old_path.as_deref(), Some("src/a.cs"));
        assert_eq!(h[1].files[0].path, "src/a.cs");
        // Folder history lists changed files inside it.
        let fh = path_history(&root, "HEAD", "src", true, 0, 50).unwrap();
        assert_eq!(fh.len(), 3);
        assert_eq!(fh[2].files.len(), 2);

        // Browsing honours .gitignore and hides .git.
        std::fs::create_dir_all(root.join("out")).unwrap();
        let top: Vec<_> = list_dir(&root, "").unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(top, ["src", ".gitignore"]);
        let src: Vec<_> = list_dir(&root, "src").unwrap().into_iter().map(|e| (e.path, e.is_dir)).collect();
        assert_eq!(src, [("src/sub".to_string(), true), ("src/renamed.cs".to_string(), false)]);
        assert!(list_dir(&root, "../x").is_err());

        // Blame: each line maps to the commit that last changed it.
        let b = blame(&root, Some("HEAD"), "src/renamed.cs").unwrap();
        assert_eq!(b.text, "one\ntwo\n");
        let subj = |l: usize| b.commits[b.lines[l]].summary.clone();
        assert_eq!((subj(0), subj(1)), ("first".to_string(), "second".to_string()));
        std::fs::write(root.join("src/renamed.cs"), "one\ntwo\nthree\n").unwrap();
        let wc = blame(&root, None, "src/renamed.cs").unwrap();
        assert!(wc.commits[wc.lines[2]].uncommitted, "working-copy blame shows uncommitted lines");
        std::fs::write(root.join("src/renamed.cs"), "one\ntwo\n").unwrap();

        // Line origins: the commit that last changed each line, and where it was there, across the rename.
        let first = run_str(&root, &["rev-parse", "HEAD~2"]).unwrap().trim().to_string();
        let second = run_str(&root, &["rev-parse", "HEAD~1"]).unwrap().trim().to_string();
        let o = line_origins(
            &root,
            &run_str(&root, &["rev-parse", "HEAD"]).unwrap().trim().to_string(),
            "src/renamed.cs",
            &[2, 1, 9],
        )
        .unwrap();
        assert_eq!(o[0], Some(LineOrigin { commit: second, line: 2, path: "src/a.cs".into() }));
        assert_eq!(o[1].as_ref().map(|x| (&x.commit, x.line)), Some((&first, 1)));
        assert_eq!(o[2], None, "a line past the end has no origin, and doesn't stop the others");
        assert!(line_origins(&root, "HEAD", "src/renamed.cs", &[1]).is_err(), "only a commit's SHA");
        let missing = "0123456789abcdef0123456789abcdef01234567";
        assert!(line_origins(&root, missing, "src/renamed.cs", &[1]).is_err(), "a commit not here is an error");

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
        // Paths are literal: reverting `[id].txt` (a Next.js-style name) leaves
        // `i.txt` alone, though `[id]` as a pattern would match it. A deleted
        // tracked file comes back.
        std::fs::create_dir_all(root.join("app")).unwrap();
        std::fs::write(root.join("app/[id].txt"), "id\n").unwrap();
        std::fs::write(root.join("app/i.txt"), "i\n").unwrap();
        g(&["add", "app"]);
        g(&["commit", "-qm", "app"]);
        std::fs::write(root.join("app/[id].txt"), "changed\n").unwrap();
        std::fs::write(root.join("app/i.txt"), "changed\n").unwrap();
        assert_eq!(revert_paths(&root, &["app/[id].txt".into()]).unwrap(), 1);
        assert_eq!(std::fs::read_to_string(root.join("app/[id].txt")).unwrap(), "id\n");
        assert_eq!(std::fs::read_to_string(root.join("app/i.txt")).unwrap(), "changed\n");
        std::fs::remove_file(root.join("app/[id].txt")).unwrap();
        assert_eq!(revert_paths(&root, &["app".into()]).unwrap(), 2);
        assert_eq!(std::fs::read_to_string(root.join("app/[id].txt")).unwrap(), "id\n");
        assert_eq!(std::fs::read_to_string(root.join("app/i.txt")).unwrap(), "i\n");
        assert!(dirty_paths(&root).unwrap().is_empty());

        // Commit only the chosen files: a new file and a modification, while
        // another staged change stays staged and uncommitted.
        std::fs::write(root.join("new.txt"), "n\n").unwrap();
        std::fs::write(root.join("src/renamed.cs"), "edited\n").unwrap();
        std::fs::remove_file(root.join(".gitignore")).unwrap();
        std::fs::write(root.join("src/sub/b.cs"), "staged\n").unwrap();
        g(&["add", "src/sub/b.cs"]);
        commit(&root, "pick two", &["new.txt".into(), "src/renamed.cs".into(), ".gitignore".into()], false).unwrap();
        let show = g(&["show", "--name-only", "--format=%s", "HEAD"]);
        assert!(show.starts_with("pick two"));
        assert!(show.contains("new.txt") && show.contains("src/renamed.cs") && !show.contains("b.cs"));
        assert!(show.contains(".gitignore"), "deletions are committed too");
        let left: Vec<_> = dirty_paths(&root).unwrap().into_iter().map(|d| (d.status, d.path)).collect();
        assert_eq!(left, [("M ".to_string(), "src/sub/b.cs".to_string())]);
        // Amend with no paths only rewrites the message.
        commit(&root, "pick two (amended)", &[], true).unwrap();
        assert_eq!(g(&["log", "-1", "--format=%s"]).trim(), "pick two (amended)");
        assert!(commit(&root, "x", &[], false).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    /// The first commit in a new repo works like any other: only the chosen
    /// files go in, and the rest stay untracked.
    #[test]
    fn first_commit_in_a_new_repo() {
        let repo = scratch_dir("first-commit");
        init_repo(&repo);
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(repo.join("src/a.txt"), "a\n").unwrap();
        std::fs::write(repo.join("b.txt"), "b\n").unwrap();
        commit(&repo, "First", &["src/a.txt".into()], false).unwrap();
        assert_eq!(git(&repo, &["log", "--format=%s"]).trim(), "First");
        assert_eq!(git(&repo, &["show", "--name-only", "--format=", "HEAD"]).trim(), "src/a.txt");
        assert_eq!(git(&repo, &["status", "--porcelain"]).trim(), "?? b.txt");
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn quick_edit_reads_and_saves_text() {
        let root = scratch_dir("quick-edit");
        init_repo(&root);
        std::fs::write(root.join("a.md"), "one\r\ntwo\r\n").unwrap();
        std::fs::write(root.join("bom.txt"), b"\xEF\xBB\xBFhi\n").unwrap();
        std::fs::write(root.join("bin.dat"), b"a\0b").unwrap();
        std::fs::write(root.join("latin1.txt"), b"caf\xE9\n").unwrap();
        std::fs::create_dir_all(root.join("dir")).unwrap();

        // Text comes back as it is on disk, line endings included.
        let f = read_text(&root, "a.md").unwrap();
        assert_eq!((f.text.as_str(), f.bom), ("one\r\ntwo\r\n", false));
        let v = write_text(&root, "a.md", "one\r\nTWO\r\n", false, Some(&f.version)).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.md")).unwrap(), "one\r\nTWO\r\n");
        assert_eq!(v, read_text(&root, "a.md").unwrap().version);

        // A save over a file that changed since it was read is refused,
        // unless it's asked to overwrite.
        std::fs::write(root.join("a.md"), "someone else\n").unwrap();
        assert_eq!(write_text(&root, "a.md", "mine\n", false, Some(&v)).unwrap_err(), CHANGED_ON_DISK);
        assert_eq!(std::fs::read_to_string(root.join("a.md")).unwrap(), "someone else\n");
        write_text(&root, "a.md", "mine\n", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.md")).unwrap(), "mine\n");

        // The byte order mark is hidden from the text and kept on save.
        let b = read_text(&root, "bom.txt").unwrap();
        assert_eq!((b.text.as_str(), b.bom), ("hi\n", true));
        write_text(&root, "bom.txt", "hello\n", true, Some(&b.version)).unwrap();
        assert_eq!(std::fs::read(root.join("bom.txt")).unwrap(), b"\xEF\xBB\xBFhello\n");

        // Binary files, other encodings, folders, missing files and paths
        // outside the repo aren't edited.
        assert!(read_text(&root, "bin.dat").is_err());
        assert!(read_text(&root, "latin1.txt").is_err());
        assert!(read_text(&root, "dir").is_err());
        assert!(read_text(&root, "missing.txt").is_err());
        assert!(read_text(&root, "../x").is_err());
        assert!(write_text(&root, "missing.txt", "x", false, None).is_err());
        assert!(!root.join("missing.txt").exists(), "saving never creates files");

        // The right-click menu's check agrees, without reading whole files.
        assert_eq!(edit_refusal(&root, "a.md"), None);
        assert_eq!(edit_refusal(&root, "bom.txt"), None);
        assert_eq!(edit_refusal(&root, "bin.dat"), Some(binary_file("bin.dat")));
        assert_eq!(edit_refusal(&root, "latin1.txt"), Some(not_utf8("latin1.txt")));
        assert!(edit_refusal(&root, "dir").is_some());
        assert!(edit_refusal(&root, "missing.txt").is_some());
        // A multi-byte character cut off by the sample is still text.
        let mut long = "a".repeat(BINARY_SNIFF_BYTES - 1).into_bytes();
        long.extend_from_slice("é\n".as_bytes());
        std::fs::write(root.join("long.txt"), &long).unwrap();
        assert_eq!(edit_refusal(&root, "long.txt"), None);
        std::fs::write(root.join("big.txt"), vec![b'a'; EDIT_MAX_BYTES + 1]).unwrap();
        assert_eq!(edit_refusal(&root, "big.txt"), Some(too_large("big.txt")));

        // Images for a Markdown preview come back as data URLs; other files don't.
        std::fs::write(root.join("pic.PNG"), "png!").unwrap();
        assert_eq!(image_data_url(&root, "pic.PNG", None).unwrap(), "data:image/png;base64,cG5nIQ==");
        assert!(image_data_url(&root, "a.md", None).is_err());
        assert!(image_data_url(&root, "../pic.png", None).is_err());

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("a.md"), root.join("link.md")).unwrap();
            assert!(read_text(&root, "link.md").is_err());
            assert!(write_text(&root, "link.md", "x", false, None).is_err());

            // Nor a file reached through a symlinked folder that leads out.
            let outside = scratch_dir("quick-edit-outside");
            std::fs::write(outside.join("secret.txt"), "keep\n").unwrap();
            std::fs::write(outside.join("pic.png"), "png!").unwrap();
            std::os::unix::fs::symlink(&outside, root.join("out")).unwrap();
            assert!(read_text(&root, "out/secret.txt").is_err());
            assert!(write_text(&root, "out/secret.txt", "x", false, None).is_err());
            assert!(image_data_url(&root, "out/pic.png", None).is_err());
            assert_eq!(std::fs::read_to_string(outside.join("secret.txt")).unwrap(), "keep\n");
            let _ = std::fs::remove_dir_all(&outside);
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn markdown_preview_reads_committed_versions() {
        let root = scratch_dir("text-at");
        init_repo(&root);
        std::fs::write(root.join("README.md"), "# Old\n").unwrap();
        std::fs::write(root.join("pic.png"), "old!").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "first"]);
        let first = git(&root, &["rev-parse", "HEAD"]);
        let first = first.trim();
        std::fs::write(root.join("README.md"), "# New\n").unwrap();
        std::fs::write(root.join("pic.png"), "new!").unwrap();
        git(&root, &["commit", "-qam", "second"]);
        git(&root, &["rm", "-q", "README.md"]);
        git(&root, &["commit", "-qm", "third"]);

        assert_eq!(text_at(&root, first, "README.md").unwrap(), "# Old\n");
        assert_eq!(text_at(&root, "HEAD~1", "README.md").unwrap(), "# New\n");
        let err = text_at(&root, "HEAD", "README.md").unwrap_err();
        assert!(err.contains("isn't in HEAD"), "{err}");
        let err = text_at(&root, first, "gone.md").unwrap_err();
        assert!(err.contains(&first[..8]) && !err.contains(first), "{err}");
        assert_eq!(image_data_url(&root, "pic.png", Some(first)).unwrap(), "data:image/png;base64,b2xkIQ==");
        assert_eq!(image_data_url(&root, "pic.png", None).unwrap(), "data:image/png;base64,bmV3IQ==");

        // Never the working copy, an option, or a path out of the repo.
        assert!(text_at(&root, git::WORKTREE, "pic.png").is_err());
        assert!(text_at(&root, "--output=x", "README.md").is_err());
        assert!(text_at(&root, "HEAD", "../README.md").is_err());
        assert!(image_data_url(&root, "pic.png", Some(git::WORKTREE)).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn quick_edit_from_a_commit_needs_its_version_on_disk() {
        let root = scratch_dir("quick-edit-at");
        init_repo(&root);
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        std::fs::write(root.join("b [x].txt"), "two\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-q", "-m", "First"]);
        let head = git(&root, &["rev-parse", "HEAD"]).trim().to_string();

        // Clean files can be edited from the commit; the name is a literal path, not a pattern.
        assert_eq!(edit_refusal_at(&root, "a.txt", &head), None);
        assert_eq!(edit_refusal_at(&root, "b [x].txt", &head), None);

        // A change on disk, staged or not, means the commit's version isn't there to edit.
        std::fs::write(root.join("a.txt"), "changed\n").unwrap();
        assert!(edit_refusal_at(&root, "a.txt", &head).is_some());
        git(&root, &["add", "a.txt"]);
        assert!(edit_refusal_at(&root, "a.txt", &head).is_some());
        assert_eq!(edit_refusal_at(&root, "b [x].txt", &head), None);

        // The usual checks still apply, and a revision can't be an option.
        std::fs::write(root.join("bin.dat"), b"a\0b").unwrap();
        git(&root, &["add", "bin.dat"]);
        git(&root, &["commit", "-q", "-m", "Binary"]);
        let head = git(&root, &["rev-parse", "HEAD"]).trim().to_string();
        assert_eq!(edit_refusal_at(&root, "bin.dat", &head), Some(binary_file("bin.dat")));
        assert!(edit_refusal_at(&root, "b [x].txt", "--output=x").is_some());

        let _ = std::fs::remove_dir_all(&root);
    }
}
