<script lang="ts">
  import { store } from "#lib/store.svelte.ts";
  import { keys } from "#lib/shortcuts.ts";
  import Icon from "./Icon.svelte";
  import SegChoice from "./SegChoice.svelte";

  // What the middle-top pane shows: the commit list or the worktree's files. A button per choice, each with its
  // own tooltip, like the diff layout (DiffControls).
  type Mode = "history" | "files";
  let files = $derived(store.view.layout.middle === "files" && !store.view.viewRef);
  let current = $derived<Mode>(files ? "files" : "history");
  const noFiles = "Browsing files needs a worktree (this branch is being viewed without one)";
  let modes = $derived([
    { value: "history" as Mode, icon: "timeline", title: `Commits (${keys.toggleFiles})`, disabled: false },
    {
      value: "files" as Mode,
      icon: "folder",
      title: store.view.viewRef ? noFiles : `Files (${keys.toggleFiles})`,
      disabled: !!store.view.viewRef,
    },
  ]);
</script>

<SegChoice label="Show commits or files" options={modes} value={current} onchange={(m) => store.view.setMiddleMode(m)}>
  {#snippet item(m)}
    <Icon name={m.icon} size={13} />
  {/snippet}
</SegChoice>
