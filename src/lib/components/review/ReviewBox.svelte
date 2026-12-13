<script lang="ts">
  import { onMount } from "svelte";
  import { isSubmitKey } from "#lib/dialogKeys.ts";
  import { mod } from "#lib/shortcuts.ts";

  // A box to write a reply or comment in, a few lines tall, with its send
  // button (and Cancel, given `oncancel`) under it. ⌘/Ctrl+Enter sends; Esc
  // cancels, or leaves the box. The text is a draft the caller keeps (so it
  // outlives the box).
  let {
    value,
    oninput,
    onsend,
    oncancel,
    placeholder,
    label,
    sending = false,
    always = false,
    disabled = false,
    autofocus = false,
  }: {
    value: string;
    oninput: (text: string) => void;
    onsend: () => void;
    /** Close the box (a reply box opened from its button). */
    oncancel?: () => void;
    placeholder: string;
    /** The send button's label. */
    label: string;
    sending?: boolean;
    /** The button can be pressed with nothing written (sending without text, like a review's summary). */
    always?: boolean;
    /** The button can't be pressed (there's nothing to send). */
    disabled?: boolean;
    autofocus?: boolean;
  } = $props();

  let field = $state<HTMLTextAreaElement | null>(null);
  onMount(() => {
    if (autofocus) requestAnimationFrame(() => field?.focus({ preventScroll: true }));
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      e.preventDefault();
      if (oncancel) oncancel();
      else (e.currentTarget as HTMLElement).blur();
    } else if (isSubmitKey(e)) {
      e.preventDefault();
      if (!disabled && (always || value.trim())) onsend();
    }
  }
</script>

<div class="box">
  <textarea
    bind:this={field}
    class="text-field"
    {placeholder}
    aria-label={placeholder.replace(/…$/, "")}
    autocapitalize="off"
    autocorrect="off"
    spellcheck="true"
    {value}
    oninput={(e) => oninput(e.currentTarget.value)}
    {onkeydown}
    disabled={sending}></textarea>
  <div class="actions">
    {#if oncancel}<button onclick={oncancel} disabled={sending}>Cancel</button>{/if}
    <button
      class="primary"
      onclick={onsend}
      disabled={sending || disabled || (!always && !value.trim())}
      title="{label} ({mod}Enter)"
    >
      {sending ? "Sending…" : label}
    </button>
  </div>
</div>

<style>
  .box {
    padding: 8px 12px 10px;
  }
  /* About four lines: a text-field's line is 1.5 × 12.5px, plus its padding. */
  textarea {
    display: block;
    width: 100%;
    box-sizing: border-box;
    height: calc(4 * 1.5em + 14px);
    min-height: calc(2 * 1.5em + 14px);
    resize: vertical;
    font-size: 12.5px;
    font-family: var(--sans);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 8px;
  }
  button {
    height: 26px;
    padding: 0 12px;
    border-color: var(--border-control);
  }
  button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: white;
  }
</style>
