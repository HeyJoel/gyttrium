<script lang="ts">
  // Small inline icon set (stroke icons, 16px grid).
  const paths: Record<string, string> = {
    plus: "M8 3v10M3 8h10",
    refresh: "M13 8a5 5 0 1 1-1.5-3.6M13 3v3h-3",
    chevron: "M6 4l4 4-4 4",
    close: "M4 4l8 8M12 4l-8 8",
    check: "M3.5 8.5l3 3 6-7",
    branch: "M5 3v10M5 13a1.5 1.5 0 1 0 0-.01M11 3a1.5 1.5 0 1 0 0 .01M11 4.5c0 3-6 2-6 5",
    folder: "M2 4.5h4l1.5 1.5H14v6.5H2z",
    repo: "M4 2.5h8v11H4zM4 11h8M6.5 5h3",
    up: "M4 10l4-4 4 4",
    down: "M4 6l4 4 4-4",
    split: "M2.5 3h11v10h-11zM8 3v10",
    inline: "M2.5 3h11v10h-11zM2.5 8h11",
    whitespace: "M3 11h10M3 11V9M13 11V9",
    fold: "M4 6l4-3 4 3M4 10l4 3 4-3",
    sidebar: "M2.5 3h11v10h-11zM6 3v10",
    menu: "M3 4.5h10M3 8h10M3 11.5h10",
    pin: "M6 2.5h4M6.7 2.5l-.4 4L4.5 8.5h7L9.7 6.5l-.4-4M8 8.5V14",
    clock: "M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12zM8 5v3l2 1.5",
    file: "M4 2h5l3 3v9H4zM9 2v3h3",
    flask: "M6 2h4M7 2v4.5L3.6 12.6A1 1 0 0 0 4.5 14h7a1 1 0 0 0 .9-1.4L9 6.5V2M5 10.5h6",
    keyboard: "M2 4.5h12v7H2zM4.5 7h0M7 7h0M9.5 7h0M12 7h0M5 9.5h6",
    eye: "M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8zM8 10a2 2 0 1 0 0-4 2 2 0 0 0 0 4z",
    terminal: "M2.5 3h11v10h-11zM5 6.5l2 1.5-2 1.5M8.5 10H11",
    timeline:
      "M8 1.3a1.7 1.7 0 1 0 0 3.4a1.7 1.7 0 1 0 0-3.4zM8 4.7v1.6M8 6.3a1.7 1.7 0 1 0 0 3.4a1.7 1.7 0 1 0 0-3.4zM8 9.7v1.6M8 11.3a1.7 1.7 0 1 0 0 3.4a1.7 1.7 0 1 0 0-3.4z",
    download: "M8 2.5v8M4.5 7L8 10.5 11.5 7M3 13.5h10",
    upload: "M8 13.5v-8M4.5 9L8 5.5 11.5 9M3 2.5h10",
    sliders: "M3 4.5h6M12 4.5h1M3 11.5h1M7 11.5h6M10.5 3v3M5.5 10v3",
    search: "M7 12A5 5 0 1 0 7 2a5 5 0 0 0 0 10zM10.5 10.5L14 14",
    tree: "M3 3h4M3 3v10M5 8h4M5 13h4M3 8h2M3 13h2M11 3h2M11 8h2M11 13h2",
    list: "M3 4h10M3 8h10M3 12h10",
    folderOpen: "M2 4.5h4l1.5 1.5H13v1.5M2 4.5v8h10.5l1.5-5H4.5L3 12.5",
    home: "M2.5 7.5L8 3l5.5 4.5M4 6.5V13h8V6.5M6.5 13V9.5h3V13",
  };
  let { name, size = 14 }: { name: keyof typeof paths | string; size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 16 16"
  fill="none"
  stroke="currentColor"
  stroke-width="1.4"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={paths[name]} />
</svg>
