<script lang="ts">
  import { isProse, store } from "#lib/store.svelte.ts";
  import Codicon from "./Codicon.svelte";

  // A diff header's controls, shared by the Diff pane and the History dialog:
  // previous/next change, then the diff options (saved app-wide).
  let {
    view,
    showText,
    wrapPath,
  }: {
    /** The DiffView to move through. */
    view: { navigate: (dir: "previous" | "next") => void } | null;
    /** Whether a text diff is showing; navigating and wrapping need one. */
    showText: boolean;
    /** The open file's path, which decides whether it wraps (prose or code). */
    wrapPath: string;
  } = $props();
</script>

<button title="Previous change (Shift+F7)" disabled={!showText} onclick={() => view?.navigate("previous")}>
  <Codicon name="arrowUp" />
</button>
<button title="Next change (F7)" disabled={!showText} onclick={() => view?.navigate("next")}>
  <Codicon name="arrowDown" />
</button>
<span class="sep"></span>
<button
  class:on={store.diffOptions.hideUnchanged}
  title="Collapse unchanged regions"
  onclick={() => store.setDiffOption("hideUnchanged", !store.diffOptions.hideUnchanged)}
>
  <Codicon name={store.diffOptions.hideUnchanged ? "mapFilled" : "map"} />
</button>
<button
  class:on={wrapPath && store.wrapsLines(wrapPath)}
  disabled={!showText || !wrapPath}
  title={wrapPath && isProse(wrapPath)
    ? "Wrap long lines (prose files: Markdown, text)"
    : "Wrap long lines (code files)"}
  onclick={() => wrapPath && store.toggleWrap(wrapPath)}
>
  <Codicon name="wordWrap" />
</button>
<button
  class:on={store.diffOptions.ignoreWhitespace}
  title="Ignore leading/trailing whitespace"
  onclick={() => store.setDiffOption("ignoreWhitespace", !store.diffOptions.ignoreWhitespace)}
>
  <Codicon name="whitespace" />
</button>
<!-- One control: clicking anywhere switches between the two layouts. -->
<button
  class="seg"
  title={store.diffOptions.sideBySide ? "Side by side — click for inline" : "Inline — click for side by side"}
  onclick={() => store.setDiffOption("sideBySide", !store.diffOptions.sideBySide)}
>
  <span class:on={store.diffOptions.sideBySide}><Codicon name="diffSideBySide" /></span>
  <span class:on={!store.diffOptions.sideBySide}><Codicon name="diffSingle" /></span>
</button>

<style>
  .sep {
    flex: none;
    width: 1px;
    height: 18px;
    background: var(--border);
    margin: 0 2px;
  }
</style>
