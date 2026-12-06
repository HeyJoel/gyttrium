<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import type { Worktree } from "#lib/types.ts";
  import Icon from "./Icon.svelte";
  import RebaseDialog from "./manage/RebaseDialog.svelte";
  import ResetDialog from "./ResetDialog.svelte";

  // Pulls (fast-forward only) the selected worktree's branch, like Push: not
  // a branch being viewed without a worktree. The view knows the branch's
  // upstream, so the button is greyed out, saying why, when a pull can't work.
  // When the branch has diverged and the git config pulls by rebasing, it
  // opens the Rebase dialog instead.
  let status = $derived(store.view.pullStatus);
  let key = $derived(store.view.selectedWorktree ? `pull:${store.view.selectedWorktree}` : null);
  let pulling = $derived(!!key && !!store.busy[key]);
  let byRebase = $derived(!status.blocked && !!status.rebaseOnto);

  let title = $derived(
    pulling
      ? `Pulling ${status.branch}… click to cancel`
      : status.blocked
        ? `Can't pull: ${status.blocked}`
        : `Pull ${status.branch} ${byRebase ? "by rebasing" : "(fast-forward only)"}` +
          (status.detail ? `\n${status.detail}` : ""),
  );

  let rebasing = $state<{ repo: string; worktree: Worktree; onto: string; since: string | null } | null>(null);
  let resetting = $state<{ name: string; sha: string; subject: string } | null>(null);

  /** Open the Rebase dialog onto the branch's upstream (when they've diverged); the header menu calls this. */
  export function rebase() {
    const repo = store.view.selectedRepo;
    const wt = store.view.currentWorktree;
    if (repo && wt && status.rebaseOnto)
      rebasing = { repo, worktree: wt, onto: status.rebaseOnto, since: status.rebaseSince ?? null };
  }

  /** Open the Reset dialog to the upstream (when it was rewritten under the branch); the header menu calls this. */
  export function reset() {
    if (status.resetTo) resetting = status.resetTo;
  }

  /** Pull, or cancel a pull under way. */
  function pull() {
    const repo = store.view.selectedRepo;
    const wt = store.view.selectedWorktree;
    if (pulling && key) store.cancelNetwork(key);
    else if (byRebase) rebase();
    else if (repo && wt && status.branch && !status.blocked) store.pullWorktree(repo, wt, status.branch);
  }
</script>

<!-- The header's Pull button (History and Files), beside Push. -->
<button {title} disabled={!pulling && !!status.blocked} onclick={pull}>
  <span class="icon" class:pulse={pulling}><Icon name="download" /></span>
</button>

{#if rebasing}
  <RebaseDialog
    repo={rebasing.repo}
    worktree={rebasing.worktree}
    initialOnto={rebasing.onto}
    since={rebasing.since}
    onclose={() => (rebasing = null)}
  />
{/if}
{#if resetting}
  <!-- Hard: the commits it drops are the upstream's old version (the dialog still asks to confirm). -->
  <ResetDialog commit={resetting} name={resetting.name} initialMode="hard" onclose={() => (resetting = null)} />
{/if}

<style>
  .icon {
    display: inline-flex;
  }
  .pulse {
    animation: pulse 0.9s ease-in-out infinite alternate;
  }
  @keyframes pulse {
    from {
      opacity: 1;
    }
    to {
      opacity: 0.35;
    }
  }
</style>
