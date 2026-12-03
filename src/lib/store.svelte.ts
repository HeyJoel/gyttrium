import { api } from "./api";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { setTheme } from "@tauri-apps/api/app";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { buildFileRows, buildGroupedRows, type FileRow } from "./filetree";
import { compileGlobs, DEFAULT_TEST_PATTERNS } from "./globs";
import { DEFAULT_WORKTREE_PATTERN } from "./worktreePath";
import {
  EMPTY_TREE,
  SINCE,
  WORKTREE,
  type AppPreset,
  type BranchInfo,
  type BranchRef,
  type Commit,
  type CommitDetails,
  type Comparison,
  type FileChange,
  type FilePair,
  type RepoInfo,
  type WatchedRoot,
  type RebaseState,
  type Tag,
  type Worktree,
} from "./types";

const PAGE_SIZE = 500;

export const DEFAULT_PREFS = {
  uiScale: 1,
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
  /** Header bar colour: graphite | purple | teal | blue | amber. */
  barColor: "graphite",
  /** Worktree activity dot: "active" within this many hours… */
  activeHours: 24,
  /** …and "recent" within this many days. */
  recentDays: 3,
  /** Branches section: hide branches merged into the default branch. */
  branchHideMerged: true,
  /** Branches section: hide branches with no commits for branchStaleMonths. */
  branchHideStale: true,
  branchStaleMonths: 3,
};

export type Theme = "system" | "light" | "dark";

/**
 * Set the app's native appearance. The webview's prefers-color-scheme follows
 * it, so app.css, Monaco and the title bar switch along without knowing why.
 */
export function applyTheme(theme: Theme) {
  setTheme(theme === "system" ? null : theme).catch(() => {});
}

/** Header bar colour theme (see app.css). */
export function applyBarColor(color: string) {
  document.documentElement.dataset.bar = color;
}

/** Scale the whole webview (like browser zoom). */
export function applyZoom(scale: number) {
  getCurrentWebview()
    .setZoom(scale)
    .catch(() => {});
}

/**
 * A row in the history list. Commits are split into two sections: those on
 * this worktree's branch, and (collapsed by default, behind a divider) the
 * earlier commits on the base branch it forked from.
 */
export type HistoryRow =
  | { kind: "worktree"; id: typeof WORKTREE; count: number }
  | { kind: "commit"; id: string; commit: Commit; section: "branch" | "base" }
  | { kind: "divider"; id: "DIVIDER" }
  | { kind: "empty-branch"; id: "EMPTY_BRANCH" };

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

export interface DiffOptions {
  sideBySide: boolean;
  ignoreWhitespace: boolean;
  hideUnchanged: boolean;
  /** Wrap long lines: remembered separately for prose (Markdown, text) and code. */
  wrapProse: boolean;
  wrapCode: boolean;
}

const DEFAULT_DIFF_OPTIONS: DiffOptions = {
  sideBySide: true,
  ignoreWhitespace: false,
  hideUnchanged: true,
  wrapProse: true,
  wrapCode: false,
};

/** Files written as paragraphs rather than lines, where wrapping helps. */
const PROSE = /\.(md|markdown|mdx|txt|text|rst|adoc|asciidoc|org)$/i;
export const isProse = (path: string) => PROSE.test(path);

function loadJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? { ...fallback, ...JSON.parse(raw) } : fallback;
  } catch {
    return fallback;
  }
}

function saveJson(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* ignore */
  }
}

function errMsg(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}

export function shortSha(sha: string) {
  return sha.slice(0, 8);
}

const isSelectable = (r: HistoryRow) => r.kind === "commit" || r.kind === "worktree";

/** A worktree git can work in: not a bare repo, and its folder still exists. */
const usable = (w: Worktree) => !w.bare && !w.prunable;

/** A paged list of commits for one rev range, optionally only those matching a search. */
class CommitPager {
  commits = $state.raw<Commit[]>([]);
  hasMore = $state(true);
  loading = $state(false);

  constructor(
    private worktree: string,
    private rev: string,
    /** Topological order: right for a branch's own commits, but slow for a
     *  big repo's whole history (git must walk it all before printing). */
    private topo = true,
    /** Search text; empty for every commit. */
    private query = "",
  ) {}

  async more(isCurrent: () => boolean) {
    if (!this.hasMore || this.loading) return;
    this.loading = true;
    try {
      const skip = this.commits.length;
      const page = this.query
        ? await api.searchLog(this.worktree, this.rev, this.query, skip, PAGE_SIZE, this.topo)
        : await api.getLog(this.worktree, this.rev, skip, PAGE_SIZE, this.topo);
      if (!isCurrent()) return;
      this.commits = [...this.commits, ...page];
      this.hasMore = page.length === PAGE_SIZE;
    } finally {
      this.loading = false;
    }
  }
}

class Store {
  // --- navigation -----------------------------------------------------------
  repos = $state<RepoInfo[]>([]);
  worktrees = $state<Record<string, Worktree[]>>({});
  worktreeErrors = $state<Record<string, string>>({});
  dirty = $state<Record<string, number>>({});
  selectedRepo = $state<string | null>(null);
  selectedWorktree = $state<string | null>(null);

  // --- history --------------------------------------------------------------
  /** User-chosen base branch per worktree path (absent = auto-detect). */
  baseOverrides = $state<Record<string, string>>(loadJson("gw.base", {}));
  branchInfo = $state<BranchInfo | null>(null);
  branch = $state.raw<CommitPager | null>(null);
  baseHistory = $state.raw<CommitPager | null>(null);
  baseExpanded = $state(false);
  logError = $state<string | null>(null);
  /** Search text for the history; when set, only matching commits are listed,
   *  from the base branch's history too. */
  historyFilter = $state("");
  filteringHistory = $derived(this.historyFilter.trim().length > 0);
  /** Selected commits that the search hides, so the diff can stay on them. */
  private heldCommits: Commit[] = [];
  private logToken = 0;

  selection = $state<string[]>([]);
  /** Where a Shift-click range starts. */
  anchor = $state<string | null>(null);
  /** The row the keyboard is on (last clicked / moved to). */
  cursor = $state<string | null>(null);

  // --- changes & diff -------------------------------------------------------
  comparison = $state<Comparison | null>(null);
  details = $state<CommitDetails | null>(null);
  changes = $state.raw<FileChange[]>([]);
  loadingChanges = $state(false);
  changesError = $state<string | null>(null);
  private changesToken = 0;

  // Declared early: derived fields below read it.
  prefs = $state(loadJson("gw.prefs", DEFAULT_PREFS));
  fileView = $state<{ tree: boolean }>(loadJson("gw.files", { tree: true }));
  fileFilter = $state("");
  /** Folder paths the user has collapsed in the tree view. */
  collapsedDirs = $state<Record<string, boolean>>({});

  /** Matches test files per the configured patterns (Settings > Files). */
  isTestPath = $derived(compileGlobs(this.prefs.testPatterns));

  fileRows = $derived<FileRow[]>(
    this.prefs.groupTests
      ? buildGroupedRows(this.changes, this.isTestPath, {
          tree: this.fileView.tree,
          filter: this.fileFilter,
          collapsed: this.collapsedDirs,
        })
      : buildFileRows(this.changes, {
          tree: this.fileView.tree,
          filter: this.fileFilter,
          collapsed: this.collapsedDirs,
        }),
  );
  /** Files in on-screen order (for keyboard navigation and auto-select). */
  visibleFiles = $derived(this.fileRows.flatMap((r) => (r.kind === "file" ? [r.file] : [])));

  selectedFile = $state<FileChange | null>(null);
  /** Multi-selected files in the changed-files list (paths, in click order). */
  fileSel = $state<string[]>([]);
  private fileAnchor: string | null = null;
  pair = $state.raw<FilePair | null>(null);
  /** The path `pair` was loaded for: `selectedFile` moves on before the new pair arrives. */
  pairPath = $state<string | null>(null);
  loadingPair = $state(false);
  pairError = $state<string | null>(null);
  private pairToken = 0;

  // --- preferences ----------------------------------------------------------
  showSettings = $state(false);

  /** Interface size as a webview zoom factor (Monaco is compensated separately). */
  setUiScale(v: number, announce = false) {
    const next = Math.round(Math.max(0.7, Math.min(1.6, v)) * 20) / 20;
    this.prefs.uiScale = next;
    saveJson("gw.prefs", this.prefs);
    applyZoom(next);
    if (announce) this.showToast(`Text size ${Math.round(next * 100)}%`);
  }

  setPref<K extends keyof typeof DEFAULT_PREFS>(key: K, value: (typeof DEFAULT_PREFS)[K]) {
    this.prefs[key] = value;
    saveJson("gw.prefs", this.prefs);
    if (key === "barColor") applyBarColor(value as string);
    if (key === "theme") applyTheme(value as Theme);
  }

  setDiffFontSize(v: number, announce = false) {
    const next = Math.round(Math.max(9, Math.min(24, v)) * 2) / 2;
    this.prefs.diffFontSize = next;
    saveJson("gw.prefs", this.prefs);
    if (announce) this.showToast(`Diff text ${next}px`);
  }

  // --- layout ---------------------------------------------------------------
  layout = $state(
    loadJson<{ sidebarDocked: boolean; historyCollapsed: boolean; middle: "history" | "files" }>("gw.layout", {
      sidebarDocked: true,
      historyCollapsed: false,
      middle: "history",
    }),
  );

  private saveLayout() {
    saveJson("gw.layout", this.layout);
  }

  /** Switch the middle-top pane between commit history and the file browser. */
  setMiddleMode(mode: "history" | "files") {
    this.layout.middle = mode;
    this.saveLayout();
    if (mode === "files") this.loadDirty();
    // Back to history: swap a browser preview for the selection's diff again.
    else if (this.previewPath) {
      this.previewPath = null;
      this.loadChanges(true);
    }
  }

  // --- file browser, path history, revert ----------------------------------
  /** Uncommitted paths of the selected worktree → porcelain status. */
  dirtyMap = $state.raw<Record<string, string>>({});
  /** Bumped whenever working files change, so views can re-read the disk. */
  fsTick = $state(0);
  /** A file previewed from the browser (HEAD vs working copy). */
  previewPath = $state<string | null>(null);
  // --- rebase ---------------------------------------------------------------
  /** The selected worktree's in-progress rebase, if any. */
  rebase = $state.raw<RebaseState | null>(null);

  async loadRebase() {
    const wt = this.selectedWorktree;
    if (!wt || this.viewRef) {
      this.rebase = null;
      return;
    }
    const st = await api.rebaseState(wt).catch(() => null);
    if (wt === this.selectedWorktree) this.rebase = st;
  }

  /** After any rebase step: refresh history, files and the rebase banner. */
  async afterRebase(result: "done" | "stopped" | null) {
    const repo = this.selectedRepo;
    if (repo) await this.refreshWorktrees(repo, false);
    await this.loadRebase();
    await this.reloadLog(true);
    if (result === "done") this.showToast("Rebase complete");
  }

  async rebaseContinue(key: string) {
    const wt = this.selectedWorktree!;
    const r = await api.rebaseContinue(wt, key);
    await this.afterRebase(r);
    return r;
  }

  async rebaseSkip() {
    const r = await api.rebaseSkip(this.selectedWorktree!);
    await this.afterRebase(r);
  }

  async rebaseAbort() {
    await api.rebaseAbort(this.selectedWorktree!);
    await this.afterRebase(null);
    this.showToast("Rebase aborted");
  }

  /** Open the blame window for this (repo-relative) file. */
  blameTarget = $state<string | null>(null);
  /** Open the history modal for this path. */
  historyTarget = $state<{ path: string; isDir: boolean } | null>(null);
  /** A pending confirmation (e.g. revert). */
  confirm = $state<{
    title: string;
    message: string;
    items: string[];
    confirmLabel: string;
    /** Text of the dismiss button; "Cancel" by default. */
    cancelLabel?: string;
    /** Show the main button in the normal colour rather than as destructive. */
    safe?: boolean;
    /** An optional checkbox (e.g. "also delete from the remote"). */
    option?: { label: string; get: () => boolean; set: (v: boolean) => void };
    run: () => Promise<void>;
  } | null>(null);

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
    this.confirm = {
      title: `Gyttrium ${u.version} is available`,
      message: `You have ${u.currentVersion}. The update downloads and installs, then Gyttrium restarts.`,
      items: [],
      confirmLabel: "Install and restart",
      cancelLabel: "Later",
      safe: true,
      run: async () => {
        this.updateBusy = true;
        try {
          await u.downloadAndInstall();
        } finally {
          this.updateBusy = false;
        }
        await relaunch();
      },
    };
  }

  // --- committing (Uncommitted changes view) --------------------------------
  /** Which uncommitted files are ticked for the next commit. */
  commitChecked = $state<Record<string, boolean>>({});
  /** Draft commit messages per worktree (kept while you look elsewhere). */
  commitDrafts = $state<Record<string, string>>({});
  commitAmend = $state(false);
  committing = $state(false);

  isUncommittedView = $derived(this.selection.length === 1 && this.selection[0] === WORKTREE);

  /** Tick new files by default except untracked ones (like TortoiseGit). */
  private applyCommitDefaults() {
    for (const f of this.changes) {
      if (!(f.path in this.commitChecked)) this.commitChecked[f.path] = f.status !== "?";
    }
  }

  setChecked(paths: string[], value: boolean) {
    for (const p of paths) this.commitChecked[p] = value;
  }

  /** Prefill the message from HEAD when switching amend on. */
  async setAmend(on: boolean) {
    this.commitAmend = on;
    const wt = this.selectedWorktree;
    const head = this.currentWorktree?.head;
    if (on && wt && head && !(this.commitDrafts[wt] ?? "").trim()) {
      const d = await api.getCommitDetails(wt, head).catch(() => null);
      if (d && this.selectedWorktree === wt) this.commitDrafts[wt] = d.message;
    }
  }

  async commit() {
    const wt = this.selectedWorktree;
    if (!wt || this.committing) return;
    const message = this.commitDrafts[wt] ?? "";
    const picked = this.changes.filter((f) => this.commitChecked[f.path]);
    // Include a rename's old path so its deletion is committed too.
    const paths = [...new Set(picked.flatMap((f) => (f.oldPath ? [f.path, f.oldPath] : [f.path])))];
    this.committing = true;
    try {
      const sha = await api.commitPaths(wt, message, paths, this.commitAmend);
      this.showToast(`${this.commitAmend ? "Amended" : "Committed"} ${shortSha(sha)}`);
      delete this.commitDrafts[wt];
      for (const f of picked) delete this.commitChecked[f.path];
      this.commitAmend = false;
      this.pending.set(wt, { git: true, files: true });
      await this.flush();
    } finally {
      this.committing = false;
    }
  }

  /** Load per-file uncommitted state; returns (and records) the count. */
  async loadDirty(): Promise<number> {
    const wt = this.selectedWorktree;
    if (!wt) return 0;
    const list = await this.limitStatus(() => api.dirtyPaths(wt)).catch(() => null);
    if (!list || wt !== this.selectedWorktree) return this.dirty[wt] ?? 0;
    const map: Record<string, string> = {};
    for (const d of list) map[d.path] = d.status;
    this.dirtyMap = map;
    this.dirty[wt] = list.length;
    return list.length;
  }

  /** Show a file from the browser: its working copy against HEAD. */
  async previewFile(path: string) {
    const st = this.dirtyMap[path];
    const status = !st ? "" : st.includes("?") ? "?" : st.trim()[0];
    this.previewPath = path;
    const file: FileChange = { path, oldPath: null, status, additions: null, deletions: null, binary: false };
    await this.loadPair(file, { base: "HEAD", target: WORKTREE, label: "Working copy" });
  }

  absolutePath(rel: string) {
    const wt = this.selectedWorktree ?? "";
    const sep = wt.includes("\\") ? "\\" : "/";
    return rel ? `${wt}${sep}${rel.split("/").join(sep)}` : wt;
  }

  /** Ask, then discard uncommitted changes to these paths. */
  requestRevert(paths: string[], label: string) {
    this.confirm = {
      title: "Revert uncommitted changes?",
      message:
        "Changes are discarded and files go back to their last committed state. New files are moved to the Trash.",
      items: [label],
      confirmLabel: "Revert",
      run: async () => {
        const wt = this.selectedWorktree;
        if (!wt) return;
        const n = await api.revertPaths(wt, paths);
        this.confirm = null;
        this.showToast(n ? `Reverted ${n} file${n === 1 ? "" : "s"}` : "Nothing to revert");
        this.pending.set(wt, { git: true, files: true });
        await this.flush();
      },
    };
  }

  toggleSidebar() {
    this.layout.sidebarDocked = !this.layout.sidebarDocked;
    this.saveLayout();
  }

  /**
   * Review mode: hide the sidebar and collapse the commit list so the
   * changed files and the diff get the whole window. Toggling it off
   * restores whatever layout you had before.
   *
   * It's read from the layout rather than kept as a flag, and the layout to
   * go back to is saved with it, so it still toggles off after a restart or
   * reload (the collapsed layout itself is saved).
   */
  reviewMode = $derived(!this.layout.sidebarDocked && this.layout.historyCollapsed);
  toggleReviewMode() {
    const entering = !this.reviewMode;
    if (entering) {
      saveJson("gw.beforeReview", {
        sidebarDocked: this.layout.sidebarDocked,
        historyCollapsed: this.layout.historyCollapsed,
      });
      this.layout.sidebarDocked = false;
      this.layout.historyCollapsed = true;
    } else {
      let prev = loadJson("gw.beforeReview", { sidebarDocked: true, historyCollapsed: false });
      // Saved from the review layout itself: fall back to showing everything.
      if (!prev.sidebarDocked && prev.historyCollapsed) prev = { sidebarDocked: true, historyCollapsed: false };
      this.layout.sidebarDocked = prev.sidebarDocked;
      this.layout.historyCollapsed = prev.historyCollapsed;
    }
    this.saveLayout();
    this.showToast(entering ? "Review mode on" : "Review mode off");
  }

  toggleHistoryCollapsed() {
    this.layout.historyCollapsed = !this.layout.historyCollapsed;
    this.saveLayout();
  }

  toast = $state<string | null>(null);
  private toastTimer: ReturnType<typeof setTimeout> | undefined;
  showToast(msg: string, ms = 1600) {
    this.toast = msg;
    clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => (this.toast = null), ms);
  }

  historyOptions = $state<HistoryOptions>(loadJson("gw.history", DEFAULT_HISTORY_OPTIONS));
  userEmail = $state<string | null>(null);

  setHistoryOption<K extends keyof HistoryOptions>(key: K, value: HistoryOptions[K]) {
    this.historyOptions[key] = value;
    saveJson("gw.history", this.historyOptions);
  }

  resetHistoryOptions() {
    this.historyOptions = { ...DEFAULT_HISTORY_OPTIONS };
    saveJson("gw.history", this.historyOptions);
  }

  diffOptions = $state<DiffOptions>({ ...DEFAULT_DIFF_OPTIONS, ...loadJson("gw.diff", {}) });

  get currentWorktree(): Worktree | null {
    if (!this.selectedRepo || !this.selectedWorktree) return null;
    return this.worktrees[this.selectedRepo]?.find((w) => w.path === this.selectedWorktree) ?? null;
  }

  /** A repo's main worktree (its original checkout), else its first one. */
  private mainWorktree(repo: string | null): Worktree | undefined {
    const wts = this.worktrees[repo ?? ""] ?? [];
    return wts.find((w) => w.isMain) ?? wts[0];
  }

  /** True when this worktree's branch is compared against a base branch. */
  hasBase = $derived(!!this.branchInfo?.mergeBase && !this.branchInfo.onBase);

  /** Display name of the base branch, e.g. "main" or "origin/main". */
  baseName = $derived(this.branchInfo?.base ?? "main");

  /**
   * A branch being explored without a worktree (e.g. "origin/feature-x").
   * The main worktree is used to run git, but nothing reads its files.
   */
  viewRef = $state<string | null>(null);
  /** The revision the history is of: the explored branch, else HEAD. */
  headRev = $derived(this.viewRef ?? "HEAD");
  /** Key for per-view settings (base branch overrides). */
  viewKey = $derived(this.viewRef ? `${this.selectedRepo}#${this.viewRef}` : (this.selectedWorktree ?? ""));
  /** Branch name shown in headers. */
  viewName = $derived(this.viewRef ?? this.currentWorktreeBranch());
  private currentWorktreeBranch() {
    const wt = this.currentWorktree;
    return wt ? (wt.branch ?? `detached @ ${wt.head?.slice(0, 7)}`) : null;
  }

  dirtyCount = $derived(this.selectedWorktree && !this.viewRef ? (this.dirty[this.selectedWorktree] ?? 0) : 0);

  /** Branches of the selected repo (for the Branches sidebar section). */
  branchRefs = $state.raw<BranchRef[]>([]);
  async loadBranches() {
    const repo = this.selectedRepo;
    const main = this.mainWorktree(repo);
    if (!repo || !main) return;
    const [refs, tags] = await Promise.all([
      api.listBranchRefs(main.path).catch(() => []),
      api.listTags(main.path).catch(() => [] as Tag[]),
    ]);
    if (repo === this.selectedRepo) {
      this.branchRefs = refs;
      this.tags = tags;
    }
  }

  // --- tags ------------------------------------------------------------------
  tags = $state.raw<Tag[]>([]);

  /**
   * The next patch version after the highest `1.2.3` / `v1.2.3` tag, keeping
   * its `v` prefix (or null if there are none). Pre-release and other tags are
   * ignored. Reads the tag list, not history, so it's cheap at any size.
   */
  nextVersionTag(): string | null {
    let best: { prefix: string; v: number[] } | null = null;
    for (const t of this.tags) {
      const m = /^([vV]?)(\d+)\.(\d+)\.(\d+)$/.exec(t.name);
      if (!m) continue;
      const v = [+m[2], +m[3], +m[4]];
      const cmp = best ? v[0] - best.v[0] || v[1] - best.v[1] || v[2] - best.v[2] : 1;
      if (cmp > 0) best = { prefix: m[1], v };
    }
    return best ? `${best.prefix}${best.v[0]}.${best.v[1]}.${best.v[2] + 1}` : null;
  }

  /** Labels changed but HEAD didn't, so a normal refresh wouldn't redraw them. */
  private async afterTagChange() {
    await Promise.all([this.reloadLog(true), this.loadBranches()]);
  }

  async createTag(sha: string, name: string, message: string) {
    await api.createTag(this.selectedWorktree!, name.trim(), sha, message);
    this.showToast(`Tagged ${shortSha(sha)} as ${name.trim()}`);
    await this.afterTagChange();
  }

  /**
   * Push a tag. If its commit isn't on any branch on the remote yet, ask
   * first, offering to push the current branch along with it.
   */
  async pushTag(name: string) {
    const repo = this.selectedRepo!;
    const info = await api.tagPushInfo(this.selectedWorktree!, name).catch(() => null);
    if (!info || info.onRemote) return this.pushTagOnly(name);
    const branch = info.branch;
    const withBranch = { value: !!branch };
    this.confirm = {
      title: `Push tag ${name}?`,
      message:
        `Its commit isn't on any branch on ${info.remote} yet. Pushing the tag uploads the commit, but no branch ` +
        (branch ? `there will contain it until you push ${branch}.` : "there will contain it."),
      items: [name],
      confirmLabel: "Push",
      safe: true,
      option: branch
        ? { label: `Push ${branch} too`, get: () => withBranch.value, set: (v) => (withBranch.value = v) }
        : undefined,
      run: async () => {
        if (branch && withBranch.value) {
          const out = await this.pushBranch(repo, branch, false, false, [name]);
          this.confirm = null;
          this.showToast(`Pushing ${branch}: ${out}`, 3500);
        } else {
          this.confirm = null;
          await this.pushTagOnly(name);
        }
      },
    };
  }

  private pushTagOnly(name: string) {
    const repo = this.selectedRepo!;
    return this.network(
      `tag:${name}`,
      `Pushing tag ${name}`,
      async () => `pushed to ${await api.pushTag(this.selectedWorktree!, name)}`,
      repo,
    );
  }

  async requestDeleteTag(name: string) {
    const remote = await api.tagRemote(this.selectedWorktree!).catch(() => null);
    const remoteToo = { value: false };
    this.confirm = {
      title: `Delete tag ${name}?`,
      message: "Removes the tag from this repository. The commit it points at isn't affected.",
      items: [name],
      confirmLabel: "Delete tag",
      option: remote
        ? { label: `Also delete it from ${remote}`, get: () => remoteToo.value, set: (v) => (remoteToo.value = v) }
        : undefined,
      run: async () => {
        await api.deleteTag(this.selectedWorktree!, name, remoteToo.value);
        this.confirm = null;
        this.showToast(remoteToo.value ? `Deleted ${name} here and on ${remote}` : `Deleted tag ${name}`);
        await this.afterTagChange();
      },
    };
  }

  /** Explore a branch's history without a worktree. */
  async selectBranch(repo: string, ref: string) {
    const wts = this.worktrees[repo] ?? [];
    // A branch already checked out somewhere: just open that worktree.
    const checkedOut = wts.find((w) => w.branch === ref);
    if (checkedOut) return this.selectWorktree(repo, checkedOut.path);
    const main = this.mainWorktree(repo);
    if (!main) return;
    this.selectedRepo = repo;
    this.selectedWorktree = main.path;
    this.viewRef = ref;
    this.baseExpanded = false;
    this.previewPath = null;
    this.commitChecked = {};
    this.ensureWatch();
    await this.reloadLog();
  }

  rows = $derived.by<HistoryRow[]>(() => {
    const out: HistoryRow[] = [];
    const filtering = this.filteringHistory;
    if (this.dirtyCount > 0 && !filtering) out.push({ kind: "worktree", id: WORKTREE, count: this.dirtyCount });
    for (const c of this.branch?.commits ?? []) {
      out.push({ kind: "commit", id: c.sha, commit: c, section: "branch" });
    }
    if (this.hasBase) {
      if (this.branch && !this.branch.hasMore && !this.branch.commits.length) {
        out.push({ kind: "empty-branch", id: "EMPTY_BRANCH" });
      }
      out.push({ kind: "divider", id: "DIVIDER" });
      if (this.baseExpanded || filtering) {
        for (const c of this.baseHistory?.commits ?? []) {
          out.push({ kind: "commit", id: c.sha, commit: c, section: "base" });
        }
      }
    }
    return out;
  });

  /** Ids in keyboard-navigation order: the "since" entry, then list rows. */
  private navIds = $derived.by(() => {
    const ids: string[] = this.hasBase ? [SINCE] : [];
    for (const r of this.rows) if (isSelectable(r)) ids.push(r.id);
    return ids;
  });

  loadingLog = $derived(!!(this.branch?.loading || this.baseHistory?.loading));
  hasMore = $derived(!!(this.branch?.hasMore || (this.hasBase && this.showBase && this.baseHistory?.hasMore)));
  /** Whether the base branch's commits are listed (always, while searching). */
  private get showBase() {
    return this.baseExpanded || this.filteringHistory;
  }

  // ---------------------------------------------------------------------------
  // Repos & worktrees
  // ---------------------------------------------------------------------------

  roots = $state<WatchedRoot[]>([]);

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

  async openEditor(path: string) {
    const custom = this.prefs.editor === "custom" ? this.prefs.editorCustom : "";
    await api
      .openEditor(path, this.prefs.editor === "custom" ? "vscode" : this.prefs.editor, custom)
      .catch((e) => this.showToast(`Couldn't open ${this.editorName}: ${errMsg(e)}`, 5000));
  }

  async openTerminal(path: string) {
    const custom = this.prefs.terminal === "custom" ? this.prefs.terminalCustom : "";
    try {
      await api.openTerminal(path, this.prefs.terminal === "custom" ? "default" : this.prefs.terminal, custom);
    } catch (e) {
      this.showToast(`Couldn't open terminal: ${errMsg(e)}`, 5000);
    }
  }

  /** Re-read the repo list (e.g. a watched folder gained or lost a repo). */
  async reloadRepos() {
    const [repos, roots] = await Promise.all([api.listRepos(), api.listRoots()]);
    const known = new Set(this.repos.map((r) => r.path));
    this.repos = repos;
    this.roots = roots;
    for (const r of repos) if (!known.has(r.path)) this.refreshWorktrees(r.path);
    if (this.selectedRepo && !repos.some((r) => r.path === this.selectedRepo)) {
      this.selectedRepo = null;
      this.selectedWorktree = null;
      this.sidebarPanel = "repos";
      this.clearHistory();
    }
  }

  // --- network operations (fetch / pull) -------------------------------------
  /** Operations in progress, keyed by repo/worktree/branch, with a label. */
  busy = $state<Record<string, string>>({});

  private async network(key: string, label: string, run: () => Promise<string>, repo: string) {
    if (this.busy[key]) return;
    this.busy[key] = label;
    this.showToast(`${label}…`, 60000);
    try {
      const out = await run();
      // git's own summary can be long; the first meaningful line is enough.
      const line = out.split("\n").find((l) => l.trim() && !l.startsWith("Fetching")) ?? out;
      this.showToast(`${label}: ${line.length > 120 ? line.slice(0, 117) + "…" : line}`, 3500);
    } catch (e) {
      this.showToast(`${label} failed: ${errMsg(e)}`, 8000);
    } finally {
      delete this.busy[key];
      if (repo === this.selectedRepo) await this.afterRefsMoved();
      else this.refreshWorktrees(repo);
    }
  }

  /**
   * A fetch, pull or push changed the selected repo's refs: refresh now. The
   * watcher would pick the change up too; this makes it immediate.
   */
  private async afterRefsMoved() {
    this.pending.set("", { git: true, files: false });
    await this.flush();
    this.loadBranches();
  }

  fetchRepo(repo: string) {
    const name = this.repos.find((r) => r.path === repo)?.name ?? "repo";
    return this.network(`fetch:${repo}`, `Fetching ${name}`, () => api.fetchRepo(repo), repo);
  }

  pullWorktree(repo: string, worktree: string, branch: string) {
    return this.network(`pull:${worktree}`, `Pulling ${branch}`, () => api.pullWorktree(worktree), repo);
  }

  /** Pull a branch: in its worktree if it has one, else fast-forward in place. */
  pullBranch(repo: string, branch: string) {
    const wt = this.worktrees[repo]?.find((w) => w.branch === branch);
    if (wt) return this.pullWorktree(repo, wt.path, branch);
    const main = this.mainWorktree(repo);
    return this.network(
      `pull:${repo}#${branch}`,
      `Pulling ${branch}`,
      () => api.updateBranch(main?.path ?? repo, branch),
      repo,
    );
  }

  /** Push a branch (errors are thrown so the push dialog can show them). */
  async pushBranch(
    repo: string,
    branch: string,
    forceWithLease: boolean,
    noVerify: boolean,
    tags: string[] = [],
  ): Promise<string> {
    const key = `push:${repo}#${branch}`;
    this.busy[key] = `Pushing ${branch}`;
    try {
      // Output streams as `push-progress` events tagged with this key.
      return await api.pushBranch(repo, branch, forceWithLease, noVerify, tags, key);
    } finally {
      delete this.busy[key];
      if (repo === this.selectedRepo) await this.afterRefsMoved();
    }
  }

  /** Rename a local branch, keeping any view of it pointed at the new name. */
  async renameBranch(repo: string, old: string, newName: string, unsetUpstream: boolean) {
    await api.renameBranch(repo, old, newName, unsetUpstream);
    if (this.selectedRepo === repo && this.viewRef === old) {
      const oldKey = this.viewKey;
      this.viewRef = newName;
      if (this.baseOverrides[oldKey]) {
        this.baseOverrides[this.viewKey] = this.baseOverrides[oldKey];
        delete this.baseOverrides[oldKey];
        saveJson("gw.base", this.baseOverrides);
      }
    }
    await this.refreshWorktrees(repo, false);
    if (repo === this.selectedRepo) {
      this.loadBranches();
      await this.reloadLog(true);
    }
    this.showToast(`Renamed ${old} → ${newName}`);
  }

  /** Make a new branch at `start` (the worktree's HEAD if null), optionally switching the worktree to it. */
  async createBranch(repo: string, worktree: string, name: string, start: string | null, doSwitch: boolean) {
    await api.createBranch(worktree, name, start, doSwitch);
    if (doSwitch) {
      await this.refreshWorktrees(repo, false);
      if (worktree === this.selectedWorktree && !this.viewRef) await this.reloadLog();
    }
    if (repo === this.selectedRepo) this.loadBranches();
    this.showToast(doSwitch ? `Created and switched to ${name}` : `Created branch ${name}`);
  }

  /**
   * Delete a local branch, after confirming. Unmerged branches are allowed
   * (git's -D), so the message says whether any commits would be left off
   * every branch. If it tracks a remote branch, that can go too.
   */
  async requestDeleteBranch(name: string) {
    const repo = this.selectedRepo!;
    const ref = this.branchRefs.find((r) => !r.remote && r.name === name);
    const base = this.branchRefs.find((r) => r.isDefault)?.name ?? "the default branch";
    const info = await api.pushInfo(repo, name).catch(() => null);
    const upstream = info?.hasUpstream ? `${info.remote}/${info.remoteBranch}` : null;
    const remoteToo = { value: false };
    this.confirm = {
      title: `Delete branch ${name}?`,
      message: ref?.isDefault
        ? "This is the repository's default branch."
        : ref?.merged
          ? `It's merged into ${base}, so no commits are lost.`
          : `It isn't merged into ${base}. Commits that are only on this branch won't be on any branch any more` +
            (upstream ? ` (unless they're on ${upstream}).` : "."),
      items: [name],
      confirmLabel: "Delete branch",
      option: upstream
        ? { label: `Also delete ${upstream}`, get: () => remoteToo.value, set: (v) => (remoteToo.value = v) }
        : undefined,
      run: async () => {
        await api.deleteBranch(repo, name, remoteToo.value);
        this.confirm = null;
        this.showToast(remoteToo.value ? `Deleted ${name} and ${upstream}` : `Deleted branch ${name}`);
        await this.afterBranchDeleted(repo, [name, ...(remoteToo.value && upstream ? [upstream] : [])]);
      },
    };
  }

  /** Delete a branch from its remote (`origin/feature`), after confirming. */
  requestDeleteRemoteBranch(name: string) {
    const repo = this.selectedRepo!;
    this.confirm = {
      title: `Delete ${name}?`,
      message: "Deletes the branch on the remote, for everyone who uses it. Local branches aren't affected.",
      items: [name],
      confirmLabel: "Delete from remote",
      run: async () => {
        await api.deleteRemoteBranch(repo, name);
        this.confirm = null;
        this.showToast(`Deleted ${name}`);
        await this.afterBranchDeleted(repo, [name]);
      },
    };
  }

  /** After deleting branches: stop viewing one that's gone, and refresh. */
  private async afterBranchDeleted(repo: string, names: string[]) {
    if (repo !== this.selectedRepo) return;
    if (this.viewRef && names.includes(this.viewRef) && this.selectedWorktree) {
      await this.selectWorktree(repo, this.selectedWorktree);
    } else {
      await this.reloadLog(true);
    }
    this.loadBranches();
  }

  /** Switch a worktree to another (or a new) branch. */
  async switchBranch(repo: string, worktree: string, branch: string | null, create: string | null) {
    await api.switchBranch(worktree, branch, create);
    await this.refreshWorktrees(repo, false);
    if (worktree === this.selectedWorktree && !this.viewRef) await this.reloadLog();
    if (repo === this.selectedRepo) this.loadBranches();
    const now = this.worktrees[repo]?.find((w) => w.path === worktree)?.branch;
    this.showToast(`Switched to ${now ?? create ?? branch}`);
  }

  fetchRemoteBranch(repo: string, branch: string) {
    return this.network(
      `fetch:${repo}#${branch}`,
      `Fetching ${branch}`,
      () => api.fetchRemoteBranch(repo, branch),
      repo,
    );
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
    const last = loadJson<{ repo?: string; worktree?: string }>("gw.last", {});
    await Promise.all(this.repos.map((r) => this.refreshWorktrees(r.path)));
    const repo = this.repos.find((r) => r.path === last.repo) ?? this.repos[0];
    if (repo) {
      const wts = this.worktrees[repo.path] ?? [];
      const wt = wts.find((w) => w.path === last.worktree) ?? wts[0];
      if (wt) await this.selectWorktree(repo.path, wt.path);
    }
  }

  async addRepo(path: string) {
    const info = await api.addRepo(path);
    if (!this.repos.some((r) => r.path === info.path)) this.repos = [...this.repos, info];
    await this.refreshWorktrees(info.path);
    const wts = this.worktrees[info.path] ?? [];
    // If the user picked a linked worktree folder, select that one.
    const wt = wts.find((w) => path.startsWith(w.path) && w.path !== info.path) ?? wts[0];
    if (wt) await this.selectWorktree(info.path, wt.path);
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

  /** After creating/removing worktrees: re-read the list (and watch it). */
  async worktreesChanged(repo: string, select?: string) {
    await this.refreshWorktrees(repo);
    if (select) {
      const wt = this.worktrees[repo]?.find((w) => w.path === select);
      await this.selectWorktree(repo, wt?.path ?? select);
    } else if (this.selectedRepo === repo && !this.worktrees[repo]?.some((w) => w.path === this.selectedWorktree)) {
      // The selected worktree went away: fall back to the main one.
      const main = this.mainWorktree(repo);
      if (main) await this.selectWorktree(repo, main.path);
    }
  }

  async removeRepo(path: string) {
    const fromRoot = !!this.repos.find((r) => r.path === path)?.root;
    await api.removeRepo(path, fromRoot);
    this.repos = this.repos.filter((r) => r.path !== path);
    delete this.worktrees[path];
    if (this.selectedRepo === path) {
      this.selectedRepo = null;
      this.selectedWorktree = null;
      this.clearHistory();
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
      if (repo === this.selectedRepo) this.ensureWatch();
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
  private async limitStatus<T>(run: () => Promise<T>): Promise<T> {
    if (this.statusSlots === 0) await new Promise<void>((r) => this.statusQueue.push(r));
    this.statusSlots--;
    try {
      return await run();
    } finally {
      this.statusSlots++;
      this.statusQueue.shift()?.();
    }
  }

  // ---------------------------------------------------------------------------
  // Live updates (see src-tauri/src/watcher.rs)
  // ---------------------------------------------------------------------------

  private watchedKey = "";
  /** False if the OS couldn't watch working files (only git dirs are live). */
  liveFiles = $state(true);
  private pending = new Map<string, { git: boolean; files: boolean }>();
  private flushing = false;

  /** (Re)start watching the selected repo's worktrees if the set changed. */
  private ensureWatch() {
    const repo = this.selectedRepo;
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
  onFsChange(c: { worktree: string; git: boolean; files: boolean }) {
    const prev = this.pending.get(c.worktree) ?? { git: false, files: false };
    this.pending.set(c.worktree, { git: prev.git || c.git, files: prev.files || c.files });
    if (document.visibilityState !== "hidden") this.flush();
  }

  /** Apply queued changes, one batch at a time. */
  async flush() {
    if (this.flushing) return;
    this.flushing = true;
    try {
      while (this.pending.size) {
        const batch = new Map(this.pending);
        this.pending.clear();
        await this.applyChanges(batch);
      }
    } finally {
      this.flushing = false;
    }
  }

  private async applyChanges(batch: Map<string, { git: boolean; files: boolean }>) {
    const sel = this.selectedWorktree;
    for (const [wt, c] of batch) {
      if (wt && wt !== sel && (c.files || c.git)) this.recount(wt);
    }
    if (!sel) return;
    const mine = batch.get(sel);
    if (batch.get("")?.git || mine?.git) await this.refresh();
    else if (mine?.files) await this.refreshFiles();
  }

  /** Working files changed: update the badge and any uncommitted view. */
  private async refreshFiles() {
    const wt = this.selectedWorktree;
    if (!wt) return;
    // In the file browser, one status listing gives both the badge count and
    // the per-file markers; otherwise a count is all that's needed.
    const dirty = this.layout.middle === "files" ? await this.loadDirty() : await this.recount(wt);
    // Resolving conflicts in an editor changes files: keep the banner current.
    if (this.rebase) this.loadRebase();
    this.afterFilesChanged(this.layout.middle !== "files");
    await this.reloadWorkingView(dirty);
  }

  /**
   * If the selection includes the working tree ("Uncommitted changes" or
   * "All changes since base"), re-list its files. With nothing left
   * uncommitted, the Uncommitted entry is gone, so select the default row.
   */
  private async reloadWorkingView(dirty: number) {
    if (!this.selection.includes(WORKTREE) && !this.selection.includes(SINCE)) return;
    if (dirty === 0 && this.selection.includes(WORKTREE)) this.selectDefault(true);
    else await this.loadChanges(true);
  }

  /** Keep the file browser and any previewed file in step with the disk. */
  private afterFilesChanged(reloadDirty = true) {
    this.fsTick++;
    if (reloadDirty && this.layout.middle === "files") this.loadDirty();
    if (this.previewPath) this.previewFile(this.previewPath);
  }

  /** Which sidebar accordion section is open. */
  sidebarPanel = $state<"repos" | "worktrees" | "branches">("worktrees");
  /** Last worktree used in each repo, so picking a repo returns you there. */
  private lastWorktree = loadJson<Record<string, string>>("gw.lastWt", {});

  /** Pick a repo: reopen its last-used worktree (or the main one). */
  async selectRepo(repo: string) {
    this.sidebarPanel = "worktrees";
    if (repo !== this.selectedRepo) this.branchRefs = [];
    // Only the selected repo is watched, so another repo's worktrees and
    // badges may be out of date: re-read them (waiting only the first time).
    if (!this.worktrees[repo]?.length) await this.refreshWorktrees(repo);
    else this.refreshWorktrees(repo);
    const wts = (this.worktrees[repo] ?? []).filter((w) => !w.bare);
    const wt = wts.find((w) => w.path === this.lastWorktree[repo]) ?? wts.find((w) => w.isMain) ?? wts[0];
    if (wt) await this.selectWorktree(repo, wt.path);
    else {
      this.selectedRepo = repo;
      this.selectedWorktree = null;
      this.clearHistory();
    }
  }

  async selectWorktree(repo: string, worktree: string) {
    if (this.selectedRepo === repo && this.selectedWorktree === worktree && !this.viewRef) return;
    this.viewRef = null;
    this.lastWorktree[repo] = worktree;
    saveJson("gw.lastWt", this.lastWorktree);
    this.selectedRepo = repo;
    this.selectedWorktree = worktree;
    this.baseExpanded = false;
    this.previewPath = null;
    this.dirtyMap = {};
    this.commitChecked = {};
    this.commitAmend = false;
    saveJson("gw.last", { repo, worktree });
    if (this.layout.middle === "files") this.loadDirty();
    this.ensureWatch();
    this.loadRebase();
    api
      .getUserEmail(worktree)
      .then((e) => (this.userEmail = e))
      .catch(() => (this.userEmail = null));
    await this.reloadLog();
  }

  /** Change what this worktree is compared against (null = auto-detect). */
  async setBase(base: string | null) {
    const key = this.viewKey;
    if (!key) return;
    if (base) this.baseOverrides[key] = base;
    else delete this.baseOverrides[key];
    saveJson("gw.base", this.baseOverrides);
    await this.reloadLog();
  }

  /** The selected worktree's refs as of the last refresh (see refresh()). */
  private refsSeen: { path: string | null; key: string | null } = { path: null, key: null };

  /** Called when the window regains focus: pick up external changes. */
  async refresh() {
    const repo = this.selectedRepo;
    const wtPath = this.selectedWorktree;
    if (!repo || !wtPath) return;
    const prevHead = this.currentWorktree?.head;
    const [, refs] = await Promise.all([
      this.refreshWorktrees(repo, false),
      api.refsFingerprint(wtPath).catch(() => null),
    ]);
    if (this.selectedWorktree !== wtPath) return;
    // A push, fetch or tag moves refs without moving HEAD: the history's
    // branch and tag labels need redrawing.
    const refsMoved = refs !== null && this.refsSeen.path === wtPath && refs !== this.refsSeen.key;
    if (refs !== null) this.refsSeen = { path: wtPath, key: refs };
    if (this.viewRef) {
      // Exploring a branch: refs may have moved (fetch); just reload.
      this.loadBranches();
      await this.reloadLog(true);
      return;
    }
    if (this.sidebarPanel === "branches") this.loadBranches();
    this.loadRebase();
    const dirty = await this.recount(wtPath);
    if (this.currentWorktree?.head !== prevHead || refsMoved) {
      await this.reloadLog(true);
      return;
    }
    // HEAD didn't move, but the base branch may have (fetch, or a commit on
    // main in another worktree): refresh ahead/behind and the fork point.
    const wt = this.currentWorktree;
    const info = await api
      .getBranchInfo(wtPath, wt?.branch ?? null, this.baseOverrides[wtPath] ?? null, null)
      .catch(() => null);
    if (this.selectedWorktree !== wtPath) return;
    if (info && (info.mergeBase !== this.branchInfo?.mergeBase || info.ahead !== this.branchInfo?.ahead)) {
      await this.reloadLog(true);
      return;
    }
    if (info) this.branchInfo = info;
    this.afterFilesChanged();
    await this.reloadWorkingView(dirty);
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
    if (this.selectedWorktree) {
      await this.recount(this.selectedWorktree);
      await this.reloadLog(true);
      this.afterFilesChanged();
    }
    this.showToast("Refreshed");
  }

  /** Window became visible/focused: catch up on queued changes. */
  async onActivate() {
    this.recountOtherRepos();
    if (this.pending.size) await this.flush();
    else if (!this.liveFiles) await this.refreshFiles();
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
      if (repo === this.selectedRepo) continue;
      for (const wt of wts.filter(usable)) this.recount(wt.path);
    }
  }

  // ---------------------------------------------------------------------------
  // History
  // ---------------------------------------------------------------------------

  private clearHistory() {
    this.branchInfo = null;
    this.branch = null;
    this.baseHistory = null;
    this.logError = null;
    this.selection = [];
    this.anchor = null;
    this.cursor = null;
    this.comparison = null;
    this.details = null;
    this.changes = [];
    this.selectedFile = null;
    this.pair = null;
  }

  /** Search the history (or show all of it again, for ""). The selection is
   *  left alone, even when the search hides it. */
  async setHistoryFilter(query: string) {
    if (query === this.historyFilter) return;
    const clearing = !query.trim();
    // Cleared while on an older commit of the base branch: show that history.
    if (clearing && this.selection.some((id) => this.baseHistory?.commits.some((c) => c.sha === id))) {
      this.baseExpanded = true;
    }
    this.historyFilter = query;
    await this.reloadLog(true, true);
  }

  /** `keepHidden`: a search changed, so keep the whole selection even where
   *  the new list doesn't show it (and don't reload the diff). */
  async reloadLog(keepSelection = false, keepHidden = false) {
    const wtPath = this.selectedWorktree;
    const wt = this.currentWorktree;
    const prevSelection = keepSelection ? this.selection : [];
    const commitsBefore = new Map<string, Commit>();
    for (const c of this.heldCommits) commitsBefore.set(c.sha, c);
    for (const r of this.rows) if (r.kind === "commit") commitsBefore.set(r.id, r.commit);
    // Keeping the selection (a refresh): leave the current history, files and
    // diff on screen until the new history is ready, so nothing flickers.
    if (!keepSelection || !wtPath) this.clearHistory();
    if (!wtPath) return;
    // Note which refs these labels reflect, so refresh() can spot them moving.
    api
      .refsFingerprint(wtPath)
      .then((key) => this.selectedWorktree === wtPath && (this.refsSeen = { path: wtPath, key }))
      .catch(() => {});
    const token = ++this.logToken;
    const current = () => token === this.logToken;

    try {
      const head = this.headRev;
      const info = await api.getBranchInfo(
        wtPath,
        this.viewRef ?? wt?.branch ?? null,
        this.baseOverrides[this.viewKey] ?? null,
        this.viewRef,
      );
      if (!current()) return;
      const range = info.mergeBase && !info.onBase ? `${info.mergeBase}..${head}` : head;
      const query = this.historyFilter.trim();
      const branch = new CommitPager(wtPath, range, true, query);
      const baseHistory = info.mergeBase ? new CommitPager(wtPath, info.mergeBase, false, query) : null;
      await branch.more(current);
      if (this.baseExpanded || query) await baseHistory?.more(current);
      if (!current()) return;
      this.branchInfo = info;
      this.branch = branch;
      this.baseHistory = baseHistory;
      this.logError = null;
    } catch (e) {
      if (current()) {
        if (keepSelection) this.clearHistory();
        this.logError = errMsg(e);
      }
      return;
    }

    const valid = prevSelection.filter((id) => this.navIds.includes(id));
    if (keepHidden && wtPath === this.selectedWorktree) {
      const shown = new Set(this.navIds);
      this.heldCommits = prevSelection
        .filter((id) => !shown.has(id))
        .map((id) => commitsBefore.get(id))
        .filter((c): c is Commit => !!c);
      return;
    }
    if (valid.length) {
      this.selection = valid;
      this.anchor = this.cursor = valid[valid.length - 1];
      // A refresh (e.g. a commit made elsewhere): stay on the open file.
      await this.loadChanges(keepSelection);
    } else {
      this.selectDefault(keepSelection);
    }
  }

  /** Default view: everything since the base branch, else the newest row. */
  selectDefault(keepFile = false) {
    this.selectRow(this.navIds[0] ?? null, keepFile);
  }

  async loadMore() {
    const token = this.logToken;
    const current = () => token === this.logToken;
    try {
      if (this.branch?.hasMore) await this.branch.more(current);
      else if (this.hasBase && this.showBase) await this.baseHistory?.more(current);
    } catch (e) {
      if (current()) this.logError = errMsg(e);
    }
  }

  async toggleBaseExpanded() {
    if (this.filteringHistory) return; // a search always lists the base branch's matches
    this.baseExpanded = !this.baseExpanded;
    if (this.baseExpanded && this.baseHistory && !this.baseHistory.commits.length) {
      const token = this.logToken;
      await this.baseHistory
        .more(() => token === this.logToken)
        .catch((e) => {
          this.logError = errMsg(e);
        });
    }
    if (!this.baseExpanded) {
      // Drop any selection of now-hidden commits.
      const visible = this.selection.filter((id) => this.navIds.includes(id));
      if (visible.length !== this.selection.length) {
        if (visible.length) {
          this.selection = visible;
          this.loadChanges();
        } else this.selectDefault();
      }
    }
  }

  // ---------------------------------------------------------------------------
  // History editing
  // ---------------------------------------------------------------------------

  /** True if `sha` is one of this branch's own commits (safe to rewrite). */
  isBranchCommit(sha: string) {
    if (this.viewRef) return false; // no worktree to rewrite in
    return !!this.branch?.commits.some((c) => c.sha === sha) && this.hasBase;
  }

  /**
   * The selection as a run of consecutive branch commits (newest first), if
   * it is one with at least two commits. Used to offer "Combine".
   */
  get selectedRun(): Commit[] | null {
    const commits = this.branch?.commits ?? [];
    const idx = this.selection.map((id) => commits.findIndex((c) => c.sha === id)).sort((a, b) => a - b);
    if (idx.length < 2 || idx.some((i) => i < 0)) return null;
    if (!idx.every((v, i) => i === 0 || v === idx[i - 1] + 1)) return null;
    const run = idx.map((i) => commits[i]);
    // While searching, neighbours in the list may have other commits between them.
    if (this.filteringHistory && !run.every((c, i) => i === 0 || run[i - 1].parents[0] === c.sha)) return null;
    return run;
  }

  /** After rewriting history: reload and select the rewritten commit. */
  private async afterRewrite(newSha: string) {
    if (this.selectedRepo) await this.refreshWorktrees(this.selectedRepo);
    await this.reloadLog();
    if (this.rows.some((r) => r.id === newSha)) this.selectRow(newSha);
  }

  async rewordCommit(sha: string, message: string) {
    const wt = this.selectedWorktree;
    if (!wt) return;
    const newSha = await api.rewordCommit(wt, sha, message);
    await this.afterRewrite(newSha);
    this.showToast("Commit message updated");
  }

  /** Move the current branch to `sha` (see ResetDialog for the modes). */
  async resetTo(sha: string, mode: "soft" | "mixed" | "hard") {
    const wt = this.selectedWorktree;
    if (!wt) return;
    await api.resetTo(wt, sha, mode);
    if (this.selectedRepo) await this.refreshWorktrees(this.selectedRepo, false);
    await this.recount(wt);
    await this.reloadLog();
    // After a soft/mixed reset the work is now uncommitted: show it.
    if (mode !== "hard" && this.rows.some((r) => r.id === WORKTREE)) this.selectRow(WORKTREE);
    this.showToast(`Reset to ${shortSha(sha)}`);
  }

  async squashCommits(oldest: string, newest: string, message: string) {
    const wt = this.selectedWorktree;
    if (!wt) return;
    const newSha = await api.squashCommits(wt, oldest, newest, message);
    await this.afterRewrite(newSha);
    this.showToast("Commits combined");
  }

  // ---------------------------------------------------------------------------
  // Selection
  // ---------------------------------------------------------------------------

  private posOf(id: string) {
    return this.navIds.indexOf(id);
  }

  /** `keepFile`: stay on the open file if the new selection changed it too (live refreshes). */
  selectRow(id: string | null, keepFile = false) {
    this.heldCommits = [];
    this.selection = id ? [id] : [];
    this.anchor = this.cursor = id;
    this.loadChanges(keepFile);
  }

  /**
   * Handle a click on a row, Finder/TortoiseGit style:
   *  - plain click selects just that row
   *  - ⌘/Ctrl-click adds or removes it
   *  - Shift-click selects the range from the anchor (⌘⇧ adds the range)
   */
  clickRow(id: string, e: { shiftKey: boolean; metaKey: boolean; ctrlKey: boolean }) {
    const toggle = e.metaKey || e.ctrlKey;
    // "Since base" is a view on its own; it doesn't combine with commits.
    if (id === SINCE) return this.selectRow(SINCE);
    const base = this.selection.filter((s) => s !== SINCE);

    if (e.shiftKey && this.anchor && this.anchor !== SINCE) {
      const a = this.posOf(this.anchor);
      const b = this.posOf(id);
      if (a !== -1 && b !== -1) {
        const [lo, hi] = a < b ? [a, b] : [b, a];
        const range = this.navIds.slice(lo, hi + 1).filter((x) => x !== SINCE);
        this.selection = toggle ? [...new Set([...base, ...range])] : range;
        this.cursor = id;
        this.loadChanges();
        return;
      }
    }

    if (toggle) {
      const next = base.includes(id) ? base.filter((s) => s !== id) : [...base, id];
      if (!next.length) return; // never leave nothing selected
      this.selection = next;
      this.anchor = this.cursor = id;
      this.loadChanges();
      return;
    }

    this.selectRow(id);
  }

  moveSelection(delta: number, extend = false) {
    const ids = this.navIds;
    const cur = this.cursor ? ids.indexOf(this.cursor) : -1;
    const next = Math.max(0, Math.min(ids.length - 1, cur + delta));
    const id = ids[next];
    if (!id) return;
    if (extend) this.clickRow(id, { shiftKey: true, metaKey: false, ctrlKey: false });
    else this.selectRow(id);
    if (next >= ids.length - 50) this.loadMore();
  }

  private computeComparison(): Comparison | null {
    const ids = this.selection;
    if (!ids.length) return null;
    const info = this.branchInfo;
    const commitOf = (id: string) => {
      const r = this.rows.find((r) => r.id === id && r.kind === "commit");
      return r?.kind === "commit" ? r.commit : this.heldCommits.find((c) => c.sha === id);
    };
    const parentOf = (id: string) => {
      const c = commitOf(id);
      return c ? (c.parents[0] ?? EMPTY_TREE) : null;
    };
    const label = (id: string) => (id === WORKTREE ? "working tree" : shortSha(id));

    if (ids.length === 1) {
      const id = ids[0];
      if (id === SINCE) {
        if (!info?.mergeBase) return null;
        const dirty = this.dirtyCount > 0;
        return {
          base: info.mergeBase,
          target: dirty ? WORKTREE : this.headRev,
          label: `All changes since ${this.baseName}`,
        };
      }
      if (id === WORKTREE) return { base: "HEAD", target: WORKTREE, label: "Uncommitted changes" };
      const base = parentOf(id);
      return base ? { base, target: id, label: shortSha(id) } : null;
    }

    const sorted = [...ids].sort((a, b) => this.posOf(a) - this.posOf(b));
    const newest = sorted[0];
    const oldest = sorted[sorted.length - 1];
    const positions = sorted.map((id) => this.posOf(id));
    // While searching, rows next to each other may have hidden commits between them.
    const contiguous = positions.every(
      (p, i) =>
        i === 0 ||
        (p === positions[i - 1] + 1 && (!this.filteringHistory || commitOf(sorted[i - 1])?.parents[0] === sorted[i])),
    );

    // Exactly two separate commits: compare them directly.
    if (!contiguous && ids.length === 2) {
      return { base: oldest, target: newest, label: `${label(oldest)} ↔ ${label(newest)}` };
    }
    // A run of commits: everything they changed together.
    const base = parentOf(oldest);
    if (!base) return null;
    return {
      base,
      target: newest,
      label: contiguous
        ? `${ids.length} commits: ${label(oldest)}^ → ${label(newest)}`
        : `${label(oldest)}^ → ${label(newest)}`,
    };
  }

  /**
   * The last file list of each comparison with the working tree. Listing
   * those has to scan the whole working tree (half a second in a big
   * monorepo), so going back to one shows its last list at once while the
   * real one loads. Commits don't need this: their lists come quickly.
   */
  private worktreeChanges = new Map<string, FileChange[]>();

  async loadChanges(keepFile = false) {
    const wt = this.selectedWorktree;
    const cmp = this.computeComparison();
    this.comparison = cmp;
    const token = ++this.changesToken;
    const cacheKey = wt && cmp?.target === WORKTREE ? `${wt}\n${cmp.base}` : null;
    const cached = cacheKey && !keepFile ? this.worktreeChanges.get(cacheKey) : undefined;
    if (cached) {
      this.changes = cached;
      this.applyCommitDefaults();
      this.selectFile(this.visibleFiles[0] ?? cached[0] ?? null, true);
      // Then refresh it like a live update: stay on the file now open.
      keepFile = true;
    } else if (!keepFile) {
      this.changes = [];
      this.selectedFile = null;
      this.pair = null;
    }
    this.changesError = null;

    const single = this.selection.length === 1 && this.selection[0] !== WORKTREE && this.selection[0] !== SINCE;
    if (!single) this.details = null;
    if (!wt || !cmp) return;

    this.loadingChanges = true;
    if (single) {
      api
        .getCommitDetails(wt, this.selection[0])
        .then((d) => token === this.changesToken && (this.details = d))
        .catch(() => {});
    }
    try {
      const files = await api.getChanges(wt, cmp.base, cmp.target);
      if (token !== this.changesToken) return;
      if (cacheKey) {
        this.worktreeChanges.delete(cacheKey);
        this.worktreeChanges.set(cacheKey, files);
        // Keep the most recent few (Map order is insertion order).
        if (this.worktreeChanges.size > 16) this.worktreeChanges.delete(this.worktreeChanges.keys().next().value!);
      }
      this.changes = files;
      const present = new Set(files.map((f) => f.path));
      this.fileSel = this.fileSel.filter((p) => present.has(p));
      if (cmp.target === WORKTREE) this.applyCommitDefaults();
      // Keep the file that's selected now, not the one selected when the
      // reload started: the user may have clicked another one while it ran.
      const current = keepFile ? this.selectedFile : null;
      const keep = current && files.find((f) => f.path === current.path);
      this.selectFile(keep || this.visibleFiles[0] || files[0] || null, !!keep);
    } catch (e) {
      if (token === this.changesToken) this.changesError = errMsg(e);
    } finally {
      if (token === this.changesToken) this.loadingChanges = false;
    }
  }

  async selectFile(file: FileChange | null, force = false) {
    // Selecting a file outside the current multi-selection replaces it.
    if (file && !this.fileSel.includes(file.path)) {
      this.fileSel = [file.path];
      this.fileAnchor = file.path;
    } else if (!file) this.fileSel = [];
    if (!force && !this.previewPath && file && this.selectedFile?.path === file.path) return;
    this.previewPath = null;
    await this.loadPair(file, this.comparison);
  }

  /** The comparison the current file pair was loaded for (image diffs need it). */
  pairCmp = $state.raw<Comparison | null>(null);

  private async loadPair(file: FileChange | null, cmp: Comparison | null) {
    this.selectedFile = file;
    this.pairCmp = cmp;
    this.pairError = null;
    const wt = this.selectedWorktree;
    const token = ++this.pairToken;
    if (!file || !wt || !cmp) {
      this.pair = null;
      return;
    }
    this.loadingPair = true;
    try {
      const pair = await api.getFilePair(wt, cmp.base, cmp.target, file.path, file.oldPath);
      if (token === this.pairToken) {
        this.pair = pair;
        this.pairPath = file.path;
      }
    } catch (e) {
      if (token === this.pairToken) this.pairError = errMsg(e);
    } finally {
      if (token === this.pairToken) this.loadingPair = false;
    }
  }

  /**
   * Click on a changed file: plain click selects it (and shows its diff),
   * Cmd/Ctrl toggles it in the selection, Shift selects a range.
   */
  clickFile(f: FileChange, e: { shiftKey: boolean; metaKey: boolean; ctrlKey: boolean }) {
    const files = this.visibleFiles.map((x) => x.path);
    if (e.shiftKey && this.fileAnchor && files.includes(this.fileAnchor)) {
      const a = files.indexOf(this.fileAnchor);
      const b = files.indexOf(f.path);
      const [lo, hi] = a < b ? [a, b] : [b, a];
      const range = files.slice(lo, hi + 1);
      this.fileSel = e.metaKey || e.ctrlKey ? [...new Set([...this.fileSel, ...range])] : range;
      this.selectFile(f);
      return;
    }
    if (e.metaKey || e.ctrlKey) {
      if (this.fileSel.includes(f.path)) {
        if (this.fileSel.length === 1) return;
        this.fileSel = this.fileSel.filter((p) => p !== f.path);
        return;
      }
      this.fileSel = [...this.fileSel, f.path];
      this.fileAnchor = f.path;
      this.selectFile(f);
      return;
    }
    this.fileSel = [f.path];
    this.fileAnchor = f.path;
    this.selectFile(f);
  }

  moveFile(delta: number, extend = false) {
    const files = this.visibleFiles;
    const i = this.selectedFile ? files.findIndex((f) => f.path === this.selectedFile!.path) : -1;
    const next = files[Math.max(0, Math.min(files.length - 1, i + delta))];
    if (!next) return;
    this.clickFile(next, { shiftKey: extend, metaKey: false, ctrlKey: false });
  }

  /** Paths a checkbox click on `path` should apply to (the whole selection if it's in it). */
  checkTargets(path: string) {
    return this.fileSel.length > 1 && this.fileSel.includes(path) ? this.fileSel : [path];
  }

  setFileTree(tree: boolean) {
    this.fileView.tree = tree;
    saveJson("gw.files", this.fileView);
  }

  toggleDir(path: string) {
    this.collapsedDirs[path] = !this.collapsedDirs[path];
  }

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
}

export const store = new Store();
