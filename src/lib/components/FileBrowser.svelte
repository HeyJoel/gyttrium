<script lang="ts">
  import GoneNotice from "./GoneNotice.svelte";
  import { onDestroy, untrack } from "svelte";
  import { api } from "#lib/api.ts";
  import { matchesTerms, searchTerms } from "#lib/search.ts";
  import { keepScroll, scrollRowIntoView, visibleRange } from "#lib/virtualList.ts";
  import { store } from "#lib/store.svelte.ts";
  import { fileMenu, isPreviewKey, isQuickEditKey, previewMarkdown, quickEdit, webRev } from "#lib/fileMenu.ts";
  import { WORKTREE, type DirEntry } from "#lib/types.ts";
  import Icon from "./Icon.svelte";
  import Codicon from "./Codicon.svelte";
  import StatusBadge, { statusKind } from "./StatusBadge.svelte";
  import ModeToggle from "./ModeToggle.svelte";
  import FilterBar from "./FilterBar.svelte";
  import PullButton from "./PullButton.svelte";
  import PushButton from "./PushButton.svelte";
  import ContextMenu, { type MenuEntry } from "./ContextMenu.svelte";
  import { middlePaneItems } from "#lib/paneMenu.ts";
  import { fileGlyph, splitExtension } from "#lib/fileKinds.ts";

  // The header's Push button, whose dialog the header menu's Push opens too.
  let pushButton = $state<ReturnType<typeof PushButton> | null>(null);

  const INDENT = 14;

  // This tab's view (each tab gets its own FileBrowser). Coming back to the
  // tab, its open folders, selected row and filter are put back if it still
  // shows the same worktree; the scroll position too (keepScroll).
  const view = store.view;
  const saved = view.browserState?.worktree === view.selectedWorktree ? view.browserState : null;

  /** Directory listings, loaded lazily as folders are expanded. */
  let children = $state.raw<Record<string, DirEntry[]>>({});
  let expanded = $state<Record<string, boolean>>({ ...saved?.expanded });
  let error = $state<string | null>(null);
  let cursor = $state<string | null>(saved?.cursor ?? null);
  let list: HTMLDivElement;
  let menu = $state<{ x: number; y: number; items: MenuEntry[] } | null>(null);

  let wt = $derived(view.selectedWorktree);

  onDestroy(() => {
    view.browserState = wt
      ? {
          worktree: wt,
          expanded: $state.snapshot(expanded),
          cursor,
          filter,
          filterCollapsed: $state.snapshot(filterCollapsed),
        }
      : null;
  });

  async function load(dir: string) {
    const w = wt;
    if (!w) return;
    try {
      const entries = await api.listDir(w, dir);
      if (w !== store.view.selectedWorktree) return;
      children = { ...children, [dir]: entries };
      error = null;
    } catch (e) {
      // A folder that vanished (deleted/renamed) just disappears.
      if (dir === "") error = String(e);
      else {
        const { [dir]: _, ...rest } = children;
        children = rest;
        delete expanded[dir];
      }
    }
  }

  // New worktree (or the browser just opened): start from a fresh root and
  // load which files have uncommitted changes. Opened with this tab's saved
  // state: re-read the folders it had open instead.
  let restoring = !!saved;
  $effect(() => {
    wt;
    store.view.loadDirty();
    if (restoring) {
      restoring = false;
      for (const dir of ["", ...Object.keys(expanded).filter((d) => expanded[d])]) load(dir);
      return;
    }
    children = {};
    expanded = {};
    cursor = null;
    load("");
  });

  // A rename or move here: keep the cursor and open folders on the item,
  // opening the folders it moved into and scrolling it into view.
  let lastRename = view.lastRename;
  $effect(() => {
    const r = view.lastRename;
    if (!r || r === lastRename) return;
    lastRename = r;
    const moved = (p: string) => (p === r.from ? r.to : p.startsWith(r.from + "/") ? r.to + p.slice(r.from.length) : p);
    if (cursor === r.from || cursor?.startsWith(r.from + "/")) cursor = moved(cursor);
    const open = Object.fromEntries(Object.entries(expanded).map(([k, v]) => [moved(k), v]));
    const parts = r.to.split("/");
    const parents = parts.slice(1).map((_, i) => parts.slice(0, i + 1).join("/"));
    for (const dir of parents) open[dir] = true;
    expanded = open;
    Promise.all(["", ...parents].map(load)).then(() =>
      requestAnimationFrame(() => {
        const k = rows.findIndex((x) => x.entry.path === cursor);
        if (k >= 0 && list) scrollRowIntoView(list, k, ROW);
      }),
    );
  });

  // Files changed on disk: re-read every folder currently on screen.
  let lastTick = store.view.fsTick;
  $effect(() => {
    const tick = store.view.fsTick;
    if (tick === lastTick) return;
    lastTick = tick;
    for (const dir of ["", ...Object.keys(expanded).filter((d) => expanded[d])]) load(dir);
  });

  const ROW = 22;
  let scrollTop = $state(0);
  let listHeight = $state(300);
  let visibleRows = $derived.by(() => {
    const { first, last } = visibleRange(scrollTop, listHeight, ROW, rows.length);
    return rows.slice(first, last).map((r, k) => ({ r, i: first + k }));
  });
  // The tree keeps the focus and the cursor's row is its active descendant, so a screen reader reads the row
  // the arrow keys move to (while it's drawn: the tree is virtualised).
  const uid = $props.id();
  const rowId = (i: number) => `${uid}-row-${i}`;
  let activeRow = $derived.by(() => {
    const at = visibleRows.find((v) => v.r.entry.path === cursor);
    return at ? rowId(at.i) : undefined;
  });

  interface Row {
    entry: DirEntry;
    depth: number;
  }
  // --- filter: search every file (from git's index), shown as a tree ---
  const FILTER_CAP = 5000;
  let filter = $state(saved?.filter ?? "");
  let filtering = $derived(filter.trim().length > 0);
  let allFiles = $state.raw<string[] | null>(null);
  let allKey = "";
  let loadingAll = $state(false);
  /** Folders collapsed while filtering (all start open). */
  let filterCollapsed = $state<Record<string, boolean>>({ ...saved?.filterCollapsed });

  async function ensureAllFiles() {
    const w = wt;
    const key = `${w}#${store.view.fsTick}`;
    if (!w || (allKey === key && allFiles)) return;
    allKey = key;
    loadingAll = true;
    try {
      const files = await api.allFiles(w);
      if (allKey === key) allFiles = files;
    } finally {
      loadingAll = false;
    }
  }
  // Fetch the full list once a filter is typed; refresh it when files change.
  $effect(() => {
    if (!filtering) return;
    wt;
    store.view.fsTick;
    untrack(() => ensureAllFiles());
  });
  $effect(() => {
    wt;
    allFiles = null;
    allKey = "";
  });

  // Lower-cased once per file list, not on every keystroke.
  let allLower = $derived(allFiles ? allFiles.map((p) => p.toLowerCase()) : []);
  let matches = $derived.by(() => {
    if (!filtering || !allFiles) return [] as string[];
    const terms = searchTerms(filter);
    const out: string[] = [];
    for (let i = 0; i < allLower.length; i++) if (matchesTerms(allLower[i], terms)) out.push(allFiles[i]);
    return out;
  });

  /** Matching files as a tree (folders first, then files, alphabetical). */
  let filteredRows = $derived.by(() => {
    type Node = { dirs: Map<string, Node>; files: string[] };
    const root: Node = { dirs: new Map(), files: [] };
    for (const p of matches.slice(0, FILTER_CAP)) {
      const parts = p.split("/");
      let n = root;
      for (const d of parts.slice(0, -1)) {
        if (!n.dirs.has(d)) n.dirs.set(d, { dirs: new Map(), files: [] });
        n = n.dirs.get(d)!;
      }
      n.files.push(p);
    }
    const out: Row[] = [];
    const cmp = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: "base" });
    const walk = (n: Node, prefix: string, depth: number) => {
      for (const name of [...n.dirs.keys()].sort(cmp)) {
        const path = prefix ? `${prefix}/${name}` : name;
        out.push({ entry: { name, path, isDir: true }, depth });
        if (!filterCollapsed[path]) walk(n.dirs.get(name)!, path, depth + 1);
      }
      for (const p of n.files.sort((a, b) => cmp(a.split("/").pop()!, b.split("/").pop()!))) {
        out.push({ entry: { name: p.split("/").pop()!, path: p, isDir: false }, depth });
      }
    };
    walk(root, "", 0);
    return out;
  });

  let rows = $derived.by(() => {
    if (filtering) return filteredRows;
    const out: Row[] = [];
    const walk = (dir: string, depth: number) => {
      for (const e of children[dir] ?? []) {
        out.push({ entry: e, depth });
        if (e.isDir && expanded[e.path]) walk(e.path, depth + 1);
      }
    };
    walk("", 0);
    return out;
  });

  /** Folder → number of uncommitted files inside it (at any depth). */
  let dirtyCounts = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const p of Object.keys(store.view.dirtyMap)) {
      const parts = p.split("/");
      for (let i = 1; i < parts.length; i++) {
        const d = parts.slice(0, i).join("/");
        counts.set(d, (counts.get(d) ?? 0) + 1);
      }
    }
    return counts;
  });
  let dirtyDirs = $derived(new Set(dirtyCounts.keys()));

  function isOpen(e: DirEntry) {
    return filtering ? !filterCollapsed[e.path] : !!expanded[e.path];
  }

  function toggle(e: DirEntry) {
    if (filtering) {
      filterCollapsed[e.path] = !filterCollapsed[e.path];
      return;
    }
    expanded[e.path] = !expanded[e.path];
    if (expanded[e.path] && !children[e.path]) load(e.path);
  }

  function activate(e: DirEntry) {
    cursor = e.path;
    if (e.isDir) toggle(e);
    else store.view.previewFile(e.path);
  }

  function headMenu(e: MouseEvent) {
    e.preventDefault();
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: middlePaneItems(() => pushButton?.push()),
    };
  }
  function collapseAll() {
    if (filtering) {
      // Every folder in the filtered tree starts open; close them all.
      const all: Record<string, boolean> = {};
      for (const p of matches.slice(0, FILTER_CAP)) {
        const parts = p.split("/");
        for (let i = 1; i < parts.length; i++) all[parts.slice(0, i).join("/")] = true;
      }
      filterCollapsed = all;
    } else expanded = {};
  }

  async function openMenu(ev: MouseEvent, e: DirEntry) {
    ev.preventDefault();
    cursor = e.path;
    const dirty = e.isDir ? dirtyDirs.has(e.path) : !!store.view.dirtyMap[e.path];
    // A working file is linked at HEAD, unless it's new.
    const rev = webRev({ base: "HEAD", target: WORKTREE }, store.view.dirtyMap[e.path]);
    const items = await fileMenu({ path: e.path, isDir: e.isDir, canRevert: dirty, onDisk: true, rev });
    menu = { x: ev.clientX, y: ev.clientY, items };
  }

  function keydown(ev: KeyboardEvent) {
    const i = rows.findIndex((r) => r.entry.path === cursor);
    const row = rows[i];
    const go = (j: number) => {
      const r = rows[Math.max(0, Math.min(rows.length - 1, j))];
      if (!r) return;
      cursor = r.entry.path;
      if (!r.entry.isDir) store.view.previewFile(r.entry.path);
      requestAnimationFrame(() => {
        const k = rows.findIndex((x) => x.entry.path === cursor);
        if (k < 0 || !list) return;
        scrollRowIntoView(list, k, ROW);
      });
    };
    if (ev.key === "ArrowDown") go(i + 1);
    else if (ev.key === "ArrowUp") go(i - 1);
    else if (ev.key === "ArrowRight" && row?.entry.isDir) {
      if (!isOpen(row.entry)) toggle(row.entry);
      else go(i + 1);
    } else if (ev.key === "ArrowLeft" && row) {
      if (row.entry.isDir && isOpen(row.entry)) toggle(row.entry);
      else {
        const parent = row.entry.path.split("/").slice(0, -1).join("/");
        const pi = rows.findIndex((r) => r.entry.path === parent);
        if (pi >= 0) go(pi);
      }
    } else if (isQuickEditKey(ev) && row) {
      ev.preventDefault();
      if (!row.entry.isDir) quickEdit(row.entry.path);
    } else if (isPreviewKey(ev) && row) {
      ev.preventDefault();
      previewMarkdown({ path: row.entry.path, isDir: row.entry.isDir, onDisk: true, rev: null });
    } else if (ev.key === "F2" && row) {
      store.view.renameTarget = { path: row.entry.path, isDir: row.entry.isDir };
    } else if (ev.key === "Enter" && row) {
      store.view.historyTarget = { path: row.entry.path, isDir: row.entry.isDir };
    } else return;
    ev.preventDefault();
  }
</script>

<section class="browser">
  <div class="toolbar" role="group" aria-label="Files header" oncontextmenu={headMenu}>
    <span class="lead" title="Files in this worktree"><Icon name="folder" /></span>
    <span class="title">{store.view.viewName ?? "Files"}</span>
    <span class="spacer"></span>
    <!-- Same buttons as the History header, so the header doesn't change
         between views; only History's list can collapse. -->
    <PullButton />
    <PushButton bind:this={pushButton} />
    <button class="collapse" title="Only the commit list collapses (switch to History)" disabled>
      <Icon name="up" />
    </button>
  </div>

  <!-- Filter, then the view toggle (same place as in History). -->
  <FilterBar
    bind:value={filter}
    placeholder="Filter files"
    note={filtering && allFiles ? `${matches.length.toLocaleString()} file${matches.length === 1 ? "" : "s"}` : null}
    oninput={() => (filterCollapsed = {})}
    onkeydown={(e) => {
      if (e.key === "ArrowDown" || e.key === "Enter") {
        e.preventDefault();
        list?.focus();
        const first = rows.find((r) => !r.entry.isDir);
        if (first) activate(first.entry);
      }
    }}
  >
    <button class="bar-button" title="Collapse all folders" disabled={!wt} onclick={collapseAll}>
      <Codicon name="collapseAll" />
    </button>
    <ModeToggle />
  </FilterBar>

  <div
    class="list"
    bind:this={list}
    bind:clientHeight={listHeight}
    onscroll={() => (scrollTop = list.scrollTop)}
    use:keepScroll={{ saved: view.scroll, name: "browser", key: `${wt}\n${filter}`, rows: rows.length }}
    tabindex="0"
    role="tree"
    aria-label="Files"
    aria-activedescendant={activeRow}
    data-copy={cursor ?? undefined}
    onkeydown={keydown}
  >
    <!-- Gone: only the notice, not the listing (or filter messages) from before. -->
    {#if store.view.gone}
      <GoneNotice />
    {:else}
      {#if filtering && loadingAll && !allFiles}
        <div class="empty">Loading file list…</div>
      {:else if filtering && allFiles && !matches.length}
        <div class="empty">No files match “{filter}”.</div>
      {/if}
      {#if !wt}
        <div class="empty">Select a worktree on the left to browse its files.</div>
      {:else if error}
        <div class="error">{error}</div>
      {/if}
      <!-- Virtualised like the other lists: only nearby rows are in the DOM. -->
      <div class="vbox" style="height:{rows.length * ROW}px">
        {#each visibleRows as { r, i } (r.entry.path)}
          {@const entry = r.entry}
          {@const depth = r.depth}
          {@const status = entry.isDir ? "" : store.view.dirtyStatus(entry.path)}
          {@const dirty = entry.isDir ? dirtyDirs.has(entry.path) : !!status}
          {@const [stem, ext] = entry.isDir ? [entry.name, ""] : splitExtension(entry.name)}
          <div
            style:top="{i * ROW}px"
            class:cursor={cursor === entry.path}
            class:sel={!entry.isDir && store.view.previewPath === entry.path}
            class="row {status && `changed ${statusKind(status)}`}"
            style="padding-left:{8 + depth * INDENT}px"
            id={rowId(i)}
            role="treeitem"
            aria-level={depth + 1}
            tabindex="-1"
            aria-selected={store.view.previewPath === entry.path}
            aria-expanded={entry.isDir
              ? filtering
                ? !filterCollapsed[entry.path]
                : !!expanded[entry.path]
              : undefined}
            title={entry.path}
            onmousedown={(ev) => ev.button === 0 && activate(entry)}
            ondblclick={() => !entry.isDir && (store.view.historyTarget = { path: entry.path, isDir: false })}
            oncontextmenu={(ev) => openMenu(ev, entry)}
          >
            {#if depth}
              <span class="guides" style:width="{depth * INDENT}px" style:--indent="{INDENT}px"></span>
            {/if}
            {#if entry.isDir}
              {@const open = filtering ? !filterCollapsed[entry.path] : !!expanded[entry.path]}
              <span class="chev" class:open><Icon name="chevron" size={11} /></span>
              <span class="icon dir"><Icon name={open ? "folderOpen" : "folder"} size={14} /></span>
            {:else}
              <span class="chev-space"></span>
              <span class="icon"><Codicon name={fileGlyph(entry.name)} size={14} /></span>
            {/if}
            <span class="name">
              {stem}<span class="ext">{ext}</span>
            </span>
            {#if entry.isDir && dirty}
              <span class="dcount" title="{dirtyCounts.get(entry.path)} uncommitted file(s) inside">
                {dirtyCounts.get(entry.path)}
              </span>
            {:else if dirty}
              <span class="badge"><StatusBadge {status} /></span>
            {/if}
          </div>
        {/each}
      </div>
      {#if filtering && matches.length > FILTER_CAP}
        <div class="more-note">
          Showing the first {FILTER_CAP.toLocaleString()} of {matches.length.toLocaleString()} matches — type more to narrow
          it down.
        </div>
      {/if}
    {/if}
  </div>
</section>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<style>
  .browser {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
    background: var(--bg);
  }
  .list {
    flex: 1;
    overflow: auto;
    outline: none;
    min-height: 0;
    padding-bottom: 8px;
  }
  .meta {
    color: var(--fg-dim);
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .more-note {
    padding: 6px 12px;
    font-size: 11.5px;
    color: var(--fg-dim);
  }
  .vbox {
    position: relative;
  }
  .collapse {
    padding: 2px 4px;
  }
  .lead {
    display: inline-flex;
    flex: none;
  }
  .row {
    position: absolute;
    left: 0;
    right: 0;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding-right: 10px;
    white-space: nowrap;
  }
  /* Changed files get a faint wash of their status colour; hover and
     selection draw over it. */
  .changed.add {
    background: color-mix(in srgb, var(--add) 7%, transparent);
  }
  .changed.mod {
    background: color-mix(in srgb, var(--mod) 7%, transparent);
  }
  .changed.del {
    background: color-mix(in srgb, var(--del) 7%, transparent);
  }
  .changed.ren {
    background: color-mix(in srgb, var(--ren) 7%, transparent);
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .row.sel {
    background: var(--bg-sel-inactive);
  }
  .list:focus .row.sel {
    background: var(--bg-sel);
  }
  .list:focus .row.cursor {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .chev {
    display: inline-flex;
    transition: transform 0.12s;
    flex: none;
    color: var(--fg-dim);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .chev-space {
    width: 11px;
    flex: none;
  }
  .icon {
    display: inline-flex;
    flex: none;
    color: var(--fg-faint);
  }
  /* Folders get one muted tint, so the tree's shape reads at a glance. Names
     stay plain: the dot or count after a name shows its git status. */
  .icon.dir {
    color: color-mix(in srgb, var(--accent) 70%, var(--fg-faint));
  }
  /* A faint line per level of depth, centred under each parent's chevron.
     Rows are contiguous, so the lines join up down the list. */
  .guides {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 8px;
    pointer-events: none;
    background: linear-gradient(to right, var(--border) 1px, transparent 1px) 5px 0 / var(--indent) 100% repeat-x;
  }
  .ext {
    opacity: 0.6;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .dcount {
    flex: none;
    margin-left: 4px;
    padding: 0 5px;
    border-radius: 8px;
    font-size: 10.5px;
    font-weight: 600;
    color: var(--mod);
    background: color-mix(in srgb, var(--mod) 18%, transparent);
  }
  .badge {
    display: inline-flex;
    flex: none;
    margin-left: auto;
  }
</style>
