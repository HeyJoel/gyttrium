<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import type { Blob, LineOrigin } from "#lib/types.ts";
  import { mount, unmount } from "svelte";
  import DiffView, { type LineHover, type LineMenuEvent, type LineZone } from "./DiffView.svelte";
  import LineBlameTip from "./LineBlameTip.svelte";
  import { diffBlame } from "#lib/lineBlame.ts";
  import ReviewThreadCard from "./review/ReviewThreadCard.svelte";
  import DraftThreadCard from "./review/DraftThreadCard.svelte";
  import { placeThreads, threadOrigins } from "#lib/review.svelte.ts";
  import { fileUrl } from "#lib/forge.ts";
  import Codicon from "./Codicon.svelte";
  import ImageDiff from "./ImageDiff.svelte";
  import DiffControls from "./DiffControls.svelte";
  import SegChoice from "./SegChoice.svelte";
  import ContextMenu, { type MenuEntry } from "./ContextMenu.svelte";
  import {
    diffLineItems,
    editAccess,
    fileMenu,
    revealMode,
    isDeleteKey,
    isPreviewKey,
    isQuickEditKey,
    isRenameKey,
    mdPreviewSource,
    previewMarkdown,
    quickEdit,
    webRev,
  } from "#lib/fileMenu.ts";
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
      edit: editAccess(cmp, file.status, file.oldPath),
      // Not when the file browser is showing: the file shown is its selection.
      reveal: store.view.layout.middle !== "files" && revealMode(cmp, file.status),
    };
  });
  const plural = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;

  // --- review threads, under their lines (lib/review.svelte.ts) ---
  /** The shown branch's pull request conversation, if the repo shows them and it has one. */
  let session = $derived(store.view.review?.session ?? null);
  /**
   * How this diff relates to the pull request: "head" when its new side is the pull request's head (or the
   * working copy on it), a commit when it's that commit's, else null (its threads aren't placed).
   */
  let reviewAt = $derived.by(() => {
    const conv = session?.conv;
    const cmp = store.view.pairCmp;
    if (!conv || !cmp) return null;
    const head = store.view.headSha;
    const tip =
      cmp.target === WORKTREE || cmp.target === "HEAD" || cmp.target === store.view.viewRef || cmp.target === head;
    if (tip) return head === conv.pullRequest.headSha ? ("head" as const) : null;
    return /^[0-9a-f]{40}$/.test(cmp.target) ? { commit: cmp.target } : null;
  });

  /** New comments can go on this diff: the pull request's head, committed (and, for removed lines, its base). */
  let commentable = $derived.by(() => {
    const conv = session?.conv;
    const cmp = store.view.pairCmp;
    if (!conv || !cmp || reviewAt !== "head") return null;
    if (!conv.canWrite) return { why: `${conv.viewer} can't comment on this pull request` };
    if (cmp.target === WORKTREE)
      return { why: "This diff includes uncommitted changes: comments go on the pull request's commits" };
    return { oldSide: baseShown };
  });
  /** The diff's old side is the pull request's base (the merge base), where threads on removed lines are. */
  let baseShown = $derived(
    !!store.view.branchInfo?.mergeBase && store.view.pairCmp?.base === store.view.branchInfo.mergeBase,
  );

  /**
   * In a commit's diff, the commit that last changed each of the file's threads' lines, so a thread written on
   * a later commit (or the pull request's head) also shows in the diff of the commit that wrote its code.
   */
  let traced = $state.raw<{ key: string; origins: Map<string, LineOrigin> } | null>(null);
  let tracedKey = $derived(
    session?.conv && file && reviewAt && reviewAt !== "head" ? `${session.repo}\n${file.path}` : null,
  );
  $effect(() => {
    const key = tracedKey;
    const threads = session?.conv?.threads;
    if (!key || !threads || !session || !file) return;
    let current = true;
    threadOrigins(session.repo, threads, file.path).then((origins) => {
      if (current) traced = { key, origins };
    });
    return () => (current = false);
  });

  // Threads and new comments apart, so typing a new comment doesn't place every thread again.
  // Threads on the whole file go at its top (after line 0), above any on its lines.
  // Placed whether or not they're shown, so the review strip can count them (and show them again).
  let placedThreads = $derived.by(() => {
    const conv = session?.conv;
    if (!conv || !file || !pair || !showText || !reviewAt) return [];
    const path = file.path;
    const onFile = conv.threads
      .filter((t) => t.fileLevel && t.path === path)
      .map((t) => ({ thread: t, side: "modified" as const, line: 0 }));
    return [
      ...onFile,
      ...placeThreads(
        conv.threads,
        path,
        reviewAt,
        original,
        modified,
        baseShown,
        traced?.key === tracedKey ? traced.origins : null,
      ),
    ];
  });
  let threadZones = $derived.by<LineZone[]>(() => {
    const shown = store.prefs.reviewThreads;
    if (!session || shown === "none") return [];
    const s = session;
    const list = shown === "unresolved" ? placedThreads.filter((p) => !p.thread.resolved) : placedThreads;
    return list.map((p) => ({
      key: p.thread.id,
      side: p.side,
      line: p.line,
      render: (el: HTMLElement) => {
        const card = mount(ReviewThreadCard, {
          target: el,
          props: { session: s, threadId: p.thread.id, inline: true },
        });
        return () => unmount(card);
      },
    }));
  });
  /** New comments, on the head they were written on. Keyed by id and line, so editing one keeps its card. */
  let draftZones = $derived.by<LineZone[]>(() => {
    const head = session?.conv?.pullRequest.headSha;
    if (!session || !head || !file || !showText || reviewAt !== "head") return [];
    const s = session;
    return s.drafts
      .filter((d) => d.path === file!.path && d.commit === head)
      .map((d) => ({
        key: d.id,
        side: d.side === "old" && !d.fileLevel ? ("original" as const) : ("modified" as const),
        line: d.fileLevel ? 0 : d.line,
        render: (el: HTMLElement) => {
          const card = mount(DraftThreadCard, { target: el, props: { session: s, draftId: d.id } });
          return () => unmount(card);
        },
      }));
  });
  let zones = $derived([...threadZones, ...draftZones]);

  /** Why lines `from`–`to` of a side can't take a new comment, or null if they can. */
  function commentBlock(side: "original" | "modified", from: number, to: number): string | null {
    if (!commentable) return "This diff isn't of the pull request's head";
    if ("why" in commentable) return commentable.why ?? "This diff can't take comments";
    if (side === "original" && (!commentable.oldSide || store.diffOptions.layout === "inline"))
      return "Comments on removed lines need the side-by-side diff of all the branch's changes";
    if (side === "original" && outsideDiff(side, from, to))
      return "Only removed lines in or near a change can take a comment";
    return null;
  }

  /**
   * Lines the pull request's diff doesn't show, which the site won't take a comment on (GitHub answers "Line
   * could not be resolved"). A comment on them goes on the file instead, starting with a link to them.
   */
  const outsideDiff = (side: "original" | "modified", from: number, to: number) => !view?.nearChange(side, from, to);

  /** Start a new comment on lines `from`–`to` of a side, under the last of them (or on the file: `outsideDiff`). */
  async function addComment(side: "original" | "modified", from: number, to: number) {
    const conv = session?.conv;
    if (!session || !conv || !file || commentBlock(side, from, to)) return;
    if (outsideDiff(side, from, to)) return commentOnFileAbout(from, to);
    session.addDraft({
      path: file.path,
      side: side === "original" ? "old" : "new",
      line: to,
      startLine: from === to ? null : from,
      commit: conv.pullRequest.headSha,
    });
  }

  /** A comment on the file, starting with a link to lines `from`–`to` of the head (added to one being written). */
  async function commentOnFileAbout(from: number, to: number) {
    const s = session;
    const conv = s?.conv;
    if (!s || !conv || !file) return;
    const path = file.path;
    const head = conv.pullRequest.headSha;
    const web = (await store.remoteWebs(s.repo)).find((w) => w.remote === s.remote);
    const link = web && fileUrl(web, { sha: head }, path, false, [from, to]);
    const id = s.addDraft({ path, side: "new", line: 0, startLine: null, commit: head, fileLevel: true });
    const body = s.drafts.find((d) => d.id === id)?.body.trimEnd() ?? "";
    // A bare link on its own line, which the site shows as the lines' code.
    const about = link ?? (from === to ? `Line ${from}:` : `Lines ${from}–${to}:`);
    s.setDraftBody(id, body ? `${body}\n\n${about}\n` : `${about}\n\n`);
    setTimeout(() => view?.revealZone(id), 50);
  }

  /** "Comment on this file": a new comment on the whole file, at its top. */
  function fileCommentItem(): MenuEntry | null {
    const conv = session?.conv;
    if (!session || !conv || !commentable || !file) return null;
    const why = "why" in commentable ? (commentable.why ?? "This diff can't take comments") : null;
    const path = file.path;
    const s = session;
    return {
      label: "Comment on this file",
      disabled: !!why,
      title: why ?? "A review comment on the whole file rather than some of its lines",
      action: () => {
        const id = s.addDraft({
          path,
          side: "new",
          line: 0,
          startLine: null,
          commit: conv.pullRequest.headSha,
          fileLevel: true,
        });
        setTimeout(() => view?.revealZone(id), 50);
      },
    };
  }

  /** "Add review comment" for the right-clicked lines, when the diff can take comments. */
  function commentItem(e: LineMenuEvent): MenuEntry | null {
    if (!session?.conv || !commentable || !file) return null;
    const base = { label: "Add review comment", separator: true, action: () => {} };
    if (!e.lines) return { ...base, disabled: true, title: "Right-click a line of the old or new version" };
    const [from, to] = e.lines;
    const why = commentBlock(e.side, from, to);
    if (why) return { ...base, disabled: true, title: why };
    if (outsideDiff(e.side, from, to))
      return {
        ...base,
        label:
          from === to ? `Comment on this file about line ${from}` : `Comment on this file about lines ${from}–${to}`,
        title:
          "These lines aren't in the pull request's diff, so the site won't take a comment on them: this comments on the file, with a link to them",
        action: () => commentOnFileAbout(from, to),
      };
    return {
      ...base,
      label: from === to ? "Add review comment" : `Add review comment on lines ${from}–${to}`,
      action: () => addComment(e.side, from, to),
    };
  }

  // --- resting on a line number: who last changed the line ---
  let lineHover = $state.raw<LineHover | null>(null);
  let blame = $derived.by(() => {
    const cmp = store.view.pairCmp;
    const wt = store.view.selectedWorktree;
    return cmp && wt && file && pair && showText ? diffBlame(wt, cmp, file, pair) : null;
  });

  // A Markdown file gets a Preview button: of the working copy, or the version in the commit shown.
  let preview = $derived(shown && mdPreviewSource(shown));

  // --- header right-click menu: the shown file's actions (the toolbar has the diff's options) ---
  let menu = $state<{ x: number; y: number; items: MenuEntry[] } | null>(null);
  async function headMenu(e: MouseEvent) {
    e.preventDefault();
    if (!shown) return;
    const items = await fileMenu(shown);
    const onFile = fileCommentItem();
    menu = { x: e.clientX, y: e.clientY, items: onFile ? [...items, { ...onFile, separator: true }] : items };
  }

  // --- right-click on the text: what's about the lines clicked (the header's menu has the file's) ---
  function lineMenu(e: LineMenuEvent) {
    const cmp = store.view.pairCmp;
    if (!cmp || !file || !pair || !shown) return;
    const items = diffLineItems(e, { cmp, file, pair, onDisk: shown.onDisk, edit: shown.edit });
    const add = commentItem(e);
    const onFile = fileCommentItem();
    menu = { x: e.x, y: e.y, items: [...items, ...(add ? [add] : []), ...(onFile ? [onFile] : [])] };
  }

  let section: HTMLElement;

  // Quick edit and preview, as in the file list, for the file shown, when the focus is in the diff (or on
  // nothing, after a click on its header). Caught before Monaco, whose find takes ⌘E. Quick edit puts the
  // cursor on the line it's on in the new side.
  function shortcutKeys(e: KeyboardEvent) {
    const t = e.target as Node;
    if (t !== document.body && !section?.contains(t)) return;
    if (store.view.historyTarget || store.view.editTarget || !shown || !file) return;
    if (isQuickEditKey(e)) {
      e.preventDefault();
      e.stopPropagation();
      if (shown.edit) quickEdit(file.path, view?.cursorLine(), shown.edit);
    } else if (isPreviewKey(e) && !typing(t)) {
      // In a comment box it pastes without formatting.
      e.preventDefault();
      e.stopPropagation();
      previewMarkdown(shown);
    } else if ((isRenameKey(e) || isDeleteKey(e)) && shown.onDisk && inDiffText(t)) {
      // Rename and delete, as the header's menu offers: only with the focus in the diff's text itself, as deleting
      // is a bigger surprise than an editor opening. Not in its find box, a review comment or a header button.
      e.preventDefault();
      e.stopPropagation();
      if (isRenameKey(e)) store.view.renameTarget = { path: shown.path, isDir: false };
      else store.view.requestDelete([shown.path]);
    }
  }

  /** Monaco's own input, which has the focus when the diff's text does: a textarea, or with the EditContext API a div. */
  const MONACO_INPUT = ".monaco-editor textarea.inputarea, .monaco-editor .native-edit-context";

  /** Whether `t` is this pane's diff text (read-only, so keys there don't type). */
  const inDiffText = (t: Node) => t instanceof HTMLElement && t.matches(MONACO_INPUT) && !!section?.contains(t);

  /** Whether `t` is somewhere text is typed, where arrows and function keys are the field's own. */
  const typing = (t: EventTarget | null) =>
    t instanceof HTMLElement &&
    (t.isContentEditable || t.matches("input, textarea, [contenteditable]")) &&
    !inDiffText(t);

  function keydown(e: KeyboardEvent) {
    if (store.view.historyTarget) return; // the History dialog's diff has the keys
    // Not while typing (⌥⇧↑ selects text), nor behind a dialog, whose own editor may use them.
    if (typing(e.target) || store.confirm || document.querySelector("[role='dialog'], [role='alertdialog']")) return;
    // F8 / Shift+F8 for comments, Alt+Shift+Up/Down as an alternative.
    if (e.key === "F8" || (e.altKey && e.shiftKey && (e.key === "ArrowDown" || e.key === "ArrowUp"))) {
      e.preventDefault();
      view?.navigateZones(e.key === "ArrowUp" || (e.key === "F8" && e.shiftKey) ? "previous" : "next");
      return;
    }
    // F7 / Shift+F7 like VS Code; Alt+Up/Down as an alternative.
    if (e.key === "F7" || (e.altKey && (e.key === "ArrowDown" || e.key === "ArrowUp"))) {
      e.preventDefault();
      view?.navigate(e.shiftKey || e.key === "ArrowUp" ? "previous" : "next");
    }
  }
</script>

<svelte:window onkeydown={keydown} onkeydowncapture={shortcutKeys} />

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}
{#if store.view.selectedWorktree}
  <LineBlameTip hover={menu ? null : lineHover} {blame} worktree={store.view.selectedWorktree} />
{/if}

<section class="diff" bind:this={section}>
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

  {#if session?.conv && (placedThreads.length || draftZones.length || session.pending.length)}
    {@const s = session}
    {@const total = placedThreads.length}
    {@const open = placedThreads.filter((p) => !p.thread.resolved).length}
    {@const stops = threadZones.length + draftZones.length}
    <div class="toolbar sub review-strip" role="group" aria-label="Pull request comments">
      <button
        class="pr"
        title="Show the conversation on pull request #{s.number}"
        onclick={() => (store.reviewShown = { repo: s.repo, remote: s.remote, number: s.number })}
      >
        <Codicon name="commentDiscussion" size={14} />
        <span>#{s.number}</span>
      </button>
      {#if s.pending.length}
        <button
          class="primary finish"
          title="Finish your review of #{s.number}: {plural(s.pending.length, 'comment')} not yet posted"
          onclick={() => (store.finishingReview = s)}
        >
          Finish review
          <span class="count" aria-label="{s.pending.length} pending">{s.pending.length}</span>
        </button>
      {/if}
      <span class="spacer"></span>
      <button title="Previous comment (Shift+F8)" disabled={!stops} onclick={() => view?.navigateZones("previous")}>
        <Codicon name="arrowUp" />
      </button>
      <button title="Next comment (F8)" disabled={!stops} onclick={() => view?.navigateZones("next")}>
        <Codicon name="arrowDown" />
      </button>
      {#if total}
        <SegChoice
          label="Pull request comments shown"
          options={[
            { value: "all", title: `Show all ${plural(total, "comment thread")} on this file`, text: `All (${total})` },
            {
              value: "unresolved",
              title: `Show only the ${plural(open, "unresolved thread")} on this file`,
              text: `Unresolved (${open})`,
            },
            { value: "none", title: "Hide the pull request's comments (your own new ones stay)", text: "" },
          ]}
          value={store.prefs.reviewThreads}
          onchange={(v) => store.setPref("reviewThreads", v)}
        >
          {#snippet item(o)}
            {#if o.text}<span class="choice">{o.text}</span>{:else}<Codicon name="eyeClosed" size={14} />{/if}
          {/snippet}
        </SegChoice>
      {/if}
    </div>
  {/if}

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
          {zones}
          canComment={commentable && !("why" in commentable)
            ? (side, line) => !commentBlock(side, line, line)
            : undefined}
          onAddComment={addComment}
          onLineHover={(h) => (lineHover = h)}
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
  /* The pull request's comments on this diff, and a review in progress: a strip under the header, tinted
     (its own bar colour, so the header palette's hovers and borders follow). */
  .review-strip {
    --bg-bar: color-mix(in srgb, var(--accent) 12%, var(--bg-pane));
    border-bottom-color: color-mix(in srgb, var(--accent) 35%, var(--border));
    font-size: 12px;
    white-space: nowrap;
  }
  .review-strip button.pr {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-weight: 600;
  }
  /* Last in the strip, as the layout choice is in the header; set apart by space alone: its border marks it. */
  .review-strip > :global(.seg) {
    margin-left: 6px;
  }
  .review-strip .choice {
    padding: 0 3px;
    font-size: 12px;
  }
  /* The review in progress, its pending count inside the button. */
  .review-strip button.finish {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    margin-left: 6px;
    padding: 0 4px 0 10px;
  }
  .review-strip .finish .count {
    min-width: 16px;
    padding: 0 5px;
    border-radius: 8px;
    background: color-mix(in srgb, currentColor 22%, transparent);
    font-size: 11px;
    font-weight: 600;
    line-height: 16px;
    text-align: center;
  }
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
