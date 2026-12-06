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
  .vertical {
    width: var(--seam);
    cursor: col-resize;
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
