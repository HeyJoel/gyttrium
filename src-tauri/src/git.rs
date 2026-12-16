//! Thin wrapper around the `git` CLI plus parsers for its output.
//!
//! We shell out to git rather than using libgit2/gix so that worktrees,
//! config, credential helpers, attributes etc. all behave exactly as they do
//! on the command line.

use crate::panics::Lock;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// Git's well-known empty tree object, used as the base for root commits.
pub const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
/// Pseudo revision meaning "the files on disk in this worktree".
pub const WORKTREE: &str = "WORKTREE";

const MAX_BLOB_BYTES: usize = 10 * 1024 * 1024;

/// The git chosen in Settings (None = find it automatically).
static OVERRIDE: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

pub fn set_binary_override(path: Option<String>) {
    *OVERRIDE.write().unwrap_or_else(|e| e.into_inner()) = path.filter(|p| !p.trim().is_empty());
}

/// The git to run: the Settings choice, else `GYTTRIUM_GIT`, else the first
/// on PATH (which includes the login shell's PATH; see `sysenv`), else a
/// well-known install location.
pub fn binary() -> String {
    if let Some(p) = OVERRIDE.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return p;
    }
    auto_binary().to_string()
}

pub fn auto_binary() -> &'static str {
    static BIN: OnceLock<String> = OnceLock::new();
    BIN.get_or_init(|| {
        if let Ok(p) = std::env::var("GYTTRIUM_GIT") {
            return p;
        }
        let direct = |p: PathBuf| {
            let p = if cfg!(windows) { direct_git_for_windows(&p).unwrap_or(p) } else { p };
            p.to_string_lossy().into_owned()
        };
        if let Some(p) = crate::sysenv::which("git") {
            return direct(p);
        }
        let known: &[&str] = if cfg!(target_os = "macos") {
            &["/opt/homebrew/bin/git", "/usr/local/bin/git", "/usr/bin/git"]
        } else if cfg!(windows) {
            &[r"C:\Program Files\Git\cmd\git.exe", r"C:\Program Files (x86)\Git\cmd\git.exe"]
        } else {
            &["/usr/bin/git", "/usr/local/bin/git"]
        };
        known.iter().find(|p| Path::new(p).exists()).map(|p| direct(PathBuf::from(p))).unwrap_or_else(|| "git".into())
    })
}

/// Git for Windows puts only `<install>\cmd\git.exe` on PATH: a launcher
/// that starts the real `<install>\mingw64\bin\git.exe` as a second process,
/// adding ~15 ms to every call. The real one sets up the same environment
/// itself (HOME, MSYSTEM, and its own bin folders on PATH, so hooks and ssh
/// are found the same way), so run it directly when it's there.
fn direct_git_for_windows(launcher: &Path) -> Option<PathBuf> {
    let is = |p: Option<&std::ffi::OsStr>, name: &str| {
        p.and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(name))
    };
    let cmd_dir = launcher.parent()?;
    if !is(launcher.file_name(), "git.exe") || !is(cmd_dir.file_name(), "cmd") {
        return None;
    }
    let install = cmd_dir.parent()?;
    // mingw64: x64 builds; clangarm64: ARM64 builds; mingw32: 32-bit builds.
    ["mingw64", "clangarm64", "mingw32"]
        .iter()
        .map(|d| install.join(d).join("bin").join("git.exe"))
        .find(|p| p.is_file())
}

/// The oldest git with everything the app uses (e.g. lock reasons in
/// `worktree list --porcelain`).
pub const MIN_VERSION: (u32, u32) = (2, 31);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitInfo {
    /// The program that runs.
    pub path: String,
    /// What automatic detection would pick.
    pub auto_path: String,
    pub version: Option<String>,
    pub too_old: bool,
    pub error: Option<String>,
}

/// Check a git binary: its version, and whether it's new enough.
pub fn info_for(path: &str) -> GitInfo {
    let mut cmd = Command::new(path);
    cmd.arg("--version").stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let (version, error) = match cmd.output() {
        Ok(o) if o.status.success() => {
            // "git version 2.47.1 (Apple Git-154)" -> "2.47.1 (Apple Git-154)"
            let v = String::from_utf8_lossy(&o.stdout).trim().trim_start_matches("git version ").to_string();
            (Some(v), None)
        }
        Ok(o) => (None, Some(String::from_utf8_lossy(&o.stderr).trim().to_string())),
        Err(e) => (None, Some(format!("couldn't run {path}: {e}"))),
    };
    let too_old = version.as_deref().and_then(parse_version).is_some_and(|v| v < MIN_VERSION);
    GitInfo { path: path.to_string(), auto_path: auto_binary().to_string(), version, too_old, error }
}

fn parse_version(v: &str) -> Option<(u32, u32)> {
    let mut it = v.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty());
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

/// A git command with the settings every invocation needs, whatever the
/// user's own config or locale:
/// - English messages (`LC_ALL=C`), since some output is parsed;
/// - no colour, and no signature checks mixed into `log` output;
/// - never prompt on a terminal (there isn't one), and no console window on Windows.
pub fn command() -> Command {
    let mut cmd = Command::new(binary());
    cmd.args(["-c", "color.ui=false", "-c", "log.showSignature=false"])
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0");
    // Tests compare file contents byte for byte; Git for Windows defaults to
    // core.autocrlf=true, which would check files out with CRLF endings.
    #[cfg(test)]
    cmd.args(["-c", "core.autocrlf=false"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// [`command`], run in `cwd`. Use this rather than `command().current_dir()`
/// for anything that may read the working tree.
///
/// In a repo with `core.fsmonitor` on, git starts a long-running
/// `fsmonitor--daemon` the first time it needs one. One started by the app
/// stays tied to it on macOS, so the Dock goes on showing Gyttrium as running
/// after it quits. So use fsmonitor only when its daemon is already running
/// (started from a terminal, say), and otherwise turn it off for the call
/// rather than start one.
pub fn command_in(cwd: &Path) -> Command {
    let mut cmd = command();
    if cfg!(target_os = "macos") && !fsmonitor_running(cwd) {
        cmd.args(["-c", "core.fsmonitor=false"]);
    }
    cmd.current_dir(cwd);
    cmd
}

/// Whether an fsmonitor daemon is watching `cwd`'s worktree. Remembered for
/// a few seconds, since nearly every git call asks.
fn fsmonitor_running(cwd: &Path) -> bool {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static SEEN: OnceLock<Mutex<HashMap<PathBuf, (bool, Instant)>>> = OnceLock::new();
    let seen = SEEN.get_or_init(Default::default);
    if let Some(&(running, at)) = seen.locked().get(cwd)
        && at.elapsed() < Duration::from_secs(10)
    {
        return running;
    }
    // Asking doesn't start one. Old gits without the daemon fail: not running.
    let running = command()
        .args(["fsmonitor--daemon", "status"])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    seen.locked().insert(cwd.to_path_buf(), (running, Instant::now()));
    running
}

/// Tidy git's error output for showing to people: drop the `fatal:` and
/// `error:` labels at the start of lines (the app shows it as an error
/// already), and add a hint to errors people can't otherwise act on, such as
/// git not being able to sign in to a remote, since the app can't show git's
/// username / passphrase prompts.
pub fn explain_error(err: String) -> String {
    let err = err
        .lines()
        .map(|l| l.strip_prefix("fatal: ").or_else(|| l.strip_prefix("error: ")).unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n");
    let e = err.to_ascii_lowercase();
    let hint = if e.contains("terminal prompts disabled")
        || e.contains("could not read username")
        || e.contains("could not read password")
    {
        Some(
            "Git needs a username and password for this remote and can't ask for them here. Set up a credential helper (e.g. Git Credential Manager, or `gh auth setup-git`), or use SSH.",
        )
    } else if e.contains("permission denied (publickey") || e.contains("host key verification failed") {
        Some(
            "SSH couldn't sign in. Make sure your key is loaded in ssh-agent (a passphrase can't be typed here) and the host is in known_hosts; try `ssh -T` with the host in a terminal.",
        )
    } else if e.contains("only differ in casing") {
        // Git keeps each ref as a file, and Windows and macOS ignore case.
        Some(
            "The remote has branches or tags whose names differ only in capitals (like v1.0 and V1.0), and this computer can't store both. Delete or rename one of them on the remote.",
        )
    } else if e.contains("filename too long") {
        Some(
            "Some paths in this repo are longer than Windows allows by default. Turn on long paths for git with `git config --global core.longpaths true`, then try again.",
        )
    } else {
        None
    };
    match hint {
        Some(h) => format!("{err}\n\n{h}"),
        None => err,
    }
}

/// Why git couldn't be started in `cwd`. A missing folder (a repo moved or
/// deleted) gives the OS's bare "No such file or directory", so say which.
pub fn spawn_error(cwd: &Path, e: std::io::Error) -> String {
    if !cwd.is_dir() {
        format!("{} doesn't exist any more. It may have been moved or deleted.", cwd.display())
    } else {
        format!("failed to run git: {e}")
    }
}

/// Run git in `cwd`, returning raw stdout bytes or stderr as the error.
pub fn run(cwd: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    run_with(cwd, args, &[], None)
}

/// Like [`run`], with extra environment variables and optional stdin.
pub fn run_with(cwd: &Path, args: &[&str], env: &[(&str, &str)], stdin: Option<&[u8]>) -> Result<Vec<u8>, String> {
    use std::io::Write;
    use std::process::Stdio;

    let mut cmd = command_in(cwd);
    cmd.args(["-c", "core.quotepath=off", "--no-pager"])
        .args(args)
        // Read-only operations shouldn't take the index lock.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .envs(env.iter().copied())
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| spawn_error(cwd, e))?;
    // Write stdin while reading stdout: a command that answers as it reads
    // (check-attr --stdin) would otherwise fill the output pipe and stop
    // reading it, and both sides would wait for ever.
    let (out, written) = std::thread::scope(|s| {
        let writer = match (stdin, child.stdin.take()) {
            (Some(input), Some(mut pipe)) => Some(s.spawn(move || pipe.write_all(input))),
            _ => None,
        };
        let out = child.wait_with_output();
        let written = writer.map_or(Ok(()), |w| w.join().unwrap_or_else(|_| Err(std::io::ErrorKind::Other.into())));
        (out, written)
    });
    let out = out.map_err(|e| e.to_string())?;
    if out.status.success() {
        // A command that stopped reading early succeeded on part of its input.
        written.map_err(|e| e.to_string())?;
        Ok(out.stdout)
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { format!("git {} failed", args.first().unwrap_or(&"")) } else { explain_error(err) })
    }
}

pub fn run_str(cwd: &Path, args: &[&str]) -> Result<String, String> {
    run(cwd, args).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Run two independent pieces of git work at the same time. Starting git
/// costs ~50 ms on Windows, and two starts overlap well; elsewhere it costs
/// next to nothing either way.
pub fn both<A: Send, B: Send>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B + Send) -> (A, B) {
    std::thread::scope(|s| {
        let other = s.spawn(b);
        let first = a();
        (first, other.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
    })
}

// ---------------------------------------------------------------------------
// Repositories & worktrees
// ---------------------------------------------------------------------------

/// Resolve any path inside a repo (or any of its worktrees) to the main
/// worktree root, which we use as the repo's identity.
pub fn resolve_repo_root(path: &Path) -> Result<PathBuf, String> {
    let common = run_str(path, &["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .map_err(|_| format!("{} is not a git repository", path.display()))?;
    let common = PathBuf::from(common.trim());
    // Non-bare: <root>/.git. Bare: the common dir is the repo itself.
    let root = if common.file_name().is_some_and(|n| n == ".git") {
        common.parent().map(Path::to_path_buf).unwrap_or(common)
    } else {
        common
    };
    Ok(canonical(&root))
}

/// The absolute, symlink-resolved form of a path, or the path itself if
/// that fails. On Windows it avoids the `\\?\` form `canonicalize` gives,
/// which git refuses.
pub(crate) fn canonical(p: &Path) -> PathBuf {
    dunce::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub path: String,
    pub head: Option<String>,
    /// Short branch name, e.g. `feature/foo`. None when detached.
    pub branch: Option<String>,
    pub detached: bool,
    pub bare: bool,
    pub locked: bool,
    /// Why it was locked (`git worktree lock --reason`), if given.
    pub lock_reason: Option<String>,
    pub prunable: bool,
    pub is_main: bool,
    /// A linked worktree in the system's temp folder, such as one a tool
    /// checked out to look at a commit. False when the repo itself is there.
    pub temporary: bool,
}

/// The system's temp folders, as given and with symlinks resolved (macOS's
/// `/tmp` is `/private/tmp`, and `$TMPDIR` is under `/var/folders`).
fn temp_roots() -> &'static [PathBuf] {
    static ROOTS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    ROOTS.get_or_init(|| {
        let mut given = vec![std::env::temp_dir()];
        if cfg!(unix) {
            given.extend([PathBuf::from("/tmp"), PathBuf::from("/var/tmp")]);
        }
        let mut roots = Vec::new();
        for p in given {
            for r in [canonical(&p), p] {
                if !roots.contains(&r) {
                    roots.push(r);
                }
            }
        }
        roots
    })
}

/// Whether `path` is inside one of `roots`. Windows paths compare without case.
fn under_any(path: &str, roots: &[PathBuf]) -> bool {
    let fold = |s: &str| if cfg!(windows) { s.to_lowercase() } else { s.to_string() };
    let path = PathBuf::from(fold(path));
    roots.iter().any(|r| path.starts_with(fold(&r.to_string_lossy())))
}

pub fn list_worktrees(repo: &Path) -> Result<Vec<Worktree>, String> {
    let out = run(repo, &["worktree", "list", "--porcelain", "-z"])?;
    let text = String::from_utf8_lossy(&out);
    let mut result = Vec::new();
    let mut cur: Option<Worktree> = None;

    // With -z, each attribute is NUL-terminated and records are separated by
    // an empty attribute (i.e. a double NUL).
    for field in text.split('\0') {
        if field.is_empty() {
            if let Some(wt) = cur.take() {
                result.push(wt);
            }
            continue;
        }
        let (key, val) = field.split_once(' ').unwrap_or((field, ""));
        if key == "worktree" {
            if let Some(wt) = cur.take() {
                result.push(wt);
            }
            cur = Some(Worktree {
                // git prints C:/x/y on Windows; match the rest of the app's C:\\x\\y.
                path: if cfg!(windows) { val.replace('/', "\\") } else { val.to_string() },
                head: None,
                branch: None,
                detached: false,
                bare: false,
                locked: false,
                lock_reason: None,
                prunable: false,
                is_main: result.is_empty(),
                temporary: false,
            });
            continue;
        }
        let Some(wt) = cur.as_mut() else { continue };
        match key {
            "HEAD" => wt.head = Some(val.to_string()),
            "branch" => wt.branch = Some(val.strip_prefix("refs/heads/").unwrap_or(val).to_string()),
            "detached" => wt.detached = true,
            "bare" => wt.bare = true,
            "locked" => {
                wt.locked = true;
                wt.lock_reason = (!val.is_empty()).then(|| val.to_string());
            }
            "prunable" => wt.prunable = true,
            _ => {}
        }
    }
    if let Some(wt) = cur.take() {
        result.push(wt);
    }
    let roots = temp_roots();
    if !result.first().is_some_and(|m| under_any(&m.path, roots)) {
        for wt in result.iter_mut().filter(|w| !w.is_main) {
            wt.temporary = under_any(&wt.path, roots);
        }
    }
    Ok(result)
}

/// Number of uncommitted changes (staged, unstaged and untracked).
pub fn status_count(worktree: &Path) -> Result<usize, String> {
    let out = run(worktree, &["status", "--porcelain=v1", "-z", "--untracked-files=normal"])?;
    // Renames take two NUL-separated entries; count entries that start with a
    // status code ("XY path").
    let text = String::from_utf8_lossy(&out);
    let mut count = 0;
    let mut skip_next = false;
    for entry in text.split('\0') {
        if skip_next {
            skip_next = false;
            continue;
        }
        if entry.len() < 3 {
            continue;
        }
        count += 1;
        let xy = &entry[..2];
        if xy.contains('R') || xy.contains('C') {
            skip_next = true;
        }
    }
    Ok(count)
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeStatus {
    /// Uncommitted changes (staged, unstaged and untracked).
    pub count: usize,
    /// Unix seconds of the most recent sign of work: the latest commit,
    /// HEAD moving (commit / checkout / reset, from the HEAD reflog), or the
    /// newest modified uncommitted file. 0 if unknown.
    pub last_activity: i64,
}

fn mtime_secs(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The worktree's own git dir: `<wt>/.git` for the main worktree, or the
/// directory named in a linked worktree's `.git` file.
pub fn worktree_git_dir(worktree: &Path) -> Option<std::path::PathBuf> {
    let dot = worktree.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = std::fs::read_to_string(&dot).ok()?;
    let dir = text.trim().strip_prefix("gitdir:")?.trim();
    let p = Path::new(dir);
    Some(if p.is_absolute() { p.to_path_buf() } else { worktree.join(p) })
}

/// Uncommitted count plus when the worktree was last worked in. Deliberately
/// ignores things like the index being touched by `git status` runs.
pub fn worktree_status(worktree: &Path) -> Result<WorktreeStatus, String> {
    let (out, commit) = both(
        || run(worktree, &["status", "--porcelain=v1", "-z", "--untracked-files=normal"]),
        || {
            run_str(worktree, &["log", "-1", "--format=%ct", "HEAD", "--"])
                .ok()
                .and_then(|s| s.trim().parse::<i64>().ok())
                .unwrap_or(0)
        },
    );
    let out = out?;
    let text = String::from_utf8_lossy(&out);
    let mut count = 0;
    let mut newest_file = 0;
    let mut skip_next = false;
    for entry in text.split('\0') {
        if skip_next {
            skip_next = false;
            continue;
        }
        if entry.len() < 4 {
            continue;
        }
        count += 1;
        let xy = &entry[..2];
        if xy.contains('R') || xy.contains('C') {
            skip_next = true;
        }
        // Deleted files have no mtime; untracked folders report their own.
        newest_file = newest_file.max(mtime_secs(&worktree.join(&entry[3..])));
    }
    let head_moved = worktree_git_dir(worktree).map(|d| mtime_secs(&d.join("logs/HEAD"))).unwrap_or(0);
    Ok(WorktreeStatus { count, last_activity: newest_file.max(commit).max(head_moved) })
}

// ---------------------------------------------------------------------------
// History
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RefLabel {
    pub name: String,
    /// "branch" | "remote" | "tag" | "head"
    pub kind: &'static str,
    /// True for the branch HEAD points at.
    pub current: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub refs: Vec<RefLabel>,
    pub subject: String,
}

pub fn parse_refs(decor: &str) -> Vec<RefLabel> {
    let mut refs = Vec::new();
    for part in decor.split(", ").map(str::trim).filter(|s| !s.is_empty()) {
        let (part, current) = match part.strip_prefix("HEAD -> ") {
            Some(rest) => (rest, true),
            None => (part, false),
        };
        let (name, kind) = if let Some(t) = part.strip_prefix("tag: ") {
            (t.strip_prefix("refs/tags/").unwrap_or(t), "tag")
        } else if let Some(b) = part.strip_prefix("refs/heads/") {
            (b, "branch")
        } else if let Some(r) = part.strip_prefix("refs/remotes/") {
            if r.ends_with("/HEAD") {
                continue; // origin/HEAD is noise
            }
            (r, "remote")
        } else if part == "HEAD" {
            ("HEAD", "head")
        } else if part.starts_with("refs/stash") {
            ("stash", "tag")
        } else {
            (part, "branch")
        };
        refs.push(RefLabel { name: name.to_string(), kind, current });
    }
    refs
}

/// Commits reachable from `rev` (any rev-list spec, e.g. `base..HEAD`).
#[cfg_attr(not(test), allow(dead_code))] // tests use it; the app calls the streaming / ordered variant
pub fn log(worktree: &Path, rev: &str, skip: usize, limit: usize) -> Result<Vec<Commit>, String> {
    log_ordered(worktree, rev, skip, limit, true)
}

/// [`log`] with control over topological ordering. `--topo-order` makes git
/// walk the whole range before printing anything, which is fine for a
/// branch's own commits but slow for a big repo's entire history; plain
/// (date) order streams, so use it for the base branch's history.
pub fn log_ordered(worktree: &Path, rev: &str, skip: usize, limit: usize, topo: bool) -> Result<Vec<Commit>, String> {
    if rev.starts_with('-') {
        return Err("invalid revision".into());
    }
    let skip_arg = format!("--skip={skip}");
    let limit_arg = format!("--max-count={limit}");
    // Default (reverse chronological) order streams; --topo-order doesn't.
    let mut args = vec!["log"];
    if topo {
        args.push("--topo-order");
    }
    args.extend([
        "--decorate=full",
        "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s%x1e",
        &skip_arg,
        &limit_arg,
        rev,
        "--",
    ]);

    let out = match run(worktree, &args) {
        Ok(o) => o,
        Err(_) if unborn(worktree, rev) => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let text = String::from_utf8_lossy(&out);
    Ok(text.split('\x1e').filter_map(|rec| parse_log_record(rec).map(|(c, _)| c)).collect())
}

/// Whether a failed `git log rev` only means there's nothing to list yet: `rev`
/// reads HEAD, and HEAD has no commit (a freshly made repo). Asked of git
/// rather than read from the error, whose wording changes between versions
/// and is the same as for a branch that doesn't exist.
fn unborn(worktree: &Path, rev: &str) -> bool {
    // `a..HEAD` and `a...HEAD` both read HEAD.
    rev.split("..").any(|part| part.trim_start_matches('.') == "HEAD") && !has_head(worktree)
}

/// One `LOG_FORMAT` record: the commit, and the message body if the format
/// included it.
fn parse_log_record(rec: &str) -> Option<(Commit, &str)> {
    let rec = rec.trim_start_matches('\n');
    if rec.is_empty() {
        return None;
    }
    let f: Vec<&str> = rec.splitn(8, '\x1f').collect();
    if f.len() < 7 {
        return None;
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
    Some((commit, f.get(7).copied().unwrap_or("")))
}

/// Does a commit match every (lower-cased) search term? A term matches the
/// message, author name or email, a ref name, or the start of the SHA.
fn commit_matches(c: &Commit, body: &str, terms: &[String]) -> bool {
    let mut hay = String::with_capacity(c.subject.len() + body.len() + 64);
    for part in [c.subject.as_str(), body, c.author.as_str(), c.email.as_str()] {
        hay.push_str(part);
        hay.push('\n');
    }
    for r in &c.refs {
        hay.push_str(&r.name);
        hay.push('\n');
    }
    let hay = hay.to_lowercase();
    terms.iter().all(|t| hay.contains(t.as_str()) || c.sha.starts_with(t.as_str()))
}

/// Like [`log_ordered`], keeping only commits that match `query` (every
/// whitespace-separated term, case-insensitively; see [`commit_matches`]).
/// `skip` and `limit` count matches. git's output is read as it streams and
/// git is stopped once the page is full, so a page near the top of a big
/// history comes back quickly.
pub fn search_log(
    worktree: &Path,
    rev: &str,
    query: &str,
    skip: usize,
    limit: usize,
    topo: bool,
) -> Result<Vec<Commit>, String> {
    use std::io::{BufRead, BufReader, Read};

    if rev.starts_with('-') {
        return Err("invalid revision".into());
    }
    let terms: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
    if terms.is_empty() {
        return log_ordered(worktree, rev, skip, limit, topo);
    }
    let mut cmd = command();
    cmd.args(["-c", "core.quotepath=off", "--no-pager", "log"]);
    if topo {
        cmd.arg("--topo-order");
    }
    cmd.args(["--decorate=full", "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s%x1f%b%x1e", rev, "--"])
        .current_dir(worktree)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| spawn_error(worktree, e))?;
    let mut stdout = BufReader::new(child.stdout.take().expect("piped stdout"));

    let mut found = Vec::new();
    let mut seen = 0;
    let mut buf = Vec::new();
    let mut full = false;
    loop {
        buf.clear();
        match stdout.read_until(0x1e, &mut buf) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        }
        let text = String::from_utf8_lossy(&buf);
        let Some((commit, body)) = parse_log_record(text.trim_end_matches('\x1e')) else {
            continue;
        };
        if !commit_matches(&commit, body, &terms) {
            continue;
        }
        seen += 1;
        if seen > skip {
            found.push(commit);
            if found.len() >= limit {
                full = true;
                break;
            }
        }
    }
    drop(stdout);
    if full {
        // Stop git walking the rest of the history.
        let _ = child.kill();
        let _ = child.wait();
        return Ok(found);
    }
    let mut err = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        return Ok(found);
    }
    if unborn(worktree, rev) {
        return Ok(Vec::new());
    }
    let err = err.trim().to_string();
    Err(if err.is_empty() { "git log failed".into() } else { explain_error(err) })
}

// ---------------------------------------------------------------------------
// Branch relationship (what a worktree's branch forked from)
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BranchInfo {
    /// The ref we compare against, e.g. `origin/main` or `main`.
    pub base: Option<String>,
    /// Where HEAD forked from `base`.
    pub merge_base: Option<String>,
    /// True when HEAD *is* the base branch (e.g. the main worktree on main).
    pub on_base: bool,
    /// Commits on HEAD that aren't on base.
    pub ahead: usize,
    /// Commits on base that aren't on HEAD.
    pub behind: usize,
}

/// Whether a full ref name (`refs/heads/main`, `refs/tags/v1`) exists.
pub fn ref_exists(dir: &Path, full_ref: &str) -> bool {
    run(dir, &["show-ref", "--verify", "-q", full_ref]).is_ok()
}

/// Whether a branch, remote branch or tag has commit `sha`. A detached
/// worktree's commit that none has is lost to garbage collection once the
/// worktree goes.
pub fn commit_on_a_ref(dir: &Path, sha: &str) -> Result<bool, String> {
    if sha.is_empty() || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("not a commit id: {sha}"));
    }
    let out = run_str(
        dir,
        &["for-each-ref", "--count=1", "--format=x", "--contains", sha, "refs/heads", "refs/remotes", "refs/tags"],
    )?;
    Ok(!out.trim().is_empty())
}

fn rev_exists(worktree: &Path, rev: &str) -> bool {
    run(worktree, &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")]).is_ok()
}

/// Commits only on `a`'s side and only on `b`'s side of `a...b`, in one call.
fn left_right(worktree: &Path, a: &str, b: &str) -> (usize, usize) {
    run_str(worktree, &["rev-list", "--left-right", "--count", &format!("{a}...{b}"), "--"])
        .ok()
        .and_then(|s| {
            let (l, r) = s.trim().split_once('\t')?;
            Some((l.parse().ok()?, r.parse().ok()?))
        })
        .unwrap_or((0, 0))
}

/// Branch names tried, in order, when `origin/HEAD` doesn't name the default.
pub(crate) const DEFAULT_NAMES: [&str; 4] = ["main", "master", "develop", "trunk"];

/// The remotes whose copy of the default branch can be a base. In a fork,
/// `upstream` is the project and `origin` is your fork (as `gh repo fork` and
/// most guides set it up), so the project's copy comes first: it's the one
/// that's up to date, and the one work gets merged into.
pub const BASE_REMOTES: [&str; 2] = [PROJECT_REMOTE, "origin"];

/// The remote that is the project, in a fork (see [`BASE_REMOTES`]).
const PROJECT_REMOTE: &str = "upstream";

/// Local and remote-tracking branches read with one `for-each-ref`, so
/// questions like "does origin/main exist?" don't each start a git process
/// (slow on Windows). It holds only the branches it was asked about, which
/// keeps it cheap in repos with thousands of remote branches.
struct RefMap {
    /// Short name (`main`, `origin/main`) to commit.
    branches: std::collections::HashMap<String, String>,
    /// Remotes seen among the branches read (`origin`).
    remotes: std::collections::HashSet<String>,
    /// What each of [`BASE_REMOTES`]' HEAD points at (`origin` → `origin/main`),
    /// in that order.
    remote_heads: Vec<(String, String)>,
}

impl RefMap {
    /// Every local and remote-tracking branch.
    fn load_all(worktree: &Path) -> Self {
        Self::load(worktree, &["refs/heads".into(), "refs/remotes".into()])
    }

    /// Only the refs matching `patterns` (`for-each-ref` patterns, such as
    /// `refs/heads/main`).
    fn load(worktree: &Path, patterns: &[String]) -> Self {
        let mut map = RefMap { branches: Default::default(), remotes: Default::default(), remote_heads: Vec::new() };
        map.add(worktree, patterns);
        map
    }

    /// Read more refs into the map.
    fn add(&mut self, worktree: &Path, patterns: &[String]) {
        let mut args = vec!["for-each-ref", "--format=%(objectname) %(refname) %(symref)"];
        args.extend(patterns.iter().map(String::as_str));
        let out = run_str(worktree, &args).unwrap_or_default();
        for line in out.lines() {
            let mut f = line.splitn(3, ' ');
            let (Some(sha), Some(name)) = (f.next(), f.next()) else { continue };
            let symref = f.next().unwrap_or("").trim();
            if let Some(b) = name.strip_prefix("refs/heads/") {
                self.branches.insert(b.to_string(), sha.to_string());
            } else if let Some(r) = name.strip_prefix("refs/remotes/") {
                if let Some((remote, _)) = r.split_once('/') {
                    self.remotes.insert(remote.to_string());
                }
                if let Some(remote) = r.strip_suffix("/HEAD").filter(|rm| BASE_REMOTES.contains(rm)) {
                    // for-each-ref leaves out an origin/HEAD whose target is
                    // gone, so the target exists, at the commit shown.
                    if let Some(target) = symref.strip_prefix("refs/remotes/") {
                        self.branches.insert(target.to_string(), sha.to_string());
                        self.remote_heads.push((remote.to_string(), target.to_string()));
                        self.remote_heads.sort_by_key(|(rm, _)| BASE_REMOTES.iter().position(|b| b == rm));
                    }
                } else if !r.ends_with("/HEAD") {
                    self.branches.insert(r.to_string(), sha.to_string());
                }
            }
        }
    }

    fn has(&self, name: &str) -> bool {
        self.branches.contains_key(name)
    }

    /// The repo's default branch name (`main`, `master`, ...).
    ///
    /// What `upstream/HEAD` or `origin/HEAD` names is preferred, but only if
    /// it still resolves: it's set at clone time and goes stale when the
    /// default branch is renamed (e.g. master → main).
    fn default_branch(&self) -> Option<String> {
        let exists = |b: &str| self.has(b) || BASE_REMOTES.iter().any(|r| self.has(&format!("{r}/{b}")));
        let named = self.remote_heads.iter().filter_map(|(r, h)| h.strip_prefix(r.as_str())?.strip_prefix('/'));
        named.chain(DEFAULT_NAMES).find(|b| exists(b)).map(String::from)
    }

    /// The copies of default branch `d` that can be a base, in order of
    /// preference: the local one, then each of [`BASE_REMOTES`]'.
    fn base_copies(&self, d: &str) -> Vec<String> {
        std::iter::once(d.to_string())
            .chain(BASE_REMOTES.iter().map(|r| format!("{r}/{d}")))
            .filter(|b| self.has(b))
            .collect()
    }

    /// Strip a remote prefix for comparing branch names (`origin/main` → `main`).
    fn local_name<'a>(&self, name: &'a str) -> &'a str {
        match name.split_once('/') {
            Some((remote, rest)) if self.remotes.contains(remote) => rest,
            _ => name,
        }
    }
}

/// Local and remote-tracking branch names (`main`, `origin/main`), for the
/// base picker. Full ref names are read and trimmed here rather than taken
/// from `%(refname:short)`, which shortens a remote's HEAD pointer to the
/// bare remote name (`upstream`) and a branch sharing a tag's name to
/// `heads/x`.
pub fn list_branches(worktree: &Path) -> Vec<String> {
    run_str(worktree, &["for-each-ref", "--format=%(refname)", "refs/heads", "refs/remotes"])
        .map(|s| {
            s.lines()
                .filter_map(|l| l.strip_prefix("refs/heads/").or_else(|| l.strip_prefix("refs/remotes/")))
                // A remote's HEAD (origin/HEAD) is a pointer, not a branch.
                .filter(|l| !l.ends_with("/HEAD"))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// Work out what HEAD should be compared against. `requested` is a
/// user-chosen base; otherwise we use the default branch, picking whichever of
/// the local, `upstream/` and `origin/` copies forked most recently (fewest
/// commits ahead), since any may be stale (in a fork, `origin`'s usually is).
#[cfg_attr(not(test), allow(dead_code))] // the app uses branch_info_at; kept for tests
pub fn branch_info(worktree: &Path, current: Option<&str>, requested: Option<&str>) -> BranchInfo {
    branch_info_at(worktree, "HEAD", current, requested)
}

/// [`branch_info`] for any revision `head` (e.g. a branch being explored
/// without a worktree), not just the checked-out HEAD.
///
/// This runs before any history can be shown, so it keeps git calls to a
/// minimum: one to read the branches involved, one to check `head` (skipped
/// when it's a branch), one per candidate base for ahead/behind (run at the
/// same time, and only once per commit when copies are at the same one), and
/// one for the merge base.
pub fn branch_info_at(worktree: &Path, head: &str, current: Option<&str>, requested: Option<&str>) -> BranchInfo {
    // The picker's branch list is fetched separately (`branch_refs`), only
    // when it's opened: listing every ref on each refresh is wasted work in
    // big repos.
    let mut info = BranchInfo { base: None, merge_base: None, on_base: false, ahead: 0, behind: 0 };
    if head.starts_with('-') {
        return info;
    }
    // Read only the branches this needs: the usual default branches (local
    // and on the base remotes), those remotes' HEADs, and whatever names were
    // passed in.
    let mut patterns: Vec<String> = BASE_REMOTES.iter().map(|r| format!("refs/remotes/{r}/HEAD")).collect();
    for d in DEFAULT_NAMES {
        patterns.push(format!("refs/heads/{d}"));
        patterns.extend(BASE_REMOTES.iter().map(|r| format!("refs/remotes/{r}/{d}")));
    }
    for name in [Some(head), current, requested].into_iter().flatten() {
        if name.is_empty() || name == "HEAD" || name.starts_with('-') {
            continue;
        }
        patterns.push(format!("refs/heads/{name}"));
        // Without a slash it can't be a remote branch, and the pattern would
        // match a whole remote of that name.
        if name.contains('/') {
            patterns.push(format!("refs/remotes/{name}"));
        }
    }
    let mut refs = RefMap::load(worktree, &patterns);
    // A remote's HEAD may name some other default (e.g. `release`); that
    // remote's copy is read with it, so read the local and other remotes' ones.
    let unusual: Vec<String> = refs
        .remote_heads
        .iter()
        .filter_map(|(r, h)| Some(h.strip_prefix(r.as_str())?.strip_prefix('/')?.to_string()))
        .filter(|d| !DEFAULT_NAMES.contains(&d.as_str()))
        .collect();
    for d in unusual {
        let more: Vec<String> = std::iter::once(format!("refs/heads/{d}"))
            .chain(BASE_REMOTES.iter().map(|r| format!("refs/remotes/{r}/{d}")))
            .filter(|p| !refs.has(p.trim_start_matches("refs/heads/").trim_start_matches("refs/remotes/")))
            .collect();
        if !more.is_empty() {
            refs.add(worktree, &more);
        }
    }
    let refs = refs;
    if !refs.has(head) && !rev_exists(worktree, head) {
        return info;
    }
    let is_current = |b: &str| current.is_some_and(|c| c == b || refs.local_name(c) == refs.local_name(b));

    let options: Vec<String> = match requested.filter(|r| !r.is_empty() && !r.starts_with('-')) {
        Some(r) if refs.has(r) || rev_exists(worktree, r) => vec![r.to_string()],
        Some(_) => Vec::new(),
        // A tag (and not a branch of the same name) is a point in history, not a line of work of its own:
        // its whole history is shown, unless a base was picked to compare it with (an earlier release).
        None if head != "HEAD" && !refs.has(head) && rev_exists(worktree, &format!("refs/tags/{head}")) => {
            return info;
        }
        None => match refs.default_branch() {
            Some(d) => {
                if is_current(&d) {
                    info.on_base = true;
                    info.base = Some(d);
                    return info;
                }
                refs.base_copies(&d)
            }
            None => return info,
        },
    };

    // (behind, ahead) for each option, counted once per distinct commit, and
    // those at the same time.
    let key = |b: &str| refs.branches.get(b).cloned().unwrap_or_else(|| b.to_string());
    let mut distinct: Vec<&str> = Vec::new();
    for o in &options {
        if !distinct.iter().any(|d| key(d) == key(o)) {
            distinct.push(o);
        }
    }
    let found: Vec<(String, (usize, usize))> = std::thread::scope(|s| {
        let jobs: Vec<_> = distinct.iter().map(|d| (key(d), s.spawn(move || left_right(worktree, d, head)))).collect();
        jobs.into_iter().map(|(k, j)| (k, j.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))).collect()
    });
    let counts: Vec<(usize, usize)> =
        options.iter().map(|o| found.iter().find(|(k, _)| *k == key(o)).map(|(_, c)| *c).unwrap_or((0, 0))).collect();
    // Pick whichever forked most recently (fewest commits ahead); the first on a tie.
    let best = options
        .into_iter()
        .zip(counts)
        .map(|(b, (behind, ahead))| (b, behind, ahead))
        .reduce(|best, o| if o.2 < best.2 { o } else { best });

    if let Some((base, behind, ahead)) = best {
        if is_current(&base) {
            info.on_base = true;
        } else if let Ok(mb) = run_str(worktree, &["merge-base", head, &base]) {
            info.merge_base = Some(mb.trim().to_string());
            info.ahead = ahead;
            info.behind = behind;
        }
        info.base = Some(base);
    }
    info
}

/// A short fingerprint of every branch, remote branch and tag (name and
/// target). It changes whenever a ref moves, so a refresh can tell that the
/// labels in the history need redrawing even though HEAD didn't move (a push
/// or fetch only moves `origin/*`).
pub fn refs_fingerprint(worktree: &Path) -> Result<String, String> {
    use std::hash::{Hash, Hasher};
    let out = run(worktree, &["for-each-ref", "--format=%(objectname) %(refname)"])?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    out.hash(&mut h);
    Ok(format!("{:016x}", h.finish()))
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BranchRef {
    /// Short name, e.g. `feature/x` or `origin/feature/x`.
    pub name: String,
    pub remote: bool,
    /// Last commit time (unix seconds) and subject, for the list.
    pub time: i64,
    pub subject: String,
    pub author: String,
    /// Fully merged into the repo's default branch.
    pub merged: bool,
    /// This is the default branch itself (e.g. main / origin/main).
    pub is_default: bool,
    /// For a local branch that still points where it was made: when it was
    /// made (unix seconds), from its reflog. Such a branch has no work of its
    /// own yet, so although `merged` (main has its commit) it isn't done
    /// with, and its age is its own, not its commit's.
    pub fresh_since: Option<i64>,
    /// The commit it points at.
    pub sha: String,
    /// A local branch's upstream: the remote, and the ref there (usually
    /// `refs/heads/<name>`; `refs/pull/<n>/head` for a fetched pull request).
    pub upstream_remote: Option<String>,
    pub upstream_ref: Option<String>,
    /// A local branch whose upstream remote branch no longer exists here: the
    /// remote deleted it and a fetch pruned it (git's "gone"), as happens
    /// when a pull request is merged.
    pub upstream_gone: bool,
}

/// When a local branch was made, if it has never moved since, read from its
/// reflog (`logs/refs/heads/<name>` in the common git dir). Renames add
/// entries but don't move it. None without a reflog (reflogs turned off, or
/// the reftable backend), which leaves the branch judged by its commit.
///
/// Also None when the reflog no longer starts at the branch's creation (expiry
/// pruned it), and for a local copy of the remote branch of the same name
/// (`git switch feature` making `feature` from `origin/feature`): that's
/// someone's existing work, so it's judged by its commit like the original.
fn fresh_since(common: &Path, name: &str, upstream_merge: Option<&str>) -> Option<i64> {
    if upstream_merge.and_then(|m| m.strip_prefix("refs/heads/")) == Some(name) {
        return None;
    }
    let log = std::fs::read_to_string(common.join("logs/refs/heads").join(name)).ok()?;
    let mut entries = log.lines().filter_map(|l| {
        // "<old> <new> <name> <<email>> <time> <tz>\t<message>"
        let (head, _) = l.split_once('\t').unwrap_or((l, ""));
        let mut f = head.split(' ');
        let (old, new) = (f.next()?, f.next()?);
        let time = head.rsplit(' ').nth(1)?.parse::<i64>().ok()?;
        Some((old, new, time))
    });
    let (old, tip, made) = entries.next()?;
    if !old.bytes().all(|b| b == b'0') {
        return None;
    }
    entries.all(|(_, new, _)| new == tip).then_some(made)
}

/// All local and remote branches, most recently committed first.
pub fn branch_refs(worktree: &Path) -> Result<Vec<BranchRef>, String> {
    // What counts as "merged": reachable from the default branch's remote
    // copies (usually more up to date than the local one), or the local one
    // if there are none. Any copy will do: in a fork either `upstream` or
    // `origin` may be the one that's behind. (`--merged` given more than once
    // means any of them.)
    let refs = RefMap::load_all(worktree);
    let default = refs.default_branch();
    let bases: Vec<String> = default
        .as_ref()
        .map(|d| {
            let copies = refs.base_copies(d);
            let remote: Vec<String> = copies.iter().filter(|b| *b != d).cloned().collect();
            if remote.is_empty() { copies } else { remote }
        })
        .unwrap_or_default();
    let merged: std::collections::HashSet<String> = if bases.is_empty() {
        Default::default()
    } else {
        let mut args: Vec<String> = vec!["for-each-ref".into()];
        args.extend(bases.iter().map(|b| format!("--merged={b}")));
        args.extend(["--format=%(refname)".into(), "refs/heads".into(), "refs/remotes".into()]);
        run_str(worktree, &args.iter().map(String::as_str).collect::<Vec<_>>())
            .map(|s| s.lines().map(String::from).collect())
            .unwrap_or_default()
    };
    let out = run_str(
        worktree,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname)%1f%(committerdate:unix)%1f%(authorname)%1f%(objectname)%1f%(upstream)%1f%(subject)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    // Upstreams from the config itself: `%(upstream)` is empty for one that isn't a remote branch,
    // such as a fetched pull request's `refs/pull/7/head`.
    let config = run_str(worktree, &["config", "--get-regexp", r"^branch\..*\.(remote|merge)$"]).unwrap_or_default();
    let upstreams: std::collections::HashMap<(&str, &str), String> = config
        .lines()
        .filter_map(|l| {
            let (key, value) = l.split_once(' ')?;
            let (branch, field) = key.strip_prefix("branch.")?.rsplit_once('.')?;
            Some(((branch, field), value.to_string()))
        })
        .collect();
    let common = run_str(worktree, &["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .map(|c| PathBuf::from(c.trim()))
        .ok();
    // `%(upstream)` names the remote branch even once it's gone, so compare
    // it with the refs that exist (git's own "[gone]" also counts ahead and
    // behind for every branch, which is slow with many).
    let existing: std::collections::HashSet<&str> = out.lines().filter_map(|l| l.split('\x1f').next()).collect();
    let mut refs = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.splitn(6, '\x1f').collect();
        if f.len() < 6 || f[0].ends_with("/HEAD") {
            continue;
        }
        let (name, remote) = if let Some(n) = f[0].strip_prefix("refs/heads/") {
            (n, false)
        } else if let Some(n) = f[0].strip_prefix("refs/remotes/") {
            (n, true)
        } else {
            continue;
        };
        let is_default = default
            .as_deref()
            .is_some_and(|d| name == d || name.split_once('/').is_some_and(|(_, rest)| remote && rest == d));
        refs.push(BranchRef {
            merged: merged.contains(f[0]) && !is_default,
            fresh_since: if remote {
                None
            } else {
                let merge = upstreams.get(&(name, "merge")).map(String::as_str);
                common.as_deref().and_then(|c| fresh_since(c, name, merge))
            },
            is_default,
            name: name.to_string(),
            remote,
            time: f[1].parse().unwrap_or(0),
            author: f[2].to_string(),
            sha: f[3].to_string(),
            upstream_remote: if remote { None } else { upstreams.get(&(name, "remote")).cloned() },
            upstream_ref: if remote { None } else { upstreams.get(&(name, "merge")).cloned() },
            upstream_gone: !remote && f[4].starts_with("refs/remotes/") && !existing.contains(f[4]),
            subject: f[5].to_string(),
        });
    }
    Ok(refs)
}

/// Whether everything `branch` changes is already on `base`, however it got
/// there (a squash or rebase merge, cherry-picks), which git's "merged" can't
/// see. Merges the branch into base in memory (`merge-tree --write-tree`,
/// which leaves the working tree and refs alone, adding only loose objects
/// that `gc` clears) and checks the result is base's
/// own tree: merging it would add nothing. A conflict, or main having since
/// reverted or rewritten the same lines, counts as not merged. This also
/// matches a local branch that's behind what was squash-merged (a reviewer's
/// suggestion committed on the site and never pulled), which comparing
/// patches would miss, and it's one merge rather than a comparison with
/// every commit on base since the branch started. None if it can't tell,
/// such as with git older than 2.38.
pub fn changes_on_base(worktree: &Path, base: &str, branch: &str) -> Result<Option<bool>, String> {
    for r in [base, branch] {
        if !r.starts_with("refs/") {
            return Err(format!("invalid ref “{r}”"));
        }
    }
    let base_tree = run_str(worktree, &["rev-parse", "--verify", "--end-of-options", &format!("{base}^{{tree}}")])?;
    let out = command_in(worktree)
        .args(["merge-tree", "--write-tree", "--no-messages", base, branch])
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| spawn_error(worktree, e))?;
    // 0: a clean merge, its tree on the first line; 1: conflicts; anything else
    // (git too old to know --write-tree, a missing ref): can't tell.
    Ok(match out.status.code() {
        Some(0) => String::from_utf8_lossy(&out.stdout).lines().next().map(|t| t.trim() == base_tree.trim()),
        Some(1) => Some(false),
        _ => None,
    })
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetails {
    pub sha: String,
    pub author: String,
    pub email: String,
    pub author_time: i64,
    pub committer: String,
    pub committer_email: String,
    pub commit_time: i64,
    pub message: String,
}

pub fn commit_details(worktree: &Path, sha: &str) -> Result<CommitDetails, String> {
    let out =
        run_str(worktree, &["show", "-s", "--format=%H%x1f%an%x1f%ae%x1f%at%x1f%cn%x1f%ce%x1f%ct%x1f%B", sha, "--"])?;
    let f: Vec<&str> = out.splitn(8, '\x1f').collect();
    if f.len() < 8 {
        return Err("unexpected git show output".into());
    }
    Ok(CommitDetails {
        sha: f[0].to_string(),
        author: f[1].to_string(),
        email: f[2].to_string(),
        author_time: f[3].parse().unwrap_or(0),
        committer: f[4].to_string(),
        committer_email: f[5].to_string(),
        commit_time: f[6].parse().unwrap_or(0),
        // Messages written on Windows may end lines with \r\n (or an old Mac's bare \r),
        // which the page would show as stray spaces; every view wants plain \n.
        message: f[7].trim_end().replace("\r\n", "\n").replace('\r', "\n"),
    })
}

// ---------------------------------------------------------------------------
// Changed files
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub old_path: Option<String>,
    /// Single letter: A M D R C T U, or "?" for untracked.
    pub status: String,
    pub additions: Option<u32>,
    pub deletions: Option<u32>,
    pub binary: bool,
}

/// Whether HEAD points at a commit (it doesn't in a repo with no commits yet).
pub fn has_head(worktree: &Path) -> bool {
    run(worktree, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok()
}

/// Files changed between `base` and `target`. `target` may be [`WORKTREE`].
///
/// Two git calls at most: one diff giving both the status letters (`--raw`)
/// and the line counts (`--numstat`), and for the worktree one `status` for
/// untracked files.
pub fn changes(worktree: &Path, base: &str, target: &str) -> Result<Vec<FileChange>, String> {
    let diff = |base: &str| {
        let mut args = vec!["diff", "--raw", "--numstat", "-z", "-M", base];
        if target != WORKTREE {
            args.push(target);
        }
        args.push("--");
        run(worktree, &args)
    };
    // For the worktree, list untracked files at the same time as the diff.
    let (out, untracked) =
        both(|| diff(base), || if target == WORKTREE { untracked_files(worktree).map(Some) } else { Ok(None) });
    let out = match out {
        Ok(o) => o,
        // A new repo has no HEAD yet: everything on disk is new.
        Err(_) if target == WORKTREE && base == "HEAD" && !has_head(worktree) => diff(EMPTY_TREE)?,
        Err(e) => return Err(e),
    };
    let mut files = parse_raw_numstat(&String::from_utf8_lossy(&out));

    if let Some(untracked) = untracked? {
        files.extend(untracked_changes(worktree, untracked));
    }

    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Parse `git diff --raw --numstat -z`: every raw entry
/// (`:modes shas STATUS\0path\0`, or `...R100\0old\0new\0` for renames and
/// copies), then every numstat entry (`add\tdel\tpath\0`, or
/// `add\tdel\t\0old\0new\0`). Binary files show `-` for both counts.
fn parse_raw_numstat(text: &str) -> Vec<FileChange> {
    let mut files: Vec<FileChange> = Vec::new();
    let mut index = std::collections::HashMap::new();
    let mut it = text.split('\0').filter(|s| !s.is_empty());
    while let Some(field) = it.next() {
        if let Some(raw) = field.strip_prefix(':') {
            let letter = raw.rsplit(' ').next().and_then(|s| s.chars().next()).unwrap_or('M');
            let (path, old_path) = if letter == 'R' || letter == 'C' {
                let old = it.next().unwrap_or_default().to_string();
                (it.next().unwrap_or_default().to_string(), Some(old))
            } else {
                (it.next().unwrap_or_default().to_string(), None)
            };
            index.insert(path.clone(), files.len());
            files.push(FileChange {
                path,
                old_path,
                status: letter.to_string(),
                additions: None,
                deletions: None,
                binary: false,
            });
        } else {
            let mut cols = field.splitn(3, '\t');
            let add = cols.next().unwrap_or("-");
            let del = cols.next().unwrap_or("-");
            let mut path = cols.next().unwrap_or("");
            if path.is_empty() {
                let _old = it.next();
                path = it.next().unwrap_or_default();
            }
            if let Some(f) = index.get(path).map(|&i| &mut files[i]) {
                f.binary = add == "-";
                f.additions = add.parse().ok();
                f.deletions = del.parse().ok();
            }
        }
    }
    files
}

/// Most bytes read to count the lines of untracked files in one refresh, all
/// together. A folder of build output that isn't ignored can hold thousands
/// of files; past this they're listed without counts.
const UNTRACKED_COUNT_BUDGET: u64 = 32 << 20;
/// Larger untracked files are listed without a count.
const UNTRACKED_COUNT_MAX_FILE: u64 = 4 << 20;

/// A counted untracked file: its size and modified time when counted, and
/// what [`count_new_lines`] found.
type CountedFile = ((u64, std::time::SystemTime), (Option<u32>, bool));

/// Untracked files as [`FileChange`]s, with line counts as a diff against
/// nothing would give. Counts are remembered per worktree, so a refresh only
/// reads files that changed since the last.
fn untracked_changes(worktree: &Path, paths: Vec<String>) -> Vec<FileChange> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Duration;
    static COUNTED: OnceLock<Mutex<HashMap<PathBuf, HashMap<String, CountedFile>>>> = OnceLock::new();
    let counted = COUNTED.get_or_init(Default::default);
    // Taken out while counting, so other worktrees don't wait; put back with
    // only the files still untracked.
    let before = counted.locked().remove(worktree).unwrap_or_default();
    let mut after = HashMap::with_capacity(paths.len());
    let undiffable = undiffable(worktree, &paths);
    let mut budget = UNTRACKED_COUNT_BUDGET;
    let changes = paths
        .into_iter()
        .map(|path| {
            let (additions, binary) = if undiffable.contains(&path) {
                (None, true)
            } else {
                let full = worktree.join(&path);
                let meta = std::fs::symlink_metadata(&full).ok();
                // A file changed in the last moment may change again without
                // its time moving on (coarse clocks): count it afresh each time.
                let stamp = meta.as_ref().and_then(|m| {
                    let t = m.modified().ok()?;
                    t.elapsed().is_ok_and(|age| age > Duration::from_secs(2)).then_some((m.len(), t))
                });
                match before.get(&path) {
                    Some(&(was, count)) if Some(was) == stamp => {
                        after.insert(path.clone(), (was, count));
                        count
                    }
                    _ => {
                        let count = meta.map_or((None, false), |m| count_new_lines(&full, &m, &mut budget));
                        // Not when the budget ran out: it may have room next time.
                        if let Some(s) = stamp
                            && count != (None, false)
                        {
                            after.insert(path.clone(), (s, count));
                        }
                        count
                    }
                }
            };
            FileChange { path, old_path: None, status: "?".into(), additions, deletions: additions.map(|_| 0), binary }
        })
        .collect();
    counted.locked().insert(worktree.to_path_buf(), after);
    changes
}

/// Which of `paths` git would show as binary because of their attributes
/// (`-diff`, or the `binary` macro), whatever their content. Empty if git
/// can't say.
fn undiffable(worktree: &Path, paths: &[String]) -> std::collections::HashSet<String> {
    if paths.is_empty() {
        return Default::default();
    }
    let input = paths.join("\0");
    let Ok(out) = run_with(worktree, &["check-attr", "-z", "--stdin", "diff"], &[], Some(input.as_bytes())) else {
        return Default::default();
    };
    // path NUL attribute NUL value NUL, for each path.
    let text = String::from_utf8_lossy(&out);
    let fields: Vec<&str> = text.split('\0').collect();
    fields.chunks_exact(3).filter(|f| f[2] == "unset").map(|f| f[0].to_string()).collect()
}

/// Lines in a new file, as `--numstat` would count its additions: the last
/// line counts even without a newline, a symlink is one line (its target),
/// and a NUL in the first 8000 bytes makes it binary (git's own test).
/// Returns `(None, false)` when the file can't be read or is over the limits,
/// taking its size from `budget`.
fn count_new_lines(path: &Path, meta: &std::fs::Metadata, budget: &mut u64) -> (Option<u32>, bool) {
    if meta.file_type().is_symlink() {
        return (Some(1), false);
    }
    let size = meta.len();
    if !meta.is_file() || size > UNTRACKED_COUNT_MAX_FILE || size > *budget {
        return (None, false);
    }
    *budget -= size;
    let Ok(bytes) = std::fs::read(path) else { return (None, false) };
    if bytes[..bytes.len().min(8000)].contains(&0) {
        return (None, true);
    }
    let newlines = bytes.iter().filter(|&&b| b == b'\n').count();
    let lines = newlines + usize::from(bytes.last().is_some_and(|&b| b != b'\n'));
    (Some(lines as u32), false)
}

/// Untracked, non-ignored files, one per file. `git status` finds these much
/// faster than `ls-files --others` (about 60 ms against 155 ms in a 30k-file
/// repo on Windows), and gives the same list. Submodules are skipped:
/// otherwise status starts git in each one to see if it's dirty, which only
/// the diff needs.
fn untracked_files(worktree: &Path) -> Result<Vec<String>, String> {
    let out = run(worktree, &["status", "--porcelain=v1", "-z", "--untracked-files=all", "--ignore-submodules=all"])?;
    let text = String::from_utf8_lossy(&out);
    let mut files = Vec::new();
    let mut it = text.split('\0');
    while let Some(entry) = it.next() {
        if entry.len() < 4 {
            continue;
        }
        let xy = &entry[..2];
        if xy == "??" {
            files.push(entry[3..].to_string());
        } else if xy.contains('R') || xy.contains('C') {
            it.next(); // a rename's original path
        }
    }
    Ok(files)
}

// ---------------------------------------------------------------------------
// File contents
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Blob {
    pub text: Option<String>,
    pub missing: bool,
    pub binary: bool,
    pub too_large: bool,
    pub size: usize,
}

fn to_blob(bytes: Vec<u8>) -> Blob {
    let size = bytes.len();
    if size > MAX_BLOB_BYTES {
        return Blob { too_large: true, size, ..Default::default() };
    }
    let sniff = &bytes[..size.min(8000)];
    if sniff.contains(&0) {
        return Blob { binary: true, size, ..Default::default() };
    }
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    Blob { text: Some(String::from_utf8_lossy(body).into_owned()), size, ..Default::default() }
}

/// Read `file` (repo-relative) at `rev`, or from disk when rev is WORKTREE.
pub fn read_blob(worktree: &Path, rev: &str, file: &str) -> Blob {
    read_blobs(worktree, &[(rev, file)]).pop().unwrap_or_default()
}

/// [`read_blob`] for several files, with at most one git call.
pub fn read_blobs(worktree: &Path, wanted: &[(&str, &str)]) -> Vec<Blob> {
    read_many(worktree, wanted)
        .into_iter()
        .map(|b| match b {
            Some(b) => to_blob(b),
            None => Blob { missing: true, ..Default::default() },
        })
        .collect()
}

/// Raw bytes of each `(rev, file)` (from disk for WORKTREE); None if missing.
/// Everything not on disk comes from one `git cat-file --batch`, since
/// starting git is the slow part (especially on Windows).
pub fn read_many(worktree: &Path, wanted: &[(&str, &str)]) -> Vec<Option<Vec<u8>>> {
    let from_git = |rev: &str| rev != WORKTREE && rev != EMPTY_TREE;
    // cat-file reads one object name per line, so a path with a newline in it
    // can't go in the batch; read those one at a time.
    let batched = |rev: &str, file: &str| from_git(rev) && !file.contains(['\n', '\r']);
    let input: String = wanted.iter().filter(|(r, f)| batched(r, f)).map(|(r, f)| format!("{r}:{f}\n")).collect();
    let mut objects = if input.is_empty() {
        Vec::new()
    } else {
        run_with(worktree, &["cat-file", "--batch"], &[], Some(input.as_bytes()))
            .map(|out| parse_cat_file_batch(&out))
            .unwrap_or_default()
    }
    .into_iter();
    wanted
        .iter()
        .map(|&(rev, file)| {
            if rev == WORKTREE {
                std::fs::read(worktree.join(file)).ok()
            } else if !from_git(rev) {
                None
            } else if batched(rev, file) {
                objects.next().flatten()
            } else {
                run(worktree, &["cat-file", "blob", &format!("{rev}:{file}")]).ok()
            }
        })
        .collect()
}

/// Split `git cat-file --batch` output into one entry per requested object:
/// `<sha> <type> <size>\n<content>\n`, or `<name> missing\n` (also
/// `ambiguous`). Anything that isn't a blob (a folder, a submodule) is None.
fn parse_cat_file_batch(out: &[u8]) -> Vec<Option<Vec<u8>>> {
    let mut result = Vec::new();
    let mut rest = out;
    while let Some(nl) = rest.iter().position(|&b| b == b'\n') {
        let header = String::from_utf8_lossy(&rest[..nl]).into_owned();
        rest = &rest[nl + 1..];
        let mut f = header.rsplitn(3, ' ');
        let (size, kind) = (f.next().and_then(|s| s.parse::<usize>().ok()), f.next());
        match (size, kind) {
            (Some(size), Some(kind)) if rest.len() >= size => {
                result.push((kind == "blob").then(|| rest[..size].to_vec()));
                rest = &rest[(size + 1).min(rest.len())..];
            }
            _ => result.push(None), // "<name> missing" / "ambiguous"
        }
    }
    result
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageSide {
    /// A data: URL the page can show directly.
    pub data_url: Option<String>,
    pub size: usize,
    pub too_large: bool,
}

const MAX_IMAGE_BYTES: usize = 25 * 1024 * 1024;

/// One side of an image diff, from its bytes (see [`read_many`]).
pub fn image_side(bytes: Option<Vec<u8>>, file: &str) -> ImageSide {
    use base64::Engine;
    let Some(bytes) = bytes else {
        return ImageSide { data_url: None, size: 0, too_large: false };
    };
    if bytes.len() > MAX_IMAGE_BYTES {
        return ImageSide { data_url: None, size: bytes.len(), too_large: true };
    }
    let ext = file.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    ImageSide { data_url: Some(format!("data:{mime};base64,{b64}")), size: bytes.len(), too_large: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    #[test]
    fn commit_only_in_a_detached_worktree() {
        let root = scratch_dir("on-a-ref");
        let repo = root.join("repo");
        init_repo(&repo);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
        let main_sha = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        let wt = root.join("wt");
        git(&repo, &["worktree", "add", "-q", "--detach", wt.to_str().unwrap()]);
        git(&wt, &["commit", "-q", "--allow-empty", "-m", "loose"]);
        let loose = git(&wt, &["rev-parse", "HEAD"]).trim().to_string();
        assert!(commit_on_a_ref(&repo, &main_sha).unwrap());
        assert!(!commit_on_a_ref(&repo, &loose).unwrap());
        git(&repo, &["tag", "keep", &loose]);
        assert!(commit_on_a_ref(&repo, &loose).unwrap());
        assert!(commit_on_a_ref(&repo, "--all").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn temp_folder_paths() {
        let root = if cfg!(windows) { "C:\\Users\\me\\AppData\\Local\\Temp" } else { "/private/tmp" };
        let roots = [PathBuf::from(root)];
        let inside = format!("{root}{}wt", std::path::MAIN_SEPARATOR);
        assert!(under_any(&inside, &roots));
        assert!(!under_any(&format!("{root}x{}wt", std::path::MAIN_SEPARATOR), &roots), "a sibling isn't inside");
        assert!(!under_any(if cfg!(windows) { "C:\\dev\\wt" } else { "/Users/me/wt" }, &roots));
        if cfg!(windows) {
            assert!(under_any(&inside.to_uppercase(), &roots));
        }
        assert!(under_any(&canonical(&std::env::temp_dir()).join("x").to_string_lossy(), temp_roots()));
    }

    /// Squash-merged branches have all their changes on main, though git
    /// doesn't count them merged; unfinished or since-reverted ones don't.
    #[test]
    fn changes_already_on_base() {
        let root = scratch_dir("onbase");
        let repo = root.join("repo");
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);
        let write = |name: &str, text: &str| std::fs::write(repo.join(name), text).unwrap();
        write("a.txt", "one\n");
        g(&["add", "-A"]);
        g(&["commit", "-qm", "start"]);
        let branch = |name: &str, files: &[(&str, &str)]| {
            g(&["switch", "-qc", name, "main"]);
            for (f, t) in files {
                write(f, t);
                g(&["add", "-A"]);
                g(&["commit", "-qm", f]);
            }
            g(&["switch", "-q", "main"]);
        };
        let squash = |name: &str| {
            g(&["merge", "-q", "--squash", name]);
            g(&["commit", "-qm", &format!("squash {name}")]);
        };
        let check = |name: &str| changes_on_base(&repo, "refs/heads/main", &format!("refs/heads/{name}")).unwrap();

        // Squash-merged, in two commits.
        branch("squashed", &[("b.txt", "b\n"), ("c.txt", "c\n")]);
        squash("squashed");
        // The local branch is behind what was squashed: a later commit (made on
        // the site, say) went into the squash, but not into this branch.
        branch("behind", &[("d.txt", "d\n")]);
        g(&["switch", "-qc", "behind-remote", "behind"]);
        write("e.txt", "e\n");
        g(&["add", "-A"]);
        g(&["commit", "-qm", "suggestion"]);
        g(&["switch", "-q", "main"]);
        squash("behind-remote");
        // Unfinished work.
        branch("open", &[("f.txt", "f\n")]);
        // Squash-merged, then reverted on main: merging it again would bring it back.
        branch("reverted", &[("g.txt", "g\n")]);
        squash("reverted");
        g(&["rm", "-q", "g.txt"]);
        g(&["commit", "-qm", "revert g"]);
        // More work on main since doesn't matter.
        write("a.txt", "two\n");
        g(&["commit", "-qam", "later"]);

        assert_eq!(check("squashed"), Some(true));
        assert_eq!(check("behind"), Some(true));
        assert_eq!(check("open"), Some(false));
        assert_eq!(check("reverted"), Some(false));
        assert!(changes_on_base(&repo, "main", "refs/heads/open").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A repo whose folder has gone says so, rather than the OS's bare error.
    #[test]
    fn missing_folder() {
        let root = scratch_dir("missing");
        let gone = root.join("gone");
        let err = run_str(&gone, &["status"]).unwrap_err();
        assert!(err.contains("gone doesn't exist any more"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn versions() {
        assert_eq!(parse_version("2.47.1 (Apple Git-154)"), Some((2, 47)));
        assert_eq!(parse_version("2.45.2.windows.1"), Some((2, 45)));
        assert!(parse_version("2.25.1").unwrap() < MIN_VERSION);
        assert!(info_for(auto_binary()).version.is_some());
        assert!(info_for("/no/such/git").error.is_some());
    }

    /// A repo with fsmonitor on: the app's own status calls mustn't start
    /// the daemon (on macOS it would keep the app "running" in the Dock).
    #[cfg(target_os = "macos")]
    #[test]
    fn does_not_start_the_fsmonitor_daemon() {
        let repo = canonical(&std::env::temp_dir()).join(format!("gyttrium-fsmon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();
        run(&repo, &["init", "-q"]).unwrap();
        run(&repo, &["config", "core.fsmonitor", "true"]).unwrap();
        std::fs::write(repo.join("a.txt"), "a").unwrap();
        run(&repo, &["status", "--porcelain"]).unwrap();
        let daemon = || command().args(["fsmonitor--daemon", "status"]).current_dir(&repo).output().unwrap();
        let started = daemon().status.success();
        if started {
            let _ = command().args(["fsmonitor--daemon", "stop"]).current_dir(&repo).output();
        }
        let _ = std::fs::remove_dir_all(&repo);
        assert!(!started, "git status started an fsmonitor daemon");
    }

    #[test]
    fn finds_the_real_git_behind_the_windows_launcher() {
        let root = std::env::temp_dir().join(format!("gyttrium-gitexe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let launcher = root.join("Git").join("cmd").join("git.exe");
        std::fs::create_dir_all(launcher.parent().unwrap()).unwrap();
        std::fs::write(&launcher, "").unwrap();
        // No real git beside it (e.g. some other layout): keep the launcher.
        assert_eq!(direct_git_for_windows(&launcher), None);
        let real = root.join("Git").join("clangarm64").join("bin").join("git.exe");
        std::fs::create_dir_all(real.parent().unwrap()).unwrap();
        std::fs::write(&real, "").unwrap();
        assert_eq!(direct_git_for_windows(&launcher), Some(real));
        let real = root.join("Git").join("mingw64").join("bin").join("git.exe");
        std::fs::create_dir_all(real.parent().unwrap()).unwrap();
        std::fs::write(&real, "").unwrap();
        assert_eq!(direct_git_for_windows(&launcher), Some(real.clone()));
        // Case doesn't matter on Windows; anything not in a `cmd` folder is left alone.
        assert_eq!(direct_git_for_windows(&root.join("Git").join("CMD").join("GIT.EXE")), Some(real.clone()));
        assert_eq!(direct_git_for_windows(&real), None);
        assert_eq!(direct_git_for_windows(&root.join("scoop").join("shims").join("git.exe")), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn explains_windows_errors() {
        let casing = explain_error(
            "error: You're on a case-insensitive filesystem, and the remote you are\ntrying to fetch from has references that only differ in casing.".into(),
        );
        assert!(casing.contains("differ only in capitals"), "{casing}");
        let long = explain_error("error: unable to create file a/b/c.js: Filename too long".into());
        assert!(long.contains("core.longpaths true"), "{long}");
        assert_eq!(explain_error("fatal: something else".into()), "something else");
        // Only the label at the start of a line goes.
        assert_eq!(
            explain_error("error: cannot lock ref\nfatal: not an error: really".into()),
            "cannot lock ref\nnot an error: really"
        );
    }

    #[test]
    fn runs_both_and_keeps_order() {
        let here = Path::new(".");
        let (a, b) =
            both(|| run_str(here, &["--version"]), || run_str(here, &["rev-parse", "--verify", "-q", "no-such-ref-x"]));
        assert!(a.unwrap().starts_with("git version"));
        assert!(b.is_err());
    }

    #[test]
    fn parses_decorations() {
        let r = parse_refs(
            "HEAD -> refs/heads/main, refs/remotes/origin/main, refs/remotes/origin/HEAD, tag: refs/tags/v1.0",
        );
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].name, "main");
        assert!(r[0].current);
        assert_eq!(r[1].kind, "remote");
        assert_eq!(r[2].kind, "tag");
        assert_eq!(r[2].name, "v1.0");
    }

    #[test]
    fn parses_cat_file_batch() {
        let out =
            b"aaa blob 3\none\nHEAD:gone.txt missing\nbbb tree 30\n012345678901234567890123456789\nccc blob 0\n\n";
        let r = parse_cat_file_batch(out);
        assert_eq!(r, vec![Some(b"one".to_vec()), None, None, Some(Vec::new())]);
    }

    /// Both sides of a diff come from one `cat-file --batch`, whatever mix of
    /// commit, disk, folder, missing and empty-tree reads is asked for.
    #[test]
    fn reads_blobs_in_one_batch() {
        let repo = scratch_dir("blobs");
        std::fs::create_dir_all(repo.join("dir")).unwrap();
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        std::fs::write(repo.join("img.bin"), b"\0\x01\x02").unwrap();
        std::fs::write(repo.join("dir/x.txt"), "x\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "first"]);
        std::fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();

        let b = read_blobs(
            &repo,
            &[
                ("HEAD", "a.txt"),
                (WORKTREE, "a.txt"),
                ("HEAD", "dir"),
                ("HEAD", "nope.txt"),
                (EMPTY_TREE, "a.txt"),
                ("HEAD", "img.bin"),
            ],
        );
        assert_eq!(b[0].text.as_deref(), Some("one\n"));
        assert_eq!(b[1].text.as_deref(), Some("one\ntwo\n"));
        assert!(b[2].missing && b[3].missing && b[4].missing);
        assert!(b[5].binary && b[5].size == 3);
        let _ = std::fs::remove_dir_all(&repo);
    }

    /// End-to-end check of the git plumbing against a throwaway repo with a
    /// merge, a rename, a linked worktree and uncommitted changes.
    #[test]
    fn refs_fingerprint_tracks_ref_moves() {
        let root = scratch_dir("refs");
        init_repo(&root);
        let g = |args: &[&str]| git(&root, args);
        g(&["commit", "-q", "--allow-empty", "-m", "one"]);
        let one = g(&["rev-parse", "HEAD"]).trim().to_string();
        g(&["update-ref", "refs/remotes/origin/main", &one]);
        g(&["commit", "-q", "--allow-empty", "-m", "two"]);
        let two = g(&["rev-parse", "HEAD"]).trim().to_string();

        let before = refs_fingerprint(&root).unwrap();
        assert_eq!(refs_fingerprint(&root).unwrap(), before);
        // What a push does: only the remote-tracking ref moves.
        g(&["update-ref", "refs/remotes/origin/main", &two]);
        let pushed = refs_fingerprint(&root).unwrap();
        assert_ne!(pushed, before);
        g(&["tag", "v1"]);
        assert_ne!(refs_fingerprint(&root).unwrap(), pushed);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_raw_numstat() {
        let out = ":000000 100644 0000000 8ba3a16 A\0added.txt\0:100644 100644 88768ef 0000000 M\0b.bin\0\
                   :100644 100644 b566061 b566061 R100\0old.txt\0new name.txt\0\
                   1\t0\tadded.txt\0-\t-\tb.bin\0\
                   0\t0\t\0old.txt\0new name.txt\0";
        let f = parse_raw_numstat(out);
        assert_eq!(f.len(), 3);
        assert_eq!(
            (f[0].path.as_str(), f[0].status.as_str(), f[0].additions, f[0].deletions),
            ("added.txt", "A", Some(1), Some(0))
        );
        assert!(f[1].binary && f[1].additions.is_none());
        assert_eq!(
            (f[2].path.as_str(), f[2].old_path.as_deref(), f[2].status.as_str()),
            ("new name.txt", Some("old.txt"), "R")
        );
        assert_eq!(f[2].additions, Some(0));
    }

    /// A repo with no commits yet has an empty history, not an error. A
    /// branch that doesn't exist is still an error (the app says it's gone).
    #[test]
    fn log_of_unborn_head() {
        let repo = scratch_dir("unborn");
        init_repo(&repo);
        assert!(log(&repo, "HEAD", 0, 50).unwrap().is_empty());
        assert!(search_log(&repo, "HEAD", "x", 0, 50, true).unwrap().is_empty());
        assert!(log(&repo, "main..HEAD", 0, 50).unwrap().is_empty());
        assert!(log(&repo, "main...HEAD", 0, 50).unwrap().is_empty());
        assert!(log(&repo, "no-such-branch", 0, 50).is_err());
        assert!(search_log(&repo, "no-such-branch", "x", 0, 50, true).is_err());

        git(&repo, &["commit", "-q", "--allow-empty", "-m", "first"]);
        assert_eq!(log(&repo, "HEAD", 0, 50).unwrap().len(), 1);
        assert!(log(&repo, "no-such-branch", 0, 50).is_err());
        let _ = std::fs::remove_dir_all(&repo);
    }

    /// Changed files come from one combined diff, plus `status` for untracked
    /// files in the worktree.
    #[test]
    fn changes_from_one_diff() {
        let repo = scratch_dir("changes");
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);

        // An unborn HEAD: everything on disk is new, nothing fails.
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        let fresh = changes(&repo, "HEAD", WORKTREE).unwrap();
        assert_eq!(fresh.len(), 1);
        assert_eq!((fresh[0].path.as_str(), fresh[0].status.as_str()), ("a.txt", "?"));

        std::fs::write(repo.join("img.bin"), b"\0\x01\x02").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "first"]);
        // A binary change, an edit, and untracked files (one in a new folder,
        // with a space), plus an ignored one that must not show.
        std::fs::write(repo.join("img.bin"), b"\0\x01\x03").unwrap();
        std::fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::create_dir_all(repo.join("new dir")).unwrap();
        std::fs::write(repo.join("new dir/n.txt"), "n\n").unwrap();
        std::fs::write(repo.join(".gitignore"), "*.log\n").unwrap();
        std::fs::write(repo.join("debug.log"), "noise\n").unwrap();
        let dirty = changes(&repo, "HEAD", WORKTREE).unwrap();
        let st: Vec<_> = dirty.iter().map(|f| (f.path.as_str(), f.status.as_str())).collect();
        assert_eq!(st, vec![(".gitignore", "?"), ("a.txt", "M"), ("img.bin", "M"), ("new dir/n.txt", "?")]);
        assert_eq!((dirty[1].additions, dirty[1].deletions), (Some(1), Some(0)));
        assert!(dirty[2].binary);
        // Untracked files count their lines as additions, as a diff against nothing would.
        assert_eq!((dirty[0].additions, dirty[0].deletions), (Some(1), Some(0)));
        assert_eq!(dirty[3].additions, Some(1));
        std::fs::write(repo.join("no-newline.txt"), "a\nb").unwrap();
        std::fs::write(repo.join("empty.txt"), "").unwrap();
        std::fs::write(repo.join("new.bin"), b"x\0y").unwrap();
        let more = changes(&repo, "HEAD", WORKTREE).unwrap();
        let find = |p: &str| more.iter().find(|f| f.path == p).unwrap();
        assert_eq!(find("no-newline.txt").additions, Some(2));
        assert_eq!(find("empty.txt").additions, Some(0));
        assert!(find("new.bin").binary);
        assert_eq!(find("new.bin").additions, None);

        // Attributes that make git show a file as binary do the same here.
        std::fs::write(repo.join(".gitattributes"), "*.dat -diff\n*.raw binary\n").unwrap();
        std::fs::write(repo.join("x.dat"), "text\n").unwrap();
        std::fs::write(repo.join("y.raw"), "text\n").unwrap();
        let attrs = changes(&repo, "HEAD", WORKTREE).unwrap();
        let find = |p: &str| attrs.iter().find(|f| f.path == p).unwrap();
        assert!(find("x.dat").binary && find("y.raw").binary);
        assert_eq!(find("x.dat").additions, None);
        assert_eq!(find("no-newline.txt").additions, Some(2));

        // Counts are remembered while a file's size and time stay the same.
        let set = |text: &str, secs: u64| {
            std::fs::write(repo.join("kept.txt"), text).unwrap();
            let file = std::fs::File::options().write(true).open(repo.join("kept.txt")).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
        };
        let count = || {
            let files = changes(&repo, "HEAD", WORKTREE).unwrap();
            files.iter().find(|f| f.path == "kept.txt").unwrap().additions
        };
        set("a\n", 1_000_000);
        assert_eq!(count(), Some(1));
        set("b\nc\n", 1_000_000);
        assert_eq!(count(), Some(2), "a new size is counted again");
        set("\n\n\n\n", 1_000_000);
        assert_eq!(count(), Some(2), "same size and time: the remembered count");
        set("\n\n\n\n", 1_000_001);
        assert_eq!(count(), Some(4), "a new time is counted again");
        let _ = std::fs::remove_dir_all(&repo);
    }

    /// git answers check-attr while it reads, so a long list fills the output
    /// pipe before all of stdin is written: run_with must not deadlock.
    #[test]
    fn long_stdin_while_reading_stdout() {
        let repo = crate::testutil::scratch_dir("long-stdin");
        crate::testutil::init_repo(&repo);
        std::fs::write(repo.join(".gitattributes"), "*.dat -diff\n").unwrap();
        let paths: Vec<String> = (0..20_000).map(|i| format!("some/fairly/long/folder/name/file-{i}.dat")).collect();
        assert_eq!(undiffable(&repo, &paths).len(), paths.len());
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn plumbing_against_real_repo() {
        let root = scratch_dir("test");
        let repo = root.join("repo");
        init_repo(&repo);
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "first"]);
        git(&repo, &["checkout", "-qb", "side"]);
        std::fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
        git(&repo, &["commit", "-qam", "side change"]);
        git(&repo, &["checkout", "-q", "main"]);
        std::fs::write(repo.join("b.txt"), "b\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "main change"]);
        git(&repo, &["merge", "-q", "--no-ff", "side", "-m", "merge"]);
        git(&repo, &["mv", "b.txt", "c.txt"]);
        git(&repo, &["commit", "-qm", "rename"]);
        let wt = root.join("wt");
        git(&repo, &["worktree", "add", "-q", "-b", "feat", wt.to_str().unwrap()]);
        std::fs::write(wt.join("a.txt"), "changed\n").unwrap();
        std::fs::write(wt.join("new.txt"), "x\n").unwrap();

        // Resolving from the linked worktree gives the main repo root.
        assert_eq!(resolve_repo_root(&wt).unwrap(), canonical(&repo));

        let wts = list_worktrees(&repo).unwrap();
        assert_eq!(wts.len(), 2);
        assert!(wts[0].is_main);
        assert_eq!(wts[0].branch.as_deref(), Some("main"));
        assert_eq!(wts[1].branch.as_deref(), Some("feat"));
        // The repo is in the temp folder too, so its worktrees there aren't temporary.
        assert!(!wts[1].temporary);

        let commits = log(&repo, "HEAD", 0, 100).unwrap();
        assert_eq!(commits.len(), 5);
        assert_eq!(commits[0].subject, "rename");
        assert!(commits.iter().any(|c| c.parents.len() == 2));
        assert!(commits[0].refs.iter().any(|r| r.name == "main" && r.current));

        // Search: every term must match (message, author, ref or SHA prefix).
        let subjects = |q: &str, skip, limit| -> Vec<String> {
            search_log(&repo, "HEAD", q, skip, limit, true).unwrap().into_iter().map(|c| c.subject).collect()
        };
        // In the same order as the plain log.
        let changes_in_order: Vec<String> =
            commits.iter().map(|c| c.subject.clone()).filter(|s| s.ends_with(" change")).collect();
        assert_eq!(changes_in_order.len(), 2);
        assert_eq!(subjects("CHANGE", 0, 10), changes_in_order);
        assert_eq!(subjects("change side", 0, 10), vec!["side change"]);
        assert_eq!(subjects("change", 1, 10), changes_in_order[1..]);
        assert_eq!(subjects("change", 0, 1), changes_in_order[..1]);
        assert_eq!(subjects("t@t first", 0, 10), vec!["first"]);
        assert_eq!(subjects(&commits[2].sha[..7], 0, 10), vec![commits[2].subject.clone()]);
        assert_eq!(subjects("main rename", 0, 10), vec!["rename"]);
        assert!(subjects("nothing-matches-this", 0, 10).is_empty());
        assert_eq!(search_log(&repo, "HEAD", " ", 0, 100, true).unwrap().len(), 5);

        let rename = changes(&repo, &commits[0].parents[0], &commits[0].sha).unwrap();
        assert_eq!(rename.len(), 1);
        assert_eq!(rename[0].status, "R");
        assert_eq!(rename[0].old_path.as_deref(), Some("b.txt"));
        assert_eq!(rename[0].path, "c.txt");

        let root_commit = commits.last().unwrap();
        let first = changes(&repo, EMPTY_TREE, &root_commit.sha).unwrap();
        assert_eq!(first[0].status, "A");
        assert_eq!(first[0].additions, Some(1));

        assert_eq!(status_count(&wt).unwrap(), 2);
        let ws = worktree_status(&wt).unwrap();
        assert_eq!(ws.count, 2);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        assert!(now - ws.last_activity < 120, "just-edited worktree counts as active");
        let dirty = changes(&wt, "HEAD", WORKTREE).unwrap();
        let st: Vec<_> = dirty.iter().map(|f| (f.path.as_str(), f.status.as_str())).collect();
        assert_eq!(st, vec![("a.txt", "M"), ("new.txt", "?")]);

        let before = read_blob(&wt, "HEAD", "a.txt");
        let after = read_blob(&wt, WORKTREE, "a.txt");
        assert_eq!(before.text.as_deref(), Some("one\ntwo\n"));
        assert_eq!(after.text.as_deref(), Some("changed\n"));
        assert!(read_blob(&wt, "HEAD", "new.txt").missing);

        let bi = branch_info(&wt, Some("feat"), None);
        assert_eq!(bi.base.as_deref(), Some("main"));
        assert_eq!(bi.merge_base.as_deref(), Some(commits[0].sha.as_str()));
        assert_eq!(bi.ahead, 0);
        assert!(branch_info(&repo, Some("main"), None).on_base);
        assert!(list_branches(&repo).contains(&"side".to_string()));
        // Any remote's HEAD pointer is left out, not shown as a branch named after the remote,
        // and a branch sharing a tag's name keeps its own name.
        let main_sha = git(&repo, &["rev-parse", "main"]).trim().to_string();
        git(&repo, &["update-ref", "refs/remotes/upstream/main", &main_sha]);
        git(&repo, &["symbolic-ref", "refs/remotes/upstream/HEAD", "refs/remotes/upstream/main"]);
        git(&repo, &["tag", "side"]);
        let names = list_branches(&repo);
        assert!(names.contains(&"upstream/main".to_string()), "{names:?}");
        assert!(!names.iter().any(|n| n == "upstream" || n.ends_with("/HEAD")), "{names:?}");
        assert!(names.contains(&"side".to_string()) && !names.contains(&"heads/side".to_string()), "{names:?}");
        git(&repo, &["tag", "-d", "side"]);

        // A tag has no base: its whole history is shown.
        git(&repo, &["tag", "v1", "side"]);
        let tag = branch_info_at(&repo, "v1", Some("v1"), None);
        assert!(tag.base.is_none() && tag.merge_base.is_none() && !tag.on_base);
        // …unless one is picked.
        assert_eq!(branch_info_at(&repo, "v1", Some("v1"), Some("main")).base.as_deref(), Some("main"));
        git(&repo, &["tag", "-d", "v1"]);

        // Exploring a branch without a worktree: compare `side` (merged) to main.
        let side = branch_info_at(&repo, "side", Some("side"), None);
        assert_eq!(side.base.as_deref(), Some("main"));
        assert!(!side.on_base);
        assert!(branch_info_at(&repo, "main", Some("main"), None).on_base);
        let refs = branch_refs(&repo).unwrap();
        let side_ref = refs.iter().find(|r| r.name == "side" && !r.remote).unwrap();
        assert!(side_ref.merged, "side was merged into main");
        let main_ref = refs.iter().find(|r| r.name == "main").unwrap();
        assert!(main_ref.is_default && !main_ref.merged);
        assert!(side_ref.fresh_since.is_none(), "side has had commits");
        assert_eq!(side_ref.sha, git(&repo, &["rev-parse", "side"]).trim());
        // A branch's upstream, read from the config even when it isn't a remote branch (a fetched pull request).
        git(&repo, &["config", "branch.side.remote", "upstream"]);
        git(&repo, &["config", "branch.side.merge", "refs/pull/7/head"]);
        let refs = branch_refs(&repo).unwrap();
        let side_ref = refs.iter().find(|r| r.name == "side" && !r.remote).unwrap();
        assert_eq!(side_ref.upstream_remote.as_deref(), Some("upstream"));
        assert_eq!(side_ref.upstream_ref.as_deref(), Some("refs/pull/7/head"));
        assert!(refs.iter().find(|r| r.name == "upstream/main").unwrap().upstream_ref.is_none());

        // A branch just made from main has main's commit, so it counts as
        // merged, but it's fresh: made, and not moved since. A rename keeps
        // it fresh; a commit doesn't.
        git(&repo, &["branch", "new"]);
        git(&repo, &["branch", "-m", "new", "newer"]);
        let fresh = |name: &str| branch_refs(&repo).unwrap().into_iter().find(|r| r.name == name && !r.remote).unwrap();
        let newer = fresh("newer");
        assert!(newer.merged && newer.fresh_since.is_some_and(|t| t > 0), "{newer:?}");
        git(&repo, &["switch", "-q", "newer"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "work"]);
        git(&repo, &["switch", "-q", "main"]);
        assert!(fresh("newer").fresh_since.is_none());
        // A local copy of a remote branch of the same name is someone's existing
        // work, not a new branch, so a merged one can be hidden.
        git(&repo, &["update-ref", "refs/remotes/upstream/topic", &main_sha]);
        git(&repo, &["branch", "-q", "--no-track", "topic", "upstream/topic"]);
        git(&repo, &["config", "branch.topic.remote", "upstream"]);
        git(&repo, &["config", "branch.topic.merge", "refs/heads/topic"]);
        assert!(fresh("topic").fresh_since.is_none());
        // Nor does a reflog that no longer starts with the branch being made (pruned by expiry).
        git(&repo, &["branch", "-q", "--no-track", "made", "upstream/topic"]);
        assert!(fresh("made").fresh_since.is_some());
        let log = repo.join(".git/logs/refs/heads/made");
        let pruned = std::fs::read_to_string(&log).unwrap().replacen(&"0".repeat(40), &main_sha, 1);
        std::fs::write(&log, pruned).unwrap();
        assert!(fresh("made").fresh_since.is_none());

        // A stale origin/HEAD (pointing at a deleted branch) is ignored.
        git(&repo, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/master"]);
        assert_eq!(branch_info(&wt, Some("feat"), None).base.as_deref(), Some("main"));

        let d = commit_details(&repo, &commits[0].sha).unwrap();
        assert_eq!(d.message, "rename");

        // Windows and old-Mac line endings come back as \n.
        let tree = git(&repo, &["rev-parse", "HEAD^{tree}"]).trim().to_string();
        let msg = "Subject\r\n\r\nWindows line\r\nOld Mac line\rlast\r\n";
        let out = run_with(&repo, &["commit-tree", &tree, "-F", "-"], &[], Some(msg.as_bytes())).unwrap();
        let sha = String::from_utf8(out).unwrap().trim().to_string();
        let d = commit_details(&repo, &sha).unwrap();
        assert_eq!(d.message, "Subject\n\nWindows line\nOld Mac line\nlast");

        let _ = std::fs::remove_dir_all(&root);
    }

    /// The base branch is chosen from one `for-each-ref`, with ahead/behind
    /// from one `rev-list --left-right` per candidate.
    #[test]
    fn chooses_base_branch() {
        let repo = scratch_dir("base");
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);
        g(&["commit", "-q", "--allow-empty", "-m", "first"]);
        g(&["commit", "-q", "--allow-empty", "-m", "second"]);
        let second = g(&["rev-parse", "HEAD"]).trim().to_string();

        // main and origin/main differ; the branch forked from origin/main, so
        // that's the closer base (fewer commits ahead).
        g(&["update-ref", "refs/remotes/origin/main", &second]);
        g(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);
        g(&["reset", "-q", "--hard", "HEAD~1"]); // local main is one behind origin/main
        g(&["checkout", "-qb", "feat", "origin/main"]);
        g(&["commit", "-q", "--allow-empty", "-m", "feat 1"]);
        g(&["commit", "-q", "--allow-empty", "-m", "feat 2"]);
        let info = branch_info(&repo, Some("feat"), None);
        assert_eq!(info.base.as_deref(), Some("origin/main"));
        assert_eq!(info.merge_base.as_deref(), Some(second.as_str()));
        assert_eq!((info.ahead, info.behind), (2, 0));

        // A requested base is used as given. Give local main a commit of its
        // own so it's behind as well as ahead.
        let tree = g(&["rev-parse", "main^{tree}"]).trim().to_string();
        let own = g(&["commit-tree", "-p", "main", "-m", "main only", &tree]).trim().to_string();
        g(&["update-ref", "refs/heads/main", &own]);
        let info = branch_info(&repo, Some("feat"), Some("main"));
        assert_eq!(info.base.as_deref(), Some("main"));
        assert_eq!((info.ahead, info.behind), (3, 1));

        // Being on the default branch, or on its origin copy, counts as on base.
        assert!(branch_info_at(&repo, "origin/main", Some("origin/main"), None).on_base);
        assert!(branch_info_at(&repo, "main", Some("main"), None).on_base);
        // An unknown requested base gives no base rather than an error.
        assert!(branch_info(&repo, Some("feat"), Some("no-such-branch")).base.is_none());

        // main and origin/main on the same commit: counted once, and the
        // local copy wins the tie.
        g(&["update-ref", "refs/heads/main", &second]);
        let info = branch_info(&repo, Some("feat"), None);
        assert_eq!(info.base.as_deref(), Some("main"));
        assert_eq!((info.ahead, info.behind), (2, 0));

        // origin/HEAD naming a default outside the usual names: its local copy
        // is read too, and here it's the closer base.
        let first = g(&["rev-parse", &format!("{second}~1")]).trim().to_string();
        g(&["update-ref", "refs/remotes/origin/release", &first]);
        g(&["update-ref", "refs/heads/release", &second]);
        g(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/release"]);
        let info = branch_info(&repo, Some("feat"), None);
        assert_eq!(info.base.as_deref(), Some("release"));
        assert_eq!((info.ahead, info.behind), (2, 0));
        // A stale origin/HEAD falls back to the usual names.
        g(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/gone"]);
        assert_eq!(branch_info(&repo, Some("feat"), None).base.as_deref(), Some("main"));
        let _ = std::fs::remove_dir_all(&repo);
    }

    /// In a fork, `upstream` (the project) is the base when it's the closer
    /// copy, and what counts as merged, while `origin` (the fork) is stale.
    #[test]
    fn chooses_upstream_base_in_a_fork() {
        let repo = scratch_dir("fork-base");
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);
        g(&["commit", "-q", "--allow-empty", "-m", "first"]);
        let first = g(&["rev-parse", "HEAD"]).trim().to_string();
        // The fork's main (and the local one) stopped at `first`; the project moved on.
        g(&["update-ref", "refs/remotes/origin/main", &first]);
        g(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);
        g(&["checkout", "-q", "--detach"]);
        g(&["commit", "-q", "--allow-empty", "-m", "landed upstream"]);
        g(&["branch", "landed"]);
        g(&["commit", "-q", "--allow-empty", "-m", "upstream 2"]);
        let up = g(&["rev-parse", "HEAD"]).trim().to_string();
        g(&["update-ref", "refs/remotes/upstream/main", &up]);
        g(&["checkout", "-qb", "feat", "upstream/main"]);
        g(&["commit", "-q", "--allow-empty", "-m", "feat 1"]);

        let info = branch_info(&repo, Some("feat"), None);
        assert_eq!(info.base.as_deref(), Some("upstream/main"));
        assert_eq!((info.ahead, info.behind), (1, 0));
        assert!(branch_info_at(&repo, "upstream/main", Some("upstream/main"), None).on_base);

        // `landed` is in the project's main, not the fork's: it counts as merged.
        let refs = branch_refs(&repo).unwrap();
        let get = |n: &str, remote: bool| refs.iter().find(|r| r.name == n && r.remote == remote).unwrap();
        assert!(get("landed", false).merged);
        assert!(!get("feat", false).merged);
        assert!(get("upstream/main", true).is_default && get("origin/main", true).is_default);

        // And one that's only in the fork's main (`upstream` not fetched since) counts as merged too.
        g(&["checkout", "-q", "--detach", &first]);
        g(&["commit", "-q", "--allow-empty", "-m", "in the fork"]);
        g(&["branch", "fork-only"]);
        let fork_main = g(&["rev-parse", "HEAD"]).trim().to_string();
        g(&["update-ref", "refs/remotes/origin/main", &fork_main]);
        g(&["checkout", "-q", "feat"]);
        let refs = branch_refs(&repo).unwrap();
        assert!(refs.iter().find(|r| r.name == "fork-only" && !r.remote).unwrap().merged);
        assert!(!refs.iter().find(|r| r.name == "feat" && !r.remote).unwrap().merged);

        // A fork whose own HEAD names a branch the project doesn't use still
        // takes the project's default from `upstream/HEAD`.
        g(&["symbolic-ref", "refs/remotes/upstream/HEAD", "refs/remotes/upstream/main"]);
        g(&["update-ref", "refs/remotes/origin/master", &first]);
        g(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/master"]);
        assert_eq!(branch_info(&repo, Some("feat"), None).base.as_deref(), Some("upstream/main"));
        let _ = std::fs::remove_dir_all(&repo);
    }

    /// Untracked files are listed without checking submodules, but a changed
    /// submodule still shows, from the diff.
    #[test]
    fn changes_with_a_submodule() {
        let root = scratch_dir("submodule");
        let (sub, repo) = (root.join("sub"), root.join("repo"));
        for dir in [&sub, &repo] {
            init_repo(dir);
            let g = |args: &[&str]| git(dir, args);
            std::fs::write(dir.join("f.txt"), "one\n").unwrap();
            g(&["add", "-A"]);
            g(&["commit", "-qm", "first"]);
        }
        let g = |args: &[&str]| run_str(&repo, args).unwrap();
        g(&["-c", "protocol.file.allow=always", "submodule", "add", "-q", &sub.to_string_lossy(), "sub"]);
        g(&["commit", "-qm", "add submodule"]);
        // A new commit inside the submodule, and an untracked file beside it.
        run_str(
            &repo.join("sub"),
            &["-c", "user.name=T", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "moved"],
        )
        .unwrap();
        std::fs::write(repo.join("new.txt"), "n\n").unwrap();
        let dirty = changes(&repo, "HEAD", WORKTREE).unwrap();
        let st: Vec<_> = dirty.iter().map(|f| (f.path.as_str(), f.status.as_str())).collect();
        assert_eq!(st, vec![("new.txt", "?"), ("sub", "M")]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
