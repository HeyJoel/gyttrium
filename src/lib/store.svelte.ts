import { api } from "./api";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { setTheme } from "@tauri-apps/api/app";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { compileGlobs, DEFAULT_TEST_PATTERNS } from "./globs";
import { errMsg, loadJson, saveJson } from "./helpers";
import { DEFAULT_WORKTREE_PATTERN } from "./worktreePath";
import { windows } from "./shortcuts";
import { isWithin, samePath, tildify } from "./paths";
import { setMonacoDiffColors, type DiffColors } from "./monaco";
import {
  DEFAULT_LAYOUT,
  TAB_COLORS,
  View,
  usable,
  type Layout,
  type TabIcon,
  type TabIconDefault,
  type TabSnapshot,
  type TitleStyle,
} from "./view.svelte";
import type {
  DraftThread,
  AppPreset,
  FoundPullRequest,
  OpenRequest,
  OtherCopy,
  Place,
  PullInfo,
  RemoteWeb,
  Remotes,
  RepoInfo,
  WatchedRoot,
  Worktree,
} from "./types";
import { openUrl } from "@tauri-apps/plugin-opener";
import { code, msg, type Rich } from "./richText";
import { fetchesPullRequests, foundText, mainWebOf, pullRequestName } from "./forge";
import { BranchReview, ReviewSession } from "./review.svelte";
import { RepoMemo } from "./repoMemo.svelte";
import { placeKey } from "./goTo";

/** localStorage key for the folder new and cloned repos last went in. */
const REPO_PARENT = "gw.cloneParent";
/** How long a branch found without a pull request waits before it's looked up again. */
const BRANCH_RECHECK_MS = 60_000;
/** How many visited places Go to remembers. */
const RECENT_PLACES = 30;

export { shortSha, type HistoryRow } from "./view.svelte";

export const DEFAULT_PREFS = {
  uiScale: 1,
  /** Show a live preview beside the quick editor for Markdown files. */
  editPreview: true,
  diffFontSize: 13,
  /** Show test files in their own section of the changed-files list. */
  groupTests: false,
  testPatterns: DEFAULT_TEST_PATTERNS,
  /** Folder for new worktrees (see worktreePath.ts for the tokens). */
  worktreePattern: DEFAULT_WORKTREE_PATTERN,
  /** Terminal app preset id (see terminal_presets), or "custom". */
  terminal: "default",
  /** Custom terminal command; {path} is replaced with the folder. */
  terminalCustom: "",
  /** Code editor preset id (see editor_presets), or "custom". */
  editor: "vscode",
  /** Custom editor command; {path} is replaced with the folder or file. */
  editorCustom: "",
  /** Light or dark appearance, or follow the system setting. */
  theme: "system" as Theme,
  /** Look for a new release on GitHub when the app starts. */
  checkUpdates: true,
  /** Header bar colour: graphite (default) | amber | blue | purple | teal. */
  barColor: "graphite",
  /** Status colours: the usual red and green, or blue and orange (easier with red-green colour blindness). */
  diffColors: "redgreen" as DiffColors,
  /** Title strip colour: "theme" (follow the header bars) | green | teal | blue | purple | red | amber. */
  stripColor: "theme",
  /** Worktree activity dot: "active" within this many hours… */
  activeHours: 24,
  /** …and "recent" within this many days. */
  recentDays: 3,
  /** Branches section: hide branches merged into the default branch. */
  branchHideMerged: true,
  /** Branches section: hide branches with no commits for branchStaleMonths. */
  branchHideStale: true,
  branchStaleMonths: 3,
  /** Worktrees section: hide linked worktrees in the system's temp folder. */
  wtHideTemporary: true,
  /** Worktrees section: hide worktrees not on a branch. */
  wtHideDetached: false,
  /** Worktrees section: hide worktrees whose folder no longer exists. */
  wtHideMissing: false,
  /** Tabs: each holds its own view of a repo (see Store.views). Off: one view. */
  tabs: false,
  /** How tabs are labelled unless a tab says otherwise (see TitleStyle). */
  tabTitle: "branch" as TitleStyle,
  /** The icon new tabs get; "color" picks one no other tab has. */
  tabIcon: "detect" as TabIconDefault,
  /** Fetch the open repos every this many minutes; 0 is off (see Store.autoFetch). */
  autoFetchMinutes: 0,
  /** Which pull request comment threads diffs show (the review strip under the diff header). */
  reviewThreads: "all" as ReviewThreadsShown,
  /** Show the atom mascot at the right of the title strip (Mascot.svelte). */
  mascot: true,
  /** Ask before moving files to the trash (the confirm's "Don't ask again" turns it off). */
  confirmDelete: true,
  /** Ask before moving a file or folder dragged in the file browser. */
  confirmMove: true,
};
export type ReviewThreadsShown = "all" | "unresolved" | "none";
export type Prefs = typeof DEFAULT_PREFS;

/** Saved prefs, with older forms of a setting brought up to date. */
function loadPrefs(): Prefs {
  const p = loadJson("gw.prefs", DEFAULT_PREFS);
  // Comment threads in diffs were on or off.
  const threads = p.reviewThreads as unknown;
  if (typeof threads === "boolean") p.reviewThreads = threads ? "all" : "none";
  return p;
}

/** Interface size: 70–160%, in steps of 5%. */
export const clampUiScale = (v: number) => Math.round(Math.max(0.7, Math.min(1.6, v)) * 20) / 20;
/** Diff code size: 9–24px, in steps of 0.5px. */
export const clampDiffFontSize = (v: number) => Math.round(Math.max(9, Math.min(24, v)) * 2) / 2;

export type Theme = "system" | "light" | "dark";

/**
 * Set the app's native appearance. The webview's prefers-color-scheme follows
 * it, so app.css, Monaco and the title bar switch along without knowing why.
 */
export function applyTheme(theme: Theme) {
  setTheme(theme === "system" ? null : theme).catch(() => {});
}

/** The header themes (Settings › Appearance › Theme): ids and names; each one's colour is --theme-<id>. */
export const BAR_COLORS = [
  ["graphite", "Graphite"],
  ["amber", "Amber"],
  ["blue", "Blue"],
  ["purple", "Purple"],
  ["teal", "Teal"],
] as const;
/** The title strip colours besides "theme" (matching the header theme); each one's colour is --strip-<id>. */
export const STRIP_COLORS = [
  ["green", "Green"],
  ["teal", "Teal"],
  ["blue", "Blue"],
  ["purple", "Purple"],
  ["red", "Red"],
  ["amber", "Amber"],
] as const;

/** Header bar colour theme (see app.css). */
export function applyBarColor(color: string) {
  document.documentElement.dataset.bar = color;
}

/** Status colours (added, removed, changed; success and danger), in app.css (data-diff) and Monaco's themes. */
export function applyDiffColors(colors: DiffColors) {
  if (colors === "redgreen") delete document.documentElement.dataset.diff;
  else document.documentElement.dataset.diff = colors;
  setMonacoDiffColors(colors);
}

/** Title strip colour (see app.css); "theme" leaves it to the header theme. */
export function applyStripColor(color: string) {
  if (color === "theme") delete document.documentElement.dataset.stripColor;
  else document.documentElement.dataset.stripColor = color;
}

/**
 * Scale the whole webview (like browser zoom). `--ui-scale` lets the title
 * strip undo it, so it stays level with the window controls.
 */
export function applyZoom(scale: number) {
  document.documentElement.style.setProperty("--ui-scale", String(scale));
  getCurrentWebview()
    .setZoom(scale)
    .catch(() => {});
}

export interface HistoryOptions {
  author: "full" | "first" | "initials" | "off";
  /** Hide the author on your own commits (matched by git user.email). */
  hideOwnAuthor: boolean;
  date: "compact" | "absolute" | "off";
  sha: boolean;
  localBranches: boolean;
  remoteBranches: boolean;
  tags: boolean;
  /** Put branch/tag labels after the message so messages line up. */
  labelsAfter: boolean;
  compact: boolean;
  headers: boolean;
}

export const DEFAULT_HISTORY_OPTIONS: HistoryOptions = {
  author: "full",
  hideOwnAuthor: false,
  date: "compact",
  sha: false,
  localBranches: true,
  remoteBranches: true,
  tags: true,
  labelsAfter: true,
  compact: false,
  headers: false,
};

/** How a text diff is shown: side by side, inline, or as the whole file with its changes marked in the gutter. */
export type DiffLayout = "split" | "inline" | "file";

export interface DiffOptions {
  layout: DiffLayout;
  ignoreWhitespace: boolean;
  hideUnchanged: boolean;
  /** Wrap long lines: remembered separately for prose (Markdown, text) and code. */
  wrapProse: boolean;
  wrapCode: boolean;
}

const DEFAULT_DIFF_OPTIONS: DiffOptions = {
  layout: "split",
  ignoreWhitespace: false,
  hideUnchanged: true,
  wrapProse: true,
  wrapCode: false,
};

function loadDiffOptions(): DiffOptions {
  const saved = loadJson<Partial<DiffOptions> & { sideBySide?: boolean }>("gw.diff", {});
  // Before the whole-file view, the layout was a side-by-side flag.
  if (!saved.layout && typeof saved.sideBySide === "boolean") saved.layout = saved.sideBySide ? "split" : "inline";
  delete saved.sideBySide;
  return { ...DEFAULT_DIFF_OPTIONS, ...saved };
}

/** The start of a pull's error when the branch and its upstream have diverged (see `pull_worktree` in remote.rs). */
const DIVERGED = "This branch and its upstream have diverged";

/** The start of a pull's error when uncommitted changes are in the way (`LOCAL_CHANGES_IN_THE_WAY` in remote.rs). */
const LOCAL_CHANGES_IN_THE_WAY = "Your uncommitted changes would be overwritten";

/** Files written as paragraphs rather than lines, where wrapping helps. */
const PROSE = /\.(md|markdown|mdx|txt|text|rst|adoc|asciidoc|org)$/i;
export const isProse = (path: string) => PROSE.test(path);

/** A pending confirmation, shown by ConfirmDialog. */
export interface Confirm {
  title: string;
  /** Names in it (branches, refs, paths) show as code: build it with `msg` and `code` (lib/richText.ts). */
  message: Rich;
  items: string[];
  confirmLabel: string;
  /** Text of the dismiss button; "Cancel" by default. */
  cancelLabel?: string;
  /** Show the main button in the normal colour rather than as destructive. */
  safe?: boolean;
  /** An optional checkbox (e.g. "also delete from the remote"). */
  option?: { label: Rich; get: () => boolean; set: (v: boolean) => void };
  /** A second action, shown at the left (e.g. "Don't save"). */
  alt?: { label: string; run: () => Promise<void> };
  run: () => Promise<void>;
}

/**
 * How many tabs, counting the one on screen, keep everything loaded. Others
 * free their file lists and diffs until shown again (View.sleep).
 */
const WARM_TABS = 3;

/** Automatic fetching: failures in a row before a repo is paused, and how long one fetch may take. */
const AUTO_FETCH_MAX_FAILURES = 3;
const AUTO_FETCH_TIMEOUT = 3 * 60_000;
/** How often a paused repo is tried again. */
const AUTO_FETCH_PAUSED_RETRY = 12 * 3600_000;

/**
 * App-wide state: the repos and their worktrees, preferences, dialogs and
 * toasts, network operations and live updates. What the window shows (the
 * selection, history, files and diff) is the `view`.
 */
export class Store {
  constructor() {
    this.loadTabs();
  }

  // --- tabs -----------------------------------------------------------------
  /**
   * The open views, in tab order. Without tabs there's always exactly one.
   * With tabs there may be none, and then `view` is an empty one that isn't
   * listed (the window shows a "New tab" button instead).
   */
  views = $state.raw<View[]>([]);
  /** The view on screen. */
  view = $state.raw<View>(null as unknown as View);
  /** Open views, most recently used first: the order Ctrl+Tab steps through. */
  mru = $state.raw<View[]>([]);
  /** Recently closed tabs, newest last, for "Reopen Closed Tab". */
  private closed: { snap: TabSnapshot; index: number }[] = [];

  private loadTabs() {
    const saved = loadJson<{ tabs: TabSnapshot[]; active: string | null; mru: string[] }>("gw.tabs", {
      tabs: [],
      active: null,
      mru: [],
    });
    let snaps = saved.tabs;
    if (localStorage.getItem("gw.tabs") === null) snaps = [this.legacySnapshot()];
    // Without tabs, only the tab that was active stays.
    if (!this.prefs.tabs) snaps = [snaps.find((t) => t.id === saved.active) ?? snaps[0]].filter((t) => !!t);
    const views = snaps.map((t) => new View(this, t));
    if (!this.prefs.tabs && !views.length) views.push(new View(this));
    this.views = views;
    this.view = views.find((v) => v.id === saved.active) ?? views[0] ?? new View(this);
    const byId = new Map(views.map((v) => [v.id, v]));
    const order = saved.mru.flatMap((id) => byId.get(id) ?? []);
    this.mru = [...new Set([this.view, ...order, ...views])].filter((v) => views.includes(v));
  }

  /** The one view saved before tabs existed (gw.last, gw.layout, gw.beforeReview). */
  private legacySnapshot(): TabSnapshot {
    const last = loadJson<{ repo?: string; worktree?: string }>("gw.last", {});
    return {
      id: crypto.randomUUID(),
      repo: last.repo ?? null,
      worktree: last.worktree ?? null,
      ref: null,
      layout: loadJson<Layout>("gw.layout", { ...DEFAULT_LAYOUT }),
      beforeReview: loadJson("gw.beforeReview", { sidebarDocked: true, historyCollapsed: false }),
      sidebarPanel: "worktrees",
    };
  }

  /** Save the open tabs (called whenever one changes what it shows). */
  saveTabs() {
    saveJson("gw.tabs", {
      tabs: this.views.map((v) => v.snapshot()),
      active: this.views.includes(this.view) ? this.view.id : null,
      mru: this.mru.map((v) => v.id),
    });
    this.noteVisit();
  }

  // --- go to (⌘P) -----------------------------------------------------------
  /** Whether the Go to box is open. */
  goToOpen = $state(false);
  /** The places shown lately, the newest first, for Go to. Not reactive: the box reads it as it opens. */
  recentPlaces: Place[] = loadJson<{ places: Place[] }>("gw.recent", { places: [] }).places;

  private noteVisit() {
    const place = this.view.place;
    if (!place || (!place.worktree && !place.ref)) return;
    const key = placeKey(place);
    if (this.recentPlaces[0] && placeKey(this.recentPlaces[0]) === key) return;
    this.recentPlaces = [place, ...this.recentPlaces.filter((p) => placeKey(p) !== key)].slice(0, RECENT_PLACES);
    saveJson("gw.recent", { places: this.recentPlaces });
  }

  private goToRead = 0;
  openGoTo() {
    this.goToOpen = true;
    // Only the shown repo is watched, so other repos' worktrees may have changed: the box updates as they're read.
    if (Date.now() - this.goToRead < 30_000) return;
    this.goToRead = Date.now();
    for (const r of this.repos) if (r.path !== this.view.selectedRepo) this.refreshWorktrees(r.path, false);
  }

  /**
   * Show a place in the window, and its row in the sidebar: in the tab that already shows it if there is one, else
   * in the current tab, or a new one if asked.
   */
  async goTo(place: Place, newTab = false) {
    const { repo } = place;
    const ref = place.ref && ((await this.view.trackedInWorktree(repo, place.ref)) ?? place.ref);
    const holder = ref && this.worktrees[repo]?.find((w) => usable(w) && w.branch === ref);
    const target: Place = holder ? { repo, worktree: holder.path } : place;
    if (newTab || !this.views.includes(this.view)) return this.openInNewTab(target);
    const open = [this.view, ...this.mru].find((v) => v.shows(target));
    if (open) await this.activate(open);
    else {
      if (repo !== this.view.selectedRepo) {
        this.view.branchRefs = [];
        // selectRepo re-reads the list itself.
        if (target.worktree || target.ref) this.refreshWorktrees(repo);
      }
      await this.view.open(target);
    }
    const v = this.view;
    if (!v.shows(target)) return; // moved on meanwhile
    v.sidebarPanel = v.viewRef ? "branches" : "worktrees";
    if (v.viewRef) v.sidebarReveal = { branch: v.viewRef };
    else if (v.selectedWorktree) v.sidebarReveal = { worktree: v.selectedWorktree };
    this.saveTabs();
  }

  /** Show this view (switch tab). */
  async activate(v: View) {
    if (v === this.view) return;
    this.view = v;
    if (this.views.includes(v)) this.mru = [v, ...this.mru.filter((x) => x !== v)];
    // Tabs not used recently let go of their file lists and diffs.
    for (const x of this.mru.slice(WARM_TABS)) x.sleep();
    this.saveTabs();
    this.ensureWatch();
    await v.show();
  }

  /** Where a new tab opened next to `after` goes: after it, but never among the pinned tabs. */
  private slotAfter(after: View | undefined) {
    const firstFree = this.views.filter((v) => v.pinned).length;
    return after ? Math.max(this.views.indexOf(after) + 1, firstFree) : this.views.length;
  }

  private insertTab(v: View, index: number) {
    const views = [...this.views];
    views.splice(index, 0, v);
    this.views = views;
  }

  /** Open an empty tab at the end and switch to it. */
  newTab() {
    const v = new View(this);
    this.insertTab(v, this.views.length);
    return this.activate(v);
  }

  /**
   * Open a repo, worktree or branch in a new tab next to the current one.
   * Without tabs, this turns them on: this window becomes the first tab.
   */
  openInNewTab(target: Place) {
    const open = async () => {
      const v = new View(this);
      this.insertTab(v, this.slotAfter(this.views.includes(this.view) ? this.view : undefined));
      await this.activate(v);
      await v.open(target);
    };
    this.turnOnTabs();
    return open();
  }

  /** A copy of a tab (what it shows, its layout and look), opened after it. */
  duplicateTab(v: View) {
    const copy = new View(this, { ...v.snapshot(), id: crypto.randomUUID(), pinned: false });
    this.insertTab(copy, this.slotAfter(v));
    return this.activate(copy);
  }

  /** Move a tab to `index`, keeping pinned tabs before the others. */
  moveTab(v: View, index: number) {
    const rest = this.views.filter((x) => x !== v);
    const pinned = rest.filter((x) => x.pinned).length;
    const at = v.pinned ? Math.min(index, pinned) : Math.max(index, pinned);
    const clamped = Math.max(0, Math.min(at, rest.length));
    if (this.views[clamped] === v) return;
    rest.splice(clamped, 0, v);
    this.views = rest;
    this.saveTabs();
  }

  /** Pin (to the end of the pinned tabs) or unpin (to the start of the others). */
  setPinned(v: View, pinned: boolean) {
    v.pinned = pinned;
    this.moveTab(v, this.views.filter((x) => x.pinned && x !== v).length);
    this.saveTabs();
  }

  /**
   * The icon for a new tab, from Settings. A colour is chosen at random
   * among those no open tab has (or, with all of them in use, those used
   * least), so tabs stay told apart.
   */
  newTabIcon(): TabIcon {
    const pref = this.prefs.tabIcon;
    if (pref === "detect") return "detect";
    if (pref !== "color") return "none";
    const uses = new Map<TabIcon, number>(TAB_COLORS.map((c) => [c, 0]));
    for (const v of this.views ?? []) {
      const n = uses.get(v.icon);
      if (n !== undefined) uses.set(v.icon, n + 1);
    }
    const least = Math.min(...uses.values());
    const pool = TAB_COLORS.filter((c) => uses.get(c) === least);
    return pool[Math.floor(Math.random() * pool.length)];
  }

  setTabIcon(v: View, icon: TabIcon) {
    v.icon = icon;
    this.saveTabs();
  }

  /** null: follow the default in Settings. */
  setTitleStyle(v: View, style: TitleStyle | null) {
    v.titleStyle = style;
    this.saveTabs();
  }

  /** Give a tab its own name; an empty one goes back to the default title. */
  renameTab(v: View, name: string) {
    v.customTitle = name.trim();
    v.titleStyle = v.customTitle ? "custom" : null;
    this.saveTabs();
  }

  /** Close every tab but `keep` (pinned ones stay). */
  closeOtherTabs(keep: View) {
    if (keep !== this.view) this.activate(keep);
    for (const v of this.views.filter((x) => x !== keep && !x.pinned)) this.closeTab(v);
  }

  // --- repo names, for tab titles ------------------------------------------
  repoName(path: string) {
    return this.repos.find((r) => r.path === path)?.name ?? path.split(/[\\/]/).pop() ?? path;
  }

  /** Each repo's own icon (files::repo_icon), or null for none; looked for once a session. */
  repoIcons = new RepoMemo<string | null>((path) => api.repoIcon(path), { fallback: null });

  /** Close a tab; the one used before it takes its place. */
  closeTab(v: View = this.view) {
    const index = this.views.indexOf(v);
    if (!this.prefs.tabs || index < 0) return;
    this.closed.push({ snap: v.snapshot(), index });
    if (this.closed.length > 20) this.closed.shift();
    this.views = this.views.filter((x) => x !== v);
    this.mru = this.mru.filter((x) => x !== v);
    if (v !== this.view) return this.saveTabs();
    const next = this.mru[0];
    if (next) return this.activate(next);
    this.view = new View(this);
    this.saveTabs();
  }

  /** Bring back the last closed tab, where it was. */
  reopenClosedTab() {
    const last = this.closed.pop();
    if (!last || !this.prefs.tabs) return;
    const v = new View(this, last.snap);
    // Back where it was, but on the right side of the pinned tabs.
    const pinned = this.views.filter((x) => x.pinned).length;
    const index = Math.min(last.index, this.views.length);
    this.insertTab(v, v.pinned ? Math.min(index, pinned) : Math.max(index, pinned));
    return this.activate(v);
  }

  /** Switch to the tab `delta` places along the strip (wrapping round). */
  stepTab(delta: number) {
    const n = this.views.length;
    if (n < 2) return;
    const i = this.views.indexOf(this.view);
    return this.activate(this.views[(((i + delta) % n) + n) % n]);
  }

  /** ⌘1…⌘8 pick a tab by position; ⌘9 the last one, as in browsers. */
  activateNumber(n: number) {
    const v = n === 9 ? this.views[this.views.length - 1] : this.views[n - 1];
    if (v) return this.activate(v);
  }

  /**
   * Turn tabs on from outside Settings (a new tab, the ghost tab): this
   * window becomes the first tab. A toast says where to turn them off.
   */
  turnOnTabs() {
    if (this.prefs.tabs) return;
    this.setTabs(true);
    this.showToast("Tabs on. Turn them off in Settings › Appearance.", 3500);
  }

  /** Settings: turning tabs off closes all but the active tab, so ask first if there are others. */
  requestTabsOff() {
    const others = this.views.filter((v) => v !== this.view).length;
    if (!others) return this.setTabs(false);
    this.confirm = {
      title: "Turn off tabs?",
      message: `Only the tab you're on stays open. The other ${others === 1 ? "tab closes" : `${others} tabs close`}.`,
      items: [],
      confirmLabel: others === 1 ? "Close 1 tab" : `Close ${others} tabs`,
      run: async () => {
        this.confirm = null;
        this.setTabs(false);
      },
    };
  }

  setTabs(on: boolean) {
    this.setPref("tabs", on);
    if (!on) {
      // Keep the active tab; with none open, start an empty view.
      if (!this.views.includes(this.view)) this.view = new View(this);
      this.views = [this.view];
      this.mru = [this.view];
      this.closed = [];
    }
    this.saveTabs();
  }

  // --- repos & worktrees ----------------------------------------------------
  repos = $state<RepoInfo[]>([]);
  worktrees = $state<Record<string, Worktree[]>>({});
  worktreeErrors = $state<Record<string, string>>({});
  /** Uncommitted file count per worktree path. */
  dirty = $state<Record<string, number>>({});
  roots = $state<WatchedRoot[]>([]);
  /** User-chosen base branch per view key (absent = auto-detect); see View.viewKey. */
  baseOverrides = $state<Record<string, string>>(loadJson("gw.base", {}));
  /** Last worktree used in each repo, so picking a repo returns you there. */
  lastWorktree = loadJson<Record<string, string>>("gw.lastWt", {});
  /** Draft commit messages per worktree (kept while you look elsewhere). */
  commitDrafts = $state<Record<string, string>>({});

  /** A repo's main worktree (its original checkout), else its first one. */
  mainWorktree(repo: string | null): Worktree | undefined {
    const wts = this.worktrees[repo ?? ""] ?? [];
    return wts.find((w) => w.isMain) ?? wts[0];
  }

  // --- preferences ----------------------------------------------------------
  prefs = $state(loadPrefs());
  showSettings = $state(false);
  showAbout = $state(false);

  /** Matches test files per the configured patterns (Settings > Files). */
  isTestPath = $derived(compileGlobs(this.prefs.testPatterns));

  /** Interface size as a webview zoom factor (Monaco is compensated separately). */
  setUiScale(v: number, announce = false) {
    const next = clampUiScale(v);
    this.prefs.uiScale = next;
    saveJson("gw.prefs", this.prefs);
    applyZoom(next);
    if (announce)
      this.announceSize(`Text size ${Math.round(next * 100)}%`, next, DEFAULT_PREFS.uiScale, () =>
        this.setUiScale(DEFAULT_PREFS.uiScale, true),
      );
  }

  /**
   * The toast after a size change: with a Reset button, and long enough to reach it, unless the size is back
   * at its default.
   */
  private announceSize(msg: string, value: number, def: number, reset: () => void) {
    if (value === def) this.showToast(msg);
    else this.showToast(msg, 4000, { label: "Reset", run: reset });
  }

  setPref<K extends keyof typeof DEFAULT_PREFS>(key: K, value: (typeof DEFAULT_PREFS)[K]) {
    this.prefs[key] = value;
    saveJson("gw.prefs", this.prefs);
    if (key === "barColor") applyBarColor(value as string);
    if (key === "stripColor") applyStripColor(value as string);
    if (key === "diffColors") applyDiffColors(value as DiffColors);
    if (key === "theme") applyTheme(value as Theme);
  }

  setDiffFontSize(v: number, announce = false) {
    const next = clampDiffFontSize(v);
    this.prefs.diffFontSize = next;
    saveJson("gw.prefs", this.prefs);
    if (announce)
      this.announceSize(`Diff text ${next}px`, next, DEFAULT_PREFS.diffFontSize, () =>
        this.setDiffFontSize(DEFAULT_PREFS.diffFontSize, true),
      );
  }

  historyOptions = $state<HistoryOptions>(loadJson("gw.history", DEFAULT_HISTORY_OPTIONS));

  setHistoryOption<K extends keyof HistoryOptions>(key: K, value: HistoryOptions[K]) {
    this.historyOptions[key] = value;
    saveJson("gw.history", this.historyOptions);
  }

  resetHistoryOptions() {
    this.historyOptions = { ...DEFAULT_HISTORY_OPTIONS };
    saveJson("gw.history", this.historyOptions);
  }

  diffOptions = $state<DiffOptions>(loadDiffOptions());

  setDiffOption<K extends keyof DiffOptions>(key: K, value: DiffOptions[K]) {
    this.diffOptions[key] = value;
    saveJson("gw.diff", this.diffOptions);
  }

  /** Whether diffs of `path` wrap long lines. */
  wrapsLines(path: string) {
    return isProse(path) ? this.diffOptions.wrapProse : this.diffOptions.wrapCode;
  }

  /** Turn wrapping on or off for files like `path` (prose or code). */
  toggleWrap(path: string) {
    this.setDiffOption(isProse(path) ? "wrapProse" : "wrapCode", !this.wrapsLines(path));
  }

  // --- dialogs & toasts -----------------------------------------------------
  confirm = $state<Confirm | null>(null);
  /**
   * The Clone dialog: `url` to start with (else one on the clipboard is used), and for a link to a repo that
   * isn't here (`openRequest`), `then`, the request to show in the new clone.
   */
  cloneDialog = $state.raw<{ url?: string; then?: OpenRequest } | null>(null);
  /** Find pull request (`PullRequestDialog`), for a repo: from a remote's menu, or File › Find Pull Request. */
  findingPullRequest = $state.raw<{ repo: string; initial?: string } | null>(null);
  /** New worktree for a branch, when a dialog outside the sidebar goes on to make one (Find pull request). */
  newWorktreeFor = $state.raw<{ repo: string; branch: string } | null>(null);

  /** File › Find Pull Request: for the shown repo, if a remote of it publishes them. */
  async findPullRequestHere() {
    const repo = this.view.selectedRepo;
    if (!repo) return this.showToast("Select a repository first");
    const webs = (await this.remoteWebs(repo)).filter((w) => fetchesPullRequests(w.kind));
    if (!webs.length) return this.showToast("None of this repository's remotes is on a site with pull requests");
    this.findingPullRequest = { repo };
  }

  toast = $state<string | null>(null);
  /** A button on the toast, e.g. Cancel on a fetch in progress. */
  toastAction = $state.raw<{ label: string; run: () => void } | null>(null);
  private toastTimer: ReturnType<typeof setTimeout> | undefined;
  /** When the toast is due to go (ms since the epoch), or null if it stays (or is paused). */
  private toastEnds: number | null = null;
  /** Time left on a paused toast. */
  private toastLeft: number | null = null;
  /**
   * `ms` 0: until another toast replaces it. Left out, it's long enough to read `msg`: 2.5 seconds for a
   * word or two, more for longer ones, up to 6.
   */
  showToast(msg: string, ms?: number, action: { label: string; run: () => void } | null = null) {
    this.toast = msg;
    this.toastAction = action;
    this.toastLeft = null;
    this.startToastTimer(ms ?? Math.min(6000, Math.max(2500, 1000 + msg.length * 60)));
  }
  private startToastTimer(ms: number) {
    clearTimeout(this.toastTimer);
    this.toastEnds = ms > 0 ? Date.now() + ms : null;
    if (ms > 0) this.toastTimer = setTimeout(() => ((this.toast = null), (this.toastAction = null)), ms);
  }
  /** Hold the toast while the pointer or the focus is on its button, so it can't go as you reach for it. */
  pauseToast() {
    if (this.toastEnds === null) return;
    clearTimeout(this.toastTimer);
    this.toastLeft = this.toastEnds - Date.now();
    this.toastEnds = null;
  }
  /** …and let it go again after, with at least a moment to spare. */
  resumeToast() {
    if (this.toastLeft === null) return;
    const left = Math.max(this.toastLeft, 1500);
    this.toastLeft = null;
    this.startToastTimer(left);
  }

  // --- updates ----------------------------------------------------------------
  /** Checking for, or downloading, an update. */
  updateBusy = $state(false);

  /**
   * Look for a newer release (see plugins.updater in tauri.conf.json). A
   * manual check reports every outcome; the one at startup stays quiet
   * unless there's an update.
   */
  async checkForUpdates(manual: boolean) {
    if (this.updateBusy) return;
    this.updateBusy = true;
    let update: Update | null;
    try {
      update = await check();
    } catch (e) {
      if (manual) this.showToast(`Couldn't check for updates: ${errMsg(e)}`, 5000);
      return;
    } finally {
      this.updateBusy = false;
    }
    if (!update) {
      if (manual) this.showToast("Gyttrium is up to date");
      return;
    }
    const u = update;
    // Already installed (or, on Windows, waiting for the app to quit).
    if (u.version === this.updateReady) {
      if (manual) this.showToast(this.updateReadyText, 5000);
      return;
    }
    this.confirm = {
      title: `Gyttrium ${u.version} is available`,
      message: windows
        ? `You have ${u.currentVersion}. Install it now and restart, or download it now and install it when you quit Gyttrium.`
        : `You have ${u.currentVersion}. Install it now and restart, or install it now and get it the next time you open Gyttrium.`,
      items: [],
      confirmLabel: "Install and restart",
      cancelLabel: "Not now",
      safe: true,
      alt: { label: windows ? "Install when I quit" : "Restart later", run: () => this.installLater(u) },
      run: async () => {
        await this.updating(() => u.downloadAndInstall());
        await api.relaunchAfterUpdate();
      },
    };
  }

  /** The version of an update that's installed but not running yet (or, on Windows, downloaded). */
  updateReady = $state<string | null>(null);
  /** Windows: the downloaded update, installed when the app quits. */
  private pendingInstall: Update | null = null;

  get updateReadyText() {
    return windows
      ? `Gyttrium ${this.updateReady} will be installed when you quit.`
      : `Gyttrium ${this.updateReady} is installed. You'll get it the next time you open Gyttrium.`;
  }

  private async updating(run: () => Promise<void>) {
    this.updateBusy = true;
    try {
      await run();
    } finally {
      this.updateBusy = false;
    }
  }

  /**
   * Install without restarting. macOS and Linux replace the app on disk while
   * this copy keeps running. Windows can't replace a running app, so the
   * update is only downloaded now, and installed when the app quits.
   */
  private async installLater(u: Update) {
    if (windows) {
      await this.updating(() => u.download());
      // Listening makes closing wait for the handler, so only while there's
      // something to install.
      if (!this.pendingInstall) getCurrentWindow().onCloseRequested(() => this.installOnQuit());
      this.pendingInstall = u;
    } else {
      await this.updating(() => u.downloadAndInstall());
    }
    this.updateReady = u.version;
    this.confirm = null;
    this.showToast(this.updateReadyText, 6000);
  }

  /** Switch to an update installed earlier (Settings › Updates). */
  async restartIntoUpdate() {
    try {
      if (this.pendingInstall) await this.updating(() => this.pendingInstall!.install());
      else await api.relaunchAfterUpdate();
    } catch (e) {
      this.showToast(`Couldn't restart into the update: ${errMsg(e)}`, 6000);
    }
  }

  /**
   * Windows: the window is closing. With an update waiting, run its
   * installer, which ends the app (and doesn't start it again). If that
   * fails, the window just closes.
   */
  private async installOnQuit() {
    const u = this.pendingInstall;
    if (!u) return;
    this.pendingInstall = null;
    await u
      .install({ restartAfterInstall: false })
      .catch((e) => console.error(`Couldn't install the update: ${errMsg(e)}`));
  }

  // --- worktree organisation: parking + activity ---------------------------
  /** Unix seconds of the last sign of work in each worktree. */
  activity = $state<Record<string, number>>({});
  /** Worktree paths filed under "Parked" (just a sidebar grouping). */
  parked = $state<Record<string, boolean>>({});

  async setParked(path: string, parked: boolean) {
    if (parked) this.parked[path] = true;
    else delete this.parked[path];
    await api.setParked(path, parked).catch(() => {});
  }

  /** "active" / "recent" / null, from the thresholds in Settings › Worktrees. */
  activityLevel(path: string, now = Date.now() / 1000): "active" | "recent" | null {
    const t = this.activity[path];
    if (!t) return null;
    const age = now - t;
    if (age < this.prefs.activeHours * 3600) return "active";
    if (age < this.prefs.recentDays * 86400) return "recent";
    return null;
  }

  // --- opening in other apps ------------------------------------------------
  terminalPresets = $state<AppPreset[]>([]);

  /** Short name of the configured terminal, for menu labels. */
  get terminalName() {
    if (this.prefs.terminal === "custom") return "Terminal";
    const label = this.terminalPresets.find((p) => p.id === this.prefs.terminal)?.label ?? "Terminal";
    return label.replace(/\s*\(.*\)$/, "");
  }

  async openFile(path: string) {
    await api.openDefault(path).catch((e) => this.showToast(`Couldn't open: ${errMsg(e)}`, 5000));
  }

  editorPresets = $state<AppPreset[]>([]);

  /** Name of the configured editor, for menu labels. */
  get editorName() {
    if (this.prefs.editor === "custom") return "Editor";
    return this.editorPresets.find((p) => p.id === this.prefs.editor)?.label ?? "VS Code";
  }

  /** Open `path` in the editor; `prefs` lets Settings try a choice before it's saved. */
  async openEditor(path: string, prefs: Pick<Prefs, "editor" | "editorCustom"> = this.prefs) {
    const custom = prefs.editor === "custom" ? prefs.editorCustom : "";
    await api
      .openEditor(path, prefs.editor === "custom" ? "vscode" : prefs.editor, custom)
      .catch((e) => this.showToast(`Couldn't open ${this.editorName}: ${errMsg(e)}`, 5000));
  }

  /** Open a terminal at `path`; `prefs` lets Settings try a choice before it's saved. */
  async openTerminal(path: string, prefs: Pick<Prefs, "terminal" | "terminalCustom"> = this.prefs) {
    const custom = prefs.terminal === "custom" ? prefs.terminalCustom : "";
    try {
      await api.openTerminal(path, prefs.terminal === "custom" ? "default" : prefs.terminal, custom);
    } catch (e) {
      this.showToast(`Couldn't open terminal: ${errMsg(e)}`, 5000);
    }
  }

  // --- opening from other apps (launch.rs) -----------------------------------
  /**
   * Requests from `gyttrium://open?…` links and the command line. Each one opens in a new tab (with tabs on) or
   * in the window, and shows as much as it can: a branch or commit that isn't there gets a toast offering to
   * fetch and try again. A repo not in the list is never added without asking: a path's repo is offered to be
   * added, and a remote with no clone here opens the Clone dialog filled in.
   */
  private markReady!: () => void;
  /** Settles once the repo list has loaded (init), so a request that started the app waits for it. */
  private ready = new Promise<void>((r) => (this.markReady = r));
  /**
   * Requests are shown one at a time, in the order they came. One that asks something (Add repository, the Clone
   * dialog) waits for any question already open, and holds the next until it's answered.
   */
  private openQueue = Promise.resolve();

  /** Show the requests that have come in (the backend keeps them until asked). */
  takeOpenRequests() {
    this.openQueue = this.openQueue.then(async () => {
      await this.ready;
      for (const req of await api.takeOpenRequests().catch(() => [])) {
        await this.openRequest(req).catch((e) => this.showToast(errMsg(e)));
      }
    });
    return this.openQueue;
  }

  async openRequest(req: OpenRequest) {
    if (req.error) return this.showToast(req.error, 8000);
    if (req.path) {
      try {
        const at = await api.locatePath(req.path);
        // A path comes from a link built on this computer (the app's own copied links name none). If it also
        // names a remote the repo there doesn't have, the remote finds the right one.
        if (!req.remote || (await this.hasRemote(at.repo, req.remote))) {
          const listed = this.repos.find((r) => samePath(r.path, at.repo));
          if (listed) return this.showRequest(listed.path, at.worktree, req);
          // Not in the list: ask first, since any web page can open a link.
          await this.until(() => !this.confirm);
          this.confirm = {
            title: "Add repository",
            message: msg`Add ${code(tildify(at.repo))} to Gyttrium to show it? Only add a repository you trust: git runs the commands its settings name.`,
            items: [],
            confirmLabel: "Add",
            safe: true,
            run: async () => {
              await this.registerRepo(at.repo);
              this.confirm = null;
              await this.showRequest(at.repo, at.worktree, req);
            },
          };
          return this.until(() => !this.confirm);
        }
      } catch (e) {
        if (!req.remote) return this.showToast(errMsg(e), 8000);
      }
    }
    if (!req.remote) return;
    const repo = await this.repoWithRemote(req.remote);
    if (repo) return this.showRequest(repo, null, req);
    await this.until(() => !this.cloneDialog);
    this.cloneDialog = { url: req.remote, then: req };
    return this.until(() => !this.cloneDialog);
  }

  /** Settles once `done()` is true: it's checked now, and again whenever the state it reads changes. */
  private until(done: () => boolean): Promise<void> {
    if (done()) return Promise.resolve();
    return new Promise((resolve) => {
      const stop = $effect.root(() => {
        $effect(() => {
          if (!done()) return;
          resolve();
          queueMicrotask(() => stop());
        });
      });
    });
  }

  /** Whether one of a repo's remotes is the same repo on the web as `url`. */
  private async hasRemote(repo: string, url: string): Promise<boolean> {
    const home = (await api.webHome(url).catch(() => null))?.toLowerCase();
    if (!home) return true; // nothing to compare with: take the path's word for it
    return (await this.remoteWebs(repo)).some((w) => w.base.toLowerCase() === home);
  }

  /** After the Clone dialog offered for a request: show what it asked for in the new clone. */
  async cloned(path: string, req: OpenRequest) {
    await this.registerRepo(path);
    await this.showRequest(path, null, req);
  }

  /** A repo with a remote for the same repo on the web as `url` (the one on screen first), or null. */
  private async repoWithRemote(url: string): Promise<string | null> {
    const home = (await api.webHome(url).catch(() => null))?.toLowerCase();
    if (!home) return null;
    const repos = [...this.repos.filter((r) => r.ok)].sort(
      (a, b) => +(b.path === this.view.selectedRepo) - +(a.path === this.view.selectedRepo),
    );
    const webs = await Promise.all(repos.map((r) => this.remoteWebs(r.path)));
    return repos.find((_, i) => webs[i].some((w) => w.base.toLowerCase() === home))?.path ?? null;
  }

  /**
   * Open a request's repo in a new tab (with tabs on) or the window, then its branch and commit, as far as they
   * exist. `view` is the view to retry in, after the toast's Fetch.
   */
  private async showRequest(
    repo: string,
    worktree: string | null,
    req: OpenRequest,
    view: View | null = null,
  ): Promise<void> {
    // A pull request: fetched (it may be new, or have changed), then shown as its branch, and its conversation
    // if asked for.
    // If it can't be looked up (a site that doesn't publish them as refs, or the lookup failed, which has its own
    // toast), the repo is shown as if it hadn't been asked for.
    const pr = req.pr;
    const notes: string[] = [];
    if (pr) {
      const webs = await this.remoteWebs(repo).catch(() => []);
      if (webs.some((w) => fetchesPullRequests(w.kind))) {
        const shown = await this.lookUpPullRequest(repo, pr, async (branch, found) => {
          await this.showRequest(repo, worktree, { ...req, pr: null, comments: false, branch }, view);
          if (req.comments) await this.showPullRequestComments(repo, branch, { n: pr, remote: found.remote });
        });
        if (shown) return;
      } else {
        const site = mainWebOf(webs)?.site;
        notes.push(
          site
            ? `Gyttrium can't open pull requests from ${site}, so it opened the repository instead`
            : `${this.repoName(repo)} has no remote on a site with pull requests, so it opened the repository instead`,
        );
      }
      req = { ...req, pr: null, comments: false };
    }
    const name = this.repoName(repo);
    let missing = false;
    let ref: string | undefined;
    if (req.branch) {
      ref = (await api.findBranch(repo, req.branch).catch(() => null)) ?? undefined;
      if (!ref) {
        notes.push(`${name} has no branch or tag “${req.branch}”`);
        missing = true;
      }
    }
    let known = worktree ? this.worktrees[repo]?.find((w) => samePath(w.path, worktree))?.path : undefined;
    // A branch checked out in a worktree opens as that worktree, with its uncommitted changes. Copied links name
    // no path, so this is how a link to a worktree's branch finds it again.
    if (ref) {
      const wts = this.worktrees[repo] ?? (await api.listWorktrees(repo).catch(() => []));
      const holder = wts.find((w) => usable(w) && w.branch === ref)?.path;
      if (holder) [known, ref] = [holder, undefined];
    }
    // A view already showing what's asked for (a link opened twice): use it rather than open another.
    const showing = (v: View) => v.shows({ repo, worktree: known, ref });
    const retry = !!view;
    let same = false;
    if (!view) {
      const open = this.prefs.tabs ? [this.view, ...this.views].filter((v) => this.views.includes(v)) : [this.view];
      view = open.find(showing) ?? null;
      same = !!view;
      if (!view) {
        if (this.prefs.tabs) {
          view = new View(this);
          this.insertTab(view, this.slotAfter(this.views.includes(this.view) ? this.view : undefined));
        } else view = this.view;
      }
    }
    if (view !== this.view) await this.activate(view);
    if (!same) await view.open({ repo, worktree: ref ? undefined : known, ref });
    if (req.commit && view.selectedWorktree) {
      const base = view.hasBase ? (view.branchInfo?.mergeBase ?? null) : null;
      const found = await api.findCommit(view.selectedWorktree, req.commit, view.headRev, base).catch(() => null);
      const short = req.commit.slice(0, 7);
      if (!found) {
        notes.push(`${name} has no commit ${short}`);
        missing = true;
      } else if (!(await view.revealCommit(found))) {
        notes.push(
          `${short} isn't in ${view.viewName ? `${view.viewName}'s` : "this"} history, so it's shown on its own`,
        );
      }
    }
    // The shown branch's pull request conversation, asked for without a pull request's number.
    if (req.comments && !missing) {
      // A repo just opened may not have its branch list yet, which siteBranch needs to name a branch as the site does.
      await view.loadBranches();
      const branch = view.siteBranch;
      if (branch) await this.showPullRequestComments(repo, branch);
      else notes.push("There's no branch shown to find a pull request for");
    }
    if (!notes.length) return;
    const text = notes.join(". ");
    if (!missing || retry) return this.showToast(retry ? `${text}, even after fetching` : text, 8000);
    const shown = view;
    this.showToast(`${text}.`, 0, {
      label: "Fetch and retry",
      run: async () => {
        await this.fetchRepo(repo);
        // Unless the tab has been closed meanwhile.
        if (!this.prefs.tabs || this.views.includes(shown)) await this.showRequest(repo, worktree, req, shown);
      },
    });
  }

  // --- the repo list --------------------------------------------------------
  async init() {
    this.repos = await api.listRepos();
    this.roots = await api.listRoots().catch(() => []);
    for (const p of await api.listParked().catch(() => [])) this.parked[p] = true;
    api
      .terminalPresets()
      .then((p) => (this.terminalPresets = p))
      .catch(() => {});
    api
      .editorPresets()
      .then((p) => (this.editorPresets = p))
      .catch(() => {});
    await Promise.all(this.repos.map((r) => this.refreshWorktrees(r.path)));
    const v = this.view;
    await v.show();
    // Without tabs, the window always shows a repo if there is one.
    if (!this.prefs.tabs && !v.selectedRepo && this.repos[0]) await v.selectRepo(this.repos[0].path);
    this.markReady();
  }

  /** Re-read the repo list (e.g. a watched folder gained or lost a repo). */
  async reloadRepos() {
    const [repos, roots] = await Promise.all([api.listRepos(), api.listRoots()]);
    const known = new Set(this.repos.map((r) => r.path));
    this.repos = repos;
    this.roots = roots;
    for (const r of repos) if (!known.has(r.path)) this.refreshWorktrees(r.path);
    const v = this.view;
    if (v.selectedRepo && !repos.some((r) => r.path === v.selectedRepo)) {
      v.clearSelection();
      v.sidebarPanel = "repos";
    }
  }

  /** Watch a folder: its repos are listed and kept up to date automatically. */
  async watchFolder(path: string, depth: number, hidden: string[]) {
    await api.addRoot(path, depth, hidden);
    await this.reloadRepos();
  }

  async unwatchFolder(path: string) {
    await api.removeRoot(path);
    await this.reloadRepos();
  }

  /** The folder Clone and New Repository offer to put a repo in: the last
   * one used, else the one most repos live in (e.g. ~/dev). */
  newRepoParent(): string {
    try {
      const last = localStorage.getItem(REPO_PARENT);
      if (last) return last;
    } catch {}
    const counts = new Map<string, number>();
    for (const r of this.repos) {
      const p = r.path.replace(/[\\/][^\\/]+$/, "");
      counts.set(p, (counts.get(p) ?? 0) + 1);
    }
    return tildify([...counts.entries()].sort((a, b) => b[1] - a[1])[0]?.[0] ?? "");
  }

  rememberRepoParent(parent: string) {
    try {
      localStorage.setItem(REPO_PARENT, parent);
    } catch {}
  }

  /** Add a repo to the list (or show it again, if it was hidden from a watched folder), without showing it. */
  async registerRepo(path: string) {
    const info = await api.addRepo(path);
    if (!this.repos.some((r) => r.path === info.path)) this.repos = [...this.repos, info];
    await this.refreshWorktrees(info.path);
    return info;
  }

  async addRepo(path: string) {
    const info = await this.registerRepo(path);
    const wts = this.worktrees[info.path] ?? [];
    // If the user picked a linked worktree folder, select that one.
    const wt = wts.find((w) => isWithin(path, w.path) && w.path !== info.path) ?? wts[0];
    if (wt) await this.view.selectWorktree(info.path, wt.path);
  }

  /** Add several repos at once (from a folder scan); selects the first. */
  async addRepos(paths: string[]) {
    const added: string[] = [];
    for (const p of paths) {
      try {
        const info = await api.addRepo(p);
        if (!this.repos.some((r) => r.path === info.path)) this.repos = [...this.repos, info];
        added.push(info.path);
        this.refreshWorktrees(info.path);
      } catch {
        /* skip anything that isn't a repo after all */
      }
    }
    this.showToast(`Added ${added.length} repositor${added.length === 1 ? "y" : "ies"}`);
    return added;
  }

  async removeRepo(path: string) {
    const fromRoot = !!this.repos.find((r) => r.path === path)?.root;
    await api.removeRepo(path, fromRoot);
    this.remotes.forget(path);
    this.repos = this.repos.filter((r) => r.path !== path);
    delete this.worktrees[path];
    if (this.view.selectedRepo === path) this.view.clearSelection();
  }

  /** After creating/removing worktrees: re-read the list (and watch it). */
  async worktreesChanged(repo: string, select?: string) {
    await this.refreshWorktrees(repo);
    const v = this.view;
    if (select) {
      const wt = this.worktrees[repo]?.find((w) => w.path === select);
      await v.selectWorktree(repo, wt?.path ?? select);
    } else if (v.selectedRepo === repo && !this.worktrees[repo]?.some((w) => w.path === v.selectedWorktree)) {
      // The selected worktree went away: fall back to the main one.
      const main = this.mainWorktree(repo);
      if (main) await v.selectWorktree(repo, main.path);
    }
  }

  /**
   * Re-read a repo's worktrees. `badges` also re-counts uncommitted files in
   * every worktree; live updates skip that and count only what changed,
   * since `git status` across many worktrees of a big repo isn't cheap.
   */
  async refreshWorktrees(repo: string, badges = true) {
    try {
      const wts = await api.listWorktrees(repo);
      this.worktrees[repo] = wts;
      delete this.worktreeErrors[repo];
      if (badges) {
        for (const wt of wts.filter(usable)) this.recount(wt.path);
      }
      if (repo === this.view.selectedRepo) this.ensureWatch();
    } catch (e) {
      this.worktreeErrors[repo] = errMsg(e);
      this.worktrees[repo] = [];
    }
  }

  /** Update a worktree's uncommitted-file badge (coalescing overlapping calls). */
  private counting = new Map<string, Promise<number>>();
  recount(worktree: string): Promise<number> {
    const running = this.counting.get(worktree);
    if (running) return running;
    const p = this.limitStatus(() => api.worktreeStatus(worktree))
      .then((s) => {
        this.activity[worktree] = s.lastActivity;
        return (this.dirty[worktree] = s.count);
      })
      .catch(() => this.dirty[worktree] ?? 0)
      .finally(() => this.counting.delete(worktree));
    this.counting.set(worktree, p);
    return p;
  }

  /**
   * At most a few `git status` runs at once: at startup every worktree of
   * every repo wants a badge, and dozens of simultaneous status scans of a
   * big repo compete for disk and CPU.
   */
  private statusSlots = 3;
  private statusQueue: (() => void)[] = [];
  async limitStatus<T>(run: () => Promise<T>): Promise<T> {
    // A finished run hands its slot straight to the next waiter (below), so
    // a caller arriving before that waiter wakes can't take the slot too and
    // push the count below zero, which would let every later call through.
    if (this.statusSlots > 0) this.statusSlots--;
    else await new Promise<void>((r) => this.statusQueue.push(r));
    try {
      return await run();
    } finally {
      const next = this.statusQueue.shift();
      if (next) next();
      else this.statusSlots++;
    }
  }

  // --- the remotes and their web pages (forge.ts) ------------------------------
  /** Each repo's remotes' names, and the web pages of those that have one; read once until the remotes change. */
  private remotes = new RepoMemo<Remotes>((repo) => api.remotes(repo), { fallback: { names: [], webs: [] } });

  /** Each remote's repo on the web, for those that have one. */
  async remoteWebs(repo: string): Promise<RemoteWeb[]> {
    return (await this.remotes.get(repo)).webs;
  }

  /** `remoteWebs` without waiting: the last answer, or undefined if there's been none yet (it's then asked for). */
  knownWebs(repo: string): RemoteWeb[] | undefined {
    return this.remotes.known(repo)?.webs;
  }

  /** A repo's remotes' names, or undefined until they've been read (which this asks for). */
  knownRemotes(repo: string): string[] | undefined {
    return this.remotes.known(repo)?.names;
  }

  /** Bumped when a repo's remotes are edited, for components that show its web pages. */
  webVersion = $state(0);

  /** Read a repo's remotes again after they were edited. */
  remotesChanged(repo: string) {
    this.remotes.refresh(repo);
    this.webVersion++;
  }

  /** Read a repo's remotes again (its config changed), telling components only if they changed. */
  private async recheckWebs(repo: string) {
    if (this.remotes.has(repo) && (await this.remotes.refresh(repo))) this.webVersion++;
  }

  /** The web page for something on no particular remote (the repo, a tag): origin's, else the first. */
  async mainWeb(repo: string): Promise<RemoteWeb | null> {
    return mainWebOf(await this.remoteWebs(repo));
  }

  openWeb(url: string) {
    openUrl(url).catch((e) => this.showToast(`Couldn't open the link: ${errMsg(e)}`, 5000));
  }

  /**
   * Pull requests by repo: each pull request's head commit → its number and remote. Read with
   * `git ls-remote` after a fetch (never on its own, so the app only goes online when asked), and
   * kept for the session. A commit that heads several has the newest.
   */
  pullRequests = $state.raw<Record<string, Record<string, { n: number; remote: string }>>>({});

  async loadPullRequests(repo: string) {
    const webs = (await this.remoteWebs(repo)).filter((w) => fetchesPullRequests(w.kind));
    if (!webs.length) return;
    const map: Record<string, { n: number; remote: string }> = {};
    for (const w of webs) {
      const heads = await api.pullRequestHeads(repo, w.remote, `prs:${repo}:${w.remote}`).catch(() => null);
      for (const [n, sha] of heads ?? []) if ((map[sha]?.n ?? 0) < n) map[sha] = { n, remote: w.remote };
    }
    this.pullRequests = { ...this.pullRequests, [repo]: map };
  }

  /**
   * Find pull request `n` and fetch its branch, as it is now. One from a fork has no branch here, so
   * its commits go in a local `pr/<n>` branch. Errors are thrown for the caller to show.
   */
  async findPullRequest(repo: string, n: number): Promise<FoundPullRequest> {
    const key = `pr:${repo}#${n}`;
    this.busy[key] = `Looking up #${n}`;
    try {
      const found = await api.findPullRequest(repo, n, key);
      // Its badge and the #n filter know it from now on.
      const prs = { ...this.pullRequests[repo], [found.sha]: { n, remote: found.remote } };
      this.pullRequests = { ...this.pullRequests, [repo]: prs };
      return found;
    } finally {
      delete this.busy[key];
      if (repo === this.view.selectedRepo) await this.view.afterRefsMoved();
    }
  }

  /**
   * Look pull request `n` up (`findPullRequest`) and `show` its branch, with toasts to say how it's going. False if
   * it wasn't found (or `show` failed).
   */
  async lookUpPullRequest(
    repo: string,
    n: number,
    show: (branch: string, found: FoundPullRequest) => Promise<void>,
  ): Promise<boolean> {
    // Never throws: the remotes failing to read only costs the site's own word for a pull request.
    const webs = await this.remoteWebs(repo).catch(() => []);
    const what = pullRequestName(webs.find((w) => fetchesPullRequests(w.kind))?.kind ?? "github", n);
    this.showToast(`Looking up ${what}…`, 0);
    try {
      const found = await this.findPullRequest(repo, n);
      await show(found.branch, found);
      this.showToast(foundText(found.branch, found.fromFork, what), 4000);
      return true;
    } catch (e) {
      this.showToast(errMsg(e), 8000);
      return false;
    }
  }

  // --- pull request comments (review/) ---------------------------------------
  /**
   * The remote whose pull request comments each repo shows (null: off), as last read. A repo turns them on
   * in Repository settings; the setting is kept in the repo's own config.
   */
  private reviewRemotes = new RepoMemo<string | null>((repo) => api.reviewRemote(repo), { fallback: null });

  /** The repo's pull request comments remote, read once a session (and set when the dialog changes it). */
  reviewRemote(repo: string): Promise<string | null> {
    return this.reviewRemotes.get(repo);
  }

  /** `reviewRemote` without waiting: undefined until it's been read (it's then asked for). */
  knownReviewRemote(repo: string): string | null | undefined {
    return this.reviewRemotes.known(repo);
  }

  /** After Repository settings saved the repo's pull request comments remote. */
  reviewRemoteChanged(repo: string, remote: string | null) {
    if (this.reviewRemotes.known(repo) === remote) return;
    for (const key of this.branchReviews.keys()) if (key.startsWith(repo + "\n")) this.branchReviews.delete(key);
    this.reviewRemotes.set(repo, remote);
  }

  /** The Finish review dialog, for this pull request's review in progress. */
  finishingReview = $state.raw<ReviewSession | null>(null);

  /** Repository settings opened from elsewhere than the sidebar, at its pull request comments setting. */
  reviewSettingsFor = $state.raw<string | null>(null);
  private reviewSessions = new Map<string, ReviewSession>();
  /** The conversation on a pull request, shared by everything that shows it, for the session. */
  reviewSession(repo: string, remote: string, number: number): ReviewSession {
    const key = `${repo}\n${remote}#${number}`;
    let s = this.reviewSessions.get(key);
    if (!s) this.reviewSessions.set(key, (s = new ReviewSession(this, repo, remote, number)));
    return s;
  }

  private branchReviews = new Map<string, BranchReview>();
  /**
   * The pull request for a branch (`branch` is its name on the site) and its conversation, if the repo shows
   * pull request comments; null if it doesn't. Looked up once, and again when `head` moves away from the pull
   * request's head (after a push), so a diff can show its threads without waiting on anything else.
   *
   * It's read from a getter (`View.review`) and so from templates and deriveds, where changing state throws:
   * it and `lookUpBranch` only start lookups there and then, and change state once an answer comes.
   */
  branchReview(repo: string, branch: string, head: string | null): BranchReview | null {
    // Not read yet: undefined, and asked for; the caller runs again when it's known.
    const remote = this.reviewRemotes.known(repo);
    if (!remote) return null;
    const key = `${repo}\n${remote}\n${branch}`;
    let r = this.branchReviews.get(key);
    if (!r) this.branchReviews.set(key, (r = new BranchReview()));
    if (r.checkedHead === null) this.lookUpBranch(r, repo, remote, branch, head);
    else if (r.pr !== undefined) {
      // Look again when the head moves away from the pull request's (a push), or, with none found (or the
      // lookup failed), when the head moves or a while later: it may have been opened, or gh signed in, since.
      const moved = !!head && r.checkedHead !== head && r.pr?.headSha !== head;
      const retry = r.pr === null && Date.now() - r.checkedAt > BRANCH_RECHECK_MS;
      if (moved || retry) this.lookUpBranch(r, repo, remote, branch, head);
    }
    return r;
  }
  private async lookUpBranch(r: BranchReview, repo: string, remote: string, branch: string, head: string | null) {
    // Plain fields: this runs from a derived (see branchReview), so its state changes wait for the answer.
    r.checkedHead = head ?? "";
    r.checkedAt = Date.now();
    try {
      const pr = await api.reviewFind(repo, remote, branch);
      const moved = r.pr && pr && r.pr.headSha !== pr.headSha;
      r.pr = pr;
      r.error = null;
      const session = pr ? this.reviewSession(repo, remote, pr.number) : null;
      r.session = session;
      if (session) await (moved ? session.load() : session.ensure());
    } catch (e) {
      r.pr = null;
      r.error = errMsg(e);
    }
  }

  /** New comments on lines not posted yet, by pull request: kept between runs, as they can take a while to write. */
  draftThreads = $state<Record<string, DraftThread[]>>(loadJson("gw.reviewThreads", {}));
  saveDraftThreads() {
    saveJson("gw.reviewThreads", $state.snapshot(this.draftThreads));
  }

  /** Unsent replies and comments, by pull request and box, kept for the session (like commit drafts). */
  reviewDrafts = $state<Record<string, string>>({});
  /** The pull request whose conversation is shown (`PullRequestComments`). */
  reviewShown = $state.raw<{ repo: string; remote: string; number: number } | null>(null);

  /**
   * Show the comments on a branch's pull request. `branch` is its name on the site; `known` is its pull request,
   * if that's known already (from a fetch), which saves looking it up. If the repo hasn't turned pull request
   * comments on, the dialog to do so opens first.
   */
  async showPullRequestComments(repo: string, branch: string, known: { n: number; remote: string } | null = null) {
    const remote = await this.reviewRemote(repo);
    if (!remote) {
      this.reviewSettingsFor = repo;
      return;
    }
    if (known) {
      this.reviewShown = { repo, remote: known.remote, number: known.n };
      return;
    }
    const found = this.branchReviews.get(`${repo}\n${remote}\n${branch}`)?.pr;
    if (found) {
      this.reviewShown = { repo, remote, number: found.number };
      return;
    }
    const key = `review:${repo}:${branch}`;
    if (this.busy[key]) return;
    this.busy[key] = "Looking for a pull request";
    try {
      const pr = await api.reviewFind(repo, remote, branch);
      if (pr) this.reviewShown = { repo, remote, number: pr.number };
      else this.showToast(`There's no pull request for ${branch} on ${remote}`, 4000);
    } catch (e) {
      this.showToast(errMsg(e), 8000);
    } finally {
      delete this.busy[key];
    }
  }

  // --- branches & network operations -----------------------------------------
  /** Operations in progress, keyed by repo/worktree/branch, with a label. */
  busy = $state<Record<string, string>>({});

  /**
   * Run a network operation under `key`, with toasts for progress and the
   * result. `run` gets the key to pass to the backend; with `cancellable`,
   * the progress toast (shown until the result replaces it) has a Cancel
   * button, as does the sidebar's Fetch button (see cancelNetwork).
   */
  async network(
    key: string,
    label: string,
    run: (key: string) => Promise<string>,
    repo: string,
    cancellable = true,
    /** Takes over a failure (returns true), e.g. to ask how to go on; otherwise a toast says what went wrong. */
    onFail?: (msg: string) => boolean,
  ): Promise<boolean> {
    if (this.busy[key]) return false;
    this.busy[key] = label;
    this.showToast(`${label}…`, 0, cancellable ? { label: "Cancel", run: () => this.cancelNetwork(key) } : null);
    try {
      const out = await run(key);
      // git's own summary can be long; the first meaningful line is enough.
      const line = out.split("\n").find((l) => l.trim() && !l.startsWith("Fetching")) ?? out;
      // A long result is more than "done": give it time to be read.
      this.showToast(
        `${label}: ${line.length > 240 ? line.slice(0, 237) + "…" : line}`,
        line.length > 80 ? 10000 : 3500,
      );
      return true;
    } catch (e) {
      const msg = errMsg(e);
      if (msg !== "cancelled" && onFail?.(msg)) {
        this.showToast("", 1); // clear the "…" toast
        return false;
      }
      this.showToast(
        msg === "cancelled" ? `${label}: cancelled` : `${label} failed: ${msg}`,
        msg === "cancelled" ? 2500 : 8000,
      );
      return false;
    } finally {
      delete this.busy[key];
      if (repo === this.view.selectedRepo) await this.view.afterRefsMoved();
      else this.refreshWorktrees(repo);
    }
  }

  /** Stop a fetch, pull or push started through network(). */
  cancelNetwork(key: string) {
    (key.startsWith("push:") ? api.cancelPush() : api.cancelNetwork(key)).catch(() => {});
  }

  /** Fetch every remote; then, while the network's known to answer, list its pull requests. */
  async fetchRepo(repo: string) {
    const name = this.repos.find((r) => r.path === repo)?.name ?? "repo";
    if (await this.network(`fetch:${repo}`, `Fetching ${name}`, (key) => api.fetchRepo(repo, key), repo)) {
      this.fetchedAt.set(repo, Date.now());
      // Fetching by hand restarts automatic fetching paused by failures.
      this.autoFetchFailures.delete(repo);
      delete this.autoFetchPaused[repo];
      await this.loadPullRequests(repo);
    }
  }

  // --- automatic fetching ---
  /**
   * With `prefs.autoFetchMinutes` set, the repos open in the window (the one
   * on screen and those in tabs) are fetched that often, one at a time, while
   * the window isn't hidden. It's quiet: the Fetch button spins, and only
   * errors make a toast. It never asks for credentials (the backend's
   * `unattended`), and gives up after AUTO_FETCH_TIMEOUT, since an ssh key
   * waiting for a touch would otherwise hang it. After AUTO_FETCH_MAX_FAILURES
   * failures in a row a repo is paused: it's tried only every
   * AUTO_FETCH_PAUSED_RETRY (a site that was down comes back by itself) until
   * a fetch works, by hand, by Resume (Settings › Fetching) or by that retry.
   */
  private fetchedAt = new Map<string, number>();
  private autoFetchFailures = new Map<string, number>();
  /** Repos automatic fetching has given up on, with the last error. */
  autoFetchPaused = $state<Record<string, string>>({});
  private autoFetching = false;

  /** Start automatically fetching a paused repo again, now. */
  resumeAutoFetch(repo: string) {
    this.autoFetchFailures.delete(repo);
    delete this.autoFetchPaused[repo];
    this.fetchedAt.delete(repo);
    this.autoFetch();
  }

  /** Check every minute, and when the window comes back (see onActivate). */
  startAutoFetch() {
    const timer = setInterval(() => this.autoFetch(), 60_000);
    return () => clearInterval(timer);
  }

  private async autoFetch() {
    const minutes = this.prefs.autoFetchMinutes;
    if (!minutes || document.hidden || this.autoFetching) return;
    this.autoFetching = true;
    try {
      const open = new Set([this.view, ...this.views].map((v) => v.selectedRepo).filter((r) => r !== null));
      for (const repo of open) {
        if (!this.repos.some((r) => r.path === repo)) continue;
        const wait = this.autoFetchPaused[repo] !== undefined ? AUTO_FETCH_PAUSED_RETRY : minutes * 60_000;
        if (Date.now() - (this.fetchedAt.get(repo) ?? 0) < wait) continue;
        if (this.networkBusy(repo)) continue;
        await this.autoFetchRepo(repo);
        if (!this.prefs.autoFetchMinutes || document.hidden) break;
      }
    } finally {
      this.autoFetching = false;
    }
  }

  /** Whether a fetch, pull or push is running in the repo or one of its worktrees. */
  private networkBusy(repo: string) {
    const places = [repo, ...(this.worktrees[repo] ?? []).map((w) => w.path)];
    // Keys are `<op>:<path>`, or `<op>:<path>#<branch>`; a path may itself contain '#'.
    return Object.keys(this.busy).some((key) => {
      const where = key.slice(key.indexOf(":") + 1);
      return places.some((p) => where === p || where.startsWith(`${p}#`));
    });
  }

  private async autoFetchRepo(repo: string) {
    const key = `fetch:${repo}`;
    const name = this.repoName(repo);
    this.busy[key] = `Fetching ${name}`;
    let timedOut = false;
    const timeout = setTimeout(() => {
      timedOut = true;
      this.cancelNetwork(key);
    }, AUTO_FETCH_TIMEOUT);
    try {
      await api.fetchRepo(repo, key, true);
      this.fetchedAt.set(repo, Date.now());
      this.autoFetchFailures.delete(repo);
      delete this.autoFetchPaused[repo];
      await this.loadPullRequests(repo);
    } catch (e) {
      // Try again at the next interval, not the next minute.
      this.fetchedAt.set(repo, Date.now());
      if (errMsg(e) === "cancelled" && !timedOut) return; // cancelled with the Fetch button
      const failures = (this.autoFetchFailures.get(repo) ?? 0) + 1;
      this.autoFetchFailures.set(repo, failures);
      const msg = timedOut ? "it took too long" : errMsg(e);
      const wasPaused = this.autoFetchPaused[repo] !== undefined;
      if (failures >= AUTO_FETCH_MAX_FAILURES) this.autoFetchPaused[repo] = msg;
      this.showToast(
        wasPaused
          ? `Automatic fetch of ${name} is still failing, so it'll try again in 12 hours: ${msg}`
          : failures >= AUTO_FETCH_MAX_FAILURES
            ? `Automatic fetching of ${name} is paused after ${failures} failures in a row (it'll try again in 12 hours): ${msg}`
            : `Automatic fetch of ${name} failed: ${msg}`,
        10000,
      );
    } finally {
      clearTimeout(timeout);
      delete this.busy[key];
      if (repo === this.view.selectedRepo) await this.view.afterRefsMoved();
      else this.refreshWorktrees(repo, false);
    }
  }

  /** Fetch one remote (in a fork, just `upstream` or just your fork). */
  fetchRemote(repo: string, remote: string) {
    return this.network(
      `fetch:${repo}#remote:${remote}`,
      `Fetching ${remote}`,
      (key) => api.fetchRemote(repo, remote, key),
      repo,
    );
  }

  fetchRemoteBranch(repo: string, branch: string) {
    return this.network(
      `fetch:${repo}#${branch}`,
      `Fetching ${branch}`,
      (key) => api.fetchRemoteBranch(repo, branch, key),
      repo,
    );
  }

  /** A squash whose changes are staged, waiting for its commit message (SquashCommitDialog). */
  squashCommit = $state.raw<{ repo: string; worktree: string; from: string; into: string } | null>(null);

  /** The Pull dialog, when a pull can't fast-forward (see `pull`). */
  pullChoice = $state.raw<{ repo: string; worktree: Worktree; info: PullInfo } | null>(null);

  /**
   * Pull a worktree's branch, as the Pull button and menus do: a fast-forward
   * if it can, otherwise (diverged, or the upstream was rewritten) the Pull
   * dialog, to choose how. What's known from the last fetch decides first;
   * a pull that finds the branch diverged only after fetching opens it too.
   */
  async pull(repo: string, worktree: string, branch: string) {
    const info = await api.pullInfo(worktree, branch).catch(() => null);
    if (info?.ahead && info.behind && this.openPullChoice(repo, worktree, info)) return;
    await this.pullWorktree(repo, worktree, branch);
  }

  private openPullChoice(repo: string, worktree: string, info: PullInfo) {
    const wt = this.worktrees[repo]?.find((w) => w.path === worktree);
    if (wt) this.pullChoice = { repo, worktree: wt, info };
    return !!wt;
  }

  /**
   * Fast-forward-only pull. If uncommitted changes are in the way, a dialog
   * offers to try again with them stashed (`autostash`) and restored after;
   * if it turns out to have diverged, the Pull dialog opens.
   */
  pullWorktree(repo: string, worktree: string, branch: string, autostash = false) {
    return this.network(
      `pull:${worktree}`,
      `Pulling ${branch}`,
      (key) => api.pullWorktree(worktree, autostash, key),
      repo,
      true,
      (msg) => {
        if (msg.startsWith(DIVERGED)) {
          // The pull's fetch has brought the upstream up to date: ask how to pull. If the dialog can't
          // open, say what went wrong after all, as for any other failure.
          const failed = () => this.showToast(`Pulling ${branch} failed: ${msg}`, 8000);
          api
            .pullInfo(worktree, branch)
            .then((info) => (info && this.openPullChoice(repo, worktree, info)) || failed())
            .catch(failed);
          return true;
        }
        if (autostash || !msg.startsWith(LOCAL_CHANGES_IN_THE_WAY)) return false;
        this.confirm = {
          title: `Pull ${branch}?`,
          message:
            "Your uncommitted changes would be overwritten. Stash them, pull, then restore them? " +
            "Any that clash get conflict markers to resolve.",
          items: [],
          confirmLabel: "Stash and pull",
          safe: true,
          run: async () => {
            this.confirm = null;
            await this.pullWorktree(repo, worktree, branch, true);
          },
        };
        return true;
      },
    );
  }

  /** Pull a branch: in its worktree if it has one, else fast-forward in place. */
  pullBranch(repo: string, branch: string) {
    const wt = this.worktrees[repo]?.find((w) => w.branch === branch);
    if (wt) return this.pull(repo, wt.path, branch);
    const main = this.mainWorktree(repo);
    return this.network(
      `pull:${repo}#${branch}`,
      `Pulling ${branch}`,
      (key) => api.updateBranch(main?.path ?? repo, branch, key),
      repo,
    );
  }

  /**
   * Make `branch` pull from another remote's copy of it (in a fork, the
   * project's `upstream/main` instead of your fork's `origin/main`, or back),
   * after confirming. Pushes still go where they did.
   */
  trackRemote(repo: string, branch: string, current: string, target: OtherCopy) {
    this.confirm = {
      title: `Pull ${branch} from ${target.name}?`,
      message: msg`Local branch ${code(branch)} currently pulls from ${code(current)}. Switch it to ${code(target.name)}? Push isn't affected, and you can switch back the same way.`,
      items: [],
      confirmLabel: `Track ${target.name}`,
      safe: true,
      run: async () => {
        // An error stays in the dialog.
        const done = await api.trackRemote(repo, branch, target.remote);
        this.confirm = null;
        this.showToast(done, 5000);
        if (repo === this.view.selectedRepo) {
          await this.view.loadPullInfo();
          this.view.loadBranches();
        }
      },
    };
  }

  /**
   * The push under way, as "Pushing <branch>", or null. One push at a time: the backend keeps one to cancel, so a
   * second would leave the first's Cancel stopping the wrong one.
   */
  private runningPush(): string | null {
    const key = Object.keys(this.busy).find((k) => k.startsWith("push:"));
    return key ? this.busy[key] : null;
  }

  /** Push a branch (errors are thrown so the push dialog can show them). */
  async pushBranch(
    repo: string,
    branch: string,
    remote: string | null,
    ownName: boolean | null,
    forceWithLease: boolean,
    noVerify: boolean,
    tags: string[] = [],
  ): Promise<string> {
    const running = this.runningPush();
    if (running) throw new Error(`${running} is still under way: wait for it to finish`);
    const key = `push:${repo}#${branch}`;
    this.busy[key] = `Pushing ${branch}`;
    try {
      // Output streams as `push-progress` events tagged with this key.
      return await api.pushBranch(repo, branch, remote, ownName, forceWithLease, noVerify, tags, key);
    } finally {
      delete this.busy[key];
      if (repo === this.view.selectedRepo) await this.view.afterRefsMoved();
    }
  }

  /**
   * Push a branch at once, as the push dialog would with nothing changed (⌘-click on Push). False if the dialog
   * should open instead: there's a choice to make (the remote has commits the branch doesn't), or where it
   * would go can't be read, which the dialog explains.
   */
  async pushNow(repo: string, branch: string): Promise<boolean> {
    // Checked again after reading where it goes, in case a push started meanwhile.
    const refuse = () => {
      const running = this.runningPush();
      if (running) this.showToast(`${running} is still under way: wait for it to finish`, 4000);
      return !!running;
    };
    if (refuse()) return true;
    const i = await api.pushInfo(repo, branch).catch(() => null);
    if (!i || i.behind > 0) return false;
    if (refuse()) return true;
    await this.network(
      `push:${repo}#${branch}`,
      `Pushing ${branch}`,
      (key) => api.pushBranch(repo, branch, i.remote, i.ownName, false, false, i.tags, key),
      repo,
    );
    return true;
  }

  /** Rename a local branch, keeping any view of it pointed at the new name. */
  async renameBranch(repo: string, old: string, newName: string, unsetUpstream: boolean) {
    await api.renameBranch(repo, old, newName, unsetUpstream);
    for (const t of this.views) t.branchRenamed(repo, old, newName);
    const v = this.view;
    await this.refreshWorktrees(repo, false);
    if (repo === v.selectedRepo) {
      v.loadBranches();
      await v.reloadLog(true);
    }
    this.showToast(`Renamed ${old} → ${newName}`);
  }

  /** Make a new branch at `start` (the worktree's HEAD if null), optionally switching the worktree to it. */
  async createBranch(repo: string, worktree: string, name: string, start: string | null, doSwitch: boolean) {
    await api.createBranch(worktree, name, start, doSwitch);
    const v = this.view;
    if (doSwitch) {
      await this.refreshWorktrees(repo, false);
      if (worktree === v.selectedWorktree && !v.viewRef) await v.reloadLog();
    }
    if (repo === v.selectedRepo) v.loadBranches();
    this.showToast(doSwitch ? `Created and switched to ${name}` : `Created branch ${name}`);
  }

  /** Switch a worktree to another (or a new) branch. */
  async switchBranch(repo: string, worktree: string, branch: string | null, create: string | null) {
    await api.switchBranch(worktree, branch, create);
    await this.refreshWorktrees(repo, false);
    const v = this.view;
    if (worktree === v.selectedWorktree && !v.viewRef) await v.reloadLog();
    if (repo === v.selectedRepo) v.loadBranches();
    const now = this.worktrees[repo]?.find((w) => w.path === worktree)?.branch;
    this.showToast(`Switched to ${now ?? create ?? branch}`);
  }

  // ---------------------------------------------------------------------------
  // Live updates (see src-tauri/src/watcher.rs)
  // ---------------------------------------------------------------------------

  private watchedKey = "";
  /** False if the OS couldn't watch working files (only git dirs are live). */
  liveFiles = $state(true);
  private pending = new Map<string, { git: boolean; files: boolean }>();
  /** The flush in progress, which callers wait on (see flush()). */
  private flushing: Promise<void> | null = null;

  /** (Re)start watching the view's repo's worktrees if the set changed. */
  ensureWatch() {
    const repo = this.view.selectedRepo;
    if (!repo) return;
    const paths = (this.worktrees[repo] ?? [])
      .filter(usable)
      .map((w) => w.path)
      .sort();
    const key = [repo, ...paths].join("\n");
    if (key === this.watchedKey) return;
    this.watchedKey = key;
    api
      .watchRepo(repo, paths)
      .then((warning) => {
        // A newer watch replaced this one while it started: its result counts.
        if (key !== this.watchedKey) return;
        this.liveFiles = !warning;
        if (warning) this.showToast(warning, 6000);
      })
      .catch(() => key === this.watchedKey && (this.liveFiles = false));
  }

  /** A debounced change from the watcher. Applied now if the window is visible. */
  onFsChange(c: { worktree: string; git: boolean; files: boolean; config?: boolean }) {
    // Remotes may have been edited outside the app (`git remote set-url`).
    if (c.config && this.view.selectedRepo) this.recheckWebs(this.view.selectedRepo);
    this.queue(c.worktree, c);
    if (document.visibilityState !== "hidden") this.flush();
  }

  /**
   * The app itself changed a worktree (a commit, a revert): apply it now,
   * as if the watcher had reported it. "" stands for the whole repo.
   */
  async changed(worktree: string, c: { git: boolean; files: boolean }) {
    this.queue(worktree, c);
    await this.flush();
  }

  private queue(worktree: string, c: { git: boolean; files: boolean }) {
    const prev = this.pending.get(worktree) ?? { git: false, files: false };
    this.pending.set(worktree, { git: prev.git || c.git, files: prev.files || c.files });
  }

  /**
   * Apply queued changes, one batch at a time. While a flush is running,
   * this returns that one: its loop also applies anything queued meanwhile,
   * so `await changed(...)` returns only once that change is applied.
   */
  flush(): Promise<void> {
    if (this.flushing) return this.flushing;
    const drain = async () => {
      while (this.pending.size) {
        const batch = new Map(this.pending);
        this.pending.clear();
        await this.applyChanges(batch);
      }
    };
    // Cleared in a .finally, which always runs after this assignment (even
    // when nothing is pending and drain() finishes at once).
    const running = drain().finally(() => (this.flushing = null));
    this.flushing = running;
    return running;
  }

  private async applyChanges(batch: Map<string, { git: boolean; files: boolean }>) {
    const v = this.view;
    const sel = v.selectedWorktree;
    for (const [wt, c] of batch) {
      if (wt && wt !== sel && (c.files || c.git)) this.recount(wt);
    }
    if (!sel) return;
    const mine = batch.get(sel);
    if (batch.get("")?.git || mine?.git) await v.refresh();
    else if (mine?.files) await v.refreshFiles();
  }

  /**
   * Re-read everything (View › Refresh). Live file watching normally makes
   * this unnecessary; it's the fallback for network drives or anything stuck,
   * so it also restarts the watcher.
   */
  async refreshEverything() {
    this.watchedKey = "";
    await this.reloadRepos();
    await Promise.all(this.repos.map((r) => this.refreshWorktrees(r.path)));
    const v = this.view;
    if (v.selectedWorktree) {
      await this.recount(v.selectedWorktree);
      await v.reloadLog(true);
      v.afterFilesChanged();
    }
    this.showToast("Refreshed");
  }

  /** Window became visible/focused: catch up on queued changes, and on fetching. */
  async onActivate() {
    this.recountOtherRepos();
    this.autoFetch();
    if (this.pending.size) await this.flush();
    else if (!this.liveFiles) await this.view.refreshFiles();
  }

  /**
   * Only the selected repo is watched, so the other repos' badges go stale
   * when they change behind the app's back (a commit from a terminal, say).
   * Re-count them when the app comes back to the front, at most every 30s;
   * the counts queue behind the status limit, so a long list doesn't swamp git.
   */
  private lastOtherRecount = 0;
  private recountOtherRepos() {
    const now = Date.now();
    if (now - this.lastOtherRecount < 30_000) return;
    this.lastOtherRecount = now;
    for (const [repo, wts] of Object.entries(this.worktrees)) {
      if (repo === this.view.selectedRepo) continue;
      for (const wt of wts.filter(usable)) this.recount(wt.path);
    }
  }
}

export const store = new Store();
