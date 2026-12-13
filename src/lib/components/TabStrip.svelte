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
  import { TAB_COLORS, TITLE_STYLES, type TabIcon as TabIconValue, type View } from "#lib/view.svelte.ts";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import Icon from "./Icon.svelte";
  import TabIcon from "./TabIcon.svelte";
  import MenuSwatches from "./MenuSwatches.svelte";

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

  // The keyboard: the active tab is in the Tab order; Left and Right (Home, End) go to the tab beside it (the
  // ends), and Delete closes it, as in the ARIA tabs pattern.
  async function onkeydown(e: KeyboardEvent, v: View) {
    if ((e.target as HTMLElement).closest("input")) return;
    const views = store.views;
    const at = views.indexOf(v);
    let to: View | undefined;
    if (e.key === "ArrowRight") to = views[(at + 1) % views.length];
    else if (e.key === "ArrowLeft") to = views[(at - 1 + views.length) % views.length];
    else if (e.key === "Home") to = views[0];
    else if (e.key === "End") to = views[views.length - 1];
    else if (e.key === "Delete" && !v.pinned) {
      e.preventDefault();
      to = views[at + 1] ?? views[at - 1];
      store.closeTab(v);
      await tick();
      if (to && store.views.includes(to)) focusTab(to);
      return;
    } else return;
    e.preventDefault();
    if (!to || to === v) return;
    store.activate(to);
    focusTab(to);
  }
  function focusTab(v: View) {
    strip.querySelector<HTMLElement>(`[data-tab="${v.id}"]`)?.focus();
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
      tabindex={active ? 0 : -1}
      aria-selected={active}
      data-tab={v.id}
      title={renaming === v.id ? undefined : tooltip(v)}
      onmousedown={(e) => onmousedown(e, v)}
      onauxclick={(e) => e.button === 1 && store.closeTab(v)}
      onkeydown={(e) => onkeydown(e, v)}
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
        <button class="close unpin" title="Unpin tab" tabindex="-1" onclick={() => store.setPinned(v, false)}>
          <Icon name="pin" size={12} />
        </button>
      {:else}
        <button class="close" title={`Close tab (${closeKey})`} tabindex="-1" onclick={() => store.closeTab(v)}>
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
      <MenuSwatches
        label="Icon"
        value={v.icon}
        swatches={[
          { value: "none", title: "No icon", none: true },
          { value: "detect", title: "Repository icon (or its initials if it has none)", icon: repoIcon },
          ...TAB_COLORS.map((c) => ({ value: c, title: c[0].toUpperCase() + c.slice(1), color: `var(--tab-${c})` })),
        ]}
        onpick={(icon) => {
          store.setTabIcon(v, icon as TabIconValue);
          menu = null;
        }}
      />
    {/snippet}
  </ContextMenu>
{/if}

{#snippet repoIcon()}
  <Icon name="repo" size={14} />
{/snippet}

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
    /* It's on the header colour, not the strip's: its close button hovers as a header bar's buttons do. */
    --bg-hover: color-mix(in srgb, var(--bg-bar) 88%, var(--fg) 12%);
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
</style>
