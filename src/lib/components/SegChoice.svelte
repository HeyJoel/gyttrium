<script lang="ts" module>
  export interface SegOption<T extends string> {
    value: T;
    /** Its tooltip, naming the choice (or why it can't be picked). */
    title: string;
    disabled?: boolean;
  }
</script>

<script lang="ts" generics="T extends string, O extends SegOption<T>">
  import type { Snippet } from "svelte";

  // A choice between views or modes in a header bar or filter bar: a `div.seg` (app.css) of buttons as a radio
  // group, the current one lit. Arrow keys move the choice, as in any segmented control.
  let {
    label,
    options,
    value,
    onchange,
    item,
  }: {
    /** The group's accessible name. */
    label: string;
    /** The choices, with whatever `item` needs to show them. */
    options: O[];
    value: T;
    onchange: (value: T) => void;
    /** What a button shows: an icon, a short word. */
    item: Snippet<[O]>;
  } = $props();

  let group = $state<HTMLElement | null>(null);

  function key(e: KeyboardEvent) {
    const step =
      e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    e.stopPropagation();
    const n = options.length;
    let i = options.findIndex((o) => o.value === value);
    for (let k = 0; k < n; k++) {
      i = (i + step + n) % n;
      if (!options[i].disabled) break;
    }
    const next = options[i];
    if (!next || next.disabled || next.value === value) return;
    onchange(next.value);
    group?.querySelectorAll<HTMLElement>("button")[i]?.focus();
  }
</script>

<div class="seg" role="radiogroup" aria-label={label} tabindex="-1" onkeydown={key} bind:this={group}>
  {#each options as o (o.value)}
    {@const on = o.value === value}
    <button
      role="radio"
      aria-checked={on}
      tabindex={on ? 0 : -1}
      class:on
      title={o.title}
      disabled={o.disabled}
      onclick={() => onchange(o.value)}
    >
      {@render item(o)}
    </button>
  {/each}
</div>
