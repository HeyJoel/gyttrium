<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import { copyText } from "#lib/clipboard.ts";
  import { formatBytes } from "#lib/helpers.ts";
  import { tildify } from "#lib/paths.ts";
  import type { AppInfo, GitInfo, Usage } from "#lib/types.ts";
  import { mac, windows } from "#lib/shortcuts.ts";
  import Modal from "./manage/Modal.svelte";
  import Callout from "./form/Callout.svelte";
  import Section from "./form/Section.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let info = $state<AppInfo | null>(null);
  let git = $state<GitInfo | null>(null);
  let usage = $state<Usage | null>(null);
  let error = $state<string | null>(null);

  const KINDS = { app: "Gyttrium", webview: "Webview", git: "git", other: "Other" };

  onMount(() => {
    api
      .appInfo()
      .then((i) => (info = i))
      .catch((e) => (error = String(e)));
    api
      .gitInfo()
      .then((g) => (git = g))
      .catch(() => {});

    // Sample while the dialog is open, and only then. CPU is a change since the last sample, so the first reads 0.
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        const u = await api.appUsage();
        if (!stopped) usage = u;
      } catch (e) {
        if (!stopped) error = String(e);
      }
      if (!stopped) timer = setTimeout(poll, 1500);
    };
    poll();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  });

  /** What the memory figures are (see `diagnostics::memory`). */
  const memoryMeaning = mac
    ? "Memory is each process's footprint, as Activity Monitor shows it."
    : windows
      ? "Memory is each process's working set."
      : "Memory is each process's share of RAM (PSS): memory the processes share is split between them, not counted in each.";

  /** CPU use as a percent of one core, so a busy process can pass 100. */
  const pct = (n: number) => `${n < 10 ? n.toFixed(1) : Math.round(n)}%`;

  /** Everything, as text for a bug report. No repo names or paths from the user's own folders. */
  let report = $derived.by(() => {
    if (!info) return "";
    const lines = [
      `Gyttrium ${info.version} (${info.build})`,
      `OS: ${info.os} (${info.arch})`,
      `Tauri ${info.tauri}, webview ${info.webview ?? "unknown"}`,
      `git: ${git?.version ?? "not found"}${git?.tooOld ? " (too old)" : ""}`,
      `Tabs: ${store.views.length}`,
    ];
    if (usage) {
      lines.push(
        `Memory: ${formatBytes(usage.memory)}, CPU: ${pct(usage.cpu)} of one core (${usage.cores} cores)`,
        ...usage.processes.map((p) => `  ${p.name} (${p.kind}): ${formatBytes(p.memory)}, ${pct(p.cpu)}`),
      );
    }
    return lines.join("\n");
  });
</script>

<Modal title="About Gyttrium" size="m" {onclose}>
  {#if info}
    <div class="version">
      <b>Gyttrium {info.version}</b>
      {#if info.build === "debug"}<span class="tag">debug build</span>{/if}
    </div>

    <div class="list-box facts">
      <div class="row"><span class="k">System</span><span>{info.os} · {info.arch}</span></div>
      <div class="row"><span class="k">git</span><span>{git ? (git.version ?? "not found") : "…"}</span></div>
      <div class="row"><span class="k">Webview</span><span>{info.webview ?? "unknown"}</span></div>
      <div class="row"><span class="k">Tauri</span><span>{info.tauri}</span></div>
      <div class="row">
        <span class="k">Tabs</span><span>{store.prefs.tabs ? store.views.length : "off"}</span>
      </div>
      <div class="row"><span class="k">Settings</span><span class="mono">{tildify(info.configDir)}</span></div>
    </div>
  {/if}

  <Section title="Using now">
    {#if usage}
      <div class="list-box scrolls usage">
        <div class="row head"><span>Process</span><span class="num">Memory</span><span class="num">CPU</span></div>
        {#each usage.processes as p (p.pid)}
          <div class="row" title="{p.name} (pid {p.pid})">
            <span class="name">{KINDS[p.kind]}{p.kind === "other" ? ` · ${p.name}` : ""}</span>
            <span class="num">{formatBytes(p.memory)}</span>
            <span class="num">{pct(p.cpu)}</span>
          </div>
        {/each}
        <div class="row total">
          <span>Total</span><span class="num">{formatBytes(usage.memory)}</span><span class="num">
            {pct(usage.cpu)}
          </span>
        </div>
      </div>
      <p class="note">
        {memoryMeaning} CPU is of one core ({usage.cores} here), so a busy process can pass 100%. Updates while this is open.
      </p>
    {:else if !error}
      <p class="note">Measuring…</p>
    {/if}
  </Section>
  {#if error}<Callout kind="error">{error}</Callout>{/if}

  {#snippet actions()}
    <button disabled={!info} onclick={() => copyText(report, "Copied details")}>Copy details</button>
    <button class="primary" onclick={onclose}>Close</button>
  {/snippet}
</Modal>

<style>
  .version {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 15px;
  }
  .tag {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 4px;
    color: var(--mod);
    background: color-mix(in srgb, var(--mod) 14%, transparent);
  }
  .row {
    display: grid;
    gap: 10px;
    align-items: baseline;
    padding: 4px 10px;
    font-size: 12.5px;
    min-width: 0;
  }
  .facts .row {
    grid-template-columns: 70px 1fr;
  }
  .facts .row span:last-child {
    overflow-wrap: anywhere;
  }
  .k {
    color: var(--fg-dim);
  }
  .usage {
    max-height: 240px;
  }
  .usage .row {
    grid-template-columns: 1fr 80px 64px;
  }
  .usage .head {
    color: var(--fg-dim);
    font-size: 11.5px;
  }
  /* Stays in sight when the list scrolls, as the header row does. */
  .usage .total {
    position: sticky;
    bottom: 0;
    font-weight: 600;
    background: var(--bg-raised);
    border-top: 1px solid var(--border-control);
  }
  .usage.list-box > :nth-last-child(2) {
    border-bottom: none;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
</style>
