<script lang="ts" generics="T extends string">
  // Two to four short choices that need no explanation, side by side (New branch / Existing branch). Choices
  // that need a line each are a ChoiceList; a long list is a Dropdown. A radio group: the arrow keys move the
  // choice, and Tab reaches only the chosen one.
  let {
    options,
    value = $bindable(),
    label,
    disabled = false,
    onchange,
  }: {
    /** `color`: a CSS colour, shown as a small chip before the label (a theme colour). */
    options: { value: T; label: string; color?: string }[];
    value: T;
    /** Its accessible name. */
    label: string;
    disabled?: boolean;
    onchange?: (value: T) => void;
  } = $props();

  let el = $state<HTMLDivElement>();

  function pick(v: T) {
    if (v === value) return;
    value = v;
    onchange?.(v);
  }
  function onkeydown(e: KeyboardEvent) {
    const step =
      e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const i = options.findIndex((o) => o.value === value);
    const next = (i + step + options.length) % options.length;
    pick(options[next].value);
    el?.querySelectorAll<HTMLButtonElement>("button")[next]?.focus();
  }
</script>

<div class="segmented" role="radiogroup" aria-label={label} bind:this={el}>
  {#each options as o (o.value)}
    <button
      type="button"
      role="radio"
      aria-checked={o.value === value}
      tabindex={o.value === value ? 0 : -1}
      class:on={o.value === value}
      {disabled}
      {onkeydown}
      onclick={() => pick(o.value)}
    >
      {#if o.color}<span class="chip" style:background={o.color} aria-hidden="true"></span>{/if}{o.label}
    </button>
  {/each}
</div>

<style>
  .segmented {
    display: inline-flex;
    flex-wrap: wrap;
    align-self: flex-start;
    padding: 2px;
    gap: 2px;
    border: 1px solid var(--border-control);
    border-radius: 6px;
    background: var(--bg-input);
  }
  button {
    height: 24px;
    padding: 0 12px;
    border: none;
    border-radius: 4px;
    font-size: 12.5px;
    color: var(--fg-dim);
  }
  .chip {
    width: 10px;
    height: 10px;
    margin-right: 6px;
    border-radius: 3px;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--fg) 25%, transparent);
  }
  button.on {
    background: var(--bg-sel);
    color: var(--accent);
  }
</style>
