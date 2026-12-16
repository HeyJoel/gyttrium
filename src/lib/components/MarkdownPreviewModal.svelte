<script lang="ts">
  import Modal from "./manage/Modal.svelte";
  import Callout from "./form/Callout.svelte";
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { shortSha, store } from "#lib/store.svelte.ts";
  import { errMsg } from "#lib/helpers.ts";
  import Codicon from "./Codicon.svelte";
  import MarkdownView from "./MarkdownView.svelte";

  // A rendered Markdown file: from the working copy, following changes on disk, or as committed at
  // `rev`, which can't change and can't be edited.
  let { path, rev = null }: { path: string; rev?: string | null } = $props();

  const view = store.view;
  const wt = view.selectedWorktree;
  let text = $state<string | null>(null);
  let error = $state<string | null>(null);

  async function load() {
    if (!wt) return;
    try {
      const next = rev ? await api.readTextAt(wt, rev, path) : (await api.readTextFile(wt, path)).text;
      if (next !== text) text = next;
      error = null;
    } catch (e) {
      error = errMsg(e);
    }
  }
  onMount(load);

  let lastTick = view.fsTick;
  $effect(() => {
    const tick = view.fsTick;
    if (tick === lastTick || rev) return;
    lastTick = tick;
    load();
  });

  function close() {
    view.mdPreviewTarget = null;
  }

  function edit() {
    // Read first: `path` comes from mdPreviewTarget, so clearing it clears this.
    const file = path;
    view.mdPreviewTarget = null;
    view.editTarget = { path: file };
  }
</script>

<Modal title="Preview" detail={path} detailMono size="full" onclose={close}>
  {#snippet icon()}<Codicon name="markdown" />{/snippet}
  {#snippet extras()}
    {#if rev}<span class="dim selectable" title={rev}>at {shortSha(rev)}</span>{/if}
  {/snippet}
  {#snippet tools()}
    <button title={rev ? "Edit (only the working copy can be edited)" : "Edit"} onclick={edit} disabled={!wt || !!rev}>
      <Codicon name="edit" />
    </button>
  {/snippet}
  <div class="scroll">
    {#if error}
      <div class="error"><Callout kind="error">{error}</Callout></div>
    {:else if text !== null && wt}
      {#key path}<MarkdownView
          {text}
          {path}
          {rev}
          worktree={wt}
          onopen={(p) => (view.mdPreviewTarget = { path: p, rev })}
        />{/key}
    {/if}
  </div>
</Modal>

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .error {
    margin: 12px;
  }
  .dim {
    color: var(--fg-dim);
    font-size: 12px;
    flex: none;
  }
</style>
