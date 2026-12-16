<script lang="ts">
  import type { Snippet } from "svelte";
  import Toggle from "../Toggle.svelte";

  // One setting: what it is (and a line on what it does) on the left, its control on the right. Pass `checked`
  // for an on/off setting, which gets a switch; otherwise the control is the children (a Dropdown, a
  // Segmented, a slider). A control too wide to sit beside the words goes under them with `stacked`.
  let {
    label,
    description,
    keys,
    checked = $bindable(),
    stacked = false,
    children,
  }: {
    label: string;
    description?: string | Snippet;
    /** Shortcuts that change it, shown small under the label. */
    keys?: string;
    /** An on/off setting: shown as a switch. */
    checked?: boolean;
    stacked?: boolean;
    children?: Snippet;
  } = $props();
</script>

<div class="setting" class:stacked>
  <div class="words">
    <span class="label">{label}</span>
    {#if description}
      <span class="desc">
        {#if typeof description === "string"}{description}{:else}{@render description()}{/if}
      </span>
    {/if}
    {#if keys}<span class="keys">{keys}</span>{/if}
  </div>
  <div class="control">
    {#if checked !== undefined}<Toggle bind:checked {label} />{/if}
    {@render children?.()}
  </div>
</div>

<style>
  .setting {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px 24px;
    min-width: 0;
  }
  .setting.stacked {
    flex-direction: column;
    align-items: stretch;
  }
  .words {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .label {
    font-size: 13px;
    font-weight: 500;
  }
  .desc {
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--fg-dim);
  }
  .desc :global(code) {
    font-family: var(--mono);
  }
  .keys {
    font-size: 11px;
    color: var(--fg-faint);
  }
  .control {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .stacked > .control {
    flex: auto;
    flex-direction: column;
    align-items: stretch;
  }
</style>
