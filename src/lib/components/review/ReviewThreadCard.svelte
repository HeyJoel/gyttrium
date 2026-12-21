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
  /** The reply box is open (on the session, so it stays open in a card shown again, as on another file). */
  let replying = $derived(!!session.replying[threadId]);
  /** A reply written and then put away (Cancel or Esc): kept for the next Reply, until it's sent. */
  let kept = $derived(session.draft(threadId));
  /** Folded or not by a click on the header; until then (and after resolving), folded when resolved. */
  let chosen = $state<boolean | null>(null);
  let folded = $derived(chosen ?? !!t?.resolved);
  /** The start of the first comment, to show in a folded header. */
  let gist = $derived(t?.comments[0] ? `${t.comments[0].author}: ${t.comments[0].body.trim().split("\n")[0]}` : "");
  let canWrite = $derived(!!session.conv?.canWrite);

  // A long thread shows its first comment and its last few, with the rest behind a button.
  const KEEP_LAST = 3;
  let showAll = $state(false);
  /** How many comments in the middle can be folded away. */
  let middle = $derived(!t || t.comments.length <= KEEP_LAST + 2 ? 0 : t.comments.length - KEEP_LAST - 1);
  let hidden = $derived(showAll ? 0 : middle);

  /** "line 5", "lines 3–5" or "lines 3 (removed)–5": a range may start on one side and end on the other. */
  function range(t: ReviewThread, a: number | null, b: number | null): string {
    if (b === null) return "";
    const mark = (side: string) => (side === "old" ? " (removed)" : "");
    if (a === null || (a === b && t.startSide === t.side)) return `line ${b}${mark(t.side)}`;
    if (t.startSide === t.side) return `lines ${a}–${b}${mark(t.side)}`;
    return `lines ${a}${mark(t.startSide)}–${b}${mark(t.side)}`;
  }

  function where(t: ReviewThread): string {
    if (t.fileLevel) return "file";
    if (t.line !== null) return range(t, t.startLine, t.line);
    const was = range(t, t.originalStartLine, t.originalLine);
    return was ? `was ${was}` : "";
  }

  const SIGN = { add: "+", del: "−", ctx: "" };

  interface HunkLine {
    text: string;
    kind: "add" | "del" | "ctx";
    /** Its number: in the old version for a removed line, else in the new one. Null if the hunk has no header. */
    no: number | null;
    /** One of the lines the thread is on. */
    on: boolean;
  }

  /**
   * The end of the thread's diff hunk: the lines it's on, and a few before them, with their numbers, and blank
   * lines at either end left out. The hunk and the thread's original lines are both from when it was written.
   */
  function hunkLines(t: ReviewThread): HunkLine[] {
    if (!t.diffHunk) return [];
    const raw = t.diffHunk.split("\n");
    const header = raw[0]?.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/);
    let oldNo = header ? Number(header[1]) : null;
    let newNo = header ? Number(header[2]) : null;
    const last = t.originalLine;
    const first = t.originalStartLine ?? last;
    const crossSide = t.startSide !== t.side;
    const lines: HunkLine[] = [];
    // Each line's number on either side, null where it isn't on that side.
    const nos: { old: number | null; new: number | null }[] = [];
    for (const l of raw) {
      // "\ No newline at end of file" is a note about the line before it, not a line of its own.
      if (l.startsWith("@@") || l.startsWith("\\")) continue;
      const kind = l.startsWith("+") ? "add" : l.startsWith("-") ? "del" : "ctx";
      lines.push({ text: l.slice(1), kind, no: kind === "del" ? oldNo : newNo, on: false });
      nos.push({ old: kind === "add" ? null : oldNo, new: kind === "del" ? null : newNo });
      if (kind !== "add" && oldNo !== null) oldNo++;
      if (kind !== "del" && newNo !== null) newNo++;
    }
    // The thread runs from its first line (on `startSide`) to its last (on `side`). Within it, a range on one
    // side leaves out the other side's lines; one that crosses from removed lines to added ones takes them all.
    const end = last === null ? -1 : nos.findLastIndex((n) => n[t.side] === last);
    if (end >= 0) {
      let start = first === null ? -1 : nos.findIndex((n, i) => i <= end && n[t.startSide] === first);
      // A start before the hunk: the thread runs from its top.
      if (start < 0) start = first !== null && first !== last ? 0 : end;
      for (let i = start; i <= end; i++) if (crossSide || nos[i][t.side] !== null) lines[i].on = true;
    } else {
      // Without numbers to go by, the hunk ends at the thread's lines.
      const span = !crossSide && first !== null && last !== null ? Math.max(1, last - first + 1) : 1;
      for (const l of lines.slice(-span)) l.on = true;
    }
    // From a few lines before the thread's first, and at least four lines.
    const firstOn = lines.findIndex((l) => l.on);
    const shown = lines.slice(Math.max(0, Math.min(firstOn - 3, lines.length - 4)));
    const blank = (l: HunkLine) => !l.on && !l.text.trim();
    while (shown.length && blank(shown[0])) shown.shift();
    while (shown.length && blank(shown[shown.length - 1])) shown.pop();
    return shown;
  }

  function toggle(resolved: boolean) {
    if (!t) return;
    chosen = null;
    session.setResolved(t, resolved);
  }
</script>

{#snippet count()}
  {@const n = t?.comments.length ?? 0}
  {@const label = `${n} ${n === 1 ? "comment" : "comments"}`}
  <span class="count" role="img" title={label} aria-label={label}>
    <Codicon name={n === 1 ? "comment" : "commentDiscussion"} size={13} />{n}
  </span>
{/snippet}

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
          {@render count()}
          {#if t.startLine !== null && t.line !== null && (t.startLine !== t.line || t.startSide !== t.side)}
            {@const lines = range(t, t.startLine, t.line)}
            <span class="dim nowrap">{lines[0].toUpperCase() + lines.slice(1)}</span>
          {/if}
        {:else}
          <span class="path">{t.path}</span>
          {#if where(t)}<span class="dim nowrap">{where(t)}</span>{/if}
          {#if folded}{@render count()}{/if}
        {/if}
        {#if t.outdated}<span class="tag">Outdated</span>{/if}
        {#if t.resolved}<span class="tag ok">Resolved{t.resolvedBy ? ` by ${t.resolvedBy}` : ""}</span>{/if}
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
            {@const width = Math.max(2, ...hunk.map((l) => String(l.no ?? "").length))}
            <div class="hunk" style:--num-w="{width}ch">
              <div class="hunk-lines">
                {#each hunk as l, i (i)}
                  <div class="hl {l.kind}" class:on={l.on}>
                    <span class="no">{l.no ?? ""}</span><span class="sign">{SIGN[l.kind]}</span><span class="text">
                      {l.text || " "}
                    </span>
                  </div>
                {/each}
              </div>
            </div>
          {/if}
        {/if}
        {#each t.comments as c, i (c.id)}
          {#if !hidden || i === 0 || i > hidden}
            <ReviewCommentView comment={c} {session} mine={c.author === session.conv?.viewer} kind="thread_comment" />
          {/if}
          {#if middle && i === 0}
            <button class="more" aria-expanded={showAll} onclick={() => (showAll = !showAll)}>
              <Codicon name={showAll ? "fold" : "unfold"} size={14} />
              {showAll ? `Hide ${middle}` : `Show ${middle} more`}
              {middle === 1 ? "comment" : "comments"}
            </button>
          {/if}
        {/each}
        {#if t.canReply && canWrite}
          <div class="reply">
            {#if replying}
              <ReviewBox
                value={session.draft(t.id)}
                oninput={(text) => session.setDraft(t!.id, text)}
                onsend={() => session.reply(t!)}
                oncancel={() => delete session.replying[threadId]}
                placeholder="Reply… (Markdown)"
                label="Reply"
                sending={!!session.sending[t.id]}
                autofocus
              />
            {:else}
              <button
                class="start-reply"
                title={kept ? `Your reply so far: ${kept.trim().split("\n")[0]}` : undefined}
                onclick={() => (session.replying[threadId] = true)}
              >
                {kept.trim() ? "Continue reply…" : "Reply…"}
              </button>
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
  /* Takes only the room left over, so it's the gist that's cut short, never the path or the line. */
  .gist {
    flex: 1 1 0;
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
  /* A thread's comment count as an icon and a number, kept on one line. A pill, so it reads as one
     item apart from the text beside it. */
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
    flex: 0 1 auto;
    font-family: var(--mono);
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 4em;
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
    display: flex;
    align-items: center;
    gap: 6px;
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
  /* The code a thread was written on: numbers and −/+ in a gutter, and its own lines marked with a bar and a
     stronger tint, so they stand out from the context before them. */
  .hunk {
    font-family: var(--mono);
    font-size: 11px;
    line-height: 1.45;
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
    background: var(--bg);
  }
  .hunk-lines {
    width: max-content;
    min-width: 100%;
    padding: 3px 0;
  }
  .hl {
    display: flex;
    white-space: pre;
    box-shadow: inset 3px 0 0 transparent;
  }
  .hl .no {
    flex: none;
    width: var(--num-w);
    margin: 0 8px 0 12px;
    text-align: right;
    color: var(--fg-faint);
    user-select: none;
    -webkit-user-select: none;
  }
  .hl .sign {
    flex: none;
    width: 1ch;
    margin-right: 8px;
    color: var(--fg-faint);
    user-select: none;
    -webkit-user-select: none;
  }
  .hl .text {
    padding-right: 12px;
    color: var(--fg-dim);
  }
  .hl.add {
    background: color-mix(in srgb, var(--add) 6%, transparent);
  }
  .hl.del {
    background: color-mix(in srgb, var(--del) 6%, transparent);
  }
  .hl.add .sign {
    color: var(--add);
  }
  .hl.del .sign {
    color: var(--del);
  }
  .hl.on {
    box-shadow: inset 3px 0 0 var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .hl.on.add {
    background: color-mix(in srgb, var(--add) 16%, transparent);
  }
  .hl.on.del {
    background: color-mix(in srgb, var(--del) 16%, transparent);
  }
  .hl.on .text {
    color: var(--fg);
  }
  .hl.on .no {
    color: var(--fg-dim);
  }
  .thread :global(.comment + .comment),
  .reply {
    border-top: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
  }
</style>
