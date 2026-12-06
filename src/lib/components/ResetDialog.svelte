<script lang="ts">
  import ChoiceList, { type Choice } from "./ChoiceList.svelte";
  import { api } from "#lib/api.ts";
  import { store, shortSha } from "#lib/store.svelte.ts";
  import type { Commit, ResetInfo } from "#lib/types.ts";
  import { isSubmitKey } from "#lib/dialogKeys.ts";
  import { untrack } from "svelte";

  type Mode = "soft" | "mixed" | "hard";
  let {
    commit,
    name = null,
    initialMode = "mixed",
    onclose,
  }: {
    commit: Pick<Commit, "sha" | "subject">;
    /** What the commit is, for the title (`origin/main`), rather than its short sha. */
    name?: string | null;
    initialMode?: Mode;
    onclose: () => void;
  } = $props();

  let mode = $state<Mode>(untrack(() => initialMode));
  let confirmHard = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let info = $state<ResetInfo | null>(null);

  const wt = store.view.selectedWorktree!;
  const branch = store.view.currentWorktree?.branch ?? "HEAD (detached)";
  $effect(() => {
    api
      .resetInfo(wt, commit.sha)
      .then((i) => (info = i))
      .catch((e) => (error = String(e)));
  });

  const MODES: Choice<Mode>[] = [
    {
      value: "mixed",
      title: "Mixed — keep files, unstage",
      detail:
        "The branch moves back; every change since stays in your files as uncommitted, unstaged work. Best for recomposing commits.",
    },
    {
      value: "soft",
      title: "Soft — keep files, staged",
      detail: "As mixed, but the changes stay staged, ready to commit again.",
    },
    {
      value: "hard",
      danger: true,
      title: "Hard — discard changes",
      detail:
        "Files are reset to this commit. Changes in later commits and all uncommitted edits to tracked files are lost (untracked files are kept).",
    },
  ];

  let canGo = $derived(!busy && !!info && (mode !== "hard" || confirmHard));

  async function go() {
    if (!canGo) return;
    busy = true;
    error = null;
    try {
      await store.view.resetTo(commit.sha, mode);
      onclose();
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }

  function key(e: KeyboardEvent) {
    if (e.key === "Escape" && !busy) onclose();
    else if (isSubmitKey(e)) {
      e.preventDefault();
      go();
    }
  }
</script>

<svelte:window onkeydown={key} />

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && !busy && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Reset branch">
    <div class="title">Reset <b>{branch}</b> to {name ?? shortSha(commit.sha)}</div>
    <div class="subject">{commit.subject}</div>

    {#if info}
      <div class="note">
        {#if info.commits}
          {info.commits} commit{info.commits === 1 ? "" : "s"} after this one will be taken off the branch.
        {:else}
          This is the current commit — only the index{mode === "hard" ? " and working files" : ""} will change.
        {/if}
      </div>
      {#if info.pushedTo.length}
        <div class="warn">
          Some of those commits are already on {info.pushedTo.join(", ")} — you'd need to force-push.
        </div>
      {/if}
    {/if}

    <ChoiceList choices={MODES} bind:value={mode} label="Reset mode" />

    {#if mode === "hard"}
      <label class="confirm">
        <input type="checkbox" bind:checked={confirmHard} />
        I understand these changes will be discarded
      </label>
    {/if}

    {#if error}<div class="error">{error}</div>{/if}

    <div class="actions">
      <span class="hint">Undo with <code>git reset HEAD@&lbrace;1&rbrace;</code></span>
      <button onclick={onclose} disabled={busy}>Cancel</button>
      <button class="primary" class:danger={mode === "hard"} disabled={!canGo} onclick={go}>
        {busy ? "Resetting…" : "Reset"}
      </button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 400;
    background: var(--backdrop);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    width: min(540px, 100%);
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    box-shadow: var(--shadow-pop);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .title {
    font-size: 14px;
  }
  .subject {
    color: var(--fg-dim);
    font-size: 12.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .note {
    font-size: 12.5px;
  }
  .warn {
    font-size: 12px;
    padding: 6px 9px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--mod) 14%, transparent);
    color: var(--mod);
  }
  .confirm {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
    color: var(--del);
  }
  .confirm input {
    margin: 0;
    accent-color: var(--del);
  }
  .error {
    margin: 0;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
  }
  .hint {
    flex: 1;
    font-size: 11.5px;
    color: var(--fg-faint);
  }
  .hint code {
    font-family: var(--mono);
    font-size: 11px;
  }
  .actions button {
    border-color: var(--border-control);
    padding: 4px 14px;
  }
  .primary {
    background: var(--accent);
    color: white;
    border-color: var(--accent) !important;
  }
  .primary.danger {
    background: var(--del);
    border-color: var(--del) !important;
  }
  .primary:disabled {
    opacity: 0.45;
  }
</style>
