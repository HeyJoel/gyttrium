# Working on Gyttrium

Notes for AI coding agents (and humans) picking up this codebase. Read
`README.md` first for what the app does.

## Commands

```sh
npm install
npm run tauri dev              # run the app with hot reload (Rust changes rebuild and relaunch)
npm run check                  # type-check Svelte/TS; must show 0 errors and 0 warnings
npm run format                 # format the frontend (Prettier) and backend (rustfmt)
(cd src-tauri && cargo test)   # backend tests; they create throwaway git repos in the temp dir
(cd src-tauri && cargo build)  # quick compile check; must be warning-free
npm run tauri build -- --bundles app   # release build (deb / nsis on Linux / Windows)
```

Before calling a change done, all of these must pass. CI
(`.github/workflows/ci.yml`) runs the same checks on Windows, macOS and
Linux:

- `npm run format:check`
- `npm run check` with no errors or warnings
- `cargo test`
- `cargo build` with no warnings

## Architecture

It's a Tauri 2 app. The Rust backend does all git and filesystem work; the
Svelte 5 frontend renders it.

### Backend (`src-tauri/src`)

| File | What's in it |
| --- | --- |
| `lib.rs` | App state, the persisted config (`repos.json` in the app config dir), and every `#[tauri::command]` (thin wrappers that call into the modules below). Also the `generate_handler!` list. |
| `git.rs` | `command()` / `run` / `run_with` / `run_str`: the only way to call git. Log, commit details, changed files, file contents, branches, worktree list and status. Git binary selection and version check. |
| `files.rs` | File browser listing, dirty paths, path history, blame, revert, commit, and finding a repo's icon. |
| `forge.rs` | Remotes' web pages: works out a remote's site (GitHub, GitLab, Gitea/Forgejo, Bitbucket, Azure DevOps or other) and repo home page from its URL, which remote has a commit (`web_target`), and the refs pull requests are published under. No APIs. A kind can be set by hand per remote (`remote.<name>.gyttriumWeb`). ssh host aliases are resolved with `ssh -G` (which doesn't connect, but does run `Match exec` commands from the user's config, as ssh does on every fetch), so it's skipped for well-known hosts and cached per host for the session. |
| `review/` | Pull request comments: reading a pull request's threads and conversation, replying, editing, resolving, reacting and posting reviews. Every call goes through the site's own command-line tool (`gh` for GitHub, in `github.rs`), so the app never handles a credential; `cli.rs` finds and runs it. `mod.rs` holds the model every site's provider fills in, and the name of the per-repo setting (`gyttrium.reviewRemote` in the repo's config, set in Repository settings; unset is off). A site without such a tool (Bitbucket) isn't supported. |
| `rewrite.rs` | History rewriting: reword, squash and reset. Uses `commit-tree` plus a checked `update-ref`, never an interactive rebase. |
| `manage/` | Everything that changes repos, worktrees and refs, one file per topic: `repos.rs` (scan folders, clone, create), `worktrees.rs`, `branches.rs`, `tags.rs`, `remote.rs` (fetch/pull/push), `settings.rs` (the Repository settings dialog: remotes, push remote, pull request comments and commit identity, saved together), `rebase.rs` and `merge.rs` (both stop on conflicts for the banner, `OperationBanner.svelte`). `mod.rs` holds what they share: running a long git command with streaming output, and checking new ref names. |
| `watcher.rs` | File watching (`notify`). Emits debounced `fs-change` events per worktree, classified as git-dir vs working-file changes. |
| `roots.rs` | Watches "watched folders" for repos appearing or disappearing (`repos-changed`). |
| `launch.rs` | Opening from other apps: reads a `gyttrium://open?…` link or a command line into an `OpenRequest`, and finds what it names (the repo a path is in, a branch, a commit; a pull request is looked up and fetched by the page, `Store.showRequest`). `lib.rs` queues requests (`deliver_open_request`) for the page to take (`Store.takeOpenRequests`). On macOS links arrive through the deep-link plugin and the command line hands `open` a link; on Windows and Linux (release builds) the single-instance plugin passes a second copy's arguments to the first. |
| `menu.rs` | The native menu bar, macOS only (Windows and Linux use `lib/appMenu.ts`). Items emit a `menu` event the frontend handles. |
| `terminal.rs`, `editor.rs` | "Open in terminal / editor": presets per OS, plus custom `{path}` command templates. |
| `sysenv.rs` | Imports the login shell's PATH at startup (GUI apps don't get it), and `which()`. |
| `titlebar.rs` | macOS only: carries out the system's title bar double-click action (zoom, minimise or nothing) when the page's title strip asks. |
| `panics.rs` | Surviving a panic (release builds unwind): `Lock::locked` takes a mutex a panic poisoned, and a panic outside a command (a watcher thread, say) is shown as a toast (`internal-error`). `blocking` reports one inside a command as its error. |
| `testutil.rs` | Test-only helpers: a scratch folder per test, and a new repo with a test identity. |

### Frontend (`src`)

| Path | What's in it |
| --- | --- |
| `routes/+page.svelte` | The main layout (sidebar · history · diff, with splitters), global keys, menu events, and the `fs-change` listeners. |
| `lib/components/TitleBar.svelte` | The window's title strip, with the tabs and, on Windows and Linux, the menu button (see "Title bar" below). |
| `lib/components/TabStrip.svelte` | The tabs and the + button, in the title strip. |
| `lib/store.svelte.ts` | The `Store` class, exported as `store`: app-wide state (`$state` / `$derived`) and actions. That's the repo list and worktrees, prefs, dialogs and toasts, network operations and live updates. Its sections are marked with `// --- name ---` comments. |
| `lib/view.svelte.ts` | The `View` class, reached as `store.view`: what the window shows. That's the selected repo, worktree or branch, its history, selection, changed files and diff, and the pane layout. It reaches app-wide state through `app`. |
| `lib/api.ts` | Typed `invoke` wrappers, one per backend command. |
| `lib/types.ts` | Shared types; these mirror the Rust structs, which serialise as camelCase. |
| `lib/sidebarMenus.ts`, `lib/fileMenu.ts`, `lib/paneMenu.ts` | Right-click menus built outside their components: the sidebar's (repo, worktree, branch, tag, remote; the sidebar opens their dialogs through a callback), a file's, and the history pane's. |
| `lib/forge.ts`, `lib/webMenu.ts` | Web links: the URL patterns for each kind of site (`forge.ts`), and the shared "Open on GitHub" / "Copy GitHub link" menu items (`webMenu.ts`). |
| `lib/review.svelte.ts`, `lib/components/review/` | Pull request comments. `ReviewSession` is one pull request's conversation and its actions (reply, edit, resolve, new comments and the review they're posted in), shared by the conversation dialog (`PullRequestComments`) and the threads shown in diffs (`DiffPane` places them with `placeThreads`, in `DiffView` zones; a commit's diff also shows threads on lines it last changed, found with `threadOrigins`). `BranchReview` is the pull request a branch has, looked up once (`store.branchReview`, read as `store.view.review`). New comments are drafts on `Store`, kept between runs: added to a review they're pending (`ReviewSession.pending`) until `FinishReviewDialog` submits it. |
| `lib/goTo.ts`, `lib/components/GoToDialog.svelte` | Go to (⌘P / Ctrl+P): the box that jumps to a repo, a worktree of any repo, a branch of the shown repo or a pull request. `goTo.ts` matches and orders; `Store.goTo` shows a place, in the tab that already has it if there is one. Recently shown places are kept in `gw.recent` (`Store.recentPlaces`). Other repos' branches aren't read, only those visited lately. |
| `lib/markdown.ts` | Markdown to HTML for the preview (`MarkdownView.svelte`). Everything goes through DOMPurify: a README may come from anyone, and script in the webview could call the app's commands. Pull request comments render with `holdRemote`, so their images from other sites load only when clicked; the pull request's own site's load at once (`ImageSite`, from `ReviewSession.imagesFor`), its attachments read through its tool (`review_image`), since a private repo's need the sign-in. On GitHub that's the comment's rendered HTML, whose signed URLs for its attachments load without a sign-in: the attachment's own URL is behind an organization's single sign-on, which gh's token can't pass. |
| `lib/helpers.ts`, `lib/search.ts`, `lib/virtualList.ts`, `lib/paths.ts`, `lib/shortcuts.ts` | Small shared helpers: saving JSON to localStorage and error messages, filter-box matching, the visible slice of a virtualised list, path display, and the OS (`mac`, `windows`) with its shortcut labels. |
| `lib/crash.ts`, `hooks.client.ts`, `routes/+error.svelte` | The crash screen (`CrashScreen.svelte`), shown when a component throws. `+page.svelte` wraps the window in a `<svelte:boundary>` so "Try again" can recover; the hook keeps the original error, which SvelteKit otherwise reduces to `{ status, message }`. |
| `lib/components/` | UI components. `manage/` holds the dialogs (built on `manage/Modal.svelte`). |
| `lib/monaco.ts`, `lib/monaco-entry.ts` | Monaco loading. It's a slim build: only the editor contributions and languages imported in `monaco-entry.ts` are included. |
| `app.css` | Theme tokens (`--bg`, `--bg-pane`, `--bg-bar`, `--fg`, `--accent`, `--add`, `--del`, `--mod` …) and global control styles. |

## Conventions

### Git and the backend

- Call git only through `git::run*`, or `git::command_in(cwd)` when you need
  the `Command` itself (streaming output, cancelling).
  - These set `LC_ALL=C` (some output is parsed), turn off colour and
    signature display, disable terminal prompts, and hide the console window
    on Windows.
  - `command_in` also stops git starting an fsmonitor daemon on macOS,
    which would keep the app showing as running in the Dock after it quits.
  - Never use `Command::new("git")`.
- Shell out to the git CLI rather than adding libgit2/gitoxide, so users' git
  config, hooks, credential helpers and signing keep working.
- Validate anything user-supplied that becomes a git argument (refs must not
  start with `-`; use `check-ref-format` for new names). Put `--` before
  pathspecs.
- Commands that touch git or the disk are `async` and run through
  `blocking(...)` in `lib.rs`, so the UI thread never waits on git.
- Add a test in the module's `#[cfg(test)]` block (at the end of the file)
  for new git behaviour. Build temp repos with `testutil.rs`
  (`scratch_dir`, `init_repo`, `git`); the existing tests show how, including
  a bare "origin" for network operations.
- Take mutexes with `.locked()` (`panics::Lock`), not `.lock().unwrap()`, so
  one panic doesn't break everything that uses the mutex afterwards.
- Return errors as `String`s meant for people to read; they're shown in toasts
  and dialogs.

### Adding a backend command

1. Write the function in the right module.
2. Add a `#[tauri::command]` wrapper in `lib.rs`.
3. Register it in `generate_handler!`.
4. Add a typed wrapper to `lib/api.ts`, and the types to `lib/types.ts`.
5. If it uses a Tauri plugin API from the frontend, add the permission to
   `src-tauri/capabilities/default.json`.

### Frontend

- Use Svelte 5 runes only (`$state`, `$derived`, `$effect`, `$props`); no
  stores or legacy syntax.
- A getter or `$derived` may start a lookup it needs (`RepoMemo.known`,
  `Store.branchReview`), but must change no state there and then: Svelte
  throws if a derived or template does. Change it when the answer comes,
  after an `await`.
- Use `$state.raw` for big arrays from the backend (commits, files), so
  they aren't deep-proxied.
- Read state from, and send actions through, `store`. Components keep only
  local UI state.
  - Put state about what the window shows (selection, history, diff, layout)
    on `View` and read it as `store.view.x`. Put state shared by the whole app
    on `Store`.
- **Preferences:**
  - Add a field to `DEFAULT_PREFS` and change it with `store.setPref`.
  - Prefs are saved in localStorage under `gw.*` keys.
  - Settings that the backend needs, such as the git path, go in the Rust
    `Config` instead.
- **Reuse before building:** the same job should look and work the same
  everywhere.
  - Before writing a control, find where the app already does the same job.
    Use that component or class, or extend it with a prop or snippet, rather
    than copying its markup and CSS.
  - When two places do the same job differently, move both onto one shared
    piece rather than adding a third variant.
  - Make something new only for something genuinely new. Build it to be
    shared, and add it to the list below.
  - Shared pieces so far:
    - `FilterBar`: the filter row under a pane or sidebar header, with the
      pane's view controls at its right end.
    - `SegChoice`: a choice between views or modes in a header or filter
      bar, a `div.seg` of buttons as a radio group (arrow keys move it),
      each with its own tooltip and an `item` snippet for its icon or
      short word (the diff layout, Commits / Files, the review strip's
      All / Unresolved / hidden, the pull request dialog's All /
      Unresolved).
    - `OptionsMenu`: the sliders button and popover of view options at the
      end of a `FilterBar`. Its content is `.group` blocks of `.label`, `.seg`,
      `.check` and `.hint` rows.
    - `DiffControls`: a diff header's previous/next change and diff options,
      including the layout: side by side, inline, or the whole file (`DiffView`
      shows it in a plain editor, with the changes marked in the gutter).
    - `CommitTooltip`: the hover card for a commit row, and for the commit
      that last changed a diff line whose number the pointer rests on
      (`LineBlameTip`, from `DiffView`'s `onLineHover`; the side's blame is
      looked up on the first hover and kept, in `lib/lineBlame.ts`). With no
      commit it shows a `note` instead.
    - `ChoiceList`: a few options to pick one of, each with a line saying
      what it does (reset modes, the default tab icon, a review's verdict).
      One that can't be picked is listed with `disabled` (its reason) rather
      than left out. A plain list of names is a `Dropdown`.
    - `webItems` and friends (`lib/webMenu.ts`): "Open on <site>" and
      "Copy <site> link" in a right-click menu. Add new kinds of page to
      `lib/forge.ts` as URL patterns.
    - `.list-box` and `.pick-list` (styled by `manage/Modal.svelte`): a
      dialog's bordered box of rows, like a table (Remotes), and with
      `.pick-list` a table of things to tick: a `.row.head`, then a
      `.check.row` per item, in the columns the list sets in `--cols`
      (adding repos from a folder, cleaning up branches).
    - `manage/PickCategory.svelte`: one category in a clean-up dialog
      (branches, worktrees): a checkbox for the whole category with its
      count, a note, and its `.pick-list` rows on demand.
    - `GitRun` (`lib/gitRun.svelte.ts`) and `manage/RunProgress.svelte`: a
      dialog's long git command (rebase, pull, merge, push, clone), with its
      spinner, time, a bar for git's own progress lines, and the output,
      which folds away once it succeeds (`GitRun.finished`, for a dialog
      that stays open to say how it went, as Push does). git's progress
      redraws are kept as one line. `rebaseWorktree` runs a rebase with
      them.
    - `RichText` and `lib/richText.ts`: names (branches, refs, remotes) in
      dialog text, shown as code chips. Build the text with
      ``msg`Merge ${code(from)} into ${code(into)}` ``; `Confirm.message`,
      its `option.label` and `ChoiceList` details take it. Names are marked
      as values, never with characters in the text, so any name is safe.
      Tooltips and toasts stay plain text.
    - `DiffView`'s `zones`: something shown between a diff's lines (review
      threads), kept while its key and line stay the same.
    - `ChangeMarks` (`lib/changeMarks.ts`): change marks beside an editor's
      lines (bars, removal notches, scrollbar marks), with a card of the old
      lines on hover. The diff pane's whole-file view and the file editor
      (against HEAD, or the base of the comparison it was opened from, worked out by a hidden diff editor) use it.
    - `ReviewCommentView`, `ReviewBox` and `ReviewThreadCard`
      (`components/review/`): a comment, the box to write a reply in, and
      a thread, the same in the conversation dialog and in a diff.
      `Reactions` is the row of reactions under a comment or review, with
      the list to pick one from (`REACTIONS` in `lib/review.svelte.ts`).
    - `.bar-palette` (`app.css`): a small strip on the bar colour that isn't
      a header bar (a review card's header) takes the header bars' control
      colours, so its buttons' hovers and borders show on it.
    - `MenuSwatches`: a labelled row of colours (or icons) to pick one of,
      in a `ContextMenu`'s footer: a tab's icon, and the title strip menu's
      theme and strip colours. Theme colours are `--theme-<id>` and strip
      colours `--strip-<id>` (`app.css`), listed in `BAR_COLORS` and
      `STRIP_COLORS` in the store.
    - `gyttriumLinkItem` (`lib/webMenu.ts`): "Copy Gyttrium link" in a
      right-click menu, a `gyttrium://open?…` link to a repo, branch or
      commit, found by the repo's remote, so it works on any computer with
      a clone. Copied links never name a path (a branch checked out in a
      worktree opens as that worktree); links that scripts on the same
      computer build may. `Store.openRequest` opens one.
    - `manage/Modal.svelte`: every dialog's shell. A header bar (optional
      `icon`, the `title`, a dim `detail` naming what it's about, the close
      button), a body that scrolls, and a footer bar: the `footer` snippet
      (a hint or one side action) on the left, then `actions`, Cancel first
      and the main button last. `size` is `s` (440: a question or one
      field), `m` (560, the default), `l` (720: lists, settings) or `xl`
      (900 by 680, app Settings, with its pages in a `nav` column) or
      `full` (nearly the window, for a view: Quick edit, Blame, History,
      Preview, pull request comments), whose body is unpadded and whose
      controls go in the header's `extras` and `tools`. Only the top dialog
      answers Enter and Esc, and Esc leaves an open right-click menu, or a
      key something inside already handled, alone. Every dialog uses it.
    - The form kit (`components/form/`), for what goes in a dialog's body:
      - `Field`: a label (with `optional`), its control, and one line of
        `help` or, in its place, the field's `error`.
      - `PathField`: a folder path's `Field`, with Browse… beside the box.
        The dialog's `onbrowse` opens the picker and fills the box.
      - `Option`: a checkbox for one action's option, as a sentence ("Stash
        uncommitted changes first"), a `description` line, and the git
        `flag` it stands for, small and dim. Say what it does in the text,
        not in a tooltip.
      - `Segmented`: two to four short choices that need no explaining (New
        branch / Existing branch), as a radio group. An option's `color`
        shows a chip, for picking a colour (Settings' theme and title strip).
      - `SettingRow`: one setting, as in Settings and Repository settings:
        its name and a line on what it does on the left, the control on the
        right (`stacked` puts a wide one under them). With `checked` it's an
        on/off switch.
      - `Section`: a titled group, with a 15px sentence-case heading and the
        space above it to set it apart; no capitals and no dividing lines.
      - `Route`: where an action takes something, `from` → `to` as ref
        chips in the history's colours, with an optional picker in place
        (`via`: Push's remote).
      - `Callout`: a tinted box for something to notice: `info`, `warn`,
        `danger` (what's about to be lost, with its checkbox inside) or
        `error` (what just failed; no "Error:" prefix). A plain note stays
        a `.note` paragraph.
    - Main buttons are `button.primary`, or `button.danger` when they lose
      something, styled once in `app.css`: their fills (`--fill-accent`,
      `--fill-danger`) keep white text at 4.5:1 in dark mode too. Don't
      restyle their colours in a component.
    - `dialogFocus` (`lib/dialogFocus.ts`): `use:dialogFocus` on a modal
      dialog's element. It takes the focus on opening (unless the dialog
      focused a field itself), keeps Tab inside, and gives the focus back
      on closing. `manage/Modal.svelte` has it; a dialog of its own needs it.
    - `RepoMemo` (`lib/repoMemo.svelte.ts`): something looked up once per
      repo and kept (its remotes, its pull request comments setting, its
      icon), with `get` to wait for it, `known` to read it at once
      (reactively), `refresh` and `set`. A new per-repo lookup on `Store`
      should be one.
    - `Toggle`: an on/off switch with its label, for a setting in the
      Settings dialog. It's a checkbox underneath (`role="switch"`). An
      option for one action (a dialog's "Fetch first") or a view option in
      an `OptionsMenu` stays a checkbox.
    - `RepoIcon`: a repo's own icon, or its initials on a tile; a tab's icon
      (`TabIcon`) and Go to's rows show it.
    - `ContextMenu`, `Dropdown` and `ConfirmDialog` (below).
- **UI building blocks:**
  - Right-click menus use `ContextMenu` with `MenuItem[]`.
    - A menu for one thing (repo, worktree, branch, tag, commit, file) lists
      its items in groups, each after a separator, in this order: Open in
      New Tab (or a file's Quick edit, Open and Preview); its own actions; copying
      (its name, path or SHA, then Copy Gyttrium link); opening elsewhere
      (`openElsewhereItems` in `lib/fileMenu.ts`: Open in the editor, the
      terminal and Finder); its pages on the web (`webItems`); then
      anything destructive or tidying (Revert, Delete, Reset, Remove). A
      file's plain Open opens the file itself, so it goes under Quick edit.
    - A menu opens at once and never waits on a lookup for a nice-to-have
      item, such as a link to the remote's site. Pass those as `LateItems`
      (`lateWebItems` for web links): greyed-out placeholders that the
      real items replace when they arrive.
  - Dropdowns use `Dropdown`, never a native `<select>`: the OS draws a
    select's menu, so it can't match the app (on macOS its group headers are
    hard to read on the glass background).
    - Give it a `label` (its accessible name). It follows the ARIA combobox
      pattern, with arrow keys, Home/End, type-to-select, Enter and Escape.
    - Lists over 10 options get a filter box; pass `filter` to always show
      one, as branch and ref pickers do.
    - Mark kinds with `tags` (`remote`, `in worktree`) rather than groups, and
      list options that can't be picked as `disabled` rather than leaving
      them out, so it's clear why.
  - Destructive actions go through `store.confirm` (`ConfirmDialog`).
  - Dialogs that edit settings edit a draft, and nothing changes until Save;
    Cancel, Esc and closing the dialog drop it. A dialog whose settings
    change how the app looks (app Settings) also has Apply, to see them
    without closing. Don't preview as the user edits: a text size that
    changes mid-drag moves the slider out from under the pointer.
  - Feedback uses `store.showToast`.
  - Text inputs take `autocapitalize="off" autocorrect="off" spellcheck="false"`:
    they hold names, refs and paths, which macOS would otherwise capitalise
    or "correct" (a `v1.0` tag becoming `V1.0`).
  - Copying uses `copyText`; elements with a `data-copy` attribute make ⌘C /
    Ctrl+C context-aware.
- **Icons:**
  - Use `Icon.svelte` for the app's own icons.
  - Use `Codicon.svelte` for VS Code codicons, which come from Monaco's
    font; add their code points to its `CODICONS` table.
- Long lists (commits, files, file browser) are virtualised with fixed row
  heights. Keep rows at their fixed height and don't render whole lists.
- **Styling:**
  - Use the CSS variables in `app.css`; don't hard-code colours.
  - Dark mode is the main target, but light mode must stay usable.
  - Header bars are `--bar-h` tall, and their buttons are 26px with 15px
    icons. Give every header bar (pane, sidebar section, dialog title bar)
    the `toolbar` class: `app.css` styles its buttons, icons, two-way toggles
    (a `button.seg` of two spans, which a click anywhere flips), choices
    between views or modes (a `div.seg` of buttons, as a radio group, each
    with a tooltip naming its own choice: `SegChoice`; also in a `FilterBar`), dividers between
    groups of buttons (`.sep`) and colours, so a component only adds its own
    layout. Keep `button.seg` for an on/off-like pair whose one tooltip can
    describe both halves (an image diff's Side by side / Overlay).
  - A header reads: icon, bold `.title`, dim extras, `.spacer`, then actions.
    A dialog's title is the action ("History", "Push"), and what it's about
    (a path, a branch) is its `detail`, dim beside it, not a boxed `<code>`
    that looks like an input or a long title. Usage hints go in tooltips,
    not header text.
  - Text fields (`<input>` and `<textarea>`) take the `text-field` class from
    `app.css`, plus `mono` for names, refs and paths. The component sets only
    the field's size, never its padding, border or colours. Inputs inside a
    box of their own (`FilterBar`, Dropdown's filter) are the exception.
  - Layering: dialogs sit at z-index 420 and up (`Modal` at 420, plus 10 for
    each dialog under it). Anything that can open from a
    dialog (right-click menus, dropdowns, tooltips) goes above them, or it
    opens out of sight behind the dialog.

### Content Security Policy

`app.security.csp` in `tauri.conf.json` limits what the page may load and run:
scripts only from the app (Tauri hashes the page's own inline script), no
frames or plugins, images and media from the app, `data:`, `blob:` and the
web, and connections only to the app and its IPC. It's the second line of
defence behind DOMPurify. Inline styles are allowed (Svelte and Monaco set
them), which is why `dangerousDisableAssetCspModification` keeps Tauri from
adding hashes to `style-src`, which would turn `'unsafe-inline'` off. The
policy applies to built apps only (`tauri dev` loads the Vite server
directly), so check anything that loads a new kind of resource in a
`npm run tauri build -- --debug --bundles app` build.

### Cross-platform

The app targets Windows, macOS and Linux equally.

- **Paths:**
  - Absolute paths may use either separator, so split them with `/[\\/]/`.
  - Repo-relative paths from git always use `/`.
  - Build absolute paths with `store.view.absolutePath`.
- Find programs with `sysenv::which` and per-OS known locations. Don't
  hard-code one machine's paths.
- Shortcuts use Cmd on macOS and Ctrl elsewhere (check `ctrlKey || metaKey`).
  Show the right symbol (see `lib/shortcuts.ts`).
- Anything OS-specific needs a branch for each OS (`cfg!(target_os = ...)` /
  `cfg!(windows)`), or a clear error elsewhere.

### Tabs

Tabs are optional (Settings › Tabs, `prefs.tabs`).

- **Where tabs live:** each tab is a `View`. `store.views` holds them in strip
  order and `store.view` is the one on screen. Without tabs there's always
  exactly one view. With tabs there may be none; then `store.view` is an
  empty view that isn't listed, and the window shows a "New tab" button.
- **Saving:** tabs are saved under `gw.tabs` as `TabSnapshot`s (repo,
  worktree or explored branch, layout, sidebar section). Call
  `store.saveTabs()` whenever a view changes what it shows.
- **Loading:** a restored tab loads its history the first time it's shown.
  After that, `View.show()` catches it up on changes made while it was in the
  background. Only the active tab's repo is watched (`ensureWatch`).
- **Background tabs:** a tab off screen has no components, so it costs only
  its data. Beyond the `WARM_TABS` most recently used, `View.sleep()` frees
  the costly part (changed files, diff contents, cached lists) and `show()`
  loads it again. The history, selection and open file are kept, so the tab
  comes back where it was.
- **Scroll positions:** each tab gets new components, so lists keep their
  place on the view with the `keepScroll` action (`virtualList.ts`), and
  `DiffView` keeps the diff's. A new scrolling list should do the same.
  The file browser also keeps its open folders, selected row and filter on
  the view (`View.browserState`), for as long as it shows the same worktree.
- **Shared state:** anything app-wide, such as commit drafts and running
  fetches, lives on `Store`, so it survives switching and closing tabs.
  Actions that change a repo, such as a rename, update the other tabs too, or
  leave it to `show()`.
- **A tab's own look:** pinned, icon, title style and custom name live on
  `View` and are saved in its snapshot. Change them through the `store`
  actions (`setPinned`, `setTabIcon`, `setTitleStyle`, `renameTab`,
  `moveTab`), which keep pinned tabs first and save.
  - The icon (`TabIcon.svelte`) is none, the repo's initials
    on a colour, or "detect" (shown as "Repository icon"): the repo's own favicon, found by `files::repo_icon` and looked up once a session
    (`store.repoIcons`), or the repo's initials if it has none.
    New tabs take the icon set in Settings ("detect" unless changed; `prefs.tabIcon`,
    `store.newTabIcon`), which may be a colour no other tab has.
- **Keys:**
  - New, Close, Reopen and Next/Previous Tab are menu items (`menu.rs` on
    macOS, `lib/appMenu.ts` on Windows and Linux).
  - Ctrl+Tab (most recently used order, with a switcher while Ctrl is held)
    and ⌘1…9 are handled in `routes/+page.svelte`.

### Title bar

The page draws the title strip (`TitleBar`), so tabs can go in it. On macOS
and Windows it is the window's title bar; Linux keeps its native title bar,
and the strip is a bar of its own under it.

Only macOS has a menu bar (`menu.rs`). On Windows and Linux the strip has a
menu button at its left end instead, as browsers do, and the page handles
the shortcuts. Both come from `lib/appMenu.ts`; keep it in step with
`menu.rs`.

- **macOS:** `tauri.macos.conf.json` uses an overlay title bar with the title
  hidden, and moves the traffic lights down so they're centred in the 38pt
  strip (`trafficLightPosition`). Dragging the strip moves the window (the
  header drag in `routes/+page.svelte`). A double-click on its empty space
  calls `title_bar_double_click`, which follows the system setting.
- **Windows:** `tauri.windows.conf.json` turns off decorations. `TitleBar`
  draws the minimise, maximise and close buttons. `data-tauri-drag-region`
  gives dragging, Aero Snap and double-click to maximise.
- **Linux:** the native title bar moves the window, so the strip isn't a
  drag region, and it leaves out the "Gyttrium" title the native bar shows.
- **Every platform:** the strip uses CSS `zoom` to undo the interface size,
  so it stays level with the native window controls on macOS and Windows,
  and on Linux, like a browser's tab strip, stays the same size.
- **Keep the platform configs in step:** JSON merge patch replaces arrays, so
  each platform config repeats the whole `app.windows` entry. A change to the
  window in `tauri.conf.json` must be copied to both.

### Performance

The app has been tested against a synthetic repo with 60k commits and 30k
files, and needs to stay fast at that scale:

- Page the history.
- Don't use `--topo-order` for base-branch history.
- Limit how many status calls run at once.
- In long lists (commits, files, file browser, `Dropdown` options), lowercase
  filter haystacks once, not per keystroke. Short lists such as the sidebar's
  branches, tags and worktrees can lowercase as they filter; a cached copy
  would cost memory for no noticeable gain.

### Formatting

- Run `npm run format` before committing. It runs Prettier on `src` and
  `cargo fmt` on the backend, using `.prettierrc` and
  `src-tauri/rustfmt.toml` (both set to 120 columns).
- CI fails if `npm run format:check` finds unformatted files.
- If you ever reformat a lot of existing code in one go, put it in its own
  commit and add that commit's hash to `.git-blame-ignore-revs`.

### Commits

- Make one focused commit per finished change, with a plain-English subject
  and a short body saying what changed and why.
- Don't add `Co-Authored-By` or other AI attribution trailers.

### App icon

`src-tauri/icons/icon.svg` is the source artwork: a small unified diff (a
context line, a removed line, an added line, a context line, with −/+ in the
gutter) on a dark tile. It's plain shapes, with no text or fonts. After
changing it, run `npm run icons` (`scripts/icons.sh`). That regenerates every
size with `tauri icon`, deletes the `android/` and `ios/` folders it also
creates, and copies `64x64.png` to `static/favicon.png`.

`icon.svg` is drawn on Apple's grid, with the tile inside a transparent margin.
Windows draws icons nearly edge to edge, so with that margin Gyttrium looked
smaller than other apps in the taskbar. The script therefore makes the Windows
files (`icon.ico` and the `Square*Logo.png` / `StoreLogo.png` set) from a copy
of `icon.svg` with its `viewBox` cropped to the tile. Keep `icon.svg`'s
`viewBox="0 0 1024 1024"` and the tile at 100–924, or update the crop in the
script.

macOS 26 and later re-render plain `.icns` icons and wash out the artwork, so
macOS also gets `src-tauri/icons/Gyttrium.icon`, an Icon Composer icon. Its
background is the tile's dark gradient, and it has two layers, both cut from
`icon.svg`: `Assets/lines.svg` (the lines and the −/+ signs) and
`Assets/tint.svg` (the tinted backgrounds of the removed and added rows). The
layer SVGs use `viewBox="100 100 824 824"`, so the tile fills the 1024 canvas.
It's listed only in `tauri.macos.conf.json`, so other platforms never see it.

- Keep it in step with `icon.svg`. Either edit the layer SVGs and `icon.json`
  directly, or use Icon Composer (Xcode › Open Developer Tool).
- Tauri compiles it into `Assets.car` with `actool`, which needs Xcode 26 or
  later selected (`xcode-select -p`). Without it, the build logs a message,
  skips the new icon and uses `icon.icns`.
- Check a build with
  `xcrun assetutil --info src-tauri/target/release/bundle/macos/Gyttrium.app/Contents/Resources/Assets.car`.

## Releases and updates

- Pushing a `v*` tag runs `.github/workflows/release.yml`. It first runs the
  CI checks (`ci.yml`, called as a reusable workflow) on every platform, and
  builds nothing unless they all pass. Then it stamps the tag's
  version into `tauri.conf.json`, builds every platform into a draft release,
  and publishes the release once all of them succeed. A tag with a suffix,
  like `v0.2.0-beta.1`, makes a pre-release, which installed apps don't
  update to.
- The in-app updater (`checkForUpdates` in the store) reads `latest.json` from
  the latest GitHub release. Updates must be signed with the key whose public
  half is `plugins.updater.pubkey`; CI gets the private key from the
  `TAURI_SIGNING_PRIVATE_KEY` secret. The private key is kept outside the
  repo. If it's lost, installed copies can't verify new releases and have to
  be reinstalled by hand.
- After installing, the app restarts through `relaunch_after_update`. On
  macOS this waits for the old process to quit before opening the new one;
  Tauri's own restart starts a second instance, which the Dock shows apart
  from a pinned icon.
- An update can also be installed for later: macOS and Linux replace the app
  on disk while it runs, and Windows downloads it and runs the installer when
  the window closes (`installLater` in the store).
- Local builds leave `createUpdaterArtifacts` off, so they don't need the key.
  To test the updater locally, build with the key in the environment and
  `--config '{"bundle":{"createUpdaterArtifacts":true}}'`, then point a dev run
  at a local `latest.json` with a `--config` override of
  `plugins.updater.endpoints` (plus `dangerousInsecureTransportProtocol` for
  http). The version in `latest.json` must match the one the package was built
  with, or the signature check rejects it.
- Releases aren't code-signed, so `scripts/install-mac.sh` installs on macOS
  with `curl`, which avoids the browser's quarantine flag.

## Checking a UI change in the running app

There's no browser test suite. To check a UI change end to end in the real
app:

1. Start `npm run tauri dev`, logging its output to a file. Vite forwards the
   webview's `console.warn` / `console.error` output there.
2. Temporarily add a script at the top of `onMount` in `routes/+page.svelte`:

   ```ts
   setTimeout(async () => { // GWDEBUG
     const w = (ms: number) => new Promise((r) => setTimeout(r, ms));
     const out: any = {};
     try {
       // drive the UI: call store methods, dispatch clicks/contextmenu events, read the DOM
     } catch (e) { out.err = String(e); }
     console.warn("[gwdebug] " + JSON.stringify(out));
   }, 3500); // GWDEBUG
   ```

3. Save the file. Hot reload re-runs it; then grep the dev output for
   `[gwdebug]`.
4. Remove the script afterwards: `grep -rn GWDEBUG src` must find nothing.
   Restore any state you changed, such as the selected repo or the panel.

Notes:

- Use a scratch repo for anything that changes git state. Never use a repo
  the user works in.
- Don't launch external apps (editors, terminals, file managers) from tests;
  they open windows on the user's screen.
- A Rust change rebuilds and relaunches the app, so wait for the new
  `Running target/debug/gyttrium` line before reading results.
