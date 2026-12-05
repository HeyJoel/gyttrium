<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  // The search row under a pane header (History, Files, Changes and the
  // sidebar): an optional leading control, a filter box, an optional match
  // count, then the pane's view controls on the right.
  let {
    value = $bindable(""),
    placeholder,
    note = null,
    input = $bindable(),
    oninput,
    onkeydown,
    lead,
    children,
  }: {
    value?: string;
    placeholder: string;
    /** Shown after the box, e.g. how many items match. */
    note?: string | null;
    input?: HTMLInputElement;
    oninput?: () => void;
    /** Keys other than Escape (which clears the filter). */
    onkeydown?: (e: KeyboardEvent) => void;
    /** A control before the box, e.g. the Changes list's select-all checkbox. */
    lead?: Snippet;
    /** Controls shown at the right end, e.g. the History/Files toggle. */
    children?: Snippet;
  } = $props();
</script>

<div class="filterbar">
  {@render lead?.()}
  <label class="filter">
    <Icon name="search" size={13} />
    <input
      autocapitalize="off"
      autocorrect="off"
      bind:this={input}
      bind:value
      {placeholder}
      spellcheck="false"
      autocomplete="off"
      {oninput}
      onkeydown={(e) => {
        if (e.key === "Escape") {
          value = "";
          input?.blur();
        } else onkeydown?.(e);
      }}
    />
    {#if value}
      <button class="clear" title="Clear filter (Esc)" onclick={() => (value = "")}>
        <Icon name="close" size={11} />
      </button>
    {/if}
  </label>
  {#if note}<span class="match">{note}</span>{/if}
  {#if children}<div class="controls">{@render children()}</div>{/if}
</div>

<style>
  .filterbar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    border-bottom: 1px solid var(--border);
  }
  .filter {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 4px 0 7px;
    border: 1px solid var(--border-control);
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--fg-faint);
  }
  .filter:focus-within {
    border-color: var(--accent);
  }
  .filter input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--fg);
    font: inherit;
    font-size: 12.5px;
    user-select: text;
    -webkit-user-select: text;
  }
  .clear {
    padding: 2px;
    color: var(--fg-dim);
  }
  .match {
    color: var(--fg-dim);
    font-size: 11.5px;
    white-space: nowrap;
  }
  /* The view controls match the filter box's height. */
  .controls {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  /* Direct children only: popovers inside (e.g. Display options) keep their own. */
  .controls > :global(.seg),
  .controls :global(button.bar-button) {
    height: 24px;
    min-width: 24px;
    justify-content: center;
    flex: none;
  }
  .controls > :global(.seg) {
    align-items: stretch;
  }
  .controls :global(button.bar-button) {
    padding: 0 5px;
  }
  .controls > :global(.seg svg),
  .controls :global(button.bar-button > svg) {
    width: 14px;
    height: 14px;
  }
  .controls :global(button.bar-button .codicon-glyph) {
    font-size: 14px;
  }
</style>
