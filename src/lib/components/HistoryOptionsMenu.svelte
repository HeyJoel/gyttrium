<script lang="ts">
  import { store, type HistoryOptions } from "#lib/store.svelte.ts";
  import OptionsMenu from "./OptionsMenu.svelte";
  import Dropdown, { type DropdownOption } from "./Dropdown.svelte";
  import { api } from "#lib/api.ts";

  let open = $state(false);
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

<OptionsMenu bind:open title="Display options" label="History display options">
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
</OptionsMenu>
