<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import { api } from "#lib/api.ts";
  import { mac } from "#lib/shortcuts.ts";
  import Icon from "./Icon.svelte";
  import PushDialog from "./manage/PushDialog.svelte";

  // Pushes the selected worktree's branch (not a branch being viewed without one).
  let pushing = $state<{ repo: string; branch: string } | null>(null);
  let pushBranch = $derived(store.view.viewRef ? null : (store.view.currentWorktree?.branch ?? null));
  // What would be pushed, read when the pointer reaches the button (it's a
  // quick local check) so the tooltip can say.
  let pushState = $state<{ branch: string; text: string } | null>(null);
  function loadPushState() {
    const repo = store.view.selectedRepo;
    const branch = pushBranch;
    if (!repo || !branch) return;
    api
      .pushInfo(repo, branch)
      .then((i) => {
        const to = `${i.remote}/${i.remoteBranch}`;
        const n = (k: number) => `${k} commit${k === 1 ? "" : "s"}`;
        let text = i.setsUpstream
          ? `${n(i.ahead)} to push to ${to} (new upstream)`
          : i.ahead === 0
            ? `Nothing to push: up to date with ${to}`
            : `${n(i.ahead)} to push to ${to}`;
        if (i.behind > 0) text += `\n${to} has ${n(i.behind)} you don't`;
        pushState = { branch, text };
      })
      .catch(() => (pushState = null));
  }
  let pushTitle = $derived(
    pushBranch
      ? `Push ${pushBranch}…` +
          (pushState?.branch === pushBranch ? `\n${pushState.text}` : "") +
          `\n${mac ? "⌘-click" : "Ctrl+click"} to push without the dialog`
      : store.view.viewRef
        ? "Push: open the branch's worktree to push it"
        : "Push: the worktree isn't on a branch (detached HEAD)",
  );

  /** Open the push dialog; the header menus call this too. */
  export function push() {
    if (store.view.selectedRepo && pushBranch) pushing = { repo: store.view.selectedRepo, branch: pushBranch };
  }

  /** ⌘-click (Ctrl+click elsewhere) pushes at once, unless there's something to decide in the dialog. */
  async function onclick(e: MouseEvent) {
    const repo = store.view.selectedRepo;
    const branch = pushBranch;
    if (!(mac ? e.metaKey : e.ctrlKey) || !repo || !branch) return push();
    if (!(await store.pushNow(repo, branch))) pushing = { repo, branch };
  }
</script>

<!-- The header's Push button (History and Files). -->
<button title={pushTitle} disabled={!pushBranch} onmouseenter={loadPushState} {onclick}>
  <Icon name="upload" />
</button>

{#if pushing}
  <PushDialog repo={pushing.repo} branch={pushing.branch} onclose={() => (pushing = null)} />
{/if}
