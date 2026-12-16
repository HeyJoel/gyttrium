<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "#lib/api.ts";
  import type { PushInfo } from "#lib/types.ts";
  import { store } from "#lib/store.svelte.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import Field from "../form/Field.svelte";
  import Dropdown, { type DropdownOption } from "../Dropdown.svelte";
  import { pushLink } from "#lib/forge.ts";
  import RichText from "../RichText.svelte";
  import { code } from "#lib/richText.ts";

  let { repo, branch, onclose }: { repo: string; branch: string; onclose: () => void } = $props();

  let info = $state<PushInfo | null>(null);
  // The remote picked in the dialog; null until then, which is where
  // `git push` would go (pushRemote / pushDefault / the upstream's remote).
  let remote = $state<string | null>(null);
  // When the upstream has another name than the branch (`PushInfo.otherName`): push to the branch's own
  // name instead. Null until picked, which is the backend's choice (yes if the upstream is the default branch).
  let ownName = $state<boolean | null>(null);
  let forceWithLease = $state(false);
  let noVerify = $state(false);
  let pushTags = $state(true);
  type Phase = "ready" | "running" | "done" | "failed";
  let phase = $state<Phase>("ready");
  let result = $state("");
  let error = $state<string | null>(null);
  let log = $state<string[]>([]);
  let logEl = $state<HTMLPreElement | null>(null);
  let started = 0;
  let elapsed = $state(0);
  let timer: ReturnType<typeof setInterval> | undefined;
  let unlisten: (() => void) | undefined;

  $effect(() => {
    const picked = remote;
    const own = ownName;
    api
      .pushInfo(repo, branch, picked, own)
      .then((i) => {
        if (picked === remote && own === ownName) info = i;
      })
      .catch((e) => (error = String(e)));
  });
  // A remote (or where on it) was just picked and its details haven't come back yet: `info` is still the
  // previous choice's, so pushing now would send the branch (and tags) there.
  let stale = $derived(
    (remote !== null && info?.remote !== remote) || (ownName !== null && !!info?.otherName && info.ownName !== ownName),
  );
  let remoteOptions = $derived<DropdownOption[]>(
    (info?.remotes ?? []).map((r) => ({ value: r, tags: r === info?.upstreamRemote ? ["upstream"] : [] })),
  );
  onDestroy(() => {
    clearInterval(timer);
    unlisten?.();
  });

  async function push() {
    if (phase === "running" || !info || stale) return;
    const key = `push:${repo}#${branch}`;
    phase = "running";
    error = null;
    result = "";
    log = [];
    started = Date.now();
    elapsed = 0;
    timer = setInterval(() => (elapsed = Math.floor((Date.now() - started) / 1000)), 250);
    unlisten = await listen<{ key: string; line: string }>("push-progress", async (e) => {
      if (e.payload.key !== key) return;
      log = [...log, e.payload.line];
      await tick();
      // Keep the newest output in view.
      if (logEl) logEl.scrollTop = logEl.scrollHeight;
    });
    try {
      result = await store.pushBranch(
        repo,
        branch,
        info.remote,
        info.ownName,
        forceWithLease,
        noVerify,
        pushTags ? info.tags : [],
      );
      phase = "done";
      const l = pushLink(log);
      store.showToast(
        `Pushing ${branch}: ${result}`,
        l ? 8000 : 3500,
        l && { label: l.label, run: () => store.openWeb(l.url) },
      );
    } catch (e) {
      error = String(e);
      phase = "failed";
    } finally {
      clearInterval(timer);
      unlisten?.();
      unlisten = undefined;
    }
  }

  // A pull request link the server printed (GitHub, GitLab and Bitbucket do for a new branch).
  let link = $derived(phase === "done" ? pushLink(log) : null);

  const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? "" : "s"}`;
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  let showLog = $derived(phase !== "ready");
</script>

<Modal title="Push {branch}" size="m" busy={phase === "running"} {onclose}>
  {#if info && info.remotes.length > 1}
    <Field label="Remote">
      <Dropdown
        options={remoteOptions}
        value={remote ?? info.remote}
        onchange={(r: string) => (remote = r)}
        label="Remote"
        mono
        disabled={phase === "running"}
      />
    </Field>
  {/if}
  {#if info && !stale}
    <p class="note">
      To <span class="mono">{info.remote}/{info.remoteBranch}</span>{#if info.setsUpstream}
        (new upstream){/if} ·
      {#if info.ahead === 0 && info.behind === 0}
        nothing to push
      {:else}
        {plural(info.ahead, "commit")} to push{#if info.behind}, remote has {plural(info.behind, "commit")} you don't{/if}
      {/if}
    </p>
    {#if info.behind > 0 && !forceWithLease && phase === "ready"}
      <Callout kind="warn">
        A normal push will be rejected: the remote has commits you don't. Pull first, or use --force-with-lease.
      </Callout>
    {/if}
  {:else if !error}
    <p class="note">Checking…</p>
  {/if}

  {#if info?.otherName}
    <label
      class="check"
      title="The branch tracks {info.upstreamRemote}/{info.upstreamBranch}, which has another name (a branch made from it does). Ticked, this push creates {info.remote}/{branch} and tracks that instead."
    >
      <input
        type="checkbox"
        checked={ownName ?? info.ownName}
        onchange={(e) => (ownName = e.currentTarget.checked)}
        disabled={phase === "running"}
      />
      <span>
        Push to <RichText text={code(`${info.remote}/${branch}`)} /> and track it, not
        <RichText text={code(`${info.upstreamRemote}/${info.upstreamBranch}`)} />{#if info.upstreamIsDefault}
          (the default branch){/if}
      </span>
    </label>
  {/if}
  {#if info?.tags.length}
    <label class="check">
      <input type="checkbox" bind:checked={pushTags} disabled={phase === "running"} />
      Also push {info.tags.length === 1 ? "tag" : "tags"}
      <span class="mono">{info.tags.join(", ")}</span>
    </label>
  {/if}
  <label
    class="check"
    title="Overwrite the remote branch, but only if nobody else has pushed to it since your last fetch"
  >
    <input type="checkbox" bind:checked={forceWithLease} disabled={phase === "running"} />
    <span class="mono">--force-with-lease</span>
  </label>
  <label class="check" title="Skip pre-push hooks">
    <input type="checkbox" bind:checked={noVerify} disabled={phase === "running"} />
    <span class="mono">--no-verify</span>
  </label>

  {#if showLog}
    <div class="status" class:ok={phase === "done"} class:bad={phase === "failed"}>
      {#if phase === "running"}
        <span class="spinner" aria-hidden="true"></span> Working… {clock(elapsed)}
      {:else if phase === "done"}
        ✓ {result} · {clock(elapsed)}
      {:else}
        ✕ Push failed · {clock(elapsed)}
      {/if}
    </div>
    <pre class="log" bind:this={logEl}>{#if log.length}{log.join("\n")}{:else if phase === "running"}<span
          class="waiting">Waiting for output — git hooks can take a while to start…</span
        >{:else}<span class="waiting">(no output)</span>{/if}</pre>
  {/if}
  {#if error}<Callout kind="error">{error}</Callout>{/if}

  {#snippet actions()}
    {#if phase === "running"}
      <button onclick={() => api.cancelPush()}>Cancel push</button>
    {:else if phase === "done"}
      {#if link}<button title={link.url} onclick={() => store.openWeb(link!.url)}>{link.label}</button>{/if}
      <button class="primary" onclick={onclose}>Close</button>
    {:else}
      <button onclick={onclose}>{phase === "failed" ? "Close" : "Cancel"}</button>
      <button class={forceWithLease ? "danger" : "primary"} disabled={!info || stale} onclick={push}>
        {phase === "failed" ? "Try again" : forceWithLease ? "Force push" : "Push"}
      </button>
    {/if}
  {/snippet}
</Modal>

<style>
  .status {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    color: var(--fg-dim);
  }
  .status.ok {
    color: var(--add);
  }
  .status.bad {
    color: var(--del);
  }
  .log {
    margin: 0;
    height: 220px;
    overflow: auto;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--fg);
    font-family: var(--mono);
    font-size: 11.5px;
    line-height: 1.5;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
    -webkit-user-select: text;
  }
  .waiting {
    color: var(--fg-dim);
    font-style: italic;
  }
</style>
