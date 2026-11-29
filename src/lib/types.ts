export interface RepoInfo {
  path: string;
  name: string;
  ok: boolean;
  /** The watched folder this repo was found in (null = added by hand). */
  root: string | null;
}

export interface BranchRef {
  name: string;
  remote: boolean;
  time: number;
  subject: string;
  author: string;
  merged: boolean;
  isDefault: boolean;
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

export interface Tag {
  name: string;
  sha: string;
  time: number;
  annotated: boolean;
  subject: string;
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
  candidates: string[];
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
