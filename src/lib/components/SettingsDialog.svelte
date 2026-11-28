<script lang="ts">
  import { store, DEFAULT_PREFS } from "$lib/store.svelte";
  import Icon from "./Icon.svelte";

  const mod = /Mac/.test(navigator.platform) ? "⌘" : "Ctrl+";
  const alt = /Mac/.test(navigator.platform) ? "⌥" : "Alt+";
  let p = $derived(store.prefs);
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && (store.showSettings = false)} />

<div
  class="backdrop"
  role="presentation"
  onmousedown={(e) => e.target === e.currentTarget && (store.showSettings = false)}
>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Settings">
    <div class="head">
      <span class="title">Settings</span>
      <button title="Close (Esc)" onclick={() => (store.showSettings = false)}><Icon name="close" /></button>
    </div>

    <section>
      <div class="label">Text size</div>

      <div class="setting">
        <div class="name">
          Interface
          <span class="keys">{mod}+ / {mod}− / {mod}0 · {mod}scroll</span>
        </div>
        <div class="control">
          <button onclick={() => store.setUiScale(p.uiScale - 0.05)} title="Smaller">−</button>
          <input
            type="range"
            min="0.7"
            max="1.6"
            step="0.05"
            value={p.uiScale}
            oninput={(e) => store.setUiScale(+e.currentTarget.value)}
          />
          <button onclick={() => store.setUiScale(p.uiScale + 0.05)} title="Larger">+</button>
          <span class="value">{Math.round(p.uiScale * 100)}%</span>
          <button
            class="reset"
            disabled={p.uiScale === DEFAULT_PREFS.uiScale}
            onclick={() => store.setUiScale(DEFAULT_PREFS.uiScale)}>Reset</button
          >
        </div>
      </div>

      <div class="setting">
        <div class="name">
          Code in diff viewer
          <span class="keys">{alt}{mod}+ / {alt}{mod}− · {mod}scroll over the diff</span>
        </div>
        <div class="control">
          <button onclick={() => store.setDiffFontSize(p.diffFontSize - 0.5)} title="Smaller">−</button>
          <input
            type="range"
            min="9"
            max="24"
            step="0.5"
            value={p.diffFontSize}
            oninput={(e) => store.setDiffFontSize(+e.currentTarget.value)}
          />
          <button onclick={() => store.setDiffFontSize(p.diffFontSize + 0.5)} title="Larger">+</button>
          <span class="value">{p.diffFontSize}px</span>
          <button
            class="reset"
            disabled={p.diffFontSize === DEFAULT_PREFS.diffFontSize}
            onclick={() => store.setDiffFontSize(DEFAULT_PREFS.diffFontSize)}>Reset</button
          >
        </div>
      </div>
      <p class="hint">The diff code size is independent of the interface size.</p>
    </section>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 400;
    background: rgb(0 0 0 / 0.28);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    width: min(560px, 100%);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 10px;
    box-shadow: 0 16px 48px rgb(0 0 0 / 0.3);
    padding: 12px 16px 16px;
  }
  .head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 8px; }
  .title { font-weight: 600; font-size: 15px; }
  .label {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-dim);
    margin: 6px 0 4px;
  }
  .setting {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 16px;
    padding: 10px 0;
    border-bottom: 1px solid var(--border);
  }
  .name { display: flex; flex-direction: column; gap: 2px; font-weight: 500; }
  .keys { font-size: 11px; color: var(--fg-faint); font-weight: 400; }
  .control { display: flex; align-items: center; gap: 6px; }
  .control > button:not(.reset) {
    width: 24px;
    height: 24px;
    justify-content: center;
    border-color: var(--border);
    font-size: 14px;
  }
  input[type="range"] { width: 130px; accent-color: var(--accent); }
  .value { width: 44px; text-align: right; font-variant-numeric: tabular-nums; }
  .reset { font-size: 12px; color: var(--accent); }
  .hint { font-size: 11.5px; color: var(--fg-faint); margin: 10px 0 0; }
</style>
