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

  // A repo's own settings: its remotes, where branches are pushed, and the
  // identity its commits are made with. Changes are kept here until Save,
  // which applies them all at once (`save_settings`); Cancel drops them.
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

  /** A remote as edited here. `original` is null for a new one. */
  interface Row {
    id: string;
    original: string | null;
    name: string;
    url: string;
    editing: boolean;
    removed: boolean;
    /** The kind of web site for its links ("" = worked out from the URL, "none" = no links). */
    web: string;
  }

  let settings = $state<RepoSettings | null>(null);
  let rows = $state<Row[]>([]);
  /** The id of the row branches are pushed to ("" = same as pull). Kept by
   *  row, not name, so it follows a rename. */
  let pushRow = $state("");
  let userName = $state("");
  let userEmail = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let tableEl = $state<HTMLDivElement | null>(null);
  let nextId = 0;

  const repoName = $derived(store.repos.find((r) => r.path === repo)?.name ?? baseName(repo));

  /** Load the saved settings and start editing from them. */
  async function load() {
    const s = await api.repoSettings(repo);
    settings = s;
    rows = s.remotes.map((r) => ({
      id: `r${nextId++}`,
      original: r.name,
      name: r.name,
      url: r.url,
      editing: false,
      removed: false,
      web: r.web ?? "",
    }));
    pushRow = rows.find((r) => r.original === s.pushDefault)?.id ?? "";
    userName = s.userName ?? "";
    userEmail = s.userEmail ?? "";
  }

  onMount(async () => {
    try {
      await load();
      const r = editRemote && rows.find((x) => x.original === editRemote);
      if (r) edit(r, "url");
    } catch (e) {
      error = String(e);
    }
  });

  // --- remotes ---
  async function edit(r: Row, focus: "name" | "url" = "url") {
    r.editing = true;
    await tick();
    tableEl?.querySelector<HTMLInputElement>(`[data-row="${r.id}"] .e${focus}`)?.focus();
  }
  function add() {
    const r: Row = {
      id: `r${nextId++}`,
      original: null,
      name: rows.some((x) => !x.removed) ? "" : "origin",
      url: "",
      editing: true,
      removed: false,
      web: "",
    };
    rows.push(r);
    edit(rows[rows.length - 1], r.name ? "url" : "name");
  }
  /** Remove a remote (a new one goes at once; an existing one on Save). */
  function remove(r: Row) {
    if (r.original === null) rows = rows.filter((x) => x !== r);
    else r.removed = true;
    if (pushRow === r.id) pushRow = "";
  }

  // --- pushes ---
  let pushOptions = $derived<DropdownOption[]>([
    { value: "", label: "Same as pull" },
    ...rows
      .filter((r) => !r.removed && r.name.trim())
      .map((r, i) => ({ value: r.id, label: r.name.trim(), separator: i === 0 })),
  ]);

  // --- web links ---
  const KIND_NAMES: Record<string, string> = {
    github: "GitHub",
    gitlab: "GitLab",
    gitea: "Gitea / Forgejo",
    bitbucket: "Bitbucket",
    azure: "Azure DevOps",
    other: "Home page only",
  };
  function webOptions(r: Row): DropdownOption[] {
    // What the saved URL is detected as; a new or changed URL is worked out on Save.
    const old = settings?.remotes.find((x) => x.name === r.original);
    const detected = old && old.url === r.url.trim() ? old.detectedWeb : undefined;
    const auto =
      detected === undefined ? "Automatic" : detected ? `Automatic (${KIND_NAMES[detected]})` : "Automatic (none)";
    return [
      { value: "", label: auto },
      ...Object.entries(KIND_NAMES).map(([value, label], i) => ({ value, label, separator: i === 0 })),
      { value: "none", label: "None", separator: true },
    ];
  }
  let webRows = $derived(rows.filter((r) => !r.removed && r.name.trim()));

  // --- saving ---
  let remotesChanged = $derived(
    !!settings &&
      (rows.length !== settings.remotes.length ||
        rows.some((r) => {
          const old = settings!.remotes.find((x) => x.name === r.original);
          return (
            r.removed || !old || r.name.trim() !== old.name || r.url.trim() !== old.url || r.web !== (old.web ?? "")
          );
        })),
  );
  let pushName = $derived(rows.find((r) => r.id === pushRow)?.name.trim() || null);
  let identityChanged = $derived(
    !!settings && (userName.trim() !== (settings.userName ?? "") || userEmail.trim() !== (settings.userEmail ?? "")),
  );
  let changed = $derived(
    remotesChanged || identityChanged || (!!settings && pushName !== (settings.pushDefault ?? null)),
  );
  let complete = $derived(rows.every((r) => r.removed || (r.name.trim() && r.url.trim())));

  async function save() {
    if (!changed || !complete || busy) return;
    busy = true;
    error = null;
    try {
      const added = await api.saveRepoSettings(repo, {
        remotes: rows.map((r) => ({
          original: r.original,
          name: r.name,
          url: r.url,
          removed: r.removed,
          web: r.web || null,
        })),
        pushDefault: pushName,
        userName: userName.trim() || null,
        userEmail: userEmail.trim() || null,
      });
      afterSave();
      // A new remote's branches aren't known until it's fetched.
      if (added.length) store.fetchRepo(repo);
      onclose();
    } catch (e) {
      error = String(e);
      // Part of it was saved: show what the repo has now.
      if (error.startsWith("Some changes were saved")) {
        afterSave();
        await load().catch(() => {});
      }
    } finally {
      busy = false;
    }
  }
  /** Bring the rest of the window up to date with the saved settings. */
  function afterSave() {
    if (remotesChanged) store.remotesChanged(repo);
    if (store.view.selectedRepo !== repo) return;
    if (remotesChanged) store.view.loadBranches();
    if (identityChanged) store.view.loadUserEmail();
  }
</script>

<Modal title="Repository settings: {repoName}" width={580} {busy} {onclose}>
  <div class="heading">Remotes</div>
  {#if settings}
    {#if rows.length}
      <div class="remotes" role="table" aria-label="Remotes" bind:this={tableEl}>
        <div class="remote head" role="row">
          <span role="columnheader">Name</span>
          <span role="columnheader">URL</span>
        </div>
        {#each rows as r (r.id)}
          <div
            class="remote"
            class:editing={r.editing && !r.removed}
            class:removed={r.removed}
            role="row"
            data-row={r.id}
          >
            {#if r.editing && !r.removed}
              <input
                autocapitalize="off"
                autocorrect="off"
                spellcheck="false"
                type="text"
                class="text-field mono ename"
                placeholder="name"
                aria-label="Remote name"
                disabled={busy}
                bind:value={r.name}
              />
              <input
                autocapitalize="off"
                autocorrect="off"
                spellcheck="false"
                type="text"
                class="text-field mono eurl"
                placeholder="https://github.com/you/project.git"
                aria-label="Remote URL"
                disabled={busy}
                bind:value={r.url}
              />
            {:else}
              <span class="rname mono" role="cell" title={r.name}>{r.name}</span>
              <span class="rurl mono" role="cell" title={r.url} data-copy={r.url}>{r.url}</span>
            {/if}
            <span class="ractions" role="cell">
              {#if r.removed}
                <button title="Keep {r.original}" disabled={busy} onclick={() => (r.removed = false)}>
                  <Codicon name="discard" size={14} />
                </button>
              {:else}
                {#if !r.editing}
                  <button title="Edit {r.name}" disabled={busy} onclick={() => edit(r)}>
                    <Codicon name="edit" size={14} />
                  </button>
                {/if}
                <button
                  title={r.original === null ? "Don't add" : `Remove ${r.original}`}
                  disabled={busy}
                  onclick={() => remove(r)}
                >
                  <Codicon name="trash" size={14} />
                </button>
              {/if}
            </span>
          </div>
        {/each}
      </div>
    {:else}
      <p class="note">No remotes yet. Add one to fetch from it and push to it.</p>
    {/if}
    {#if rows.some((r) => r.removed)}
      <p class="note">
        Removing a remote also removes its remote branches here. Branches that track it stop tracking anything. Nothing
        changes on the server.
      </p>
    {/if}
    <div>
      <button class="add" disabled={busy} onclick={add}>
        <Icon name="plus" size={13} /> Add remote
      </button>
    </div>
  {:else if !error}
    <p class="note">Loading…</p>
  {/if}

  {#if settings && pushOptions.length > 1}
    <div class="heading">Pushes</div>
    <div class="field">
      Push to remote
      <Dropdown options={pushOptions} bind:value={pushRow} label="Push to remote" mono disabled={busy} />
    </div>
  {/if}

  {#if settings && webRows.length}
    <div class="heading">Web links</div>
    <div class="webs">
      {#each webRows as r (r.id)}
        <span class="mono rname">{r.name.trim()}</span>
        <Dropdown options={webOptions(r)} bind:value={r.web} label="Web links for {r.name.trim()}" disabled={busy} />
      {/each}
    </div>
    <p class="note">
      The kind of site a remote is on, for links to its pages and fetching pull requests by number. Set it for a server
      of your own whose name doesn't give it away.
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
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" disabled={busy || !complete} onclick={() => (changed ? save() : onclose())}>
      {busy ? "Saving…" : "Save"}
    </button>
  {/snippet}
</Modal>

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
    padding-block: 5px;
  }
  .remote.removed .rname,
  .remote.removed .rurl {
    text-decoration: line-through;
    color: var(--fg-faint);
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
  .webs {
    display: grid;
    grid-template-columns: 130px minmax(0, 220px);
    align-items: center;
    gap: 6px 10px;
  }
  .identity {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
</style>
