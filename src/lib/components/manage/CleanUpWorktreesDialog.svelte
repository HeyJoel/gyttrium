<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import type { Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import PickCategory from "./PickCategory.svelte";
  import { compactDate } from "#lib/historyFormat.ts";
  import { tildify } from "#lib/paths.ts";
  import { errMsg } from "#lib/helpers.ts";
  import { onDestroy, untrack } from "svelte";
  import { api } from "#lib/api.ts";

  // Linked worktrees that look left over, in categories to tick, like
  // CleanUpBranchesDialog. Each worktree is in the first category it fits:
  // missing (folder gone), then in the temp folder, then detached elsewhere.
  //
  // Worktrees with uncommitted changes or a lock are listed but can't be
  // ticked; git would refuse them anyway, as nothing here is forced. Branches
  // are kept. A detached worktree's commit that no branch or tag has would be
  // lost, so those are never ticked for you and warned about if you tick them.
  let { repo, onclose }: { repo: string; onclose: () => void } = $props();

  type Info = { dirty: number; at: number | null; onRef: boolean | null };
  type Category = { id: string; title: string; note: string; rows: Worktree[]; ticked: (w: Worktree) => boolean };

  /** Changed within this long counts as maybe still in use: not ticked for you. */
  const QUIET_SECS = 3600;

  // What the list showed when the dialog opened; it doesn't change underneath.
  const worktrees = (untrack(() => store.worktrees[repo]) ?? []).filter((w) => !w.isMain && !w.bare);
  const missing = worktrees.filter((w) => w.prunable);
  const temporary = worktrees.filter((w) => !w.prunable && w.temporary);
  const detached = worktrees.filter((w) => !w.prunable && !w.temporary && w.detached);
  const candidates = [...missing, ...temporary, ...detached];

  let info = $state<Record<string, Info>>({});
  const safeCommit = (w: Worktree) => !w.detached || info[w.path]?.onRef === true;
  const quiet = (w: Worktree) => (info[w.path]?.at ?? 0) < Date.now() / 1000 - QUIET_SECS;

  const categories: Category[] = [
    {
      id: "missing",
      title: "Missing",
      note: "Their folder no longer exists (the temp folder is emptied on restart). Removing them clears git's record of them.",
      rows: missing,
      ticked: safeCommit,
    },
    {
      id: "temporary",
      title: "In the temp folder",
      note: "Checked out in the system's temp folder, usually by a tool. Ones changed in the last hour start unticked, in case something is still using them.",
      rows: temporary,
      ticked: (w) => safeCommit(w) && quiet(w),
    },
    {
      id: "detached",
      title: "Detached",
      note: "Not on a branch, and somewhere you chose. You may be using these on purpose, so none start ticked.",
      rows: detached,
      ticked: () => false,
    },
  ];

  /** Why a worktree can't be ticked, or null; undefined while it's being checked. */
  function blocked(w: Worktree): string | null | undefined {
    if (w.locked) return w.lockReason ? `Locked: ${w.lockReason}` : "Locked";
    const i = info[w.path];
    if (!i) return undefined;
    if (i.dirty) return `${i.dirty} uncommitted change${i.dirty === 1 ? "" : "s"}`;
    return null;
  }
  const removable = (c: Category) => c.rows.filter((w) => blocked(w) === null);

  let picked = $state<Record<string, boolean>>({});
  const touched = new Set<string>();
  let busy = $state(false);

  // Check each worktree's changes, last activity and (if detached) whether
  // its commit is safe elsewhere; tick it once known, if its category says so.
  let closed = false;
  onDestroy(() => (closed = true));
  for (const c of categories) {
    for (const w of c.rows) {
      (async () => {
        const [dirty, onRef] = await Promise.all([
          w.prunable ? 0 : store.recount(w.path),
          w.detached && w.head ? api.commitOnARef(repo, w.head).catch(() => null) : true,
        ]);
        if (closed) return;
        info[w.path] = { dirty, at: store.activity[w.path] ?? null, onRef };
        if (!touched.has(w.path) && blocked(w) === null && c.ticked(w)) picked[w.path] = true;
      })();
    }
  }
  let checking = $derived(candidates.filter((w) => !w.locked && !info[w.path]).length);

  let selected = $derived(categories.flatMap((c) => removable(c).filter((w) => picked[w.path])));
  let loose = $derived(selected.filter((w) => info[w.path]?.onRef === false));

  const pickedIn = (c: Category) => removable(c).filter((w) => picked[w.path]).length;
  function pick(path: string, on: boolean) {
    touched.add(path);
    picked[path] = on;
  }
  function setCategory(c: Category, on: boolean) {
    for (const w of removable(c)) pick(w.path, on);
  }

  const name = (w: Worktree) => w.branch ?? `detached @ ${w.head?.slice(0, 7) ?? "?"}`;

  async function run() {
    if (!selected.length) return;
    busy = true;
    try {
      const n = await api.cleanUpWorktrees(
        repo,
        selected.map((w) => w.path),
      );
      store.showToast(`Removed ${n} worktree${n === 1 ? "" : "s"}`);
    } catch (e) {
      store.showToast(errMsg(e), 8000);
    }
    await store.worktreesChanged(repo);
    onclose();
  }
</script>

{#snippet rows(list: Worktree[])}
  <div class="list-box pick-list" style="--cols: 13px minmax(0, 1fr) minmax(0, 1.2fr) 72px">
    <div class="row head" aria-hidden="true">
      <span></span>
      <span>Worktree</span>
      <span>Folder</span>
      <span>Last change</span>
    </div>
    {#each list as w (w.path)}
      {@const why = blocked(w)}
      {@const i = info[w.path]}
      <label class="check row" class:off={why !== null} title={tildify(w.path)}>
        <input
          type="checkbox"
          disabled={why !== null || busy}
          checked={why === null && !!picked[w.path]}
          onchange={(e) => pick(w.path, e.currentTarget.checked)}
        />
        <span class="pick-cell">
          <span class="pick-name mono">{name(w)}</span>
          {#if why}
            <span class="pick-tag" title="{why}: left alone">{w.locked ? "locked" : "changes"}</span>
          {:else if i?.onRef === false}
            <span class="pick-tag" title="No branch or tag has its commit, so removing it loses that commit">
              loose commit
            </span>
          {/if}
        </span>
        <span class="pick-cell"><span class="pick-detail mono">{tildify(w.path)}</span></span>
        <span class="pick-cell">
          <span class="pick-detail">{why === undefined ? "…" : i?.at ? compactDate(i.at) : "—"}</span>
        </span>
      </label>
    {/each}
  </div>
{/snippet}

<Modal title="Clean up worktrees" size="l" {busy} {onclose}>
  {#each categories as c (c.id)}
    <PickCategory
      title={c.title}
      note={c.note}
      total={c.rows.length}
      count={removable(c).length}
      picked={pickedIn(c)}
      noun={["worktree", "worktrees"]}
      {busy}
      onset={(on) => setCategory(c, on)}
    >
      {@render rows(c.rows)}
    </PickCategory>
  {/each}
  <p class="note">
    {checking ? `Checking ${checking} for changes… ` : ""}Worktrees with uncommitted changes or a lock are left alone,
    and branches are kept.
  </p>
  {#if loose.length}
    <Callout kind="danger">
      {loose.length === 1
        ? `${name(loose[0])} is on a commit`
        : `${loose.length} of the ticked worktrees are on commits`} that no branch or tag has. Git deletes {loose.length ===
      1
        ? "it"
        : "them"} in time if you remove {loose.length === 1 ? "the worktree" : "them"}.
    </Callout>
  {/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="danger" disabled={!selected.length || busy} onclick={run}>
      {busy
        ? "Removing…"
        : selected.length === 1
          ? "Remove 1 worktree"
          : selected.length
            ? `Remove ${selected.length} worktrees`
            : "Remove worktrees"}
    </button>
  {/snippet}
</Modal>
