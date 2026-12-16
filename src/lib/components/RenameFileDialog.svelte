<script lang="ts">
  import { onMount } from "svelte";
  import { store } from "#lib/store.svelte.ts";
  import Modal from "./manage/Modal.svelte";
  import Callout from "./form/Callout.svelte";
  import Field from "./form/Field.svelte";

  // Rename a working file or folder. The field holds its whole repo-relative
  // path, so changing the folder part moves it (folders are made as needed).
  let { path, isDir }: { path: string; isDir: boolean } = $props();

  const view = store.view;
  /** The folder part of a path, with its trailing slash ("" at the top). */
  const folderOf = (p: string) => p.slice(0, p.lastIndexOf("/") + 1);

  let value = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let input: HTMLInputElement;

  onMount(() => {
    value = path;
    // Select the name without its extension, as file managers do.
    const start = folderOf(path).length;
    const dot = isDir ? -1 : path.lastIndexOf(".");
    requestAnimationFrame(() => {
      input.focus();
      input.setSelectionRange(start, dot > start ? dot : path.length);
    });
  });

  /** What was typed, as the backend reads it: either separator, no outer slashes. */
  let target = $derived(
    value
      .trim()
      .replace(/\\/g, "/")
      .replace(/^\/+|\/+$/g, ""),
  );
  let changed = $derived(target !== "" && target !== path);
  let moving = $derived(target !== "" && folderOf(target) !== folderOf(path));

  function close() {
    view.renameTarget = null;
  }

  async function rename() {
    if (!changed || busy) return;
    busy = true;
    error = null;
    try {
      await view.renamePath(path, target);
      close();
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<Modal title={isDir ? "Rename folder" : "Rename file"} size="m" {busy} onclose={close}>
  <Field help="Change the folder part to move it; missing folders are created.">
    {#snippet label()}New path for <span class="mono">{path}</span>{/snippet}
    <input
      aria-label="New path for {path}"
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
      type="text"
      class="text-field mono"
      bind:this={input}
      bind:value
    />
  </Field>
  {#if error}<Callout kind="error">{error}</Callout>{/if}

  {#snippet actions()}
    <button onclick={close} disabled={busy}>Cancel</button>
    <button class="primary" disabled={!changed || busy} onclick={rename}>
      {#if moving}{busy ? "Moving…" : "Move"}{:else}{busy ? "Renaming…" : "Rename"}{/if}
    </button>
  {/snippet}
</Modal>
