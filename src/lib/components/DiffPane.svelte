<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import type { Blob } from "#lib/types.ts";
  import DiffView, { type LineMenuEvent } from "./DiffView.svelte";
  import Codicon from "./Codicon.svelte";
  import ImageDiff from "./ImageDiff.svelte";
  import DiffControls from "./DiffControls.svelte";
  import ContextMenu, { type MenuEntry } from "./ContextMenu.svelte";
  import { diffLineItems, editAccess, fileMenu, mdPreviewSource, webRev } from "#lib/fileMenu.ts";
  import { WORKTREE } from "#lib/types.ts";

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
    // The whole-file view shows the file after the change, and a deleted file has none.
    if (file.status === "D" && store.diffOptions.layout === "file") return "This file was deleted.";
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

  // What the shown diff was loaded against: the selection's comparison, or the working copy for a file
  // previewed from the browser (which may have no changes to revert). Working files are on disk, except
  // deletions (as in the file list's menu).
  let shown = $derived.by(() => {
    if (!file) return null;
    const cmp = store.view.pairCmp;
    return {
      path: file.path,
      isDir: false,
      canRevert: cmp?.target === WORKTREE && file.status !== "",
      onDisk: store.view.showsWorkingFiles(cmp) && file.status !== "D",
      rev: webRev(cmp, file.status),
      edit: editAccess(cmp, file.status),
    };
  });
  // A Markdown file gets a Preview button: of the working copy, or the version in the commit shown.
  let preview = $derived(shown && mdPreviewSource(shown));

  // --- header right-click menu: the shown file's actions (the toolbar has the diff's options) ---
  let menu = $state<{ x: number; y: number; items: MenuEntry[] } | null>(null);
  async function headMenu(e: MouseEvent) {
    e.preventDefault();
    if (!shown) return;
    const items = await fileMenu(shown);
    menu = { x: e.clientX, y: e.clientY, items };
  }

  // --- right-click on the text: what's about the lines clicked (the header's menu has the file's) ---
  function lineMenu(e: LineMenuEvent) {
    const cmp = store.view.pairCmp;
    if (!cmp || !file || !pair || !shown) return;
    menu = { x: e.x, y: e.y, items: diffLineItems(e, { cmp, file, pair, onDisk: shown.onDisk, edit: shown.edit }) };
  }

  function keydown(e: KeyboardEvent) {
    if (store.view.historyTarget) return; // the History dialog's diff has the keys
    // F7 / Shift+F7 like VS Code; Alt+Up/Down as an alternative.
    if (e.key === "F7" || (e.altKey && (e.key === "ArrowDown" || e.key === "ArrowUp"))) {
      e.preventDefault();
      view?.navigate(e.shiftKey || e.key === "ArrowUp" ? "previous" : "next");
    }
  }
</script>

<svelte:window onkeydown={keydown} />

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<section class="diff">
  <div class="toolbar" role="group" aria-label="Diff header" oncontextmenu={headMenu}>
    <span class="lead"><Codicon name="compareChanges" size={15} /></span>
    <span class="title selectable" title={file?.path}>
      {#if file}
        {#if file.oldPath}<span class="old">{file.oldPath} →</span>{/if}
        {file.path}
        {#if store.view.previewPath}<span class="old">· working copy vs HEAD</span>{/if}
      {:else}Diff{/if}
    </span>
    <span class="spacer"></span>
    {#if preview}
      <button title="Preview Markdown" onclick={() => (store.view.mdPreviewTarget = preview)}>
        <Codicon name="markdown" />
      </button>
      <span class="sep" role="separator"></span>
    {/if}
    <DiffControls {view} {showText} {wrapPath} />
  </div>

  <div class="body">
    {#if mounted}
      <div class="editor" class:hidden={!showText}>
        <DiffView
          bind:this={view}
          {original}
          {modified}
          path={wrapPath}
          options={store.diffOptions}
          onLineMenu={lineMenu}
          live={store.view.pairCmp?.target === WORKTREE}
        />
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
    /* Monaco's GPU-composited layers can still draw through visibility: hidden in WebKit; opacity hides
       them too, and unlike display: none it keeps the editor laid out, so it comes back where it was. */
    visibility: hidden;
    opacity: 0;
  }
</style>
