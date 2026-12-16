//! Talking to remotes: fetch, pull and push.

use super::tags::check_tag_name;
use super::{ChildSlot, run_streaming};
use crate::git::{BASE_REMOTES, run, run_str};
use serde::Serialize;
use std::path::Path;

/// Run a network-touching git command, returning its output (stdout and
/// stderr, where git reports). The process is held in `slot` while it runs,
/// so the app can cancel it (`cancel_network`): a fetch from a slow or hung
/// remote would otherwise run until git gave up. There's no timeout, since a
/// first fetch of a big repo can rightly take many minutes.
fn run_net(dir: &Path, args: &[&str], slot: ChildSlot) -> Result<String, String> {
    run_streaming(dir, args, &[], slot, |_| {})
}

/// For a fetch nobody asked for (automatic fetching): fail rather than open
/// a window asking for credentials. Git's own terminal prompts are already
/// off (`git::command`); these stop Git Credential Manager's sign-in window
/// and ssh's passphrase dialog (OpenSSH 8.4 and later).
const UNATTENDED: &[(&str, &str)] = &[("GCM_INTERACTIVE", "never"), ("SSH_ASKPASS_REQUIRE", "never")];

// ---------------------------------------------------------------------------
// Fetch / pull
// ---------------------------------------------------------------------------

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

/// `git fetch --all`, pruning remote branches that the remotes have deleted.
/// Pruning is on unless the user's git config turns it off: with `fetch.prune`
/// unset it's turned on for this run only (`-c`, which a `remote.<name>.prune`
/// still overrides), and a `fetch.prune` the user has set is left to git.
/// `unattended` (automatic fetching) never asks for credentials.
pub fn fetch_all(repo: &Path, unattended: bool, slot: ChildSlot) -> Result<String, String> {
    fetch_pruning(repo, "--all", unattended, slot)
}

/// Fetch one remote, pruning as `fetch_all` does.
pub fn fetch_remote(repo: &Path, remote: &str, slot: ChildSlot) -> Result<String, String> {
    let remotes = run_str(repo, &["remote"]).unwrap_or_default();
    if remote.starts_with('-') || !remotes.lines().any(|r| r == remote) {
        return Err(format!("There's no remote called {remote}"));
    }
    fetch_pruning(repo, remote, false, slot)
}

/// `git fetch <what>` (a remote, or `--all`), pruning unless the config says not to.
fn fetch_pruning(repo: &Path, what: &str, unattended: bool, slot: ChildSlot) -> Result<String, String> {
    let configured = run_str(repo, &["config", "--get", "fetch.prune"]).is_ok();
    let mut args = if configured { vec![] } else { vec!["-c", "fetch.prune=true"] };
    args.extend(["fetch", what]);
    let env = if unattended { UNATTENDED } else { &[] };
    run_streaming(repo, &args, env, slot, |_| {}).map(|o| fetch_summary(&o))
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
            let b = b.trim_matches('.');
            Some(format!("fast-forwarded {} → {}", &a[..a.len().min(7)], &b[..b.len().min(7)]))
        })
        .unwrap_or_else(|| "updated".into())
}

/// The start of pull's error when uncommitted changes are in the way, which
/// the app recognises to offer pulling with `autostash`.
pub const LOCAL_CHANGES_IN_THE_WAY: &str = "Your uncommitted changes would be overwritten";

/// Fast-forward-only pull in a worktree. With `autostash`, uncommitted
/// changes are stashed first and put back after.
pub fn pull_worktree(worktree: &Path, autostash: bool, slot: ChildSlot) -> Result<String, String> {
    let mut args = vec!["pull", "--ff-only"];
    if autostash {
        args.push("--autostash");
    }
    let out = run_net(worktree, &args, slot).map_err(|e| {
        if e.contains("Not possible to fast-forward") || e.contains("diverging") {
            "This branch and its upstream have diverged, so it can't be fast-forwarded".into()
        } else if e.contains("would be overwritten by") {
            format!("{LOCAL_CHANGES_IN_THE_WAY} by the pull. Commit or stash them first.")
        } else if e.contains("no tracking information") {
            "This branch has no upstream branch to pull from (push it to set one)".into()
        } else if e.contains("no such ref was fetched") {
            "This branch's upstream was deleted from the remote".into()
        } else {
            e
        }
    })?;
    let summary = pull_summary(&out);
    // git refuses to pull with unmerged files, so any now are from putting the stashed changes back.
    match autostash.then(|| super::unstage_autostash_conflicts(worktree)).flatten() {
        Some(clash) => Ok(format!("{summary}, but {clash}")),
        None => Ok(summary),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherCopy {
    /// `upstream/main`.
    pub name: String,
    pub remote: String,
    /// Commits it has that the branch doesn't, as of the last fetch.
    pub ahead: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullInfo {
    /// The upstream as it's shown: `origin/main`, or `origin refs/pull/7/head`
    /// for one that isn't a branch (a fetched pull request).
    pub upstream: String,
    /// It's a remote branch that a fetch has since found deleted.
    pub gone: bool,
    /// Commits on the upstream (as last fetched) that the branch doesn't have,
    /// and the reverse. `None` when there's no remote-tracking ref to count against.
    pub behind: Option<usize>,
    pub ahead: Option<usize>,
    /// In a fork, the other copies of the branch it could pull from instead:
    /// the project's (`upstream/main`) when it tracks your fork's, or the
    /// reverse. `track_remote` switches to one.
    pub others: Vec<OtherCopy>,
    /// Whether the user's git config asks for pulls to rebase (`pull.rebase`,
    /// or the branch's `branch.<name>.rebase`) or merge; `None` if it doesn't
    /// say. The Pull dialog starts on that choice.
    pub rebase: Option<bool>,
    /// Diverged because the upstream was rewritten (force-pushed) since the
    /// branch last matched it, not because both sides added commits.
    pub rewritten: Option<Rewritten>,
}

/// How an upstream that was rewritten relates to the branch (see `PullInfo`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rewritten {
    /// Where the branch last matched the upstream, before it was rewritten
    /// (from the upstream's reflog, as `git merge-base --fork-point` finds it).
    pub fork_point: String,
    /// The branch's own commits since then; with none, it can simply be reset
    /// to the upstream, and otherwise only these need rebasing.
    pub own: usize,
    /// The upstream's commit and subject now, for resetting to it.
    pub sha: String,
    pub subject: String,
}

/// What pulling `branch` would bring in, from what was last fetched (no
/// network), or `None` if it has no upstream.
pub fn pull_info(repo: &Path, branch: &str) -> Result<Option<PullInfo>, String> {
    if branch.starts_with('-') {
        return Err("invalid branch".into());
    }
    let cfg = |k: &str| run_str(repo, &["config", k]).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let (Some(remote), Some(merge)) = (cfg(&format!("branch.{branch}.remote")), cfg(&format!("branch.{branch}.merge")))
    else {
        return Ok(None);
    };
    // The remote-tracking ref the upstream maps to (named even once it's gone).
    let tracking = run_str(repo, &["for-each-ref", "--format=%(upstream)", &format!("refs/heads/{branch}")])
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let upstream = match merge.strip_prefix("refs/heads/") {
        Some(b) => format!("{remote}/{b}"),
        None => format!("{remote} {merge}"),
    };
    let local = format!("refs/heads/{branch}");
    let others = BASE_REMOTES
        .iter()
        .filter(|r| **r != remote)
        .map(|r| format!("{r}/{branch}"))
        .filter(|name| run(repo, &["rev-parse", "--verify", "-q", &format!("refs/remotes/{name}")]).is_ok())
        .map(|name| OtherCopy {
            ahead: count_range(repo, &format!("{local}..refs/remotes/{name}")),
            remote: name.split_once('/').map(|(r, _)| r.to_string()).unwrap_or_default(),
            name,
        })
        .collect();
    let rebase = cfg(&format!("branch.{branch}.rebase"))
        .or_else(|| cfg("pull.rebase"))
        .map(|v| !matches!(v.to_ascii_lowercase().as_str(), "false" | "no" | "off" | "0"));
    let mut info = PullInfo { upstream, gone: false, behind: None, ahead: None, others, rebase, rewritten: None };
    if !tracking.starts_with("refs/remotes/") {
        return Ok(Some(info));
    }
    if run(repo, &["rev-parse", "--verify", "-q", &tracking]).is_err() {
        info.gone = true;
        return Ok(Some(info));
    }
    let (behind, ahead) =
        (count_range(repo, &format!("{local}..{tracking}")), count_range(repo, &format!("{tracking}..{local}")));
    (info.behind, info.ahead) = (Some(behind), Some(ahead));
    if ahead > 0 && behind > 0 {
        info.rewritten = rewritten(repo, &tracking, &local);
    }
    Ok(Some(info))
}

/// If `tracking` was rewritten since `local` last matched it: the point where
/// they last matched (from the reflog) is no longer in its history.
fn rewritten(repo: &Path, tracking: &str, local: &str) -> Option<Rewritten> {
    let fork_point = run_str(repo, &["merge-base", "--fork-point", tracking, local]).ok()?.trim().to_string();
    // Still in the upstream's history: an ordinary divergence.
    if run(repo, &["merge-base", "--is-ancestor", &fork_point, tracking]).is_ok() {
        return None;
    }
    let now = run_str(repo, &["log", "-1", "--format=%H%x1f%s", tracking, "--"]).ok()?;
    let (sha, subject) = now.trim().split_once('\x1f')?;
    Some(Rewritten {
        own: count_range(repo, &format!("{fork_point}..{local}")),
        fork_point,
        sha: sha.to_string(),
        subject: subject.to_string(),
    })
}

/// Make `branch` pull from `remote`'s copy of it: in a fork, the project's
/// (`upstream/main`) rather than your fork's, or back again. Pushes keep
/// going where they went: switching away from a remote sets it as the
/// branch's `pushRemote` (unless a pushRemote or the repo's
/// `remote.pushDefault` already says where), and switching back to the
/// pushRemote clears it, leaving the config as it was.
pub fn track_remote(repo: &Path, branch: &str, remote: &str) -> Result<String, String> {
    if branch.starts_with('-') {
        return Err("invalid branch".into());
    }
    if remote.starts_with('-') {
        return Err("invalid remote".into());
    }
    let target = format!("{remote}/{branch}");
    if run(repo, &["rev-parse", "--verify", "-q", &format!("refs/remotes/{target}")]).is_err() {
        return Err(format!("There's no {target} to track. Fetch {remote} first."));
    }
    let cfg = |k: &str| run_str(repo, &["config", k]).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let push_key = format!("branch.{branch}.pushRemote");
    let before = cfg(&format!("branch.{branch}.remote"));
    match cfg(&push_key) {
        Some(p) if p == remote => run(repo, &["config", "--unset", &push_key]).map(|_| ())?,
        None if cfg("remote.pushDefault").is_none() => {
            if let Some(old) = before.filter(|b| b != remote) {
                run(repo, &["config", &push_key, &old])?;
            }
        }
        _ => {}
    }
    run(repo, &["branch", &format!("--set-upstream-to={target}"), "--", branch])?;
    let remotes: Vec<String> = run_str(repo, &["remote"]).unwrap_or_default().lines().map(str::to_string).collect();
    Ok(format!("{branch} now pulls from {target} and pushes to {}", push_remote_of(repo, branch, &remotes)))
}

/// Fast-forward a local branch that isn't checked out to its upstream:
/// `git fetch <remote> <merge>:refs/heads/<branch>` (refuses non-fast-forward).
pub fn update_branch(repo: &Path, branch: &str, slot: ChildSlot) -> Result<String, String> {
    if branch.starts_with('-') {
        return Err("invalid branch".into());
    }
    let config = |key: &str| {
        run_str(repo, &["config", &format!("branch.{branch}.{key}")])
            .map(|s| s.trim().to_string())
            .map_err(|_| format!("{branch} has no upstream branch to pull from"))
    };
    let (remote, merge) = (config("remote")?, config("merge")?);
    let spec = format!("{merge}:refs/heads/{branch}");
    run_net(repo, &["fetch", &remote, &spec], slot).map(|o| pull_summary(&o)).map_err(|e| {
        if e.contains("non-fast-forward") || e.contains("rejected") {
            format!("{branch} has diverged from its upstream, so it can't be fast-forwarded")
        } else {
            e
        }
    })
}

/// Fetch a single remote branch, e.g. `origin/feature/x`.
pub fn fetch_remote_branch(repo: &Path, remote_branch: &str, slot: ChildSlot) -> Result<String, String> {
    let (remote, branch) = remote_branch.split_once('/').ok_or("not a remote branch")?;
    if remote.starts_with('-') || branch.starts_with('-') {
        return Err("invalid branch".into());
    }
    run_net(repo, &["fetch", remote, &format!("refs/heads/{branch}:refs/remotes/{remote}/{branch}")], slot)
        .map(|o| fetch_summary(&o))
}

// ---------------------------------------------------------------------------
// Pull requests (through the refs GitHub, GitLab and Gitea publish, no API)
// ---------------------------------------------------------------------------

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FoundPullRequest {
    pub remote: String,
    /// The commit the pull request is at.
    pub sha: String,
    /// The branch to show: `origin/feature-x` when the pull request's branch is
    /// in the repo itself, or `pr/<n>` for one from a fork.
    pub branch: String,
    /// It came from a fork, so it was fetched into `pr/<n>`.
    pub from_fork: bool,
}

/// Find pull request `number` and bring its commits here. The remotes on
/// sites that publish pull requests are asked in turn, `upstream` (a fork's
/// project) first, then `origin`.
pub fn find_pull_request(repo: &Path, number: u64, slot: ChildSlot) -> Result<FoundPullRequest, String> {
    let mut webs: Vec<(String, String)> = crate::forge::remote_webs(repo)
        .into_iter()
        .filter_map(|w| crate::forge::pull_request_ref(&w.kind, number).map(|r| (w.remote, r)))
        .collect();
    if webs.is_empty() {
        return Err(
            "None of the remotes is on a site that publishes pull requests as git refs (GitHub, GitLab, Gitea, Forgejo)"
                .into(),
        );
    }
    webs.sort_by_key(|(r, _)| match r.as_str() {
        "upstream" => 0,
        "origin" => 1,
        _ => 2,
    });
    find_pr_on(repo, &webs, number, slot)
}

/// `find_pull_request` on these remotes, each with the ref its site keeps
/// the pull request under.
fn find_pr_on(
    repo: &Path,
    remotes: &[(String, String)],
    number: u64,
    slot: ChildSlot,
) -> Result<FoundPullRequest, String> {
    // A remote that can't be reached (say its credentials aren't set up) is
    // passed over; its error is reported only if no other has the pull request.
    let mut failed = None;
    for (remote, pr_ref) in remotes {
        if remote.starts_with('-') {
            continue;
        }
        // One call lists the pull request and the remote's branches, as they are now.
        let out = match run_net(repo, &["ls-remote", remote, pr_ref, "refs/heads/*"], slot.clone()) {
            Ok(out) => out,
            Err(e) if e == "cancelled" => return Err(e),
            Err(e) => {
                failed.get_or_insert(e);
                continue;
            }
        };
        let refs: Vec<(&str, &str)> = out.lines().filter_map(|l| l.split_once('\t')).collect();
        let Some(sha) = refs.iter().find(|(_, r)| r == pr_ref).map(|(s, _)| s.to_string()) else {
            continue;
        };
        // A branch there at the pull request's commit is its branch (the default
        // branch only if nothing else is, as a merged one may be).
        let default = crate::forge::remote_default_branch(repo, remote);
        let mut heads: Vec<&str> =
            refs.iter().filter(|(s, _)| *s == sha).filter_map(|(_, r)| r.strip_prefix("refs/heads/")).collect();
        heads.sort_by_key(|h| Some(*h) == default.as_deref());
        if let Some(head) = heads.first().filter(|h| !h.starts_with('-')) {
            let spec = format!("+refs/heads/{head}:refs/remotes/{remote}/{head}");
            run_net(repo, &["fetch", "--no-tags", remote, &spec], slot)?;
            return Ok(FoundPullRequest {
                remote: remote.clone(),
                sha,
                branch: format!("{remote}/{head}"),
                from_fork: false,
            });
        }
        let branch = fetch_pr_ref(repo, remote, number, pr_ref, slot)?;
        return Ok(FoundPullRequest { remote: remote.clone(), sha, branch, from_fork: true });
    }
    if let Some(e) = failed {
        return Err(e);
    }
    let names: Vec<&str> = remotes.iter().map(|(r, _)| r.as_str()).collect();
    Err(format!("There's no pull request #{number} on {}", names.join(" or ")))
}

/// Fetch pull request `number` into a local branch `pr/<number>`, whose upstream
/// is the pull request's ref, so Pull brings in later pushes to it. Returns the
/// branch name.
fn fetch_pr_ref(repo: &Path, remote: &str, number: u64, pr_ref: &str, slot: ChildSlot) -> Result<String, String> {
    if remote.starts_with('-') {
        return Err("invalid remote".into());
    }
    let branch = format!("pr/{number}");
    let local = format!("refs/heads/{branch}");
    let checked_out = crate::git::list_worktrees(repo)?.into_iter().find(|w| w.branch.as_deref() == Some(&branch));
    if let Some(wt) = checked_out {
        return Err(format!("{branch} is checked out in {}: pull there to update it", wt.path));
    }
    super::check_name_clash(repo, "branch", &branch, Some(&local))?;
    // Straight into the branch, not through FETCH_HEAD (which another fetch
    // could overwrite meanwhile). Without `+`, git refuses to move it if that
    // would drop commits.
    let spec = format!("{pr_ref}:{local}");
    run_net(repo, &["fetch", "--no-tags", remote, &spec], slot).map_err(|e| {
        if e.contains("couldn't find remote ref") {
            format!("{remote} has no pull request #{number}")
        } else if e.contains("non-fast-forward") || e.contains("rejected") {
            format!(
                "{branch} has moved apart from the pull request (it was force-pushed, or {branch} has commits of its own). Rename or delete {branch}, then try again."
            )
        } else {
            e
        }
    })?;
    run(repo, &["config", &format!("branch.{branch}.remote"), remote])?;
    run(repo, &["config", &format!("branch.{branch}.merge"), pr_ref])?;
    Ok(branch)
}

/// Every open (or recently closed) pull request's number and head commit on
/// `remote`, from `git ls-remote`. Sites keep the refs of closed ones too, so
/// this says which commits a pull request had, not whether it's open.
pub fn pull_request_heads(repo: &Path, remote: &str, slot: ChildSlot) -> Result<Vec<(u64, String)>, String> {
    if remote.starts_with('-') {
        return Err("invalid remote".into());
    }
    let out = run_net(repo, &["ls-remote", remote, "refs/pull/*/head", "refs/merge-requests/*/head"], slot)?;
    Ok(out
        .lines()
        .filter_map(|l| {
            let (sha, r) = l.split_once('\t')?;
            Some((crate::forge::pull_request_number(r.trim())?, sha.trim().to_string()))
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Push
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushInfo {
    pub remote: String,
    pub remote_branch: String,
    /// False if the branch has no upstream yet (push will set it).
    pub has_upstream: bool,
    /// The remote the branch's upstream is on, if it has one.
    pub upstream_remote: Option<String>,
    /// The upstream's branch on that remote, if it has one (`main` for `origin/main`).
    pub upstream_branch: Option<String>,
    /// The upstream is its remote's default branch.
    pub upstream_is_default: bool,
    /// The upstream is on the remote pushed to, under another name than the branch's (a branch made from
    /// `origin/main` tracks it). The push can then go there or to the branch's own name (`own_name`).
    pub other_name: bool,
    /// Pushing to the branch's own name rather than its upstream's, which makes that the upstream.
    pub own_name: bool,
    /// The push sets the upstream: the branch has none, or `own_name`.
    pub sets_upstream: bool,
    /// Every remote, in `git remote` order, for picking where to push.
    pub remotes: Vec<String>,
    /// Commits to push, and commits on the remote branch we don't have. For a new branch, the commits no
    /// branch on the remote has yet (a branch made from main pushes only its own).
    pub ahead: usize,
    pub behind: usize,
    /// Tags on the commits being pushed (commits no branch on the remote
    /// has yet), which the push can include.
    pub tags: Vec<String>,
    /// The remote has no such branch yet (as far as the last fetch knows): the push creates it.
    pub new_branch: bool,
}

fn count_range(repo: &Path, range: &str) -> usize {
    run_str(repo, &["rev-list", "--count", range, "--"]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

/// Where `branch` would be pushed to, and how it compares with what's there.
///
/// `remote` picks the remote; without one it's the one `git push` would use:
/// `branch.<name>.pushRemote`, then `remote.pushDefault` (both set in a fork
/// workflow, where `origin` is the project and another remote is your fork),
/// then the upstream's remote, then `origin`, then the first remote. The
/// branch goes to its upstream's name on the upstream's remote, and to its
/// own name anywhere else.
///
/// `own_name`: when the upstream has another name than the branch (see
/// `PushInfo::other_name`), push to the branch's own name instead, and track
/// that. Left out, it does when the upstream is the remote's default branch:
/// a branch made from `origin/main` is almost never meant to be pushed there
/// (git's own default, `push.default=simple`, refuses to). Not when the branch
/// is itself a main line, though: a local `master` tracking `origin/main`
/// (after the remote renamed its default) still goes to `main`.
pub fn push_info(repo: &Path, branch: &str, remote: Option<&str>, own_name: Option<bool>) -> Result<PushInfo, String> {
    if branch.starts_with('-') {
        return Err("invalid branch".into());
    }
    let cfg = |k: &str| run_str(repo, &["config", k]).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let (upstream_remote, merge) = (cfg(&format!("branch.{branch}.remote")), cfg(&format!("branch.{branch}.merge")));
    let has_upstream = upstream_remote.is_some() && merge.is_some();
    let upstream_remote = upstream_remote.filter(|_| has_upstream);
    let remotes: Vec<String> =
        run_str(repo, &["remote"]).unwrap_or_default().lines().map(str::to_string).filter(|r| !r.is_empty()).collect();
    let remote = match remote {
        Some(r) if remotes.iter().any(|x| x == r) => r.to_string(),
        Some(r) => return Err(format!("There's no remote called {r}")),
        None => push_remote_of(repo, branch, &remotes),
    };
    let upstream_branch = merge.as_deref().filter(|_| has_upstream).and_then(|m| m.strip_prefix("refs/heads/"));
    let upstream_is_default = match (upstream_remote.as_deref(), upstream_branch) {
        (Some(r), Some(b)) => match crate::forge::remote_default_branch(repo, r) {
            Some(d) => d == b,
            None => crate::git::DEFAULT_NAMES.contains(&b),
        },
        _ => false,
    };
    let other_name =
        upstream_remote.as_deref() == Some(remote.as_str()) && upstream_branch.is_some_and(|b| b != branch);
    let main_line = crate::git::DEFAULT_NAMES.contains(&branch);
    let own_name = other_name && own_name.unwrap_or(upstream_is_default && !main_line);
    let remote_branch = upstream_branch
        .filter(|_| upstream_remote.as_deref() == Some(remote.as_str()) && !own_name)
        .unwrap_or(branch)
        .to_string();
    let sets_upstream = !has_upstream || own_name;
    let upstream_branch = upstream_branch.map(str::to_string);
    let tracking = format!("refs/remotes/{remote}/{remote_branch}");
    let exists = run(repo, &["rev-parse", "--verify", "-q", &tracking]).is_ok();
    let (ahead, behind) = if exists {
        (count_range(repo, &format!("{tracking}..{branch}")), count_range(repo, &format!("{branch}..{tracking}")))
    } else {
        let not_there = run_str(repo, &["rev-list", "--count", branch, "--not", &format!("--remotes={remote}"), "--"]);
        (not_there.ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0), 0)
    };
    let tags = tags_on_unpushed(repo, branch, &remote);
    Ok(PushInfo {
        remote,
        remote_branch,
        has_upstream,
        upstream_remote,
        upstream_branch,
        upstream_is_default,
        other_name,
        own_name,
        sets_upstream,
        remotes,
        ahead,
        behind,
        tags,
        new_branch: !exists,
    })
}

/// Where `git push` would send `branch` (which needn't exist yet): its
/// pushRemote, the repo's pushDefault, its upstream's remote, origin, or the
/// only remote, in that order. `remotes` is the repo's remotes.
pub(super) fn push_remote_of(repo: &Path, branch: &str, remotes: &[String]) -> String {
    let cfg = |k: &str| run_str(repo, &["config", k]).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let known = |r: &String| remotes.contains(r);
    // An upstream counts only when it's complete, as for push_info's `has_upstream`.
    let upstream = cfg(&format!("branch.{branch}.remote")).filter(|_| cfg(&format!("branch.{branch}.merge")).is_some());
    cfg(&format!("branch.{branch}.pushRemote"))
        .filter(known)
        .or_else(|| cfg("remote.pushDefault").filter(known))
        .or(upstream)
        .or_else(|| remotes.iter().find(|r| *r == "origin").cloned())
        .or_else(|| remotes.first().cloned())
        .unwrap_or_else(|| "origin".into())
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

/// Push a local branch to `remote` (or where `push_info` picks), setting an
/// upstream if it has none (or `own_name`, as for `push_info`), along with
/// `tags`, streaming git's and the hooks' output line by line. Returns a short
/// summary such as "pushed to origin/main".
pub fn push_streaming(
    repo: &Path,
    branch: &str,
    remote: Option<&str>,
    own_name: Option<bool>,
    force_with_lease: bool,
    no_verify: bool,
    tags: &[String],
    slot: ChildSlot,
    on_line: impl Fn(&str) + Send + Sync + 'static,
) -> Result<String, String> {
    let info = push_info(repo, branch, remote, own_name)?;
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
    if info.sets_upstream {
        args.push("--set-upstream");
    }
    args.extend([info.remote.as_str(), spec.as_str()]);
    args.extend(tag_specs.iter().map(String::as_str));
    let out = run_streaming(repo, &args, &[], slot, on_line).map_err(|e| {
        if e.contains("[rejected]") || e.contains("non-fast-forward") || e.contains("fetch first") {
            "The remote has commits you don't have. Pull first, or push with --force-with-lease to overwrite them."
                .into()
        } else if e.contains("stale info") {
            "Someone else pushed since your last fetch, so --force-with-lease refused. Fetch and check before forcing."
                .into()
        } else {
            e
        }
    })?;
    Ok(push_summary(&out, &info, tags))
}

/// Turn `git push` output into "created origin/x" / "pushed to origin/x with tag v1".
fn push_summary(out: &str, info: &PushInfo, tags: &[String]) -> String {
    if out.contains("Everything up-to-date") {
        return "already up to date".into();
    }
    let Some(line) = out
        .lines()
        .find(|l| l.contains(&format!("-> {}", info.remote_branch)))
        .or_else(|| out.lines().find(|l| l.contains("->")))
    else {
        return "pushed".into();
    };
    let line = line.trim();
    let verb = if line.starts_with('+') || line.contains("(forced update)") {
        "force-pushed to"
    } else if line.contains("[new branch]") {
        "created"
    } else {
        "pushed to"
    };
    let with_tags = match tags.len() {
        0 => String::new(),
        1 => format!(" with tag {}", tags[0]),
        n => format!(" with {n} tags"),
    };
    format!("{verb} {}/{}{with_tags}", info.remote, info.remote_branch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};
    use std::sync::{Arc, Mutex};

    /// A push without tags or live output.
    fn push(repo: &Path, branch: &str, force_with_lease: bool, no_verify: bool) -> Result<String, String> {
        push_streaming(repo, branch, None, None, force_with_lease, no_verify, &[], Default::default(), |_| {})
    }

    /// Tags on unpushed commits: listed by push_info, flagged by
    /// tag_push_info, and pushed along with the branch when asked.
    #[test]
    fn tags_on_unpushed_commits() {
        use crate::manage::tags::tag_push_info;
        let root = scratch_dir("ptags");
        let origin = root.join("origin.git");
        git(&root, &["init", "-q", "--bare", origin.to_str().unwrap()]);
        let repo = root.join("repo");
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);
        g(&["remote", "add", "origin", origin.to_str().unwrap()]);
        g(&["commit", "-q", "--allow-empty", "-m", "one"]);
        g(&["tag", "v0.1.0"]);
        g(&["push", "-q", "-u", "origin", "main", "refs/tags/v0.1.0"]);
        g(&["commit", "-q", "--allow-empty", "-m", "two"]);
        g(&["tag", "v0.2.0"]); // lightweight
        g(&["tag", "-a", "v0.2.0-notes", "-m", "notes"]); // annotated

        // Only tags on the commit origin doesn't have yet.
        let mut tags = push_info(&repo, "main", None, None).unwrap().tags;
        tags.sort();
        assert_eq!(tags, ["v0.2.0", "v0.2.0-notes"]);

        let info = tag_push_info(&repo, "v0.2.0").unwrap();
        assert!(!info.on_remote);
        assert_eq!(info.branch.as_deref(), Some("main"));
        assert!(tag_push_info(&repo, "v0.1.0").unwrap().on_remote);

        let out = push_streaming(&repo, "main", None, None, false, false, &tags, Default::default(), |_| {}).unwrap();
        assert_eq!(out, "pushed to origin/main with 2 tags");
        let remote_tags = g(&["ls-remote", "--tags", "origin"]);
        assert!(remote_tags.contains("refs/tags/v0.2.0\n") && remote_tags.contains("refs/tags/v0.2.0-notes"));
        assert!(push_info(&repo, "main", None, None).unwrap().tags.is_empty());
        assert!(tag_push_info(&repo, "v0.2.0").unwrap().on_remote);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Fetch prunes deleted remote branches, unless `fetch.prune` or
    /// `remote.<name>.prune` says not to.
    #[test]
    fn fetch_prunes_unless_config_says_not() {
        let root = scratch_dir("prune");
        let up = root.join("up");
        init_repo(&up);
        git(&up, &["commit", "-q", "--allow-empty", "-m", "one"]);
        for b in ["a", "b", "c", "d"] {
            git(&up, &["branch", b]);
        }
        let clone = root.join("clone");
        git(&root, &["clone", "-q", up.to_str().unwrap(), clone.to_str().unwrap()]);
        let has = |b: &str| {
            git(&clone, &["for-each-ref", "--format=%(refname)", "refs/remotes/origin/"])
                .lines()
                .any(|l| l == format!("refs/remotes/origin/{b}"))
        };

        // Nothing configured: pruned. A local branch tracking it is then
        // "gone"; one tracking a branch that's still there, or nothing, isn't.
        git(&clone, &["branch", "--track", "a", "origin/a"]);
        git(&clone, &["branch", "--no-track", "own", "main"]);
        git(&up, &["branch", "-D", "a"]);
        assert_eq!(fetch_all(&clone, false, Default::default()).unwrap(), "1 deleted branch removed");
        assert!(!has("a"));
        let gone = |b: &str| {
            let refs = crate::git::branch_refs(&clone).unwrap();
            refs.iter().find(|r| r.name == b && !r.remote).unwrap().upstream_gone
        };
        assert!(gone("a") && !gone("main") && !gone("own"));
        let pi = pull_info(&clone, "a").unwrap().unwrap();
        assert!(pi.gone && pi.upstream == "origin/a" && pi.behind.is_none());

        // The remote's own setting wins over our default.
        git(&clone, &["config", "remote.origin.prune", "false"]);
        git(&up, &["branch", "-D", "b"]);
        fetch_all(&clone, false, Default::default()).unwrap();
        assert!(has("b"));
        git(&clone, &["config", "--unset", "remote.origin.prune"]);

        // fetch.prune=false is respected.
        git(&clone, &["config", "fetch.prune", "false"]);
        git(&up, &["branch", "-D", "c"]);
        fetch_all(&clone, false, Default::default()).unwrap();
        assert!(has("b") && has("c"));

        // fetch.prune=true prunes, as git would.
        git(&clone, &["config", "fetch.prune", "true"]);
        git(&up, &["branch", "-D", "d"]);
        assert_eq!(fetch_all(&clone, false, Default::default()).unwrap(), "3 deleted branches removed");
        assert!(!has("b") && !has("c") && !has("d"));

        // Fetching one remote prunes the same way; an unknown remote is refused.
        git(&clone, &["config", "--unset", "fetch.prune"]);
        git(&up, &["branch", "e"]);
        fetch_remote(&clone, "origin", Default::default()).unwrap();
        assert!(has("e"));
        git(&up, &["branch", "-D", "e"]);
        assert_eq!(fetch_remote(&clone, "origin", Default::default()).unwrap(), "1 deleted branch removed");
        assert!(fetch_remote(&clone, "nope", Default::default()).is_err());
        assert!(fetch_remote(&clone, "--all", Default::default()).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Pull with uncommitted changes in the way: a plain error naming the
    /// file, then success with autostash, keeping the changes. And whether
    /// the config asks for pulls to rebase.
    #[test]
    fn pull_with_local_changes_and_rebase_config() {
        let root = scratch_dir("pull-local");
        let (up, clone) = (root.join("up"), root.join("clone"));
        init_repo(&up);
        std::fs::write(up.join("f"), "1\n").unwrap();
        std::fs::write(up.join("g"), "1\n").unwrap();
        git(&up, &["add", "-A"]);
        git(&up, &["commit", "-qm", "one"]);
        git(&root, &["clone", "-q", up.to_str().unwrap(), clone.to_str().unwrap()]);
        std::fs::write(up.join("f"), "2\n").unwrap();
        git(&up, &["commit", "-qam", "two"]);
        std::fs::write(clone.join("f"), "mine\n").unwrap();
        let e = pull_worktree(&clone, false, Default::default()).unwrap_err();
        assert!(e.starts_with(LOCAL_CHANGES_IN_THE_WAY), "{e}");
        // Edits to another file: autostash pulls and puts them back.
        git(&clone, &["checkout", "--", "f"]);
        std::fs::write(clone.join("g"), "mine\n").unwrap();
        assert!(pull_worktree(&clone, true, Default::default()).unwrap().starts_with("fast-forwarded"));
        assert_eq!(std::fs::read_to_string(clone.join("g")).unwrap(), "mine\n");
        // Changes that clash with the pull: pulled, and left as an edit with markers.
        std::fs::write(up.join("g"), "theirs\n").unwrap();
        git(&up, &["commit", "-qam", "three"]);
        let out = pull_worktree(&clone, true, Default::default()).unwrap();
        assert!(out.starts_with("fast-forwarded") && out.contains("clash with it in g"), "{out}");
        assert!(std::fs::read_to_string(clone.join("g")).unwrap().contains("<<<<<<<"));
        assert_eq!(git(&clone, &["status", "--porcelain"]).trim(), "M g");

        // Unset unless the system config sets it, as the Git for Windows installer does (pull.rebase=false).
        let system = crate::git::run_str(&clone, &["config", "--get", "pull.rebase"]).ok();
        let expected = system.map(|v| !matches!(v.trim(), "false" | "no" | "off" | "0"));
        assert_eq!(pull_info(&clone, "main").unwrap().unwrap().rebase, expected);
        git(&clone, &["config", "pull.rebase", "true"]);
        assert_eq!(pull_info(&clone, "main").unwrap().unwrap().rebase, Some(true));
        git(&clone, &["config", "branch.main.rebase", "no"]);
        assert_eq!(pull_info(&clone, "main").unwrap().unwrap().rebase, Some(false));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An upstream that was force-pushed is told apart from an ordinary
    /// divergence, with the branch's own commits since, which a rebase from
    /// the fork point replays without the upstream's old version.
    #[test]
    fn rewritten_upstream() {
        let root = scratch_dir("rewritten");
        let (up, clone) = (root.join("up"), root.join("clone"));
        init_repo(&up);
        git(&up, &["commit", "-q", "--allow-empty", "-m", "one"]);
        git(&up, &["commit", "-q", "--allow-empty", "-m", "two"]);
        git(&root, &["clone", "-q", up.to_str().unwrap(), clone.to_str().unwrap()]);
        let info = || pull_info(&clone, "main").unwrap().unwrap();
        let subjects = || git(&clone, &["log", "--format=%s", "main"]);

        // Someone rewrites "two" and force-pushes; you have nothing of your own.
        git(&up, &["commit", "-q", "--amend", "--allow-empty", "-m", "two (rewritten)"]);
        fetch_all(&clone, false, Default::default()).unwrap();
        let r = info().rewritten.expect("rewritten");
        assert_eq!((r.own, r.subject.as_str()), (0, "two (rewritten)"));

        // Now with a commit of your own: only that one is replayed onto the new version.
        git(&clone, &["commit", "-q", "--allow-empty", "-m", "mine"]);
        let r = info().rewritten.expect("rewritten");
        assert_eq!(r.own, 1);
        let done = crate::manage::rebase::rebase_start(
            &clone,
            "origin/main",
            Some(&r.fork_point),
            false,
            Default::default(),
            |_| {},
        );
        assert_eq!(done.unwrap(), "done");
        assert_eq!(subjects().lines().collect::<Vec<_>>(), ["mine", "two (rewritten)", "one"]);

        // An ordinary divergence (both sides added commits) isn't a rewrite.
        git(&up, &["commit", "-q", "--allow-empty", "-m", "three"]);
        git(&clone, &["commit", "-q", "--allow-empty", "-m", "mine 2"]);
        fetch_all(&clone, false, Default::default()).unwrap();
        let i = info();
        assert!(i.ahead == Some(2) && i.behind == Some(1) && i.rewritten.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// In a fork, a branch tracking the fork's copy is told about the
    /// project's, and can switch to it while still pushing to the fork.
    #[test]
    fn track_the_project_in_a_fork() {
        let root = scratch_dir("track-project");
        let (project, fork, work) = (root.join("project.git"), root.join("fork.git"), root.join("work"));
        init_repo(&work);
        git(&work, &["commit", "-q", "--allow-empty", "-m", "one"]);
        for (name, dir) in [("upstream", &project), ("origin", &fork)] {
            git(&root, &["init", "-q", "--bare", dir.to_str().unwrap()]);
            git(&work, &["remote", "add", name, dir.to_str().unwrap()]);
            git(&work, &["push", "-q", name, "main"]);
        }
        git(&work, &["branch", "-q", "-u", "origin/main"]);
        // The project moves on.
        git(&work, &["commit", "-q", "--allow-empty", "-m", "two"]);
        git(&work, &["push", "-q", "upstream", "main"]);
        git(&work, &["reset", "-q", "--hard", "HEAD~1"]);

        let pi = pull_info(&work, "main").unwrap().unwrap();
        assert_eq!(pi.upstream, "origin/main");
        assert_eq!(pi.others.len(), 1);
        assert_eq!((pi.others[0].name.as_str(), pi.others[0].ahead), ("upstream/main", 1));
        assert_eq!(
            track_remote(&work, "main", "upstream").unwrap(),
            "main now pulls from upstream/main and pushes to origin"
        );
        let pi = pull_info(&work, "main").unwrap().unwrap();
        assert_eq!((pi.upstream.as_str(), pi.behind), ("upstream/main", Some(1)));
        assert_eq!((pi.others[0].name.as_str(), pi.others[0].ahead), ("origin/main", 0));
        assert_eq!(push_info(&work, "main", None, None).unwrap().remote, "origin");
        assert!(track_remote(&work, "nope", "upstream").is_err());
        // Back again: the config is as it was.
        assert_eq!(
            track_remote(&work, "main", "origin").unwrap(),
            "main now pulls from origin/main and pushes to origin"
        );
        assert!(crate::git::run(&work, &["config", "branch.main.pushRemote"]).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fetch_pull_and_update() {
        let root = scratch_dir("net");
        // An "upstream" repo, and a clone of it.
        let up = root.join("up");
        init_repo(&up);
        std::fs::write(up.join("f"), "1\n").unwrap();
        git(&up, &["add", "-A"]);
        git(&up, &["commit", "-qm", "one"]);
        git(&up, &["branch", "other"]);
        let clone = root.join("clone");
        git(&root, &["clone", "-q", up.to_str().unwrap(), clone.to_str().unwrap()]);
        git(&clone, &["branch", "--track", "other", "origin/other"]);

        // New upstream commits on both branches.
        std::fs::write(up.join("f"), "2\n").unwrap();
        git(&up, &["commit", "-qam", "two"]);
        git(&up, &["checkout", "-q", "other"]);
        std::fs::write(up.join("g"), "x\n").unwrap();
        git(&up, &["add", "-A"]);
        git(&up, &["commit", "-qm", "other two"]);
        git(&up, &["checkout", "-q", "main"]);

        assert_eq!(fetch_all(&clone, false, Default::default()).unwrap(), "2 branches updated");
        assert_eq!(git(&clone, &["log", "-1", "--format=%s", "origin/main"]).trim(), "two");
        let pi = pull_info(&clone, "main").unwrap().unwrap();
        assert_eq!((pi.upstream.as_str(), pi.gone, pi.behind, pi.ahead), ("origin/main", false, Some(1), Some(0)));
        assert!(pull_worktree(&clone, false, Default::default()).unwrap().starts_with("fast-forwarded"));
        assert_eq!(pull_worktree(&clone, false, Default::default()).unwrap(), "already up to date");
        assert_eq!(pull_info(&clone, "main").unwrap().unwrap().behind, Some(0));
        assert_eq!(git(&clone, &["log", "-1", "--format=%s", "HEAD"]).trim(), "two");
        // A local branch that isn't checked out fast-forwards in place.
        assert!(update_branch(&clone, "other", Default::default()).unwrap().starts_with("fast-forwarded"));
        assert_eq!(git(&clone, &["log", "-1", "--format=%s", "other"]).trim(), "other two");
        assert!(update_branch(&clone, "main-nope", Default::default()).is_err());
        fetch_remote_branch(&clone, "origin/main", Default::default()).unwrap();

        // Push: a new branch gets an upstream; a diverged branch is rejected
        // unless forced with lease. (The upstream "up" has main checked out,
        // so push a different branch.)
        git(&clone, &["checkout", "-q", "-b", "topic"]);
        std::fs::write(clone.join("t"), "t\n").unwrap();
        git(&clone, &["add", "-A"]);
        git(&clone, &["commit", "-qm", "topic one"]);
        assert!(pull_info(&clone, "topic").unwrap().is_none());
        let pi = push_info(&clone, "topic", None, None).unwrap();
        // Only its own commit: the ones before it are on origin already, in main.
        assert!(!pi.has_upstream && pi.remote == "origin" && pi.ahead == 1 && pi.new_branch);
        assert!(push(&clone, "topic", false, false).unwrap().starts_with("created origin/topic"));
        let pi = push_info(&clone, "topic", None, None).unwrap();
        assert!(pi.has_upstream && !pi.new_branch && pi.ahead == 0);
        assert_eq!(push(&clone, "topic", false, false).unwrap(), "already up to date");
        git(&clone, &["commit", "-q", "--amend", "-m", "topic one (rewritten)"]);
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
            git(&clone, &["commit", "-qam", "topic two"]);
            let seen = Arc::new(Mutex::new(Vec::<(std::time::Instant, String)>::new()));
            let s2 = seen.clone();
            push_streaming(&clone, "topic", None, None, false, false, &[], Default::default(), move |l| {
                s2.lock().unwrap().push((std::time::Instant::now(), l.to_string()))
            })
            .unwrap();
            let lines = seen.lock().unwrap();
            let first = lines.iter().position(|(_, l)| l == "hook: checking").expect("hook stdout streamed");
            let second = lines.iter().position(|(_, l)| l == "hook: all good").expect("hook stderr streamed");
            assert!(lines[second].0.duration_since(lines[first].0).as_millis() >= 250, "lines arrive as printed");
            std::fs::write(clone.join("t"), "t3\n").unwrap();
            git(&clone, &["commit", "-qam", "topic three"]);
            let seen2 = Arc::new(Mutex::new(Vec::<String>::new()));
            let s3 = seen2.clone();
            push_streaming(&clone, "topic", None, None, false, true, &[], Default::default(), move |l| {
                s3.lock().unwrap().push(l.into())
            })
            .unwrap();
            assert!(!seen2.lock().unwrap().iter().any(|l| l.starts_with("hook:")), "--no-verify skips the hook");
        }

        let _ = std::fs::remove_dir_all(&root);
    }
    /// The fork workflow: `origin` is the project, `fork` is yours. A push
    /// goes where git's own settings say, or to the remote picked, under the
    /// branch's own name unless that remote holds its upstream.
    #[test]
    fn push_to_a_fork() {
        let root = scratch_dir("fork");
        let (origin, fork) = (root.join("origin.git"), root.join("fork.git"));
        git(&root, &["init", "-q", "--bare", origin.to_str().unwrap()]);
        git(&root, &["init", "-q", "--bare", fork.to_str().unwrap()]);
        let repo = root.join("repo");
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);
        g(&["remote", "add", "origin", origin.to_str().unwrap()]);
        g(&["remote", "add", "fork", fork.to_str().unwrap()]);
        g(&["commit", "-q", "--allow-empty", "-m", "one"]);
        g(&["push", "-q", "-u", "origin", "main"]);
        g(&["fetch", "-q", "origin"]);
        // A branch tracking origin/main, as `git switch -c fix origin/main` makes.
        g(&["switch", "-q", "-c", "fix", "--track", "origin/main"]);
        g(&["commit", "-q", "--allow-empty", "-m", "fix"]);

        // The upstream's remote, but under the branch's own name: the upstream is the default branch.
        let pi = push_info(&repo, "fix", None, None).unwrap();
        assert_eq!((pi.remote.as_str(), pi.remote_branch.as_str()), ("origin", "fix"));
        assert!(pi.other_name && pi.own_name && pi.sets_upstream && pi.upstream_is_default);
        assert_eq!(pi.remotes, ["fork", "origin"]);
        assert_eq!((pi.upstream_remote.as_deref(), pi.upstream_branch.as_deref()), (Some("origin"), Some("main")));
        // Or, if asked, the upstream under its own name.
        let pi = push_info(&repo, "fix", None, Some(false)).unwrap();
        assert_eq!((pi.remote_branch.as_str(), pi.own_name, pi.sets_upstream), ("main", false, false));
        // An upstream that isn't the default branch is where it goes unless asked otherwise.
        g(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/trunk"]);
        let pi = push_info(&repo, "fix", None, None).unwrap();
        assert_eq!((pi.remote_branch.as_str(), pi.upstream_is_default), ("main", false));
        assert_eq!(push_info(&repo, "fix", None, Some(true)).unwrap().remote_branch, "fix");
        g(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);

        // A local main line tracking the default under another name (the remote renamed master to main):
        // it still goes to the upstream, not to a new branch of its own name.
        g(&["branch", "-q", "--track", "master", "origin/main"]);
        let pi = push_info(&repo, "master", None, None).unwrap();
        assert!(pi.other_name && pi.upstream_is_default && !pi.own_name && !pi.sets_upstream);
        assert_eq!(pi.remote_branch, "main");

        // Picking the fork: the branch's own name, compared with the fork.
        let pi = push_info(&repo, "fix", Some("fork"), None).unwrap();
        assert_eq!((pi.remote.as_str(), pi.remote_branch.as_str(), pi.ahead), ("fork", "fix", 2));
        assert!(push_info(&repo, "fix", Some("nope"), None).is_err());

        // remote.pushDefault and branch.<name>.pushRemote choose it too.
        g(&["config", "remote.pushDefault", "fork"]);
        assert_eq!(push_info(&repo, "fix", None, None).unwrap().remote, "fork");
        g(&["config", "branch.fix.pushRemote", "origin"]);
        assert_eq!(push_info(&repo, "fix", None, None).unwrap().remote, "origin");
        g(&["config", "--unset", "branch.fix.pushRemote"]);

        // Pushing there leaves the upstream alone.
        let out =
            push_streaming(&repo, "fix", Some("fork"), None, false, false, &[], Default::default(), |_| {}).unwrap();
        assert_eq!(out, "created fork/fix");
        assert_eq!(g(&["rev-parse", "--abbrev-ref", "fix@{upstream}"]).trim(), "origin/main");
        assert_eq!(g(&["rev-parse", "origin/main"]), g(&["rev-parse", "main"]));
        assert_eq!(push_info(&repo, "fix", None, None).unwrap().ahead, 0);
        g(&["config", "--unset", "remote.pushDefault"]);

        // Pushing to its own name on the upstream's remote tracks that instead, and leaves main alone.
        let out = push_streaming(&repo, "fix", None, None, false, false, &[], Default::default(), |_| {}).unwrap();
        assert_eq!(out, "created origin/fix");
        assert_eq!(g(&["rev-parse", "--abbrev-ref", "fix@{upstream}"]).trim(), "origin/fix");
        assert_eq!(g(&["rev-parse", "origin/main"]), g(&["rev-parse", "main"]));
        assert!(!push_info(&repo, "fix", None, None).unwrap().other_name);

        // A branch with no upstream gets one on the remote it's pushed to.
        g(&["switch", "-q", "-c", "new"]);
        g(&["commit", "-q", "--allow-empty", "-m", "new"]);
        push_streaming(&repo, "new", Some("fork"), None, false, false, &[], Default::default(), |_| {}).unwrap();
        assert_eq!(g(&["rev-parse", "--abbrev-ref", "new@{upstream}"]).trim(), "fork/new");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A fetch from a remote that never answers can be cancelled, and ends at
    /// once with "cancelled". git's transport child (here `sleep`; in real
    /// use, ssh) holds git's output open, so `cancel` must stop the whole
    /// tree. The remote uses git's `ext::` transport, so no network is involved.
    #[cfg(unix)]
    #[test]
    fn a_hung_fetch_can_be_cancelled() {
        let root = scratch_dir("cancel-fetch");
        init_repo(&root);
        git(&root, &["config", "protocol.ext.allow", "always"]);
        git(&root, &["remote", "add", "slow", "ext::sleep 60"]);
        let slot: ChildSlot = Default::default();
        let canceller = slot.clone();
        std::thread::spawn(move || {
            // Wait for the fetch to start, then cancel it.
            for _ in 0..100 {
                std::thread::sleep(std::time::Duration::from_millis(50));
                if canceller.lock().unwrap().is_some() {
                    crate::manage::cancel(&canceller);
                    return;
                }
            }
        });
        let started = std::time::Instant::now();
        let err = fetch_all(&root, false, slot).unwrap_err();
        assert_eq!(err, "cancelled");
        assert!(started.elapsed() < std::time::Duration::from_secs(30), "the fetch ran on after cancelling");
        let _ = std::fs::remove_dir_all(&root);
    }
    /// A pull request is fetched by number into pr/<n>, which then fast-forwards
    /// as the pull request moves and refuses to be overwritten once they part.
    #[test]
    fn fetches_pull_requests_by_number() {
        let root = scratch_dir("pr-fetch");
        let (up, clone) = (root.join("up"), root.join("clone"));
        init_repo(&up);
        let u = |args: &[&str]| git(&up, args);
        std::fs::write(up.join("f"), "1\n").unwrap();
        u(&["add", "-A"]);
        u(&["commit", "-qm", "one"]);
        git(&root, &["clone", "-q", up.to_str().unwrap(), clone.to_str().unwrap()]);
        // What a forge does: the PR's commits under refs/pull/7/head, on no branch.
        u(&["checkout", "-q", "-b", "contrib"]);
        std::fs::write(up.join("f"), "2\n").unwrap();
        u(&["commit", "-qam", "pr one"]);
        u(&["update-ref", "refs/pull/7/head", "HEAD"]);

        let pr = "refs/pull/7/head";
        assert_eq!(fetch_pr_ref(&clone, "origin", 7, pr, Default::default()).unwrap(), "pr/7");
        assert_eq!(git(&clone, &["log", "-1", "--format=%s", "pr/7"]).trim(), "pr one");
        assert_eq!(git(&clone, &["config", "branch.pr/7.merge"]).trim(), pr);
        let heads = pull_request_heads(&clone, "origin", Default::default()).unwrap();
        assert_eq!(heads, vec![(7, u(&["rev-parse", "HEAD"]).trim().to_string())]);

        // The PR gains a commit: fetching again fast-forwards.
        std::fs::write(up.join("f"), "3\n").unwrap();
        u(&["commit", "-qam", "pr two"]);
        u(&["update-ref", "refs/pull/7/head", "HEAD"]);
        fetch_pr_ref(&clone, "origin", 7, pr, Default::default()).unwrap();
        assert_eq!(git(&clone, &["log", "-1", "--format=%s", "pr/7"]).trim(), "pr two");

        // Force-pushed: the local branch isn't overwritten.
        u(&["commit", "-q", "--amend", "-m", "pr two (rewritten)"]);
        u(&["update-ref", "refs/pull/7/head", "HEAD"]);
        let err = fetch_pr_ref(&clone, "origin", 7, pr, Default::default()).unwrap_err();
        assert!(err.contains("moved apart"), "{err}");
        assert_eq!(git(&clone, &["log", "-1", "--format=%s", "pr/7"]).trim(), "pr two");

        let err = fetch_pr_ref(&clone, "origin", 8, "refs/pull/8/head", Default::default()).unwrap_err();
        assert!(err.contains("no pull request #8"), "{err}");
        // A path remote isn't a site with pull requests.
        assert!(find_pull_request(&clone, 7, Default::default()).is_err());

        // Looking one up: a pull request from a branch in the repo itself is that
        // branch, fetched; one from a fork (no branch there has its commit) goes in pr/<n>.
        u(&["update-ref", "refs/pull/9/head", "contrib"]);
        let remotes = |n: u64| vec![("origin".to_string(), format!("refs/pull/{n}/head"))];
        let found = find_pr_on(&clone, &remotes(9), 9, Default::default()).unwrap();
        assert_eq!((found.branch.as_str(), found.from_fork), ("origin/contrib", false));
        assert_eq!(git(&clone, &["rev-parse", "origin/contrib"]).trim(), found.sha);
        u(&["checkout", "-q", "--detach"]);
        std::fs::write(up.join("f"), "fork\n").unwrap();
        u(&["commit", "-qam", "from a fork"]);
        u(&["update-ref", "refs/pull/10/head", "HEAD"]);
        let found = find_pr_on(&clone, &remotes(10), 10, Default::default()).unwrap();
        assert_eq!((found.branch.as_str(), found.from_fork), ("pr/10", true));
        let err = find_pr_on(&clone, &remotes(11), 11, Default::default()).unwrap_err();
        assert_eq!(err, "There's no pull request #11 on origin");

        // A remote that can't be reached is passed over for the next one.
        git(&clone, &["remote", "add", "broken", root.join("missing").to_str().unwrap()]);
        let both = vec![("broken".to_string(), pr.to_string()), ("origin".to_string(), pr.to_string())];
        assert_eq!(find_pr_on(&clone, &both, 7, Default::default()).unwrap().remote, "origin");
        assert!(find_pr_on(&clone, &both[..1], 7, Default::default()).is_err());

        // A branch named `pr` gets the clear error, not git's "cannot lock ref".
        git(&clone, &["branch", "-q", "-D", "pr/7", "pr/10"]);
        git(&clone, &["branch", "pr", "main"]);
        let err = fetch_pr_ref(&clone, "origin", 12, pr, Default::default()).unwrap_err();
        assert!(err.contains("named “pr” already exists"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
