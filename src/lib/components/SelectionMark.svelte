<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import { SINCE, WORKTREE } from "#lib/types.ts";

  // The History list's mark for what's selected, drawn the same way and in the
  // same colours: the asterisk for "all changes since", the orange ring
  // for uncommitted changes, a dot (ring for a merge) for one commit, and two
  // joined dots for several.
  let mark = $derived.by((): { shape: "since" | "worktree" | "many" | "merge" | "dot" | "none"; color: string } => {
    const sel = store.view.selection;
    if (sel.length === 1 && sel[0] === SINCE) return { shape: "since", color: "var(--accent)" };
    if (sel.length === 1 && sel[0] === WORKTREE) return { shape: "worktree", color: "var(--mod)" };
    const commits = sel.flatMap((id) => {
      const r = store.view.rows.find((r) => r.id === id);
      return r?.kind === "commit" ? [r] : [];
    });
    // Older commits on the base branch are drawn faint in the list.
    const color = commits.length && commits.every((r) => r.section === "base") ? "var(--fg-faint)" : "var(--accent)";
    if (sel.length > 1) return { shape: "many", color };
    if (commits.length === 1) return { shape: commits[0].commit.parents.length > 1 ? "merge" : "dot", color };
    // A commit the history search is hiding.
    if (sel.length === 1) return { shape: "dot", color: "var(--accent)" };
    return { shape: "none", color: "var(--fg-faint)" };
  });
  let title = $derived(
    {
      since: `All changes since ${store.view.baseName}${store.view.dirtyCount ? ", including uncommitted ones" : ""}`,
      worktree: "Uncommitted changes",
      many: `${store.view.selection.length} selected`,
      merge: "One merge commit",
      dot: "One commit",
      none: "Changes",
    }[mark.shape],
  );
</script>

<span class="mark" {title}>
  <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
    {#if mark.shape === "since"}
      <g stroke={mark.color} stroke-width="1.6" stroke-linecap="round">
        <line x1="8" y1="3.5" x2="8" y2="12.5" />
        <line x1="4.1" y1="5.75" x2="11.9" y2="10.25" />
        <line x1="4.1" y1="10.25" x2="11.9" y2="5.75" />
      </g>
    {:else if mark.shape === "worktree"}
      <circle cx="8" cy="8" r="4" fill="none" stroke={mark.color} stroke-width="2" />
    {:else if mark.shape === "many"}
      <line x1="8" y1="4" x2="8" y2="12" stroke={mark.color} stroke-width="1.5" />
      <circle cx="8" cy="3.5" r="3" fill={mark.color} />
      <circle cx="8" cy="12.5" r="3" fill={mark.color} />
    {:else if mark.shape === "merge"}
      <circle cx="8" cy="8" r="3.5" fill="none" stroke={mark.color} stroke-width="2" />
    {:else if mark.shape === "dot"}
      <circle cx="8" cy="8" r="4" fill={mark.color} />
    {:else}
      <circle cx="8" cy="8" r="3.5" fill="none" stroke={mark.color} stroke-width="1.5" />
    {/if}
  </svg>
</span>

<style>
  .mark {
    display: inline-flex;
    flex: none;
  }
</style>
