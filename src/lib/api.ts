import { invoke } from "@tauri-apps/api/core";
import type {
  GitInfo,
  Tag,
  RebaseState,
  BranchRef,
  WatchedRoot,
  DirEntry,
  DirtyPath,
  HistoryEntry,
  BranchInfo,
  Commit,
  CommitDetails,
  FileChange,
  FilePair,
  RepoInfo,
  Worktree,
} from "./types";

export const api = {
  listRepos: () => invoke<RepoInfo[]>("list_repos"),
  addRepo: (path: string) => invoke<RepoInfo>("add_repo", { path }),
  removeRepo: (path: string, fromRoot: boolean) => invoke<void>("remove_repo", { path, fromRoot }),
  listRoots: () => invoke<WatchedRoot[]>("list_roots"),
  addRoot: (path: string, depth: number, hidden: string[]) => invoke<void>("add_root", { path, depth, hidden }),
  removeRoot: (path: string) => invoke<void>("remove_root", { path }),
  refreshRootWatch: () => invoke<void>("refresh_root_watch"),
  reorderRepos: (paths: string[]) => invoke<void>("reorder_repos", { paths }),
  listWorktrees: (repo: string) => invoke<Worktree[]>("list_worktrees", { repo }),
  getUserEmail: (worktree: string) => invoke<string | null>("get_user_email", { worktree }),
  watchRepo: (repo: string, worktrees: string[]) => invoke<string | null>("watch_repo", { repo, worktrees }),
  listDir: (worktree: string, dir: string) => invoke<DirEntry[]>("list_dir", { worktree, dir }),
  allFiles: (worktree: string) => invoke<string[]>("all_files", { worktree }),
  dirtyPaths: (worktree: string) => invoke<DirtyPath[]>("dirty_paths", { worktree }),
  pathHistory: (worktree: string, rev: string, path: string, isDir: boolean, skip: number, limit: number) =>
    invoke<HistoryEntry[]>("path_history", { worktree, rev, path, isDir, skip, limit }),
  revertPaths: (worktree: string, paths: string[]) => invoke<number>("revert_paths", { worktree, paths }),
  commitPaths: (worktree: string, message: string, paths: string[], amend: boolean) =>
    invoke<string>("commit_paths", { worktree, message, paths, amend }),
  scanRepos: (root: string, depth: number) => invoke<{ path: string; name: string }[]>("scan_repos", { root, depth }),
  repoNameFromUrl: (url: string) => invoke<string>("repo_name_from_url", { url }),
  cloneRepo: (url: string, dest: string) => invoke<string>("clone_repo", { url, dest }),
  cancelClone: () => invoke<void>("cancel_clone"),
  addWorktree: (repo: string, path: string, newBranch: string | null, start: string | null) =>
    invoke<string>("add_worktree", { repo, path, newBranch, start }),
  worktreeRemoveInfo: (repo: string, path: string) =>
    invoke<{ branch: string | null; dirty: number; locked: boolean; lockReason: string | null; merged: boolean }>(
      "worktree_remove_info",
      { repo, path },
    ),
  removeWorktree: (repo: string, path: string, force: boolean, deleteBranch: "none" | "safe" | "force") =>
    invoke<void>("remove_worktree", { repo, path, force, deleteBranch }),
  unlockWorktree: (repo: string, path: string) => invoke<void>("unlock_worktree", { repo, path }),
  pruneWorktrees: (repo: string) => invoke<void>("prune_worktrees", { repo }),
  terminalPresets: () => invoke<{ id: string; label: string }[]>("terminal_presets"),
  openTerminal: (path: string, preset: string, custom: string) =>
    invoke<void>("open_terminal", { path, preset, custom }),
  fetchRepo: (repo: string) => invoke<string>("fetch_repo", { repo }),
  pullWorktree: (worktree: string) => invoke<string>("pull_worktree", { worktree }),
  updateBranch: (repo: string, branch: string) => invoke<string>("update_branch", { repo, branch }),
  fetchRemoteBranch: (repo: string, branch: string) => invoke<string>("fetch_remote_branch", { repo, branch }),
  pushInfo: (repo: string, branch: string) =>
    invoke<{
      remote: string;
      remoteBranch: string;
      hasUpstream: boolean;
      ahead: number;
      behind: number;
      tags: string[];
    }>("push_info", {
      repo,
      branch,
    }),
  pushBranch: (repo: string, branch: string, forceWithLease: boolean, noVerify: boolean, tags: string[], key: string) =>
    invoke<string>("push_branch", { repo, branch, forceWithLease, noVerify, tags, key }),
  cancelPush: () => invoke<void>("cancel_push"),
  renameBranch: (repo: string, old: string, newName: string, unsetUpstream: boolean) =>
    invoke<void>("rename_branch", { repo, old, new: newName, unsetUpstream }),
  deleteBranch: (repo: string, name: string, remoteToo: boolean) =>
    invoke<void>("delete_branch", { repo, name, remoteToo }),
  deleteRemoteBranch: (repo: string, branch: string) => invoke<void>("delete_remote_branch", { repo, branch }),
  clipboardGitUrl: () => invoke<string | null>("clipboard_git_url"),
  createBranch: (worktree: string, name: string, start: string | null, doSwitch: boolean) =>
    invoke<void>("create_branch", { worktree, name, start, switch: doSwitch }),
  switchBranch: (worktree: string, branch: string | null, create: string | null) =>
    invoke<void>("switch_branch", { worktree, branch, create }),
  worktreeStatus: (worktree: string) =>
    invoke<{ count: number; lastActivity: number }>("worktree_status", { worktree }),
  listParked: () => invoke<string[]>("list_parked"),
  setParked: (path: string, parked: boolean) => invoke<void>("set_parked", { path, parked }),
  openDefault: (path: string) => invoke<void>("open_default", { path }),
  titleBarDoubleClick: () => invoke<"zoom" | "minimize" | "none">("title_bar_double_click"),
  doubleClickInterval: () => invoke<number>("double_click_interval"),
  editorPresets: () => invoke<{ id: string; label: string }[]>("editor_presets"),
  openEditor: (path: string, preset: string, custom: string) => invoke<void>("open_editor", { path, preset, custom }),
  blameFile: (worktree: string, rev: string | null, path: string) =>
    invoke<{
      text: string;
      lines: number[];
      commits: { sha: string; author: string; email: string; time: number; summary: string; uncommitted: boolean }[];
    }>("blame_file", { worktree, rev, path }),
  gitInfo: () => invoke<GitInfo>("git_info"),
  checkGit: (path: string) => invoke<GitInfo>("check_git", { path }),
  setGitPath: (path: string) => invoke<GitInfo>("set_git_path", { path }),
  listTags: (repo: string) => invoke<Tag[]>("list_tags", { repo }),
  createTag: (repo: string, name: string, sha: string, message: string) =>
    invoke<void>("create_tag", { repo, name, sha, message }),
  tagRemote: (repo: string) => invoke<string | null>("tag_remote", { repo }),
  pushTag: (repo: string, name: string) => invoke<string>("push_tag", { repo, name }),
  tagPushInfo: (worktree: string, name: string) =>
    invoke<{ remote: string; onRemote: boolean; branch: string | null }>("tag_push_info", { worktree, name }),
  deleteTag: (repo: string, name: string, remoteToo: boolean) => invoke<void>("delete_tag", { repo, name, remoteToo }),
  rebaseState: (worktree: string) => invoke<RebaseState | null>("rebase_state", { worktree }),
  rebaseStart: (worktree: string, onto: string, autostash: boolean, key: string) =>
    invoke<"done" | "stopped">("rebase_start", { worktree, onto, autostash, key }),
  rebaseContinue: (worktree: string, key: string) => invoke<"done" | "stopped">("rebase_continue", { worktree, key }),
  rebaseSkip: (worktree: string) => invoke<"done" | "stopped">("rebase_skip", { worktree }),
  rebaseAbort: (worktree: string) => invoke<void>("rebase_abort", { worktree }),
  statusCount: (worktree: string) => invoke<number>("status_count", { worktree }),
  getLog: (worktree: string, rev: string, skip: number, limit: number, topo = true) =>
    invoke<Commit[]>("get_log", { worktree, rev, skip, limit, topo }),
  searchLog: (worktree: string, rev: string, query: string, skip: number, limit: number, topo = true) =>
    invoke<Commit[]>("search_log", { worktree, rev, query, skip, limit, topo }),
  listBranchNames: (worktree: string) => invoke<string[]>("list_branch_names", { worktree }),
  getBranchInfo: (worktree: string, branch: string | null, base: string | null, head: string | null) =>
    invoke<BranchInfo>("get_branch_info", { worktree, branch, base, head }),
  refsFingerprint: (worktree: string) => invoke<string>("refs_fingerprint", { worktree }),
  listBranchRefs: (worktree: string) => invoke<BranchRef[]>("list_branch_refs", { worktree }),
  getCommitDetails: (worktree: string, sha: string) => invoke<CommitDetails>("get_commit_details", { worktree, sha }),
  getChanges: (worktree: string, base: string, target: string) =>
    invoke<FileChange[]>("get_changes", { worktree, base, target }),
  rewordCommit: (worktree: string, sha: string, message: string) =>
    invoke<string>("reword_commit", { worktree, sha, message }),
  squashCommits: (worktree: string, oldest: string, newest: string, message: string) =>
    invoke<string>("squash_commits", { worktree, oldest, newest, message }),
  resetInfo: (worktree: string, sha: string) =>
    invoke<{ commits: number; pushedTo: string[] }>("reset_info", { worktree, sha }),
  resetTo: (worktree: string, sha: string, mode: "soft" | "mixed" | "hard") =>
    invoke<void>("reset_to", { worktree, sha, mode }),
  remotesContaining: (worktree: string, sha: string) => invoke<string[]>("remotes_containing", { worktree, sha }),
  getImagePair: (worktree: string, base: string, target: string, path: string, oldPath: string | null) =>
    invoke<{
      original: { dataUrl: string | null; size: number; tooLarge: boolean };
      modified: { dataUrl: string | null; size: number; tooLarge: boolean };
    }>("get_image_pair", { worktree, base, target, path, oldPath }),
  getFilePair: (worktree: string, base: string, target: string, path: string, oldPath: string | null) =>
    invoke<FilePair>("get_file_pair", { worktree, base, target, path, oldPath }),
};
