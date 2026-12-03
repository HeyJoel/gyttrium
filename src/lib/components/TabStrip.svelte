<script lang="ts">
  // The tabs, and the + button after them. Sits in the title strip on macOS
  // and Windows (TitleBar.svelte), and in a bar of its own on Linux. Its
  // container draws the seam along the bottom (an inset shadow), which the
  // active tab covers so it joins the header bars below.
  import { store } from "#lib/store.svelte.ts";
  import { mac, mod, windows } from "#lib/shortcuts.ts";
  import { tildify } from "#lib/paths.ts";
  import type { View } from "#lib/view.svelte.ts";
  import Icon from "./Icon.svelte";

  const closeKey = mac ? "⌘W" : "Ctrl+W";

  function tooltip(v: View) {
    if (!v.selectedRepo) return "New tab";
    const where = v.viewRef ? `${v.viewRef} (branch)` : tildify(v.selectedWorktree ?? v.selectedRepo);
    return `${v.tabTitle}\n${where}`;
  }

  function onmousedown(e: MouseEvent, v: View) {
    // Middle-click closes (and mustn't start Windows' autoscroll).
    if (e.button === 1) e.preventDefault();
    else if (e.button === 0 && !(e.target as HTMLElement).closest(".close")) store.activate(v);
  }

  // A wheel over the tabs scrolls them sideways when they overflow.
  function onwheel(e: WheelEvent) {
    const el = e.currentTarget as HTMLElement;
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) el.scrollLeft += e.deltaY;
  }

  // Keep the active tab in sight when it changes.
  let strip: HTMLDivElement;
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
      role="tab"
      tabindex="-1"
      aria-selected={active}
      data-tab={v.id}
      title={tooltip(v)}
      onmousedown={(e) => onmousedown(e, v)}
      onauxclick={(e) => e.button === 1 && store.closeTab(v)}
    >
      <span class="label">{v.tabTitle}</span>
      <button class="close" title={`Close tab (${closeKey})`} onclick={() => store.closeTab(v)}>
        <Icon name="close" />
      </button>
    </div>
  {/each}
  <button class="new" title={`New tab (${mod}T)`} onclick={() => store.newTab()}><Icon name="plus" /></button>
</div>

<style>
  .tabs {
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
    background: color-mix(in srgb, var(--bg-bar) 50%, transparent);
    color: var(--fg);
  }
  .tab.active {
    background: var(--bg-bar);
    color: var(--fg);
  }
  /* A thin divider between neighbouring tabs, hidden next to the active or
     hovered one (they have a background of their own). */
  .tab + .tab::before {
    content: "";
    position: absolute;
    left: 0;
    top: 9px;
    bottom: 9px;
    width: 1px;
    background: var(--divider);
  }
  .tab.active::before,
  .tab.active + .tab::before,
  .tab:hover::before,
  .tab:hover + .tab::before {
    display: none;
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
  .tab .close:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .new {
    margin: 0 0 3px 4px;
    background: transparent;
  }
</style>
