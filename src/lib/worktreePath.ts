import { baseName, tildify } from "./paths";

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
  return expand(pattern, repoPath, branchSlug(branch) || "branch");
}

/**
 * The pattern's path up to where the branch name goes (e.g.
 * `~/dev/app.worktrees/`), shown before a branch has been named. A pattern
 * without `{branch}` gives the whole folder.
 */
export function worktreeFolderPrefix(pattern: string, repoPath: string) {
  const full = pattern.trim() || DEFAULT_WORKTREE_PATTERN;
  const at = full.indexOf("{branch}");
  return expand(at < 0 ? full : full.slice(0, at), repoPath, "");
}

function expand(pattern: string, repoPath: string, branch: string) {
  const sep = repoPath.includes("\\") ? "\\" : "/";
  const repo = baseName(repoPath) || "repo";
  const parent = repoPath.replace(/[\\/][^\\/]+[\\/]?$/, "");
  const out = (pattern.trim() || DEFAULT_WORKTREE_PATTERN)
    .replaceAll("{repoPath}", repoPath)
    .replaceAll("{parent}", parent)
    .replaceAll("{repo}", repo)
    .replaceAll("{branch}", branch)
    .replace(/[\\/]+/g, sep);
  return tildify(out);
}
