/**
 * Windows and Linux: the app menu, drawn by the page.
 *
 * On macOS the native menu bar (src-tauri/src/menu.rs) holds these commands
 * and their shortcuts. Windows and Linux have no menu bar (a whole bar for
 * a few items): the title strip's menu button shows this menu instead, and
 * the page handles its shortcuts. Ids match menu.rs; both end up in onMenu in
 * +page.svelte. Keep the two in step.
 */

import { windows } from "./shortcuts.ts";

/** A shortcut with Ctrl, plus Shift or Alt if set. `key` is KeyboardEvent.key, lowercased. */
export interface Shortcut {
  key: string;
  shift?: boolean;
  alt?: boolean;
}

export interface AppCommand {
  id: string;
  label: string;
  shortcut?: Shortcut;
  /** Draw a divider above this item. */
  separator?: boolean;
}

export const APP_MENU: AppCommand[] = [
  { id: "new_tab", label: "New Tab", shortcut: { key: "t" } },
  { id: "reopen_tab", label: "Reopen Closed Tab", shortcut: { key: "t", shift: true } },
  { id: "close_tab", label: "Close Tab", shortcut: { key: "w" } },
  { id: "prev_tab", label: "Show Previous Tab", shortcut: { key: "pageup" } },
  { id: "next_tab", label: "Show Next Tab", shortcut: { key: "pagedown" } },
  { id: "go_to", label: "Go to…", shortcut: { key: "p" }, separator: true },
  { id: "find_pull_request", label: "Find Pull Request…", shortcut: { key: "o", shift: true } },
  { id: "settings", label: "Settings…", shortcut: { key: "," }, separator: true },
  { id: "check_updates", label: "Check for Updates…" },
  { id: "about", label: "About Gyttrium" },
  { id: "refresh", label: "Refresh", shortcut: { key: "r" }, separator: true },
  { id: "reload", label: "Reload Interface", shortcut: { key: "r", shift: true } },
  { id: "toggle_sidebar", label: "Toggle Sidebar", shortcut: { key: "b" }, separator: true },
  { id: "review_mode", label: "Review Mode", shortcut: { key: "enter", shift: true } },
  { id: "toggle_files", label: "Show Commits / Files", shortcut: { key: "e", shift: true } },
  { id: "search_files", label: "Filter Files", shortcut: { key: ";" } },
  { id: "ui_zoom_in", label: "Larger Text", shortcut: { key: "=" }, separator: true },
  { id: "ui_zoom_out", label: "Smaller Text", shortcut: { key: "-" } },
  { id: "ui_zoom_reset", label: "Actual Text Size", shortcut: { key: "0" } },
  { id: "diff_zoom_in", label: "Larger Diff Text", shortcut: { key: "=", alt: true }, separator: true },
  { id: "diff_zoom_out", label: "Smaller Diff Text", shortcut: { key: "-", alt: true } },
  { id: "diff_zoom_reset", label: "Actual Diff Text Size", shortcut: { key: "0", alt: true } },
  // Windows says Exit and has Alt+F4; Linux apps say Quit, with Ctrl+Q.
  windows
    ? { id: "quit", label: "Exit", separator: true }
    : { id: "quit", label: "Quit", shortcut: { key: "q" }, separator: true },
];

/** "Ctrl+Shift+R" */
export function shortcutLabel(s: Shortcut) {
  const names: Record<string, string> = { enter: "Enter", pageup: "PgUp", pagedown: "PgDn" };
  const key = names[s.key] ?? s.key.toUpperCase();
  return `Ctrl+${s.shift ? "Shift+" : ""}${s.alt ? "Alt+" : ""}${key}`;
}

/** The command a key press is the shortcut for, if any. */
export function commandFor(e: KeyboardEvent): string | null {
  if (!e.ctrlKey || e.metaKey) return null;
  // Shift+= types "+", so accept it for "=" (Shift is then part of typing it).
  const plus = e.key === "+";
  const key = plus ? "=" : e.key.toLowerCase();
  const shift = plus ? false : e.shiftKey;
  const hit = APP_MENU.find(
    (c) => c.shortcut && c.shortcut.key === key && !!c.shortcut.shift === shift && !!c.shortcut.alt === e.altKey,
  );
  return hit?.id ?? null;
}
