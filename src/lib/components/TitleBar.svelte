<script lang="ts">
  // The window's title strip on macOS and Windows, drawn by the page so tabs
  // can live in it. macOS keeps its traffic lights (an overlay title bar,
  // see tauri.macos.conf.json); Windows has no native title bar at all
  // (tauri.windows.conf.json), so this draws its minimise, maximise and close
  // buttons. Linux keeps its native title bar, and this isn't shown.
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "#lib/api.ts";
  import { mac, windows } from "#lib/shortcuts.ts";

  const win = getCurrentWindow();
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
  // a double-click on empty space does the system's title bar action.
  // Windows: data-tauri-drag-region drags (with Aero Snap) and maximises on
  // double-click.
  function onDblClick(e: MouseEvent) {
    if (mac && e.target === e.currentTarget) api.titleBarDoubleClick().catch(() => {});
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<header
  class="toolbar titlebar"
  class:mac
  class:windows
  class:fullscreen
  data-tauri-drag-region={windows ? "" : undefined}
  ondblclick={onDblClick}
>
  <span class="title">Gyttrium</span>
  {#if windows}
    <div class="controls">
      <button title="Minimise" onclick={() => win.minimize()}>&#xE921;</button>
      <button title={maximized ? "Restore" : "Maximise"} onclick={() => win.toggleMaximize()}>
        {maximized ? "" : ""}
      </button>
      <button class="close" title="Close" onclick={() => win.close()}>&#xE8BB;</button>
    </div>
  {/if}
</header>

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
  /* Room for the traffic lights (see trafficLightPosition). */
  .titlebar.mac {
    padding-left: 78px;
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
  .controls {
    display: flex;
    align-self: stretch;
    margin-left: auto;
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
    background: #c42b1c;
    color: #fff;
  }
</style>
