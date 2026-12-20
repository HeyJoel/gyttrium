import { api } from "./api";
import { buildFileRows, buildGroupedRows, type FileRow } from "./filetree";
import { defaultBase, errMsg, saveJson, upstreamName } from "./helpers";
import { code, msg } from "./richText";
import { samePath } from "./paths";
import { trashName } from "./shortcuts";
import type { LabelContext } from "./historyFormat";
import type { Store } from "./store.svelte";
import type { EditMarks } from "./fileMenu";
import {
  EMPTY_TREE,
  SINCE,
  WORKTREE,
  type BranchInfo,
  type BranchRef,
  type Place,
  type Commit,
  type FoundCommit,
  type CommitDetails,
  type Comparison,
  type FileChange,
  type FilePair,
  type PullInfo,
  type MergeState,
  type RebaseState,
  type Tag,
  type Worktree,
} from "./types";

const PAGE_SIZE = 500;
/** How many pages of history `revealCommit` loads looking for a commit before it shows it on its own. */
const REVEAL_PAGES = 20;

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

/** Which panes are showing. Review mode is the sidebar hidden plus the history collapsed. */
export interface Layout {
  sidebarDocked: boolean;
  historyCollapsed: boolean;
  middle: "history" | "files";
}

export type SidebarPanel = "repos" | "worktrees" | "branches";

/** A Markdown file to preview: the working copy (`rev` null), or as committed at `rev`. */
export interface MdPreviewTarget {
  path: string;
  rev: string | null;
}

/** Where review mode goes back to. */
export type ReviewBackup = Pick<Layout, "sidebarDocked" | "historyCollapsed">;

export const DEFAULT_LAYOUT: Layout = { sidebarDocked: true, historyCollapsed: false, middle: "history" };

/**
 * How a tab is labelled: the repo's name; the repo and branch; the branch
 * alone (the repo's name if there's no branch); or the user's own name.
 */
export type TitleStyle = "repo" | "branch" | "branchOnly" | "custom";

/** The title styles a tab can follow, as offered in Settings and the tab menu. */
export const TITLE_STYLES: { id: Exclude<TitleStyle, "custom">; label: string }[] = [
  { id: "branch", label: "Repository and branch" },
  { id: "branchOnly", label: "Branch" },
  { id: "repo", label: "Repository" },
];

/** Colours a tab's icon can be (see app.css: --tab-red …). */
export const TAB_COLORS = ["red", "orange", "yellow", "green", "teal", "blue", "purple", "pink"] as const;
export type TabColor = (typeof TAB_COLORS)[number];
/** A tab's icon: none, the repo's own if one is found ("detect"), or a colour. */
export type TabIcon = "none" | "detect" | TabColor;

/** The icon new tabs get (Settings › Appearance): a colour is picked for each. */
export type TabIconDefault = "none" | "detect" | "color";

function tabIcon(s: unknown): TabIcon {
  return s === "detect" || TAB_COLORS.includes(s as TabColor) ? (s as TabIcon) : "none";
}

/** A saved title style, or null if it isn't one (any more). */
export function titleStyle(s: unknown): TitleStyle | null {
  return s === "repo" || s === "branch" || s === "branchOnly" || s === "custom" ? s : null;
}

/** The file browser's state, kept on its tab (View.browserState). */
export interface BrowserState {
  worktree: string;
  expanded: Record<string, boolean>;
  cursor: string | null;
  filter: string;
  filterCollapsed: Record<string, boolean>;
}

/** What's saved of a view, so a tab can be restored after a restart (or reopened). */
export interface TabSnapshot {
  id: string;
  pinned?: boolean;
  icon?: TabIcon;
  /** null: the default from Settings. */
  titleStyle?: TitleStyle | null;
  customTitle?: string;
  repo: string | null;
  worktree: string | null;
  /** A branch explored without a worktree. */
  ref: string | null;
  layout: Layout;
  beforeReview: ReviewBackup;
  sidebarPanel: SidebarPanel;
}

export function shortSha(sha: string) {
  return sha.slice(0, 8);
}

const isSelectable = (r: HistoryRow) => r.kind === "commit" || r.kind === "worktree";

/** A worktree git can work in: not a bare repo, and its folder still exists. */
export const usable = (w: Worktree) => !w.bare && !w.prunable;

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

/**
 * What the window shows: the selected repo, worktree or branch, its
 * history, the selection, the changed files and the diff, and the layout of
 * the panes. Everything shared between views (the repo list, preferences,
 * toasts, the file watcher) lives in `Store`, reached here as `app`.
 */
export class View {
  private app: Store;
  /** Identifies the tab (stable across restarts). */
  readonly id: string;
  /**
   * Whether the history has been loaded. A restored tab only knows what it
   * shows; it loads when first switched to (see show()).
   */
  private loaded = false;

  /** A new, empty view, or one restored from a snapshot (loaded when shown). */
  constructor(app: Store, snap?: TabSnapshot) {
    this.app = app;
    this.id = snap?.id ?? crypto.randomUUID();
    if (snap) {
      this.pinned = !!snap.pinned;
      this.icon = tabIcon(snap.icon);
      this.titleStyle = titleStyle(snap.titleStyle);
      this.customTitle = snap.customTitle ?? "";
      this.selectedRepo = snap.repo;
      this.selectedWorktree = snap.worktree;
      this.viewRef = snap.ref;
      this.layout = { ...DEFAULT_LAYOUT, ...snap.layout };
      this.beforeReview = { ...this.beforeReview, ...snap.beforeReview };
      this.sidebarPanel = snap.sidebarPanel ?? "worktrees";
    } else {
      // Nothing to load: start on the repo list.
      this.loaded = true;
      this.sidebarPanel = "repos";
      this.icon = app.newTabIcon();
    }
  }

  snapshot(): TabSnapshot {
    return {
      id: this.id,
      pinned: this.pinned,
      icon: this.icon,
      titleStyle: this.titleStyle,
      customTitle: this.customTitle,
      repo: this.selectedRepo,
      worktree: this.selectedWorktree,
      ref: this.viewRef,
      layout: { ...this.layout },
      beforeReview: { ...this.beforeReview },
      sidebarPanel: this.sidebarPanel,
    };
  }

  // --- the tab ----------------------------------------------------------------
  /** Pinned tabs sit together at the start of the strip, drawn compact. */
  pinned = $state(false);
  icon = $state<TabIcon>("none");
  /** How the tab is labelled; null follows Settings (prefs.tabTitle). */
  titleStyle = $state<TitleStyle | null>(null);
  /** The label when the style is "custom". */
  customTitle = $state("");

  /** The style in force: the tab's own, else the default. */
  get effectiveTitleStyle(): TitleStyle {
    const style = this.titleStyle ?? titleStyle(this.app.prefs.tabTitle) ?? "branch";
    return style === "custom" && !this.customTitle.trim() ? "branch" : style;
  }

  /** The tab's label (see TitleStyle). */
  get tabTitle(): string {
    const style = this.effectiveTitleStyle;
    if (style === "custom") return this.customTitle.trim();
    const repo = this.selectedRepo;
    if (!repo) return "New tab";
    if (style === "branchOnly") return this.viewName ?? this.app.repoName(repo);
    const name = this.app.repoName(repo);
    return this.viewName && style !== "repo" ? `${name} · ${this.viewName}` : name;
  }

  /** What the tab shows, in full (for tooltips and the window title). */
  get fullTitle(): string {
    const repo = this.selectedRepo;
    if (!repo) return "New tab";
    const name = this.app.repoName(repo);
    return this.viewName ? `${name} · ${this.viewName}` : name;
  }

  /**
   * Where the lists and the diff were scrolled to, so coming back to the tab
   * puts them back (their components are rebuilt for each tab). Keyed by
   * list; `key` says what the list showed, so a stale position isn't used.
   * See keepScroll in virtualList.ts. Not reactive, and not saved.
   */
  readonly scroll: Record<string, { key: string; top: number }> = {};

  /**
   * The file browser's open folders, selected row and filter, for the
   * worktree it showed, so they're there again when the tab is shown (see
   * FileBrowser). Not reactive, and not saved.
   */
  browserState: BrowserState | null = null;

  /**
   * In the background and not used recently, the view has dropped its file
   * list and diff (see sleep()); show() loads them again.
   */
  private asleep = false;

  /**
   * Free what's costly to keep for a tab in the background: the changed
   * files (a big commit can list tens of thousands), the diff's file
   * contents and the cached lists. The history stays (it's small: about
   * 200 bytes a commit), as do the selection, the open file and scroll
   * positions, so the tab comes back where it was.
   */
  sleep() {
    if (!this.loaded || this.asleep) return;
    this.asleep = true;
    // Outdate any load still running, so it doesn't fill the view back in.
    this.changesToken++;
    this.pairToken++;
    this.changes = [];
    this.details = null;
    this.pair = null;
    this.pairPath = null;
    this.pairCmp = null;
    this.loadingChanges = this.loadingPair = false;
    this.worktreeChanges.clear();
  }

  /** Where the view is, or null with no repo. */
  get place(): Place | null {
    if (!this.selectedRepo) return null;
    if (this.viewRef) return { repo: this.selectedRepo, ref: this.viewRef };
    return { repo: this.selectedRepo, worktree: this.selectedWorktree ?? undefined };
  }

  /** Whether the view already shows a place. A branch checked out in the worktree shown counts; a repo, at any worktree. */
  shows({ repo, worktree, ref }: Place): boolean {
    if (this.selectedRepo !== repo) return false;
    if (ref) return this.viewRef === ref || (!this.viewRef && this.currentWorktree?.branch === ref);
    return !this.viewRef && (!worktree || (!!this.selectedWorktree && samePath(this.selectedWorktree, worktree)));
  }

  /** Show a repo, worktree or branch (for "Open in New Tab" and Go to). */
  async open(target: Place) {
    this.loaded = true;
    // Open the sidebar on what's shown (a new view starts on the repo list).
    this.sidebarPanel = target.ref ? "branches" : "worktrees";
    if (target.ref) {
      await this.selectBranch(target.repo, target.ref);
      this.loadBranches();
    } else if (target.worktree) await this.selectWorktree(target.repo, target.worktree);
    else await this.selectRepo(target.repo);
  }

  /**
   * The view has come on screen (it's the active tab now). Load it the first
   * time; after that, catch up on changes made while another tab was shown,
   * since only the active tab's repo is watched.
   */
  async show() {
    const repo = this.selectedRepo;
    if (repo && !this.app.repos.some((r) => r.path === repo)) {
      // The repo was removed from the list meanwhile.
      this.clearSelection();
      this.sidebarPanel = "repos";
      return;
    }
    if (!this.loaded) return this.restore();
    if (this.asleep) {
      this.asleep = false;
      // Put the file list and diff back (on the same file), while refresh()
      // catches up; if that reloads the history, its load replaces this one.
      if (this.selection.length) this.loadChanges(true);
      // A file previewed from the browser: loadChanges keeps it, but its
      // contents were freed.
      if (this.previewPath) this.previewFile(this.previewPath);
    }
    if (!repo) return;
    await this.app.refreshWorktrees(repo, false);
    // A branch that couldn't be shown before (see selectBranch): try again.
    if (this.viewRef && !this.selectedWorktree) return this.selectBranch(repo, this.viewRef);
    // Its worktree was removed meanwhile: say so (see worktreeGone).
    if (this.settleIfGone()) return;
    await this.refresh();
  }

  /** Load what a restored view shows. */
  private async restore() {
    this.loaded = true;
    const { selectedRepo: repo, selectedWorktree: wt, viewRef: ref } = this;
    // Clear it first, so select*() don't take it as already shown.
    this.selectedRepo = this.selectedWorktree = this.viewRef = null;
    if (!repo) return;
    const wts = this.app.worktrees[repo] ?? [];
    if (ref) await this.selectBranch(repo, ref);
    else if (wt && wts.some((w) => w.path === wt)) await this.selectWorktree(repo, wt);
    else await this.selectRepo(repo);
  }

  // --- navigation -----------------------------------------------------------
  selectedRepo = $state<string | null>(null);
  selectedWorktree = $state<string | null>(null);
  /** Which sidebar accordion section is open. */
  sidebarPanel = $state<SidebarPanel>("worktrees");
  /**
   * A row for the sidebar to bring into view once it shows it (`showBranch`): a worktree by its path, or a branch
   * by its name. The sidebar clears it.
   */
  sidebarReveal = $state.raw<{ worktree: string } | { branch: string } | null>(null);

  // --- history --------------------------------------------------------------
  branchInfo = $state<BranchInfo | null>(null);
  /** On a branch with no base of its own (main), its commits that no remote has: the ones safe to rewrite. */
  unpushed = $state.raw<Set<string>>(new Set());
  branch = $state.raw<CommitPager | null>(null);
  baseHistory = $state.raw<CommitPager | null>(null);
  baseExpanded = $state(false);
  /**
   * The earlier commits were opened because the branch has none of its own (a merged branch shows only them),
   * not by hand: they close again if it gets some.
   */
  private baseAutoOpened = false;
  /** Opened or closed by hand on this branch: left as it is. */
  private baseChosen = false;
  logError = $state<string | null>(null);
  /** Search text for the history; when set, only matching commits are listed,
   *  from the base branch's history too. */
  historyFilter = $state("");
  filteringHistory = $derived(this.historyFilter.trim().length > 0);
  /** Selected commits that the search hides, so the diff can stay on them. */
  private heldCommits: Commit[] = [];
  private logToken = 0;
  /** Bumped to have the history list scroll to the cursor (a commit selected from another app). */
  revealTick = $state(0);

  selection = $state<string[]>([]);
  /** Where a Shift-click range starts. */
  anchor = $state<string | null>(null);
  /** The row the keyboard is on (last clicked / moved to). */
  cursor = $state<string | null>(null);

  // --- changes & diff -------------------------------------------------------
  comparison = $state<Comparison | null>(null);
  /**
   * Whether a comparison's newer side is the files on disk: the working tree, or HEAD of a checked-out
   * worktree (as "All changes since base" is when nothing's uncommitted, so disk matches HEAD).
   * Their files can then be edited, except deletions.
   */
  showsWorkingFiles(cmp: Comparison | null) {
    return cmp?.target === WORKTREE || (cmp?.target === "HEAD" && !this.viewRef && !!this.selectedWorktree);
  }
  /**
   * Whether a comparison's newer side is the latest commit of the worktree shown. Its files are on disk
   * as committed unless changed since, so those can be edited from it (`editAccess` in fileMenu.ts).
   */
  showsHeadCommit(cmp: Comparison | null) {
    const head = this.currentWorktree?.head;
    return !!head && !this.viewRef && cmp?.target === head;
  }
  /**
   * After a file edited from the latest commit is saved: show it in Uncommitted changes, where the edit
   * now is. Does nothing if the Uncommitted row isn't listed: the save changed nothing, or the history
   * is filtered, which hides it.
   */
  async showUncommittedFile(path: string) {
    if (this.isUncommittedView || !this.rows.some((r) => r.id === WORKTREE)) return;
    // Stays on the open file if it's the one edited, so its diff doesn't blink.
    await this.selectRow(WORKTREE, this.selectedFile?.path === path);
    const f = this.changes.find((c) => c.path === path);
    if (f && this.selection[0] === WORKTREE && this.selectedFile?.path !== path) this.selectFile(f);
  }
  details = $state<CommitDetails | null>(null);
  changes = $state.raw<FileChange[]>([]);
  loadingChanges = $state(false);
  changesError = $state<string | null>(null);
  private changesToken = 0;

  fileFilter = $state("");
  /** Folder paths the user has collapsed in the tree view. */
  collapsedDirs = $state<Record<string, boolean>>({});

  fileRows = $derived<FileRow[]>(this.buildFileRows());
  private buildFileRows() {
    const app = this.app;
    const opts = { filter: this.fileFilter, collapsed: this.collapsedDirs };
    return app.prefs.groupTests
      ? buildGroupedRows(this.changes, app.isTestPath, opts)
      : buildFileRows(this.changes, opts);
  }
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

  // --- layout ---------------------------------------------------------------
  layout = $state<Layout>({ ...DEFAULT_LAYOUT });
  /** The layout to go back to when review mode is turned off. */
  private beforeReview: ReviewBackup = { sidebarDocked: true, historyCollapsed: false };

  private saveLayout() {
    this.app.saveTabs();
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
      this.beforeReview = {
        sidebarDocked: this.layout.sidebarDocked,
        historyCollapsed: this.layout.historyCollapsed,
      };
      this.layout.sidebarDocked = false;
      this.layout.historyCollapsed = true;
    } else {
      let prev = this.beforeReview;
      // Saved from the review layout itself: fall back to showing everything.
      if (!prev.sidebarDocked && prev.historyCollapsed) prev = { sidebarDocked: true, historyCollapsed: false };
      this.layout.sidebarDocked = prev.sidebarDocked;
      this.layout.historyCollapsed = prev.historyCollapsed;
    }
    this.saveLayout();
    this.app.showToast(entering ? "Review mode on" : "Review mode off");
  }

  toggleHistoryCollapsed() {
    this.layout.historyCollapsed = !this.layout.historyCollapsed;
    this.saveLayout();
  }

  // --- file browser, path history, revert ----------------------------------
  /** Uncommitted paths of the selected worktree → porcelain status. */
  dirtyMap = $state.raw<Record<string, string>>({});
  /** Bumped whenever working files change, so views can re-read the disk. */
  fsTick = $state(0);
  /** A file previewed from the browser (HEAD vs working copy). */
  previewPath = $state<string | null>(null);
  /**
   * The file (repo-relative) shown in the blame window: at `rev` (null: the working copy; left out: the
   * explored branch, or the working copy), scrolled to `line`.
   */
  blameTarget = $state<{ path: string; rev?: string | null; line?: number } | null>(null);
  /** The Markdown file shown in the preview window (repo-relative), from disk or as committed at `rev`. */
  mdPreviewTarget = $state<MdPreviewTarget | null>(null);
  /**
   * The working file open in the quick editor (repo-relative), with its cursor put on `line`, and its lines
   * marked against `marks` (HEAD if left out).
   */
  editTarget = $state<{ path: string; line?: number; marks?: EditMarks } | null>(null);
  /**
   * Unsaved edits from the quick editor, kept when it closes without the
   * user closing it (switching tabs), and picked up when it opens again.
   */
  editDraft: {
    path: string;
    /** The file's text when it was read or last saved. */
    original: string;
    text: string;
    bom: boolean;
    version: string;
    position: { lineNumber: number; column: number };
  } | null = null;
  /**
   * Set while the quick editor is open: closes it as its close button does
   * (offering to save unsaved edits). Used by Close Tab.
   */
  closeEditor: (() => void) | null = null;
  /** Open the history modal for this path, with `sha` (from blame) selected if given. */
  historyTarget = $state<{ path: string; isDir: boolean; sha?: string } | null>(null);
  /** The file or folder being renamed or moved (repo-relative). */
  renameTarget = $state<{ path: string; isDir: boolean } | null>(null);
  /** The last rename or move made here, so the file browser can keep its place on the item. */
  lastRename = $state.raw<{ from: string; to: string } | null>(null);
  /** A file or folder for the file browser to open its folders to, select and scroll to (`revealInFiles`). */
  revealTarget = $state.raw<{ path: string; isDir: boolean } | null>(null);

  /** Switch to the file browser with `path` (repo-relative) selected, its folders open, and a folder's contents shown. */
  revealInFiles(path: string, isDir: boolean) {
    if (this.viewRef || !this.selectedWorktree) return;
    this.revealTarget = { path, isDir };
    this.setMiddleMode("files");
  }

  /**
   * Set by `searchFiles` for the "Filter files" box on screen to take the focus: the changed files' under
   * Commits, the file browser's in Files. The one that takes it clears this.
   */
  searchFilesRequest = $state(false);

  /** Focus the "Filter files" box of the view shown (⌘; / Ctrl+;), its text selected so typing replaces it. */
  searchFiles() {
    if (this.selectedRepo) this.searchFilesRequest = true;
  }

  /** Switch the middle pane between Commits and Files (⇧⌘E / Ctrl+Shift+E). */
  toggleMiddleMode() {
    if (this.layout.middle === "files") this.setMiddleMode("history");
    else if (!this.viewRef && this.selectedWorktree) this.setMiddleMode("files");
  }

  /** Load per-file uncommitted state; returns (and records) the count. */
  async loadDirty(): Promise<number> {
    const wt = this.selectedWorktree;
    if (!wt) return 0;
    const list = await this.app.limitStatus(() => api.dirtyPaths(wt)).catch(() => null);
    if (!list || wt !== this.selectedWorktree) return this.app.dirty[wt] ?? 0;
    const map: Record<string, string> = {};
    for (const d of list) map[d.path] = d.status;
    this.dirtyMap = map;
    this.app.dirty[wt] = list.length;
    return list.length;
  }

  /** A path's uncommitted status as one git letter (M, A, D…, ? for untracked), or "" if it's clean. */
  dirtyStatus(path: string) {
    const st = this.dirtyMap[path];
    return !st ? "" : st.includes("?") ? "?" : st.trim()[0];
  }

  /** Show a file from the browser: its working copy against HEAD. */
  async previewFile(path: string) {
    const status = this.dirtyStatus(path);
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
    this.app.confirm = {
      title: "Revert uncommitted changes?",
      message:
        "Changes are discarded and files go back to their last committed state. New files are moved to the Trash.",
      items: [label],
      confirmLabel: "Revert",
      run: async () => {
        const wt = this.selectedWorktree;
        if (!wt) return;
        const n = await api.revertPaths(wt, paths);
        this.app.confirm = null;
        this.app.showToast(n ? `Reverted ${n} file${n === 1 ? "" : "s"}` : "Nothing to revert");
        await this.app.changed(wt, { git: true, files: true });
      },
    };
  }

  /**
   * Move files or folders (repo-relative) to the OS trash, asking first unless the user said not to ask again
   * (`prefs.confirmDelete`, back on in Settings › Files).
   */
  requestDelete(paths: string[], isDir = false) {
    if (!paths.length) return;
    if (!this.app.prefs.confirmDelete) {
      this.deletePaths(paths).catch((e) => this.app.showToast(errMsg(e), 5000));
      return;
    }
    const one = paths.length === 1;
    const what = one ? (isDir ? "folder" : "file") : `${paths.length} items`;
    let dontAsk = false;
    this.app.confirm = {
      title: `Delete ${what}?`,
      message: one
        ? isDir
          ? `The folder and everything in it go to the ${trashName}, where you can restore them from.`
          : `It goes to the ${trashName}, where you can restore it from.`
        : `They go to the ${trashName}, where you can restore them from.`,
      items: paths,
      confirmLabel: `Move to ${trashName}`,
      option: { label: "Don't ask again", get: () => dontAsk, set: (v) => (dontAsk = v) },
      run: async () => {
        await this.deletePaths(paths);
        this.app.confirm = null;
        if (dontAsk) this.dontAskAgain("confirmDelete");
      },
    };
  }

  /** Move files or folders to the trash (errors are thrown). */
  async deletePaths(paths: string[]) {
    const wt = this.selectedWorktree;
    if (!wt) return;
    const n = await api.deletePaths(wt, paths);
    const gone = (p: string) => paths.some((d) => p === d || p.startsWith(d + "/"));
    if (this.previewPath && gone(this.previewPath)) {
      this.previewPath = null;
      this.loadChanges(true);
    }
    const name = paths.length === 1 ? paths[0].split("/").pop() : `${n} items`;
    this.app.showToast(`Moved ${name} to the ${trashName}`);
    await this.app.changed(wt, { git: true, files: true });
  }

  /**
   * Move a file or folder into folder `dir` ("" for the top), as dragging it there in the file browser does,
   * asking first unless the user said not to ask again (`prefs.confirmMove`).
   */
  requestMove(path: string, dir: string) {
    const name = path.split("/").pop()!;
    const to = dir ? `${dir}/${name}` : name;
    if (to === path || dir === path || dir.startsWith(path + "/")) return;
    const move = () => this.renamePath(path, to);
    if (!this.app.prefs.confirmMove) {
      move().catch((e) => this.app.showToast(errMsg(e), 5000));
      return;
    }
    let dontAsk = false;
    this.app.confirm = {
      title: "Move?",
      message: msg`Move ${code(name)} into ${dir ? code(dir + "/") : "the top folder"}?`,
      items: [],
      confirmLabel: "Move",
      safe: true,
      option: { label: "Don't ask again", get: () => dontAsk, set: (v) => (dontAsk = v) },
      run: async () => {
        await move();
        this.app.confirm = null;
        if (dontAsk) this.dontAskAgain("confirmMove");
      },
    };
  }

  /** Stop asking before an action, saying where to turn the question back on. */
  private dontAskAgain(pref: "confirmDelete" | "confirmMove") {
    this.app.setPref(pref, false);
    this.app.showToast("Won't ask again. Turn the question back on in Settings › Files.", 4000);
  }

  /** Rename or move a file or folder (errors are thrown for the dialog to show). */
  async renamePath(path: string, newPath: string) {
    const wt = this.selectedWorktree;
    if (!wt) return;
    const to = await api.renamePath(wt, path, newPath);
    if (to === path) return;
    // Anything open on the old path now points at the new one.
    const moved = (p: string | null) => (p === path ? to : p?.startsWith(path + "/") ? to + p.slice(path.length) : p);
    if (this.previewPath) this.previewPath = moved(this.previewPath);
    this.lastRename = { from: path, to };
    const folder = (p: string) => p.split("/").slice(0, -1).join("/");
    this.app.showToast(
      folder(to) === folder(path) ? `Renamed to ${to.split("/").pop()}` : `Moved to ${folder(to) || "the top folder"}`,
    );
    await this.app.changed(wt, { git: true, files: true });
  }

  // --- rebase ---------------------------------------------------------------
  /** The selected worktree's in-progress rebase, if any. */
  rebase = $state.raw<RebaseState | null>(null);
  /** The selected worktree's merge stopped on conflicts, if any (the same banner shows it). */
  merge = $state.raw<MergeState | null>(null);

  /** Load the rebase or merge in progress, for the banner. */
  async loadRebase() {
    const wt = this.selectedWorktree;
    if (!wt || this.viewRef) {
      this.rebase = this.merge = null;
      return;
    }
    const [st, m] = await Promise.all([api.rebaseState(wt).catch(() => null), api.mergeState(wt).catch(() => null)]);
    if (wt === this.selectedWorktree) [this.rebase, this.merge] = [st, m];
  }

  /** Stage the resolved files and make the merge commit. */
  async mergeContinue() {
    const wt = this.selectedWorktree!;
    const m = this.merge;
    const r = await api.mergeContinue(wt);
    await this.afterRebase(null);
    // The caller says it's done (mergeFinished), which may offer to delete the branch.
    return m && this.selectedRepo
      ? { repo: this.selectedRepo, from: m.from, into: m.branch, squashed: r === "squashed" }
      : null;
  }

  async mergeAbort() {
    await api.mergeAbort(this.selectedWorktree!);
    await this.afterRebase(null);
    this.app.showToast("Merge aborted");
  }

  // --- pull ---------------------------------------------------------------
  /** The selected worktree's branch's upstream (`info` null: it has none), as of the last fetch. */
  pullInfo = $state.raw<{ branch: string; info: PullInfo | null } | null>(null);

  async loadPullInfo() {
    const repo = this.selectedRepo;
    const wt = this.selectedWorktree;
    const branch = this.viewRef ? null : (this.currentWorktree?.branch ?? null);
    if (!repo || !wt || !branch) {
      this.pullInfo = null;
      return;
    }
    const info = await api.pullInfo(wt, branch).catch(() => undefined);
    if (wt === this.selectedWorktree && info !== undefined) this.pullInfo = { branch, info };
  }

  /**
   * What the Pull button and menu item say: the branch to pull, or why it
   * can't be pulled (`blocked`, which disables them), and a line about what a
   * pull would bring in. `choose`: it can't fast-forward, so Pull opens the
   * Pull dialog to choose how (see `Store.pull`).
   */
  get pullStatus(): { branch: string | null; blocked: string | null; detail: string | null; choose?: boolean } {
    const branch = this.viewRef ? null : (this.currentWorktree?.branch ?? null);
    if (!branch) {
      const blocked = this.viewRef
        ? "Open the branch's worktree to pull it"
        : "The worktree isn't on a branch (detached HEAD), so there's nothing to pull into";
      return { branch, blocked, detail: null };
    }
    const p = this.pullInfo?.branch === branch ? this.pullInfo : null;
    if (!p) return { branch, blocked: null, detail: null };
    const i = p.info;
    const n = (k: number) => `${k} commit${k === 1 ? "" : "s"}`;
    if (!i)
      return { branch, blocked: `${branch} has no upstream branch to pull from. Push it to set one.`, detail: null };
    if (i.gone)
      return {
        branch,
        blocked: `${branch}'s upstream, ${i.upstream}, was deleted from the remote, so there's nothing to pull from.`,
        detail: null,
      };
    if (i.ahead && i.behind) {
      const why = i.rewritten
        ? `${i.upstream} was rewritten (force-pushed)`
        : `Diverged from ${i.upstream} (${n(i.ahead)} here, ${n(i.behind)} there)`;
      return { branch, blocked: null, detail: `${why}: click to choose how to pull.`, choose: true };
    }
    // One line per copy it could pull from (a fork has two), the tracked one first.
    const state = i.behind === null ? "" : i.behind === 0 ? ": up to date" : `: ${n(i.behind)} to pull`;
    let detail = i.others.length ? `• ${i.upstream} (tracked)${state}` : `From ${i.upstream}${state}`;
    for (const o of i.others)
      detail += `\n• ${o.name}: ${o.ahead ? `${n(o.ahead)} ${branch} doesn't have` : "nothing new"}`;
    if (i.others.some((o) => o.ahead)) detail += `\nRight-click to track another copy instead.`;
    return { branch, blocked: null, detail };
  }

  /** After any rebase step: refresh history, files, the rebase banner and what Pull says. `done` is the toast when it finished. */
  async afterRebase(result: "done" | "stopped" | null, done = "Rebase complete") {
    const repo = this.selectedRepo;
    if (repo) await this.app.refreshWorktrees(repo, false);
    this.loadPullInfo();
    await this.loadRebase();
    await this.reloadLog(true);
    if (result === "done") this.app.showToast(done);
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
    this.app.showToast("Rebase aborted");
  }

  // --- committing (Uncommitted changes view) --------------------------------
  /** Which uncommitted files are ticked for the next commit. */
  commitChecked = $state<Record<string, boolean>>({});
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
    const drafts = this.app.commitDrafts;
    if (on && wt && head && !(drafts[wt] ?? "").trim()) {
      const d = await api.getCommitDetails(wt, head).catch(() => null);
      if (d && this.selectedWorktree === wt) drafts[wt] = d.message;
    }
  }

  async commit() {
    const wt = this.selectedWorktree;
    if (!wt || this.committing) return;
    const drafts = this.app.commitDrafts;
    const message = drafts[wt] ?? "";
    const picked = this.changes.filter((f) => this.commitChecked[f.path]);
    // Include a rename's old path so its deletion is committed too.
    const paths = [...new Set(picked.flatMap((f) => (f.oldPath ? [f.path, f.oldPath] : [f.path])))];
    this.committing = true;
    try {
      const sha = await api.commitPaths(wt, message, paths, this.commitAmend);
      this.app.showToast(`${this.commitAmend ? "Amended" : "Committed"} ${shortSha(sha)}`);
      delete drafts[wt];
      for (const f of picked) delete this.commitChecked[f.path];
      this.commitAmend = false;
      await this.app.changed(wt, { git: true, files: true });
    } finally {
      this.committing = false;
    }
  }

  // --- the selected worktree or branch --------------------------------------
  /** The selected worktree's git user.email (to recognise your own commits). */
  userEmail = $state<string | null>(null);

  get currentWorktree(): Worktree | null {
    if (!this.selectedRepo || !this.selectedWorktree) return null;
    return this.app.worktrees[this.selectedRepo]?.find((w) => w.path === this.selectedWorktree) ?? null;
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
  /** The commit the history is of (the explored branch's, else the worktree's HEAD), when known. */
  get headSha(): string | null {
    if (!this.viewRef) return this.currentWorktree?.head ?? null;
    return this.branchRefs.find((r) => r.name === this.viewRef)?.sha ?? null;
  }

  /**
   * The branch shown, by its name on the site its pull requests are on: a remote branch without its remote,
   * a local one by its upstream's name (it may be called something else here). Null for a detached HEAD.
   */
  get siteBranch(): string | null {
    const name = this.viewRef ?? this.currentWorktree?.branch ?? null;
    if (!name) return null;
    const ref = this.branchRefs.find((r) => r.name === name);
    if (ref?.remote) return name.slice(name.indexOf("/") + 1);
    const up = ref?.upstreamRef;
    return up?.startsWith("refs/heads/") ? up.slice("refs/heads/".length) : name;
  }

  /** The shown branch's pull request and its conversation, when the repo shows pull request comments. */
  get review() {
    const repo = this.selectedRepo;
    const branch = this.siteBranch;
    // The default branch is what pull requests go into, not one of them (a fork's `main` may have one).
    const name = this.viewRef ?? this.currentWorktree?.branch;
    if (this.branchRefs.find((r) => r.name === name)?.isDefault) return null;
    return repo && branch ? this.app.branchReview(repo, branch, this.headSha) : null;
  }

  /** Key for per-view settings (base branch overrides). */
  viewKey = $derived(this.viewRef ? `${this.selectedRepo}#${this.viewRef}` : (this.selectedWorktree ?? ""));
  /** Branch name shown in headers. */
  viewName = $derived(this.viewRef ?? this.currentWorktreeBranch());
  private currentWorktreeBranch() {
    const wt = this.currentWorktree;
    return wt ? (wt.branch ?? `detached @ ${wt.head?.slice(0, 7)}`) : null;
  }

  dirtyCount = $derived(this.countDirty());
  private countDirty() {
    return this.selectedWorktree && !this.viewRef ? (this.app.dirty[this.selectedWorktree] ?? 0) : 0;
  }

  // --- branches & tags ------------------------------------------------------
  /** Branches of the selected repo (for the Branches sidebar section). */
  branchRefs = $state.raw<BranchRef[]>([]);
  tags = $state.raw<Tag[]>([]);

  /** What the history's commit labels are for (`displayRefs`): the branch shown, its upstream, the remotes. */
  labelContext = $derived.by<LabelContext>(() => {
    const branch = this.viewRef ?? this.currentWorktree?.branch ?? null;
    // Only a branch's upstream: a pull request's ref (`origin refs/pull/7/head`) has no remote branch to label.
    let upstream: string | null = null;
    if (this.viewRef) {
      const ref = this.branchRefs.find((r) => r.name === branch && !r.remote);
      if (ref?.upstreamRef?.startsWith("refs/heads/")) upstream = upstreamName(ref);
    } else if (branch && this.pullInfo?.branch === branch) {
      const up = this.pullInfo.info?.upstream;
      if (up && !this.pullInfo.info?.gone && !up.includes(" ")) upstream = up;
    }
    const remotes = this.selectedRepo ? this.app.knownRemotes(this.selectedRepo) : undefined;
    return { branch, upstream, oneRemote: remotes?.length === 1 ? remotes[0] : null };
  });

  /**
   * Show a branch chosen outside the sidebar (Find pull request), and its row in the sidebar: in Worktrees if
   * it's checked out in one, else in Branches. A remote's branch that a local branch in a worktree tracks shows
   * as that worktree (where the work on it is), even when it's ahead of or behind the remote.
   */
  async showBranch(repo: string, remoteRef: string) {
    const ref = (await this.trackedInWorktree(repo, remoteRef)) ?? remoteRef;
    await this.selectBranch(repo, ref);
    const wt = (this.app.worktrees[repo] ?? []).find((w) => w.branch === ref);
    if (wt) {
      this.sidebarPanel = "worktrees";
      this.sidebarReveal = { worktree: wt.path };
    } else {
      this.sidebarPanel = "branches";
      this.sidebarReveal = { branch: ref };
      // A pull request's branch may have just been fetched.
      await this.loadBranches();
    }
    this.app.saveTabs();
  }

  /** The local branch checked out in a worktree that tracks `ref`, if `ref` is a remote's branch and there's one. */
  async trackedInWorktree(repo: string, ref: string): Promise<string | null> {
    const main = this.app.mainWorktree(repo);
    const wts = this.app.worktrees[repo] ?? [];
    if (!main || wts.some((w) => w.branch === ref)) return null;
    const refs = await api.listBranchRefs(main.path).catch(() => [] as BranchRef[]);
    if (!refs.some((b) => b.remote && b.name === ref)) return null;
    return (
      refs.find(
        (b) =>
          !b.remote &&
          b.upstreamRemote &&
          b.upstreamRef === `refs/heads/${ref.slice(b.upstreamRemote.length + 1)}` &&
          ref.startsWith(b.upstreamRemote + "/") &&
          wts.some((w) => w.branch === b.name),
      )?.name ?? null
    );
  }

  async loadBranches() {
    const repo = this.selectedRepo;
    const main = this.app.mainWorktree(repo);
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
    this.app.showToast(`Tagged ${shortSha(sha)} as ${name.trim()}`);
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
    this.app.confirm = {
      title: `Push tag ${name}?`,
      message: msg`Its commit isn't on any branch on ${code(info.remote)} yet. Pushing the tag uploads the commit, but no branch there will contain it${branch && msg` until you push ${code(branch)}`}.`,
      items: [name],
      confirmLabel: "Push",
      safe: true,
      option: branch
        ? { label: `Push ${branch} too`, get: () => withBranch.value, set: (v) => (withBranch.value = v) }
        : undefined,
      run: async () => {
        if (branch && withBranch.value) {
          const out = await this.app.pushBranch(repo, branch, null, null, false, false, [name]);
          this.app.confirm = null;
          this.app.showToast(`Pushing ${branch}: ${out}`, 3500);
        } else {
          this.app.confirm = null;
          await this.pushTagOnly(name);
        }
      },
    };
  }

  private pushTagOnly(name: string) {
    const repo = this.selectedRepo!;
    const wt = this.selectedWorktree!;
    return this.app.network(
      `tag:${name}`,
      `Pushing tag ${name}`,
      async () => `pushed to ${await api.pushTag(wt, name)}`,
      repo,
      false, // a plain git push, with no process to cancel
    );
  }

  async requestDeleteTag(name: string) {
    const remote = await api.tagRemote(this.selectedWorktree!).catch(() => null);
    const remoteToo = { value: false };
    this.app.confirm = {
      title: `Delete tag ${name}?`,
      message: "Removes the tag from this repository. The commit it points at isn't affected.",
      items: [name],
      confirmLabel: "Delete tag",
      option: remote
        ? {
            label: msg`Also delete it from ${code(remote)}`,
            get: () => remoteToo.value,
            set: (v) => (remoteToo.value = v),
          }
        : undefined,
      run: async () => {
        await api.deleteTag(this.selectedWorktree!, name, remoteToo.value);
        this.app.confirm = null;
        this.app.showToast(remoteToo.value ? `Deleted ${name} here and on ${remote}` : `Deleted tag ${name}`);
        await this.afterTagChange();
      },
    };
  }

  /**
   * Delete a local branch, after confirming. Unmerged branches are allowed
   * (git's -D), so the message says whether any commits would be left off
   * every branch. If it tracks a remote branch, that can go too.
   */
  async requestDeleteBranch(name: string) {
    const repo = this.selectedRepo!;
    const ref = this.branchRefs.find((r) => !r.remote && r.name === name);
    const base = defaultBase(this.branchRefs);
    // A branch git doesn't count as merged may still be squash- or rebase-merged (see changesOnBase).
    const [info, onBase] = await Promise.all([
      api.pushInfo(repo, name).catch(() => null),
      ref && !ref.merged && !ref.isDefault && base.ref
        ? api.changesOnBase(repo, base.ref, `refs/heads/${name}`).catch(() => null)
        : null,
    ]);
    // A gone upstream was already deleted from the remote: nothing to offer to delete there.
    const gone = ref?.upstreamGone ? upstreamName(ref) : null;
    // Not offered for a branch that tracks the default branch (one made from origin/main): that's not its own.
    // Nor for one tracking a local branch (its remote is `.`): that's a branch here, not on a remote.
    const onRemote = !!info?.upstreamRemote && info.remotes.includes(info.upstreamRemote);
    const upstream =
      info?.hasUpstream && onRemote && !gone && !info.upstreamIsDefault
        ? `${info.upstreamRemote}/${info.upstreamBranch}`
        : null;
    const remoteToo = { value: false };
    // The default branch's name as a chip, unless there isn't one ("the default branch").
    const onBaseName = base.ref ? code(base.name) : base.name;
    this.app.confirm = {
      title: `Delete branch ${name}?`,
      message: ref?.isDefault
        ? "This is the repository's default branch."
        : ref?.merged
          ? msg`It's merged into ${onBaseName}, so no commits are lost.`
          : onBase
            ? msg`Everything it changes is on ${onBaseName} (squash- or rebase-merged), so nothing is lost.`
            : msg`${gone ? msg`Its remote branch, ${code(gone)}, was deleted, but it` : "It"} has work that isn't on ${onBaseName}${upstream && msg` (unless it's on ${code(upstream)})`}. That work is lost if you delete it.`,
      items: [name],
      confirmLabel: "Delete branch",
      option: upstream
        ? { label: msg`Also delete ${code(upstream)}`, get: () => remoteToo.value, set: (v) => (remoteToo.value = v) }
        : undefined,
      run: async () => {
        await api.deleteBranch(repo, name, remoteToo.value);
        this.app.confirm = null;
        this.app.showToast(remoteToo.value ? `Deleted ${name} and ${upstream}` : `Deleted branch ${name}`);
        await this.afterBranchDeleted(repo, [name, ...(remoteToo.value && upstream ? [upstream] : [])]);
      },
    };
  }

  /** Delete local branches (the clean-up dialog). git's -D, so the dialog warns about unmerged ones first. */
  async deleteBranches(repo: string, refs: BranchRef[]) {
    const deleted: BranchRef[] = [];
    const failed: string[] = [];
    for (const b of refs) {
      try {
        await api.deleteBranch(repo, b.name, false);
        deleted.push(b);
      } catch (e) {
        failed.push(`${b.name}: ${errMsg(e)}`);
      }
    }
    const what = (list: BranchRef[]) => (list.length === 1 ? list[0].name : `${list.length} branches`);
    if (deleted.length) {
      this.app.showToast(
        `Deleted ${what(deleted)}` + (failed.length ? `; couldn't delete ${failed.join("; ")}` : ""),
        failed.length ? 8000 : undefined,
      );
    } else if (failed.length) {
      this.app.showToast(`Couldn't delete ${failed.join("; ")}`, 8000);
    }
    await this.afterBranchDeleted(
      repo,
      deleted.map((b) => b.name),
    );
  }

  /** Delete a branch from its remote (`origin/feature`), after confirming. */
  requestDeleteRemoteBranch(name: string) {
    const repo = this.selectedRepo!;
    this.app.confirm = {
      title: `Delete ${name}?`,
      message: "Deletes the branch on the remote, for everyone who uses it. Local branches aren't affected.",
      items: [name],
      confirmLabel: "Delete from remote",
      run: async () => {
        await api.deleteRemoteBranch(repo, name);
        this.app.confirm = null;
        this.app.showToast(`Deleted ${name}`);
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

  /** A local branch was renamed: keep a view of it pointed at the new name. */
  branchRenamed(repo: string, old: string, newName: string) {
    if (this.selectedRepo !== repo || this.viewRef !== old) return;
    const overrides = this.app.baseOverrides;
    const oldKey = this.viewKey;
    this.viewRef = newName;
    if (overrides[oldKey]) {
      overrides[this.viewKey] = overrides[oldKey];
      delete overrides[oldKey];
      saveJson("gw.base", overrides);
    }
  }

  /**
   * A fetch, pull or push changed the selected repo's refs: refresh now. The
   * watcher would pick the change up too; this makes it immediate.
   */
  async afterRefsMoved() {
    await this.app.changed("", { git: true, files: false });
    this.loadBranches();
  }

  // --- choosing what to show ------------------------------------------------
  /** Pick a repo: reopen its last-used worktree (or the main one). */
  async selectRepo(repo: string) {
    this.sidebarPanel = "worktrees";
    if (repo !== this.selectedRepo) this.branchRefs = [];
    // Only the selected repo is watched, so another repo's worktrees and
    // badges may be out of date: re-read them (waiting only the first time).
    if (!this.app.worktrees[repo]?.length) await this.app.refreshWorktrees(repo);
    else this.app.refreshWorktrees(repo);
    const wts = (this.app.worktrees[repo] ?? []).filter(usable);
    const last = this.app.lastWorktree[repo];
    const wt = wts.find((w) => w.path === last) ?? wts.find((w) => w.isMain) ?? wts[0];
    if (wt) await this.selectWorktree(repo, wt.path);
    else {
      this.selectedRepo = repo;
      this.selectedWorktree = null;
      this.viewRef = null;
      this.clearHistory();
      this.app.saveTabs();
    }
  }

  async selectWorktree(repo: string, worktree: string) {
    if (this.selectedRepo === repo && this.selectedWorktree === worktree && !this.viewRef) return;
    this.viewRef = null;
    this.app.lastWorktree[repo] = worktree;
    saveJson("gw.lastWt", this.app.lastWorktree);
    this.selectedRepo = repo;
    this.selectedWorktree = worktree;
    this.baseExpanded = this.baseAutoOpened = this.baseChosen = false;
    this.previewPath = null;
    this.dirtyMap = {};
    this.commitChecked = {};
    this.commitAmend = false;
    this.app.saveTabs();
    if (this.layout.middle === "files") this.loadDirty();
    this.app.ensureWatch();
    this.loadRebase();
    this.loadPullInfo();
    this.loadUserEmail();
    await this.reloadLog();
  }

  /** The email commits here are made with (to de-emphasise your own commits). */
  loadUserEmail() {
    const worktree = this.selectedWorktree;
    if (!worktree) return;
    api
      .getUserEmail(worktree)
      .then((e) => {
        if (this.selectedWorktree === worktree) this.userEmail = e;
      })
      .catch(() => (this.userEmail = null));
  }

  /** Explore a branch's history without a worktree. */
  async selectBranch(repo: string, ref: string) {
    const wts = this.app.worktrees[repo] ?? [];
    // A branch already checked out somewhere: just open that worktree.
    const checkedOut = wts.find((w) => w.branch === ref);
    if (checkedOut) return this.selectWorktree(repo, checkedOut.path);
    const main = this.app.mainWorktree(repo);
    if (!main) {
      // No worktree to read it through (the repo couldn't be listed). Keep the
      // repo and branch, so the tab isn't saved empty; show() tries again.
      this.selectedRepo = repo;
      this.selectedWorktree = null;
      this.viewRef = ref;
      this.clearHistory();
      this.app.saveTabs();
      return;
    }
    const otherRepo = repo !== this.selectedRepo;
    this.selectedRepo = repo;
    this.selectedWorktree = main.path;
    this.viewRef = ref;
    // Another repo's branches: its list (what the branch tracks, where it points) is needed to show it.
    if (otherRepo) {
      this.branchRefs = [];
      this.loadBranches();
    }
    this.baseExpanded = this.baseAutoOpened = this.baseChosen = false;
    this.previewPath = null;
    this.commitChecked = {};
    this.app.saveTabs();
    this.app.ensureWatch();
    await this.reloadLog();
  }

  /** Show nothing (the selected repo was removed). */
  clearSelection() {
    this.selectedRepo = null;
    this.selectedWorktree = null;
    this.viewRef = null;
    this.clearHistory();
    this.app.saveTabs();
  }

  /** Change what this worktree is compared against (null = auto-detect). */
  async setBase(base: string | null) {
    const key = this.viewKey;
    if (!key) return;
    const overrides = this.app.baseOverrides;
    if (base) overrides[key] = base;
    else delete overrides[key];
    saveJson("gw.base", overrides);
    await this.reloadLog();
  }

  // --- live updates ---------------------------------------------------------
  /** The selected worktree's refs as of the last refresh (see refresh()). */
  private refsSeen: { path: string | null; key: string | null } = { path: null, key: null };

  /** Pick up changes to the selected worktree's git state (HEAD, refs, index). */
  async refresh() {
    const repo = this.selectedRepo;
    const wtPath = this.selectedWorktree;
    if (!repo || !wtPath) return;
    const prevHead = this.currentWorktree?.head;
    const [, refs] = await Promise.all([
      this.app.refreshWorktrees(repo, false),
      api.refsFingerprint(wtPath).catch(() => null),
    ]);
    if (this.selectedWorktree !== wtPath) return;
    if (this.settleIfGone()) return;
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
    this.loadPullInfo();
    const dirty = await this.app.recount(wtPath);
    if (this.currentWorktree?.head !== prevHead || refsMoved) {
      await this.reloadLog(true);
      return;
    }
    // HEAD didn't move, but the base branch may have (fetch, or a commit on
    // main in another worktree): refresh ahead/behind and the fork point.
    const wt = this.currentWorktree;
    const info = await api
      .getBranchInfo(wtPath, wt?.branch ?? null, this.app.baseOverrides[wtPath] ?? null, null)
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
   * The selected worktree was removed behind the app's back (from a terminal,
   * or by an agent tidying up after itself). The panes then say so, with a
   * way to another worktree (`GoneNotice`), rather than showing git's errors
   * about a missing folder. Moving on is left to the user: switching for them
   * would be easy to miss. Not set while the repo's worktree list is unknown
   * or unreadable.
   */
  worktreeGone = $derived.by(() => {
    const repo = this.selectedRepo;
    const path = this.selectedWorktree;
    if (!repo || !path || this.viewRef || this.app.worktreeErrors[repo]) return false;
    const wts = this.app.worktrees[repo];
    if (!wts) return false;
    const wt = wts.find((w) => w.path === path);
    return !wt || wt.prunable;
  });

  /**
   * A branch (or tag) opened from the sidebar that was deleted behind the
   * app's back. Holds the name, so it no longer applies once another one is
   * shown.
   */
  private refGone = $state<string | null>(null);

  /** What has gone from under the view, for `GoneNotice`. */
  gone = $derived<"worktree" | "branch" | null>(
    this.worktreeGone ? "worktree" : this.viewRef && this.refGone === this.viewRef ? "branch" : null,
  );

  /** If what's shown has gone, clear what was loaded from it (and its errors). */
  private settleIfGone(): boolean {
    if (!this.gone) return false;
    this.clearHistory();
    this.changesError = null;
    this.pairError = null;
    this.loadingChanges = false;
    return true;
  }

  /**
   * A git command failed: if that's because the worktree or branch shown has
   * gone, show that instead of the error.
   */
  private checkingGone = false;
  private async checkGone() {
    const repo = this.selectedRepo;
    const ref = this.viewRef;
    if (this.checkingGone || !repo || !this.selectedWorktree) return;
    this.checkingGone = true;
    try {
      if (ref) {
        // Read the lists here rather than through loadBranches, which treats a
        // failed read as no branches: that would call a branch gone when git
        // only failed to list them.
        const main = this.app.mainWorktree(repo);
        if (!main) return;
        let refs: BranchRef[], tags: Tag[];
        try {
          [refs, tags] = await Promise.all([api.listBranchRefs(main.path), api.listTags(main.path)]);
        } catch {
          return;
        }
        if (repo !== this.selectedRepo || ref !== this.viewRef) return;
        this.branchRefs = refs;
        this.tags = tags;
        if (!refs.some((b) => b.name === ref) && !tags.some((t) => t.name === ref)) this.refGone = ref;
      } else {
        await this.app.refreshWorktrees(repo, false);
        if (repo !== this.selectedRepo) return;
      }
      this.settleIfGone();
    } finally {
      this.checkingGone = false;
    }
  }

  /** Working files changed: update the badge and any uncommitted view. */
  async refreshFiles() {
    const wt = this.selectedWorktree;
    if (!wt || this.worktreeGone) return;
    // In the file browser, one status listing gives both the badge count and
    // the per-file markers; otherwise a count is all that's needed.
    const dirty = this.layout.middle === "files" ? await this.loadDirty() : await this.app.recount(wt);
    // Resolving conflicts in an editor changes files: keep the banner current.
    if (this.rebase || this.merge) this.loadRebase();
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
  afterFilesChanged(reloadDirty = true) {
    this.fsTick++;
    if (reloadDirty && this.layout.middle === "files") this.loadDirty();
    if (this.previewPath) this.previewFile(this.previewPath);
  }

  // --- history --------------------------------------------------------------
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

  private clearHistory() {
    this.branchInfo = null;
    this.unpushed = new Set();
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
      this.baseExpanded = this.baseChosen = true;
      this.baseAutoOpened = false;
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
        this.app.baseOverrides[this.viewKey] ?? null,
        this.viewRef,
      );
      if (!current()) return;
      // Looked up alongside the history, so it costs no time of its own.
      const unpushed =
        (!info.mergeBase || info.onBase) && !this.viewRef
          ? api.unpushedCommits(wtPath).catch(() => [])
          : Promise.resolve([]);
      const range = info.mergeBase && !info.onBase ? `${info.mergeBase}..${head}` : head;
      const query = this.historyFilter.trim();
      const branch = new CommitPager(wtPath, range, true, query);
      const baseHistory = info.mergeBase ? new CommitPager(wtPath, info.mergeBase, false, query) : null;
      await branch.more(current);
      if (!current()) return;
      const open = this.autoOpenBase(info.mergeBase && !info.onBase && !query ? branch : null, prevSelection);
      if (open.expanded || query) await baseHistory?.more(current);
      if (!current()) return;
      this.baseExpanded = open.expanded;
      this.baseAutoOpened = open.autoOpened;
      const unpushedShas = await unpushed;
      if (!current()) return;
      this.branchInfo = info;
      this.unpushed = new Set(unpushedShas);
      this.branch = branch;
      this.baseHistory = baseHistory;
      this.logError = null;
      // A deleted branch that's back (made again with the same name).
      this.refGone = null;
    } catch (e) {
      if (current()) {
        if (keepSelection) this.clearHistory();
        // Already known to be gone: keep saying so, not git's error.
        if (!this.settleIfGone()) {
          this.logError = errMsg(e);
          this.checkGone();
        }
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
    // Commits shown on their own, not being in this history (revealCommit), stay through a refresh.
    const held = keepSelection ? this.heldCommits.filter((c) => prevSelection.includes(c.sha)) : [];
    if (!valid.length && held.length && held.length === prevSelection.length) {
      this.heldCommits = held;
      this.selection = prevSelection;
      this.anchor = this.cursor = prevSelection[prevSelection.length - 1];
      await this.loadChanges(true);
    } else if (valid.length) {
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

  /**
   * Whether to open the earlier commits: open when the branch has none of its own (`branch`, its commits since the
   * base), so there's something to see; closed again if it gets some, unless one of them is selected. Only works it
   * out, so the reload can apply it together with the history it's for.
   */
  private autoOpenBase(branch: CommitPager | null, selection: string[]) {
    const keep = { expanded: this.baseExpanded, autoOpened: this.baseAutoOpened };
    if (!branch || this.baseChosen) return keep;
    const own = branch.commits.length > 0 || branch.hasMore;
    if (!own && !this.baseExpanded) return { expanded: true, autoOpened: true };
    if (own && this.baseAutoOpened) {
      const onEarlier = selection.some((id) => this.baseHistory?.commits.some((c) => c.sha === id));
      return { expanded: onEarlier, autoOpened: false };
    }
    return keep;
  }

  async toggleBaseExpanded() {
    if (this.filteringHistory) return; // a search always lists the base branch's matches
    this.baseAutoOpened = false;
    this.baseChosen = true;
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

  // --- history editing ------------------------------------------------------
  /**
   * True if `sha` is safe to rewrite (Edit message, Combine): one of this branch's own commits, above its base,
   * or on a branch with no base of its own (main), one that no remote has yet.
   */
  canRewrite(sha: string) {
    if (this.viewRef) return false; // no worktree to rewrite in
    if (this.hasBase) return !!this.branch?.commits.some((c) => c.sha === sha);
    return this.unpushed.has(sha);
  }

  /**
   * The selection as a run of consecutive commits that can be rewritten (newest first), if it is one with at
   * least two commits. Used to offer "Combine".
   */
  get selectedRun(): Commit[] | null {
    const commits = this.branch?.commits ?? [];
    const idx = this.selection.map((id) => commits.findIndex((c) => c.sha === id)).sort((a, b) => a - b);
    if (idx.length < 2 || idx.some((i) => i < 0)) return null;
    if (!idx.every((v, i) => i === 0 || v === idx[i - 1] + 1)) return null;
    const run = idx.map((i) => commits[i]);
    if (!run.every((c) => this.canRewrite(c.sha))) return null;
    // While searching, neighbours in the list may have other commits between them.
    if (this.filteringHistory && !run.every((c, i) => i === 0 || run[i - 1].parents[0] === c.sha)) return null;
    return run;
  }

  /** After rewriting history: reload and select the rewritten commit. */
  private async afterRewrite(newSha: string) {
    if (this.selectedRepo) await this.app.refreshWorktrees(this.selectedRepo);
    await this.reloadLog();
    if (this.rows.some((r) => r.id === newSha)) this.selectRow(newSha);
  }

  async rewordCommit(sha: string, message: string) {
    const wt = this.selectedWorktree;
    if (!wt) return;
    const newSha = await api.rewordCommit(wt, sha, message);
    await this.afterRewrite(newSha);
    this.app.showToast("Commit message updated");
  }

  /** Move the current branch to `sha` (see ResetDialog for the modes). */
  async resetTo(sha: string, mode: "soft" | "mixed" | "hard") {
    const wt = this.selectedWorktree;
    if (!wt) return;
    const undone = await api.resetTo(wt, sha, mode);
    // Undoing the last commit: put its message back for the redo, unless
    // something has already been typed.
    const drafts = this.app.commitDrafts;
    if (undone && !(drafts[wt] ?? "").trim()) drafts[wt] = undone;
    if (this.selectedRepo) await this.app.refreshWorktrees(this.selectedRepo, false);
    await this.app.recount(wt);
    await this.reloadLog();
    // After a soft/mixed reset the work is now uncommitted: show it.
    if (mode !== "hard" && this.rows.some((r) => r.id === WORKTREE)) this.selectRow(WORKTREE);
    this.app.showToast(`Reset to ${shortSha(sha)}`);
  }

  async squashCommits(oldest: string, newest: string, message: string) {
    const wt = this.selectedWorktree;
    if (!wt) return;
    const newSha = await api.squashCommits(wt, oldest, newest, message);
    await this.afterRewrite(newSha);
    this.app.showToast("Commits combined");
  }

  // --- selection ------------------------------------------------------------
  private posOf(id: string) {
    return this.navIds.indexOf(id);
  }

  /**
   * Select a commit another app asked for (Store.openRequest). If it's in the history shown, the list loads as
   * far as it (opening the earlier commits if it's among them) and scrolls to it. Otherwise, or past
   * REVEAL_PAGES, it's selected on its own, so its changes still show. False if it isn't in this history.
   */
  async revealCommit(found: FoundCommit): Promise<boolean> {
    const sha = found.commit.sha;
    const token = this.logToken;
    const current = () => token === this.logToken;
    const listed = () => this.rows.some((r) => r.id === sha);
    if (found.onHead && !this.filteringHistory) {
      if (found.onBase && this.hasBase && !this.baseExpanded) {
        this.baseExpanded = this.baseChosen = true;
        this.baseAutoOpened = false;
      }
      for (let pages = 0; !listed() && this.hasMore && pages < REVEAL_PAGES && current();) {
        // A page already on its way (the list scrolled near its end): wait for it rather than count it.
        if (this.loadingLog) await new Promise((r) => setTimeout(r, 50));
        else {
          await this.loadMore();
          pages++;
        }
      }
      if (!current()) return false;
      if (listed()) {
        await this.selectRow(sha);
        this.revealTick++;
        return true;
      }
    }
    if (!current()) return false;
    this.heldCommits = [found.commit];
    this.selection = [sha];
    this.anchor = this.cursor = sha;
    await this.loadChanges();
    return found.onHead;
  }

  /** `keepFile`: stay on the open file if the new selection changed it too (live refreshes). */
  selectRow(id: string | null, keepFile = false) {
    this.heldCommits = [];
    this.selection = id ? [id] : [];
    this.anchor = this.cursor = id;
    return this.loadChanges(keepFile);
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
      // A file previewed from the browser stays on screen.
      if (keepFile && this.previewPath) return;
      const current = keepFile ? this.selectedFile : null;
      const keep = current && files.find((f) => f.path === current.path);
      this.selectFile(keep || this.visibleFiles[0] || files[0] || null, !!keep);
    } catch (e) {
      if (token === this.changesToken) {
        this.changesError = errMsg(e);
        this.checkGone();
      }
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
      if (token === this.pairToken) {
        this.pairError = errMsg(e);
        this.checkGone();
      }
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

  toggleDir(path: string) {
    this.collapsedDirs[path] = !this.collapsedDirs[path];
  }
}
