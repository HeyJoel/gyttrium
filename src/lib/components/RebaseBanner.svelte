<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import Icon from "./Icon.svelte";

  let r = $derived(store.view.rebase!);
  let unresolved = $derived(r.conflicts.filter((c) => !c.resolved).length);
  let busy = $state(false);
  let confirmAbort = $state(false);

  async function run(fn: () => Promise<unknown>) {
    busy = true;
    try {
      await fn();
    } catch (e) {
      store.showToast(String(e), 7000);
    } finally {
      busy = false;
      confirmAbort = false;
    }
  }
</script>

<div class="banner" role="status">
  <div class="top">
    <span class="title">
      Rebasing <b>{r.branch}</b> onto <b>{r.onto}</b>
      {#if r.total}<span class="step">· commit {r.step} of {r.total}</span>{/if}
    </span>
    <span class="spacer"></span>
    {#if confirmAbort}
      <button class="danger" disabled={busy} onclick={() => run(() => store.view.rebaseAbort())}>Abort rebase</button>
      <button disabled={busy} onclick={() => (confirmAbort = false)}>Keep going</button>
    {:else}
      <button
        disabled={busy}
        onclick={() => (confirmAbort = true)}
        title="Undo the whole rebase and put the branch back"
      >
        Abort
      </button>
      <button disabled={busy} onclick={() => run(() => store.view.rebaseSkip())} title="Drop this commit and carry on">
        Skip
      </button>
      <button
        class="primary"
        disabled={busy || unresolved > 0}
        title={unresolved
          ? "Resolve every file first (no conflict markers left)"
          : "Stage the resolved files and continue"}
        onclick={() => run(() => store.view.rebaseContinue(`rebase:${store.view.selectedWorktree}`))}
      >
        {busy ? "Working…" : "Continue"}
      </button>
    {/if}
  </div>
  {#if r.conflicts.length}
    <div class="files">
      {#each r.conflicts as c (c.path)}
        <div class="file">
          <span class="state" class:ok={c.resolved}>{c.resolved ? "✓" : "!"}</span>
          <span class="path" title={c.path}>{c.path}</span>
          <span class="label">{c.resolved ? "resolved" : "conflict"}</span>
          <button
            title="Resolve the conflict in {store.editorName}"
            onclick={() => store.openEditor(store.view.absolutePath(c.path))}
          >
            <Icon name="file" size={13} /> Open in {store.editorName}
          </button>
        </div>
      {/each}
    </div>
    <p class="hint">
      {#if unresolved}{unresolved} file{unresolved === 1 ? "" : "s"} still have conflict markers. Resolve and save them; this
        updates by itself.{:else}All conflicts resolved. Continue stages them and carries on.{/if}
    </p>
  {:else}
    <p class="hint">No conflicts in this step. Continue to carry on.</p>
  {/if}
</div>

<style>
  .banner {
    flex: none;
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--mod) 10%, var(--bg));
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 12.5px;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .step {
    color: var(--fg-dim);
  }
  .spacer {
    flex: 1;
  }
  .top button {
    border-color: var(--border-control);
    padding: 3px 10px;
    font-size: 12px;
  }
  .primary {
    background: var(--accent);
    color: white;
    border-color: var(--accent) !important;
  }
  .primary:disabled {
    opacity: 0.45;
  }
  .danger {
    background: var(--del);
    color: white;
    border-color: var(--del) !important;
  }
  .files {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 160px;
    overflow-y: auto;
  }
  .file {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .state {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-size: 10px;
    font-weight: 700;
    color: var(--bg);
    background: var(--mod);
    flex: none;
  }
  .state.ok {
    background: var(--add);
  }
  .path {
    font-family: var(--mono);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
    flex: 1;
  }
  .label {
    color: var(--fg-dim);
    font-size: 11.5px;
  }
  .file button {
    padding: 1px 8px;
    font-size: 11.5px;
    border-color: var(--border-control);
  }
  .hint {
    margin: 0;
    color: var(--fg-dim);
    font-size: 11.5px;
  }
</style>
