<script lang="ts">
  // The tabs, and the + button after them. Sits in the title strip on macOS
  // and Windows (TitleBar.svelte), and in a bar of its own on Linux. Its
  // container draws the seam along the bottom (an inset shadow), which the
  // active tab covers so it joins the header bars below.
  //
  // Tabs are dragged to reorder (pinned ones stay first), double-clicked to
  // rename, middle-clicked to close, and right-clicked for the rest.
  import { tick } from "svelte";
  import { store } from "#lib/store.svelte.ts";
  import { mac, mod, windows } from "#lib/shortcuts.ts";
  import { tildify } from "#lib/paths.ts";
  import { TAB_COLORS, TITLE_STYLES, type View } from "#lib/view.svelte.ts";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import Icon from "./Icon.svelte";
  import TabIcon from "./TabIcon.svelte";

  const closeKey = mac ? "⌘W" : "Ctrl+W";

  function tooltip(v: View) {
    if (!v.selectedRepo) return v.tabTitle;
    const where = v.viewRef ? `${v.viewRef} (branch)` : tildify(v.selectedWorktree ?? v.selectedRepo);
    return `${v.fullTitle}\n${where}`;
  }

  // --- dragging to reorder ---------------------------------------------------
  // The dragged tab follows the pointer (a transform); the others move aside
  // as it passes their middle, by reordering store.views as it goes.
  let strip: HTMLDivElement;
  let drag = $state.raw<{ v: View; startX: number; grab: number; moved: boolean; dx: number } | null>(null);
  const DRAG_START = 4;

  function onmousedown(e: MouseEvent, v: View) {
    // Middle-click closes (and mustn't start Windows' autoscroll).
    if (e.button === 1) e.preventDefault();
    if (e.button !== 0 || (e.target as HTMLElement).closest(".close, input")) return;
    store.activate(v);
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    drag = { v, startX: e.clientX, grab: e.clientX - r.left, moved: false, dx: 0 };
    window.addEventListener("mousemove", onmousemove);
    window.addEventListener("mouseup", onmouseup, { once: true });
  }

  async function onmousemove(e: MouseEvent) {
    const d = drag;
    if (!d || (!d.moved && Math.abs(e.clientX - d.startX) < DRAG_START)) return;
    const el = strip.querySelector<HTMLElement>(`[data-tab="${d.v.id}"]`);
    if (!el) return;
    // Where the tab's left edge is being dragged to, and which slot that is:
    // after every other tab whose middle it has passed.
    const left = e.clientX - d.grab;
    const middle = left + el.offsetWidth / 2;
    const others = [...strip.querySelectorAll<HTMLElement>(".tab")].filter((t) => t !== el);
    const index = others.filter((t) => {
      const r = t.getBoundingClientRect();
      return r.left + r.width / 2 < middle;
    }).length;
    store.moveTab(d.v, index);
    await tick();
    if (drag?.v !== d.v) return;
    const slot = strip.getBoundingClientRect().left + el.offsetLeft - strip.scrollLeft;
    drag = { ...d, moved: true, dx: left - slot };
  }

  function onmouseup() {
    window.removeEventListener("mousemove", onmousemove);
    drag = null;
  }

  // --- renaming ----------------------------------------------------------------
  let renaming = $state<string | null>(null);
  let draft = $state("");

  function startRename(v: View) {
    renaming = v.id;
    draft = v.tabTitle;
  }

  function finishRename(v: View, save: boolean) {
    if (renaming !== v.id) return;
    renaming = null;
    // Unchanged: leave the tab following its title style.
    if (save && draft.trim() !== v.tabTitle) store.renameTab(v, draft);
  }

  function focusSelect(el: HTMLInputElement) {
    el.focus();
    el.select();
  }

  // --- the tab menu ------------------------------------------------------------
  let menu = $state.raw<{ x: number; y: number; v: View } | null>(null);

  function menuItems(v: View): MenuItem[] {
    const style = v.titleStyle;
    const defaultLabel = TITLE_STYLES.find((t) => t.id === store.prefs.tabTitle)?.label ?? TITLE_STYLES[0].label;
    return [
      { label: "Duplicate Tab", action: () => store.duplicateTab(v) },
      { label: v.pinned ? "Unpin Tab" : "Pin Tab", separator: true, action: () => store.setPinned(v, !v.pinned) },
      { label: "Rename Tab…", action: () => startRename(v) },
      {
        label: `Title: Default (${defaultLabel})`,
        separator: true,
        checked: style === null,
        action: () => store.setTitleStyle(v, null),
      },
      ...TITLE_STYLES.map((t) => ({
        label: `Title: ${t.label}`,
        checked: style === t.id,
        action: () => store.setTitleStyle(v, t.id),
      })),
      ...(style === "custom"
        ? [{ label: `Title: “${v.customTitle}”`, checked: true, action: () => startRename(v) }]
        : []),
      { label: "Close Tab", hint: closeKey, separator: true, action: () => store.closeTab(v) },
      {
        label: "Close Other Tabs",
        disabled: !store.views.some((x) => x !== v && !x.pinned),
        action: () => store.closeOtherTabs(v),
      },
    ];
  }

  // A wheel over the tabs scrolls them sideways when they overflow.
  function onwheel(e: WheelEvent) {
    const el = e.currentTarget as HTMLElement;
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) el.scrollLeft += e.deltaY;
  }

  // Look for the icons of the repos the tabs show.
  $effect(() => {
    for (const v of store.views) if (v.selectedRepo) store.loadRepoIcon(v.selectedRepo);
  });

  // Keep the active tab in sight when it changes.
  $effect(() => {
    const id = store.view.id;
    strip?.querySelector<HTMLElement>(`[data-tab="${id}"]`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  });
</script>

<div
  class="tabs"
  role="tablist"
  bind:this={strip}
  data-strip
  data-tauri-drag-region={windows ? "" : undefined}
  {onwheel}
>
  {#each store.views as v (v.id)}
    {@const active = v === store.view}
    <div
      class="tab"
      class:active
      class:pinned={v.pinned}
      class:dragging={drag?.v === v && drag.moved}
      style:transform={drag?.v === v && drag.moved ? `translateX(${drag.dx}px)` : undefined}
      role="tab"
      tabindex="-1"
      aria-selected={active}
      data-tab={v.id}
      title={renaming === v.id ? undefined : tooltip(v)}
      onmousedown={(e) => onmousedown(e, v)}
      onauxclick={(e) => e.button === 1 && store.closeTab(v)}
      ondblclick={(e) => !(e.target as HTMLElement).closest(".close, input") && startRename(v)}
      oncontextmenu={(e) => {
        e.preventDefault();
        menu = { x: e.clientX, y: e.clientY, v };
      }}
    >
      <TabIcon view={v} />
      {#if renaming === v.id}
        <input
          class="rename"
          bind:value={draft}
          use:focusSelect
          autocapitalize="off"
          autocorrect="off"
          spellcheck="false"
          onkeydown={(e) => {
            if (e.key === "Enter") finishRename(v, true);
            else if (e.key === "Escape") finishRename(v, false);
          }}
          onblur={() => finishRename(v, true)}
        />
      {:else}
        <span class="label">{v.tabTitle}</span>
      {/if}
      {#if v.pinned}
        <!-- In the close button's place: pinned tabs unpin from here instead. -->
        <button class="close unpin" title="Unpin tab" onclick={() => store.setPinned(v, false)}>
          <Icon name="pin" size={12} />
        </button>
      {:else}
        <button class="close" title={`Close tab (${closeKey})`} onclick={() => store.closeTab(v)}>
          <Icon name="close" />
        </button>
      {/if}
    </div>
  {/each}
  <button class="new" title={`New tab (${mod}T)`} onclick={() => store.newTab()}><Icon name="plus" /></button>
</div>

{#if menu}
  {@const v = menu.v}
  <ContextMenu x={menu.x} y={menu.y} items={menuItems(v)} onclose={() => (menu = null)}>
    {#snippet footer()}
      <div class="icon-row" role="group" aria-label="Tab icon">
        <span class="icon-label">Icon</span>
        <button
          class="choice"
          class:on={v.icon === "none"}
          title="No icon"
          aria-label="No icon"
          onclick={() => {
            store.setTabIcon(v, "none");
            menu = null;
          }}
        >
          <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.4">
            <circle cx="7" cy="7" r="5.8" />
            <line x1="2.9" y1="11.1" x2="11.1" y2="2.9" />
          </svg>
        </button>
        <button
          class="choice"
          class:on={v.icon === "detect"}
          title="Repository icon (or its initials if it has none)"
          aria-label="Repository icon"
          onclick={() => {
            store.setTabIcon(v, "detect");
            menu = null;
          }}
        >
          <Icon name="repo" size={14} />
        </button>
        {#each TAB_COLORS as c}
          <button
            class="swatch"
            class:on={v.icon === c}
            style:--c={`var(--tab-${c})`}
            title={c[0].toUpperCase() + c.slice(1)}
            aria-label={c}
            onclick={() => {
              store.setTabIcon(v, c);
              menu = null;
            }}
          ></button>
        {/each}
      </div>
    {/snippet}
  </ContextMenu>
{/if}

<style>
  .tabs {
    position: relative;
    display: flex;
    align-items: flex-end;
    align-self: stretch;
    flex: 1;
    min-width: 0;
    padding: 0 6px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .tabs::-webkit-scrollbar {
    display: none;
  }
  .tab {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
    flex: 0 1 220px;
    min-width: 72px;
    height: 32px;
    padding: 0 5px 0 12px;
    border-radius: 8px 8px 0 0;
    color: var(--fg-dim);
    font-size: 12.5px;
  }
  .tab:hover {
    background: var(--strip-hover, color-mix(in srgb, var(--bg-bar) 70%, transparent));
    color: var(--fg);
  }
  .tab.active {
    background: var(--bg-bar);
    color: var(--fg);
    font-weight: 500;
  }
  /* On a coloured title strip (see --strip-tab-lift). */
  .tab.active:not(.dragging) {
    box-shadow: var(--strip-tab-lift, none);
    clip-path: inset(-16px -16px 0 -16px);
  }
  /* Pinned: as wide as their label needs (up to a limit), no close button. */
  .tab.pinned {
    flex: none;
    min-width: 0;
    max-width: 160px;
    padding: 0 5px 0 12px;
    gap: 5px;
  }
  .tab.dragging {
    z-index: 2;
    box-shadow: var(--shadow-drag);
  }
  /* A thin divider between neighbouring tabs, hidden next to the active
     or hovered ones (they have a background of their own). Not --divider:
     that's a pane edge, nearly black in dark mode, and lost on the strip. */
  .tab + .tab::before {
    content: "";
    position: absolute;
    left: 0;
    top: 9px;
    bottom: 9px;
    width: 1px;
    background: color-mix(in srgb, var(--fg) 20%, transparent);
  }
  .tab.active::before,
  .tab.active + .tab::before,
  .tab:hover::before,
  .tab:hover + .tab::before,
  .tab.dragging::before,
  .tab.dragging + .tab::before {
    display: none;
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rename {
    flex: 1;
    min-width: 0;
    height: 22px;
    padding: 0 5px;
    font: inherit;
  }
  .tab .close {
    width: 20px;
    min-width: 0;
    height: 20px;
    padding: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--fg-dim);
    visibility: hidden;
  }
  .tab .close :global(svg) {
    width: 11px;
    height: 11px;
  }
  .tab:hover .close,
  .tab.active .close {
    visibility: visible;
  }
  /* A pinned tab's pin: the close button's twin, always shown. */
  .tab .close.unpin {
    visibility: visible;
  }
  .tab .close.unpin :global(svg) {
    width: 12px;
    height: 12px;
  }
  .tab .close:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .new {
    margin: 0 0 3px 4px;
    background: transparent;
  }
  .new:hover {
    background: var(--strip-hover, var(--bg-hover));
  }
  /* The tab menu's icon row: none, the repository's icon, then the colours. */
  .icon-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px 5px;
  }
  .icon-label {
    margin-right: 2px;
    color: var(--fg-dim);
  }
  .icon-row button {
    min-width: 0;
    padding: 0;
  }
  .icon-row .choice {
    width: 20px;
    height: 20px;
    border-radius: 5px;
    background: transparent;
    border: none;
  }
  .swatch {
    width: 16px;
    height: 16px;
    border: 1px solid color-mix(in srgb, var(--c), var(--shade) 15%);
    border-radius: 4px;
    background: var(--c);
  }
  .icon-row .on {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
</style>
