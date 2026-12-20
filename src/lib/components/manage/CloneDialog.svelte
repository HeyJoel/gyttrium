<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import Modal from "./Modal.svelte";
  import PathField from "../form/PathField.svelte";
  import Field from "../form/Field.svelte";
  import RunProgress from "./RunProgress.svelte";
  import { GitRun } from "#lib/gitRun.svelte.ts";
  import { tildify } from "#lib/paths.ts";
  import { errMsg } from "#lib/helpers.ts";

  let {
    onclose,
    url: given = "",
    oncloned,
  }: {
    onclose: () => void;
    /** A URL to start with (a link to a repo that isn't here); otherwise one on the clipboard is used. */
    url?: string;
    /** Instead of showing the new repo here, hand it on (it's not yet in the list). */
    oncloned?: (path: string) => Promise<void>;
  } = $props();

  // svelte-ignore state_referenced_locally
  let url = $state(given);
  let parent = $state(store.newRepoParent());
  let name = $state("");
  let nameEdited = $state(false);
  const run = new GitRun();
  onDestroy(() => run.dispose());
  let cloning = $derived(run.phase === "running");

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
    const path = await run.run("clone-progress", "clone", () => api.cloneRepo(url, dest));
    if (path === undefined) return;
    // Cloned: the dialog's done, so anything that goes wrong from here is a toast, not an error in it.
    store.rememberRepoParent(parent);
    store.showToast(`Cloned ${name}`);
    // Started before closing: closing clears what the dialog was opened with, which the props still read from.
    const own = !oncloned;
    const adding = oncloned ? oncloned(path) : store.addRepo(path);
    onclose();
    try {
      await adding;
      if (own) store.view.sidebarPanel = "worktrees";
    } catch (e) {
      store.showToast(errMsg(e), 8000);
    }
  }
</script>

<Modal title="Clone a repository" size="m" busy={cloning} {onclose}>
  <Field label="Repository URL">
    <!-- svelte-ignore a11y_autofocus -->
    <input
      aria-label="Repository URL"
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
      type="text"
      class="text-field mono"
      autofocus
      placeholder="git@github.com:org/repo.git or https://…"
      bind:value={url}
      disabled={cloning}
    />
  </Field>
  <PathField label="Into folder" bind:value={parent} disabled={cloning} onbrowse={browse}>
    {#snippet help()}{#if dest}Clones to <span class="mono">{dest}</span>{/if}{/snippet}
  </PathField>
  <Field label="Folder name">
    <input
      aria-label="Folder name"
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
      type="text"
      class="text-field mono"
      bind:value={name}
      disabled={cloning}
      oninput={() => (nameEdited = true)}
    />
  </Field>
  <RunProgress {run} doing="Cloning {name}" failed="Clone failed" />

  {#snippet footer()}Signs in with your git credential helper or SSH keys{/snippet}
  {#snippet actions()}
    {#if cloning}
      <button onclick={() => api.cancelClone()}>Stop</button>
    {:else}
      <button onclick={onclose}>Cancel</button>
    {/if}
    <button class="primary" disabled={!url.trim() || !dest || cloning} onclick={go}>
      {cloning ? "Cloning…" : "Clone"}
    </button>
  {/snippet}
</Modal>
