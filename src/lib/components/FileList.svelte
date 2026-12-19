<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import Icon from "./Icon.svelte";
  import SelectionMark from "./SelectionMark.svelte";
  import FilterBar from "./FilterBar.svelte";
  import ContextMenu, { type MenuEntry } from "./ContextMenu.svelte";
  import {
    editAccess,
    fileMenu,
    inWorktree,
    isDeleteKey,
    isPreviewKey,
    isQuickEditKey,
    isRenameKey,
    multiFileMenuItems,
    previewMarkdown,
    quickEdit,
    webRev,
  } from "#lib/fileMenu.ts";
  import { copyText } from "#lib/clipboard.ts";
  import { WORKTREE } from "#lib/types.ts";
  import { mac } from "#lib/shortcuts.ts";
  import { keepScroll, scrollRowIntoView, visibleRange } from "#lib/virtualList.ts";

  import CommitBox from "./CommitBox.svelte";
  import StatusBadge from "./StatusBadge.svelte";
  import Codicon from "./Codicon.svelte";
  import PullRequestChip from "./review/PullRequestChip.svelte";

  let menu = $state<{ x: number; y: number; items: MenuEntry[] } | null>(null);

  // This tab's view (each tab gets its own FileList).
  const view = store.view;

  // --- virtualised rows ---
  const ROW = 22;
  /** Space below the last row, so it doesn't sit flush against the pane's bottom edge. */
  const END = 6;
  let scrollTop = $state(0);
  let listHeight = $state(300);
  let allRows = $derived(store.view.fileRows);
  let visibleRows = $derived.by(() => {
    const { first, last } = visibleRange(scrollTop, listHeight, ROW, allRows.length);
    return allRows.slice(first, last).map((row, k) => ({ row, i: first + k }));
  });
  let selSet = $derived(new Set(store.view.fileSel));
  // Folders or the tests group make it a tree; otherwise it's a plain list of files.
  let isTree = $derived(allRows.some((r) => r.kind !== "file"));
  // The list keeps the focus and the current file's row is its active descendant, so a screen reader reads
  // the file the arrow keys move to (while its row is drawn: the list is virtualised).
  const uid = $props.id();
  const rowId = (i: number) => `${uid}-row-${i}`;
  let activeRow = $derived.by(() => {
    const path = store.view.selectedFile?.path;
    if (!path) return undefined;
    const i = allRows.findIndex((r) => r.kind === "file" && r.file.path === path);
    return visibleRows.some((v) => v.i === i) ? rowId(i) : undefined;
  });
  /** Scroll so the row for `path` is visible (rows may not be in the DOM). */
  function ensureVisible(path: string | undefined) {
    if (!path || !list) return;
    const i = allRows.findIndex((r) => r.kind === "file" && r.file.path === path);
    if (i >= 0) scrollRowIntoView(list, i, ROW);
  }
  let committing = $derived(store.view.isUncommittedView && store.view.changes.length > 0);

  /** Files (repo paths) at or under a folder in the change list. */
  function filesUnder(dir: string, section: "main" | "tests") {
    const grouped = store.prefs.groupTests;
    return store.view.changes
      .filter((f) => f.path.startsWith(dir + "/"))
      .filter((f) => !grouped || store.isTestPath(f.path) === (section === "tests"))
      .map((f) => f.path);
  }
  function checkState(paths: string[]) {
    const n = paths.filter((p) => store.view.commitChecked[p]).length;
    return { all: n > 0 && n === paths.length, some: n > 0 && n < paths.length };
  }
  /** Svelte action: drive a checkbox's indeterminate (dash) state. */
  function indeterminate(node: HTMLInputElement, value: boolean) {
    node.indeterminate = value;
    return { update: (v: boolean) => (node.indeterminate = v) };
  }
  let allState = $derived(checkState(store.view.visibleFiles.map((f) => f.path)));
  // Revert only makes sense when the list includes uncommitted changes.
  let canRevert = $derived(store.view.comparison?.target === WORKTREE);
  async function openMenu(e: MouseEvent, path: string, isDir: boolean) {
    e.preventDefault();
    if (mac && e.ctrlKey) return; // Ctrl-click is multi-select on macOS
    const multi = !isDir && store.view.fileSel.length > 1 && store.view.fileSel.includes(path);
    // Files compared against the working tree (or a clean HEAD) are on disk, except deletions.
    const change = store.view.visibleFiles.find((f) => f.path === path);
    const status = change?.status;
    const onDisk = store.view.showsWorkingFiles(store.view.comparison) && status !== "D";
    const rev = webRev(store.view.comparison, isDir ? undefined : status);
    const items = multi
      ? multiFileMenuItems(
          store.view.fileSel,
          canRevert,
          onDiskPaths(store.view.fileSel).length === store.view.fileSel.length,
        )
      : await fileMenu({
          path,
          isDir,
          canRevert,
          onDisk,
          rev,
          edit: editAccess(store.view.comparison, status, change?.oldPath),
          inChanges: true,
          reveal: inWorktree(store.view.comparison, isDir ? undefined : status),
        });
    menu = { x: e.clientX, y: e.clientY, items };
  }

  /** Which of `paths` are working files on disk (not deletions), which can be renamed and deleted. */
  function onDiskPaths(paths: string[]) {
    if (!store.view.showsWorkingFiles(store.view.comparison)) return [];
    const deleted = new Set(store.view.changes.filter((f) => f.status === "D").map((f) => f.path));
    return paths.filter((p) => !deleted.has(p));
  }

  // Header right-click: only what the header and filter bar don't already have buttons for.
  function headMenu(e: MouseEvent) {
    e.preventDefault();
    const paths = store.view.visibleFiles.map((f) => f.path);
    if (!paths.length) return;
    const one = paths.length === 1;
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        {
          label: one ? "Copy file path" : `Copy ${paths.length} file paths`,
          action: () => copyText(paths.join("\n"), one ? "Copied path" : "Copied paths"),
        },
      ],
    };
  }

  let showBody = $state(false);
  let list: HTMLDivElement;

  const INDENT = 14;
  // Escape (clear) is FilterBar's; these move into the list.
  /** Open review threads by file, when the shown branch has a pull request (`PullRequestChip`). */
  let threadsOn = $derived.by(() => {
    const counts: Record<string, number> = {};
    for (const t of store.view.review?.session?.conv?.threads ?? [])
      if (!t.resolved) counts[t.path] = (counts[t.path] ?? 0) + 1;
    return counts;
  });

  function filterKey(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "Enter") {
      e.preventDefault();
      list?.focus();
      if (!store.view.visibleFiles.some((f) => f.path === store.view.selectedFile?.path)) store.view.moveFile(0);
    }
  }

  let totals = $derived.by(() => {
    let add = 0,
      del = 0;
    for (const f of store.view.changes) {
      add += f.additions ?? 0;
      del += f.deletions ?? 0;
    }
    return { add, del };
  });

  let subject = $derived(store.view.details?.message.split("\n")[0] ?? "");
  let body = $derived(store.view.details?.message.split("\n").slice(1).join("\n").trim() ?? "");

  const fmt = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

  /** Opens the selected file in the quick editor, if it's on disk: a working change that isn't a deletion, or the latest commit's. */
  function openSelected() {
    const f = store.view.selectedFile;
    const access = f && editAccess(store.view.comparison, f.status, f.oldPath);
    if (f && access) quickEdit(f.path, undefined, access);
  }

  function keydown(e: KeyboardEvent) {
    const page = Math.max(1, Math.floor(listHeight / ROW) - 1);
    const step = { ArrowDown: 1, ArrowUp: -1, PageDown: page, PageUp: -page, Home: -Infinity, End: Infinity }[e.key];
    if (step !== undefined) {
      e.preventDefault();
      store.view.moveFile(step, e.shiftKey);
      requestAnimationFrame(() => ensureVisible(store.view.selectedFile?.path));
    } else if (e.key === " " && committing && store.view.selectedFile) {
      // Space toggles the checkboxes of the selected files (like TortoiseGit).
      e.preventDefault();
      const targets = store.view.checkTargets(store.view.selectedFile.path);
      const on = !targets.every((p) => store.view.commitChecked[p]);
      store.view.setChecked(targets, on);
    } else if (isQuickEditKey(e) || (e.key === "Enter" && !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey)) {
      // Enter opens it, as in the file browser.
      e.preventDefault();
      openSelected();
    } else if (isRenameKey(e)) {
      e.preventDefault();
      const f = store.view.selectedFile;
      if (f && onDiskPaths([f.path]).length) store.view.renameTarget = { path: f.path, isDir: false };
    } else if (isDeleteKey(e)) {
      // The selected files, if they're all on disk (a deletion can't be deleted again).
      e.preventDefault();
      const sel = store.view.fileSel;
      const paths = onDiskPaths(sel);
      if (paths.length && paths.length === sel.length) store.view.requestDelete(paths);
    } else if (isPreviewKey(e)) {
      e.preventDefault();
      const f = store.view.selectedFile;
      const cmp = store.view.comparison;
      if (f) {
        const onDisk = store.view.showsWorkingFiles(cmp) && f.status !== "D";
        previewMarkdown({ path: f.path, isDir: false, onDisk, rev: webRev(cmp, f.status) });
      }
    }
  }
</script>

<section class="files">
  <div class="toolbar" role="group" aria-label="Changes header" oncontextmenu={headMenu}>
    <SelectionMark />
    <span class="title">
      {#if store.view.comparison}{store.view.comparison.label}{:else}Changes{/if}
    </span>
    <span class="spacer"></span>
    <PullRequestChip />
    {#if store.view.changes.length}
      <span class="stats">
        {store.view.changes.length} file{store.view.changes.length === 1 ? "" : "s"}
        <span class="add">+{totals.add}</span>
        <span class="del">−{totals.del}</span>
      </span>
    {/if}
  </div>

  <FilterBar
    bind:value={store.view.fileFilter}
    placeholder="Filter files"
    note={store.view.fileFilter && store.view.changes.length
      ? `${store.view.visibleFiles.length}/${store.view.changes.length}`
      : null}
    onkeydown={filterKey}
  >
    {#snippet lead()}
      {#if committing}
        <input
          class="check"
          type="checkbox"
          title="Select all / none"
          checked={allState.all}
          use:indeterminate={allState.some}
          onchange={(e) =>
            store.view.setChecked(
              store.view.visibleFiles.map((f) => f.path),
              e.currentTarget.checked,
            )}
        />
      {/if}
    {/snippet}
    <button
      class="bar-button"
      class:on={store.prefs.groupTests}
      title={store.prefs.groupTests ? "Tests grouped separately — click to mix them in" : "Group test files separately"}
      onclick={() => store.setPref("groupTests", !store.prefs.groupTests)}
    >
      <Icon name="flask" size={13} />
    </button>
    <button
      class="seg"
      title={store.fileView.tree ? "Folder tree — click for flat list" : "Flat list — click for folder tree"}
      onclick={() => store.setFileTree(!store.fileView.tree)}
    >
      <span class:on={store.fileView.tree}><Icon name="tree" size={13} /></span>
      <span class:on={!store.fileView.tree}><Icon name="list" size={13} /></span>
    </button>
  </FilterBar>

  {#if store.view.details}
    {@const d = store.view.details}
    <div class="details selectable">
      <div class="subject">{subject}</div>
      {#if body}
        {#if showBody}
          <pre class="body">{body}</pre>
        {/if}
        <button class="more" onclick={() => (showBody = !showBody)}>
          {showBody ? "Hide message" : "Show full message"}
        </button>
      {/if}
      <div class="meta">
        <span>{d.author} &lt;{d.email}&gt;</span>
        <span>{fmt.format(new Date(d.authorTime * 1000))}</span>
        <span class="sha" title="Commit SHA">{d.sha}</span>
      </div>
      {#if d.committer !== d.author}
        <div class="meta">Committed by {d.committer} · {fmt.format(new Date(d.commitTime * 1000))}</div>
      {/if}
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_noninteractive_tabindex (a tree or a listbox, both interactive, by what it holds) -->
  <div
    class="list"
    bind:this={list}
    bind:clientHeight={listHeight}
    onscroll={() => (scrollTop = list.scrollTop)}
    use:keepScroll={{
      saved: view.scroll,
      name: "files",
      key: `${view.selectedWorktree}\n${view.selection.join()}`,
      rows: allRows.length,
    }}
    tabindex="0"
    role={isTree ? "tree" : "listbox"}
    aria-label="Changed files"
    aria-multiselectable="true"
    aria-activedescendant={activeRow}
    onkeydown={keydown}
  >
    {#if store.view.changesError}
      <div class="error">{store.view.changesError}</div>
    {:else if store.view.loadingChanges && !store.view.changes.length}
      <div class="empty">Loading…</div>
    {:else if store.view.comparison && !store.view.changes.length}
      <div class="empty">No file changes.</div>
    {:else if !store.view.comparison}
      <div class="empty">
        Select a commit to see its files.<br />
        <span class="hint">⇧-click for a range · ⌘/Ctrl-click to compare two</span>
      </div>
    {/if}

    {#if store.view.fileFilter && store.view.changes.length && !store.view.visibleFiles.length}
      <div class="empty">No files match “{store.view.fileFilter}”.</div>
    {/if}

    <!-- Virtualised: only rows near the viewport are in the DOM, so a change
         touching thousands of files stays responsive. -->
    <div class="vbox" style="height:{allRows.length * ROW + END}px">
      {#each visibleRows as { row, i } (row.kind === "file" ? "f:" + row.file.path : row.key)}
        <div class="vrow" style="top:{i * ROW}px">
          {#if row.kind === "section"}
            {@const testFiles = store.view.changes.filter((f) => store.isTestPath(f.path)).map((f) => f.path)}
            {@const st = checkState(testFiles)}
            <!-- svelte-ignore a11y_click_events_have_key_events (keys handled by the listbox) -->
            <div
              class="section-row"
              id={rowId(i)}
              role="treeitem"
              tabindex="-1"
              aria-selected="false"
              aria-expanded={row.open}
              title="Files matching your test patterns (Settings › Files)"
              onclick={() => store.view.toggleDir(row.key)}
            >
              <span class="chev" class:open={row.open}><Icon name="chevron" size={11} /></span>
              {#if committing}
                <input
                  class="check"
                  type="checkbox"
                  checked={st.all}
                  use:indeterminate={st.some}
                  aria-label="Include the tests in the commit"
                  onmousedown={(e) => e.stopPropagation()}
                  onclick={(e) => e.stopPropagation()}
                  onchange={(e) => store.view.setChecked(testFiles, e.currentTarget.checked)}
                />
              {/if}
              <Icon name="flask" size={13} />
              <span>Tests</span>
              <span class="dcount">{row.count}</span>
            </div>
          {:else if row.kind === "dir"}
            <!-- svelte-ignore a11y_click_events_have_key_events (keys handled by the listbox) -->
            <div
              class="dir-row"
              style="padding-left:{8 + row.depth * INDENT}px"
              id={rowId(i)}
              role="treeitem"
              aria-level={row.depth + 1}
              tabindex="-1"
              aria-selected="false"
              aria-expanded={row.open}
              title={row.path}
              onclick={() => store.view.toggleDir(row.key)}
              oncontextmenu={(e) => openMenu(e, row.path, true)}
            >
              <span class="chev" class:open={row.open}><Icon name="chevron" size={11} /></span>
              {#if committing}
                {@const under = filesUnder(row.path, row.section)}
                {@const st = checkState(under)}
                <input
                  class="check"
                  type="checkbox"
                  checked={st.all}
                  use:indeterminate={st.some}
                  aria-label="Include {row.path} in the commit"
                  onclick={(e) => e.stopPropagation()}
                  onchange={(e) => store.view.setChecked(under, e.currentTarget.checked)}
                />
              {/if}
              <span class="folder-icon"><Icon name={row.open ? "folderOpen" : "folder"} size={14} /></span>
              <span class="dname">{row.name}</span>
              {#if !row.open}<span class="dcount">{row.count}</span>{/if}
            </div>
          {:else}
            {@const f = row.file}
            <!-- svelte-ignore a11y_click_events_have_key_events (keys handled by the listbox) -->
            <div
              class="file"
              class:sel={selSet.has(f.path)}
              class:current={store.view.selectedFile?.path === f.path}
              style="padding-left:{8 + row.depth * INDENT + (store.fileView.tree ? 15 : 0)}px"
              id={rowId(i)}
              role={isTree ? "treeitem" : "option"}
              aria-level={isTree ? row.depth + 1 : undefined}
              tabindex="-1"
              aria-selected={selSet.has(f.path)}
              title={f.oldPath ? `${f.oldPath} → ${f.path}` : f.path}
              onmousedown={(e) => {
                if (e.button !== 0) return;
                if (e.shiftKey) e.preventDefault();
                store.view.clickFile(f, e);
              }}
              ondblclick={(e) => !e.shiftKey && !e.metaKey && !e.ctrlKey && openSelected()}
              oncontextmenu={(e) => openMenu(e, f.path, false)}
            >
              {#if committing}
                <input
                  class="check"
                  type="checkbox"
                  checked={!!store.view.commitChecked[f.path]}
                  aria-label="Include {f.path} in the commit"
                  title={store.view.checkTargets(f.path).length > 1
                    ? `Applies to all ${store.view.checkTargets(f.path).length} selected files`
                    : undefined}
                  onmousedown={(e) => e.stopPropagation()}
                  onclick={(e) => e.stopPropagation()}
                  onchange={(e) => store.view.setChecked(store.view.checkTargets(f.path), e.currentTarget.checked)}
                />
              {/if}
              <StatusBadge status={f.status} />
              <span class="path">
                <span class="fname">{row.name}</span>
                {#if !store.fileView.tree && row.dir}<span class="dir">{row.dir}</span>{/if}
                {#if f.oldPath}<span class="dir">← {f.oldPath}</span>{/if}
              </span>
              <span class="nums">
                {#if threadsOn[f.path]}
                  <span
                    class="threads"
                    title="{threadsOn[f.path]} open review {threadsOn[f.path] === 1 ? 'thread' : 'threads'}"
                  >
                    <Codicon name="comment" size={11} />{threadsOn[f.path]}
                  </span>
                {/if}
                {#if f.binary}
                  <span class="bin">bin</span>
                {:else if f.additions != null}
                  {#if f.additions}<span class="add">+{f.additions}</span>{/if}
                  {#if f.deletions}<span class="del">−{f.deletions}</span>{/if}
                {/if}
              </span>
            </div>
          {/if}
        </div>
      {/each}
    </div>
  </div>
  {#if committing}<CommitBox />{/if}
</section>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<style>
  .files {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
    background: var(--bg);
  }
  .vbox {
    position: relative;
  }
  .vrow {
    position: absolute;
    left: 0;
    right: 0;
    height: 22px;
  }
  .section-row {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 10px 0 8px;
    border-top: 1px solid var(--border);
    background: var(--bg-pane);
    color: var(--fg-dim);
    font-size: 12px;
    font-weight: 600;
  }
  .section-row:hover {
    color: var(--fg);
  }
  .check {
    margin: 0 2px 0 0;
    flex: none;
    accent-color: var(--accent);
  }
  .dir-row {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding-right: 10px;
    white-space: nowrap;
    color: var(--fg-dim);
  }
  .dir-row:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .chev {
    display: inline-flex;
    transition: transform 0.12s;
    flex: none;
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .folder-icon {
    display: inline-flex;
    flex: none;
    color: var(--fg-faint);
  }
  .dname {
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .dcount {
    font-size: 11px;
    color: var(--fg-faint);
    margin-left: 4px;
  }
  .stats {
    color: var(--fg-dim);
    font-size: 12px;
    white-space: nowrap;
    display: flex;
    gap: 6px;
  }
  .add {
    color: var(--add);
  }
  .del {
    color: var(--del);
  }

  .details {
    flex: none;
    padding: 8px 10px;
    border-bottom: 1px solid var(--border);
    max-height: 40%;
    overflow-y: auto;
  }
  .details .subject {
    font-weight: 600;
    line-height: 1.35;
  }
  .body {
    margin: 6px 0 0;
    font-family: var(--sans);
    font-size: 12.5px;
    white-space: pre-wrap;
    color: var(--fg);
  }
  .more {
    color: var(--accent);
    font-size: 11.5px;
    padding: 1px 0;
    margin-top: 2px;
  }
  .more:hover {
    background: none;
    text-decoration: underline;
  }
  .meta {
    margin-top: 4px;
    font-size: 11.5px;
    color: var(--fg-dim);
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
  }
  .sha {
    font-family: var(--mono);
    font-size: 11px;
  }

  .list {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    outline: none;
    min-height: 0;
  }
  .hint {
    font-size: 11.5px;
    color: var(--fg-dim);
  }
  .file {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 22px;
    padding-right: 10px;
    white-space: nowrap;
  }
  .file:hover {
    background: var(--bg-hover);
  }
  .file.sel {
    background: var(--bg-sel-inactive);
  }
  .list:focus .file.sel {
    background: var(--bg-sel);
  }
  .list:focus .file.current {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .fname {
    font-weight: 500;
  }
  .dir {
    color: var(--fg-dim);
    margin-left: 6px;
    font-size: 12px;
  }
  .nums {
    flex: none;
    font-family: var(--mono);
    font-size: 11px;
    display: flex;
    gap: 5px;
  }
  .threads {
    display: flex;
    align-items: center;
    gap: 2px;
    color: var(--accent);
  }
  .bin {
    color: var(--fg-faint);
  }
</style>
