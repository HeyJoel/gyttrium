<script lang="ts">
  import { onMount } from "svelte";
  import { store, shortSha } from "#lib/store.svelte.ts";
  import type { Commit } from "#lib/types.ts";
  import Modal from "./Modal.svelte";

  let { commit, onclose }: { commit: Commit; onclose: () => void } = $props();

  let name = $state("");
  let message = $state("");
  let pushAfter = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let input: HTMLInputElement;
  /** Set once the user types, so the suggested name never overwrites theirs. */
  let typed = false;

  onMount(async () => {
    requestAnimationFrame(() => input.focus());
    await store.view.loadBranches(); // also loads tags, for the "already exists" check
    // Suggest the next patch version (v1.2.3 → v1.2.4), selected so typing replaces it.
    const next = store.view.nextVersionTag();
    if (next && !typed && !name && !store.view.tags.some((t) => t.name === next)) {
      name = next;
      requestAnimationFrame(() => input.select());
    }
  });

  let exists = $derived(store.view.tags.some((t) => t.name === name.trim()));

  async function create() {
    const n = name.trim();
    if (!n || exists || busy) return;
    busy = true;
    error = null;
    try {
      await store.view.createTag(commit.sha, n, message);
      if (pushAfter) store.view.pushTag(n);
      onclose();
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<Modal title="Tag {shortSha(commit.sha)}" width={480} {busy} {onclose}>
  <p class="note subject">{commit.subject}</p>
  <div class="field">
    Tag name
    <input
      aria-label="Tag name"
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
      type="text"
      class="text-field mono"
      placeholder="v1.2.0"
      bind:this={input}
      bind:value={name}
      oninput={() => (typed = true)}
    />
  </div>
  {#if exists}<div class="warn">A tag called {name.trim()} already exists.</div>{/if}
  <div class="field">
    Message <span class="opt">(optional; makes an annotated tag)</span>
    <textarea class="text-field" rows="3" aria-label="Tag message" bind:value={message}></textarea>
  </div>
  <label class="check">
    <input type="checkbox" bind:checked={pushAfter} />
    Push it to the remote
  </label>
  {#if error}<div class="error">Error: {error}</div>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" disabled={!name.trim() || exists || busy} onclick={create}>
      {busy ? "Tagging…" : "Create tag"}
    </button>
  {/snippet}
</Modal>

<style>
  .subject {
    margin-top: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .opt {
    color: var(--fg-dim);
    font-weight: 400;
  }
  textarea {
    width: 100%;
  }
</style>
