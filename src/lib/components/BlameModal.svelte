<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import { compactDate, fullDate } from "#lib/historyFormat.ts";
  import { loadMonaco, languageFor } from "#lib/monaco.ts";
  import { copyText } from "#lib/clipboard.ts";
  import Icon from "./Icon.svelte";

  let { path }: { path: string } = $props();

  type Blame = Awaited<ReturnType<typeof api.blameFile>>;
  let blame = $state.raw<Blame | null>(null);
  let error = $state<string | null>(null);
  let currentLine = $state(1);
  let el: HTMLDivElement;
  let editor: { dispose(): void } | null = null;

  const now = Date.now() / 1000;
  /** 0 = this week … 4 = over two years old (colour-coded in the gutter). */
  function ageBucket(t: number) {
    const days = (now - t) / 86400;
    return days < 7 ? 0 : days < 31 ? 1 : days < 183 ? 2 : days < 730 ? 3 : 4;
  }

  let commitAt = $derived(blame ? blame.commits[blame.lines[currentLine - 1] ?? 0] : null);

  function close() {
    store.blameTarget = null;
  }

  onMount(async () => {
    const wt = store.selectedWorktree;
    if (!wt) return;
    try {
      // The working copy (with uncommitted lines), or the explored branch.
      const b = await api.blameFile(wt, store.viewRef, path);
      blame = b;
      const monaco = await loadMonaco();
      const { diffFontSize, uiScale } = store.prefs;
      // Each line's gutter label shows its commit's date then author (the
      // author last, where the eye lands next to the code), on the first line
      // of each run of lines from the same commit. The column is sized to
      // the longest name in this file.
      const MAX_NAME = 20;
      const name = (c: (typeof b.commits)[number]) =>
        c.author.length > MAX_NAME ? c.author.slice(0, MAX_NAME - 1) + "…" : c.author;
      const shown = b.commits.filter((c) => !c.uncommitted);
      // yyyy/MM/dd: the same width on every line, and easy to compare at a glance.
      const day = (t: number) => {
        const d = new Date(t * 1000);
        return `${d.getFullYear()}/${String(d.getMonth() + 1).padStart(2, "0")}/${String(d.getDate()).padStart(2, "0")}`;
      };
      const dateW = "yyyy/MM/dd".length;
      const nameW = Math.max(0, ...shown.map((c) => name(c).length));
      const width = Math.max(dateW + 1 + nameW, "uncommitted".length);
      const label = (n: number) => {
        const i = n - 1;
        const c = b.commits[b.lines[i]];
        if (!c || (i > 0 && b.lines[i - 1] === b.lines[i])) return "";
        const text = c.uncommitted ? "uncommitted" : `${day(c.time)} ${name(c)}`;
        return text.padEnd(width);
      };
      const ed = monaco.editor.create(el, {
        value: b.text,
        language: languageFor(monaco, path),
        readOnly: true,
        automaticLayout: true,
        minimap: { enabled: false },
        scrollBeyondLastLine: false,
        lineNumbers: label,
        lineNumbersMinChars: width + 1,
        lineDecorationsWidth: 6,
        glyphMargin: false,
        folding: false,
        renderLineHighlight: "all",
        stickyScroll: { enabled: true },
        fontFamily: getComputedStyle(document.documentElement).getPropertyValue("--mono"),
        fontSize: diffFontSize / uiScale,
        lineHeight: Math.round(diffFontSize * 1.5) / uiScale,
      });
      // Age heat strip beside the gutter, and a faint rule between commits.
      ed.createDecorationsCollection(
        b.lines.map((ci, i) => {
          const c = b.commits[ci];
          const startsBlock = i > 0 && b.lines[i - 1] !== ci;
          return {
            range: new monaco.Range(i + 1, 1, i + 1, 1),
            options: {
              isWholeLine: true,
              linesDecorationsClassName: c.uncommitted
                ? "blame-heat blame-uncommitted"
                : `blame-heat blame-heat-${ageBucket(c.time)}`,
              className: startsBlock ? "blame-block-start" : undefined,
            },
          };
        }),
      );
      ed.onDidChangeCursorPosition((e) => (currentLine = e.position.lineNumber));
      editor = ed;
    } catch (e) {
      error = String(e);
    }
  });
  onDestroy(() => editor?.dispose());

  function showInHistory(sha: string) {
    if (store.rows.some((r) => r.id === sha)) {
      store.selectRow(sha);
      close();
    } else {
      store.showToast("That commit isn't in the current history list");
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Blame">
    <div class="head">
      <Icon name="file" />
      <span class="title">Blame</span>
      <code class="path">{path}</code>
      {#if store.viewRef}<span class="hint">at {store.viewRef}</span>{:else}<span class="hint">working copy</span>{/if}
      <span class="spacer"></span>
      <span class="legend" title="Line age">
        <span class="sw blame-heat-0"></span>week
        <span class="sw blame-heat-1"></span>month
        <span class="sw blame-heat-2"></span>6 months
        <span class="sw blame-heat-3"></span>2 years
        <span class="sw blame-heat-4"></span>older
      </span>
      <button title="Close (Esc)" onclick={close}><Icon name="close" /></button>
    </div>
    <div class="body">
      <div class="editor" bind:this={el}></div>
      <aside class="details">
        {#if error}
          <div class="error">{error}</div>
        {:else if !blame}
          <p class="muted">Loading…</p>
        {:else if commitAt}
          {#if commitAt.uncommitted}
            <p class="subject">Uncommitted change</p>
            <p class="muted">This line has changed in your working copy and isn't committed yet.</p>
          {:else}
            <p class="subject selectable">{commitAt.summary}</p>
            <p class="meta">{commitAt.author} &lt;{commitAt.email}&gt;</p>
            <p class="meta">{fullDate(commitAt.time)} ({compactDate(commitAt.time, now)})</p>
            <p class="meta mono selectable">{commitAt.sha}</p>
            <div class="actions">
              <button onclick={() => copyText(commitAt!.sha, "Copied SHA")}>Copy SHA</button>
              <button onclick={() => showInHistory(commitAt!.sha)}>Show in history</button>
            </div>
          {/if}
          <p class="muted small">Line {currentLine} · click any line to see its commit</p>
        {/if}
      </aside>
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
    width: min(1400px, 94vw);
    height: 88vh;
    background: var(--bg);
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    box-shadow: var(--shadow-pop);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 38px;
    padding: 0 10px 0 12px;
    border-bottom: 1px solid var(--divider);
    background: var(--bg-bar);
    flex: none;
    min-width: 0;
  }
  .title {
    font-weight: 600;
  }
  .path {
    font-family: var(--mono);
    font-size: 12px;
    padding: 2px 6px;
    border-radius: 4px;
    border: 1px solid var(--border);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .hint {
    color: var(--fg-dim);
    font-size: 12px;
    white-space: nowrap;
  }
  .spacer {
    flex: 1;
  }
  .legend {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    color: var(--fg-dim);
    white-space: nowrap;
  }
  .sw {
    width: 10px;
    height: 10px;
    border-radius: 2px;
    margin-left: 6px;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 280px;
  }
  .editor {
    position: relative;
    min-height: 0;
  }
  .details {
    border-left: 1px solid var(--border);
    padding: 12px 14px;
    overflow-y: auto;
    background: var(--bg-pane);
    font-size: 12.5px;
  }
  .subject {
    font-weight: 600;
    margin: 0 0 8px;
    line-height: 1.4;
  }
  .meta {
    margin: 0 0 4px;
    color: var(--fg-dim);
    font-size: 12px;
    word-break: break-all;
  }
  .mono {
    font-family: var(--mono);
    font-size: 11px;
  }
  .muted {
    color: var(--fg-dim);
    margin: 0 0 8px;
  }
  .small {
    font-size: 11.5px;
    margin-top: 14px;
  }
  .actions {
    display: flex;
    gap: 6px;
    margin-top: 10px;
  }
  .actions button {
    border-color: var(--border);
    padding: 3px 10px;
    font-size: 12px;
  }

  /* Age colours: recent = warm and bright, old = faint. Used in Monaco's
     line-decoration column (outside this component's DOM, hence :global). */
  /* Keep the gutter labels' padding, which lines up their columns. */
  .editor :global(.line-numbers) {
    white-space: pre;
  }
  :global(.blame-heat) {
    width: 4px !important;
    margin-left: 2px;
  }
  :global(.blame-heat-0) {
    background: #f0883e;
  }
  :global(.blame-heat-1) {
    background: #d29922;
  }
  :global(.blame-heat-2) {
    background: #8a7b4a;
  }
  :global(.blame-heat-3) {
    background: #5c5a52;
  }
  :global(.blame-heat-4) {
    background: #3d3d3f;
  }
  :global(.blame-uncommitted) {
    background: var(--mod);
  }
  :global(.blame-block-start) {
    border-top: 1px solid color-mix(in srgb, var(--fg) 10%, transparent);
  }
</style>
