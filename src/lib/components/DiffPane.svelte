<script lang="ts">
  import { store } from "$lib/store.svelte";
  import type { Blob } from "$lib/types";
  import DiffView from "./DiffView.svelte";
  import Icon from "./Icon.svelte";
  // VS Code's icon font (Monaco ships it), for icons that should match VS Code.
  import "monaco-esm/base/browser/ui/codicons/codicon/codicon.css";

  let view = $state<ReturnType<typeof DiffView> | null>(null);
  // Mount Monaco lazily (first time there's text to show), then keep it alive.
  let mounted = $state(false);

  let file = $derived(store.selectedFile);
  let pair = $derived(store.pair);

  function problem(b: Blob): string | null {
    if (b.binary) return "binary";
    if (b.tooLarge) return "too large";
    return null;
  }

  let message = $derived.by(() => {
    if (!file) return store.comparison ? "Select a file to view its diff." : "";
    if (store.pairError) return null;
    if (!pair) return store.loadingPair ? "" : "";
    const p = problem(pair.original) ?? problem(pair.modified);
    if (p) {
      const size = Math.max(pair.original.size, pair.modified.size);
      return `File is ${p} (${(size / 1024).toFixed(1)} KB) — no text diff shown.`;
    }
    return null;
  });

  let showText = $derived(!!pair && !!file && message === null && !store.pairError);
  $effect(() => {
    if (showText) mounted = true;
  });

  let original = $derived(pair?.original.text ?? "");
  let modified = $derived(pair?.modified.text ?? "");

  function keydown(e: KeyboardEvent) {
    // F7 / Shift+F7 like VS Code; Alt+Up/Down as an alternative.
    if (e.key === "F7" || (e.altKey && (e.key === "ArrowDown" || e.key === "ArrowUp"))) {
      e.preventDefault();
      view?.navigate(e.shiftKey || e.key === "ArrowUp" ? "previous" : "next");
    }
  }
</script>

<svelte:window onkeydown={keydown} />

<section class="diff">
  <div class="toolbar">
    <span class="title selectable" title={file?.path}>
      {#if file}
        {#if file.oldPath}<span class="old">{file.oldPath} →</span>{/if}
        {file.path}
        {#if store.previewPath}<span class="old">· working copy vs HEAD</span>{/if}
      {:else}Diff{/if}
    </span>
    <span class="spacer"></span>
    <button title="Previous change (Shift+F7)" disabled={!showText} onclick={() => view?.navigate("previous")}>
      <Icon name="up" />
    </button>
    <button title="Next change (F7)" disabled={!showText} onclick={() => view?.navigate("next")}>
      <Icon name="down" />
    </button>
    <span class="sep"></span>
    <!-- One control: clicking anywhere switches between the two layouts. -->
    <button
      class="seg"
      title={store.diffOptions.sideBySide ? "Side by side — click for inline" : "Inline — click for side by side"}
      onclick={() => store.setDiffOption("sideBySide", !store.diffOptions.sideBySide)}
    >
      <span class:on={store.diffOptions.sideBySide}><Icon name="split" /></span>
      <span class:on={!store.diffOptions.sideBySide}><Icon name="inline" /></span>
    </button>
    <button
      class:on={store.diffOptions.ignoreWhitespace}
      title="Ignore leading/trailing whitespace"
      onclick={() => store.setDiffOption("ignoreWhitespace", !store.diffOptions.ignoreWhitespace)}
      ><span class="codicon-glyph" aria-hidden="true">&#xeb7d;</span></button
    >
    <button
      class:on={store.diffOptions.hideUnchanged}
      title="Collapse unchanged regions"
      onclick={() => store.setDiffOption("hideUnchanged", !store.diffOptions.hideUnchanged)}
      ><Icon name="fold" /></button
    >
  </div>

  <div class="body">
    {#if mounted}
      <div class="editor" class:hidden={!showText}>
        <DiffView
          bind:this={view}
          {original}
          {modified}
          path={file?.path ?? ""}
          options={store.diffOptions}
        />
      </div>
    {/if}
    {#if store.pairError}
      <div class="error">{store.pairError}</div>
    {:else if message}
      <div class="empty">{message}</div>
    {/if}
  </div>
</section>

<style>
  /* A codicon by code point (here U+EB7D "whitespace", as in VS Code's diff editor). */
  .codicon-glyph {
    font-family: codicon;
    font-size: 16px;
    line-height: 1;
    display: inline-flex;
    -webkit-font-smoothing: antialiased;
  }
  .diff {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-width: 0;
    background: var(--bg);
  }
  .old { color: var(--fg-dim); font-weight: 400; }
  .sep { width: 1px; height: 18px; background: var(--border); margin: 0 2px; }
  .seg { display: flex; gap: 0; border: 1px solid var(--border); border-radius: 6px; padding: 1px; }
  .seg span { display: inline-flex; padding: 1px 5px; border-radius: 4px; color: var(--fg-dim); }
  .seg span.on { background: var(--bg-sel); color: var(--accent); }
  .body { position: relative; flex: 1; min-height: 0; }
  .editor { position: absolute; inset: 0; }
  .editor.hidden { visibility: hidden; }
</style>
