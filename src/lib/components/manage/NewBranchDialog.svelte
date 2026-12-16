<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { baseName } from "#lib/paths.ts";
  import { store } from "#lib/store.svelte.ts";
  import type { BranchRef, Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import Option from "../form/Option.svelte";
  import Field from "../form/Field.svelte";
  import Dropdown, { type DropdownOption } from "../Dropdown.svelte";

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

  let folder = $derived(baseName(worktree.path));
  let current = $derived(worktree.branch ?? `detached at ${worktree.head?.slice(0, 7) ?? "?"}`);
  // The worktree's current commit first, then local branches, then remote.
  let options = $derived<DropdownOption[]>([
    { value: HEAD, label: `${current} (current commit of ${folder})` },
    ...(start && !refs.some((r) => r.name === start) ? [{ value: start }] : []),
    ...refs.filter((r) => !r.remote).map((r) => ({ value: r.name })),
    ...refs.filter((r) => r.remote).map((r) => ({ value: r.name, tags: ["remote"] })),
  ]);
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

<Modal title="New branch" size="s" {busy} {onclose}>
  <Field label="Name">
    <input
      aria-label="Branch name"
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
      type="text"
      class="text-field mono"
      placeholder="feature/my-change"
      bind:this={input}
      bind:value={name}
    />
  </Field>
  <Field label="Start from">
    <Dropdown {options} bind:value={from} label="Start from" mono filter filterPlaceholder="Filter branches" />
  </Field>
  <Option bind:checked={doSwitch} disabled={worktree.bare}>Switch <span class="mono">{folder}</span> to it</Option>
  {#if doSwitch && dirty}
    <Callout kind="warn">
      This worktree has {dirty} uncommitted file{dirty === 1 ? "" : "s"}. They come along to the new branch, unless
      they'd conflict, in which case git refuses the switch.
    </Callout>
  {/if}
  {#if error}<Callout kind="error">{error}</Callout>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" disabled={!ready} onclick={create}>{busy ? "Creating…" : "Create branch"}</button>
  {/snippet}
</Modal>
