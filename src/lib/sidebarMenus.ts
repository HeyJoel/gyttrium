// The sidebar's right-click menus for one thing: a repo, a worktree, a branch, a tag, a remote's group of
// branches. Their dialogs belong to the sidebar, which opens them through `SidebarMenus.open`. The section
// headers' menus, which act on the sidebar's own view state, stay in Sidebar.svelte.

import { store } from "./store.svelte";
import { api } from "./api";
import { copyText } from "./clipboard";
import { openElsewhereItems } from "./fileMenu";
import { trackItems, worktreeItem } from "./paneMenu";
import { gyttriumLinkItem, lateWebItems, webItems } from "./webMenu";
import {
  branchUrl,
  compareUrl,
  fetchesPullRequests,
  pullRequestName,
  pullRequestNumber,
  pullRequestUrl,
  tagUrl,
} from "./forge";
import type { BranchRef, WebKind, Worktree } from "./types";
import type { LateItems, MenuEntry, MenuItem } from "./components/ContextMenu.svelte";

/** The sidebar's dialogs. */
export type SidebarDialog =
  | { kind: "scan" }
  | { kind: "newRepo" }
  | { kind: "newWorktree"; repo: string; branch?: string }
  | { kind: "removeWorktree"; repo: string; worktree: Worktree }
  | { kind: "push"; repo: string; branch: string }
  | { kind: "rename"; repo: string; branch: string }
  | { kind: "switch"; repo: string; worktree: Worktree }
  | { kind: "rebase"; repo: string; worktree: Worktree }
  | { kind: "merge"; repo: string; into: string | null; from: string | null }
  | { kind: "newBranch"; repo: string; worktree: Worktree; start: string | null }
  | { kind: "settings"; repo: string; remote?: string }
  | { kind: "pullRequest"; repo: string; initial?: string }
  | { kind: "cleanUp"; repo: string }
  | { kind: "cleanUpWorktrees"; repo: string };

/** What the menus need from the sidebar. */
export interface SidebarMenus {
  /** Open one of the sidebar's dialogs. */
  open: (dialog: SidebarDialog) => void;
  /** Show an error in the sidebar. */
  error: (message: string) => void;
}

/**
 * The pull request a branch is for: a fetched pr/<n> branch's upstream, or one whose head it is (known after a
 * fetch). A default branch, or one just made, only shares the commit: after a fast-forward merge the pull
 * request's head is main's tip, and so is every branch just made from main.
 */
export function prFor(b: BranchRef): { n: number; remote: string } | null {
  const n = b.upstreamRef ? pullRequestNumber(b.upstreamRef) : null;
  if (n !== null && b.upstreamRemote) return { n, remote: b.upstreamRemote };
  if (b.isDefault || b.freshSince !== null) return null;
  return store.pullRequests[store.view.selectedRepo ?? ""]?.[b.sha] ?? null;
}

/** New branch, made in (and optionally switching) the selected worktree; null if there's no worktree to make it in. */
export function newBranchDialog(start: string | null = null): SidebarDialog | null {
  const worktree = store.view.currentWorktree;
  const repo = store.view.selectedRepo;
  return repo && worktree ? { kind: "newBranch", repo, worktree, start } : null;
}

/** In a fork, "Track upstream/main…" and the like, after a quick local look at the branch's upstream. */
function lateTrackItems(repo: string, branch: string): LateItems {
  return {
    late: api
      .pullInfo(repo, branch)
      .then((i) => trackItems(repo, branch, i))
      .catch(() => []),
    placeholder: [],
  };
}

/** A branch checked out in a worktree opens that worktree; others are explored. */
function openBranchInTab(repo: string, name: string) {
  const wt = store.worktrees[repo]?.find((w) => w.branch === name);
  store.openInNewTab(wt ? { repo, worktree: wt.path } : { repo, ref: name });
}

/** A branch's menu, local or a remote's, in the selected repo. */
export function branchMenuItems(ui: SidebarMenus, b: BranchRef, hasWorktree: boolean): MenuEntry[] {
  const { name, remote } = b;
  const repo = store.view.selectedRepo!;
  // Merge this branch into the one checked out in the selected worktree; on that
  // branch itself, merge something into it. Either can be changed in the dialog.
  const current = store.view.viewRef ? null : (store.view.currentWorktree?.branch ?? null);
  const mergeItem: MenuItem = {
    label: "Merge…",
    action: () =>
      ui.open(
        current === name && !remote
          ? { kind: "merge", repo, into: name, from: null }
          : { kind: "merge", repo, into: current, from: name },
      ),
  };
  const items: MenuEntry[] = [
    { label: "Open in New Tab", action: () => openBranchInTab(repo, name) },
    ...(remote
      ? [{ label: "Fetch", separator: true, action: () => store.fetchRemoteBranch(repo, name) }, mergeItem]
      : [
          { label: "Pull (fast-forward)", separator: true, action: () => store.pullBranch(repo, name) },
          lateTrackItems(repo, name),
          { label: "Push…", action: () => ui.open({ kind: "push", repo, branch: name }) },
          mergeItem,
          { label: "Rename…", action: () => ui.open({ kind: "rename", repo, branch: name }) },
        ]),
  ];
  const newBranch = newBranchDialog(name);
  if (newBranch) items.push({ label: "New branch from here…", separator: true, action: () => ui.open(newBranch) });
  const deleteItem: MenuItem = remote
    ? { label: "Delete from remote…", separator: true, action: () => store.view.requestDeleteRemoteBranch(name) }
    : {
        label: "Delete…",
        separator: true,
        disabled: hasWorktree,
        title: hasWorktree ? "It's checked out in a worktree: switch that worktree to another branch first" : undefined,
        action: () => store.view.requestDeleteBranch(name),
      };
  const wtItem = worktreeItem(repo, name, remote, (branch) => ui.open({ kind: "newWorktree", repo, branch }));
  if (wtItem) items.push({ ...wtItem, separator: !newBranch });
  items.push(
    { label: "Copy branch name", separator: true, action: () => copyText(name, "Copied branch name") },
    gyttriumLinkItem(repo, { path: repo, branch: name }),
    lateWebItems(repo, branchWebItems(repo, b)),
    deleteItem,
  );
  return items;
}

/** "Open on GitHub", Compare and the branch's pull request, for the branch as it is on its remote. */
async function branchWebItems(repo: string, b: BranchRef): Promise<MenuItem[]> {
  const webs = await store.remoteWebs(repo);
  // A remote branch is on its remote; a local one where its upstream is.
  const web = webs.find((w) => (b.remote ? b.name.startsWith(w.remote + "/") : w.remote === b.upstreamRemote));
  const there = b.remote
    ? web && b.name.slice(web.remote.length + 1)
    : b.upstreamRef?.startsWith("refs/heads/")
      ? b.upstreamRef.slice("refs/heads/".length)
      : undefined;
  const items: MenuItem[] = [];
  const pr = prFor(b);
  const prWeb = pr && webs.find((w) => w.remote === pr.remote);
  if (!web && !b.remote && !b.upstreamRemote) {
    // Not pushed yet: say so, if the repo has a site to push to.
    const main = await store.mainWeb(repo);
    if (main)
      items.push({
        label: `Open on ${main.site}`,
        separator: true,
        disabled: true,
        title: "This branch isn't on a remote yet: push it first",
        action: () => {},
      });
  }
  if (web && there) {
    const def = store.view.branchRefs.find((r) => r.remote && r.isDefault && r.name.startsWith(web.remote + "/"));
    const base = def?.name.slice(web.remote.length + 1);
    items.push(...webItems(web.site, branchUrl(web, there)));
    const cmp = base && base !== there ? compareUrl(web, base, there) : null;
    if (cmp)
      items.push({
        label: `Compare on ${web.site}`,
        title: `${there} against ${base}, where a ${pullRequestName(web.kind)} can be opened`,
        action: () => store.openWeb(cmp),
      });
  }
  const prUrl = pr && prWeb && pullRequestUrl(prWeb, pr.n);
  if (pr && prWeb && prUrl) {
    items.push({
      label: `Open ${pullRequestName(prWeb.kind, pr.n)}`,
      separator: !items.length,
      title: prUrl,
      action: () => store.openWeb(prUrl),
    });
  }
  // Its comments, here: offered once the repo has them on, or when it's known to have a pull request.
  const reviews = await store.reviewRemote(repo);
  if ((reviews || pr) && !b.isDefault && (there || !b.remote)) {
    const head = there ?? b.name;
    items.push({
      // Not turned on for the repo: it opens Repository settings, to turn them on.
      label: reviews ? "Pull request comments" : "Pull request comments…",
      separator: !items.length,
      title: !reviews
        ? "Turn on pull request comments for this repository in its settings"
        : pr
          ? `The conversation on #${pr.n}`
          : `The conversation on ${head}'s pull request`,
      action: () => store.showPullRequestComments(repo, head, pr),
    });
  }
  return items;
}

/** A tag's menu, in the selected repo. */
export function tagMenuItems(name: string): MenuEntry[] {
  const repo = store.view.selectedRepo!;
  const web = store.mainWeb(repo).then((w) => (w ? webItems(w.site, tagUrl(w, name)) : []));
  return [
    { label: "Open in New Tab", action: () => store.openInNewTab({ repo, ref: name }) },
    { label: "Push tag", separator: true, action: () => store.view.pushTag(name) },
    { label: "Copy tag name", separator: true, action: () => copyText(name, "Copied tag name") },
    gyttriumLinkItem(repo, { path: repo, branch: name }),
    lateWebItems(repo, web),
    { label: "Delete tag…", separator: true, action: () => store.view.requestDeleteTag(name) },
  ];
}

/** A repo's menu; `inList` adds the list-only "Remove from list". */
export function repoMenuItems(ui: SidebarMenus, path: string, inList = true): MenuEntry[] {
  const web = store.mainWeb(path).then((w) => (w ? webItems(w.site, w.base) : []));
  // Push lives on worktrees and branches, not the repo.
  const items: MenuEntry[] = [
    { label: "Open in New Tab", action: () => store.openInNewTab({ repo: path }) },
    { label: "Fetch", separator: true, action: () => store.fetchRepo(path) },
    { label: "Settings…", action: () => ui.open({ kind: "settings", repo: path }) },
    { label: "Copy path", separator: true, action: () => copyText(path, "Copied path") },
    gyttriumLinkItem(path, { path }),
    ...openElsewhereItems(path, true),
    lateWebItems(path, web),
  ];
  if (inList) items.push({ label: "Remove from list", separator: true, action: () => store.removeRepo(path) });
  return items;
}

/** "Find pull request…" (or merge request, by the site). */
export function pullRequestItem(ui: SidebarMenus, repo: string, kind: WebKind): MenuItem {
  const name = pullRequestName(kind);
  return {
    label: `Find ${name}…`,
    title: `Find a ${name} by its number and fetch its branch (tip: type #123 in the branch filter and press Enter)`,
    action: () => ui.open({ kind: "pullRequest", repo }),
  };
}

/** A remote's group in the branches list (the Local group has none). */
export function remoteGroupMenuItems(ui: SidebarMenus, repo: string, remote: string): MenuEntry[] {
  const web = store.remoteWebs(repo).then((ws) => {
    const w = ws.find((x) => x.remote === remote);
    if (!w) return [];
    return [
      ...webItems(w.site, w.base),
      ...(fetchesPullRequests(w.kind) ? [{ ...pullRequestItem(ui, repo, w.kind), separator: true }] : []),
    ];
  });
  return [
    { label: `Fetch ${remote}`, action: () => store.fetchRemote(repo, remote) },
    { label: "Edit remote…", separator: true, action: () => ui.open({ kind: "settings", repo, remote }) },
    lateWebItems(repo, web),
  ];
}

/** A worktree's menu. */
export function worktreeMenuItems(ui: SidebarMenus, repoPath: string, wt: Worktree): MenuEntry[] {
  const items: MenuEntry[] = [];
  if (!wt.prunable && !wt.bare) {
    items.push({ label: "Open in New Tab", action: () => store.openInNewTab({ repo: repoPath, worktree: wt.path }) });
  }
  items.push({
    label: "New worktree…",
    separator: items.length > 0,
    action: () => ui.open({ kind: "newWorktree", repo: repoPath }),
  });
  if (wt.branch && !wt.prunable) {
    const branch = wt.branch;
    items.push({ label: "Pull", separator: true, action: () => store.pull(repoPath, wt.path, branch) });
    items.push(lateTrackItems(repoPath, branch));
    items.push({ label: "Push…", action: () => ui.open({ kind: "push", repo: repoPath, branch }) });
    items.push({ label: "Merge…", action: () => ui.open({ kind: "merge", repo: repoPath, into: branch, from: null }) });
    items.push({ label: "Rebase onto…", action: () => ui.open({ kind: "rebase", repo: repoPath, worktree: wt }) });
    if (store.knownReviewRemote(repoPath)) {
      const ref = store.view.branchRefs.find((r) => !r.remote && r.name === branch);
      // Its name on the site: its upstream's, if it tracks one.
      const up = ref?.upstreamRef?.startsWith("refs/heads/") ? ref.upstreamRef.slice("refs/heads/".length) : null;
      const head = up ?? branch;
      items.push({
        label: "Pull request comments",
        separator: true,
        action: () => store.showPullRequestComments(repoPath, head, ref ? prFor(ref) : null),
      });
    }
  }
  if (!wt.prunable && !wt.bare) {
    items.push({
      label: "Switch branch…",
      separator: true,
      action: () => ui.open({ kind: "switch", repo: repoPath, worktree: wt }),
    });
    if (wt.branch) {
      const branch = wt.branch;
      items.push({ label: "Rename branch…", action: () => ui.open({ kind: "rename", repo: repoPath, branch }) });
    }
  }
  items.push({ label: "Copy path", separator: true, action: () => copyText(wt.path, "Copied path") });
  if (!wt.prunable) {
    items.push(gyttriumLinkItem(repoPath, { path: wt.path, branch: wt.branch }));
    items.push(...openElsewhereItems(wt.path, true));
  }
  if (wt.locked) {
    items.push({
      label: "Unlock",
      separator: true,
      action: async () => {
        await api.unlockWorktree(repoPath, wt.path).catch((err) => ui.error(String(err)));
        await store.worktreesChanged(repoPath);
      },
    });
  }
  const isParked = !!store.parked[wt.path];
  items.push({
    label: isParked ? "Unpark" : "Park",
    separator: true,
    disabled: wt.isMain,
    title: wt.isMain
      ? "The main worktree is the repository itself, so it can't be parked"
      : "Move to the Parked group (nothing on disk changes)",
    action: () => store.setParked(wt.path, !isParked),
  });
  if (!wt.isMain) {
    items.push({
      label: wt.prunable ? "Clean up missing worktree…" : "Remove worktree…",
      separator: !wt.locked,
      action: () => ui.open({ kind: "removeWorktree", repo: repoPath, worktree: wt }),
    });
  }
  return items;
}
