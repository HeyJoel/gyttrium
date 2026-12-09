<script lang="ts">
  import { onDestroy } from "svelte";
  import { api } from "#lib/api.ts";
  import { store, shortSha } from "#lib/store.svelte.ts";
  import { compactDate, formatAuthor } from "#lib/historyFormat.ts";
  import { copyText } from "#lib/clipboard.ts";
  import { commitWebItems, fileWebItems, lateWebItems } from "#lib/webMenu.ts";
  import { EMPTY_TREE, type Commit, type FileChange, type FilePair, type HistoryEntry } from "#lib/types.ts";
  import DiffView, { type LineMenuEvent } from "./DiffView.svelte";
  import { diffLineItems } from "#lib/fileMenu.ts";
  import Icon from "./Icon.svelte";
  import DiffControls from "./DiffControls.svelte";
  import ContextMenu, { type MenuEntry } from "./ContextMenu.svelte";
  import CommitTooltip from "./CommitTooltip.svelte";

  const PAGE = 200;
  /** `sha`: a commit to select once it's listed (blame's "Show in history"). */
  let { path, isDir, sha }: { path: string; isDir: boolean; sha?: string } = $props();
  const wt = store.view.selectedWorktree!;

  let entries = $state.raw<HistoryEntry[]>([]);
  let hasMore = $state(true);
  let loading = $state(false);
  let error = $state<string | null>(null);

  /** Selected rows as an inclusive index range [lo, hi] (lo = newest). */
  let anchor = $state<number | null>(null);
  let cursor = $state<number | null>(null);
  let range = $derived(
    anchor == null || cursor == null ? null : ([Math.min(anchor, cursor), Math.max(anchor, cursor)] as const),
  );

  let files = $state.raw<FileChange[]>([]);
  let file = $state.raw<FileChange | null>(null);
  let pair = $state.raw<FilePair | null>(null);
  let pairError = $state<string | null>(null);
  let token = 0;
  let listEl: HTMLDivElement;
  let menu = $state<{ x: number; y: number; items: MenuEntry[] } | null>(null);
  let view = $state<ReturnType<typeof DiffView> | null>(null);

  let pending: Promise<void> | null = null;
  /** Load the next page; while one is loading, wait for that instead. */
  function more(): Promise<void> {
    if (pending) return pending;
    if (!hasMore) return Promise.resolve();
    return (pending = loadPage().finally(() => (pending = null)));
  }
  async function loadPage() {
    loading = true;
    try {
      const page = await api.pathHistory(wt, store.view.headRev, path, isDir, entries.length, PAGE);
      entries = [...entries, ...page];
      hasMore = page.length === PAGE;
      if (anchor == null && entries.length && !sha) select(0, false);
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }
  // Closed while paging towards `sha`: stop asking for pages.
  let closed = false;
  onDestroy(() => (closed = true));
  async function start() {
    await more();
    if (!sha) return;
    // Page on until the commit is listed: a path's history is short next to the whole log.
    let i = entries.findIndex((h) => h.commit.sha === sha);
    while (i < 0 && hasMore && !error && !closed) {
      await more();
      i = entries.findIndex((h) => h.commit.sha === sha);
    }
    if (closed) return;
    if (i < 0) {
      if (entries.length) select(0, false);
      if (!error) store.showToast("That commit isn't in this file's history");
      return;
    }
    select(i, false);
    requestAnimationFrame(() => listEl?.querySelector(".row.cursor")?.scrollIntoView({ block: "center" }));
  }
  start();

  function close() {
    store.view.historyTarget = null;
  }

  function select(i: number, extend: boolean) {
    if (extend && anchor != null) cursor = i;
    else anchor = cursor = i;
    loadSelection();
  }

  /** The comparison for the current selection: oldest^ → newest. */
  function comparison() {
    if (!range) return null;
    const newest = entries[range[0]];
    const oldest = entries[range[1]];
    return { newest, oldest, base: oldest.commit.parents[0] ?? EMPTY_TREE, target: newest.commit.sha };
  }

  async function loadSelection() {
    const cmp = comparison();
    if (!cmp) return;
    const t = ++token;
    pairError = null;
    if (isDir) {
      const prefix = path ? path + "/" : "";
      const all = await api.getChanges(wt, cmp.base, cmp.target).catch((e) => {
        pairError = String(e);
        return [];
      });
      if (t !== token) return;
      files = all.filter((f) => f.path.startsWith(prefix) || f.oldPath?.startsWith(prefix));
      const keep = file && files.find((f) => f.path === file!.path);
      showFile(keep || files[0] || null);
    } else {
      // The file may have been renamed along the way: use its name at each end.
      const newName = cmp.newest.files[0]?.path ?? path;
      const oldEnd = cmp.oldest.files[0];
      const oldName = oldEnd?.oldPath ?? oldEnd?.path ?? newName;
      showFile({
        path: newName,
        oldPath: oldName !== newName ? oldName : null,
        status: range && range[0] === range[1] ? (cmp.newest.files[0]?.status ?? "M") : "M",
        additions: null,
        deletions: null,
        binary: false,
      });
    }
  }

  async function showFile(f: FileChange | null) {
    file = f;
    const cmp = comparison();
    if (!f || !cmp) {
      pair = null;
      return;
    }
    const t = ++token;
    try {
      const p = await api.getFilePair(wt, cmp.base, cmp.target, f.path, f.oldPath);
      if (t === token) pair = p;
    } catch (e) {
      if (t === token) pairError = String(e);
    }
  }

  function onScroll() {
    if (listEl.scrollTop + listEl.clientHeight > listEl.scrollHeight - 300) more();
  }

  function keydown(e: KeyboardEvent) {
    if (menu) return;
    if (e.key === "Escape") return close();
    // F7 / Shift+F7 like VS Code; Alt+Up/Down as an alternative (as in the Diff pane).
    if (e.key === "F7" || (e.altKey && (e.key === "ArrowDown" || e.key === "ArrowUp"))) {
      e.preventDefault();
      view?.navigate(e.shiftKey || e.key === "ArrowUp" ? "previous" : "next");
      return;
    }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      if ((e.target as HTMLElement).closest(".monaco-editor")) return;
      e.preventDefault();
      const next = Math.max(0, Math.min(entries.length - 1, (cursor ?? -1) + (e.key === "ArrowDown" ? 1 : -1)));
      select(next, e.shiftKey);
      requestAnimationFrame(() => listEl.querySelector(".row.cursor")?.scrollIntoView({ block: "nearest" }));
      if (next > entries.length - 20) more();
    }
  }

  // Right-click on the diff's text. Its new side is always a commit, never the working copy.
  function lineMenu(e: LineMenuEvent) {
    const cmp = comparison();
    if (!cmp || !file || !pair) return;
    const items = diffLineItems(e, { cmp, file, pair, onDisk: false, closeFirst: close });
    menu = { x: e.x, y: e.y, items };
  }

  async function openMenu(e: MouseEvent, h: HistoryEntry) {
    e.preventDefault();
    const { sha, subject } = h.commit;
    // The path as it was in this commit (a file may have been renamed since). A deletion is linked
    // in the commit before, where the file still was.
    const f = isDir ? null : h.files[0];
    const deleted = f?.status === "D";
    const at = deleted ? (h.commit.parents[0] ?? null) : sha;
    const repo = store.view.selectedRepo;
    const what = isDir ? "folder" : "file";
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: "Copy SHA", action: () => copyText(sha, "Copied SHA") },
        { label: "Copy subject line", action: () => copyText(subject, "Copied subject") },
        lateWebItems(repo, fileWebItems(wt, at, f?.path ?? path, isDir, null, what), { what }),
        lateWebItems(repo, commitWebItems(wt, sha, subject, "commit"), { what: "commit" }),
      ],
    };
  }

  // --- hover tooltip: the same one as the History pane's, after the same delay ---
  let tip = $state<{ commit: Commit; x: number; y: number } | null>(null);
  let tipTimer: ReturnType<typeof setTimeout> | undefined;
  let mouse = { x: 0, y: 0 };
  function hoverStart(c: Commit) {
    clearTimeout(tipTimer);
    if (tip) {
      tip = { commit: c, ...mouse };
      return;
    }
    tipTimer = setTimeout(() => (tip = { commit: c, ...mouse }), 550);
  }
  function hoverEnd() {
    clearTimeout(tipTimer);
    tip = null;
  }
  function hoverMove(e: MouseEvent) {
    mouse = { x: e.clientX, y: e.clientY };
  }
  /** A file's old name, on the commit that renamed it (file history only). */
  function renamedFrom(h: HistoryEntry): string | null {
    if (isDir) return null;
    return h.files.find((f) => f.oldPath && f.oldPath !== f.path)?.oldPath ?? null;
  }

  let problem = $derived.by(() => {
    if (!pair) return null;
    // The whole-file view shows the file after the change, and a deleted file has none.
    if (file?.status === "D" && store.diffOptions.layout === "file") return "This file was deleted.";
    for (const b of [pair.original, pair.modified]) {
      if (b.binary) return "Binary file — no text diff shown.";
      if (b.tooLarge) return "File is too large to show.";
    }
    return null;
  });
  // The header's path: a folder gets a trailing slash, and no path means the whole worktree.
  let shownPath = $derived(path ? path + (isDir ? "/" : "") : "(whole worktree)");
  const statusCls = (s: string) => ({ A: "add", D: "del", R: "ren", C: "ren" })[s] ?? "mod";
</script>

<svelte:window
  onkeydown={(e) => {
    hoverEnd();
    keydown(e);
  }}
  onblur={hoverEnd}
/>

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="History">
    <div class="head toolbar">
      <Icon name="clock" />
      <span class="title selectable" title={shownPath}>History: {shownPath}</span>
      <span class="spacer"></span>
      <DiffControls {view} showText={!!pair && !!file && !problem} wrapPath={file?.path ?? ""} />
      <button title="Close (Esc)" onclick={close}><Icon name="close" /></button>
    </div>

    <div class="body" class:dir={isDir}>
      <div
        class="commits"
        role="listbox"
        aria-label="Commits"
        tabindex="-1"
        bind:this={listEl}
        onscroll={() => {
          hoverEnd();
          onScroll();
        }}
        onmousemove={hoverMove}
        onmouseleave={hoverEnd}
      >
        {#if error}<div class="error">{error}</div>{/if}
        {#if !loading && !entries.length && !error}<div class="empty">No commits touch this path.</div>{/if}
        {#each entries as h, i (h.commit.sha)}
          {@const sel = range && i >= range[0] && i <= range[1]}
          <div
            class="row"
            class:sel
            class:cursor={cursor === i}
            role="option"
            tabindex="-1"
            aria-selected={!!sel}
            onmousedown={(e) => {
              if (e.button !== 0) return;
              e.preventDefault();
              hoverEnd();
              select(i, e.shiftKey);
            }}
            onmouseenter={() => (menu ? hoverEnd() : hoverStart(h.commit))}
            oncontextmenu={(e) => {
              hoverEnd();
              openMenu(e, h);
            }}
          >
            <span class="subject">{h.commit.subject}</span>
            <span class="meta">
              <span class="sha">{shortSha(h.commit.sha)}</span>
              <span class="author">{formatAuthor(h.commit.author, "first")}</span>
              <span class="when">{compactDate(h.commit.time)}</span>
            </span>
            {#if renamedFrom(h)}
              <span class="renamed">← {renamedFrom(h)}</span>
            {/if}
          </div>
        {/each}
        {#if loading}<div class="empty">Loading…</div>{/if}
      </div>

      {#if isDir}
        <div class="files">
          {#each files as f (f.path)}
            <div
              class="frow"
              class:sel={file?.path === f.path}
              role="option"
              tabindex="-1"
              aria-selected={file?.path === f.path}
              title={f.oldPath ? `${f.oldPath} → ${f.path}` : f.path}
              onmousedown={(e) => e.button === 0 && showFile(f)}
            >
              <span class="status {statusCls(f.status)}">{f.status}</span>
              <span class="fname">{f.path.slice(path ? path.length + 1 : 0)}</span>
            </div>
          {/each}
          {#if range && !files.length}<div class="empty">No files.</div>{/if}
        </div>
      {/if}

      <div class="diff">
        <div class="diff-body">
          {#if pair && file && !problem}
            <DiffView
              bind:this={view}
              original={pair.original.text ?? ""}
              modified={pair.modified.text ?? ""}
              path={file.path}
              options={store.diffOptions}
              onLineMenu={lineMenu}
            />
          {:else if pairError}
            <div class="error">{pairError}</div>
          {:else if problem}
            <div class="empty">{problem}</div>
          {/if}
        </div>
      </div>
    </div>
  </div>
</div>

{#if tip}
  <CommitTooltip commit={tip.commit} worktree={wt} x={tip.x} y={tip.y} />
{/if}
{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 350;
    background: var(--backdrop);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    width: min(1500px, 94vw);
    height: 88vh;
    background: var(--bg);
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    box-shadow: var(--shadow-pop);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .spacer {
    flex: 1;
  }

  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(240px, 340px) minmax(0, 1fr);
  }
  .body.dir {
    grid-template-columns: minmax(240px, 320px) minmax(180px, 260px) minmax(0, 1fr);
  }
  .commits,
  .files {
    overflow-y: auto;
    border-right: 1px solid var(--border);
    min-height: 0;
  }
  .row {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 1px;
    padding: 5px 10px;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .row.sel {
    background: var(--bg-sel);
  }
  .row.cursor {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .subject {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    display: flex;
    gap: 8px;
    font-size: 11.5px;
    color: var(--fg-dim);
    white-space: nowrap;
    min-width: 0;
  }
  .sha {
    flex: none;
    font-family: var(--mono);
    font-size: 11px;
    color: var(--fg-faint);
  }
  .author {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .when {
    flex: none;
  }
  .renamed {
    font-size: 11px;
    color: var(--fg-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .frow {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    padding: 0 8px;
    white-space: nowrap;
  }
  .frow:hover {
    background: var(--bg-hover);
  }
  .frow.sel {
    background: var(--bg-sel);
  }
  .fname {
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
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

  .diff {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .diff-body {
    position: relative;
    flex: 1;
    min-height: 0;
  }
</style>
