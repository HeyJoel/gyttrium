<script lang="ts" module>
  export type RefKind = "branch" | "remote" | "tag";
</script>

<script lang="ts">
  import type { Snippet } from "svelte";

  // Where an action takes something: `from` → `to`, as ref chips coloured as in the history (a local branch,
  // a remote's, a tag), or either end as a picker (a snippet: Merge picks both). `via` goes before `to`, for
  // picking part of the target in place (Push's remote picker, then "/" and the branch on it).
  let {
    from,
    to,
    fromKind = "branch",
    toKind = "remote",
    via,
    label,
  }: {
    from: string | Snippet;
    to: string | Snippet;
    fromKind?: RefKind;
    toKind?: RefKind;
    via?: Snippet;
    /** Read out in place of the arrow and chips, e.g. "Push feature to origin/feature". */
    label: string;
  } = $props();
</script>

<div class="route" role="group" aria-label={label}>
  {#if typeof from === "string"}<span class="chip {fromKind}">{from}</span>{:else}{@render from()}{/if}
  <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
    <path d="M3 8h10M9 4l4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
  </svg>
  {#if via}{@render via()}<span class="slash" aria-hidden="true">/</span>{/if}
  {#if typeof to === "string"}<span class="chip {toKind}">{to}</span>{:else}{@render to()}{/if}
</div>

<style>
  .route {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
    color: var(--fg-dim);
  }
  .chip {
    font-family: var(--mono);
    font-size: 12px;
    padding: 3px 7px;
    border-radius: 4px;
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
  .branch {
    background: var(--badge-branch);
    color: var(--badge-branch-fg);
  }
  .remote {
    background: var(--badge-remote);
    color: var(--badge-remote-fg);
  }
  .tag {
    background: var(--badge-tag);
    color: var(--badge-tag-fg);
  }
  .slash {
    font-family: var(--mono);
    font-size: 12px;
  }
</style>
