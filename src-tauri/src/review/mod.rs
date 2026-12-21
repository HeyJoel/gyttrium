//! Pull request comments: reading a pull request's review threads and
//! conversation, replying, and resolving, for repos where the user has turned
//! them on.
//!
//! Every call to a site goes through that site's own command-line tool (`gh`
//! for GitHub), which keeps the user's sign-in: Gyttrium never sees, asks for
//! or stores a credential. A site without such a tool isn't supported.
//!
//! The model here is the same for every site; each site's module
//! ([`github`]) turns its API's answers into it. Which remote's pull requests
//! to show is set per repo, in the repo's own config
//! (`gyttrium.reviewRemote`), so it stays with the repo; unset means off.

mod cli;
mod github;

use crate::forge;
use crate::git::run_str;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The repo config key naming the remote whose pull requests are shown
/// (set in the Repository settings dialog, `manage::settings`).
pub const REMOTE_KEY: &str = "gyttrium.reviewRemote";

/// A repo on a site: what a provider needs to find it.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// The web host, e.g. `github.com` (with a port, if the site has one).
    pub host: String,
    /// The repo's path on the site, e.g. `owner/name`.
    pub path: String,
}

impl Target {
    /// The repo a remote's web page is for.
    fn of(web: &forge::RemoteWeb) -> Option<Target> {
        let rest = web.base.split_once("://")?.1;
        let (host, path) = rest.split_once('/')?;
        (!host.is_empty() && !path.is_empty()).then(|| Target { host: host.to_string(), path: path.to_string() })
    }
}

/// Who the site's tool is signed in as, and what they may do in the repo.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// The tool's name, e.g. "GitHub CLI".
    pub tool: String,
    pub login: String,
    /// They may comment, reply and resolve (not only read).
    pub can_write: bool,
}

/// A pull request, as found for a branch.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestSummary {
    pub number: u64,
    pub title: String,
    pub url: String,
    /// "open", "closed" or "merged".
    pub state: String,
    pub draft: bool,
    pub head_sha: String,
    /// The repo its branch is in (`owner/name` on the same site), if the site still has it.
    #[serde(skip)]
    pub head_repo: Option<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    /// The site's id for it, passed back to comment on it.
    pub id: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub state: String,
    pub draft: bool,
    pub author: String,
    /// The description, as Markdown.
    pub body: String,
    pub created: String,
    pub head_branch: String,
    pub base_branch: String,
    pub head_sha: String,
    pub reactions: Vec<Reaction>,
    /// The signed-in user may change its description.
    pub can_edit: bool,
}

/// A comment: in a thread, or on the pull request itself.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewComment {
    pub id: String,
    pub author: String,
    /// Markdown.
    pub body: String,
    /// ISO 8601.
    pub created: String,
    pub url: String,
    pub reactions: Vec<Reaction>,
    /// The signed-in user may change its text.
    pub can_edit: bool,
    /// The signed-in user may delete it.
    pub can_delete: bool,
    /// In the signed-in user's review that isn't submitted yet: only they can see it.
    pub pending: bool,
}

/// The kinds of reaction, as the app names them: GitHub's set, which the other sites' can be mapped onto.
pub const REACTIONS: &[&str] = &["thumbs_up", "thumbs_down", "laugh", "hooray", "confused", "heart", "rocket", "eyes"];

/// The people who reacted to a comment one way (only kinds someone has used are listed).
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reaction {
    /// One of [`REACTIONS`].
    pub content: String,
    pub count: u32,
    /// Whether the signed-in user is one of them.
    pub mine: bool,
}

/// A thread of comments on a file: on some of its lines, or on the whole file.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewThread {
    pub id: String,
    /// Repo-relative, with `/`.
    pub path: String,
    /// On the whole file, not a line.
    pub file_level: bool,
    /// The side of the diff: "old" (removed lines) or "new".
    pub side: String,
    /// The side of the first line, which may differ from `side`: a range can start on a removed line and end on
    /// an added one.
    pub start_side: String,
    /// The lines (1-based, inclusive) in the pull request as it is now; None
    /// when the code has changed since (`outdated`) or it's on the whole file.
    pub line: Option<u32>,
    pub start_line: Option<u32>,
    /// The lines when the comment was written, in `original_commit`.
    pub original_line: Option<u32>,
    pub original_start_line: Option<u32>,
    /// The commit the lines are in now (current threads) and when written.
    pub commit: Option<String>,
    pub original_commit: Option<String>,
    /// The review the thread was started in (its first comment's), if the site says.
    pub review: Option<String>,
    pub outdated: bool,
    pub resolved: bool,
    pub resolved_by: Option<String>,
    pub can_reply: bool,
    pub can_resolve: bool,
    pub can_unresolve: bool,
    /// The diff around the lines when the comment was written, ending at its last line.
    pub diff_hunk: Option<String>,
    pub comments: Vec<ReviewComment>,
}

/// A submitted review: its verdict and summary. Its line comments are in threads.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub id: String,
    pub author: String,
    pub body: String,
    /// "approved", "changes_requested", "commented", "dismissed" or "pending".
    pub state: String,
    pub submitted: Option<String>,
    pub url: String,
    pub reactions: Vec<Reaction>,
    /// The signed-in user may change its summary.
    pub can_edit: bool,
    /// The commit it's on: a pending review's new comments must be written on it.
    pub commit: Option<String>,
}

/// Everything said on a pull request.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub pull_request: PullRequest,
    /// Who's signed in (to mark their own comments).
    pub viewer: String,
    pub can_write: bool,
    pub threads: Vec<ReviewThread>,
    /// Comments on the pull request itself, not on a file.
    pub comments: Vec<ReviewComment>,
    pub reviews: Vec<Review>,
}

/// A new comment on some lines, to post with a review.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewThread {
    pub path: String,
    /// "old" (removed lines) or "new".
    pub side: String,
    /// The last line, and the first if it's on several (1-based, in that side's text). Unused on a file.
    pub line: u32,
    pub start_line: Option<u32>,
    pub body: String,
    /// On the whole file rather than some of its lines.
    #[serde(default)]
    pub file_level: bool,
}

/// What a review says about the pull request as a whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Comment,
    Approve,
    RequestChanges,
}

impl Verdict {
    fn parse(s: &str) -> Result<Verdict, String> {
        match s {
            "comment" => Ok(Verdict::Comment),
            "approve" => Ok(Verdict::Approve),
            "request_changes" => Ok(Verdict::RequestChanges),
            _ => Err(format!("“{s}” isn't a kind of review.")),
        }
    }
}

/// What's being edited: each kind is changed differently on the sites.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Editable {
    /// A comment on the pull request itself.
    Comment,
    /// A comment in a thread on some lines or a file.
    ThreadComment,
    /// A review's summary.
    Review,
    /// The pull request's description.
    PullRequest,
}

impl Editable {
    fn parse(s: &str) -> Result<Editable, String> {
        match s {
            "comment" => Ok(Editable::Comment),
            "thread_comment" => Ok(Editable::ThreadComment),
            "review" => Ok(Editable::Review),
            "pull_request" => Ok(Editable::PullRequest),
            _ => Err(format!("“{s}” isn't something that can be changed.")),
        }
    }
}

/// What a site's provider does. Errors are messages for people.
trait Provider {
    /// Why it can't be used on this computer (its tool isn't installed), if it can't.
    fn unavailable(&self) -> Option<String>;
    fn account(&self, t: &Target) -> Result<Account, String>;
    /// The pull requests whose head is `branch`, newest first.
    fn find(&self, t: &Target, branch: &str) -> Result<Vec<PullRequestSummary>, String>;
    fn conversation(&self, t: &Target, number: u64) -> Result<Conversation, String>;
    fn reply(&self, t: &Target, thread: &str, body: &str) -> Result<ReviewComment, String>;
    fn set_resolved(&self, t: &Target, thread: &str, resolved: bool) -> Result<(), String>;
    /// A comment on the pull request itself; `pr` is its `PullRequest::id`.
    fn comment(&self, t: &Target, pr: &str, body: &str) -> Result<ReviewComment, String>;
    /// Change the text of `subject` (by id), a thing of kind `kind`, and return its text as the site keeps it.
    fn edit(&self, t: &Target, kind: Editable, subject: &str, body: &str) -> Result<String, String>;
    /// Post a review of the pull request at `commit` (its head): a summary (may be empty) and comments on lines.
    /// With `pending` (the signed-in user's review that isn't submitted yet, by id), the comments are added to it
    /// and it's submitted, since the sites allow only one such review each.
    #[allow(clippy::too_many_arguments)]
    fn submit(
        &self,
        t: &Target,
        pr: &str,
        pending: Option<&str>,
        commit: &str,
        verdict: Verdict,
        body: &str,
        threads: &[NewThread],
    ) -> Result<(), String>;
    /// Delete `subject` (by id), a thing of kind `kind`: a comment, or a review that isn't submitted yet.
    fn delete(&self, t: &Target, kind: Editable, subject: &str) -> Result<(), String>;
    /// Add (`on`) or take back the signed-in user's reaction to `subject` (a comment, review or pull request,
    /// by id), and return its reactions after.
    fn react(&self, t: &Target, subject: &str, content: &str, on: bool) -> Result<Vec<Reaction>, String>;
    /// A file attached to a comment (`from`, by id, if known), at `url` on the site: in a private repo the
    /// page can't load it itself. Only attachments are read, never any other page of the site. With `bytes`,
    /// never a signed URL: its contents.
    fn attachment(&self, t: &Target, url: &str, from: Option<&str>, bytes: bool) -> Result<Attachment, String>;
}

/// An attachment, as a provider can give it.
enum Attachment {
    /// Its contents, read with the tool's sign-in.
    Bytes(Vec<u8>),
    /// A URL on the site's content host that loads it without a sign-in, for a while (a signed URL).
    Url(String),
}

/// The provider for a kind of site, or why there isn't one.
fn provider(kind: &str, site: &str) -> Result<&'static dyn Provider, String> {
    match kind {
        "github" => Ok(&github::GitHub),
        _ => Err(format!("Pull request comments aren't supported for {site} yet.")),
    }
}

/// The site and provider for one of the repo's remotes.
fn target(repo: &Path, remote: &str) -> Result<(&'static dyn Provider, Target), String> {
    let web = forge::remote_webs(repo)
        .into_iter()
        .find(|w| w.remote == remote)
        .ok_or_else(|| format!("The remote {remote} has no web page."))?;
    let p = provider(&web.kind, &web.site)?;
    if let Some(why) = p.unavailable() {
        return Err(why);
    }
    let t = Target::of(&web).ok_or_else(|| format!("Couldn't tell which repo {remote} is on {}.", web.site))?;
    Ok((p, t))
}

/// The remote whose pull request comments the repo shows, if it shows them.
pub fn remote_setting(repo: &Path) -> Option<String> {
    run_str(repo, &["config", "--local", "--get", REMOTE_KEY])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// For each kind of site (`forge::KINDS`), why its pull request comments can't be shown (an unsupported
/// site, or its tool isn't installed), or None if they can.
pub fn support() -> BTreeMap<String, Option<String>> {
    let name = |k: &str| match k {
        "github" => "GitHub",
        "gitlab" => "GitLab",
        "gitea" => "Gitea and Forgejo",
        "bitbucket" => "Bitbucket",
        "azure" => "Azure DevOps",
        _ => "this site",
    };
    forge::KINDS
        .iter()
        .map(|k| {
            let why = match provider(k, name(k)) {
                Ok(p) => p.unavailable(),
                Err(why) => Some(why),
            };
            (k.to_string(), why)
        })
        .collect()
}

pub fn account(repo: &Path, remote: &str) -> Result<Account, String> {
    let (p, t) = target(repo, remote)?;
    p.account(&t)
}

/// The pull request for `branch`: its open one, else the most recent. Only pull requests from a repo
/// that's one of this repo's remotes count, so a fork's branch of the same name isn't taken for ours.
pub fn find(repo: &Path, remote: &str, branch: &str) -> Result<Option<PullRequestSummary>, String> {
    let (p, t) = target(repo, remote)?;
    let ours: Vec<String> = forge::remote_webs(repo)
        .iter()
        .filter_map(Target::of)
        .filter(|o| o.host.eq_ignore_ascii_case(&t.host))
        .map(|o| o.path)
        .collect();
    Ok(pick(p.find(&t, branch)?, &ours))
}

/// Of the pull requests found for a branch, the one from one of `ours` (repo paths): its open one, else
/// the most recent.
fn pick(found: Vec<PullRequestSummary>, ours: &[String]) -> Option<PullRequestSummary> {
    let mut found: Vec<_> = found
        .into_iter()
        .filter(|pr| pr.head_repo.as_ref().is_some_and(|h| ours.iter().any(|o| o.eq_ignore_ascii_case(h))))
        .collect();
    let open = found.iter().position(|pr| pr.state == "open");
    match open {
        Some(i) => Some(found.swap_remove(i)),
        None => found.into_iter().next(),
    }
}

pub fn conversation(repo: &Path, remote: &str, number: u64) -> Result<Conversation, String> {
    let (p, t) = target(repo, remote)?;
    p.conversation(&t, number)
}

/// A comment's text, checked: the sites reject an empty one with a less clear message.
fn body(text: &str) -> Result<&str, String> {
    let text = text.trim_end();
    if text.trim().is_empty() { Err("The comment is empty.".into()) } else { Ok(text) }
}

pub fn reply(repo: &Path, remote: &str, thread: &str, text: &str) -> Result<ReviewComment, String> {
    let (p, t) = target(repo, remote)?;
    p.reply(&t, thread, body(text)?)
}

pub fn set_resolved(repo: &Path, remote: &str, thread: &str, resolved: bool) -> Result<(), String> {
    let (p, t) = target(repo, remote)?;
    p.set_resolved(&t, thread, resolved)
}

pub fn comment(repo: &Path, remote: &str, pr: &str, text: &str) -> Result<ReviewComment, String> {
    let (p, t) = target(repo, remote)?;
    p.comment(&t, pr, body(text)?)
}

/// Change the text of a comment, a review's summary or the pull request's description (`kind`, as
/// [`Editable::parse`] reads it). Only a description may be left empty.
pub fn edit(repo: &Path, remote: &str, kind: &str, subject: &str, text: &str) -> Result<String, String> {
    let kind = Editable::parse(kind)?;
    let text = match kind {
        Editable::PullRequest => text.trim_end(),
        _ => body(text)?,
    };
    let (p, t) = target(repo, remote)?;
    p.edit(&t, kind, subject, text)
}

/// Post a review: comments on lines, with an optional summary, as of `commit`. With `pending`, they're added to
/// that review (the signed-in user's, not submitted yet), which is then submitted.
#[allow(clippy::too_many_arguments)]
pub fn submit(
    repo: &Path,
    remote: &str,
    pr: &str,
    pending: Option<&str>,
    commit: &str,
    verdict: &str,
    summary: &str,
    threads: &[NewThread],
) -> Result<(), String> {
    let verdict = Verdict::parse(verdict)?;
    match verdict {
        // A pending review may have comments of its own.
        Verdict::Comment if pending.is_none() && threads.is_empty() && summary.trim().is_empty() => {
            return Err("The review has no comments.".into());
        }
        Verdict::RequestChanges if summary.trim().is_empty() => {
            return Err("Say what needs to change in the review's comment.".into());
        }
        _ => {}
    }
    for th in threads {
        body(&th.body)?;
        if th.file_level {
            continue;
        }
        if th.side != "old" && th.side != "new" {
            return Err(format!("A comment on {} is on no side of the diff.", th.path));
        }
        if th.line == 0 || th.start_line.is_some_and(|s| s == 0 || s > th.line) {
            return Err(format!("A comment on {} has lines that don't make sense.", th.path));
        }
    }
    if !commit.chars().all(|c| c.is_ascii_hexdigit()) || commit.len() < 7 {
        return Err("The review isn't on a commit.".into());
    }
    let (p, t) = target(repo, remote)?;
    p.submit(&t, pr, pending, commit, verdict, summary.trim_end(), threads)
}

/// Delete a comment, or a review that isn't submitted yet (`kind`, as [`Editable::parse`] reads it).
pub fn delete(repo: &Path, remote: &str, kind: &str, subject: &str) -> Result<(), String> {
    let kind = Editable::parse(kind)?;
    if kind == Editable::PullRequest {
        return Err("A pull request can't be deleted here.".into());
    }
    let (p, t) = target(repo, remote)?;
    p.delete(&t, kind, subject)
}

/// React to a comment, review or pull request (`subject`, its id), or take the reaction back.
pub fn react(repo: &Path, remote: &str, subject: &str, content: &str, on: bool) -> Result<Vec<Reaction>, String> {
    if !REACTIONS.contains(&content) {
        return Err(format!("“{content}” isn't a reaction."));
    }
    let (p, t) = target(repo, remote)?;
    p.react(&t, subject, content, on)
}

/// The largest attachment shown.
const IMAGE_MAX_BYTES: usize = 20 * 1024 * 1024;

/// An image attached to a pull request comment (`from`, by id, if known): a data URL, or (unless `data`) a
/// signed URL on the site's content host that loads it for a few minutes. Read through the site's tool, since
/// in a private repo only someone signed in can see it. `data` is for when the page can't use a signed URL:
/// it expired before it loaded, or the image is being copied (the page can't read back another site's).
pub fn image(repo: &Path, remote: &str, url: &str, from: Option<&str>, data: bool) -> Result<String, String> {
    use base64::Engine;
    let (p, t) = target(repo, remote)?;
    let bytes = match p.attachment(&t, url, from, data)? {
        Attachment::Url(signed) => return Ok(signed),
        Attachment::Bytes(bytes) => bytes,
    };
    if bytes.len() > IMAGE_MAX_BYTES {
        return Err("The image is too large to show.".into());
    }
    let mime = image_mime(&bytes).ok_or_else(|| {
        if bytes.trim_ascii_start().starts_with(b"<") {
            // An organization's single sign-on answers a tool's sign-in with its sign-in page.
            format!("{} sent a web page (its sign-in page, perhaps) instead of the image.", t.host)
        } else {
            "That attachment isn't an image.".into()
        }
    })?;
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}

/// Download a signed URL on a site's content host, which carries its own permission: nothing of the user's
/// sign-in is sent. At most IMAGE_MAX_BYTES, and redirects aren't followed, so it can't lead anywhere else.
/// Uses the system's proxy settings, as the page would.
fn download(url: &str) -> Result<Vec<u8>, String> {
    use std::time::Duration;
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        // The one the updater uses. Deprecated only for lacking post-quantum key exchange, which needs aws-lc-rs:
        // a second crypto library in the app. Fails only if another thread has just installed one, which will do.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    // Without the URL, whose signature shouldn't end up in a toast.
    let failed = |e: reqwest::Error| format!("Couldn't download the image: {}", e.without_url());
    tauri::async_runtime::block_on(async {
        let client = reqwest::Client::builder()
            .user_agent("Gyttrium")
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(failed)?;
        let mut res = client.get(url).send().await.map_err(failed)?;
        if !res.status().is_success() {
            return Err(format!("Couldn't download the image: its link answered {}.", res.status()));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(failed)? {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > IMAGE_MAX_BYTES {
                return Err("The image is too large to show.".into());
            }
        }
        Ok(bytes)
    })
}

/// What kind of image `bytes` are, from how they start (attachments' URLs don't say).
fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    let at = |i: usize, sig: &[u8]| bytes.get(i..i + sig.len()) == Some(sig);
    Some(if at(0, b"\x89PNG") {
        "image/png"
    } else if at(0, b"\xff\xd8\xff") {
        "image/jpeg"
    } else if at(0, b"GIF8") {
        "image/gif"
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        "image/webp"
    } else if at(4, b"ftypavif") {
        "image/avif"
    } else if at(0, b"BM") {
        "image/bmp"
    } else {
        // An SVG is text: an <svg> element near the start, after any XML declaration or comments.
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_ascii_lowercase();
        if head.trim_start().starts_with('<') && head.contains("<svg") {
            "image/svg+xml"
        } else {
            return None;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{init_repo, scratch_dir};

    #[test]
    fn picks_our_own_pull_request() {
        let pr = |number, state: &str, head: Option<&str>| PullRequestSummary {
            number,
            title: String::new(),
            url: String::new(),
            state: state.into(),
            draft: false,
            head_sha: String::new(),
            head_repo: head.map(String::from),
        };
        let ours = vec!["me/app".to_string(), "Up/App".to_string()];
        // A fork's open pull request from a branch of the same name is passed over for our closed one.
        let found = vec![pr(3, "open", Some("stranger/app")), pr(2, "closed", Some("me/app")), pr(1, "merged", None)];
        assert_eq!(pick(found, &ours).map(|p| p.number), Some(2));
        // Our open one wins over our more recent closed one; repo names match whatever their case.
        let found = vec![pr(5, "closed", Some("me/app")), pr(4, "open", Some("up/app"))];
        assert_eq!(pick(found, &ours).map(|p| p.number), Some(4));
        assert_eq!(pick(vec![pr(6, "open", Some("stranger/app"))], &ours), None);
    }

    #[test]
    fn target_from_web_page() {
        let web = |base: &str| forge::RemoteWeb {
            remote: "origin".into(),
            kind: "github".into(),
            base: base.into(),
            site: "GitHub".into(),
        };
        assert_eq!(
            Target::of(&web("https://github.com/owner/name")),
            Some(Target { host: "github.com".into(), path: "owner/name".into() })
        );
        assert_eq!(
            Target::of(&web("https://ghe.example.com:8443/team/repo")),
            Some(Target { host: "ghe.example.com:8443".into(), path: "team/repo".into() })
        );
        assert_eq!(Target::of(&web("https://github.com")), None);
    }

    #[test]
    fn which_sites_are_supported() {
        let s = support();
        assert_eq!(s.len(), forge::KINDS.len());
        assert!(s["bitbucket"].as_deref().unwrap().contains("aren't supported for Bitbucket"));
        // GitHub needs gh, which may or may not be installed here; either way it's a known kind.
        assert!(s.contains_key("github"));
    }

    #[test]
    fn reviews_are_checked_before_posting() {
        let dir = scratch_dir("review-submit");
        init_repo(&dir);
        let th = |body: &str, line: u32, start: Option<u32>| NewThread {
            path: "a.rs".into(),
            side: "new".into(),
            line,
            start_line: start,
            body: body.into(),
            file_level: false,
        };
        let sha = "0123456789abcdef0123456789abcdef01234567";
        let c = "comment";
        assert!(submit(&dir, "origin", "PR_1", None, sha, c, " ", &[]).unwrap_err().contains("no comments"));
        assert!(submit(&dir, "origin", "PR_1", None, sha, "request_changes", " ", &[]).unwrap_err().contains("change"));
        assert!(submit(&dir, "origin", "PR_1", None, sha, "merge", "x", &[]).unwrap_err().contains("kind of review"));
        assert!(submit(&dir, "origin", "PR_1", None, sha, c, "", &[th(" ", 3, None)]).unwrap_err().contains("empty"));
        assert!(
            submit(&dir, "origin", "PR_1", None, sha, c, "", &[th("x", 3, Some(5))]).unwrap_err().contains("lines")
        );
        assert!(
            submit(&dir, "origin", "PR_1", None, "HEAD", c, "", &[th("x", 3, None)]).unwrap_err().contains("commit")
        );
        // A comment on a file has no lines to check.
        let mut file = th("x", 0, None);
        file.file_level = true;
        // Checked, then: this repo has no such remote.
        assert!(
            submit(&dir, "origin", "PR_1", None, sha, c, "", &[th("x", 3, Some(2)), file])
                .unwrap_err()
                .contains("no web page")
        );
        // A pending review may be submitted with no new comments: it has its own.
        assert!(submit(&dir, "origin", "PR_1", Some("R"), sha, c, "", &[]).unwrap_err().contains("no web page"));
        // Approving needs no comment.
        assert!(submit(&dir, "origin", "PR_1", None, sha, "approve", "", &[]).unwrap_err().contains("no web page"));
    }

    #[test]
    fn a_pull_request_isnt_deleted() {
        let dir = scratch_dir("review-delete");
        init_repo(&dir);
        assert!(delete(&dir, "origin", "pull_request", "PR_1").unwrap_err().contains("can't be deleted"));
        assert!(delete(&dir, "origin", "issue", "X").unwrap_err().contains("can be changed"));
        assert!(delete(&dir, "origin", "thread_comment", "C1").unwrap_err().contains("no web page"));
    }

    #[test]
    fn only_known_reactions() {
        let dir = scratch_dir("review-react");
        init_repo(&dir);
        assert!(react(&dir, "origin", "C1", "THUMBS_UP", true).unwrap_err().contains("isn't a reaction"));
        assert!(react(&dir, "origin", "C1", "heart", true).unwrap_err().contains("no web page"));
    }

    #[test]
    fn images_are_known_by_their_bytes() {
        assert_eq!(image_mime(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(image_mime(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(image_mime(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(image_mime(b"<?xml version=\"1.0\"?>\n<svg xmlns=\"\">"), Some("image/svg+xml"));
        assert_eq!(image_mime(b"<!DOCTYPE html><html>"), None);
        assert_eq!(image_mime(b"PK\x03\x04"), None);
    }

    #[test]
    fn empty_comments_are_refused() {
        assert!(body("  \n ").is_err());
        assert_eq!(body("Looks good\n\n").unwrap(), "Looks good");
    }
}
