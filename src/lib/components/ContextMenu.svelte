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

  /**
   * Items that take a lookup to work out, such as links to a remote's site. The menu opens at once
   * with `placeholder` (greyed-out rows, so the items below don't jump when they arrive, or none),
   * and swaps in the items when `late` settles. A menu never waits on them.
   */
  export interface LateItems {
    late: Promise<MenuItem[]>;
    placeholder: MenuItem[];
  }

  export type MenuEntry = MenuItem | LateItems;
</script>

<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    x,
    y,
    items,
    onclose,
    header,
    footer,
  }: {
    x: number;
    y: number;
    items: MenuEntry[];
    onclose: () => void;
    /** Extra content before the items, such as rows of colours (see MenuSwatches). */
    header?: Snippet;
    /** Extra content after the items, such as a row of colours. */
    footer?: Snippet;
  } = $props();

  // Late items as they arrive, by their place in `items`.
  let arrived = $state<Record<number, MenuItem[]>>({});
  $effect(() => {
    const entries = items;
    arrived = {};
    let live = true;
    entries.forEach((entry, i) => {
      if ("late" in entry)
        entry.late.then(
          (got) => live && (arrived = { ...arrived, [i]: got }),
          () => live && (arrived = { ...arrived, [i]: [] }),
        );
    });
    return () => (live = false);
  });
  let shown = $derived(items.flatMap((entry, i) => ("late" in entry ? (arrived[i] ?? entry.placeholder) : [entry])));

  let el: HTMLDivElement;
  let pos = $state({ left: 0, top: 0 });
  $effect(() => {
    void shown.length; // keep it on screen as late items arrive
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

<!-- A right-click inside the menu is for the menu: not the webview's own menu, nor the menu of what it opened
     from (the title strip, whose tabs' menus sit inside it). -->
<div
  class="menu"
  bind:this={el}
  style="left:{pos.left}px; top:{pos.top}px"
  role="menu"
  tabindex="-1"
  oncontextmenu={(e) => e.preventDefault()}
>
  {#if header}
    {@render header()}
    {#if shown.length}<div class="sep"></div>{/if}
  {/if}
  {#each shown as item, i}
    {#if item.separator && i > 0}<div class="sep"></div>{/if}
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
