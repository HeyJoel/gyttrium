/**
 * Right-click menu items for a remote's web pages ("Open on GitHub", "Copy GitHub link"), shared by
 * the file, commit, branch, tag and repo menus. The links come from `forge.ts`.
 */
import { copyText } from "./clipboard";
import type { LateItems, MenuItem } from "./components/ContextMenu.svelte";
import { commitUrl, fileUrl, pullRequestIn, pullRequestName, pullRequestUrl } from "./forge";
import { api } from "./api";
import { store } from "./store.svelte";
import type { RemoteWeb } from "./types";
import { tildify } from "./paths";

type WebOpts = {
  /** Draw a divider above the items (the default). */
  separator?: boolean;
  /** Added to the copy toast and the tooltips, e.g. that the link is to a branch because the commit isn't pushed. */
  note?: string;
  /** What's linked, where the menu has more than one thing: "Open commit on GitHub", "Copy link to line 4". */
  what?: string;
};

/** "Open on <site>" and "Copy <site> link" for `url` (none if it's null). */
export function webItems(site: string, url: string | null, opts: WebOpts = {}): MenuItem[] {
  if (!url) return [];
  const { separator = true, note, what } = opts;
  const title = note ? `${url}\n(${note})` : url;
  return [
    {
      label: what ? `Open ${what} on ${site}` : `Open on ${site}`,
      separator,
      title,
      action: () => store.openWeb(url),
    },
    {
      label: what ? `Copy link to ${what}` : `Copy ${site} link`,
      title,
      action: () => copyText(url, note ? `Copied link (${note})` : "Copied link"),
    },
  ];
}

/** "Open on <site>" and "Copy <site> link", greyed out with `why` as their tooltip. */
function greyed(site: string, why: string, what?: string, separator = true): MenuItem[] {
  return webItems(site, "-", { what, separator }).map((i) => ({ ...i, disabled: true, title: why, action: () => {} }));
}

/** Greyed-out items saying why there's no link. */
const unavailable = (site: string, why: string, what?: string) => greyed(site, why, what);

/**
 * Web items worked out by `late` (`fileWebItems`, `commitWebItems`, …), for a menu that opens without
 * waiting for them: working out a link means reading refs and remotes, and a menu shouldn't wait on that.
 * Until they arrive the menu shows them greyed out, named after `repo`'s usual site (none if its
 * remotes haven't been looked up yet).
 */
export function lateWebItems(
  repo: string | null,
  late: Promise<MenuItem[]>,
  opts: { what?: string; separator?: boolean } = {},
): LateItems {
  const webs = repo ? store.knownWebs(repo) : [];
  const web = webs?.find((w) => w.remote === "origin") ?? webs?.[0];
  return {
    late: late.catch(() => []),
    placeholder: web ? greyed(web.site, "Looking for the link…", opts.what, opts.separator ?? true) : [],
  };
}

/**
 * Items for a file or folder at commit `rev` (null: it isn't in any commit, such as a new file).
 * Links to the commit when it's on the remote, else to the path on a branch there.
 */
export async function fileWebItems(
  worktree: string,
  rev: string | null,
  path: string,
  isDir: boolean,
  lines: [number, number] | null = null,
  what?: string,
): Promise<MenuItem[]> {
  const t = await api.webTarget(worktree, rev ?? "HEAD").catch(() => null);
  if (!t) return [];
  const { web } = t;
  if (!rev) return unavailable(web.site, "It isn't in a commit yet", what);
  if (t.pushed) return webItems(web.site, fileUrl(web, { sha: t.sha }, path, isDir, lines), { what });
  if (!t.fallback) return unavailable(web.site, `This commit isn't on ${web.remote} yet: push it first`, what);
  return webItems(web.site, fileUrl(web, { branch: t.fallback }, path, isDir, lines), {
    what,
    note: `as on ${web.remote}/${t.fallback}: this commit isn't pushed`,
  });
}

/** "line 4" or "lines 4–9". */
export const linesName = ([a, b]: [number, number]) => (a === b ? `line ${a}` : `lines ${a}–${b}`);

/**
 * Items for a commit: its page, and the pull request its message says it came from. `subject` is
 * enough for most sites; GitLab names the merge request in the body, which is read when needed.
 */
export async function commitWebItems(
  worktree: string,
  sha: string,
  subject: string,
  what?: string,
): Promise<MenuItem[]> {
  const t = await api.webTarget(worktree, sha).catch(() => null);
  if (!t) return [];
  const { web } = t;
  if (!t.pushed) return unavailable(web.site, `This commit isn't on ${web.remote} yet: push it first`, what);
  const items = webItems(web.site, commitUrl(web, t.sha), { what });
  const message =
    web.kind === "gitlab"
      ? ((await api.getCommitDetails(worktree, sha).catch(() => null))?.message ?? subject)
      : subject;
  const pr = pullRequestIn(message, web.kind);
  const prUrl = pr === null ? null : pullRequestUrl(web, pr);
  if (pr !== null && prUrl) {
    items.push({ label: `Open ${pullRequestName(web.kind, pr)}`, title: prUrl, action: () => store.openWeb(prUrl) });
  }
  return items;
}

/** The web page of `remote` in `repo`, if it has one. */
export async function webOf(repo: string, remote: string | null): Promise<RemoteWeb | null> {
  if (!remote) return null;
  return (await store.remoteWebs(repo)).find((w) => w.remote === remote) ?? null;
}

/**
 * A `gyttrium://open?…` link (launch.rs reads it). `path` opens it on this computer, or one with the same
 * layout; `remote`, the repo's page on the web, finds the clone on another (or offers to clone it). A path in
 * the home folder is written from `~`, so the link doesn't give away the user's name, and works for anyone
 * who keeps the repo in the same place.
 */
export function gyttriumLink(target: {
  path: string;
  remote?: string | null;
  branch?: string | null;
  commit?: string | null;
}): string {
  const q = new URLSearchParams();
  for (const key of ["path", "remote", "branch", "commit"] as const) {
    const v = key === "path" ? tildify(target.path) : target[key];
    if (v) q.set(key, v);
  }
  return `gyttrium://open?${q}`;
}

/** "Copy Gyttrium link" to a repo, worktree, branch or commit of `repo`. */
export function gyttriumLinkItem(
  repo: string | null,
  target: { path: string; branch?: string | null; commit?: string | null },
  separator = false,
): MenuItem {
  return {
    label: "Copy Gyttrium link",
    separator,
    title: "A link that opens this in Gyttrium, here or (through its remote) on another computer",
    // The remote is looked up on click, so the menu needn't wait for it.
    action: async () => {
      const web = repo ? await store.mainWeb(repo).catch(() => null) : null;
      await copyText(gyttriumLink({ ...target, remote: web?.base }), "Copied Gyttrium link");
    },
  };
}
