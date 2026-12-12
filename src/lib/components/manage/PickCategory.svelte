<script lang="ts">
  import type { Snippet } from "svelte";

  // One category of things to tick in a clean-up dialog (branches,
  // worktrees): a checkbox for the whole category with its title and count,
  // a note saying what's in it, and its rows (a .pick-list) on demand.
  let {
    title,
    note,
    total,
    count,
    picked,
    noun,
    busy = false,
    onset,
    children,
  }: {
    title: string;
    note: string;
    /** Everything in the category, tickable or not. */
    total: number;
    /** How many can be ticked. */
    count: number;
    /** How many are ticked. */
    picked: number;
    /** What the rows are, singular and plural: ["branch", "branches"]. */
    noun: [string, string];
    busy?: boolean;
    onset: (on: boolean) => void;
    /** The rows, shown when opened. */
    children: Snippet;
  } = $props();

  let open = $state(false);
</script>

<div class="category">
  <label class="check">
    <input
      type="checkbox"
      disabled={!count || busy}
      checked={count > 0 && picked === count}
      indeterminate={picked > 0 && picked < count}
      onchange={(e) => onset(e.currentTarget.checked)}
    />
    <b>{title}</b>
    <span class="count">{count && picked && picked < count ? `${picked} of ${count}` : count}</span>
  </label>
  <p class="note">{note}</p>
  {#if open && total}{@render children()}{/if}
  {#if total}
    <button class="linkish" onclick={() => (open = !open)}>
      {open ? `Hide ${noun[1]}` : total === 1 ? `Show the ${noun[0]}` : `Show ${total} ${noun[1]}`}
    </button>
  {/if}
</div>

<style>
  .category {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .count {
    color: var(--fg-dim);
    font-variant-numeric: tabular-nums;
  }
  .note {
    padding-left: 20px;
  }
  .linkish {
    align-self: flex-start;
    margin-left: 20px;
    height: auto;
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font-size: 12px;
  }
  .linkish:hover {
    text-decoration: underline;
  }
  .category :global(.pick-list) {
    margin-left: 20px;
  }
</style>
