/**
 * Go to (⌘P): what the box lists and how it's ordered. The box itself is `GoToDialog.svelte`, and
 * `Store.goTo` does the going.
 */

import { matchesTerms, searchTerms } from "./search.ts";
import type { Place } from "./types.ts";

export interface GoToItem {
  kind: "repo" | "worktree" | "branch";
  /** The repo's name, or the branch (a detached worktree's commit). */
  name: string;
  /** The repo it's in, which the box lists first. */
  repoName: string;
  /** Dim after the name: a worktree's folder, if it isn't named after the branch or repo; a repo's path. */
  detail: string;
  place: Place;
  /** Everything that can be searched, lower-cased once. */
  hay: string;
  /** A repo's only worktree: its repo's row covers it, unless something other than this (lower-case) name is typed. */
  coveredBy?: string;
  /** In the repo on screen. */
  here: boolean;
  /** What's on screen now. */
  current: boolean;
  /** Seldom wanted (merged or remote branches, parked worktrees): after the others that match as well. */
  minor: boolean;
  /** Where it is in the recently visited places, the newest 0 (Infinity: not in them). */
  recent: number;
}

/** Tells places apart, for the recent list and for keeping a row highlighted as the list changes. */
export const placeKey = (p: Place) => JSON.stringify([p.repo, p.worktree ?? null, p.ref ?? null]);

/**
 * The pull request typed: "#123", "!123", "pr 123" or "mr 123". Not a bare number, which may be part of a name.
 */
export function typedPullRequest(text: string): number | null {
  const m = text.trim().match(/^(?:[#!]|[pm]r\s*[#!]?\s*)(\d+)$/i);
  const n = m ? Number(m[1]) : NaN;
  return Number.isSafeInteger(n) && n > 0 ? n : null;
}

const WORD_BREAK = /[\s/\\._-]/;

/** `text` in pieces, marking where the typed terms are in it, for picking them out in the list. */
export function highlight(text: string, terms: string[]): { text: string; hit: boolean }[] {
  const lower = text.toLowerCase();
  const hit = new Array<boolean>(text.length).fill(false);
  for (const t of terms)
    for (let at = lower.indexOf(t); at >= 0; at = lower.indexOf(t, at + 1)) hit.fill(true, at, at + t.length);
  const out: { text: string; hit: boolean }[] = [];
  for (let i = 0; i < text.length; i++) {
    const last = out[out.length - 1];
    if (last && last.hit === hit[i]) last.text += text[i];
    else out.push({ text: text[i], hit: hit[i] });
  }
  return out;
}

/** How well a term fits a name: 0 starts it, 1 starts a word in it, 2 is inside it, 3 isn't in it (the detail has it). */
function fit(name: string, term: string): number {
  let at = name.indexOf(term);
  if (at < 0) return 3;
  if (at === 0) return 0;
  for (; at > 0; at = name.indexOf(term, at + 1)) if (WORD_BREAK.test(name[at - 1])) return 1;
  return 2;
}

const KINDS = { repo: 0, worktree: 1, branch: 2 };

/** By name, as the sidebar sorts: ignoring case, with numbers in order (`v2` before `v10`). */
const byName = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: "base", numeric: true });

/** Repos and worktrees by repo, then name. Branches stay as listed, the newest first. */
const alphabetical = (a: GoToItem, b: GoToItem) =>
  a.kind === "branch" || b.kind === "branch" ? 0 : byName(a.repoName, b.repoName) || byName(a.name, b.name);

/**
 * The rows for what's typed, best first. With nothing typed: the places visited lately, the last one first (so
 * opening the box and pressing Enter goes back to it), then the repos not among them.
 */
export function goToMatches(items: GoToItem[], query: string): GoToItem[] {
  const terms = searchTerms(query);
  if (!terms.length) {
    const recent = items.filter((i) => i.recent < Infinity && !i.current).sort((a, b) => a.recent - b.recent);
    const seen = new Set(recent.map((i) => i.place.repo));
    const repos = items.filter((i) => i.kind === "repo" && !i.here && !seen.has(i.place.repo)).sort(alphabetical);
    return [...recent, ...repos];
  }
  const whole = terms.join(" ");
  const scored: { item: GoToItem; score: number }[] = [];
  for (const item of items) {
    if (!matchesTerms(item.hay, terms)) continue;
    if (item.coveredBy !== undefined && matchesTerms(item.coveredBy, terms)) continue;
    const name = item.name.toLowerCase();
    let score = terms.reduce((sum, t) => sum + fit(name, t), 0) / terms.length;
    if (name === whole) score -= 1;
    // What's on screen already is listed, but isn't where anyone is likely to be going.
    if (item.recent < Infinity && !item.current) score -= 0.75;
    if (item.here && !item.current) score -= 0.5;
    if (item.minor) score += 1;
    scored.push({ item, score });
  }
  const recency = (a: GoToItem, b: GoToItem) => (a.recent === b.recent ? 0 : a.recent - b.recent);
  return scored
    .sort(
      (a, b) =>
        a.score - b.score ||
        KINDS[a.item.kind] - KINDS[b.item.kind] ||
        recency(a.item, b.item) ||
        alphabetical(a.item, b.item),
    )
    .map((s) => s.item);
}
