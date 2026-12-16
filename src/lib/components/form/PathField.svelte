<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLInputAttributes } from "svelte/elements";
  import Field from "./Field.svelte";

  // A folder path: a Field with a text box and Browse… beside it. The dialog decides what Browse does
  // (`onbrowse`: a folder picker, and how its answer fills the box). Other attributes go to the text box.
  let {
    label,
    value = $bindable(""),
    help,
    error = null,
    disabled = false,
    onbrowse,
    ...rest
  }: {
    label: string;
    value?: string;
    help?: string | Snippet;
    error?: string | null;
    disabled?: boolean;
    onbrowse: () => void;
  } & Omit<HTMLInputAttributes, "value" | "disabled"> = $props();
</script>

<Field {label} {help} {error}>
  <div class="row">
    <input
      type="text"
      class="text-field mono"
      aria-label={label}
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
      bind:value
      {disabled}
      {...rest}
    />
    <button {disabled} onclick={onbrowse}>Browse…</button>
  </div>
</Field>

<style>
  .row {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  input {
    flex: 1;
    min-width: 0;
  }
  button {
    flex: none;
    height: var(--control-h, 28px);
    padding: 0 12px;
    justify-content: center;
    border-color: var(--border-control);
  }
</style>
