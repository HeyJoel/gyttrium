<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import { errMsg } from "#lib/helpers.ts";
  import Icon from "./Icon.svelte";
  import Codicon from "./Codicon.svelte";
  import MarkdownView from "./MarkdownView.svelte";

  // A rendered Markdown file from the working copy. It follows changes on disk.
  let { path }: { path: string } = $props();

  const view = store.view;
  const wt = view.selectedWorktree;
  let text = $state<string | null>(null);
  let error = $state<string | null>(null);

  async function load() {
    if (!wt) return;
    try {
      const file = await api.readTextFile(wt, path);
      if (file.text !== text) text = file.text;
      error = null;
    } catch (e) {
      error = errMsg(e);
    }
  }
  onMount(load);

  let lastTick = view.fsTick;
  $effect(() => {
    const tick = view.fsTick;
    if (tick === lastTick) return;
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
    view.editTarget = file;
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !store.confirm && close()} />

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Markdown preview">
    <div class="head toolbar">
      <Codicon name="markdown" />
      <span class="title">Preview</span>
      <code class="path">{path}</code>
      <span class="spacer"></span>
      <button title="Edit" onclick={edit} disabled={!wt}><Codicon name="edit" /></button>
      <button title="Close (Esc)" onclick={close}><Icon name="close" /></button>
    </div>
    <div class="body">
      {#if error}
        <div class="error">{error}</div>
      {:else if text !== null && wt}
        {#key path}<MarkdownView {text} {path} worktree={wt} onopen={(p) => (view.mdPreviewTarget = p)} />{/key}
      {/if}
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 350;
    background: var(--backdrop);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    width: min(1000px, 94vw);
    height: 88vh;
    background: var(--bg);
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    box-shadow: var(--shadow-pop);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .path {
    font-family: var(--mono);
    font-size: 12px;
    padding: 2px 6px;
    border-radius: 4px;
    border: 1px solid var(--border);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .error {
    margin: 12px;
  }
</style>
