import { copyText } from "./clipboard";
import type { MenuItem } from "./components/ContextMenu.svelte";
import { store } from "./store.svelte";

/** The standard right-click menu for a file or folder (repo-relative path). */
export function fileMenuItems(opts: { path: string; isDir: boolean; canRevert: boolean }): MenuItem[] {
  const { path, isDir, canRevert } = opts;
  const name = path.split("/").pop() || path;
  const items: MenuItem[] = [
    { label: "Show history…", action: () => (store.historyTarget = { path, isDir }) },
    { label: "Copy relative path", separator: true, action: () => copyText(path, "Copied path") },
    { label: isDir ? "Copy folder name" : "Copy file name", action: () => copyText(name, "Copied name") },
    { label: "Copy full path", action: () => copyText(store.absolutePath(path), "Copied full path") },
  ];
  if (canRevert) {
    items.push({
      label: isDir ? "Revert changes in folder…" : "Revert changes…",
      separator: true,
      action: () => store.requestRevert([path], isDir ? `${path}/` : path),
    });
  }
  return items;
}
