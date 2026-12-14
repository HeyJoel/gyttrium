<script lang="ts">
  import type { ReviewSession } from "#lib/review.svelte.ts";
  import type { ReviewThread } from "#lib/types.ts";
  import ReviewCommentView from "./ReviewCommentView.svelte";
  import ReviewBox from "./ReviewBox.svelte";
  import Codicon from "../Codicon.svelte";

  // A review thread: where it is, its comments, a reply box, and Resolve. In
  // the conversation it shows its file and the code it was written on; in a
  // diff (`inline`) it sits under its line, so it shows neither. A click on its
  // header folds it; resolved threads start folded.
  let { session, threadId, inline = false }: { session: ReviewSession; threadId: string; inline?: boolean } = $props();

  let t = $derived(session.conv?.threads.find((x) => x.id === threadId) ?? null);
  /** The reply box is open (it opens from the Reply button, and stays while there's a reply written). */
  let replying = $state(false);
  /** Folded or not by a click on the header; until then (and after resolving), folded when resolved. */
  let chosen = $state<boolean | null>(null);
  let folded = $derived(chosen ?? !!t?.resolved);
  /** The start of the first comment, to show in a folded header. */
  let gist = $derived(t?.comments[0] ? `${t.comments[0].author}: ${t.comments[0].body.trim().split("\n")[0]}` : "");
  let canWrite = $derived(!!session.conv?.canWrite);

  // A long thread shows its first comment and its last few, with the rest behind a button.
  const KEEP_LAST = 3;
  let showAll = $state(false);
  let hidden = $derived(!t || showAll || t.comments.length <= KEEP_LAST + 2 ? 0 : t.comments.length - KEEP_LAST - 1);

  function where(t: ReviewThread): string {
    if (t.fileLevel) return "file";
    const range = (a: number | null, b: number | null) =>
      b === null ? "" : a !== null && a !== b ? `lines ${a}–${b}` : `line ${b}`;
    const side = t.side === "old" ? " (removed)" : "";
    if (t.line !== null) return range(t.startLine, t.line) + side;
    const was = range(t.originalStartLine, t.originalLine);
    return was ? `was ${was}${side}` : "";
  }

  /** The end of the thread's diff hunk: the lines it's on, and a few before them. */
  function hunkLines(t: ReviewThread): { text: string; kind: "add" | "del" | "ctx" }[] {
    if (!t.diffHunk) return [];
    const lines = t.diffHunk.split("\n").filter((l) => !l.startsWith("@@"));
    const span = t.originalStartLine !== null && t.originalLine !== null ? t.originalLine - t.originalStartLine + 1 : 1;
    return lines.slice(-Math.max(4, span + 3)).map((l) => ({
      text: l.slice(1),
      kind: l.startsWith("+") ? "add" : l.startsWith("-") ? "del" : "ctx",
    }));
  }

  function toggle(resolved: boolean) {
    if (!t) return;
    chosen = null;
    session.setResolved(t, resolved);
  }
</script>

{#if t}
  <div class="thread" class:inline class:resolved={t.resolved}>
    <div class="head bar-palette">
      <button
        class="fold"
        title={folded ? "Show the thread" : "Fold the thread"}
        aria-expanded={!folded}
        onclick={() => (chosen = !folded)}
      >
        <span class="chevron" class:open={!folded}><Codicon name="chevronRight" size={12} /></span>
        {#if inline}
          {@const n = t.comments.length}
          <span
            class="count"
            title="{n} {n === 1 ? 'comment' : 'comments'}"
            aria-label="{n} {n === 1 ? 'comment' : 'comments'}"
          >
            <Codicon name={n === 1 ? "comment" : "commentDiscussion"} size={13} />{n}
          </span>
          {#if t.startLine !== null && t.line !== null && t.startLine !== t.line}
            <span class="dim nowrap">Lines {t.startLine}–{t.line}</span>
          {/if}
        {:else}
          <span class="path">{t.path}</span>
          <span class="dim">{where(t)}</span>
        {/if}
        {#if t.outdated}<span class="tag">Outdated</span>{/if}
        {#if t.resolved}<span class="tag ok">Resolved{t.resolvedBy ? ` by ${t.resolvedBy}` : ""}</span>{/if}
        {#if folded && !inline}
          <span class="dim">· {t.comments.length} {t.comments.length === 1 ? "comment" : "comments"}</span>
        {/if}
        {#if folded && gist}<span class="gist">{gist}</span>{/if}
      </button>
      {#if t.resolved ? t.canUnresolve : t.canResolve}
        <button class="small" disabled={!!session.sending[t.id]} onclick={() => toggle(!t!.resolved)}>
          {t.resolved ? "Unresolve" : "Resolve"}
        </button>
      {/if}
    </div>
    {#if !folded}
      <div class="body">
        {#if !inline}
          {@const hunk = hunkLines(t)}
          {#if hunk.length}
            <div class="hunk">
              {#each hunk as l, i (i)}<div class="hl {l.kind}">{l.text || " "}</div>{/each}
            </div>
          {/if}
        {/if}
        {#each t.comments as c, i (c.id)}
          {#if !hidden || i === 0 || i > hidden}
            <ReviewCommentView comment={c} repo={session.repo} mine={c.author === session.conv?.viewer} />
          {/if}
          {#if hidden && i === 0}
            <button class="more" onclick={() => (showAll = true)}>
              Show {hidden} more {hidden === 1 ? "comment" : "comments"}
            </button>
          {/if}
        {/each}
        {#if t.canReply && canWrite}
          <div class="reply">
            {#if replying || session.draft(t.id)}
              <ReviewBox
                value={session.draft(t.id)}
                oninput={(text) => session.setDraft(t!.id, text)}
                onsend={() => session.reply(t!).then(() => (replying = !!session.draft(t!.id)))}
                oncancel={() => {
                  session.setDraft(t!.id, "");
                  replying = false;
                }}
                placeholder="Reply… (Markdown)"
                label="Reply"
                sending={!!session.sending[t.id]}
                autofocus
              />
            {:else}
              <button class="start-reply" onclick={() => (replying = true)}>Reply…</button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .thread {
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--bg-pane);
    overflow: hidden;
    /* Also inside Monaco, whose text styles would otherwise apply. */
    font-family: var(--sans);
    font-size: 13px;
    line-height: normal;
    white-space: normal;
    color: var(--fg);
    letter-spacing: normal;
  }
  .thread.inline {
    box-shadow: var(--shadow-pop);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 8px 0 0;
    min-height: 30px;
    background: var(--bg-bar);
  }
  .body {
    border-top: 1px solid var(--border);
  }
  /* The whole header but its buttons takes the click, edges included. */
  .fold {
    flex: 1 1 auto;
    align-self: stretch;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: auto;
    padding: 4px 0 4px 12px;
    border-radius: 0;
    background: none;
    border: none;
    font-size: 12px;
    color: var(--fg);
    text-align: left;
  }
  .fold:hover {
    background: none;
  }
  .chevron {
    display: inline-flex;
    flex: none;
    color: var(--fg-dim);
    transition: transform 0.12s;
  }
  .chevron.open {
    transform: rotate(90deg);
  }
  .gist {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-dim);
  }
  .spacer {
    flex: 1;
  }
  .dim {
    color: var(--fg-dim);
  }
  .nowrap {
    flex: none;
    white-space: nowrap;
  }
  /* A thread in a diff: its comment count as an icon and a number, kept on one line. A pill, so it reads as one
     item apart from the chevron and the line range beside it. */
  .count {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 18px;
    padding: 0 7px 0 6px;
    border-radius: 9px;
    background: var(--bg-hover);
    color: var(--fg);
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .path {
    font-family: var(--mono);
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .tag {
    flex: none;
    font-size: 10.5px;
    padding: 0 6px;
    border-radius: 8px;
    border: 1px solid var(--border-control);
    color: var(--fg-dim);
  }
  .tag.ok {
    border-color: color-mix(in srgb, var(--add) 50%, transparent);
    color: var(--add);
  }
  .more {
    display: block;
    width: 100%;
    height: 28px;
    padding: 0 12px;
    border: none;
    border-radius: 0;
    border-top: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
    background: var(--bg);
    color: var(--accent);
    font-size: 12px;
    text-align: left;
  }
  .reply {
    padding: 0;
  }
  .start-reply {
    margin: 8px 12px 10px;
    height: 26px;
    padding: 0 12px;
    border-color: var(--border-control);
  }
  .more + :global(.comment) {
    border-top: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
  }
  .more:hover {
    background: var(--bg-hover);
  }
  /* A bordered button in the header, as a dialog's buttons are. */
  .small {
    flex: none;
    height: 22px;
    padding: 0 9px;
    font-size: 11.5px;
    border-color: var(--border-control);
  }
  .hunk {
    font-family: var(--mono);
    font-size: 11.5px;
    line-height: 1.5;
    padding: 4px 0;
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
    background: var(--bg);
  }
  .hl {
    padding: 0 12px;
    white-space: pre;
  }
  .hl.add {
    background: color-mix(in srgb, var(--add) 14%, transparent);
  }
  .hl.del {
    background: color-mix(in srgb, var(--del) 14%, transparent);
  }
  .thread :global(.comment + .comment),
  .reply {
    border-top: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
  }
</style>
