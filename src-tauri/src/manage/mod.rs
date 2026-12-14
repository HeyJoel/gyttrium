//! Repository management: everything that changes repos, worktrees and refs
//! (the read-only views live in `git.rs` and `files.rs`). One file per topic:
//!
//! - `repos`: scanning folders for repositories, cloning, and creating new ones
//! - `worktrees`: adding and removing worktrees
//! - `branches`: creating, renaming, switching and deleting branches
//! - `tags`: creating, pushing and deleting tags
//! - `remote`: fetch, pull and push
//! - `rebase`: a non-interactive rebase, with conflicts resolved outside the app
//!
//! This file holds what they share: running a long git command with live
//! output, and checking new ref names.

pub mod branches;
pub mod merge;
pub mod rebase;
pub mod remote;
pub mod repos;
pub mod settings;
pub mod tags;
pub mod worktrees;

use crate::git::run_str;
use crate::panics::Lock;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};

/// After git puts stashed changes back (autostash), checks for conflicts. The app shows edited files but not git's
/// unmerged ones, so unstage those, leaving ordinary edits with conflict markers to resolve. git keeps the stash
/// too. Returns a note naming them for the result message, or `None` if nothing conflicted. Callers check this
/// only where nothing else can have left files unmerged: git's own message for it changed in 2.56.
fn unstage_autostash_conflicts(worktree: &Path) -> Option<String> {
    let conflicted: Vec<String> = run_str(worktree, &["diff", "--name-only", "--diff-filter=U"])
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    if conflicted.is_empty() {
        return None;
    }
    let mut args = vec!["reset", "-q", "--"];
    args.extend(conflicted.iter().map(String::as_str));
    let _ = crate::git::run(worktree, &args);
    let which = match conflicted.as_slice() {
        [one] => one.clone(),
        files => format!("{} files", files.len()),
    };
    Some(format!(
        "your changes clash with it in {which}: resolve the conflict markers there (your changes are also kept as a git stash)"
    ))
}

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
// Long-running git commands (clone, push, rebase)
// ---------------------------------------------------------------------------

/// Holds the running git process of a long command (clone, push, rebase,
/// fetch, pull), so the UI can cancel it (see [`cancel`]).
pub type ChildSlot = Arc<Mutex<Option<Child>>>;

/// Start a cancellable command in a process group of its own (Unix), so
/// [`cancel`] can stop git together with what it started.
fn own_group(cmd: &mut std::process::Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = cmd;
}

/// Stop the command in `slot`, if one is running, and wait for it to end.
/// Taking it out of the slot makes the command report "cancelled".
///
/// git runs the transfer in a child of its own (ssh, git-remote-https, a
/// hook), which holds git's output pipes open. Killing only git would leave
/// that running, and the app waiting for it, so the whole tree is stopped:
/// git's process group on Unix (see [`own_group`]), `taskkill /T` on Windows.
pub fn cancel(slot: &ChildSlot) {
    let Some(mut child) = slot.locked().take() else { return };
    let pid = child.id().to_string();
    #[cfg(unix)]
    let _ = std::process::Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    // If the tree kill wasn't possible, at least stop git itself.
    let _ = child.kill();
    let _ = child.wait();
}

/// Read `pipe` to the end, calling `on_line` with each non-blank line. Git
/// redraws progress lines in place with `\r`, so that ends a line too.
fn for_each_line(mut pipe: impl Read, mut on_line: impl FnMut(String)) {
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
                    on_line(std::mem::take(&mut line));
                }
                line.clear();
            } else {
                line.push(ch);
            }
        }
    }
    if !line.trim().is_empty() {
        on_line(line);
    }
}

/// A short, human summary of git's (stderr) output for a failed command.
fn summarize(out: &str, fallback: &str) -> String {
    let lines: Vec<&str> = out.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.is_empty() { fallback.to_string() } else { crate::git::explain_error(lines.join("\n")) }
}

/// Run a long git command, calling `on_line` with every line it prints on
/// stdout or stderr as it arrives (hook output included). `slot` holds the
/// child so it can be cancelled. `env` adds environment variables. Returns
/// all output, or an error summary.
fn run_streaming(
    dir: &Path,
    args: &[&str],
    env: &[(&str, &str)],
    slot: ChildSlot,
    on_line: impl Fn(&str) + Send + Sync + 'static,
) -> Result<String, String> {
    use std::sync::mpsc;
    let mut cmd = crate::git::command_in(dir);
    own_group(&mut cmd);
    cmd.args(args)
        // Never open an editor (rebase continue, merges): we're not a terminal.
        .env("GIT_EDITOR", "true")
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| crate::git::spawn_error(dir, e))?;
    // One reader thread per pipe, both sending lines here as they arrive.
    let (tx, rx) = mpsc::channel::<String>();
    let spawn_reader = |pipe: Box<dyn Read + Send>, tx: mpsc::Sender<String>| {
        std::thread::spawn(move || {
            for_each_line(pipe, |line| {
                let _ = tx.send(line);
            })
        })
    };
    let out_reader = spawn_reader(Box::new(child.stdout.take().ok_or("no stdout")?), tx.clone());
    let err_reader = spawn_reader(Box::new(child.stderr.take().ok_or("no stderr")?), tx);
    *slot.locked() = Some(child);

    let mut all = String::new();
    for line in rx {
        on_line(line.trim_end());
        all.push_str(line.trim_end());
        all.push('\n');
    }
    let _ = out_reader.join();
    let _ = err_reader.join();
    let status = slot.locked().take().map(|mut c| c.wait());
    match status {
        Some(Ok(s)) if s.success() => Ok(all),
        None => Err("cancelled".into()),
        _ => Err(summarize(&all, "git failed")),
    }
}

// ---------------------------------------------------------------------------
// Checking new ref names
// ---------------------------------------------------------------------------

/// The error for making a branch or worktree from HEAD in a repo with no
/// commits yet, where git's own ("not a valid object name") is baffling.
const NO_COMMITS: &str = "There are no commits yet. Make a first commit, then try again.";

/// Refuse a new tag or branch name that can't sit beside an existing one.
///
/// Git keeps each ref as a file, so:
/// - A name can't be both a ref and a folder of refs: `feature/x` can't be
///   made while `feature` exists, nor `feature` while `feature/x` does. Git's
///   own error for this ("cannot lock ref") is baffling.
/// - Names differing only in capitals (`V1.0` beside `v1.0`) can't both be
///   stored on Windows and macOS, whose file systems ignore case, so once
///   both reach a remote, fetching there fails.
///
/// Branches are compared with the branches on the remote they'd be pushed to
/// (`Feature` against `origin/feature`), since pushing would put both there.
/// Other remotes' branches don't matter: `dev/fix` can't clash with a fork's
/// `upstream/dev` it's never pushed to. `except` is a full ref name to leave
/// out, e.g. the branch being renamed.
fn check_name_clash(repo: &Path, kind: &str, name: &str, except: Option<&str>) -> Result<(), String> {
    let mut args = vec!["for-each-ref", "--format=%(refname)"];
    let push_refs;
    if kind == "tag" {
        args.push("refs/tags");
    } else {
        // A renamed branch keeps its settings, so look its push remote up under the old name.
        let branch = except.and_then(|e| e.strip_prefix("refs/heads/")).unwrap_or(name);
        let remotes: Vec<String> = run_str(repo, &["remote"]).unwrap_or_default().lines().map(str::to_string).collect();
        push_refs = format!("refs/remotes/{}/", remote::push_remote_of(repo, branch, &remotes));
        args.extend(["refs/heads", push_refs.as_str()]);
    }
    let refs = run_str(repo, &args)?;
    let lower = name.to_lowercase();
    // (short name, how to show it): `origin/feature` for a remote branch.
    let existing = refs.lines().filter(|r| Some(*r) != except).filter_map(|r| {
        if let Some(t) = r.strip_prefix("refs/tags/") {
            Some((t, t))
        } else if let Some(b) = r.strip_prefix("refs/heads/") {
            Some((b, b))
        } else {
            let shown = r.strip_prefix("refs/remotes/")?;
            Some((shown.split_once('/')?.1, shown))
        }
    });
    for (short, shown) in existing {
        if short == "HEAD" {
            continue;
        }
        let other = short.to_lowercase();
        let what = if shown == short { kind.to_string() } else { format!("remote {kind}") };
        if lower.starts_with(&format!("{other}/")) || other.starts_with(&format!("{lower}/")) {
            return Err(format!("a {what} named “{shown}” already exists"));
        }
        if short != name && other == lower {
            return Err(format!(
                "“{name}” differs from the existing {what} “{shown}” only in capitals. Windows and macOS can't store both, so fetching would fail there; pick another name."
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    /// New tags and branches can't differ from existing ones only in
    /// capitals, which would break fetching on Windows and macOS.
    #[test]
    fn refuses_names_differing_only_in_case() {
        let root = scratch_dir("case");
        let repo = root.join("repo");
        init_repo(&repo);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
        let head = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        git(&repo, &["branch", "feature"]);
        git(&repo, &["tag", "v1.0"]);
        git(&repo, &["update-ref", "refs/remotes/origin/shared", &head]);

        let err = tags::create_tag(&repo, "V1.0", &head, "").unwrap_err();
        assert!(err.contains("only in capitals") && err.contains("v1.0"), "{err}");
        tags::create_tag(&repo, "v1.1", &head, "").unwrap();
        assert!(branches::switch_branch(&repo, None, Some("Feature")).unwrap_err().contains("only in capitals"));
        let wt = root.join("wt").to_string_lossy().into_owned();
        // A remote branch counts too: pushing would put both on the remote.
        let err = worktrees::add_worktree(&repo, &wt, Some("Shared"), None).unwrap_err();
        assert!(err.contains("only in capitals") && err.contains("“origin/shared”"), "{err}");
        // Renaming a branch is only checked against the others.
        assert!(check_name_clash(&repo, "branch", "Feature", Some("refs/heads/feature")).is_ok());
        git(&repo, &["branch", "shared", "origin/shared"]);
        assert!(check_name_clash(&repo, "branch", "Shared", Some("refs/heads/shared")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A name can't be both a ref and a folder of refs (`feature` and
    /// `feature/x`); the error says why, rather than git's "cannot lock ref".
    #[test]
    fn refuses_names_clashing_with_folders() {
        let root = scratch_dir("folder");
        let repo = root.join("repo");
        init_repo(&repo);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
        let head = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        git(&repo, &["branch", "feature"]);
        git(&repo, &["branch", "fix/one"]);
        git(&repo, &["update-ref", "refs/remotes/origin/team", &head]);
        git(&repo, &["tag", "v1"]);

        let err = branches::create_branch(&repo, "feature/mychange", None, false).unwrap_err();
        assert_eq!(err, "a branch named “feature” already exists");
        let err = branches::switch_branch(&repo, None, Some("fix")).unwrap_err();
        assert_eq!(err, "a branch named “fix/one” already exists");
        let err = branches::create_branch(&repo, "team/x", None, false).unwrap_err();
        assert_eq!(err, "a remote branch named “origin/team” already exists");
        // Only the remote it would be pushed to counts, not, say, a fork's upstream.
        git(&repo, &["update-ref", "refs/remotes/upstream/dev", &head]);
        branches::create_branch(&repo, "dev/mine", None, false).unwrap();
        git(&repo, &["remote", "add", "origin", "u:origin"]);
        git(&repo, &["remote", "add", "upstream", "u:upstream"]);
        branches::create_branch(&repo, "dev/two", None, false).unwrap();
        git(&repo, &["config", "remote.pushDefault", "upstream"]);
        let err = branches::create_branch(&repo, "dev/three", None, false).unwrap_err();
        assert_eq!(err, "a remote branch named “upstream/dev” already exists");
        git(&repo, &["config", "--unset", "remote.pushDefault"]);
        let err = tags::create_tag(&repo, "v1/rc", &head, "").unwrap_err();
        assert_eq!(err, "a tag named “v1” already exists");
        // Similar prefixes that aren't folders are fine.
        branches::create_branch(&repo, "feature-two", None, false).unwrap();
        branches::create_branch(&repo, "fixes/two", None, false).unwrap();
        // A branch can be renamed into a folder of its own name.
        branches::rename_branch(&repo, "feature", "feature/old", false).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }
}
