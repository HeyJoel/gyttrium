<script lang="ts">
  import { untrack } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import Modal from "./Modal.svelte";
  import { tildify } from "#lib/paths.ts";
  import type { BranchRef } from "#lib/types.ts";
  import Dropdown, { type DropdownOption } from "../Dropdown.svelte";
  import { branchSlug, worktreeFolder, worktreeFolderPrefix } from "#lib/worktreePath.ts";

  let {
    repo,
    branch: presetBranch = null,
    onclose,
  }: { repo: string; branch?: string | null; onclose: () => void } = $props();

  // Opened from a branch ("New worktree from this branch…"): check it out.
  let mode = $state<"new" | "existing">(untrack(() => (presetBranch ? "existing" : "new")));
  let branch = $state("");
  let start = $state("");
  let existing = $state(untrack(() => presetBranch ?? ""));
  let refs = $state.raw<BranchRef[] | null>(null);
  let folder = $state("");
  let folderEdited = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  let wts = $derived(store.worktrees[repo] ?? []);
  let main = $derived(wts.find((w) => w.isMain) ?? wts[0]);
  // Branches checked out in a worktree. Git allows each branch in only one.
  let inUse = $derived(new Set(wts.map((w) => w.branch).filter(Boolean)));

  // Branch list (local branches first, then remote, each newest first) and
  // the default branch to start from.
  $effect(() => {
    const m = main;
    if (!m) return;
    api
      .listBranchRefs(m.path)
      .then((r) => (refs = [...r.filter((b) => !b.remote), ...r.filter((b) => b.remote)]))
      .catch((e) => (error = String(e)));
    api
      .getBranchInfo(m.path, m.branch, null, null)
      .then((info) => (start = info.base ?? m.branch ?? m.head ?? ""))
      .catch((e) => (error = String(e)));
  });

  // Branches to start a new one from, plus the commit of any worktree on a
  // detached HEAD (a worktree on a branch is already covered by the branch).
  // Detached commits go by hash, so the label says exactly what you get.
  let startOptions = $derived<DropdownOption[]>([
    ...(refs ?? []).map((r) => ({ value: r.name, tags: r.remote ? ["remote"] : [] })),
    ...wts
      .filter((w) => w.detached && w.head)
      .map((w) => ({
        value: w.head!,
        label: `Detached HEAD ${w.head!.slice(0, 7)}`,
        tags: [w.isMain ? "main worktree" : (w.path.split(/[\\/]/).pop() ?? w.path)],
      })),
  ]);

  // Branches to check out. Those already in a worktree stay listed but can't
  // be picked, so it's clear why. A remote branch counts as in use when its
  // local namesake is, since checking it out would make that branch.
  let existingOptions = $derived<DropdownOption[]>(
    (refs ?? []).map((r) => {
      const used = inUse.has(r.name) || (r.remote && inUse.has(r.name.replace(/^[^/]+\//, "")));
      return {
        value: r.name,
        tags: [...(r.remote ? ["remote"] : []), ...(used ? ["in worktree"] : [])],
        disabled: used,
      };
    }),
  );

  let chosen = $derived(mode === "new" ? branch.trim() : existing);

  // A parent folder picked with Browse… before a branch was named; the
  // branch's folder still goes inside it as the name is typed.
  let parentDir = $state<string | null>(null);

  // Keep the folder in step with the branch name until the user edits it.
  // The location comes from Settings › Worktrees. Before a branch is named it
  // shows the path up to where the branch goes, so it's clear it fills itself in.
  $effect(() => {
    const b = chosen;
    if (folderEdited) return;
    const pattern = store.prefs.worktreePattern;
    if (parentDir !== null) folder = joinPath(parentDir, b ? branchSlug(b) : "");
    else folder = b ? worktreeFolder(pattern, repo, b) : worktreeFolderPrefix(pattern, repo);
  });

  function joinPath(dir: string, leaf: string) {
    const sep = dir.includes("\\") ? "\\" : "/";
    return tildify(`${dir.replace(/[\\/]+$/, "")}${sep}${leaf}`);
  }

  async function browse() {
    const p = await open({ directory: true, title: "Folder for the new worktree's parent" });
    if (typeof p !== "string") return;
    if (!chosen && !folderEdited) {
      parentDir = p;
      return;
    }
    folder = joinPath(p, folder.split(/[\\/]/).pop() || branchSlug(chosen));
    folderEdited = true;
  }

  let validBranch = $derived(
    mode === "existing"
      ? !!existing && !existingOptions.find((o) => o.value === existing)?.disabled
      : /^[^\s~^:?*[\\]+$/.test(branch.trim()) && !branch.trim().endsWith("/"),
  );

  async function create() {
    if (!validBranch || !folder || busy) return;
    busy = true;
    error = null;
    try {
      const path =
        mode === "new"
          ? await api.addWorktree(repo, folder, branch.trim(), start || null)
          : await api.addWorktree(repo, folder, null, existing);
      await store.worktreesChanged(repo, path);
      store.showToast(`Created worktree for ${chosen}`);
      onclose();
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<Modal title="New worktree" width={540} {busy} {onclose}>
  <div class="seg-choice">
    <label class:on={mode === "new"}>
      <input type="radio" checked={mode === "new"} onchange={() => (mode = "new")} /> New branch
    </label>
    <label class:on={mode === "existing"}>
      <input type="radio" checked={mode === "existing"} onchange={() => (mode = "existing")} /> Existing branch
    </label>
  </div>

  {#if mode === "new"}
    <div class="field">
      Branch name
      <!-- svelte-ignore a11y_autofocus -->
      <input
        aria-label="Branch name"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono"
        autofocus
        placeholder="feature/my-change"
        bind:value={branch}
      />
    </div>
    <div class="field">
      Start from
      <Dropdown
        options={startOptions}
        bind:value={start}
        label="Start from"
        mono
        filter
        loading={!refs}
        filterPlaceholder="Filter branches"
      />
    </div>
  {:else}
    <div class="field">
      Branch to check out
      <Dropdown
        options={existingOptions}
        bind:value={existing}
        label="Branch to check out"
        mono
        filter
        autofocus
        loading={!refs}
        placeholder="Choose a branch…"
        filterPlaceholder="Filter branches"
      />
    </div>
    <p class="note">Remote branches get a local tracking branch of the same name.</p>
  {/if}

  <div class="field">
    Folder
    <div class="inline">
      <input
        aria-label="Folder"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono"
        bind:value={folder}
        oninput={() => (folderEdited = true)}
      />
      <button onclick={browse}>Browse…</button>
    </div>
  </div>
  {#if error}<div class="error">Error: {error}</div>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" disabled={!validBranch || !folder || busy} onclick={create}>
      {busy ? "Creating…" : "Create worktree"}
    </button>
  {/snippet}
</Modal>
