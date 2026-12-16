<script lang="ts">
  import type { Snippet } from "svelte";

  // A labelled control in a dialog: the label (marked if optional), the control, then one line of help, or the
  // field's own error in its place. The control keeps its own aria-label.
  let {
    label,
    optional = false,
    help,
    error = null,
    children,
  }: {
    label: string | Snippet;
    optional?: boolean;
    help?: string | Snippet;
    /** What's wrong with the value, shown in place of the help. */
    error?: string | null;
    children: Snippet;
  } = $props();
</script>

<div class="field">
  <span class="label">
    {#if typeof label === "string"}{label}{:else}{@render label()}{/if}
    {#if optional}<span class="optional">optional</span>{/if}
  </span>
  {@render children()}
  {#if error}
    <span class="msg bad">{error}</span>
  {:else if help}
    <span class="msg">
      {#if typeof help === "string"}{help}{:else}{@render help()}{/if}
    </span>
  {/if}
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }
  .label {
    font-size: 12px;
    font-weight: 500;
    color: var(--fg);
  }
  .optional {
    margin-left: 4px;
    font-weight: 400;
    color: var(--fg-dim);
  }
  .msg {
    font-size: 11.5px;
    line-height: 1.4;
    color: var(--fg-dim);
    overflow-wrap: anywhere;
  }
  /* A help snippet with nothing to say just now. */
  .msg:empty {
    display: none;
  }
  .msg.bad {
    color: var(--del);
  }
</style>
