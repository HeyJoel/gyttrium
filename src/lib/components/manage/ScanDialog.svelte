<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import Option from "../form/Option.svelte";
  import PathField from "../form/PathField.svelte";
  import Field from "../form/Field.svelte";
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
  let pickable = $derived(found.filter((f) => !known.has(f.path)));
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

<Modal title="Add repositories from a folder" size="l" busy={adding} {onclose}>
  <PathField label="Folder to scan" bind:value={root} placeholder="e.g. ~/dev" onchange={scan} onbrowse={browse} />
  <Field label="Look for repositories">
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
  </Field>

  <Option bind:checked={watch} description="Repositories added to it or removed from it update the list by themselves.">
    Keep watching this folder
  </Option>

  {#if error}<Callout kind="error">{error}</Callout>{/if}
  {#if scanning}<p class="note">Scanning…</p>{/if}

  {#if scanned && !scanning}
    {#if !found.length}
      <p class="note">
        No repositories found {depth === 1 ? "directly inside this folder" : `within ${depth} levels`}.
      </p>
    {:else}
      <div class="list-box pick-list" style="--cols: 13px minmax(0, 1fr) minmax(0, 1.4fr) 44px">
        <div class="row head">
          <input
            type="checkbox"
            aria-label="Select all"
            title="Select all"
            checked={pickable.length > 0 && selected.length === pickable.length}
            indeterminate={selected.length > 0 && selected.length < pickable.length}
            disabled={!pickable.length}
            onchange={(e) => (picked = Object.fromEntries(pickable.map((f) => [f.path, e.currentTarget.checked])))}
          />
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
