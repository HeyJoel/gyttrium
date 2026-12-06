<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import type { BranchRef } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import { upstreamName } from "#lib/helpers.ts";
  import { compactDate } from "#lib/historyFormat.ts";
  import { tildify } from "#lib/paths.ts";
  import { untrack } from "svelte";

  // Local branches that look finished, to tick and delete: those whose remote
  // branch was deleted ("gone"), and others already merged into the default
  // branch. Merged gone branches start ticked. Unmerged ones don't: a squash
  // or rebase merge looks unmerged, but so does work in progress. Branches
  // checked out in a worktree are listed but can't be ticked.
  let { repo, onclose }: { repo: string; onclose: () => void } = $props();

  type Row = { b: BranchRef; worktree: string | null };

  // What the list showed when the dialog opened; it doesn't change underneath.
  const refs = store.view.branchRefs;
  const base =
    (refs.find((r) => r.isDefault && !r.remote) ?? refs.find((r) => r.isDefault))?.name ?? "the default branch";
  const worktrees = untrack(() => store.worktrees[repo]) ?? [];
  const row = (b: BranchRef): Row => ({ b, worktree: worktrees.find((w) => w.branch === b.name)?.path ?? null });
  const local = refs.filter((b) => !b.remote && !b.isDefault);
  const gone = local.filter((b) => b.upstreamGone).map(row);
  // A branch just made from main has main's commit, so git counts it merged; it isn't finished.
  const merged = local.filter((b) => !b.upstreamGone && b.merged && b.freshSince === null).map(row);

  let picked = $state<Record<string, boolean>>(
    Object.fromEntries(gone.map((r) => [r.b.name, r.b.merged && !r.worktree])),
  );
  let busy = $state(false);

  let pickable = $derived([...gone, ...merged].filter((r) => !r.worktree));
  let selected = $derived(pickable.filter((r) => picked[r.b.name]).map((r) => r.b));
  let unmerged = $derived(selected.filter((b) => !b.merged));

  async function run() {
    if (!selected.length) return;
    busy = true;
    await store.view.deleteBranches(repo, selected);
    onclose();
  }
</script>

{#snippet rows(list: Row[])}
  <div class="pick-list">
    {#each list as r (r.b.name)}
      {@const up = r.b.upstreamGone ? upstreamName(r.b) : null}
      <label
        class="check"
        class:off={!!r.worktree}
        title="{r.b.subject}\n{r.b.author} · {compactDate(r.b.time)}{up ? `\nWas tracking ${up}` : ''}"
      >
        <input
          type="checkbox"
          disabled={!!r.worktree || busy}
          checked={!r.worktree && !!picked[r.b.name]}
          onchange={(e) => (picked[r.b.name] = e.currentTarget.checked)}
        />
        <span class="pick-name mono">{r.b.name}</span>
        <span class="pick-detail">{compactDate(r.b.time)} · {r.b.author}</span>
        {#if r.worktree}
          <span class="pick-tag" title="Checked out in {tildify(r.worktree)}: remove the worktree or switch it first">
            in worktree
          </span>
        {:else if !r.b.merged}
          <span class="pick-tag" title="Its commits aren't all on {base}. Squash and rebase merges look like this.">
            not merged
          </span>
        {/if}
      </label>
    {/each}
  </div>
{/snippet}

<Modal title="Clean up branches" width={560} {busy} {onclose}>
  {#if !gone.length && !merged.length}
    <p class="note">Nothing to clean up: no local branches are gone or merged into {base}.</p>
  {/if}
  {#if gone.length}
    <p class="note">
      <b>Gone</b>: their remote branch was deleted, usually because they were merged.
    </p>
    {@render rows(gone)}
  {/if}
  {#if merged.length}
    <p class="note"><b>Merged into {base}</b>: all their commits are on {base}.</p>
    {@render rows(merged)}
  {/if}
  {#if unmerged.length}
    <div class="warn danger-text">
      {unmerged.length === 1 ? `${unmerged[0].name} isn't` : `${unmerged.length} of these aren't`} merged into {base}.
      If {unmerged.length === 1 ? "it was" : "they were"} squash- or rebase-merged that's expected; otherwise, commits only
      on {unmerged.length === 1 ? "it" : "them"} won't be on any branch.
    </div>
  {/if}

  {#snippet actions()}
    {#if pickable.length > 1}
      <button
        disabled={busy}
        onclick={() => (picked = Object.fromEntries(pickable.map((r) => [r.b.name, selected.length === 0])))}
      >
        {selected.length ? "Select none" : "Select all"}
      </button>
    {/if}
    <span style="flex:1"></span>
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="danger" disabled={!selected.length || busy} onclick={run}>
      {busy
        ? "Deleting…"
        : selected.length === 1
          ? "Delete 1 branch"
          : selected.length
            ? `Delete ${selected.length} branches`
            : "Delete branches"}
    </button>
  {/snippet}
</Modal>
