<script lang="ts">
  import { api } from "#lib/api.ts";
  import type { ImagePair } from "#lib/types.ts";

  let {
    worktree,
    base,
    target,
    path,
    oldPath,
  }: { worktree: string; base: string; target: string; path: string; oldPath: string | null } = $props();

  let pair = $state.raw<ImagePair | null>(null);
  let error = $state<string | null>(null);
  let mode = $state<"side" | "overlay">("side");
  let fade = $state(50);
  let dims = $state<{ before?: string; after?: string }>({});

  $effect(() => {
    const args = [worktree, base, target, path, oldPath] as const;
    pair = null;
    error = null;
    dims = {};
    api
      .getImagePair(...args)
      .then((p) => (pair = p))
      .catch((e) => (error = String(e)));
  });

  const kb = (n: number) => (n < 1024 ? `${n} B` : `${(n / 1024).toFixed(1)} KB`);
  const onLoad = (side: "before" | "after") => (e: Event) => {
    const img = e.currentTarget as HTMLImageElement;
    dims = { ...dims, [side]: `${img.naturalWidth}×${img.naturalHeight}` };
  };
  let both = $derived(!!pair?.original.dataUrl && !!pair?.modified.dataUrl);
</script>

<div class="imgdiff">
  <div class="bar">
    {#if both}
      <button
        class="seg"
        title="Side by side, or overlaid with a fade slider"
        onclick={() => (mode = mode === "side" ? "overlay" : "side")}
      >
        <span class:on={mode === "side"}>Side by side</span>
        <span class:on={mode === "overlay"}>Overlay</span>
      </button>
      {#if mode === "overlay"}
        <label class="fade">Before<input type="range" min="0" max="100" bind:value={fade} />After</label>
      {/if}
    {/if}
  </div>

  {#if error}
    <div class="error">{error}</div>
  {:else if !pair}
    <div class="empty">Loading images…</div>
  {:else if mode === "overlay" && both}
    <div class="stage overlay checker">
      <img src={pair.original.dataUrl} alt="Before" onload={onLoad("before")} />
      <img src={pair.modified.dataUrl} alt="After" style="opacity:{fade / 100}" onload={onLoad("after")} />
    </div>
    <div class="caption">
      {dims.before ?? ""} → {dims.after ?? ""} · {kb(pair.original.size)} → {kb(pair.modified.size)}
    </div>
  {:else}
    <div class="sides">
      {#each [["Before", pair.original, "before"], ["After", pair.modified, "after"]] as const as [label, side, key]}
        <figure>
          <figcaption>
            <b>{label}</b>
            {#if side.dataUrl}· {dims[key] ?? ""} · {kb(side.size)}{/if}
          </figcaption>
          <div class="stage checker">
            {#if side.dataUrl}
              <img src={side.dataUrl} alt={label} onload={onLoad(key)} />
            {:else if side.tooLarge}
              <span class="none">Too large to show ({kb(side.size)})</span>
            {:else}
              <span class="none">{key === "before" ? "Added in this change" : "Deleted in this change"}</span>
            {/if}
          </div>
        </figure>
      {/each}
    </div>
  {/if}
</div>

<style>
  .imgdiff {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    overflow: auto;
    padding: 10px 12px 14px;
    gap: 8px;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 24px;
  }
  .seg {
    display: flex;
    gap: 0;
    border: 1px solid var(--border-control);
    border-radius: 6px;
    padding: 0;
    overflow: hidden;
  }
  .seg span {
    padding: 2px 10px;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .seg span.on {
    background: var(--bg-sel);
    color: var(--accent);
  }
  .fade {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .fade input {
    width: 160px;
    accent-color: var(--accent);
  }
  .sides {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
    flex: 1;
    min-height: 0;
  }
  figure {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    min-height: 0;
  }
  figcaption {
    font-size: 12px;
    color: var(--fg-dim);
  }
  figcaption b {
    color: var(--fg);
    font-weight: 600;
  }
  .stage {
    flex: 1;
    min-height: 160px;
    display: grid;
    place-items: center;
    border: 1px solid var(--border);
    border-radius: 6px;
    overflow: auto;
    padding: 8px;
  }
  .stage img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    image-rendering: auto;
  }
  .overlay {
    position: relative;
    display: grid;
  }
  .overlay img {
    grid-area: 1 / 1;
  }
  /* Checkerboard behind images so transparency is visible. */
  .checker {
    background-color: var(--bg-pane);
    background-image:
      linear-gradient(45deg, color-mix(in srgb, var(--fg) 7%, transparent) 25%, transparent 25%),
      linear-gradient(-45deg, color-mix(in srgb, var(--fg) 7%, transparent) 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, color-mix(in srgb, var(--fg) 7%, transparent) 75%),
      linear-gradient(-45deg, transparent 75%, color-mix(in srgb, var(--fg) 7%, transparent) 75%);
    background-size: 16px 16px;
    background-position:
      0 0,
      0 8px,
      8px -8px,
      -8px 0;
  }
  .none {
    color: var(--fg-faint);
    font-size: 12.5px;
  }
  .caption {
    font-size: 12px;
    color: var(--fg-dim);
    text-align: center;
  }
</style>
