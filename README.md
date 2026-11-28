# GitWomble

A fast, lightweight, cross-platform (macOS / Linux / Windows) git history and
diff viewer, built around worktrees.

- **Left**: repositories and their worktrees (dirty-file badges, main/locked/missing tags)
- **Middle**: the selected worktree's branch as a simple commit list. The
  branch's own commits are on top, the base branch's earlier commits are
  collapsed below them, and the changed files for the selection are underneath
- **Right**: Monaco side-by-side or inline diff

## Using it

| Action | How |
| --- | --- |
| Add repos | `+` in the Repository section: add a folder, clone a URL, or scan a folder (e.g. `~/dev`) for repos one or two levels down |
| New / remove worktrees | `+` in the Worktrees section, or right-click a worktree (remove, unlock, reveal, copy path) |
| Everything on this branch | "All changes since main" (selected by default): fork point → working tree |
| Change what the branch is compared against | The "vs" picker in the history toolbar (saved per worktree) |
| Earlier commits on main | Expand the "Earlier commits on main" divider |
| View one commit | Click it (↑/↓ to move) |
| Changes across a run of commits | Shift-click (or Shift+↑/↓): the diff covers `oldest^ → newest` |
| Pick individual commits | ⌘-click (macOS) or Ctrl-click. Two separate commits are compared with each other directly |
| Uncommitted changes | The "Uncommitted changes" row at the top (HEAD → files on disk, untracked files included) |
| Next/previous change in a diff | F7 / Shift+F7, or Alt+↓ / Alt+↑ |

| Interface text size | ⌘+ / ⌘− / ⌘0, or ⌘-scroll / pinch outside the diff (Ctrl on Linux/Windows) |
| Diff code size | ⌥⌘+ / ⌥⌘− / ⌥⌘0, or ⌘-scroll over the diff |
| Show/hide the sidebar | ⌘B |
| Settings | GitWomble › Settings… (⌘,), or File › Preferences… on Linux/Windows |
| Edit a commit message / combine commits | Right-click branch commits |
| Copy path/name, file or folder history, revert | Right-click a file or folder |
| Browse the worktree | The history/files toggle at the left of the commit list header |

The app refreshes when its window regains focus.

## Stack

- [Tauri 2](https://tauri.app): Rust backend, using the OS webview
- Rust calls the `git` CLI for all git work, so worktrees, config, credential
  helpers and attributes behave exactly as they do on the command line
  (`src-tauri/src/git.rs`). Set `GITWOMBLE_GIT` to use a specific git binary.
- Svelte 5 + SvelteKit (SPA mode) + TypeScript (`src/`)
- Monaco diff editor, loaded on first use, in a slimmed-down build with no
  language services, only syntax highlighting (`src/lib/monaco-entry.ts`)

## Development

Prerequisites: Node 20+, Rust (rustup), git, and the
[Tauri system dependencies](https://tauri.app/start/prerequisites/) for your OS.
On Ubuntu:

```sh
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

```sh
npm install
npm run tauri dev      # run with hot reload
npm run check          # type-check the frontend
(cd src-tauri && cargo test)   # backend tests (creates a temporary repo)
npm run tauri build    # release bundle (.app/.dmg, .deb/.AppImage, .msi)
```

The list of added repos is stored in the app config dir as `repos.json`
(on macOS: `~/Library/Application Support/com.gitwomble.app/`).
