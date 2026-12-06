<script lang="ts">
  import RichText from "../RichText.svelte";
  import { code } from "#lib/richText.ts";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import type { RemoveInfo, Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Dropdown from "../Dropdown.svelte";
  import { tildify } from "#lib/paths.ts";

  let { repo, worktree, onclose }: { repo: string; worktree: Worktree; onclose: () => void } = $props();

  let info = $state<RemoveInfo | null>(null);
  let discard = $state(false);
  let overrideLock = $state(false);
  let branchAction = $state<"none" | "safe" | "force">("none");
  let busy = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    api
      .worktreeRemoveInfo(repo, worktree.path)
      .then((i) => (info = i))
      .catch((e) => (error = String(e)));
  });

  let missing = $derived(worktree.prunable);
  let needsForce = $derived(!!info && (info.dirty > 0 || info.locked));
  let canRemove = $derived(!!info && !busy && (info.dirty === 0 || discard) && (!info.locked || overrideLock));

  async function remove() {
    if (!canRemove) return;
    busy = true;
    error = null;
    try {
      await api.removeWorktree(repo, worktree.path, needsForce, branchAction);
      await store.worktreesChanged(repo);
      store.showToast("Worktree removed");
      onclose();
    } catch (e) {
      error = String(e);
      busy = false;
      // The worktree may be gone even if deleting the branch failed.
      store.worktreesChanged(repo);
    }
  }
</script>

<Modal title="Remove worktree" width={520} {busy} {onclose}>
  <p class="note">
    <b>{worktree.branch ?? "detached HEAD"}</b><br />
    <span class="mono">{tildify(worktree.path)}</span>
  </p>

  {#if missing}
    <p class="note">The folder no longer exists; this just removes git's record of the worktree.</p>
  {:else}
    <p class="note">Deletes the worktree folder. Commits are kept — they live in the repository.</p>
  {/if}

  {#if info}
    {#if info.locked}
      <div class="warn">
        This worktree is <b>locked</b>{info.lockReason ? `: “${info.lockReason}”` : ""}. Locks usually mean something
        (another tool, a removable drive) is relying on it.
      </div>
      <label class="check"><input type="checkbox" bind:checked={overrideLock} /> Remove it anyway</label>
    {/if}
    {#if info.dirty > 0}
      <div class="warn danger-text">
        {info.dirty} uncommitted or untracked file{info.dirty === 1 ? "" : "s"} in this worktree will be lost.
      </div>
      <label class="check"><input type="checkbox" bind:checked={discard} /> Discard those changes</label>
    {/if}

    {#if info.branch}
      <div class="field">
        <span>Branch <RichText text={code(info.branch)} /></span>
        <Dropdown
          label="Branch {info.branch}"
          options={[
            { value: "none", label: "Keep the branch" },
            {
              value: "safe",
              label: "Delete the branch",
              disabled: !info.merged,
              tags: info.merged ? [] : ["not merged"],
            },
            { value: "force", label: "Delete the branch even if unmerged" },
          ]}
          bind:value={branchAction}
        />
      </div>
      {#if branchAction === "force" && !info.merged}
        <div class="warn danger-text">
          This branch has commits that aren't merged; they'll only be reachable via the reflog.
        </div>
      {/if}
    {/if}
  {:else if !error}
    <p class="note">Checking…</p>
  {/if}
  {#if error}<div class="error">{error}</div>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="danger" disabled={!canRemove} onclick={remove}>{busy ? "Removing…" : "Remove worktree"}</button>
  {/snippet}
</Modal>
