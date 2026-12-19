<script lang="ts">
  import { untrack } from "svelte";
  import { store, shortSha } from "#lib/store.svelte.ts";
  import { SINCE } from "#lib/types.ts";
  import { displayRefs, formatAuthor, formatDate, refTitle } from "#lib/historyFormat.ts";
  import type { Commit } from "#lib/types.ts";
  import Icon from "./Icon.svelte";
  import Codicon from "./Codicon.svelte";
  import HistoryOptionsMenu from "./HistoryOptionsMenu.svelte";
  import ModeToggle from "./ModeToggle.svelte";
  import FilterBar from "./FilterBar.svelte";
  import OperationBanner from "./OperationBanner.svelte";
  import { mac, reviewTip } from "#lib/shortcuts.ts";
  import { keepScroll, scrollRowIntoView, visibleRange } from "#lib/virtualList.ts";
  import CommitTooltip from "./CommitTooltip.svelte";
  import GoneNotice from "./GoneNotice.svelte";
  import ContextMenu, { type MenuEntry } from "./ContextMenu.svelte";
  import { copyText } from "#lib/clipboard.ts";
  import { api } from "#lib/api.ts";
  import MessageDialog from "./MessageDialog.svelte";
  import ResetDialog from "./ResetDialog.svelte";
  import TagDialog from "./manage/TagDialog.svelte";
  import NewWorktreeDialog from "./manage/NewWorktreeDialog.svelte";
  import PullButton from "./PullButton.svelte";
  import PushButton from "./PushButton.svelte";
  import { middlePaneItems } from "#lib/paneMenu.ts";
  import { commitWebItems, gyttriumLinkItem, lateWebItems } from "#lib/webMenu.ts";

  // The header's Push button, whose dialog the header menu's Push opens too.
  let pushButton = $state<ReturnType<typeof PushButton> | null>(null);

  // --- right-click menu --------------------------------------------------------
  let menu = $state<{ x: number; y: number; items: MenuEntry[] } | null>(null);
  async function openMenu(e: MouseEvent, c: Commit) {
    e.preventDefault();
    // On macOS Ctrl-click also fires contextmenu; that gesture is multi-select.
    if (mac && e.ctrlKey) return;
    hoverEnd();
    // Right-clicking outside the selection selects that commit first.
    if (!store.view.selection.includes(c.sha)) store.view.selectRow(c.sha);

    const items: MenuEntry[] = [];
    const canEdit = store.view.canRewrite(c.sha) && !!store.view.currentWorktree?.branch;
    const run = store.view.selectedRun;
    if (canEdit && run) items.push({ label: `Combine ${run.length} commits…`, action: () => openSquash(run) });
    if (canEdit) items.push({ label: "Edit message…", action: () => openReword(c) });
    // Tags: create one here, or push the ones already on it (deleting them is with Reset, at the end).
    const tags = c.refs.filter((r) => r.kind === "tag");
    items.push({ label: "Create tag…", separator: true, action: () => (tagTarget = c) });
    for (const t of tags) items.push({ label: `Push tag ${t.name}`, action: () => store.view.pushTag(t.name) });
    items.push(
      { label: "Copy SHA", separator: true, hint: shortSha(c.sha) + "…", action: () => copyText(c.sha, "Copied SHA") },
      {
        label: "Copy short SHA",
        hint: c.sha.slice(0, 7),
        action: () => copyText(c.sha.slice(0, 7), "Copied short SHA"),
      },
      { label: "Copy subject line", action: () => copyText(c.subject, "Copied subject") },
    );
    const wt = store.view.selectedWorktree;
    const repo = store.view.selectedRepo;
    if (repo) items.push(gyttriumLinkItem(repo, { branch: store.view.viewName, commit: c.sha }));
    if (wt) items.push(lateWebItems(repo, commitWebItems(wt, c.sha, c.subject)));
    tags.forEach((t, i) =>
      items.push({
        label: `Delete tag ${t.name}…`,
        separator: i === 0,
        action: () => store.view.requestDeleteTag(t.name),
      }),
    );
    if (!store.view.viewRef && c.sha !== store.view.currentWorktree?.head) {
      items.push({ label: "Reset to this commit…", separator: !tags.length, action: () => (resetTarget = c) });
    }
    menu = { x: e.clientX, y: e.clientY, items };
  }
  function headMenu(e: MouseEvent) {
    e.preventDefault();
    hoverEnd();
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: middlePaneItems(
        () => pushButton?.push(),
        (branch) => store.view.selectedRepo && (newWorktree = { repo: store.view.selectedRepo, branch }),
      ),
    };
  }

  let resetTarget = $state<Commit | null>(null);
  /** "New worktree from this branch…" in the header's menu, for a branch viewed without a worktree. */
  let newWorktree = $state<{ repo: string; branch: string } | null>(null);
  let tagTarget = $state<Commit | null>(null);

  // --- reword / squash dialog -----------------------------------------------------
  let dialog = $state<{
    title: string;
    initial: string;
    confirmLabel: string;
    note: string;
    warnings: string[];
    run: (msg: string) => Promise<void>;
  } | null>(null);

  async function pushedWarning(sha: string) {
    const wt = store.view.selectedWorktree!;
    const remotes = await api.remotesContaining(wt, sha).catch(() => []);
    return remotes.length ? [`Already pushed to ${remotes.join(", ")} — you'll need to force-push after this.`] : [];
  }

  async function openReword(c: Commit) {
    const wt = store.view.selectedWorktree!;
    const [d, warnings] = await Promise.all([api.getCommitDetails(wt, c.sha), pushedWarning(c.sha)]);
    dialog = {
      title: `Edit message · ${shortSha(c.sha)}`,
      initial: d.message,
      confirmLabel: "Save message",
      note: "Rewrites this commit and the ones after it. Files and uncommitted changes aren't touched.",
      warnings,
      run: async (msg) => {
        await store.view.rewordCommit(c.sha, msg);
        dialog = null;
      },
    };
  }

  async function openSquash(run: Commit[]) {
    const wt = store.view.selectedWorktree!;
    const newest = run[0];
    const oldest = run[run.length - 1];
    const [details, warnings] = await Promise.all([
      Promise.all([...run].reverse().map((c) => api.getCommitDetails(wt, c.sha))),
      pushedWarning(oldest.sha),
    ]);
    dialog = {
      title: `Combine ${run.length} commits into one`,
      // Oldest first, like `git rebase -i` squash.
      initial: details.map((d) => d.message).join("\n\n"),
      confirmLabel: "Combine",
      note: `${shortSha(oldest.sha)} … ${shortSha(newest.sha)} become one commit with the earliest commit's author. The resulting files are identical.`,
      warnings,
      run: async (msg) => {
        await store.view.squashCommits(oldest.sha, newest.sha, msg);
        dialog = null;
      },
    };
  }

  const MAX_LABELS = 2;
  let opts = $derived(store.historyOptions);
  let ROW_H = $derived(opts.compact ? 20 : 24);

  // Columns: bullet, message, then whichever optional columns are enabled.
  let cols = $derived(
    [
      "22px",
      "minmax(120px, 1fr)",
      opts.author === "off"
        ? null
        : opts.author === "initials"
          ? "34px"
          : opts.author === "first"
            ? "minmax(4ch, 9ch)"
            : "minmax(5ch, 11ch)",
      opts.date === "off" ? null : opts.date === "absolute" ? "112px" : "58px",
      opts.sha ? "70px" : null,
    ]
      .filter(Boolean)
      .join(" "),
  );
  let extraCols = $derived((opts.author === "off" ? 0 : 1) + (opts.date === "off" ? 0 : 1) + (opts.sha ? 1 : 0));

  function authorText(c: Commit) {
    if (opts.hideOwnAuthor && store.view.userEmail && c.email.toLowerCase() === store.view.userEmail.toLowerCase())
      return "";
    return formatAuthor(c.author, opts.author);
  }

  // --- hover tooltip ---------------------------------------------------------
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
  let viewport = $state<HTMLDivElement | null>(null);
  // The list can go away under the pointer (review mode collapses it), and
  // then no mouseleave comes to close the tooltip.
  $effect(() => {
    if (!viewport) hoverEnd();
  });
  let scrollTop = $state(0);
  let height = $state(400);

  let rows = $derived(store.view.rows);
  let range = $derived(visibleRange(scrollTop, height, ROW_H, rows.length, 10));
  let first = $derived(range.first);
  let visible = $derived(rows.slice(range.first, range.last));
  // The list keeps the focus and its cursor row is its active descendant, so a screen reader reads the row the
  // arrow keys move to. Rows are drawn only near the view, so it's set only while the cursor's is.
  const uid = $props.id();
  const rowId = (index: number) => `${uid}-row-${index}`;
  let cursorIndex = $derived(store.view.cursor ? rows.findIndex((r) => r.id === store.view.cursor) : -1);
  let activeRow = $derived(cursorIndex >= range.first && cursorIndex < range.last ? rowId(cursorIndex) : undefined);
  let selected = $derived(new Set(store.view.selection));
  let wt = $derived(store.view.currentWorktree);
  let info = $derived(store.view.branchInfo);

  // This tab's view (each tab gets its own CommitList).
  const view = store.view;

  // Reset scroll when switching worktree (not when the list is first shown:
  // keepScroll puts back where this tab was).
  let shownWorktree = store.view.selectedWorktree;
  $effect(() => {
    const wt = store.view.selectedWorktree;
    if (wt === shownWorktree) return;
    shownWorktree = wt;
    if (viewport) viewport.scrollTop = 0;
  });

  // A commit selected from another app (View.revealCommit): scroll to it, once the rows are drawn.
  let revealSeen = view.revealTick;
  $effect(() => {
    const tick = store.view.revealTick;
    if (tick === revealSeen) return;
    revealSeen = tick;
    requestAnimationFrame(scrollIntoView);
  });

  function onScroll() {
    hoverEnd();
    scrollTop = viewport!.scrollTop;
    if (scrollTop + height > rows.length * ROW_H - ROW_H * 100) store.view.loadMore();
  }

  // Select on mousedown (like native lists). This also catches Ctrl-click on
  // macOS, which never produces a `click` event because it opens a context menu.
  function pointerSelect(e: MouseEvent, id: string) {
    if (e.button !== 0) return;
    e.preventDefault();
    viewport?.focus({ preventScroll: true });
    store.view.clickRow(id, e);
  }

  function keydown(e: KeyboardEvent) {
    const page = Math.max(1, Math.floor(height / ROW_H) - 1);
    // End goes to the last commit loaded, which loads the next page: pressing it again goes further.
    const step = { ArrowDown: 1, ArrowUp: -1, PageDown: page, PageUp: -page, Home: -Infinity, End: Infinity }[e.key];
    if (step === undefined) return;
    e.preventDefault();
    store.view.moveSelection(step, e.shiftKey);
    scrollIntoView();
  }

  function scrollIntoView() {
    const i = rows.findIndex((r) => r.id === store.view.cursor);
    if (!viewport) return;
    if (i < 0) {
      viewport.scrollTop = 0;
      return;
    }
    scrollRowIntoView(viewport, i, ROW_H);
  }

  // --- search ----------------------------------------------------------------
  // The box updates at once; the search runs once typing pauses.
  let filter = $state(store.view.historyFilter);
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  function search(now = false) {
    clearTimeout(searchTimer);
    const run = async () => {
      const clearing = !filter.trim() && store.view.filteringHistory;
      await store.view.setHistoryFilter(filter);
      // Back to the full list: show where the selection sits in it.
      if (clearing) requestAnimationFrame(scrollIntoView);
    };
    if (now || !filter.trim()) run();
    else searchTimer = setTimeout(run, 250);
  }
  $effect(() => {
    filter;
    untrack(() => search());
  });
  let matchCount = $derived(store.view.filteringHistory ? rows.filter((r) => r.kind === "commit").length : 0);
  let matchNote = $derived(
    !store.view.filteringHistory
      ? null
      : store.view.loadingLog && !matchCount
        ? "Searching…"
        : `${matchCount.toLocaleString()}${store.view.hasMore ? "+" : ""} commit${matchCount === 1 && !store.view.hasMore ? "" : "s"}`,
  );

  function plural(n: number, word: string) {
    return `${n} ${word}${n === 1 ? "" : "s"}`;
  }
</script>

<section class="history" class:collapsed={store.view.layout.historyCollapsed}>
  <!-- Pane header pattern (shared with Files and Diff): pane icon, bold title,
       dim extras … then the History/Files toggle followed by the pane's actions. -->
  <div class="toolbar" role="group" aria-label="Commits header" oncontextmenu={headMenu}>
    <span class="lead" title="Commit history"><Icon name="timeline" /></span>
    <!-- Ahead/behind lives in the tooltip to keep the header uncluttered. -->
    <span
      class="title"
      title={store.view.hasBase && info
        ? `${store.view.viewName}\n${info.ahead} commit${info.ahead === 1 ? "" : "s"} ahead of ${store.view.baseName}, ${info.behind} behind`
        : (store.view.viewName ?? "")}
    >
      {store.view.viewName ?? "Commits"}
    </span>
    {#if store.view.viewRef}<span class="explore" title="Viewing this branch without a worktree — read-only">
        no worktree
      </span>{/if}
    {#if store.view.layout.historyCollapsed && store.view.comparison}
      <span class="collapsed-sel" title={store.view.comparison.label}>· {store.view.comparison.label}</span>
    {/if}
    <span class="spacer"></span>
    <PullButton />
    <PushButton bind:this={pushButton} />
    <button
      class="collapse"
      title={`${store.view.layout.historyCollapsed ? "Show the commit list" : "Collapse the commit list to its header, giving the files and diff more room"}\n${reviewTip}`}
      onclick={() => store.view.toggleHistoryCollapsed()}
    >
      <Icon name={store.view.layout.historyCollapsed ? "down" : "up"} />
    </button>
  </div>

  {#if !store.view.layout.historyCollapsed}
    <!-- Search, then the view controls (same place as in Files). -->
    <FilterBar
      bind:value={filter}
      placeholder="Search commits"
      note={matchNote}
      onkeydown={(e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          search(true);
          viewport?.focus();
        } else if (e.key === "ArrowDown") {
          e.preventDefault();
          viewport?.focus();
          const first = rows.find((r) => r.kind === "commit" || r.kind === "worktree");
          if (first) {
            store.view.selectRow(first.id);
            scrollIntoView();
          }
        }
      }}
    >
      <HistoryOptionsMenu />
      <ModeToggle />
    </FilterBar>
  {/if}

  {#if store.view.rebase || store.view.merge}<OperationBanner />{/if}

  {#if store.view.gone}
    <!-- Shown even when collapsed (review mode), since nothing else says why the panes are empty. -->
    <GoneNotice />
  {:else if store.view.layout.historyCollapsed}
    <!-- Collapsed: only the toolbar shows. -->
  {:else}
    {#if store.view.hasBase}
      {@const sel = selected.has(SINCE)}
      <div
        class="since"
        style="height:{ROW_H + 6}px"
        class:sel
        role="button"
        tabindex="-1"
        onmousedown={(e) => pointerSelect(e, SINCE)}
        oncontextmenu={(e) => e.preventDefault()}
      >
        <!-- An asterisk in the bullet column: "all of the commits below". -->
        <!-- Same 9px footprint as the commit dots. -->
        <svg class="bullet since-icon" width="22" height="24" aria-hidden="true">
          <g stroke="var(--accent)" stroke-width="1.6" stroke-linecap="round">
            <line x1="11" y1="7.5" x2="11" y2="16.5" />
            <line x1="7.1" y1="9.75" x2="14.9" y2="14.25" />
            <line x1="7.1" y1="14.25" x2="14.9" y2="9.75" />
          </g>
        </svg>
        <span class="since-label">All changes since <b>{store.view.baseName}</b></span>
        <span class="since-meta">
          <span
            class="pill commits"
            title="{plural(info?.ahead ?? 0, 'commit')} on this branch since it forked from {store.view.baseName}"
          >
            {info?.ahead ?? 0}
          </span>
          {#if store.view.dirtyCount}
            <span
              class="pill uncommitted"
              title="{plural(store.view.dirtyCount, 'file')} with uncommitted changes (included in this view)"
            >
              {store.view.dirtyCount}
            </span>
          {/if}
        </span>
      </div>
    {/if}

    {#if opts.headers}
      <div class="header" style="grid-template-columns:{cols}">
        <span></span><span>Message</span>
        {#if opts.author !== "off"}<span>Author</span>{/if}
        {#if opts.date !== "off"}<span>Date</span>{/if}
        {#if opts.sha}<span>SHA</span>{/if}
      </div>
    {/if}

    <div
      class="viewport"
      bind:this={viewport}
      bind:clientHeight={height}
      onscroll={onScroll}
      use:keepScroll={{ saved: view.scroll, name: "history", key: view.viewKey, rows: rows.length }}
      onkeydown={keydown}
      onmousemove={hoverMove}
      onmouseleave={hoverEnd}
      tabindex="0"
      role="listbox"
      aria-label="Commits"
      aria-multiselectable="true"
      aria-activedescendant={activeRow}
    >
      {#if store.view.logError}
        <div class="error">{store.view.logError}</div>
      {:else if !wt}
        <div class="empty">Select a worktree on the left to see its history.</div>
      {:else if !rows.length && !store.view.loadingLog}
        <div class="empty">
          {store.view.filteringHistory ? `No commits match “${store.view.historyFilter.trim()}”.` : "No commits yet."}
        </div>
      {/if}

      <div class="spacer-box" style="height:{rows.length * ROW_H}px">
        {#each visible as row, i (row.id)}
          {@const top = (first + i) * ROW_H}
          {#if row.kind === "divider"}
            <div
              class="divider"
              style="top:{top}px; height:{ROW_H}px"
              id={rowId(first + i)}
              role="option"
              aria-selected="false"
              aria-label="{store.view.baseExpanded ? 'Hide' : 'Show'} earlier commits on {store.view.baseName}"
              tabindex="-1"
              class:searching={store.view.filteringHistory}
              onmousedown={(e) => {
                if (e.button === 0) {
                  e.preventDefault();
                  store.view.toggleBaseExpanded();
                }
              }}
            >
              {#if !store.view.filteringHistory}
                <span class="chev" class:open={store.view.baseExpanded}><Icon name="chevron" size={12} /></span>
              {/if}
              <span>Earlier commits on <b>{store.view.baseName}</b></span>
              {#if info?.mergeBase}
                <span class="fork">forked at {shortSha(info.mergeBase)}</span>
              {/if}
              {#if (store.view.baseExpanded || store.view.filteringHistory) && store.view.baseHistory?.loading}
                <span class="fork">loading…</span>
              {/if}
            </div>
          {:else if row.kind === "empty-branch"}
            <div
              class="row note"
              style="top:{top}px; height:{ROW_H}px; grid-template-columns:{cols}"
              id={rowId(first + i)}
              role="option"
              aria-selected="false"
              aria-disabled="true"
            >
              <span></span><span>
                {store.view.filteringHistory ? "No matches on this branch" : "No commits on this branch yet"}
              </span>
            </div>
          {:else}
            {@const idx = first + i}
            {@const prev = rows[idx - 1]}
            {@const next = rows[idx + 1]}
            <div
              class="row"
              class:sel={selected.has(row.id)}
              class:cursor={store.view.cursor === row.id}
              class:base={row.kind === "commit" && row.section === "base"}
              style="top:{top}px; height:{ROW_H}px; grid-template-columns:{cols}"
              id={rowId(idx)}
              role="option"
              aria-selected={selected.has(row.id)}
              tabindex="-1"
              onmousedown={(e) => {
                hoverEnd();
                pointerSelect(e, row.id);
              }}
              onmouseenter={() => (row.kind === "commit" && !menu ? hoverStart(row.commit) : hoverEnd())}
              oncontextmenu={(e) => (row.kind === "commit" ? openMenu(e, row.commit) : e.preventDefault())}
            >
              <!-- A timeline bullet: line joins neighbouring rows of the same section. -->
              <svg class="bullet" width="22" height={ROW_H} aria-hidden="true">
                {#if row.kind === "commit"}
                  {@const color = row.section === "base" ? "var(--fg-faint)" : "var(--accent)"}
                  {#if prev && (prev.kind === "worktree" || (prev.kind === "commit" && prev.section === row.section))}
                    <line x1="11" y1="0" x2="11" y2={ROW_H / 2} stroke={color} />
                  {/if}
                  {#if (next?.kind === "commit" && next.section === row.section) || (!next && store.view.hasMore)}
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
                {@const refs = displayRefs(row.commit.refs, opts, store.view.labelContext)}
                {@const shown = refs.slice(0, MAX_LABELS)}
                {@const hidden = refs.slice(MAX_LABELS)}
                <span class="subject" class:after={opts.labelsAfter}>
                  <span class="text">{row.commit.subject}</span>
                  {#if refs.length}
                    <span class="refs">
                      {#each shown as ref}
                        <span
                          class="ref {ref.kind}"
                          class:current={ref.current}
                          class:upstream={ref.upstream}
                          title={refTitle(ref)}
                        >
                          {#if ref.kind === "remote"}<Codicon name="cloud" size={12} />{/if}
                          {#if ref.kind === "tag"}<Codicon name="tag" size={12} />{/if}
                          {#if ref.text}<span class="name">{ref.text}</span>{/if}
                          {#if ref.alsoOn.length}<span class="synced">⇅</span>{/if}
                          {#if ref.others.length}<span class="others">+{ref.others.length}</span>{/if}
                        </span>
                      {/each}
                      {#if hidden.length}
                        <span class="ref more" title={hidden.map(refTitle).join("\n")}>
                          +{hidden.reduce((n, r) => n + 1 + r.others.length, 0)}
                        </span>
                      {/if}
                    </span>
                  {/if}
                </span>
                {#if opts.author !== "off"}
                  <span class="author">{authorText(row.commit)}</span>
                {/if}
                {#if opts.date !== "off"}
                  <span class="date">{formatDate(row.commit.time, opts.date)}</span>
                {/if}
                {#if opts.sha}<span class="sha">{shortSha(row.commit.sha)}</span>{/if}
              {:else}
                <span class="subject wt-subject">
                  Uncommitted changes
                  <!-- The count already shows on the "since" row above; keep it
                     only where that row doesn't exist (e.g. on main itself). -->
                  {#if !store.view.hasBase}<span class="count">{row.count}</span>{/if}
                </span>
                {#each { length: extraCols } as _}<span></span>{/each}
              {/if}
            </div>
          {/if}
        {/each}
      </div>
      {#if store.view.loadingLog && !rows.length}
        <div class="empty">Loading…</div>
      {/if}
    </div>
  {/if}
</section>

{#if dialog}
  <MessageDialog
    title={dialog.title}
    initial={dialog.initial}
    confirmLabel={dialog.confirmLabel}
    note={dialog.note}
    warnings={dialog.warnings}
    onconfirm={dialog.run}
    oncancel={() => (dialog = null)}
  />
{/if}

{#if tagTarget}
  <TagDialog commit={tagTarget} onclose={() => (tagTarget = null)} />
{/if}
{#if resetTarget}
  <ResetDialog commit={resetTarget} onclose={() => (resetTarget = null)} />
{/if}
{#if newWorktree}
  <NewWorktreeDialog repo={newWorktree.repo} branch={newWorktree.branch} onclose={() => (newWorktree = null)} />
{/if}

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<svelte:window onblur={hoverEnd} onkeydown={hoverEnd} />

{#if tip && viewport && store.view.selectedWorktree && !menu}
  <CommitTooltip commit={tip.commit} worktree={store.view.selectedWorktree} x={tip.x} y={tip.y} />
{/if}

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
  .history.collapsed {
    height: auto;
  }
  .lead {
    display: inline-flex;
    flex: none;
  }
  .collapse {
    padding: 2px 4px;
  }
  .collapsed-sel {
    color: var(--fg-dim);
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .explore {
    flex: none;
    font-size: 10.5px;
    padding: 1px 6px;
    border-radius: 8px;
    color: var(--fg-dim);
    border: 1px solid var(--border);
    white-space: nowrap;
  }
  .meta {
    font-size: 12px;
    white-space: nowrap;
    display: flex;
    gap: 5px;
    font-family: var(--mono);
    min-width: 0;
    overflow: hidden;
  }

  .since {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px 0 0;
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--accent) 6%, var(--bg));
  }
  .since:hover {
    background: color-mix(in srgb, var(--accent) 11%, var(--bg));
  }
  .since.sel {
    background: var(--bg-sel);
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .since-icon {
    flex: none;
  }
  .since-label {
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .since-meta {
    display: flex;
    gap: 4px;
    flex: none;
  }
  .pill {
    min-width: 20px;
    padding: 0 6px;
    border-radius: 9px;
    font-size: 11px;
    font-weight: 600;
    line-height: 17px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .pill.commits {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .pill.uncommitted {
    color: var(--mod);
    background: color-mix(in srgb, var(--mod) 20%, transparent);
  }

  .header,
  .row {
    display: grid;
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
  .header span {
    padding: 0 8px;
    overflow: hidden;
    white-space: nowrap;
  }

  .viewport {
    flex: 1;
    overflow: auto;
    position: relative;
    outline: none;
    min-height: 0;
  }
  .spacer-box {
    position: relative;
    min-width: 100%;
  }
  .row,
  .divider {
    position: absolute;
    left: 0;
    right: 0;
    white-space: nowrap;
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .row.sel {
    background: var(--bg-sel-inactive);
  }
  .viewport:focus-within .row.sel {
    background: var(--bg-sel);
  }
  .viewport:focus-within .row.cursor {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .bullet {
    display: block;
    margin-left: 4px;
  }
  .bullet line {
    stroke-width: 1.5;
  }
  .row > span {
    padding: 0 6px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row.base .subject .text,
  .row.base .author {
    color: var(--fg-dim);
  }
  .row.note {
    color: var(--fg-dim);
    font-style: italic;
  }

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
  .divider.searching {
    cursor: default;
  }
  .divider:not(.searching):hover {
    color: var(--fg);
    background: var(--bg-hover);
  }
  .chev {
    display: inline-flex;
    transition: transform 0.12s;
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .fork {
    color: var(--fg-faint);
    font-family: var(--mono);
    font-size: 11px;
  }

  .subject {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .subject .text {
    overflow: hidden;
    text-overflow: ellipsis;
    flex: 0 1 auto;
    min-width: 0;
  }
  .subject:not(.after) .refs {
    order: -1;
  }
  /* Labels keep their room up to 40% (50% before the message), and the message, which always keeps the
     rest, is shortened first. Shrinking them along with it lost them entirely to a long message. */
  .refs {
    display: flex;
    gap: 3px;
    flex: none;
    min-width: 0;
    max-width: 40%;
    overflow: hidden;
  }
  .subject:not(.after) .refs {
    max-width: 50%;
  }
  .synced {
    opacity: 0.7;
    font-size: 10px;
  }
  /* "+2": more like it on the commit, named in the tooltip. */
  .others {
    flex: none;
    opacity: 0.75;
    font-size: 10px;
  }
  .refs .ref {
    flex: 0 1 auto;
    min-width: 0;
  }
  .ref.more {
    background: var(--bg-hover);
    color: var(--fg-dim);
  }
  .wt-subject {
    color: var(--mod);
    font-weight: 500;
  }
  .count {
    font-size: 11px;
    padding: 0 5px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--mod) 18%, transparent);
  }
  .author {
    color: var(--fg-dim);
  }
  .date {
    color: var(--fg-dim);
    font-size: 12px;
    text-align: right;
  }
  .author {
    font-size: 12.5px;
  }
  .sha {
    font-family: var(--mono);
    font-size: 11.5px;
    color: var(--fg-faint);
  }

  .ref {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: 11px;
    line-height: 16px;
    padding: 0 5px;
    border-radius: 4px;
    font-weight: 500;
    max-width: 220px;
    overflow: hidden;
  }
  .ref .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Just the cloud: a square chip. */
  .ref.upstream {
    padding: 0 3px;
  }
  .ref.branch {
    background: var(--badge-branch);
    color: var(--badge-branch-fg);
  }
  .ref.remote {
    background: var(--badge-remote);
    color: var(--badge-remote-fg);
  }
  .ref.tag {
    background: var(--badge-tag);
    color: var(--badge-tag-fg);
  }
  .ref.head {
    background: var(--badge-head);
    color: var(--badge-head-fg);
  }
  .ref.current {
    background: var(--badge-head);
    color: var(--badge-head-fg);
    font-weight: 700;
  }
</style>
