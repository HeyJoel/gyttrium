import { copyText } from "./clipboard";
import type { MenuEntry, MenuItem } from "./components/ContextMenu.svelte";
import { store } from "./store.svelte";
import { isMarkdown } from "./markdown";
import { api } from "./api";
import { fileWebItems, lateWebItems, linesName } from "./webMenu";
import { EMPTY_TREE, WORKTREE, type Comparison, type FileChange, type FilePair } from "./types";
import type { LineMenuEvent } from "./components/DiffView.svelte";
import { mac, mod, windows } from "./shortcuts";
import { revealItemInDir } from "@tauri-apps/plugin-opener";

type FileMenuOpts = {
  path: string;
  isDir: boolean;
  canRevert: boolean;
  onDisk: boolean;
  /** The commit whose version the remote's web page should show (see `webRev`); null if it's in none. */
  rev: string | null;
  /** How it can be quick-edited (see `editAccess`). Left out: as the working copy if it's on disk. */
  edit?: EditAccess;
  /**
   * It's a row of the changed-files list. A folder there stands for the changes in it, so it has no Rename or
   * Delete, which would act on the whole folder.
   */
  inChanges?: boolean;
  /**
   * Offer "Show in Files view", for a file or folder seen outside the browser (see `revealMode`): `true` if it's
   * among the worktree's files, or `"check"` to look on disk when the menu opens.
   */
  reveal?: boolean | "check";
};

/**
 * How a file can be quick-edited: as the working copy (`rev` null), from commit `rev` if the file on disk
 * is still that commit's version (the backend checks), or not, for the reason given. Null where editing
 * doesn't come up, such as a deleted file or a branch explored without a worktree.
 */
export type EditAccess = { rev: string | null; marks?: EditMarks } | { refusal: string } | null;

/**
 * What the quick editor marks its lines against: the file at commit `rev` (at `oldPath` if it was renamed since).
 * Left out, HEAD's. Opened from
 * a comparison, it's the comparison's base, so the marks are the changes the diff showed (all changes since the
 * base branch, say); `label` names it in the editor's header.
 */
export type EditMarks = { rev: string; oldPath?: string; label: string };

/**
 * How a file in comparison `cmp`, with status `status` there, can be quick-edited. `oldPath`: its path in the
 * base, if renamed.
 */
export function editAccess(cmp: Comparison | null, status: string | undefined, oldPath?: string | null): EditAccess {
  const view = store.view;
  if (!cmp || status === "D") return null;
  const marks =
    cmp.base === "HEAD" || cmp.base === EMPTY_TREE
      ? undefined
      : { rev: cmp.base, oldPath: oldPath ?? undefined, label: cmp.label };
  const withMarks = (rev: string | null) => ({ rev, ...(marks && { marks }) });
  if (view.showsWorkingFiles(cmp)) return withMarks(null);
  if (view.viewRef || !view.selectedWorktree) return null;
  if (view.showsHeadCommit(cmp)) return withMarks(cmp.target);
  return { refusal: "Only the latest commit's files can be edited: older versions aren't on disk" };
}

/**
 * The commit a file in comparison `cmp` is linked at on the web: the one compared, HEAD for
 * uncommitted changes, and the earlier side for a deletion. Null for a file no commit has yet.
 */
export function webRev(cmp: Pick<Comparison, "base" | "target"> | null, status: string | undefined): string | null {
  if (!cmp) return "HEAD";
  if (status === "D") return cmp.base;
  if (cmp.target === WORKTREE) return status === "A" || status === "?" ? null : "HEAD";
  return cmp.target;
}

/**
 * The version of a Markdown file to preview: the working copy if it's on disk, otherwise as committed
 * at `rev` (see `webRev`). Null if it isn't Markdown or there's no version to read.
 */
export function mdPreviewSource(opts: { path: string; isDir: boolean; onDisk: boolean; rev: string | null }) {
  if (opts.isDir || !isMarkdown(opts.path)) return null;
  if (opts.onDisk) return { path: opts.path, rev: null };
  return opts.rev ? { path: opts.path, rev: opts.rev } : null;
}

/**
 * `fileMenuItems`, after asking the backend whether the file can be quick-edited, so a binary or
 * oversized file shows the item greyed out with the reason. The check reads only the file's start.
 * With `reveal: "check"`, whether the path is on disk is asked at the same time (a stat, as quick).
 * The web links follow without being waited for.
 */
export async function fileMenu(opts: FileMenuOpts): Promise<MenuEntry[]> {
  const wt = store.view.selectedWorktree;
  const edit = opts.isDir || !wt ? null : opts.edit !== undefined ? opts.edit : opts.onDisk ? { rev: null } : null;
  // If the check itself fails, offer the item; the editor reports the problem.
  const [editRefusal, reveal] = await Promise.all([
    !edit ? null : "refusal" in edit ? edit.refusal : api.textEditRefusal(wt!, opts.path, edit.rev).catch(() => null),
    opts.reveal === "check" ? !!wt && api.pathExists(wt, opts.path).catch(() => false) : !!opts.reveal,
  ]);
  const items: MenuEntry[] = fileMenuItems({ ...opts, edit, editRefusal, reveal });
  if (wt) {
    // After the open items, before Revert and Delete.
    const at = items.findIndex((i) => "label" in i && (i.label.startsWith("Revert") || i.label === "Delete…"));
    const web = lateWebItems(store.view.selectedRepo, fileWebItems(wt, opts.rev, opts.path, opts.isDir));
    items.splice(at < 0 ? items.length : at, 0, web);
  }
  return items;
}

/**
 * Whether a path with status `status` in comparison `cmp` is among the worktree's files, so the file browser can
 * show it: the comparison's newer side is the files on disk or the latest commit's, and it isn't a deletion. The
 * same as where quick edit is offered.
 */
export function inWorktree(cmp: Comparison | null, status: string | undefined) {
  const view = store.view;
  return (view.showsWorkingFiles(cmp) || view.showsHeadCommit(cmp)) && status !== "D";
}

/**
 * Whether a path in comparison `cmp` can be shown in the file browser (`FileMenuOpts.reveal`): at once if it's
 * among the worktree's files (`inWorktree`); for an older commit's, or a deletion, if something is at that path
 * on disk now (a file moved since isn't followed). Never for a branch explored without a worktree.
 */
export function revealMode(cmp: Comparison | null, status: string | undefined): boolean | "check" {
  const view = store.view;
  if (!cmp || view.viewRef || !view.selectedWorktree) return false;
  return inWorktree(cmp, status) || "check";
}

/** The quick-edit, preview, rename and delete shortcuts, as shown in menus. */
export const quickEditKey = `${mod}E`;
export const previewKey = mac ? "⇧⌘V" : "Ctrl+Shift+V";
export const renameKey = "F2";
/** ⌘⌫ on macOS, as in Finder; plain Backspace would be too easy to press by mistake. */
export const deleteKey = mac ? "⌘⌫" : "Delete";

/** Whether a keydown is ⌘ (Ctrl elsewhere) with `key`, with Shift only if `shift`, and no other modifier. */
function isCmdKey(e: KeyboardEvent, key: string, shift = false) {
  const cmd = mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
  return cmd && e.shiftKey === shift && !e.altKey && e.key.toLowerCase() === key;
}

/** Whether a keydown is the quick-edit shortcut (⌘E on macOS, Ctrl+E elsewhere). */
export const isQuickEditKey = (e: KeyboardEvent) => isCmdKey(e, "e");

/** Whether a keydown is the Markdown preview shortcut (⇧⌘V on macOS, Ctrl+Shift+V elsewhere, as in VS Code). */
export const isPreviewKey = (e: KeyboardEvent) => isCmdKey(e, "v", true);

const noMods = (e: KeyboardEvent) => !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey;

/** Whether a keydown is the rename shortcut (F2). */
export const isRenameKey = (e: KeyboardEvent) => e.key === "F2" && noMods(e);

/** Whether a keydown is the delete shortcut (⌘⌫ on macOS, Delete elsewhere). */
export const isDeleteKey = (e: KeyboardEvent) => (mac ? isCmdKey(e, "backspace") : e.key === "Delete" && noMods(e));

/**
 * Opens a file (repo-relative) in the quick editor, as the menu item does, or says in a toast why it
 * can't be, such as a binary or oversized file. `access` says how (see `editAccess`): by default, as
 * the working copy.
 */
export async function quickEdit(path: string, line?: number, access: EditAccess = { rev: null }) {
  const view = store.view;
  const wt = view.selectedWorktree;
  if (!wt || !access) return;
  if ("refusal" in access) return store.showToast(access.refusal, 3500);
  // If the check itself fails, open it anyway; the editor reports the problem.
  const refusal = await api.textEditRefusal(wt, path, access.rev).catch(() => null);
  if (store.view !== view) return;
  if (refusal) store.showToast(refusal, 3500);
  else view.editTarget = { path, line, marks: access.marks };
}

/** Opens a file's Markdown preview (see `mdPreviewSource`), as the menu item does, or says why there's none. */
export function previewMarkdown(opts: Parameters<typeof mdPreviewSource>[0]) {
  const source = mdPreviewSource(opts);
  if (source) store.view.mdPreviewTarget = source;
  else if (opts.isDir) return;
  else if (!isMarkdown(opts.path)) store.showToast("Only Markdown files have a preview", 2500);
  else store.showToast("This version of the file can't be previewed", 2500);
}

/** What the OS calls its file manager, for "Open in Finder". */
const fileManager = mac ? "Finder" : windows ? "Explorer" : "file manager";

/**
 * The "open elsewhere" group of a right-click menu, the same in every menu (repo, worktree, file): Open in
 * <editor>, Open in <terminal> (a folder) and Open in Finder (a folder opens there; a file is shown in its
 * folder). `path` is absolute and on disk. A file's plain Open isn't here: it opens the file itself, so it sits
 * with Quick edit at the top of the file menu.
 */
export function openElsewhereItems(path: string, isDir: boolean): MenuItem[] {
  const items: MenuItem[] = [
    { label: `Open in ${store.editorName}`, separator: true, action: () => store.openEditor(path) },
  ];
  if (isDir) items.push({ label: `Open in ${store.terminalName}`, action: () => store.openTerminal(path) });
  items.push({
    label: `Open in ${fileManager}`,
    action: () => (isDir ? store.openFile(path) : revealItemInDir(path).catch(() => {})),
  });
  return items;
}

/**
 * The standard right-click menu for a file or folder (repo-relative path).
 * `onDisk`: it's in the working copy, so it can be renamed and opened there.
 * `edit`: whether it can be quick-edited; `editRefusal`: why not (from `fileMenu`), which greys the item out.
 */
function fileMenuItems(opts: FileMenuOpts & { editRefusal?: string | null }): MenuItem[] {
  const { path, isDir, canRevert, onDisk, edit, editRefusal, inChanges, reveal } = opts;
  const manage = onDisk && !(inChanges && isDir);
  const name = path.split("/").pop() || path;
  const items: MenuItem[] = [];
  if (edit && !isDir) {
    items.push({
      label: "Quick edit…",
      hint: quickEditKey,
      disabled: !!editRefusal,
      title: editRefusal ?? undefined,
      action: () => (store.view.editTarget = { path, marks: edit && "rev" in edit ? edit.marks : undefined }),
    });
  }
  // Opens the file itself (in the app the OS picks for it), so it's with Quick edit rather than the other opens.
  if (!isDir) items.push({ label: "Open", action: () => store.openFile(store.view.absolutePath(path)) });
  const preview = mdPreviewSource(opts);
  if (preview) {
    items.push({ label: "Preview…", hint: previewKey, action: () => (store.view.mdPreviewTarget = preview) });
  }
  if (manage) {
    items.push({ label: "Rename…", hint: renameKey, action: () => (store.view.renameTarget = { path, isDir }) });
  }
  if (reveal) {
    items.push({ label: "Show in Files view", separator: true, action: () => store.view.revealInFiles(path, isDir) });
  }
  items.push(
    {
      label: "Show history…",
      separator: !reveal,
      action: () => (store.view.historyTarget = { path, isDir }),
    },
    ...(isDir ? [] : [{ label: "Blame…", action: () => (store.view.blameTarget = { path }) }]),
    { label: "Copy relative path", separator: true, action: () => copyText(path, "Copied path") },
    { label: isDir ? "Copy folder name" : "Copy file name", action: () => copyText(name, "Copied name") },
    { label: "Copy full path", action: () => copyText(store.view.absolutePath(path), "Copied full path") },
    ...(onDisk ? openElsewhereItems(store.view.absolutePath(path), isDir) : []),
  );
  if (canRevert) {
    items.push({
      label: isDir ? "Revert changes in folder…" : "Revert changes…",
      separator: true,
      action: () => store.view.requestRevert([path], isDir ? `${path}/` : path),
    });
  }
  if (manage) {
    items.push({
      label: "Delete…",
      hint: deleteKey,
      separator: !canRevert,
      action: () => store.view.requestDelete([path], isDir),
    });
  }
  return items;
}

/** Right-click menu for several selected files. `onDisk`: they're working files that can be deleted. */
export function multiFileMenuItems(paths: string[], canRevert: boolean, onDisk = false): MenuItem[] {
  const names = paths.map((p) => p.split("/").pop() || p);
  const items: MenuItem[] = [
    { label: `Copy ${paths.length} relative paths`, action: () => copyText(paths.join("\n"), "Copied paths") },
    { label: `Copy ${paths.length} file names`, action: () => copyText(names.join("\n"), "Copied names") },
    {
      label: `Copy ${paths.length} full paths`,
      action: () => copyText(paths.map((p) => store.view.absolutePath(p)).join("\n"), "Copied full paths"),
    },
  ];
  if (canRevert) {
    items.push({
      label: `Revert ${paths.length} files…`,
      separator: true,
      action: () => store.view.requestRevert(paths, `${paths.length} files`),
    });
  }
  if (onDisk) {
    items.push({
      label: `Delete ${paths.length} files…`,
      hint: deleteKey,
      separator: !canRevert,
      action: () => store.view.requestDelete(paths),
    });
  }
  return items;
}

/**
 * Whether a working file differs from HEAD, whose line numbers the web links use. The pair on screen
 * answers it when its base is HEAD. Against an older base (all changes since a branch's start), HEAD's
 * copy is read the same way as the diff's sides.
 */
async function differsFromHead(
  wt: string,
  cmp: Pick<Comparison, "base">,
  path: string,
  pair: FilePair,
): Promise<boolean> {
  if (cmp.base === "HEAD") return pair.original.text !== pair.modified.text;
  const head = await api.getFilePair(wt, "HEAD", WORKTREE, path, null).catch(() => null);
  return !head || head.original.text !== head.modified.text;
}

/**
 * The right-click menu for a diff's text (`DiffView`'s `onLineMenu`): links to the lines clicked, Copy,
 * and quick edit and blame at the line. `file` and `pair` are the diff shown, of comparison `cmp`;
 * `onDisk`: its new side is the working copy; `edit`, if given, says instead how the new side can be
 * quick-edited (see `editAccess`). `closeFirst` closes the dialog the diff is in before another opens,
 * as dialogs don't stack.
 */
export function diffLineItems(
  e: LineMenuEvent,
  ctx: {
    cmp: Pick<Comparison, "base" | "target">;
    file: FileChange;
    pair: FilePair;
    onDisk: boolean;
    edit?: EditAccess;
    closeFirst?: () => void;
  },
): MenuEntry[] {
  const { cmp, file, pair, onDisk, closeFirst } = ctx;
  const edit = ctx.edit !== undefined ? ctx.edit : onDisk ? { rev: null } : null;
  const wt = store.view.selectedWorktree;
  if (!wt) return [];
  const items: MenuEntry[] = [];
  const old = e.side === "original";
  // A side with no file (an added file's old side, a deleted one's new side) has no lines to point at.
  const lines = (old ? pair.original : pair.modified).missing ? null : e.lines;
  const path = old ? (file.oldPath ?? file.path) : file.path;
  if (lines) {
    // The old side is in the base commit. The new side is in the target, or for uncommitted changes the
    // working copy, whose line numbers match HEAD's only if the file hasn't changed.
    const rev = old ? (cmp.base === EMPTY_TREE ? null : cmp.base) : webRev(cmp, file.status);
    const dirty = !old && cmp.target === WORKTREE && differsFromHead(wt, cmp, path, pair);
    const what = linesName(lines);
    const links = Promise.all([fileWebItems(wt, rev, path, false, lines, what), dirty]).then(([list, dirty]) =>
      list.map((i) => ({
        ...i,
        ...(dirty && {
          disabled: true,
          title: "The file has uncommitted changes, so these line numbers don't match any commit",
        }),
      })),
    );
    items.push(lateWebItems(store.view.selectedRepo, links, { what, separator: false }));
  }
  items.push({ label: "Copy", separator: true, disabled: !e.selection, action: () => copyText(e.selection) });
  if (lines) {
    const line = lines[0];
    // The new side of a working file is what's on disk, as is the latest commit's if unchanged since.
    if (!old && edit) {
      items.push({
        label: `Quick edit at line ${line}`,
        disabled: "refusal" in edit,
        title: "refusal" in edit ? edit.refusal : undefined,
        action: () => {
          closeFirst?.();
          quickEdit(path, line, edit);
        },
      });
    }
    // Blame the version shown: the working copy, or the commit on this side. Git can't blame a file it
    // doesn't track.
    const rev = old ? cmp.base : cmp.target === WORKTREE ? null : cmp.target;
    if (rev !== EMPTY_TREE && (old || file.status !== "?")) {
      items.push({
        label: `Blame at line ${line}`,
        action: () => {
          closeFirst?.();
          store.view.blameTarget = { path, rev, line };
        },
      });
    }
  }
  return items;
}
