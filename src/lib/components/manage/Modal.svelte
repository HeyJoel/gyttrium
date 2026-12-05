<script lang="ts">
  import type { Snippet } from "svelte";
  import { isSubmitKey } from "#lib/dialogKeys.ts";

  // Shared shell for the management dialogs.
  let {
    title,
    width = 520,
    busy = false,
    onclose,
    children,
    actions,
  }: {
    title: string;
    width?: number;
    busy?: boolean;
    onclose: () => void;
    children: Snippet;
    actions: Snippet;
  } = $props();

  let actionsEl: HTMLDivElement;

  // Escape closes; Enter presses the main (primary or danger) button, if it's enabled.
  function onkey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      if (!busy) onclose();
    } else if (isSubmitKey(e)) {
      const main = actionsEl?.querySelector<HTMLButtonElement>("button.primary, button.danger");
      if (!main || main.disabled) return;
      e.preventDefault();
      main.click();
    }
  }
</script>

<svelte:window onkeydown={onkey} />

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && !busy && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={title} style="width:min({width}px, 100%)">
    <div class="title">{title}</div>
    <div class="body">{@render children()}</div>
    <div class="actions" bind:this={actionsEl}>{@render actions()}</div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 420;
    background: var(--backdrop);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    max-height: 88vh;
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    box-shadow: var(--shadow-pop);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    /* Height of text inputs and buttons alike. */
    --control-h: 28px;
  }
  .title {
    font-weight: 600;
    font-size: 14px;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 9px;
    overflow-y: auto;
    min-height: 0;
  }
  .actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }

  /* Shared form styling for the dialogs that use this shell. */
  .dialog :global(.field) {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--fg-dim);
  }
  /* Inputs and selects share one box model (selects keep the global arrow). */
  .dialog :global(.field input[type="text"]),
  .dialog :global(.field select) {
    height: var(--control-h);
    font: inherit;
    font-size: 12.5px;
    line-height: 1.3;
    color: var(--fg);
    background-color: var(--bg-input);
    border: 1px solid var(--border-control);
    border-radius: 6px;
    padding: 5px 8px;
    outline: none;
    user-select: text;
    -webkit-user-select: text;
  }
  .dialog :global(.field select) {
    padding-right: 24px;
  }
  .dialog :global(.field input[type="text"]:focus),
  .dialog :global(.field select:focus) {
    border-color: var(--accent);
  }
  .dialog :global(.mono) {
    font-family: var(--mono);
  }
  .dialog :global(.inline) {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .dialog :global(.inline > input) {
    flex: 1;
    min-width: 0;
  }
  .dialog :global(.check) {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
    color: var(--fg);
  }
  .dialog :global(.check input) {
    margin: 0;
    accent-color: var(--accent);
  }
  .dialog :global(.note) {
    font-size: 12px;
    color: var(--fg-dim);
    line-height: 1.45;
    margin: 0;
  }
  .dialog :global(.warn) {
    font-size: 12px;
    padding: 6px 9px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--mod) 14%, transparent);
    color: var(--mod);
    line-height: 1.4;
  }
  .dialog :global(.danger-text) {
    color: var(--del);
  }
  .dialog :global(.error) {
    margin: 0;
  }
  /* Buttons are as tall as the text inputs, so Browse… lines up with its
     box and the dialog's buttons all match. A Dropdown's button looks like
     a select and keeps its own layout. */
  .dialog :global(.actions button),
  .dialog :global(.field button:not(.dropdown)) {
    height: var(--control-h);
    justify-content: center;
    border-color: var(--border-control);
    padding: 0 12px;
  }
  .dialog :global(button.primary) {
    background: var(--accent);
    color: white;
    border-color: var(--accent);
  }
  .dialog :global(button.danger) {
    background: var(--del);
    color: white;
    border-color: var(--del);
  }
  .dialog :global(button.primary:disabled),
  .dialog :global(button.danger:disabled) {
    opacity: 0.45;
  }
  .dialog :global(.seg-choice) {
    display: flex;
    gap: 6px;
  }
  .dialog :global(.seg-choice label) {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 9px;
    border: 1px solid var(--border-control);
    border-radius: 6px;
    font-size: 12.5px;
    color: var(--fg);
    cursor: pointer;
  }
  .dialog :global(.seg-choice label.on) {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 7%, transparent);
  }
  .dialog :global(.seg-choice input) {
    margin: 0;
    accent-color: var(--accent);
  }
</style>
