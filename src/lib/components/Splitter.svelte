<script lang="ts">
  let {
    direction = "vertical",
    onresize,
    ondone,
    label,
    value,
    min,
    max,
  }: {
    /** vertical = a vertical bar that resizes widths. */
    direction?: "vertical" | "horizontal";
    onresize: (delta: number) => void;
    ondone?: () => void;
    /** What it resizes, for screen readers ("Sidebar width"). */
    label: string;
    /** The size it sets now, and its limits, for screen readers (in whatever unit the size is). */
    value: number;
    min: number;
    max: number;
  } = $props();

  /** The arrow keys move it this far (px); with Shift, further. */
  const STEP = 16;
  const BIG_STEP = 64;
  function onkeydown(e: KeyboardEvent) {
    const back = direction === "vertical" ? "ArrowLeft" : "ArrowUp";
    const on = direction === "vertical" ? "ArrowRight" : "ArrowDown";
    if (e.key !== back && e.key !== on) return;
    e.preventDefault();
    const step = e.shiftKey ? BIG_STEP : STEP;
    onresize(e.key === on ? step : -step);
    ondone?.();
  }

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

<!-- A focusable separator is a widget in ARIA (it moves with the arrow keys), though Svelte's check counts every
     separator as static. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="splitter {direction}"
  class:dragging
  role="separator"
  tabindex="0"
  aria-label={label}
  aria-orientation={direction}
  aria-valuenow={Math.round(value)}
  aria-valuemin={Math.round(min)}
  aria-valuemax={Math.round(max)}
  {onkeydown}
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
  .splitter:hover,
  .splitter:focus-visible {
    background: var(--accent);
    outline: none;
  }
</style>
