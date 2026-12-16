<script lang="ts">
  import type { Snippet } from "svelte";

  // A titled group of fields in a dialog. The heading is sentence case, never capitals (they read badly, and
  // mean nothing in scripts without case): its size and the space above it set it apart, with no line.
  let {
    title,
    description,
    el = $bindable(),
    children,
  }: {
    title: string;
    description?: string | Snippet;
    /** The section's element, to scroll it into view. */
    el?: HTMLElement;
    children: Snippet;
  } = $props();
  const id = `section-${Math.random().toString(36).slice(2)}`;
</script>

<section aria-labelledby={id} bind:this={el}>
  <h3 {id}>{title}</h3>
  {#if description}
    <p class="desc">
      {#if typeof description === "string"}{description}{:else}{@render description()}{/if}
    </p>
  {/if}
  {@render children()}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  /* 24px above, counting the gap between the dialog body's blocks. */
  section:not(:first-child) {
    margin-top: 14px;
  }
  h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .desc {
    margin: -6px 0 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--fg-dim);
  }
</style>
