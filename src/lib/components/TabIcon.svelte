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
  // repo's own icon (a favicon found in it, see Store.repoIcons), falling
  // back to its initials on a neutral tile. Nothing for "none". Like a browser's favicon, it sits closer
  // to the tab's edge than the text would, with a wider gap before the text.
  import type { View } from "#lib/view.svelte.ts";
  import RepoIcon from "./RepoIcon.svelte";

  let { view }: { view: View } = $props();

  let repo = $derived(view.selectedRepo);
  let color = $derived(
    view.icon === "none" || view.icon === "detect"
      ? undefined
      : {
          tile: `var(--tab-${view.icon})`,
          letters: view.icon === "yellow" ? "var(--tab-letters-on-yellow)" : "var(--tab-letters)",
        },
  );
</script>

{#if view.icon === "detect" && repo}
  <span class="tab-icon"><RepoIcon {repo} /></span>
{:else if color && repo}
  <span class="tab-icon"><RepoIcon {repo} {color} /></span>
{:else if color}
  <!-- A coloured tab showing no repo yet: the colour alone. -->
  <span class="tab-icon blank" style:background={color.tile}></span>
{/if}

<style>
  /* Like a browser's favicon, closer to the tab's edge than the text would be, with a wider gap before the text. */
  .tab-icon {
    flex: none;
    display: inline-flex;
    width: 16px;
    height: 16px;
    margin-right: 4px;
  }
  .tab-icon:first-child {
    margin-left: -3px;
  }
  .blank {
    border-radius: 4px;
  }
</style>
