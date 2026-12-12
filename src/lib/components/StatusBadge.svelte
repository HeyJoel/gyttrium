<script lang="ts" module>
  /** What each git status letter means, and the colour it's shown in. */
  const STATUS: Record<string, { label: string; kind: StatusKind }> = {
    A: { label: "Added", kind: "add" },
    "?": { label: "Untracked", kind: "add" },
    M: { label: "Modified", kind: "mod" },
    D: { label: "Deleted", kind: "del" },
    R: { label: "Renamed", kind: "ren" },
    C: { label: "Copied", kind: "ren" },
    T: { label: "Type changed", kind: "mod" },
    U: { label: "Unmerged", kind: "del" },
  };

  export type StatusKind = "add" | "mod" | "del" | "ren";

  /** The colour class for a status letter: `add`, `mod`, `del` or `ren`. */
  export function statusKind(status: string): StatusKind {
    return STATUS[status]?.kind ?? "mod";
  }
</script>

<script lang="ts">
  // A file's git status as a small coloured letter, as in the changed-files
  // list. `status` is git's letter (A, M, D, R…, or ? for untracked).
  let { status }: { status: string } = $props();

  let info = $derived(STATUS[status] ?? { label: status, kind: "mod" as const });
</script>

<!-- Untracked shows as U, as editors do; unmerged then needs a letter of its own, or only its colour (red
     rather than green) would set it apart. -->
<span class="status {info.kind}" title={info.label}>{status === "?" ? "U" : status === "U" ? "!" : status}</span>

<style>
  .status {
    flex: none;
    width: 16px;
    height: 16px;
    border-radius: 3px;
    font-size: 10.5px;
    font-weight: 700;
    display: grid;
    place-items: center;
    font-family: var(--mono);
  }
  .add {
    color: var(--add);
    background: color-mix(in srgb, var(--add) 15%, transparent);
  }
  .del {
    color: var(--del);
    background: color-mix(in srgb, var(--del) 15%, transparent);
  }
  .mod {
    color: var(--mod);
    background: color-mix(in srgb, var(--mod) 15%, transparent);
  }
  .ren {
    color: var(--ren);
    background: color-mix(in srgb, var(--ren) 15%, transparent);
  }
</style>
