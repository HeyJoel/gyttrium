<script lang="ts">
  import { store, DEFAULT_PREFS, clampDiffFontSize, clampUiScale, type Prefs } from "#lib/store.svelte.ts";
  import { compileGlobs, globToRegex } from "#lib/globs.ts";
  import { DEFAULT_WORKTREE_PATTERN, worktreeFolder } from "#lib/worktreePath.ts";
  import { tildify } from "#lib/paths.ts";
  import { alt, mac, mod, shift, windows } from "#lib/shortcuts.ts";
  import Icon from "./Icon.svelte";
  import Dropdown, { type DropdownOption } from "./Dropdown.svelte";
  import ChoiceList, { type Choice } from "./ChoiceList.svelte";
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
    { value: "redgreen", title: "Red and green", detail: "Added lines in green, removed lines in red." },
    {
      value: "blueorange",
      title: "Blue and orange",
      detail: "Added lines in blue, removed lines in orange: easier to tell apart with red-green colour blindness.",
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

  const SHORTCUTS: { group: string; items: [string, string][] }[] = [
    {
      group: "General",
      items: [
        ["Settings", `${mod},`],
        ["Refresh everything (repos, history, files)", `${mod}R`],
        ["Reload interface", `${shift}${mod}R`],
        ["Show / hide sidebar", `${mod}B`],
        ["Review mode (hide sidebar and commit list)", `${shift}${mod}↩`],
        ["Close dialog", "Esc"],
        ["Confirm dialog", `↩ · ${mod}↩ in a message box`],
        ["Commit", `${mod}↩`],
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
        ["Move selection", "↑  ↓  PgUp  PgDn"],
        ["Extend selection", `${shift}↑  ${shift}↓  ·  ${shift}click`],
        ["Add / remove a commit", `${mod}click`],
        ["Commit actions", "Right-click"],
      ],
    },
    {
      group: "Changed files",
      items: [
        ["Move / extend selection", `↑  ↓  ·  ${shift}↑  ${shift}↓`],
        ["Add / remove a file", `${mod}click`],
        ["Tick / untick selected files", "Space"],
        ["Filter: jump to list / clear", "↓ or ↩  ·  Esc"],
      ],
    },
    {
      group: "Diff",
      items: [["Next / previous change", `F7  ${shift}F7  ·  ${alt}↓  ${alt}↑`]],
    },
    {
      group: "File browser",
      items: [
        ["Open / close folder", "→  ←"],
        ["File history", "↩ or double-click"],
      ],
    },
  ];
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !store.confirm && close()} />

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Settings">
    <nav>
      <div class="title">Settings</div>
      {#each CATEGORIES as c}
        <button class:on={category === c.id} onclick={() => (category = c.id)}>
          <Icon name={c.icon} size={14} />
          {c.label}
        </button>
      {/each}
    </nav>

    <div class="main">
      <div class="content">
        <button class="close" title="Cancel (Esc)" onclick={close}>
          <Icon name="close" />
        </button>

        {#if category === "appearance"}
          <h2>Appearance</h2>
          <div class="label">Text size</div>
          <div class="setting">
            <div class="name">
              Interface
              <span class="keys">{mod}+ / {mod}− / {mod}0 · {mod}scroll</span>
            </div>
            <div class="control">
              <button onclick={() => set("uiScale", clampUiScale(p.uiScale - 0.05))} title="Smaller">−</button>
              <input
                type="range"
                min="0.7"
                max="1.6"
                step="0.05"
                value={p.uiScale}
                oninput={(e) => set("uiScale", clampUiScale(+e.currentTarget.value))}
              />
              <button onclick={() => set("uiScale", clampUiScale(p.uiScale + 0.05))} title="Larger">+</button>
              <span class="value">{Math.round(p.uiScale * 100)}%</span>
              <button
                class="reset"
                disabled={p.uiScale === DEFAULT_PREFS.uiScale}
                onclick={() => set("uiScale", DEFAULT_PREFS.uiScale)}
              >
                Reset
              </button>
            </div>
          </div>
          <div class="setting">
            <div class="name">
              Code in diff viewer
              <span class="keys">{alt}{mod}+ / {alt}{mod}− · {mod}scroll over the diff</span>
            </div>
            <div class="control">
              <button onclick={() => set("diffFontSize", clampDiffFontSize(p.diffFontSize - 0.5))} title="Smaller">
                −
              </button>
              <input
                type="range"
                min="9"
                max="24"
                step="0.5"
                value={p.diffFontSize}
                oninput={(e) => set("diffFontSize", clampDiffFontSize(+e.currentTarget.value))}
              />
              <button onclick={() => set("diffFontSize", clampDiffFontSize(p.diffFontSize + 0.5))} title="Larger">
                +
              </button>
              <span class="value">{p.diffFontSize}px</span>
              <button
                class="reset"
                disabled={p.diffFontSize === DEFAULT_PREFS.diffFontSize}
                onclick={() => set("diffFontSize", DEFAULT_PREFS.diffFontSize)}
              >
                Reset
              </button>
            </div>
          </div>
          <p class="hint">The diff code size is independent of the interface size.</p>

          <div class="label">Appearance</div>
          <div class="swatches">
            {#each [["system", "System"], ["light", "Light"], ["dark", "Dark"]] as const as [id, name]}
              <button class="swatch" class:on={p.theme === id} onclick={() => set("theme", id)}>
                {name}
              </button>
            {/each}
          </div>

          <div class="label">Theme</div>
          <div class="swatches">
            {#each [["graphite", "Graphite"], ["amber", "Amber"], ["blue", "Blue"], ["purple", "Purple"], ["teal", "Teal"]] as [id, name]}
              <button class="swatch" class:on={p.barColor === id} data-swatch={id} onclick={() => set("barColor", id)}>
                <span class="chip"></span>{name}
              </button>
            {/each}
          </div>

          <div class="label">Title strip</div>
          <div class="swatches">
            {#each [["theme", "Match theme"], ["green", "Green"], ["teal", "Teal"], ["blue", "Blue"], ["purple", "Purple"], ["red", "Red"], ["amber", "Amber"]] as [id, name]}
              <button class="swatch" class:on={p.stripColor === id} onclick={() => set("stripColor", id)}>
                {#if id !== "theme"}<span class="chip" style:background={`var(--strip-${id})`}></span>{/if}{name}
              </button>
            {/each}
          </div>

          <div class="label">Diff colours</div>
          <ChoiceList choices={DIFF_COLOR_CHOICES} bind:value={p.diffColors} label="Diff colours" />
        {:else if category === "tabs"}
          <h2>Tabs</h2>
          <label class="check">
            <input type="checkbox" bind:checked={p.tabs} />
            Open repositories in tabs
          </label>
          <p class="hint">Each tab shows its own repository, worktree or branch, with its own sidebar and layout.</p>
          <div class="label">Tab title default</div>
          <ChoiceList
            choices={titleChoices}
            bind:value={() => titleStyle(p.tabTitle) ?? "branch", (v) => set("tabTitle", v)}
            label="Tab title default"
          />
          <div class="label">Tab icon default</div>
          <ChoiceList choices={TAB_ICON_CHOICES} bind:value={p.tabIcon} label="Tab icon default" />
          <p class="hint">Right-click a tab to override these defaults.</p>
        {:else if category === "files"}
          <h2>Files</h2>
          <div class="label">Test files</div>
          <label class="check">
            <input
              type="checkbox"
              checked={p.groupTests}
              onchange={(e) => set("groupTests", e.currentTarget.checked)}
            />
            Show tests in a separate section below the other changed files
          </label>
          <p class="hint">
            Also toggled by the <Icon name="flask" size={12} /> button next to the file filter. A file counts as a test if
            its path matches any pattern below.
          </p>
          <textarea
            class="text-field mono patterns"
            spellcheck="false"
            rows="10"
            value={patterns}
            oninput={(e) => setPatterns(e.currentTarget.value)}></textarea>
          <p class="hint">
            One glob per line, matched case-sensitively against the repo-relative path: <code>**</code> any folders,
            <code>*</code>
            any characters except <code>/</code>, <code>?</code> one character. A pattern without <code>/</code> matches
            the file name anywhere. <code>#</code> starts a comment.
          </p>
          {#if invalid.length}<div class="error">Invalid: {invalid.join(", ")}</div>{/if}
          <div class="try">
            <span>Try a path</span>
            <input
              autocapitalize="off"
              autocorrect="off"
              class="text-field mono"
              spellcheck="false"
              bind:value={sample}
            />
            <span class="verdict" class:yes={sampleIsTest}>{sampleIsTest ? "test" : "not a test"}</span>
          </div>
          <div class="row-actions">
            <button
              class="reset"
              disabled={patterns === DEFAULT_PREFS.testPatterns}
              onclick={() => setPatterns(DEFAULT_PREFS.testPatterns)}
            >
              Reset patterns to defaults
            </button>
          </div>
        {:else if category === "worktrees"}
          <h2>Worktrees</h2>
          <div class="label">Activity indicator</div>
          <div class="thresholds">
            <label>
              <span class="dot active"></span> Active if changed within
              <input
                autocapitalize="off"
                autocorrect="off"
                spellcheck="false"
                type="number"
                class="text-field"
                min="1"
                max="168"
                value={p.activeHours}
                onchange={(e) => set("activeHours", Math.max(1, +e.currentTarget.value || 24))}
              />
              hours
            </label>
            <label>
              <span class="dot recent"></span> Recently active within
              <input
                autocapitalize="off"
                autocorrect="off"
                spellcheck="false"
                type="number"
                class="text-field"
                min="1"
                max="60"
                value={p.recentDays}
                onchange={(e) => set("recentDays", Math.max(1, +e.currentTarget.value || 3))}
              />
              days
            </label>
          </div>
          <p class="hint">
            The dot beside each worktree in the sidebar. A change is the latest commit, HEAD moving (commit, checkout,
            reset) or the newest uncommitted file edit, whichever is most recent.
          </p>

          <div class="label">New worktree folder</div>
          <input
            autocapitalize="off"
            autocorrect="off"
            class="text-field mono"
            spellcheck="false"
            value={wtPattern}
            oninput={(e) => setWtPattern(e.currentTarget.value)}
          />
          <p class="hint">
            Tokens: <code>{"{parent}"}</code> folder containing the repo · <code>{"{repo}"}</code> repo folder name ·
            <code>{"{repoPath}"}</code> the repo itself · <code>{"{branch}"}</code> branch name as a folder (<code>
              /
            </code>
            becomes <code>-</code>). <code>~</code> is your home folder. You can still change the folder each time in the
            New worktree dialog.
          </p>
          {#if !wtValid}<div class="error">
              The pattern must include {"{branch}"} so each worktree gets its own folder.
            </div>{/if}
          <div class="preview">
            <span>Preview</span>
            <code>{wtPreview}</code>
          </div>
          <div class="label">Examples</div>
          <div class="examples">
            {#each WT_EXAMPLES as ex}
              <button class="example mono" class:on={wtPattern === ex} onclick={() => setWtPattern(ex)}>
                {ex}
              </button>
            {/each}
          </div>
          <div class="row-actions">
            <button
              class="reset"
              disabled={wtPattern === DEFAULT_WORKTREE_PATTERN}
              onclick={() => setWtPattern(DEFAULT_WORKTREE_PATTERN)}
            >
              Reset to default
            </button>
          </div>
        {:else if category === "fetching"}
          <h2>Fetching</h2>
          <div class="label">Fetch automatically</div>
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
          />
          <p class="hint">Fetches the repositories open in the window, in the background.</p>
          {#each p.autoFetchMinutes ? Object.entries(store.autoFetchPaused) : [] as [repo, error] (repo)}
            <div class="paused">
              <p class="hint">
                <b>{store.repoName(repo)}</b> is paused after failing 3 times in a row, and is tried again every 12
                hours:
                <span title={error}>{error.split("\n")[0]}</span>
              </p>
              <button onclick={() => store.resumeAutoFetch(repo)}>Resume</button>
            </div>
          {/each}
        {:else if category === "updates"}
          <h2>Updates</h2>
          <p class="hint top">You have Gyttrium {version}. New versions come from the project's GitHub releases.</p>
          <label class="check">
            <input
              type="checkbox"
              checked={p.checkUpdates}
              onchange={(e) => set("checkUpdates", e.currentTarget.checked)}
            />
            Check for updates when Gyttrium starts
          </label>
          {#if store.updateReady}
            <p class="hint top">{store.updateReadyText}</p>
            <button class="test" disabled={store.updateBusy} onclick={() => store.restartIntoUpdate()}>
              {windows ? "Install and restart now" : "Restart now"}
            </button>
          {:else}
            <button class="test" disabled={store.updateBusy} onclick={() => store.checkForUpdates(true)}>
              {store.updateBusy ? "Checking…" : "Check now"}
            </button>
          {/if}
        {:else if category === "apps"}
          <h2>Apps</h2>
          <div class="label">Git</div>
          <p class="hint top">
            The git program Gyttrium runs. Leave blank to use the first <code>git</code> on your PATH.
          </p>
          <div class="git-row">
            <input
              autocapitalize="off"
              autocorrect="off"
              class="text-field mono"
              spellcheck="false"
              placeholder={git ? `Automatic: ${git.autoPath}` : "Automatic"}
              bind:value={gitDraft}
            />
            <button onclick={browseGit}>Browse…</button>
          </div>
          {#if gitCheck}
            {#if gitCheck.error}
              <p class="hint bad">✕ {gitCheck.error}</p>
            {:else}
              <p class="hint" class:bad={gitCheck.tooOld}>
                {gitCheck.tooOld ? "⚠" : "✓"} git {gitCheck.version} at <code>{tildify(gitCheck.path)}</code>
                {#if gitCheck.tooOld}— Gyttrium needs git 2.31 or newer; some features won't work.{/if}
              </p>
            {/if}
          {/if}
          {#if gitError}<p class="hint bad">{gitError}</p>{/if}

          <div class="label" style="margin-top: 18px">Editor</div>
          <p class="hint top">Used by “Open in editor” on a worktree, and for resolving rebase conflicts.</p>
          <Dropdown
            label="Editor"
            options={appChoices(store.editorPresets)}
            value={p.editor}
            onchange={(v) => set("editor", v)}
          />
          {#if p.editor === "custom"}
            <input
              autocapitalize="off"
              autocorrect="off"
              class="text-field mono"
              style="margin-top: 8px"
              spellcheck="false"
              placeholder={editorExample}
              bind:value={p.editorCustom}
            />
            <p class="hint">
              <code>{"{path}"}</code> is replaced with the folder or file (added at the end if you leave it out). e.g.
              <code>{editorExample}</code>
            </p>
          {/if}
          {#if store.view.selectedWorktree}
            <div class="row-actions">
              <span class="hint">Test with <code>{tildify(store.view.selectedWorktree)}</code></span>
              <button class="test" onclick={() => store.openEditor(store.view.selectedWorktree!, p)}>
                Open editor
              </button>
            </div>
          {/if}

          <div class="label" style="margin-top: 18px">Terminal</div>
          <p class="hint top">Used by “Open in Terminal” on a worktree (right-click it in the sidebar).</p>
          <Dropdown
            label="Terminal"
            options={appChoices(store.terminalPresets)}
            value={p.terminal}
            onchange={(v) => set("terminal", v)}
          />
          {#if p.terminal === "custom"}
            <input
              autocapitalize="off"
              autocorrect="off"
              class="text-field mono"
              style="margin-top: 8px"
              spellcheck="false"
              placeholder={customExample}
              bind:value={p.terminalCustom}
            />
            <p class="hint">
              <code>{"{path}"}</code> is replaced with the worktree folder (added at the end if you leave it out). Quote
              words containing spaces. e.g. <code>{customExample}</code>
            </p>
          {/if}
          {#if store.view.selectedWorktree}
            <div class="row-actions">
              <span class="hint">Test with <code>{tildify(store.view.selectedWorktree)}</code></span>
              <button class="test" onclick={() => store.openTerminal(store.view.selectedWorktree!, p)}>
                Open terminal
              </button>
            </div>
          {/if}
        {:else}
          <h2>Keyboard</h2>
          <p class="hint top">Shortcuts currently available. Custom key bindings are coming.</p>
          {#each SHORTCUTS as g}
            <div class="label">{g.group}</div>
            <div class="shortcuts">
              {#each g.items as [what, keys]}
                <span>{what}</span><kbd>{keys}</kbd>
              {/each}
            </div>
          {/each}
        {/if}
      </div>
      <div class="actions">
        <button onclick={close}>Cancel</button>
        <button disabled={!changed || !valid} onclick={apply}>Apply</button>
        <button class="primary" disabled={!valid} onclick={() => (changed ? save() : close())}>Save</button>
      </div>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 400;
    background: var(--backdrop);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    width: min(760px, 100%);
    height: min(600px, 90vh);
    background: var(--bg-raised);
    border: 1px solid var(--border-raised);
    border-radius: 10px;
    box-shadow: var(--shadow-pop);
    display: grid;
    grid-template-columns: 170px minmax(0, 1fr);
    overflow: hidden;
  }
  nav {
    background: var(--bg-pane);
    border-right: 1px solid var(--border);
    padding: 12px 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  nav .title {
    font-weight: 600;
    font-size: 14px;
    padding: 2px 8px 10px;
  }
  nav button {
    justify-content: flex-start;
    gap: 8px;
    padding: 5px 8px;
    color: var(--fg-dim);
  }
  nav button.on {
    background: var(--bg-sel);
    color: var(--accent);
  }
  .main {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .content {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 20px 20px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 10px 16px;
    border-top: 1px solid var(--border);
  }
  .actions button,
  .test {
    height: 28px;
    padding: 0 12px;
    justify-content: center;
    border-color: var(--border-control);
  }
  .close {
    position: absolute;
    top: 10px;
    right: 10px;
  }
  h2 {
    margin: 0 0 6px;
    font-size: 15px;
  }
  .label {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-dim);
    margin: 14px 0 6px;
  }
  .setting {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 16px;
    padding: 10px 0;
    border-bottom: 1px solid var(--border);
  }
  .name {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-weight: 500;
  }
  .keys {
    font-size: 11px;
    color: var(--fg-dim);
    font-weight: 400;
  }
  .control {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .control > button:not(.reset, :global(.dropdown)) {
    width: 24px;
    height: 24px;
    justify-content: center;
    border-color: var(--border-control);
    font-size: 14px;
  }
  input[type="range"] {
    width: 130px;
    accent-color: var(--accent);
  }
  .value {
    width: 44px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .reset {
    font-size: 12px;
    color: var(--accent);
  }
  .hint {
    font-size: 11.5px;
    color: var(--fg-dim);
    margin: 8px 0 0;
    line-height: 1.45;
  }
  .paused {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .paused .hint {
    flex: 1;
    margin: 8px 0 0;
    color: var(--mod);
  }
  .paused button {
    margin-top: 8px;
  }
  .hint.top {
    margin: 0 0 4px;
  }
  .hint.bad {
    color: var(--del);
  }
  .git-row {
    display: flex;
    gap: 6px;
  }
  .git-row input {
    flex: 1;
    min-width: 0;
  }
  .git-row button {
    border-color: var(--border-control);
    padding: 0 12px;
  }
  .hint code,
  .patterns {
    font-family: var(--mono);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .check input {
    margin: 0;
    accent-color: var(--accent);
  }
  .check + .test {
    margin-top: 10px;
  }
  .patterns {
    margin-top: 10px;
    font-size: 12px;
  }
  .try {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 10px;
    font-size: 12px;
    color: var(--fg-dim);
  }
  /* Sized here; the box itself is the shared .text-field style. */
  .try input {
    flex: 1;
    width: auto;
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
  .row-actions {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-top: 12px;
  }
  .primary {
    background: var(--accent);
    color: white;
    border-color: var(--accent);
  }
  .primary:disabled {
    background: var(--accent);
    opacity: 0.4;
  }
  .error {
    margin: 8px 0 0;
  }
  .text-field {
    width: 100%;
  }
  .mono {
    font-family: var(--mono);
  }
  .preview {
    display: flex;
    gap: 10px;
    align-items: baseline;
    margin-top: 10px;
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
  .swatches {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .swatch {
    gap: 7px;
    padding: 5px 10px;
    border: 1px solid var(--border-control);
    border-radius: 7px;
  }
  .swatch.on {
    border-color: var(--accent);
    background: var(--bg-sel);
    color: var(--fg);
  }
  .chip {
    width: 16px;
    height: 16px;
    border-radius: 4px;
    border: 1px solid var(--border);
  }
  [data-swatch="purple"] .chip {
    background: #e7dff6;
  }
  [data-swatch="teal"] .chip {
    background: #d3eceb;
  }
  [data-swatch="blue"] .chip {
    background: #d5e2f6;
  }
  [data-swatch="amber"] .chip {
    background: #f5e6c3;
  }
  [data-swatch="graphite"] .chip {
    background: #e1e3e7;
  }
  @media (prefers-color-scheme: dark) {
    [data-swatch="purple"] .chip {
      background: #3d3163;
    }
    [data-swatch="teal"] .chip {
      background: #1d4b4f;
    }
    [data-swatch="blue"] .chip {
      background: #213049;
    }
    [data-swatch="amber"] .chip {
      background: #4a3612;
    }
    [data-swatch="graphite"] .chip {
      background: #33363d;
    }
  }
  .thresholds {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 13px;
  }
  .thresholds label {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .thresholds input {
    width: 64px;
  }
  .dot {
    width: 8px;
    height: 8px;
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
