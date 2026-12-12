<script lang="ts">
  let {
    direction = "vertical",
    onresize,
    ondone,
  }: {
    /** vertical = a vertical bar that resizes widths. */
    direction?: "vertical" | "horizontal";
    onresize: (delta: number) => void;
    ondone?: () => void;
  } = $props();

  let last = 0;
  let dragging = $state(false);

  function down(e: PointerEvent) {
    dragging = true;
    last = direction === "vertical" ? e.clientX : e.clientY;
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
    e.preventDefault();
  }
  function move(e: PointerEvent) {
    if (!dragging) return;
    const pos = direction === "vertical" ? e.clientX : e.clientY;
    onresize(pos - last);
    last = pos;
  }
  function up() {
    if (!dragging) return;
    dragging = false;
    ondone?.();
  }
</script>

<div
  class="splitter {direction}"
  class:dragging
  role="separator"
  aria-orientation={direction}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
></div>

<style>
  .splitter {
    flex: none;
    background: var(--divider);
    position: relative;
    z-index: 5;
  }
  .splitter::after {
    content: "";
    position: absolute;
  }
  /* Beside the header bars it's a shade of their colour, not the divider
     colour: the active tab joins the bars, and a dark seam stopping dead under
     it looked cut off. It turns to the divider at the bars' bottom border. */
  .vertical {
    width: var(--seam);
    cursor: col-resize;
    background: linear-gradient(
      color-mix(in srgb, var(--bg-bar) 70%, black) calc(var(--bar-h) - 1px),
      var(--divider) calc(var(--bar-h) - 1px)
    );
  }
  .vertical::after {
    inset: 0 -3px;
  }
  .horizontal {
    height: var(--seam);
    cursor: row-resize;
  }
  .horizontal::after {
    inset: -3px 0;
  }
  .dragging,
  .splitter:hover {
    background: var(--accent);
  }
</style>
