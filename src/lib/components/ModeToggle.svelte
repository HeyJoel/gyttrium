<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import Icon from "./Icon.svelte";

  // What the middle-top pane shows: the commit list or the worktree's files. A button per choice, each with its
  // own tooltip, like the diff layout (DiffControls).
  type Mode = "history" | "files";
  let files = $derived(store.view.layout.middle === "files" && !store.view.viewRef);
  let current = $derived<Mode>(files ? "files" : "history");
  const noFiles = "Browsing files needs a worktree (this branch is being viewed without one)";
  let modes = $derived([
    { value: "history" as Mode, icon: "timeline", title: "Commits", disabled: false },
    {
      value: "files" as Mode,
      icon: "folder",
      title: store.view.viewRef ? noFiles : "Files",
      disabled: !!store.view.viewRef,
    },
  ]);

  // A radio group: arrow keys move the choice, as in the diff layout.
  function key(e: KeyboardEvent) {
    const step =
      e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step || store.view.viewRef) return;
    e.preventDefault();
    e.stopPropagation();
    const next = current === "files" ? "history" : "files";
    store.view.setMiddleMode(next);
    (e.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-mode="${next}"]`)?.focus();
  }
</script>

<div class="seg" role="radiogroup" aria-label="Show commits or files" tabindex="-1" onkeydown={key}>
  {#each modes as m (m.value)}
    {@const on = current === m.value}
    <button
      role="radio"
      aria-checked={on}
      tabindex={on ? 0 : -1}
      data-mode={m.value}
      class:on
      title={m.title}
      disabled={m.disabled}
      onclick={() => store.view.setMiddleMode(m.value)}
    >
      <Icon name={m.icon} size={13} />
    </button>
  {/each}
</div>
