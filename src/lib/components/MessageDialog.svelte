<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { mod } from "#lib/shortcuts.ts";
  import Modal from "./manage/Modal.svelte";
  import Callout from "./form/Callout.svelte";

  let {
    title,
    initial,
    confirmLabel,
    warnings = [],
    note = "",
    onconfirm,
    oncancel,
  }: {
    title: string;
    initial: string;
    confirmLabel: string;
    warnings?: string[];
    note?: string;
    onconfirm: (message: string) => Promise<void>;
    oncancel: () => void;
  } = $props();

  let message = $state(untrack(() => initial));
  let busy = $state(false);
  let error = $state<string | null>(null);
  let ta: HTMLTextAreaElement;

  onMount(() => {
    ta.focus();
    ta.setSelectionRange(0, message.split("\n")[0].length);
  });

  async function confirm() {
    if (busy || !message.trim()) return;
    busy = true;
    error = null;
    try {
      await onconfirm(message);
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<!-- Wide enough for a 72-column commit message. -->
<Modal {title} size="l" {busy} onclose={oncancel}>
  {#if note}<p class="note">{note}</p>{/if}
  {#each warnings as w}<Callout kind="warn">{w}</Callout>{/each}
  <textarea
    class="text-field mono"
    aria-label={title}
    bind:this={ta}
    bind:value={message}
    spellcheck="true"
    disabled={busy}></textarea>
  {#if error}<Callout kind="error">{error}</Callout>{/if}
  {#snippet footer()}{mod}↩ to save · Esc to cancel{/snippet}
  {#snippet actions()}
    <button onclick={oncancel} disabled={busy}>Cancel</button>
    <button class="primary" onclick={confirm} disabled={busy || !message.trim()}>
      {busy ? "Working…" : confirmLabel}
    </button>
  {/snippet}
</Modal>

<style>
  textarea {
    min-height: 180px;
  }
</style>
