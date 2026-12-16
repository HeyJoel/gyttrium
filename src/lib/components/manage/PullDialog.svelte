<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { store } from "#lib/store.svelte.ts";
  import { GitRun, mergeBranch, rebaseWorktree } from "#lib/gitRun.svelte.ts";
  import type { PullInfo, Worktree } from "#lib/types.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import Route from "../form/Route.svelte";
  import Option from "../form/Option.svelte";
  import RunProgress from "./RunProgress.svelte";
  import ChoiceList, { type Choice } from "../ChoiceList.svelte";
  import RichText from "../RichText.svelte";
  import { code, msg } from "#lib/richText.ts";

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
      ? rw.own
        ? msg`${code(info.upstream)} was force-pushed. ${code(branch)} has ${n(rw.own)} of its own on the old version, which can be rebased onto the new one.`
        : msg`${code(info.upstream)} was force-pushed. ${code(branch)} has no commits of its own, so it can be reset to the new version.`
      : msg`${code(branch)} and ${code(info.upstream)} have diverged: ${n(info.ahead ?? 0)} here, ${n(info.behind ?? 0)} there.`,
  );

  type Way = "rebase" | "merge";
  // Start on what the git config asks for (`pull.rebase`), or a rebase if it doesn't say.
  const configured = untrack(() => info.rebase);
  let way = $state<Way>(configured === false ? "merge" : "rebase");
  const fromConfig = (w: Way) =>
    configured !== null && (w === "rebase") === configured ? " (your git config's choice)" : "";
  // After a force-push only a rebase makes sense (a merge would bring the old version back),
  // so there's no choice to show, just the button.
  let choices = $derived<Choice<Way>[]>([
    {
      value: "rebase",
      title: "Rebase" + fromConfig("rebase"),
      detail: msg`Replay your ${n(info.ahead ?? 0)} on top of ${code(info.upstream)}.`,
    },
    {
      value: "merge",
      title: "Merge" + fromConfig("merge"),
      detail: msg`Merge ${code(info.upstream)} into ${code(branch)} with a merge commit.`,
    },
  ]);
  let action = $derived(rw ? (rw.own ? "Rebase" : `Reset to ${info.upstream}`) : way === "merge" ? "Merge" : "Rebase");
  let fetchFirst = $state(true);
  let stash = $state(true);
  let dirty = $derived(store.dirty[worktree.path] ?? 0);

  const run = new GitRun();
  onDestroy(() => run.dispose());

  async function go() {
    if (run.phase === "running") return;
    const r =
      way === "merge" && !rw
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

<Modal title="Pull" detail={branch} detailMono size="m" busy={run.phase === "running"} {onclose}>
  <div class="where">
    <Route
      from={info.upstream}
      to={branch}
      fromKind="remote"
      toKind="branch"
      label="Pull {info.upstream} into {branch}"
    />
    <p class="summary"><RichText text={summary} /></p>
  </div>
  {#if !rw}<ChoiceList {choices} bind:value={way} label="How to pull" />{/if}
  <div class="opts">
    <Option
      bind:checked={fetchFirst}
      disabled={run.phase === "running"}
      description="Gets {info.upstream.split('/')[0]}'s latest commits before pulling."
    >
      Fetch first
    </Option>
    {#if dirty}
      <Option bind:checked={stash} disabled={run.phase === "running"} description="They're put back afterwards.">
        Stash uncommitted changes first
      </Option>
    {/if}
  </div>
  {#if dirty && !stash && run.phase === "ready"}
    <Callout kind="warn">You have uncommitted changes, so git won't pull without stashing them.</Callout>
  {/if}

  <RunProgress {run} doing="Pulling" failed="Pull failed" />

  {#snippet actions()}
    <button onclick={onclose} disabled={run.phase === "running"}>{run.phase === "failed" ? "Close" : "Cancel"}</button>
    <button class="primary" disabled={run.phase === "running"} onclick={go}>
      {run.phase === "running" ? "Pulling…" : run.phase === "failed" ? "Try again" : action}
    </button>
  {/snippet}
</Modal>

<style>
  .where {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .summary {
    margin: 0;
  }
  .opts {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
</style>
