import { homeDir } from "@tauri-apps/api/path";
import { windows } from "./shortcuts";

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

/** An absolute path with `/` separators and no trailing one (and on Windows, in lower case), for comparing. */
const normPath = (p: string) => {
  const n = p.replace(/[\\/]+/g, "/").replace(/\/$/, "");
  return windows ? n.toLowerCase() : n;
};

/** Whether two absolute paths name the same place, whichever separators and trailing ones they have (and on
 * Windows, whatever their case). */
export function samePath(a: string, b: string): boolean {
  return normPath(a) === normPath(b);
}

/** Whether absolute path `p` is folder `dir` or inside it (`/x/wt2` isn't inside `/x/wt`). */
export function isWithin(p: string, dir: string): boolean {
  const a = normPath(p);
  const d = normPath(dir);
  return a === d || a.startsWith(d + "/");
}
