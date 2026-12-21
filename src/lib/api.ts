/**
 * Typed wrappers for the backend's commands (the `#[tauri::command]`
 * functions in src-tauri/src/lib.rs), grouped by what they act on.
 */
import { invoke } from "@tauri-apps/api/core";
import type {
  AppPreset,
  Blame,
  EditableFile,
  BranchInfo,
  BranchRef,
  Commit,
  CommitDetails,
  DirEntry,
  DirtyPath,
  FileChange,
  FilePair,
  FoundPullRequest,
  FoundRepo,
  FoundCommit,
  Located,
  OpenRequest,
  Remotes,
  WebTarget,
  Conversation,
  PullRequestSummary,
  ReviewAccount,
  ReviewComment,
  NewThread,
  ReviewVerdict,
  Reaction,
  ReactionContent,
  ReviewEditable,
  LineOrigin,
  InitResult,
  InitTarget,
  AppInfo,
  GitInfo,
  HistoryEntry,
  ImagePair,
  PullInfo,
  PushInfo,
  RepoSettings,
  SettingsEdit,
  RebaseState,
  MergeMode,
  MergePreview,
  MergeState,
  RemoveInfo,
  RepoInfo,
  ResetInfo,
  Tag,
  TagPushInfo,
  Usage,
  WatchedRoot,
  Worktree,
  WorktreeStatus,
} from "./types";

export const api = {
  // --- repo list and watched folders ---
  listRepos: () => invoke<RepoInfo[]>("list_repos"),
  addRepo: (path: string) => invoke<RepoInfo>("add_repo", { path }),
  removeRepo: (path: string, fromRoot: boolean) => invoke<void>("remove_repo", { path, fromRoot }),
  listRoots: () => invoke<WatchedRoot[]>("list_roots"),
  addRoot: (path: string, depth: number, hidden: string[]) => invoke<void>("add_root", { path, depth, hidden }),
  removeRoot: (path: string) => invoke<void>("remove_root", { path }),
  refreshRootWatch: () => invoke<void>("refresh_root_watch"),
  scanRepos: (root: string, depth: number) => invoke<FoundRepo[]>("scan_repos", { root, depth }),
  repoNameFromUrl: (url: string) => invoke<string>("repo_name_from_url", { url }),
  cloneRepo: (url: string, dest: string) => invoke<string>("clone_repo", { url, dest }),
  cancelClone: () => invoke<void>("cancel_clone"),
  defaultBranch: () => invoke<string>("default_branch"),
  initTarget: (dest: string) => invoke<InitTarget>("init_target", { dest }),
  initRepo: (dest: string, branch: string, remote: string) => invoke<InitResult>("init_repo", { dest, branch, remote }),
  clipboardGitUrl: () => invoke<string | null>("clipboard_git_url"),

  // --- worktrees ---
  listWorktrees: (repo: string) => invoke<Worktree[]>("list_worktrees", { repo }),
  worktreeStatus: (worktree: string) => invoke<WorktreeStatus>("worktree_status", { worktree }),
  watchRepo: (repo: string, worktrees: string[]) => invoke<string | null>("watch_repo", { repo, worktrees }),
  addWorktree: (repo: string, path: string, newBranch: string | null, start: string | null) =>
    invoke<string>("add_worktree", { repo, path, newBranch, start }),
  worktreeRemoveInfo: (repo: string, path: string) => invoke<RemoveInfo>("worktree_remove_info", { repo, path }),
  removeWorktree: (repo: string, path: string, force: boolean, deleteBranch: "none" | "safe" | "force") =>
    invoke<void>("remove_worktree", { repo, path, force, deleteBranch }),
  /** Remove linked worktrees (not forced; branches kept); resolves to how many went. */
  cleanUpWorktrees: (repo: string, paths: string[]) => invoke<number>("clean_up_worktrees", { repo, paths }),
  /** Whether a branch, remote branch or tag has the commit. */
  commitOnARef: (repo: string, sha: string) => invoke<boolean>("commit_on_a_ref", { repo, sha }),
  unlockWorktree: (repo: string, path: string) => invoke<void>("unlock_worktree", { repo, path }),
  listParked: () => invoke<string[]>("list_parked"),
  setParked: (path: string, parked: boolean) => invoke<void>("set_parked", { path, parked }),

  // --- history and diffs ---
  getUserEmail: (worktree: string) => invoke<string | null>("get_user_email", { worktree }),
  getLog: (worktree: string, rev: string, skip: number, limit: number, topo = true) =>
    invoke<Commit[]>("get_log", { worktree, rev, skip, limit, topo }),
  searchLog: (worktree: string, rev: string, query: string, skip: number, limit: number, topo = true) =>
    invoke<Commit[]>("search_log", { worktree, rev, query, skip, limit, topo }),
  getBranchInfo: (worktree: string, branch: string | null, base: string | null, head: string | null) =>
    invoke<BranchInfo>("get_branch_info", { worktree, branch, base, head }),
  refsFingerprint: (worktree: string) => invoke<string>("refs_fingerprint", { worktree }),
  getCommitDetails: (worktree: string, sha: string) => invoke<CommitDetails>("get_commit_details", { worktree, sha }),
  getChanges: (worktree: string, base: string, target: string) =>
    invoke<FileChange[]>("get_changes", { worktree, base, target }),
  getFilePair: (worktree: string, base: string, target: string, path: string, oldPath: string | null) =>
    invoke<FilePair>("get_file_pair", { worktree, base, target, path, oldPath }),
  getImagePair: (worktree: string, base: string, target: string, path: string, oldPath: string | null) =>
    invoke<ImagePair>("get_image_pair", { worktree, base, target, path, oldPath }),

  // --- history editing ---
  rewordCommit: (worktree: string, sha: string, message: string) =>
    invoke<string>("reword_commit", { worktree, sha, message }),
  squashCommits: (worktree: string, oldest: string, newest: string, message: string) =>
    invoke<string>("squash_commits", { worktree, oldest, newest, message }),
  resetInfo: (worktree: string, sha: string) => invoke<ResetInfo>("reset_info", { worktree, sha }),
  /** Returns the undone commit's message when a soft/mixed reset took off just the last commit. */
  resetTo: (worktree: string, sha: string, mode: "soft" | "mixed" | "hard") =>
    invoke<string | null>("reset_to", { worktree, sha, mode }),
  remotesContaining: (worktree: string, sha: string) => invoke<string[]>("remotes_containing", { worktree, sha }),
  /** HEAD's commits that no remote branch has, newest first (up to 1000). */
  unpushedCommits: (worktree: string) => invoke<string[]>("unpushed_commits", { worktree }),

  // --- web pages (forge.rs) ---
  /** The repo's remotes' names, and each one's repo on the web, for those that have one. */
  remotes: (repo: string) => invoke<Remotes>("remotes", { repo }),
  /** Where to link a commit: the remote that has it, or one to link a branch on instead. */
  webTarget: (worktree: string, sha: string) => invoke<WebTarget | null>("web_target", { worktree, sha }),
  /** A remote URL's repo home page, to compare with `remoteWebs`' `base`; null if it has none. */
  webHome: (url: string) => invoke<string | null>("web_home", { url }),

  // --- opening from other apps (launch.rs) ---
  /** The `gyttrium://` links and command lines received and not yet shown. */
  takeOpenRequests: () => invoke<OpenRequest[]>("take_open_requests"),
  /** The repo and worktree a path is in; fails if it isn't in one. */
  locatePath: (path: string) => invoke<Located>("locate_path", { path }),
  /** The name to show a branch or tag by (a remote's branch if there's no local one), or null. */
  findBranch: (repo: string, name: string) => invoke<string | null>("find_branch", { repo, name }),
  /** A commit, and whether it's in `head`'s history (and `base`'s); null if there's no such commit. */
  findCommit: (worktree: string, rev: string, head: string, base: string | null) =>
    invoke<FoundCommit | null>("find_commit", { worktree, rev, head, base }),

  // --- pull request comments (review/), through the site's command-line tool ---
  /** The remote whose pull request comments the repo shows (set in Repository settings), or null. */
  reviewRemote: (repo: string) => invoke<string | null>("review_remote", { repo }),
  /** Who the site's tool is signed in as (online). */
  reviewAccount: (repo: string, remote: string) => invoke<ReviewAccount>("review_account", { repo, remote }),
  /** The pull request for a branch: its open one, else the latest. */
  reviewFind: (repo: string, remote: string, branch: string) =>
    invoke<PullRequestSummary | null>("review_find", { repo, remote, branch }),
  reviewConversation: (repo: string, remote: string, number: number) =>
    invoke<Conversation>("review_conversation", { repo, remote, number }),
  reviewReply: (repo: string, remote: string, thread: string, body: string) =>
    invoke<ReviewComment>("review_reply", { repo, remote, thread, body }),
  reviewSetResolved: (repo: string, remote: string, thread: string, resolved: boolean) =>
    invoke<void>("review_set_resolved", { repo, remote, thread, resolved }),
  /** A comment on the pull request itself; `pr` is `Conversation.pullRequest.id`. */
  reviewComment: (repo: string, remote: string, pr: string, body: string) =>
    invoke<ReviewComment>("review_comment", { repo, remote, pr, body }),
  /** Change the text of a comment, review summary or the description (`subject`, its id); the text as saved. */
  reviewEdit: (repo: string, remote: string, kind: ReviewEditable, subject: string, body: string) =>
    invoke<string>("review_edit", { repo, remote, kind, subject, body }),
  /** React to a comment, review or pull request (`subject`, its id), or take it back; its reactions after. */
  reviewReact: (repo: string, remote: string, subject: string, content: ReactionContent, on: boolean) =>
    invoke<Reaction[]>("review_react", { repo, remote, subject, content, on }),
  /**
   * An image attached to a pull request comment (`from`, by id), read with the site's tool, which is signed in:
   * a data URL, or unless `data`, a signed URL that loads it for a few minutes.
   */
  reviewImage: (repo: string, remote: string, url: string, from?: string, data = false) =>
    invoke<string>("review_image", { repo, remote, url, from: from ?? null, data }),
  /**
   * Post a review at `commit` (the pull request's head): a summary and comments on lines. With `pending` (your
   * review not submitted yet, by id), the comments are added to it and it's submitted.
   */
  reviewSubmit: (
    repo: string,
    remote: string,
    pr: string,
    pending: string | null,
    commit: string,
    verdict: ReviewVerdict,
    summary: string,
    threads: NewThread[],
  ) => invoke<void>("review_submit", { repo, remote, pr, pending, commit, verdict, summary, threads }),
  /** Delete a comment, or your review not submitted yet (`subject`, its id). */
  reviewDelete: (repo: string, remote: string, kind: Exclude<ReviewEditable, "pull_request">, subject: string) =>
    invoke<void>("review_delete", { repo, remote, kind, subject }),

  // --- working files: browse, blame, revert, commit ---
  listDir: (worktree: string, dir: string) => invoke<DirEntry[]>("list_dir", { worktree, dir }),
  allFiles: (worktree: string) => invoke<string[]>("all_files", { worktree }),
  /** The repo's own icon (a favicon found in it) as a data URL, or null. */
  repoIcon: (repo: string) => invoke<string | null>("repo_icon", { repo }),
  dirtyPaths: (worktree: string) => invoke<DirtyPath[]>("dirty_paths", { worktree }),
  pathHistory: (worktree: string, rev: string, path: string, isDir: boolean, skip: number, limit: number) =>
    invoke<HistoryEntry[]>("path_history", { worktree, rev, path, isDir, skip, limit }),
  /** For lines of `path` at commit `rev`, the commit that last changed each (null: no such line). */
  lineOrigins: (worktree: string, rev: string, path: string, lines: number[]) =>
    invoke<(LineOrigin | null)[]>("line_origins", { worktree, rev, path, lines }),
  blameFile: (worktree: string, rev: string | null, path: string) =>
    invoke<Blame>("blame_file", { worktree, rev, path }),
  readTextFile: (worktree: string, path: string) => invoke<EditableFile>("read_text_file", { worktree, path }),
  /** Why a working file can't be quick-edited (binary, too large…), or null. Reads only its start. */
  /** Why a working file can't be quick-edited; with `rev`, also unless it's still that commit's version. */
  textEditRefusal: (worktree: string, path: string, rev: string | null = null) =>
    invoke<string | null>("text_edit_refusal", { worktree, path, rev }),
  /** Save a quick edit; `expected` is the version read (null overwrites). Returns the new version. */
  writeTextFile: (worktree: string, path: string, text: string, bom: boolean, expected: string | null) =>
    invoke<string>("write_text_file", { worktree, path, text, bom, expected }),
  /** An image in the worktree, or as committed at `rev`, as a data URL (for Markdown previews). */
  imageDataUrl: (worktree: string, path: string, rev: string | null = null) =>
    invoke<string>("image_data_url", { worktree, path, rev }),
  /** A text file as committed at `rev` (a Markdown preview of a file that isn't on disk). */
  readTextAt: (worktree: string, rev: string, path: string) => invoke<string>("read_text_at", { worktree, rev, path }),
  revertPaths: (worktree: string, paths: string[]) => invoke<number>("revert_paths", { worktree, paths }),
  /** Whether something is at a repo-relative path in the worktree now. */
  pathExists: (worktree: string, path: string) => invoke<boolean>("path_exists", { worktree, path }),
  /** Moves files or folders to the OS trash; returns how many. */
  deletePaths: (worktree: string, paths: string[]) => invoke<number>("delete_paths", { worktree, paths }),
  /** Rename or move a file or folder (repo-relative paths). Returns the new path. */
  renamePath: (worktree: string, path: string, newPath: string) =>
    invoke<string>("rename_path", { worktree, path, newPath }),
  commitPaths: (worktree: string, message: string, paths: string[], amend: boolean) =>
    invoke<string>("commit_paths", { worktree, message, paths, amend }),
  /** Who a commit here would be by, as "Name <email>"; errs if git can't tell. */
  commitIdentity: (worktree: string) => invoke<string>("commit_identity", { worktree }),

  // --- branches ---
  listBranchNames: (worktree: string) => invoke<string[]>("list_branch_names", { worktree }),
  listBranchRefs: (worktree: string) => invoke<BranchRef[]>("list_branch_refs", { worktree }),
  /** Whether all of `branch`'s changes are on `base` (full ref names); null if it can't tell. */
  changesOnBase: (worktree: string, base: string, branch: string) =>
    invoke<boolean | null>("changes_on_base", { worktree, base, branch }),
  createBranch: (worktree: string, name: string, start: string | null, doSwitch: boolean) =>
    invoke<void>("create_branch", { worktree, name, start, switch: doSwitch }),
  switchBranch: (worktree: string, branch: string | null, create: string | null) =>
    invoke<void>("switch_branch", { worktree, branch, create }),
  renameBranch: (repo: string, old: string, newName: string, unsetUpstream: boolean) =>
    invoke<void>("rename_branch", { repo, old, new: newName, unsetUpstream }),
  deleteBranch: (repo: string, name: string, remoteToo: boolean) =>
    invoke<void>("delete_branch", { repo, name, remoteToo }),
  deleteRemoteBranch: (repo: string, branch: string) => invoke<void>("delete_remote_branch", { repo, branch }),

  // --- fetch, pull, push ---
  // `key` names the operation, so `cancelNetwork(key)` can stop it.
  fetchRepo: (repo: string, key: string, unattended = false) => invoke<string>("fetch_repo", { repo, key, unattended }),
  fetchRemote: (repo: string, remote: string, key: string) => invoke<string>("fetch_remote", { repo, remote, key }),
  fetchRemoteBranch: (repo: string, branch: string, key: string) =>
    invoke<string>("fetch_remote_branch", { repo, branch, key }),
  pullWorktree: (worktree: string, autostash: boolean, key: string) =>
    invoke<string>("pull_worktree", { worktree, autostash, key }),
  pullInfo: (repo: string, branch: string) => invoke<PullInfo | null>("pull_info", { repo, branch }),
  trackRemote: (repo: string, branch: string, remote: string) =>
    invoke<string>("track_remote", { repo, branch, remote }),
  updateBranch: (repo: string, branch: string, key: string) => invoke<string>("update_branch", { repo, branch, key }),
  /** Find pull request `number` and fetch its branch (from a fork: its commits, into `pr/<number>`). */
  findPullRequest: (repo: string, number: number, key: string) =>
    invoke<FoundPullRequest>("find_pull_request", { repo, number, key }),
  /** Every pull request's number and head commit on `remote` (`git ls-remote`). */
  pullRequestHeads: (repo: string, remote: string, key: string) =>
    invoke<[number, string][]>("pull_request_heads", { repo, remote, key }),
  /** Stop a fetch or pull started with this key; it then fails with "cancelled". */
  cancelNetwork: (key: string) => invoke<void>("cancel_network", { key }),
  /** Where a push would go: `remote`, or where `git push` would send it if null. */
  /**
   * `ownName`: push to the branch's own name rather than an upstream named otherwise (see `PushInfo.otherName`);
   * null decides as the backend does (yes if the upstream is the remote's default branch).
   */
  pushInfo: (repo: string, branch: string, remote: string | null = null, ownName: boolean | null = null) =>
    invoke<PushInfo>("push_info", { repo, branch, remote, ownName }),
  /** Output streams as `push-progress` events tagged with `key`. */
  pushBranch: (
    repo: string,
    branch: string,
    remote: string | null,
    ownName: boolean | null,
    forceWithLease: boolean,
    noVerify: boolean,
    tags: string[],
    key: string,
  ) => invoke<string>("push_branch", { repo, branch, remote, ownName, forceWithLease, noVerify, tags, key }),
  cancelPush: () => invoke<void>("cancel_push"),

  // --- repository settings ---
  repoSettings: (repo: string) => invoke<RepoSettings>("repo_settings", { repo }),
  /** Save the dialog's changes at once; returns the remotes it added (to fetch). */
  saveRepoSettings: (repo: string, edit: SettingsEdit) => invoke<string[]>("save_repo_settings", { repo, edit }),

  // --- tags ---
  listTags: (repo: string) => invoke<Tag[]>("list_tags", { repo }),
  createTag: (repo: string, name: string, sha: string, message: string) =>
    invoke<void>("create_tag", { repo, name, sha, message }),
  tagRemote: (repo: string) => invoke<string | null>("tag_remote", { repo }),
  tagPushInfo: (worktree: string, name: string) => invoke<TagPushInfo>("tag_push_info", { worktree, name }),
  pushTag: (repo: string, name: string) => invoke<string>("push_tag", { repo, name }),
  deleteTag: (repo: string, name: string, remoteToo: boolean) => invoke<void>("delete_tag", { repo, name, remoteToo }),

  // --- rebase ---
  mergePreview: (repo: string, into: string, from: string) =>
    invoke<MergePreview>("merge_preview", { repo, into, from }),
  mergeStart: (repo: string, into: string, from: string, mode: MergeMode, autostash: boolean, key: string) =>
    invoke<"done" | "stopped" | "squashed">("merge_start", { repo, into, from, mode, autostash, key }),
  mergeState: (worktree: string) => invoke<MergeState | null>("merge_state", { worktree }),
  mergeContinue: (worktree: string) => invoke<"done" | "squashed">("merge_continue", { worktree }),
  squashMessage: (worktree: string, from: string, into: string) =>
    invoke<string>("squash_message", { worktree, from, into }),
  squashCommit: (worktree: string, message: string) => invoke<string | null>("squash_commit", { worktree, message }),
  squashAbort: (worktree: string) => invoke<void>("squash_abort", { worktree }),
  mergedBranchDeletable: (repo: string, branch: string) =>
    invoke<{ upstream: string | null } | null>("merged_branch_deletable", { repo, branch }),
  deleteMergedBranch: (repo: string, branch: string, into: string, squashed: boolean, remoteToo: boolean) =>
    invoke<void>("delete_merged_branch", { repo, branch, into, squashed, remoteToo }),
  mergeAbort: (worktree: string) => invoke<void>("merge_abort", { worktree }),
  rebaseState: (worktree: string) => invoke<RebaseState | null>("rebase_state", { worktree }),
  /** Output streams as `rebase-progress` events tagged with `key`. */
  rebaseStart: (worktree: string, onto: string, since: string | null, autostash: boolean, key: string) =>
    invoke<"done" | "stopped">("rebase_start", { worktree, onto, since, autostash, key }),
  rebaseContinue: (worktree: string, key: string) => invoke<"done" | "stopped">("rebase_continue", { worktree, key }),
  rebaseSkip: (worktree: string) => invoke<"done" | "stopped">("rebase_skip", { worktree }),
  rebaseAbort: (worktree: string) => invoke<void>("rebase_abort", { worktree }),

  // --- other apps: terminal, editor, default app ---
  terminalPresets: () => invoke<AppPreset[]>("terminal_presets"),
  openTerminal: (path: string, preset: string, custom: string) =>
    invoke<void>("open_terminal", { path, preset, custom }),
  editorPresets: () => invoke<AppPreset[]>("editor_presets"),
  openEditor: (path: string, preset: string, custom: string) => invoke<void>("open_editor", { path, preset, custom }),
  openDefault: (path: string) => invoke<void>("open_default", { path }),
  /** macOS: do the system's title bar double-click action (zoom, minimise or nothing). */
  titleBarDoubleClick: () => invoke<void>("title_bar_double_click"),
  /** Restart into a newly installed update (see `relaunch_after_update`). */
  relaunchAfterUpdate: () => invoke<void>("relaunch_after_update"),

  // --- git program ---
  appInfo: () => invoke<AppInfo>("app_info"),
  appUsage: () => invoke<Usage>("app_usage"),
  gitInfo: () => invoke<GitInfo>("git_info"),
  checkGit: (path: string) => invoke<GitInfo>("check_git", { path }),
  setGitPath: (path: string) => invoke<GitInfo>("set_git_path", { path }),
};

// A commit's details never change, so they're fetched once and kept for the session
// (commit tooltips and the blame dialog's panel share them).
const detailsCache = new Map<string, Promise<CommitDetails>>();
const detailsLoaded = new Map<string, CommitDetails>();
/** `api.getCommitDetails`, cached by SHA. A failed fetch isn't kept. */
export function commitDetails(worktree: string, sha: string): Promise<CommitDetails> {
  let p = detailsCache.get(sha);
  if (!p) {
    p = api.getCommitDetails(worktree, sha);
    p.then(
      (d) => detailsLoaded.set(sha, d),
      () => detailsCache.delete(sha),
    );
    detailsCache.set(sha, p);
  }
  return p;
}
/** A commit's details if they're already loaded, so a view can show them without a blank frame. */
export function loadedCommitDetails(sha: string): CommitDetails | null {
  return detailsLoaded.get(sha) ?? null;
}
