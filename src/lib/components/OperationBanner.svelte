<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import { mergeFinished, squashStaged } from "#lib/gitRun.svelte.ts";
  import Icon from "./Icon.svelte";
  import RichText from "./RichText.svelte";
  import { code } from "#lib/richText.ts";

  // A rebase or merge in progress in the selected worktree (stopped on
  // conflicts, which are resolved in the user's editor): what it is, the
  // files to resolve, and Continue / Abort (and Skip, for a rebase). Also a
  // squash staged and waiting to be committed, with Commit… / Abort.
  let r = $derived(store.view.rebase);
  let m = $derived(store.view.merge);
  let conflicts = $derived(r?.conflicts ?? m?.conflicts ?? []);
  let unresolved = $derived(conflicts.filter((c) => !c.resolved).length);
  let what = $derived(r ? "rebase" : m?.squash ? "squash" : "merge");
  // A squash with no conflicts left is staged, waiting for its commit message.
  let staged = $derived(!r && !!m?.squash && conflicts.length === 0);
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
      {#if r}
        Rebasing <RichText text={code(r.branch)} /> onto <RichText text={code(r.onto)} />
        {#if r.total}<span class="step">· commit {r.step} of {r.total}</span>{/if}
      {:else if m && staged}
        Squash of <RichText text={code(m.from)} /> into <RichText text={code(m.branch)} /> staged
      {:else if m}
        {m.squash ? "Squashing" : "Merging"} <RichText text={code(m.from)} /> into <RichText text={code(m.branch)} />
      {/if}
    </span>
    <span class="spacer"></span>
    {#if confirmAbort}
      <button
        class="danger"
        disabled={busy}
        onclick={() => run(() => (r ? store.view.rebaseAbort() : store.view.mergeAbort()))}
      >
        Abort {what}
      </button>
      <button disabled={busy} onclick={() => (confirmAbort = false)}>Keep going</button>
    {:else}
      <button
        disabled={busy}
        onclick={() => (confirmAbort = true)}
        title="Undo the whole {what} and put the branch back"
      >
        Abort
      </button>
      {#if r}
        <button
          disabled={busy}
          onclick={() => run(() => store.view.rebaseSkip())}
          title="Drop this commit and carry on"
        >
          Skip
        </button>
      {/if}
      {#if staged && m}
        <button
          class="primary"
          disabled={busy}
          title="Write the commit message and commit the squash"
          onclick={() => squashStaged(store.view.selectedRepo!, store.view.selectedWorktree!, m.from, m.branch)}
        >
          Commit…
        </button>
      {:else}
        <button
          class="primary"
          disabled={busy || unresolved > 0}
          title={unresolved
            ? "Resolve every file first (no conflict markers left)"
            : r
              ? "Stage the resolved files and continue"
              : m?.squash
                ? "Stage the resolved files and write the commit message"
                : "Stage the resolved files and make the merge commit"}
          onclick={() =>
            run(() =>
              r
                ? store.view.rebaseContinue(`rebase:${store.view.selectedWorktree}`)
                : store.view
                    .mergeContinue()
                    .then((d) =>
                      d?.squashed
                        ? squashStaged(d.repo, store.view.selectedWorktree!, d.from, d.into)
                        : d && mergeFinished(d.repo, d.from, d.into, false),
                    ),
            )}
        >
          {busy ? "Working…" : "Continue"}
        </button>
      {/if}
    {/if}
  </div>
  {#if conflicts.length}
    <div class="files">
      {#each conflicts as c (c.path)}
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
      {#if unresolved}{unresolved === 1 ? "1 file still has" : `${unresolved} files still have`} conflicts. Resolve them and
        save.{:else}All conflicts resolved. Continue stages them{r
          ? " and carries on"
          : m?.squash
            ? " and asks for the commit message"
            : " and makes the merge commit"}.{/if}
    </p>
  {:else if staged}
    <p class="hint">
      The squashed changes are staged. Commit them with a message, or Abort to put
      {#if m}<RichText text={code(m.branch)} />{/if} back.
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
