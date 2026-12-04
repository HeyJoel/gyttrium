<script lang="ts">
  import { onMount, untrack } from "svelte";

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

  function key(e: KeyboardEvent) {
    if (e.key === "Escape") oncancel();
    else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      confirm();
    }
  }
</script>

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && !busy && oncancel()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={title} tabindex="-1" onkeydown={key}>
    <div class="title">{title}</div>
    {#if note}<div class="note">{note}</div>{/if}
    {#each warnings as w}<div class="warn">{w}</div>{/each}
    <textarea bind:this={ta} bind:value={message} spellcheck="true" disabled={busy}></textarea>
    {#if error}<div class="error">{error}</div>{/if}
    <div class="actions">
      <span class="hint">⌘↩ to save · Esc to cancel</span>
      <button onclick={oncancel} disabled={busy}>Cancel</button>
      <button class="primary" onclick={confirm} disabled={busy || !message.trim()}>
        {busy ? "Working…" : confirmLabel}
      </button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 400;
    background: var(--backdrop);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    width: min(620px, 100%);
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    box-shadow: var(--shadow-pop);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    outline: none;
  }
  .title {
    font-weight: 600;
    font-size: 14px;
  }
  .note {
    color: var(--fg-dim);
    font-size: 12px;
    line-height: 1.4;
  }
  .warn {
    font-size: 12px;
    padding: 6px 9px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--mod) 14%, transparent);
    color: var(--mod);
    line-height: 1.4;
  }
  textarea {
    min-height: 180px;
    resize: vertical;
    font-family: var(--mono);
    font-size: 12.5px;
    line-height: 1.5;
    padding: 8px 10px;
    color: var(--fg);
    background: var(--bg-input);
    border: 1px solid var(--border-control);
    border-radius: 6px;
    outline: none;
    user-select: text;
    -webkit-user-select: text;
  }
  textarea:focus {
    border-color: var(--accent);
  }
  .error {
    margin: 0;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .hint {
    flex: 1;
    font-size: 11.5px;
    color: var(--fg-faint);
  }
  .actions button {
    border-color: var(--border-control);
    padding: 4px 12px;
  }
  .primary {
    background: var(--accent);
    color: white;
    border-color: var(--accent) !important;
  }
  .primary:hover {
    background: color-mix(in srgb, var(--accent) 85%, black);
  }
</style>
