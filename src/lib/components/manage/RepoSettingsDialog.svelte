<script lang="ts">
  import { onMount, tick } from "svelte";
  import { api } from "#lib/api.ts";
  import type { RepoSettings } from "#lib/types.ts";
  import { store } from "#lib/store.svelte.ts";
  import { baseName } from "#lib/paths.ts";
  import Modal from "./Modal.svelte";
  import Dropdown, { type DropdownOption } from "../Dropdown.svelte";
  import Codicon from "../Codicon.svelte";
  import Icon from "../Icon.svelte";

  // A repo's own settings: its remotes, where pushes go, and the identity
  // its commits are made with. Changes apply as they're made.
  let {
    repo,
    editRemote = null,
    onclose,
  }: {
    repo: string;
    /** A remote to start editing (opened from its group in the sidebar). */
    editRemote?: string | null;
    onclose: () => void;
  } = $props();

  let settings = $state<RepoSettings | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  // The remote being edited: `original` is null for a new one.
  let editing = $state<{ original: string | null; name: string; url: string } | null>(null);
  let nameInput = $state<HTMLInputElement | null>(null);
  let urlInput = $state<HTMLInputElement | null>(null);

  let userName = $state("");
  let userEmail = $state("");

  const repoName = $derived(store.repos.find((r) => r.path === repo)?.name ?? baseName(repo));

  async function load() {
    const s = await api.repoSettings(repo);
    settings = s;
    return s;
  }

  onMount(async () => {
    try {
      const s = await load();
      userName = s.userName ?? "";
      userEmail = s.userEmail ?? "";
      const r = editRemote && s.remotes.find((x) => x.name === editRemote);
      if (r) startEdit(r.name, r.url, "url");
    } catch (e) {
      error = String(e);
    }
  });

  /** Run a change, then reload the settings and whatever shows them. */
  async function apply(change: () => Promise<void>, refsMoved = false): Promise<boolean> {
    busy = true;
    error = null;
    try {
      await change();
      await load();
      if (refsMoved && store.view.selectedRepo === repo) store.view.loadBranches();
      return true;
    } catch (e) {
      error = String(e);
      return false;
    } finally {
      busy = false;
    }
  }

  // --- remotes ---
  async function startEdit(original: string | null, url: string, focus: "name" | "url" = "name") {
    error = null;
    editing = { original, name: original ?? (settings?.remotes.length ? "" : "origin"), url };
    await tick();
    (focus === "url" ? urlInput : nameInput)?.focus();
  }

  async function saveRemote() {
    if (!editing || busy) return;
    const { original, name, url } = editing;
    const old = settings?.remotes.find((r) => r.name === original);
    const ok = await apply(async () => {
      if (original === null) {
        await api.addRemote(repo, name, url);
      } else {
        if (url.trim() !== old?.url) await api.setRemoteUrl(repo, original, url);
        if (name.trim() !== original) await api.renameRemote(repo, original, name);
      }
    }, original !== null);
    if (!ok) return;
    editing = null;
    // A new remote's branches aren't known until it's fetched.
    if (original === null) store.fetchRepo(repo);
  }

  /** Enter saves the row (not the dialog's Done); Escape cancels the edit (not the dialog). */
  function editKey(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.isComposing) {
      e.preventDefault();
      e.stopPropagation();
      saveRemote();
    } else if (e.key === "Escape") {
      e.stopPropagation();
      editing = null;
      error = null;
    }
  }

  function removeRemote(name: string) {
    store.confirm = {
      title: `Remove remote ${name}?`,
      message:
        "This removes the remote and its remote branches from this repository. Branches that track it stop tracking anything. Nothing changes on the server, and you can add it again later.",
      items: [],
      confirmLabel: "Remove remote",
      run: async () => {
        store.confirm = null;
        await apply(() => api.removeRemote(repo, name), true);
      },
    };
  }

  // --- pushes ---
  const UPSTREAM = "";
  let pushOptions = $derived<DropdownOption[]>([
    { value: UPSTREAM, label: "Each branch's upstream" },
    ...(settings?.remotes ?? []).map((r) => ({ value: r.name, separator: r === settings?.remotes[0] })),
  ]);

  // --- identity ---
  let identityChanged = $derived(
    !!settings && (userName.trim() !== (settings.userName ?? "") || userEmail.trim() !== (settings.userEmail ?? "")),
  );
  async function saveIdentity() {
    if (!identityChanged || busy) return true;
    const ok = await apply(() => api.setIdentity(repo, userName.trim() || null, userEmail.trim() || null));
    if (ok && store.view.selectedRepo === repo) store.view.loadUserEmail();
    return ok;
  }

  async function done() {
    if (await saveIdentity()) onclose();
  }
</script>

<Modal title="Repository settings: {repoName}" width={580} {busy} {onclose}>
  <div class="heading">Remotes</div>
  {#if settings}
    {#if settings.remotes.length || editing}
      <div class="remotes" role="table" aria-label="Remotes">
        <div class="remote head" role="row">
          <span role="columnheader">Name</span>
          <span role="columnheader">URL</span>
        </div>
        {#each settings.remotes as r (r.name)}
          {#if editing?.original === r.name}
            {@render editRow()}
          {:else}
            <div class="remote" role="row">
              <span class="rname mono" role="cell" title={r.name}>{r.name}</span>
              <span class="rurl mono" role="cell" title={r.url} data-copy={r.url}>{r.url}</span>
              <span class="ractions" role="cell">
                <button title="Edit {r.name}" disabled={busy} onclick={() => startEdit(r.name, r.url, "url")}>
                  <Codicon name="edit" size={14} />
                </button>
                <button title="Remove {r.name}…" disabled={busy} onclick={() => removeRemote(r.name)}>
                  <Codicon name="trash" size={14} />
                </button>
              </span>
            </div>
          {/if}
        {/each}
        {#if editing && editing.original === null}{@render editRow()}{/if}
      </div>
    {:else}
      <p class="note">No remotes yet. Add one to fetch from it and push to it.</p>
    {/if}
    {#if !editing}
      <div>
        <button class="add" disabled={busy} onclick={() => startEdit(null, "")}>
          <Icon name="plus" size={13} /> Add remote
        </button>
      </div>
    {/if}
  {:else if !error}
    <p class="note">Loading…</p>
  {/if}

  {#if settings && settings.remotes.length > 0}
    <div class="heading">Pushes</div>
    <div class="field">
      Push branches to
      <Dropdown
        options={pushOptions}
        value={settings.pushDefault ?? UPSTREAM}
        label="Push branches to"
        mono
        disabled={busy}
        onchange={(v: string) => apply(() => api.setPushDefault(repo, v || null))}
      />
    </div>
    <p class="note">
      Where branches are pushed, unless a branch says otherwise. Pulls still come from each branch's upstream.
    </p>
  {/if}

  {#if settings}
    <div class="heading">Commit identity</div>
    <div class="identity">
      <div class="field">
        Name
        <input
          autocapitalize="off"
          autocorrect="off"
          spellcheck="false"
          type="text"
          class="text-field"
          placeholder={settings.inheritedName ?? "Not set"}
          bind:value={userName}
          disabled={busy}
        />
      </div>
      <div class="field">
        Email
        <input
          autocapitalize="off"
          autocorrect="off"
          spellcheck="false"
          type="email"
          class="text-field"
          placeholder={settings.inheritedEmail ?? "Not set"}
          bind:value={userEmail}
          disabled={busy}
        />
      </div>
    </div>
    <p class="note">Commits in this repository use your global git identity unless you set one here.</p>
  {/if}

  {#if error}<div class="error">{error}</div>{/if}

  {#snippet actions()}
    {#if identityChanged}
      <button onclick={onclose} disabled={busy}>Cancel</button>
    {/if}
    <button class="primary" disabled={busy || !!editing} onclick={done}>
      {identityChanged ? "Save" : "Done"}
    </button>
  {/snippet}
</Modal>

{#snippet editRow()}
  {#if editing}
    <div class="remote editing" role="row">
      <input
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono ename"
        placeholder="name"
        aria-label="Remote name"
        bind:this={nameInput}
        bind:value={editing.name}
        onkeydown={editKey}
      />
      <input
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono eurl"
        placeholder="https://github.com/you/project.git"
        aria-label="Remote URL"
        bind:this={urlInput}
        bind:value={editing.url}
        onkeydown={editKey}
      />
      <span class="ractions">
        <button
          onclick={() => {
            editing = null;
            error = null;
          }}
          disabled={busy}
        >
          Cancel
        </button>
        <button class="primary" disabled={busy || !editing.name.trim() || !editing.url.trim()} onclick={saveRemote}>
          {editing.original === null ? "Add" : "Save"}
        </button>
      </span>
    </div>
  {/if}
{/snippet}

<style>
  .heading {
    font-weight: 600;
    font-size: 12.5px;
    margin-top: 6px;
  }
  .heading:first-child {
    margin-top: 0;
  }
  /* A table: the name column has a fixed width, so the URLs line up. */
  .remotes {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border-control);
    border-radius: 6px;
    overflow: hidden;
  }
  .remote {
    display: grid;
    grid-template-columns: 130px minmax(0, 1fr) auto;
    align-items: center;
    column-gap: 10px;
    padding: 4px 6px 4px 10px;
    min-height: 34px;
    border-bottom: 1px solid var(--border-raised);
  }
  .remote:last-child {
    border-bottom: none;
  }
  .remote.head {
    min-height: 0;
    padding-block: 5px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--fg-dim);
    background: color-mix(in srgb, var(--fg) 5%, transparent);
    border-bottom-color: var(--border-control);
  }
  .rname,
  .rurl {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rname {
    font-weight: 500;
  }
  .rurl {
    font-size: 11.5px;
    color: var(--fg-dim);
    user-select: text;
    -webkit-user-select: text;
  }
  .ractions {
    display: flex;
    gap: 4px;
  }
  .ractions > button {
    height: 24px;
    min-width: 24px;
    justify-content: center;
    color: var(--fg-dim);
  }
  .ractions > button:hover:not(:disabled) {
    color: var(--fg);
  }
  .remote.editing {
    padding: 6px 6px 6px 10px;
  }
  .remote.editing .ractions {
    gap: 6px;
  }
  .remote.editing .ractions > button {
    height: var(--control-h);
    padding: 0 12px;
    color: var(--fg);
    border-color: var(--border-control);
  }
  .remote.editing .ractions > button.primary {
    color: white;
  }
  .ename,
  .eurl {
    width: 100%;
    min-width: 0;
    height: var(--control-h);
  }
  .add {
    gap: 5px;
    align-items: center;
    border-color: var(--border-control);
    height: var(--control-h);
    padding: 0 10px;
  }
  .identity {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
</style>
