/**
 * Links to a remote's web pages (GitHub, GitLab, Gitea/Forgejo, Bitbucket, Azure DevOps), built from
 * the repo's home page and the kind of site that `forge.rs` works out from the remote's URL. There are
 * no API calls: everything here is a URL pattern. A site of kind "other" only has its home page.
 */
import type { RemoteWeb, WebKind } from "./types";

/** Encode each part of a path or ref, keeping its slashes. */
const enc = (s: string) => s.split("/").map(encodeURIComponent).join("/");
const q = encodeURIComponent;

/** A branch's page. */
export function branchUrl(w: RemoteWeb, branch: string): string | null {
  const b = enc(branch);
  switch (w.kind) {
    case "github":
      return `${w.base}/tree/${b}`;
    case "gitlab":
      return `${w.base}/-/tree/${b}`;
    case "gitea":
      return `${w.base}/src/branch/${b}`;
    case "bitbucket":
      return `${w.base}/branch/${b}`;
    case "azure":
      return `${w.base}?version=GB${q(branch)}`;
    default:
      return null;
  }
}

/** A commit's page. */
export function commitUrl(w: RemoteWeb, sha: string): string | null {
  switch (w.kind) {
    case "github":
    case "gitea":
    case "azure":
      return `${w.base}/commit/${sha}`;
    case "gitlab":
      return `${w.base}/-/commit/${sha}`;
    case "bitbucket":
      return `${w.base}/commits/${sha}`;
    default:
      return null;
  }
}

/** Where a file or folder is shown: at a commit (a permalink) or on a branch. */
export type WebRef = { sha: string } | { branch: string };

/**
 * A file's (or folder's) page at `at`, optionally with lines `from`–`to` (1-based, inclusive)
 * highlighted. `path` is repo-relative; "" is the root.
 */
export function fileUrl(
  w: RemoteWeb,
  at: WebRef,
  path: string,
  isDir = false,
  lines: [number, number] | null = null,
): string | null {
  const sha = "sha" in at;
  const ref = sha ? at.sha : enc(at.branch);
  const p = enc(path);
  const [a, b] = lines ?? [0, 0];
  const one = lines && a === b;
  switch (w.kind) {
    case "github":
      return `${w.base}/${isDir ? "tree" : "blob"}/${ref}/${p}` + (lines ? (one ? `#L${a}` : `#L${a}-L${b}`) : "");
    case "gitlab":
      return `${w.base}/-/${isDir ? "tree" : "blob"}/${ref}/${p}` + (lines ? (one ? `#L${a}` : `#L${a}-${b}`) : "");
    case "gitea":
      return (
        `${w.base}/src/${sha ? "commit" : "branch"}/${ref}/${p}` + (lines ? (one ? `#L${a}` : `#L${a}-L${b}`) : "")
      );
    case "bitbucket":
      return `${w.base}/src/${ref}/${p}` + (lines ? (one ? `#lines-${a}` : `#lines-${a}:${b}`) : "");
    case "azure": {
      const version = sha ? `GC${at.sha}` : `GB${q(at.branch)}`;
      const range = lines
        ? `&line=${a}&lineEnd=${b + 1}&lineStartColumn=1&lineEndColumn=1&lineStyle=plain&_a=contents`
        : "";
      return `${w.base}?path=${q("/" + path)}&version=${version}${range}`;
    }
    default:
      return null;
  }
}

/** The page comparing `head` with `base` (two branch names), which is also where a pull request is started. */
export function compareUrl(w: RemoteWeb, base: string, head: string): string | null {
  switch (w.kind) {
    case "github":
    case "gitea":
      return `${w.base}/compare/${enc(base)}...${enc(head)}`;
    case "gitlab":
      return `${w.base}/-/compare/${enc(base)}...${enc(head)}`;
    case "bitbucket":
      return `${w.base}/branches/compare/${enc(head)}%0D${enc(base)}`;
    case "azure":
      return `${w.base}/branchCompare?baseVersion=GB${q(base)}&targetVersion=GB${q(head)}`;
    default:
      return null;
  }
}

/** A tag's page (its release, where the site has them). */
export function tagUrl(w: RemoteWeb, tag: string): string | null {
  switch (w.kind) {
    case "github":
    case "gitea":
      return `${w.base}/releases/tag/${enc(tag)}`;
    case "gitlab":
      return `${w.base}/-/tags/${enc(tag)}`;
    case "bitbucket":
      return `${w.base}/src/${enc(tag)}`;
    case "azure":
      return `${w.base}?version=GT${q(tag)}`;
    default:
      return null;
  }
}

export function pullRequestUrl(w: RemoteWeb, n: number): string | null {
  switch (w.kind) {
    case "github":
      return `${w.base}/pull/${n}`;
    case "gitlab":
      return `${w.base}/-/merge_requests/${n}`;
    case "gitea":
      return `${w.base}/pulls/${n}`;
    case "bitbucket":
      return `${w.base}/pull-requests/${n}`;
    case "azure":
      return `${w.base}/pullrequest/${n}`;
    default:
      return null;
  }
}

/** "pull request #12", or GitLab's "merge request !12". */
export function pullRequestName(kind: WebKind, n?: number): string {
  if (kind === "gitlab") return n === undefined ? "merge request" : `merge request !${n}`;
  return n === undefined ? "pull request" : `pull request #${n}`;
}

/** The toast after finding a pull request (`what`, as `pullRequestName`): which branch it is. */
export function foundText(branch: string, fromFork: boolean, what: string): string {
  return fromFork ? `${what} is from a fork: fetched into ${branch}` : `${what} is ${branch}`;
}

/** Sites that publish pull requests as git refs, so they can be fetched by number (`forge::pull_request_ref`). */
export const fetchesPullRequests = (kind: WebKind) => kind === "github" || kind === "gitlab" || kind === "gitea";

/**
 * The pull request a commit message says it came from: GitHub's "Merge pull request #12 from …" and
 * squash-merge "Subject (#12)", GitLab's "See merge request group/repo!12", Bitbucket's "(pull
 * request #12)" and Azure DevOps's "Merged PR 12: …". Null if it names none.
 */
export function pullRequestIn(message: string, kind: WebKind): number | null {
  // GitLab says so in the message's body; the others in its subject.
  const subject = message.split("\n", 1)[0];
  const m =
    kind === "gitlab"
      ? message.match(/^See merge request [^\s!]+!(\d+)/m)
      : kind === "azure"
        ? subject.match(/^Merged PR (\d+):/)
        : kind === "bitbucket"
          ? subject.match(/\(pull request #(\d+)\)/)
          : (subject.match(/^Merge pull request #(\d+) /) ?? subject.match(/\(#(\d+)\)\s*$/));
  return m ? Number(m[1]) : null;
}

/**
 * A link the server printed while pushing (`remote: https://…`), such as GitHub's "Create a pull
 * request … by visiting:", GitLab's merge request link or Bitbucket's. Any site that prints one
 * works, with no need to know what it is. `label` is the button's text.
 */
export function pushLink(lines: string[]): { url: string; label: string } | null {
  for (const line of lines) {
    const m = line.match(/^remote:.*?(https?:\/\/\S+)/);
    if (!m) continue;
    const url = m[1];
    const creates = /\/pull\/new\/|merge_requests\/new|pull-requests\/new|\/compare\//.test(url);
    const label = creates
      ? /merge_requests/.test(url)
        ? "Create merge request"
        : "Create pull request"
      : /\/merge_requests\/\d+|\/pull\/\d+|\/pull-requests\/\d+/.test(url)
        ? "Open its pull request"
        : `Open ${new URL(url).host}`;
    return { url, label };
  }
  return null;
}

/** The pull request number in a ref such as `refs/pull/12/head` (GitLab: `refs/merge-requests/12/head`). */
export function pullRequestNumber(ref: string): number | null {
  const m = ref.match(/^refs\/(?:pull|merge-requests)\/(\d+)\/head$/);
  return m ? Number(m[1]) : null;
}

/** The pull request number a pasted reference names: "123", "#123", "!123" or a pull request's URL. */
export function parsePullRequest(text: string): number | null {
  const t = text.trim();
  const m = t.match(/^[#!]?(\d+)$/) ?? t.match(/\/(?:pull|pulls|merge_requests|pull-requests|pullrequest)\/(\d+)/);
  const n = m ? Number(m[1]) : NaN;
  return Number.isSafeInteger(n) && n > 0 ? n : null;
}

/** The web page for something on no particular remote (the repo, a tag): origin's, else the first. */
export const mainWebOf = (webs: RemoteWeb[]): RemoteWeb | null =>
  webs.find((w) => w.remote === "origin") ?? webs[0] ?? null;
