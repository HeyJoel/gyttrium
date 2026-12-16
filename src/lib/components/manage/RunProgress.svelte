<script lang="ts">
  import Callout from "../form/Callout.svelte";
  import { tick } from "svelte";
  import type { GitRun } from "#lib/gitRun.svelte.ts";

  // A dialog's running git command (GitRun): a spinner and time while it
  // runs, or that it failed, then its output, kept scrolled to the end.
  let { run, doing, failed }: { run: GitRun; doing: string; failed: string } = $props();

  let logEl = $state<HTMLPreElement | null>(null);
  $effect(() => {
    void run.log.length;
    tick().then(() => logEl && (logEl.scrollTop = logEl.scrollHeight));
  });
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
</script>

{#if run.phase !== "ready"}
  <div class="status" class:bad={run.phase === "failed"}>
    {#if run.phase === "running"}<span class="spinner" aria-hidden="true"></span>
      {doing}… {clock(run.elapsed)}{:else}✕ {failed}{/if}
  </div>
  <pre class="log" bind:this={logEl}>{run.log.length ? run.log.join("\n") : "Waiting for output…"}</pre>
{/if}
{#if run.error}<Callout kind="error">{run.error}</Callout>{/if}

<style>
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
