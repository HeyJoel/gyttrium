import { copyText } from "./clipboard";
import type { MenuItem } from "./components/ContextMenu.svelte";
import type { PullInfo } from "./types";
import { mod } from "./shortcuts";
import { store } from "./store.svelte";

/**
 * Right-click menu for the History and Files headers (the middle pane): the
 * network actions (Push is also a header button, but sits with Fetch here),
 * Refresh, and copying. Other header and filter-bar buttons aren't repeated.
 * `push` opens the header Push button's dialog, and `rebase` and `reset` the
 * Pull button's Rebase and Reset dialogs, onto or to the upstream.
 */
export function middlePaneItems({
  push,
  rebase,
  reset,
}: {
  push: () => void;
  rebase: () => void;
  reset: () => void;
}): MenuItem[] {
  const view = store.view;
  const items: MenuItem[] = [];
  const repo = view.selectedRepo;
  if (repo) items.push({ label: "Fetch", action: () => store.fetchRepo(repo) });
  // Same rule as the header's Push button: the worktree's branch, not a branch viewed without one.
  const wt = view.viewRef ? null : view.currentWorktree;
  const pushBranch = wt?.branch;
  // Same rule as the header's Pull button (`View.pullStatus`).
  const pull = view.pullStatus;
  const byRebase = !pull.blocked && !!pull.rebaseOnto;
  items.push({
    label: !pull.branch ? "Pull" : byRebase ? `Pull ${pull.branch} by rebasing…` : `Pull ${pull.branch}`,
    disabled: !!pull.blocked,
    title: pull.blocked ? `Can't pull: ${pull.blocked}` : (pull.detail ?? "Fast-forward only"),
    action: () => (byRebase ? rebase() : repo && wt && pull.branch && store.pullWorktree(repo, wt.path, pull.branch)),
  });
  // The upstream was rewritten under a branch with nothing of its own: resetting to it is the way to pull.
  if (pull.resetTo)
    items.push({
      label: `Reset to ${pull.resetTo.name}…`,
      title: `Move ${pull.branch} to ${pull.resetTo.name}, dropping its old version`,
      action: reset,
    });
  // Diverged from its upstream (and the config doesn't make Pull rebase): rebasing onto it is the way to pull.
  if (pull.rebaseOnto && !byRebase)
    items.push({
      label: `Rebase onto ${pull.rebaseOnto}…`,
      title: `Replay ${pull.branch}'s own commits on top of ${pull.rebaseOnto}, so it has both`,
      action: rebase,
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
  const branch = view.viewRef ?? view.currentWorktree?.branch;
  if (branch) items.push({ label: "Copy branch name", separator: true, action: () => copyText(branch, "Copied name") });
  const wtPath = view.viewRef ? null : view.selectedWorktree;
  if (wtPath)
    items.push({ label: "Copy worktree path", separator: !branch, action: () => copyText(wtPath, "Copied path") });
  return items;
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
