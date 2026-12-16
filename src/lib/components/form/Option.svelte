<script lang="ts">
  import type { Snippet } from "svelte";

  // A checkbox for one action's option ("Stash uncommitted changes first"): what it does in words, a line on
  // what that means, and the git flag it stands for, small and dim, for those who know git. The explanation
  // is shown, not left to a tooltip.
  let {
    checked = $bindable(false),
    disabled = false,
    description,
    flag,
    onchange,
    children,
  }: {
    checked?: boolean;
    disabled?: boolean;
    description?: string | Snippet;
    /** The git option it stands for, e.g. `--autostash`. */
    flag?: string;
    onchange?: (checked: boolean) => void;
    children: Snippet;
  } = $props();
</script>

<label class="option" class:disabled>
  <input type="checkbox" bind:checked {disabled} onchange={() => onchange?.(checked)} />
  <span class="text">
    <span class="title">{@render children()}</span>
    {#if description || flag}
      <span class="more">
        {#if typeof description === "string"}{description}{:else if description}{@render description()}{/if}
        {#if flag}<span class="flag">{flag}</span>{/if}
      </span>
    {/if}
  </span>
</label>

<style>
  .option {
    display: flex;
    gap: 9px;
    align-items: flex-start;
    font-size: 12.5px;
    line-height: 1.4;
    color: var(--fg);
  }
  .option.disabled {
    opacity: 0.55;
  }
  input {
    margin: 2px 0 0;
    flex: none;
    accent-color: var(--accent);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .more {
    font-size: 11.5px;
    color: var(--fg-dim);
  }
  .flag {
    margin-left: 4px;
    font-family: var(--mono);
    font-size: 11px;
  }
</style>
