<script lang="ts">
  import { dialogFocus, dialogDepth, isTopDialog } from "#lib/dialogFocus.ts";
  import { onMount, type Snippet } from "svelte";
  import { isSubmitKey } from "#lib/dialogKeys.ts";
  import Icon from "../Icon.svelte";

  // The shell every dialog shares: a header bar (icon, title, a dim detail such as the branch or path it's
  // about, the close button), a body that scrolls, and a footer bar (a hint or side action on the left, then
  // Cancel and the main button). Sizes: s for a question or one field, m for most, l for lists and settings.
  let {
    title,
    detail,
    detailMono = false,
    icon,
    size = "m",
    busy = false,
    alert = false,
    onclose,
    children,
    actions,
    footer,
  }: {
    title: string;
    /** What the dialog is about (a branch, a path), shown dim after the title. */
    detail?: string;
    detailMono?: boolean;
    /** An `Icon` name for the header. */
    icon?: string;
    size?: "s" | "m" | "l";
    /** While true, Esc, the backdrop and the close button don't close it. */
    busy?: boolean;
    /** A question that needs an answer (role="alertdialog"). */
    alert?: boolean;
    onclose: () => void;
    children: Snippet;
    /** The footer's buttons: Cancel, then the main one (`primary`, or `danger` when it loses something). */
    actions: Snippet;
    /** The footer's left end: a hint, or one side action. */
    footer?: Snippet;
  } = $props();

  const WIDTHS = { s: 440, m: 560, l: 720 };
  let dialogEl = $state<HTMLDivElement>();
  // Above the dialogs opened before it (a confirm over the dialog that asked it), below menus and tooltips.
  let z = $state(420);
  onMount(() => {
    if (dialogEl) z = 420 + dialogDepth(dialogEl) * 10;
  });
  let footEl = $state<HTMLDivElement>();

  // Only the top dialog answers keys. Escape closes; Enter presses the main (primary or danger) button,
  // if it's enabled.
  function onkey(e: KeyboardEvent) {
    if (!isTopDialog(dialogEl)) return;
    if (e.key === "Escape") {
      if (!busy) onclose();
    } else if (isSubmitKey(e)) {
      const main = footEl?.querySelector<HTMLButtonElement>("button.primary, button.danger");
      if (!main || main.disabled) return;
      e.preventDefault();
      main.click();
    }
  }
</script>

<svelte:window onkeydown={onkey} />

<div
  class="backdrop"
  style:z-index={z}
  role="presentation"
  onmousedown={(e) => e.target === e.currentTarget && !busy && onclose()}
>
  <div
    class="dialog"
    bind:this={dialogEl}
    use:dialogFocus
    role={alert ? "alertdialog" : "dialog"}
    aria-modal="true"
    aria-label={detail ? `${title}: ${detail}` : title}
    style="width:min({WIDTHS[size]}px, 100%)"
  >
    <div class="head toolbar">
      {#if icon}<Icon name={icon} />{/if}
      <span class="title">{title}</span>
      {#if detail}<span class="detail selectable" class:mono={detailMono} title={detail}>{detail}</span>{/if}
      <span class="spacer"></span>
      <button title="Close (Esc)" aria-label="Close" disabled={busy} onclick={onclose}><Icon name="close" /></button>
    </div>
    <div class="body">{@render children()}</div>
    <div class="foot" bind:this={footEl}>
      {#if footer}<div class="foot-start">{@render footer()}</div>{/if}
      <div class="actions">{@render actions()}</div>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: var(--backdrop);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    max-height: 88vh;
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    box-shadow: var(--shadow-pop);
    display: flex;
    flex-direction: column;
    /* Height of text inputs and buttons alike. */
    --control-h: 28px;
  }
  .head {
    border-radius: 9px 9px 0 0;
    padding: 0 6px 0 12px;
  }
  .detail {
    color: var(--fg-dim);
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
    flex-shrink: 10;
  }
  .body {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow-y: auto;
    min-height: 0;
  }
  .foot {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 16px;
    background: var(--bg-pane);
    border-top: 1px solid var(--border-raised);
    border-radius: 0 0 9px 9px;
  }
  .foot-start {
    min-width: 0;
    font-size: 11.5px;
    color: var(--fg-dim);
  }
  .foot-start :global(code) {
    font-family: var(--mono);
    font-size: 11px;
  }
  .actions {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }

  /* Shared form styling for the dialogs that use this shell. */
  .dialog :global(.field) {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .dialog :global(.mono) {
    font-family: var(--mono);
  }
  .dialog :global(.inline) {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .dialog :global(.inline > input) {
    flex: 1;
    min-width: 0;
  }
  .dialog :global(.check) {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
    color: var(--fg);
  }
  .dialog :global(.check input) {
    margin: 0;
    accent-color: var(--accent);
  }
  .dialog :global(.note) {
    font-size: 12px;
    color: var(--fg-dim);
    line-height: 1.45;
    margin: 0;
  }
  .dialog :global(.warn) {
    font-size: 12px;
    padding: 6px 9px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--mod) 14%, transparent);
    color: var(--mod);
    line-height: 1.4;
  }
  /* A bordered box of rows, like a table (Remotes, and the .pick-list below).
     It keeps its height: a long box adds .scrolls and sets a max-height,
     rather than squashing the rest of the dialog. */
  .dialog :global(.list-box) {
    flex: none;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border-control);
    border-radius: 6px;
    overflow: hidden;
  }
  /* Here, not in the dialog's own styles: those are less specific than the
     rule above, so their overflow would lose to its overflow: hidden. */
  .dialog :global(.list-box.scrolls) {
    overflow-y: auto;
  }
  .dialog :global(.list-box > *) {
    border-bottom: 1px solid var(--border-raised);
  }
  .dialog :global(.list-box > :last-child) {
    border-bottom: none;
  }
  /* Its header row, which stays put when the box scrolls. */
  .dialog :global(.list-box > .head) {
    position: sticky;
    top: 0;
    z-index: 1;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--fg-dim);
    background: color-mix(in srgb, var(--fg) 5%, var(--bg-raised));
    border-bottom-color: var(--border-control);
  }
  /* A list of things to tick (repos to add, branches to delete), with
     .list-box: one .check row each, with a .pick-name, a dim .pick-detail
     and .pick-tag tags. */
  .dialog :global(.pick-list) {
    max-height: 320px;
    overflow-y: auto;
  }
  .dialog :global(.pick-list > .check) {
    padding: 5px 9px;
  }
  .dialog :global(.pick-list > .check.off) {
    color: var(--fg-faint);
  }
  /* As a table: a .row.head of column titles, then .check.row rows. Their
     cells go in the columns the list sets in --cols (the first is the
     checkbox); a .pick-cell holds a cell's text, cut short to fit. */
  .dialog :global(.pick-list > .row) {
    display: grid;
    grid-template-columns: var(--cols);
    align-items: center;
    column-gap: 9px;
  }
  .dialog :global(.pick-list > .row.head) {
    padding: 4px 9px;
  }
  .dialog :global(.pick-cell) {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .dialog :global(.pick-cell > :is(.pick-name, .pick-detail)) {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dialog :global(.pick-list > .row .pick-detail) {
    flex: 0 1 auto;
    font-size: 11.5px;
    color: var(--fg-dim);
  }
  .dialog :global(.pick-name) {
    font-weight: 500;
  }
  .dialog :global(.pick-detail) {
    font-size: 11px;
    color: var(--fg-faint);
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dialog :global(.pick-tag) {
    font-size: 10px;
    padding: 0 5px;
    border-radius: 3px;
    background: var(--bg-hover);
  }
  .dialog :global(.danger-text) {
    color: var(--del);
  }
  .dialog :global(.error) {
    margin: 0;
  }
  /* Buttons are as tall as the text inputs, so Browse… lines up with its
     box and the dialog's buttons all match. A Dropdown's button looks like
     a select and keeps its own layout. Main buttons take their fill from
     app.css (button.primary, button.danger). */
  .foot :global(.actions button),
  .dialog :global(.field button:not(.dropdown)) {
    height: var(--control-h);
    justify-content: center;
    padding: 0 12px;
  }
  .foot :global(.actions button:not(.primary, .danger)),
  .dialog :global(.field button:not(.dropdown)) {
    border-color: var(--border-control);
  }
  .dialog :global(.seg-choice) {
    display: flex;
    gap: 6px;
  }
  .dialog :global(.seg-choice label) {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 9px;
    border: 1px solid var(--border-control);
    border-radius: 6px;
    font-size: 12.5px;
    color: var(--fg);
    cursor: pointer;
  }
  .dialog :global(.seg-choice label.on) {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 7%, transparent);
  }
  .dialog :global(.seg-choice input) {
    margin: 0;
    accent-color: var(--accent);
  }
</style>
