# Gyttrium

A lightweight git GUI built for quick navigation and easy diffs across multiple repositories, worktrees or branches. Runs on Windows, macOS and Linux.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/main-dark.png">
  <img src="docs/screenshots/main-light.png" width="1464" alt="Gyttrium showing a repository's worktrees in the sidebar, the commits on a feature branch with the files it changed, and a diff of one file">
</picture>

## Features

### Navigate

- Use the sidebar to navigate through repositories, worktrees and branches.
- Identify active worktrees at a glance; park your inactive ones to hide them from view.
- View commits in a simple single-branch view, focused on your working changes and everything since the base branch.
- Alternatively, use the file view to browse the working tree.
- Enable tabs-mode and quickly switch between multiple views.
- Open on GitHub and other hosts, in your code editor or in a terminal, or copy a path or link.
- Updates as files change, so you can keep it open beside your editor or a coding agent.

### Compare

- Select a commit to see what it changed, or pick a range or any two commits to compare them.
- Review everything a branch has changed since its base branch in a single diff.
- View diffs side by side, inline or across the whole file, in the same editor as VS Code.
- Compare images before and after, and preview Markdown files as they'll appear.
- Trace a file or folder through its history, and use blame to see when each line changed.

### Manage

- Create worktrees for new work, and remove or park them when you're done.
- Fetch, pull and push, or check out a pull request by its number.
- Commit or revert your working changes, with a quick edit first if you need one.
- Tidy up history before you share it: reword, squash or reset commits.
- Rebase or merge onto another branch, and resolve any conflicts in your own editor.
- Rename and switch branches, and manage tags, remotes and commit identity.
- Runs your installed `git`, so your config, credential helpers, hooks and signing work just as they do on the command line.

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
