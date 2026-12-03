<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { store, applyZoom, applyBarColor, applyTheme, DEFAULT_PREFS } from "#lib/store.svelte.ts";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "#lib/api.ts";
  import { initHome } from "#lib/paths.ts";
  import { keys, mac, reviewTip } from "#lib/shortcuts.ts";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import SettingsDialog from "#lib/components/SettingsDialog.svelte";
  import FileBrowser from "#lib/components/FileBrowser.svelte";
  import HistoryModal from "#lib/components/HistoryModal.svelte";
  import ConfirmDialog from "#lib/components/ConfirmDialog.svelte";
  import BlameModal from "#lib/components/BlameModal.svelte";
  import Sidebar from "#lib/components/Sidebar.svelte";
  import CommitList from "#lib/components/CommitList.svelte";
  import FileList from "#lib/components/FileList.svelte";
  import DiffPane from "#lib/components/DiffPane.svelte";
  import Splitter from "#lib/components/Splitter.svelte";
  import Icon from "#lib/components/Icon.svelte";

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
  let middleEl: HTMLDivElement;
  let initError = $state<string | null>(null);

  const save = () => {
    try {
      localStorage.setItem("gw.sizes", JSON.stringify({ left, middle, history }));
    } catch {}
  };
  const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

  const RAIL = 34;
  /** Width of the seams between panes (keep in step with Splitter.svelte). */
  const SEP = 1;
  let docked = $derived(store.layout.sidebarDocked);
  let browsing = $derived(store.layout.middle === "files" && !store.viewRef);
  let collapsedHistory = $derived(store.layout.historyCollapsed && !browsing);

  // Native menu items (see src-tauri/src/menu.rs) arrive as events.
  function onMenu(id: string) {
    const p = store.prefs;
    switch (id) {
      case "settings":
        store.showSettings = true;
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
        store.toggleSidebar();
        break;
      case "review_mode":
        store.toggleReviewMode();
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
    }
  }

  // macOS: the title bar is transparent (tauri.conf.json), showing the
  // window's background colour — keep that in step with the header bars.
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
      const shas = store.selection.filter((id) => id !== "SINCE" && id !== "WORKTREE");
      text = shas.join("\n");
      what = shas.length > 1 ? `Copied ${shas.length} SHAs` : "Copied SHA";
    } else if (ae.closest(".files .list")) {
      const paths = store.fileSel.length ? store.fileSel : store.selectedFile ? [store.selectedFile.path] : [];
      text = paths.join("\n");
      what = paths.length > 1 ? `Copied ${paths.length} paths` : "Copied path";
    }
    if (!text) return;
    e.preventDefault();
    e.clipboardData?.setData("text/plain", text);
    store.showToast(what === "Copied" ? `Copied ${text.length > 60 ? "…" + text.slice(-57) : text}` : what);
  }

  // macOS: the title bar is coloured like the header row below it, so the two
  // read as one bar. Let empty space in the top header row act like the title
  // bar too: drag it to move the window, double-click it to zoom (or whatever
  // the system's title bar setting says).
  //
  // Clicks are counted here rather than with the event's `detail`: starting a
  // window drag hands the mouse to macOS until the button is released, so the
  // webview can miss the first click's release and report the second click as
  // a new single one. So the drag starts only once the mouse moves, and, as
  // in a real title bar, the zoom happens when the second click is released.
  //
  // A real click often moves a pixel or two while the button is down. Past
  // DRAG_START that asks macOS for a drag, which it ignores once the button is
  // up (macOS 27 logs "Window move completed without beginning"), so such a
  // click must still count towards a double-click. Presses are compared in
  // screen coordinates: after a real drag the window has moved with the
  // pointer, so the next press is far from the last one on screen.
  const DRAG_START = 5;
  const CLICK_SLOP = 6;
  let press: { x: number; y: number; second: boolean } | null = null;
  let lastPress = { x: 0, y: 0, at: -Infinity };
  let clickInterval = 500;

  function onHeaderMouseDown(e: MouseEvent) {
    if (!mac || e.button !== 0) return;
    const t = e.target as HTMLElement;
    if (t.closest("button, input, select, textarea, a, label, [role='button'], [role='dialog'], .seg")) return;
    const head = t.closest(".toolbar");
    // Only the headers along the top edge, not ones further down a pane.
    if (!head || head.getBoundingClientRect().top > 2) return;
    const near = Math.abs(e.screenX - lastPress.x) <= CLICK_SLOP && Math.abs(e.screenY - lastPress.y) <= CLICK_SLOP;
    const second = near && e.timeStamp - lastPress.at <= clickInterval;
    press = { x: e.clientX, y: e.clientY, second };
    // A third click starts counting again, as macOS does.
    lastPress = second ? { x: 0, y: 0, at: -Infinity } : { x: e.screenX, y: e.screenY, at: e.timeStamp };
  }

  function onHeaderMouseMove(e: MouseEvent) {
    if (!press) return;
    if (!(e.buttons & 1)) {
      press = null;
      return;
    }
    if (Math.abs(e.clientX - press.x) + Math.abs(e.clientY - press.y) < DRAG_START) return;
    // Moving cancels a double-click's zoom, as in a real title bar.
    press = null;
    getCurrentWindow().startDragging();
  }

  function onHeaderMouseUp(e: MouseEvent) {
    const p = press;
    press = null;
    if (!p?.second || e.button !== 0) return;
    const win = getCurrentWindow();
    // Read each time, so a change to the system setting applies straight away.
    api
      .titleBarDoubleClick()
      .catch(() => "zoom" as const)
      .then((a) => (a === "zoom" ? win.toggleMaximize() : a === "minimize" ? win.minimize() : null));
  }

  // Cmd/Ctrl + scroll (and trackpad pinch, which arrives as ctrl+wheel):
  // over the diff it sizes the code, anywhere else the whole interface.
  let wheelAcc = 0;
  function onWheel(e: WheelEvent) {
    if (!(e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    e.stopPropagation();
    wheelAcc += e.deltaY;
    const STEP = 40;
    if (Math.abs(wheelAcc) < STEP) return;
    const dir = wheelAcc < 0 ? 1 : -1;
    wheelAcc = 0;
    const overDiff = (e.target as Element)?.closest?.(".diff .body");
    if (overDiff) store.setDiffFontSize(store.prefs.diffFontSize + dir * 0.5, true);
    else store.setUiScale(store.prefs.uiScale + dir * 0.05, true);
  }
  let wt = $derived(store.currentWorktree);

  onMount(() => {
    initHome()
      .then(() => store.init())
      .catch((e) => (initError = String(e)));
    applyZoom(store.prefs.uiScale);
    applyBarColor(store.prefs.barColor);
    applyTheme(store.prefs.theme);
    // Dev builds aren't releases, so don't offer to replace them.
    const updateTimer =
      !import.meta.env.DEV && store.prefs.checkUpdates ? setTimeout(() => store.checkForUpdates(false), 5000) : 0;
    document.addEventListener("copy", onCopy);
    window.addEventListener("mousedown", onHeaderMouseDown);
    window.addEventListener("mousemove", onHeaderMouseMove);
    window.addEventListener("mouseup", onHeaderMouseUp);
    if (mac)
      api.doubleClickInterval().then(
        (ms) => (clickInterval = ms),
        () => {},
      );
    darkMedia.addEventListener("change", syncTitleBar);
    const unlisten = listen<string>("menu", (e) => onMenu(e.payload));
    // Capture phase so Monaco can't swallow it first; non-passive to block page zoom.
    window.addEventListener("wheel", onWheel, { capture: true, passive: false });
    // Live updates from the file watcher; queued while the window is hidden
    // and applied when it's visible again.
    const unlistenFs = listen<{ worktree: string; git: boolean; files: boolean }>("fs-change", (e) =>
      store.onFsChange(e.payload),
    );
    // A watched folder (e.g. ~/dev) gained or lost a repo.
    const unlistenRepos = listen("repos-changed", async () => {
      await store.reloadRepos();
      api.refreshRootWatch();
    });
    const onFocus = () => store.onActivate();
    const onVisible = () => document.visibilityState === "visible" && store.onActivate();
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      clearTimeout(updateTimer);
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("copy", onCopy);
      window.removeEventListener("mousedown", onHeaderMouseDown);
      window.removeEventListener("mousemove", onHeaderMouseMove);
      window.removeEventListener("mouseup", onHeaderMouseUp);
      darkMedia.removeEventListener("change", syncTitleBar);
      document.removeEventListener("visibilitychange", onVisible);
      unlistenFs.then((f) => f());
      unlistenRepos.then((f) => f());
      window.removeEventListener("wheel", onWheel, { capture: true });
      unlisten.then((f) => f());
    };
  });
</script>

<main
  class="app"
  class:mac
  style="grid-template-columns: {docked ? left : RAIL}px {SEP}px {middle}px {SEP}px minmax(0, 1fr)"
>
  {#if docked}
    <Sidebar />
    <Splitter onresize={(d) => (left = clamp(left + d, 180, 520))} ondone={save} />
  {:else}
    <button
      class="rail"
      title={`Show the sidebar (${keys.sidebar})\n${reviewTip}`}
      onclick={() => store.toggleSidebar()}
    >
      <Icon name="sidebar" />
      {#if wt}
        {@const repoName = store.repos.find((r) => r.path === store.selectedRepo)?.name}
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
        ? `auto ${SEP}px minmax(0, 1fr)`
        : `minmax(0, ${history}fr) ${SEP}px minmax(0, ${1 - history}fr)`}"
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
          onresize={(d) => (history = clamp(history + d / middleEl.clientHeight, 0.15, 0.85))}
          ondone={save}
        />
      {/if}
      <FileList />
    {/if}
  </div>
  <Splitter onresize={(d) => (middle = clamp(middle + d, 360, window.innerWidth - left - 300))} ondone={save} />
  <DiffPane />
</main>

{#if store.showSettings}<SettingsDialog />{/if}
{#if store.historyTarget}
  {#key store.historyTarget}
    <HistoryModal path={store.historyTarget.path} isDir={store.historyTarget.isDir} />
  {/key}
{/if}
{#if store.confirm}<ConfirmDialog />{/if}
{#if store.blameTarget}
  {#key store.blameTarget}<BlameModal path={store.blameTarget} />{/key}
{/if}

{#if store.toast}<div class="toast" role="status">{store.toast}</div>{/if}

{#if initError}<div class="error init">{initError}</div>{/if}

<style>
  .app {
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    height: 100vh;
    width: 100vw;
    overflow: hidden;
  }
  /* macOS: a line between the title bar and the header bars, like the
     splitters between panes. */
  .app.mac {
    box-sizing: border-box;
    border-top: 1px solid var(--divider);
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
    z-index: 300;
    padding: 6px 14px;
    border-radius: 7px;
    background: var(--fg);
    color: var(--bg);
    font-size: 12.5px;
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.2);
    pointer-events: none;
  }
  .init {
    position: fixed;
    bottom: 8px;
    left: 8px;
    right: 8px;
  }
</style>
