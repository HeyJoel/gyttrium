<script lang="ts">
  import ChoiceList, { type Choice } from "./ChoiceList.svelte";
  import { api } from "#lib/api.ts";
  import { store, shortSha } from "#lib/store.svelte.ts";
  import type { Commit, ResetInfo } from "#lib/types.ts";
  import Modal from "./manage/Modal.svelte";
  import Callout from "./form/Callout.svelte";

  let { commit, onclose }: { commit: Commit; onclose: () => void } = $props();

  type Mode = "soft" | "mixed" | "hard";
  let mode = $state<Mode>("mixed");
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
</script>

<Modal title="Reset" detail="{branch} to {shortSha(commit.sha)}" detailMono {busy} {onclose}>
  <div class="subject">{commit.subject}</div>
  {#if info}
    <p class="note">
      {#if info.commits}
        {info.commits} commit{info.commits === 1 ? "" : "s"} after this one will be taken off the branch.
      {:else}
        This is the current commit, so only the index{mode === "hard" ? " and working files" : ""} will change.
      {/if}
    </p>
    {#if info.pushedTo.length}
      <Callout kind="warn">
        Some of those commits are already on {info.pushedTo.join(", ")}, so you'd need to force push afterwards.
      </Callout>
    {/if}
  {/if}
  <ChoiceList choices={MODES} bind:value={mode} label="Reset mode" />
  {#if mode === "hard"}
    <Callout kind="danger">
      <span>Uncommitted changes in this worktree are discarded, and can't be got back.</span>
      <label class="check">
        <input type="checkbox" bind:checked={confirmHard} />
        Discard them
      </label>
    </Callout>
  {/if}
  {#if error}<Callout kind="error">{error}</Callout>{/if}
  {#snippet footer()}Undo with <code>git reset HEAD@&lbrace;1&rbrace;</code>{/snippet}
  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class={mode === "hard" ? "danger" : "primary"} disabled={!canGo} onclick={go}>
      {busy ? "Resetting…" : mode === "hard" ? "Reset and discard" : "Reset"}
    </button>
  {/snippet}
</Modal>

<style>
  .subject {
    color: var(--fg-dim);
    font-size: 12.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
