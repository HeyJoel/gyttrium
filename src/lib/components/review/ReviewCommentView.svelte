<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import { compactDate, fullDate } from "#lib/historyFormat.ts";
  import type { ReviewComment } from "#lib/types.ts";
  import type { ImageSite } from "#lib/markdown.ts";
  import Codicon from "../Codicon.svelte";
  import MarkdownView from "../MarkdownView.svelte";

  // One comment on a pull request: who, when, and its Markdown. `repo` is where
  // relative images in it are read from, and `site` the site its images from the web may load from
  // without asking (`ReviewSession.images`). `extra` follows the date (a review's verdict).
  let {
    comment,
    repo,
    site,
    mine = false,
    extra = "",
  }: {
    comment: Pick<ReviewComment, "author" | "body" | "created" | "url">;
    repo: string;
    site: ImageSite | null;
    mine?: boolean;
    extra?: string;
  } = $props();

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
    {#if comment.url}
      <button class="open" title="Open on the site" onclick={() => store.openWeb(comment.url)}>
        <Codicon name="linkExternal" size={13} />
      </button>
    {/if}
  </div>
  {#if comment.body.trim()}
    <MarkdownView text={comment.body} path="" worktree={repo} compact holdRemote {site} />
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
  .open:focus-visible {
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
