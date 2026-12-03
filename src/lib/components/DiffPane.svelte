<script lang="ts">
  import { isProse, store } from "#lib/store.svelte.ts";
  import type { Blob } from "#lib/types.ts";
  import DiffView from "./DiffView.svelte";
  import Codicon from "./Codicon.svelte";
  import ImageDiff from "./ImageDiff.svelte";

  let view = $state<ReturnType<typeof DiffView> | null>(null);
  // Mount Monaco lazily (first time there's text to show), then keep it alive.
  let mounted = $state(false);

  let file = $derived(store.view.selectedFile);
  let pair = $derived(store.view.pair);

  function problem(b: Blob): string | null {
    if (b.binary) return "binary";
    if (b.tooLarge) return "too large";
    return null;
  }

  // Raster images get a visual before/after instead of "binary file".
  const IMAGE = /\.(png|jpe?g|gif|webp|bmp|ico|avif)$/i;
  let isImage = $derived(!!file && IMAGE.test(file.path));

  let message = $derived.by(() => {
    if (!file) return store.view.comparison ? "Select a file to view its diff." : "";
    if (isImage) return null;
    if (store.view.pairError) return null;
    if (!pair) return store.view.loadingPair ? "" : "";
    const p = problem(pair.original) ?? problem(pair.modified);
    if (p) {
      const size = Math.max(pair.original.size, pair.modified.size);
      return `File is ${p} (${(size / 1024).toFixed(1)} KB) — no text diff shown.`;
    }
    return null;
  });

  let showText = $derived(!!pair && !!file && !isImage && message === null && !store.view.pairError);
  $effect(() => {
    if (showText) mounted = true;
  });

  // The open file's path, which decides whether its diff wraps (prose or code).
  let wrapPath = $derived(pair ? (store.view.pairPath ?? "") : "");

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
    <span class="lead"><Codicon name="compareChanges" size={15} /></span>
    <span class="title selectable" title={file?.path}>
      {#if file}
        {#if file.oldPath}<span class="old">{file.oldPath} →</span>{/if}
        {file.path}
        {#if store.view.previewPath}<span class="old">· working copy vs HEAD</span>{/if}
      {:else}Diff{/if}
    </span>
    <span class="spacer"></span>
    <button title="Previous change (Shift+F7)" disabled={!showText} onclick={() => view?.navigate("previous")}>
      <Codicon name="arrowUp" />
    </button>
    <button title="Next change (F7)" disabled={!showText} onclick={() => view?.navigate("next")}>
      <Codicon name="arrowDown" />
    </button>
    <span class="sep"></span>
    <button
      class:on={store.diffOptions.hideUnchanged}
      title="Collapse unchanged regions"
      onclick={() => store.setDiffOption("hideUnchanged", !store.diffOptions.hideUnchanged)}
    >
      <Codicon name={store.diffOptions.hideUnchanged ? "mapFilled" : "map"} />
    </button>
    <button
      class:on={wrapPath && store.wrapsLines(wrapPath)}
      disabled={!showText || !wrapPath}
      title={wrapPath && isProse(wrapPath)
        ? "Wrap long lines (prose files: Markdown, text)"
        : "Wrap long lines (code files)"}
      onclick={() => wrapPath && store.toggleWrap(wrapPath)}
    >
      <Codicon name="wordWrap" />
    </button>
    <button
      class:on={store.diffOptions.ignoreWhitespace}
      title="Ignore leading/trailing whitespace"
      onclick={() => store.setDiffOption("ignoreWhitespace", !store.diffOptions.ignoreWhitespace)}
    >
      <Codicon name="whitespace" />
    </button>
    <!-- One control: clicking anywhere switches between the two layouts. -->
    <button
      class="seg"
      title={store.diffOptions.sideBySide ? "Side by side — click for inline" : "Inline — click for side by side"}
      onclick={() => store.setDiffOption("sideBySide", !store.diffOptions.sideBySide)}
    >
      <span class:on={store.diffOptions.sideBySide}><Codicon name="diffSideBySide" /></span>
      <span class:on={!store.diffOptions.sideBySide}><Codicon name="diffSingle" /></span>
    </button>
  </div>

  <div class="body">
    {#if mounted}
      <div class="editor" class:hidden={!showText}>
        <DiffView bind:this={view} {original} {modified} path={wrapPath} options={store.diffOptions} />
      </div>
    {/if}
    {#if isImage && file && store.view.pairCmp && store.view.selectedWorktree}
      <ImageDiff
        worktree={store.view.selectedWorktree}
        base={store.view.pairCmp.base}
        target={store.view.pairCmp.target}
        path={file.path}
        oldPath={file.oldPath}
      />
    {:else if store.view.pairError}
      <div class="error">{store.view.pairError}</div>
    {:else if message}
      <div class="empty">{message}</div>
    {/if}
  </div>
</section>

<style>
  /* Leading pane icon, like the branch icon on the history header. */
  .lead {
    display: inline-flex;
    flex: none;
  }
  .diff {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-width: 0;
    background: var(--bg);
  }
  .old {
    color: var(--fg-dim);
    font-weight: 400;
  }
  .sep {
    width: 1px;
    height: 18px;
    background: var(--border);
    margin: 0 2px;
  }
  .body {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .editor {
    position: absolute;
    inset: 0;
  }
  .editor.hidden {
    visibility: hidden;
  }
</style>
