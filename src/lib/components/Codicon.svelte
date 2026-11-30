<script lang="ts" module>
  // VS Code's icon font, shipped with Monaco. Loaded once, wherever a
  // codicon is first used.
  import "#monaco-esm/base/browser/ui/codicons/codicon/codicon.css";

  /** Code points of the codicons we use (from Monaco's codiconsLibrary). */
  export const CODICONS = {
    arrowUp: 0xeaa1,
    arrowDown: 0xea9a,
    whitespace: 0xeb7d,
    map: 0xec05,
    mapFilled: 0xec06,
    diffSideBySide: 0xeae1,
    diffSingle: 0xec22,
    compareChanges: 0xeafd,
    collapseAll: 0xeac5,
  } as const;
</script>

<script lang="ts">
  let { name, size = 16 }: { name: keyof typeof CODICONS; size?: number } = $props();
</script>

<span class="codicon-glyph" style="font-size:{size}px" aria-hidden="true">{String.fromCodePoint(CODICONS[name])}</span>

<style>
  .codicon-glyph {
    font-family: codicon;
    line-height: 1;
    display: inline-flex;
    font-style: normal;
    -webkit-font-smoothing: antialiased;
  }
</style>
