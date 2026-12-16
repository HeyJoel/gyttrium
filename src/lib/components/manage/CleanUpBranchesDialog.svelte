<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import type { BranchRef } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import PickCategory from "./PickCategory.svelte";
  import { defaultBase, upstreamName } from "#lib/helpers.ts";
  import { compactDate } from "#lib/historyFormat.ts";
  import { tildify } from "#lib/paths.ts";
  import { onDestroy, untrack } from "svelte";
  import { api } from "#lib/api.ts";

  // Local branches that look finished, in categories to tick, each with a
  // count and its branches on demand (a long-lived clone can have hundreds).
  // Every category is shown, even when empty, so it's clear what was checked.
  // Branches checked out in a worktree are listed but can't be ticked.
  //
  // Gone branches git doesn't count as merged are checked in the background
  // for a squash or rebase merge (all their changes already on the default
  // branch), and move to "Gone and merged" as the answers come in. Only that
  // category starts ticked: a merged branch that's still on its remote may
  // still be in use.
  let { repo, onclose }: { repo: string; onclose: () => void } = $props();

  type Row = { b: BranchRef; worktree: string | null };
  type Category = { id: string; title: string; note: string; rows: Row[] };

  // What the list showed when the dialog opened; it doesn't change underneath.
  const refs = store.view.branchRefs;
  const { name: base, ref: baseRef } = defaultBase(refs);
  const worktrees = untrack(() => store.worktrees[repo]) ?? [];
  const row = (b: BranchRef): Row => ({ b, worktree: worktrees.find((w) => w.branch === b.name)?.path ?? null });
  const local = refs.filter((b) => !b.remote && !b.isDefault).map(row);
  const goneUnmerged = local.filter((r) => r.b.upstreamGone && !r.b.merged);

  /** Squash-merge checks: true (all its changes are on base), false, or null (couldn't tell). */
  let onBase = $state<Record<string, boolean | null>>({});
  let checking = $derived(goneUnmerged.filter((r) => !(r.b.name in onBase)).length);

  let categories = $derived<Category[]>([
    {
      id: "gone-merged",
      title: "Gone and merged",
      note: `Their remote branch was deleted, and everything they change is on ${base} (merged, or squash- or rebase-merged).`,
      rows: local.filter((r) => r.b.upstreamGone && (r.b.merged || onBase[r.b.name] === true)),
    },
    {
      id: "gone-unmerged",
      title: "Gone, not merged",
      note:
        `Their remote branch was deleted, but some of what they change isn't on ${base}: ` +
        "perhaps unfinished work, or changed since it was merged." +
        (checking ? ` Checking ${checking} for squash merges…` : ""),
      rows: goneUnmerged.filter((r) => onBase[r.b.name] !== true),
    },
    {
      id: "merged",
      title: `Merged into ${base}`,
      note: `All their commits are on ${base}, but they're not gone: never pushed, or still on their remote.`,
      // A branch just made from main has main's commit, so git counts it merged; it isn't finished.
      rows: local.filter((r) => !r.b.upstreamGone && r.b.merged && r.b.freshSince === null),
    },
  ]);
  const deletable = (c: Category) => c.rows.filter((r) => !r.worktree);
  const inWorktrees = local.filter(
    (r) => r.worktree && (r.b.upstreamGone || (r.b.merged && r.b.freshSince === null)),
  ).length;

  let picked = $state<Record<string, boolean>>(
    Object.fromEntries(local.filter((r) => !r.worktree && r.b.upstreamGone && r.b.merged).map((r) => [r.b.name, true])),
  );
  /** Branches the user has ticked or unticked, which a check result then leaves alone. */
  const touched = new Set<string>();
  let busy = $state(false);

  // One branch at a time, newest first (the list's order); stops when the dialog closes.
  let closed = false;
  onDestroy(() => (closed = true));
  (async () => {
    for (const r of goneUnmerged) {
      if (closed) return;
      const result = baseRef
        ? await api.changesOnBase(repo, baseRef, `refs/heads/${r.b.name}`).catch(() => null)
        : null;
      if (closed) return;
      onBase[r.b.name] = result;
      if (result && !r.worktree && !touched.has(r.b.name)) picked[r.b.name] = true;
    }
  })();

  let selected = $derived(
    categories.flatMap((c) =>
      deletable(c)
        .filter((r) => picked[r.b.name])
        .map((r) => r.b),
    ),
  );
  let unmerged = $derived(selected.filter((b) => !b.merged && onBase[b.name] !== true));

  const pickedIn = (c: Category) => deletable(c).filter((r) => picked[r.b.name]).length;
  function pick(name: string, on: boolean) {
    touched.add(name);
    picked[name] = on;
  }
  function setCategory(c: Category, on: boolean) {
    for (const r of deletable(c)) pick(r.b.name, on);
  }

  async function run() {
    if (!selected.length) return;
    busy = true;
    await store.view.deleteBranches(repo, selected);
    onclose();
  }
</script>

{#snippet rows(list: Row[])}
  <div class="list-box pick-list" style="--cols: 13px minmax(0, 1fr) 88px 96px">
    <div class="row head" aria-hidden="true">
      <span></span>
      <span>Branch</span>
      <span>Last commit</span>
      <span>Author</span>
    </div>
    {#each list as r (r.b.name)}
      {@const up = r.b.upstreamGone ? upstreamName(r.b) : null}
      <label class="check row" class:off={!!r.worktree} title="{r.b.subject}{up ? `\nWas tracking ${up}` : ''}">
        <input
          type="checkbox"
          disabled={!!r.worktree || busy}
          checked={!r.worktree && !!picked[r.b.name]}
          onchange={(e) => pick(r.b.name, e.currentTarget.checked)}
        />
        <span class="pick-cell">
          <span class="pick-name mono">{r.b.name}</span>
          {#if r.worktree}
            <span class="pick-tag" title="Checked out in {tildify(r.worktree)}: remove the worktree or switch it first">
              in worktree
            </span>
          {/if}
        </span>
        <span class="pick-cell"><span class="pick-detail">{compactDate(r.b.time)}</span></span>
        <span class="pick-cell"><span class="pick-detail">{r.b.author}</span></span>
      </label>
    {/each}
  </div>
{/snippet}

<Modal title="Clean up branches" size="l" {busy} {onclose}>
  {#each categories as c (c.id)}
    <PickCategory
      title={c.title}
      note={c.note}
      total={c.rows.length}
      count={deletable(c).length}
      picked={pickedIn(c)}
      noun={["branch", "branches"]}
      {busy}
      onset={(on) => setCategory(c, on)}
    >
      {@render rows(c.rows)}
    </PickCategory>
  {/each}
  {#if inWorktrees}
    <p class="note">
      {inWorktrees === 1
        ? "1 branch checked out in a worktree is"
        : `${inWorktrees} branches checked out in worktrees are`}
      left alone.
    </p>
  {/if}
  {#if unmerged.length}
    <Callout kind="danger">
      {unmerged.length === 1
        ? `${unmerged[0].name} has work that isn't on ${base}`
        : `${unmerged.length} of the ticked branches have work that isn't on ${base}`}{checking
        ? " (some are still being checked)"
        : ""}. That work is lost if you delete {unmerged.length === 1 ? "it" : "them"}.
    </Callout>
  {/if}

  {#snippet actions()}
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
