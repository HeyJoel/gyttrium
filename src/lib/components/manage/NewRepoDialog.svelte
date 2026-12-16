<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "#lib/api.ts";
  import { errMsg } from "#lib/helpers.ts";
  import type { InitTarget } from "#lib/types.ts";
  import { store } from "#lib/store.svelte.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import PathField from "../form/PathField.svelte";
  import Field from "../form/Field.svelte";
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

<Modal title="New repository" size="m" {busy} {onclose}>
  <!-- svelte-ignore a11y_autofocus -->
  <PathField
    label="Folder"
    bind:value={dest}
    disabled={busy}
    autofocus
    placeholder="~/dev/my-project"
    error={target?.kind === "file" ? "That's a file, not a folder." : null}
    onbrowse={browse}
    onfocus={(e) => {
      // Start at the end, where the new folder's name goes.
      if (placedCaret) return;
      placedCaret = true;
      const len = e.currentTarget.value.length;
      e.currentTarget.setSelectionRange(len, len);
    }}
  >
    {#snippet help()}
      {#if target?.kind === "new"}
        Creates the folder <span class="mono">{dest.trim()}</span>.
      {:else if target?.kind === "files"}
        The folder has files in it. They stay as they are, ready for you to commit.
      {:else if target?.kind === "repo"}
        This folder is already a repository, so it's just added to the list.
      {/if}
    {/snippet}
  </PathField>
  {#if target?.inside}
    <Callout kind="warn">
      This folder is inside the repository <span class="mono">{tildify(target.inside)}</span>, so the new one would be
      nested in it.
    </Callout>
  {/if}
  {#if !isRepo}
    <Field label="Initial branch">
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
    </Field>
    <Field label="Remote URL" optional>
      <input
        aria-label="Remote URL"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono"
        placeholder="git@github.com:org/repo.git"
        bind:value={remote}
        disabled={busy}
      />
    </Field>
  {/if}
  {#if error}<Callout kind="error">{error}</Callout>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button
      class="primary"
      disabled={!ready || busy || target?.kind === "file" || (!isRepo && !branch.trim())}
      onclick={go}
    >
      {isRepo ? "Add repository" : "Create repository"}
    </button>
  {/snippet}
</Modal>
