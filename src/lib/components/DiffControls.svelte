<script lang="ts">
  import { isProse, store, type DiffLayout } from "#lib/store.svelte.ts";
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

  const LAYOUTS: { value: DiffLayout; icon: "diffSideBySide" | "diffSingle" | "file"; title: string }[] = [
    { value: "split", icon: "diffSideBySide", title: "Side by side diff" },
    { value: "inline", icon: "diffSingle", title: "Inline diff" },
    { value: "file", icon: "file", title: "Whole file" },
  ];
  let fileView = $derived(store.diffOptions.layout === "file");

  // The layout buttons are a radio group: arrow keys move the choice, as in any segmented control.
  function layoutKey(e: KeyboardEvent) {
    const step =
      e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    e.stopPropagation();
    const i = LAYOUTS.findIndex((l) => l.value === store.diffOptions.layout);
    const next = LAYOUTS[(i + step + LAYOUTS.length) % LAYOUTS.length];
    store.setDiffOption("layout", next.value);
    (e.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-layout="${next.value}"]`)?.focus();
  }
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
<div class="seg" role="radiogroup" aria-label="Diff layout" tabindex="-1" onkeydown={layoutKey}>
  {#each LAYOUTS as l}
    {@const on = store.diffOptions.layout === l.value}
    <button
      role="radio"
      aria-checked={on}
      tabindex={on ? 0 : -1}
      data-layout={l.value}
      class:on
      title={l.title}
      onclick={() => store.setDiffOption("layout", l.value)}
    >
      <Codicon name={l.icon} />
    </button>
  {/each}
</div>
