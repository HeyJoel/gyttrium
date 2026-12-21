//! Opening Gyttrium on a repo, branch, commit or pull request from another
//! app: a `gyttrium://open?…` link, or the command line (`gyttrium [path]
//! [--branch name] [--commit sha] [--pr n] [--comments]`).
//!
//! A link's parameters (all optional, but it needs `path` or `remote`):
//!
//! - `path`: an absolute path in the repo or one of its worktrees, or one from
//!   the home folder (`~/…`). Network paths are refused (see [`on_network`]).
//! - `remote`: a remote URL, to find a clone of it (or offer to clone it). A
//!   pull request's web page (`…/pull/12`, `…/-/merge_requests/12` and the
//!   like) stands for its repo and `pr`.
//! - `branch`: a branch (local or a remote's) or a tag to show.
//! - `commit`: a commit to select in the history.
//! - `pr`: a pull request (its number) whose branch to show, fetched first
//!   so it's as on the site.
//! - `comments`: also open the pull request's conversation (`pr`'s, or the
//!   shown branch's). Any value but `0` or `false`, or none, turns it on.
//!
//! Any web page can open a link, so a request only ever changes what the
//! window shows, and fetches what it names (a pull request). Anything else
//! (adding a repo, cloning) asks first.
//!
//! How a request gets here differs per OS. macOS hands a running app its links
//! (`RunEvent::Opened`, through the deep-link plugin), and the command line
//! turns its arguments into a link and hands it to `open` ([`cli_url`]), so
//! the app starts the usual way rather than as a child of the terminal. On
//! Windows and Linux a link or command line starts a second copy of the app,
//! which the single-instance plugin stops, passing its arguments to the first.

use crate::git::{canonical, log_ordered, run, run_str};
use serde::Serialize;
use std::path::Path;
use tauri::Url;

pub const SCHEME: &str = "gyttrium";

/// What to open. `error` is set instead when the link or arguments made no
/// sense, so the window can say why.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct OpenRequest {
    pub path: Option<String>,
    pub remote: Option<String>,
    pub branch: Option<String>,
    pub commit: Option<String>,
    /// A pull request's number.
    pub pr: Option<u64>,
    /// Open the pull request's conversation too.
    pub comments: bool,
    pub error: Option<String>,
}

impl OpenRequest {
    pub fn failed(error: String) -> Self {
        OpenRequest { error: Some(error), ..Default::default() }
    }
}

/// Read a `gyttrium://open?…` link.
pub fn from_url(link: &str) -> Result<OpenRequest, String> {
    // Any web page can open a link, so its text is shortened before it's shown in the app.
    let bad = || format!("Gyttrium can't open this link: {}", shorten(link));
    let url = Url::parse(link).map_err(|_| bad())?;
    if !url.scheme().eq_ignore_ascii_case(SCHEME) {
        return Err(bad());
    }
    // `gyttrium://open?…` (the host), or `gyttrium:open?…` (the path).
    let action = url.host_str().map(str::to_string).unwrap_or_else(|| url.path().to_string());
    if action.trim_matches('/') != "open" {
        return Err(bad());
    }
    let mut req = OpenRequest::default();
    for (key, value) in url.query_pairs() {
        let value = Some(value.into_owned()).filter(|v| !v.is_empty());
        match key.as_ref() {
            "path" => req.path = value,
            "remote" => req.remote = value,
            "branch" => req.branch = value,
            "commit" => req.commit = value,
            "pr" => req.pr = value.map(|v| pr_number(&v)).transpose()?,
            "comments" => req.comments = !matches!(value.as_deref(), Some("0" | "false")),
            _ => {} // a newer app's parameters: open what this one knows
        }
    }
    split_pull_url(&mut req);
    if let Some(p) = &req.path {
        // Looking a network path up connects to its server (on Windows, signing in to it as the user), and a
        // web page mustn't be able to make the app do that.
        if on_network(p) {
            return Err(format!("Gyttrium doesn't open network paths from links: {}", shorten(p)));
        }
        let expanded = crate::manage::expand_home(p);
        if !expanded.is_absolute() {
            return Err(format!("The link's path isn't a full path: {}", shorten(p)));
        }
        req.path = Some(expanded.to_string_lossy().into_owned());
    }
    check(req)
}

/// A pull request's number, as a link or command line gives it (`12` or `#12`).
fn pr_number(v: &str) -> Result<u64, String> {
    v.trim_start_matches('#')
        .parse()
        .ok()
        .filter(|&n| n > 0)
        .ok_or_else(|| format!("Not a pull request: {}", shorten(v)))
}

/// A remote that's a pull request's web page, as its repo and the pull request: GitHub's and Gitea's
/// (`/pull/12`, `/pulls/12`), GitLab's (`/-/merge_requests/12`), Bitbucket's (`/pull-requests/12`) and Azure
/// DevOps's (`/pullrequest/12`), with anything after the number (`/files`) left off.
fn split_pull_url(req: &mut OpenRequest) {
    let Some(remote) = &req.remote else { return };
    if !remote.starts_with("https://") && !remote.starts_with("http://") {
        return;
    }
    let bare = remote.split(['?', '#']).next().unwrap_or(remote);
    let parts: Vec<&str> = bare.split('/').collect();
    // After the scheme and host, and leaving the repo at least one part.
    let found = (4..parts.len().saturating_sub(1)).rev().find_map(|i| {
        let kind = matches!(parts[i], "pull" | "pulls" | "merge_requests" | "pull-requests" | "pullrequest");
        let n = parts[i + 1].parse::<u64>().ok().filter(|&n| n > 0)?;
        kind.then_some((i, n))
    });
    let Some((at, n)) = found else { return };
    let mut repo = &parts[..at];
    if repo.last() == Some(&"-") {
        repo = &repo[..repo.len() - 1];
    }
    req.remote = Some(repo.join("/"));
    req.pr.get_or_insert(n);
}

/// A path on another computer: a UNC path (`\\server\share`, `//server/share`), a `\\?\` or `\\.\` device path
/// (which can name one too), or on macOS one under `/net` or `/Network`, which mount servers on demand.
fn on_network(p: &str) -> bool {
    let p = p.replace('\\', "/");
    if p.starts_with("//") {
        return true;
    }
    let under = |dir: &str| p == dir || p.starts_with(&format!("{dir}/"));
    cfg!(target_os = "macos") && (under("/net") || under("/Network"))
}

/// Text from a link, cut short for a message.
fn shorten(s: &str) -> String {
    const MAX: usize = 100;
    match s.char_indices().nth(MAX) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.to_string(),
    }
}

/// Read a command line (`args` as `std::env::args` gives it, so the program
/// first): a `gyttrium://` link, or `[path] [--branch name] [--commit sha]`.
/// A relative path is taken from `cwd`; with only options, `cwd` is the path.
/// None when there's nothing to open (the app was simply started).
pub fn from_args<I: IntoIterator<Item = String>>(args: I, cwd: &Path) -> Option<Result<OpenRequest, String>> {
    let mut req = OpenRequest::default();
    let mut target: Option<String> = None;
    let mut args = args.into_iter().skip(1);
    while let Some(arg) = args.next() {
        if arg.get(..SCHEME.len() + 1).is_some_and(|p| p.eq_ignore_ascii_case(&format!("{SCHEME}:"))) {
            return Some(from_url(&arg));
        }
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        if name == "--comments" {
            req.comments = true;
            continue;
        }
        if name == "--pr" {
            match inline.or_else(|| args.next()).map(|v| pr_number(&v)) {
                Some(Ok(n)) => req.pr = Some(n),
                Some(Err(e)) => return Some(Err(e)),
                None => return Some(Err("--pr needs a value".into())),
            }
            continue;
        }
        let slot = match name.as_str() {
            "--branch" | "-b" => &mut req.branch,
            "--commit" | "-c" => &mut req.commit,
            // Anything else that looks like an option isn't ours to read (macOS
            // once passed `-psn_…`; an installer may add its own).
            _ if arg.starts_with('-') => continue,
            _ => {
                target.get_or_insert(arg);
                continue;
            }
        };
        match inline.or_else(|| args.next()) {
            Some(v) => *slot = Some(v),
            None => return Some(Err(format!("{name} needs a value"))),
        }
    }
    if target.is_none() && req.branch.is_none() && req.commit.is_none() && req.pr.is_none() && !req.comments {
        return None;
    }
    match target {
        // A remote URL, unless it's a folder that happens to look like one.
        Some(t) if looks_remote(&t) && !cwd.join(&t).exists() => {
            req.remote = Some(t);
            split_pull_url(&mut req);
        }
        t => {
            let p = crate::manage::expand_home(t.as_deref().unwrap_or("."));
            req.path = Some(canonical(&cwd.join(p)).to_string_lossy().into_owned());
        }
    }
    Some(check(req))
}

/// A remote URL rather than a path: `scheme://…` (not `file://`), or
/// scp-style `user@host:path`.
fn looks_remote(s: &str) -> bool {
    if let Some((scheme, _)) = s.split_once("://") {
        return !scheme.eq_ignore_ascii_case("file");
    }
    s.split_once(':').is_some_and(|(host, _)| host.contains('@') && !host.contains(['/', '\\']))
}

/// Refuse what could be taken for an option or isn't a name at all.
fn check(req: OpenRequest) -> Result<OpenRequest, String> {
    if req.path.is_none() && req.remote.is_none() {
        return Err("Nothing to open: give a path or a remote".into());
    }
    let fine = |v: &str| !v.starts_with('-') && v.len() <= 1024 && !v.chars().any(char::is_control);
    for (what, value) in [("remote", &req.remote), ("branch", &req.branch), ("path", &req.path)] {
        if let Some(v) = value
            && !fine(v)
        {
            return Err(format!("Not a usable {what}: {}", shorten(v)));
        }
    }
    if let Some(c) = &req.commit
        && (!(4..=64).contains(&c.len()) || !c.chars().all(|ch| ch.is_ascii_hexdigit()))
    {
        return Err(format!("Not a commit id: {}", shorten(c)));
    }
    Ok(req)
}

/// macOS: the command line's request as a link for `open`, which starts the
/// app (or hands it to the one running) without tying it to the terminal.
/// None when the app was started without arguments, as it is by `open`.
#[cfg(target_os = "macos")]
pub fn cli_url() -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    let req = match from_args(std::env::args(), &cwd)? {
        Ok(r) => r,
        Err(e) => {
            eprintln!("gyttrium: {e}");
            std::process::exit(2);
        }
    };
    Some(to_url(&req))
}

/// The `gyttrium://open?…` link for a request.
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
pub fn to_url(req: &OpenRequest) -> String {
    let mut url = Url::parse(&format!("{SCHEME}://open")).expect("a valid base");
    {
        let mut q = url.query_pairs_mut();
        for (key, value) in
            [("path", &req.path), ("remote", &req.remote), ("branch", &req.branch), ("commit", &req.commit)]
        {
            if let Some(v) = value {
                q.append_pair(key, v);
            }
        }
        if let Some(n) = req.pr {
            q.append_pair("pr", &n.to_string());
        }
        if req.comments {
            q.append_pair("comments", "1");
        }
    }
    url.to_string()
}

// ---------------------------------------------------------------------------
// Finding what a request names
// ---------------------------------------------------------------------------

/// Where a path is: its repo (as the repo list has it) and the worktree it's in.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Located {
    pub repo: String,
    /// None for a bare repo, which has no working files.
    pub worktree: Option<String>,
}

pub fn locate(path: &Path) -> Result<Located, String> {
    if !path.exists() {
        return Err(format!("{} doesn't exist", path.display()));
    }
    // git needs a folder to run in.
    let dir = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    let repo = crate::git::resolve_repo_root(dir)?;
    let worktree = run_str(dir, &["rev-parse", "--show-toplevel"])
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .map(|t| canonical(Path::new(&t)).to_string_lossy().into_owned());
    Ok(Located { repo: repo.to_string_lossy().into_owned(), worktree })
}

/// The name to show a branch or tag by: `name` itself if it's a local
/// branch, a remote's branch (`origin/x`) or a tag, else a remote's branch of
/// that name (origin's first). None if there's no such thing.
pub fn find_branch(repo: &Path, name: &str) -> Option<String> {
    if name.starts_with('-') {
        return None;
    }
    let exists = |r: &str| run(repo, &["rev-parse", "--verify", "-q", r]).is_ok();
    for full in [format!("refs/heads/{name}"), format!("refs/remotes/{name}"), format!("refs/tags/{name}")] {
        if exists(&full) {
            return Some(name.to_string());
        }
    }
    let pattern = format!("refs/remotes/*/{name}");
    let found = run_str(repo, &["for-each-ref", "--format=%(refname:short)", &pattern]).ok()?;
    let mut names: Vec<&str> = found.lines().filter(|l| !l.ends_with("/HEAD")).collect();
    names.sort_by_key(|n| !n.starts_with("origin/"));
    names.first().map(|n| n.to_string())
}

/// A commit a request names, and where it sits in the history shown.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FoundCommit {
    pub commit: crate::git::Commit,
    /// In `head`'s history.
    pub on_head: bool,
    /// In `base`'s history too (the base branch's commits, listed below the branch's own).
    pub on_base: bool,
}

pub fn find_commit(worktree: &Path, rev: &str, head: &str, base: Option<&str>) -> Result<Option<FoundCommit>, String> {
    if rev.starts_with('-') || head.starts_with('-') || base.is_some_and(|b| b.starts_with('-')) {
        return Err("invalid revision".into());
    }
    let Ok(sha) = run_str(worktree, &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")]) else {
        return Ok(None);
    };
    let sha = sha.trim();
    let Some(commit) = log_ordered(worktree, sha, 0, 1, false)?.into_iter().next() else {
        return Ok(None);
    };
    let ancestor = |of: &str| run(worktree, &["merge-base", "--is-ancestor", sha, of]).is_ok();
    let on_head = ancestor(head);
    let on_base = on_head && base.is_some_and(ancestor);
    Ok(Some(FoundCommit { commit, on_head, on_base }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    /// What starts a full path: on Windows `/x` is only relative to the current drive.
    const ROOT: &str = if cfg!(windows) { "C:" } else { "" };

    fn args(list: &[&str]) -> Vec<String> {
        std::iter::once("gyttrium").chain(list.iter().copied()).map(String::from).collect()
    }

    #[test]
    fn reads_links() {
        let req = from_url(&format!("gyttrium://open?path={ROOT}%2Fsrc%2Fmy%20repo&branch=feature%2Fx&commit=abc1234"))
            .unwrap();
        assert_eq!(req.path, Some(format!("{ROOT}/src/my repo")));
        assert_eq!(req.branch.as_deref(), Some("feature/x"));
        assert_eq!(req.commit.as_deref(), Some("abc1234"));
        let req = from_url("gyttrium://open?remote=git@github.com:o/r.git&future=1").unwrap();
        assert_eq!(req.remote.as_deref(), Some("git@github.com:o/r.git"));
        // A path from the home folder, as "Copy Gyttrium link" writes one.
        let req = from_url("gyttrium://open?path=~%2Fsrc%2Fr").unwrap();
        assert_eq!(req.path, Some(crate::manage::expand_home("~/src/r").to_string_lossy().into_owned()));
        assert!(Path::new(req.path.as_deref().unwrap()).is_absolute());
        let req = from_url("gyttrium://open?remote=git@github.com:o/r.git&future=1").unwrap();
        // Round trip.
        assert_eq!(from_url(&to_url(&req)).unwrap(), req);
        // As the page's "Copy Gyttrium link" writes them (URLSearchParams: a space is `+`).
        let req = from_url(&format!(
            "gyttrium://open?path={ROOT}%2Fsrc%2Fa+b&remote=https%3A%2F%2Fgithub.com%2Fo%2Fr&branch=feature%2Fx"
        ))
        .unwrap();
        assert_eq!(req.path, Some(format!("{ROOT}/src/a b")));
        assert_eq!(req.remote.as_deref(), Some("https://github.com/o/r"));
    }

    #[test]
    fn reads_pull_request_links() {
        let req = from_url("gyttrium://open?remote=https%3A%2F%2Fgithub.com%2Fo%2Fr&pr=12").unwrap();
        assert_eq!((req.remote.as_deref(), req.pr), (Some("https://github.com/o/r"), Some(12)));
        assert_eq!(from_url(&to_url(&req)).unwrap(), req, "round trip");
        assert_eq!(from_url("gyttrium://open?remote=x%40h%3Ao%2Fr&pr=%2312").unwrap().pr, Some(12));
        // A pull request's page stands for its repo and number.
        let page = |url: &str| {
            let req = from_url(&format!("gyttrium://open?remote={}", url.replace('/', "%2F"))).unwrap();
            (req.remote.unwrap(), req.pr)
        };
        assert_eq!(page("https://github.com/o/r/pull/7/files"), ("https://github.com/o/r".into(), Some(7)));
        assert_eq!(page("https://gitea.io/o/r/pulls/7"), ("https://gitea.io/o/r".into(), Some(7)));
        assert_eq!(page("https://gitlab.com/g/s/r/-/merge_requests/7"), ("https://gitlab.com/g/s/r".into(), Some(7)));
        assert_eq!(page("https://bitbucket.org/w/r/pull-requests/7"), ("https://bitbucket.org/w/r".into(), Some(7)));
        assert_eq!(
            page("https://dev.azure.com/o/p/_git/r/pullrequest/7?_a=files"),
            ("https://dev.azure.com/o/p/_git/r".into(), Some(7))
        );
        // A repo named like one, or a host with nothing before it, isn't.
        assert_eq!(page("https://github.com/o/pull"), ("https://github.com/o/pull".into(), None));
        assert_eq!(page("https://github.com/pull/7"), ("https://github.com/pull/7".into(), None));
        // A number given as well wins.
        assert_eq!(from_url("gyttrium://open?remote=https://github.com/o/r/pull/7&pr=8").unwrap().pr, Some(8));
        // Its conversation too.
        let req = from_url("gyttrium://open?remote=https://github.com/o/r/pull/7&comments").unwrap();
        assert!(req.comments);
        assert_eq!(from_url(&to_url(&req)).unwrap(), req, "round trip");
        assert!(!from_url("gyttrium://open?remote=https://github.com/o/r&pr=7&comments=0").unwrap().comments);
        assert!(!from_url("gyttrium://open?remote=https://github.com/o/r&pr=7").unwrap().comments);
        assert!(from_url("gyttrium://open?remote=https://github.com/o/r&pr=0").is_err());
        assert!(from_url("gyttrium://open?remote=https://github.com/o/r&pr=abc").is_err());
    }

    #[test]
    fn refuses_bad_links() {
        assert!(from_url("https://open?path=/x").is_err());
        assert!(from_url("gyttrium://delete?path=/x").is_err());
        assert!(from_url("gyttrium://open?branch=main").is_err(), "needs a path or remote");
        assert!(from_url("gyttrium://open?path=relative/dir").is_err());
        assert!(from_url("gyttrium://open?path=/x&branch=--force").is_err());
        assert!(from_url("gyttrium://open?path=/x&commit=HEAD~1").is_err());
        assert!(from_url("gyttrium://open?remote=--upload-pack=evil").is_err());
        // Network paths: looking one up would connect to the server.
        assert!(from_url("gyttrium://open?path=%5C%5Cevil.example%5Cshare").is_err());
        assert!(from_url("gyttrium://open?path=//evil.example/share").is_err());
        assert!(from_url("gyttrium://open?path=%5C%5C%3F%5CUNC%5Cevil%5Cshare").is_err());
        #[cfg(target_os = "macos")]
        assert!(from_url("gyttrium://open?path=/net/evil.example/x").is_err());
        assert!(from_url(&format!("gyttrium://open?path={ROOT}/network-stuff/x")).is_ok());
        // On Windows a path without a drive is relative to the current one.
        #[cfg(windows)]
        assert!(from_url("gyttrium://open?path=/x").is_err());
        // What a link says is cut short before it's shown.
        let long = format!("gyttrium://nope?{}", "x".repeat(5000));
        assert!(from_url(&long).unwrap_err().len() < 200);
    }

    #[test]
    fn reads_command_lines() {
        let cwd = scratch_dir("launch-args");
        std::fs::create_dir(cwd.join("repo")).unwrap();
        assert_eq!(from_args(args(&[]), &cwd), None);
        assert_eq!(from_args(args(&["-psn_0_123"]), &cwd), None);

        let req = from_args(args(&["repo", "--branch", "main", "--commit=abcd"]), &cwd).unwrap().unwrap();
        assert_eq!(req.path, Some(cwd.join("repo").to_string_lossy().into_owned()));
        assert_eq!(req.branch.as_deref(), Some("main"));
        assert_eq!(req.commit.as_deref(), Some("abcd"));

        // Only options: the current folder.
        let req = from_args(args(&["-c", "abcd"]), &cwd).unwrap().unwrap();
        assert_eq!(req.path, Some(cwd.to_string_lossy().into_owned()));

        let req = from_args(args(&["https://github.com/o/r"]), &cwd).unwrap().unwrap();
        assert_eq!(req.remote.as_deref(), Some("https://github.com/o/r"));
        let req = from_args(args(&["git@github.com:o/r.git"]), &cwd).unwrap().unwrap();
        assert_eq!(req.remote.as_deref(), Some("git@github.com:o/r.git"));

        let req = from_args(args(&[&format!("gyttrium://open?path={ROOT}/x")]), &cwd).unwrap().unwrap();
        assert_eq!(req.path, Some(format!("{ROOT}/x")));

        let req = from_args(args(&["https://github.com/o/r/pull/9"]), &cwd).unwrap().unwrap();
        assert_eq!((req.remote.as_deref(), req.pr), (Some("https://github.com/o/r"), Some(9)));
        let req = from_args(args(&["--pr", "4"]), &cwd).unwrap().unwrap();
        assert_eq!((req.path, req.pr), (Some(cwd.to_string_lossy().into_owned()), Some(4)));
        assert!(from_args(args(&["--pr=x"]), &cwd).unwrap().is_err());
        let req = from_args(args(&["--comments"]), &cwd).unwrap().unwrap();
        assert!(req.comments && req.path.is_some());

        assert!(from_args(args(&["--branch"]), &cwd).unwrap().is_err());
        std::fs::remove_dir_all(&cwd).unwrap();
    }

    #[test]
    fn finds_what_a_request_names() {
        let dir = scratch_dir("launch-find");
        let repo = dir.join("repo");
        init_repo(&repo);
        std::fs::create_dir(repo.join("sub")).unwrap();
        std::fs::write(repo.join("sub/a.txt"), "a").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "one"]);
        let one = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        git(&repo, &["switch", "-qc", "topic"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "two"]);
        let two = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        git(&repo, &["update-ref", "refs/remotes/origin/far", "HEAD"]);
        git(&repo, &["switch", "-q", "main"]);

        let here = locate(&repo.join("sub/a.txt")).unwrap();
        assert_eq!(here.repo, repo.to_string_lossy());
        assert_eq!(here.worktree.as_deref(), Some(repo.to_string_lossy().as_ref()));
        assert!(locate(&dir.join("missing")).is_err());
        assert!(locate(&dir).is_err(), "not a repo");

        assert_eq!(find_branch(&repo, "topic").as_deref(), Some("topic"));
        assert_eq!(find_branch(&repo, "far").as_deref(), Some("origin/far"));
        assert_eq!(find_branch(&repo, "origin/far").as_deref(), Some("origin/far"));
        assert_eq!(find_branch(&repo, "nope"), None);

        let found = find_commit(&repo, &two[..7], "topic", Some("main")).unwrap().unwrap();
        assert_eq!(found.commit.sha, two);
        assert!(found.on_head && !found.on_base);
        let found = find_commit(&repo, &one, "topic", Some("main")).unwrap().unwrap();
        assert!(found.on_head && found.on_base);
        let found = find_commit(&repo, &two, "main", None).unwrap().unwrap();
        assert!(!found.on_head);
        assert!(find_commit(&repo, "deadbeef", "main", None).unwrap().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
