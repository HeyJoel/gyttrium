<script lang="ts">
  // An on/off switch with its label, for a setting that turns something on.
  // It's a checkbox underneath (role="switch"), so Space and screen readers
  // work as usual.
  import type { Snippet } from "svelte";

  // Without children it's just the switch, named by `label` (a SettingRow shows the words beside it).
  let {
    checked = $bindable(false),
    disabled = false,
    label,
    children,
  }: { checked?: boolean; disabled?: boolean; label?: string; children?: Snippet } = $props();
</script>

<label class="toggle" class:disabled>
  <input type="checkbox" role="switch" aria-label={label} bind:checked {disabled} />
  <span class="track" aria-hidden="true"><span class="thumb"></span></span>
  {#if children}<span class="text">{@render children()}</span>{/if}
</label>

<style>
  .toggle {
    display: flex;
    align-items: center;
    gap: 10px;
    cursor: pointer;
  }
  .toggle.disabled {
    opacity: 0.45;
    cursor: default;
  }
  /* Hidden, but still focusable and announced. */
  input {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }
  .track {
    position: relative;
    flex: none;
    width: 30px;
    height: 18px;
    border: 1px solid var(--border-control);
    border-radius: 9px;
    background: var(--bg-input);
    transition:
      background 0.15s,
      border-color 0.15s;
  }
  .thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--fg-dim);
    transition:
      transform 0.15s ease-out,
      background 0.15s;
  }
  input:checked + .track {
    border-color: var(--accent);
    background: var(--accent);
  }
  input:checked + .track .thumb {
    background: var(--bg-pane);
    transform: translateX(12px);
  }
  input:focus-visible + .track {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .track,
    .thumb {
      transition: none;
    }
  }
</style>
