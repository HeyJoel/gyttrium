<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import { defaultBase } from "#lib/helpers.ts";
  import { GitRun, mergeBranch } from "#lib/gitRun.svelte.ts";
  import type { MergeMode, MergePreview } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import Route from "../form/Route.svelte";
  import Option from "../form/Option.svelte";
  import RunProgress from "./RunProgress.svelte";
  import Dropdown, { type DropdownOption } from "../Dropdown.svelte";
  import ChoiceList, { type Choice } from "../ChoiceList.svelte";
  import RichText from "../RichText.svelte";
  import { code, msg } from "#lib/richText.ts";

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
  let canFf = $derived(!!preview && preview.own === 0);
  let summary = $derived(
    !preview
      ? null
      : preview.incoming === 0
        ? msg`${code(into)} already has everything in ${code(from)}.`
        : msg`${code(from)} has ${n(preview.incoming)} that ${code(into)} doesn't${
            canFf
              ? msg`, so ${code(into)} can fast-forward.`
              : msg`, and ${code(into)} has ${n(preview.own)} of its own.`
          }`,
  );
  // Without a worktree there's nowhere to merge, so only a fast-forward.
  let noWorktree = $derived(!!preview && !preview.worktree);
  // Why it can't merge, when that needs saying (with nothing to merge, the summary says so).
  let blockedWhy = $derived(
    preview && preview.incoming && noWorktree && !canFf
      ? msg`${code(into)} isn't checked out in a worktree, so it can only be fast-forwarded, and it has commits of its own. Open it in a worktree to merge.`
      : null,
  );
  let blocked = $derived(!preview || preview.incoming === 0 || !!blockedWhy);
  // "ff" is git's default: a fast-forward when it can, else a merge commit. "no-ff" is
  // only worth offering when it differs, i.e. when a fast-forward is possible.
  let choices = $derived<Choice<MergeMode>[]>([
    ...(canFf
      ? [
          { value: "ff" as const, title: "Fast-forward", detail: msg`Move ${code(into)} to ${code(from)}.` },
          {
            value: "no-ff" as const,
            title: "Merge commit",
            detail: msg`Create a merge commit, even though ${code(into)} could fast-forward.`,
          },
        ]
      : [
          {
            value: "ff" as const,
            title: "Merge commit",
            detail: msg`Merge ${code(from)} into ${code(into)} with a merge commit.`,
          },
        ]),
    {
      value: "squash",
      title: "Squash",
      detail: msg`Combine ${code(from)}'s changes into one new commit on ${code(into)}. You write its message.`,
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
    });
    if (r) onclose();
  }
</script>

<Modal title="Merge" size="m" busy={run.phase === "running"} {onclose}>
  <Route from={fromPicker} to={intoPicker} label="Merge {from} into {into}" />
  {#if summary}<p class="summary"><RichText text={summary} /></p>{/if}
  {#if blockedWhy}
    <Callout kind="warn"><RichText text={blockedWhy} /></Callout>
  {:else if preview && preview.incoming && noWorktree}
    <p class="note">
      <RichText text={msg`${code(into)} isn't checked out in a worktree, so it's fast-forwarded without one.`} />
    </p>
  {:else if preview && preview.incoming}
    <ChoiceList {choices} bind:value={mode} label="How to merge" />
  {/if}
  <div class="opts">
    {#if remotes.has(from)}
      <Option
        bind:checked={fetchFirst}
        disabled={run.phase === "running"}
        description="Gets {from.split('/')[0]}'s latest commits before merging."
      >
        Fetch first
      </Option>
    {/if}
    {#if dirty && !noWorktree}
      <Option bind:checked={stash} disabled={run.phase === "running"} description="They're put back afterwards.">
        Stash uncommitted changes first
      </Option>
    {/if}
  </div>
  {#if previewError}<Callout kind="error">{previewError}</Callout>{/if}

  <RunProgress {run} doing="Merging" failed="Merge failed" />

  {#snippet actions()}
    <button onclick={onclose} disabled={run.phase === "running"}>{run.phase === "failed" ? "Close" : "Cancel"}</button>
    <button class="primary" disabled={blocked || run.phase === "running"} onclick={go}>
      {run.phase === "running" ? "Merging…" : run.phase === "failed" ? "Try again" : "Merge"}
    </button>
  {/snippet}
</Modal>

{#snippet fromPicker()}
  <Dropdown
    options={fromOptions}
    bind:value={from}
    label="Branch to merge"
    mono
    filter
    loading={!locals}
    disabled={run.phase === "running"}
    filterPlaceholder="Filter branches"
    inline
  />
{/snippet}
{#snippet intoPicker()}
  <Dropdown
    options={intoOptions}
    bind:value={into}
    label="Branch to merge into"
    mono
    filter
    loading={!locals}
    disabled={run.phase === "running"}
    filterPlaceholder="Filter branches"
    inline
  />
{/snippet}

<style>
  .summary {
    margin: 0;
  }
  .opts {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .opts:empty {
    display: none;
  }
</style>
