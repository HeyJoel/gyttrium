/** Small helpers shared by the store and its views. */

import type { BranchRef } from "./types";

/** Read a JSON value saved in localStorage, filling missing fields from `fallback`. */
export function loadJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? { ...fallback, ...JSON.parse(raw) } : fallback;
  } catch {
    return fallback;
  }
}

export function saveJson(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* ignore */
  }
}

/** The remotes whose copy of the default branch is a base: in a fork, `upstream` is the project and `origin` yours. */
export const BASE_REMOTES = ["upstream", "origin"];

/**
 * The repo's default branch, as shown (`main`), and the full ref that
 * branches are compared with: a remote's copy if there is one (`upstream`'s,
 * then `origin`'s), as git's "merged" (BranchRef.merged) uses. `ref` is null
 * if there's no default branch.
 */
export function defaultBase(refs: BranchRef[]): { name: string; ref: string | null } {
  const local = refs.find((r) => r.isDefault && !r.remote);
  // A remote's copy, the project's (`upstream`) first in a fork, as the backend's BASE_REMOTES.
  const remote = BASE_REMOTES.map(
    (rm) =>
      refs.find((r) => r.remote && local && r.name === `${rm}/${local.name}`) ??
      refs.find((r) => r.isDefault && r.remote && r.name.startsWith(`${rm}/`)),
  ).find((r) => r);
  return {
    name: (local ?? refs.find((r) => r.isDefault))?.name ?? "the default branch",
    ref: remote ? `refs/remotes/${remote.name}` : local ? `refs/heads/${local.name}` : null,
  };
}

/** A local branch's upstream as it's shown: `origin/feature`. */
export function upstreamName(b: { upstreamRemote: string | null; upstreamRef: string | null }): string | null {
  if (!b.upstreamRemote || !b.upstreamRef) return null;
  return `${b.upstreamRemote}/${b.upstreamRef.replace(/^refs\/heads\//, "")}`;
}

/** An error's message, for toasts and dialogs. */
export function errMsg(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}

/** A size for people: "812 KB", "1.4 GB". */
export function formatBytes(n: number): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1024 && i < units.length - 1) {
    n /= 1024;
    i++;
  }
  return `${i === 0 || n >= 100 ? Math.round(n) : n.toFixed(1)} ${units[i]}`;
}
