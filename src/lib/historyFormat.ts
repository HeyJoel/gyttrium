import type { HistoryOptions } from "./store.svelte";
import type { RefLabel } from "./types";

const MONTHS = new Intl.DateTimeFormat(undefined, { month: "short" });
const FULL = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
const ABS = new Intl.DateTimeFormat(undefined, {
  year: "2-digit",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
});

/**
 * Compact dates: "now", "12m", "3h", "2d" within a week, then "14 Nov" this
 * year, then "14 Nov 23".
 */
export function compactDate(t: number, now = Date.now() / 1000): string {
  const diff = now - t;
  if (diff < 60) return "now";
  if (diff < 3600) return `${Math.floor(diff / 60)}m`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h`;
  if (diff < 86400 * 7) return `${Math.floor(diff / 86400)}d`;
  const d = new Date(t * 1000);
  const dm = `${d.getDate()} ${MONTHS.format(d)}`;
  return d.getFullYear() === new Date(now * 1000).getFullYear()
    ? dm
    : `${dm} ${String(d.getFullYear()).slice(2)}`;
}

export function formatDate(t: number, mode: HistoryOptions["date"]): string {
  return mode === "absolute" ? ABS.format(new Date(t * 1000)) : compactDate(t);
}

export function fullDate(t: number): string {
  return FULL.format(new Date(t * 1000));
}

export function formatAuthor(name: string, mode: HistoryOptions["author"]): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  if (mode === "first") return words[0] ?? name;
  if (mode === "initials") {
    const letters = words.length > 1 ? [words[0], words[words.length - 1]] : words;
    return letters.map((w) => w[0]?.toUpperCase() ?? "").join("");
  }
  return name;
}

export interface DisplayRef extends RefLabel {
  /** Remote branches folded into this local one (same commit). */
  alsoOn: string[];
}

/**
 * Filter labels per the display options and fold `origin/foo` into `foo`
 * when both point at the same commit (they're in sync, so one label will do).
 */
export function displayRefs(refs: RefLabel[], opts: HistoryOptions): DisplayRef[] {
  const out: DisplayRef[] = [];
  const locals = new Map<string, DisplayRef>();
  for (const r of refs) {
    if (r.kind === "branch" || r.kind === "head") {
      const d = { ...r, alsoOn: [] };
      locals.set(r.name, d);
      out.push(d);
    }
  }
  for (const r of refs) {
    if (r.kind === "remote") {
      const local = locals.get(r.name.slice(r.name.indexOf("/") + 1));
      if (local) local.alsoOn.push(r.name);
      else out.push({ ...r, alsoOn: [] });
    } else if (r.kind === "tag") {
      out.push({ ...r, alsoOn: [] });
    }
  }
  return out.filter((r) => {
    if (r.current) return true; // always show the checked-out branch
    if (r.kind === "remote") return opts.remoteBranches;
    if (r.kind === "tag") return opts.tags;
    return opts.localBranches;
  });
}
