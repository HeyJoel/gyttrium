<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import Codicon from "../Codicon.svelte";

  // The shown branch's pull request, in a header: its number and open threads.
  // A click opens its conversation. Only there when the repo shows pull
  // request comments and the branch has a pull request.
  let review = $derived(store.view.review);
  let pr = $derived(review?.pr ?? null);
  let conv = $derived(review?.session?.conv ?? null);
  /** New comments written but not posted. */
  /** Comments in your review in progress. */
  let drafts = $derived(review?.session?.pending.length ?? 0);
  let open = $derived(conv?.threads.filter((t) => !t.resolved).length ?? null);
  /** The branch has moved on from the pull request (unpushed commits), so the "since" diff has no threads. */
  let moved = $derived(!!pr && !!store.view.headSha && store.view.headSha !== pr.headSha);

  let title = $derived.by(() => {
    if (!pr) return "";
    const lines = [`#${pr.number} ${pr.title}`];
    if (open !== null) lines.push(`${open} open ${open === 1 ? "thread" : "threads"}. Click for the conversation.`);
    if (drafts)
      lines.push(`Your review in progress has ${drafts} ${drafts === 1 ? "comment" : "comments"}, not posted yet.`);
    if (moved)
      lines.push(
        "This branch isn't at the pull request's head (it has commits that aren't pushed, or the pull request has ones that aren't fetched), so threads show on the commits they were written on rather than in all its changes.",
      );
    return lines.join("\n");
  });
</script>

{#if pr && review}
  <button
    class="chip"
    class:moved
    {title}
    onclick={() => store.showPullRequestComments(store.view.selectedRepo!, store.view.siteBranch!, null)}
  >
    <Codicon name="commentDiscussion" size={13} />
    <span>#{pr.number}</span>
    {#if open}<span class="count">{open}</span>{/if}
  </button>
{/if}

<style>
  .chip {
    flex: none;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 20px;
    padding: 0 7px;
    border-radius: 10px;
    border: 1px solid var(--border-control);
    background: transparent;
    color: var(--fg-dim);
    font-size: 11.5px;
  }
  .chip:hover {
    color: var(--fg);
    background: var(--bg-hover);
  }
  .chip.moved {
    border-style: dashed;
  }
  .count {
    min-width: 15px;
    padding: 0 4px;
    border-radius: 7px;
    background: var(--accent);
    color: var(--bg);
    font-weight: 600;
    font-size: 10.5px;
    text-align: center;
  }
</style>
