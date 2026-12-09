<script lang="ts" module>
  /**
   * A right-click on the text: which side (the whole-file view shows the modified one), its lines (null
   * on a deleted line in the inline layout, which is in neither side's numbering), and the selected text.
   */
  export interface LineMenuEvent {
    x: number;
    y: number;
    side: "original" | "modified";
    lines: [number, number] | null;
    selection: string;
  }
</script>

<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { editor as MonacoEditor } from "monaco-editor";
  import { loadMonaco, languageFor, MARK_COLORS, menuLines } from "#lib/monaco.ts";
  import { store, type DiffOptions } from "#lib/store.svelte.ts";

  // A text diff in Monaco, side by side or inline, or the whole file as it is after the change, in a
  // plain editor with its changes marked in the gutter and on the scrollbar. It shares the diff's model.

  let {
    original,
    modified,
    path,
    options,
    onLineMenu,
  }: {
    original: string;
    modified: string;
    path: string;
    options: DiffOptions;
    /** Given: the diff shows the caller's right-click menu, not Monaco's. */
    onLineMenu?: (e: LineMenuEvent) => void;
  } = $props();

  type Monaco = Awaited<ReturnType<typeof loadMonaco>>;
  let el: HTMLDivElement;
  let fileEl: HTMLDivElement;
  let monaco: Monaco | null = null;
  let editor: ReturnType<Monaco["editor"]["createDiffEditor"]> | null = null;
  let fileEditor: ReturnType<Monaco["editor"]["create"]> | null = null;
  let marks: MonacoEditor.IEditorDecorationsCollection | null = null;
  let ready = $state(false);
  let pendingReveal = false;

  // A new file's text shows at once, but its diff is worked out in Monaco's worker, which can take a moment
  // for a big rewrite. Until then nothing is marked, and the view is about to jump to the first change, so
  // it's covered: at once, so it can't be scrolled or selected, and dimmed with a spinner if it takes more
  // than a moment (a quick diff shouldn't flash).
  const DIM_AFTER_MS = 150;
  /** If the diff never comes (Monaco stops trying after 5 s and shows what it has), uncover the text anyway. */
  const GIVE_UP_MS = 10_000;
  let computing = $state(false);
  let dim = $state(false);
  let dimTimer: ReturnType<typeof setTimeout> | undefined;
  let giveUpTimer: ReturnType<typeof setTimeout> | undefined;
  function startComputing() {
    clearTimeout(dimTimer);
    clearTimeout(giveUpTimer);
    computing = true;
    dim = false;
    dimTimer = setTimeout(() => (dim = true), DIM_AFTER_MS);
    giveUpTimer = setTimeout(doneComputing, GIVE_UP_MS);
  }
  function doneComputing() {
    clearTimeout(dimTimer);
    clearTimeout(giveUpTimer);
    computing = dim = false;
  }

  /** What's on screen: the diff, or the whole file. */
  let shown: "diff" | "file" = $derived(options.layout === "file" ? "file" : "diff");
  /** The editor that scrolls what's shown. */
  const scroller = () => (shown === "diff" ? editor?.getModifiedEditor() : fileEditor);

  // Where this tab's diff was scrolled to: put back if it shows the same
  // file and text again (each tab gets its own DiffView).
  const view = store.view;
  const placeKey = () => `${path}\n${original.length}\n${modified.length}\n${shown}`;
  const savedPlace = view.scroll.diff;
  let restoreTop = savedPlace && savedPlace.key === placeKey() ? savedPlace.top : null;

  onMount(async () => {
    monaco = await loadMonaco();

    const common = {
      readOnly: true,
      automaticLayout: true,
      minimap: { enabled: false },
      scrollBeyondLastLine: false,
      fontFamily: getComputedStyle(document.documentElement).getPropertyValue("--mono"),
      mouseWheelZoom: false, // handled app-wide (Cmd/Ctrl + scroll)
      renderLineHighlight: "none" as const,
      stickyScroll: { enabled: true },
      scrollbar: { alwaysConsumeMouseWheel: false },
      contextmenu: !onLineMenu,
    };
    fileEditor = monaco.editor.create(fileEl, { ...common, model: null, lineDecorationsWidth: 12 });
    marks = fileEditor.createDecorationsCollection();
    editor = monaco.editor.createDiffEditor(el, {
      ...common,
      originalEditable: false,
      renderOverviewRuler: true,
      diffAlgorithm: "advanced",
      useInlineViewWhenSpaceIsLimited: false,
      // Inline mode: show only the new file's line numbers (no old-number
      // column). Supported by Monaco but missing from its public typings.
      ...({ hideOriginalLineNumbers: true } as object),
      renderGutterMenu: false,
      experimental: { showMoves: true },
    });
    editor.onDidUpdateDiff(() => {
      updateMarks();
      // The first event after a new file comes before its diff is computed.
      if (!pendingReveal || !editor?.getLineChanges()) return;
      pendingReveal = false;
      // Wait for the diff's layout (the padding that lines the two sides up,
      // collapsed regions) before scrolling, or the change lands off screen.
      const target = editor?.getModel();
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          // Another file came meanwhile: its own diff uncovers it.
          if (!editor || editor.getModel() !== target) return;
          // Uncovered in the same frame as the scroll below, so the jump is never seen.
          doneComputing();
          if (restoreTop !== null) {
            scroller()?.setScrollTop(restoreTop);
            restoreTop = null;
            return;
          }
          if (shown === "diff") {
            const first = editor.getLineChanges()?.[0];
            if (!first) return;
            // A pure deletion has no modified lines; its start is where it was.
            editor.getModifiedEditor().revealLineInCenterIfOutsideViewport(Math.max(1, first.modifiedStartLineNumber));
          } else {
            const first = changeStarts()[0];
            if (first) showLine(first);
          }
        }),
      );
    });
    if (onLineMenu) {
      const zones = [monaco.editor.MouseTargetType.CONTENT_VIEW_ZONE, monaco.editor.MouseTargetType.GUTTER_VIEW_ZONE];
      const listen = (ed: MonacoEditor.ICodeEditor, side: LineMenuEvent["side"]) =>
        ed.onContextMenu((e) => {
          e.event.preventDefault();
          const sel = ed.getSelection();
          onLineMenu?.({
            x: e.event.browserEvent.clientX,
            y: e.event.browserEvent.clientY,
            side,
            lines: zones.includes(e.target.type) ? null : menuLines(ed, e),
            selection: sel ? (ed.getModel()?.getValueInRange(sel) ?? "") : "",
          });
        });
      listen(editor.getOriginalEditor(), "original");
      listen(editor.getModifiedEditor(), "modified");
      listen(fileEditor, "modified");
    }
    ready = true;
  });

  onDestroy(() => {
    clearTimeout(dimTimer);
    clearTimeout(giveUpTimer);
    const top = scroller()?.getScrollTop();
    if (lastPath && top !== undefined) view.scroll.diff = { key: placeKey(), top };
    const model = editor?.getModel();
    fileEditor?.dispose();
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
    startComputing();
    editor.setModel({ original: o, modified: m });
    fileEditor?.setModel(m);
    marks?.clear();
    lastPath = path;
    old?.original.dispose();
    old?.modified.dispose();
  });

  // The whole webview is zoomed by the interface scale, so divide it back out
  // to keep the code at exactly the chosen pixel size.
  $effect(() => {
    if (!ready || !editor) return;
    const { diffFontSize, uiScale } = store.prefs;
    const size = { fontSize: diffFontSize / uiScale, lineHeight: Math.round(diffFontSize * 1.5) / uiScale };
    editor.updateOptions(size);
    fileEditor?.updateOptions(size);
  });

  $effect(() => {
    if (!ready || !editor) return;
    const wordWrap = store.wrapsLines(path) ? "on" : "off";
    fileEditor?.updateOptions({ wordWrap });
    editor.updateOptions({
      renderSideBySide: options.layout !== "inline",
      ignoreTrimWhitespace: options.ignoreWhitespace,
      // Both sides wrap, and Monaco keeps their lines lined up.
      wordWrap,
      hideUnchangedRegions: {
        enabled: options.hideUnchanged,
        contextLineCount: 4,
        minimumLineCount: 6,
        revealLineCount: 20,
      },
    });
  });

  // --- the whole-file view ---

  /** The first line of each change in the new version, in order (for a deletion, the line before it). */
  function changeStarts(): number[] {
    return (editor?.getLineChanges() ?? []).map((c) => Math.max(1, c.modifiedStartLineNumber));
  }

  /** Mark the changes in the file view: bars beside added and changed lines, a notch where lines were removed. */
  function updateMarks() {
    if (!monaco || !marks || shown === "diff") return;
    const lane = monaco.editor.OverviewRulerLane.Left;
    const mark = (kind: "add" | "del" | "mod", from: number, to: number, cls: string) => ({
      range: new monaco!.Range(from, 1, to, 1),
      options: {
        isWholeLine: true,
        linesDecorationsClassName: `gw-mark ${kind} ${cls}`,
        overviewRuler: { color: { id: MARK_COLORS[kind] }, position: lane },
      },
    });
    marks.set(
      (editor?.getLineChanges() ?? []).map((c) => {
        const start = c.modifiedStartLineNumber;
        // Removed lines: a notch under the line before them, or over line 1 if they were at the top.
        if (!c.modifiedEndLineNumber) return start ? mark("del", start, start, "below") : mark("del", 1, 1, "above");
        return mark(c.originalEndLineNumber ? "mod" : "add", start, c.modifiedEndLineNumber, "bar");
      }),
    );
  }

  /** Put the file view's cursor on a line and bring it into view. */
  function showLine(line: number) {
    fileEditor?.setPosition({ lineNumber: line, column: 1 });
    fileEditor?.revealLineInCenterIfOutsideViewport(line);
  }

  // Switching between the diff and the file view keeps your place: the line at the top stays at the top.
  // Both show the new version's lines (the diff scrolls with its new side).
  let lastShown: typeof shown | null = null;
  $effect(() => {
    const now = shown;
    if (!ready || !editor || !fileEditor) return;
    const prev = lastShown;
    lastShown = now;
    if (now === "file") updateMarks();
    if (prev === null || prev === now) return;
    const from = prev === "diff" ? editor.getModifiedEditor() : fileEditor;
    const to = now === "diff" ? editor.getModifiedEditor() : fileEditor;
    const line = from.getVisibleRanges()[0]?.startLineNumber ?? 1;
    // The newly shown editor lays out on the next frame. A diff then adds its padding and deleted lines,
    // which would push the line down, so keep it at the top while that settles.
    requestAnimationFrame(() => {
      const put = () => to.setScrollTop(to.getTopForLineNumber(line));
      put();
      const sub = to.onDidContentSizeChange(put);
      setTimeout(() => sub.dispose(), 500);
    });
  });

  export function navigate(dir: "next" | "previous") {
    if (shown !== "diff") {
      if (!fileEditor) return;
      const starts = changeStarts();
      if (!starts.length) return;
      // From the cursor if it's on screen, else from the edge of the view you're heading past.
      const vis = fileEditor.getVisibleRanges();
      const first = vis[0]?.startLineNumber ?? 1;
      const last = vis[vis.length - 1]?.endLineNumber ?? first;
      const pos = fileEditor.getPosition()?.lineNumber ?? 1;
      const cur = pos >= first && pos <= last ? pos : dir === "next" ? first - 1 : last + 1;
      const target =
        dir === "next"
          ? (starts.find((l) => l > cur) ?? starts[0])
          : ([...starts].reverse().find((l) => l < cur) ?? starts[starts.length - 1]);
      showLine(target);
      return;
    }
    try {
      editor?.goToDiff(dir);
    } catch {
      /* no diff computed yet */
    }
  }
</script>

<div class="monaco" class:hidden={shown !== "diff"} bind:this={el}></div>
<div class="monaco" class:hidden={shown === "diff"} bind:this={fileEl}></div>
{#if computing}
  <div class="computing" class:dim aria-busy="true" aria-label="Comparing…">
    {#if dim}<span class="spinner" aria-hidden="true"></span>{/if}
  </div>
{/if}

<style>
  .monaco {
    position: absolute;
    inset: 0;
    /* Keeps Monaco's own layers (z-indexes up to 50 or so) under the cover below. */
    isolation: isolate;
  }
  /* Over the text while its diff is worked out: takes the pointer and wheel at once, dims after a moment. */
  .computing {
    position: absolute;
    inset: 0;
    z-index: 1;
    display: grid;
    place-items: center;
    cursor: progress;
    transition: background-color 0.15s;
  }
  .computing.dim {
    background: color-mix(in srgb, var(--bg-pane) 55%, transparent);
  }
  .computing .spinner {
    width: 22px;
    height: 22px;
    border-width: 3px;
  }
  .hidden {
    /* Monaco's GPU-composited layers can still draw through visibility: hidden in WebKit; opacity hides
       them too, and unlike display: none it keeps the editor laid out, so it comes back where it was. */
    visibility: hidden;
    opacity: 0;
  }
  /* The file view's change marks, in the space between the line numbers and the text. */
  .monaco :global(.gw-mark.bar) {
    width: 3px !important;
    margin-left: 4px;
  }
  .monaco :global(.gw-mark.bar.add) {
    background: var(--add);
  }
  .monaco :global(.gw-mark.bar.del) {
    background: var(--del);
  }
  .monaco :global(.gw-mark.bar.mod) {
    background: var(--mod);
  }
  /* A notch on the line boundary where lines were removed. */
  .monaco :global(.gw-mark.below::after),
  .monaco :global(.gw-mark.above::after) {
    content: "";
    position: absolute;
    left: 4px;
    border-top: 4px solid transparent;
    border-bottom: 4px solid transparent;
    border-left: 5px solid var(--del);
    z-index: 9;
  }
  .monaco :global(.gw-mark.below::after) {
    bottom: -4px;
  }
  .monaco :global(.gw-mark.above::after) {
    top: -4px;
  }
</style>
