<script lang="ts">
  import { dialogFocus } from "#lib/dialogFocus.ts";
  import { onDestroy, onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store, isProse } from "#lib/store.svelte.ts";
  import { loadMonaco, languageFor } from "#lib/monaco.ts";
  import { errMsg } from "#lib/helpers.ts";
  import { mod } from "#lib/shortcuts.ts";
  import Icon from "./Icon.svelte";
  import Codicon from "./Codicon.svelte";
  import MarkdownView from "./MarkdownView.svelte";
  import { isMarkdown } from "#lib/markdown.ts";
  import { ChangeMarks } from "#lib/changeMarks.ts";
  import type { EditMarks } from "#lib/fileMenu.ts";

  // A quick editor for one working file: small tweaks before a commit.
  // `line`: where to put the cursor, if not where a kept draft had it. `marks`: what its lines are marked
  // against, if not HEAD (see `EditMarks`).
  let { path, line, marks: marksAgainst }: { path: string; line?: number; marks?: EditMarks } = $props();

  type Monaco = Awaited<ReturnType<typeof loadMonaco>>;
  type Editor = ReturnType<Monaco["editor"]["create"]>;
  type TextModel = ReturnType<Monaco["editor"]["createModel"]>;

  // This tab's view: the editor belongs to it even if another tab is shown.
  const view = store.view;
  const wt = view.selectedWorktree;

  let el: HTMLDivElement;
  let diffEl: HTMLDivElement;
  let editor: Editor | null = null;
  let monaco: Monaco | null = null;
  let error = $state<string | null>(null);
  let loaded = $state(false);
  let saving = $state(false);
  let dirty = $state(false);
  /** Set when the file mixes line endings, which Monaco makes all the same. */
  let eolNote = $state<string | null>(null);

  // What's on disk, as of the last read or save.
  let bom = false;
  let version = "";
  let savedAlt = 0;
  /** The text as last read or saved, kept with a draft for its undo history. */
  let textAtSave = "";
  /**
   * Set when the user closes the editor on purpose (saved, or edits
   * discarded), so no draft is kept. Plain, not $state: teardown code sees
   * state as it was before the change that closed the editor.
   */
  let noDraft = false;

  // Markdown files can show a live preview beside the text.
  let markdown = $derived(isMarkdown(path));
  let showPreview = $derived(markdown && store.prefs.editPreview);
  /** The text the preview shows: the editor's, a moment after typing stops. */
  let previewText = $state("");
  let previewTimer = 0;
  /**
   * Above this many characters the live preview is off: re-rendering the
   * whole page after each pause in typing would make typing stutter.
   */
  const LIVE_PREVIEW_MAX = 1_000_000;
  let tooBigToPreview = $state(false);

  // Lines changed since the last commit (or since `marksAgainst`) are marked beside the text (a hover shows
  // what they were). The changes come from a diff editor that's never shown, between the committed text and
  // the editor's own.
  let differ: ReturnType<Monaco["editor"]["createDiffEditor"]> | null = null;
  let headModel: TextModel | null = null;
  let marks: ChangeMarks | null = null;

  const changedOnDisk = "The file has changed on disk since it was opened.";

  /** Line endings as Monaco would write them, and whether they were mixed. */
  function lineEndings(text: string) {
    const crlf = (text.match(/\r\n/g) ?? []).length;
    const lf = (text.match(/(?<!\r)\n/g) ?? []).length;
    const cr = (text.match(/\r(?!\n)/g) ?? []).length;
    const kinds = [crlf, lf, cr].filter((n) => n > 0).length;
    // Monaco's own rule: CRLF if more than half the line breaks have a CR.
    const eol = crlf + cr > (crlf + lf + cr) / 2 ? "CRLF" : "LF";
    return kinds > 1 ? `This file mixes line endings; saving makes them all ${eol}.` : null;
  }

  onMount(async () => {
    if (!wt) return;
    try {
      // Unsaved edits kept when the tab was switched away from come back.
      const draft = view.editDraft?.path === path ? view.editDraft : null;
      const file = draft ?? (await api.readTextFile(wt, path));
      if (draft) view.editDraft = null;
      bom = file.bom;
      version = file.version;
      eolNote = lineEndings(file.text);
      monaco = await loadMonaco();
      const { diffFontSize, uiScale } = store.prefs;
      const ed = monaco.editor.create(el, {
        value: draft ? draft.original : file.text,
        language: languageFor(monaco, path),
        automaticLayout: true,
        minimap: { enabled: false },
        scrollBeyondLastLine: false,
        stickyScroll: { enabled: true },
        wordWrap: store.wrapsLines(path) ? "on" : "off",
        fontFamily: getComputedStyle(document.documentElement).getPropertyValue("--mono"),
        fontSize: diffFontSize / uiScale,
        lineHeight: Math.round(diffFontSize * 1.5) / uiScale,
        mouseWheelZoom: false, // handled app-wide (Cmd/Ctrl + scroll)
        scrollbar: { alwaysConsumeMouseWheel: false },
        lineDecorationsWidth: 12, // room for the change marks
      });
      const model = ed.getModel()!;
      savedAlt = model.getAlternativeVersionId();
      textAtSave = model.getValue();
      // A draft goes in as an edit, so undo can take it back to the file.
      if (draft) model.pushEditOperations([], [{ range: model.getFullModelRange(), text: draft.text }], () => null);
      tooBigToPreview = model.getValueLength() > LIVE_PREVIEW_MAX;
      if (markdown && !tooBigToPreview) previewText = model.getValue();
      ed.onDidChangeModelContent(() => {
        dirty = model.getAlternativeVersionId() !== savedAlt;
        // Only the Markdown preview uses the text, so don't copy it otherwise.
        if (!markdown) return;
        clearTimeout(previewTimer);
        const length = model.getValueLength();
        tooBigToPreview = length > LIVE_PREVIEW_MAX;
        if (tooBigToPreview) return;
        // Bigger files cost more to render, so wait longer before doing it.
        const delay = length > 100_000 ? 500 : 150;
        previewTimer = window.setTimeout(() => (previewText = model.getValue()), delay);
      });
      dirty = model.getAlternativeVersionId() !== savedAlt;
      ed.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => save());
      // Monaco keeps Esc for itself, so close from here too, unless Esc has
      // a job in the editor: closing find, or dropping extra cursors.
      ed.addCommand(monaco.KeyCode.Escape, close, "!findWidgetVisible && !editorHasMultipleSelections");
      const start = line ? { lineNumber: line, column: 1 } : draft?.position;
      if (start) {
        ed.setPosition(start);
        ed.revealPositionInCenter(start);
      }
      ed.focus();
      editor = ed;
      differ = monaco.editor.createDiffEditor(diffEl, {
        readOnly: true,
        renderSideBySide: false,
        diffAlgorithm: "advanced",
        ignoreTrimWhitespace: false, // any change to a line marks it
        // Never seen, so it draws as little as it can.
        minimap: { enabled: false },
        renderOverviewRuler: false,
        lineNumbers: "off",
        folding: false,
        renderIndicators: false,
        renderMarginRevertIcon: false,
        experimental: { showMoves: false },
      });
      // The committed text is plain text (colouring it too would double the work on a big file); the card
      // shown on a mark colours it in the editor's language.
      marks = new ChangeMarks(
        monaco,
        ed,
        () => headModel,
        () => ed.getModel()?.getLanguageId() ?? "plaintext",
      );
      differ.onDidUpdateDiff(() => marks?.set(differ?.getLineChanges() ?? null));
      view.closeEditor = close;
      loaded = true;
    } catch (e) {
      error = errMsg(e);
    }
  });

  onDestroy(() => {
    // Leaving with unsaved edits (another tab, or closing it): keep them on
    // the view, so opening this file again picks up where it was.
    const model = editor?.getModel();
    if (editor && model && dirty && !noDraft) {
      view.editDraft = {
        path,
        original: textAtSave,
        text: model.getValue(),
        bom,
        version,
        position: editor.getPosition() ?? { lineNumber: 1, column: 1 },
      };
    }
    if (view.closeEditor === close) view.closeEditor = null;
    clearTimeout(previewTimer);
    marks?.dispose();
    differ?.dispose();
    headModel?.dispose();
    editor?.dispose();
    model?.dispose();
  });

  $effect(() => {
    if (!loaded || !editor) return;
    const { diffFontSize, uiScale } = store.prefs;
    editor.updateOptions({
      wordWrap: store.wrapsLines(path) ? "on" : "off",
      fontSize: diffFontSize / uiScale,
      lineHeight: Math.round(diffFontSize * 1.5) / uiScale,
    });
  });

  // The file changed on disk with no edits here (or this was its own save):
  // show what's there now.
  let lastTick = view.fsTick;
  $effect(() => {
    const tick = view.fsTick;
    if (tick === lastTick || !loaded) return;
    lastTick = tick;
    if (!dirty && !saving) reload();
  });

  // What the file is compared with: read when the editor opens, and again when the worktree's HEAD moves (a
  // commit, checkout or reset), not on every change on disk.
  const head = $derived(store.worktrees[view.selectedRepo ?? ""]?.find((w) => w.path === wt)?.head ?? null);
  let headSeen: string | null | undefined;
  $effect(() => {
    const h = head;
    if (!loaded || h === headSeen) return;
    headSeen = h;
    loadHead();
  });
  /** Bumped by each loadHead, so an older read that answers late is dropped. */
  let headRun = 0;

  /**
   * Read the file as of the last commit (or `marksAgainst`) and compare the text with it. A file not in it
   * isn't marked.
   */
  async function loadHead() {
    if (!wt) return;
    const run = ++headRun;
    let text: string | null;
    try {
      const at = marksAgainst ?? { rev: "HEAD", oldPath: undefined };
      text = (await api.readTextAt(wt, at.rev, at.oldPath ?? path)).replace(/^\uFEFF/, "");
    } catch {
      text = null; // new, or no commits yet: every line would be marked, which says nothing
    }
    if (run !== headRun || !monaco || !editor || !differ) return;
    if (text === null) {
      if (!headModel) return;
      differ.setModel(null);
      marks?.clear();
      headModel.dispose();
      headModel = null;
    } else if (headModel) {
      if (headModel.getValueLength() !== text.length || headModel.getValue() !== text) headModel.setValue(text);
    } else {
      headModel = monaco.editor.createModel(text, "plaintext");
      differ.setModel({ original: headModel, modified: editor.getModel()! });
    }
  }

  async function reload() {
    if (!wt || !editor) return;
    const model = editor.getModel()!;
    try {
      const file = await api.readTextFile(wt, path);
      if (file.version === version || dirty || !editor) return;
      bom = file.bom;
      version = file.version;
      eolNote = lineEndings(file.text);
      // As an edit, so the cursor and scroll stay where they are.
      model.pushEditOperations([], [{ range: model.getFullModelRange(), text: file.text }], () => null);
      savedAlt = model.getAlternativeVersionId();
      textAtSave = file.text;
      dirty = false;
    } catch {
      /* gone or no longer text: saving will say so */
    }
  }

  /** Save the text; with `then: "close"`, close the editor once it's saved. */
  async function save(overwrite = false, then?: "close") {
    if (!wt || !editor || saving) return;
    const model = editor.getModel()!;
    const text = model.getValue();
    const alt = model.getAlternativeVersionId();
    saving = true;
    try {
      version = await api.writeTextFile(wt, path, text, bom, overwrite ? null : version);
      savedAlt = alt;
      textAtSave = text;
      dirty = model.getAlternativeVersionId() !== savedAlt;
      eolNote = null;
      store.showToast(`Saved ${path.split("/").pop()}`);
      if (then === "close") finish();
      // Edited from the latest commit: the edit is now uncommitted, so show it there.
      const fromCommit = view.layout.middle === "history" && view.showsHeadCommit(view.comparison);
      await store.changed(wt, { git: false, files: true });
      if (fromCommit) await view.showUncommittedFile(path);
    } catch (e) {
      const msg = errMsg(e);
      if (msg !== changedOnDisk) return store.showToast(`Couldn't save: ${msg}`, 5000);
      blurEditor();
      store.confirm = {
        title: "File changed on disk",
        message: "It was changed outside Gyttrium after you opened it. Save anyway, replacing it with your version?",
        items: [path],
        confirmLabel: "Overwrite",
        run: async () => {
          store.confirm = null;
          saving = false;
          await save(true, then);
          editor?.focus();
        },
      };
    } finally {
      saving = false;
    }
  }

  /** Move focus off Monaco, so keys go to a dialog shown over it. */
  function blurEditor() {
    (document.activeElement as HTMLElement | null)?.blur();
  }

  /** Close the editor without keeping a draft. */
  function finish() {
    noDraft = true;
    view.editTarget = null;
  }

  /** The close button and Esc: with unsaved edits, offer to save them first. */
  function close() {
    if (!dirty) return finish();
    blurEditor();
    store.confirm = {
      title: "Save changes before closing?",
      message: "Your edits to this file haven't been saved.",
      items: [path],
      confirmLabel: "Save and close",
      safe: true,
      alt: { label: "Don't save", run: async () => ((store.confirm = null), finish()) },
      run: async () => {
        store.confirm = null;
        await save(false, "close");
      },
    };
  }

  function onkey(e: KeyboardEvent) {
    // Esc in the editor itself is handled by its own command (see onMount).
    if (e.key !== "Escape" || e.defaultPrevented || store.confirm) return;
    close();
  }
</script>

<svelte:window onkeydown={onkey} />

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" use:dialogFocus role="dialog" aria-modal="true" aria-label="Edit file">
    <div class="head toolbar">
      <Icon name="file" />
      <span class="title selectable" title={path}>Edit: {path}</span>
      {#if dirty}<span class="hint" title="Unsaved changes">● edited</span>{/if}
      {#if marksAgainst}
        <span class="hint" title="The marks beside the lines show the changes in {marksAgainst.label}, as the diff did">
          Marks: {marksAgainst.label}
        </span>
      {/if}
      <span class="spacer"></span>
      {#if eolNote}<span class="warn" title={eolNote}>Mixed line endings</span>{/if}
      {#if markdown}
        <button
          class:on={showPreview}
          title="Show a preview beside the text"
          onclick={() => store.setPref("editPreview", !store.prefs.editPreview)}
        >
          <Codicon name="openPreview" />
        </button>
      {/if}
      <button
        class:on={store.wrapsLines(path)}
        title={isProse(path) ? "Wrap long lines (prose files: Markdown, text)" : "Wrap long lines (code files)"}
        onclick={() => store.toggleWrap(path)}
      >
        <Codicon name="wordWrap" />
      </button>
      <button
        title="Open in {store.editorName}"
        onclick={() => wt && store.openEditor(view.absolutePath(path))}
        disabled={!wt}
      >
        <Codicon name="linkExternal" />
      </button>
      <button class="save" onclick={() => save()} disabled={!loaded || saving || !dirty} title="Save ({mod}S)">
        Save
      </button>
      <button title="Close (Esc)" onclick={close}><Icon name="close" /></button>
    </div>
    <div class="body" class:split={showPreview}>
      {#if error}<div class="error">{error}</div>{/if}
      <div class="editor" bind:this={el}></div>
      <div class="differ" bind:this={diffEl} aria-hidden="true"></div>
      {#if showPreview && loaded && wt}
        <div class="preview">
          {#if tooBigToPreview}
            <p class="note">
              This file is too large to preview while editing. Save it, then choose Preview… from its right-click menu.
            </p>
          {:else}
            <MarkdownView text={previewText} {path} worktree={wt} />
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 350;
    background: var(--backdrop);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    width: min(1200px, 94vw);
    height: 88vh;
    background: var(--bg);
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    box-shadow: var(--shadow-pop);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .hint {
    color: var(--mod);
    font-size: 12px;
    white-space: nowrap;
  }
  .warn {
    font-size: 11.5px;
    padding: 2px 7px;
    border-radius: 5px;
    background: color-mix(in srgb, var(--mod) 14%, transparent);
    color: var(--mod);
    white-space: nowrap;
  }
  .toolbar button.save {
    width: auto;
    padding: 0 12px;
    background: var(--accent);
    border-color: var(--accent);
    color: white;
  }
  .toolbar button.save:disabled {
    opacity: 0.45;
  }
  .body {
    flex: 1;
    min-height: 0;
    position: relative;
    display: flex;
    flex-direction: column;
  }
  .error {
    margin: 12px;
  }
  .editor {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  /* The diff editor that works out the changes; it has to be laid out to run, but is never seen. */
  .differ {
    position: absolute;
    top: 0;
    left: 0;
    width: 400px;
    height: 200px;
    /* Monaco's GPU-composited layers can still draw through visibility: hidden in WebKit; opacity hides
       them too. */
    visibility: hidden;
    opacity: 0;
    z-index: -1;
    pointer-events: none;
  }
  .body.split {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }
  .body.split .error {
    grid-column: 1 / -1;
  }
  .note {
    margin: 20px 32px;
    color: var(--fg-dim);
    font-size: 13px;
  }
  .preview {
    min-height: 0;
    overflow-y: auto;
    border-left: 1px solid var(--border);
  }
</style>
