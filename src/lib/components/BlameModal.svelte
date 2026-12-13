<script lang="ts">
  import { dialogFocus } from "#lib/dialogFocus.ts";
  import { onDestroy, onMount } from "svelte";
  import { api, commitDetails, loadedCommitDetails } from "#lib/api.ts";
  import type { Blame, CommitDetails } from "#lib/types.ts";
  import { shortSha, store } from "#lib/store.svelte.ts";
  import { compactDate, fullDate } from "#lib/historyFormat.ts";
  import { loadMonaco, languageFor, menuLines } from "#lib/monaco.ts";
  import { copyText } from "#lib/clipboard.ts";
  import Icon from "./Icon.svelte";
  import ContextMenu, { type MenuEntry } from "./ContextMenu.svelte";
  import { commitWebItems, fileWebItems, gyttriumLinkItem, lateWebItems, linesName } from "#lib/webMenu.ts";
  import { commitUrl } from "#lib/forge.ts";
  import type { WebTarget } from "#lib/types.ts";

  // `rev`: the version blamed (null: the working copy; left out: the explored branch, or the working copy).
  // `line`: the line to start on.
  let { path, rev: revProp, line }: { path: string; rev?: string | null; line?: number } = $props();
  let rev = $derived(revProp === undefined ? store.view.viewRef : revProp);
  /** The version as the header names it. */
  let revName = $derived(rev && /^[0-9a-f]{40}$/.test(rev) ? shortSha(rev) : rev);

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

  // The full message (and committer) of the commit shown in the panel, fetched as the cursor reaches it.
  let details = $state.raw<CommitDetails | null>(null);
  $effect(() => {
    const sha = commitAt && !commitAt.uncommitted ? commitAt.sha : null;
    const wt = store.view.selectedWorktree;
    details = sha ? loadedCommitDetails(sha) : null;
    if (!sha || !wt || details) return;
    let live = true;
    commitDetails(wt, sha)
      .then((d) => live && (details = d))
      .catch(() => {});
    return () => (live = false);
  });
  // The panel's commit on the remote's site, for its "Open on GitHub" button.
  let commitWeb = $state.raw<{ target: WebTarget; url: string } | null>(null);
  $effect(() => {
    const sha = commitAt && !commitAt.uncommitted ? commitAt.sha : null;
    const wt = store.view.selectedWorktree;
    commitWeb = null;
    if (!sha || !wt) return;
    let live = true;
    api
      .webTarget(wt, sha)
      .then((t) => {
        const url = t?.pushed ? commitUrl(t.web, t.sha) : null;
        if (live && t && url) commitWeb = { target: t, url };
      })
      .catch(() => {});
    return () => (live = false);
  });

  // --- right-click on the text: links to the lines, and the line's commit ---
  let menu = $state<{ x: number; y: number; items: MenuEntry[] } | null>(null);
  function lineMenu(x: number, y: number, lines: [number, number]) {
    const wt = store.view.selectedWorktree;
    const repo = store.view.selectedRepo;
    const b = blame;
    if (!wt || !b) return;
    const c = b.commits[b.lines[lines[0] - 1]];
    const committed = c && !c.uncommitted;
    // Only links to offer, and the repo has no site (as far as is known yet): no menu.
    if (!committed && !(repo && store.knownWebs(repo)?.length)) return;
    // The lines are numbered as in the working copy, which only matches a commit if nothing's changed.
    const dirty = !rev && b.commits.some((x) => x.uncommitted);
    const what = linesName(lines);
    const lineItems = fileWebItems(wt, rev ?? "HEAD", path, false, lines, what).then((items) =>
      items.map((i) => ({
        ...i,
        ...(dirty && {
          disabled: true,
          title: "The file has uncommitted changes, so its line numbers may not match any commit",
        }),
      })),
    );
    // In the usual order (AGENTS.md): the commit's own action, copying, then its pages on the web, the lines'
    // first.
    const items: MenuEntry[] = [];
    if (committed) {
      items.push(
        { label: "Show in history", action: () => showInHistory(c.sha) },
        { label: "Copy SHA", separator: true, action: () => copyText(c.sha, "Copied SHA") },
        gyttriumLinkItem(repo, { path: wt, branch: store.view.viewName, commit: c.sha }),
      );
    }
    items.push(lateWebItems(repo, lineItems, { what, separator: committed }));
    if (committed) items.push(lateWebItems(repo, commitWebItems(wt, c.sha, c.summary, "commit"), { what: "commit" }));
    menu = { x, y, items };
  }

  /** The message after its subject line. */
  let body = $derived((details?.message ?? "").split("\n").slice(1).join("\n").trim());

  function close() {
    store.view.blameTarget = null;
  }

  onMount(async () => {
    const wt = store.view.selectedWorktree;
    if (!wt) return;
    try {
      // The working copy (with uncommitted lines), or a commit or branch.
      const b = await api.blameFile(wt, rev, path);
      blame = b;
      const monaco = await loadMonaco();
      const { diffFontSize, uiScale } = store.prefs;
      // Each line's gutter label shows its commit's date then author (the
      // author last, where the eye lands next to the code), on the first line
      // of each run of lines from the same commit, then the line's number, which
      // menus and links refer to. The column is sized to the longest name in this file.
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
      const digits = String(b.lines.length).length;
      const label = (n: number) => {
        const i = n - 1;
        const c = b.commits[b.lines[i]];
        const first = c && !(i > 0 && b.lines[i - 1] === b.lines[i]);
        const text = !first ? "" : c.uncommitted ? "uncommitted" : `${day(c.time)} ${name(c)}`;
        return `${text.padEnd(width)}  ${String(n).padStart(digits)}`;
      };
      const ed = monaco.editor.create(el, {
        value: b.text,
        language: languageFor(monaco, path),
        readOnly: true,
        automaticLayout: true,
        minimap: { enabled: false },
        scrollBeyondLastLine: false,
        lineNumbers: label,
        lineNumbersMinChars: width + 2 + digits + 1,
        lineDecorationsWidth: 6,
        glyphMargin: false,
        folding: false,
        renderLineHighlight: "all",
        // Our own menu, with links to the lines on the remote's site.
        contextmenu: false,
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
      // Highlight every line from the commit the panel describes.
      const sameCommit = ed.createDecorationsCollection();
      const highlight = (line: number) => {
        const ci = b.lines[line - 1];
        const ranges: {
          range: InstanceType<typeof monaco.Range>;
          options: { isWholeLine: true; className: string };
        }[] = [];
        for (let i = 0; i < b.lines.length; i++) {
          if (b.lines[i] !== ci) continue;
          const start = i;
          while (i + 1 < b.lines.length && b.lines[i + 1] === ci) i++;
          ranges.push({
            range: new monaco.Range(start + 1, 1, i + 1, 1),
            options: { isWholeLine: true, className: "blame-same-commit" },
          });
        }
        sameCommit.set(ranges);
      };
      highlight(1);
      if (line && line <= b.lines.length) {
        currentLine = line;
        highlight(line);
        ed.setPosition({ lineNumber: line, column: 1 });
        ed.revealLineInCenter(line);
      }
      ed.onDidChangeCursorPosition((e) => {
        currentLine = e.position.lineNumber;
        highlight(currentLine);
      });
      ed.onContextMenu((e) => {
        e.event.preventDefault();
        lineMenu(e.event.browserEvent.clientX, e.event.browserEvent.clientY, menuLines(ed, e));
      });
      editor = ed;
    } catch (e) {
      error = String(e);
    }
  });
  onDestroy(() => editor?.dispose());

  /** Swap to this file's History dialog, with the commit selected. */
  function showInHistory(sha: string) {
    // Before closing: closing clears blameTarget, which is where `path` comes from.
    store.view.historyTarget = { path, isDir: false, sha };
    close();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !menu && close()} />

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" use:dialogFocus role="dialog" aria-modal="true" aria-label="Blame">
    <div class="head toolbar">
      <Icon name="file" />
      <span class="title selectable" title={path}>Blame: {path}</span>
      {#if revName}<span class="hint">at {revName}</span>{:else}<span class="hint"> working copy </span>{/if}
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
          <p class="line-head">Line {currentLine} · last changed in</p>
          {#if commitAt.uncommitted}
            <p class="subject">Uncommitted change</p>
            <p class="muted">This line has changed in your working copy and isn't committed yet.</p>
          {:else}
            <p class="subject selectable">{commitAt.summary}</p>
            <p class="meta">{commitAt.author} &lt;{commitAt.email}&gt;</p>
            <p class="meta">{fullDate(commitAt.time)} ({compactDate(commitAt.time, now)})</p>
            {#if details && details.committer !== details.author}
              <p class="meta">Committed by {details.committer} · {fullDate(details.commitTime)}</p>
            {/if}
            <p class="meta mono selectable">{commitAt.sha}</p>
            <div class="actions">
              <button onclick={() => copyText(commitAt!.sha, "Copied SHA")}>Copy SHA</button>
              <button onclick={() => showInHistory(commitAt!.sha)}>Show in history</button>
              {#if commitWeb}
                <button title={commitWeb.url} onclick={() => store.openWeb(commitWeb!.url)}>
                  Open on {commitWeb.target.web.site}
                </button>
              {/if}
            </div>
            <!-- The rest of the message scrolls on its own, so a long one never pushes the details away. -->
            {#if body}<pre class="message selectable">{body}</pre>{/if}
          {/if}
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
  .hint {
    color: var(--fg-dim);
    font-size: 12px;
    white-space: nowrap;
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
    display: flex;
    flex-direction: column;
    min-height: 0;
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
  .line-head {
    margin: 0 0 8px;
    color: var(--fg-dim);
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .message {
    flex: 1 1 auto;
    min-height: 60px;
    overflow-y: auto;
    margin: 12px -14px -12px;
    padding: 10px 14px 12px;
    border-top: 1px solid var(--border);
    font-family: var(--sans);
    font-size: 12px;
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--fg-dim);
  }
  .actions {
    display: flex;
    gap: 6px;
    margin-top: 10px;
  }
  .actions button {
    border-color: var(--border-control);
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
  :global(.blame-same-commit) {
    background: color-mix(in srgb, var(--accent) 9%, transparent);
  }
  :global(.blame-block-start) {
    border-top: 1px solid color-mix(in srgb, var(--fg) 10%, transparent);
  }
</style>
