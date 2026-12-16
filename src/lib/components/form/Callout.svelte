<script lang="ts">
  import type { Snippet } from "svelte";

  // A tinted box in a dialog for something to notice: info, a warning, a danger (what's about to be lost,
  // with its checkbox inside if it needs one), or an error (what just failed). Plain notes stay plain text.
  let { kind = "info", children }: { kind?: "info" | "warn" | "danger" | "error"; children: Snippet } = $props();
</script>

<div class="callout {kind}" role={kind === "error" ? "alert" : undefined}>{@render children()}</div>

<style>
  .callout {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 7px 10px;
    border-radius: 6px;
    font-size: 12px;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  .info {
    background: color-mix(in srgb, var(--accent) 11%, transparent);
    color: var(--fg);
  }
  .warn {
    background: color-mix(in srgb, var(--mod) 14%, transparent);
    color: var(--mod);
  }
  .danger,
  .error {
    background: color-mix(in srgb, var(--del) 12%, transparent);
    color: var(--del);
  }
  /* An error is what git or the app said: keep its line breaks, and let it be selected and copied. */
  .error {
    white-space: pre-wrap;
    user-select: text;
    -webkit-user-select: text;
    cursor: text;
  }
  /* A checkbox inside (a danger to acknowledge) reads in the normal colour. */
  .callout :global(label) {
    color: var(--fg);
  }
</style>
