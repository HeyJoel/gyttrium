<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import { SUMMARY_BOX, type ReviewSession } from "#lib/review.svelte.ts";
  import type { DraftThread, ReviewVerdict } from "#lib/types.ts";
  import Modal from "../manage/Modal.svelte";
  import Section from "../form/Section.svelte";
  import ChoiceList, { type Choice } from "../ChoiceList.svelte";

  // Finishing a review: the comments added to it in diffs, an overall comment,
  // and what the review says (comment, approve or request changes), posted
  // together. Only what's in the review: the pull request's other comments
  // are in its conversation (PullRequestComments).
  let { session, onclose }: { session: ReviewSession; onclose: () => void } = $props();

  let conv = $derived(session.conv);
  let pending = $derived(session.pending);
  let stale = $derived(session.stale);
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
          : verdict === "comment" && !pending.length && !summary.trim()
            ? "Write a comment, or add some in the diff."
            : null,
  );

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
    store.confirm = {
      title: "Discard your review?",
      message: `Its ${pending.length === 1 ? "comment" : `${pending.length} comments`} and the overall comment are deleted, without being posted.`,
      items: [],
      confirmLabel: "Discard review",
      run: async () => {
        store.confirm = null;
        session.discardReview();
        onclose();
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
    {#if pending.length}
      <div class="list-box scrolls comments">
        {#each pending as d (d.id)}
          <div class="row" class:stale={d.commit !== conv?.pullRequest.headSha}>
            <span class="path mono" title={d.path}>{d.path}</span>
            <span class="dim">{where(d)}</span>
            <span class="excerpt" title={d.body}>{d.body.trim().split("\n")[0]}</span>
            {#if d.commit !== conv?.pullRequest.headSha}
              <span class="tag" title="Written on an older version of the pull request: it may be on the wrong lines">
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
    <button class="discard" onclick={discard} disabled={busy || (!pending.length && !summary.trim())}>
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
