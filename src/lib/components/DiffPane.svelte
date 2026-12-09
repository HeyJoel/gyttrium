<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import type { Blob } from "#lib/types.ts";
  import DiffView, { type LineMenuEvent } from "./DiffView.svelte";
  import Codicon from "./Codicon.svelte";
  import ImageDiff from "./ImageDiff.svelte";
  import DiffControls from "./DiffControls.svelte";
  import ContextMenu, { type MenuEntry } from "./ContextMenu.svelte";
  import { fileMenu, mdPreviewSource, quickEdit, webRev } from "#lib/fileMenu.ts";
  import { fileWebItems, lateWebItems, linesName } from "#lib/webMenu.ts";
  import { copyText } from "#lib/clipboard.ts";
  import { EMPTY_TREE, WORKTREE } from "#lib/types.ts";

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
    const wt = store.view.selectedWorktree;
    const cmp = store.view.pairCmp;
    if (!wt || !cmp || !file || !pair || !shown) return;
    const items: MenuEntry[] = [];
    const side = e.side === "original" ? pair.original : pair.modified;
    // A side with no file (an added file's old side, a deleted one's new side) has no lines to point at.
    const lines = side.missing ? null : e.lines;
    const old = e.side === "original";
    const path = old ? (file.oldPath ?? file.path) : file.path;
    if (lines) {
      // The old side is in the base commit. The new side is in the target, or for uncommitted changes the
      // working copy, whose line numbers match HEAD's only if the file hasn't changed.
      const rev = old ? (cmp.base === EMPTY_TREE ? null : cmp.base) : webRev(cmp, file.status);
      const dirty = !old && cmp.target === WORKTREE && pair.original.text !== pair.modified.text;
      const what = linesName(lines);
      const links = fileWebItems(wt, rev, path, false, lines, what).then((list) =>
        list.map((i) => ({
          ...i,
          ...(dirty && {
            disabled: true,
            title: "The file has uncommitted changes, so these line numbers don't match any commit",
          }),
        })),
      );
      items.push(lateWebItems(store.view.selectedRepo, links, { what, separator: false }));
    }
    items.push({
      label: "Copy",
      separator: true,
      disabled: !e.selection,
      action: () => copyText(e.selection),
    });
    if (lines) {
      const line = lines[0];
      // The new side of a working file is what's on disk.
      if (!old && shown.onDisk)
        items.push({ label: `Quick edit at line ${line}`, action: () => quickEdit(path, line) });
      // Blame the version shown: the working copy, or the commit on this side. Git can't blame a file it
      // doesn't track.
      const rev = old ? cmp.base : cmp.target === WORKTREE ? null : cmp.target;
      if (rev !== EMPTY_TREE && (old || file.status !== "?")) {
        items.push({
          label: `Blame at line ${line}`,
          action: () => (store.view.blameTarget = { path, rev, line }),
        });
      }
    }
    menu = { x: e.x, y: e.y, items };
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
