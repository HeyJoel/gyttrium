<script lang="ts">
  import { onMount, tick } from "svelte";
  import { api } from "#lib/api.ts";
  import type { RepoSettings } from "#lib/types.ts";
  import { store } from "#lib/store.svelte.ts";
  import { baseName } from "#lib/paths.ts";
  import { errMsg } from "#lib/helpers.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import SettingRow from "../form/SettingRow.svelte";
  import Section from "../form/Section.svelte";
  import Field from "../form/Field.svelte";
  import Dropdown, { type DropdownOption } from "../Dropdown.svelte";
  import Codicon from "../Codicon.svelte";
  import Icon from "../Icon.svelte";

  // A repo's own settings: its remotes, where branches are pushed, which
  // remote's pull request comments to show, and the identity its commits are
  // made with. Changes are kept here until Save,
  // which applies them all at once (`save_settings`); Cancel drops them.
  let {
    repo,
    editRemote = null,
    section = null,
    onclose,
  }: {
    repo: string;
    /** A remote to start editing (opened from its group in the sidebar). */
    editRemote?: string | null;
    /** A section to scroll to: pull request comments, when asked for on a repo that hasn't turned them on. */
    section?: "reviews" | null;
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
  /** The id of the row whose pull request comments are shown ("" = off), by row like `pushRow`. */
  let reviewRow = $state("");
  let reviewsEl = $state<HTMLElement>();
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
    reviewRow = rows.find((r) => r.original === s.reviewRemote)?.id ?? "";
    userName = s.userName ?? "";
    userEmail = s.userEmail ?? "";
  }

  onMount(async () => {
    try {
      await load();
      const r = editRemote && rows.find((x) => x.original === editRemote);
      if (r) edit(r, "url");
      if (section === "reviews") {
        await tick();
        reviewsEl?.scrollIntoView({ block: "center" });
      }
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
    if (reviewRow === r.id) reviewRow = "";
  }

  // --- pushes ---
  let pushOptions = $derived<DropdownOption[]>([
    { value: "", label: "Same as pull" },
    ...rows
      .filter((r) => !r.removed && r.name.trim())
      .map((r, i) => ({ value: r.id, label: r.name.trim(), separator: i === 0 })),
  ]);

  // --- pull request comments ---
  /** Why a remote's pull request comments can't be shown, from the kind of site it's on, if that's known. */
  function reviewBlock(r: Row): string | null {
    if (r.web === "none") return "It has no web site set (Web links).";
    const old = settings?.remotes.find((x) => x.name === r.original);
    const kind = r.web || (old && old.url === r.url.trim() ? old.detectedWeb : null);
    // A new URL's site is worked out on Save, and checked then.
    if (!kind) return old && old.url === r.url.trim() ? "It isn't on a site Gyttrium knows." : null;
    return settings?.reviewSupport[kind] ?? null;
  }
  let reviewOptions = $derived<DropdownOption[]>([
    { value: "", label: "Off" },
    ...rows
      .filter((r) => !r.removed && r.name.trim())
      .map((r, i) => {
        const why = reviewBlock(r);
        const tag = !why ? [] : why.includes("CLI") ? ["needs its CLI"] : ["not supported"];
        return { value: r.id, label: r.name.trim(), separator: i === 0, disabled: !!why, tags: tag };
      }),
  ]);
  /** The reasons remotes can't be picked, once each. */
  let reviewBlocks = $derived([
    ...new Set(
      rows
        .filter((r) => !r.removed && r.name.trim())
        .map(reviewBlock)
        .filter((w) => w !== null),
    ),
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
  let reviewName = $derived(rows.find((r) => r.id === reviewRow)?.name.trim() || null);
  let reviewChanged = $derived(!!settings && reviewName !== (settings.reviewRemote ?? null));
  let identityChanged = $derived(
    !!settings && (userName.trim() !== (settings.userName ?? "") || userEmail.trim() !== (settings.userEmail ?? "")),
  );
  let changed = $derived(
    remotesChanged || identityChanged || reviewChanged || (!!settings && pushName !== (settings.pushDefault ?? null)),
  );
  let complete = $derived(rows.every((r) => r.removed || (r.name.trim() && r.url.trim())));

  async function save() {
    if (!changed || !complete || busy) return;
    busy = true;
    error = null;
    // Turning pull request comments on checks the site's tool can see the repo: first, if the remote is
    // already as it'll be saved (so nothing is saved if it can't); after saving, for a new or changed one.
    const row = rows.find((r) => r.id === reviewRow);
    const check = reviewChanged && reviewName ? reviewName : null;
    const checkFirst = !!row && row.original === reviewName && remoteUnchanged(row);
    try {
      if (check && checkFirst) reviewSignedIn(await api.reviewAccount(repo, check));
    } catch (e) {
      error = `Pull request comments can't be turned on: ${errMsg(e)}`;
      busy = false;
      return;
    }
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
        reviewRemote: reviewName,
      });
      afterSave();
      if (check && !checkFirst)
        await api
          .reviewAccount(repo, check)
          .then(reviewSignedIn, (e) =>
            store.showToast(`Saved, but pull request comments may not work: ${errMsg(e)}`, 9000),
          );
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
  /** A remote as it is on disk: not renamed, re-pointed or given another kind of site. */
  function remoteUnchanged(r: Row) {
    const old = settings?.remotes.find((x) => x.name === r.original);
    return !!old && old.url === r.url.trim() && (old.web ?? "") === r.web;
  }
  function reviewSignedIn(a: { login: string; tool: string; canWrite: boolean }) {
    const access = a.canWrite ? "" : " (read only)";
    store.showToast(`Pull request comments on: signed in as ${a.login} through ${a.tool}${access}`, 4000);
  }

  /** Bring the rest of the window up to date with the saved settings. */
  function afterSave() {
    if (reviewChanged) store.reviewRemoteChanged(repo, reviewName);
    if (remotesChanged) store.remotesChanged(repo);
    if (store.view.selectedRepo !== repo) return;
    if (remotesChanged) store.view.loadBranches();
    if (identityChanged) store.view.loadUserEmail();
  }
</script>

<Modal title="Repository settings" detail={repoName} size="l" {busy} {onclose}>
  <Section title="Remotes">
    {#if settings}
      {#if rows.length}
        <div class="list-box" role="table" aria-label="Remotes" bind:this={tableEl}>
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
          Removing a remote also removes its remote branches here. Branches that track it stop tracking anything.
          Nothing changes on the server.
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
  </Section>

  {#if settings && (pushOptions.length > 1 || webRows.length)}
    <Section title="Pushing and the web">
      {#if pushOptions.length > 1}
        <SettingRow
          label="Push to remote"
          description="Where branches are pushed. Unset, each goes to the remote it pulls from."
        >
          <Dropdown options={pushOptions} bind:value={pushRow} label="Push to remote" mono inline disabled={busy} />
        </SettingRow>
      {/if}
      {#each webRows as r, i (r.id)}
        <SettingRow
          label="Site for {r.name.trim()}"
          description={i === 0
            ? "For links to its pages and fetching pull requests by number. Set it for a server of your own whose name doesn't give it away."
            : undefined}
        >
          <Dropdown
            options={webOptions(r)}
            bind:value={r.web}
            label="Site for {r.name.trim()}"
            inline
            disabled={busy}
          />
        </SettingRow>
      {/each}
    </Section>
  {/if}

  {#if settings && reviewOptions.length > 1}
    <Section title="Pull request comments" bind:el={reviewsEl}>
      {#snippet description()}
        Read and reply to review comments, resolve threads and add your own, in diffs and in each pull request's
        conversation. Gyttrium asks the site's own command-line tool (the GitHub CLI, <span class="mono">gh</span>, for
        GitHub), so it uses that tool's sign-in and never sees a password or token.
      {/snippet}
      <SettingRow label="Show pull requests from">
        <Dropdown
          options={reviewOptions}
          bind:value={reviewRow}
          label="Show pull requests from"
          mono
          inline
          disabled={busy}
        />
      </SettingRow>
      {#each reviewBlocks as why (why)}<Callout kind="info">{why}</Callout>{/each}
    </Section>
  {/if}

  {#if settings}
    <Section title="Commit identity" description="Leave these blank to use your global git identity, shown greyed out.">
      <div class="identity">
        <Field label="Name">
          <input
            aria-label="Name"
            autocapitalize="off"
            autocorrect="off"
            spellcheck="false"
            type="text"
            class="text-field"
            placeholder={settings.inheritedName ?? "Not set"}
            bind:value={userName}
            disabled={busy}
          />
        </Field>
        <Field label="Email">
          <input
            aria-label="Email"
            autocapitalize="off"
            autocorrect="off"
            spellcheck="false"
            type="email"
            class="text-field"
            placeholder={settings.inheritedEmail ?? "Not set"}
            bind:value={userEmail}
            disabled={busy}
          />
        </Field>
      </div>
    </Section>
  {/if}

  {#if error}<Callout kind="error">{error}</Callout>{/if}

  {#snippet footer()}Saved in the repository's <code>.git/config</code>{/snippet}
  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" disabled={busy || !complete} onclick={() => (changed ? save() : onclose())}>
      {busy ? "Saving…" : "Save"}
    </button>
  {/snippet}
</Modal>

<style>
  /* A table (.list-box): the name column has a fixed width, so the URLs line up. */
  .remote {
    display: grid;
    grid-template-columns: 130px minmax(0, 1fr) auto;
    align-items: center;
    column-gap: 10px;
    padding: 4px 6px 4px 10px;
    min-height: 34px;
  }
  .remote.head {
    min-height: 0;
    padding-block: 5px;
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
  .identity {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
</style>
