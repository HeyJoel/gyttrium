import { copyText } from "./clipboard";
import type { MenuItem } from "./components/ContextMenu.svelte";
import type { PullInfo } from "./types";
import { mod } from "./shortcuts";
import { store } from "./store.svelte";

/**
 * Right-click menu for the History and Files headers (the middle pane): the
 * network actions (Push is also a header button, but sits with Fetch here),
 * Refresh, and copying. Other header and filter-bar buttons aren't repeated.
 * `push` opens the header Push button's dialog.
 */
export function middlePaneItems(push: () => void, newWorktree?: (branch: string) => void): MenuItem[] {
  const view = store.view;
  const items: MenuItem[] = [];
  const repo = view.selectedRepo;
  if (repo) items.push({ label: "Fetch", action: () => store.fetchRepo(repo) });
  // Same rule as the header's Push button: the worktree's branch, not a branch viewed without one.
  const wt = view.viewRef ? null : view.currentWorktree;
  const pushBranch = wt?.branch;
  // Same rule as the header's Pull button (`View.pullStatus`).
  const pull = view.pullStatus;
  items.push({
    label: !pull.branch ? "Pull" : `Pull ${pull.branch}${pull.choose ? "…" : ""}`,
    disabled: !!pull.blocked,
    title: pull.blocked ? `Can't pull: ${pull.blocked}` : (pull.detail ?? "Fast-forward"),
    action: () => repo && wt && pull.branch && store.pull(repo, wt.path, pull.branch),
  });
  const info = pull.branch && view.pullInfo?.branch === pull.branch ? view.pullInfo.info : null;
  if (repo && pull.branch) items.push(...trackItems(repo, pull.branch, info));
  items.push({
    label: pushBranch ? `Push ${pushBranch}…` : "Push…",
    disabled: !pushBranch,
    title: pushBranch
      ? undefined
      : view.viewRef
        ? "Open the branch's worktree to push it"
        : "The worktree isn't on a branch (detached HEAD)",
    action: push,
  });
  items.push({ label: "Refresh", hint: `${mod}R`, action: () => store.refreshEverything() });
  // A branch viewed without its worktree: go to the one it's checked out in, or make one for it.
  if (repo && view.viewRef) {
    const remote = !!view.branchRefs.find((r) => r.name === view.viewRef)?.remote;
    const item = worktreeItem(repo, view.viewRef, remote, newWorktree);
    if (item) items.push({ ...item, separator: true });
  }
  const branch = view.viewRef ?? view.currentWorktree?.branch;
  if (branch)
    items.push({ label: "Copy branch name", separator: true, action: () => copyText(branch, "Copied branch name") });
  const wtPath = view.viewRef ? null : view.selectedWorktree;
  if (wtPath)
    items.push({ label: "Copy worktree path", separator: !branch, action: () => copyText(wtPath, "Copied path") });
  return items;
}

/**
 * "Go to its worktree" for a branch checked out in one, else "New worktree from this branch…" (given
 * `newWorktree`). A remote branch's worktree would be its local branch of the same name, so one checked out
 * already counts. Shared by the history header's menu and the sidebar's branch menu.
 */
export function worktreeItem(
  repo: string,
  branch: string,
  remote: boolean,
  newWorktree?: (branch: string) => void,
): MenuItem | null {
  const local = remote ? branch.slice(branch.indexOf("/") + 1) : branch;
  const wt = (store.worktrees[repo] ?? []).find((w) => w.branch === local);
  if (wt)
    return {
      label: remote ? `Go to ${local}'s worktree` : "Go to its worktree",
      action: () => store.view.selectWorktree(repo, wt.path),
    };
  return newWorktree ? { label: "New worktree from this branch…", action: () => newWorktree(branch) } : null;
}

/**
 * In a fork, "Track upstream/main…" (or back to "Track origin/main…"): the
 * other copies `branch` could pull from, as `info` (its `pullInfo`) lists them.
 * Shared by the header menu and the sidebar's worktree and branch menus.
 */
export function trackItems(repo: string, branch: string, info: PullInfo | null): MenuItem[] {
  if (!info) return [];
  return info.others.map((o) => ({
    label: `Track ${o.name}…`,
    title: `Pull ${branch} from ${o.name} instead of ${info.upstream} (Push isn't affected)`,
    action: () => store.trackRemote(repo, branch, info.upstream, o),
  }));
}
