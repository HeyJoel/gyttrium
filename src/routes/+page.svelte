<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { store } from "$lib/store.svelte";
  import Sidebar from "$lib/components/Sidebar.svelte";
  import CommitList from "$lib/components/CommitList.svelte";
  import FileList from "$lib/components/FileList.svelte";
  import DiffPane from "$lib/components/DiffPane.svelte";
  import Splitter from "$lib/components/Splitter.svelte";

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

  onMount(() => {
    store.init().catch((e) => (initError = String(e)));
    // Pick up commits/checkouts made outside the app.
    const onFocus = () => store.refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  });
</script>

<main class="app" style="grid-template-columns: {left}px 1px {middle}px 1px minmax(0, 1fr)">
  <Sidebar />
  <Splitter onresize={(d) => (left = clamp(left + d, 180, 520))} ondone={save} />
  <div class="middle" bind:this={middleEl} style="grid-template-rows: minmax(0, {history}fr) 1px minmax(0, {1 - history}fr)">
    <CommitList />
    <Splitter
      direction="horizontal"
      onresize={(d) => (history = clamp(history + d / middleEl.clientHeight, 0.15, 0.85))}
      ondone={save}
    />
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
