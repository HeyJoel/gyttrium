<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { loadMonaco, languageFor } from "#lib/monaco.ts";
  import { store, type DiffOptions } from "#lib/store.svelte.ts";

  let {
    original,
    modified,
    path,
    options,
  }: { original: string; modified: string; path: string; options: DiffOptions } = $props();

  type Monaco = Awaited<ReturnType<typeof loadMonaco>>;
  let el: HTMLDivElement;
  let monaco: Monaco | null = null;
  let editor: ReturnType<Monaco["editor"]["createDiffEditor"]> | null = null;
  let ready = $state(false);
  let pendingReveal = false;

  // Where this tab's diff was scrolled to: put back if it shows the same
  // file and text again (each tab gets its own DiffView).
  const view = store.view;
  const placeKey = () => `${path}\n${original.length}\n${modified.length}`;
  const savedPlace = view.scroll.diff;
  let restoreTop = savedPlace && savedPlace.key === placeKey() ? savedPlace.top : null;

  onMount(async () => {
    monaco = await loadMonaco();

    editor = monaco.editor.createDiffEditor(el, {
      readOnly: true,
      originalEditable: false,
      automaticLayout: true,
      minimap: { enabled: false },
      scrollBeyondLastLine: false,
      fontFamily: getComputedStyle(document.documentElement).getPropertyValue("--mono"),
      mouseWheelZoom: false, // handled app-wide (Cmd/Ctrl + scroll)
      renderLineHighlight: "none",
      renderOverviewRuler: true,
      diffAlgorithm: "advanced",
      useInlineViewWhenSpaceIsLimited: false,
      // Inline mode: show only the new file's line numbers (no old-number
      // column). Supported by Monaco but missing from its public typings.
      ...({ hideOriginalLineNumbers: true } as object),
      renderGutterMenu: false,
      stickyScroll: { enabled: true },
      experimental: { showMoves: true },
      scrollbar: { alwaysConsumeMouseWheel: false },
    });
    editor.onDidUpdateDiff(() => {
      // The first event after a new file comes before its diff is computed.
      if (!pendingReveal || !editor?.getLineChanges()) return;
      pendingReveal = false;
      // Wait for the diff's layout (the padding that lines the two sides up,
      // collapsed regions) before scrolling, or the change lands off screen.
      const target = editor?.getModel();
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          if (!editor || editor.getModel() !== target) return;
          if (restoreTop !== null) {
            editor.getModifiedEditor().setScrollTop(restoreTop);
            restoreTop = null;
            return;
          }
          const first = editor.getLineChanges()?.[0];
          if (!first) return;
          // A pure deletion has no modified lines; its start is where it was.
          editor.getModifiedEditor().revealLineInCenterIfOutsideViewport(Math.max(1, first.modifiedStartLineNumber));
        }),
      );
    });
    ready = true;
  });

  onDestroy(() => {
    if (editor && lastPath) view.scroll.diff = { key: placeKey(), top: editor.getModifiedEditor().getScrollTop() };
    const model = editor?.getModel();
    editor?.dispose();
    model?.original.dispose();
    model?.modified.dispose();
  });

  type TextModel = ReturnType<Monaco["editor"]["createModel"]>;

  /**
   * Change a model's text by replacing only the part that differs, so the
   * lines around it (and the scroll position) stay put. No-op if unchanged.
   */
  function setText(model: TextModel, text: string) {
    const cur = model.getValue();
    if (cur === text || !monaco) return;
    const max = Math.min(cur.length, text.length);
    let a = 0;
    while (a < max && cur.charCodeAt(a) === text.charCodeAt(a)) a++;
    let b = 0;
    while (b < max - a && cur.charCodeAt(cur.length - 1 - b) === text.charCodeAt(text.length - 1 - b)) b++;
    const s = model.getPositionAt(a);
    const e = model.getPositionAt(cur.length - b);
    model.applyEdits([
      {
        range: new monaco.Range(s.lineNumber, s.column, e.lineNumber, e.column),
        text: text.slice(a, text.length - b),
      },
    ]);
  }

  let lastPath = "";
  $effect(() => {
    if (!ready || !monaco || !editor) return;
    const old = editor.getModel();
    // Live refresh of the same file (it changed on disk, or a commit moved
    // it): update the text in place, so an unchanged file doesn't redraw and
    // a changed one keeps your place rather than jumping to the first change.
    if (path === lastPath && old) {
      setText(old.original, original);
      setText(old.modified, modified);
      return;
    }
    // A different file: the saved place was for another one.
    if (lastPath) restoreTop = null;
    const lang = languageFor(monaco, path);
    const o = monaco.editor.createModel(original, lang);
    const m = monaco.editor.createModel(modified, lang);
    pendingReveal = true;
    editor.setModel({ original: o, modified: m });
    lastPath = path;
    old?.original.dispose();
    old?.modified.dispose();
  });

  // The whole webview is zoomed by the interface scale, so divide it back out
  // to keep the code at exactly the chosen pixel size.
  $effect(() => {
    if (!ready || !editor) return;
    const { diffFontSize, uiScale } = store.prefs;
    editor.updateOptions({
      fontSize: diffFontSize / uiScale,
      lineHeight: Math.round(diffFontSize * 1.5) / uiScale,
    });
  });

  $effect(() => {
    if (!ready || !editor) return;
    editor.updateOptions({
      renderSideBySide: options.sideBySide,
      ignoreTrimWhitespace: options.ignoreWhitespace,
      // Both sides wrap, and Monaco keeps their lines lined up.
      wordWrap: store.wrapsLines(path) ? "on" : "off",
      hideUnchangedRegions: {
        enabled: options.hideUnchanged,
        contextLineCount: 4,
        minimumLineCount: 6,
        revealLineCount: 20,
      },
    });
  });

  export function navigate(dir: "next" | "previous") {
    try {
      editor?.goToDiff(dir);
    } catch {
      /* no diff computed yet */
    }
  }
</script>

<div class="monaco" bind:this={el}></div>

<style>
  .monaco {
    position: absolute;
    inset: 0;
  }
</style>
