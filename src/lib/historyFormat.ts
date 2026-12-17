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
  return d.getFullYear() === new Date(now * 1000).getFullYear() ? dm : `${dm} ${String(d.getFullYear()).slice(2)}`;
}

export function formatDate(t: number, mode: HistoryOptions["date"]): string {
  return mode === "absolute" ? ABS.format(new Date(t * 1000)) : compactDate(t);
}

const RELATIVE = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["year", 365 * 86400],
  ["month", 30 * 86400],
  ["week", 7 * 86400],
  ["day", 86400],
  ["hour", 3600],
  ["minute", 60],
];

/** How long ago, in words: "3 hours ago", "yesterday", "5 months ago". */
export function relativeDate(t: number, now = Date.now() / 1000): string {
  const diff = now - t;
  for (const [unit, secs] of UNITS) if (diff >= secs) return RELATIVE.format(-Math.floor(diff / secs), unit);
  return "just now";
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
  /** What the label says: the name, without the remote's when the repo has only one; empty for the upstream. */
  text: string;
  /** The shown branch's upstream: just a cloud, wherever it is. */
  upstream: boolean;
  /** More of the same kind on this commit, folded into this label ("+2"); the tooltip names them. */
  others: DisplayRef[];
}

/** Version tags compared as numbers, so `v1.10` comes after `v1.9`. */
const byVersion = new Intl.Collator(undefined, { numeric: true });

/** A label's tooltip: its full name, what's folded into it, and the others on the commit like it. */
export function refTitle(r: DisplayRef): string {
  const one = (x: DisplayRef) =>
    x.upstream
      ? `${x.name}: this branch's upstream`
      : x.alsoOn.length
        ? `${x.name} (= ${x.alsoOn.join(", ")})`
        : x.name;
  return [r, ...r.others].map(one).join("\n");
}

/** What the labels are for: the history shown, and the repo's remotes. */
export interface LabelContext {
  /** The branch whose history is shown (a local name, or a remote one's full name), if any. */
  branch: string | null;
  /** Its upstream, e.g. `origin/main`, if it has one. */
  upstream: string | null;
  /** The repo's only remote, when it has just one: its branches are shown without its name. */
  oneRemote: string | null;
}

/**
 * The labels for a commit's refs, per the display options:
 * - `origin/foo` folds into `foo` when both point at the same commit (they're in sync, so one label will do).
 * - The shown branch has no label: the header names it, and its tip is always the top commit.
 * - Its upstream is a cloud with no name, and other remote branches drop the remote's name when there's
 *   only one remote.
 * - Several branches, remote branches or tags on one commit share a label ("+2"), the newest version tag
 *   first. The checked-out branch and the upstream always have their own.
 */
export function displayRefs(refs: RefLabel[], opts: HistoryOptions, ctx: LabelContext): DisplayRef[] {
  const out: DisplayRef[] = [];
  const locals = new Map<string, DisplayRef>();
  const label = (r: RefLabel): DisplayRef => {
    const base = { ...r, alsoOn: [], others: [], upstream: false };
    if (r.kind !== "remote") return { ...base, text: r.name };
    if (r.name === ctx.upstream) return { ...base, upstream: true, text: "" };
    const short = ctx.oneRemote && r.name.startsWith(ctx.oneRemote + "/");
    return { ...base, text: short ? r.name.slice(ctx.oneRemote!.length + 1) : r.name };
  };
  for (const r of refs) {
    if (r.kind === "branch" || r.kind === "head") {
      const d = label(r);
      locals.set(r.name, d);
      out.push(d);
    }
  }
  for (const r of refs) {
    if (r.kind === "remote") {
      const local = locals.get(r.name.slice(r.name.indexOf("/") + 1));
      // The shown branch has no label (below), even when it's a remote's branch folded into a local one.
      if (r.name === ctx.branch && local) continue;
      // The shown branch's upstream stays a label of its own: the branch's goes.
      if (local && r.name !== ctx.upstream) local.alsoOn.push(r.name);
      else out.push(label(r));
    } else if (r.kind === "tag") {
      out.push(label(r));
    }
  }
  // The shown branch's label goes; any other remote's copies folded into it get labels of their own.
  const at = out.findIndex(
    (r) => !!ctx.branch && r.name === ctx.branch && (r.kind === "branch" || r.kind === "remote"),
  );
  if (at >= 0) out.splice(at, 1, ...out[at].alsoOn.map((name) => label({ name, kind: "remote", current: false })));
  const shown = out.filter((r) => {
    if (r.current) return true; // always show the checked-out branch
    if (r.kind === "remote") return opts.remoteBranches;
    if (r.kind === "tag") return opts.tags;
    return opts.localBranches;
  });
  // The upstream first: of the remote labels, it's the one about the branch shown. Tags newest version first.
  const tags = shown.filter((r) => r.kind === "tag").sort((a, b) => byVersion.compare(b.name, a.name));
  const ordered = [
    ...shown.filter((r) => r.upstream),
    ...shown.filter((r) => !r.upstream && r.kind !== "tag"),
    ...tags,
  ];
  // Fold each kind into its first label, but for the checked-out branch, the upstream and HEAD.
  const grouped: DisplayRef[] = [];
  const lead = new Map<string, DisplayRef>();
  for (const r of ordered) {
    const own = r.current || r.upstream || r.kind === "head";
    const first = own ? undefined : lead.get(r.kind);
    if (first) first.others.push(r);
    else {
      if (!own) lead.set(r.kind, r);
      grouped.push(r);
    }
  }
  return grouped;
}
