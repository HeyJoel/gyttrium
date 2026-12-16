<script lang="ts">
  // The title strip's mascot (on by default; Settings › Appearance): an atom, with
  // three electrons on tilted orbits. A click flicks the electrons round.
  // It's drawn in the strip's text colour only, so it suits every strip
  // colour.

  /** The orbits' tilts, and how many laps each electron does per click (whole laps, so it comes to rest where it started). */
  const ORBITS = [
    { tilt: 0, start: 0.6, laps: 1 },
    { tilt: 60, start: 2.4, laps: 2 },
    { tilt: 120, start: 4.4, laps: -1 },
  ];
  const RX = 10.5;
  const RY = 4;

  /** How far each electron has gone round its orbit, in radians. */
  let phase = $state(ORBITS.map(() => 0));
  let frame = 0;
  let nucleus: SVGCircleElement;

  function electron(i: number) {
    const o = ORBITS[i];
    const a = o.start + phase[i];
    const t = (o.tilt * Math.PI) / 180;
    const x = RX * Math.cos(a);
    const y = RY * Math.sin(a);
    return { x: x * Math.cos(t) - y * Math.sin(t), y: x * Math.sin(t) + y * Math.cos(t) };
  }

  function spin() {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    cancelAnimationFrame(frame);
    // Start from wherever a previous click left them, so clicks run on smoothly.
    const from = phase.slice();
    const to = from.map((p, i) => Math.round(p / (2 * Math.PI)) * 2 * Math.PI + ORBITS[i].laps * 2 * Math.PI);
    const began = performance.now();
    const duration = 1300;
    const step = (now: number) => {
      const k = Math.min(1, (now - began) / duration);
      const ease = 1 - Math.pow(1 - k, 3); // a flick: fast, then settling
      phase = from.map((p, i) => p + (to[i] - p) * ease);
      if (k < 1) frame = requestAnimationFrame(step);
      else phase = ORBITS.map(() => 0);
    };
    frame = requestAnimationFrame(step);
    nucleus.animate([{ transform: "scale(1)" }, { transform: "scale(1.6)" }, { transform: "scale(1)" }], {
      duration: 420,
      easing: "ease-out",
    });
  }

  $effect(() => () => cancelAnimationFrame(frame));
</script>

<button class="mascot" aria-label="Mascot" onclick={spin}>
  <svg viewBox="-12 -12 24 24" aria-hidden="true">
    <g fill="none" stroke="currentColor" stroke-width="1.1" opacity="0.55">
      {#each ORBITS as o (o.tilt)}
        <ellipse rx={RX} ry={RY} transform="rotate({o.tilt})" />
      {/each}
    </g>
    <circle bind:this={nucleus} class="nucleus" r="2.2" fill="currentColor" />
    {#each ORBITS as o, i (o.tilt)}
      {@const e = electron(i)}
      <circle cx={e.x} cy={e.y} r="1.6" fill="currentColor" />
    {/each}
  </svg>
</button>

<style>
  .mascot {
    color: var(--fg-dim);
    background: transparent;
  }
  .mascot:hover {
    color: var(--fg);
  }
  .mascot svg {
    width: 20px;
    height: 20px;
    overflow: visible;
  }
  .nucleus {
    transform-box: fill-box;
    transform-origin: center;
  }
</style>
