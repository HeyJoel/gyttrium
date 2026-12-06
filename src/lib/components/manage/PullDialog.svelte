<script lang="ts">
  import { onDestroy } from "svelte";
  import { store } from "#lib/store.svelte.ts";
  import { GitRun, mergeBranch, rebaseWorktree } from "#lib/gitRun.svelte.ts";
  import type { PullInfo, Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import RunProgress from "./RunProgress.svelte";
  import ChoiceList, { type Choice } from "../ChoiceList.svelte";

  // Pull when a fast-forward can't: the branch and its upstream have
  // diverged, or the upstream was rewritten (force-pushed). Says which, and
  // offers the ways to bring them together: rebase or merge (rebase only
  // after a force-push). Opened by `store.pull`.
  let { repo, worktree, info, onclose }: { repo: string; worktree: Worktree; info: PullInfo; onclose: () => void } =
    $props();

  let branch = $derived(worktree.branch ?? "HEAD");
  const n = (k: number) => `${k} commit${k === 1 ? "" : "s"}`;
  let rw = $derived(info.rewritten);

  let summary = $derived(
    rw
      ? `${info.upstream} was rewritten (force-pushed) since ${branch} last matched it.` +
          (rw.own ? "" : ` ${branch} has no commits of its own on top, so nothing of yours is lost.`)
      : `${branch} and ${info.upstream} have diverged: ${n(info.ahead ?? 0)} here, ${n(info.behind ?? 0)} there.`,
  );

  type Way = "rebase" | "merge";
  // After a force-push only rebasing makes sense (a merge would bring the old version back).
  let choices = $derived<Choice<Way>[]>([
    rw
      ? rw.own
        ? {
            value: "rebase",
            title: "Rebase onto the new version",
            detail: `Replay your ${n(rw.own)} on top of ${info.upstream}, leaving out its old version.`,
          }
        : { value: "rebase", title: `Update to ${info.upstream}`, detail: `Move ${branch} to the new version.` }
      : {
          value: "rebase",
          title: "Rebase",
          detail: `Replay your ${n(info.ahead ?? 0)} on top of ${info.upstream}. History stays a straight line.`,
        },
    ...(rw
      ? []
      : [
          {
            value: "merge" as const,
            title: "Merge",
            detail: `Add a merge commit joining ${info.upstream}'s ${n(info.behind ?? 0)} with yours. Nothing is rewritten.`,
          },
        ]),
  ]);
  let way = $state<Way>("rebase");
  let fetchFirst = $state(true);
  let stash = $state(true);
  let dirty = $derived(store.dirty[worktree.path] ?? 0);

  const run = new GitRun();
  onDestroy(() => run.dispose());

  async function go() {
    if (run.phase === "running") return;
    const r =
      way === "merge"
        ? await mergeBranch(run, {
            repo,
            into: branch,
            from: info.upstream,
            worktree: worktree.path,
            mode: "ff",
            autostash: stash,
            fetch: fetchFirst,
            done: `Pulled ${branch}`,
          })
        : await rebaseWorktree(run, {
            repo,
            worktree,
            onto: info.upstream,
            since: rw?.forkPoint ?? null,
            autostash: stash,
            fetch: fetchFirst,
            done: `Pulled ${branch}`,
          });
    if (r) onclose();
  }
</script>

<Modal title="Pull {branch}" width={520} busy={run.phase === "running"} {onclose}>
  <p class="summary">{summary}</p>
  {#if choices.length > 1}
    <ChoiceList {choices} bind:value={way} label="How to pull" />
  {:else}
    <div class="only">
      <b>{choices[0].title}</b>
      <span>{choices[0].detail}</span>
    </div>
  {/if}
  <div class="opts">
    <label class="check" title="Fetch {info.upstream.split('/')[0]} first, so you get its latest commits">
      <input type="checkbox" bind:checked={fetchFirst} disabled={run.phase === "running"} />
      Fetch first
    </label>
    {#if dirty}
      <label class="check" title="Stash your uncommitted changes, pull, then restore them">
        <input type="checkbox" bind:checked={stash} disabled={run.phase === "running"} />
        Stash my uncommitted changes first
      </label>
    {/if}
  </div>
  {#if dirty && !stash && run.phase === "ready"}
    <div class="warn">You have uncommitted changes, so git won't pull without stashing them.</div>
  {/if}
  {#if !rw || rw.own}
    <p class="note">
      If a commit conflicts, the pull pauses and a banner above the history lists the files to resolve.
    </p>
  {/if}

  <RunProgress {run} doing="Pulling" failed="Pull failed" />

  {#snippet actions()}
    <button onclick={onclose} disabled={run.phase === "running"}>{run.phase === "failed" ? "Close" : "Cancel"}</button>
    <button class="primary" disabled={run.phase === "running"} onclick={go}>
      {run.phase === "running" ? "Pulling…" : run.phase === "failed" ? "Try again" : "Pull"}
    </button>
  {/snippet}
</Modal>

<style>
  .summary {
    margin: 0;
  }
  .only {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 6px;
  }
  .only span {
    color: var(--fg-dim);
    font-size: 12px;
  }
  .opts {
    display: flex;
    gap: 18px;
    flex-wrap: wrap;
  }
</style>
