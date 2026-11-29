# Gyttrium

A fast, lightweight, cross-platform git diff and history viewer built around a
worktree-based workflow: keep several branches checked out side by side, and
see what's changed in each one at a glance. Runs on Windows, macOS and Linux.

- **Repositories and worktrees** in the sidebar, with uncommitted-change counts
  and a recent-activity dot. Add repos one at a time, clone them, or watch a
  folder such as `~/dev` and pick up every repo inside it.
- **Branch history.** Each worktree shows its own commits since it branched,
  with an "all changes since main" view. Select one commit, a range, or any
  two commits to compare them.
- **Diffs** side by side or inline (the Monaco editor from VS Code), plus
  before/after views for images.
- **Files.** Browse the worktree, view a file's or folder's history, see
  blame, and revert or commit uncommitted changes.
- **Everyday git management:**
  - Create, remove and archive worktrees.
  - Fetch, pull, push, rename and switch branches.
  - Edit commit messages, combine commits and reset.
  - Create, push and delete tags.
  - Rebase onto another branch. Conflicts are resolved in your editor.
- **Live updates** as files change on disk, so you can keep it open alongside
  your editor or a coding agent.

Gyttrium runs your installed `git` for everything, so your config, credential
helpers, hooks and signing work exactly as they do on the command line.

## Getting it running

You need:

- [git](https://git-scm.com) 2.31 or newer
- [Node.js](https://nodejs.org) 20.19 or newer
- [Rust](https://rustup.rs) 1.85 or newer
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

Open Settings with Ctrl+, (⌘, on macOS), or from the menu: File › Preferences
on Windows and Linux, Gyttrium › Settings on macOS. There you can choose:

- the text sizes and header colour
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

It's built with [Tauri 2](https://tauri.app). The Rust backend in
`src-tauri/src` calls the git CLI, and the frontend in `src` uses Svelte 5 and
TypeScript, with the Monaco editor for diffs.

## Licence

[MIT](LICENSE)
