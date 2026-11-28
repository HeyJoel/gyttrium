<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { store } from "$lib/store.svelte";
  import type { Worktree } from "$lib/types";
  import Icon from "./Icon.svelte";

  let error = $state<string | null>(null);
  let confirmRemove = $state<string | null>(null);

  async function addRepo() {
    error = null;
    const picked = await open({ directory: true, multiple: false, title: "Add repository" });
    if (typeof picked !== "string") return;
    try {
      await store.addRepo(picked);
    } catch (e) {
      error = String(e);
    }
  }

  async function refreshAll() {
    await Promise.all(store.repos.map((r) => store.refreshWorktrees(r.path)));
    await store.refresh();
  }

  function folderName(p: string) {
    return p.split(/[\\/]/).filter(Boolean).pop() ?? p;
  }

  function label(wt: Worktree) {
    if (wt.bare) return "(bare)";
    if (wt.branch) return wt.branch;
    return `detached @ ${wt.head?.slice(0, 7) ?? "?"}`;
  }
</script>

<aside class="sidebar">
  <div class="toolbar">
    <span class="title">Repositories</span>
    <span class="spacer"></span>
    <button title="Refresh" onclick={refreshAll}><Icon name="refresh" /></button>
    <button title="Add repository…" onclick={addRepo}><Icon name="plus" /></button>
    {#if store.layout.sidebarDocked}
      <button title="Collapse sidebar (⌘B)" onclick={() => store.setSidebarDocked(false)}>
        <Icon name="sidebar" />
      </button>
    {:else}
      <button class="on" title="Dock sidebar (⌘B)" onclick={() => store.setSidebarDocked(true)}>
        <Icon name="pin" />
      </button>
    {/if}
  </div>

  {#if error}<div class="error">{error}</div>{/if}

  <div class="list">
    {#if store.repos.length === 0}
      <div class="empty">
        No repositories yet.<br />
        <button class="primary" onclick={addRepo}><Icon name="plus" /> Add repository</button>
      </div>
    {/if}

    {#each store.repos as repo (repo.path)}
      {@const collapsed = store.collapsed[repo.path]}
      {@const wts = store.worktrees[repo.path] ?? []}
      <div class="repo" class:missing={!repo.ok}>
        <div
          class="repo-row"
          role="button"
          tabindex="0"
          title={repo.path}
          onclick={() => store.toggleCollapsed(repo.path)}
          onkeydown={(e) => e.key === "Enter" && store.toggleCollapsed(repo.path)}
          onmouseleave={() => confirmRemove === repo.path && (confirmRemove = null)}
        >
          <span class="chev" class:open={!collapsed}><Icon name="chevron" size={12} /></span>
          <Icon name="repo" />
          <span class="name">{repo.name}</span>
          <span class="count">{wts.length || ""}</span>
          {#if confirmRemove === repo.path}
            <button
              class="remove confirm"
              onclick={(e) => {
                e.stopPropagation();
                store.removeRepo(repo.path);
              }}>Remove</button
            >
          {:else}
            <button
              class="remove"
              title="Remove from list"
              onclick={(e) => {
                e.stopPropagation();
                confirmRemove = repo.path;
              }}><Icon name="close" size={12} /></button
            >
          {/if}
        </div>

        {#if !collapsed}
          {#if store.worktreeErrors[repo.path]}
            <div class="wt-error">{store.worktreeErrors[repo.path]}</div>
          {/if}
          {#each wts as wt (wt.path)}
            {@const selected = store.selectedWorktree === wt.path}
            {@const dirty = store.dirty[wt.path] ?? 0}
            <div
              class="wt"
              class:selected
              class:prunable={wt.prunable}
              role="button"
              tabindex="0"
              title={wt.path}
              onclick={() => !wt.bare && store.selectWorktree(repo.path, wt.path)}
              onkeydown={(e) => e.key === "Enter" && store.selectWorktree(repo.path, wt.path)}
            >
              <span class="wt-icon"><Icon name="branch" /></span>
              <span class="wt-text">
                <span class="branch" class:detached={wt.detached}>{label(wt)}</span>
                <span class="folder">
                  {folderName(wt.path)}{#if wt.isMain}<span class="tag">main</span>{/if}
                  {#if wt.locked}<span class="tag">locked</span>{/if}
                  {#if wt.prunable}<span class="tag">missing</span>{/if}
                </span>
              </span>
              {#if dirty > 0}<span class="dirty" title="{dirty} uncommitted change(s)">{dirty}</span>{/if}
            </div>
          {/each}
        {/if}
      </div>
    {/each}
  </div>
</aside>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    background: var(--bg-pane);
    min-width: 0;
    height: 100%;
  }
  .list {
    flex: 1;
    overflow-y: auto;
    padding: 4px 0 12px;
  }
  .empty .primary {
    margin-top: 10px;
    border-color: var(--border);
    background: var(--bg);
  }
  .repo-row {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 5px 8px 5px 6px;
    font-weight: 600;
    color: var(--fg);
  }
  .repo-row:hover { background: var(--bg-hover); }
  .missing .name { color: var(--fg-faint); text-decoration: line-through; }
  .chev { display: inline-flex; transition: transform 0.12s; color: var(--fg-dim); }
  .chev.open { transform: rotate(90deg); }
  .name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .count { color: var(--fg-faint); font-weight: 400; font-size: 11px; }
  .remove { visibility: hidden; padding: 1px 4px; color: var(--fg-dim); font-weight: 400; }
  .repo-row:hover .remove, .remove.confirm { visibility: visible; }
  .remove.confirm { color: var(--del); font-size: 11px; border-color: var(--del); }

  .wt {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 4px 10px 4px 26px;
    border-left: 2px solid transparent;
  }
  .wt:hover { background: var(--bg-hover); }
  .wt.selected {
    background: var(--bg-sel);
    border-left-color: var(--accent);
  }
  .wt.prunable { opacity: 0.55; }
  .wt-icon { color: var(--fg-dim); display: inline-flex; flex: none; }
  .wt.selected .wt-icon { color: var(--accent); }
  .wt-text { display: flex; flex-direction: column; min-width: 0; flex: 1; }
  .branch {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .branch.detached { font-style: italic; color: var(--fg-dim); }
  .folder {
    font-size: 11px;
    color: var(--fg-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    margin-left: 5px;
    padding: 0 4px;
    border-radius: 3px;
    background: var(--bg-hover);
    font-size: 10px;
  }
  .dirty {
    flex: none;
    min-width: 18px;
    padding: 0 5px;
    border-radius: 9px;
    background: color-mix(in srgb, var(--mod) 20%, transparent);
    color: var(--mod);
    font-size: 11px;
    font-weight: 600;
    text-align: center;
  }
  .wt-error { color: var(--del); font-size: 11px; padding: 2px 10px 4px 28px; }
</style>
