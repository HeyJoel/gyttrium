<script lang="ts">
  import { onMount } from "svelte";
  import type { ReviewSession } from "#lib/review.svelte.ts";
  import { isSubmitKey } from "#lib/dialogKeys.ts";
  import { mod } from "#lib/shortcuts.ts";
  import ReviewCommentView from "./ReviewCommentView.svelte";
  import Codicon from "../Codicon.svelte";

  // A new comment of yours, under its lines in the diff (or at the top, on a
  // whole file). While it's being written it's a box: the first one starts a
  // review (or is posted on its own), later ones are added to it. Once added
  // it shows as a pending comment, to edit or remove, until the review is
  // finished (FinishReviewDialog). It's kept as you type, between runs too.
  let { session, draftId }: { session: ReviewSession; draftId: string } = $props();

  let d = $derived(session.drafts.find((x) => x.id === draftId) ?? null);
  /** A review is in progress: this comment is added to it, rather than starting one or being posted alone. */
  let started = $derived(session.pending.some((x) => x.id !== draftId));
  // svelte-ignore state_referenced_locally
  let editing = $state(!d?.inReview);
  let folded = $state(false);
  let field = $state<HTMLTextAreaElement | null>(null);
  let busy = $derived(session.submitting !== null);
  let empty = $derived(!d?.body.trim());

  onMount(() => {
    if (editing) requestAnimationFrame(() => field?.focus({ preventScroll: true }));
  });

  let where = $derived(
    !d
      ? ""
      : d.fileLevel
        ? "on this file"
        : `on ${d.startLine !== null && d.startLine !== d.line ? `lines ${d.startLine}–${d.line}` : `line ${d.line}`}${d.side === "old" ? " (removed)" : ""}`,
  );

  /** The main action: start the review, or add to it; for a pending comment being edited, finish editing. */
  function add() {
    if (!d || empty) return;
    session.addToReview(d.id);
    editing = false;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      e.preventDefault();
      if (d && empty && !d.inReview) session.removeDraft(d.id);
      else field?.blur();
    } else if (isSubmitKey(e)) {
      e.preventDefault();
      add();
    }
  }

  function edit() {
    editing = true;
    folded = false;
    requestAnimationFrame(() => field?.focus());
  }
</script>

{#if d}
  <div class="draft" class:pending={d.inReview && !editing}>
    <div class="head bar-palette">
      {#if d.inReview && !editing}
        <button class="fold" aria-expanded={!folded} onclick={() => (folded = !folded)}>
          <span class="chevron" class:open={!folded}><Codicon name="chevronRight" size={12} /></span>
          <span class="tag">Pending</span>
          <span class="dim">Your comment {where}</span>
          {#if folded}<span class="gist">{d.body.trim().split("\n")[0]}</span>{/if}
        </button>
        <button class="small" onclick={edit} disabled={busy}>Edit</button>
        <button class="small" onclick={() => session.removeDraft(draftId)} disabled={busy}>Remove</button>
      {:else}
        <span class="label">{d.inReview ? "Edit comment" : "New comment"}</span>
        <span class="dim">{where}</span>
      {/if}
    </div>
    {#if d.inReview && !editing}
      {#if !folded}
        <ReviewCommentView
          comment={{ author: session.conv?.viewer ?? "You", body: d.body, created: "", url: "" }}
          repo={session.repo}
          site={session.images}
          mine
        />
      {/if}
    {:else}
      <textarea
        bind:this={field}
        class="text-field"
        placeholder={d.fileLevel ? "Write a comment on this file… (Markdown)" : "Write a comment… (Markdown)"}
        aria-label={d.fileLevel ? "Comment on this file" : "Comment"}
        autocapitalize="off"
        autocorrect="off"
        spellcheck="true"
        value={d.body}
        oninput={(e) => session.setDraftBody(draftId, e.currentTarget.value)}
        {onkeydown}
        disabled={busy}></textarea>
      <div class="actions">
        {#if d.inReview}
          <button onclick={() => session.removeDraft(draftId)} disabled={busy}>Remove</button>
          <span class="spacer"></span>
          <button class="primary" onclick={add} disabled={busy || empty} title="Keep the changes ({mod}Enter)">
            Done
          </button>
        {:else}
          <button onclick={() => session.removeDraft(draftId)} disabled={busy}>Cancel</button>
          <span class="spacer"></span>
          {#if !started}
            <button
              onclick={() => session.submit(draftId)}
              disabled={busy || empty}
              title="Post this comment now, on its own, rather than as part of a review"
            >
              {session.submitting === draftId ? "Posting…" : "Post now"}
            </button>
          {/if}
          <button
            class="primary"
            onclick={add}
            disabled={busy || empty}
            title={started
              ? `Add it to your review, to post with the rest when you finish (${mod}Enter)`
              : `Start a review: add more comments, then post them together with Finish review (${mod}Enter)`}
          >
            {started ? "Add" : "Start a review"}
          </button>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .draft {
    border: 1px solid var(--accent);
    border-radius: 8px;
    background: var(--bg-pane);
    box-shadow: var(--shadow-pop);
    overflow: hidden;
    font-family: var(--sans);
    font-size: 13px;
    line-height: normal;
    white-space: normal;
    color: var(--fg);
    letter-spacing: normal;
  }
  .draft.pending {
    border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 30px;
    padding: 0 8px 0 0;
    background: var(--bg-bar);
    border-bottom: 1px solid var(--border);
    font-size: 12px;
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
    border: none;
    font-size: 12px;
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
  /* The header has no padding of its own (the fold button carries it), so the label starts where the button's
     content does. */
  .label {
    padding-left: 12px;
    font-weight: 600;
  }
  .dim {
    flex: none;
    color: var(--fg-dim);
  }
  .tag {
    flex: none;
    font-size: 10.5px;
    padding: 0 6px;
    border-radius: 8px;
    border: 1px solid color-mix(in srgb, var(--accent) 60%, transparent);
    color: var(--accent);
  }
  .small {
    flex: none;
    height: 22px;
    padding: 0 9px;
    font-size: 11.5px;
    border-color: var(--border-control);
  }
  textarea {
    display: block;
    width: calc(100% - 24px);
    margin: 10px 12px 0;
    /* About six lines (a text-field's line is 1.5 × 12.5px), plus its padding. */
    height: calc(6 * 1.5em + 14px);
    min-height: calc(2 * 1.5em + 14px);
    box-sizing: border-box;
    resize: vertical;
    font-family: var(--sans);
    font-size: 12.5px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px 10px;
  }
  .spacer {
    flex: 1;
  }
  .actions button {
    height: 26px;
    padding: 0 12px;
    border-color: var(--border-control);
  }
  .actions button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: white;
  }
</style>
