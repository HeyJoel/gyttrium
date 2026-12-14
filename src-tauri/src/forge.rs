//! Web pages for a repo's remotes: where a remote's repo lives on the web
//! (GitHub, GitLab, Gitea/Forgejo, Bitbucket, Azure DevOps), worked out from
//! its URL alone. There are no API calls and no tokens: the frontend builds
//! links from the base URL and the kind (`lib/forge.ts`), and pull requests
//! are fetched by number through the refs these hosts publish.
//!
//! A remote's kind can be set by hand for a self-hosted server whose name
//! doesn't give it away: `remote.<name>.gyttriumWeb` in the repo's config
//! (one of [`KINDS`], or `none` for no links). Git keeps it with the remote,
//! so renaming or removing the remote takes it along.

use crate::git::{run, run_str};
use crate::panics::Lock;
use serde::Serialize;
use std::path::Path;

/// The kinds of site links can be made for. "other" has only a home page.
pub const KINDS: [&str; 6] = ["github", "gitlab", "gitea", "bitbucket", "azure", "other"];

/// The config key holding a remote's kind, when set by hand.
pub fn kind_key(remote: &str) -> String {
    format!("remote.{remote}.gyttriumWeb")
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteWeb {
    pub remote: String,
    /// One of [`KINDS`].
    pub kind: String,
    /// The repo's home page, e.g. `https://github.com/owner/repo`.
    pub base: String,
    /// What to call the site in menus: "GitHub", or the host for a server of one's own.
    pub site: String,
}

/// A remote URL split into the web server and the repo's path on it.
#[derive(Debug, PartialEq)]
struct Parsed {
    /// `https`, or `http` for a remote that's plain http.
    scheme: &'static str,
    /// Host, with the port for http(s) remotes (an ssh port isn't the web server's).
    host: String,
    path: String,
    /// Came from an ssh / scp-style URL, whose host may be an alias in ~/.ssh/config.
    ssh: bool,
}

/// Split a remote URL: https, ssh://, git://, or scp-style `user@host:path`.
/// Local paths and file:// URLs have no web page.
fn parse(url: &str) -> Option<Parsed> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    // `git_port`: the URL's port is git's own (ssh or git://), not the web server's.
    let (scheme, ssh, git_port, rest) = if lower.starts_with("https://") {
        ("https", false, false, &url[8..])
    } else if lower.starts_with("http://") {
        ("http", false, false, &url[7..])
    } else if let Some(p) = ["ssh://", "git+ssh://", "ssh+git://", "git://"].iter().find(|p| lower.starts_with(*p)) {
        // git:// is git's own protocol, not ssh, so its host is never an ssh alias.
        ("https", *p != "git://", true, &url[p.len()..])
    } else if url.contains("://") {
        return None;
    } else {
        // scp-style needs a host before the colon that isn't a Windows drive letter.
        let (host, path) = url.split_once(':')?;
        if host.contains(['/', '\\']) || path.starts_with('\\') || (host.len() < 2 && !host.contains('@')) {
            return None;
        }
        let host = host.rsplit('@').next().unwrap_or(host);
        return finish("https", host, path, true);
    };
    let (authority, path) = rest.split_once('/')?;
    let host = authority.rsplit('@').next().unwrap_or(authority);
    // An ssh or git:// port is that server's; the web is on the standard one.
    let host = if git_port { host.split(':').next().unwrap_or(host) } else { host };
    finish(scheme, host, path, ssh)
}

fn finish(scheme: &'static str, host: &str, path: &str, ssh: bool) -> Option<Parsed> {
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_end_matches('/');
    // A repo is at least owner/name.
    if host.is_empty() || !path.contains('/') || path.split('/').any(str::is_empty) {
        return None;
    }
    Some(Parsed { scheme, host: host.to_ascii_lowercase(), path: path.to_string(), ssh })
}

/// The kind of site a host is, judged by its name.
fn detect(host: &str) -> &'static str {
    let h = host.split(':').next().unwrap_or(host);
    let is = |name: &str| h == name || h.ends_with(&format!(".{name}"));
    if is("github.com") || is("ghe.com") || h.starts_with("github.") {
        "github"
    } else if is("gitlab.com") || h.starts_with("gitlab.") {
        "gitlab"
    } else if is("codeberg.org") || h.starts_with("gitea.") || h.starts_with("forgejo.") {
        "gitea"
    } else if is("bitbucket.org") {
        "bitbucket"
    } else if is("dev.azure.com") || is("visualstudio.com") {
        "azure"
    } else {
        "other"
    }
}

/// The repo's home page. Azure DevOps's ssh URLs differ from its web ones:
/// `ssh.dev.azure.com:v3/org/project/repo` is `dev.azure.com/org/project/_git/repo`.
fn home(p: &Parsed, kind: &str) -> String {
    if kind == "azure"
        && let Some(rest) = p.path.strip_prefix("v3/")
        && let [org, project, repo] = rest.split('/').collect::<Vec<_>>()[..]
    {
        return if p.host.ends_with("visualstudio.com") {
            format!("https://{org}.visualstudio.com/{project}/_git/{repo}")
        } else {
            format!("https://dev.azure.com/{org}/{project}/_git/{repo}")
        };
    }
    format!("{}://{}/{}", p.scheme, p.host, p.path)
}

fn site_name(host: &str, kind: &str) -> String {
    match (host, kind) {
        ("github.com", _) => "GitHub".into(),
        ("gitlab.com", _) => "GitLab".into(),
        ("codeberg.org", _) => "Codeberg".into(),
        ("bitbucket.org", _) => "Bitbucket".into(),
        (_, "azure") => "Azure DevOps".into(),
        _ => host.to_string(),
    }
}

/// Hosts that are what they say, so `ssh_hostname` never asks ssh about them.
const KNOWN_SSH_HOSTS: [&str; 9] = [
    "github.com",
    "ssh.github.com",
    "gitlab.com",
    "altssh.gitlab.com",
    "bitbucket.org",
    "altssh.bitbucket.org",
    "codeberg.org",
    "ssh.dev.azure.com",
    "vs-ssh.visualstudio.com",
];

/// The real host behind an ssh host alias (`git@work:org/repo`, with `Host work`
/// and `HostName github.com` in ~/.ssh/config), from `ssh -G`, which prints the
/// settings ssh would use without connecting. None if it's not an alias.
///
/// `ssh -G` evaluates the user's config as ssh does, so a `Match exec` line in
/// it runs its command, as it also does on every fetch and push over ssh. To
/// keep that rare, well-known hosts are never asked about, and each other host
/// is asked once a session.
fn ssh_hostname(alias: &str) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    if KNOWN_SSH_HOSTS.contains(&alias) || alias.starts_with('-') {
        return None;
    }
    let cache = CACHE.get_or_init(Default::default);
    if let Some(found) = cache.locked().get(alias) {
        return found.clone();
    }
    let found = ssh_g(None, alias);
    cache.locked().insert(alias.to_string(), found.clone());
    found
}

/// `ssh -G alias` (with `-F config` if given) and its `hostname`, if that differs from the alias.
fn ssh_g(config: Option<&Path>, alias: &str) -> Option<String> {
    let ssh = crate::sysenv::which("ssh")?;
    let mut cmd = std::process::Command::new(ssh);
    if let Some(c) = config {
        cmd.arg("-F").arg(c);
    }
    cmd.args(["-G", alias]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let host = text.lines().find_map(|l| l.strip_prefix("hostname "))?.trim().to_ascii_lowercase();
    (!host.is_empty() && host != alias.to_ascii_lowercase()).then_some(host)
}

/// The web host for an ssh-only host name: GitHub, GitLab and Bitbucket take ssh
/// on port 443 at `ssh.github.com`, `altssh.gitlab.com` and `altssh.bitbucket.org`.
fn web_host(host: &str) -> String {
    for site in ["github.com", "gitlab.com", "bitbucket.org"] {
        if host == format!("ssh.{site}") || host == format!("altssh.{site}") {
            return site.to_string();
        }
    }
    host.to_string()
}

/// The web page for a remote URL. `set` is the kind chosen by hand, if any
/// ("none" turns links off).
fn web_for(remote: &str, url: &str, set: Option<&str>) -> Option<RemoteWeb> {
    web_for_with(remote, url, set, &ssh_hostname)
}

/// `web_for`, with `ssh_host` saying what an ssh host is an alias for.
fn web_for_with(
    remote: &str,
    url: &str,
    set: Option<&str>,
    ssh_host: &dyn Fn(&str) -> Option<String>,
) -> Option<RemoteWeb> {
    if set == Some("none") {
        return None;
    }
    let mut p = parse(url)?;
    // An ssh host may be an alias (`Host work` … `HostName github.com`).
    if p.ssh
        && let Some(real) = ssh_host(&p.host)
    {
        p.host = real;
    }
    p.host = web_host(&p.host);
    let kind = set.filter(|k| KINDS.contains(k)).unwrap_or_else(|| detect(&p.host));
    Some(RemoteWeb {
        remote: remote.to_string(),
        kind: kind.to_string(),
        base: home(&p, kind),
        site: site_name(&p.host, kind),
    })
}

/// Every kind set by hand in the repo, by remote name.
fn set_kinds(repo: &Path) -> Vec<(String, String)> {
    run_str(repo, &["config", "--get-regexp", r"^remote\..*\.gyttriumweb$"])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (key, value) = l.split_once(' ')?;
            let name = key.strip_prefix("remote.")?.strip_suffix(".gyttriumweb")?;
            Some((name.to_string(), value.trim().to_ascii_lowercase()))
        })
        .collect()
}

/// The web page of each remote that has one, in `git remote` order.
pub fn remote_webs(repo: &Path) -> Vec<RemoteWeb> {
    remotes(repo).webs
}

/// A repo's remotes: every one's name, and the web pages of those that have one.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Remotes {
    pub names: Vec<String>,
    pub webs: Vec<RemoteWeb>,
}

pub fn remotes(repo: &Path) -> Remotes {
    let set = set_kinds(repo);
    let listed = run_str(repo, &["remote", "-v"]).unwrap_or_default();
    let mut out = Remotes { names: Vec::new(), webs: Vec::new() };
    for line in listed.lines().filter(|l| l.ends_with("(fetch)")) {
        let mut parts = line.split_whitespace();
        let (Some(name), Some(url)) = (parts.next(), parts.next()) else { continue };
        out.names.push(name.to_string());
        let chosen = set.iter().find(|(n, _)| n == name).map(|(_, k)| k.as_str());
        out.webs.extend(web_for(name, url, chosen));
    }
    out
}

/// What `web_for` detects for a URL, ignoring any kind set by hand, for the
/// settings dialog's "Automatic (GitHub)".
pub fn detected_kind(url: &str) -> Option<String> {
    web_for("", url, None).map(|w| w.kind)
}

/// The repo's home page for a remote URL, as [`remote_webs`] gives it for a
/// remote: two URLs for the same repo (https and ssh, say) give the same page.
pub fn web_home(url: &str) -> Option<String> {
    web_for("", url, None).map(|w| w.base)
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebTarget {
    pub web: RemoteWeb,
    /// The commit, in full (the request may have been `HEAD`).
    pub sha: String,
    /// The commit is on this remote, so a link to it works.
    pub pushed: bool,
    /// When it isn't: a branch on the remote to link to instead (the
    /// worktree branch's upstream, or the remote's default branch).
    pub fallback: Option<String>,
}

/// Where to link a commit: the first remote with a web page that has it,
/// trying the current branch's upstream remote first, then `origin`, then
/// the others. If none has it, the first of those, with a branch there to
/// link to instead.
pub fn web_target(worktree: &Path, rev: &str) -> Result<Option<WebTarget>, String> {
    if rev.starts_with('-') {
        return Err("invalid commit".into());
    }
    let sha = run_str(worktree, &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")])
        .map_err(|_| format!("{rev} isn't a commit"))?
        .trim()
        .to_string();
    let sha = sha.as_str();
    let mut webs = remote_webs(worktree);
    if webs.is_empty() {
        return Ok(None);
    }
    let upstream = run_str(worktree, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{upstream}"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let upstream_remote =
        upstream.as_deref().and_then(|u| webs.iter().find(|w| u.starts_with(&format!("{}/", w.remote))));
    let first = upstream_remote.map(|w| w.remote.clone()).unwrap_or_else(|| "origin".into());
    webs.sort_by_key(|w| w.remote != first);
    for w in &webs {
        if on_remote(worktree, sha, &w.remote) {
            return Ok(Some(WebTarget { web: w.clone(), sha: sha.to_string(), pushed: true, fallback: None }));
        }
    }
    let web = webs.swap_remove(0);
    let fallback = upstream
        .and_then(|u| u.strip_prefix(&format!("{}/", web.remote)).map(str::to_string))
        .or_else(|| remote_default_branch(worktree, &web.remote));
    Ok(Some(WebTarget { web, sha: sha.to_string(), pushed: false, fallback }))
}

/// Whether any of `remote`'s branches (as last fetched) has the commit. The
/// default branch is tried first, which settles most commits quickly.
pub fn on_remote(worktree: &Path, sha: &str, remote: &str) -> bool {
    if let Some(d) = remote_default_branch(worktree, remote)
        && run(worktree, &["merge-base", "--is-ancestor", sha, &format!("refs/remotes/{remote}/{d}")]).is_ok()
    {
        return true;
    }
    run_str(
        worktree,
        &["for-each-ref", "--count=1", "--contains", sha, "--format=%(refname)", &format!("refs/remotes/{remote}/")],
    )
    .is_ok_and(|s| !s.trim().is_empty())
}

/// The branch `<remote>/HEAD` points at, e.g. `main`.
pub fn remote_default_branch(worktree: &Path, remote: &str) -> Option<String> {
    let head = run_str(worktree, &["symbolic-ref", "-q", &format!("refs/remotes/{remote}/HEAD")]).ok()?;
    head.trim().strip_prefix(&format!("refs/remotes/{remote}/")).map(str::to_string)
}

/// The ref a pull request's commits are published under on this kind of
/// site, or None if it doesn't publish them.
pub fn pull_request_ref(kind: &str, number: u64) -> Option<String> {
    match kind {
        "github" | "gitea" => Some(format!("refs/pull/{number}/head")),
        "gitlab" => Some(format!("refs/merge-requests/{number}/head")),
        _ => None,
    }
}

/// The pull request number in a ref from [`pull_request_ref`].
pub fn pull_request_number(r: &str) -> Option<u64> {
    let rest = r.strip_prefix("refs/pull/").or_else(|| r.strip_prefix("refs/merge-requests/"))?;
    rest.strip_suffix("/head")?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    fn base(url: &str) -> Option<(String, String)> {
        // Not the real ~/.ssh/config, which would make the results depend on the machine.
        web_for_with("origin", url, None, &|_| None).map(|w| (w.kind, w.base))
    }
    fn pair(kind: &str, base: &str) -> Option<(String, String)> {
        Some((kind.to_string(), base.to_string()))
    }

    #[test]
    fn parses_remote_urls() {
        let gh = pair("github", "https://github.com/owner/repo");
        assert_eq!(base("https://github.com/owner/repo.git"), gh);
        assert_eq!(base("https://github.com/owner/repo/"), gh);
        assert_eq!(base("https://user:token@github.com/owner/repo"), gh);
        assert_eq!(base("git@github.com:owner/repo.git"), gh);
        assert_eq!(base("ssh://git@github.com:22/owner/repo.git"), gh);
        assert_eq!(base("  git@GitHub.com:owner/repo  "), gh);
        assert_eq!(base("git://github.com:9418/owner/repo.git"), gh);
        // git:// isn't ssh, so its host is never looked up as an ssh alias.
        assert!(!parse("git://github.com/owner/repo").unwrap().ssh);
        assert!(parse("ssh://git@github.com/owner/repo").unwrap().ssh);
        assert_eq!(base("git@gitlab.com:group/sub/repo.git"), pair("gitlab", "https://gitlab.com/group/sub/repo"));
        assert_eq!(
            base("https://gitlab.example.com:8443/team/app.git"),
            pair("gitlab", "https://gitlab.example.com:8443/team/app")
        );
        assert_eq!(base("http://git.example.com/a/b"), pair("other", "http://git.example.com/a/b"));
        assert_eq!(base("git@codeberg.org:me/thing.git"), pair("gitea", "https://codeberg.org/me/thing"));
        assert_eq!(
            base("https://me@bitbucket.org/team/repo.git"),
            pair("bitbucket", "https://bitbucket.org/team/repo")
        );
        assert_eq!(
            base("https://org@dev.azure.com/org/proj/_git/repo"),
            pair("azure", "https://dev.azure.com/org/proj/_git/repo")
        );
        assert_eq!(
            base("git@ssh.dev.azure.com:v3/org/proj/repo"),
            pair("azure", "https://dev.azure.com/org/proj/_git/repo")
        );
        assert_eq!(
            base("org@vs-ssh.visualstudio.com:v3/org/proj/repo"),
            pair("azure", "https://org.visualstudio.com/proj/_git/repo")
        );
        // Not web pages: local paths, file URLs, a bare host.
        for url in [
            "/srv/git/repo.git",
            "C:\\repos\\x",
            "C:/repos/x",
            "file:///srv/repo",
            "../other",
            "https://github.com",
            "",
        ] {
            assert_eq!(base(url), None, "{url}");
        }
    }

    #[test]
    fn a_kind_set_by_hand_wins() {
        let w = web_for_with("origin", "git@git.corp.example:team/app.git", Some("gitlab"), &|_| None).unwrap();
        assert_eq!(
            (w.kind.as_str(), w.base.as_str(), w.site.as_str()),
            ("gitlab", "https://git.corp.example/team/app", "git.corp.example")
        );
        assert_eq!(web_for_with("origin", "git@github.com:a/b", Some("none"), &|_| None), None);
        assert_eq!(web_for_with("origin", "git@github.com:a/b", None, &|_| None).unwrap().site, "GitHub");
    }

    /// Aliases resolve through ssh itself (here with a config of the test's own,
    /// not the machine's); GitHub's ssh over port 443 is still GitHub on the web.
    #[test]
    fn follows_ssh_host_aliases() {
        assert_eq!(ssh_hostname("github.com"), None, "a known host isn't asked about");
        assert_eq!(web_host("ssh.github.com"), "github.com");
        assert_eq!(web_host("altssh.gitlab.com"), "gitlab.com");
        let w = web_for_with("origin", "ssh://git@ssh.github.com:443/me/app.git", None, &|_| None).unwrap();
        assert_eq!((w.kind.as_str(), w.base.as_str()), ("github", "https://github.com/me/app"));
        if crate::sysenv::which("ssh").is_none() {
            return; // nothing more to check without ssh
        }
        let root = scratch_dir("ssh-config");
        let config = root.join("config");
        std::fs::write(
            &config,
            "Host github-work gh-* !gh-old\n  HostName github.com\nHost *.corp\n  HostName %h.example.com\n",
        )
        .unwrap();
        let host = |alias: &str| ssh_g(Some(&config), alias);
        assert_eq!(host("github-work").as_deref(), Some("github.com"));
        assert_eq!(host("gh-personal").as_deref(), Some("github.com"));
        assert_eq!(host("gh-old"), None);
        assert_eq!(host("git.corp").as_deref(), Some("git.corp.example.com"));
        assert_eq!(host("elsewhere"), None);
        let lookup = |a: &str| host(a);
        let w = web_for_with("origin", "git@github-work:me/app.git", None, &lookup).unwrap();
        assert_eq!((w.kind.as_str(), w.base.as_str()), ("github", "https://github.com/me/app"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pull_request_refs() {
        assert_eq!(pull_request_ref("github", 12).as_deref(), Some("refs/pull/12/head"));
        assert_eq!(pull_request_ref("gitlab", 3).as_deref(), Some("refs/merge-requests/3/head"));
        assert_eq!(pull_request_ref("bitbucket", 3), None);
        assert_eq!(pull_request_number("refs/pull/12/head"), Some(12));
        assert_eq!(pull_request_number("refs/merge-requests/3/head"), Some(3));
        assert_eq!(pull_request_number("refs/heads/main"), None);
    }

    #[test]
    fn finds_the_remote_with_the_commit() {
        let root = scratch_dir("forge");
        let (origin, work) = (root.join("origin.git"), root.join("work"));
        git(&root, &["init", "-q", "--bare", "-b", "main", origin.to_str().unwrap()]);
        init_repo(&work);
        let g = |args: &[&str]| git(&work, args);
        std::fs::write(work.join("a"), "1").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "one"]);
        g(&["remote", "add", "origin", origin.to_str().unwrap()]);
        g(&["push", "-q", "-u", "origin", "main"]);
        g(&["remote", "set-head", "origin", "main"]);
        // A path has no web page. Once fetched, the URL can change to one that has.
        assert!(web_target(&work, "HEAD").unwrap().is_none());
        g(&["remote", "set-url", "origin", "https://github.com/me/app.git"]);
        let pushed = g(&["rev-parse", "HEAD"]).trim().to_string();
        std::fs::write(work.join("a"), "2").unwrap();
        g(&["commit", "-qam", "two"]);
        let local = g(&["rev-parse", "HEAD"]).trim().to_string();

        let t = web_target(&work, &pushed).unwrap().unwrap();
        assert_eq!((t.web.base.as_str(), t.pushed), ("https://github.com/me/app", true));
        assert_eq!(web_target(&work, "HEAD").unwrap().unwrap().sha, local);
        let t = web_target(&work, &local).unwrap().unwrap();
        assert_eq!((t.pushed, t.fallback.as_deref()), (false, Some("main")));

        g(&["config", &kind_key("origin"), "none"]);
        assert!(remote_webs(&work).is_empty());
        // Every remote is named, with or without a web page.
        assert_eq!(remotes(&work).names, vec!["origin".to_string()]);
        g(&["config", &kind_key("origin"), "gitea"]);
        assert_eq!(remote_webs(&work)[0].kind, "gitea");
        let _ = std::fs::remove_dir_all(&root);
    }
}
