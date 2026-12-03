<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import Modal from "./Modal.svelte";
  import { tildify } from "#lib/paths.ts";

  let { onclose }: { onclose: () => void } = $props();

  const LAST = "gw.cloneParent";
  let url = $state("");
  let parent = $state(localStorageGet(LAST) ?? defaultParent());
  let name = $state("");
  let nameEdited = $state(false);
  let cloning = $state(false);
  let progress = $state("");
  let error = $state<string | null>(null);

  function localStorageGet(k: string) {
    try {
      return localStorage.getItem(k);
    } catch {
      return null;
    }
  }
  /** Default to the folder most existing repos live in (e.g. ~/dev). */
  function defaultParent() {
    const counts = new Map<string, number>();
    for (const r of store.repos) {
      const p = r.path.replace(/[\\/][^\\/]+$/, "");
      counts.set(p, (counts.get(p) ?? 0) + 1);
    }
    return tildify([...counts.entries()].sort((a, b) => b[1] - a[1])[0]?.[0] ?? "");
  }

  // Like TortoiseGit: start with the clone URL on the clipboard, if there is one.
  onMount(() => {
    api
      .clipboardGitUrl()
      .then((u) => u && !url && (url = u))
      .catch(() => {});
  });

  // Suggest the folder name from the URL until the user types their own.
  $effect(() => {
    const u = url;
    if (nameEdited) return;
    if (!u.trim()) {
      name = "";
      return;
    }
    api.repoNameFromUrl(u).then((n) => !nameEdited && (name = n));
  });

  let sep = $derived(parent.includes("\\") ? "\\" : "/");
  let dest = $derived(parent && name ? `${parent.replace(/[\\/]+$/, "")}${sep}${name}` : "");

  async function browse() {
    const p = await open({ directory: true, title: "Clone into folder", defaultPath: parent || undefined });
    if (typeof p === "string") parent = tildify(p);
  }

  async function go() {
    if (!url.trim() || !dest || cloning) return;
    cloning = true;
    error = null;
    progress = "Starting…";
    const unlisten = await listen<string>("clone-progress", (e) => (progress = e.payload));
    try {
      const path = await api.cloneRepo(url, dest);
      try {
        localStorage.setItem(LAST, parent);
      } catch {}
      await store.addRepo(path);
      store.view.sidebarPanel = "worktrees";
      store.showToast(`Cloned ${name}`);
      onclose();
    } catch (e) {
      error = String(e);
    } finally {
      unlisten();
      cloning = false;
    }
  }
</script>

<Modal title="Clone a repository" width={560} busy={cloning} {onclose}>
  <div class="field">
    Repository URL
    <!-- svelte-ignore a11y_autofocus -->
    <input
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
      type="text"
      class="mono"
      autofocus
      placeholder="git@github.com:org/repo.git or https://…"
      bind:value={url}
      disabled={cloning}
    />
  </div>
  <div class="field">
    Into folder
    <div class="inline">
      <input
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="mono"
        bind:value={parent}
        disabled={cloning}
      />
      <button onclick={browse} disabled={cloning}>Browse…</button>
    </div>
  </div>
  <div class="field">
    Folder name
    <input
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
      type="text"
      class="mono"
      bind:value={name}
      disabled={cloning}
      oninput={() => (nameEdited = true)}
    />
  </div>
  {#if dest}<p class="note">Clones to <span class="mono">{dest}</span></p>{/if}
  <p class="note">Uses your git credential helper / SSH keys; there's no password prompt.</p>
  {#if cloning}<p class="note progress mono">{progress}</p>{/if}
  {#if error}<div class="error">{error}</div>{/if}

  {#snippet actions()}
    {#if cloning}
      <button onclick={() => api.cancelClone()}>Cancel clone</button>
    {:else}
      <button onclick={onclose}>Cancel</button>
    {/if}
    <button class="primary" disabled={!url.trim() || !dest || cloning} onclick={go}>
      {cloning ? "Cloning…" : "Clone"}
    </button>
  {/snippet}
</Modal>

<style>
  .progress {
    padding: 6px 8px;
    border-radius: 6px;
    background: var(--bg-pane);
    color: var(--fg);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
