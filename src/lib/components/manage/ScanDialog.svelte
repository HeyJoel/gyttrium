<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import Modal from "./Modal.svelte";
  import Dropdown from "../Dropdown.svelte";
  import { baseName, tildify } from "#lib/paths.ts";

  let { onclose }: { onclose: () => void } = $props();

  let root = $state("");
  /** How many folder levels below the chosen folder to look for repos (1–3). */
  let depth = $state(1);
  /** Keep the folder watched so new repos appear automatically. */
  let watch = $state(true);
  let found = $state.raw<{ path: string; name: string }[]>([]);
  let picked = $state<Record<string, boolean>>({});
  let scanning = $state(false);
  let adding = $state(false);
  let scanned = $state(false);
  let error = $state<string | null>(null);

  let known = $derived(new Set(store.repos.map((r) => r.path)));
  let selected = $derived(found.filter((f) => picked[f.path] && !known.has(f.path)));

  async function browse() {
    const p = await open({ directory: true, title: "Folder containing repositories" });
    if (typeof p === "string") {
      root = tildify(p);
      scan();
    }
  }

  async function scan() {
    if (!root) return;
    scanning = true;
    error = null;
    try {
      found = await api.scanRepos(root, depth);
      picked = Object.fromEntries(found.map((f) => [f.path, !known.has(f.path)]));
      scanned = true;
    } catch (e) {
      error = String(e);
    } finally {
      scanning = false;
    }
  }

  async function add() {
    adding = true;
    error = null;
    try {
      if (watch) {
        // Unticked repos are remembered as hidden so they stay out of the list.
        const hidden = found.filter((f) => !picked[f.path] && !known.has(f.path)).map((f) => f.path);
        await store.watchFolder(root, depth, hidden);
        store.showToast(`Watching ${baseName(root)}`);
      } else {
        await store.addRepos(selected.map((f) => f.path));
      }
      onclose();
    } catch (e) {
      error = String(e);
    } finally {
      adding = false;
    }
  }

  function rel(p: string) {
    const t = tildify(p);
    const r = root.replace(/[\\/]+$/, "");
    return t.startsWith(r) ? t.slice(r.length).replace(/^[\\/]/, "") || "." : t;
  }
</script>

<Modal title="Add repositories from a folder" width={560} busy={adding} {onclose}>
  <div class="field">
    Folder to scan
    <div class="inline">
      <input
        aria-label="Folder to scan"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono"
        placeholder="e.g. ~/dev"
        bind:value={root}
        onchange={scan}
      />
      <button onclick={browse}>Browse…</button>
    </div>
  </div>
  <div class="field">
    Look for repositories
    <Dropdown
      label="Look for repositories"
      options={[
        { value: 1, label: "1 level down (e.g. ~/dev/repo)" },
        { value: 2, label: "2 levels down (e.g. ~/dev/work/repo)" },
        { value: 3, label: "3 levels down (e.g. ~/dev/work/client/repo)" },
      ]}
      bind:value={depth}
      onchange={scan}
    />
  </div>

  <label class="check">
    <input type="checkbox" bind:checked={watch} />
    Keep watching this folder — repos added or removed there update the list automatically
  </label>

  {#if error}<div class="error">{error}</div>{/if}
  {#if scanning}<p class="note">Scanning…</p>{/if}

  {#if scanned && !scanning}
    {#if !found.length}
      <p class="note">
        No repositories found {depth === 1 ? "directly inside this folder" : `within ${depth} levels`}.
      </p>
    {:else}
      <div class="list-box pick-list" style="--cols: 13px minmax(0, 1fr) minmax(0, 1.4fr) 44px">
        <div class="row head" aria-hidden="true">
          <span></span>
          <span>Repository</span>
          <span>Folder</span>
          <span></span>
        </div>
        {#each found as f (f.path)}
          {@const isKnown = known.has(f.path)}
          <label class="check row" class:off={isKnown} title={tildify(f.path)}>
            <input
              type="checkbox"
              disabled={isKnown}
              checked={isKnown || !!picked[f.path]}
              onchange={(e) => (picked[f.path] = e.currentTarget.checked)}
            />
            <span class="pick-cell"><span class="pick-name">{f.name}</span></span>
            <span class="pick-cell"><span class="pick-detail mono">{rel(f.path)}</span></span>
            <span class="pick-cell">
              {#if isKnown}<span class="pick-tag">added</span>{/if}
            </span>
          </label>
        {/each}
      </div>
    {/if}
  {/if}

  {#snippet actions()}
    {#if found.length}
      <button onclick={() => (picked = Object.fromEntries(found.map((f) => [f.path, selected.length === 0])))}>
        {selected.length ? "Select none" : "Select all"}
      </button>
    {/if}
    <span style="flex:1"></span>
    <button onclick={onclose} disabled={adding}>Cancel</button>
    <button class="primary" disabled={(!watch && !selected.length) || !root || adding} onclick={add}>
      {adding
        ? "Adding…"
        : watch
          ? `Watch folder${selected.length ? ` (${selected.length} new)` : ""}`
          : `Add ${selected.length || ""}`}
    </button>
  {/snippet}
</Modal>
