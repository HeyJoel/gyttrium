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
    file: 0xea7b,
    compareChanges: 0xeafd,
    collapseAll: 0xeac5,
    wordWrap: 0xeb80,
    linkExternal: 0xeb14,
    markdown: 0xeb1d,
    edit: 0xea73,
    trash: 0xea81,
    discard: 0xeae2,
    openPreview: 0xeb28,
    chevronRight: 0xeab6,
    comment: 0xea6b,
    reactions: 0xeb35,
    cloud: 0xebaa,
    tag: 0xea66,
    commentDiscussion: 0xeac7,
    eyeClosed: 0xeae7,
    commentDraft: 0xec0e,
    fold: 0xeaf5,
    unfold: 0xeb73,
    // File kinds (lib/fileKinds.ts).
    fileCode: 0xeae9,
    fileText: 0xec5e,
    fileMedia: 0xeaea,
    fileZip: 0xeaef,
    filePdf: 0xeaeb,
    fileBinary: 0xeae8,
    json: 0xeb0f,
    gear: 0xeaf8,
    terminal: 0xea85,
    table: 0xebb7,
    database: 0xeace,
    key: 0xeb11,
    lock: 0xea75,
    law: 0xeb12,
    textSize: 0xeb69,
    sourceControl: 0xea68,
  } as const;
</script>

<script lang="ts">
  let { name, size }: { name: keyof typeof CODICONS; size?: number } = $props();
</script>

<span class="codicon-glyph" style:font-size={size ? `${size}px` : null} aria-hidden="true">
  {String.fromCodePoint(CODICONS[name])}
</span>

<style>
  /* 16px unless a size is given; header buttons make it 15px (app.css). */
  .codicon-glyph {
    font-size: 16px;
    font-family: codicon;
    line-height: 1;
    display: inline-flex;
    font-style: normal;
    -webkit-font-smoothing: antialiased;
  }
</style>
