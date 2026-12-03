import { copyText } from "./clipboard";
import type { MenuItem } from "./components/ContextMenu.svelte";
import { store } from "./store.svelte";

/** The standard right-click menu for a file or folder (repo-relative path). */
export function fileMenuItems(opts: { path: string; isDir: boolean; canRevert: boolean }): MenuItem[] {
  const { path, isDir, canRevert } = opts;
  const name = path.split("/").pop() || path;
  const items: MenuItem[] = [];
  // Files open in whatever app the OS associates with them.
  if (!isDir) items.push({ label: "Open", action: () => store.openFile(store.view.absolutePath(path)) });
  items.push(
    { label: "Show history…", separator: !isDir, action: () => (store.view.historyTarget = { path, isDir }) },
    ...(isDir ? [] : [{ label: "Blame…", action: () => (store.view.blameTarget = path) }]),
    { label: "Copy relative path", separator: true, action: () => copyText(path, "Copied path") },
    { label: isDir ? "Copy folder name" : "Copy file name", action: () => copyText(name, "Copied name") },
    { label: "Copy full path", action: () => copyText(store.view.absolutePath(path), "Copied full path") },
  );
  if (canRevert) {
    items.push({
      label: isDir ? "Revert changes in folder…" : "Revert changes…",
      separator: true,
      action: () => store.view.requestRevert([path], isDir ? `${path}/` : path),
    });
  }
  return items;
}

/** Right-click menu for several selected files. */
export function multiFileMenuItems(paths: string[], canRevert: boolean): MenuItem[] {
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
  return items;
}
