<script lang="ts">
  import { store, shortSha } from "$lib/store.svelte";
  import type { FileChange } from "$lib/types";

  let showBody = $state(false);
  let list: HTMLDivElement;

  const STATUS: Record<string, { label: string; cls: string }> = {
    A: { label: "Added", cls: "add" },
    "?": { label: "Untracked", cls: "add" },
    M: { label: "Modified", cls: "mod" },
    D: { label: "Deleted", cls: "del" },
    R: { label: "Renamed", cls: "ren" },
    C: { label: "Copied", cls: "ren" },
    T: { label: "Type changed", cls: "mod" },
    U: { label: "Unmerged", cls: "del" },
  };

  function split(path: string) {
    const i = path.lastIndexOf("/");
    return i === -1 ? { dir: "", name: path } : { dir: path.slice(0, i + 1), name: path.slice(i + 1) };
  }

  let totals = $derived.by(() => {
    let add = 0, del = 0;
    for (const f of store.changes) {
      add += f.additions ?? 0;
      del += f.deletions ?? 0;
    }
    return { add, del };
  });

  let subject = $derived(store.details?.message.split("\n")[0] ?? "");
  let body = $derived(store.details?.message.split("\n").slice(1).join("\n").trim() ?? "");

  const fmt = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

  function keydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      store.moveFile(e.key === "ArrowDown" ? 1 : -1);
      requestAnimationFrame(() =>
        list?.querySelector(".file.sel")?.scrollIntoView({ block: "nearest" }),
      );
    }
  }

  const st = (f: FileChange) => STATUS[f.status] ?? { label: f.status, cls: "mod" };
</script>

<section class="files">
  <div class="toolbar">
    <span class="title">
      {#if store.comparison}{store.comparison.label}{:else}Changes{/if}
    </span>
    <span class="spacer"></span>
    {#if store.changes.length}
      <span class="stats">
        {store.changes.length} file{store.changes.length === 1 ? "" : "s"}
        <span class="add">+{totals.add}</span>
        <span class="del">−{totals.del}</span>
      </span>
    {/if}
  </div>

  {#if store.details}
    {@const d = store.details}
    <div class="details selectable">
      <div class="subject">{subject}</div>
      {#if body}
        {#if showBody}
          <pre class="body">{body}</pre>
        {/if}
        <button class="more" onclick={() => (showBody = !showBody)}>
          {showBody ? "Hide message" : "Show full message"}
        </button>
      {/if}
      <div class="meta">
        <span>{d.author} &lt;{d.email}&gt;</span>
        <span>{fmt.format(new Date(d.authorTime * 1000))}</span>
        <span class="sha" title="Commit SHA">{d.sha}</span>
      </div>
      {#if d.committer !== d.author}
        <div class="meta">Committed by {d.committer} · {fmt.format(new Date(d.commitTime * 1000))}</div>
      {/if}
    </div>
  {/if}

  <div class="list" bind:this={list} tabindex="0" role="listbox" onkeydown={keydown}>
    {#if store.changesError}
      <div class="error">{store.changesError}</div>
    {:else if store.loadingChanges && !store.changes.length}
      <div class="empty">Loading…</div>
    {:else if store.comparison && !store.changes.length}
      <div class="empty">No file changes.</div>
    {:else if !store.comparison}
      <div class="empty">
        Select a commit to see its files.<br />
        <span class="hint">⇧-click for a range · ⌘/Ctrl-click to compare two</span>
      </div>
    {/if}

    {#each store.changes as f (f.path)}
      {@const s = split(f.path)}
      {@const info = st(f)}
      <!-- svelte-ignore a11y_click_events_have_key_events (keys handled by the listbox) -->
      <div
        class="file"
        class:sel={store.selectedFile?.path === f.path}
        role="option"
        tabindex="-1"
        aria-selected={store.selectedFile?.path === f.path}
        title={f.oldPath ? `${f.oldPath} → ${f.path}` : f.path}
        onclick={() => store.selectFile(f)}
      >
        <span class="status {info.cls}" title={info.label}>{f.status === "?" ? "U" : f.status}</span>
        <span class="path">
          <span class="fname">{s.name}</span>
          <span class="dir">{s.dir}{#if f.oldPath} ← {f.oldPath}{/if}</span>
        </span>
        <span class="nums">
          {#if f.binary}
            <span class="bin">bin</span>
          {:else if f.additions != null}
            {#if f.additions}<span class="add">+{f.additions}</span>{/if}
            {#if f.deletions}<span class="del">−{f.deletions}</span>{/if}
          {/if}
        </span>
      </div>
    {/each}
  </div>
</section>

<style>
  .files {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--bg);
  }
  .stats { color: var(--fg-dim); font-size: 12px; white-space: nowrap; display: flex; gap: 6px; }
  .add { color: var(--add); }
  .del { color: var(--del); }

  .details {
    flex: none;
    padding: 8px 10px;
    border-bottom: 1px solid var(--border);
    max-height: 40%;
    overflow-y: auto;
  }
  .details .subject { font-weight: 600; line-height: 1.35; }
  .body {
    margin: 6px 0 0;
    font-family: var(--sans);
    font-size: 12.5px;
    white-space: pre-wrap;
    color: var(--fg);
  }
  .more { color: var(--accent); font-size: 11.5px; padding: 1px 0; margin-top: 2px; }
  .more:hover { background: none; text-decoration: underline; }
  .meta {
    margin-top: 4px;
    font-size: 11.5px;
    color: var(--fg-dim);
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
  }
  .sha { font-family: var(--mono); font-size: 11px; }

  .list { flex: 1; overflow-y: auto; outline: none; min-height: 0; }
  .hint { font-size: 11.5px; color: var(--fg-faint); }
  .file {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 24px;
    padding: 0 10px 0 8px;
    white-space: nowrap;
  }
  .file:hover { background: var(--bg-hover); }
  .file.sel { background: var(--bg-sel-inactive); }
  .list:focus .file.sel { background: var(--bg-sel); }
  .status {
    flex: none;
    width: 16px;
    height: 16px;
    border-radius: 3px;
    font-size: 10.5px;
    font-weight: 700;
    display: grid;
    place-items: center;
    font-family: var(--mono);
  }
  .status.add { color: var(--add); background: color-mix(in srgb, var(--add) 15%, transparent); }
  .status.del { color: var(--del); background: color-mix(in srgb, var(--del) 15%, transparent); }
  .status.mod { color: var(--mod); background: color-mix(in srgb, var(--mod) 15%, transparent); }
  .status.ren { color: var(--ren); background: color-mix(in srgb, var(--ren) 15%, transparent); }
  .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .fname { font-weight: 500; }
  .dir { color: var(--fg-dim); margin-left: 6px; font-size: 12px; }
  .nums { flex: none; font-family: var(--mono); font-size: 11px; display: flex; gap: 5px; }
  .bin { color: var(--fg-faint); }
</style>
