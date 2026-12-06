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
  const wt = view.viewRef ? null : view.currentWorktree;
  const pushBranch = wt?.branch;
  // Same rule as the header's Pull button (`View.pullStatus`).
  const pull = view.pullStatus;
  items.push({
    label: pull.branch ? `Pull ${pull.branch}` : "Pull",
    disabled: !!pull.blocked,
    title: pull.blocked ? `Can't pull: ${pull.blocked}` : (pull.detail ?? "Fast-forward only"),
    action: () => repo && wt && pull.branch && store.pullWorktree(repo, wt.path, pull.branch),
  });
  // In a fork, a branch tracking the fork's copy can switch to the project's.
  const info = pull.branch && view.pullInfo?.branch === pull.branch ? view.pullInfo.info : null;
  if (repo && pull.branch && info?.project) {
    const { upstream, project } = info;
    items.push({
      label: `Track ${project}…`,
      title: `Pull ${pull.branch} from the project's copy instead of ${upstream}; Push still goes to your fork`,
      action: () => store.trackProject(repo, pull.branch!, upstream, project!),
    });
  }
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
