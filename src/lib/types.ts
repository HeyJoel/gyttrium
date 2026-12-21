export interface RepoInfo {
  path: string;
  name: string;
  ok: boolean;
  /** The watched folder this repo was found in (null = added by hand). */
  root: string | null;
}

/** Somewhere to show: a repo (at its last-used worktree), one of its worktrees, or a branch or tag without one. */
export interface Place {
  repo: string;
  worktree?: string;
  ref?: string;
}

export interface BranchRef {
  name: string;
  remote: boolean;
  time: number;
  subject: string;
  author: string;
  merged: boolean;
  isDefault: boolean;
  /** When a local branch was made, if it still points where it was made (no work of its own yet). */
  freshSince: number | null;
  /** The commit it points at. */
  sha: string;
  /** A local branch's upstream: the remote, and the ref there (`refs/heads/x`, or `refs/pull/7/head`). */
  upstreamRemote: string | null;
  upstreamRef: string | null;
  /** A local branch whose upstream was deleted from the remote and pruned by a fetch (git's "gone"). */
  upstreamGone: boolean;
}

export interface GitInfo {
  /** The git that runs. */
  path: string;
  /** What automatic detection picks. */
  autoPath: string;
  version: string | null;
  tooOld: boolean;
  error: string | null;
}

/** The About dialog's facts about the app. */
export interface AppInfo {
  version: string;
  /** "debug" or "release". */
  build: string;
  os: string;
  arch: string;
  tauri: string;
  webview: string | null;
  configDir: string;
}

export interface ProcUsage {
  pid: number;
  name: string;
  kind: "app" | "webview" | "git" | "other";
  /** Percent of one core. */
  cpu: number;
  /** Resident bytes. */
  memory: number;
}

export interface Usage {
  processes: ProcUsage[];
  cpu: number;
  memory: number;
  cores: number;
}

export interface Tag {
  name: string;
  sha: string;
  time: number;
  annotated: boolean;
  subject: string;
}

/** How to merge: fast-forward if possible (else a merge commit), always a merge commit, or squash. */
export type MergeMode = "ff" | "no-ff" | "squash";

export interface MergePreview {
  /** Commits the branch merged in has that the target doesn't. */
  incoming: number;
  /** Commits the target has that it doesn't; with none, it can fast-forward. */
  own: number;
  /** The target's worktree; without one, only a fast-forward is possible. */
  worktree: string | null;
  /** That worktree has uncommitted changes to tracked files (git won't merge over them). */
  dirty: boolean;
  /** Where the merged branch is checked out, if anywhere: then it can't be deleted afterwards. */
  fromWorktree: string | null;
}

/** A merge stopped on conflicts. */
export interface MergeState {
  branch: string;
  from: string;
  /** A squash: Continue stages the resolved files, and the commit is made in the commit box. */
  squash: boolean;
  conflicts: { path: string; resolved: boolean }[];
}

export interface RebaseState {
  branch: string;
  onto: string;
  step: number;
  total: number;
  conflicts: { path: string; resolved: boolean }[];
}

export interface WatchedRoot {
  path: string;
  depth: number;
}

export interface Worktree {
  path: string;
  head: string | null;
  branch: string | null;
  detached: boolean;
  bare: boolean;
  locked: boolean;
  lockReason: string | null;
  prunable: boolean;
  isMain: boolean;
  /** A linked worktree in the system's temp folder (not when the repo itself is there). */
  temporary: boolean;
}

export interface RefLabel {
  name: string;
  kind: "branch" | "remote" | "tag" | "head";
  current: boolean;
}

export interface Commit {
  sha: string;
  parents: string[];
  author: string;
  email: string;
  time: number;
  refs: RefLabel[];
  subject: string;
}

/** What another app asked to show (launch.rs): a `gyttrium://open?…` link or a command line. */
export interface OpenRequest {
  path: string | null;
  remote: string | null;
  branch: string | null;
  commit: string | null;
  /** A pull request's number: its branch is fetched and shown. */
  pr: number | null;
  /** Open the pull request's conversation too (its comments). */
  comments: boolean;
  /** Set instead when the link or command line made no sense. */
  error: string | null;
}

export interface Located {
  repo: string;
  /** Null for a bare repo. */
  worktree: string | null;
}

export interface FoundCommit {
  commit: Commit;
  /** In the history shown (its head's). */
  onHead: boolean;
  /** Among the base branch's commits, listed under the branch's own. */
  onBase: boolean;
}

export interface CommitDetails {
  sha: string;
  author: string;
  email: string;
  authorTime: number;
  committer: string;
  committerEmail: string;
  commitTime: number;
  message: string;
}

export interface FileChange {
  path: string;
  oldPath: string | null;
  status: string;
  additions: number | null;
  deletions: number | null;
  binary: boolean;
}

export interface Blob {
  text: string | null;
  missing: boolean;
  binary: boolean;
  tooLarge: boolean;
  size: number;
}

export interface FilePair {
  original: Blob;
  modified: Blob;
}

export interface BranchInfo {
  base: string | null;
  mergeBase: string | null;
  onBase: boolean;
  ahead: number;
  behind: number;
}

export interface DirEntry {
  name: string;
  path: string;
  isDir: boolean;
}

export interface DirtyPath {
  status: string;
  path: string;
}

export interface PathChange {
  status: string;
  path: string;
  oldPath: string | null;
}

export interface HistoryEntry {
  commit: Commit;
  files: PathChange[];
}

export interface BlameCommit {
  sha: string;
  author: string;
  email: string;
  time: number;
  summary: string;
  /** Uncommitted lines (git reports them as an all-zero commit). */
  uncommitted: boolean;
}

export interface Blame {
  /** The file's text as blamed. */
  text: string;
  /** For each line, an index into `commits`. */
  lines: number[];
  commits: BlameCommit[];
}

/** A working file's text, for a quick edit in the app. */
export interface EditableFile {
  /** The text, without a UTF-8 byte order mark. */
  text: string;
  /** Whether the file starts with a byte order mark (put back on save). */
  bom: boolean;
  /** Identifies the file's bytes, so a save can tell if it changed on disk. */
  version: string;
}

export interface ImageSide {
  /** A data: URL the page can show directly. */
  dataUrl: string | null;
  size: number;
  tooLarge: boolean;
}

export interface ImagePair {
  original: ImageSide;
  modified: ImageSide;
}

export interface WorktreeStatus {
  /** Uncommitted changes (staged, unstaged and untracked). */
  count: number;
  /** Unix seconds of the most recent sign of work; 0 if unknown. */
  lastActivity: number;
}

/** What removing a worktree would affect, for the confirmation dialog. */
export interface RemoveInfo {
  branch: string | null;
  /** Uncommitted + untracked files that removing would throw away. */
  dirty: number;
  locked: boolean;
  lockReason: string | null;
  /** Whether the branch is fully merged into HEAD of the main worktree. */
  merged: boolean;
}

export interface OtherCopy {
  /** `upstream/main`. */
  name: string;
  remote: string;
  /** Commits it has that the branch doesn't, as of the last fetch. */
  ahead: number;
}

export interface PullInfo {
  /** `origin/main`, or `origin refs/pull/7/head` for an upstream that isn't a branch. */
  upstream: string;
  /** Its remote branch was deleted (found by a fetch). */
  gone: boolean;
  /** Against what was last fetched; null with no remote-tracking ref to count against. */
  behind: number | null;
  ahead: number | null;
  /** In a fork, the other copies it could pull from instead (`upstream/main` when it tracks `origin/main`, or the reverse). */
  others: OtherCopy[];
  /** Whether the git config asks for pulls to rebase or merge (`pull.rebase` / `branch.<name>.rebase`); null if it doesn't say. */
  rebase: boolean | null;
  /** Diverged because the upstream was rewritten (force-pushed), not because both sides added commits. */
  rewritten: Rewritten | null;
}

export interface Rewritten {
  /** Where the branch last matched the upstream, before it was rewritten. */
  forkPoint: string;
  /** The branch's own commits since then. */
  own: number;
  /** The upstream's commit now. */
  sha: string;
  subject: string;
}

export interface PushInfo {
  remote: string;
  remoteBranch: string;
  /** False if the branch has no upstream yet (push will set it). */
  hasUpstream: boolean;
  /** The remote the branch's upstream is on, if it has one. */
  upstreamRemote: string | null;
  /** The upstream's branch on that remote, if it has one (`main` for `origin/main`). */
  upstreamBranch: string | null;
  /** The upstream is its remote's default branch. */
  upstreamIsDefault: boolean;
  /**
   * The upstream is on the remote pushed to, under another name than the branch's (a branch made from
   * `origin/main` tracks it), so the push can go there or to the branch's own name (`ownName`).
   */
  otherName: boolean;
  /** Pushing to the branch's own name rather than its upstream's, which makes that the upstream. */
  ownName: boolean;
  /** The push sets the upstream: the branch has none, or `ownName`. */
  setsUpstream: boolean;
  /** Every remote, for picking where to push. */
  remotes: string[];
  /**
   * Commits to push, and commits on the remote branch we don't have. For a new branch, the commits no branch on
   * the remote has yet.
   */
  ahead: number;
  behind: number;
  /** Tags on the commits being pushed, which the push can include. */
  tags: string[];
  /** The remote has no such branch yet (as far as the last fetch knows): the push creates it. */
  newBranch: boolean;
}

export interface Remote {
  name: string;
  url: string;
  /** The kind of web site, when set by hand (a `WebKind`, or "none"). */
  web: string | null;
  /** The kind worked out from the URL; null if it has no web page. */
  detectedWeb: WebKind | null;
}

/** The kinds of site web links are made for (`forge.rs`); "other" has only a home page. */
export type WebKind = "github" | "gitlab" | "gitea" | "bitbucket" | "azure" | "other";

/** A remote's repo on the web. */
/** A repo's remotes: every one's name, and the web pages of those that have one (forge::Remotes). */
export interface Remotes {
  names: string[];
  webs: RemoteWeb[];
}

export interface RemoteWeb {
  remote: string;
  kind: WebKind;
  /** The repo's home page, e.g. https://github.com/owner/repo. */
  base: string;
  /** What to call the site in menus: "GitHub", or the host. */
  site: string;
}

/** A pull request found by number (`find_pull_request`). */
export interface FoundPullRequest {
  remote: string;
  sha: string;
  /** The branch to show: `origin/feature-x`, or `pr/<n>` for one from a fork. */
  branch: string;
  fromFork: boolean;
}

/** Who a site's command-line tool is signed in as. */
export interface ReviewAccount {
  /** E.g. "GitHub CLI". */
  tool: string;
  login: string;
  /** May comment, reply and resolve, not only read. */
  canWrite: boolean;
}

export type PullRequestState = "open" | "closed" | "merged";

/** A pull request found for a branch. */
export interface PullRequestSummary {
  number: number;
  title: string;
  url: string;
  state: PullRequestState;
  draft: boolean;
  headSha: string;
}

export interface ReviewPullRequest {
  /** The site's id for it, passed back to comment on it. */
  id: string;
  number: number;
  title: string;
  url: string;
  state: PullRequestState;
  draft: boolean;
  author: string;
  /** The description (Markdown). */
  body: string;
  /** ISO 8601. */
  created: string;
  headBranch: string;
  baseBranch: string;
  headSha: string;
  reactions: Reaction[];
  /** The signed-in user may change its description. */
  canEdit: boolean;
}

/** The commit that last changed a line, and the line's number and file there (`files::LineOrigin`). */
export interface LineOrigin {
  commit: string;
  line: number;
  path: string;
}

/** What can be edited on a pull request (`review::Editable`). */
export type ReviewEditable = "comment" | "thread_comment" | "review" | "pull_request";

/** The kinds of reaction (`review::REACTIONS`): GitHub's set. */
export type ReactionContent =
  "thumbs_up" | "thumbs_down" | "laugh" | "hooray" | "confused" | "heart" | "rocket" | "eyes";

/** The people who reacted to a comment one way. */
export interface Reaction {
  content: ReactionContent;
  count: number;
  /** The signed-in user is one of them. */
  mine: boolean;
}

export interface ReviewComment {
  id: string;
  author: string;
  /** Markdown. */
  body: string;
  /** ISO 8601. */
  created: string;
  url: string;
  reactions: Reaction[];
  /** The signed-in user may change its text. */
  canEdit: boolean;
  /** The signed-in user may delete it. */
  canDelete: boolean;
  /** In your review that isn't submitted yet: only you can see it. */
  pending: boolean;
}

/** A thread of comments on some lines of a file, or on the whole file. */
export interface ReviewThread {
  id: string;
  path: string;
  fileLevel: boolean;
  /** The side of the diff: removed lines ("old") or the new version. */
  side: "old" | "new";
  /** The side of the first line, which may differ from `side`: a range can start on removed lines and end on added ones. */
  startSide: "old" | "new";
  /** The lines (1-based, inclusive) in the pull request now; null if outdated or on the whole file. */
  line: number | null;
  startLine: number | null;
  /** The lines when it was written, in `originalCommit`. */
  originalLine: number | null;
  originalStartLine: number | null;
  commit: string | null;
  originalCommit: string | null;
  /** The review it was started in (its first comment's), if the site says. */
  review: string | null;
  outdated: boolean;
  resolved: boolean;
  resolvedBy: string | null;
  canReply: boolean;
  canResolve: boolean;
  canUnresolve: boolean;
  /** The diff around the lines when it was written, ending at its last line. */
  diffHunk: string | null;
  comments: ReviewComment[];
}

export interface Review {
  id: string;
  author: string;
  body: string;
  state: "approved" | "changes_requested" | "commented" | "dismissed" | "pending";
  submitted: string | null;
  url: string;
  reactions: Reaction[];
  /** The signed-in user may change its summary. */
  canEdit: boolean;
  /** The commit it's on: a pending review's new comments must be written on it. */
  commit: string | null;
}

/** Everything said on a pull request (`review_conversation`). */
export interface Conversation {
  pullRequest: ReviewPullRequest;
  /** Who's signed in. */
  viewer: string;
  canWrite: boolean;
  threads: ReviewThread[];
  /** Comments on the pull request itself. */
  comments: ReviewComment[];
  reviews: Review[];
}

/** A new comment on some lines, to post with a review (`review::NewThread`). */
export interface NewThread {
  path: string;
  side: "old" | "new";
  /** The last line, and the first if it's on several (1-based, in that side's text). Unused on a file. */
  line: number;
  startLine: number | null;
  body: string;
  /** On the whole file rather than some of its lines. */
  fileLevel?: boolean;
}

/** What a review says about the pull request as a whole. */
export type ReviewVerdict = "comment" | "approve" | "request_changes";

/** A new comment not posted yet: kept (saved between runs) until its review is submitted or it's removed. */
export interface DraftThread extends NewThread {
  id: string;
  /** The pull request's head it was written on: it only fits there. */
  commit: string;
  /** Added to the review in progress (pending), rather than still being written. */
  inReview?: boolean;
}

/** Where to link a commit on the web (`forge::web_target`). */
export interface WebTarget {
  web: RemoteWeb;
  /** The commit in full (the request may have been HEAD). */
  sha: string;
  /** The commit is on that remote, so a link to it works. */
  pushed: boolean;
  /** When it isn't: a branch there to link to instead. */
  fallback: string | null;
}

/** A repo's own settings (Repository settings dialog). */
export interface RepoSettings {
  remotes: Remote[];
  /** `remote.pushDefault`: where branches are pushed (null = where they pull from). */
  pushDefault: string | null;
  /** `user.name` / `user.email` set in the repo itself. */
  userName: string | null;
  userEmail: string | null;
  /** The global (or system) values, used when the repo sets none. */
  inheritedName: string | null;
  inheritedEmail: string | null;
  /** The remote whose pull request comments are shown; null when off. */
  reviewRemote: string | null;
  /** For each kind of site, why its pull request comments can't be shown, or null if they can. */
  reviewSupport: Record<string, string | null>;
}

/** The Repository settings dialog's changes, saved together. */
export interface SettingsEdit {
  remotes: { original: string | null; name: string; url: string; removed: boolean; web: string | null }[];
  pushDefault: string | null;
  userName: string | null;
  userEmail: string | null;
  /** The remote (by its new name) whose pull request comments to show; null for off. */
  reviewRemote: string | null;
}

export interface TagPushInfo {
  remote: string;
  /** Some branch on the remote already has the tagged commit. */
  onRemote: boolean;
  /** The checked-out branch, if it has the tagged commit. */
  branch: string | null;
}

export interface ResetInfo {
  /** Commits the reset would take off the branch. */
  commits: number;
  /** Remote branches that already have some of those commits. */
  pushedTo: string[];
}

/** A repository found by scanning a folder. */
export interface FoundRepo {
  path: string;
  name: string;
}

/** What creating a repository at a folder would do. */
export interface InitTarget {
  /** new: no such folder yet; files: has files, made a repo in place;
   * repo: already one, so it's only added; file: not a folder. */
  kind: "new" | "empty" | "files" | "repo" | "file";
  /** The repository the folder is inside, if any. */
  inside: string | null;
}

export interface InitResult {
  path: string;
  /** False when the folder was already a repository. */
  created: boolean;
  /** Something that went wrong after the repository was made. */
  warning: string | null;
}

/** A terminal or editor the app knows how to open. */
export interface AppPreset {
  id: string;
  label: string;
}

/** What the file list / diff pane is currently comparing. */
export interface Comparison {
  base: string;
  target: string;
  label: string;
}

export const WORKTREE = "WORKTREE";
/** Selection id for "all changes since the base branch". */
export const SINCE = "SINCE";
export const EMPTY_TREE = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
