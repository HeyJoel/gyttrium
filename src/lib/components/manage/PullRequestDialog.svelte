<script lang="ts" module>
  /** The toast after finding one: which branch it is. */
  export function foundText(branch: string, fromFork: boolean, what: string) {
    return fromFork ? `${what} is from a fork: fetched into ${branch}` : `${what} is ${branch}`;
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { store } from "#lib/store.svelte.ts";
  import { fetchesPullRequests, parsePullRequest, pullRequestName } from "#lib/forge.ts";
  import type { RemoteWeb } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import Field from "../form/Field.svelte";

  // Find a pull request by number (or its pasted URL) and fetch its branch,
  // through the refs the site publishes: no API or sign-in. A pull request
  // from a fork has no branch in the repo, so its commits go in pr/<n>.
  // Then show the branch, or go on to make a worktree for it.
  let {
    repo,
    initial = "",
    onclose,
    onworktree,
  }: {
    repo: string;
    /** What to start with in the number field. */
    initial?: string;
    onclose: () => void;
    /** Make a worktree for the found branch (the sidebar opens New worktree). */
    onworktree: (branch: string) => void;
  } = $props();

  let webs = $state<RemoteWeb[] | null>(null);
  let text = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let input = $state<HTMLInputElement | null>(null);

  onMount(async () => {
    text = initial;
    webs = (await store.remoteWebs(repo)).filter((w) => fetchesPullRequests(w.kind));
    requestAnimationFrame(() => input?.focus());
  });

  let kind = $derived(webs?.[0]?.kind ?? "github");
  let number = $derived(parsePullRequest(text));
  let name = $derived(pullRequestName(kind));

  async function go(worktree: boolean) {
    if (!number || busy) return;
    busy = true;
    error = null;
    try {
      const found = await store.findPullRequest(repo, number);
      store.showToast(foundText(found.branch, found.fromFork, pullRequestName(kind, number)), 4000);
      if (worktree) onworktree(found.branch);
      else {
        await store.view.selectBranch(repo, found.branch);
        onclose();
      }
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<Modal title="Find {name}" size="s" {busy} {onclose}>
  {#if webs && !webs.length}
    <p class="note">
      None of this repository's remotes are on a site that publishes pull requests as git refs (GitHub, GitLab, Gitea or
      Forgejo). If one is on a server of your own, set its kind under Web links in Repository settings.
    </p>
  {:else if webs}
    <Field label="Number or link">
      <input
        aria-label="Pull request number or link"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="text-field mono"
        placeholder={kind === "gitlab" ? "!123" : "#123"}
        bind:this={input}
        bind:value={text}
        disabled={busy}
      />
      {#snippet help()}
        Fetches its branch as it is now. One from a fork has no branch here, so its commits go in a branch of their own,
        <span class="mono">pr/{number ?? "<number>"}</span>.
      {/snippet}
    </Field>
  {/if}
  {#if error}<Callout kind="error">{error}</Callout>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    {#if webs?.length}
      <button disabled={!number || busy} onclick={() => go(true)}>Find and make worktree…</button>
      <button class="primary" disabled={!number || busy} onclick={() => go(false)}>
        {busy ? "Looking…" : "Find"}
      </button>
    {/if}
  {/snippet}
</Modal>
