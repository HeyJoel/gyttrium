<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import { defaultBase } from "#lib/helpers.ts";
  import { GitRun, mergeBranch } from "#lib/gitRun.svelte.ts";
  import type { MergeMode, MergePreview } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import RunProgress from "./RunProgress.svelte";
  import Dropdown, { type DropdownOption } from "../Dropdown.svelte";
  import ChoiceList, { type Choice } from "../ChoiceList.svelte";

  // Merge one branch into another. `into` must be a local branch; it's
  // merged in its worktree, or with none only fast-forwarded. Conflicts stop
  // the merge (`promptConflicts`, then the banner), as a rebase's do.
  let {
    repo,
    into: initialInto = null,
    from: initialFrom = null,
    onclose,
  }: { repo: string; into?: string | null; from?: string | null; onclose: () => void } = $props();

  let locals = $state<string[] | null>(null);
  let all = $state<string[]>([]);
  let remotes = $state(new Set<string>());
  let into = $state("");
  let from = $state("");
  let mode = $state<MergeMode>("ff");
  let fetchFirst = $state(true);
  let stash = $state(true);
  let deleteAfter = $state(false);
  let preview = $state<MergePreview | null>(null);
  let previewError = $state<string | null>(null);
  const run = new GitRun();
  onDestroy(() => run.dispose());

  onMount(async () => {
    try {
      const refs = await api.listBranchRefs(repo);
      locals = refs.filter((r) => !r.remote).map((r) => r.name);
      all = [...locals, ...refs.filter((r) => r.remote).map((r) => r.name)];
      remotes = new Set(refs.filter((r) => r.remote).map((r) => r.name));
      into = initialInto ?? store.view.currentWorktree?.branch ?? locals[0] ?? "";
      // By default, bring in the default branch (its remote copy if there is one: origin/main into main).
      const base = defaultBase(refs);
      const baseName = base.ref?.replace(/^refs\/(heads|remotes)\//, "") ?? base.name;
      from = initialFrom ?? (baseName !== into ? baseName : (all.find((b) => b !== into) ?? ""));
    } catch (e) {
      previewError = String(e);
    }
  });

  // What it would do, read again whenever either side changes.
  $effect(() => {
    const [i, f] = [into, from];
    preview = null;
    previewError = null;
    if (!i || !f || i === f) return;
    api
      .mergePreview(repo, i, f)
      .then((p) => i === into && f === from && (preview = p))
      .catch((e) => i === into && f === from && (previewError = String(e)));
  });

  const n = (k: number) => `${k} commit${k === 1 ? "" : "s"}`;
  let intoOptions = $derived<DropdownOption[]>((locals ?? []).map((b) => ({ value: b })));
  let fromOptions = $derived<DropdownOption[]>(
    all.map((b) => ({ value: b, tags: remotes.has(b) ? ["remote"] : [], disabled: b === into })),
  );
  let dirty = $derived(!!preview?.dirty);
  // A local branch not checked out anywhere, merged (not squashed: its commits wouldn't be in the target).
  let canDelete = $derived(!!preview && !remotes.has(from) && !preview.fromWorktree && mode !== "squash");
  let canFf = $derived(!!preview && preview.own === 0);
  let summary = $derived(
    !preview
      ? null
      : preview.incoming === 0
        ? `${into} already has everything in ${from}.`
        : `${from} has ${n(preview.incoming)} that ${into} doesn't` +
          (canFf ? `, so ${into} can fast-forward.` : `, and ${into} has ${n(preview.own)} of its own.`),
  );
  // Without a worktree there's nowhere to merge, so only a fast-forward.
  let noWorktree = $derived(!!preview && !preview.worktree);
  let blocked = $derived(
    !preview || preview.incoming === 0
      ? true
      : noWorktree && !canFf
        ? `${into} isn't checked out in a worktree, so it can only be fast-forwarded, and it has commits of its own. Open it in a worktree to merge.`
        : false,
  );
  // "ff" is git's default: a fast-forward when it can, else a merge commit. "no-ff" is
  // only worth offering when it differs, i.e. when a fast-forward is possible.
  let choices = $derived<Choice<MergeMode>[]>([
    ...(canFf
      ? [
          { value: "ff" as const, title: "Fast-forward", detail: `Move ${into} to ${from}.` },
          {
            value: "no-ff" as const,
            title: "Merge commit",
            detail: `Create a merge commit, even though ${into} could fast-forward.`,
          },
        ]
      : [{ value: "ff" as const, title: "Merge commit", detail: `Merge ${from} into ${into} with a merge commit.` }]),
    {
      value: "squash",
      title: "Squash",
      detail: `Stage ${from}'s changes on ${into} as one commit, for you to commit.`,
    },
  ]);
  $effect(() => {
    if (!canFf && mode === "no-ff") mode = "ff";
  });
  $effect(() => {
    if (noWorktree) mode = "ff";
  });

  async function go() {
    if (blocked || !preview || run.phase === "running") return;
    const r = await mergeBranch(run, {
      repo,
      into,
      from,
      worktree: preview.worktree,
      mode,
      autostash: dirty && stash,
      fetch: fetchFirst && remotes.has(from),
      deleteAfter: canDelete && deleteAfter,
    });
    if (r) onclose();
  }
</script>

<Modal title="Merge" width={540} busy={run.phase === "running"} {onclose}>
  <div class="field">
    Merge
    <Dropdown
      options={fromOptions}
      bind:value={from}
      label="Branch to merge"
      mono
      filter
      loading={!locals}
      disabled={run.phase === "running"}
      filterPlaceholder="Filter branches"
    />
  </div>
  <div class="field">
    Into
    <Dropdown
      options={intoOptions}
      bind:value={into}
      label="Branch to merge into"
      mono
      filter
      loading={!locals}
      disabled={run.phase === "running"}
      filterPlaceholder="Filter branches"
    />
  </div>
  {#if summary}<p class="summary">{summary}</p>{/if}
  {#if typeof blocked === "string"}
    <div class="warn">{blocked}</div>
  {:else if preview && preview.incoming && noWorktree}
    <p class="note">{into} isn't checked out in a worktree, so it's fast-forwarded without one.</p>
  {:else if preview && preview.incoming}
    <ChoiceList {choices} bind:value={mode} label="How to merge" />
  {/if}
  <div class="opts">
    {#if remotes.has(from)}
      <label class="check" title="Fetch {from.split('/')[0]} first, so you merge its latest commits">
        <input type="checkbox" bind:checked={fetchFirst} disabled={run.phase === "running"} />
        Fetch first
      </label>
    {/if}
    {#if dirty && !noWorktree}
      <label class="check" title="Stash {into}'s uncommitted changes, merge, then restore them">
        <input type="checkbox" bind:checked={stash} disabled={run.phase === "running"} />
        Stash uncommitted changes first
      </label>
    {/if}
    {#if canDelete && preview?.incoming}
      <label class="check" title="Delete {from} once it's merged (after Continue, if there are conflicts)">
        <input type="checkbox" bind:checked={deleteAfter} disabled={run.phase === "running"} />
        Delete {from} after merging
      </label>
    {/if}
  </div>
  {#if previewError}<div class="error">{previewError}</div>{/if}

  <RunProgress {run} doing="Merging" failed="Merge failed" />

  {#snippet actions()}
    <button onclick={onclose} disabled={run.phase === "running"}>{run.phase === "failed" ? "Close" : "Cancel"}</button>
    <button class="primary" disabled={!!blocked || run.phase === "running"} onclick={go}>
      {run.phase === "running" ? "Merging…" : run.phase === "failed" ? "Try again" : "Merge"}
    </button>
  {/snippet}
</Modal>

<style>
  .summary {
    margin: 0;
  }
  .opts {
    display: flex;
    gap: 18px;
    flex-wrap: wrap;
  }
  .opts:empty {
    display: none;
  }
</style>
