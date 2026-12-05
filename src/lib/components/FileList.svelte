<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import type { FileChange } from "#lib/types.ts";
  import Icon from "./Icon.svelte";
  import SelectionMark from "./SelectionMark.svelte";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import { fileMenuItems, multiFileMenuItems } from "#lib/fileMenu.ts";
  import { copyText } from "#lib/clipboard.ts";
  import { WORKTREE } from "#lib/types.ts";
  import { mac } from "#lib/shortcuts.ts";
  import { keepScroll, scrollRowIntoView, visibleRange } from "#lib/virtualList.ts";

  import CommitBox from "./CommitBox.svelte";

  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  // This tab's view (each tab gets its own FileList).
  const view = store.view;

  // --- virtualised rows ---
  const ROW = 22;
  let scrollTop = $state(0);
  let listHeight = $state(300);
  let allRows = $derived(store.view.fileRows);
  let visibleRows = $derived.by(() => {
    const { first, last } = visibleRange(scrollTop, listHeight, ROW, allRows.length);
    return allRows.slice(first, last).map((row, k) => ({ row, i: first + k }));
  });
  let selSet = $derived(new Set(store.view.fileSel));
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
  function openMenu(e: MouseEvent, path: string, isDir: boolean) {
    e.preventDefault();
    if (mac && e.ctrlKey) return; // Ctrl-click is multi-select on macOS
    const multi = !isDir && store.view.fileSel.length > 1 && store.view.fileSel.includes(path);
    // Uncommitted changes are on disk, except deletions.
    const onDisk = canRevert && store.view.visibleFiles.find((f) => f.path === path)?.status !== "D";
    const items = multi
      ? multiFileMenuItems(store.view.fileSel, canRevert)
      : fileMenuItems({ path, isDir, canRevert, onDisk });
    menu = { x: e.clientX, y: e.clientY, items };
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

  const STATUS: Record<string, { label: string; cls: string }> = {
    A: { label: "Added", cls: "add" },
    "?": { label: "Untracked", cls: "add" },
    M: { label: "Modified", cls: "mod" },
    D: { label: "Deleted", cls: "del" },
    R: { label: "Renamed", cls: "ren" },
    C: { label: "Copied", cls: "ren" },
    T: { label: "Type changed", cls: "mod" },
    U: { label: "Unmerged", cls: "del" },
  };

  const INDENT = 14;
  let filterInput: HTMLInputElement;

  function filterKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      store.view.fileFilter = "";
      filterInput.blur();
    } else if (e.key === "ArrowDown" || e.key === "Enter") {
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

  function keydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      store.view.moveFile(e.key === "ArrowDown" ? 1 : -1, e.shiftKey);
      requestAnimationFrame(() => ensureVisible(store.view.selectedFile?.path));
    } else if (e.key === " " && committing && store.view.selectedFile) {
      // Space toggles the checkboxes of the selected files (like TortoiseGit).
      e.preventDefault();
      const targets = store.view.checkTargets(store.view.selectedFile.path);
      const on = !targets.every((p) => store.view.commitChecked[p]);
      store.view.setChecked(targets, on);
    }
  }

  const st = (f: FileChange) => STATUS[f.status] ?? { label: f.status, cls: "mod" };
</script>

<section class="files">
  <div class="toolbar" role="group" aria-label="Changes header" oncontextmenu={headMenu}>
    <SelectionMark />
    <span class="title">
      {#if store.view.comparison}{store.view.comparison.label}{:else}Changes{/if}
    </span>
    <span class="spacer"></span>
    {#if store.view.changes.length}
      <span class="stats">
        {store.view.changes.length} file{store.view.changes.length === 1 ? "" : "s"}
        <span class="add">+{totals.add}</span>
        <span class="del">−{totals.del}</span>
      </span>
    {/if}
  </div>

  <div class="filterbar">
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
    <label class="filter">
      <Icon name="search" size={13} />
      <input
        autocapitalize="off"
        autocorrect="off"
        bind:this={filterInput}
        bind:value={store.view.fileFilter}
        onkeydown={filterKey}
        placeholder="Filter files"
        spellcheck="false"
        autocomplete="off"
      />
      {#if store.view.fileFilter}
        <button class="clear" title="Clear filter (Esc)" onclick={() => (store.view.fileFilter = "")}>
          <Icon name="close" size={11} />
        </button>
      {/if}
    </label>
    {#if store.view.fileFilter && store.view.changes.length}
      <span class="match">{store.view.visibleFiles.length}/{store.view.changes.length}</span>
    {/if}
    <button
      class="tool"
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
  </div>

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
    role="listbox"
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
    <div class="vbox" style="height:{allRows.length * ROW}px">
      {#each visibleRows as { row, i } (row.kind === "file" ? "f:" + row.file.path : row.key)}
        <div class="vrow" style="top:{i * ROW}px">
          {#if row.kind === "section"}
            {@const testFiles = store.view.changes.filter((f) => store.isTestPath(f.path)).map((f) => f.path)}
            {@const st = checkState(testFiles)}
            <!-- svelte-ignore a11y_click_events_have_key_events (keys handled by the listbox) -->
            <div
              class="section-row"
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
              role="treeitem"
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
            {@const info = st(f)}
            <!-- svelte-ignore a11y_click_events_have_key_events (keys handled by the listbox) -->
            <div
              class="file"
              class:sel={selSet.has(f.path)}
              class:current={store.view.selectedFile?.path === f.path}
              style="padding-left:{8 + row.depth * INDENT + (store.fileView.tree ? 15 : 0)}px"
              role="option"
              tabindex="-1"
              aria-selected={selSet.has(f.path)}
              title={f.oldPath ? `${f.oldPath} → ${f.path}` : f.path}
              onmousedown={(e) => {
                if (e.button !== 0) return;
                if (e.shiftKey) e.preventDefault();
                store.view.clickFile(f, e);
              }}
              oncontextmenu={(e) => openMenu(e, f.path, false)}
            >
              {#if committing}
                <input
                  class="check"
                  type="checkbox"
                  checked={!!store.view.commitChecked[f.path]}
                  title={store.view.checkTargets(f.path).length > 1
                    ? `Applies to all ${store.view.checkTargets(f.path).length} selected files`
                    : undefined}
                  onmousedown={(e) => e.stopPropagation()}
                  onclick={(e) => e.stopPropagation()}
                  onchange={(e) => store.view.setChecked(store.view.checkTargets(f.path), e.currentTarget.checked)}
                />
              {/if}
              <span class="status {info.cls}" title={info.label}>{f.status === "?" ? "U" : f.status}</span>
              <span class="path">
                <span class="fname">{row.name}</span>
                {#if !store.fileView.tree && row.dir}<span class="dir">{row.dir}</span>{/if}
                {#if f.oldPath}<span class="dir">← {f.oldPath}</span>{/if}
              </span>
              <span class="nums">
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
  .filterbar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    border-bottom: 1px solid var(--border);
  }
  .filter {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 4px 0 7px;
    border: 1px solid var(--border-control);
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--fg-faint);
  }
  .filter:focus-within {
    border-color: var(--accent);
  }
  .filter input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--fg);
    font: inherit;
    font-size: 12.5px;
    user-select: text;
    -webkit-user-select: text;
  }
  .clear {
    padding: 2px;
    color: var(--fg-dim);
  }
  .match {
    color: var(--fg-dim);
    font-size: 11.5px;
    white-space: nowrap;
  }

  /* Filter-bar buttons share the filter box's 24px height. */
  .tool {
    padding: 0 6px;
    height: 24px;
    flex: none;
    color: var(--fg-dim);
  }
  .filterbar .seg {
    height: 24px;
  }
  .filterbar .seg span {
    padding: 0 6px;
  }
  .tool.on {
    color: var(--accent);
    background: var(--bg-sel);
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
    color: var(--fg-faint);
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
  .status {
    flex: none;
    width: 16px;
    height: 16px;
    border-radius: 3px;
    font-size: 10.5px;
    font-weight: 700;
    display: grid;
    place-items: center;
    font-family: var(--mono);
  }
  .status.add {
    color: var(--add);
    background: color-mix(in srgb, var(--add) 15%, transparent);
  }
  .status.del {
    color: var(--del);
    background: color-mix(in srgb, var(--del) 15%, transparent);
  }
  .status.mod {
    color: var(--mod);
    background: color-mix(in srgb, var(--mod) 15%, transparent);
  }
  .status.ren {
    color: var(--ren);
    background: color-mix(in srgb, var(--ren) 15%, transparent);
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
  .bin {
    color: var(--fg-faint);
  }
</style>
