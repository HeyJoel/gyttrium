<script lang="ts">
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import type { RemoveInfo, Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import ChoiceList from "../ChoiceList.svelte";
  import Section from "../form/Section.svelte";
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

<Modal title="Remove worktree" detail={tildify(worktree.path)} detailMono size="m" {busy} {onclose}>
  {#if missing}
    <p class="note">The folder no longer exists, so this only removes git's record of the worktree.</p>
  {:else}
    <p class="note">Deletes the folder. Its commits are kept: they're in the repository, not the folder.</p>
  {/if}

  {#if info}
    {#if info.locked}
      <Callout kind="warn">
        <span>
          This worktree is <b>locked</b>{info.lockReason ? `: “${info.lockReason}”` : ""}. Locks usually mean something
          (another tool, a removable drive) is relying on it.
        </span>
        <label class="check"><input type="checkbox" bind:checked={overrideLock} /> Remove it anyway</label>
      </Callout>
    {/if}
    {#if info.dirty > 0}
      <Callout kind="danger">
        <span>
          {info.dirty} uncommitted or untracked file{info.dirty === 1 ? "" : "s"} in this worktree will be lost.
        </span>
        <label class="check"><input type="checkbox" bind:checked={discard} /> Discard them</label>
      </Callout>
    {/if}

    {#if info.branch}
      <Section title="Its branch, {info.branch}">
        <ChoiceList
          label="Its branch, {info.branch}"
          choices={info.merged
            ? [
                { value: "none", title: "Keep it", detail: "The branch and its commits stay." },
                { value: "safe", title: "Delete it", detail: "It's merged, so no commits are lost." },
              ]
            : [
                { value: "none", title: "Keep it", detail: "The branch and its commits stay." },
                { value: "safe", title: "Delete it", disabled: "Only for a merged branch, and this one isn't." },
                {
                  value: "force",
                  title: "Delete it anyway",
                  danger: true,
                  detail: "Its unmerged commits are then only in the reflog.",
                },
              ]}
          bind:value={branchAction}
        />
      </Section>
    {/if}
  {:else if !error}
    <p class="note">Checking…</p>
  {/if}
  {#if error}<Callout kind="error">{error}</Callout>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="danger" disabled={!canRemove} onclick={remove}>{busy ? "Removing…" : "Remove worktree"}</button>
  {/snippet}
</Modal>
