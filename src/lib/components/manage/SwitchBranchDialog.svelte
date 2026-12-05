<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { baseName } from "#lib/paths.ts";
  import { matchesTerms, searchTerms } from "#lib/search.ts";
  import { store } from "#lib/store.svelte.ts";
  import type { BranchRef, Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";

  let { repo, worktree, onclose }: { repo: string; worktree: Worktree; onclose: () => void } = $props();

  let mode = $state<"existing" | "new">("existing");
  let refs = $state.raw<BranchRef[]>([]);
  let filter = $state("");
  let picked = $state<string | null>(null);
  let newName = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let filterInput = $state<HTMLInputElement | null>(null);

  onMount(() => {
    api
      .listBranchRefs(worktree.path)
      .then((r) => (refs = r))
      .catch((e) => (error = String(e)));
    filterInput?.focus();
  });

  // Branches checked out elsewhere can't be used (git allows each branch in one worktree).
  let elsewhere = $derived(
    new Set(
      (store.worktrees[repo] ?? [])
        .filter((w) => w.path !== worktree.path)
        .map((w) => w.branch)
        .filter(Boolean),
    ),
  );
  let choices = $derived.by(() => {
    const terms = searchTerms(filter);
    return refs
      .filter(
        (b) =>
          b.name !== worktree.branch &&
          !elsewhere.has(b.name) &&
          !(b.remote && elsewhere.has(b.name.replace(/^[^/]+\//, ""))),
      )
      .filter((b) => matchesTerms(b.name.toLowerCase(), terms))
      .slice(0, 300);
  });
  let dirty = $derived(store.dirty[worktree.path] ?? 0);
  let canSwitch = $derived(!busy && (mode === "existing" ? !!picked : newName.trim() !== ""));

  async function go() {
    if (!canSwitch) return;
    busy = true;
    error = null;
    try {
      await store.switchBranch(
        repo,
        worktree.path,
        mode === "existing" ? picked : null,
        mode === "new" ? newName.trim() : null,
      );
      onclose();
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<Modal title="Switch branch" width={500} {busy} {onclose}>
  <p class="note">
    Worktree <span class="mono">{baseName(worktree.path)}</span> is on
    <span class="mono">{worktree.branch ?? "a detached HEAD"}</span>.
  </p>
  <div class="seg-choice">
    <label class:on={mode === "existing"}>
      <input type="radio" checked={mode === "existing"} onchange={() => (mode = "existing")} /> Existing branch
    </label>
    <label class:on={mode === "new"}>
      <input type="radio" checked={mode === "new"} onchange={() => (mode = "new")} /> New branch
    </label>
  </div>

  {#if mode === "existing"}
    <div class="field">
      <input
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono"
        placeholder="Filter branches"
        bind:this={filterInput}
        bind:value={filter}
      />
    </div>
    <div class="choices" role="listbox">
      {#each choices as b (b.name)}
        <button
          class="choice"
          class:on={picked === b.name}
          role="option"
          aria-selected={picked === b.name}
          onclick={() => (picked = b.name)}
          ondblclick={() => {
            picked = b.name;
            go();
          }}
        >
          <span class="mono">{b.name}</span>
          {#if b.remote}<span class="tag">remote</span>{/if}
        </button>
      {:else}
        <p class="note pad">{refs.length ? "No branches match." : "Loading…"}</p>
      {/each}
    </div>
  {:else}
    <div class="field">
      New branch from the current commit
      <input
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono"
        placeholder="feature/my-change"
        bind:value={newName}
      />
    </div>
  {/if}

  {#if dirty}
    <div class="warn">
      This worktree has {dirty} uncommitted file{dirty === 1 ? "" : "s"}. They come along to the new branch, unless
      they'd conflict, in which case git refuses the switch.
    </div>
  {/if}
  {#if error}<div class="error">{error}</div>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" disabled={!canSwitch} onclick={go}>{busy ? "Switching…" : "Switch"}</button>
  {/snippet}
</Modal>

<style>
  .choices {
    display: flex;
    flex-direction: column;
    max-height: 260px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 6px;
  }
  .choice {
    justify-content: flex-start;
    gap: 8px;
    border-radius: 0;
    padding: 5px 10px;
    font-size: 12.5px;
    text-align: left;
  }
  .choice.on {
    background: var(--bg-sel);
  }
  .tag {
    font-size: 10px;
    padding: 0 5px;
    border-radius: 3px;
    background: var(--bg-hover);
    color: var(--fg-dim);
  }
  .pad {
    padding: 8px 10px;
  }
</style>
