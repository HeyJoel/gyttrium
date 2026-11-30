<script lang="ts">
  import { api } from "#lib/api.ts";
  import { store, shortSha } from "#lib/store.svelte.ts";
  import { compactDate, formatAuthor, fullDate } from "#lib/historyFormat.ts";
  import { copyText } from "#lib/clipboard.ts";
  import { EMPTY_TREE, type FileChange, type FilePair, type HistoryEntry } from "#lib/types.ts";
  import DiffView from "./DiffView.svelte";
  import Icon from "./Icon.svelte";
  import Codicon from "./Codicon.svelte";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";

  const PAGE = 200;
  let { path, isDir }: { path: string; isDir: boolean } = $props();
  const wt = store.selectedWorktree!;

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
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  let view = $state<ReturnType<typeof DiffView> | null>(null);

  async function more() {
    if (!hasMore || loading) return;
    loading = true;
    try {
      const page = await api.pathHistory(wt, store.headRev, path, isDir, entries.length, PAGE);
      entries = [...entries, ...page];
      hasMore = page.length === PAGE;
      if (anchor == null && entries.length) select(0, false);
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }
  more();

  function close() {
    store.historyTarget = null;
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
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      if ((e.target as HTMLElement).closest(".monaco-editor")) return;
      e.preventDefault();
      const next = Math.max(0, Math.min(entries.length - 1, (cursor ?? -1) + (e.key === "ArrowDown" ? 1 : -1)));
      select(next, e.shiftKey);
      requestAnimationFrame(() => listEl.querySelector(".row.cursor")?.scrollIntoView({ block: "nearest" }));
      if (next > entries.length - 20) more();
    }
  }

  function openMenu(e: MouseEvent, h: HistoryEntry) {
    e.preventDefault();
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: "Copy SHA", action: () => copyText(h.commit.sha, "Copied SHA") },
        { label: "Copy subject line", action: () => copyText(h.commit.subject, "Copied subject") },
      ],
    };
  }

  let summary = $derived.by(() => {
    const cmp = comparison();
    if (!cmp || !range) return "";
    if (range[0] === range[1]) return `${shortSha(cmp.newest.commit.sha)} · ${cmp.newest.commit.subject}`;
    return `${range[1] - range[0] + 1} commits: ${shortSha(cmp.oldest.commit.sha)}^ → ${shortSha(cmp.newest.commit.sha)}`;
  });

  let problem = $derived.by(() => {
    if (!pair) return null;
    for (const b of [pair.original, pair.modified]) {
      if (b.binary) return "Binary file — no text diff shown.";
      if (b.tooLarge) return "File is too large to show.";
    }
    return null;
  });
  const statusCls = (s: string) => ({ A: "add", D: "del", R: "ren", C: "ren" })[s] ?? "mod";
</script>

<svelte:window onkeydown={keydown} />

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="History">
    <div class="head">
      <Icon name="clock" />
      <span class="title">History</span>
      <code class="path selectable">{path || "(whole worktree)"}{isDir && path ? "/" : ""}</code>
      <span class="count">{entries.length}{hasMore ? "+" : ""} commits</span>
      <span class="spacer"></span>
      <span class="hint">⇧-click or ⇧↑↓ for a range</span>
      <button
        class="seg"
        title={store.diffOptions.sideBySide ? "Side by side — click for inline" : "Inline — click for side by side"}
        onclick={() => store.setDiffOption("sideBySide", !store.diffOptions.sideBySide)}
      >
        <span class:on={store.diffOptions.sideBySide}><Codicon name="diffSideBySide" /></span>
        <span class:on={!store.diffOptions.sideBySide}><Codicon name="diffSingle" /></span>
      </button>
      <button title="Close (Esc)" onclick={close}><Icon name="close" /></button>
    </div>

    <div class="body" class:dir={isDir}>
      <div class="commits" bind:this={listEl} onscroll={onScroll}>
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
            title="{h.commit.subject}\n{h.commit.author} · {fullDate(h.commit.time)}\n{h.commit.sha}"
            onmousedown={(e) => {
              if (e.button !== 0) return;
              e.preventDefault();
              select(i, e.shiftKey);
            }}
            oncontextmenu={(e) => openMenu(e, h)}
          >
            <span class="subject">{h.commit.subject}</span>
            <span class="meta">
              <span>{formatAuthor(h.commit.author, "first")}</span>
              <span>{compactDate(h.commit.time)}</span>
            </span>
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
        <div class="diff-head" title={summary}>
          {#if file}<span class="fpath">{file.oldPath ? `${file.oldPath} → ` : ""}{file.path}</span>{/if}
          <span class="sum">{summary}</span>
          <span class="spacer"></span>
          <button title="Previous change" onclick={() => view?.navigate("previous")}><Codicon name="arrowUp" /></button>
          <button title="Next change" onclick={() => view?.navigate("next")}><Codicon name="arrowDown" /></button>
        </div>
        <div class="diff-body">
          {#if pair && file && !problem}
            <DiffView
              bind:this={view}
              original={pair.original.text ?? ""}
              modified={pair.modified.text ?? ""}
              path={file.path}
              options={store.diffOptions}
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
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 38px;
    padding: 0 10px 0 12px;
    border-bottom: 1px solid var(--border);
    background: var(--bg-pane);
    flex: none;
    min-width: 0;
  }
  .title {
    font-weight: 600;
  }
  .path {
    font-family: var(--mono);
    font-size: 12px;
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--bg);
    border: 1px solid var(--border);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .count,
  .hint {
    color: var(--fg-dim);
    font-size: 12px;
    white-space: nowrap;
  }
  .hint {
    color: var(--fg-faint);
  }
  .spacer {
    flex: 1;
  }
  .seg {
    display: flex;
    gap: 0;
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 1px;
  }
  .seg span {
    display: inline-flex;
    padding: 1px 5px;
    border-radius: 4px;
    color: var(--fg-dim);
  }
  .seg span.on {
    background: var(--bg-sel);
    color: var(--accent);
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
    justify-content: space-between;
    font-size: 11.5px;
    color: var(--fg-dim);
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
  .diff-head {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 8px 0 10px;
    border-bottom: 1px solid var(--border);
    flex: none;
    min-width: 0;
    font-size: 12px;
  }
  .fpath {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .sum {
    color: var(--fg-dim);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .diff-body {
    position: relative;
    flex: 1;
    min-height: 0;
  }
</style>
