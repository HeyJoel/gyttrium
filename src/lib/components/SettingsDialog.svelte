<script lang="ts">
  import {
    store,
    DEFAULT_PREFS,
    BAR_COLORS,
    STRIP_COLORS,
    clampDiffFontSize,
    clampUiScale,
    type Prefs,
  } from "#lib/store.svelte.ts";
  import { compileGlobs, globToRegex } from "#lib/globs.ts";
  import { DEFAULT_WORKTREE_PATTERN, worktreeFolder } from "#lib/worktreePath.ts";
  import { tildify } from "#lib/paths.ts";
  import { alt, keys, mac, mod, shift, trashName, windows } from "#lib/shortcuts.ts";
  import { deleteKey, previewKey, renameKey } from "#lib/fileMenu.ts";
  import Icon from "./Icon.svelte";
  import Dropdown, { type DropdownOption } from "./Dropdown.svelte";
  import ChoiceList, { type Choice } from "./ChoiceList.svelte";
  import Modal from "./manage/Modal.svelte";
  import Section from "./form/Section.svelte";
  import SettingRow from "./form/SettingRow.svelte";
  import Segmented from "./form/Segmented.svelte";
  import Field from "./form/Field.svelte";
  import PathField from "./form/PathField.svelte";
  import Callout from "./form/Callout.svelte";
  import { TITLE_STYLES, titleStyle, type TabIconDefault, type TitleStyle } from "#lib/view.svelte.ts";
  import { api } from "#lib/api.ts";
  import type { AppPreset, GitInfo } from "#lib/types.ts";
  import type { DiffColors } from "#lib/monaco.ts";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { getVersion } from "@tauri-apps/api/app";

  // The settings as edited here. Nothing changes in the app until Apply or
  // Save; Cancel (or Esc, or ×) drops the edits.
  let p = $state<Prefs>($state.snapshot(store.prefs));
  const set = <K extends keyof Prefs>(k: K, v: Prefs[K]) => (p[k] = v);

  // Each title style, shown as the open repo and branch would read (or a
  // made-up pair when nothing is open).
  const exRepo = store.view.selectedRepo ? store.repoName(store.view.selectedRepo) : "my-app";
  const exBranch = (store.view.selectedRepo && store.view.viewName) || "feature/login";
  const TITLE_EXAMPLES: Record<string, string> = {
    branch: `${exRepo} · ${exBranch}`,
    branchOnly: exBranch,
    repo: exRepo,
  };
  const titleChoices: Choice<Exclude<TitleStyle, "custom">>[] = TITLE_STYLES.map((t) => ({
    value: t.id,
    title: t.label,
    detail: `e.g. ${TITLE_EXAMPLES[t.id]}`,
  }));

  const DIFF_COLOR_CHOICES: Choice<DiffColors>[] = [
    {
      value: "redgreen",
      title: "Red and green",
      detail: "Green for what's added, and red for what's removed and for errors.",
    },
    {
      value: "blueorange",
      title: "Blue and orange",
      detail:
        "Blue for what's added, and orange for what's removed and for errors. Easier to tell apart with red-green colour blindness.",
    },
  ];
  const TAB_ICON_CHOICES: Choice<TabIconDefault>[] = [
    {
      value: "detect",
      title: "Repository icon",
      detail: "An icon found in the repository, such as its favicon, or its initials if it has none.",
    },
    { value: "color", title: "Random colour", detail: "Each new tab gets a colour no other tab has." },
    { value: "none", title: "None" },
  ];
  /** Editor / terminal presets, then the custom command. */
  const appChoices = (presets: AppPreset[]): DropdownOption[] => [
    ...presets.map((t) => ({ value: t.id, label: t.label })),
    { value: "custom", label: "Custom command…", separator: true },
  ];

  type Category = "appearance" | "tabs" | "files" | "worktrees" | "fetching" | "apps" | "keyboard" | "updates";
  const CATEGORIES: { id: Category; label: string; icon: string }[] = [
    { id: "appearance", label: "Appearance", icon: "sliders" },
    { id: "tabs", label: "Tabs", icon: "split" },
    { id: "files", label: "Files", icon: "file" },
    { id: "worktrees", label: "Worktrees", icon: "branch" },
    { id: "fetching", label: "Fetching", icon: "refresh" },
    { id: "apps", label: "Apps", icon: "terminal" },
    { id: "keyboard", label: "Keyboard", icon: "keyboard" },
    { id: "updates", label: "Updates", icon: "download" },
  ];
  let version = $state("");
  getVersion().then((v) => (version = v));
  let category = $state<Category>("appearance");

  // --- test patterns: edit a draft, validate, try it against a sample path ---
  let patterns = $state(store.prefs.testPatterns);
  let sample = $state("src/MyLib.IntegrationTests/OrderTests.cs");
  let invalid = $derived(
    patterns
      .split("\n")
      .map((l) => l.trim())
      .filter((l) => l && !l.startsWith("#"))
      .filter((l) => {
        try {
          globToRegex(l);
          return false;
        } catch {
          return true;
        }
      }),
  );
  let sampleIsTest = $derived(compileGlobs(patterns)(sample.trim()));
  function setPatterns(v: string) {
    patterns = v;
    set("testPatterns", v);
  }

  // --- worktree folder pattern ---
  let wtPattern = $state(store.prefs.worktreePattern);
  let exampleRepo = $derived(store.view.selectedRepo ?? "/Users/you/dev/MyRepo");
  let wtPreview = $derived(worktreeFolder(wtPattern, exampleRepo, "feature/my-change"));
  let wtValid = $derived(wtPattern.includes("{branch}"));
  function setWtPattern(v: string) {
    wtPattern = v;
    set("worktreePattern", v.trim());
  }
  const WT_EXAMPLES = [
    DEFAULT_WORKTREE_PATTERN,
    "{repoPath}/.worktrees/{branch}",
    "~/worktrees/{repo}/{branch}",
    "{parent}/{repo}-{branch}",
  ];

  // --- git ---
  let git = $state<GitInfo | null>(null);
  let gitDraft = $state("");
  let gitCheck = $state<GitInfo | null>(null);
  let gitError = $state<string | null>(null);
  api.gitInfo().then((g) => {
    git = g;
    gitDraft = g.path === g.autoPath ? "" : g.path;
  });
  // Check what's typed (debounced) so problems show before applying.
  $effect(() => {
    const d = gitDraft.trim();
    gitError = null;
    const t = setTimeout(
      () =>
        api
          .checkGit(d)
          .then((g) => (gitCheck = g))
          .catch(() => {}),
      300,
    );
    return () => clearTimeout(t);
  });
  let gitDirty = $derived(!!git && gitDraft.trim() !== (git.path === git.autoPath ? "" : git.path));
  async function applyGit(): Promise<boolean> {
    gitError = null;
    try {
      git = await api.setGitPath(gitDraft.trim());
      gitDraft = gitDraft.trim();
      store.showToast(`Using git ${git.version ?? ""}`);
      store.view.refresh();
      return true;
    } catch (e) {
      gitError = String(e);
      category = "apps";
      return false;
    }
  }
  async function browseGit() {
    const f = await openDialog({ multiple: false, directory: false, title: "Choose the git program" });
    if (typeof f === "string") gitDraft = f;
  }

  // --- editor ---
  const editorExample = mac ? "open -a Nova {path}" : windows ? 'notepad++.exe "{path}"' : "idea {path}";

  // --- terminal ---
  const customExample = mac ? "open -a iTerm {path}" : windows ? 'wt.exe -d "{path}"' : "kitty --directory {path}";

  // --- Cancel / Apply / Save ---
  // `saved` is what the app has, as of opening or the last Apply. Tabs are
  // compared with the app itself: turning them off asks first, and may be
  // declined.
  let saved = $state<Prefs>($state.snapshot(store.prefs));
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  const changedKeys = () => (Object.keys(p) as (keyof Prefs)[]).filter((k) => k !== "tabs" && !same(p[k], saved[k]));
  let changed = $derived(changedKeys().length > 0 || p.tabs !== store.prefs.tabs || gitDirty);
  let valid = $derived(wtValid && !(gitDirty && gitCheck?.error));

  async function apply(): Promise<boolean> {
    if (!valid) return false;
    if (gitDirty && !(await applyGit())) return false;
    for (const k of changedKeys()) {
      if (k === "uiScale") store.setUiScale(p.uiScale);
      else store.setPref(k, p[k]);
    }
    if (p.tabs !== store.prefs.tabs) {
      if (p.tabs) store.setTabs(true);
      else store.requestTabsOff(); // asks first when tabs would close
    }
    saved = $state.snapshot(p);
    return true;
  }
  async function save() {
    if (await apply()) close();
  }
  const close = () => (store.showSettings = false);

  // --- Reset this page: its settings back to their defaults (still a draft until Apply or Save) ---
  const PAGE_PREFS: Record<Category, (keyof Prefs)[]> = {
    appearance: ["uiScale", "diffFontSize", "theme", "barColor", "stripColor", "mascot", "diffColors"],
    tabs: ["tabs", "tabTitle", "tabIcon"],
    files: ["groupTests", "testPatterns"],
    worktrees: ["activeHours", "recentDays", "worktreePattern"],
    fetching: ["autoFetchMinutes"],
    apps: ["editor", "editorCustom", "terminal", "terminalCustom"],
    keyboard: [],
    updates: ["checkUpdates"],
  };
  let pageIsDefault = $derived(
    PAGE_PREFS[category].every((k) => same(p[k], DEFAULT_PREFS[k])) && (category !== "apps" || !gitDraft.trim()),
  );
  function resetPage() {
    for (const k of PAGE_PREFS[category]) (p as Record<string, unknown>)[k] = $state.snapshot(DEFAULT_PREFS[k]);
    if (category === "files") patterns = DEFAULT_PREFS.testPatterns;
    if (category === "worktrees") wtPattern = DEFAULT_PREFS.worktreePattern;
    if (category === "apps") gitDraft = "";
  }

  const SHORTCUTS: { group: string; items: [string, string][] }[] = [
    {
      group: "General",
      items: [
        ["Settings", `${mod},`],
        ["Refresh everything (repos, history, files)", `${mod}R`],
        ["Reload interface", `${shift}${mod}R`],
        ["Go to a repository, worktree, branch or pull request", keys.goTo],
        ["Find a pull request by number", keys.findPullRequest],
        ["Show / hide sidebar", `${mod}B`],
        ["Review mode (hide sidebar and commit list)", `${shift}${mod}↩`],
        ["Show commits / files", keys.toggleFiles],
        ["Filter files (changed files, or the file browser)", keys.searchFiles],
        ["Close dialog", "Esc"],
        ["Confirm dialog", `↩ · ${mod}↩ in a message box`],
        ["Commit", `${mod}↩`],
        ["Push without the dialog", `${mod}click the Push button`],
        ["Copy selected item (SHA, path, branch name)", `${mod}C`],
      ],
    },
    {
      group: "Text size",
      items: [
        ["Interface larger / smaller / reset", `${mod}+  ${mod}−  ${mod}0`],
        ["Interface size with the mouse", `${mod}scroll (outside the diff)`],
        ["Diff code larger / smaller / reset", `${alt}${mod}+  ${alt}${mod}−  ${alt}${mod}0`],
        ["Diff code size with the mouse", `${mod}scroll over the diff`],
      ],
    },
    {
      group: "Commit list",
      items: [
        ["Move selection", "↑  ↓  PgUp  PgDn  Home  End"],
        ["Extend selection", `${shift}↑  ${shift}↓  ·  ${shift}click`],
        ["Add / remove a commit", `${mod}click`],
        ["Commit actions", "Right-click"],
      ],
    },
    {
      group: "Changed files",
      items: [
        ["Move / extend selection", `↑  ↓  PgUp  PgDn  Home  End  ·  ${shift}↑  ${shift}↓`],
        ["Add / remove a file", `${mod}click`],
        ["Tick / untick selected files", "Space"],
        ["Quick edit a file", `↩ or double-click  ·  ${mod}E`],
        ["Rename / delete uncommitted files", `${renameKey}  ·  ${deleteKey}`],
        ["Filter: jump to list / clear", "↓ or ↩  ·  Esc"],
      ],
    },
    {
      group: "Diff",
      items: [
        ["Next / previous change", `F7  ${shift}F7  ·  ${alt}↓  ${alt}↑`],
        ["Next / previous pull request comment", `F8  ${shift}F8  ·  ${alt}${shift}↓  ${alt}${shift}↑`],
        ["Quick edit / preview the file", `${mod}E  ·  ${previewKey}`],
        ["Rename / delete the file (uncommitted)", `${renameKey}  ·  ${deleteKey}`],
      ],
    },
    {
      group: "File browser",
      items: [
        ["Move", "↑  ↓  PgUp  PgDn  Home  End"],
        ["Open / close folder", "→  ←  ·  ↩"],
        ["Quick edit a file", `↩ or double-click  ·  ${mod}E`],
        ["Rename", renameKey],
        ["Delete", deleteKey],
        ["Move to another folder", "Drag onto the folder"],
      ],
    },
  ];
</script>

<Modal title="Settings" size="xl" onclose={close}>
  {#snippet nav()}
    {#each CATEGORIES as c (c.id)}
      <button
        class="page"
        class:on={category === c.id}
        aria-current={category === c.id ? "page" : undefined}
        onclick={() => (category = c.id)}
      >
        <Icon name={c.icon} size={14} />
        {c.label}
      </button>
    {/each}
  {/snippet}

  {#if category === "appearance"}
    <Section title="Text size">
      <SettingRow label="Interface" keys="{mod}+ / {mod}− / {mod}0 · {mod}scroll">
        <button class="step" onclick={() => set("uiScale", clampUiScale(p.uiScale - 0.05))} title="Smaller">−</button>
        <input
          type="range"
          aria-label="Interface text size"
          min="0.7"
          max="1.6"
          step="0.05"
          value={p.uiScale}
          oninput={(e) => set("uiScale", clampUiScale(+e.currentTarget.value))}
        />
        <button class="step" onclick={() => set("uiScale", clampUiScale(p.uiScale + 0.05))} title="Larger">+</button>
        <span class="value">{Math.round(p.uiScale * 100)}%</span>
      </SettingRow>
      <SettingRow
        label="Code in the diff viewer"
        description="Set apart from the interface size."
        keys="{alt}{mod}+ / {alt}{mod}− · {mod}scroll over the diff"
      >
        <button
          class="step"
          onclick={() => set("diffFontSize", clampDiffFontSize(p.diffFontSize - 0.5))}
          title="Smaller"
        >
          −
        </button>
        <input
          type="range"
          aria-label="Diff text size"
          min="9"
          max="24"
          step="0.5"
          value={p.diffFontSize}
          oninput={(e) => set("diffFontSize", clampDiffFontSize(+e.currentTarget.value))}
        />
        <button
          class="step"
          onclick={() => set("diffFontSize", clampDiffFontSize(p.diffFontSize + 0.5))}
          title="Larger"
        >
          +
        </button>
        <span class="value">{p.diffFontSize}px</span>
      </SettingRow>
    </Section>

    <Section title="Look">
      <SettingRow label="Appearance">
        <Segmented
          label="Appearance"
          options={[
            { value: "system", label: "System" },
            { value: "light", label: "Light" },
            { value: "dark", label: "Dark" },
          ]}
          bind:value={p.theme}
        />
      </SettingRow>
      <SettingRow label="Theme" stacked>
        <Segmented
          label="Theme"
          options={BAR_COLORS.map(([id, name]) => ({ value: id, label: name, color: `var(--theme-${id})` }))}
          bind:value={p.barColor}
        />
      </SettingRow>
      <SettingRow
        label="Title strip"
        description="Colour the strip apart from the theme, to tell windows apart."
        stacked
      >
        <Segmented
          label="Title strip"
          options={[
            { value: "theme", label: "Match theme" },
            ...STRIP_COLORS.map(([id, name]) => ({ value: id, label: name, color: `var(--strip-${id})` })),
          ]}
          bind:value={p.stripColor}
        />
      </SettingRow>
      <SettingRow label="Show a mascot in the title strip" bind:checked={p.mascot} />
    </Section>

    <Section title="Status colours" description="For what's added, removed and changed, in diffs and file lists.">
      <ChoiceList choices={DIFF_COLOR_CHOICES} bind:value={p.diffColors} label="Status colours" />
    </Section>
  {:else if category === "tabs"}
    <Section title="Tabs">
      <SettingRow
        label="Open repositories in tabs"
        description="Each tab shows its own repository, worktree or branch, with its own sidebar and layout."
        bind:checked={p.tabs}
      />
    </Section>
    <Section title="New tabs" description="What a new tab shows. Right-click a tab to change it for that tab.">
      <Field label="Title">
        <ChoiceList
          choices={titleChoices}
          bind:value={() => titleStyle(p.tabTitle) ?? "branch", (v) => set("tabTitle", v)}
          label="Tab title"
        />
      </Field>
      <Field label="Icon">
        <ChoiceList choices={TAB_ICON_CHOICES} bind:value={p.tabIcon} label="Tab icon" />
      </Field>
    </Section>
  {:else if category === "files"}
    <Section title="Asking first" description="Choosing “Don't ask again” in one of these questions turns it off here.">
      <SettingRow
        label="Ask before deleting files"
        description="Deleted files and folders go to the {trashName}, where you can restore them from."
        bind:checked={p.confirmDelete}
      />
      <SettingRow
        label="Ask before moving by dragging"
        description="When a file or folder is dropped on another folder in the file browser."
        bind:checked={p.confirmMove}
      />
    </Section>
    <Section title="Test files">
      <SettingRow label="Show tests in their own section" bind:checked={p.groupTests}>
        {#snippet description()}
          Below the other changed files. The <Icon name="flask" size={12} /> button beside the file filter does the same.
          A file is a test if its path matches a pattern below.
        {/snippet}
      </SettingRow>
      <Field label="Patterns" error={invalid.length ? `Not a valid pattern: ${invalid.join(", ")}` : null}>
        <textarea
          class="text-field mono patterns"
          aria-label="Test file patterns"
          spellcheck="false"
          rows="10"
          value={patterns}
          oninput={(e) => setPatterns(e.currentTarget.value)}></textarea>
        {#snippet help()}
          One glob per line, matched case-sensitively against the repo-relative path: <code>**</code> any folders,
          <code>*</code> any characters except <code>/</code>, <code>?</code> one character. A pattern without
          <code>/</code> matches the file name anywhere. <code>#</code> starts a comment.
        {/snippet}
      </Field>
      <div class="try">
        <span>Try a path</span>
        <input
          aria-label="Try a path"
          autocapitalize="off"
          autocorrect="off"
          class="text-field mono"
          spellcheck="false"
          bind:value={sample}
        />
        <span class="verdict" class:yes={sampleIsTest}>{sampleIsTest ? "test" : "not a test"}</span>
      </div>
    </Section>
  {:else if category === "worktrees"}
    <Section
      title="Activity indicator"
      description="The dot beside each worktree in the sidebar. A change is the latest commit, HEAD moving (commit, checkout, reset) or the newest uncommitted edit, whichever is most recent."
    >
      <SettingRow label="Active">
        {#snippet description()}<span class="dot active"></span> If changed within this many hours{/snippet}
        <input
          aria-label="Active within, in hours"
          type="number"
          class="text-field num"
          min="1"
          max="168"
          value={p.activeHours}
          oninput={(e) => +e.currentTarget.value >= 1 && set("activeHours", +e.currentTarget.value)}
          onchange={(e) => (e.currentTarget.value = String(p.activeHours))}
        />
        <span class="unit">hours</span>
      </SettingRow>
      <SettingRow label="Recently active">
        {#snippet description()}<span class="dot recent"></span> If changed within this many days{/snippet}
        <input
          aria-label="Recently active within, in days"
          type="number"
          class="text-field num"
          min="1"
          max="60"
          value={p.recentDays}
          oninput={(e) => +e.currentTarget.value >= 1 && set("recentDays", +e.currentTarget.value)}
          onchange={(e) => (e.currentTarget.value = String(p.recentDays))}
        />
        <span class="unit">days</span>
      </SettingRow>
    </Section>

    <Section
      title="New worktree folder"
      description="Where the New worktree dialog suggests putting a new worktree. You can still change it there each time."
    >
      <Field
        label="Pattern"
        error={wtValid ? null : "The pattern must include {branch}, so each worktree gets its own folder."}
      >
        <input
          aria-label="New worktree folder pattern"
          autocapitalize="off"
          autocorrect="off"
          class="text-field mono"
          spellcheck="false"
          value={wtPattern}
          oninput={(e) => setWtPattern(e.currentTarget.value)}
        />
        {#snippet help()}
          <code>{"{parent}"}</code> the folder the repo is in · <code>{"{repo}"}</code> the repo's folder name ·
          <code>{"{repoPath}"}</code> the repo itself · <code>{"{branch}"}</code> the branch name as a folder (<code>
            /
          </code>
          becomes <code>-</code>). <code>~</code> is your home folder.
        {/snippet}
      </Field>
      <div class="preview">
        <span>Preview</span>
        <code>{wtPreview}</code>
      </div>
      <Field label="Examples">
        <div class="examples">
          {#each WT_EXAMPLES as ex}
            <button class="example mono" class:on={wtPattern === ex} onclick={() => setWtPattern(ex)}>
              {ex}
            </button>
          {/each}
        </div>
      </Field>
    </Section>
  {:else if category === "fetching"}
    <Section title="Fetching">
      <SettingRow
        label="Fetch automatically"
        description="Fetches the repositories open in the window, in the background."
      >
        <Dropdown
          label="Fetch automatically"
          options={[
            { value: 0, label: "Off" },
            { value: 5, label: "Every 5 minutes" },
            { value: 15, label: "Every 15 minutes" },
            { value: 30, label: "Every 30 minutes" },
            { value: 60, label: "Every hour" },
          ]}
          value={p.autoFetchMinutes}
          onchange={(v) => set("autoFetchMinutes", v)}
          inline
        />
      </SettingRow>
      {#each p.autoFetchMinutes ? Object.entries(store.autoFetchPaused) : [] as [repo, error] (repo)}
        <Callout kind="warn">
          <div class="paused">
            <span>
              <b>{store.repoName(repo)}</b> is paused after failing 3 times in a row, and is tried again every 12 hours:
              <span title={error}>{error.split("\n")[0]}</span>
            </span>
            <button onclick={() => store.resumeAutoFetch(repo)}>Resume</button>
          </div>
        </Callout>
      {/each}
    </Section>
  {:else if category === "updates"}
    <Section
      title="Updates"
      description="You have Gyttrium {version}. New versions come from the project's GitHub releases."
    >
      <SettingRow label="Check for updates when Gyttrium starts" bind:checked={p.checkUpdates} />
      {#if store.updateReady}
        <p class="note">{store.updateReadyText}</p>
        <div>
          <button class="test" disabled={store.updateBusy} onclick={() => store.restartIntoUpdate()}>
            {windows ? "Install and restart now" : "Restart now"}
          </button>
        </div>
      {:else}
        <div>
          <button class="test" disabled={store.updateBusy} onclick={() => store.checkForUpdates(true)}>
            {store.updateBusy ? "Checking…" : "Check now"}
          </button>
        </div>
      {/if}
    </Section>
  {:else if category === "apps"}
    <Section title="Git" description="The git program Gyttrium runs.">
      <PathField
        label="Program"
        bind:value={gitDraft}
        placeholder={git ? `Automatic: ${git.autoPath}` : "Automatic"}
        onbrowse={browseGit}
        error={gitError ??
          (gitCheck?.error
            ? gitCheck.error
            : gitCheck?.tooOld
              ? `git ${gitCheck.version} at ${tildify(gitCheck.path)} is too old: Gyttrium needs git 2.31 or newer, and some features won't work.`
              : null)}
      >
        {#snippet help()}
          {#if gitCheck && !gitCheck.error}✓ git {gitCheck.version} at <code>{tildify(gitCheck.path)}</code>.{/if}
          Leave it blank to use the first <code>git</code> on your PATH.
        {/snippet}
      </PathField>
    </Section>

    <Section title="Editor" description="Used by Open in editor on a worktree, and for resolving rebase conflicts.">
      <SettingRow label="Editor">
        <Dropdown
          label="Editor"
          options={appChoices(store.editorPresets)}
          value={p.editor}
          onchange={(v) => set("editor", v)}
          inline
        />
      </SettingRow>
      {#if p.editor === "custom"}
        <Field label="Command">
          <input
            aria-label="Editor command"
            autocapitalize="off"
            autocorrect="off"
            class="text-field mono"
            spellcheck="false"
            placeholder={editorExample}
            bind:value={p.editorCustom}
          />
          {#snippet help()}
            <code>{"{path}"}</code> is replaced with the folder or file (added at the end if you leave it out), as in
            <code>{editorExample}</code>.
          {/snippet}
        </Field>
      {/if}
      {#if store.view.selectedWorktree}
        <div class="try-app">
          <span class="note">Test with <code>{tildify(store.view.selectedWorktree)}</code></span>
          <button class="test" onclick={() => store.openEditor(store.view.selectedWorktree!, p)}>Open editor</button>
        </div>
      {/if}
    </Section>

    <Section title="Terminal" description="Used by Open in Terminal on a worktree (right-click it in the sidebar).">
      <SettingRow label="Terminal">
        <Dropdown
          label="Terminal"
          options={appChoices(store.terminalPresets)}
          value={p.terminal}
          onchange={(v) => set("terminal", v)}
          inline
        />
      </SettingRow>
      {#if p.terminal === "custom"}
        <Field label="Command">
          <input
            aria-label="Terminal command"
            autocapitalize="off"
            autocorrect="off"
            class="text-field mono"
            spellcheck="false"
            placeholder={customExample}
            bind:value={p.terminalCustom}
          />
          {#snippet help()}
            <code>{"{path}"}</code> is replaced with the worktree folder (added at the end if you leave it out). Quote
            words with spaces in them, as in <code>{customExample}</code>.
          {/snippet}
        </Field>
      {/if}
      {#if store.view.selectedWorktree}
        <div class="try-app">
          <span class="note">Test with <code>{tildify(store.view.selectedWorktree)}</code></span>
          <button class="test" onclick={() => store.openTerminal(store.view.selectedWorktree!, p)}>
            Open terminal
          </button>
        </div>
      {/if}
    </Section>
  {:else}
    <p class="note">The shortcuts there are now. Custom key bindings are coming.</p>
    {#each SHORTCUTS as g}
      <Section title={g.group}>
        <div class="shortcuts">
          {#each g.items as [what, keys]}
            <span>{what}</span><kbd>{keys}</kbd>
          {/each}
        </div>
      </Section>
    {/each}
  {/if}

  {#snippet footer()}
    {#if PAGE_PREFS[category].length}
      <button
        class="reset-page"
        disabled={pageIsDefault}
        onclick={resetPage}
        title="Put this page's settings back to their defaults. Nothing changes until Apply or Save."
      >
        Restore defaults
      </button>
    {/if}
  {/snippet}
  {#snippet actions()}
    <button onclick={close}>Cancel</button>
    <button disabled={!changed || !valid} onclick={apply}>Apply</button>
    <button class="primary" disabled={!valid} onclick={() => (changed ? save() : close())}>Save</button>
  {/snippet}
</Modal>

<style>
  .page {
    justify-content: flex-start;
    gap: 8px;
    padding: 6px 10px;
    color: var(--fg-dim);
  }
  .page.on {
    background: var(--bg-sel);
    color: var(--accent);
  }
  .step {
    width: 24px;
    height: 24px;
    justify-content: center;
    border-color: var(--border-control);
    font-size: 14px;
  }
  input[type="range"] {
    width: 140px;
    accent-color: var(--accent);
  }
  .value {
    width: 44px;
    text-align: right;
    font-size: 12px;
    color: var(--fg-dim);
    font-variant-numeric: tabular-nums;
  }
  .test {
    height: 28px;
    padding: 0 12px;
    justify-content: center;
    border-color: var(--border-control);
  }
  .reset-page {
    height: 28px;
    padding: 0 12px;
  }
  .note code,
  .patterns,
  .mono {
    font-family: var(--mono);
  }
  .patterns {
    width: 100%;
    font-size: 12px;
  }
  .try {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--fg-dim);
  }
  /* Sized here; the box itself is the shared .text-field style. */
  .try input {
    flex: 1;
    min-width: 0;
  }
  .verdict {
    font-weight: 600;
    color: var(--fg-dim);
    white-space: nowrap;
  }
  .verdict.yes {
    color: var(--add);
  }
  .try-app {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }
  .num {
    width: 72px;
  }
  .unit {
    width: 36px;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .paused {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .paused > span {
    flex: 1;
  }
  .paused button {
    flex: none;
    border-color: var(--border-control);
  }
  .preview {
    display: flex;
    gap: 10px;
    align-items: baseline;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .preview code {
    font-family: var(--mono);
    color: var(--fg);
    word-break: break-all;
    user-select: text;
  }
  .examples {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
  }
  .example {
    font-size: 12px;
    color: var(--fg-dim);
    padding: 2px 6px;
  }
  .example.on {
    color: var(--accent);
    background: var(--bg-sel);
  }
  .dot {
    width: 8px;
    height: 8px;
    margin-right: 3px;
    border-radius: 50%;
    display: inline-block;
  }
  .dot.active {
    background: var(--add);
  }
  .dot.recent {
    background: color-mix(in srgb, var(--add) 45%, var(--bg-raised));
  }
  .shortcuts {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 5px 16px;
    font-size: 12.5px;
    align-items: center;
  }
  kbd {
    font-family: var(--mono);
    font-size: 11.5px;
    padding: 1px 7px;
    border: 1px solid var(--border);
    border-bottom-width: 2px;
    border-radius: 5px;
    background: var(--bg-pane);
    white-space: nowrap;
    justify-self: end;
  }
</style>
