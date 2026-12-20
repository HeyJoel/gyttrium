<script lang="ts">
  // A repo's icon: its own (a favicon found in it, see Store.repoIcons), else its initials on a neutral tile, or
  // with `color`, its initials on that colour. Nothing while its own is still being looked for. Tabs (TabIcon) and
  // Go to show it.
  import { store } from "#lib/store.svelte.ts";
  import { initials } from "./TabIcon.svelte";

  let {
    repo,
    color,
  }: {
    repo: string;
    /** Initials on this colour (CSS values for the tile and the letters), rather than the repo's own icon. */
    color?: { tile: string; letters: string };
  } = $props();

  // undefined while it's still being looked for, null if there's none.
  let detected = $derived(color ? null : store.repoIcons.known(repo));
</script>

{#if detected}
  <img class="repo-icon" src={detected} alt="" draggable="false" />
{:else if detected === null}
  <span class="repo-icon letters" style:background={color?.tile} style:color={color?.letters}>
    {initials(store.repoName(repo))}
  </span>
{/if}

<style>
  .repo-icon {
    flex: none;
    width: 16px;
    height: 16px;
  }
  img.repo-icon {
    object-fit: contain;
  }
  /* Initials on a small tile: neutral unless given a colour. */
  .letters {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    background: color-mix(in srgb, var(--fg) 20%, transparent);
    color: var(--fg);
    font-size: 8.5px;
    font-weight: 700;
    letter-spacing: -0.2px;
    line-height: 1;
  }
</style>
