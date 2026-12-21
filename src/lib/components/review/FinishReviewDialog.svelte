<script lang="ts">
  import { onMount } from "svelte";
  import { store } from "#lib/store.svelte.ts";
  import { SUMMARY_BOX, type ReviewSession } from "#lib/review.svelte.ts";
  import type { DraftThread, ReviewThread, ReviewVerdict } from "#lib/types.ts";
  import Modal from "../manage/Modal.svelte";
  import Section from "../form/Section.svelte";
  import ChoiceList, { type Choice } from "../ChoiceList.svelte";

  // Finishing a review: the comments added to it in diffs, an overall comment,
  // and what the review says (comment, approve or request changes), posted
  // together. Only what's in the review: the pull request's other comments
  // are in its conversation (PullRequestComments). Your review on the site
  // that isn't submitted yet (one an assistant started for you, say) is
  // finished here too: its comments are listed, and the new ones join it.
  let { session, onclose }: { session: ReviewSession; onclose: () => void } = $props();

  let conv = $derived(session.conv);
  let pending = $derived(session.pending);
  let stale = $derived(session.stale);
  let staleIds = $derived(new Set(stale.map((d) => d.id)));
  let siteReview = $derived(session.siteReview);
  let siteComments = $derived(session.siteComments);
  let total = $derived(pending.length + siteComments.length);

  // The site review's summary is where the overall comment starts.
  onMount(() => {
    const body = session.siteReview?.body;
    if (body?.trim() && !session.draft(SUMMARY_BOX).trim()) session.setDraft(SUMMARY_BOX, body);
  });
  /** Comments still being written in a diff: not in the review until they're added. */
  let unadded = $derived(session.drafts.filter((d) => !d.inReview && d.body.trim()).length);
  let summary = $derived(session.draft(SUMMARY_BOX));
  let verdict = $state<ReviewVerdict>("comment");
  let busy = $derived(session.submitting !== null);

  /** GitHub doesn't let you approve or request changes on your own pull request. */
  let own = $derived(!!conv && conv.pullRequest.author === conv.viewer);
  let choices = $derived<Choice<ReviewVerdict>[]>([
    { value: "comment", title: "Comment", detail: "Feedback only: it doesn't count for or against merging." },
    {
      value: "approve",
      title: "Approve",
      detail: "You're happy for it to be merged. Where the branch needs approving reviews, this counts as one.",
      disabled: own ? "GitHub doesn't let you approve your own pull request." : undefined,
    },
    {
      value: "request_changes",
      title: "Request changes",
      detail:
        "Something must change first. Where the branch needs approving reviews, this blocks merging until you approve a later version. Say what in the overall comment.",
      disabled: own ? "GitHub doesn't let you request changes on your own pull request." : undefined,
    },
  ]);

  let why = $derived(
    !conv
      ? "Loading the pull request…"
      : stale.length
        ? "Remove the outdated comments first."
        : verdict === "request_changes" && !summary.trim()
          ? "Say what needs to change in the overall comment."
          : verdict === "comment" && !total && !summary.trim()
            ? "Write a comment, or add some in the diff."
            : null,
  );

  /** Where a comment in the site review is: its thread's lines. */
  const threadWhere = (t: ReviewThread) =>
    t.fileLevel
      ? "file"
      : t.line === null
        ? "outdated"
        : (t.startLine !== null && t.startLine !== t.line ? `lines ${t.startLine}–${t.line}` : `line ${t.line}`) +
          (t.side === "old" ? " (removed)" : "");

  function deleteSiteComment(id: string) {
    store.confirm = {
      title: "Delete comment?",
      message: "It's taken out of your review, which isn't submitted yet.",
      items: [],
      confirmLabel: "Delete",
      run: async () => {
        store.confirm = null;
        await session.deleteComment("thread_comment", id);
      },
    };
  }

  const where = (d: DraftThread) =>
    d.fileLevel
      ? "file"
      : (d.startLine !== null && d.startLine !== d.line ? `lines ${d.startLine}–${d.line}` : `line ${d.line}`) +
        (d.side === "old" ? " (removed)" : "");

  async function submit() {
    if (why) return;
    if (await session.submit(null, verdict)) onclose();
  }

  function discard() {
    const what = total === 1 ? "comment" : `${total} comments`;
    store.confirm = {
      title: "Discard your review?",
      message: siteReview
        ? `Its ${what} and the overall comment are deleted, here and on the site, without being submitted.`
        : `Its ${what} and the overall comment are deleted, without being posted.`,
      items: [],
      confirmLabel: "Discard review",
      run: async () => {
        store.confirm = null;
        if (await session.discardReview()) onclose();
      },
    };
  }
</script>

<Modal
  title="Finish review"
  detail="#{session.number}{conv ? ` ${conv.pullRequest.title}` : ''}"
  size="l"
  {busy}
  {onclose}
>
  <Section title="Comments">
    {#if total}
      <div class="list-box scrolls comments">
        {#each siteComments as { thread, comment } (comment.id)}
          <div class="row">
            <span class="path mono" title={thread.path}>{thread.path}</span>
            <span class="dim">{threadWhere(thread)}</span>
            <span class="excerpt" title={comment.body}>{comment.body.trim().split("\n")[0]}</span>
            {#if thread.comments[0]?.id !== comment.id}<span class="tag">Reply</span>{/if}
            <button
              class="remove"
              title="Delete this comment from your review"
              onclick={() => deleteSiteComment(comment.id)}
              disabled={busy || session.isDeleting(comment.id)}
            >
              Delete
            </button>
          </div>
        {/each}
        {#each pending as d (d.id)}
          <div class="row" class:stale={staleIds.has(d.id)}>
            <span class="path mono" title={d.path}>{d.path}</span>
            <span class="dim">{where(d)}</span>
            <span class="excerpt" title={d.body}>{d.body.trim().split("\n")[0]}</span>
            {#if staleIds.has(d.id)}
              <span
                class="tag"
                title="Written on another version of the pull request than the review's: it may be on the wrong lines"
              >
                Outdated
              </span>
            {/if}
            <button
              class="remove"
              title="Remove this comment"
              onclick={() => session.removeDraft(d.id)}
              disabled={busy}
            >
              Remove
            </button>
          </div>
        {/each}
      </div>
    {:else}
      <p class="note">None yet: add them in a diff, with the + beside a line or by right-clicking it.</p>
    {/if}
    {#if siteComments.length}
      <p class="note">
        Your review was started on the site. Edit its comments in the conversation or the diffs; new comments join it.
      </p>
    {/if}
    {#if unadded}
      <p class="note">
        {unadded === 1 ? "A comment is" : `${unadded} comments are`} still being written in a diff, and won't be posted until
        added to the review.
      </p>
    {/if}
  </Section>

  <Section title="Overall comment">
    <textarea
      class="text-field summary"
      placeholder="On the pull request as a whole (Markdown)…"
      aria-label="Overall comment"
      autocapitalize="off"
      autocorrect="off"
      spellcheck="true"
      value={summary}
      oninput={(e) => session.setDraft(SUMMARY_BOX, e.currentTarget.value)}
      disabled={busy}></textarea>
  </Section>

  <Section title="Review">
    <ChoiceList {choices} bind:value={verdict} label="What the review says" />
  </Section>

  {#snippet actions()}
    <button class="discard" onclick={discard} disabled={busy || (!total && !summary.trim() && !siteReview)}>
      Discard review
    </button>
    <span class="spacer"></span>
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" onclick={submit} disabled={busy || !!why} title={why ?? undefined}>
      {session.submitting === "review" ? "Submitting…" : "Submit review"}
    </button>
  {/snippet}
</Modal>

<style>
  .comments {
    max-height: 220px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 8px 5px 10px;
    font-size: 12px;
  }
  .path {
    flex: none;
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11.5px;
  }
  .dim {
    flex: none;
    color: var(--fg-dim);
  }
  .excerpt {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row.stale .excerpt {
    color: var(--fg-dim);
  }
  .tag {
    flex: none;
    font-size: 10.5px;
    padding: 0 6px;
    border-radius: 8px;
    border: 1px solid var(--border-control);
    color: var(--fg-dim);
  }
  .remove {
    flex: none;
    height: 22px;
    font-size: 11.5px;
  }
  .summary {
    height: 110px;
    resize: vertical;
    font-family: var(--sans);
  }
  .spacer {
    flex: 1;
  }
</style>
