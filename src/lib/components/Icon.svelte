<script lang="ts">
  // Small inline icon set (stroke icons, 16px grid).
  const paths: Record<string, string> = {
    plus: "M8 3v10M3 8h10",
    refresh: "M13 8a5 5 0 1 1-1.5-3.6M13 3v3h-3",
    chevron: "M6 4l4 4-4 4",
    close: "M4 4l8 8M12 4l-8 8",
    branch: "M5 3v10M5 13a1.5 1.5 0 1 0 0-.01M11 3a1.5 1.5 0 1 0 0 .01M11 4.5c0 3-6 2-6 5",
    folder: "M2 4.5h4l1.5 1.5H14v6.5H2z",
    repo: "M4 2.5h8v11H4zM4 11h8M6.5 5h3",
    up: "M4 10l4-4 4 4",
    down: "M4 6l4 4 4-4",
    split: "M2.5 3h11v10h-11zM8 3v10",
    inline: "M2.5 3h11v10h-11zM2.5 8h11",
    whitespace: "M3 11h10M3 11V9M13 11V9",
    fold: "M4 6l4-3 4 3M4 10l4 3 4-3",
  };
  let { name, size = 14 }: { name: keyof typeof paths | string; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor"
  stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={paths[name]} />
</svg>
