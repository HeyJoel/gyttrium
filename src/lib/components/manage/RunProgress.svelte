<script lang="ts">
  import Callout from "../form/Callout.svelte";
  import Icon from "../Icon.svelte";
  import { tick } from "svelte";
  import type { GitRun } from "#lib/gitRun.svelte.ts";

  // A dialog's running git command (GitRun): what it's doing and for how long, a bar for git's own progress
  // ("Writing objects: 66% (6/9)"), and its output, kept scrolled to the end. The output folds away once the
  // command has finished well, and opens if it fails.
  let { run, doing, failed }: { run: GitRun; doing: string; failed: string } = $props();

  let logEl = $state<HTMLPreElement | null>(null);
  let openLog = $state(true);
  $effect(() => {
    if (run.phase === "running" || run.phase === "failed") openLog = true;
    else if (run.finished) openLog = false;
  });
  $effect(() => {
    void run.log.length;
    void openLog;
    tick().then(() => logEl && (logEl.scrollTop = logEl.scrollHeight));
  });

  // git's progress lines: "Writing objects:  66% (6/9), 1.2 KiB | 1.2 MiB/s".
  const PROGRESS =
    /^(?:remote: )?([A-Za-z][A-Za-z ]+):\s+(\d+)% \((\d+)\/(\d+)\)(?:,\s*([^|,]+?))?\s*(?:\|.*?)?(?:, done\.)?\s*$/;
  let progress = $derived.by(() => {
    if (run.phase !== "running") return null;
    const m = PROGRESS.exec(run.log[run.log.length - 1] ?? "");
    return m && { what: m[1], pct: +m[2], done: m[3], of: m[4], size: m[5]?.trim() ?? "" };
  });
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  const lines = (n: number) => `${n} line${n === 1 ? "" : "s"}`;
</script>

{#if run.phase !== "ready" || run.finished}
  {#if run.phase !== "ready"}
    <div class="status" class:bad={run.phase === "failed"}>
      {#if run.phase === "running"}<span class="spinner" aria-hidden="true"></span>
        <span class="doing">{doing}…</span><span class="time">{clock(run.elapsed)}</span>
      {:else}✕ {failed}{/if}
    </div>
  {/if}
  {#if progress}
    <div class="progress">
      <div
        class="bar"
        role="progressbar"
        aria-label={progress.what}
        aria-valuenow={progress.pct}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        <div class="fill" style:width="{progress.pct}%"></div>
      </div>
      <div class="what">
        <span>{progress.what} · {progress.done} of {progress.of}</span><span>{progress.size}</span>
      </div>
    </div>
  {/if}
  <div class="output">
    <button class="disclose" aria-expanded={openLog} onclick={() => (openLog = !openLog)}>
      <span class="chev" class:open={openLog} aria-hidden="true"><Icon name="chevron" size={12} /></span>
      Output{run.phase === "running" ? "" : ` · ${lines(run.log.length)}`}
    </button>
    {#if openLog}
      <pre class="log" bind:this={logEl}>{run.log.length
          ? run.log.join("\n")
          : run.phase === "running"
            ? "Waiting for output… (hooks can take a while to start)"
            : "(none)"}</pre>
    {/if}
  </div>
{/if}
{#if run.error}<Callout kind="error">{run.error}</Callout>{/if}

<style>
  .status {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    color: var(--fg);
  }
  .status.bad {
    color: var(--del);
  }
  .doing {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .time {
    color: var(--fg-dim);
    font-variant-numeric: tabular-nums;
  }
  .progress {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--bg-input);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.2s;
  }
  .what {
    display: flex;
    justify-content: space-between;
    font-size: 11.5px;
    color: var(--fg-dim);
  }
  .output {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .disclose {
    align-self: flex-start;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    border: none;
    background: none;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .disclose:hover {
    color: var(--fg);
  }
  .chev {
    display: flex;
    transition: transform 0.12s;
  }
  .chev.open {
    transform: rotate(90deg);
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
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
</style>
