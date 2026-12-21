//! GitHub (and GitHub Enterprise), through the GitHub CLI's `gh api graphql`.
//! GraphQL rather than REST, since only GraphQL has review threads and
//! whether they're resolved. Requests go to gh on stdin, so comment text is
//! never a command-line argument.

use super::cli;
use super::{
    Account, Attachment, Conversation, Editable, NewThread, Provider, PullRequest, PullRequestSummary, REACTIONS,
    Reaction, Review, ReviewComment, ReviewThread, Target, Verdict,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;

pub struct GitHub;

const TOOL: &str = "GitHub CLI";

/// Where gh's installers put it, for when it isn't on PATH.
const KNOWN: &[&str] = &[
    "/opt/homebrew/bin/gh",
    "/usr/local/bin/gh",
    "/usr/bin/gh",
    "/home/linuxbrew/.linuxbrew/bin/gh",
    "/snap/bin/gh",
    "~/.local/bin/gh",
    "%ProgramFiles%\\GitHub CLI\\gh.exe",
    "%LOCALAPPDATA%\\Programs\\GitHub CLI\\gh.exe",
];

fn gh() -> Option<PathBuf> {
    cli::find("gh", KNOWN)
}

fn split(t: &Target) -> Result<(&str, &str), String> {
    t.path
        .split_once('/')
        .filter(|(o, n)| !o.is_empty() && !n.is_empty() && !n.contains('/'))
        .ok_or_else(|| format!("{} isn't an owner/name repo on GitHub.", t.path))
}

/// Run a GraphQL query or mutation and return its `data`.
fn graphql(t: &Target, query: &str, variables: Value) -> Result<Value, String> {
    let gh = gh().ok_or_else(missing)?;
    let request = json!({ "query": query, "variables": variables }).to_string();
    let args = ["api", "graphql", "--hostname", &t.host, "--input", "-"];
    let env = [("GH_PROMPT_DISABLED", "1"), ("GH_NO_UPDATE_NOTIFIER", "1"), ("GH_PAGER", "")];
    match cli::run(&gh, &args, &env, request.as_bytes()) {
        Ok(out) => {
            let v: Value =
                serde_json::from_str(&out).map_err(|e| format!("GitHub sent an answer that couldn't be read: {e}"))?;
            if let Some(msg) = graphql_error(&v) {
                return Err(explain(&msg, &t.host));
            }
            Ok(v.get("data").cloned().unwrap_or(Value::Null))
        }
        Err(f) => {
            // GraphQL errors come back as JSON on stdout, with a summary on stderr.
            let msg = serde_json::from_str::<Value>(&f.stdout).ok().and_then(|v| graphql_error(&v)).unwrap_or(f.stderr);
            Err(explain(&msg, &t.host))
        }
    }
}

/// Whether `url` is a file attached to a comment on `host`: `/user-attachments/assets/<id>`, or the older
/// `/<owner>/<repo>/assets/<n>/<id>`. Nothing else on the site is read with the user's sign-in.
fn is_attachment(host: &str, url: &str) -> bool {
    let Some(path) = url.strip_prefix("https://").and_then(|r| r.strip_prefix(host)).and_then(|r| r.strip_prefix('/'))
    else {
        return false;
    };
    let id = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let name = |s: &str| {
        !s.is_empty() && !s.starts_with('.') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    match path.split('/').collect::<Vec<_>>().as_slice() {
        ["user-attachments", "assets", a] => id(a),
        [owner, repo, "assets", n, a] => name(owner) && name(repo) && n.bytes().all(|b| b.is_ascii_digit()) && id(a),
        _ => false,
    }
}

fn graphql_error(v: &Value) -> Option<String> {
    let errors = v.get("errors")?.as_array()?;
    let msgs: Vec<&str> = errors.iter().filter_map(|e| e.get("message")?.as_str()).collect();
    (!msgs.is_empty()).then(|| msgs.join("\n"))
}

fn missing() -> String {
    "Pull request comments on GitHub need the GitHub CLI (gh). Install it from https://cli.github.com, sign in with `gh auth login`, then try again.".into()
}

/// gh's error, as something to act on.
fn explain(msg: &str, host: &str) -> String {
    let msg = msg.trim();
    let msg = msg.strip_prefix("gh: ").unwrap_or(msg);
    let lower = msg.to_ascii_lowercase();
    let login =
        if host == "github.com" { "gh auth login".to_string() } else { format!("gh auth login --hostname {host}") };
    if lower.contains("gh auth login") || lower.contains("not logged in") || lower.contains("no oauth token") {
        format!("The GitHub CLI isn't signed in to {host}. Run `{login}` in a terminal, then try again.")
    } else if lower.contains("bad credentials") || lower.contains("http 401") {
        format!(
            "The GitHub CLI's sign-in to {host} has expired or been revoked. Run `{login}` in a terminal, then try again."
        )
    } else if lower.contains("resource not accessible") || lower.contains("must have push access") {
        format!("Your GitHub account can't do that in this repo ({msg}).")
    } else if lower.contains("error connecting to") || lower.contains("could not resolve host") {
        format!("Couldn't reach {host}. Check your connection, then try again.")
    } else if msg.is_empty() {
        "The GitHub CLI failed without saying why.".into()
    } else {
        msg.to_string()
    }
}

/// Read an attachment, in the comment `from` (by id) if it's known.
///
/// An attachment's URL on the site needs a browser's sign-in, and an organization's single sign-on, which gh's
/// token can't pass, makes the site answer with its sign-in page instead. So the comment's rendered HTML is
/// read through the API first: it names each attachment by a signed URL on GitHub's content host, which loads
/// with no sign-in for a few minutes (downloaded here if `bytes`). Failing that, the attachment is read with
/// gh's sign-in (which gh sends only to the site, not to where it redirects).
fn attachment(t: &Target, url: &str, from: Option<&str>, bytes: bool) -> Result<Attachment, String> {
    if !is_attachment(&t.host, url) {
        return Err(format!("{url} isn't a file attached to a comment on {}.", t.host));
    }
    if let Some(id) = from
        && let Ok(data) =
            graphql(t, "query($id: ID!) { node(id: $id) { ... on Comment { bodyHTML } } }", json!({ "id": id }))
        && let Some(signed) = data.pointer("/node/bodyHTML").and_then(Value::as_str).and_then(|h| signed_url(h, url))
    {
        if !bytes {
            return Ok(Attachment::Url(signed));
        }
        if let Ok(data) = super::download(&signed) {
            return Ok(Attachment::Bytes(data));
        }
    }
    let gh = gh().ok_or_else(missing)?;
    let env = [("GH_PROMPT_DISABLED", "1"), ("GH_NO_UPDATE_NOTIFIER", "1"), ("GH_PAGER", "")];
    cli::run_bytes(&gh, &["api", url], &env, b"").map(Attachment::Bytes).map_err(|f| explain(&f.stderr, &t.host))
}

/// Where GitHub's rendered HTML serves private attachments from, signed.
const SIGNED_IMAGES: &str = "https://private-user-images.githubusercontent.com/";

/// The signed URL `html` (a comment's rendered HTML) gives the attachment at `url`: one on GitHub's content
/// host whose file is named `<n>-<the attachment's id>`, as the HTML writes it.
fn signed_url(html: &str, url: &str) -> Option<String> {
    let id = url.rsplit('/').next().filter(|id| !id.is_empty())?;
    html.match_indices(SIGNED_IMAGES).find_map(|(at, _)| {
        let rest = &html[at..];
        let end = rest.find(|c: char| c == '"' || c == '\'' || c == '<' || c == '>' || c.is_whitespace())?;
        let found = rest[..end].replace("&amp;", "&");
        let path = found[SIGNED_IMAGES.len()..].split(['?', '#']).next()?;
        let name = path.rsplit('/').next()?;
        let (n, file) = name.split_once('-')?;
        let named = file.strip_prefix(id).is_some_and(|ext| ext.is_empty() || ext.starts_with('.'));
        (named && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some(found)
    })
}

// --- reading GitHub's answers ------------------------------------------------

#[derive(Deserialize)]
struct Actor {
    login: String,
}

/// A deleted account shows as GitHub's "ghost".
fn login(a: Option<Actor>) -> String {
    a.map(|a| a.login).unwrap_or_else(|| "ghost".into())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhComment {
    id: String,
    author: Option<Actor>,
    body: String,
    created_at: String,
    url: String,
    #[serde(default)]
    diff_hunk: Option<String>,
    #[serde(default)]
    commit: Option<Oid>,
    #[serde(default)]
    original_commit: Option<Oid>,
    #[serde(default)]
    pull_request_review: Option<Id>,
    #[serde(default)]
    reaction_groups: Option<Vec<GhReactionGroup>>,
    #[serde(default)]
    viewer_can_update: bool,
    #[serde(default)]
    viewer_can_delete: bool,
    /// A review comment's: "PENDING" while its review isn't submitted.
    #[serde(default)]
    state: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhReactionGroup {
    content: String,
    viewer_has_reacted: bool,
    reactors: Count,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Count {
    total_count: u32,
}

/// GitHub's reaction groups as the app's: the kinds someone has used, in GitHub's order.
fn reactions(groups: Option<Vec<GhReactionGroup>>) -> Vec<Reaction> {
    groups
        .unwrap_or_default()
        .into_iter()
        .filter(|g| g.reactors.total_count > 0 || g.viewer_has_reacted)
        .map(|g| Reaction {
            content: g.content.to_ascii_lowercase(),
            count: g.reactors.total_count.max(g.viewer_has_reacted as u32),
            mine: g.viewer_has_reacted,
        })
        .filter(|r| REACTIONS.contains(&r.content.as_str()))
        .collect()
}

#[derive(Deserialize)]
struct Id {
    id: String,
}

#[derive(Deserialize)]
struct Oid {
    oid: String,
}

impl GhComment {
    fn into_comment(self) -> ReviewComment {
        ReviewComment {
            id: self.id,
            author: login(self.author),
            body: self.body,
            created: self.created_at,
            url: self.url,
            reactions: reactions(self.reaction_groups),
            can_edit: self.viewer_can_update,
            can_delete: self.viewer_can_delete,
            pending: self.state.as_deref() == Some("PENDING"),
        }
    }
}

#[derive(Deserialize)]
struct Nodes<T> {
    nodes: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhThread {
    id: String,
    is_resolved: bool,
    is_outdated: bool,
    path: String,
    line: Option<u32>,
    start_line: Option<u32>,
    original_line: Option<u32>,
    original_start_line: Option<u32>,
    diff_side: String,
    start_diff_side: Option<String>,
    subject_type: Option<String>,
    viewer_can_reply: bool,
    viewer_can_resolve: bool,
    viewer_can_unresolve: bool,
    resolved_by: Option<Actor>,
    comments: Nodes<GhComment>,
}

fn side(s: &str) -> String {
    if s == "LEFT" { "old" } else { "new" }.into()
}

impl GhThread {
    fn into_thread(self) -> ReviewThread {
        let file_level = self.subject_type.as_deref() == Some("FILE");
        let first = self.comments.nodes.first();
        let commit = first.and_then(|c| c.commit.as_ref()).map(|c| c.oid.clone());
        let original_commit = first.and_then(|c| c.original_commit.as_ref()).map(|c| c.oid.clone());
        let review = first.and_then(|c| c.pull_request_review.as_ref()).map(|r| r.id.clone());
        // The hunk is the same on every comment of a thread; a file-level one has none worth showing.
        let diff_hunk =
            if file_level { None } else { first.and_then(|c| c.diff_hunk.clone()).filter(|h| !h.is_empty()) };
        // GitHub gives a file-level thread line 1; it isn't on a line.
        let (line, start_line, original_line, original_start_line) = if file_level {
            (None, None, None, None)
        } else {
            (self.line, self.start_line, self.original_line, self.original_start_line)
        };
        ReviewThread {
            id: self.id,
            path: self.path,
            file_level,
            side: side(&self.diff_side),
            start_side: side(self.start_diff_side.as_deref().unwrap_or(&self.diff_side)),
            line,
            start_line,
            original_line,
            original_start_line,
            commit,
            original_commit,
            review,
            outdated: self.is_outdated,
            resolved: self.is_resolved,
            resolved_by: self.resolved_by.map(|a| a.login),
            can_reply: self.viewer_can_reply,
            can_resolve: self.viewer_can_resolve,
            can_unresolve: self.viewer_can_unresolve,
            diff_hunk,
            comments: self.comments.nodes.into_iter().map(GhComment::into_comment).collect(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhReview {
    id: String,
    author: Option<Actor>,
    body: String,
    state: String,
    submitted_at: Option<String>,
    url: String,
    #[serde(default)]
    reaction_groups: Option<Vec<GhReactionGroup>>,
    #[serde(default)]
    viewer_can_update: bool,
    #[serde(default)]
    commit: Option<Oid>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page<T> {
    page_info: PageInfo,
    nodes: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhPullRequest {
    id: String,
    number: u64,
    title: String,
    url: String,
    state: String,
    is_draft: bool,
    author: Option<Actor>,
    body: String,
    created_at: String,
    head_ref_name: String,
    base_ref_name: String,
    head_ref_oid: String,
    #[serde(default)]
    reaction_groups: Option<Vec<GhReactionGroup>>,
    #[serde(default)]
    viewer_can_update: bool,
    review_threads: Page<GhThread>,
    comments: Page<GhComment>,
    reviews: Page<GhReview>,
}

fn state(s: &str) -> String {
    s.to_ascii_lowercase()
}

/// A new comment as GitHub's `DraftPullRequestReviewThread`.
fn draft_thread(th: &NewThread) -> Value {
    let side = if th.side == "old" { "LEFT" } else { "RIGHT" };
    let mut v = json!({ "path": th.path, "line": th.line, "side": side, "body": th.body });
    if let Some(start) = th.start_line.filter(|&s| s != th.line) {
        v["startLine"] = json!(start);
        v["startSide"] = json!(side);
    }
    v
}

/// Whether a permission lets its holder comment (GitHub's `RepositoryPermission`).
fn can_write(permission: &str) -> bool {
    matches!(permission, "ADMIN" | "MAINTAIN" | "WRITE" | "TRIAGE")
}

const COMMENT: &str = "fragment C on PullRequestReviewComment { id author { login } body createdAt url diffHunk commit { oid } originalCommit { oid } pullRequestReview { id } state viewerCanUpdate viewerCanDelete reactionGroups { content viewerHasReacted reactors { totalCount } } }";
const THREAD: &str = "fragment T on PullRequestReviewThread { id isResolved isOutdated path line startLine originalLine originalStartLine diffSide startDiffSide subjectType viewerCanReply viewerCanResolve viewerCanUnresolve resolvedBy { login } comments(first: 100) { nodes { ...C } } }";
const ISSUE_COMMENT: &str = "fragment I on IssueComment { id author { login } body createdAt url viewerCanUpdate viewerCanDelete reactionGroups { content viewerHasReacted reactors { totalCount } } }";
const REVIEW: &str = "fragment R on PullRequestReview { id author { login } body state submittedAt url commit { oid } viewerCanUpdate reactionGroups { content viewerHasReacted reactors { totalCount } } }";
const PAGE: &str = "pageInfo { hasNextPage endCursor }";

/// One of a pull request's lists, from `after` on (the first page comes with the pull request).
fn more<T: for<'de> Deserialize<'de>>(
    t: &Target,
    number: u64,
    (list, spread, fragments): List,
    after: String,
) -> Result<Page<T>, String> {
    let (owner, name) = split(t)?;
    let q = format!(
        "query($owner: String!, $name: String!, $number: Int!, $after: String) {{ repository(owner: $owner, name: $name) {{ pullRequest(number: $number) {{ {list}(first: 100, after: $after) {{ {PAGE} nodes {{ ...{spread} }} }} }} }} }} {fragments}"
    );
    let data = graphql(t, &q, json!({ "owner": owner, "name": name, "number": number, "after": after }))?;
    let page = data.pointer(&format!("/repository/pullRequest/{list}")).cloned().unwrap_or(Value::Null);
    serde_json::from_value(page).map_err(|e| format!("GitHub sent an answer that couldn't be read: {e}"))
}

/// A pull request's list: its field, the fragment its nodes are read with, and the fragments' text.
type List<'a> = (&'a str, &'a str, &'a str);

/// The rest of a list whose first page is `page`.
fn all<T: for<'de> Deserialize<'de>>(t: &Target, number: u64, list: List, mut page: Page<T>) -> Result<Vec<T>, String> {
    let mut items = std::mem::take(&mut page.nodes);
    while page.page_info.has_next_page
        && let Some(after) = page.page_info.end_cursor.take()
    {
        page = more(t, number, list, after)?;
        items.append(&mut page.nodes);
    }
    Ok(items)
}

/// The conversation from a pull request query's `data` (its first pages).
fn parse_conversation(data: Value) -> Result<(Conversation, GhPullRequestRest), String> {
    let bad = |e: serde_json::Error| format!("GitHub sent an answer that couldn't be read: {e}");
    let viewer = data.pointer("/viewer/login").and_then(Value::as_str).unwrap_or("").to_string();
    let permission = data.pointer("/repository/viewerPermission").and_then(Value::as_str).unwrap_or("").to_string();
    let pr = data.pointer("/repository/pullRequest").cloned().unwrap_or(Value::Null);
    if pr.is_null() {
        return Err("GitHub has no such pull request in this repo.".into());
    }
    let pr: GhPullRequest = serde_json::from_value(pr).map_err(bad)?;
    let rest = GhPullRequestRest { threads: pr.review_threads, comments: pr.comments, reviews: pr.reviews };
    let conversation = Conversation {
        pull_request: PullRequest {
            id: pr.id,
            number: pr.number,
            title: pr.title,
            url: pr.url,
            state: state(&pr.state),
            draft: pr.is_draft,
            author: login(pr.author),
            body: pr.body,
            created: pr.created_at,
            head_branch: pr.head_ref_name,
            base_branch: pr.base_ref_name,
            head_sha: pr.head_ref_oid,
            reactions: reactions(pr.reaction_groups),
            can_edit: pr.viewer_can_update,
        },
        viewer,
        can_write: can_write(&permission),
        threads: vec![],
        comments: vec![],
        reviews: vec![],
    };
    Ok((conversation, rest))
}

/// The first pages of a pull request's lists, still to be read to the end.
struct GhPullRequestRest {
    threads: Page<GhThread>,
    comments: Page<GhComment>,
    reviews: Page<GhReview>,
}

/// Add a comment on some lines or a file to a pending review (`review`, by id); the new comment's id.
fn add_thread(t: &Target, review: &str, th: &NewThread) -> Result<Option<String>, String> {
    let mut input = if th.file_level {
        json!({ "path": th.path, "body": th.body, "subjectType": "FILE" })
    } else {
        draft_thread(th)
    };
    input["pullRequestReviewId"] = json!(review);
    let q = "mutation($input: AddPullRequestReviewThreadInput!) { addPullRequestReviewThread(input: $input) { thread { id comments(first: 1) { nodes { id } } } } }";
    let data = graphql(t, q, json!({ "input": input }))?;
    // GitHub answers a line it can't place (one outside the diff) with no thread, rather than an error.
    let thread = data.pointer("/addPullRequestReviewThread/thread").filter(|v| !v.is_null()).ok_or_else(|| {
        format!("GitHub couldn't put a comment on {}: its lines may not be in the pull request's changes.", th.path)
    })?;
    Ok(thread.pointer("/comments/nodes/0/id").and_then(Value::as_str).map(str::to_string))
}

/// Submit a pending review (`review`, by id) as `event`, with `body` as its summary.
fn submit_review(t: &Target, review: &str, event: &str, body: &str) -> Result<(), String> {
    let q = "mutation($id: ID!, $event: PullRequestReviewEvent!, $body: String) { submitPullRequestReview(input: { pullRequestReviewId: $id, event: $event, body: $body }) { pullRequestReview { id } } }";
    graphql(t, q, json!({ "id": review, "event": event, "body": body })).map(|_| ())
}

fn delete_review_comment(t: &Target, id: &str) -> Result<(), String> {
    let q = "mutation($id: ID!) { deletePullRequestReviewComment(input: { id: $id }) { clientMutationId } }";
    graphql(t, q, json!({ "id": id })).map(|_| ())
}

impl Provider for GitHub {
    fn unavailable(&self) -> Option<String> {
        gh().is_none().then(missing)
    }

    fn account(&self, t: &Target) -> Result<Account, String> {
        let (owner, name) = split(t)?;
        let q = "query($owner: String!, $name: String!) { viewer { login } repository(owner: $owner, name: $name) { viewerPermission } }";
        let data = graphql(t, q, json!({ "owner": owner, "name": name }))?;
        let login = data.pointer("/viewer/login").and_then(Value::as_str).unwrap_or("").to_string();
        if data.pointer("/repository").is_none_or(Value::is_null) {
            return Err(format!("{login} can't see {} on {}.", t.path, t.host));
        }
        let permission = data.pointer("/repository/viewerPermission").and_then(Value::as_str).unwrap_or("");
        Ok(Account { tool: TOOL.into(), login, can_write: can_write(permission) })
    }

    fn find(&self, t: &Target, branch: &str) -> Result<Vec<PullRequestSummary>, String> {
        let (owner, name) = split(t)?;
        let q = "query($owner: String!, $name: String!, $branch: String!) { repository(owner: $owner, name: $name) { pullRequests(headRefName: $branch, first: 10, orderBy: { field: UPDATED_AT, direction: DESC }) { nodes { number title url state isDraft headRefOid headRepository { nameWithOwner } } } } }";
        let data = graphql(t, q, json!({ "owner": owner, "name": name, "branch": branch }))?;
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Found {
            number: u64,
            title: String,
            url: String,
            state: String,
            is_draft: bool,
            head_ref_oid: String,
            head_repository: Option<HeadRepo>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct HeadRepo {
            name_with_owner: String,
        }
        let nodes = data.pointer("/repository/pullRequests/nodes").cloned().unwrap_or(Value::Array(vec![]));
        let found: Vec<Found> =
            serde_json::from_value(nodes).map_err(|e| format!("GitHub sent an answer that couldn't be read: {e}"))?;
        Ok(found
            .into_iter()
            .map(|f| PullRequestSummary {
                number: f.number,
                title: f.title,
                url: f.url,
                state: state(&f.state),
                draft: f.is_draft,
                head_sha: f.head_ref_oid,
                head_repo: f.head_repository.map(|r| r.name_with_owner),
            })
            .collect())
    }

    fn conversation(&self, t: &Target, number: u64) -> Result<Conversation, String> {
        let (owner, name) = split(t)?;
        let q = format!(
            "query($owner: String!, $name: String!, $number: Int!) {{ viewer {{ login }} repository(owner: $owner, name: $name) {{ viewerPermission pullRequest(number: $number) {{ id number title url state isDraft author {{ login }} body createdAt headRefName baseRefName headRefOid viewerCanUpdate reactionGroups {{ content viewerHasReacted reactors {{ totalCount }} }} reviewThreads(first: 100) {{ {PAGE} nodes {{ ...T }} }} comments(first: 100) {{ {PAGE} nodes {{ ...I }} }} reviews(first: 100) {{ {PAGE} nodes {{ ...R }} }} }} }} }} {THREAD} {COMMENT} {ISSUE_COMMENT} {REVIEW}"
        );
        let data = graphql(t, &q, json!({ "owner": owner, "name": name, "number": number }))?;
        let (mut c, rest) = parse_conversation(data)?;
        let thread_fragments = format!("{THREAD} {COMMENT}");
        c.threads = all(t, number, ("reviewThreads", "T", &thread_fragments), rest.threads)?
            .into_iter()
            .map(GhThread::into_thread)
            .collect();
        c.comments = all(t, number, ("comments", "I", ISSUE_COMMENT), rest.comments)?
            .into_iter()
            .map(GhComment::into_comment)
            .collect();
        c.reviews = all(t, number, ("reviews", "R", REVIEW), rest.reviews)?
            .into_iter()
            .map(|r| Review {
                id: r.id,
                author: login(r.author),
                body: r.body,
                state: state(&r.state),
                submitted: r.submitted_at,
                url: r.url,
                reactions: reactions(r.reaction_groups),
                can_edit: r.viewer_can_update,
                commit: r.commit.map(|c| c.oid),
            })
            .collect();
        Ok(c)
    }

    fn reply(&self, t: &Target, thread: &str, body: &str) -> Result<ReviewComment, String> {
        let q = format!(
            "mutation($id: ID!, $body: String!) {{ addPullRequestReviewThreadReply(input: {{ pullRequestReviewThreadId: $id, body: $body }}) {{ comment {{ ...C }} }} }} {COMMENT}"
        );
        let data = graphql(t, &q, json!({ "id": thread, "body": body }))?;
        let c = data.pointer("/addPullRequestReviewThreadReply/comment").cloned().unwrap_or(Value::Null);
        let c: GhComment = serde_json::from_value(c).map_err(|_| "GitHub didn't add the reply.".to_string())?;
        Ok(c.into_comment())
    }

    fn set_resolved(&self, t: &Target, thread: &str, resolved: bool) -> Result<(), String> {
        let op = if resolved { "resolveReviewThread" } else { "unresolveReviewThread" };
        let q = format!("mutation($id: ID!) {{ {op}(input: {{ threadId: $id }}) {{ thread {{ isResolved }} }} }}");
        let data = graphql(t, &q, json!({ "id": thread }))?;
        let now = data.pointer(&format!("/{op}/thread/isResolved")).and_then(Value::as_bool);
        if now == Some(resolved) { Ok(()) } else { Err("GitHub didn't change the thread.".into()) }
    }

    /// A review is posted in one go, unless it has comments on whole files: GitHub takes those only on a pending
    /// review, so then it's started as one, they're added, and it's submitted (or, if that fails, deleted).
    /// Added to a pending review that was there already, the comments are taken out again if it fails, and the
    /// review is left as it was.
    fn submit(
        &self,
        t: &Target,
        pr: &str,
        pending: Option<&str>,
        commit: &str,
        verdict: Verdict,
        body: &str,
        threads: &[NewThread],
    ) -> Result<(), String> {
        let event = match verdict {
            Verdict::Comment => "COMMENT",
            Verdict::Approve => "APPROVE",
            Verdict::RequestChanges => "REQUEST_CHANGES",
        };
        if let Some(review) = pending {
            let mut added = Vec::new();
            let result = threads
                .iter()
                .try_for_each(|th| add_thread(t, review, th).map(|c| added.extend(c)))
                .and_then(|()| submit_review(t, review, event, body));
            if result.is_err() {
                for c in &added {
                    let _ = delete_review_comment(t, c);
                }
            }
            return result;
        }
        let (files, lines): (Vec<&NewThread>, Vec<&NewThread>) = threads.iter().partition(|th| th.file_level);
        let q = "mutation($input: AddPullRequestReviewInput!) { addPullRequestReview(input: $input) { pullRequestReview { id } } }";
        let mut input = json!({
            "pullRequestId": pr,
            "commitOID": commit,
            "threads": lines.iter().map(|th| draft_thread(th)).collect::<Vec<_>>(),
        });
        if files.is_empty() {
            input["event"] = json!(event);
            input["body"] = json!(body);
        }
        let data = graphql(t, q, json!({ "input": input }))?;
        let Some(id) = data.pointer("/addPullRequestReview/pullRequestReview/id").and_then(Value::as_str) else {
            return Err("GitHub didn't post the review.".into());
        };
        if files.is_empty() {
            return Ok(());
        }
        files
            .iter()
            .try_for_each(|th| add_thread(t, id, th).map(|_| ()))
            .and_then(|()| submit_review(t, id, event, body))
            .inspect_err(|_| {
                let q = "mutation($id: ID!) { deletePullRequestReview(input: { pullRequestReviewId: $id }) { clientMutationId } }";
                let _ = graphql(t, q, json!({ "id": id }));
            })
    }

    fn delete(&self, t: &Target, kind: Editable, subject: &str) -> Result<(), String> {
        let (mutation, id) = match kind {
            Editable::Comment => ("deleteIssueComment", "id"),
            Editable::ThreadComment => return delete_review_comment(t, subject),
            Editable::Review => ("deletePullRequestReview", "pullRequestReviewId"),
            Editable::PullRequest => return Err("A pull request can't be deleted.".into()),
        };
        let q = format!("mutation($id: ID!) {{ {mutation}(input: {{ {id}: $id }}) {{ clientMutationId }} }}");
        graphql(t, &q, json!({ "id": subject })).map(|_| ())
    }

    fn comment(&self, t: &Target, pr: &str, body: &str) -> Result<ReviewComment, String> {
        let q = format!(
            "mutation($id: ID!, $body: String!) {{ addComment(input: {{ subjectId: $id, body: $body }}) {{ commentEdge {{ node {{ ...I }} }} }} }} {ISSUE_COMMENT}"
        );
        let data = graphql(t, &q, json!({ "id": pr, "body": body }))?;
        let c = data.pointer("/addComment/commentEdge/node").cloned().unwrap_or(Value::Null);
        let c: GhComment = serde_json::from_value(c).map_err(|_| "GitHub didn't add the comment.".to_string())?;
        Ok(c.into_comment())
    }

    fn edit(&self, t: &Target, kind: Editable, subject: &str, body: &str) -> Result<String, String> {
        // Each kind has its own mutation, input field for the id, and field in the answer.
        let (mutation, id, answer) = match kind {
            Editable::Comment => ("updateIssueComment", "id", "issueComment"),
            Editable::ThreadComment => {
                ("updatePullRequestReviewComment", "pullRequestReviewCommentId", "pullRequestReviewComment")
            }
            Editable::Review => ("updatePullRequestReview", "pullRequestReviewId", "pullRequestReview"),
            Editable::PullRequest => ("updatePullRequest", "pullRequestId", "pullRequest"),
        };
        let q = format!(
            "mutation($id: ID!, $body: String!) {{ {mutation}(input: {{ {id}: $id, body: $body }}) {{ {answer} {{ body }} }} }}"
        );
        let data = graphql(t, &q, json!({ "id": subject, "body": body }))?;
        data.pointer(&format!("/{mutation}/{answer}/body"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "GitHub didn't save the change.".to_string())
    }

    fn react(&self, t: &Target, subject: &str, content: &str, on: bool) -> Result<Vec<Reaction>, String> {
        let mutation = if on { "addReaction" } else { "removeReaction" };
        let q = format!(
            "mutation($id: ID!, $content: ReactionContent!) {{ {mutation}(input: {{ subjectId: $id, content: $content }}) {{ subject {{ reactionGroups {{ content viewerHasReacted reactors {{ totalCount }} }} }} }} }}"
        );
        let data = graphql(t, &q, json!({ "id": subject, "content": content.to_ascii_uppercase() }))?;
        let groups = data.pointer(&format!("/{mutation}/subject/reactionGroups")).cloned().unwrap_or(Value::Null);
        let groups =
            serde_json::from_value(groups).map_err(|_| "GitHub didn't say how the reactions stand.".to_string())?;
        Ok(reactions(groups))
    }

    fn attachment(&self, t: &Target, url: &str, from: Option<&str>, bytes: bool) -> Result<Attachment, String> {
        attachment(t, url, from, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_conversation() {
        let data: Value = serde_json::from_str(
            r#"{
            "viewer": { "login": "me" },
            "repository": { "viewerPermission": "READ", "pullRequest": {
                "id": "PR_1", "number": 6, "title": "T", "url": "u", "state": "OPEN", "isDraft": true,
                "author": null, "body": "desc", "createdAt": "2026-01-01T00:00:00Z",
                "headRefName": "feature", "baseRefName": "main", "headRefOid": "abc",
                "reviewThreads": { "pageInfo": { "hasNextPage": false, "endCursor": null }, "nodes": [
                    { "id": "T1", "isResolved": false, "isOutdated": true, "path": "a.md", "line": null, "startLine": null,
                      "originalLine": 113, "originalStartLine": null, "diffSide": "RIGHT", "subjectType": "LINE",
                      "viewerCanReply": true, "viewerCanResolve": true, "viewerCanUnresolve": false, "resolvedBy": null,
                      "comments": { "nodes": [ { "id": "C1", "author": { "login": "x" }, "body": "b", "createdAt": "t", "pullRequestReview": { "id": "R1" },
                        "state": "PENDING", "viewerCanDelete": true,
                        "url": "cu", "diffHunk": "@@ -1 +1 @@\n+x", "commit": { "oid": "c1" }, "originalCommit": { "oid": "c0" } } ] } },
                    { "id": "T2", "isResolved": true, "isOutdated": false, "path": "a.md", "line": 1, "startLine": null,
                      "originalLine": 1, "originalStartLine": null, "diffSide": "RIGHT", "subjectType": "FILE",
                      "viewerCanReply": true, "viewerCanResolve": false, "viewerCanUnresolve": true, "resolvedBy": { "login": "me" },
                      "comments": { "nodes": [ { "id": "C2", "author": { "login": "x" }, "body": "f", "createdAt": "t",
                        "url": "cu", "diffHunk": "", "commit": null, "originalCommit": null } ] } }
                ] },
                "comments": { "pageInfo": { "hasNextPage": false, "endCursor": null }, "nodes": [] },
                "reviews": { "pageInfo": { "hasNextPage": false, "endCursor": null }, "nodes": [] }
            } }
        }"#,
        )
        .unwrap();
        let (c, rest) = parse_conversation(data).unwrap();
        assert_eq!((c.viewer.as_str(), c.can_write), ("me", false));
        assert_eq!((c.pull_request.state.as_str(), c.pull_request.author.as_str()), ("open", "ghost"));
        let threads: Vec<ReviewThread> = rest.threads.nodes.into_iter().map(GhThread::into_thread).collect();
        let t = &threads[0];
        assert!(t.outdated && !t.file_level);
        assert_eq!((t.line, t.original_line, t.side.as_str()), (None, Some(113), "new"));
        assert_eq!(t.start_side, "new", "a thread without a start side starts on its own side");
        assert_eq!((t.commit.as_deref(), t.original_commit.as_deref()), (Some("c1"), Some("c0")));
        assert_eq!(t.review.as_deref(), Some("R1"));
        assert!(t.comments[0].pending && t.comments[0].can_delete);
        let f = &threads[1];
        assert_eq!(f.review, None);
        assert!(f.file_level && f.resolved);
        assert!(!f.comments[0].pending && !f.comments[0].can_delete);
        assert_eq!((f.line, f.diff_hunk.as_deref(), f.resolved_by.as_deref()), (None, None, Some("me")));
    }

    #[test]
    fn new_threads_for_github() {
        let th = |side: &str, start: Option<u32>| NewThread {
            path: "a.rs".into(),
            side: side.into(),
            line: 9,
            start_line: start,
            body: "b".into(),
            file_level: false,
        };
        assert_eq!(draft_thread(&th("new", None)), json!({ "path": "a.rs", "line": 9, "side": "RIGHT", "body": "b" }));
        assert_eq!(
            draft_thread(&th("old", Some(7))),
            json!({ "path": "a.rs", "line": 9, "side": "LEFT", "startLine": 7, "startSide": "LEFT", "body": "b" })
        );
        // One line given as a range of one is just that line.
        assert_eq!(draft_thread(&th("new", Some(9))).get("startLine"), None);
    }

    #[test]
    fn missing_pull_request() {
        let data =
            json!({ "viewer": { "login": "me" }, "repository": { "viewerPermission": "ADMIN", "pullRequest": null } });
        assert!(parse_conversation(data).is_err());
    }

    #[test]
    fn explains_sign_in_errors() {
        assert!(
            explain("gh: To get started with GitHub CLI, please run:  gh auth login", "github.com")
                .contains("isn't signed in to github.com. Run `gh auth login`")
        );
        assert!(
            explain("HTTP 401: Bad credentials", "ghe.example.com")
                .contains("gh auth login --hostname ghe.example.com")
        );
        assert_eq!(explain("gh: Something else", "github.com"), "Something else");
    }

    #[test]
    fn reactions_in_use() {
        let groups = serde_json::from_value(json!([
            { "content": "THUMBS_UP", "viewerHasReacted": true, "reactors": { "totalCount": 2 } },
            { "content": "LAUGH", "viewerHasReacted": false, "reactors": { "totalCount": 0 } },
            { "content": "HEART", "viewerHasReacted": false, "reactors": { "totalCount": 1 } },
            { "content": "SOMETHING_NEW", "viewerHasReacted": false, "reactors": { "totalCount": 3 } },
        ]))
        .unwrap();
        assert_eq!(
            reactions(Some(groups)),
            vec![
                Reaction { content: "thumbs_up".into(), count: 2, mine: true },
                Reaction { content: "heart".into(), count: 1, mine: false },
            ]
        );
        assert_eq!(reactions(None), vec![]);
    }

    #[test]
    fn finds_an_attachments_signed_url() {
        let url = "https://github.com/user-attachments/assets/951a3914-aa64";
        let signed = "https://private-user-images.githubusercontent.com/2780344/742514476-951a3914-aa64.png?jwt=ab.cd";
        let html = format!(
            r#"<p><a href="{signed}" rel="noopener"><img src="{signed}" alt="shot" style="max-width: 100%;"></a></p>"#
        );
        assert_eq!(signed_url(&html, url).as_deref(), Some(signed));
        // The HTML's escaping is undone.
        let html = r#"<img src="https://private-user-images.githubusercontent.com/1/2-951a3914-aa64.png?a=1&amp;b=2">"#;
        assert_eq!(
            signed_url(html, url).as_deref(),
            Some("https://private-user-images.githubusercontent.com/1/2-951a3914-aa64.png?a=1&b=2")
        );
        // Another attachment, one whose id only starts the same, or another host.
        let other = r#"<img src="https://private-user-images.githubusercontent.com/1/2-0000.png?jwt=x">"#;
        assert_eq!(signed_url(other, url), None);
        let longer = r#"<img src="https://private-user-images.githubusercontent.com/1/2-951a3914-aa64ff.png?jwt=x">"#;
        assert_eq!(signed_url(longer, url), None);
        let elsewhere = r#"<img src="https://evil.com/1/2-951a3914-aa64.png">"#;
        assert_eq!(signed_url(elsewhere, url), None);
    }

    #[test]
    fn only_attachments_are_read() {
        let h = "github.com";
        assert!(is_attachment(h, "https://github.com/user-attachments/assets/951a3914-aa64-4056-b239-ebd7570c03d9"));
        assert!(is_attachment(h, "https://github.com/me/my.app/assets/2780344/951a3914-aa64-4056"));
        assert!(is_attachment("ghe.example.com:8443", "https://ghe.example.com:8443/user-attachments/assets/ab-12"));
        // Another site, another page of this one, or more than the attachment.
        assert!(!is_attachment(h, "https://github.com.evil.com/user-attachments/assets/ab"));
        assert!(!is_attachment(h, "https://evil.com/user-attachments/assets/ab"));
        assert!(!is_attachment(h, "http://github.com/user-attachments/assets/ab"));
        assert!(!is_attachment(h, "https://github.com/settings/tokens"));
        assert!(!is_attachment(h, "https://github.com/user-attachments/assets/ab?x=1"));
        assert!(!is_attachment(h, "https://github.com/user-attachments/assets/../../logout"));
        assert!(!is_attachment(h, "https://github.com/me/app/assets/12/"));
        assert!(!is_attachment(h, "https://github.com@evil.com/user-attachments/assets/ab"));
    }

    #[test]
    fn owner_and_name() {
        let t = |p: &str| Target { host: "github.com".into(), path: p.into() };
        assert_eq!(split(&t("o/n")).unwrap(), ("o", "n"));
        assert!(split(&t("o/n/x")).is_err());
    }
}
