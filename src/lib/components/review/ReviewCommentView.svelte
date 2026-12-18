<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import { compactDate, fullDate } from "#lib/historyFormat.ts";
  import type { ReviewComment, ReviewEditable } from "#lib/types.ts";
  import type { ReviewSession } from "#lib/review.svelte.ts";
  import Codicon from "../Codicon.svelte";
  import MarkdownView from "../MarkdownView.svelte";
  import Reactions from "./Reactions.svelte";
  import ReviewBox from "./ReviewBox.svelte";

  // One comment on a pull request: who, when, its Markdown and its reactions, in `session`'s pull request
  // (its repo is where relative images are read from). One not posted yet has no `id`, so no reactions.
  // `extra` follows the date (a review's verdict). Given `kind` (what it is, to the site), one the signed-in
  // user may change has an Edit button, which swaps its text for a box to change it in.
  let {
    comment,
    session,
    mine = false,
    extra = "",
    kind,
    emptyText = "",
  }: {
    comment: Pick<ReviewComment, "author" | "body" | "created" | "url"> &
      Partial<Pick<ReviewComment, "id" | "reactions" | "canEdit">>;
    session: ReviewSession;
    mine?: boolean;
    extra?: string;
    kind?: ReviewEditable;
    /** Markdown shown when it has no text (a pull request without a description). */
    emptyText?: string;
  } = $props();
  let shown = $derived(comment.body.trim() ? comment.body : emptyText);

  let editable = $derived(!!(kind && comment.id && comment.canEdit));
  let editing = $derived(comment.id ? session.editing[comment.id] : undefined);

  const secs = (iso: string) => Date.parse(iso) / 1000;
</script>

<div class="comment" class:mine>
  <div class="byline">
    <span class="author">{comment.author}</span>
    {#if extra}<span class="dim">{extra}</span>{/if}
    {#if comment.created}
      <span class="dim" title={fullDate(secs(comment.created))}>{compactDate(secs(comment.created))}</span>
    {/if}
    <span class="spacer"></span>
    {#if editable && editing === undefined}
      <button class="open" title="Edit" onclick={() => session.startEdit(comment.id!, comment.body)}>
        <Codicon name="edit" size={13} />
      </button>
    {/if}
    {#if comment.url}
      <button class="open" title="Open on the site" onclick={() => store.openWeb(comment.url)}>
        <Codicon name="linkExternal" size={13} />
      </button>
    {/if}
  </div>
  {#if editing !== undefined && kind && comment.id}
    {@const id = comment.id}
    <div class="editing">
      <ReviewBox
        value={editing}
        oninput={(text) => (session.editing[id] = text)}
        onsend={() => session.saveEdit(kind, id)}
        oncancel={() => session.cancelEdit(id)}
        placeholder={kind === "pull_request" ? "Description… (Markdown)" : "Comment… (Markdown)"}
        label="Save"
        busyLabel="Saving…"
        always={kind === "pull_request"}
        sending={session.isSaving(id)}
        autofocus
      />
    </div>
  {:else if shown.trim()}
    <MarkdownView
      text={shown}
      path=""
      worktree={session.repo}
      compact
      holdRemote
      site={session.imagesFor(comment.id)}
    />
  {/if}
  {#if comment.id}
    <Reactions {session} subject={comment.id} reactions={comment.reactions ?? []} />
  {/if}
</div>

<style>
  .comment {
    padding: 8px 12px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .byline {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    min-height: 18px;
  }
  .author {
    font-weight: 600;
  }
  .dim {
    color: var(--fg-dim);
  }
  .spacer {
    flex: 1;
  }
  /* The box takes the comment's own padding. */
  .editing {
    margin: 0 -12px;
  }
  .editing :global(.box) {
    padding-top: 2px;
  }
  .open {
    display: grid;
    place-items: center;
    width: 20px;
    height: 18px;
    padding: 0;
    background: none;
    border: none;
    color: var(--fg-dim);
    opacity: 0;
  }
  .comment:hover .open,
  .open:focus-visible,
  .open:hover {
    opacity: 1;
  }
  /* Suggested changes: GitHub's ```suggestion block, labelled. */
  .comment :global(pre:has(> code.language-suggestion))::before {
    content: "Suggested change";
    display: block;
    font-family: var(--sans);
    font-size: 11px;
    color: var(--fg-dim);
    margin-bottom: 4px;
  }
</style>
