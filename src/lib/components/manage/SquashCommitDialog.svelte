<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import { mergeFinished } from "#lib/gitRun.svelte.ts";
  import Modal from "./Modal.svelte";

  // A squash's changes are staged in `worktree`: write the commit message and
  // commit them, finishing the squash, or cancel it (which undoes it, rather
  // than leave the changes staged). Opened by `squashStaged`.
  let {
    repo,
    worktree,
    from,
    into,
    onclose,
  }: { repo: string; worktree: string; from: string; into: string; onclose: () => void } = $props();

  let message = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let field = $state<HTMLTextAreaElement | null>(null);

  onMount(async () => {
    message = await api.squashMessage(worktree, from, into).catch(() => `Squash ${from} into ${into}`);
    field?.focus();
    field?.setSelectionRange(0, message.indexOf("\n") < 0 ? message.length : message.indexOf("\n"));
  });

  async function refresh() {
    if (store.view.selectedWorktree === worktree) await store.view.afterRebase(null);
    else await store.view.afterRefsMoved();
  }

  async function act(work: () => Promise<void>) {
    busy = true;
    error = null;
    try {
      await work();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const commit = () =>
    act(async () => {
      await api.squashCommit(worktree, message);
      // The dialog is gone from here on, so a failure can't show in it: say it in a toast,
      // and offer to delete the branch even if refreshing the view failed.
      onclose();
      await refresh().catch((e) => console.error("squash: refresh failed", e));
      await mergeFinished(repo, from, into, true).catch((e) => {
        console.error("squash: mergeFinished failed", e);
        store.showToast(String(e), 6000);
      });
    });

  const cancel = () =>
    act(async () => {
      await api.squashAbort(worktree);
      onclose();
      await refresh();
      store.showToast("Squash cancelled");
    });
</script>

<Modal title="Squash {from} into {into}" width={560} {busy} onclose={cancel}>
  <div class="field">
    Commit message
    <textarea
      class="text-field"
      rows="8"
      bind:this={field}
      bind:value={message}
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"></textarea>
  </div>
  {#if error}<div class="error">{error}</div>{/if}

  {#snippet actions()}
    <button onclick={cancel} disabled={busy} title="Undo the squash: {into} is left as it was">Cancel squash</button>
    <button class="primary" onclick={commit} disabled={busy || !message.trim()}>
      {busy ? "Working…" : "Commit"}
    </button>
  {/snippet}
</Modal>
