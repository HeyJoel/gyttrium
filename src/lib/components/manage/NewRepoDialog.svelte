<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "#lib/api.ts";
  import { errMsg } from "#lib/helpers.ts";
  import type { InitTarget } from "#lib/types.ts";
  import { store } from "#lib/store.svelte.ts";
  import Modal from "./Modal.svelte";
  import { baseName, tildify } from "#lib/paths.ts";

  let { onclose }: { onclose: () => void } = $props();

  // One path box rather than folder + name: it covers a new folder and an
  // existing one (with files in it) alike. It starts at the usual parent
  // folder, ready for a name to be typed on the end.
  const parent = store.newRepoParent();
  const sep = parent.includes("\\") ? "\\" : "/";
  let dest = $state(parent ? parent.replace(/[\\/]+$/, "") + sep : "");
  let branch = $state("main");
  let branchEdited = $state(false);
  let remote = $state("");
  let target = $state<InitTarget | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let placedCaret = false;

  onMount(() => {
    api
      .defaultBranch()
      .then((b) => !branchEdited && (branch = b))
      .catch(() => {});
  });

  // A path ending in a separator is still waiting for its folder name.
  let ready = $derived(!!dest.trim() && !/[\\/]$/.test(dest.trim()));

  // Look up what's at the path, a moment after typing stops.
  $effect(() => {
    const d = dest.trim();
    target = null;
    if (!ready) return;
    const t = setTimeout(() => {
      api
        .initTarget(d)
        .then((r) => dest.trim() === d && (target = r))
        .catch(() => {});
    }, 150);
    return () => clearTimeout(t);
  });

  let isRepo = $derived(target?.kind === "repo");

  async function browse() {
    const p = await open({ directory: true, title: "Folder for the new repository", defaultPath: parent || undefined });
    if (typeof p === "string") dest = tildify(p);
  }

  async function go() {
    if (!ready || busy || target?.kind === "file") return;
    busy = true;
    error = null;
    try {
      const r = await api.initRepo(dest.trim(), branch.trim(), remote.trim());
      store.rememberRepoParent(tildify(r.path.replace(/[\\/][^\\/]+$/, "")));
      await store.addRepo(r.path);
      store.view.sidebarPanel = "worktrees";
      const name = baseName(r.path);
      if (r.warning) store.showToast(r.warning, 6000);
      else store.showToast(r.created ? `Created ${name}` : `${name} is already a repository, so it was added`);
      onclose();
    } catch (e) {
      error = errMsg(e);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="New repository" width={560} {busy} {onclose}>
  <div class="field">
    Folder
    <div class="inline">
      <!-- svelte-ignore a11y_autofocus -->
      <input
        aria-label="Folder"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono"
        autofocus
        placeholder="~/dev/my-project"
        bind:value={dest}
        disabled={busy}
        onfocus={(e) => {
          // Start at the end, where the new folder's name goes.
          if (placedCaret) return;
          placedCaret = true;
          const len = e.currentTarget.value.length;
          e.currentTarget.setSelectionRange(len, len);
        }}
      />
      <button onclick={browse} disabled={busy}>Browse…</button>
    </div>
  </div>
  {#if target?.kind === "new"}
    <p class="note">Creates the folder <span class="mono">{dest.trim()}</span>.</p>
  {:else if target?.kind === "files"}
    <p class="note">The folder has files in it. They stay as they are, ready for you to commit.</p>
  {:else if target?.kind === "repo"}
    <p class="note">This folder is already a repository, so it will just be added to the list.</p>
  {:else if target?.kind === "file"}
    <div class="error">That's a file, not a folder.</div>
  {/if}
  {#if target?.inside}
    <div class="warn">
      This folder is inside the repository <span class="mono">{tildify(target.inside)}</span>, so the new one would be
      nested in it.
    </div>
  {/if}
  {#if !isRepo}
    <div class="field">
      Initial branch
      <input
        aria-label="Initial branch"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono"
        bind:value={branch}
        disabled={busy}
        oninput={() => (branchEdited = true)}
      />
    </div>
    <div class="field">
      Remote URL (optional)
      <input
        aria-label="Remote URL (optional)"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono"
        placeholder="git@github.com:org/repo.git"
        bind:value={remote}
        disabled={busy}
      />
    </div>
  {/if}
  {#if error}<div class="error">{error}</div>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button
      class="primary"
      disabled={!ready || busy || target?.kind === "file" || (!isRepo && !branch.trim())}
      onclick={go}
    >
      {isRepo ? "Add" : "Create"}
    </button>
  {/snippet}
</Modal>
