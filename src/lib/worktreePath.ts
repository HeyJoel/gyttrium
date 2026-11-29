import { tildify } from "./paths";

export const DEFAULT_WORKTREE_PATTERN = "{parent}/{repo}.worktrees/{branch}";

/** A branch name as a single folder name: `feature/x y` → `feature-x-y`. */
export function branchSlug(branch: string) {
  return branch
    .trim()
    .replace(/^origin\//, "")
    .replace(/[\\/:*?"<>|\s]+/g, "-");
}

/**
 * Where a new worktree goes, from the pattern in Settings › Worktrees.
 * Tokens: {repo} repo folder name, {parent} the folder containing the repo,
 * {repoPath} the repo's own folder, {branch} the branch as a folder name.
 * A leading `~` is fine (the backend expands it).
 */
export function worktreeFolder(pattern: string, repoPath: string, branch: string) {
  const sep = repoPath.includes("\\") ? "\\" : "/";
  const repo = repoPath.split(/[\\/]/).filter(Boolean).pop() ?? "repo";
  const parent = repoPath.replace(/[\\/][^\\/]+[\\/]?$/, "");
  const out = (pattern.trim() || DEFAULT_WORKTREE_PATTERN)
    .replaceAll("{repoPath}", repoPath)
    .replaceAll("{parent}", parent)
    .replaceAll("{repo}", repo)
    .replaceAll("{branch}", branchSlug(branch) || "branch")
    .replace(/[\\/]+/g, sep);
  return tildify(out);
}
