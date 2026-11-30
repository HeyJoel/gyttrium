<script lang="ts">
  import { store } from "#lib/store.svelte.ts";

  let error = $state<string | null>(null);
  let wt = $derived(store.selectedWorktree!);
  let message = $derived(store.commitDrafts[wt] ?? "");
  let checked = $derived(store.changes.filter((f) => store.commitChecked[f.path]).length);
  let canCommit = $derived(!!message.trim() && (checked > 0 || store.commitAmend) && !store.committing);
  const mod = /Mac/.test(navigator.platform) ? "⌘" : "Ctrl+";

  async function go() {
    if (!canCommit) return;
    error = null;
    try {
      await store.commit();
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="box">
  <textarea
    placeholder="Commit message"
    spellcheck="true"
    rows="3"
    value={message}
    oninput={(e) => (store.commitDrafts[wt] = e.currentTarget.value)}
    onkeydown={(e) => {
      if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
        e.preventDefault();
        go();
      }
    }}></textarea>
  {#if error}<div class="error">{error}</div>{/if}
  <div class="row">
    <label class="amend">
      <input type="checkbox" checked={store.commitAmend} onchange={(e) => store.setAmend(e.currentTarget.checked)} />
      Amend last commit
    </label>
    <span class="count">{checked} of {store.changes.length} file{store.changes.length === 1 ? "" : "s"}</span>
    <button class="primary" disabled={!canCommit} onclick={go} title="Commit ({mod}↩)">
      {store.committing ? "Committing…" : store.commitAmend ? "Amend" : "Commit"}
    </button>
  </div>
</div>

<style>
  .box {
    flex: none;
    border-top: 1px solid var(--border);
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    background: var(--bg-pane);
  }
  textarea {
    resize: vertical;
    min-height: 52px;
    max-height: 40vh;
    font-family: var(--sans);
    font-size: 12.5px;
    line-height: 1.45;
    padding: 6px 8px;
    color: var(--fg);
    background: var(--bg-input);
    border: 1px solid var(--border);
    border-radius: 6px;
    outline: none;
    user-select: text;
    -webkit-user-select: text;
  }
  textarea:focus {
    border-color: var(--accent);
  }
  .error {
    margin: 0;
    font-size: 12px;
    max-height: 120px;
    overflow: auto;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .amend {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .amend input {
    margin: 0;
    accent-color: var(--accent);
  }
  .count {
    flex: 1;
    text-align: right;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .primary {
    background: var(--accent);
    color: white;
    border-color: var(--accent);
    padding: 3px 14px;
    font-weight: 500;
  }
  .primary:hover:not(:disabled) {
    background: color-mix(in srgb, var(--accent) 85%, black);
  }
  .primary:disabled {
    background: var(--accent);
    opacity: 0.45;
  }
</style>
