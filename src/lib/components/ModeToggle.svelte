<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import Icon from "./Icon.svelte";
  let files = $derived(store.view.layout.middle === "files" && !store.view.viewRef);
</script>

<!-- One click flips between commit history and the file browser. -->
<button
  class="seg"
  disabled={!!store.view.viewRef}
  title={store.view.viewRef
    ? "Browsing files needs a worktree (this branch is being viewed without one)"
    : files
      ? "Files — click for commit history"
      : "History — click to browse files"}
  onclick={() => store.view.setMiddleMode(files ? "history" : "files")}
>
  <span class:on={!files}><Icon name="timeline" size={13} /></span>
  <span class:on={files}><Icon name="folder" size={13} /></span>
</button>
