<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import Modal from "./manage/Modal.svelte";
  import Callout from "./form/Callout.svelte";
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
</script>

<Modal title={c.title} size="s" alert {busy} onclose={() => (store.confirm = null)}>
  {#if c.items.length}
    <div class="items">
      {#each c.items as i}<code>{i}</code>{/each}
    </div>
  {/if}
  <p><RichText text={c.message} /></p>
  {#if c.option}
    <label class="check">
      <input type="checkbox" bind:checked={optionOn} onchange={() => c.option!.set(optionOn)} disabled={busy} />
      <span><RichText text={c.option.label} /></span>
    </label>
  {/if}
  {#if error}<Callout kind="error">{error}</Callout>{/if}
  {#snippet footer()}
    {#if c.alt}
      {@const alt = c.alt}
      <button class="alt" onclick={() => go(alt.run)} disabled={busy}>{alt.label}</button>
    {/if}
  {/snippet}
  {#snippet actions()}
    <button onclick={() => (store.confirm = null)} disabled={busy}>{c.cancelLabel ?? "Cancel"}</button>
    <button class={c.safe ? "primary" : "danger"} onclick={() => go()} disabled={busy}>
      {busy ? "Working…" : c.confirmLabel}
    </button>
  {/snippet}
</Modal>

<style>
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
    font-size: 12.5px;
    line-height: 1.5;
  }
  .alt {
    height: var(--control-h);
    padding: 0 12px;
    border-color: var(--border-control);
    color: var(--fg);
    font-size: 13px;
  }
</style>
