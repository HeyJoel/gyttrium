<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { baseName } from "#lib/paths.ts";
  import { store } from "#lib/store.svelte.ts";
  import type { BranchRef, Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";

  // `start` preselects where the branch starts (e.g. from a branch's menu);
  // otherwise it starts at the worktree's current commit.
  let {
    repo,
    worktree,
    start = null,
    onclose,
  }: { repo: string; worktree: Worktree; start?: string | null; onclose: () => void } = $props();

  const HEAD = "";
  let name = $state("");
  let from = $state(HEAD);
  let doSwitch = $state(false);
  let refs = $state.raw<BranchRef[]>([]);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let input: HTMLInputElement;

  onMount(() => {
    from = start ?? HEAD;
    requestAnimationFrame(() => input.focus());
    api
      .listBranchRefs(worktree.path)
      .then((r) => (refs = r))
      .catch((e) => (error = String(e)));
  });

  let local = $derived(refs.filter((r) => !r.remote).map((r) => r.name));
  let remote = $derived(refs.filter((r) => r.remote).map((r) => r.name));
  let folder = $derived(baseName(worktree.path));
  let current = $derived(worktree.branch ?? `detached at ${worktree.head?.slice(0, 7) ?? "?"}`);
  let dirty = $derived(store.dirty[worktree.path] ?? 0);
  let ready = $derived(!busy && name.trim() !== "");

  async function create() {
    if (!ready) return;
    busy = true;
    error = null;
    try {
      await store.createBranch(repo, worktree.path, name.trim(), from || null, doSwitch);
      onclose();
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<Modal title="New branch" width={460} {busy} {onclose}>
  <div class="field">
    Name
    <input
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
      type="text"
      class="mono"
      placeholder="feature/my-change"
      bind:this={input}
      bind:value={name}
    />
  </div>
  <div class="field">
    Start from
    <select bind:value={from}>
      <option value={HEAD}>{current} (current commit of {folder})</option>
      {#if start && !refs.some((r) => r.name === start)}<option value={start}>{start}</option>{/if}
      {#if local.length}
        <optgroup label="Local branches">
          {#each local as b (b)}<option value={b}>{b}</option>{/each}
        </optgroup>
      {/if}
      {#if remote.length}
        <optgroup label="Remote branches">
          {#each remote as b (b)}<option value={b}>{b}</option>{/each}
        </optgroup>
      {/if}
    </select>
  </div>
  <label class="check">
    <input type="checkbox" bind:checked={doSwitch} disabled={worktree.bare} />
    Switch <span class="mono">{folder}</span> to it
  </label>
  {#if doSwitch && dirty}
    <div class="warn">
      This worktree has {dirty} uncommitted file{dirty === 1 ? "" : "s"}. They come along to the new branch, unless
      they'd conflict, in which case git refuses the switch.
    </div>
  {/if}
  {#if error}<div class="error">{error}</div>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" disabled={!ready} onclick={create}>{busy ? "Creating…" : "Create branch"}</button>
  {/snippet}
</Modal>
