<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import { GitRun, rebaseWorktree } from "#lib/gitRun.svelte.ts";
  import type { Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import Option from "../form/Option.svelte";
  import Field from "../form/Field.svelte";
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

<Modal title="Rebase" detail={worktree.branch ?? "HEAD"} detailMono size="m" busy={phase === "running"} {onclose}>
  <Field label="Onto">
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
    {#snippet help()}
      If a commit conflicts, the rebase pauses and a banner above the history lists the files to resolve (in
      {store.editorName}), with Continue, Skip and Abort.
    {/snippet}
  </Field>
  <div class="opts">
    <Option
      bind:checked={fetchFirst}
      disabled={phase === "running" || !remoteTarget}
      description="Gets the remote's latest commits before rebasing onto them."
    >
      Fetch first
    </Option>
    <Option
      bind:checked={autostash}
      disabled={phase === "running"}
      description="They're put back afterwards."
      flag="--autostash"
    >
      Stash uncommitted changes first
    </Option>
  </div>
  {#if dirty && !autostash && phase === "ready"}
    <Callout kind="warn">This worktree has uncommitted changes, so git won't rebase without stashing them.</Callout>
  {/if}

  <RunProgress {run} doing="Rebasing" failed="Rebase failed" />
  {#if loadError}<Callout kind="error">{loadError}</Callout>{/if}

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
    flex-direction: column;
    gap: 8px;
  }
</style>
