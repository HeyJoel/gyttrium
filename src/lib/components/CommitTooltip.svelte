<script lang="ts">
  import { untrack } from "svelte";
  import { commitDetails, loadedCommitDetails } from "#lib/api.ts";
  import { fullDate, relativeDate } from "#lib/historyFormat.ts";
  import type { Commit, CommitDetails } from "#lib/types.ts";

  let {
    commit,
    worktree,
    x,
    y,
    kicker,
    note,
    byline = false,
  }: {
    /** Null for a card with only a `note`. */
    commit: Commit | null;
    worktree: string;
    x: number;
    y: number;
    /** A dim line above, saying what the commit is to what's hovered ("Line 12 last changed in"). */
    kicker?: string;
    /** In place of a commit: a line saying why there's none, or that it's on its way. */
    note?: string;
    /** Who and when first, large, then a shorter message: for a line's blame, where they matter most. */
    byline?: boolean;
  } = $props();

  // Full messages are fetched on demand and cached across hovers.
  // Raw state: cached objects are reused as-is, never re-wrapped in proxies
  // (re-wrapping made every assignment look like a change and looped).
  let details = $state.raw<CommitDetails | null>(null);

  $effect(() => {
    const sha = commit?.sha;
    details = sha ? loadedCommitDetails(sha) : null;
    if (!sha || details) return;
    commitDetails(worktree, sha)
      .then((d) => {
        if (untrack(() => commit?.sha) === sha) details = d;
      })
      .catch(() => {});
  });

  /** How many rows of the message body show. Long lines wrap, so the rows are clamped too, not only the lines. */
  let bodyRows = $derived(byline ? 6 : 14);
  let body = $derived.by(() => {
    const lines = (details?.message ?? "").split("\n").slice(1).join("\n").trim().split("\n");
    const clipped = lines.slice(0, bodyRows).join("\n");
    return lines.length > bodyRows ? clipped + "\n…" : clipped;
  });

  let el: HTMLDivElement;
  let pos = $state({ left: 0, top: 0 });
  $effect(() => {
    // Keep the tooltip on screen: flip above / shift left as needed.
    x;
    y;
    details;
    commit;
    note;
    if (!el) return;
    const r = el.getBoundingClientRect();
    let left = x + 14;
    let top = y + 18;
    if (left + r.width > window.innerWidth - 8) left = Math.max(8, window.innerWidth - r.width - 8);
    if (top + r.height > window.innerHeight - 8) top = Math.max(8, y - r.height - 10);
    pos = { left, top };
  });
</script>

<div class="tip" class:short={!commit} bind:this={el} style="left:{pos.left}px; top:{pos.top}px" role="tooltip">
  {#if kicker}<div class="kicker">{kicker}</div>{/if}
  {#if commit}
    {@render card(commit)}
  {:else if note}
    <div class="note">{note}</div>
  {/if}
</div>

{#snippet card(commit: Commit)}
  {#if byline}
    <div class="byline">
      <span class="who">{commit.author}</span>
      <span class="when">{relativeDate(commit.time)}</span>
    </div>
    <div class="stamp">{fullDate(commit.time)} · <span class="mono">{commit.sha.slice(0, 10)}</span></div>
  {/if}
  <div class="subject" class:spaced={byline}>{commit.subject}</div>
  {#if body}<pre class="body" style="-webkit-line-clamp: {bodyRows}; line-clamp: {bodyRows}">{body}</pre>{/if}
  {#if commit.refs.length}
    <div class="refs">
      {#each commit.refs as r}<span class="ref {r.kind}" class:current={r.current}>{r.name}</span>{/each}
    </div>
  {/if}
  {@const committer = details && details.committer !== details.author}
  {#if !byline || committer}
    <div class="grid">
      {#if !byline}
        <span>Author</span><span>{commit.author} &lt;{commit.email}&gt;</span>
        <span>Date</span><span>{fullDate(commit.time)} ({relativeDate(commit.time)})</span>
      {/if}
      {#if details && committer}
        <span>Committer</span><span>{details.committer} · {fullDate(details.commitTime)}</span>
      {/if}
      {#if !byline}
        <span>SHA</span><span class="mono">{commit.sha}</span>
      {/if}
      {#if commit.parents.length > 1}
        <span>Merge</span><span class="mono">{commit.parents.map((p) => p.slice(0, 8)).join(" + ")}</span>
      {/if}
    </div>
  {/if}
{/snippet}

<style>
  .tip {
    position: fixed;
    /* Above dialogs (the History dialog's list has commit tooltips too). */
    z-index: 1000;
    max-width: 520px;
    min-width: 260px;
    padding: 9px 11px;
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 8px;
    box-shadow: var(--shadow-pop);
    pointer-events: none;
    font-size: 12.5px;
  }
  .tip.short {
    min-width: 0;
  }
  .kicker {
    margin-bottom: 4px;
    font-size: 11.5px;
    color: var(--fg-faint);
  }
  .note {
    color: var(--fg-dim);
  }
  .byline {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 13px;
  }
  .who {
    font-weight: 600;
  }
  .stamp {
    margin-top: 2px;
    font-size: 11.5px;
    color: var(--fg-faint);
  }
  .subject {
    font-weight: 600;
    line-height: 1.35;
    /* A long subject (some are a whole paragraph) stops after three rows. */
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
  }
  .subject.spaced {
    margin-top: 10px;
  }
  .body {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    overflow: hidden;
    margin: 6px 0 0;
    font-family: var(--sans);
    font-size: 12px;
    white-space: pre-wrap;
    color: var(--fg-dim);
  }
  .refs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 7px;
  }
  .grid {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px 10px;
    margin-top: 8px;
    font-size: 11.5px;
  }
  .grid > span:nth-child(odd) {
    color: var(--fg-faint);
  }
  .mono {
    font-family: var(--mono);
    font-size: 11px;
  }
  .ref {
    font-size: 11px;
    line-height: 16px;
    padding: 0 5px;
    border-radius: 4px;
    font-weight: 500;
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
  .ref.head,
  .ref.current {
    background: var(--badge-head);
    color: var(--badge-head-fg);
  }
</style>
