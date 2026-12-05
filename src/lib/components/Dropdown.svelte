<script lang="ts" module>
  export interface DropdownOption<T extends string | number = string> {
    value: T;
    /** Shown in place of the value. */
    label?: string;
    /** Small tags after the label, e.g. "remote" or why it can't be picked. */
    tags?: string[];
    /** Listed but can't be picked (shown dimmed). */
    disabled?: boolean;
    /** Draw a dividing line above this option. */
    separator?: boolean;
  }

  let uid = 0;
</script>

<script lang="ts" generics="T extends string | number">
  import { tick } from "svelte";
  import { matchesTerms, searchTerms } from "#lib/search.ts";

  // The app's dropdown, used in place of a native <select> (whose menu the OS
  // draws, so it can't match the app). Long lists get a filter box in the
  // menu; disabled options stay listed, dimmed, so it's clear why they can't
  // be picked. The menu is position: fixed, so a scrolling dialog body
  // doesn't clip it.
  //
  // Accessibility follows the ARIA combobox pattern: the button is a
  // combobox that owns a listbox; the highlighted option is announced with
  // aria-activedescendant (from the button, or from the filter box when
  // there is one), so focus never leaves the control.
  let {
    options,
    value = $bindable(),
    label,
    onchange,
    placeholder = "Choose…",
    filter: filterMode = "auto",
    filterPlaceholder = "Filter",
    loading = false,
    mono = false,
    inline = false,
    small = false,
    autofocus = false,
    disabled = false,
  }: {
    options: DropdownOption<T>[];
    value?: T;
    /** The accessible name, e.g. "Start from". Not shown. */
    label: string;
    onchange?: (value: T) => void;
    placeholder?: string;
    /** Show a filter box in the menu: always, never, or for more than AUTO_FILTER options. */
    filter?: boolean | "auto";
    filterPlaceholder?: string;
    loading?: boolean;
    mono?: boolean;
    /** As wide as its text, not its container. */
    inline?: boolean;
    /** Smaller, for dense places like the sidebar. */
    small?: boolean;
    autofocus?: boolean;
    disabled?: boolean;
  } = $props();

  const AUTO_FILTER = 10;
  const LIMIT = 300;
  const GAP = 3;
  const id = `dropdown-${++uid}`;

  let open = $state(false);
  let query = $state("");
  let active = $state(-1);
  let trigger = $state<HTMLButtonElement | null>(null);
  let menu = $state<HTMLDivElement | null>(null);
  let pos = $state({ left: 0, top: 0, minW: 0, maxH: 280, up: false });

  let hasFilter = $derived(filterMode === "auto" ? options.length > AUTO_FILTER : filterMode);
  const text = (o: DropdownOption<T>) => o.label ?? String(o.value);
  // Lower-cased once per options change, not on each keystroke.
  let haystacks = $derived(options.map((o) => text(o).toLowerCase()));
  let matches = $derived.by(() => {
    if (!hasFilter) return options;
    const terms = searchTerms(query);
    return options.filter((_, i) => matchesTerms(haystacks[i], terms));
  });
  let shown = $derived(hasFilter ? matches.slice(0, LIMIT) : matches);
  let selected = $derived(options.find((o) => o.value === value));
  let optId = (i: number) => `${id}-opt-${i}`;
  let activeId = $derived(open && shown[active] ? optId(active) : undefined);

  $effect(() => {
    if (autofocus) trigger?.focus();
  });

  function place() {
    if (!trigger) return;
    const r = trigger.getBoundingClientRect();
    const below = window.innerHeight - r.bottom - 12;
    const above = r.top - 12;
    const up = below < 200 && above > below;
    // Keep the menu on screen when it's wider than the button.
    const w = menu?.offsetWidth ?? r.width;
    const left = Math.max(8, Math.min(r.left, window.innerWidth - w - 8));
    pos = { left, minW: r.width, top: up ? r.top - GAP : r.bottom + GAP, maxH: Math.min(320, up ? above : below), up };
  }

  async function show(seed = "") {
    if (open || disabled) return;
    query = seed;
    place();
    open = true;
    active = seed ? firstEnabled() : shown.findIndex((o) => o.value === value);
    if (active < 0) active = firstEnabled();
    await tick();
    place();
    if (hasFilter) menu?.querySelector("input")?.focus();
    scrollToActive();
  }

  function hide(refocus = true) {
    if (!open) return;
    open = false;
    if (refocus) trigger?.focus();
  }

  function choose(o: DropdownOption<T> | undefined) {
    if (!o || o.disabled) return;
    if (o.value !== value) {
      value = o.value;
      onchange?.(o.value);
    }
  }

  function pick(o: DropdownOption<T> | undefined) {
    if (!o || o.disabled) return;
    choose(o);
    hide();
  }

  function firstEnabled() {
    return step(-1, 1);
  }
  /** The next pickable option from `from`, `by` steps on (stops at the ends). */
  function step(from: number, by: number) {
    const dir = by > 0 ? 1 : -1;
    let found = from;
    let left = Math.abs(by);
    for (let i = from + dir; i >= 0 && i < shown.length; i += dir) {
      if (shown[i].disabled) continue;
      found = i;
      if (--left === 0) break;
    }
    return found;
  }

  async function scrollToActive() {
    await tick();
    document.getElementById(optId(active))?.scrollIntoView({ block: "nearest" });
  }

  // Type-to-select: letters typed in quick succession find the first option
  // starting with them; repeating one letter cycles through its options.
  let typed = "";
  let typedAt = 0;
  function typeahead(ch: string, from: number) {
    const now = Date.now();
    typed = now - typedAt > 700 ? ch : typed + ch;
    typedAt = now;
    const t = typed.toLowerCase();
    const cycle = [...t].every((c) => c === t[0]);
    const prefix = cycle ? t[0] : t;
    const n = shown.length;
    const start = cycle ? from + 1 : Math.max(from, 0);
    for (let k = 0; k < n; k++) {
      const i = (start + k) % n;
      if (!shown[i].disabled && text(shown[i]).toLowerCase().startsWith(prefix)) return i;
    }
    return -1;
  }

  const printable = (e: KeyboardEvent) => e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey;

  // Keys from the button, and from the filter box while the menu is open.
  // Handled keys are stopped, so a dialog's own Escape (close) and Enter
  // (submit) don't fire while the menu has them.
  function onKey(e: KeyboardEvent) {
    const inFilter = e.target instanceof HTMLInputElement;
    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) show();
      else if (printable(e) && hasFilter) show(e.key);
      else if (printable(e)) {
        // Like a native select: change the value without opening.
        const i = typeahead(e.key, options.indexOf(selected!));
        if (i >= 0) choose(options[i]);
      } else return;
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      active = step(active, e.key === "ArrowDown" ? 1 : -1);
      scrollToActive();
    } else if (e.key === "PageDown" || e.key === "PageUp") {
      active = step(active, e.key === "PageDown" ? 10 : -10);
      scrollToActive();
    } else if (!inFilter && (e.key === "Home" || e.key === "End")) {
      active = e.key === "Home" ? firstEnabled() : step(shown.length, -1);
      scrollToActive();
    } else if (e.key === "Enter" || (!inFilter && e.key === " ")) {
      pick(shown[active]);
    } else if (e.key === "Escape") {
      hide();
    } else if (e.key === "Tab") {
      hide(false);
      return;
    } else if (!inFilter && printable(e)) {
      const i = typeahead(e.key, active);
      if (i >= 0) {
        active = i;
        scrollToActive();
      }
    } else {
      return;
    }
    e.preventDefault();
    e.stopPropagation();
  }

  function onQuery() {
    active = firstEnabled();
    scrollToActive();
  }

  function onWindowDown(e: MouseEvent) {
    if (!open) return;
    const t = e.target as Node;
    if (menu?.contains(t) || trigger?.contains(t)) return;
    hide(false);
  }

  function onScroll(e: Event) {
    if (open && !menu?.contains(e.target as Node)) place();
  }
</script>

<!-- Scroll events don't bubble; capture catches a scrolling dialog body too. -->
<svelte:window onmousedown={onWindowDown} onresize={() => hide(false)} onscrollcapture={onScroll} />

<button
  bind:this={trigger}
  type="button"
  class="dropdown"
  class:open
  class:inline
  class:small
  class:placeholder={!selected}
  role="combobox"
  aria-label={label}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-controls="{id}-list"
  aria-activedescendant={hasFilter ? undefined : activeId}
  {disabled}
  onclick={() => (open ? hide() : show())}
  onkeydown={onKey}
>
  <span class="text" class:mono>{selected ? text(selected) : loading ? "Loading…" : placeholder}</span>
  {#each selected?.tags ?? [] as t}<span class="tag">{t}</span>{/each}
</button>

{#if open}
  <div
    bind:this={menu}
    class="menu"
    class:up={pos.up}
    class:small
    style="left:{pos.left}px; top:{pos.top}px; min-width:{pos.minW}px; max-height:{pos.maxH}px"
  >
    {#if hasFilter}
      <input
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        type="text"
        class="filter"
        class:mono
        role="combobox"
        aria-label="Filter {label}"
        aria-expanded="true"
        aria-controls="{id}-list"
        aria-autocomplete="list"
        aria-activedescendant={activeId}
        placeholder={filterPlaceholder}
        bind:value={query}
        oninput={onQuery}
        onkeydown={onKey}
      />
    {/if}
    <div class="list">
      <div id="{id}-list" role="listbox" aria-label={label}>
        <!-- Unkeyed: values may repeat (a local branch named "origin/x" beside the remote one),
             and a keyed each throws on a duplicate key. -->
        {#each shown as o, i}
          <!-- Keyboard use goes through the combobox (aria-activedescendant);
               the mousedown default is blocked so focus stays there. -->
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div
            id={optId(i)}
            class="opt"
            class:sel={o.value === value}
            class:active={i === active}
            class:disabled={o.disabled}
            class:separator={o.separator && i > 0}
            role="option"
            tabindex="-1"
            aria-selected={o.value === value}
            aria-disabled={o.disabled || undefined}
            onmousedown={(e) => e.preventDefault()}
            onmousemove={() => !o.disabled && (active = i)}
            onclick={() => pick(o)}
          >
            <span class="label" class:mono>{text(o)}</span>
            {#each o.tags ?? [] as t}<span class="tag">{t}</span>{/each}
          </div>
        {/each}
      </div>
      {#if !shown.length}
        <div class="empty">
          {loading ? "Loading…" : options.length ? "Nothing matches." : "Nothing to choose from."}
        </div>
      {:else if matches.length > shown.length}
        <div class="empty">{matches.length - shown.length} more; type to narrow the list.</div>
      {/if}
    </div>
    {#if hasFilter}
      <div class="sr-only" aria-live="polite">
        {query ? `${matches.length} match${matches.length === 1 ? "" : "es"}` : ""}
      </div>
    {/if}
  </div>
{/if}

<style>
  .dropdown {
    width: 100%;
    min-width: 0;
    height: var(--control-h, 28px);
    justify-content: flex-start;
    gap: 8px;
    font-size: 12.5px;
    color: var(--fg);
    background-color: var(--bg-input);
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='10' height='10' viewBox='0 0 16 16' fill='none' stroke='%23808891' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M4 6l4 4 4-4'/%3E%3C/svg%3E");
    background-repeat: no-repeat;
    background-position: right 7px center;
    background-size: 10px;
    border: 1px solid var(--border-control);
    border-radius: 6px;
    padding: 0 24px 0 8px;
    cursor: default;
    text-align: left;
  }
  .dropdown.inline {
    width: auto;
    max-width: 100%;
  }
  .dropdown.small {
    height: 22px;
    font-size: 12px;
    padding: 0 22px 0 6px;
    background-position: right 6px center;
  }
  .dropdown:hover {
    background-color: var(--bg-input);
  }
  .dropdown:disabled {
    opacity: 0.5;
  }
  .dropdown:focus-visible,
  .dropdown.open {
    outline: none;
    border-color: var(--accent);
  }
  .dropdown.placeholder .text {
    color: var(--fg-placeholder);
  }
  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .menu {
    position: fixed;
    z-index: 1000;
    display: flex;
    flex-direction: column;
    max-width: min(560px, calc(100vw - 16px));
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 7px;
    box-shadow: var(--shadow-pop);
    overflow: hidden;
    color: var(--fg);
    font-size: 12.5px;
    text-align: left;
    text-transform: none;
    letter-spacing: normal;
    font-weight: normal;
  }
  .menu.small {
    font-size: 12px;
  }
  .menu.up {
    transform: translateY(-100%);
  }
  .filter {
    margin: 6px 6px 2px;
    flex: none;
  }
  .list {
    overflow-y: auto;
    min-height: 0;
    padding: 4px;
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    border-radius: 5px;
    white-space: nowrap;
    cursor: default;
  }
  .opt.separator {
    margin-top: 9px;
    position: relative;
  }
  .opt.separator::before {
    content: "";
    position: absolute;
    left: 4px;
    right: 4px;
    top: -5px;
    height: 1px;
    background: var(--border);
  }
  /* The current value, when it isn't the highlighted row. */
  .opt.sel {
    background: var(--bg-sel);
  }
  /* The row under the pointer or arrow keys, as in ContextMenu. */
  .opt.active {
    background: var(--accent);
    color: white;
  }
  .opt.active .tag {
    background: rgb(255 255 255 / 0.2);
    color: white;
  }
  .opt.disabled {
    color: var(--fg-faint);
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .tag {
    flex: none;
    font-size: 10px;
    padding: 0 5px;
    border-radius: 3px;
    background: var(--bg-hover);
    color: var(--fg-dim);
  }
  .empty {
    padding: 4px 8px;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
