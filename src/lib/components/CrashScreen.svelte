<script lang="ts">
  // Shown in place of the window when rendering throws: what went wrong, a
  // way back, and the details for a bug report. Needs nothing from the store,
  // which may be what failed.
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { mac, windows } from "#lib/shortcuts.ts";
  import { crashReport, errorMessage, originalError } from "#lib/crash.ts";

  let { error: caught, reset }: { error: unknown; reset?: () => void } = $props();
  let error = $derived(originalError(caught));

  const win = getCurrentWindow();
  /** Windows caption button glyphs, as in TitleBar.svelte. */
  const GLYPH = { minimize: "\u{E921}", maximize: "\u{E922}", close: "\u{E8BB}" };

  const ISSUES = "https://github.com/HeyJoel/gyttrium/issues/new";

  let report = $state("");
  $effect(() => {
    crashReport(error).then((r) => (report = r));
  });
  let copied = $state(false);
  let showDetails = $state(false);

  async function copy() {
    try {
      await navigator.clipboard.writeText(report);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      // No clipboard: open the details so they can be selected by hand.
      showDetails = true;
    }
  }

  function reportIssue() {
    const title = `Crash: ${errorMessage(error)}`.slice(0, 120);
    // Keep the URL well within what browsers accept.
    const body = `What I was doing:\n\n\n\`\`\`\n${report.slice(0, 5000)}\n\`\`\`\n`;
    const url = `${ISSUES}?title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`;
    openUrl(url).catch(() => copy());
  }
</script>

<div class="crash" role="alert">
  <!-- This covers the page's title strip, and Windows has no native one: keep
       the window movable and closable without relying on the store. -->
  {#if mac || windows}
    <header class="strip" data-tauri-drag-region>
      {#if windows}
        <div class="controls">
          <button title="Minimise" onclick={() => win.minimize()}>{GLYPH.minimize}</button>
          <button title="Maximise" onclick={() => win.toggleMaximize()}>{GLYPH.maximize}</button>
          <button class="close" title="Close" onclick={() => win.close()}>{GLYPH.close}</button>
        </div>
      {/if}
    </header>
  {/if}
  <div class="body">
    <div class="card">
      <h1>Something went wrong</h1>
      <p class="lead">
        Gyttrium hit an error it didn't expect, so this window stopped drawing. Your repos and files aren't affected.
      </p>
      <p class="message selectable">{errorMessage(error)}</p>
      <div class="actions">
        {#if reset}<button class="primary" onclick={reset}>Try again</button>{/if}
        <button class:primary={!reset} onclick={() => location.reload()}>Reload window</button>
        <span class="gap"></span>
        <button onclick={copy} disabled={!report}>{copied ? "Copied" : "Copy details"}</button>
        <button onclick={reportIssue} disabled={!report}>Report a bug…</button>
      </div>
      <button class="toggle" onclick={() => (showDetails = !showDetails)}>
        {showDetails ? "Hide details" : "Show details"}
      </button>
      {#if showDetails}<pre class="details selectable">{report}</pre>{/if}
    </div>
  </div>
</div>

<style>
  .crash {
    position: fixed;
    inset: 0;
    z-index: 1000;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }
  /* Where the title strip was: undoes the interface zoom like TitleBar, so
     it lines up with the traffic lights (macOS). */
  .strip {
    flex: none;
    display: flex;
    height: var(--bar-h);
    zoom: calc(1 / var(--ui-scale, 1));
    user-select: none;
    -webkit-user-select: none;
  }
  .controls {
    display: flex;
    margin-left: auto;
  }
  .controls button {
    width: 46px;
    height: 100%;
    padding: 0;
    border: none;
    border-radius: 0;
    background: transparent;
    color: var(--fg);
    font-family: "Segoe Fluent Icons", "Segoe MDL2 Assets", sans-serif;
    font-size: 10px;
  }
  .controls button:hover {
    background: var(--bg-hover);
  }
  .controls button.close:hover {
    background: var(--close-hover);
    color: var(--close-hover-fg);
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    overflow: auto;
  }
  .card {
    width: min(640px, 100%);
    padding: 20px 22px;
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
  }
  h1 {
    margin: 0 0 6px;
    font-size: 16px;
    font-weight: 600;
  }
  .lead {
    margin: 0 0 12px;
    color: var(--fg-dim);
    line-height: 1.45;
  }
  .message {
    margin: 0 0 14px;
    padding: 8px 10px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--del) 12%, transparent);
    color: var(--del);
    font-family: var(--mono);
    font-size: 12px;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .actions button {
    padding: 5px 12px;
    border-color: var(--border-raised);
  }
  .gap {
    flex: 1;
  }
  .primary {
    background: var(--accent);
    color: white;
    border-color: var(--accent) !important;
  }
  .primary:hover {
    background: color-mix(in srgb, var(--accent) 85%, black);
  }
  .toggle {
    margin-top: 12px;
    padding: 2px 0;
    color: var(--fg-dim);
    font-size: 12px;
  }
  .toggle:hover {
    background: none;
    color: var(--fg);
  }
  .details {
    max-height: 40vh;
    margin: 6px 0 0;
    padding: 8px 10px;
    overflow: auto;
    border-radius: 6px;
    background: var(--bg);
    font-family: var(--mono);
    font-size: 11px;
    white-space: pre-wrap;
    word-break: break-word;
  }
</style>
