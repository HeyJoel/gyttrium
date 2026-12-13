<script lang="ts">
  import { dialogFocus } from "#lib/dialogFocus.ts";
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { shortSha, store } from "#lib/store.svelte.ts";
  import { errMsg } from "#lib/helpers.ts";
  import Icon from "./Icon.svelte";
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

<svelte:window onkeydown={(e) => e.key === "Escape" && !store.confirm && close()} />

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" use:dialogFocus role="dialog" aria-modal="true" aria-label="Markdown preview">
    <div class="head toolbar">
      <Codicon name="markdown" />
      <span class="title selectable" title={path}>Preview: {path}</span>
      {#if rev}<span class="dim selectable" title={rev}>at {shortSha(rev)}</span>{/if}
      <span class="spacer"></span>
      <button
        title={rev ? "Edit (only the working copy can be edited)" : "Edit"}
        onclick={edit}
        disabled={!wt || !!rev}
      >
        <Codicon name="edit" />
      </button>
      <button title="Close (Esc)" onclick={close}><Icon name="close" /></button>
    </div>
    <div class="body">
      {#if error}
        <div class="error">{error}</div>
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
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .error {
    margin: 12px;
  }
  .dim {
    color: var(--fg-dim);
    flex: none;
  }
</style>
