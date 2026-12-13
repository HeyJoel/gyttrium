<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { store } from "#lib/store.svelte.ts";
  import type { Worktree } from "#lib/types.ts";
  import Icon from "./Icon.svelte";
  import Dropdown from "./Dropdown.svelte";
  import FilterBar from "./FilterBar.svelte";
  import OptionsMenu from "./OptionsMenu.svelte";
  import { baseName, tildify } from "#lib/paths.ts";
  import { keys, mac, reviewTip, windows } from "#lib/shortcuts.ts";
  import { compactDate } from "#lib/historyFormat.ts";
  import { tick, untrack } from "svelte";
  import type { BranchRef, RepoInfo, WebKind } from "#lib/types.ts";
  import ContextMenu, { type LateItems, type MenuEntry, type MenuItem } from "./ContextMenu.svelte";
  import { trackItems, worktreeItem } from "#lib/paneMenu.ts";
  import { copyText } from "#lib/clipboard.ts";
  import { upstreamName } from "#lib/helpers.ts";
  import { api } from "#lib/api.ts";
  import { matchesTerms, searchTerms } from "#lib/search.ts";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import ScanDialog from "./manage/ScanDialog.svelte";
  import CloneDialog from "./manage/CloneDialog.svelte";
  import NewRepoDialog from "./manage/NewRepoDialog.svelte";
  import NewWorktreeDialog from "./manage/NewWorktreeDialog.svelte";
  import RemoveWorktreeDialog from "./manage/RemoveWorktreeDialog.svelte";
  import PushDialog from "./manage/PushDialog.svelte";
  import RenameBranchDialog from "./manage/RenameBranchDialog.svelte";
  import SwitchBranchDialog from "./manage/SwitchBranchDialog.svelte";
  import RebaseDialog from "./manage/RebaseDialog.svelte";
  import MergeDialog from "./manage/MergeDialog.svelte";
  import NewBranchDialog from "./manage/NewBranchDialog.svelte";
  import RepoSettingsDialog from "./manage/RepoSettingsDialog.svelte";
  import PullRequestDialog, { foundText } from "./manage/PullRequestDialog.svelte";
  import CleanUpBranchesDialog from "./manage/CleanUpBranchesDialog.svelte";
  import CleanUpWorktreesDialog from "./manage/CleanUpWorktreesDialog.svelte";
  import {
    branchUrl,
    compareUrl,
    fetchesPullRequests,
    pullRequestName,
    pullRequestNumber,
    pullRequestUrl,
    tagUrl,
  } from "#lib/forge.ts";
  import { gyttriumLinkItem, lateWebItems, webItems } from "#lib/webMenu.ts";

  type Dialog =
    | { kind: "scan" }
    | { kind: "clone" }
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
  let dialog = $state<Dialog | null>(null);

  // --- Branches section ---
  let branchFilter = $state("");
  // Repos can have thousands of remote branches: groups other than Local
  // start collapsed, and each shows its newest PAGE branches with a "show
  // more" row. Filtering searches everything and opens matching groups.
  const PAGE = 50;
  const FILTER_CAP = 200;
  let groupOpen = $state<Record<string, boolean>>({ Local: true });
  let groupLimit = $state<Record<string, number>>({});
  let filtering = $derived(branchFilter.trim().length > 0);

  let branchGroups = $derived.by(() => {
    const terms = searchTerms(branchFilter);
    const pr = filterPr;
    // "#123" finds the branches of pull request 123; anything else matches names.
    const match = (b: BranchRef) => (pr !== null ? prFor(b)?.n === pr : matchesTerms(b.name.toLowerCase(), terms));
    const all = store.view.branchRefs;
    const remotes = [...new Set(all.filter((b) => b.remote).map((b) => b.name.split("/")[0]))];
    const groups = [
      { label: "Local", strip: "", refs: all.filter((b) => !b.remote) },
      ...remotes.map((r) => ({
        label: r,
        strip: r + "/",
        refs: all.filter((b) => b.remote && b.name.startsWith(r + "/")),
      })),
    ];
    let budget = FILTER_CAP;
    return groups.map((g) => {
      // Filtering searches hidden (merged/stale) branches too; otherwise
      // they're left out and counted.
      const visible = filtering ? g.refs : g.refs.filter((b) => !hiddenReason(b));
      const matches = filtering ? g.refs.filter(match) : visible;
      const open = filtering ? matches.length > 0 : !!groupOpen[g.label];
      const limit = filtering ? Math.max(0, budget) : (groupLimit[g.label] ?? PAGE);
      const items = open ? matches.slice(0, limit) : [];
      if (filtering) budget -= items.length;
      return {
        ...g,
        total: g.refs.length,
        matches: matches.length,
        open,
        items,
        hidden: open ? matches.length - items.length : 0,
        filteredOut: g.refs.length - visible.length,
      };
    });
  });
  // Tags: a closed group after the branches, newest first.
  let tagGroup = $derived.by(() => {
    const terms = searchTerms(branchFilter);
    const matches = filtering
      ? store.view.tags.filter((t) => matchesTerms(t.name.toLowerCase(), terms))
      : store.view.tags;
    const open = filtering ? matches.length > 0 : !!groupOpen.Tags;
    const limit = filtering ? FILTER_CAP : (groupLimit.Tags ?? PAGE);
    const items = open ? matches.slice(0, limit) : [];
    return {
      total: store.view.tags.length,
      matches: matches.length,
      open,
      items,
      hidden: open ? matches.length - items.length : 0,
    };
  });
  let totalMatches = $derived(branchGroups.reduce((n, g) => n + g.matches, 0) + tagGroup.matches);

  // --- pull requests ---
  /**
   * The pull request a branch is for: a fetched pr/<n> branch's upstream, or one whose head it is (known after a
   * fetch). A default branch, or one just made, only shares the commit: after a fast-forward merge the pull
   * request's head is main's tip, and so is every branch just made from main.
   */
  function prFor(b: BranchRef): { n: number; remote: string } | null {
    const n = b.upstreamRef ? pullRequestNumber(b.upstreamRef) : null;
    if (n !== null && b.upstreamRemote) return { n, remote: b.upstreamRemote };
    if (b.isDefault || b.freshSince !== null) return null;
    return store.pullRequests[store.view.selectedRepo ?? ""]?.[b.sha] ?? null;
  }
  /** "#123" or "!123" typed in the filter: a pull request to look for, or offer to fetch. */
  let filterPr = $derived(/^[#!]\d+$/.test(branchFilter.trim()) ? Number(branchFilter.trim().slice(1)) : null);
  /** The kind of site each remote is on (for naming pull requests: GitLab's are merge requests). */
  let webKinds = $state<Record<string, WebKind>>({});
  $effect(() => {
    const repo = store.view.selectedRepo;
    void store.webVersion; // look again after the remotes are edited
    webKinds = {};
    if (repo)
      store.remoteWebs(repo).then((ws) => {
        if (store.view.selectedRepo === repo) webKinds = Object.fromEntries(ws.map((w) => [w.remote, w.kind]));
      });
  });
  const prWebKind = (remote: string): WebKind => webKinds[remote] ?? "github";
  // Whether the repo shows pull request comments, for the worktree menu (which can't wait to ask).
  $effect(() => {
    const repo = store.view.selectedRepo;
    if (repo) store.reviewRemote(repo);
  });
  /** The repo's remotes on sites with pull requests, for the "look it up" offers. */
  let prWebs = $derived(Object.keys(webKinds).filter((r) => fetchesPullRequests(webKinds[r])));
  /** Enter on "#123" in the filter: look the pull request up and show its branch (which the filter then lists). */
  let lookingUp = $state(false);
  async function lookUpPr() {
    const repo = store.view.selectedRepo;
    const n = filterPr;
    if (!repo || n === null || !prWebs.length || lookingUp) return;
    lookingUp = true;
    const what = pullRequestName(prWebKind(prWebs[0]), n);
    store.showToast(`Looking up ${what}…`, 0);
    try {
      const found = await store.findPullRequest(repo, n);
      await store.view.selectBranch(repo, found.branch);
      store.showToast(foundText(found.branch, found.fromFork, what), 4000);
    } catch (e) {
      store.showToast(String(e), 8000);
    } finally {
      lookingUp = false;
    }
  }
  /** A branch's "worktree" tag: show that worktree, and its row in the Worktrees section. */
  async function goToWorktree(e: MouseEvent, path: string) {
    e.stopPropagation();
    const repo = store.view.selectedRepo;
    if (!repo) return;
    store.view.sidebarPanel = "worktrees";
    await store.view.selectWorktree(repo, path);
    await tick();
    document.querySelector(`.wt[data-copy="${CSS.escape(path)}"]`)?.scrollIntoView({ block: "nearest" });
  }

  async function openPr(e: MouseEvent, pr: { n: number; remote: string }) {
    e.stopPropagation();
    const repo = store.view.selectedRepo;
    const web = repo ? (await store.remoteWebs(repo)).find((w) => w.remote === pr.remote) : null;
    const url = web && pullRequestUrl(web, pr.n);
    if (url) store.openWeb(url);
  }

  // --- hiding merged / stale branches (Branches options) ---
  let hiddenCount = $derived(branchGroups.reduce((n, g) => n + g.filteredOut, 0));
  let showBranchOpts = $state(false);
  let staleBefore = $derived(Date.now() / 1000 - store.prefs.branchStaleMonths * 30.44 * 86400);
  /** Why a branch is hidden by default (null = shown). Never hides the
   *  default branch, branches with a worktree or the one being viewed. A
   *  branch made but not yet committed to counts as merged to git (main has
   *  its commit), so it's judged by when it was made instead. */
  function hiddenReason(b: BranchRef): "merged" | "stale" | null {
    if (b.isDefault || worktreeFor(b) || store.view.viewRef === b.name) return null;
    if (store.prefs.branchHideMerged && b.merged && b.freshSince === null) return "merged";
    if (store.prefs.branchHideStale && Math.max(b.time, b.freshSince ?? 0) < staleBefore) return "stale";
    return null;
  }
  function showHidden() {
    store.setPref("branchHideMerged", false);
    store.setPref("branchHideStale", false);
  }
  function worktreeFor(b: { name: string; remote: boolean }) {
    if (b.remote) return null;
    return (store.worktrees[store.view.selectedRepo ?? ""] ?? []).find((w) => w.branch === b.name) ?? null;
  }
  // Load when the section opens or the repo changes (not on every
  // worktree-list update); git changes refresh it via the store.
  $effect(() => {
    if (panel === "branches" && store.view.selectedRepo) untrack(() => store.view.loadBranches());
  });

  /** New branch, made in (and optionally switching) the selected worktree. */
  function newBranch(start: string | null = null) {
    const worktree = store.view.currentWorktree;
    if (store.view.selectedRepo && worktree)
      dialog = { kind: "newBranch", repo: store.view.selectedRepo, worktree, start };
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

  function branchMenu(e: MouseEvent, b: BranchRef, hasWorktree: boolean) {
    e.preventDefault();
    const { name, remote } = b;
    const repo = store.view.selectedRepo!;
    // Merge this branch into the one checked out in the selected worktree; on that
    // branch itself, merge something into it. Either can be changed in the dialog.
    const current = store.view.viewRef ? null : (store.view.currentWorktree?.branch ?? null);
    const mergeItem: MenuItem = {
      label: "Merge…",
      action: () =>
        (dialog =
          current === name && !remote
            ? { kind: "merge", repo, into: name, from: null }
            : { kind: "merge", repo, into: current, from: name }),
    };
    const items: MenuEntry[] = [
      { label: "Open in New Tab", action: () => openBranchInTab(repo, name) },
      ...(remote
        ? [{ label: "Fetch", separator: true, action: () => store.fetchRemoteBranch(repo, name) }, mergeItem]
        : [
            { label: "Pull (fast-forward)", separator: true, action: () => store.pullBranch(repo, name) },
            lateTrackItems(repo, name),
            { label: "Push…", action: () => (dialog = { kind: "push", repo, branch: name }) },
            mergeItem,
            { label: "Rename…", action: () => (dialog = { kind: "rename", repo, branch: name }) },
          ]),
      { label: "Copy branch name", separator: true, action: () => copyText(name, "Copied branch name") },
      gyttriumLinkItem(repo, { path: repo, branch: name }),
    ];
    if (store.view.currentWorktree) {
      items.push({ label: "New branch from here…", separator: true, action: () => newBranch(name) });
    }
    const deleteItem: MenuItem = remote
      ? { label: "Delete from remote…", separator: true, action: () => store.view.requestDeleteRemoteBranch(name) }
      : {
          label: "Delete…",
          separator: true,
          disabled: hasWorktree,
          title: hasWorktree
            ? "It's checked out in a worktree: switch that worktree to another branch first"
            : undefined,
          action: () => store.view.requestDeleteBranch(name),
        };
    const wtItem = worktreeItem(repo, name, remote, (branch) => (dialog = { kind: "newWorktree", repo, branch }));
    if (wtItem) items.push({ ...wtItem, separator: !store.view.currentWorktree });
    items.push(lateWebItems(repo, branchWebItems(repo, b)));
    items.push(deleteItem);
    menu = { x: e.clientX, y: e.clientY, items };
  }
  /** "Open on GitHub", Compare and the branch's pull request, for the branch as it is on its remote. */
  async function branchWebItems(repo: string, b: BranchRef): Promise<MenuItem[]> {
    const webs = await store.remoteWebs(repo);
    // A remote branch is on its remote; a local one where its upstream is.
    let web = webs.find((w) => (b.remote ? b.name.startsWith(w.remote + "/") : w.remote === b.upstreamRemote));
    let there = b.remote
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
      const def = store.view.branchRefs.find((r) => r.remote && r.isDefault && r.name.startsWith(web!.remote + "/"));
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
  /** A branch checked out in a worktree opens that worktree; others are explored. */
  function openBranchInTab(repo: string, name: string) {
    const wt = store.worktrees[repo]?.find((w) => w.branch === name);
    store.openInNewTab(wt ? { repo, worktree: wt.path } : { repo, ref: name });
  }

  function tagMenu(e: MouseEvent, name: string) {
    e.preventDefault();
    const repo = store.view.selectedRepo!;
    const web = store.mainWeb(repo).then((w) => (w ? webItems(w.site, tagUrl(w, name)) : []));
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: "Open in New Tab", action: () => store.openInNewTab({ repo, ref: name }) },
        { label: "Push tag", separator: true, action: () => store.view.pushTag(name) },
        { label: "Copy tag name", separator: true, action: () => copyText(name, "Copied tag name") },
        gyttriumLinkItem(repo, { path: repo, branch: name }),
        lateWebItems(repo, web),
        { label: "Delete tag…", separator: true, action: () => store.view.requestDeleteTag(name) },
      ],
    };
  }
  let menu = $state<{ x: number; y: number; items: MenuEntry[] } | null>(null);
  const revealLabel = mac ? "Reveal in Finder" : windows ? "Show in Explorer" : "Show in file manager";

  const addItems = (): MenuItem[] => [
    { label: "Clone repository…", action: () => (dialog = { kind: "clone" }) },
    { label: "New repository…", action: () => (dialog = { kind: "newRepo" }) },
    { label: "Add existing repository…", action: addRepo },
    { label: "Add all repositories in a folder…", action: () => (dialog = { kind: "scan" }) },
  ];
  function addMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { x: r.left, y: r.bottom + 4, items: addItems() };
  }

  /** Repo actions; `inList` adds the list-only "Remove from list". */
  function repoMenu(e: MouseEvent, path: string, inList = true) {
    e.preventDefault();
    const web = store.mainWeb(path).then((w) => (w ? webItems(w.site, w.base, { separator: false }) : []));
    const items: MenuEntry[] = repoItems(path, inList);
    // With the other "open elsewhere" items, before Remove from list.
    items.splice(inList ? items.length - 1 : items.length, 0, lateWebItems(path, web, { separator: false }));
    menu = { x: e.clientX, y: e.clientY, items };
  }
  function repoItems(path: string, inList: boolean): MenuItem[] {
    // Push lives on worktrees and branches, not the repo.
    const items: MenuItem[] = [
      { label: "Open in New Tab", action: () => store.openInNewTab({ repo: path }) },
      { label: "Fetch", separator: true, action: () => store.fetchRepo(path) },
      { label: "Settings…", action: () => (dialog = { kind: "settings", repo: path }) },
    ];
    items.push(
      { label: "Copy path", separator: true, action: () => copyText(path, "Copied path") },
      gyttriumLinkItem(path, { path }),
      { label: revealLabel, action: () => revealItemInDir(path).catch(() => {}) },
    );
    if (inList) items.push({ label: "Remove from list", separator: true, action: () => store.removeRepo(path) });
    return items;
  }

  // --- section headers ---
  // Worktrees and Branches share the space below the repository: clicking either header while its
  // section is open opens the other, as the Repositories header goes back to the worktrees.
  function showBranches() {
    store.view.sidebarPanel = "branches";
    store.view.loadBranches();
  }

  /** Right-clicking empty space in a section (not a row, which has its own menu) gives its header's menu. */
  function bodyMenu(e: MouseEvent, headMenu: (e: MouseEvent) => void) {
    if (e.defaultPrevented) return;
    const t = e.target as HTMLElement;
    if (t.closest("input, textarea")) return; // keep the text field's own menu
    headMenu(e);
  }
  function reposHeadMenu(e: MouseEvent) {
    // The same menu open or closed: the shown repo has its own menu on the line below.
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY, items: addItems() };
  }
  // The Worktrees and Branches headers only have a menu while their section is open.
  function worktreesHeadMenu(e: MouseEvent) {
    e.preventDefault();
    const repoPath = store.view.selectedRepo;
    if (!repoPath || panel !== "worktrees") return;
    const items: MenuItem[] = [
      { label: "New worktree…", action: () => (dialog = { kind: "newWorktree", repo: repoPath }) },
      { label: "Fetch", separator: true, action: () => store.fetchRepo(repoPath) },
      { label: "Reload worktrees", action: () => store.refreshWorktrees(repoPath) },
    ];
    if (wts.length > 1)
      items.push({
        label: "Clean up worktrees…",
        separator: true,
        title: "Remove worktrees that are missing, in the temp folder, or detached",
        action: () => (dialog = { kind: "cleanUpWorktrees", repo: repoPath }),
      });
    if (wts.length > 1)
      items.push({
        label: parkedOpen ? "Hide parked worktrees" : "Show parked worktrees",
        separator: true,
        action: () => (parkedOpen = !parkedOpen),
      });
    menu = { x: e.clientX, y: e.clientY, items };
  }
  /** A remote's group in the branches list (the Local group has none). */
  function remoteGroupMenu(e: MouseEvent, remote: string) {
    e.preventDefault();
    const repo = store.view.selectedRepo;
    if (!repo) return;
    const web = store.remoteWebs(repo).then((ws) => {
      const w = ws.find((x) => x.remote === remote);
      if (!w) return [];
      return [
        ...webItems(w.site, w.base),
        ...(fetchesPullRequests(w.kind) ? [{ ...pullRequestItem(repo, w.kind), separator: true }] : []),
      ];
    });
    const items: MenuEntry[] = [
      { label: `Fetch ${remote}`, action: () => store.fetchRemote(repo, remote) },
      { label: "Edit remote…", separator: true, action: () => (dialog = { kind: "settings", repo, remote }) },
      lateWebItems(repo, web),
    ];
    menu = { x: e.clientX, y: e.clientY, items };
  }
  function pullRequestItem(repo: string, kind: WebKind): MenuItem {
    const name = pullRequestName(kind);
    return {
      label: `Find ${name}…`,
      title: `Find a ${name} by its number and fetch its branch (tip: type #123 in the branch filter and press Enter)`,
      action: () => (dialog = { kind: "pullRequest", repo }),
    };
  }

  function branchesHeadMenu(e: MouseEvent) {
    e.preventDefault();
    const repoPath = store.view.selectedRepo;
    if (!repoPath || panel !== "branches") return;
    const groups = [...branchGroups.map((g) => g.label), "Tags"];
    const items: MenuItem[] = [];
    if (store.view.currentWorktree) items.push({ label: "New branch…", action: () => newBranch() });
    if (prWebs.length) items.push(pullRequestItem(repoPath, prWebKind(prWebs[0])));
    items.push(
      {
        label: "Clean up branches…",
        separator: items.length > 0,
        title: "Delete branches that are gone (their remote branch was deleted) or merged",
        action: () => (dialog = { kind: "cleanUp", repo: repoPath }),
      },
      {
        label: "Expand all groups",
        separator: true,
        action: () => {
          store.view.sidebarPanel = "branches";
          for (const g of groups) groupOpen[g] = true;
        },
      },
      {
        label: "Collapse all groups",
        action: () => {
          store.view.sidebarPanel = "branches";
          for (const g of groups) groupOpen[g] = false;
        },
      },
    );
    menu = { x: e.clientX, y: e.clientY, items };
  }

  function worktreeMenu(e: MouseEvent, repoPath: string, wt: Worktree) {
    e.preventDefault();
    const items: MenuEntry[] = [];
    if (!wt.prunable && !wt.bare) {
      items.push({ label: "Open in New Tab", action: () => store.openInNewTab({ repo: repoPath, worktree: wt.path }) });
    }
    items.push({
      label: "New worktree…",
      separator: items.length > 0,
      action: () => (dialog = { kind: "newWorktree", repo: repoPath }),
    });
    if (wt.branch && !wt.prunable) {
      items.push({
        label: "Pull",
        separator: true,
        action: () => store.pull(repoPath, wt.path, wt.branch!),
      });
      items.push(lateTrackItems(repoPath, wt.branch));
      items.push({ label: "Push…", action: () => (dialog = { kind: "push", repo: repoPath, branch: wt.branch! }) });
      items.push({
        label: "Merge…",
        action: () => (dialog = { kind: "merge", repo: repoPath, into: wt.branch, from: null }),
      });
      items.push({ label: "Rebase onto…", action: () => (dialog = { kind: "rebase", repo: repoPath, worktree: wt }) });
      if (store.reviewRemotes[repoPath]) {
        const ref = store.view.branchRefs.find((r) => !r.remote && r.name === wt.branch);
        // Its name on the site: its upstream's, if it tracks one.
        const up = ref?.upstreamRef?.startsWith("refs/heads/") ? ref.upstreamRef.slice("refs/heads/".length) : null;
        const head = up ?? wt.branch;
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
        action: () => (dialog = { kind: "switch", repo: repoPath, worktree: wt }),
      });
      if (wt.branch)
        items.push({
          label: "Rename branch…",
          action: () => (dialog = { kind: "rename", repo: repoPath, branch: wt.branch! }),
        });
    }
    items.push({ label: "Copy path", separator: true, action: () => copyText(wt.path, "Copied path") });
    if (!wt.prunable) {
      items.push(gyttriumLinkItem(repoPath, { path: wt.path, branch: wt.branch }));
      items.push({ label: `Open in ${store.editorName}`, action: () => store.openEditor(wt.path) });
      items.push({ label: `Open in ${store.terminalName}`, action: () => store.openTerminal(wt.path) });
      items.push({ label: revealLabel, action: () => revealItemInDir(wt.path).catch(() => {}) });
    }
    if (wt.locked) {
      items.push({
        label: "Unlock",
        separator: true,
        action: async () => {
          await api.unlockWorktree(repoPath, wt.path).catch((err) => (error = String(err)));
          await store.worktreesChanged(repoPath);
        },
      });
    }
    {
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
    }
    if (!wt.isMain) {
      items.push({
        label: wt.prunable ? "Clean up missing worktree…" : "Remove worktree…",
        separator: !wt.locked,
        action: () => (dialog = { kind: "removeWorktree", repo: repoPath, worktree: wt }),
      });
    }
    menu = { x: e.clientX, y: e.clientY, items };
  }

  let error = $state<string | null>(null);

  // Repos (added by hand, then each watched folder's) and the watched folders
  // are listed alphabetically, so a new repo lands where the next scan puts it.
  const byName = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: "base", numeric: true });
  let manualRepos = $derived(store.repos.filter((r) => !r.root).sort((a, b) => byName(a.name, b.name)));
  let watchedGroups = $derived(
    [...store.roots]
      .sort((a, b) => byName(tildify(a.path), tildify(b.path)))
      .map((root) => ({
        root,
        repos: store.repos.filter((r) => r.root === root.path).sort((a, b) => byName(a.name, b.name)),
      })),
  );

  let panel = $derived(store.view.selectedRepo ? store.view.sidebarPanel : "repos");
  let repo = $derived(store.repos.find((r) => r.path === store.view.selectedRepo) ?? null);
  let showRepo = $derived(panel !== "repos" && !!repo);
  let wts = $derived(store.view.selectedRepo ? (store.worktrees[store.view.selectedRepo] ?? []) : []);
  // With no linked worktrees, the main-worktree mark and the Parked group mean nothing, so they're
  // left out and the list reads as just the repository.

  // --- Worktrees: filter, parking (incl. drag and drop), activity ---
  let wtFilter = $state("");
  let parkedOpen = $state(false);
  let dragFrom = $state<"active" | "parked" | null>(null);
  let dropOver = $state<"main" | "parked" | null>(null);
  const matchesWt = (w: Worktree) =>
    matchesTerms(`${w.branch ?? ""} ${baseName(w.path)} ${w.path}`.toLowerCase(), searchTerms(wtFilter));
  // Filtering searches hidden worktrees too; otherwise they're left out and counted.
  let shownWts = $derived(wtFilter ? wts.filter(matchesWt) : wts.filter((w) => !wtHiddenReason(w)));
  let activeWts = $derived(shownWts.filter((w) => !store.parked[w.path]));
  let parkedWts = $derived(shownWts.filter((w) => store.parked[w.path]));

  // --- hiding temporary / detached / missing worktrees (Worktrees options) ---
  let showWtOpts = $state(false);
  /** Why a worktree is hidden (null = shown). Never hides the main worktree,
   *  the one on screen, or one with uncommitted changes. */
  function wtHiddenReason(w: Worktree): "missing" | "temporary" | "detached" | null {
    if (w.isMain || store.view.selectedWorktree === w.path || (store.dirty[w.path] ?? 0) > 0) return null;
    if (store.prefs.wtHideMissing && w.prunable) return "missing";
    if (store.prefs.wtHideTemporary && w.temporary) return "temporary";
    if (store.prefs.wtHideDetached && w.detached) return "detached";
    return null;
  }
  let wtHidden = $derived.by(() => {
    if (wtFilter) return null;
    const reasons = wts.map(wtHiddenReason).filter((r) => r !== null);
    if (!reasons.length) return null;
    const kinds = [...new Set(reasons)];
    const n = reasons.length;
    return `${n} ${kinds.join(" or ")} worktree${n === 1 ? "" : "s"} hidden`;
  });
  function showHiddenWts() {
    store.setPref("wtHideTemporary", false);
    store.setPref("wtHideDetached", false);
    store.setPref("wtHideMissing", false);
  }
  function dropWorktree(e: DragEvent, park: boolean) {
    e.preventDefault();
    const path = e.dataTransfer?.getData("text/x-gyttrium-worktree");
    dragFrom = null;
    dropOver = null;
    if (path) store.setParked(path, park);
  }
  // Re-evaluate "active"/"recent" as time passes.
  let now = $state(Date.now() / 1000);
  $effect(() => {
    const t = setInterval(() => (now = Date.now() / 1000), 60_000);
    return () => clearInterval(t);
  });
  function activityTitle(path: string, level: "active" | "recent" | null) {
    const t = store.activity[path];
    if (!t) return "No activity information yet";
    const ago = compactDate(t, now);
    const when = ago === "now" ? "just now" : /\d+[mhd]$/.test(ago) ? `${ago} ago` : `on ${ago}`;
    const state = level === "active" ? "Active" : level === "recent" ? "Recently active" : "Quiet";
    return `${state} · last change ${when}`;
  }

  async function addRepo() {
    error = null;
    const picked = await open({ directory: true, multiple: false, title: "Add existing repository" });
    if (typeof picked !== "string") return;
    try {
      await store.addRepo(picked);
      store.view.sidebarPanel = "worktrees";
    } catch (e) {
      error = String(e);
    }
  }

  /**
   * Each worktree's folder, with as many parent folders as it takes to tell it
   * apart from the others: worktrees are often checked out into folders that
   * share the repo's name (`~/wt/feature/app`, `~/wt/fix/app`).
   */
  let folderLabels = $derived.by(() => {
    const parts = wts.map((w) => w.path.split(/[\\/]/).filter(Boolean));
    const depth = wts.map(() => 1);
    const text = (i: number) => parts[i].slice(-depth[i]).join(wts[i].path.includes("\\") ? "\\" : "/");
    for (let grew = true; grew;) {
      grew = false;
      const groups = new Map<string, number[]>();
      wts.forEach((_, i) => groups.set(text(i), [...(groups.get(text(i)) ?? []), i]));
      for (const same of groups.values()) {
        if (same.length < 2) continue;
        for (const i of same) {
          if (depth[i] < parts[i].length) {
            depth[i]++;
            grew = true;
          }
        }
      }
    }
    return new Map(wts.map((w, i) => [w.path, text(i)]));
  });

  /** The worktree row's tooltip: where it is and what state it's in. */
  function worktreeTitle(wt: Worktree, dirty: number, level: "active" | "recent" | null) {
    const lines = [label(wt), tildify(wt.path)];
    if (wt.head && !wt.detached && !wt.bare) lines.push(`At ${wt.head.slice(0, 7)}`);
    lines.push(dirty ? `${dirty} uncommitted change${dirty === 1 ? "" : "s"}` : "No uncommitted changes");
    if (store.activity[wt.path]) lines.push(activityTitle(wt.path, level));
    if (wt.isMain && wts.length > 1) lines.push("Main worktree (where .git lives)");
    if (store.parked[wt.path]) lines.push("Parked");
    if (wt.locked) lines.push(wt.lockReason ? `Locked: ${wt.lockReason}` : "Locked");
    if (wt.prunable) lines.push("Missing: its folder no longer exists");
    return lines.join("\n");
  }

  function label(wt: Worktree) {
    if (wt.bare) return "(bare)";
    if (wt.branch) return wt.branch;
    return `detached @ ${wt.head?.slice(0, 7) ?? "?"}`;
  }

  function repoDirty(path: string) {
    return (store.worktrees[path] ?? []).reduce((n, w) => n + (store.dirty[w.path] ?? 0), 0);
  }
</script>

{#snippet repoRow(r: RepoInfo, tree: "mid" | "last" | null = null)}
  {@const dirty = repoDirty(r.path)}
  {@const count = (store.worktrees[r.path] ?? []).length}
  <div
    class="repo-row"
    data-copy={r.path}
    class:selected={store.view.selectedRepo === r.path}
    class:missing={!r.ok}
    role="button"
    tabindex="0"
    title={tildify(r.path)}
    onclick={() => store.view.selectRepo(r.path)}
    oncontextmenu={(e) => repoMenu(e, r.path)}
    onkeydown={(e) => e.key === "Enter" && store.view.selectRepo(r.path)}
  >
    {#if tree}
      <!-- Tree connector (├─ / └─) showing the repo is inside a watched folder. -->
      <span class="tree {tree}" aria-hidden="true"></span>
    {/if}
    <span class="repo-text">
      <span class="name">{r.name}</span>
      <span class="path">{tildify(r.path)}</span>
    </span>
    {#if dirty > 0}<span class="dirty" title="{dirty} uncommitted change(s) across worktrees">{dirty}</span>{/if}
    <span class="count" title="{count} worktree(s)">{count || ""}</span>
    <button
      class="remove"
      title="Remove from list"
      onclick={(e) => {
        e.stopPropagation();
        store.removeRepo(r.path);
      }}
    >
      <Icon name="close" size={12} />
    </button>
  </div>
{/snippet}

{#snippet worktreeRow(wt: Worktree)}
  {@const selected = store.view.selectedWorktree === wt.path && !store.view.viewRef}
  {@const dirty = store.dirty[wt.path] ?? 0}
  {@const level = store.activityLevel(wt.path, now)}
  <div
    class="wt"
    data-copy={wt.path}
    class:selected
    class:prunable={wt.prunable}
    class:dim={!!wtHiddenReason(wt)}
    class:parked={!!store.parked[wt.path]}
    role="button"
    tabindex="0"
    title={worktreeTitle(wt, dirty, level)}
    draggable={!wt.isMain}
    ondragstart={(e) => {
      dragFrom = store.parked[wt.path] ? "parked" : "active";
      e.dataTransfer?.setData("text/x-gyttrium-worktree", wt.path);
      if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
    }}
    ondragend={() => {
      dragFrom = null;
      dropOver = null;
    }}
    onclick={() => !wt.bare && store.view.selectWorktree(store.view.selectedRepo!, wt.path)}
    onkeydown={(e) => e.key === "Enter" && store.view.selectWorktree(store.view.selectedRepo!, wt.path)}
    oncontextmenu={(e) => worktreeMenu(e, store.view.selectedRepo!, wt)}
  >
    <!-- The activity dot doubles as the row's bullet: filled when active,
         dimmer when recent, a hollow ring when quiet. -->
    <span class="activity-hit" title={activityTitle(wt.path, level)}>
      <span class="activity {level ?? 'quiet'}"></span>
    </span>
    <span class="wt-text">
      <span class="branch" class:detached={wt.detached}>{label(wt)}</span>
      <span class="folder">
        {folderLabels.get(wt.path) ?? baseName(wt.path)}{#if wt.isMain && wts.length > 1}<span
            class="main-mark"
            role="img"
            aria-label="Main worktree"
            title="The main worktree: the repository's original checkout, where .git lives. It can't be removed or parked."
          >
            <Icon name="home" size={11} />
          </span>{/if}
        {#if wt.locked}<span class="tag" title={wt.lockReason ?? "Locked"}>locked</span>{/if}
        {#if wt.prunable}<span class="tag">missing</span>{/if}
        {#if wt.temporary}<span class="tag" title="In the system's temp folder">temp</span>{/if}
      </span>
    </span>
    {#if dirty > 0}<span class="dirty" title="{dirty} uncommitted change(s)">{dirty}</span>{/if}
  </div>
{/snippet}

<aside class="sidebar">
  <!-- ── Repository section ───────────────────────────────────────────── -->
  <!-- With a repository chosen and the list closed, the repo's row stays
       under the header, still selected, with its most-used action, Fetch. -->
  <div class="section-head toolbar" class:open={panel === "repos"}>
    <button
      class="head-main"
      title={panel === "repos" ? "Repositories" : "Choose a different repository"}
      onclick={() => (store.view.sidebarPanel = panel === "repos" && store.view.selectedRepo ? "worktrees" : "repos")}
      oncontextmenu={reposHeadMenu}
    >
      <span class="chev" class:open={panel === "repos"}><Icon name="chevron" size={11} /></span>
      <span class="head-label">Repositories</span>
    </button>
    {#if panel === "repos"}
      <button title="Add, clone, create or scan for repositories" onclick={addMenu}><Icon name="plus" /></button>
    {/if}
    <button title={`Hide the sidebar (${keys.sidebar})\n${reviewTip}`} onclick={() => store.view.toggleSidebar()}>
      <Icon name="sidebar" />
    </button>
  </div>
  {#if showRepo && repo}
    <!-- The chosen repo, drawn as the selected row it was in the list, so it
         reads as a selection rather than a second header line. -->
    {@const fetching = !!store.busy[`fetch:${repo.path}`]}
    <div
      class="repo-row selected chosen"
      data-copy={repo.path}
      role="button"
      tabindex="0"
      title={`${tildify(repo.path)}\nClick to choose a different repository`}
      onclick={() => (store.view.sidebarPanel = "repos")}
      onkeydown={(e) => e.key === "Enter" && (store.view.sidebarPanel = "repos")}
      oncontextmenu={(e) => repoMenu(e, repo.path, false)}
    >
      <span class="repo-text">
        <span class="name">{repo.name}</span>
      </span>
      <button
        class="fetch"
        title={fetching ? `Fetching ${repo.name}… click to cancel` : `Fetch all remotes for ${repo.name}`}
        onclick={(e) => {
          e.stopPropagation();
          if (fetching) store.cancelNetwork(`fetch:${repo.path}`);
          else store.fetchRepo(repo.path);
        }}
      >
        <span class="icon" class:spin={fetching}><Icon name="download" size={15} /></span>
      </button>
    </div>
  {/if}

  {#if error}<div class="error">{error}</div>{/if}

  <!-- Both bodies stay mounted; the open one's flex-grow animates from 0 to 1
       so the space (and the header below it) visibly slides across. -->
  <div
    class="body"
    class:open={panel === "repos"}
    inert={panel !== "repos"}
    role="group"
    aria-label="Repositories"
    oncontextmenu={(e) => bodyMenu(e, reposHeadMenu)}
  >
    <div class="list">
      {#if store.repos.length === 0}
        <div class="empty">
          No repositories yet.<br />
          <button class="primary" onclick={addMenu}><Icon name="plus" /> Add repository</button>
        </div>
      {/if}
      {#each manualRepos as r (r.path)}{@render repoRow(r)}{/each}
      {#each watchedGroups as g (g.root.path)}
        <div
          class="group-head"
          title="{g.root.path} — repos up to {g.root.depth} level{g.root.depth === 1
            ? ''
            : 's'} down are listed automatically"
        >
          <Icon name="eye" size={13} />
          <span class="group-path">{tildify(g.root.path)}</span>
          <span class="group-meta">watching · {g.repos.length}</span>
          <button class="remove" title="Stop watching this folder" onclick={() => store.unwatchFolder(g.root.path)}>
            <Icon name="close" size={12} />
          </button>
        </div>
        {#each g.repos as r, i (r.path)}{@render repoRow(r, i === g.repos.length - 1 ? "last" : "mid")}{/each}
        {#if !g.repos.length}<div class="group-empty">No repositories here yet.</div>{/if}
      {/each}
    </div>
  </div>

  <!-- ── Worktree section ─────────────────────────────────────────────── -->
  {#if store.view.selectedRepo}
    <div class="section-head toolbar" class:open={panel === "worktrees"}>
      <button
        class="head-main"
        title={panel === "worktrees" ? "Show branches" : "Back to this repository's worktrees"}
        onclick={() => (panel === "worktrees" ? showBranches() : (store.view.sidebarPanel = "worktrees"))}
        oncontextmenu={worktreesHeadMenu}
      >
        <span class="chev" class:open={panel === "worktrees"}><Icon name="chevron" size={11} /></span>
        <span class="head-label">Worktrees</span>
      </button>
      {#if panel === "worktrees"}
        <button
          title="New worktree…"
          onclick={() => (dialog = { kind: "newWorktree", repo: store.view.selectedRepo! })}
        >
          <Icon name="plus" />
        </button>
      {/if}
    </div>

    <div
      class="body"
      class:open={panel === "worktrees"}
      inert={panel !== "worktrees"}
      role="group"
      aria-label="Worktrees"
      oncontextmenu={(e) => bodyMenu(e, worktreesHeadMenu)}
    >
      <FilterBar bind:value={wtFilter} placeholder="Filter worktrees">
        <OptionsMenu
          bind:open={showWtOpts}
          title={"Which worktrees to show\n\nNever hides the main worktree, the one you're viewing, or one with " +
            "uncommitted changes."}
          label="Worktree options"
        >
          <div class="group">
            <div class="label">Hide worktrees</div>
            <label class="check" title="Linked worktrees in the system's temp folder, such as ones a tool checked out">
              <input
                type="checkbox"
                checked={store.prefs.wtHideTemporary}
                onchange={(e) => store.setPref("wtHideTemporary", e.currentTarget.checked)}
              />
              In the temp folder
            </label>
            <label class="check">
              <input
                type="checkbox"
                checked={store.prefs.wtHideDetached}
                onchange={(e) => store.setPref("wtHideDetached", e.currentTarget.checked)}
              />
              Detached
            </label>
            <label class="check">
              <input
                type="checkbox"
                checked={store.prefs.wtHideMissing}
                onchange={(e) => store.setPref("wtHideMissing", e.currentTarget.checked)}
              />
              Missing
            </label>
            <div class="hint">Filtering still searches hidden worktrees.</div>
          </div>
        </OptionsMenu>
      </FilterBar>
      <div
        class="list"
        class:drop-target={dragFrom === "parked" && dropOver === "main"}
        role="list"
        ondragover={(e) => {
          if (dragFrom === "parked") {
            e.preventDefault();
            dropOver = "main";
          }
        }}
        ondragleave={() => dropOver === "main" && (dropOver = null)}
        ondrop={(e) => dropWorktree(e, false)}
      >
        {#if store.worktreeErrors[store.view.selectedRepo]}
          {@const repoPath = store.view.selectedRepo}
          <div class="error">
            {store.worktreeErrors[repoPath]}
            <button class="linkish" onclick={() => store.removeRepo(repoPath)}>Remove from list</button>
          </div>
        {/if}
        {#each activeWts as wt (wt.path)}{@render worktreeRow(wt)}{/each}
        {#if wtFilter && !activeWts.length && !parkedWts.length}
          <div class="group-empty">No worktrees match “{wtFilter}”.</div>
        {/if}
        {#if wtHidden}
          <div class="group-empty">
            {wtHidden} ·
            <button class="linkish" onclick={showHiddenWts}>show them</button> ·
            <button
              class="linkish"
              onclick={() => (dialog = { kind: "cleanUpWorktrees", repo: store.view.selectedRepo! })}
            >
              clean up
            </button>
          </div>
        {/if}

        {#if wts.length > 1 && (!wtFilter || parkedWts.length)}
          <!-- Shown even when empty so there's somewhere to drag worktrees to, but only once
               there's a linked worktree: the main one can't be parked. -->
          <button
            class="bgroup parked-head"
            class:drop-target={dragFrom === "active" && dropOver === "parked"}
            title="Worktrees you've put aside. Parking only files them here; nothing on disk changes. Drag worktrees here or right-click › Park."
            onclick={() => (parkedOpen = !parkedOpen)}
            ondragover={(e) => {
              if (dragFrom === "active") {
                e.preventDefault();
                e.stopPropagation();
                dropOver = "parked";
              }
            }}
            ondragleave={() => dropOver === "parked" && (dropOver = null)}
            ondrop={(e) => {
              e.stopPropagation();
              dropWorktree(e, true);
            }}
          >
            <span class="chev" class:open={parkedOpen || !!wtFilter}><Icon name="chevron" size={10} /></span>
            Parked
            <span class="bcount">{parkedWts.length}</span>
          </button>
          {#if parkedOpen || wtFilter}
            {#each parkedWts as wt (wt.path)}{@render worktreeRow(wt)}{/each}
          {/if}
        {/if}
      </div>
    </div>

    <!-- ── Branches section: explore any branch without a worktree ──────── -->
    <div class="section-head toolbar" class:open={panel === "branches"}>
      <button
        class="head-main"
        title={panel === "branches"
          ? "Back to this repository's worktrees"
          : "Look at any branch's history without creating a worktree"}
        onclick={() => (panel === "branches" ? (store.view.sidebarPanel = "worktrees") : showBranches())}
        oncontextmenu={branchesHeadMenu}
      >
        <span class="chev" class:open={panel === "branches"}><Icon name="chevron" size={11} /></span>
        <span class="head-label">Branches</span>
        {#if panel !== "branches" && store.view.viewRef}
          <span class="current" title={store.view.viewRef}>{store.view.viewRef}</span>
        {/if}
      </button>
      {#if panel === "branches" && store.view.currentWorktree}
        <button title="New branch…" onclick={() => newBranch()}><Icon name="plus" /></button>
      {/if}
    </div>
    <div
      class="body"
      class:open={panel === "branches"}
      inert={panel !== "branches"}
      role="group"
      aria-label="Branches"
      oncontextmenu={(e) => bodyMenu(e, branchesHeadMenu)}
    >
      <FilterBar
        bind:value={branchFilter}
        placeholder="Filter branches"
        onkeydown={(e) => e.key === "Enter" && filterPr !== null && lookUpPr()}
      >
        <OptionsMenu bind:open={showBranchOpts} title="Which branches to show" label="Branch options">
          <div class="group">
            <div class="label">Hide branches</div>
            <label class="check">
              <input
                type="checkbox"
                checked={store.prefs.branchHideMerged}
                onchange={(e) => store.setPref("branchHideMerged", e.currentTarget.checked)}
              />
              Merged into {store.view.branchRefs.find((b) => b.isDefault)?.name ?? "main"}
            </label>
            <label class="check">
              <input
                type="checkbox"
                checked={store.prefs.branchHideStale}
                onchange={(e) => store.setPref("branchHideStale", e.currentTarget.checked)}
              />
              With no commits for
            </label>
            <Dropdown
              label="Months without commits"
              disabled={!store.prefs.branchHideStale}
              options={[1, 3, 6, 12].map((m) => ({ value: m, label: `${m} month${m === 1 ? "" : "s"}` }))}
              value={store.prefs.branchStaleMonths}
              onchange={(m) => store.setPref("branchStaleMonths", m)}
            />
            <div class="hint">Filtering still searches hidden branches.</div>
          </div>
        </OptionsMenu>
      </FilterBar>
      <div class="list">
        {#each branchGroups as g (g.label)}
          {#if g.total && (!filtering || g.matches)}
            <button
              class="bgroup"
              disabled={filtering}
              onclick={() => (groupOpen[g.label] = !groupOpen[g.label])}
              oncontextmenu={g.strip ? (e) => remoteGroupMenu(e, g.label) : undefined}
            >
              <span class="chev" class:open={g.open}><Icon name="chevron" size={10} /></span>
              {g.label}
              <span class="bcount">
                {filtering ? `${g.matches} of ${g.total.toLocaleString()}` : g.total.toLocaleString()}
              </span>
            </button>
            {#each g.items as b (b.name)}
              {@const wtFor = worktreeFor(b)}
              {@const pr = prFor(b)}
              <div
                class="wt branch-row"
                data-copy={b.name}
                class:dim={!!hiddenReason(b)}
                class:selected={store.view.viewRef === b.name ||
                  (!store.view.viewRef && wtFor && store.view.selectedWorktree === wtFor.path)}
                role="button"
                tabindex="0"
                title="{b.name}\n{b.subject}\n{b.author} · {compactDate(b.time)}"
                onclick={() => store.view.selectBranch(store.view.selectedRepo!, b.name)}
                onkeydown={(e) => e.key === "Enter" && store.view.selectBranch(store.view.selectedRepo!, b.name)}
                oncontextmenu={(e) => branchMenu(e, b, !!wtFor)}
              >
                <span class="wt-text">
                  <span class="branch">{g.strip ? b.name.slice(g.strip.length) : b.name}</span>
                  <span class="folder">{compactDate(b.time)} · {b.author}</span>
                </span>
                {#if pr}
                  <button
                    class="tag pr"
                    title="Open {pullRequestName(prWebKind(pr.remote), pr.n)}"
                    onclick={(e) => openPr(e, pr)}
                    onkeydown={(e) => e.stopPropagation()}
                  >
                    {prWebKind(pr.remote) === "gitlab" ? "!" : "#"}{pr.n}
                  </button>
                {/if}
                {#if b.upstreamGone}
                  <span
                    class="tag gone"
                    title="Its upstream, {upstreamName(b)}, was deleted from the remote (usually because it was merged)"
                  >
                    gone
                  </span>
                {/if}
                {#if wtFor}
                  <button
                    class="tag link"
                    title="Checked out in {tildify(wtFor.path)}: go to that worktree"
                    onclick={(e) => goToWorktree(e, wtFor.path)}
                    onkeydown={(e) => e.stopPropagation()}
                  >
                    worktree
                  </button>
                {:else if hiddenReason(b)}<span class="tag">{hiddenReason(b)}</span>{/if}
              </div>
            {/each}
            {#if g.hidden > 0 && !filtering}
              <button class="more" onclick={() => (groupLimit[g.label] = (groupLimit[g.label] ?? PAGE) + 100)}>
                Show {Math.min(100, g.hidden)} more (of {g.hidden.toLocaleString()})
              </button>
            {/if}
          {/if}
        {/each}
        {#if tagGroup.total && (!filtering || tagGroup.matches)}
          <button class="bgroup" disabled={filtering} onclick={() => (groupOpen.Tags = !groupOpen.Tags)}>
            <span class="chev" class:open={tagGroup.open}><Icon name="chevron" size={10} /></span>
            Tags
            <span class="bcount">
              {filtering
                ? `${tagGroup.matches} of ${tagGroup.total.toLocaleString()}`
                : tagGroup.total.toLocaleString()}
            </span>
          </button>
          {#each tagGroup.items as t (t.name)}
            <div
              class="wt branch-row"
              data-copy={t.name}
              class:selected={store.view.viewRef === t.name}
              role="button"
              tabindex="0"
              title="{t.name}{t.annotated ? ' (annotated)' : ''}\n{t.subject}\n{compactDate(t.time)} · {t.sha.slice(
                0,
                8,
              )}"
              onclick={() => store.view.selectBranch(store.view.selectedRepo!, t.name)}
              onkeydown={(e) => e.key === "Enter" && store.view.selectBranch(store.view.selectedRepo!, t.name)}
              oncontextmenu={(e) => tagMenu(e, t.name)}
            >
              <span class="wt-text">
                <span class="branch">{t.name}</span>
                <span class="folder">{compactDate(t.time)} · {t.subject}</span>
              </span>
            </div>
          {/each}
          {#if tagGroup.hidden > 0 && !filtering}
            <button class="more" onclick={() => (groupLimit.Tags = (groupLimit.Tags ?? PAGE) + 100)}>
              Show {Math.min(100, tagGroup.hidden)} more (of {tagGroup.hidden.toLocaleString()})
            </button>
          {/if}
        {/if}
        {#if !filtering && hiddenCount > 0}
          <div class="group-empty">
            {hiddenCount.toLocaleString()} merged or stale branch{hiddenCount === 1 ? "" : "es"} hidden ·
            <button class="linkish" onclick={showHidden}>show them</button>
          </div>
        {/if}
        {#if filtering && totalMatches > FILTER_CAP}
          <div class="group-empty">
            Showing the first {FILTER_CAP} of {totalMatches.toLocaleString()} matches — type more to narrow it down.
          </div>
        {:else if filtering && filterPr !== null && prWebs.length}
          <!-- After a fetch, branches already known to be the pull request's are listed; Enter checks the remote now. -->
          <div class="group-empty">
            {#if lookingUp}
              Looking up {pullRequestName(prWebKind(prWebs[0]), filterPr)}…
            {:else}
              <button class="linkish" title="Ask the remote, and fetch its branch as it is now" onclick={lookUpPr}>
                {totalMatches ? "Fetch its latest commits" : "Look it up on the remote"}
              </button>
              (Enter)
            {/if}
          </div>
        {:else if filtering && !totalMatches && store.view.branchRefs.length}
          <div class="group-empty">No branches match “{branchFilter}”.</div>
        {/if}
      </div>
    </div>
  {/if}
</aside>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}
{#if dialog?.kind === "scan"}
  <ScanDialog onclose={() => (dialog = null)} />
{:else if dialog?.kind === "clone"}
  <CloneDialog onclose={() => (dialog = null)} />
{:else if dialog?.kind === "newRepo"}
  <NewRepoDialog onclose={() => (dialog = null)} />
{:else if dialog?.kind === "newWorktree"}
  <NewWorktreeDialog repo={dialog.repo} branch={dialog.branch ?? null} onclose={() => (dialog = null)} />
{:else if dialog?.kind === "rename"}
  <RenameBranchDialog repo={dialog.repo} branch={dialog.branch} onclose={() => (dialog = null)} />
{:else if dialog?.kind === "merge"}
  <MergeDialog repo={dialog.repo} into={dialog.into} from={dialog.from} onclose={() => (dialog = null)} />
{:else if dialog?.kind === "rebase"}
  <RebaseDialog repo={dialog.repo} worktree={dialog.worktree} onclose={() => (dialog = null)} />
{:else if dialog?.kind === "switch"}
  <SwitchBranchDialog repo={dialog.repo} worktree={dialog.worktree} onclose={() => (dialog = null)} />
{:else if dialog?.kind === "push"}
  <PushDialog repo={dialog.repo} branch={dialog.branch} onclose={() => (dialog = null)} />
{:else if dialog?.kind === "newBranch"}
  <NewBranchDialog repo={dialog.repo} worktree={dialog.worktree} start={dialog.start} onclose={() => (dialog = null)} />
{:else if dialog?.kind === "settings"}
  <RepoSettingsDialog repo={dialog.repo} editRemote={dialog.remote ?? null} onclose={() => (dialog = null)} />
{:else if dialog?.kind === "pullRequest"}
  {@const repo = dialog.repo}
  <PullRequestDialog
    {repo}
    initial={dialog.initial ?? ""}
    onclose={() => (dialog = null)}
    onworktree={(branch) => (dialog = { kind: "newWorktree", repo, branch })}
  />
{:else if dialog?.kind === "removeWorktree"}
  <RemoveWorktreeDialog repo={dialog.repo} worktree={dialog.worktree} onclose={() => (dialog = null)} />
{:else if dialog?.kind === "cleanUp"}
  <CleanUpBranchesDialog repo={dialog.repo} onclose={() => (dialog = null)} />
{:else if dialog?.kind === "cleanUpWorktrees"}
  <CleanUpWorktreesDialog repo={dialog.repo} onclose={() => (dialog = null)} />
{/if}

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    background: var(--bg-pane);
    min-width: 0;
    height: 100%;
  }
  .body {
    flex: 0 1 0;
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    transition: flex-grow 260ms cubic-bezier(0.4, 0, 0.2, 1);
  }
  .body.open {
    flex-grow: 1;
  }
  .list {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 4px 0 12px;
    min-height: 0;
  }

  /* Accordion headers (header bars, see .toolbar in app.css); the open
     section's list fills the space. */
  .section-head {
    gap: 2px;
    padding: 0 calc(var(--bar-pad) - 4px) 0 calc(var(--bar-pad) - 6px);
  }
  /* The chosen repo's row under the header (a .repo-row.selected): the name
     only, with the path in its tooltip. Its name lines up with the header's
     label (which starts after the header's padding, its button's border and
     padding, and the chevron and gap), and
     its Fetch button with the header's hide-sidebar button. Its own borders
     add to the headers' ones, making the 2px line found between accordion
     headers on either side. */
  .repo-row.chosen {
    flex: none;
    padding: 3px calc(var(--bar-pad) - 4px) 3px 26px;
    border-top: 1px solid var(--divider);
    border-bottom: 1px solid var(--divider);
  }
  /* No accent edge: that marks the main selection in the panels below.
     (Three classes, to outrank .repo-row.selected further down.) */
  .repo-row.selected.chosen {
    border-left-color: transparent;
  }
  .repo-row.chosen .fetch {
    min-width: 26px;
    height: 26px;
    justify-content: center;
    flex: none;
  }
  .repo-row.chosen .fetch:hover {
    background: color-mix(in srgb, var(--bg-sel) 85%, var(--fg) 15%);
  }
  .body + .section-head {
    border-top: 1px solid var(--divider);
  }
  .head-main {
    flex: 1;
    min-width: 0;
    justify-content: flex-start;
    gap: 6px;
  }
  .head-label {
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--fg-dim);
    flex: none;
  }
  .section-head.open .head-label {
    color: var(--fg);
  }
  .current {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .chev {
    display: inline-flex;
    transition: transform 0.12s;
    color: var(--fg-dim);
    flex: none;
  }
  .chev.open {
    transform: rotate(90deg);
  }

  .empty .primary {
    margin-top: 10px;
    border-color: var(--border-control);
    background: var(--bg);
  }

  /* Tree connectors: a vertical line down the group with a branch into each
     row; the last row's line stops at its branch (└). Lines run edge to
     edge so consecutive rows join up. */
  .tree {
    position: relative;
    align-self: stretch;
    width: 14px;
    flex: none;
    margin: -5px 0 -5px 3px;
  }
  .tree::before {
    content: "";
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    border-left: 1px solid var(--fg-faint);
  }
  .tree.last::before {
    bottom: 50%;
  }
  .tree::after {
    content: "";
    position: absolute;
    left: 0;
    top: 50%;
    width: 10px;
    border-top: 1px solid var(--fg-faint);
  }
  .group-head {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 8px;
    padding: 4px 8px 4px 12px;
    color: var(--fg-dim);
    font-size: 11.5px;
    border-top: 1px solid var(--border);
  }
  /* The remove button overlaps the padding, so it doesn't make the header
     taller. Its top meets the header's border, so those corners are square. */
  .group-head .remove {
    margin: -4px 0;
    border-top-left-radius: 0;
    border-top-right-radius: 0;
  }
  .group-head:hover .remove {
    visibility: visible;
  }
  .group-path {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .group-meta {
    flex: 1;
    color: var(--fg-faint);
    white-space: nowrap;
  }
  .group-empty {
    padding: 4px 12px 4px 32px;
    font-size: 11.5px;
    color: var(--fg-dim);
  }
  .repo-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px 5px 14px;
    border-left: 2px solid transparent;
  }
  .repo-row:hover {
    background: var(--bg-hover);
  }
  .repo-row.selected {
    background: var(--bg-sel);
    border-left-color: var(--accent);
  }
  .repo-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .path {
    font-size: 11px;
    color: var(--fg-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .missing .name {
    color: var(--fg-faint);
    text-decoration: line-through;
  }
  .count {
    color: var(--fg-faint);
    font-size: 11px;
    min-width: 10px;
    text-align: right;
  }
  /* A square hit box, like a tab's close button. Its hover tint is see-through
     so it shows on a hovered or selected row (plain --bg-hover would vanish). */
  .remove {
    visibility: hidden;
    flex: none;
    justify-content: center;
    width: 22px;
    height: 22px;
    padding: 0;
    color: var(--fg-dim);
  }
  .remove:hover {
    background: color-mix(in srgb, var(--fg) 14%, transparent);
    color: var(--fg);
  }
  .repo-row:hover .remove {
    visibility: visible;
  }

  .wt {
    display: flex;
    align-items: center;
    gap: 7px;
    /* The bullet sits with equal space either side: 2px selection border
       + 9px before it, 11px after it (see .activity-hit). */
    padding: 4px 16px 4px 9px;
    border-left: 2px solid transparent;
  }
  .wt:hover {
    background: var(--bg-hover);
  }
  .wt.selected {
    background: var(--bg-sel);
    border-left-color: var(--accent);
  }
  .wt.prunable {
    opacity: 0.55;
  }
  .wt-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .branch {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .branch.detached {
    font-style: italic;
    color: var(--fg-dim);
  }
  .folder {
    font-size: 11px;
    color: var(--fg-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    margin-left: 5px;
    padding: 0 4px;
    border-radius: 3px;
    background: var(--bg-hover);
    font-size: 10px;
  }
  /* Its upstream was deleted from the remote. */
  .tag.gone {
    color: var(--fg-dim);
  }
  /* A branch's pull request number, which opens it. */
  .tag.pr,
  .tag.link {
    height: auto;
    border: none;
    font: inherit;
    font-size: 10px;
    color: var(--accent);
    cursor: pointer;
  }
  .tag.pr:hover,
  .tag.link:hover {
    text-decoration: underline;
  }
  .tag.link {
    color: inherit;
    background: var(--bg-hover);
  }
  .tag.link:hover {
    color: var(--accent);
  }
  .main-mark {
    display: inline-flex;
    margin-left: 5px;
    vertical-align: -1px;
    color: var(--fg-dim);
  }
  .dirty {
    flex: none;
    min-width: 18px;
    padding: 0 5px;
    border-radius: 9px;
    background: color-mix(in srgb, var(--mod) 20%, transparent);
    color: var(--mod);
    font-size: 11px;
    font-weight: 600;
    text-align: center;
  }
  .bgroup {
    width: 100%;
    justify-content: flex-start;
    gap: 5px;
    border-radius: 0;
    padding: 8px 12px 3px 8px;
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--fg-dim);
  }
  .spin {
    display: inline-flex;
    animation: pulse 0.9s ease-in-out infinite alternate;
  }
  @keyframes pulse {
    from {
      opacity: 1;
    }
    to {
      opacity: 0.35;
    }
  }
  .branch-row.dim .branch,
  .wt.dim .branch {
    color: var(--fg-dim);
  }
  .linkish {
    padding: 0;
    color: var(--accent);
    font-size: inherit;
  }
  .linkish:hover {
    background: none;
    text-decoration: underline;
  }
  .bgroup:disabled {
    opacity: 1;
    cursor: default;
  }
  .bcount {
    margin-left: auto;
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
  }
  .more {
    width: 100%;
    justify-content: flex-start;
    border-radius: 0;
    padding: 4px 12px 6px 34px;
    font-size: 11.5px;
    color: var(--accent);
  }
  .activity-hit {
    width: 8px;
    height: 16px;
    flex: none;
    display: inline-flex;
    align-items: center;
    margin-right: 4px;
  }
  .activity {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    box-sizing: border-box;
  }
  .activity.active {
    background: var(--add);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--add) 25%, transparent);
  }
  .activity.recent {
    background: color-mix(in srgb, var(--add) 50%, var(--bg-pane));
  }
  .activity.quiet {
    border: 1.5px solid var(--fg-faint);
  }
  .wt.parked .branch {
    color: var(--fg-dim);
  }
  .wt[draggable="true"] {
    cursor: default;
  }
  .parked-head {
    margin-top: 6px;
    border-top: 1px solid var(--border);
  }
  .drop-target {
    background: color-mix(in srgb, var(--accent) 16%, transparent) !important;
    outline: 1px dashed var(--accent);
    outline-offset: -2px;
  }
  .drop-hint {
    justify-content: center;
    color: var(--fg-dim);
    text-transform: none;
    letter-spacing: 0;
    font-weight: 500;
    padding: 10px;
  }
</style>
