<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  // A sliders button that opens a popover of view options, as at the end of
  // a FilterBar (History's display options, the sidebar's branch options).
  // Content is a list of .group blocks, each holding .label, .seg, .check and
  // .hint rows, then an optional .reset link. Only direct children are styled,
  // so controls inside (a Dropdown's own .label) keep theirs.
  let {
    open = $bindable(false),
    title,
    label,
    width = 260,
    children,
  }: {
    open?: boolean;
    /** The button's tooltip. */
    title: string;
    /** The popover's accessible name. */
    label: string;
    width?: number;
    children: Snippet;
  } = $props();

  let root: HTMLDivElement;
  // Placed against the window, not the pane, which clips its contents (and
  // may be only a header tall when collapsed).
  let pos = $state({ top: 0, left: 0 });
  function toggle() {
    const r = root.getBoundingClientRect();
    // Right-aligned to the button, but kept inside the window on the left.
    pos = { top: r.bottom + 6, left: Math.max(8, r.right - width) };
    open = !open;
  }
  function outside(e: MouseEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
  function key(e: KeyboardEvent) {
    if (open && e.key === "Escape") open = false;
  }
</script>

<svelte:window onmousedown={outside} onkeydown={key} onresize={() => (open = false)} />

<div class="wrap" bind:this={root}>
  <button class="bar-button" class:on={open} {title} onclick={toggle}>
    <Icon name="sliders" />
  </button>
  {#if open}
    <div
      class="menu"
      role="dialog"
      aria-label={label}
      style="top:{pos.top}px; left:{pos.left}px; width:{width}px; max-height:calc(100vh - {pos.top + 8}px)"
    >
      {@render children()}
    </div>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
  }
  .menu {
    position: fixed;
    overflow-y: auto;
    z-index: 50;
    padding: 10px 12px;
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 8px;
    box-shadow: var(--shadow-pop);
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-weight: 400;
  }
  .menu > :global(.group) {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .menu :global(.group > .label) {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-dim);
  }
  .menu :global(.group > .seg) {
    display: flex;
    border: 1px solid var(--border-control);
    border-radius: 6px;
    padding: 1px;
  }
  .menu :global(.group > .seg > button) {
    flex: 1;
    justify-content: center;
    padding: 2px 4px;
    font-size: 12px;
  }
  .menu :global(.group > .check) {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
  }
  .menu :global(.group > .check.disabled) {
    color: var(--fg-faint);
  }
  .menu :global(.group > .check > input) {
    margin: 0;
    accent-color: var(--accent);
  }
  .menu :global(.group > .hint) {
    font-size: 11px;
    color: var(--fg-faint);
    line-height: 1.35;
  }
  .menu > :global(.reset) {
    align-self: flex-start;
    font-size: 12px;
    color: var(--accent);
    padding: 2px 0;
  }
  .menu > :global(.reset:hover) {
    background: none;
    text-decoration: underline;
  }
</style>
