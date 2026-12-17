<script lang="ts">
  import { blameLine, type DiffBlame } from "#lib/lineBlame.ts";
  import type { Commit } from "#lib/types.ts";
  import type { LineHover } from "./DiffView.svelte";
  import CommitTooltip from "./CommitTooltip.svelte";

  // Who last changed the line whose number the pointer rests on in a diff (`DiffView`'s `onLineHover`):
  // the commit's hover card, as in the history. The side's blame is looked up on the first such hover.

  let { hover, blame, worktree }: { hover: LineHover | null; blame: DiffBlame | null; worktree: string } = $props();

  /** Before the blame comes, a moment's wait (most come at once), then a note that it's on its way. */
  const LOADING_MS = 250;

  let card = $state.raw<{ h: LineHover; commit: Commit | null; note?: string; kicker?: string } | null>(null);

  $effect(() => {
    const h = hover;
    const b = blame;
    if (!h || !b) return void (card = null);
    const kicker = h.side === "original" ? `Old line ${h.line}` : `Line ${h.line}`;
    const src = b[h.side];
    if (!src) {
      card = b.untracked && h.side === "modified" ? { h, commit: null, note: `${kicker}: not committed yet` } : null;
      return;
    }
    // The card for the line before stays until this one's is ready (at once, once the side's blame is in).
    let live = true;
    const loading = setTimeout(
      () => (card = { h, commit: null, note: "Finding who last changed this line…" }),
      LOADING_MS,
    );
    blameLine(src, h.line)
      .then((c) => {
        if (!live) return;
        if (!c) card = { h, commit: null, note: "No blame for this version of the file" };
        else if (c.uncommitted) card = { h, commit: null, note: `${kicker}: not committed yet` };
        else if (h.side === "modified" && c.sha === b.target)
          card = { h, commit: null, note: `${kicker}: changed in this commit` };
        else
          card = {
            h,
            commit: {
              sha: c.sha,
              parents: [],
              author: c.author,
              email: c.email,
              time: c.time,
              refs: [],
              subject: c.summary,
            },
            kicker: `${kicker} last changed by`,
          };
      })
      .catch((e) => live && (card = { h, commit: null, note: `No blame: ${String(e)}` }))
      .finally(() => clearTimeout(loading));
    return () => {
      live = false;
      clearTimeout(loading);
    };
  });
</script>

{#if card}
  <CommitTooltip
    commit={card.commit}
    {worktree}
    x={card.h.x}
    y={card.h.y}
    kicker={card.kicker}
    note={card.note}
    byline
  />
{/if}
