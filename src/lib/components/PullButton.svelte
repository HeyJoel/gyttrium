<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import Icon from "./Icon.svelte";

  // Pulls the selected worktree's branch, like Push: not a branch being
  // viewed without a worktree. The view knows the branch's upstream, so the
  // button is greyed out, saying why, when there's nothing to pull from. A
  // fast-forward happens at once; otherwise the Pull dialog asks how (store.pull).
  let status = $derived(store.view.pullStatus);
  let key = $derived(store.view.selectedWorktree ? `pull:${store.view.selectedWorktree}` : null);
  let pulling = $derived(!!key && !!store.busy[key]);

  let title = $derived(
    pulling
      ? `Pulling ${status.branch}… click to cancel`
      : status.blocked
        ? `Can't pull: ${status.blocked}`
        : `Pull ${status.branch}${status.choose ? "…" : " (fast-forward)"}` +
          (status.detail ? `\n${status.detail}` : ""),
  );

  /** Pull, or cancel a pull under way. */
  function pull() {
    const repo = store.view.selectedRepo;
    const wt = store.view.selectedWorktree;
    if (pulling && key) store.cancelNetwork(key);
    else if (repo && wt && status.branch && !status.blocked) store.pull(repo, wt, status.branch);
  }
</script>

<!-- The header's Pull button (History and Files), beside Push. -->
<button {title} disabled={!pulling && !!status.blocked} onclick={pull}>
  <span class="icon" class:pulse={pulling}><Icon name="download" /></span>
</button>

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
