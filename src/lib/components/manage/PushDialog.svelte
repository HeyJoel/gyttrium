<script lang="ts">
  import { api } from "$lib/api";
  import { store } from "$lib/store.svelte";
  import Modal from "./Modal.svelte";

  let { repo, branch, onclose }: { repo: string; branch: string; onclose: () => void } = $props();

  type Info = Awaited<ReturnType<typeof api.pushInfo>>;
  let info = $state<Info | null>(null);
  let forceWithLease = $state(false);
  let noVerify = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    api
      .pushInfo(repo, branch)
      .then((i) => (info = i))
      .catch((e) => (error = String(e)));
  });

  async function push() {
    if (busy || !info) return;
    busy = true;
    error = null;
    try {
      await store.pushBranch(repo, branch, forceWithLease, noVerify);
      onclose();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
  const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? "" : "s"}`;
</script>

<Modal title="Push {branch}" width={480} {busy} {onclose}>
  {#if info}
    <p class="note">
      To <span class="mono">{info.remote}/{info.remoteBranch}</span>
      {#if !info.hasUpstream}<br />This branch has no upstream yet; pushing will create it and set it as the upstream.{/if}
    </p>
    <p class="note">
      {#if info.ahead === 0 && info.behind === 0}
        Nothing to push; the remote already has everything.
      {:else}
        {plural(info.ahead, "commit")} to push{#if info.behind}, and the remote has {plural(info.behind, "commit")} you don't{/if}.
      {/if}
    </p>
    {#if info.behind > 0 && !forceWithLease}
      <div class="warn">A normal push will be rejected because the remote has commits you don't. Pull first, or tick --force-with-lease to overwrite them.</div>
    {/if}
  {:else if !error}
    <p class="note">Checking…</p>
  {/if}

  <label class="check">
    <input type="checkbox" bind:checked={forceWithLease} />
    <span><span class="mono">--force-with-lease</span>: overwrite the remote branch, but only if nobody else has pushed to it since your last fetch</span>
  </label>
  <label class="check">
    <input type="checkbox" bind:checked={noVerify} />
    <span><span class="mono">--no-verify</span>: skip pre-push hooks</span>
  </label>
  {#if error}<div class="error">{error}</div>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class={forceWithLease ? "danger" : "primary"} disabled={busy || !info} onclick={push}>
      {busy ? "Pushing…" : forceWithLease ? "Force push" : "Push"}
    </button>
  {/snippet}
</Modal>
