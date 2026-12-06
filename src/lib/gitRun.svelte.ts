import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { store } from "./store.svelte";
import type { MergeMode, Worktree } from "./types";

/**
 * A long git command a dialog runs and shows the progress of (rebase,
 * merge, pull): its phase, the output so far, and how long it's taken.
 * `RunProgress.svelte` draws it. Call `dispose()` when the dialog closes.
 */
export class GitRun {
  phase = $state<"ready" | "running" | "failed">("ready");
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
    this.error = null;
    this.log = [];
    const started = Date.now();
    this.elapsed = 0;
    this.timer = setInterval(() => (this.elapsed = Math.floor((Date.now() - started) / 1000)), 250);
    const note = (line: string) => (this.log = [...this.log, line]);
    this.unlisten = await listen<{ key: string; line: string }>(event, (e) => {
      if (e.payload.key === key) note(e.payload.line);
    });
    try {
      const out = await work(note);
      this.phase = "ready";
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
    if (o.worktree.path !== store.view.selectedWorktree) await store.view.selectWorktree(o.repo, o.worktree.path);
    await store.view.afterRebase(r, o.done);
    if (r === "stopped") store.showToast("Stopped on conflicts — see the banner above the history");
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
    if (o.worktree && r !== "done" && o.worktree !== view.selectedWorktree)
      await view.selectWorktree(o.repo, o.worktree);
    if (o.worktree && o.worktree === view.selectedWorktree)
      await view.afterRebase(r === "squashed" ? null : r, o.done ?? `Merged ${o.from} into ${o.into}`);
    else {
      await view.afterRefsMoved();
      if (r === "done") store.showToast(o.done ?? `Merged ${o.from} into ${o.into}`);
    }
    if (r === "stopped") store.showToast("Stopped on conflicts — see the banner above the history");
    if (r === "squashed")
      store.showToast(`${o.from}'s changes are staged as one commit: write a message and commit them`, 8000);
    return r;
  });
}
