# Gyttrium

A fast, lightweight, cross-platform git diff and history viewer built around a
worktree-based workflow: keep several branches checked out side by side, and
see what's changed in each one at a glance. Runs on Windows, macOS and Linux.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/main-dark.png">
  <img src="docs/screenshots/main-light.png" width="1464" alt="Gyttrium showing a repository's worktrees in the sidebar, the commits on a feature branch with the files it changed, and a diff of one file">
</picture>

- **Repositories and worktrees** in the sidebar, with uncommitted-change counts
  and a recent-activity dot. Add repos one at a time, clone them, create new
  ones, or watch a folder such as `~/dev` and pick up every repo inside it.
- **Branch history.** Each worktree shows its own commits since it branched,
  with an "all changes since main" view. Select one commit, a range, or any
  two commits to compare them.
- **Diffs** side by side or inline (the Monaco editor from VS Code), plus
  before/after views for images.
- **Files.** Browse the worktree, view a file's or folder's history, see
  blame, and revert or commit uncommitted changes. Make a quick edit to a
  file before committing, and preview Markdown files.
- **Everyday git management:**
  - Create, remove and park worktrees.
  - Fetch, pull, push, rename and switch branches.
  - Edit commit messages, combine commits and reset.
  - Create, push and delete tags.
  - Rebase onto another branch. Conflicts are resolved in your editor.
- **Links to GitHub, GitLab, Gitea/Forgejo, Bitbucket and Azure DevOps**,
  worked out from the remote's URL with no sign-in or extra tools. Right-click
  a file, lines in Blame, a commit, branch or tag to open or copy its link.
  Fetch a pull request by number into a branch of its own, see which
  branches have one, and open the "create pull request" link a push prints.
- **Tabs, if you want them.** Turn them on in Settings, or right-click a
  repository, worktree or branch and choose Open in New Tab. Each tab keeps
  its own repository, selection, layout and scroll positions. Tabs can be
  pinned, renamed, reordered by dragging, and given an icon: the
  repository's own, or its initials on a colour. Ctrl+Tab switches to the
  tab you used last.
- **Live updates** as files change on disk, so you can keep it open alongside
  your editor or a coding agent.

Gyttrium runs your installed `git` for everything, so your config, credential
helpers, hooks and signing work exactly as they do on the command line.

## Installing a release

Releases are on the [releases page](https://github.com/HeyJoel/gyttrium/releases).
They aren't signed by a recognised publisher, so each OS needs a small extra step the first
time. After that, Gyttrium updates itself: it checks for a new release when it
starts, or use Check for Updates… in the menu.

- **macOS:** run this in Terminal. It downloads the latest release into
  Applications and opens it. Without admin rights, it installs into the
  Applications folder in your home folder (`~/Applications`) instead:

  ```sh
  curl -fsSL https://raw.githubusercontent.com/HeyJoel/gyttrium/main/scripts/install-mac.sh | bash
  ```

  Or download the `.dmg` and copy the app into Applications (or
  `~/Applications`, which you may need to create). The first time
  you open it, macOS says it can't verify the app. Click Done, then open
  System Settings › Privacy & Security and choose Open Anyway next to the
  message about Gyttrium.
- **Windows:** download and run the `-setup.exe`. SmartScreen warns about an
  unrecognised app: choose More info › Run anyway.
- **Linux:** the `.AppImage` runs anywhere and updates itself. The `.deb`
  installs with `sudo apt install ./Gyttrium_*.deb` but doesn't auto-update.

## Getting it running

You need:

- [git](https://git-scm.com) 2.31 or newer
- [Node.js](https://nodejs.org) 20.19 or newer
- [Rust](https://rustup.rs) 1.89 or newer
- Tauri's [system dependencies](https://tauri.app/start/prerequisites/) for
  your OS:
  - **Windows:** the Microsoft C++ Build Tools, and WebView2 (already on
    Windows 11).
  - **macOS:** the Xcode Command Line Tools (`xcode-select --install`).
  - **Linux (Ubuntu 22.04 or later):**

    ```sh
    sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
      libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
    ```

Then:

```sh
git clone https://github.com/HeyJoel/gyttrium.git
cd gyttrium
npm install
npm run tauri dev
```

The first build takes a few minutes; later runs are quick.

### Installing it

To build a standalone app instead:

| OS | Build | Then |
| --- | --- | --- |
| Windows | `npm run tauri build -- --bundles nsis` | Run the installer in `src-tauri\target\release\bundle\nsis\` |
| macOS | `npm run tauri build -- --bundles app` | Copy `src-tauri/target/release/bundle/macos/Gyttrium.app` to Applications |
| Linux (Debian/Ubuntu) | `npm run tauri build -- --bundles deb` | `sudo apt install ./src-tauri/target/release/bundle/deb/*.deb` |

## Settings

Open Settings with Ctrl+, (⌘, on macOS), or from the menu: Gyttrium › Settings
on macOS, and on Windows and Linux the menu button at the top left of the
window. There you can choose:

- the text sizes and theme
- whether to use tabs, and how new tabs are titled and marked
- which files count as tests (they're grouped separately in the file list)
- where new worktrees are created
- which git, editor (VS Code, Cursor, Zed, Sublime Text or a custom command)
  and terminal to use

The Keyboard section lists the shortcuts.

## Development

```sh
npm run tauri dev              # run with hot reload
npm run check                  # type-check the frontend
npm run format                 # format the code (Prettier + rustfmt)
(cd src-tauri && cargo test)   # backend tests (use temporary repos)
```

### Releasing

Push a version tag, and `.github/workflows/release.yml` builds the installers
for all three platforms and publishes them as a GitHub release:

```sh
git tag v0.2.0 && git push origin v0.2.0
```

The tag is the version (it's stamped into `tauri.conf.json` during the build),
so there's nothing to bump first. A tag with a suffix, like `v0.2.0-beta.1`,
makes a pre-release, which installed apps don't update to.

Updates are signed with the updater key, whose public half is in
`tauri.conf.json`. The private key is kept outside the repo and stored in the
`TAURI_SIGNING_PRIVATE_KEY` repository secret. If it's lost, installed copies
can't verify new releases and have to be reinstalled by hand.

It's built with [Tauri 2](https://tauri.app). The Rust backend in
`src-tauri/src` calls the git CLI, and the frontend in `src` uses Svelte 5 and
TypeScript, with the Monaco editor for diffs.

## Licence

[MIT](LICENSE)
