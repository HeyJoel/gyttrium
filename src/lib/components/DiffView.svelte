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

  /**
   * Something shown between a side's lines (a review thread): after `line` (1-based) of that side's text.
   * `render` fills the element and returns how to clean it up. Kept while its `key` (with side and line) stays
   * in the list, so it isn't rebuilt each time the list changes.
   */
  export interface LineZone {
    key: string;
    side: "original" | "modified";
    line: number;
    render: (el: HTMLElement) => () => void;
  }

  /**
   * The pointer has rested on a line number: line `line` (1-based) of a side, at `x`, `y` on screen. In the
   * inline layout a removed line, which has no number shown, counts from its place in the gutter.
   */
  export interface LineHover {
    side: "original" | "modified";
    line: number;
    x: number;
    y: number;
  }
</script>

<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import type { editor as MonacoEditor } from "monaco-editor";
  import { loadMonaco, languageFor, menuLines } from "#lib/monaco.ts";
  import { ChangeMarks } from "#lib/changeMarks.ts";
  import { store, type DiffOptions } from "#lib/store.svelte.ts";

  // A text diff in Monaco, side by side or inline, or the whole file as it is after the change, in a
  // plain editor with its changes marked in the gutter and on the scrollbar. It shares the diff's model.

  let {
    original,
    modified,
    path,
    options,
    onLineMenu,
    live = false,
    zones = [],
    canComment,
    onAddComment,
    onLineHover,
  }: {
    original: string;
    modified: string;
    path: string;
    options: DiffOptions;
    /** Given: the diff shows the caller's right-click menu, not Monaco's. */
    onLineMenu?: (e: LineMenuEvent) => void;
    /** The new side is the working copy, so the text changes as the file is saved. */
    live?: boolean;
    /** Shown between the lines (review threads). Removed lines' zones need the side-by-side layout. */
    zones?: LineZone[];
    /** Whether a line can take a new review comment; given, such lines show a + to add one on hover. */
    canComment?: (side: LineZone["side"], line: number) => boolean;
    /** The + was clicked: a comment on lines `from`–`to` (the selection, if the line is in it). */
    onAddComment?: (side: LineZone["side"], from: number, to: number) => void;
    /** Given: called when the pointer rests on a line number, and with null when it leaves it. */
    onLineHover?: (h: LineHover | null) => void;
  } = $props();

  type Monaco = Awaited<ReturnType<typeof loadMonaco>>;
  let el: HTMLDivElement;
  let fileEl: HTMLDivElement;
  let monaco: Monaco | null = null;
  let editor: ReturnType<Monaco["editor"]["createDiffEditor"]> | null = null;
  let fileEditor: ReturnType<Monaco["editor"]["create"]> | null = null;
  let marks: ChangeMarks | null = null;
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
    marks = new ChangeMarks(monaco, fileEditor, () => editor?.getModel()?.original ?? null);
    editor.onDidUpdateDiff(() => {
      updateMarks();
      // The first event after a new file comes before its diff is computed.
      if (!pendingReveal || !editor?.getLineChanges()) return;
      pendingReveal = false;
      if (current && current.tookMs === null) current.tookMs = performance.now() - current.started;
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
    addCommentButton(editor.getOriginalEditor(), "original");
    addCommentButton(editor.getModifiedEditor(), "modified");
    addCommentButton(fileEditor, "modified");
    for (const ed of [editor.getOriginalEditor(), editor.getModifiedEditor(), fileEditor]) linesFromGutter(ed);
    if (onLineHover) {
      watchLineNumbers(editor.getOriginalEditor(), "original");
      watchLineNumbers(editor.getModifiedEditor(), "modified");
      watchLineNumbers(fileEditor, "modified");
    }
    ready = true;
  });

  onDestroy(() => {
    hoverOff();
    clearTimeout(dimTimer);
    clearTimeout(giveUpTimer);
    const top = scroller()?.getScrollTop();
    if (current && top !== undefined) view.scroll.diff = { key: placeKey(), top };
    for (const p of placed) p.stop();
    placed = [];
    marks?.dispose();
    fileEditor?.dispose();
    editor?.dispose();
    if (current) free(current);
    forgetKept();
  });

  type TextModel = ReturnType<Monaco["editor"]["createModel"]>;

  // --- recent slow diffs ---
  // Flicking between a few files (or commits) whose diffs are slow to work out: each comes back at once, where
  // it was scrolled to. Only diffs that took a while are kept, and only a few, for as long as this diff view
  // is on screen (a tab in the background has none). Monaco holds a worked-out diff in a view model; one made
  // here is ours to dispose, as Monaco never frees a view model it was given.

  /** A diff that took longer than this to work out is worth keeping. Most take 20–40 ms. */
  const SLOW_MS = 150;
  /** How many slow diffs are kept, besides the one on screen. */
  const KEEP = 4;
  /** Bigger files (both sides' characters together) aren't kept. */
  const MAX_KEEP_CHARS = 2_000_000;

  interface Loaded {
    path: string;
    vm: MonacoEditor.IDiffEditorViewModel;
    /** When it was opened, and how long its diff took (null until it's done). */
    started: number;
    tookMs: number | null;
    /** Where it was scrolled to when it was put away, and in which view. */
    place: { shown: "diff" | "file"; top: number } | null;
  }
  /** The diff on screen. */
  let current: Loaded | null = null;
  /** Slow diffs put away, oldest first. */
  let kept: Loaded[] = [];

  const isSlow = (d: Loaded) => d.tookMs !== null && d.tookMs >= SLOW_MS;
  const sameText = (model: TextModel, text: string) =>
    model.getValueLength() === text.length && model.getValue() === text;
  const holds = (d: Loaded) =>
    d.path === path && sameText(d.vm.model.original, original) && sameText(d.vm.model.modified, modified);

  function free(d: Loaded) {
    d.vm.dispose();
    d.vm.model.original.dispose();
    d.vm.model.modified.dispose();
  }
  function forgetKept() {
    for (const d of kept) free(d);
    kept = [];
  }
  /** Note where the diff on screen is scrolled to, before another replaces it. */
  function savePlace(d: Loaded) {
    const top = scroller()?.getScrollTop();
    d.place = top === undefined ? null : { shown, top };
  }
  /**
   * A diff taken off screen: keep it if it was slow to work out, else free it. Only once the editors show
   * another, as Monaco complains if a model is disposed while it's still attached.
   */
  function putAway(d: Loaded) {
    const size = d.vm.model.original.getValueLength() + d.vm.model.modified.getValueLength();
    if (!isSlow(d) || size > MAX_KEEP_CHARS) return free(d);
    kept.push(d);
    if (kept.length > KEEP) free(kept.shift()!);
  }
  function showLoaded(d: Loaded) {
    // The editors drop their view zones with their model.
    modelTick++;
    current = d;
    editor!.setModel(d.vm);
    fileEditor?.setModel(d.vm.model.modified);
    marks?.clear();
  }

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

  $effect(() => {
    if (!ready || !monaco || !editor) return;
    const cur = current;
    if (cur && holds(cur)) return;

    // Back to a slow diff put away a moment ago: show it as it was, where it was scrolled to. Covered for the
    // frames until its layout settles, so it doesn't show at the top first.
    const back = kept.find(holds);
    if (back) {
      kept = kept.filter((d) => d !== back);
      if (cur) savePlace(cur);
      restoreTop = null;
      pendingReveal = false;
      startComputing();
      showLoaded(back);
      if (cur) putAway(cur);
      updateMarks();
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          if (current !== back) return;
          doneComputing();
          if (back.place?.shown === shown) scroller()?.setScrollTop(back.place.top);
        }),
      );
      return;
    }

    // Live refresh of the same file (it changed on disk, or a commit moved
    // it): update the text in place, so an unchanged file doesn't redraw and
    // a changed one keeps your place rather than jumping to the first change.
    // A slow diff is kept instead (it may be a commit you'll flick back to),
    // and the new text opens fresh, still where you were. Not a working file's,
    // though: each save would cover the diff again, and its old text won't come back.
    const samePath = cur?.path === path;
    if (cur && samePath && (live || !isSlow(cur))) {
      const { original: o, modified: m } = cur.vm.model;
      setText(o, original);
      setText(m, modified);
      return;
    }
    if (samePath) restoreTop = scroller()?.getScrollTop() ?? null;
    // A different file: the saved place was for another one.
    else if (cur) restoreTop = null;

    const lang = languageFor(monaco, path);
    const o = monaco.editor.createModel(original, lang);
    const m = monaco.editor.createModel(modified, lang);
    const next: Loaded = {
      path,
      vm: editor.createViewModel({ original: o, modified: m }),
      started: performance.now(),
      tookMs: null,
      place: null,
    };
    if (cur) savePlace(cur);
    pendingReveal = true;
    startComputing();
    showLoaded(next);
    if (cur) putAway(cur);
  });

  // Kept diffs were worked out with the old settings, and Monaco would redo them all at once in the background.
  $effect(() => {
    void options.ignoreWhitespace;
    void options.hideUnchanged;
    untrack(forgetKept);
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

  // --- zones between the lines (review threads) ---
  /** Bumped when the editors get another model, which drops their zones. */
  let modelTick = $state(0);
  interface Placed {
    /** key, side and line together. */
    id: string;
    ed: MonacoEditor.ICodeEditor;
    zoneId: string;
    /** The line it's after (0: the top). */
    line: number;
    /** What's laid over it. */
    overlay: HTMLElement;
    stop: () => void;
  }
  let placed: Placed[] = [];
  let placedFor = "";

  /** The editor a zone's side is shown in, if that side is on screen. */
  function zoneEditor(side: LineZone["side"]): MonacoEditor.ICodeEditor | null {
    if (shown === "file") return side === "modified" ? fileEditor : null;
    if (side === "original") return options.layout === "inline" ? null : (editor?.getOriginalEditor() ?? null);
    return editor?.getModifiedEditor() ?? null;
  }

  function removeZone(p: Placed) {
    p.ed.changeViewZones((a) => a.removeZone(p.zoneId));
    p.stop();
  }

  let overlaySeq = 0;

  /** Pass a wheel over something laid on the editor on to the editor, so it scrolls as if over the text. */
  function forwardWheel(el: HTMLElement, ed: MonacoEditor.ICodeEditor) {
    el.addEventListener(
      "wheel",
      (e) => {
        const delegate = (ed as unknown as { delegateScrollFromMouseWheelEvent?: (e: WheelEvent) => void })
          .delegateScrollFromMouseWheelEvent;
        if (delegate) delegate.call(ed, e);
        else {
          e.preventDefault();
          ed.setScrollTop(ed.getScrollTop() + e.deltaY);
        }
      },
      { passive: false },
    );
  }

  /** A side of a split diff narrower than this has its cards span both sides. */
  const SIDE_MIN = 480;
  /** A card narrower than this past the line numbers covers them instead. */
  const CARD_MIN = 360;

  /**
   * A zone is only space between the lines: Monaco draws zones under its text layer, where nothing in them can
   * be clicked. What's shown is laid over the editor instead, in the diff's container, and moved to the zone's
   * place as it scrolls (`onDomNodeTop`); off screen, Monaco moves it far away.
   */
  function addZone(z: LineZone, ed: MonacoEditor.ICodeEditor, id: string): Placed {
    const overlay = document.createElement("div");
    overlay.className = "gw-zone-overlay";
    const inner = document.createElement("div");
    inner.className = "gw-zone";
    overlay.appendChild(inner);
    // Clicks and keys in it are its own: Monaco would otherwise take them (moving its cursor, or running its key
    // bindings while you type a reply). The wheel scrolls the editor.
    const own = (e: Event) => e.stopPropagation();
    for (const type of ["mousedown", "mouseup", "click", "dblclick", "contextmenu", "pointerdown", "keydown", "keyup"])
      overlay.addEventListener(type, own);
    forwardWheel(overlay, ed);
    const cleanUp = z.render(inner);
    // In the diff's own container rather than the editor, so in a side-by-side diff it can reach across both sides.
    const box = (ed.getDomNode()?.closest(".monaco") as HTMLElement | null) ?? ed.getDomNode()!;
    box.appendChild(overlay);
    /** Where the editor is in the container (layout pixels, like Monaco's). */
    const offset = () => {
      let top = 0;
      let left = 0;
      for (let n: HTMLElement | null = ed.getDomNode(); n && n !== box; n = n.offsetParent as HTMLElement | null) {
        top += n.offsetTop;
        left += n.offsetLeft;
      }
      return { top, left };
    };
    let zoneTop = -100000;
    // On its own side when that has room; across the whole diff when it's narrow (a small window, or a large
    // interface size), as the other side has a gap of the same height there (Monaco lines the sides up). It
    // starts past the line numbers, so they still mark where the lines are, unless that leaves it too narrow:
    // then it covers them (the zone leaves them blank).
    const place = () => {
      const li = ed.getLayoutInfo();
      const at = offset();
      overlay.style.top = `${at.top + zoneTop}px`;
      const span = li.width < SIDE_MIN && box.clientWidth - li.width >= 40;
      const left = span ? 0 : at.left;
      const room = (span ? box.clientWidth : li.width) - li.verticalScrollbarWidth;
      const indent = room - li.contentLeft >= CARD_MIN ? li.contentLeft : 6;
      overlay.style.left = `${left + indent}px`;
      overlay.style.width = `${Math.max(160, room - indent - 6)}px`;
    };
    place();
    const layoutSub = ed.onDidLayoutChange(place);
    const zone: MonacoEditor.IViewZone = {
      afterLineNumber: Math.min(z.line, ed.getModel()?.getLineCount() ?? z.line),
      heightInPx: 40,
      domNode: document.createElement("div"),
      suppressMouseDown: true,
      onDomNodeTop: (top) => {
        zoneTop = top;
        overlay.style.top = `${offset().top + top}px`;
      },
    };
    let zoneId = "";
    ed.changeViewZones((a) => (zoneId = a.addZone(zone)));
    // The zone takes its content's height, as it changes (a reply box opening, a new comment). In layout
    // pixels, as Monaco's zone heights are (not the zoomed ones a bounding rect gives).
    const fit = () => {
      const h = inner.offsetHeight;
      if (h <= 0 || Math.abs((zone.heightInPx ?? 0) - h) < 1) return;
      zone.heightInPx = h;
      ed.changeViewZones((a) => a.layoutZone(zoneId));
    };
    const ro = new ResizeObserver(fit);
    ro.observe(inner);
    return {
      id,
      ed,
      zoneId,
      line: z.line,
      overlay,
      stop: () => {
        ro.disconnect();
        layoutSub.dispose();
        overlay.remove();
        cleanUp();
      },
    };
  }

  /**
   * A click (or drag down) on the line numbers selects whole lines, which Monaco ends at the start of the
   * next line, leaving the cursor there: its number lit and Quick edit opening on it. End the selection at
   * the end of the last line clicked instead. A drag up already leaves the cursor on the first line.
   */
  function linesFromGutter(ed: MonacoEditor.ICodeEditor) {
    if (!monaco) return;
    const m = monaco;
    let fromGutter = false;
    ed.onMouseDown((e) => (fromGutter = e.target.type === m.editor.MouseTargetType.GUTTER_LINE_NUMBERS));
    ed.onMouseUp(() => {
      if (!fromGutter) return;
      fromGutter = false;
      const sel = ed.getSelection();
      const model = ed.getModel();
      if (!sel || !model || sel.getDirection() !== m.SelectionDirection.LTR) return;
      if (sel.endColumn !== 1 || sel.endLineNumber <= sel.startLineNumber) return;
      const end = sel.endLineNumber - 1;
      ed.setSelection(new m.Selection(sel.startLineNumber, sel.startColumn, end, model.getLineMaxColumn(end)));
    });
  }

  // --- resting on a line number (`onLineHover`) ---
  /** How long the pointer rests on a line number before it counts. Moving on to the next line then counts at once. */
  const HOVER_MS = 450;
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;
  /** The line under the pointer, and whether it has been reported. */
  let hovering: LineHover | null = null;
  let hoverShown = false;

  function hoverAt(h: LineHover) {
    if (hovering && hovering.side === h.side && hovering.line === h.line) return;
    hovering = h;
    if (hoverShown) return onLineHover?.(h);
    clearTimeout(hoverTimer);
    hoverTimer = setTimeout(() => {
      hoverShown = true;
      if (hovering) onLineHover?.(hovering);
    }, HOVER_MS);
  }
  function hoverOff() {
    clearTimeout(hoverTimer);
    hovering = null;
    if (!hoverShown) return;
    hoverShown = false;
    onLineHover?.(null);
  }

  /** Report the pointer resting on `ed`'s line numbers, which are `side`'s lines, and removed lines inline. */
  function watchLineNumbers(ed: MonacoEditor.ICodeEditor, side: LineHover["side"]) {
    if (!monaco) return;
    const T = monaco.editor.MouseTargetType;
    ed.onMouseMove((e) => {
      const { clientX: x, clientY: y } = e.event.browserEvent;
      let at: LineHover | null = null;
      if (e.target.type === T.GUTTER_LINE_NUMBERS && e.target.position)
        at = { side, line: e.target.position.lineNumber, x, y };
      else if (e.target.type === T.GUTTER_VIEW_ZONE && side === "modified" && ed !== fileEditor) {
        const line = removedLineAt(e.target.element, e.target.detail.afterLineNumber, y);
        if (line) at = { side: "original", line, x, y };
      }
      if (at) hoverAt(at);
      else hoverOff();
    });
    ed.onMouseLeave(hoverOff);
    ed.onDidScrollChange(hoverOff);
    ed.onDidChangeModel(hoverOff);
    ed.onDidChangeModelContent(hoverOff);
  }

  /**
   * The old side's line at `y` in the inline layout, where removed lines are shown between the new side's,
   * after line `after`, with no numbers of their own. `el` is what's under the pointer in their gutter.
   */
  function removedLineAt(el: Element | null, after: number, y: number): number | null {
    const margin =
      el?.closest(".inline-deleted-margin-view-zone") ?? el?.querySelector(".inline-deleted-margin-view-zone");
    if (!margin || !editor) return null;
    // A removal's lines go after the line before its new lines, or before the line after it if it has none.
    const c = editor
      .getLineChanges()
      ?.find(
        (c) =>
          c.originalEndLineNumber > 0 &&
          (c.modifiedEndLineNumber ? c.modifiedStartLineNumber - 1 : c.modifiedStartLineNumber) === after,
      );
    if (!c) return null;
    const from = c.originalStartLineNumber;
    const rows = wrappedRows(from, c.originalEndLineNumber);
    const total = rows.reduce((a, b) => a + b, 0);
    // As a share of the zone's height, which the interface scale (a zoom on the page) leaves as it is.
    const r = margin.getBoundingClientRect();
    const row = Math.floor(((y - r.top) / r.height) * total);
    for (let i = 0, end = 0; i < rows.length; i++) if (row < (end += rows[i])) return from + i;
    return null;
  }

  /**
   * How many rows each of the old side's lines `from`–`to` takes when shown removed in the inline layout:
   * wrapped as the new side wraps, as Monaco does. Monaco has no public way to ask, so if it can't be
   * reached, one each (exact unless the lines wrap).
   */
  function wrappedRows(from: number, to: number): number[] {
    const ones = Array.from({ length: to - from + 1 }, () => 1);
    const original = editor?.getModel()?.original;
    const ed = editor?.getModifiedEditor();
    if (!original || !ed || ed.getOption(monaco!.editor.EditorOption.wordWrap) === "off") return ones;
    try {
      type Breaks = { addRequest(line: number, prev: null): void; finalize(): ({ breakOffsets: number[] } | null)[] };
      const vm = (
        ed as unknown as { _getViewModel?(): { createLineBreaksComputer?(ctx: object): Breaks } }
      )._getViewModel?.();
      const breaks = vm?.createLineBreaksComputer?.({
        getLineContent: (l: number) => original.getLineContent(l),
        getLineInjectedText: () => null,
      });
      if (!breaks) return ones;
      for (let l = from; l <= to; l++) breaks.addRequest(l, null);
      const out = breaks.finalize().map((b) => (b ? b.breakOffsets.length : 1));
      return out.length === ones.length ? out : ones;
    } catch {
      return ones;
    }
  }

  /**
   * The + beside a line that can take a review comment, shown while the pointer is on that line (as on GitHub).
   * Clicking it starts a comment on the line, or on the selected lines if it's among them.
   */
  function addCommentButton(ed: MonacoEditor.ICodeEditor, side: LineZone["side"]) {
    if (!monaco) return;
    const T = monaco.editor.MouseTargetType;
    const btn = document.createElement("button");
    btn.className = "gw-add-comment";
    btn.title = "Add a review comment (on the selected lines, if this line is one of them)";
    btn.textContent = "+";
    const id = `gw-add-${++overlaySeq}`;
    ed.addOverlayWidget({ getId: () => id, getDomNode: () => btn, getPosition: () => null });
    let line = 0;
    const hide = () => {
      btn.style.display = "none";
      line = 0;
    };
    hide();
    const over = [T.CONTENT_TEXT, T.CONTENT_EMPTY, T.GUTTER_LINE_NUMBERS, T.GUTTER_LINE_DECORATIONS];
    ed.onMouseMove((e) => {
      if (e.target.type === T.OVERLAY_WIDGET && e.target.element && btn.contains(e.target.element)) return;
      const l = e.target.position?.lineNumber;
      if (!l || !over.includes(e.target.type) || !canComment?.(side, l)) return hide();
      if (l === line) return;
      line = l;
      const li = ed.getLayoutInfo();
      const h = ed.getOption(monaco!.editor.EditorOption.lineHeight);
      btn.style.display = "";
      btn.style.top = `${ed.getTopForLineNumber(l) - ed.getScrollTop()}px`;
      btn.style.left = `${Math.max(0, li.contentLeft - 20)}px`;
      btn.style.height = btn.style.width = `${h}px`;
    });
    ed.onMouseLeave(hide);
    ed.onDidScrollChange(hide);
    forwardWheel(btn, ed);
    btn.addEventListener("mousedown", (e) => {
      e.preventDefault(); // keep the selection
      e.stopPropagation();
    });
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      if (!line) return;
      let from = line;
      let to = line;
      const sel = ed.getSelection();
      if (sel && !sel.isEmpty()) {
        // A selection ending at the start of a line doesn't take that line in.
        const end =
          sel.endColumn === 1 && sel.endLineNumber > sel.startLineNumber ? sel.endLineNumber - 1 : sel.endLineNumber;
        if (line >= sel.startLineNumber && line <= end) [from, to] = [sel.startLineNumber, end];
      }
      hide();
      onAddComment?.(side, from, to);
    });
  }

  // Keep the zones in step with the list, the model and the layout: unchanged ones stay as they are.
  $effect(() => {
    const list = zones;
    const at = `${modelTick}\n${shown}\n${options.layout}`;
    if (!ready || !editor || !fileEditor) return;
    untrack(() => {
      if (at !== placedFor) {
        for (const p of placed) removeZone(p);
        placed = [];
        placedFor = at;
      }
      const wanted = new Map<string, LineZone>();
      for (const z of list) wanted.set(`${z.key}\n${z.side}\n${z.line}`, z);
      const keep: Placed[] = [];
      for (const p of placed) {
        if (wanted.has(p.id)) {
          keep.push(p);
          wanted.delete(p.id);
        } else removeZone(p);
      }
      for (const [id, z] of wanted) {
        const ed = zoneEditor(z.side);
        if (ed) keep.push(addZone(z, ed, id));
      }
      placed = keep;
    });
  });

  /**
   * Whether lines `from`–`to` of a side are in a change or within `context` lines of one: what sites take
   * review comments on (the lines their diffs show). False until the diff is worked out.
   */
  export function nearChange(side: LineZone["side"], from: number, to: number, context = 3): boolean {
    for (const c of editor?.getLineChanges() ?? []) {
      const [start, end] =
        side === "original"
          ? [c.originalStartLineNumber, c.originalEndLineNumber]
          : [c.modifiedStartLineNumber, c.modifiedEndLineNumber];
      // A side with no lines in the change (end 0) has it after line `start`.
      const hi = end || start;
      if (to >= start - context && from <= hi + context) return true;
    }
    return false;
  }

  /** Bring a zone (by key) into view. */
  export function revealZone(key: string) {
    const p = placed.find((x) => x.id.startsWith(key + "\n"));
    const line = p ? Number(p.id.split("\n")[2]) : null;
    if (!p || line === null) return;
    if (line === 0) p.ed.setScrollTop(0);
    else p.ed.revealLineInCenter(line);
  }

  /** The zone last gone to with `navigateZones`, by key. */
  let zoneAt: string | null = null;

  /**
   * Go to the next or previous zone, in the order they're shown, from the last one gone to if it's still on
   * screen, else from the top (next) or bottom (previous) of the view. Wraps at the ends. Returns its key.
   */
  export function navigateZones(dir: "next" | "previous"): string | null {
    // Monaco lines up a diff's two sides, so either side's positions put them in one order.
    const at = placed
      .map((p, i) => ({ p, i, top: p.line === 0 ? -1 : p.ed.getTopForLineNumber(p.line) }))
      .sort((a, b) => a.top - b.top || a.i - b.i);
    if (!at.length) return null;
    const ed = at[0].p.ed;
    const scroll = ed.getScrollTop();
    const height = ed.getLayoutInfo().height;
    const cur = at.findIndex((a) => zoneAt !== null && a.p.id.startsWith(zoneAt + "\n"));
    const seen = cur >= 0 && at[cur].top >= scroll - 1 && at[cur].top <= scroll + height;
    let next: number;
    if (seen) next = (cur + (dir === "next" ? 1 : at.length - 1)) % at.length;
    else if (dir === "next") {
      next = at.findIndex((a) => a.top >= scroll - 1);
      if (next < 0) next = 0;
    } else {
      next = at.findLastIndex((a) => a.top <= scroll + height);
      if (next < 0) next = at.length - 1;
    }
    const { p, top } = at[next];
    // Its line a little below the top, with the card under it.
    p.ed.setScrollTop(top < 0 ? 0 : Math.max(0, top - height / 4));
    for (const q of placed) q.overlay.classList.remove("gw-flash");
    void p.overlay.offsetWidth; // restart the animation
    p.overlay.classList.add("gw-flash");
    zoneAt = p.id.split("\n")[0];
    return zoneAt;
  }

  // --- the whole-file view ---

  /** The first line of each change in the new version, in order (for a deletion, the line before it). */
  function changeStarts(): number[] {
    return (editor?.getLineChanges() ?? []).map((c) => Math.max(1, c.modifiedStartLineNumber));
  }

  /** Mark the changes in the file view: bars beside added and changed lines, a notch where lines were removed. */
  function updateMarks() {
    if (shown === "diff") return;
    marks?.set(editor?.getLineChanges() ?? null);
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

  /** The new side's line the text cursor is on, if the cursor is in the new side (the editor has the focus). */
  export function cursorLine(): number | undefined {
    const ed = zoneEditor("modified");
    return ed?.hasTextFocus() ? ed.getPosition()?.lineNumber : undefined;
  }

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
    /* Cards placed over the editor (zones) are clipped to it. */
    overflow: hidden;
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
  /* What's shown in a zone: a card under its line, laid over the gap the zone leaves (see addZone). */
  .monaco :global(.gw-zone-overlay) {
    position: absolute;
    top: -100000px;
    /* Over the editor's layers, under the cover shown while a diff is worked out. */
    z-index: 60;
  }
  /* A zone just gone to, so the eye finds it. */
  .monaco :global(.gw-zone-overlay.gw-flash .gw-zone > *) {
    animation: gw-flash 1.2s ease-out;
  }
  @keyframes -global-gw-flash {
    from {
      box-shadow: 0 0 0 2px var(--accent);
    }
    to {
      box-shadow: 0 0 0 2px transparent;
    }
  }
  /* The + that starts a review comment on the line under the pointer. */
  .monaco :global(.gw-add-comment) {
    position: absolute;
    display: grid;
    place-items: center;
    padding: 0;
    border: none;
    border-radius: 4px;
    background: var(--accent);
    color: var(--bg);
    font: 600 14px/1 var(--sans);
    cursor: pointer;
    z-index: 5;
  }
  .monaco :global(.gw-add-comment:hover) {
    filter: brightness(1.15);
  }
  .monaco :global(.gw-zone) {
    max-width: 760px;
    padding: 6px 12px 6px 4px;
    cursor: auto;
    user-select: text;
    -webkit-user-select: text;
  }
</style>
