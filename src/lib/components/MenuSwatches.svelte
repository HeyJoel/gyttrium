<script lang="ts" module>
  import type { Snippet } from "svelte";

  export interface Swatch {
    value: string;
    /** Its name, as the tooltip and accessible name. */
    title: string;
    /** A CSS colour to show, or… */
    color?: string;
    /** …an icon on an empty tile (a choice that isn't a colour), or… */
    icon?: Snippet;
    /** …an empty tile struck through: no colour (or icon) of its own. */
    none?: boolean;
  }
</script>

<script lang="ts">
  // A labelled row of tiles to pick one of, in a ContextMenu: a tab's icon,
  // and the title strip menu's appearance, theme and strip colour. Every
  // choice is the same size of tile, whether it's a colour, an icon or none.
  let {
    label,
    swatches,
    value,
    onpick,
  }: {
    label: string;
    swatches: Swatch[];
    value: string;
    onpick: (value: string) => void;
  } = $props();
</script>

<div class="row" role="group" aria-label={label}>
  <span class="label">{label}</span>
  {#each swatches as s (s.value)}
    <button
      class="swatch"
      class:icon={!!s.icon}
      class:none={s.none}
      class:on={value === s.value}
      style:--c={s.color}
      title={s.title}
      aria-label={s.title}
      onclick={() => onpick(s.value)}
    >
      {#if s.icon}{@render s.icon()}{/if}
    </button>
  {/each}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 5px 10px;
  }
  /* Rows in one menu line up when it sets --swatch-label-w. */
  .label {
    min-width: var(--swatch-label-w, auto);
    margin-right: 2px;
  }
  /* `.row .swatch` outranks the header bars' button styles: the tab menu
     opens inside the title strip, a .toolbar. */
  .row .swatch {
    display: grid;
    place-items: center;
    flex: none;
    width: 20px;
    height: 20px;
    min-width: 0;
    padding: 0;
    /* An edge that shows on the menu in light and dark, even for a colour
       close to the menu's own (Graphite). */
    border: 1px solid color-mix(in srgb, var(--c, var(--bg-raised)), var(--fg) 22%);
    border-radius: 5px;
    background: var(--c, transparent);
    color: var(--fg-dim);
  }
  .row .swatch:hover {
    color: var(--fg);
    border-color: color-mix(in srgb, var(--c, var(--bg-raised)), var(--fg) 45%);
  }
  .row .swatch :global(svg) {
    width: 13px;
    height: 13px;
  }
  /* No colour: a line corner to corner, as drawing apps show it. */
  .row .swatch.none {
    background: linear-gradient(
      to top right,
      transparent calc(50% - 0.75px),
      var(--tab-red) calc(50% - 0.75px) calc(50% + 0.75px),
      transparent calc(50% + 0.75px)
    );
  }
  .row .swatch.on {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
</style>
