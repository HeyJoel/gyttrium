<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import Icon from "./Icon.svelte";
  let files = $derived(store.layout.middle === "files" && !store.viewRef);
</script>

<!-- One click flips between commit history and the file browser. -->
<button
  class="seg"
  disabled={!!store.viewRef}
  title={store.viewRef
    ? "Browsing files needs a worktree (this branch is being viewed without one)"
    : files
      ? "Files — click for commit history"
      : "History — click to browse files"}
  onclick={() => store.setMiddleMode(files ? "history" : "files")}
>
  <span class:on={!files}><Icon name="timeline" size={13} /></span>
  <span class:on={files}><Icon name="folder" size={13} /></span>
</button>

<style>
  .seg {
    display: flex;
    gap: 0;
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 1px;
    flex: none;
  }
  .seg span {
    display: inline-flex;
    padding: 1px 5px;
    border-radius: 4px;
    color: var(--fg-dim);
  }
  .seg span.on {
    background: var(--bg-sel);
    color: var(--accent);
  }
</style>
