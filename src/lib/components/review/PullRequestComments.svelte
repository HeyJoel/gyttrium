<script lang="ts">
  import Modal from "../manage/Modal.svelte";
  import { onMount } from "svelte";
  import { store } from "#lib/store.svelte.ts";
  import { compactDate, fullDate } from "#lib/historyFormat.ts";
  import { PR_BOX } from "#lib/review.svelte.ts";
  import type { Review, ReviewComment, ReviewThread } from "#lib/types.ts";
  import Icon from "../Icon.svelte";
  import Codicon from "../Codicon.svelte";
  import SegChoice from "../SegChoice.svelte";
  import ReviewCommentView from "./ReviewCommentView.svelte";
  import ReviewThreadCard from "./ReviewThreadCard.svelte";
  import MarkdownView from "../MarkdownView.svelte";
  import ReviewBox from "./ReviewBox.svelte";
  import Reactions from "./Reactions.svelte";
  import Route from "../form/Route.svelte";

  // A pull request's conversation, as on the site's own page: its description,
  // comments, reviews and every review thread (outdated ones and those on a
  // whole file included), with replying and resolving. It shares its session
  // with the threads shown in diffs (lib/review.svelte.ts).
  let { repo, remote, number }: { repo: string; remote: string; number: number } = $props();

  let session = $derived(store.reviewSession(repo, remote, number));
  // Always fresh when opened: it's where you go to see what's new.
  onMount(() => session.load());

  let conv = $derived(session.conv);
  let hideResolved = $state(false);
  const close = () => (store.reviewShown = null);
  /**
   * Esc closes the conversation, unless it's for something open over it (a menu, or a dialog opened from it,
   * such as Finish review or a confirmation). Those see Esc after this does, so they can't stop it.
   */
  const secs = (iso: string | null) => (iso ? Date.parse(iso) / 1000 : 0);

  type Item =
    | { kind: "comment"; at: number; comment: ReviewComment }
    | { kind: "review"; at: number; review: Review; threads: ReviewThread[] }
    | { kind: "thread"; at: number; thread: ReviewThread };
  /** Everything after the description, oldest first, as the site shows it. */
  let items = $derived.by<Item[]>(() => {
    if (!conv) return [];
    const shown = conv.threads.filter((t) => !(hideResolved && t.resolved));
    const reviews = new Set(conv.reviews.map((r) => r.id));
    // A thread goes under the review it was started in, as on the site; one whose review isn't known stands alone.
    const byReview = new Map<string, ReviewThread[]>();
    for (const t of shown)
      if (t.review && reviews.has(t.review)) byReview.set(t.review, [...(byReview.get(t.review) ?? []), t]);
    const list: Item[] = [
      ...conv.comments.map((c) => ({ kind: "comment" as const, at: secs(c.created), comment: c })),
      // A review with nothing of its own and no threads (as a reply makes) isn't listed: its comment is in a thread.
      // Your review not submitted yet goes last, where it's finished.
      ...conv.reviews
        .map((r) => ({
          kind: "review" as const,
          at: r.id === siteReview?.id ? Infinity : secs(r.submitted),
          review: r,
          threads: byReview.get(r.id) ?? [],
        }))
        .filter(
          (i) =>
            i.review.id === siteReview?.id ||
            i.threads.length ||
            i.review.body.trim() ||
            i.review.state === "approved" ||
            i.review.state === "changes_requested",
        ),
      ...shown
        .filter((t) => !(t.review && reviews.has(t.review)))
        .map((t) => ({ kind: "thread" as const, at: secs(t.comments[0]?.created ?? null), thread: t })),
    ];
    return list.sort((a, b) => a.at - b.at);
  });
  /** Your review in progress: its comments are in the diffs, and it's finished in its own dialog. */
  let pending = $derived(session.pending);
  /** Your review on the site that isn't submitted yet (one an assistant started for you, say). */
  let siteReview = $derived(session.siteReview);
  let pendingCount = $derived(session.pendingCount);

  /** Reviews folded or unfolded by hand; until then, one whose threads are all resolved starts folded. */
  let foldedReviews = $state<Record<string, boolean>>({});
  const reviewDone = (threads: ReviewThread[]) => threads.length > 0 && threads.every((t) => t.resolved);
  const isFolded = (r: Review, threads: ReviewThread[]) => foldedReviews[r.id] ?? reviewDone(threads);

  let openThreads = $derived(conv?.threads.filter((t) => !t.resolved).length ?? 0);
  let resolvedThreads = $derived((conv?.threads.length ?? 0) - openThreads);
  const itemKey = (i: Item) => (i.kind === "thread" ? i.thread.id : i.kind === "review" ? i.review.id : i.comment.id);

  const VERDICT: Record<Review["state"], string> = {
    approved: "approved",
    changes_requested: "requested changes",
    commented: "reviewed",
    dismissed: "reviewed (dismissed)",
    pending: "started a review, not submitted yet",
  };

  let stateLabel = $derived(
    !conv
      ? ""
      : conv.pullRequest.state === "open"
        ? conv.pullRequest.draft
          ? "Draft"
          : "Open"
        : conv.pullRequest.state === "merged"
          ? "Merged"
          : "Closed",
  );
</script>

{#snippet finishBar()}
  <div class="finish-bar">
    <span class="label">Your review</span>
    <span class="dim">
      {pendingCount}
      {pendingCount === 1 ? "comment" : "comments"}, not submitted yet{siteReview
        ? ": edit or delete them, add more in the diffs, then submit"
        : ""}
    </span>
    <span class="spacer"></span>
    <button class="primary" onclick={() => (store.finishingReview = session)}>Finish review…</button>
  </div>
{/snippet}

<Modal title="Pull request" detail="#{number}" size="full" onclose={close}>
  {#snippet icon()}<Codicon name="commentDiscussion" size={15} />{/snippet}
  {#snippet tools()}
    {#if resolvedThreads}
      <!-- Set apart by space alone: its border already marks it. -->
      <span class="filter">
        <SegChoice
          label="Threads shown"
          options={[
            { value: "all", title: "Show every thread", text: `All (${openThreads + resolvedThreads})` },
            { value: "unresolved", title: "Show only unresolved threads", text: `Unresolved (${openThreads})` },
          ]}
          value={hideResolved ? "unresolved" : "all"}
          onchange={(v) => (hideResolved = v === "unresolved")}
        >
          {#snippet item(o)}<span class="choice">{o.text}</span>{/snippet}
        </SegChoice>
      </span>
    {/if}
    <button title="Reload" onclick={() => session.load()} disabled={session.loading}><Icon name="refresh" /></button>
    {#if conv}
      <button title="Open on the site" onclick={() => store.openWeb(conv!.pullRequest.url)}>
        <Codicon name="linkExternal" />
      </button>
    {/if}
  {/snippet}
  <div class="view">
    {#if session.error}
      <div class="error">{session.error}</div>
    {/if}
    {#if !conv}
      {#if !session.error}<div class="empty">Loading…</div>{/if}
    {:else}
      {@const pr = conv.pullRequest}
      <!-- What it is, above the conversation as on the site's page: the header stays short however long these are. -->
      <header class="pr-head">
        <h2 class="selectable">{pr.title} <span class="number">#{pr.number}</span></h2>
        <div class="meta">
          <span class="state {pr.draft ? 'draft' : pr.state}">{stateLabel}</span>
          <span class="dim">{pr.author} {pr.state === "merged" ? "merged" : "wants to merge"}</span>
          <Route from={pr.headBranch} to={pr.baseBranch} toKind="branch" label="{pr.headBranch} into {pr.baseBranch}" />
          <span class="dim">
            · {openThreads} open {openThreads === 1 ? "thread" : "threads"}{resolvedThreads
              ? `, ${resolvedThreads} resolved`
              : ""}
          </span>
        </div>
      </header>
      {#if !conv.canWrite}
        <div class="note">You can read this pull request but not comment on it, as {conv.viewer}.</div>
      {/if}
      <div class="card">
        <ReviewCommentView
          comment={{
            author: pr.author,
            body: pr.body,
            created: pr.created,
            url: pr.url,
            id: pr.id,
            reactions: pr.reactions,
            canEdit: pr.canEdit,
          }}
          {session}
          extra="opened this"
          kind="pull_request"
          emptyText="_No description._"
        />
      </div>

      {#each items as item (itemKey(item))}
        {#if item.kind === "comment"}
          <div class="card">
            <ReviewCommentView
              comment={item.comment}
              {session}
              mine={item.comment.author === conv.viewer}
              kind="comment"
            />
          </div>
        {:else if item.kind === "review"}
          {@const r = item.review}
          {@const folded = isFolded(r, item.threads)}
          {@const open = item.threads.filter((t) => !t.resolved).length}
          <div class="card review state-{r.state}">
            <button
              class="review-head"
              aria-expanded={!folded}
              title={folded ? "Show the review" : "Fold the review"}
              onclick={() => (foldedReviews[r.id] = !folded)}
            >
              <span class="chevron" class:open={!folded}><Codicon name="chevronRight" size={12} /></span>
              <span class="author">{r.author}</span>
              <span class="dim">{VERDICT[r.state]}</span>
              {#if r.submitted}
                <span class="dim" title={fullDate(secs(r.submitted))}>{compactDate(secs(r.submitted))}</span>
              {/if}
              <span class="spacer"></span>
              {#if item.threads.length}
                <span class="dim">
                  {item.threads.length}
                  {item.threads.length === 1 ? "thread" : "threads"}{open
                    ? ` · ${open} open`
                    : reviewDone(item.threads)
                      ? " · all resolved"
                      : ""}
                </span>
              {/if}
            </button>
            {#if !folded}
              {#if r.body.trim()}
                <div class="review-body">
                  <MarkdownView
                    text={r.body}
                    path=""
                    worktree={repo}
                    compact
                    holdRemote
                    site={session.imagesFor(r.id)}
                  />
                </div>
              {/if}
              <!-- Not one still pending: the site takes reactions only to reviews it has posted. -->
              {#if r.state !== "pending" && (r.body.trim() || r.reactions.length)}
                <div class="review-reactions">
                  <Reactions {session} subject={r.id} reactions={r.reactions} />
                </div>
              {/if}
              {#if item.threads.length}
                <div class="review-threads">
                  {#each item.threads as t (t.id)}
                    <ReviewThreadCard {session} threadId={t.id} />
                  {/each}
                </div>
              {/if}
            {/if}
            {#if r.id === siteReview?.id && conv.canWrite}
              {@render finishBar()}
            {/if}
          </div>
        {:else}
          <ReviewThreadCard {session} threadId={item.thread.id} />
        {/if}
      {/each}

      {#if conv.canWrite && pending.length && !siteReview}
        <div class="card">{@render finishBar()}</div>
      {/if}

      {#if conv.canWrite}
        <div class="card">
          <ReviewBox
            value={session.draft(PR_BOX)}
            oninput={(text) => session.setDraft(PR_BOX, text)}
            onsend={() => session.comment()}
            placeholder="Comment on the pull request…"
            label="Comment"
            sending={!!session.sending[PR_BOX]}
          />
        </div>
      {/if}
    {/if}
  </div>
</Modal>

<style>
  .filter {
    display: flex;
    margin-right: 6px;
  }
  .choice {
    padding: 0 3px;
  }
  .pr-head {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .pr-head h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 600;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }
  .pr-head .number {
    color: var(--fg-dim);
    font-weight: 400;
  }
  .pr-head .meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 8px;
    font-size: 12.5px;
  }
  .dim {
    color: var(--fg-dim);
  }
  .state {
    flex: none;
    font-size: 11px;
    font-weight: 600;
    padding: 1px 7px;
    border-radius: 9px;
    color: var(--bg);
    background: var(--add);
  }
  .state.draft,
  .state.closed {
    background: var(--fg-faint);
  }
  .state.merged {
    background: var(--accent);
  }

  .view {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    /* The same space above the first item as between items; the conversation keeps a reading width, centred. */
    padding: 20px max(18px, calc((100% - 884px) / 2)) 24px;
    display: flex;
    flex-direction: column;
    /* Wider than the gap between a review's own threads, so each review reads as one block. */
    gap: 20px;
  }
  .view > :global(*) {
    flex: none;
  }
  .error {
    color: var(--del);
    white-space: pre-wrap;
    user-select: text;
    -webkit-user-select: text;
  }
  .empty,
  .note {
    color: var(--fg-dim);
    font-size: 12.5px;
  }
  .card {
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--bg-pane);
    overflow: hidden;
  }
  .finish-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px 6px 12px;
    font-size: 12px;
  }
  .card:has(> .finish-bar) {
    border-color: var(--accent);
  }
  .card.review > .finish-bar {
    border-top: 1px solid var(--border);
  }
  .finish-bar .label {
    font-weight: 600;
  }
  .finish-bar .spacer {
    flex: 1;
  }
  .finish-bar button {
    height: 26px;
    padding: 0 12px;
  }
  .tag {
    flex: none;
    font-size: 10.5px;
    padding: 0 6px;
    border-radius: 8px;
    border: 1px solid var(--border-control);
    color: var(--fg-dim);
  }
  .small {
    height: 22px;
    padding: 0 9px;
    font-size: 11.5px;
  }
  .pad {
    padding: 6px 12px 0;
  }
  .review-head {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 32px;
    padding: 4px 12px;
    border: none;
    border-radius: 0;
    background: var(--bg-bar);
    font-size: 12px;
    text-align: left;
  }
  .review-head:hover {
    background: color-mix(in srgb, var(--bg-bar) 88%, var(--fg) 12%);
  }
  .review-head .author {
    font-weight: 600;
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
  .review-head + :global(*) {
    border-top: 1px solid var(--border);
  }
  .review-body {
    padding: 10px 12px;
  }
  .review-reactions {
    padding: 0 12px 10px;
  }
  .review-body + .review-reactions {
    margin-top: -4px;
  }
  /* The review's threads, indented under it. */
  .review-threads {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px 16px 16px;
    border-top: 1px solid var(--border);
    background: var(--bg);
  }
  .card.review.state-approved {
    border-left: 3px solid var(--add);
  }
  .card.review.state-changes_requested {
    border-left: 3px solid var(--del);
  }
</style>
