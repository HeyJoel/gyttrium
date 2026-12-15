<script lang="ts">
  // The window's title strip, drawn by the page so tabs can live in it.
  // macOS keeps its traffic lights (an overlay title bar, see
  // tauri.macos.conf.json); Windows has no native title bar at all
  // (tauri.windows.conf.json), so this draws its minimise, maximise and close
  // buttons. Linux keeps its native title bar, and this is a bar of its own
  // under it. Windows and Linux have no menu bar: the menu button here
  // stands in for it (see lib/appMenu.ts).
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "#lib/api.ts";
  import { mac, mod, windows } from "#lib/shortcuts.ts";
  import { APP_MENU, shortcutLabel } from "#lib/appMenu.ts";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import Icon from "./Icon.svelte";
  import TabStrip from "./TabStrip.svelte";
  import { store, BAR_COLORS, STRIP_COLORS, type Theme } from "#lib/store.svelte.ts";
  import MenuSwatches from "./MenuSwatches.svelte";
  import Mascot from "./Mascot.svelte";

  /** Runs an app menu command (the menu button, on Windows and Linux). */
  let { onmenu }: { onmenu: (id: string) => void } = $props();

  const win = getCurrentWindow();
  /** Windows caption button glyphs (Segoe Fluent Icons / Segoe MDL2 Assets). */
  const GLYPH = {
    minimize: String.fromCodePoint(0xe921),
    maximize: String.fromCodePoint(0xe922),
    restore: String.fromCodePoint(0xe923),
    close: String.fromCodePoint(0xe8bb),
  };

  // Windows and Linux: the app menu, as there's no menu bar (see lib/appMenu.ts).
  let menu = $state<{ x: number; y: number } | null>(null);
  const menuItems: MenuItem[] = APP_MENU.map((c) => ({
    label: c.label,
    hint: c.shortcut && shortcutLabel(c.shortcut),
    separator: c.separator,
    action: () => onmenu(c.id),
  }));
  function openMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { x: r.left, y: r.bottom };
  }
  // A right-click on the strip's empty space (tabs have their own menu): the
  // appearance (light or dark), the header theme and title strip colour, and
  // the way into Settings.
  let stripMenu = $state<{ x: number; y: number } | null>(null);
  const stripItems: MenuItem[] = [{ label: "Settings…", hint: `${mod},`, action: () => onmenu("settings") }];
  function onContextMenu(e: MouseEvent) {
    if (e.defaultPrevented || (e.target as HTMLElement).closest("button, input")) return;
    e.preventDefault();
    stripMenu = { x: e.clientX, y: e.clientY };
  }
  const titled = ([value, title]: readonly [string, string]) => ({ value, title });

  let maximized = $state(false);
  let fullscreen = $state(false);

  onMount(() => {
    const sync = async () => {
      if (windows) maximized = await win.isMaximized().catch(() => false);
      // Full screen hides the traffic lights, so their space goes too.
      if (mac) fullscreen = await win.isFullscreen().catch(() => false);
    };
    sync();
    const unlisten = win.onResized(sync);
    return () => {
      unlisten.then((f) => f());
    };
  });

  // macOS: the page's header drag (routes/+page.svelte) moves the window;
  // a double-click on empty space (an element marked data-strip, not a tab
  // or button) does the system's title bar action. Windows: the same
  // elements are data-tauri-drag-region, which drags (with Aero Snap) and
  // maximises on double-click.
  function onDblClick(e: MouseEvent) {
    if (mac && (e.target as HTMLElement).hasAttribute("data-strip")) api.titleBarDoubleClick().catch(() => {});
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<header
  class="toolbar titlebar"
  class:mac
  class:windows
  class:fullscreen
  class:tabbed={store.prefs.tabs}
  data-strip
  data-tauri-drag-region={windows ? "" : undefined}
  ondblclick={onDblClick}
  oncontextmenu={onContextMenu}
>
  {#if !mac}
    <button class="app-menu" title="Menu" onclick={openMenu}><Icon name="menu" /></button>
  {/if}
  {#if store.prefs.tabs}
    <TabStrip />
  {:else}
    <!-- Tabs off: hovering here shows this window as a "ghost" tab, which
         turns tabs on when clicked. It only becomes clickable after a short
         hover, so dragging or double-clicking the title bar can't hit it. -->
    <div class="ghost-zone" data-strip data-tauri-drag-region={windows ? "" : undefined}>
      <button
        class="ghost"
        title="Show this window as a tab. This turns on tabs; you can turn them off in Settings › Appearance."
        onclick={() => store.turnOnTabs()}
      >
        <Icon name="plus" size={12} />
        <span class="ghost-label">Use tabs</span>
      </button>
    </div>
    <!-- Linux's native title bar already says it. -->
    {#if mac || windows}<span class="title">Gyttrium</span>{/if}
  {/if}
  {#if store.prefs.mascot}
    <div class="mascot-slot"><Mascot /></div>
  {/if}
  {#if windows}
    <div class="controls">
      <button title="Minimise" onclick={() => win.minimize()}>{GLYPH.minimize}</button>
      <button title={maximized ? "Restore" : "Maximise"} onclick={() => win.toggleMaximize()}>
        {maximized ? GLYPH.restore : GLYPH.maximize}
      </button>
      <button class="close" title="Close" onclick={() => win.close()}>{GLYPH.close}</button>
    </div>
  {/if}
</header>
{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menuItems} onclose={() => (menu = null)} />
{/if}
{#if stripMenu}
  <ContextMenu x={stripMenu.x} y={stripMenu.y} items={stripItems} onclose={() => (stripMenu = null)}>
    {#snippet header()}
      <div class="swatch-rows">
        <MenuSwatches
          label="Appearance"
          value={store.prefs.theme}
          swatches={[
            { value: "system", title: "Match system", icon: systemIcon },
            { value: "light", title: "Light", icon: lightIcon },
            { value: "dark", title: "Dark", icon: darkIcon },
          ]}
          onpick={(theme) => store.setPref("theme", theme as Theme)}
        />
        <MenuSwatches
          label="Theme"
          value={store.prefs.barColor}
          swatches={BAR_COLORS.map((c) => ({ ...titled(c), color: `var(--theme-${c[0]})` }))}
          onpick={(id) => store.setPref("barColor", id)}
        />
        <MenuSwatches
          label="Title strip"
          value={store.prefs.stripColor}
          swatches={[
            { value: "theme", title: "Match theme", none: true },
            ...STRIP_COLORS.map((c) => ({ ...titled(c), color: `var(--strip-${c[0]})` })),
          ]}
          onpick={(id) => store.setPref("stripColor", id)}
        />
      </div>
    {/snippet}
  </ContextMenu>
{/if}

<!-- Appearance: half light, half dark; a sun; a moon. -->
{#snippet systemIcon()}
  <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.4">
    <circle cx="7" cy="7" r="5.6" />
    <path d="M7 1.4a5.6 5.6 0 0 1 0 11.2z" fill="currentColor" stroke="none" />
  </svg>
{/snippet}
{#snippet lightIcon()}
  <svg
    width="14"
    height="14"
    viewBox="0 0 14 14"
    fill="none"
    stroke="currentColor"
    stroke-width="1.4"
    stroke-linecap="round"
  >
    <circle cx="7" cy="7" r="2.6" />
    <path d="M7 .9v1.5M7 11.6v1.5M.9 7h1.5M11.6 7h1.5M2.7 2.7l1 1M10.3 10.3l1 1M2.7 11.3l1-1M10.3 3.7l1-1" />
  </svg>
{/snippet}
{#snippet darkIcon()}
  <svg
    width="14"
    height="14"
    viewBox="0 0 14 14"
    fill="none"
    stroke="currentColor"
    stroke-width="1.4"
    stroke-linejoin="round"
  >
    <path d="M11.9 8.6A5.3 5.3 0 0 1 5.4 2.1a5.3 5.3 0 1 0 6.5 6.5z" />
  </svg>
{/snippet}

<style>
  .titlebar {
    position: relative;
    /* Undo the interface zoom: the traffic lights and caption buttons don't
       scale, and neither does a browser's tab strip. */
    zoom: calc(1 / var(--ui-scale, 1));
    padding: 0;
    user-select: none;
    -webkit-user-select: none;
  }
  /* Room for the traffic lights (see trafficLightPosition): they span 13–75px,
     so this plus the strip's own 6px puts the first tab 13px after them, the
     same gap they have from the window's edge. */
  .titlebar.mac {
    padding-left: 82px;
  }
  /* With tabs: the darker frame behind them. The seam is a shadow, so the
     active tab can cover it. */
  .titlebar {
    background: var(--bg-strip, var(--bg-bar));
  }
  /* On a strip colour, the strip's controls (the menu button, the window buttons) hover and border on that
     colour, not on the header colour that .toolbar works them out from. */
  :global(:root[data-strip-color]) .titlebar {
    --bg-hover: var(--strip-hover);
    --border: color-mix(in srgb, var(--bg-strip) 80%, var(--fg) 20%);
    --border-control: color-mix(in srgb, var(--bg-strip) 65%, var(--fg) 35%);
  }
  .titlebar.tabbed {
    background: var(--bg-strip, var(--bg-frame));
    border-bottom: none;
    box-shadow: inset 0 -1px var(--divider);
  }
  .titlebar.mac.fullscreen {
    padding-left: var(--bar-pad);
  }
  /* Centred on the window, as macOS and Windows centre a title. The strip
     itself takes the clicks, for dragging and double-clicks. */
  .title {
    position: absolute;
    left: 50%;
    transform: translateX(-50%);
    font-size: 13px;
    font-weight: 600;
    color: var(--fg-dim);
    pointer-events: none;
    white-space: nowrap;
  }
  .ghost-zone {
    display: flex;
    align-items: flex-end;
    align-self: stretch;
    width: 240px;
    padding: 0 6px;
  }
  /* Fades in and rises a little, like a tab sliding up into the strip;
     hidden (and not clickable) until the pointer has rested a moment. */
  .titlebar .ghost {
    gap: 6px;
    width: auto;
    max-width: 100%;
    height: 32px;
    padding: 0 14px 0 10px;
    justify-content: flex-start;
    border: 1px dashed color-mix(in srgb, var(--fg-dim) 55%, transparent);
    border-bottom: none;
    border-radius: 8px 8px 0 0;
    background: color-mix(in srgb, var(--bg-pane) 40%, transparent);
    color: var(--fg-dim);
    font-size: 12.5px;
    opacity: 0;
    transform: translateY(6px);
    visibility: hidden;
    will-change: opacity, transform;
    transition:
      opacity 0.14s ease-in,
      transform 0.14s ease-in,
      visibility 0s 0.14s;
  }
  .ghost-zone:hover .ghost {
    opacity: 0.9;
    transform: none;
    visibility: visible;
    transition:
      opacity 0.22s cubic-bezier(0.2, 0.8, 0.2, 1) 0.12s,
      transform 0.22s cubic-bezier(0.2, 0.8, 0.2, 1) 0.12s,
      visibility 0s 0.12s;
  }
  .titlebar .ghost:hover {
    opacity: 1;
    color: var(--fg);
    background: color-mix(in srgb, var(--bg-pane) 70%, transparent);
  }
  .ghost-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Line up the menu's two rows of colours. */
  .swatch-rows {
    --swatch-label-w: 86px;
  }
  .app-menu {
    margin-left: 6px;
  }
  .controls {
    display: flex;
    align-self: stretch;
    margin-left: auto;
  }
  /* At the strip's right end, before Windows' window buttons. */
  .mascot-slot {
    display: flex;
    margin-left: auto;
    margin-right: 8px;
  }
  .mascot-slot + .controls {
    margin-left: 0;
  }
  /* Windows 11 caption buttons: 46px wide, full height, Segoe Fluent glyphs
     (Segoe MDL2 Assets on Windows 10). Overrides the header button style. */
  .titlebar .controls button {
    width: 46px;
    height: 100%;
    min-width: 0;
    padding: 0;
    border: none;
    border-radius: 0;
    background: transparent;
    color: var(--fg);
    font-family: "Segoe Fluent Icons", "Segoe MDL2 Assets", sans-serif;
    font-size: 10px;
  }
  .titlebar .controls button:hover {
    background: var(--bg-hover);
  }
  .titlebar .controls button.close:hover {
    background: var(--close-hover);
    color: var(--close-hover-fg);
  }
</style>
