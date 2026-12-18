import { api } from "./api.ts";
import { EMPTY_TREE, WORKTREE } from "./types.ts";
import type { Blame, BlameCommit, Comparison, FileChange, FilePair } from "./types.ts";

// Who last changed a line of a diff, shown on hovering its line number (`LineBlameTip`). A side's blame is
// looked up the first time one of its lines is hovered, not with the diff, and kept for the next hover.

/** One side of a diff, as git can blame it: `path` at `rev` (null: the working copy), whose text is `text`. */
export interface BlameSource {
  worktree: string;
  rev: string | null;
  path: string;
  text: string;
}

/** A diff's two sides as blame sources (null: a side git can't blame), and the commit the diff is of, if one. */
export interface DiffBlame {
  original: BlameSource | null;
  modified: BlameSource | null;
  /** The diff's new side is this commit, so its own lines are "changed in this commit". */
  target: string | null;
  /** The new side is a file git doesn't track. */
  untracked: boolean;
}

/** The blame sources for diff `pair` of `file`, in comparison `cmp` (as the line menu's "Blame at line"). */
export function diffBlame(
  worktree: string,
  cmp: Pick<Comparison, "base" | "target">,
  file: FileChange,
  pair: FilePair,
): DiffBlame {
  const o = pair.original;
  const m = pair.modified;
  const untracked = file.status === "?";
  return {
    original:
      cmp.base === EMPTY_TREE || o.missing || o.text === null
        ? null
        : { worktree, rev: cmp.base, path: file.oldPath ?? file.path, text: o.text },
    modified:
      untracked || m.missing || m.text === null
        ? null
        : { worktree, rev: cmp.target === WORKTREE ? null : cmp.target, path: file.path, text: m.text },
    target: /^[0-9a-f]{40}$/.test(cmp.target) ? cmp.target : null,
    untracked,
  };
}

/** Blames kept, most recently used last. Each is a promise, so hovers while one loads share it. */
const cache = new Map<string, Promise<Blame | null>>();
const KEEP = 16;

/**
 * Forget every blame, when a repo's git folder changes: a commit, amend or reset can move what a rev such as
 * `HEAD` names, and lines of the working copy may be committed with its text unchanged.
 */
export function forgetBlames() {
  cache.clear();
}

/** The text as git blame gives it back: LF line ends, no byte order mark, no final newline. */
const plain = (s: string) => s.replace(/^﻿/, "").replace(/\r\n/g, "\n").replace(/\n$/, "");

/** A short fingerprint of a side's text, so a file changed since (a working copy saved) is blamed again. */
let lastText: string | null = null;
let lastPrint = "";
function fingerprint(text: string): string {
  if (text === lastText) return lastPrint;
  let h = 0;
  for (let i = 0; i < text.length; i++) h = (Math.imul(h, 31) + text.charCodeAt(i)) | 0;
  lastText = text;
  lastPrint = `${text.length}:${h >>> 0}`;
  return lastPrint;
}

/**
 * The blame of a side, or null if git's version of it isn't the text shown (so its line numbers wouldn't
 * match). Rejects with git's error.
 */
function blameOf(src: BlameSource): Promise<Blame | null> {
  const key = [src.worktree, src.rev ?? "", src.path, fingerprint(src.text)].join("\0");
  let p = cache.get(key);
  if (p) cache.delete(key);
  else {
    const text = src.text;
    p = api.blameFile(src.worktree, src.rev, src.path).then((b) => (plain(b.text) === plain(text) ? b : null));
    // A failure (git busy, a lock held) is tried again on the next hover, not kept.
    const failed = p;
    failed.catch(() => cache.get(key) === failed && cache.delete(key));
    if (cache.size >= KEEP) cache.delete(cache.keys().next().value!);
  }
  cache.set(key, p);
  return p;
}

/** The commit that last changed `line` (1-based) of a side, or null if it can't be told. */
export async function blameLine(src: BlameSource, line: number): Promise<BlameCommit | null> {
  const b = await blameOf(src);
  const i = b?.lines[line - 1];
  return b && i !== undefined ? (b.commits[i] ?? null) : null;
}
