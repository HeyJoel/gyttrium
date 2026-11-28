<script lang="ts">
  import { store, shortSha } from "$lib/store.svelte";
  import { SINCE } from "$lib/types";
  import Icon from "./Icon.svelte";

  const ROW_H = 24;
  const OVERSCAN = 10;

  let viewport: HTMLDivElement;
  let scrollTop = $state(0);
  let height = $state(400);

  let rows = $derived(store.rows);
  let first = $derived(Math.max(0, Math.floor(scrollTop / ROW_H) - OVERSCAN));
  let last = $derived(Math.min(rows.length, Math.ceil((scrollTop + height) / ROW_H) + OVERSCAN));
  let visible = $derived(rows.slice(first, last));
  let selected = $derived(new Set(store.selection));
  let wt = $derived(store.currentWorktree);
  let info = $derived(store.branchInfo);

  // Reset scroll when switching worktree.
  $effect(() => {
    store.selectedWorktree;
    if (viewport) viewport.scrollTop = 0;
  });

  function onScroll() {
    scrollTop = viewport.scrollTop;
    if (scrollTop + height > rows.length * ROW_H - ROW_H * 100) store.loadMore();
  }

  // Select on mousedown (like native lists). This also catches Ctrl-click on
  // macOS, which never produces a `click` event because it opens a context menu.
  function pointerSelect(e: MouseEvent, id: string) {
    if (e.button !== 0) return;
    e.preventDefault();
    viewport?.focus({ preventScroll: true });
    store.clickRow(id, e);
  }

  function keydown(e: KeyboardEvent) {
    const page = Math.max(1, Math.floor(height / ROW_H) - 1);
    const step = { ArrowDown: 1, ArrowUp: -1, PageDown: page, PageUp: -page }[e.key];
    if (step === undefined) return;
    e.preventDefault();
    store.moveSelection(step, e.shiftKey);
    scrollIntoView();
  }

  function scrollIntoView() {
    const i = rows.findIndex((r) => r.id === store.cursor);
    if (!viewport) return;
    if (i < 0) {
      viewport.scrollTop = 0;
      return;
    }
    const top = i * ROW_H;
    if (top < viewport.scrollTop) viewport.scrollTop = top;
    else if (top + ROW_H > viewport.scrollTop + height) viewport.scrollTop = top + ROW_H - height;
  }

  const dateFmt = new Intl.DateTimeFormat(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
  const rel = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
  function when(t: number) {
    const diff = Date.now() / 1000 - t;
    if (diff < 60) return "just now";
    if (diff < 3600) return rel.format(-Math.floor(diff / 60), "minute");
    if (diff < 86400) return rel.format(-Math.floor(diff / 3600), "hour");
    if (diff < 86400 * 7) return rel.format(-Math.floor(diff / 86400), "day");
    return dateFmt.format(new Date(t * 1000));
  }

  function plural(n: number, word: string) {
    return `${n} ${word}${n === 1 ? "" : "s"}`;
  }

  const AUTO = "__auto__";
  let baseChoice = $derived(store.selectedWorktree ? (store.baseOverrides[store.selectedWorktree] ?? "") : "");
</script>

<section class="history">
  <div class="toolbar">
    <Icon name="branch" />
    <span class="title">
      {#if wt}{wt.branch ?? `detached @ ${wt.head?.slice(0, 7)}`}{:else}History{/if}
    </span>
    {#if store.hasBase && info}
      <span class="meta" title="Compared with {store.baseName}">
        {info.ahead} ahead{#if info.behind} · {info.behind} behind{/if}
      </span>
    {/if}
    <span class="spacer"></span>
    {#if wt && info}
      <label class="base-pick" title="Branch this worktree is compared against">
        <span>vs</span>
        <select
          value={baseChoice || AUTO}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLSelectElement).value;
            store.setBase(v === AUTO ? null : v);
          }}
        >
          <!-- When auto-detecting, show the detected branch itself as the value. -->
          {#if !baseChoice}
            <option value={AUTO}>{info.base ?? "none found"}</option>
          {:else}
            <option value={AUTO}>Auto-detect</option>
          {/if}
          <option disabled>──────────</option>
          {#each info.candidates as c}
            {#if c !== wt.branch && (baseChoice || c !== info.base)}<option value={c}>{c}</option>{/if}
          {/each}
        </select>
      </label>
    {/if}
    <button title="Reload history" onclick={() => store.reloadLog(true)} disabled={!wt}>
      <Icon name="refresh" />
    </button>
  </div>

  {#if store.hasBase}
    {@const sel = selected.has(SINCE)}
    <div
      class="since"
      class:sel
      role="button"
      tabindex="-1"
      onmousedown={(e) => pointerSelect(e, SINCE)}
      oncontextmenu={(e) => e.preventDefault()}
    >
      <!-- An asterisk in the bullet column: "all of the commits below". -->
      <svg class="bullet since-icon" width="22" height="24" aria-hidden="true">
        <g stroke="var(--accent)" stroke-width="1.8" stroke-linecap="round">
          <line x1="11" y1="6.5" x2="11" y2="17.5" />
          <line x1="6.24" y1="9.25" x2="15.76" y2="14.75" />
          <line x1="6.24" y1="14.75" x2="15.76" y2="9.25" />
        </g>
      </svg>
      <span class="since-label">All changes since <b>{store.baseName}</b></span>
      <span class="since-meta">
        {plural(info?.ahead ?? 0, "commit")}{#if store.dirtyCount} + uncommitted{/if}
      </span>
    </div>
  {/if}

  <div class="header">
    <span></span><span>Message</span><span>Author</span><span>Date</span><span>SHA</span>
  </div>

  <div
    class="viewport"
    bind:this={viewport}
    bind:clientHeight={height}
    onscroll={onScroll}
    onkeydown={keydown}
    tabindex="0"
    role="listbox"
    aria-multiselectable="true"
  >
    {#if store.logError}
      <div class="error">{store.logError}</div>
    {:else if !wt}
      <div class="empty">Select a worktree on the left to see its history.</div>
    {:else if !rows.length && !store.loadingLog}
      <div class="empty">No commits yet.</div>
    {/if}

    <div class="spacer-box" style="height:{rows.length * ROW_H}px">
      {#each visible as row, i (row.id)}
        {@const top = (first + i) * ROW_H}
        {#if row.kind === "divider"}
          <div
            class="divider"
            style="top:{top}px"
            role="button"
            tabindex="-1"
            onmousedown={(e) => {
              if (e.button === 0) {
                e.preventDefault();
                store.toggleBaseExpanded();
              }
            }}
          >
            <span class="chev" class:open={store.baseExpanded}><Icon name="chevron" size={12} /></span>
            <span>Earlier commits on <b>{store.baseName}</b></span>
            {#if info?.mergeBase}
              <span class="fork">forked at {shortSha(info.mergeBase)}</span>
            {/if}
            {#if store.baseExpanded && store.baseHistory?.loading}<span class="fork">loading…</span>{/if}
          </div>
        {:else if row.kind === "empty-branch"}
          <div class="row note" style="top:{top}px">
            <span></span><span>No commits on this branch yet</span>
          </div>
        {:else}
          {@const idx = first + i}
          {@const prev = rows[idx - 1]}
          {@const next = rows[idx + 1]}
          <div
            class="row"
            class:sel={selected.has(row.id)}
            class:cursor={store.cursor === row.id}
            class:base={row.kind === "commit" && row.section === "base"}
            style="top:{top}px"
            role="option"
            aria-selected={selected.has(row.id)}
            tabindex="-1"
            onmousedown={(e) => pointerSelect(e, row.id)}
            oncontextmenu={(e) => e.preventDefault()}
          >
            <!-- A timeline bullet: line joins neighbouring rows of the same section. -->
            <svg class="bullet" width="22" height={ROW_H} aria-hidden="true">
              {#if row.kind === "commit"}
                {@const color = row.section === "base" ? "var(--fg-faint)" : "var(--accent)"}
                {#if prev && (prev.kind === "worktree" || (prev.kind === "commit" && prev.section === row.section))}
                  <line x1="11" y1="0" x2="11" y2={ROW_H / 2} stroke={color} />
                {/if}
                {#if next?.kind === "commit" && next.section === row.section || (!next && store.hasMore)}
                  <line x1="11" y1={ROW_H / 2} x2="11" y2={ROW_H} stroke={color} />
                {/if}
                {#if row.commit.parents.length > 1}
                  <circle cx="11" cy={ROW_H / 2} r="3.5" fill="var(--bg)" stroke={color} stroke-width="2" />
                {:else}
                  <circle cx="11" cy={ROW_H / 2} r="4" fill={color} />
                {/if}
              {:else}
                {#if next?.kind === "commit"}
                  <line x1="11" y1={ROW_H / 2} x2="11" y2={ROW_H} stroke="var(--mod)" stroke-dasharray="2 2" />
                {/if}
                <circle cx="11" cy={ROW_H / 2} r="4" fill="var(--bg)" stroke="var(--mod)" stroke-width="2" />
              {/if}
            </svg>
            {#if row.kind === "commit"}
              <span class="subject">
                {#each row.commit.refs as ref}
                  <span class="ref {ref.kind}" class:current={ref.current}>{ref.name}</span>
                {/each}
                <span class="text">{row.commit.subject}</span>
              </span>
              <span class="author" title={row.commit.email}>{row.commit.author}</span>
              <span class="date" title={dateFmt.format(new Date(row.commit.time * 1000))}
                >{when(row.commit.time)}</span
              >
              <span class="sha">{shortSha(row.commit.sha)}</span>
            {:else}
              <span class="subject wt-subject">
                Uncommitted changes <span class="count">{row.count}</span>
              </span>
              <span></span><span></span><span></span>
            {/if}
          </div>
        {/if}
      {/each}
    </div>
    {#if store.loadingLog && !rows.length}
      <div class="empty">Loading…</div>
    {/if}
  </div>
</section>

<style>
  .history {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
    background: var(--bg);
  }
  .meta { color: var(--fg-dim); font-size: 12px; white-space: nowrap; }

  .base-pick {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--fg-dim);
    font-size: 12px;
  }
  .base-pick select {
    font: inherit;
    color: var(--fg);
    background: var(--bg-input);
    border: 1px solid var(--border);
    border-radius: 5px;
    padding: 1px 6px;
    max-width: 200px;
  }

  .since {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 10px 0 0;
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--accent) 6%, var(--bg));
  }
  .since:hover { background: color-mix(in srgb, var(--accent) 11%, var(--bg)); }
  .since.sel {
    background: var(--bg-sel);
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .since-icon { flex: none; }
  .since-label { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .since-meta { color: var(--fg-dim); font-size: 12px; white-space: nowrap; }

  .header, .row {
    display: grid;
    grid-template-columns: 22px minmax(120px, 1fr) minmax(60px, 130px) 118px 72px;
    align-items: center;
  }
  .header {
    flex: none;
    height: 24px;
    border-bottom: 1px solid var(--border);
    color: var(--fg-dim);
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }
  .header span { padding: 0 8px; overflow: hidden; white-space: nowrap; }

  .viewport {
    flex: 1;
    overflow: auto;
    position: relative;
    outline: none;
    min-height: 0;
  }
  .spacer-box { position: relative; min-width: 100%; }
  .row, .divider {
    position: absolute;
    left: 0;
    right: 0;
    height: 24px;
    white-space: nowrap;
  }
  .row:hover { background: var(--bg-hover); }
  .row.sel { background: var(--bg-sel-inactive); }
  .viewport:focus-within .row.sel { background: var(--bg-sel); }
  .viewport:focus-within .row.cursor { box-shadow: inset 2px 0 0 var(--accent); }
  .bullet { display: block; margin-left: 4px; }
  .bullet line { stroke-width: 1.5; }
  .row > span {
    padding: 0 8px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row.base .subject .text, .row.base .author { color: var(--fg-dim); }
  .row.note { color: var(--fg-faint); font-style: italic; }

  .divider {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    color: var(--fg-dim);
    font-size: 12px;
    background: var(--bg-pane);
    border-top: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
  }
  .divider:hover { color: var(--fg); background: var(--bg-hover); }
  .chev { display: inline-flex; transition: transform 0.12s; }
  .chev.open { transform: rotate(90deg); }
  .fork { color: var(--fg-faint); font-family: var(--mono); font-size: 11px; }

  .subject { display: flex; align-items: center; gap: 4px; min-width: 0; }
  .subject .text { overflow: hidden; text-overflow: ellipsis; }
  .wt-subject { color: var(--mod); font-weight: 500; }
  .count {
    font-size: 11px;
    padding: 0 5px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--mod) 18%, transparent);
  }
  .author { color: var(--fg-dim); }
  .date { color: var(--fg-dim); font-size: 12px; }
  .sha { font-family: var(--mono); font-size: 11.5px; color: var(--fg-faint); }

  .ref {
    flex: none;
    font-size: 11px;
    line-height: 16px;
    padding: 0 5px;
    border-radius: 4px;
    font-weight: 500;
    max-width: 220px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ref.branch { background: var(--badge-branch); color: var(--badge-branch-fg); }
  .ref.remote { background: var(--badge-remote); color: var(--badge-remote-fg); }
  .ref.tag { background: var(--badge-tag); color: var(--badge-tag-fg); }
  .ref.head { background: var(--badge-head); color: var(--badge-head-fg); }
  .ref.current {
    background: var(--badge-head);
    color: var(--badge-head-fg);
    font-weight: 700;
  }
</style>
