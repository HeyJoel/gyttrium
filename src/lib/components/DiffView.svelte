<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { loadMonaco, languageFor } from "$lib/monaco";
  import { store, type DiffOptions } from "$lib/store.svelte";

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
  const media = window.matchMedia("(prefers-color-scheme: dark)");
  const applyTheme = () => monaco?.editor.setTheme(media.matches ? "gw-dark" : "gw-light");

  onMount(async () => {
    monaco = await loadMonaco();
    monaco.editor.defineTheme("gw-light", {
      base: "vs",
      inherit: true,
      rules: [],
      colors: { "editor.background": "#ffffff" },
    });
    monaco.editor.defineTheme("gw-dark", {
      base: "vs-dark",
      inherit: true,
      rules: [],
      colors: { "editor.background": "#1e1f22", "editorGutter.background": "#1e1f22" },
    });
    applyTheme();
    media.addEventListener("change", applyTheme);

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
      if (pendingReveal) {
        pendingReveal = false;
        // Can reject with "no diff result available" when files are
        // switched quickly; that's harmless, the next diff reveals itself.
        try {
          const r = editor?.revealFirstDiff() as Promise<unknown> | undefined;
          r?.catch?.(() => {});
        } catch {
          /* no diff computed yet */
        }
      }
    });
    ready = true;
  });

  onDestroy(() => {
    media.removeEventListener("change", applyTheme);
    const model = editor?.getModel();
    editor?.dispose();
    model?.original.dispose();
    model?.modified.dispose();
  });

  let lastPath = "";
  $effect(() => {
    if (!ready || !monaco || !editor) return;
    const old = editor.getModel();
    const samePath = path === lastPath;
    // Live refresh of the same file: skip if nothing changed, otherwise keep
    // the scroll position rather than jumping back to the first change.
    if (samePath && old && old.original.getValue() === original && old.modified.getValue() === modified) {
      return;
    }
    const view = samePath ? editor.saveViewState() : null;
    const lang = languageFor(monaco, path);
    const o = monaco.editor.createModel(original, lang);
    const m = monaco.editor.createModel(modified, lang);
    pendingReveal = !samePath;
    editor.setModel({ original: o, modified: m });
    if (view) editor.restoreViewState(view);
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
  .monaco { position: absolute; inset: 0; }
</style>
