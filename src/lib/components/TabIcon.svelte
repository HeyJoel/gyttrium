<script lang="ts" module>
  /**
   * Up to two letters for a repo without an icon of its own: the first
   * letters of its first two words ("astro-tutorial-blog" → "AT",
   * "VehicleTaxonomy.Azure" → "VT"), or a single word's first two ("Co").
   */
  export function initials(name: string) {
    const words = name
      .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
      .split(/[\s._-]+/)
      .filter(Boolean);
    if (words.length >= 2) return (words[0][0] + words[1][0]).toUpperCase();
    const w = words[0] ?? name;
    return w.slice(0, 1).toUpperCase() + w.slice(1, 2).toLowerCase();
  }
</script>

<script lang="ts">
  // A tab's icon: the repo's initials on the colour chosen for it, or the
  // repo's own icon (a favicon found in it, see Store.loadRepoIcon), falling
  // back to its initials on a neutral tile. Nothing for "none". Like a browser's favicon, it sits closer
  // to the tab's edge than the text would, with a wider gap before the text.
  import { store } from "#lib/store.svelte.ts";
  import type { View } from "#lib/view.svelte.ts";

  let { view }: { view: View } = $props();

  let repo = $derived(view.icon === "detect" ? view.selectedRepo : null);
  // undefined while it's still being looked for, null if there's none.
  let detected = $derived(repo ? store.repoIcons[repo] : undefined);
</script>

{#if repo && detected}
  <img class="tab-icon" src={detected} alt="" draggable="false" />
{:else if repo && detected === null}
  <span class="tab-icon letters">{initials(store.repoName(repo))}</span>
{:else if view.icon !== "none" && view.icon !== "detect"}
  <!-- Yellow is too light for white letters. -->
  <span
    class="tab-icon letters colored"
    style:--c={`var(--tab-${view.icon})`}
    style:color={view.icon === "yellow" ? "#1f2328" : "#fff"}
  >
    {view.selectedRepo ? initials(store.repoName(view.selectedRepo)) : ""}
  </span>
{/if}

<style>
  .tab-icon {
    flex: none;
    width: 16px;
    height: 16px;
    margin-right: 4px;
  }
  .tab-icon:first-child {
    margin-left: -3px;
  }
  img.tab-icon {
    object-fit: contain;
  }
  /* Initials on a small tile: neutral when the repo has no icon of its
     own, or in the tab's colour (.colored). */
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
  /* A colour: the initials on it. */
  .letters.colored {
    background: var(--c);
  }
</style>
