<script lang="ts">
  import { untrack } from "svelte";
  import { api } from "#lib/api.ts";
  import { compactDate, fullDate } from "#lib/historyFormat.ts";
  import type { Commit, CommitDetails } from "#lib/types.ts";

  let { commit, worktree, x, y }: { commit: Commit; worktree: string; x: number; y: number } = $props();

  // Full messages are fetched on demand and cached across hovers.
  const cache = ((globalThis as any).__gwDetailsCache ??= new Map<string, CommitDetails>());
  // Raw state: cached objects are reused as-is, never re-wrapped in proxies
  // (re-wrapping made every assignment look like a change and looped).
  let details = $state.raw<CommitDetails | null>(null);

  $effect(() => {
    const sha = commit.sha;
    const cached = cache.get(sha);
    details = cached ?? null;
    if (!cached) {
      api
        .getCommitDetails(worktree, sha)
        .then((d) => {
          cache.set(sha, d);
          if (untrack(() => commit.sha) === sha) details = d;
        })
        .catch(() => {});
    }
  });

  let body = $derived.by(() => {
    // Messages written on Windows may end lines with \r\n (or an old Mac's bare \r);
    // CSS renders a carriage return as a space, so normalise to \n.
    const msg = (details?.message ?? "").replace(/\r\n?/g, "\n");
    const lines = msg.split("\n").slice(1).join("\n").trim().split("\n");
    const clipped = lines.slice(0, 14).join("\n");
    return lines.length > 14 ? clipped + "\n…" : clipped;
  });

  let el: HTMLDivElement;
  let pos = $state({ left: 0, top: 0 });
  $effect(() => {
    // Keep the tooltip on screen: flip above / shift left as needed.
    x;
    y;
    details;
    if (!el) return;
    const r = el.getBoundingClientRect();
    let left = x + 14;
    let top = y + 18;
    if (left + r.width > window.innerWidth - 8) left = Math.max(8, window.innerWidth - r.width - 8);
    if (top + r.height > window.innerHeight - 8) top = Math.max(8, y - r.height - 10);
    pos = { left, top };
  });
</script>

<div class="tip" bind:this={el} style="left:{pos.left}px; top:{pos.top}px" role="tooltip">
  <div class="subject">{commit.subject}</div>
  {#if body}<pre class="body">{body}</pre>{/if}
  {#if commit.refs.length}
    <div class="refs">
      {#each commit.refs as r}<span class="ref {r.kind}" class:current={r.current}>{r.name}</span>{/each}
    </div>
  {/if}
  <div class="grid">
    <span>Author</span><span>{commit.author} &lt;{commit.email}&gt;</span>
    <span>Date</span><span>{fullDate(commit.time)} ({compactDate(commit.time)} ago)</span>
    {#if details && details.committer !== details.author}
      <span>Committer</span><span>{details.committer} · {fullDate(details.commitTime)}</span>
    {/if}
    <span>SHA</span><span class="mono">{commit.sha}</span>
    {#if commit.parents.length > 1}
      <span>Merge</span><span class="mono">{commit.parents.map((p) => p.slice(0, 8)).join(" + ")}</span>
    {/if}
  </div>
</div>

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
  .subject {
    font-weight: 600;
    line-height: 1.35;
  }
  .body {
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
