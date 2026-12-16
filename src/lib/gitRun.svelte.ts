import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { store } from "./store.svelte";
import type { MergeMode, Worktree } from "./types";
import { code, msg } from "./richText";

/**
 * A long git command a dialog runs and shows the progress of (rebase,
 * merge, pull): its phase, the output so far, and how long it's taken.
 * `RunProgress.svelte` draws it. Call `dispose()` when the dialog closes.
 */
export class GitRun {
  phase = $state<"ready" | "running" | "failed">("ready");
  /** The last run succeeded; its output is kept, for a dialog that stays open to say how it went (Push). */
  finished = $state(false);
  log = $state<string[]>([]);
  error = $state<string | null>(null);
  elapsed = $state(0);
  private timer: ReturnType<typeof setInterval> | undefined;
  private unlisten: (() => void) | undefined;

  /**
   * Run `work`, collecting the lines of `event` (e.g. `rebase-progress`) sent
   * with `key`. Returns its result, or undefined if it threw (the error is
   * kept in `error` and the phase becomes "failed").
   */
  async run<T>(event: string, key: string, work: (note: (line: string) => void) => Promise<T>): Promise<T | undefined> {
    if (this.phase === "running") return undefined;
    this.phase = "running";
    this.finished = false;
    this.error = null;
    this.log = [];
    const started = Date.now();
    this.elapsed = 0;
    this.timer = setInterval(() => (this.elapsed = Math.floor((Date.now() - started) / 1000)), 250);
    const note = (line: string) => {
      // git redraws a progress line in place ("Counting objects:  14% (1/7)", then 28%…): keep only the latest.
      const step = progressStep(line);
      const last = this.log.length - 1;
      if (step && last >= 0 && progressStep(this.log[last]) === step) this.log = [...this.log.slice(0, last), line];
      else this.log = [...this.log, line];
    };
    this.unlisten = await listen<{ key: string; line: string }>(event, (e) => {
      if (e.payload.key === key) note(e.payload.line);
    });
    try {
      const out = await work(note);
      this.phase = "ready";
      this.finished = true;
      return out;
    } catch (e) {
      this.error = String(e);
      this.phase = "failed";
      return undefined;
    } finally {
      this.stop();
    }
  }

  private stop() {
    clearInterval(this.timer);
    this.unlisten?.();
    this.unlisten = undefined;
  }

  dispose() {
    this.stop();
  }
}

/** The step a git progress line is about ("Counting objects"), or null if it isn't one. */
function progressStep(line: string): string | null {
  return /^((?:remote: )?[A-Za-z][A-Za-z ]+):\s+\d+% \(/.exec(line)?.[1] ?? null;
}

/**
 * Rebase `worktree` onto `onto` (only the commits after `since`, if given),
 * fetching `onto`'s remote first if asked. Afterwards the worktree is shown,
 * with the conflict banner if it stopped. Returns how it ended.
 */
export async function rebaseWorktree(
  run: GitRun,
  o: {
    repo: string;
    worktree: Worktree;
    onto: string;
    since?: string | null;
    autostash: boolean;
    fetch: boolean;
    /** The toast when it completes. */
    done?: string;
  },
): Promise<"done" | "stopped" | undefined> {
  const key = `rebase:${o.worktree.path}`;
  return run.run("rebase-progress", key, async (note) => {
    if (o.fetch) {
      note(`Fetching ${o.onto.split("/")[0]}…`);
      // Its own key, so it can't take over a sidebar fetch's (see cancelNetwork).
      await api.fetchRepo(o.repo, `rebase-fetch:${o.worktree.path}`);
    }
    const r = await api.rebaseStart(o.worktree.path, o.onto, o.since ?? null, o.autostash, key);
    // Stopped on conflicts: the prompt offers to go there, rather than switching under you.
    if (r === "done" && o.worktree.path !== store.view.selectedWorktree)
      await store.view.selectWorktree(o.repo, o.worktree.path);
    if (o.worktree.path === store.view.selectedWorktree) await store.view.afterRebase(r, o.done);
    else await store.view.afterRefsMoved();
    if (r === "stopped") await promptConflicts("rebase", o.repo, o.worktree.path);
    return r;
  });
}

/**
 * Merge `from` into local branch `into`, in `into`'s worktree (`worktree`),
 * or with none just fast-forwarding the branch. Fetches `from`'s remote first
 * if asked. Afterwards the worktree is shown if there's more to do there
 * (conflicts for the banner, or a squash to commit). Returns how it ended.
 */
export async function mergeBranch(
  run: GitRun,
  o: {
    repo: string;
    into: string;
    from: string;
    worktree: string | null;
    mode: MergeMode;
    autostash: boolean;
    fetch: boolean;
    /** The toast when it completes. */
    done?: string;
  },
): Promise<"done" | "stopped" | "squashed" | undefined> {
  const key = `merge:${o.repo}#${o.into}`;
  return run.run("merge-progress", key, async (note) => {
    if (o.fetch) {
      note(`Fetching ${o.from.split("/")[0]}…`);
      await api.fetchRepo(o.repo, `merge-fetch:${o.repo}#${o.into}`);
    }
    const r = await api.mergeStart(o.repo, o.into, o.from, o.mode, o.autostash, key);
    const view = store.view;
    // Conflicts get a prompt that offers to go there; a squash, its commit message.
    if (o.worktree && o.worktree === view.selectedWorktree) await view.afterRebase(r === "stopped" ? r : null);
    else await view.afterRefsMoved();
    if (r === "stopped" && o.worktree) await promptConflicts("merge", o.repo, o.worktree);
    else if (r === "squashed" && o.worktree) squashStaged(o.repo, o.worktree, o.from, o.into);
    else await mergeFinished(o.repo, o.from, o.into, false, o.done);
    return r;
  });
}

/**
 * A rebase or merge in `worktree` stopped on conflicts: say so, list the
 * files, and offer to go there (where the banner has Continue) or abort.
 * Dismissed, the banner stays on that worktree's history.
 */
export async function promptConflicts(kind: "rebase" | "merge", repo: string, worktree: string) {
  const [rebase, merge] = await Promise.all([
    kind === "rebase" ? api.rebaseState(worktree).catch(() => null) : null,
    kind === "merge" ? api.mergeState(worktree).catch(() => null) : null,
  ]);
  const state = rebase ?? merge;
  if (!state) return;
  const what = merge
    ? msg`${merge.squash ? "Squashing" : "Merging"} ${code(merge.from)} into ${code(merge.branch)}`
    : msg`Rebasing ${code(state.branch)} onto ${code(rebase!.onto)}`;
  const here = () => store.view.selectedWorktree === worktree && !store.view.viewRef;
  store.confirm = {
    title: "Conflicts",
    message: msg`${what} stopped on conflicts. Resolve them, then click Continue in the banner above ${code(state.branch)}'s history.`,
    items: state.conflicts.map((c) => c.path),
    confirmLabel: here() ? "OK" : `Go to ${state.branch}`,
    cancelLabel: "Later",
    safe: true,
    alt: {
      label: `Abort ${kind}`,
      run: async () => {
        await (kind === "merge" ? api.mergeAbort(worktree) : api.rebaseAbort(worktree));
        store.confirm = null;
        if (here()) await store.view.afterRebase(null);
        else await store.refreshWorktrees(repo, false);
        store.showToast(`${kind === "merge" ? "Merge" : "Rebase"} aborted`);
      },
    },
    run: async () => {
      store.confirm = null;
      if (!here()) await store.view.selectWorktree(repo, worktree);
    },
  };
}

/** A squash's changes are staged in `worktree`: ask for its commit message. */
export function squashStaged(repo: string, worktree: string, from: string, into: string) {
  store.squashCommit = { repo, worktree, from, into };
}

/**
 * A merge of `from` into `into` finished (`squashed`: a squash, committed).
 * If `from` is a local branch that isn't checked out, ask whether to delete
 * it (and its remote copy); otherwise just say so in a toast.
 */
export async function mergeFinished(repo: string, from: string, into: string, squashed: boolean, done?: string) {
  const merged = squashed ? "squashed and merged" : "merged";
  const d = await api.mergedBranchDeletable(repo, from).catch((e) => {
    console.error("mergedBranchDeletable failed", e);
    return null;
  });
  if (!d) {
    store.showToast(done ?? `${from} has been ${merged} into ${into}`);
    return;
  }
  let remoteToo = false;
  store.confirm = {
    title: "Merge complete",
    message: msg`${code(from)} has been ${merged} into ${code(into)}. Do you want to delete the branch ${code(from)}?`,
    items: [],
    confirmLabel: "Delete",
    cancelLabel: "Keep it",
    option: d.upstream
      ? { label: msg`Also delete ${code(d.upstream)}`, get: () => remoteToo, set: (v) => (remoteToo = v) }
      : undefined,
    run: async () => {
      await api.deleteMergedBranch(repo, from, into, squashed, remoteToo);
      store.confirm = null;
      await store.view.afterRefsMoved();
      store.showToast(`Deleted ${from}${remoteToo ? ` and ${d.upstream}` : ""}`);
    },
  };
}
