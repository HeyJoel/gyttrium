<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "$lib/api";
  import { store } from "$lib/store.svelte";
  import Modal from "./Modal.svelte";

  let { repo, onclose }: { repo: string; onclose: () => void } = $props();

  let mode = $state<"new" | "existing">("new");
  let branch = $state("");
  let start = $state("");
  let existing = $state("");
  let candidates = $state.raw<string[]>([]);
  let folder = $state("");
  let folderEdited = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  let wts = $derived(store.worktrees[repo] ?? []);
  let main = $derived(wts.find((w) => w.isMain) ?? wts[0]);
  let inUse = $derived(new Set(wts.map((w) => w.branch).filter(Boolean) as string[]));
  let sep = $derived(repo.includes("\\") ? "\\" : "/");
  // Suggested home for new worktrees: a sibling "<repo>.worktrees" folder.
  let baseFolder = $derived(
    repo.replace(/[\\/][^\\/]+$/, "") + sep + repo.split(/[\\/]/).pop()! + ".worktrees",
  );

  // Branch list + the default branch to start from.
  $effect(() => {
    if (!main) return;
    api
      .getBranchInfo(main.path, main.branch, null)
      .then((info) => {
        candidates = info.candidates;
        start = info.base ?? (main.branch ?? "HEAD");
      })
      .catch((e) => (error = String(e)));
  });

  let available = $derived(candidates.filter((c) => !inUse.has(c) && !inUse.has(c.replace(/^[^/]+\//, ""))));
  let chosen = $derived(mode === "new" ? branch.trim() : existing);

  // Keep the folder in step with the branch name until the user edits it.
  $effect(() => {
    const b = chosen;
    if (folderEdited) return;
    const local = mode === "existing" && b.startsWith("origin/") ? b.slice(7) : b;
    folder = b ? `${baseFolder}${sep}${local.replace(/[\\/:*?"<>|\s]+/g, "-")}` : "";
  });

  async function browse() {
    const p = await open({ directory: true, title: "Folder for the new worktree's parent" });
    if (typeof p === "string") {
      const leaf = folder.split(/[\\/]/).pop() || chosen.replace(/[\\/]+/g, "-");
      folder = `${p}${sep}${leaf}`;
      folderEdited = true;
    }
  }

  let validBranch = $derived(mode === "existing" ? !!existing : /^[^\s~^:?*[\\]+$/.test(branch.trim()) && !branch.trim().endsWith("/"));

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
    <label class:on={mode === "new"}><input type="radio" checked={mode === "new"} onchange={() => (mode = "new")} /> New branch</label>
    <label class:on={mode === "existing"}><input type="radio" checked={mode === "existing"} onchange={() => (mode = "existing")} /> Existing branch</label>
  </div>

  {#if mode === "new"}
    <div class="field">
      Branch name
      <!-- svelte-ignore a11y_autofocus -->
      <input type="text" class="mono" autofocus placeholder="feature/my-change" bind:value={branch} onkeydown={(e) => e.key === "Enter" && create()} />
    </div>
    <div class="field">
      Start from
      <select bind:value={start}>
        {#each candidates as c}<option value={c}>{c}</option>{/each}
        <option value="HEAD">HEAD of {main?.branch ?? "main worktree"}</option>
      </select>
    </div>
  {:else}
    <div class="field">
      Branch to check out
      <select bind:value={existing}>
        <option value="" disabled>Choose a branch…</option>
        {#each available as c}<option value={c}>{c}</option>{/each}
      </select>
    </div>
    <p class="note">Remote branches get a local tracking branch of the same name. Branches already checked out in a worktree aren't listed.</p>
  {/if}

  <div class="field">
    Folder
    <div class="inline">
      <input type="text" class="mono" bind:value={folder} oninput={() => (folderEdited = true)} />
      <button onclick={browse}>Browse…</button>
    </div>
  </div>
  {#if error}<div class="error">{error}</div>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" disabled={!validBranch || !folder || busy} onclick={create}>
      {busy ? "Creating…" : "Create worktree"}
    </button>
  {/snippet}
</Modal>
