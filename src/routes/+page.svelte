<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { store } from "$lib/store.svelte";
  import Sidebar from "$lib/components/Sidebar.svelte";
  import CommitList from "$lib/components/CommitList.svelte";
  import FileList from "$lib/components/FileList.svelte";
  import DiffPane from "$lib/components/DiffPane.svelte";
  import Splitter from "$lib/components/Splitter.svelte";
  import Icon from "$lib/components/Icon.svelte";

  function loadSizes() {
    try {
      return { left: 260, middle: 620, history: 0.6, ...JSON.parse(localStorage.getItem("gw.sizes") ?? "{}") };
    } catch {
      return { left: 260, middle: 620, history: 0.6 };
    }
  }
  const initial = loadSizes();
  let left = $state<number>(initial.left);
  let middle = $state<number>(initial.middle);
  /** Fraction of the middle column given to the history list. */
  let history = $state<number>(initial.history);
  let middleEl: HTMLDivElement;
  let initError = $state<string | null>(null);

  const save = () => {
    try {
      localStorage.setItem("gw.sizes", JSON.stringify({ left, middle, history }));
    } catch {}
  };
  const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

  const RAIL = 34;
  let docked = $derived(store.layout.sidebarDocked);
  let collapsedHistory = $derived(store.layout.historyCollapsed);

  function windowKey(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "b") {
      e.preventDefault();
      store.toggleSidebar();
    }
  }
  let wt = $derived(store.currentWorktree);

  onMount(() => {
    store.init().catch((e) => (initError = String(e)));
    // Pick up commits/checkouts made outside the app.
    const onFocus = () => store.refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  });
</script>

<svelte:window onkeydown={windowKey} />

<main
  class="app"
  style="grid-template-columns: {docked ? left : RAIL}px 1px {middle}px 1px minmax(0, 1fr)"
>
  {#if docked}
    <Sidebar />
    <Splitter onresize={(d) => (left = clamp(left + d, 180, 520))} ondone={save} />
  {:else}
    <button class="rail" title="Show sidebar (⌘B)" onclick={() => store.toggleSidebar()}>
      <Icon name="sidebar" />
      {#if wt}<span class="rail-label">{wt.branch ?? wt.head?.slice(0, 7)}</span>{/if}
    </button>
    <div class="sep"></div>
  {/if}
  <div
    class="middle"
    bind:this={middleEl}
    style="grid-template-rows: {collapsedHistory
      ? 'auto 1px minmax(0, 1fr)'
      : `minmax(0, ${history}fr) 1px minmax(0, ${1 - history}fr)`}"
  >
    <CommitList />
    {#if collapsedHistory}
      <div class="sep"></div>
    {:else}
      <Splitter
        direction="horizontal"
        onresize={(d) => (history = clamp(history + d / middleEl.clientHeight, 0.15, 0.85))}
        ondone={save}
      />
    {/if}
    <FileList />
  </div>
  <Splitter onresize={(d) => (middle = clamp(middle + d, 360, window.innerWidth - left - 300))} ondone={save} />
  <DiffPane />
</main>

{#if store.toast}<div class="toast" role="status">{store.toast}</div>{/if}

{#if initError}<div class="error init">{initError}</div>{/if}

<style>
  .app {
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    height: 100vh;
    width: 100vw;
    overflow: hidden;
  }
  .middle {
    display: grid;
    /* Hard-limit both tracks: without minmax(0, …) long file lists or paths
       can stretch the column past its width and slide under the diff pane. */
    grid-template-columns: minmax(0, 1fr);
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .app > :global(:not(.splitter)) { min-width: 0; min-height: 0; overflow: hidden; }
  .sep { background: var(--border); }
  .rail {
    flex-direction: column;
    justify-content: flex-start;
    gap: 10px;
    padding: 10px 0;
    border-radius: 0;
    background: var(--bg-pane);
    color: var(--fg-dim);
  }
  .rail:hover { background: var(--bg-hover); color: var(--fg); }
  .rail-label {
    writing-mode: vertical-rl;
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-height: 70vh;
  }
  .toast {
    position: fixed;
    bottom: 16px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 300;
    padding: 6px 14px;
    border-radius: 7px;
    background: var(--fg);
    color: var(--bg);
    font-size: 12.5px;
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.2);
    pointer-events: none;
  }
  .init { position: fixed; bottom: 8px; left: 8px; right: 8px; }
</style>
