<script lang="ts" module>
  import type { Rich } from "#lib/richText.ts";

  export interface Choice<T extends string> {
    value: T;
    title: string;
    /** A line or two saying what the choice does; names in it can show as code (lib/richText.ts). */
    detail?: Rich;
    /** Shown in red when picked (e.g. a reset that discards work). */
    danger?: boolean;
    /** Why it can't be picked: listed dimmed with this as its detail, rather than left out. */
    disabled?: string;
  }

  let uid = 0;
</script>

<script lang="ts" generics="T extends string">
  import RichText from "./RichText.svelte";

  // A short list of options to pick one of, each explained in place: a radio
  // group drawn as boxes, the picked one outlined. For a few choices that
  // need explaining; a plain list of names is a Dropdown.
  let {
    choices,
    value = $bindable(),
    label,
  }: {
    choices: Choice<T>[];
    value: T;
    /** The group's accessible name. */
    label: string;
  } = $props();

  const name = `choice-${++uid}`;
</script>

<div class="choices" role="radiogroup" aria-label={label}>
  {#each choices as c (c.value)}
    <label class="choice" class:on={value === c.value} class:danger={c.danger} class:disabled={!!c.disabled}>
      <input
        type="radio"
        {name}
        value={c.value}
        checked={value === c.value}
        disabled={!!c.disabled}
        onchange={() => (value = c.value)}
      />
      <span>
        <span class="title">{c.title}</span>
        {#if c.disabled}<span class="detail">{c.disabled}</span>
        {:else if c.detail}<span class="detail"><RichText text={c.detail} /></span>{/if}
      </span>
    </label>
  {/each}
</div>

<style>
  .choices {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .choice {
    display: flex;
    gap: 9px;
    align-items: flex-start;
    padding: 8px 10px;
    border: 1px solid var(--border-control);
    border-radius: 7px;
    cursor: pointer;
  }
  .choice.disabled {
    cursor: default;
    opacity: 0.6;
  }
  .choice.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 7%, transparent);
  }
  .choice.danger.on {
    border-color: var(--del);
    background: color-mix(in srgb, var(--del) 7%, transparent);
  }
  .choice input {
    margin: 2px 0 0;
    accent-color: var(--accent);
  }
  .choice.danger input {
    accent-color: var(--del);
  }
  .choice > span {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title {
    font-weight: 600;
    font-size: 12.5px;
  }
  .detail {
    font-size: 12px;
    color: var(--fg-dim);
    line-height: 1.4;
  }
</style>
