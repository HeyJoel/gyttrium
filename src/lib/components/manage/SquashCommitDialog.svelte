<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import { mergeFinished } from "#lib/gitRun.svelte.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import Field from "../form/Field.svelte";
  import { code, msg } from "#lib/richText.ts";

  // A squash's changes are staged in `worktree`: write the commit message and
  // commit them, finishing the squash, or undo it (after asking, since that
  // can throw away resolved conflicts). Closing just closes: the squash stays
  // staged, and the banner above the history can commit or abort it later.
  // Opened by `squashStaged`, and by the banner's Commit….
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

  // Both close the dialog, which clears the store state its props read from, so
  // they copy what they need first.
  const commit = () =>
    act(async () => {
      const [r, wt, f, i] = [repo, worktree, from, into];
      const clash = await api.squashCommit(wt, message);
      onclose();
      await refreshAfter(wt).catch((e) => console.error("squash: refresh failed", e));
      await mergeFinished(r, f, i, true);
      // Your stashed changes came back with conflicts: say where, after anything mergeFinished said.
      if (clash) store.showToast(`Squash committed, but ${clash}`, 10000);
    });

  const undo = () =>
    act(async () => {
      const wt = worktree;
      await api.squashAbort(wt);
      onclose();
      await refreshAfter(wt).catch((e) => console.error("squash: refresh failed", e));
      store.showToast("Squash undone");
    });

  function askUndo() {
    store.confirm = {
      title: "Undo squash",
      message: msg`${code(into)} is put back as it was, and the squash's staged changes are dropped, along with any conflicts you resolved in them.`,
      items: [],
      confirmLabel: "Undo squash",
      cancelLabel: "Keep it",
      run: async () => {
        store.confirm = null;
        await undo();
      },
    };
  }

  async function refreshAfter(wt: string) {
    if (store.view.selectedWorktree === wt) await store.view.afterRebase(null);
    else await store.view.afterRefsMoved();
  }
</script>

<Modal title="Squash" detail="{from} into {into}" detailMono size="m" {busy} {onclose}>
  <Field label="Commit message">
    <textarea
      class="text-field"
      aria-label="Commit message"
      rows="8"
      bind:this={field}
      bind:value={message}
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"></textarea>
  </Field>
  {#if error}<Callout kind="error">{error}</Callout>{/if}

  {#snippet footer()}
    <button onclick={askUndo} disabled={busy}>Undo squash…</button>
  {/snippet}
  {#snippet actions()}
    <button
      onclick={onclose}
      disabled={busy}
      title="Close, leaving the squash staged: commit it later from the banner above the history"
    >
      Later
    </button>
    <button class="primary" onclick={commit} disabled={busy || !message.trim()}>
      {busy ? "Working…" : "Commit"}
    </button>
  {/snippet}
</Modal>
