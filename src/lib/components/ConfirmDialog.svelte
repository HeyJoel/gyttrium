<script lang="ts">
  import { dialogFocus } from "#lib/dialogFocus.ts";
  import { store } from "#lib/store.svelte.ts";
  import { isSubmitKey } from "#lib/dialogKeys.ts";
  import RichText from "./RichText.svelte";
  let c = $derived(store.confirm!);
  let busy = $state(false);
  let optionOn = $state(store.confirm?.option?.get() ?? false);
  let error = $state<string | null>(null);

  async function go(run = c.run) {
    busy = true;
    error = null;
    try {
      await run();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
  function key(e: KeyboardEvent) {
    if (e.key === "Escape" && !busy) store.confirm = null;
    else if (isSubmitKey(e) && !busy) {
      e.preventDefault();
      go();
    }
  }
</script>

<svelte:window onkeydown={key} />

<div
  class="backdrop"
  role="presentation"
  onmousedown={(e) => e.target === e.currentTarget && !busy && (store.confirm = null)}
>
  <div class="dialog" use:dialogFocus role="alertdialog" aria-modal="true" aria-label={c.title}>
    <div class="title">{c.title}</div>
    <div class="items">
      {#each c.items as i}<code>{i}</code>{/each}
    </div>
    <p><RichText text={c.message} /></p>
    {#if c.option}
      <label class="opt">
        <input type="checkbox" bind:checked={optionOn} onchange={() => c.option!.set(optionOn)} disabled={busy} />
        <span><RichText text={c.option.label} /></span>
      </label>
    {/if}
    {#if error}<div class="error">{error}</div>{/if}
    <div class="actions">
      {#if c.alt}
        {@const alt = c.alt}
        <button class="alt" onclick={() => go(alt.run)} disabled={busy}>{alt.label}</button>
      {/if}
      <button onclick={() => (store.confirm = null)} disabled={busy}>{c.cancelLabel ?? "Cancel"}</button>
      <button class:danger={!c.safe} class:primary={c.safe} onclick={() => go()} disabled={busy}>
        {busy ? "Working…" : c.confirmLabel}
      </button>
    </div>
  </div>
</div>

<style>
  .opt {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
    margin: 0 0 12px;
  }
  .opt input {
    margin: 0;
    accent-color: var(--accent);
  }
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 450;
    background: var(--backdrop);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    width: min(460px, 100%);
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    box-shadow: var(--shadow-pop);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .title {
    font-weight: 600;
    font-size: 14px;
  }
  .items {
    display: flex;
    flex-direction: column;
    gap: 3px;
    max-height: 160px;
    overflow: auto;
  }
  code {
    font-family: var(--mono);
    font-size: 12px;
    background: var(--bg-pane);
    padding: 3px 6px;
    border-radius: 4px;
    word-break: break-all;
    user-select: text;
  }
  p {
    margin: 0;
    color: var(--fg-dim);
    font-size: 12.5px;
    line-height: 1.45;
  }
  .error {
    margin: 0;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }
  .actions button {
    border-color: var(--border-control);
    padding: 4px 12px;
  }
  .alt {
    margin-right: auto;
  }
  .danger {
    background: var(--del);
    color: white;
    border-color: var(--del) !important;
  }
  .danger:hover {
    background: color-mix(in srgb, var(--del) 85%, black);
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
