<script lang="ts">
  // In place of the history (or file browser) when the worktree or branch
  // shown was removed outside the app (see View.gone). Going elsewhere is the
  // user's call, so this offers the repo's main worktree rather than opening it.
  import { store } from "#lib/store.svelte.ts";
  import { tildify } from "#lib/paths.ts";
  import Icon from "./Icon.svelte";

  let kind = $derived(store.view.gone);
  let repo = $derived(store.view.selectedRepo);
  let main = $derived(store.mainWorktree(repo));
  let mainName = $derived(main ? (main.branch ?? main.path.split(/[\\/]/).pop()) : null);
  // The main worktree is where a branch is read from, so it's somewhere else
  // to go even then; not for a removed worktree that was somehow the main one.
  let canOpen = $derived(!!main && (kind === "branch" || main.path !== store.view.selectedWorktree));
</script>

<div class="gone" role="status">
  <Icon name={kind === "branch" ? "branch" : "folder"} size={22} />
  {#if kind === "branch"}
    <div class="title">This branch is gone</div>
  {:else}
    <div class="title">This worktree is gone</div>
    <p class="name selectable">{tildify(store.view.selectedWorktree)}</p>
  {/if}
  {#if canOpen && repo && main}
    <button class="primary" onclick={() => store.view.selectWorktree(repo, main.path)}>Open {mainName}</button>
  {/if}
</div>

<style>
  .gone {
    /* Fills the pane, both as a flex item (the history) and in a block (the
       file browser's list), and centres its content in it. */
    flex: 1 1 0;
    height: 100%;
    min-height: 0;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 28px 20px;
    text-align: center;
    color: var(--fg-dim);
    line-height: 1.45;
  }
  .title {
    color: var(--fg);
    font-weight: 600;
  }
  p {
    margin: 0;
    max-width: 420px;
  }
  .name {
    font-family: var(--mono);
    font-size: 11.5px;
    word-break: break-all;
  }
  button {
    margin-top: 8px;
    padding: 5px 14px;
  }
  .primary {
    background: var(--accent);
    color: white;
    border-color: var(--accent);
  }
  .primary:hover {
    background: color-mix(in srgb, var(--accent) 85%, black);
  }
</style>
