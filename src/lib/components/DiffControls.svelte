<script lang="ts">
  import { isProse, store, type DiffLayout } from "#lib/store.svelte.ts";
  import Codicon from "./Codicon.svelte";
  import SegChoice from "./SegChoice.svelte";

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

  const LAYOUTS: { value: DiffLayout; icon: "diffSideBySide" | "diffSingle" | "file"; title: string }[] = [
    { value: "split", icon: "diffSideBySide", title: "Side by side diff" },
    { value: "inline", icon: "diffSingle", title: "Inline diff" },
    { value: "file", icon: "file", title: "Whole file" },
  ];
  let fileView = $derived(store.diffOptions.layout === "file");
</script>

<button title="Previous change (Shift+F7)" disabled={!showText} onclick={() => view?.navigate("previous")}>
  <Codicon name="arrowUp" />
</button>
<button title="Next change (F7)" disabled={!showText} onclick={() => view?.navigate("next")}>
  <Codicon name="arrowDown" />
</button>
<span class="sep" role="separator"></span>
<button
  class:on={store.diffOptions.hideUnchanged && !fileView}
  disabled={fileView}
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
<SegChoice
  label="Diff layout"
  options={LAYOUTS}
  value={store.diffOptions.layout}
  onchange={(v) => store.setDiffOption("layout", v)}
>
  {#snippet item(l)}
    <Codicon name={l.icon} />
  {/snippet}
</SegChoice>
