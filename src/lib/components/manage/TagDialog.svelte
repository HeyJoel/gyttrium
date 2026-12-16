<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store, shortSha } from "#lib/store.svelte.ts";
  import type { Commit } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import Option from "../form/Option.svelte";
  import Field from "../form/Field.svelte";

  let { commit, onclose }: { commit: Commit; onclose: () => void } = $props();

  let name = $state("");
  let message = $state("");
  let pushAfter = $state(false);
  // Where a pushed tag goes, for the option's label.
  let pushRemote = $state<string | null>(null);
  api
    .tagRemote(store.view.selectedWorktree!)
    .then((r) => (pushRemote = r))
    .catch(() => {});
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

<Modal title="Tag" detail="{shortSha(commit.sha)} {commit.subject}" size="s" {busy} {onclose}>
  <Field label="Tag name" error={exists ? `A tag called ${name.trim()} already exists.` : null}>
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
  </Field>
  <Field label="Message" optional help="With a message, the tag is annotated.">
    <textarea class="text-field" rows="3" aria-label="Tag message" bind:value={message}></textarea>
  </Field>
  <Option bind:checked={pushAfter}>Push it to {pushRemote ?? "the remote"}</Option>
  {#if error}<Callout kind="error">{error}</Callout>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" disabled={!name.trim() || exists || busy} onclick={create}>
      {busy ? "Tagging…" : "Create tag"}
    </button>
  {/snippet}
</Modal>

<style>
  textarea {
    width: 100%;
  }
</style>
