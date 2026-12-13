<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { baseName } from "#lib/paths.ts";
  import { store } from "#lib/store.svelte.ts";
  import type { BranchRef, Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Dropdown, { type DropdownOption } from "../Dropdown.svelte";

  let { repo, worktree, onclose }: { repo: string; worktree: Worktree; onclose: () => void } = $props();

  let mode = $state<"existing" | "new">("existing");
  let refs = $state.raw<BranchRef[]>([]);
  let loading = $state(true);
  let picked = $state<string | undefined>(undefined);
  let newName = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let nameInput = $state<HTMLInputElement | null>(null);

  onMount(() => {
    api
      .listBranchRefs(worktree.path)
      .then((r) => (refs = r))
      .catch((e) => (error = String(e)))
      .finally(() => (loading = false));
  });

  $effect(() => {
    if (mode === "new") nameInput?.focus();
  });

  // Branches checked out in another worktree stay listed but can't be picked
  // (git allows each branch in one worktree), so it's clear why. A remote
  // branch counts as in use when its local namesake is, since switching to it
  // would check that out. The current branch is listed but can't be picked.
  let elsewhere = $derived(
    new Set(
      (store.worktrees[repo] ?? [])
        .filter((w) => w.path !== worktree.path)
        .map((w) => w.branch)
        .filter(Boolean),
    ),
  );
  let options = $derived<DropdownOption[]>(
    [...refs.filter((r) => !r.remote), ...refs.filter((r) => r.remote)].map((r) => {
      const current = !r.remote && r.name === worktree.branch;
      const used = elsewhere.has(r.name) || (r.remote && elsewhere.has(r.name.replace(/^[^/]+\//, "")));
      return {
        value: r.name,
        tags: [...(r.remote ? ["remote"] : []), ...(current ? ["current"] : used ? ["in worktree"] : [])],
        disabled: current || used,
      };
    }),
  );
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
        mode === "existing" ? (picked ?? null) : null,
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
      Branch
      <Dropdown
        {options}
        bind:value={picked}
        label="Branch"
        placeholder="Choose a branch…"
        mono
        filter
        filterPlaceholder="Filter branches"
        {loading}
        autofocus
      />
    </div>
  {:else}
    <div class="field">
      New branch from the current commit
      <input
        aria-label="New branch from the current commit"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono"
        placeholder="feature/my-change"
        bind:this={nameInput}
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
  {#if error}<div class="error">Error: {error}</div>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" disabled={!canSwitch} onclick={go}>{busy ? "Switching…" : "Switch"}</button>
  {/snippet}
</Modal>
