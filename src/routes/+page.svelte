<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import {
    store,
    applyZoom,
    applyBarColor,
    applyStripColor,
    applyDiffColors,
    applyTheme,
    DEFAULT_PREFS,
  } from "#lib/store.svelte.ts";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "#lib/api.ts";
  import { forgetBlames } from "#lib/lineBlame.ts";
  import { initHome } from "#lib/paths.ts";
  import { keys, mac, mod, reviewTip } from "#lib/shortcuts.ts";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import SettingsDialog from "#lib/components/SettingsDialog.svelte";
  import AboutDialog from "#lib/components/AboutDialog.svelte";
  import { openMenuFromKeyboard } from "#lib/components/ContextMenu.svelte";
  import FileBrowser from "#lib/components/FileBrowser.svelte";
  import HistoryModal from "#lib/components/HistoryModal.svelte";
  import PullRequestComments from "#lib/components/review/PullRequestComments.svelte";
  import FinishReviewDialog from "#lib/components/review/FinishReviewDialog.svelte";
  import RepoSettingsDialog from "#lib/components/manage/RepoSettingsDialog.svelte";
  import ConfirmDialog from "#lib/components/ConfirmDialog.svelte";
  import CloneDialog from "#lib/components/manage/CloneDialog.svelte";
  import PullRequestDialog from "#lib/components/manage/PullRequestDialog.svelte";
  import NewWorktreeDialog from "#lib/components/manage/NewWorktreeDialog.svelte";
  import PullDialog from "#lib/components/manage/PullDialog.svelte";
  import SquashCommitDialog from "#lib/components/manage/SquashCommitDialog.svelte";
  import BlameModal from "#lib/components/BlameModal.svelte";
  import EditFileModal from "#lib/components/EditFileModal.svelte";
  import RenameFileDialog from "#lib/components/RenameFileDialog.svelte";
  import MarkdownPreviewModal from "#lib/components/MarkdownPreviewModal.svelte";
  import Sidebar from "#lib/components/Sidebar.svelte";
  import CommitList from "#lib/components/CommitList.svelte";
  import FileList from "#lib/components/FileList.svelte";
  import DiffPane from "#lib/components/DiffPane.svelte";
  import Splitter from "#lib/components/Splitter.svelte";
  import Icon from "#lib/components/Icon.svelte";
  import TitleBar from "#lib/components/TitleBar.svelte";
  import TabIcon from "#lib/components/TabIcon.svelte";
  import type { View } from "#lib/view.svelte.ts";
  import { commandFor } from "#lib/appMenu.ts";
  import { isPreviewKey } from "#lib/fileMenu.ts";
  import CrashScreen from "#lib/components/CrashScreen.svelte";
  import { logError } from "#lib/crash.ts";

  function loadSizes() {
    try {
      return { left: 260, middle: 620, history: 0.6, ...JSON.parse(localStorage.getItem("gw.sizes") ?? "{}") };
    } catch {
      return { left: 260, middle: 620, history: 0.6 };
    }
  }
  const initial = loadSizes();
  let left = $state<number>(initial.left);
  let middle = $state<number>(initial.middle);
  /** Fraction of the middle column given to the history list. */
  let history = $state<number>(initial.history);
  let middleEl = $state<HTMLDivElement>();
  let initError = $state<string | null>(null);

  const save = () => {
    try {
      localStorage.setItem("gw.sizes", JSON.stringify({ left, middle, history }));
    } catch {}
  };
  const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

  const RAIL = 34;
  /** Width of the seams between panes (`--seam` in app.css). */
  const SEP = "var(--seam)";
  let docked = $derived(store.view.layout.sidebarDocked);
  let browsing = $derived(store.view.layout.middle === "files" && !store.view.viewRef);
  let collapsedHistory = $derived(store.view.layout.historyCollapsed && !browsing);

  // Native menu items (see src-tauri/src/menu.rs) arrive as events.
  function onMenu(id: string) {
    const p = store.prefs;
    switch (id) {
      case "settings":
        store.showSettings = true;
        break;
      case "about":
        store.showAbout = true;
        break;
      case "check_updates":
        store.checkForUpdates(true);
        break;
      case "refresh":
        store.refreshEverything();
        break;
      case "reload":
        location.reload();
        break;
      case "toggle_sidebar":
        store.view.toggleSidebar();
        break;
      case "review_mode":
        store.view.toggleReviewMode();
        break;
      case "search_files":
        if (!dialogOpen()) store.view.searchFiles();
        break;
      case "toggle_files":
        if (!dialogOpen()) store.view.toggleMiddleMode();
        break;
      case "ui_zoom_in":
        store.setUiScale(p.uiScale + 0.1, true);
        break;
      case "ui_zoom_out":
        store.setUiScale(p.uiScale - 0.1, true);
        break;
      case "ui_zoom_reset":
        store.setUiScale(DEFAULT_PREFS.uiScale, true);
        break;
      case "diff_zoom_in":
        store.setDiffFontSize(p.diffFontSize + 1, true);
        break;
      case "diff_zoom_out":
        store.setDiffFontSize(p.diffFontSize - 1, true);
        break;
      case "diff_zoom_reset":
        store.setDiffFontSize(DEFAULT_PREFS.diffFontSize, true);
        break;
      case "quit":
      case "close_window":
        getCurrentWindow().close();
        break;
      case "new_tab":
        store.turnOnTabs();
        store.newTab();
        break;
      case "close_tab":
        // The quick editor and Markdown preview close first, so unsaved
        // edits aren't thrown away with the tab.
        if (store.view.closeEditor) {
          store.view.closeEditor();
          break;
        }
        if (store.view.mdPreviewTarget) {
          store.view.mdPreviewTarget = null;
          break;
        }
        // Any other dialog closes, not the tab behind it. It's sent Escape, so
        // it closes its own way (a busy one stays open, unsaved edits are asked about).
        if (closeTopDialog()) break;
        // Without tabs (or with none open), ⌘W closes the window as usual.
        if (store.prefs.tabs && store.views.length) store.closeTab();
        else getCurrentWindow().close();
        break;
      case "find_pull_request":
        store.findPullRequestHere();
        break;
      case "reopen_tab":
        store.reopenClosedTab();
        break;
      case "next_tab":
        store.stepTab(1);
        break;
      case "prev_tab":
        store.stepTab(-1);
        break;
    }
  }

  // Windows has no native menu, so its shortcuts are handled here (capture
  // phase, so the diff editor can't swallow them first).
  function onMenuKey(e: KeyboardEvent) {
    const id = commandFor(e);
    if (!id) return;
    e.preventDefault();
    e.stopPropagation();
    onMenu(id);
  }

  // --- tabs: keys the menu can't express ---------------------------------
  // Ctrl+Tab steps back through the tabs in the order they were last used
  // while Ctrl is held, showing where it'll land; letting go of Ctrl
  // switches. ⌘1…⌘9 (Ctrl elsewhere) pick a tab by position.
  let switcher = $state.raw<{ list: View[]; index: number } | null>(null);
  const DIALOGS = "[role='dialog'], [role='alertdialog']";
  const dialogOpen = () => !!store.confirm || !!document.querySelector(DIALOGS);

  /**
   * Close the dialog on top, as pressing Escape there would; false if none is
   * open. Dialogs listen for Escape on themselves or on the window, so it's
   * sent from the focused element inside one (else the last one opened) and
   * bubbles to both.
   */
  function closeTopDialog(): boolean {
    const dialogs = [...document.querySelectorAll<HTMLElement>(DIALOGS)];
    if (!dialogs.length) return false;
    const active = document.activeElement;
    const target = active instanceof HTMLElement && active.closest(DIALOGS) ? active : dialogs[dialogs.length - 1];
    target.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    return true;
  }

  function onTabKey(e: KeyboardEvent) {
    if (!store.prefs.tabs) return;
    if (e.key === "Tab" && e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      e.stopPropagation();
      const n = store.mru.length;
      if (n < 2 || dialogOpen()) return;
      const step = e.shiftKey ? -1 : 1;
      const from = switcher ?? { list: store.mru, index: 0 };
      switcher = { list: from.list, index: (from.index + step + n) % n };
      return;
    }
    const cmd = mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
    if (cmd && !e.shiftKey && !e.altKey && /^[1-9]$/.test(e.key) && !dialogOpen()) {
      e.preventDefault();
      e.stopPropagation();
      store.activateNumber(+e.key);
    }
  }

  function finishSwitch() {
    const s = switcher;
    switcher = null;
    // A tab may have closed while the switcher was open.
    if (s && store.views.includes(s.list[s.index])) store.activate(s.list[s.index]);
  }
  const onTabKeyUp = (e: KeyboardEvent) => e.key === "Control" && finishSwitch();

  // ⌘P / Ctrl+P is the Markdown preview key in the file lists. Anywhere else it would reach the web
  // view, which opens a print dialog on Windows. Capture phase, so a handler that stops the key can't
  // let it through; the file lists don't check defaultPrevented.
  const noPrint = (e: KeyboardEvent) => isPreviewKey(e) && e.preventDefault();
  /** Shift+F10 or the menu key opens the focused thing's right-click menu (see ContextMenu). */
  const onMenuOpenKey = (e: KeyboardEvent) => openMenuFromKeyboard(e);

  // The OS window title (Dock, Mission Control, taskbar, Linux's title bar)
  // names what the window shows.
  $effect(() => {
    const t = store.view.fullTitle;
    getCurrentWindow()
      .setTitle(store.view.selectedRepo ? `${t} – Gyttrium` : "Gyttrium")
      .catch(() => {});
  });

  // The window's background colour shows while it resizes, before the page
  // redraws, so keep it in step with the header bars and the title strip.
  const darkMedia = window.matchMedia("(prefers-color-scheme: dark)");
  function syncTitleBar() {
    const bar = getComputedStyle(document.documentElement).getPropertyValue("--bg-bar").trim();
    if (bar)
      getCurrentWindow()
        .setBackgroundColor(bar)
        .catch(() => {});
  }
  $effect(() => {
    store.prefs.barColor;
    requestAnimationFrame(syncTitleBar);
  });

  /**
   * Cmd/Ctrl+C (or Edit › Copy) on a selected item copies something useful:
   * commits → SHAs, changed files → paths, worktree/repo → path, branch →
   * name. Text selections, inputs and the diff editor copy as normal.
   */
  function onCopy(e: ClipboardEvent) {
    const ae = document.activeElement as HTMLElement | null;
    if (!ae || ae.closest("input, textarea, [contenteditable], .monaco-editor")) return;
    if (window.getSelection()?.toString()) return;
    let text = "";
    let what = "";
    const tagged = ae.closest<HTMLElement>("[data-copy]");
    if (tagged?.dataset.copy) {
      text = tagged.dataset.copy;
      what = "Copied";
    } else if (ae.closest(".history .viewport")) {
      const shas = store.view.selection.filter((id) => id !== "SINCE" && id !== "WORKTREE");
      text = shas.join("\n");
      what = shas.length > 1 ? `Copied ${shas.length} SHAs` : "Copied SHA";
    } else if (ae.closest(".files .list")) {
      const paths = store.view.fileSel.length
        ? store.view.fileSel
        : store.view.selectedFile
          ? [store.view.selectedFile.path]
          : [];
      text = paths.join("\n");
      what = paths.length > 1 ? `Copied ${paths.length} paths` : "Copied path";
    }
    if (!text) return;
    e.preventDefault();
    e.clipboardData?.setData("text/plain", text);
    store.showToast(what === "Copied" ? `Copied ${text.length > 60 ? "…" + text.slice(-57) : text}` : what);
  }

  // macOS: dragging an empty part of the title strip moves the window (it's
  // an overlay, so the system doesn't). Only the strip: the pane headers
  // under it are for selecting their text. The drag starts only once the
  // pointer moves, so a plain click in the strip still reaches the page.
  // (Double-clicks on the title strip: see TitleBar.svelte.)
  const DRAG_START = 5;
  let press: { x: number; y: number } | null = null;

  function onHeaderMouseDown(e: MouseEvent) {
    if (!mac || e.button !== 0) return;
    const t = e.target as HTMLElement;
    if (t.closest("button, input, select, textarea, a, label, [role='button'], [role='tab'], [role='dialog'], .seg"))
      return;
    if (!t.closest(".titlebar")) return;
    press = { x: e.clientX, y: e.clientY };
  }

  function onHeaderMouseMove(e: MouseEvent) {
    if (!press) return;
    if (!(e.buttons & 1)) {
      press = null;
      return;
    }
    if (Math.abs(e.clientX - press.x) + Math.abs(e.clientY - press.y) < DRAG_START) return;
    press = null;
    getCurrentWindow().startDragging();
  }

  function onHeaderMouseUp() {
    press = null;
  }

  // Cmd/Ctrl + scroll (and trackpad pinch, which arrives as ctrl+wheel):
  // over the diff it sizes the code, anywhere else the whole interface.
  // The first event after a pause is a step of its own, so each click of a mouse wheel counts (on macOS a click
  // can be only a few pixels). A trackpad or a fast-spun wheel sends an event every frame or so, with no pause,
  // and steps every WHEEL_STEP pixels. One event is at most one step: a click of a Windows wheel is 100px, and
  // should still be one size.
  const WHEEL_STEP = 40;
  const WHEEL_PAUSE = 80;
  let wheelAcc = 0;
  let wheelLast = 0;
  function onWheel(e: WheelEvent) {
    if (!(e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    e.stopPropagation();
    const delta =
      e.deltaY * (e.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 : e.deltaMode === WheelEvent.DOM_DELTA_PAGE ? 400 : 1);
    if (!delta) return;
    const paused = e.timeStamp - wheelLast > WHEEL_PAUSE;
    wheelLast = e.timeStamp;
    // Start again after a pause or on a change of direction.
    if (paused || Math.sign(delta) !== Math.sign(wheelAcc)) wheelAcc = 0;
    wheelAcc += delta;
    if (!paused && Math.abs(wheelAcc) < WHEEL_STEP) return;
    const dir = wheelAcc < 0 ? 1 : -1;
    wheelAcc = paused ? 0 : wheelAcc % WHEEL_STEP;
    const overDiff = (e.target as Element)?.closest?.(".diff .body");
    if (overDiff) store.setDiffFontSize(store.prefs.diffFontSize + dir * 0.5, true);
    else store.setUiScale(store.prefs.uiScale + dir * 0.05, true);
  }
  // The webview's own right-click menu is a browser's (Reload, Back, Inspect Element), which makes no sense
  // in the app, and Reload would throw its state away. Keep it only where it helps: text fields (cut, copy,
  // paste, spelling) and selected text (copy, look up). Our own menus have already called preventDefault.
  // In dev builds Shift+right-click still gives the full menu, for Inspect Element.
  function onContextMenu(e: MouseEvent) {
    if (e.defaultPrevented || (import.meta.env.DEV && e.shiftKey)) return;
    const target = e.target as Element | null;
    if (target?.closest?.("input, textarea, [contenteditable]:not([contenteditable='false'])")) return;
    const sel = window.getSelection();
    if (sel && !sel.isCollapsed && target && sel.containsNode(target, true)) return;
    e.preventDefault();
  }

  let wt = $derived(store.view.currentWorktree);

  onMount(() => {
    initHome()
      .then(() => store.init())
      .catch((e) => (initError = String(e)));
    applyZoom(store.prefs.uiScale);
    applyBarColor(store.prefs.barColor);
    applyStripColor(store.prefs.stripColor);
    applyDiffColors(store.prefs.diffColors);
    applyTheme(store.prefs.theme);
    // Dev builds aren't releases, so don't offer to replace them.
    const updateTimer =
      !import.meta.env.DEV && store.prefs.checkUpdates ? setTimeout(() => store.checkForUpdates(false), 5000) : 0;
    document.addEventListener("copy", onCopy);
    // Windows and Linux have no menu bar, so the page handles its shortcuts.
    if (!mac) window.addEventListener("keydown", onMenuKey, { capture: true });
    window.addEventListener("keydown", onTabKey, { capture: true });
    window.addEventListener("keyup", onTabKeyUp, { capture: true });
    window.addEventListener("keydown", noPrint, { capture: true });
    window.addEventListener("keydown", onMenuOpenKey);
    window.addEventListener("blur", finishSwitch);
    window.addEventListener("mousedown", onHeaderMouseDown);
    window.addEventListener("mousemove", onHeaderMouseMove);
    window.addEventListener("mouseup", onHeaderMouseUp);
    window.addEventListener("contextmenu", onContextMenu);
    darkMedia.addEventListener("change", syncTitleBar);
    const unlisten = listen<string>("menu", (e) => onMenu(e.payload));
    // Capture phase so Monaco can't swallow it first; non-passive to block page zoom.
    window.addEventListener("wheel", onWheel, { capture: true, passive: false });
    // Live updates from the file watcher; queued while the window is hidden
    // and applied when it's visible again.
    const unlistenFs = listen<{ worktree: string; git: boolean; files: boolean; config: boolean }>("fs-change", (e) => {
      if (e.payload.git) forgetBlames();
      store.onFsChange(e.payload);
    });
    // A watched folder (e.g. ~/dev) gained or lost a repo.
    const unlistenRepos = listen("repos-changed", async () => {
      await store.reloadRepos();
      api.refreshRootWatch();
    });
    // Links (gyttrium://open?…) and command lines from other apps: any that started the app, then each new one.
    const unlistenOpen = listen("open-request", () => store.takeOpenRequests());
    store.takeOpenRequests();
    // A panic outside a command (a watcher thread, say), which nothing else would report.
    const unlistenPanic = listen<string>("internal-error", (e) => store.showToast(e.payload, 10000));
    const stopAutoFetch = store.startAutoFetch();
    const onFocus = () => store.onActivate();
    const onVisible = () => document.visibilityState === "visible" && store.onActivate();
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      clearTimeout(updateTimer);
      stopAutoFetch();
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("copy", onCopy);
      window.removeEventListener("keydown", onMenuKey, { capture: true });
      window.removeEventListener("keydown", onTabKey, { capture: true });
      window.removeEventListener("keyup", onTabKeyUp, { capture: true });
      window.removeEventListener("keydown", noPrint, { capture: true });
      window.removeEventListener("keydown", onMenuOpenKey);
      window.removeEventListener("blur", finishSwitch);
      window.removeEventListener("mousedown", onHeaderMouseDown);
      window.removeEventListener("mousemove", onHeaderMouseMove);
      window.removeEventListener("mouseup", onHeaderMouseUp);
      window.removeEventListener("contextmenu", onContextMenu);
      darkMedia.removeEventListener("change", syncTitleBar);
      document.removeEventListener("visibilitychange", onVisible);
      unlistenFs.then((f) => f());
      unlistenRepos.then((f) => f());
      unlistenPanic.then((f) => f());
      unlistenOpen.then((f) => f());
      window.removeEventListener("wheel", onWheel, { capture: true });
      unlisten.then((f) => f());
    };
  });
</script>

<!-- A component that throws shows the crash screen instead of a blank or broken window. -->
<svelte:boundary onerror={(e) => logError(e)}>
  <div class="window">
    <TitleBar onmenu={onMenu} />
    {#if store.prefs.tabs && !store.views.length}
      <div class="no-tabs">
        <button onclick={() => store.newTab()}><Icon name="plus" /> New tab</button>
        <span class="hint">{mod}T</span>
      </div>
    {:else}
      <!-- Each tab gets fresh components (scroll positions, local state). -->
      {#key store.view}
        <main class="app" style="grid-template-columns: {docked ? left : RAIL}px {SEP} {middle}px {SEP} minmax(0, 1fr)">
          {#if docked}
            <Sidebar />
            <Splitter
              label="Sidebar width"
              value={left}
              min={180}
              max={520}
              onresize={(d) => (left = clamp(left + d, 180, 520))}
              ondone={save}
            />
          {:else}
            <button
              class="rail"
              title={`Show the sidebar (${keys.sidebar})\n${reviewTip}`}
              onclick={() => store.view.toggleSidebar()}
            >
              <Icon name="sidebar" />
              {#if wt}
                {@const repoName = store.repos.find((r) => r.path === store.view.selectedRepo)?.name}
                <span class="rail-label">{repoName ? `${repoName}: ` : ""}{wt.branch ?? wt.head?.slice(0, 7)}</span>
              {/if}
            </button>
            <div class="sep"></div>
          {/if}
          <div
            class="middle"
            bind:this={middleEl}
            style="grid-template-rows: {browsing
              ? 'minmax(0, 1fr)'
              : collapsedHistory
                ? `auto ${SEP} minmax(0, 1fr)`
                : `minmax(0, ${history}fr) ${SEP} minmax(0, ${1 - history}fr)`}"
          >
            {#if browsing}
              <!-- Browsing shows the branch's current files: no changed-files list. -->
              <FileBrowser />
            {:else}
              <CommitList />
              {#if collapsedHistory}
                <div class="sep"></div>
              {:else}
                <Splitter
                  direction="horizontal"
                  label="Commit list height (percent)"
                  value={history * 100}
                  min={15}
                  max={85}
                  onresize={(d) => (history = clamp(history + d / middleEl!.clientHeight, 0.15, 0.85))}
                  ondone={save}
                />
              {/if}
              <FileList />
            {/if}
          </div>
          <Splitter
            label="Commits and changes width"
            value={middle}
            min={360}
            max={window.innerWidth - left - 300}
            onresize={(d) => (middle = clamp(middle + d, 360, window.innerWidth - left - 300))}
            ondone={save}
          />
          <DiffPane />
        </main>
      {/key}
    {/if}
  </div>

  {#if switcher}
    <div class="switcher" role="listbox" aria-label="Tabs">
      {#each switcher.list as v, i (v.id)}
        <div class="switch-item" class:on={i === switcher.index} role="option" aria-selected={i === switcher.index}>
          <TabIcon view={v} />
          <span class="switch-label">{v.tabTitle}</span>
        </div>
      {/each}
    </div>
  {/if}

  {#if store.showSettings}<SettingsDialog />{/if}
  {#if store.showAbout}<AboutDialog onclose={() => (store.showAbout = false)} />{/if}
  {#if store.view.historyTarget}
    {#key store.view.historyTarget}
      <HistoryModal
        path={store.view.historyTarget.path}
        isDir={store.view.historyTarget.isDir}
        sha={store.view.historyTarget.sha}
      />
    {/key}
  {/if}
  {#if store.reviewShown}
    {#key store.reviewShown}<PullRequestComments {...store.reviewShown} />{/key}
  {/if}
  {#if store.finishingReview}
    <FinishReviewDialog session={store.finishingReview} onclose={() => (store.finishingReview = null)} />
  {/if}
  {#if store.reviewSettingsFor}
    <RepoSettingsDialog
      repo={store.reviewSettingsFor}
      section="reviews"
      onclose={() => (store.reviewSettingsFor = null)}
    />
  {/if}
  {#if store.findingPullRequest}
    {@const find = store.findingPullRequest}
    <PullRequestDialog
      repo={find.repo}
      initial={find.initial ?? ""}
      onclose={() => (store.findingPullRequest = null)}
      onworktree={(branch) => {
        store.findingPullRequest = null;
        store.newWorktreeFor = { repo: find.repo, branch };
      }}
    />
  {/if}
  {#if store.newWorktreeFor}
    <NewWorktreeDialog
      repo={store.newWorktreeFor.repo}
      branch={store.newWorktreeFor.branch}
      onclose={() => (store.newWorktreeFor = null)}
    />
  {/if}
  {#if store.cloneDialog}
    {@const clone = store.cloneDialog}
    <CloneDialog
      url={clone.url}
      oncloned={clone.then ? (path) => store.cloned(path, clone.then!) : undefined}
      onclose={() => (store.cloneDialog = null)}
    />
  {/if}
  {#if store.confirm}<ConfirmDialog />{/if}
  {#if store.squashCommit}
    {@const c = store.squashCommit}
    <SquashCommitDialog
      repo={c.repo}
      worktree={c.worktree}
      from={c.from}
      into={c.into}
      onclose={() => (store.squashCommit = null)}
    />
  {/if}
  {#if store.pullChoice}
    {@const c = store.pullChoice}
    <PullDialog repo={c.repo} worktree={c.worktree} info={c.info} onclose={() => (store.pullChoice = null)} />
  {/if}
  {#if store.view.blameTarget}
    {#key store.view.blameTarget}<BlameModal {...store.view.blameTarget} />{/key}
  {/if}
  <!-- Keyed on the view too: each belongs to its tab, even if another tab has the same file open. -->
  {#key store.view}
    {#if store.view.editTarget}
      {#key store.view.editTarget}<EditFileModal {...store.view.editTarget} />{/key}
    {/if}
    {#if store.view.renameTarget}
      {#key store.view.renameTarget}
        <RenameFileDialog path={store.view.renameTarget.path} isDir={store.view.renameTarget.isDir} />
      {/key}
    {/if}
    {#if store.view.mdPreviewTarget}
      {#key store.view.mdPreviewTarget}<MarkdownPreviewModal
          path={store.view.mdPreviewTarget.path}
          rev={store.view.mdPreviewTarget.rev}
        />{/key}
    {/if}
  {/key}

  <!-- Always there, so screen readers announce each toast as it's put in (a live region added along with its
       text often isn't read). -->
  <div class="toast-region" role="status">
    {#if store.toast}
      <div class="toast">
        {store.toast}
        {#if store.toastAction}
          {@const action = store.toastAction}
          <!-- Held while the pointer or the focus is on it, so it can't go as you reach for it. -->
          <button
            onclick={() => action.run()}
            onmouseenter={() => store.pauseToast()}
            onmouseleave={() => store.resumeToast()}
            onfocus={() => store.pauseToast()}
            onblur={() => store.resumeToast()}
          >
            {action.label}
          </button>
        {/if}
      </div>
    {/if}
  </div>

  {#if initError}<div class="error init">{initError}</div>{/if}

  {#snippet failed(error: unknown, reset: () => void)}
    <CrashScreen {error} {reset} />
  {/snippet}
</svelte:boundary>

<style>
  /* The title strip (macOS, Windows) above the panes. */
  .window {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
  }
  /* Tabs on, none open. */
  .no-tabs {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    background: var(--bg);
  }
  .no-tabs button {
    gap: 6px;
    padding: 6px 14px;
  }
  .no-tabs .hint {
    color: var(--fg-dim);
    font-size: 12px;
  }
  /* Ctrl+Tab: the tabs in most-recently-used order. */
  .switcher {
    position: fixed;
    top: 30%;
    left: 50%;
    transform: translateX(-50%);
    z-index: 300;
    min-width: 280px;
    max-width: 480px;
    padding: 5px;
    border: 1px solid var(--border-raised);
    border-radius: 9px;
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
  }
  .switch-item {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 6px 10px;
    border-radius: 5px;
  }
  .switch-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .switch-item.on {
    background: var(--bg-sel);
  }
  .app {
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    flex: 1;
    min-height: 0;
    width: 100vw;
    overflow: hidden;
  }
  .middle {
    display: grid;
    /* Hard-limit both tracks: without minmax(0, …) long file lists or paths
       can stretch the column past its width and slide under the diff pane. */
    grid-template-columns: minmax(0, 1fr);
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .app > :global(:not(.splitter)) {
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .sep {
    background: var(--divider);
  }
  .rail {
    flex-direction: column;
    justify-content: flex-start;
    gap: 10px;
    padding: 10px 0;
    border-radius: 0;
    background: var(--bg-pane);
    color: var(--fg-dim);
  }
  .rail:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .rail-label {
    writing-mode: vertical-rl;
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-height: 70vh;
  }
  .toast {
    position: fixed;
    bottom: 16px;
    left: 50%;
    transform: translateX(-50%);
    /* Above dialogs (350–450), which show toasts too (Copy SHA, History's "isn't in this file's history"). */
    z-index: 500;
    padding: 6px 14px;
    border-radius: 7px;
    background: var(--fg);
    color: var(--bg);
    font-size: 12.5px;
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.2);
    /* Clicks pass through, except on its button. */
    pointer-events: none;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .toast button {
    pointer-events: auto;
    padding: 1px 8px;
    border-radius: 5px;
    color: var(--bg);
    font-weight: 600;
    background: color-mix(in srgb, var(--bg) 18%, transparent);
  }
  .toast button:hover {
    background: color-mix(in srgb, var(--bg) 30%, transparent);
  }
  .init {
    position: fixed;
    bottom: 8px;
    left: 8px;
    right: 8px;
  }
</style>
