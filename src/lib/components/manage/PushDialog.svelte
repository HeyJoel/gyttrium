<script lang="ts">
  import { onDestroy } from "svelte";
  import { api } from "#lib/api.ts";
  import type { PushInfo } from "#lib/types.ts";
  import { store } from "#lib/store.svelte.ts";
  import { GitRun } from "#lib/gitRun.svelte.ts";
  import { mod } from "#lib/shortcuts.ts";
  import Modal from "./Modal.svelte";
  import RunProgress from "./RunProgress.svelte";
  import Callout from "../form/Callout.svelte";
  import Option from "../form/Option.svelte";
  import Route from "../form/Route.svelte";
  import Section from "../form/Section.svelte";
  import Dropdown, { type DropdownOption } from "../Dropdown.svelte";
  import Icon from "../Icon.svelte";
  import { pushLink } from "#lib/forge.ts";
  import RichText from "../RichText.svelte";
  import { code } from "#lib/richText.ts";

  let { repo, branch, onclose }: { repo: string; branch: string; onclose: () => void } = $props();

  let info = $state<PushInfo | null>(null);
  let loadError = $state<string | null>(null);
  // The remote picked in the dialog; null until then, which is where
  // `git push` would go (pushRemote / pushDefault / the upstream's remote).
  let remote = $state<string | null>(null);
  // When the upstream has another name than the branch (`PushInfo.otherName`): push to the branch's own
  // name instead. Null until picked, which is the backend's choice (yes if the upstream is the default branch).
  let ownName = $state<boolean | null>(null);
  let forceWithLease = $state(false);
  let noVerify = $state(false);
  let pushTags = $state(true);
  const run = new GitRun();
  onDestroy(() => run.dispose());
  // What was pushed, kept for the done state (`info` is reloaded after the push).
  let pushed = $state<{ info: PushInfo; tags: string[]; result: string } | null>(null);

  $effect(() => {
    const picked = remote;
    const own = ownName;
    api
      .pushInfo(repo, branch, picked, own)
      .then((i) => {
        if (picked === remote && own === ownName) info = i;
      })
      .catch((e) => (loadError = String(e)));
  });
  // A remote (or where on it) was just picked and its details haven't come back yet: `info` is still the
  // previous choice's, so pushing now would send the branch (and tags) there.
  let stale = $derived(
    (remote !== null && info?.remote !== remote) || (ownName !== null && !!info?.otherName && info.ownName !== ownName),
  );
  let remoteOptions = $derived<DropdownOption[]>(
    (info?.remotes ?? []).map((r) => ({ value: r, tags: r === info?.upstreamRemote ? ["upstream"] : [] })),
  );
  let tags = $derived(pushTags ? (info?.tags ?? []) : []);

  const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? "" : "s"}`;
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  /** "3 commits and tag v1", "tag v1", or "" for nothing but the branch. */
  function what(ahead: number, tags: string[]) {
    const t = tags.length === 1 ? `tag ${tags[0]}` : tags.length ? plural(tags.length, "tag") : "";
    return [ahead ? plural(ahead, "commit") : "", t].filter(Boolean).join(" and ");
  }

  async function push() {
    if (run.phase === "running" || !info || stale) return;
    const i = info;
    const t = tags;
    const result = await run.run("push-progress", `push:${repo}#${branch}`, () =>
      store.pushBranch(repo, branch, i.remote, i.ownName, forceWithLease, noVerify, t),
    );
    if (result !== undefined) pushed = { info: i, tags: t, result };
  }

  let done = $derived(run.finished && pushed !== null);
  let running = $derived(run.phase === "running");
  // A pull request link the server printed (GitHub, GitLab and Bitbucket do for a new branch).
  let link = $derived(done ? pushLink(run.log) : null);
  let doneTitle = $derived.by(() => {
    if (!pushed) return "";
    if (pushed.result === "already up to date") return "Already up to date";
    const w = what(pushed.info.ahead, pushed.tags);
    return w ? `Pushed ${w}` : "Pushed";
  });
  let doneDetail = $derived.by(() => {
    if (!pushed) return "";
    const p = pushed;
    const target = `${p.info.remote}/${p.info.remoteBranch}`;
    if (p.result === "already up to date") return `${target} already has everything · took ${clock(run.elapsed)}`;
    const notes = [
      p.result.startsWith("created") ? "a new branch" : "",
      p.result.startsWith("force-pushed") ? "overwriting what was there" : "",
      p.info.setsUpstream ? "now its upstream" : "",
    ].filter(Boolean);
    return `to ${target}${notes.length ? `, ${notes.join(", ")}` : ""} · took ${clock(run.elapsed)}`;
  });
  let pushLabel = $derived.by(() => {
    if (run.phase === "failed") return "Try again";
    const n = info && !stale ? info.ahead : 0;
    const verb = forceWithLease ? "Force push" : "Push";
    return n ? `${verb} ${plural(n, "commit")}` : verb;
  });
</script>

<Modal title="Push" detail={branch} detailMono size="m" busy={running} {onclose}>
  {#if done && pushed}
    <div class="done">
      <span class="tick" aria-hidden="true"><Icon name="check" size={15} /></span>
      <div class="done-text">
        <span class="done-title">{doneTitle}</span>
        <span class="note">{doneDetail}</span>
      </div>
    </div>
  {:else if !running}
    {#if info}
      <div class="where">
        <Route
          from={branch}
          to={info.remoteBranch}
          label="Push {branch} to {info.remote}/{info.remoteBranch}"
          via={info.remotes.length > 1 ? remotePicker : undefined}
        />
        {#if stale}
          <p class="note">Checking…</p>
        {:else}
          <p class="note">
            {#if info.ahead}<span class="ahead">{plural(info.ahead, "commit")}</span> to push{:else}Nothing to push{/if}
            · {#if info.behind}the remote has {plural(info.behind, "commit")} you don't{:else if info.newBranch}a new
              branch on {info.remote}{:else if info.setsUpstream}it becomes the branch's upstream{:else}the remote has
              nothing new{/if}
          </p>
        {/if}
      </div>
      {#if !stale && info.behind > 0 && !forceWithLease}
        <Callout kind="warn">
          A normal push will be rejected, because the remote has commits you don't. Pull first, or force push.
        </Callout>
      {/if}

      <Section title="Options">
        {#if info.otherName}
          <Option
            checked={ownName ?? info.ownName}
            onchange={(v) => (ownName = v)}
            description="Pushes to {info.remote}/{branch} and tracks that instead."
          >
            Push under the branch's own name, not to <RichText
              text={code(`${info.upstreamRemote}/${info.upstreamBranch}`)}
            />{#if info.upstreamIsDefault}&nbsp;(the default branch){/if}
          </Option>
        {/if}
        {#if info.tags.length}
          <Option bind:checked={pushTags}>
            Also push {info.tags.length === 1 ? "tag" : "tags"}
            {#each info.tags as t, i (t)}{i ? ", " : ""}<RichText text={code(t)} />{/each}
          </Option>
        {/if}
        <Option bind:checked={forceWithLease} flag="--force-with-lease">
          Force push, if nobody else has pushed since my last fetch
        </Option>
        <Option bind:checked={noVerify} flag="--no-verify">Skip pre-push hooks</Option>
      </Section>
    {:else if !loadError}
      <p class="note">Checking…</p>
    {/if}
  {/if}

  {#if info || pushed}
    <RunProgress
      {run}
      doing="Pushing {what(info?.ahead ?? 0, tags) || branch} to {info?.remote}/{info?.remoteBranch}"
      failed="Push failed"
    />
  {/if}
  {#if loadError}<Callout kind="error">{loadError}</Callout>{/if}

  {#snippet footer()}
    {#if !running && !done}{mod}↩ to push · Esc to cancel{/if}
  {/snippet}
  {#snippet actions()}
    {#if running}
      <button onclick={() => api.cancelPush()}>Stop</button>
    {:else if done}
      {#if link}<button title={link.url} onclick={() => store.openWeb(link!.url)}>{link.label}</button>{/if}
      <button class="primary" onclick={onclose}>Done</button>
    {:else}
      <button onclick={onclose}>{run.phase === "failed" ? "Close" : "Cancel"}</button>
      <button class={forceWithLease ? "danger" : "primary"} disabled={!info || stale} onclick={push}>
        {pushLabel}
      </button>
    {/if}
  {/snippet}
</Modal>

{#snippet remotePicker()}
  <Dropdown
    options={remoteOptions}
    value={remote ?? info?.remote}
    onchange={(r: string) => (remote = r)}
    label="Remote"
    mono
    inline
    small
  />
{/snippet}

<style>
  .where {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ahead {
    color: var(--add);
  }
  .done {
    display: flex;
    gap: 12px;
    align-items: flex-start;
  }
  .tick {
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: var(--add);
    background: color-mix(in srgb, var(--add) 14%, transparent);
  }
  .done-text {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .done-title {
    font-weight: 600;
  }
</style>
