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

/** An error's message, for toasts and dialogs. */
/**
 * The repo's default branch, as shown (`main`), and the full ref that
 * branches are compared with: origin's copy if there is one, as git's
 * "merged" (BranchRef.merged) uses. `ref` is null if there's no default branch.
 */
export function defaultBase(refs: BranchRef[]): { name: string; ref: string | null } {
  const local = refs.find((r) => r.isDefault && !r.remote);
  const remote =
    refs.find((r) => r.remote && local && r.name === `origin/${local.name}`) ??
    refs.find((r) => r.isDefault && r.remote && r.name.startsWith("origin/"));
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

export function errMsg(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}
