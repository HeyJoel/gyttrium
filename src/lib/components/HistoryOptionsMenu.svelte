<script lang="ts">
  import { store, type HistoryOptions } from "#lib/store.svelte.ts";
  import Icon from "./Icon.svelte";
  import Dropdown, { type DropdownOption } from "./Dropdown.svelte";
  import { api } from "#lib/api.ts";

  let open = $state(false);
  let root: HTMLDivElement;
  // The menu is placed against the window, not the History pane, which clips
  // its contents (and is only a header tall when collapsed).
  let pos = $state({ top: 0, right: 0 });
  function toggle() {
    const r = root.getBoundingClientRect();
    pos = { top: r.bottom + 6, right: window.innerWidth - r.right };
    open = !open;
  }
  let o = $derived(store.historyOptions);

  // --- base branch (moved here from the header) ---
  const AUTO = "__auto__";
  let info = $derived(store.view.branchInfo);
  let baseChoice = $derived(store.view.viewKey ? (store.baseOverrides[store.view.viewKey] ?? "") : "");
  // Branch names are only needed for the picker, so load them when opened.
  let names = $state<string[]>([]);
  $effect(() => {
    if (!open || !store.view.selectedWorktree) return;
    api
      .listBranchNames(store.view.selectedWorktree)
      .then((n) => (names = n))
      .catch(() => {});
  });

  // Auto first (showing what it found), then every other branch.
  let baseOptions = $derived.by((): DropdownOption[] => {
    const auto = baseChoice ? "Auto-detect" : `${info?.base ?? "none found"} (auto)`;
    const rest = names.filter((c) => c !== store.view.viewName && (baseChoice || c !== info?.base));
    return [{ value: AUTO, label: auto }, ...rest.map((c, i) => ({ value: c, separator: i === 0 }))];
  });

  function outside(e: MouseEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
  function key(e: KeyboardEvent) {
    if (open && e.key === "Escape") open = false;
  }

  type Choice<K extends keyof HistoryOptions> = { value: HistoryOptions[K]; label: string }[];
  const authorChoices: Choice<"author"> = [
    { value: "full", label: "Full" },
    { value: "first", label: "First" },
    { value: "initials", label: "Initials" },
    { value: "off", label: "Off" },
  ];
  const dateChoices: Choice<"date"> = [
    { value: "compact", label: "Compact" },
    { value: "absolute", label: "Full" },
    { value: "off", label: "Off" },
  ];
</script>

<svelte:window onmousedown={outside} onkeydown={key} onresize={() => (open = false)} />

<div class="wrap" bind:this={root}>
  <button class="bar-button" class:on={open} title="Display options" onclick={toggle}>
    <Icon name="sliders" />
  </button>
  {#if open}
    <div
      class="menu"
      role="dialog"
      aria-label="History display options"
      style="top:{pos.top}px; right:{pos.right}px; max-height:calc(100vh - {pos.top + 8}px)"
    >
      {#if info && store.view.selectedWorktree}
        <div class="group">
          <div class="label">Compare against</div>
          <Dropdown
            label="Compare against"
            mono
            filter
            filterPlaceholder="Filter branches"
            options={baseOptions}
            value={baseChoice || AUTO}
            onchange={(v) => store.view.setBase(v === AUTO ? null : v)}
          />
          <div class="hint">The branch this one forked from. Saved per worktree.</div>
        </div>
      {/if}
      <div class="group">
        <div class="label">Author</div>
        <div class="seg">
          {#each authorChoices as c}
            <button class:on={o.author === c.value} onclick={() => store.setHistoryOption("author", c.value)}>
              {c.label}
            </button>
          {/each}
        </div>
        <label class="check" class:disabled={o.author === "off"}>
          <input
            type="checkbox"
            checked={o.hideOwnAuthor}
            disabled={o.author === "off"}
            onchange={(e) => store.setHistoryOption("hideOwnAuthor", e.currentTarget.checked)}
          />
          Hide on my own commits
        </label>
      </div>

      <div class="group">
        <div class="label">Date</div>
        <div class="seg">
          {#each dateChoices as c}
            <button class:on={o.date === c.value} onclick={() => store.setHistoryOption("date", c.value)}>
              {c.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="group">
        <div class="label">Labels</div>
        {#each [["localBranches", "Local branches"], ["remoteBranches", "Remote branches"], ["tags", "Tags"], ["labelsAfter", "Show after message"]] as [k, text]}
          {@const key = k as "localBranches" | "remoteBranches" | "tags" | "labelsAfter"}
          <label class="check">
            <input
              type="checkbox"
              checked={o[key]}
              onchange={(e) => store.setHistoryOption(key, e.currentTarget.checked)}
            />
            {text}
          </label>
        {/each}
        <div class="hint">Remotes level with a local branch are folded into it.</div>
      </div>

      <div class="group">
        <div class="label">Layout</div>
        {#each [["compact", "Compact rows"], ["sha", "SHA column"], ["headers", "Column headers"]] as [k, text]}
          {@const key = k as "compact" | "sha" | "headers"}
          <label class="check">
            <input
              type="checkbox"
              checked={o[key]}
              onchange={(e) => store.setHistoryOption(key, e.currentTarget.checked)}
            />
            {text}
          </label>
        {/each}
      </div>

      <button class="reset" onclick={() => store.resetHistoryOptions()}>Reset to defaults</button>
    </div>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
  }
  .menu {
    position: fixed;
    overflow-y: auto;
    z-index: 50;
    width: 260px;
    padding: 10px 12px;
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 8px;
    box-shadow: var(--shadow-pop);
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-weight: 400;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .label {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-dim);
  }
  .seg {
    display: flex;
    border: 1px solid var(--border-control);
    border-radius: 6px;
    padding: 1px;
  }
  .seg button {
    flex: 1;
    justify-content: center;
    padding: 2px 4px;
    font-size: 12px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
  }
  .check.disabled {
    color: var(--fg-faint);
  }
  .check input {
    margin: 0;
    accent-color: var(--accent);
  }
  .hint {
    font-size: 11px;
    color: var(--fg-faint);
    line-height: 1.35;
  }
  .reset {
    align-self: flex-start;
    font-size: 12px;
    color: var(--accent);
    padding: 2px 0;
  }
  .reset:hover {
    background: none;
    text-decoration: underline;
  }
</style>
