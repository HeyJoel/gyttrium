<script lang="ts" module>
  export interface MenuItem {
    label: string;
    hint?: string;
    /** Draw a divider above this item. */
    separator?: boolean;
    /** Shown greyed out (with `title` explaining why). */
    disabled?: boolean;
    /** A choice that's in force, ticked (a set of these acts like radio buttons). */
    checked?: boolean;
    title?: string;
    action: () => void;
  }
</script>

<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    x,
    y,
    items,
    onclose,
    footer,
  }: {
    x: number;
    y: number;
    items: MenuItem[];
    onclose: () => void;
    /** Extra content after the items, such as a row of colours. */
    footer?: Snippet;
  } = $props();

  let el: HTMLDivElement;
  let pos = $state({ left: 0, top: 0 });
  $effect(() => {
    const r = el.getBoundingClientRect();
    pos = {
      left: Math.min(x, window.innerWidth - r.width - 6),
      top: Math.min(y, window.innerHeight - r.height - 6),
    };
  });

  function outside(e: MouseEvent) {
    if (!el.contains(e.target as Node)) onclose();
  }
</script>

<svelte:window
  onmousedown={outside}
  onkeydown={(e) => e.key === "Escape" && onclose()}
  onblur={onclose}
  onresize={onclose}
/>

<div class="menu" bind:this={el} style="left:{pos.left}px; top:{pos.top}px" role="menu">
  {#each items as item}
    {#if item.separator}<div class="sep"></div>{/if}
    <button
      role="menuitem"
      disabled={item.disabled}
      title={item.title}
      onclick={() => {
        item.action();
        onclose();
      }}
    >
      <span>
        {#if item.checked !== undefined}<span class="tick">{item.checked ? "✓" : ""}</span>{/if}{item.label}
      </span>
      {#if item.hint}<span class="hint">{item.hint}</span>{/if}
    </button>
  {/each}
  {#if footer}
    <div class="sep"></div>
    {@render footer()}
  {/if}
</div>

<style>
  .menu {
    position: fixed;
    /* Above dialogs (350), which have right-click menus of their own. */
    z-index: 1000;
    min-width: 190px;
    padding: 4px;
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 8px;
    box-shadow: var(--shadow-pop);
    display: flex;
    flex-direction: column;
  }
  button {
    justify-content: space-between;
    padding: 4px 10px;
    border-radius: 5px;
    text-align: left;
    gap: 16px;
  }
  button:hover:not(:disabled) {
    background: var(--accent);
    color: white;
  }
  button:disabled {
    opacity: 0.45;
  }
  .sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--border);
  }
  .tick {
    display: inline-block;
    width: 16px;
  }
  .hint {
    font-family: var(--mono);
    font-size: 11px;
    opacity: 0.6;
  }
</style>
