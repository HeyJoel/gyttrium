<script lang="ts">
  import { REACTIONS, type ReviewSession } from "#lib/review.svelte.ts";
  import type { Reaction, ReactionContent } from "#lib/types.ts";
  import ContextMenu, { type MenuItem } from "../ContextMenu.svelte";
  import Codicon from "../Codicon.svelte";

  // The reactions to a comment, review or pull request (`subject`, its id), under its text: a chip per
  // kind used, which a click adds your reaction to or takes it back from, then a button to pick one.
  let { session, subject, reactions }: { session: ReviewSession; subject: string; reactions: Reaction[] } = $props();

  let menu = $state<{ x: number; y: number } | null>(null);
  let items = $derived<MenuItem[]>(
    (Object.keys(REACTIONS) as ReactionContent[]).map((content) => {
      const mine = reactions.some((r) => r.content === content && r.mine);
      return {
        label: `${REACTIONS[content].emoji}  ${REACTIONS[content].name}`,
        checked: mine,
        action: () => toggle(content, !mine),
      };
    }),
  );

  const toggle = (content: ReactionContent, on: boolean) => session.react(subject, content, on);

  /** Open the list of reactions to pick from, under the button. */
  function pick(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { x: r.left, y: r.bottom + 2 };
  }

  function label(r: Reaction) {
    const name = REACTIONS[r.content].name;
    const who = r.mine ? (r.count === 1 ? "You" : `You and ${r.count - 1} more`) : `${r.count}`;
    return `${name}: ${who}. ${r.mine ? "Click to take yours back" : "Click to react the same"}`;
  }
</script>

<div class="reactions">
  {#each reactions as r (r.content)}
    <button
      class="reaction"
      class:mine={r.mine}
      aria-pressed={r.mine}
      title={label(r)}
      onclick={() => toggle(r.content, !r.mine)}
    >
      <span class="emoji">{REACTIONS[r.content].emoji}</span>{r.count}
    </button>
  {/each}
  <button class="add" title="Add a reaction" aria-label="Add a reaction" onclick={pick}>
    <Codicon name="reactions" size={14} />
  </button>
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} {items} onclose={() => (menu = null)} />
{/if}

<style>
  .reactions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
  }
  .reaction,
  .add {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 8px;
    border: 1px solid var(--border-control);
    border-radius: 11px;
    background: none;
    color: var(--fg-dim);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }
  .reaction:hover,
  .add:hover {
    color: var(--fg);
    border-color: var(--accent);
  }
  .reaction.mine {
    color: var(--fg);
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 15%, transparent);
  }
  .emoji {
    font-size: 13px;
    line-height: 1;
  }
  .add {
    padding: 0 6px;
  }
</style>
