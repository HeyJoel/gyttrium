# Gyttrium

A lightweight git GUI built for quick navigation and easy diffs across multiple repositories, worktrees or branches. Runs on Windows, macOS and Linux.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/main-dark.png">
  <img src="docs/screenshots/main-light.png" width="1464" alt="Gyttrium showing a repository's worktrees in the sidebar, the commits on a feature branch with the files it changed, and a diff of one file">
</picture>

## Features

### Navigate

- Use the sidebar to navigate through repositories, worktrees and branches.
- Press ⌘P (Ctrl+P on Windows and Linux) to jump to any repository or worktree, or to a branch or pull request (`#123`) in the current repository.
- Identify active worktrees at a glance; park your inactive ones to hide them from view.
- View commits in a simple single-branch view, focused on your changes.
- Alternatively, use the file view to browse the working tree.
- Turn on tabs to quickly switch between multiple views.
- Open files and commits on GitHub and other hosts, in your code editor or in a terminal, or copy a path or link.
- Stays up to date as files change, so you can keep it open beside your editor or a coding agent.

### Compare

- Select a commit or range of commits to see what changed.
- Review everything a branch has changed since its base branch in a single diff.
- View historical changes by file or folder; use blame for line-level annotations.
- View diffs side by side or inline, with syntax highlighting.
- Compare images, preview Markdown files and edit files to make minor amendments.
- See a pull request's review comments under the lines they're on, then reply, resolve, or add comments of your own. This works for GitHub, through the GitHub CLI and its sign-in; turn it on per repository.

### Manage

- Manage repositories, worktrees, branches and tags.
- Fetch, auto-fetch, pull, push, rebase or merge.
- Commit or revert your working changes.
- Reword, squash or reset commits.

## Installing

Download the latest release from the
[releases page](https://github.com/HeyJoel/gyttrium/releases). Releases aren't code-signed yet, so your OS may warn you the first time you open Gyttrium. After that, it keeps itself up to date.

- **macOS:** run this in Terminal to install the latest release:

  ```sh
  curl -fsSL https://raw.githubusercontent.com/HeyJoel/gyttrium/main/scripts/install-mac.sh | bash
  ```

  If you use the `.dmg` instead, macOS will say it can't verify the app the
  first time you open it. Go to System Settings › Privacy & Security and
  choose Open Anyway.
- **Windows:** run the `-setup.exe`. When SmartScreen warns about an
  unrecognised app, choose More info › Run anyway.
- **Linux:** on Ubuntu or Debian, install the `.deb` with `sudo apt install ./Gyttrium_*.deb`. On other distributions, use the `.AppImage`. Both update themselves.

## Command line

Open a repository in Gyttrium from a terminal, optionally on a branch, commit
or pull request:

```sh
gyttrium .                       # the repository you're in
gyttrium ~/dev/app --branch main --commit 3f2a9c1
gyttrium . --pr 42               # fetch pull request 42 and show its branch
gyttrium https://github.com/owner/app/pull/42   # the same, in whichever clone of it you have
gyttrium . --pr 42 --comments    # and open its comments
```

Other apps can open the same things with a link:
`gyttrium://open?remote=https://github.com/owner/app&pr=42` (or `branch=`,
`commit=`, or `path=` for a folder on this computer). A pull request's own
page works as the `remote`, too. Add `&comments` to open the pull request's
comments as well, such as a review left for you to finish.

To add it to your PATH:

- **macOS:** `ln -s /Applications/Gyttrium.app/Contents/MacOS/gyttrium /usr/local/bin/gyttrium`
- **Windows:** add the install folder (with `gyttrium.exe`) to your PATH.
- **Linux:** the `.deb` already installs `gyttrium` in `/usr/bin`.

## Building from source

You need:

- [git](https://git-scm.com) 2.31 or newer
- [Node.js](https://nodejs.org) 20.19 or newer
- [Rust](https://rustup.rs) 1.89 or newer
- Tauri's [system dependencies](https://tauri.app/start/prerequisites/):
  - **Windows:** the Microsoft C++ Build Tools, and WebView2 (already on
    Windows 11).
  - **macOS:** the Xcode Command Line Tools (`xcode-select --install`).
  - **Linux (Ubuntu 22.04 or later):**

    ```sh
    sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
      libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
    ```

Then run it in development mode. The first build takes a few minutes.

```sh
git clone https://github.com/HeyJoel/gyttrium.git
cd gyttrium
npm install
npm run tauri dev
```

To build a standalone app instead:

| OS | Build | Then |
| --- | --- | --- |
| Windows | `npm run tauri build -- --bundles nsis` | Run the installer in `src-tauri\target\release\bundle\nsis\` |
| macOS | `npm run tauri build -- --bundles app` | Copy `src-tauri/target/release/bundle/macos/Gyttrium.app` to Applications |
| Linux (Debian/Ubuntu) | `npm run tauri build -- --bundles deb` | `sudo apt install ./src-tauri/target/release/bundle/deb/*.deb` |

## Development

Gyttrium is built with [Tauri 2](https://tauri.app). The Rust backend in
`src-tauri/src` calls the git CLI, and the frontend in `src` uses Svelte 5 and
TypeScript, with the Monaco editor for diffs. [AGENTS.md](AGENTS.md) covers
the architecture and conventions.

```sh
npm run tauri dev              # run with hot reload
npm run check                  # type-check the frontend
npm run format                 # format the code (Prettier + rustfmt)
(cd src-tauri && cargo test)   # backend tests (use temporary repos)
```

## Licence

[MIT](LICENSE)

## Review comments test

This PR exists only to test pull request comments in Gyttrium.
It will be closed without merging.

Line one of the test block, changed.
Line two of the test block.
Line three of the test block.
