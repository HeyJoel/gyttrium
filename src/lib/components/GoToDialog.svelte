<script lang="ts">
  import { tick } from "svelte";
  import { api } from "#lib/api.ts";
  import { dialogFocus, isTopDialog } from "#lib/dialogFocus.ts";
  import { fetchesPullRequests, pullRequestName } from "#lib/forge.ts";
  import { goToMatches, highlight, placeKey, typedPullRequest, type GoToItem } from "#lib/goTo.ts";
  import { upstreamName } from "#lib/helpers.ts";
  import { baseName, tildify } from "#lib/paths.ts";
  import { mac } from "#lib/shortcuts.ts";
  import { searchTerms } from "#lib/search.ts";
  import { prFor } from "#lib/sidebarMenus.ts";
  import { store } from "#lib/store.svelte.ts";
  import type { BranchRef, Place } from "#lib/types.ts";
  import { usable } from "#lib/view.svelte.ts";
  import Icon from "./Icon.svelte";
  import RepoIcon from "./RepoIcon.svelte";

  // Go to (⌘P): type part of a name to go to a repo, a worktree of any repo, or a branch of the one on screen;
  // "#123" goes to its pull request. A box of its own rather than a Modal: it has no title or buttons, and
  // sits near the top so its list can grow and shrink under the field.
  let { onclose }: { onclose: () => void } = $props();

  /** The most rows a group lists. */
  const LIMIT = 50;
  const PAGE = 10;

  let query = $state("");
  let dialogEl = $state<HTMLDivElement>();
  /** The highlighted row, by key, so it stays put when rows arrive above it. Null: the first one. */
  let activeKey = $state<string | null>(null);

  const repo = store.view.selectedRepo;
  const recent = new Map(store.recentPlaces.map((p, i) => [placeKey(p), i]));
  const currentPlace = store.view.place;
  const current = currentPlace ? placeKey(currentPlace) : null;

  // The repo's branches, read as the box opens: the list shows at once and they join it.
  let branches = $state.raw<BranchRef[] | null>(null);
  $effect(() => {
    const main = store.mainWorktree(repo);
    if (main && !branches)
      api
        .listBranchRefs(main.path)
        .then((b) => (branches = b))
        .catch(() => {});
  });
  // For pull requests: whether the repo has a remote that publishes them.
  if (repo) store.remoteWebs(repo).catch(() => {});

  function item(
    kind: GoToItem["kind"],
    name: string,
    detail: string,
    place: Place,
    more: Partial<GoToItem> = {},
  ): GoToItem {
    const key = placeKey(place);
    return {
      kind,
      name,
      repoName: store.repoName(place.repo),
      detail,
      place,
      hay: [store.repoName(place.repo), name, detail].join(" ").toLowerCase(),
      here: place.repo === repo,
      current: key === current,
      minor: false,
      recent: recent.get(key) ?? Infinity,
      ...more,
    };
  }

  let items = $derived.by(() => {
    const out: GoToItem[] = [];
    const listed = new Set<string>();
    for (const r of store.repos) {
      out.push(item("repo", r.name, tildify(r.path), { repo: r.path }, { hay: r.name.toLowerCase() }));
      const wts = (store.worktrees[r.path] ?? []).filter(usable);
      for (const wt of wts) {
        const name = wt.branch ?? wt.head?.slice(0, 7) ?? baseName(wt.path);
        const folder = baseName(wt.path);
        const detail = folder === r.name || folder === name ? "" : folder;
        const coveredBy = wts.length === 1 ? r.name.toLowerCase() : undefined;
        const minor = !!store.parked[wt.path];
        out.push(item("worktree", name, detail, { repo: r.path, worktree: wt.path }, { coveredBy, minor }));
        if (wt.branch) listed.add(placeKey({ repo: r.path, ref: wt.branch }));
      }
    }
    // Branches with no worktree. A remote's copy of a local branch is left out: the local one is the way to it.
    const branchItem = (place: Place & { ref: string }, minor: boolean) => {
      const key = placeKey(place);
      if (listed.has(key)) return;
      listed.add(key);
      out.push(item("branch", place.ref, "", place, { minor }));
    };
    if (repo && branches) {
      const tracked = new Set(branches.filter((b) => !b.remote).map(upstreamName));
      for (const b of branches) {
        if (b.remote && tracked.has(b.name)) continue;
        branchItem({ repo, ref: b.name }, b.remote || (b.merged && !b.isDefault && b.freshSince === null));
      }
    }
    // Other repos' branches aren't read, but those visited lately are known.
    for (const p of store.recentPlaces)
      if (p.ref && p.repo !== repo && store.repos.some((r) => r.path === p.repo))
        branchItem({ repo: p.repo, ref: p.ref }, false);
    return out;
  });

  interface Row {
    key: string;
    /** The repo's name, first. On a repo's own row it's what's picked, and the name is empty. */
    repo: string;
    /** The repo's path, for its icon. */
    repoPath: string | null;
    name: string;
    detail: string;
    title?: string;
    tag?: string;
    disabled?: boolean;
    go: (newTab: boolean) => void;
  }

  /** The row for a typed pull request: straight to its branch if that's known here, else looking it up. */
  function pullRequestRow(n: number): Row {
    const row = {
      key: `pr:${n}`,
      repo: repo ? store.repoName(repo) : "",
      repoPath: repo,
    };
    const off = (detail: string): Row => ({ ...row, name: `#${n}`, detail, disabled: true, go: () => {} });
    if (!repo) return off("Select a repository first");
    const webs = store.knownWebs(repo);
    // The remote it's looked for on first, as findPullRequest looks: a fork's upstream, then origin.
    const prWebs = webs?.filter((w) => fetchesPullRequests(w.kind)) ?? [];
    const web = ["upstream", "origin"].map((r) => prWebs.find((w) => w.remote === r)).find((w) => w) ?? prWebs[0];
    const kind = web?.kind;
    if (webs && !kind) return off("None of this repository's remotes is on a site with pull requests");
    const what = pullRequestName(kind ?? "github", n);
    const name = what[0].toUpperCase() + what.slice(1);
    const known = branches?.filter((b) => prFor(b)?.n === n) ?? [];
    const branch = known.find((b) => !b.remote) ?? known[0];
    if (branch)
      return {
        ...row,
        name,
        detail: branch.name,
        go: (newTab) => store.goTo({ repo, ref: branch.name }, newTab),
      };
    return {
      ...row,
      name,
      detail: `fetch from ${web?.remote ?? "the remote"}`,
      go: (newTab) =>
        store.lookUpPullRequest(repo, n, async (ref) => {
          // Unless the window has moved on to another repo meanwhile: the toast says where it is.
          if (newTab || store.view.selectedRepo === repo) await store.goTo({ repo, ref }, newTab);
        }),
    };
  }

  let matches = $derived(goToMatches(items, query));
  /** What's typed, for picking it out in the rows. */
  let terms = $derived(searchTerms(query));
  const row = (i: GoToItem): Row => ({
    key: placeKey(i.place),
    repo: i.repoName,
    repoPath: i.place.repo,
    name: i.kind === "repo" ? "" : i.name,
    detail: i.detail,
    title: i.place.worktree ? tildify(i.place.worktree) : undefined,
    tag: i.current ? "current" : undefined,
    go: (newTab) => store.goTo(i.place, newTab),
  });
  /**
   * The rows under headings, always in the same order, each group in its own best-first order. With nothing typed:
   * the places visited lately, then the other repos.
   */
  let groups = $derived.by(() => {
    const out: { label: string; rows: Row[]; more: number }[] = [];
    const add = (label: string, list: GoToItem[]) => {
      if (list.length) out.push({ label, rows: list.slice(0, LIMIT).map(row), more: Math.max(0, list.length - LIMIT) });
    };
    const n = typedPullRequest(query);
    if (n !== null) out.push({ label: "Pull request", rows: [pullRequestRow(n)], more: 0 });
    if (!terms.length) {
      add(
        "Recent",
        matches.filter((i) => i.recent < Infinity),
      );
      add(
        "Repositories",
        matches.filter((i) => i.recent === Infinity),
      );
    } else {
      add(
        "Repositories",
        matches.filter((i) => i.kind === "repo"),
      );
      add(
        "Worktrees",
        matches.filter((i) => i.kind === "worktree"),
      );
      add(
        "Branches",
        matches.filter((i) => i.kind === "branch"),
      );
    }
    return out;
  });
  /** Every row, in the order the arrow keys go through them. */
  let rows = $derived(groups.flatMap((g) => g.rows));
  let active = $derived(
    Math.max(
      0,
      rows.findIndex((r) => r.key === activeKey),
    ),
  );
  const optId = (i: number) => `go-to-${i}`;

  function pick(row: Row | undefined, newTab: boolean) {
    if (!row || row.disabled) return;
    onclose();
    row.go(newTab);
  }

  async function move(by: number, wrap: boolean) {
    const n = rows.length;
    if (!n) return;
    const to = active + by;
    activeKey = rows[wrap ? (to + n) % n : Math.max(0, Math.min(n - 1, to))].key;
    await tick();
    document.getElementById(optId(active))?.scrollIntoView({ block: "nearest" });
  }

  function onkey(e: KeyboardEvent) {
    if (!isTopDialog(dialogEl) || e.isComposing) return;
    if (e.key === "Escape") onclose();
    else if (e.key === "Enter") pick(rows[active], mac ? e.metaKey : e.ctrlKey);
    else if (e.key === "ArrowDown") move(1, true);
    else if (e.key === "ArrowUp") move(-1, true);
    else if (e.key === "PageDown") move(PAGE, false);
    else if (e.key === "PageUp") move(-PAGE, false);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  const focus = (el: HTMLInputElement) => el.focus();
</script>

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && onclose()}>
  <div
    class="go-to"
    bind:this={dialogEl}
    use:dialogFocus
    role="dialog"
    aria-modal="true"
    aria-label="Go to"
    tabindex="-1"
    onkeydown={onkey}
  >
    <div class="field">
      <Icon name="search" />
      <input
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        role="combobox"
        aria-label="Go to"
        aria-expanded="true"
        aria-controls="go-to-list"
        aria-autocomplete="list"
        aria-activedescendant={rows.length ? optId(active) : undefined}
        placeholder="Repository, worktree, branch or #pull request"
        bind:value={query}
        oninput={() => {
          activeKey = null;
          document.getElementById("go-to-list")?.scrollTo(0, 0);
        }}
        use:focus
      />
    </div>
    <div class="list" id="go-to-list" role="listbox" aria-label="Places">
      {#each groups as g, gi (g.label)}
        {@const start = groups.slice(0, gi).reduce((n, x) => n + x.rows.length, 0)}
        <div class="group" role="group" aria-labelledby="go-to-group-{gi}">
          <div class="heading" id="go-to-group-{gi}">{g.label}</div>
          {#each g.rows as r, j (r.key)}
            {@const i = start + j}
            <!-- Keys go through the field (aria-activedescendant), which keeps the focus. -->
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              id={optId(i)}
              class="row"
              class:active={i === active}
              class:disabled={r.disabled}
              role="option"
              tabindex="-1"
              aria-selected={i === active}
              aria-disabled={r.disabled || undefined}
              title={r.title}
              onmousedown={(e) => e.preventDefault()}
              onmousemove={() => (activeKey = r.key)}
              onclick={(e) => pick(r, mac ? e.metaKey : e.ctrlKey)}
            >
              <span class="repo" class:own={!r.name}>
                <span class="repo-icon">
                  {#if r.repoPath}<RepoIcon repo={r.repoPath} />{/if}
                </span>
                <span class="repo-name">{@render marked(r.repo)}</span>
              </span>
              {#if r.name}<span class="name">{@render marked(r.name)}</span>{/if}
              <span class="detail" class:wide={!r.name}>{@render marked(r.detail)}</span>
              {#if r.tag}<span class="tag">{r.tag}</span>{/if}
            </div>
          {/each}
          {#if g.more}
            <div class="note">{g.more.toLocaleString()} more; type to narrow the list.</div>
          {/if}
        </div>
      {/each}
      {#if !rows.length}
        <div class="note">{query.trim() ? "Nothing matches." : "Type to search."}</div>
      {/if}
    </div>
    <div class="hint">↩ to go · {mac ? "⌘↩" : "Ctrl+Enter"} for a new tab</div>
  </div>
</div>

{#snippet marked(text: string)}
  {#each highlight(text, terms) as p, i (i)}{#if p.hit}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}
{/snippet}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 420;
    background: var(--backdrop);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding: 12vh 24px 24px;
  }
  .go-to {
    width: min(600px, 100%);
    max-height: 70vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    box-shadow: var(--shadow-pop);
    outline: none;
  }
  .field {
    flex: none;
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 0 14px;
    color: var(--fg-dim);
    border-bottom: 1px solid var(--border-raised);
  }
  /* The whole top of the box is the field, so it has no box of its own. */
  .field input {
    flex: 1;
    min-width: 0;
    height: 42px;
    padding: 0;
    border: none;
    outline: none;
    box-shadow: none;
    background: none;
    color: var(--fg);
    font-size: 14px;
  }
  .list {
    min-height: 0;
    max-height: 372px;
    overflow-y: auto;
    padding: 5px;
    /* Columns shared by every row (subgrid), so the repo names line up and the eye can run down them: repo, name,
       detail, tag. */
    display: grid;
    grid-template-columns: fit-content(200px) minmax(0, max-content) minmax(0, 1fr) auto;
    align-content: start;
    column-gap: 10px;
  }
  .group {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: subgrid;
  }
  .group + .group {
    margin-top: 6px;
  }
  .heading {
    grid-column: 1 / -1;
    padding: 5px 9px 3px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--fg-dim);
  }
  .row {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: subgrid;
    align-items: center;
    height: 30px;
    padding: 0 9px;
    border-radius: 5px;
    white-space: nowrap;
    cursor: default;
  }
  .repo-name,
  .name,
  .detail {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* The repo, dim beside what's in it; full strength on a repo's own row. */
  .repo {
    grid-column: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 7px;
    color: var(--fg-dim);
  }
  /* Its place kept while the icon is looked for, so the names don't move when it comes. */
  .repo-icon {
    flex: none;
    display: flex;
    width: 16px;
    height: 16px;
  }
  .repo.own {
    color: inherit;
  }
  .name {
    grid-column: 2;
  }
  .detail {
    grid-column: 3;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .detail.wide {
    grid-column: 2 / 4;
  }
  mark {
    background: none;
    color: var(--accent);
    font-weight: 600;
  }
  .tag {
    grid-column: 4;
    font-size: 10px;
    padding: 0 5px;
    border-radius: 3px;
    background: var(--bg-hover);
    color: var(--fg-dim);
  }
  .row.disabled {
    color: var(--fg-faint);
  }
  /* As in Dropdown's menu. */
  .row.active:not(.disabled) {
    background: var(--accent);
    color: white;
  }
  .row.active:not(.disabled) mark {
    color: inherit;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .row.active:not(.disabled) .repo,
  .row.active:not(.disabled) .detail {
    color: rgb(255 255 255 / 0.8);
  }
  .row.active:not(.disabled) .tag {
    background: rgb(255 255 255 / 0.2);
    color: white;
  }
  .note {
    grid-column: 1 / -1;
    padding: 6px 9px;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .hint {
    flex: none;
    padding: 6px 14px;
    font-size: 11.5px;
    color: var(--fg-dim);
    background: var(--bg-pane);
    border-top: 1px solid var(--border-raised);
  }
</style>
