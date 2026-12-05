import { copyText } from "./clipboard";
import type { MenuItem } from "./components/ContextMenu.svelte";
import { mod } from "./shortcuts";
import { store } from "./store.svelte";

/**
 * Right-click menu for the History and Files headers (the middle pane): the
 * network actions (Push is also a header button, but sits with Fetch here),
 * Refresh, and copying. Other header and filter-bar buttons aren't repeated.
 * `push` opens the header Push button's dialog.
 */
export function middlePaneItems(push: () => void): MenuItem[] {
  const view = store.view;
  const items: MenuItem[] = [];
  const repo = view.selectedRepo;
  if (repo) items.push({ label: "Fetch", action: () => store.fetchRepo(repo) });
  // Same rule as the header's Push button: the worktree's branch, not a branch viewed without one.
  const pushBranch = view.viewRef ? null : view.currentWorktree?.branch;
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
  const branch = view.viewRef ?? view.currentWorktree?.branch;
  if (branch) items.push({ label: "Copy branch name", separator: true, action: () => copyText(branch, "Copied name") });
  const wt = view.viewRef ? null : view.selectedWorktree;
  if (wt) items.push({ label: "Copy worktree path", separator: !branch, action: () => copyText(wt, "Copied path") });
  return items;
}
