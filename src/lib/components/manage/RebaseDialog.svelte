<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import { GitRun, rebaseWorktree } from "#lib/gitRun.svelte.ts";
  import type { Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import RunProgress from "./RunProgress.svelte";
  import Dropdown, { type DropdownOption } from "../Dropdown.svelte";

  let { repo, worktree, onclose }: { repo: string; worktree: Worktree; onclose: () => void } = $props();

  let names = $state<string[] | null>(null);
  let remotes = $state(new Set<string>());
  let onto = $state("");
  let autostash = $state(true);
  let fetchFirst = $state(true);
  let loadError = $state<string | null>(null);
  const run = new GitRun();
  onDestroy(() => run.dispose());

  onMount(async () => {
    try {
      const [refs, info] = await Promise.all([
        api.listBranchRefs(worktree.path),
        api.getBranchInfo(worktree.path, worktree.branch, null, null),
      ]);
      // Local branches first, then remote, each newest first, as in the other pickers.
      const n = [...refs.filter((r) => !r.remote), ...refs.filter((r) => r.remote)]
        .map((r) => r.name)
        .filter((x) => x !== worktree.branch);
      names = n;
      remotes = new Set(refs.filter((r) => r.remote).map((r) => r.name));
      onto = info.base ?? n.find((x) => x === "origin/main" || x === "main") ?? n[0] ?? "";
    } catch (e) {
      loadError = String(e);
    }
  });

  let dirty = $derived(store.dirty[worktree.path] ?? 0);
  let remoteTarget = $derived(remotes.has(onto));
  let options = $derived<DropdownOption[]>(
    (names ?? []).map((n) => ({ value: n, tags: remotes.has(n) ? ["remote"] : [] })),
  );
  let phase = $derived(run.phase);

  async function go() {
    if (!onto || phase === "running") return;
    const r = await rebaseWorktree(run, { repo, worktree, onto, autostash, fetch: fetchFirst && remoteTarget });
    if (r) onclose();
  }
</script>

<Modal title="Rebase {worktree.branch ?? 'HEAD'}" width={520} busy={phase === "running"} {onclose}>
  <div class="field">
    Onto
    <Dropdown
      {options}
      bind:value={onto}
      label="Onto"
      mono
      filter
      loading={!names}
      disabled={phase === "running"}
      filterPlaceholder="Filter branches"
    />
  </div>
  <div class="opts">
    <label class="check" title="Fetch the remote first so you rebase onto its latest commits">
      <input type="checkbox" bind:checked={fetchFirst} disabled={phase === "running" || !remoteTarget} />
      Fetch first
    </label>
    <label class="check" title="Stash uncommitted changes before rebasing and restore them afterwards">
      <input type="checkbox" bind:checked={autostash} disabled={phase === "running"} />
      <span class="mono">--autostash</span>
    </label>
  </div>
  {#if dirty && !autostash && phase === "ready"}
    <div class="warn">This worktree has uncommitted changes; git won't rebase without --autostash.</div>
  {/if}
  <p class="note">
    If a commit conflicts, the rebase pauses and a banner above the history lists the files to resolve (in
    {store.editorName}), with Continue / Skip / Abort.
  </p>

  <RunProgress {run} doing="Rebasing" failed="Rebase failed" />
  {#if loadError}<div class="error">{loadError}</div>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={phase === "running"}>{phase === "failed" ? "Close" : "Cancel"}</button>
    <button class="primary" disabled={!onto || phase === "running"} onclick={go}>
      {phase === "running" ? "Rebasing…" : phase === "failed" ? "Try again" : "Rebase"}
    </button>
  {/snippet}
</Modal>

<style>
  .opts {
    display: flex;
    gap: 18px;
    flex-wrap: wrap;
  }
</style>
