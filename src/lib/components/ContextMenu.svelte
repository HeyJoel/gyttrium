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

  /**
   * When a menu was last opened from the keyboard (`openMenuFromKeyboard`), so it starts on its first item. A
   * time, since the menu is drawn after the event that asked for it has finished.
   */
  let keyboardAt = -Infinity;

  /**
   * Shift+F10 or the menu key: open the right-click menu of what has the focus (a list's cursor row, which it
   * names as its active descendant, or the focused element itself), as if it had been right-clicked. Text
   * fields and Monaco's editors have menus of their own. True if it was handled.
   */
  export function openMenuFromKeyboard(e: KeyboardEvent): boolean {
    if (!(e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey))) return false;
    const focused = document.activeElement as HTMLElement | null;
    if (!focused || focused === document.body || focused.closest(".monaco-editor, input, textarea")) return false;
    const id = focused.getAttribute("aria-activedescendant");
    const target = (id && document.getElementById(id)) || focused;
    const r = target.getBoundingClientRect();
    e.preventDefault();
    keyboardAt = performance.now();
    target.dispatchEvent(
      new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        clientX: r.left + Math.min(24, r.width / 2),
        clientY: r.top + Math.min(r.height, 24),
      }),
    );
    return true;
  }
</script>

<script lang="ts">
  import { onMount, tick, type Snippet } from "svelte";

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

  // The menu takes the keyboard while it's open, and gives it back to where it was when it closes. From the
  // keyboard it starts on its first item; from a click, the arrow keys start there.
  const keyboard = performance.now() - keyboardAt < 300;
  onMount(() => {
    const returnTo = document.activeElement as HTMLElement | null;
    tick().then(() => (keyboard ? move(1, -1) : el.focus({ preventScroll: true })));
    return () => {
      // Unless an item moved it on (a dialog it opened, say).
      const lost =
        !document.activeElement || document.activeElement === document.body || el.contains(document.activeElement);
      if (lost && returnTo?.isConnected) returnTo.focus({ preventScroll: true });
    };
  });

  const enabled = () => [...el.querySelectorAll<HTMLButtonElement>("button[role^=menuitem]:not(:disabled)")];
  /** Focus the item `step` from the one at `from` (by default the focused one), wrapping round. */
  function move(step: number, from?: number) {
    const list = enabled();
    if (!list.length) return el.focus({ preventScroll: true });
    const at = from ?? list.indexOf(document.activeElement as HTMLButtonElement);
    list[(at + step + list.length) % list.length].focus();
  }
  function onkeydown(e: KeyboardEvent) {
    const list = enabled();
    if (e.key === "ArrowDown") move(1);
    else if (e.key === "ArrowUp") move(-1, Math.max(0, list.indexOf(document.activeElement as HTMLButtonElement)));
    else if (e.key === "Home") move(1, -1);
    else if (e.key === "End") move(-1, 0);
    else if (e.key === "Tab") onclose();
    else if (e.key.length === 1 && !e.metaKey && !e.ctrlKey && !e.altKey) {
      // Type a letter to go to the next item starting with it.
      const at = list.indexOf(document.activeElement as HTMLButtonElement);
      const next = [...list.slice(at + 1), ...list.slice(0, at + 1)].find((b) =>
        b.dataset.label?.toLowerCase().startsWith(e.key.toLowerCase()),
      );
      if (!next) return;
      next.focus();
    } else return;
    e.preventDefault();
    e.stopPropagation();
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
  {onkeydown}
>
  {#if header}
    {@render header()}
    {#if shown.length}<div class="sep"></div>{/if}
  {/if}
  {#each shown as item, i}
    {#if item.separator && i > 0}<div class="sep" role="separator"></div>{/if}
    <button
      role={item.checked === undefined ? "menuitem" : "menuitemcheckbox"}
      aria-checked={item.checked}
      data-label={item.label}
      tabindex="-1"
      disabled={item.disabled}
      title={item.title}
      onclick={() => {
        item.action();
        onclose();
      }}
    >
      <span>
        {#if item.checked !== undefined}<span class="tick" aria-hidden="true">
            {item.checked ? "✓" : ""}
          </span>{/if}{item.label}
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
  /* Opened by a click, the menu itself takes the focus (so the arrow keys work). It isn't a control, so no
     ring: WebKit draws one on a programmatic focus whenever the last input was a key. */
  .menu:focus {
    outline: none;
  }
  button {
    justify-content: space-between;
    padding: 4px 10px;
    border-radius: 5px;
    text-align: left;
    gap: 16px;
  }
  button:hover:not(:disabled),
  button:focus {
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
