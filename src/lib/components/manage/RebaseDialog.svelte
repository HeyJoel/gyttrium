<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import type { Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Dropdown, { type DropdownOption } from "../Dropdown.svelte";

  let {
    repo,
    worktree,
    initialOnto = null,
    since = null,
    onclose,
  }: {
    repo: string;
    worktree: Worktree;
    /** What to rebase onto to begin with (the base branch if not given). */
    initialOnto?: string | null;
    /**
     * Replay only the commits after this one (`--onto`), when `initialOnto`
     * is an upstream that was rewritten: the older commits are its old version.
     * Picking something else to rebase onto drops it.
     */
    since?: string | null;
    onclose: () => void;
  } = $props();

  let names = $state<string[] | null>(null);
  let remotes = $state(new Set<string>());
  let onto = $state("");
  let autostash = $state(true);
  let fetchFirst = $state(true);
  type Phase = "ready" | "running" | "failed";
  let phase = $state<Phase>("ready");
  let error = $state<string | null>(null);
  let log = $state<string[]>([]);
  let logEl = $state<HTMLPreElement | null>(null);
  let started = 0;
  let elapsed = $state(0);
  let timer: ReturnType<typeof setInterval> | undefined;
  let unlisten: (() => void) | undefined;

  onMount(async () => {
    try {
      const [refs, info] = await Promise.all([
        api.listBranchRefs(worktree.path),
        api.getBranchInfo(worktree.path, worktree.branch, null, null),
      ]);
      // Local branches first, then remote, each newest first, as in the other pickers.
      const n = [...refs.filter((r) => !r.remote), ...refs.filter((r) => r.remote)]
        .map((r) => r.name)
        .filter((x) => x !== worktree.branch);
      names = n;
      remotes = new Set(refs.filter((r) => r.remote).map((r) => r.name));
      onto =
        (initialOnto && n.includes(initialOnto) ? initialOnto : null) ??
        info.base ??
        n.find((x) => x === "origin/main" || x === "main") ??
        n[0] ??
        "";
    } catch (e) {
      error = String(e);
    }
  });
  onDestroy(() => {
    clearInterval(timer);
    unlisten?.();
  });

  let dirty = $derived(store.dirty[worktree.path] ?? 0);
  let remoteTarget = $derived(remotes.has(onto));
  let sinceHere = $derived(since && onto === initialOnto ? since : null);
  let options = $derived<DropdownOption[]>(
    (names ?? []).map((n) => ({ value: n, tags: remotes.has(n) ? ["remote"] : [] })),
  );

  async function go() {
    if (!onto || phase === "running") return;
    const key = `rebase:${worktree.path}`;
    phase = "running";
    error = null;
    log = [];
    started = Date.now();
    timer = setInterval(() => (elapsed = Math.floor((Date.now() - started) / 1000)), 250);
    unlisten = await listen<{ key: string; line: string }>("rebase-progress", async (e) => {
      if (e.payload.key !== key) return;
      log = [...log, e.payload.line];
      await tick();
      if (logEl) logEl.scrollTop = logEl.scrollHeight;
    });
    try {
      if (fetchFirst && remoteTarget) {
        log = [...log, `Fetching ${onto.split("/")[0]}…`];
        // Its own key, so it can't take over a sidebar fetch's (see cancelNetwork).
        await api.fetchRepo(repo, `rebase-fetch:${worktree.path}`);
      }
      const r = await api.rebaseStart(worktree.path, onto, sinceHere, autostash, key);
      if (worktree.path !== store.view.selectedWorktree) await store.view.selectWorktree(repo, worktree.path);
      await store.view.afterRebase(r);
      if (r === "stopped") store.showToast("Rebase stopped on conflicts — see the banner above the history");
      onclose();
    } catch (e) {
      error = String(e);
      phase = "failed";
    } finally {
      clearInterval(timer);
      unlisten?.();
      unlisten = undefined;
    }
  }
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
</script>

<Modal title="Rebase {worktree.branch ?? 'HEAD'}" width={520} busy={phase === "running"} {onclose}>
  <div class="field">
    Onto
    <Dropdown
      {options}
      bind:value={onto}
      label="Onto"
      mono
      filter
      loading={!names}
      disabled={phase === "running"}
      filterPlaceholder="Filter branches"
    />
  </div>
  <div class="opts">
    <label class="check" title="Fetch the remote first so you rebase onto its latest commits">
      <input type="checkbox" bind:checked={fetchFirst} disabled={phase === "running" || !remoteTarget} />
      Fetch first
    </label>
    <label class="check" title="Stash uncommitted changes before rebasing and restore them afterwards">
      <input type="checkbox" bind:checked={autostash} disabled={phase === "running"} />
      <span class="mono">--autostash</span>
    </label>
  </div>
  {#if dirty && !autostash && phase === "ready"}
    <div class="warn">This worktree has uncommitted changes; git won't rebase without --autostash.</div>
  {/if}
  {#if sinceHere}
    <p class="note">
      {onto} was rewritten since this branch last matched it, so only your commits since then are replayed, not its old version.
    </p>
  {/if}
  <p class="note">
    If a commit conflicts, the rebase pauses and a banner above the history lists the files to resolve (in
    {store.editorName}), with Continue / Skip / Abort.
  </p>

  {#if phase !== "ready"}
    <div class="status" class:bad={phase === "failed"}>
      {#if phase === "running"}<span class="spinner" aria-hidden="true"></span> Rebasing… {clock(elapsed)}{:else}✕
        Rebase failed{/if}
    </div>
    <pre class="log" bind:this={logEl}>{log.length ? log.join("\n") : "Waiting for output…"}</pre>
  {/if}
  {#if error}<div class="error">{error}</div>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={phase === "running"}>{phase === "failed" ? "Close" : "Cancel"}</button>
    <button class="primary" disabled={!onto || phase === "running"} onclick={go}>
      {phase === "running" ? "Rebasing…" : phase === "failed" ? "Try again" : "Rebase"}
    </button>
  {/snippet}
</Modal>

<style>
  .opts {
    display: flex;
    gap: 18px;
    flex-wrap: wrap;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    color: var(--fg-dim);
  }
  .status.bad {
    color: var(--del);
  }
  .spinner {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    border: 2px solid color-mix(in srgb, var(--accent) 30%, transparent);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .log {
    margin: 0;
    height: 180px;
    overflow: auto;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg-input);
    font-family: var(--mono);
    font-size: 11.5px;
    line-height: 1.5;
    white-space: pre-wrap;
    user-select: text;
    -webkit-user-select: text;
  }
</style>
