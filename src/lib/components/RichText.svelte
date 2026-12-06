<script lang="ts">
  import type { Rich, RichPart } from "#lib/richText.ts";

  // Rich text (lib/richText.ts): its names as code chips, the rest as plain text in the surrounding style.
  // A single `code(name)` shows just the chip.
  let { text }: { text: Rich | RichPart } = $props();
  let parts = $derived(typeof text === "string" ? [text] : Array.isArray(text) ? text : [text]);
</script>

{#each parts as part, i (i)}{#if typeof part === "string"}{part}{:else}<code class="name">{part.code}</code>{/if}{/each}

<style>
  .name {
    font-family: var(--mono);
    font-size: 0.92em;
    /* Full-strength text, even inside dimmed prose, so the name is what stands out. The background is a tint of
       the text colour rather than a fill, so it shows on any background (dialogs, tinted boxes), with a faint
       outline to hold the chip together. */
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 13%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--fg) 12%, transparent);
    padding: 1px 4px;
    border-radius: 4px;
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
</style>
