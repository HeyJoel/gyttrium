import { homeDir } from "@tauri-apps/api/path";

let home = "";

/** Load the user's home folder once at startup (for display only). */
export async function initHome() {
  try {
    home = (await homeDir()).replace(/[\\/]+$/, "");
  } catch {
    home = "";
  }
}

/**
 * Show a path with the home folder as `~` (e.g. `~/dev/repo`). For display
 * only — anything passed to git or copied keeps the full path.
 */
export function tildify(p: string | null | undefined): string {
  if (!p) return "";
  if (home && (p === home || p.startsWith(home + "/") || p.startsWith(home + "\\"))) {
    return "~" + p.slice(home.length);
  }
  return p;
}

/** The last part of an absolute path (`/dev/repo` → `repo`), split on either separator. */
export function baseName(p: string): string {
  return p.split(/[\\/]/).filter(Boolean).pop() ?? p;
}
