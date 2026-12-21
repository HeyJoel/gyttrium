/**
 * Pull request comments on the frontend: a pull request's conversation and what can be done to it
 * (`ReviewSession`), the pull request a branch has (`BranchReview`), and where a thread goes in a diff
 * (`placeThreads`). The conversation modal and the threads shown in diffs share one session per pull
 * request, so a reply in one shows in the other.
 */
import { api } from "./api";
import { errMsg } from "./helpers";
import type { ImageSite } from "./markdown";
import type {
  Conversation,
  DraftThread,
  LineOrigin,
  PullRequestSummary,
  Reaction,
  ReactionContent,
  Review,
  ReviewComment,
  ReviewEditable,
  ReviewThread,
  ReviewVerdict,
} from "./types";

/** What a session needs from the app: the drafts it keeps, and where to say something went wrong. */
export interface ReviewHost {
  reviewDrafts: Record<string, string>;
  /** New comments not posted yet, by session key; `saveDraftThreads` keeps them between runs. */
  draftThreads: Record<string, DraftThread[]>;
  saveDraftThreads(): void;
  showToast(msg: string, ms?: number): void;
}

/** The box for a review's summary, in the drafts. */
export const SUMMARY_BOX = "summary";

/** The box for a comment on the pull request itself, in `sending` and the drafts. */
export const PR_BOX = "pr";

/** The kinds of reaction, in the sites' order, with how they're shown. */
export const REACTIONS: Record<ReactionContent, { emoji: string; name: string }> = {
  thumbs_up: { emoji: "👍", name: "Thumbs up" },
  thumbs_down: { emoji: "👎", name: "Thumbs down" },
  laugh: { emoji: "😄", name: "Laugh" },
  hooray: { emoji: "🎉", name: "Hooray" },
  confused: { emoji: "😕", name: "Confused" },
  heart: { emoji: "❤️", name: "Heart" },
  rocket: { emoji: "🚀", name: "Rocket" },
  eyes: { emoji: "👀", name: "Eyes" },
};
const reactionOrder = Object.keys(REACTIONS);

/**
 * Attachments read through a site's tool (`ReviewSession.imagesFor`), by repo, remote and URL, for the session,
 * least recently used first; and the sizes of those read, which together stay under ATTACHMENTS_MAX_BYTES.
 */
const attachments = new Map<string, Promise<string>>();
const attachmentSizes = new Map<string, number>();
const ATTACHMENTS_MAX = 100;
/** In data URL characters: a single image can be 27M of them (20 MB in base64). */
const ATTACHMENTS_MAX_BYTES = 100 * 1024 * 1024;
/** How long a signed URL for an attachment is used: less than the five minutes GitHub's last. */
const SIGNED_URL_KEEP_MS = 4 * 60 * 1000;

function forgetAttachment(key: string) {
  attachments.delete(key);
  attachmentSizes.delete(key);
}

/** Drop the least recently used attachments (but not `keep`) until they fit, with room for one more if `adding`. */
function trimAttachments(keep: string, adding = false) {
  let total = 0;
  for (const n of attachmentSizes.values()) total += n;
  for (const key of [...attachments.keys()]) {
    if (attachments.size + (adding ? 1 : 0) <= ATTACHMENTS_MAX && total <= ATTACHMENTS_MAX_BYTES) break;
    if (key === keep) continue;
    total -= attachmentSizes.get(key) ?? 0;
    forgetAttachment(key);
  }
}

/** `list` with `content`'s entry set to `entry` (or taken out), in the sites' order. */
function withReaction(list: Reaction[], content: ReactionContent, entry: Reaction | undefined): Reaction[] {
  const order = (r: Reaction) => reactionOrder.indexOf(r.content);
  const rest = list.filter((r) => r.content !== content);
  return (entry && entry.count > 0 ? [...rest, entry] : rest).sort((a, b) => order(a) - order(b));
}

/** One pull request's conversation, and replying, resolving and commenting on it. */
export class ReviewSession {
  conv = $state.raw<Conversation | null>(null);
  error = $state<string | null>(null);
  loading = $state(false);
  /** Threads (by id) being replied to or resolved, and PR_BOX while a comment is posted. */
  sending = $state<Record<string, boolean>>({});
  private loaded: Promise<void> | null = null;

  constructor(
    private host: ReviewHost,
    readonly repo: string,
    readonly remote: string,
    readonly number: number,
  ) {}

  /** Load the conversation, unless it's loaded (or loading) already. */
  ensure(): Promise<void> {
    return (this.loaded ??= this.load().then(() => {
      if (this.error) this.loaded = null; // failed: the next caller tries again
    }));
  }

  /** Load it again (Reload), keeping what's shown until the new one comes. */
  async load() {
    this.loading = true;
    this.error = null;
    try {
      this.conv = await api.reviewConversation(this.repo, this.remote, this.number);
    } catch (e) {
      this.error = errMsg(e);
    } finally {
      this.loading = false;
    }
  }

  /** The pull request's site's host (with its port, if it has one), once the conversation has loaded. */
  private imageHost = $derived.by(() => {
    try {
      return new URL(this.conv?.pullRequest.url ?? "").host;
    } catch {
      return null;
    }
  });

  /** `imagesFor`'s answers, by host and comment. */
  private imageSites = new Map<string, ImageSite>();

  /**
   * Where the images in a comment (`from`, by id; none for one not posted) are from: the site's own load at
   * once, its attachments read through its tool (a private repo's need the sign-in). Null until the
   * conversation has loaded. The same object for as long as the host is, so a new `conv` (a reaction, say)
   * doesn't make every comment's view redo its images.
   */
  imagesFor(from?: string): ImageSite | null {
    const host = this.imageHost;
    if (!host) return null;
    const key = `${host}\n${from ?? ""}`;
    let site = this.imageSites.get(key);
    if (!site) {
      site = { host, attachment: (src, fresh, data) => this.attachment(src, fresh, from, data) };
      this.imageSites.set(key, site);
    }
    return site;
  }

  /**
   * An attachment, read through the site's tool once (again if `fresh`): a data URL, or unless `data`, a
   * signed URL that loads it for a few minutes, after which it's read again.
   */
  private attachment(src: string, fresh = false, from?: string, data = false): Promise<string> {
    const shown = `${this.repo}\n${this.remote}\n${src}`;
    const key = data ? `${shown}\ndata` : shown;
    if (fresh) {
      forgetAttachment(key);
      // Its signed URL (if it has one) failed too, or is about to be replaced.
      forgetAttachment(shown);
    }
    const p = attachments.get(key);
    if (p) {
      // Used again: last to be dropped.
      attachments.delete(key);
      attachments.set(key, p);
      return p;
    }
    trimAttachments(key, true);
    const read = api.reviewImage(this.repo, this.remote, src, from, data);
    attachments.set(key, read);
    read.then(
      (url) => {
        if (attachments.get(key) !== read) return;
        attachmentSizes.set(key, url.length);
        trimAttachments(key);
        // A signed URL: forgotten before it expires (GitHub's last five minutes).
        if (!url.startsWith("data:")) {
          setTimeout(() => attachments.get(key) === read && forgetAttachment(key), SIGNED_URL_KEEP_MS);
        }
      },
      // Failed: the next try (Reload) asks again.
      () => attachments.get(key) === read && forgetAttachment(key),
    );
    return read;
  }

  /** Says which pull request, in the host's drafts. */
  get key() {
    return `${this.repo}\n${this.remote}#${this.number}`;
  }
  private draftKey = (box: string) => `${this.key}\n${box}`;
  draft(box: string): string {
    return this.host.reviewDrafts[this.draftKey(box)] ?? "";
  }
  setDraft(box: string, text: string) {
    if (text) this.host.reviewDrafts[this.draftKey(box)] = text;
    else delete this.host.reviewDrafts[this.draftKey(box)];
  }

  /** Swap a thread for its changed copy. */
  private updateThread(id: string, change: (t: ReviewThread) => ReviewThread) {
    if (this.conv) this.conv = { ...this.conv, threads: this.conv.threads.map((t) => (t.id === id ? change(t) : t)) };
  }

  /**
   * Threads (by id) whose reply box is open. Closing it (Cancel, Esc) keeps what was written, in the drafts, for
   * the next Reply; sending it clears both.
   */
  replying = $state<Record<string, boolean>>({});

  async reply(t: ReviewThread) {
    const body = this.draft(t.id);
    if (!body.trim() || this.sending[t.id]) return;
    this.sending[t.id] = true;
    try {
      const c = await api.reviewReply(this.repo, this.remote, t.id, body);
      this.updateThread(t.id, (x) => ({ ...x, comments: [...x.comments, c] }));
      this.setDraft(t.id, "");
      delete this.replying[t.id];
    } catch (e) {
      this.host.showToast(`Couldn't reply: ${errMsg(e)}`, 8000);
    } finally {
      delete this.sending[t.id];
    }
  }

  async setResolved(t: ReviewThread, resolved: boolean) {
    if (this.sending[t.id]) return;
    this.sending[t.id] = true;
    // Shown at once; put back if the site refuses.
    const before = this.conv?.threads.find((x) => x.id === t.id) ?? t;
    this.updateThread(t.id, (x) => ({
      ...x,
      resolved,
      resolvedBy: resolved ? (this.conv?.viewer ?? null) : null,
      canResolve: !resolved,
      canUnresolve: resolved,
    }));
    try {
      await api.reviewSetResolved(this.repo, this.remote, t.id, resolved);
    } catch (e) {
      this.updateThread(t.id, () => before);
      this.host.showToast(`Couldn't ${resolved ? "resolve" : "unresolve"} the thread: ${errMsg(e)}`, 8000);
    } finally {
      delete this.sending[t.id];
    }
  }

  /** Set the reactions of `subject` (a comment, review or the pull request, by id) wherever it is. */
  private setReactions(subject: string, reactions: Reaction[]) {
    this.changeSubject(subject, { reactions });
  }

  /** Change fields of `subject` (a comment, review or the pull request, by id) wherever it is. */
  private changeSubject(subject: string, change: { reactions?: Reaction[]; body?: string }) {
    const c = this.conv;
    if (!c) return;
    const fix = <T extends { id: string; reactions: Reaction[]; body: string }>(x: T): T =>
      x.id === subject ? { ...x, ...change } : x;
    this.conv = {
      ...c,
      pullRequest: fix(c.pullRequest),
      comments: c.comments.map(fix),
      reviews: c.reviews.map(fix),
      threads: c.threads.map((t) =>
        t.comments.some((x) => x.id === subject) ? { ...t, comments: t.comments.map(fix) } : t,
      ),
    };
  }

  /** The reactions of `subject` (a comment, review or the pull request, by id), as shown now. */
  private reactionsOf(subject: string): Reaction[] {
    const c = this.conv;
    if (!c) return [];
    const all = [c.pullRequest, ...c.comments, ...c.reviews, ...c.threads.flatMap((t) => t.comments)];
    return all.find((x) => x.id === subject)?.reactions ?? [];
  }

  /**
   * Add (`on`) or take back the signed-in user's `content` reaction to `subject`. Shown at once, and put
   * back if the site refuses. Each kind is sent on its own, so several can be on their way at once.
   */
  async react(subject: string, content: ReactionContent, on: boolean) {
    const key = `react\n${subject}\n${content}`;
    if (this.sending[key]) return;
    this.sending[key] = true;
    const before = this.reactionsOf(subject).find((r) => r.content === content);
    const count = (before?.count ?? 0) - (before?.mine ? 1 : 0) + (on ? 1 : 0);
    this.setReactions(subject, withReaction(this.reactionsOf(subject), content, { content, count, mine: on }));
    try {
      const after = await api.reviewReact(this.repo, this.remote, subject, content, on);
      // Kinds still on their way keep what's shown for them: this answer may be from before they arrived.
      const waiting = (c: ReactionContent) => c !== content && this.sending[`react\n${subject}\n${c}`];
      const shown = this.reactionsOf(subject);
      let next = after;
      for (const c of reactionOrder as ReactionContent[]) {
        if (waiting(c))
          next = withReaction(
            next,
            c,
            shown.find((r) => r.content === c),
          );
      }
      this.setReactions(subject, next);
    } catch (e) {
      this.setReactions(subject, withReaction(this.reactionsOf(subject), content, before));
      this.host.showToast(`Couldn't ${on ? "react" : "take back the reaction"}: ${errMsg(e)}`, 8000);
    } finally {
      delete this.sending[key];
    }
  }

  async comment() {
    const body = this.draft(PR_BOX);
    if (!this.conv || !body.trim() || this.sending[PR_BOX]) return;
    this.sending[PR_BOX] = true;
    try {
      const c = await api.reviewComment(this.repo, this.remote, this.conv.pullRequest.id, body);
      if (this.conv) this.conv = { ...this.conv, comments: [...this.conv.comments, c] };
      this.setDraft(PR_BOX, "");
    } catch (e) {
      this.host.showToast(`Couldn't comment: ${errMsg(e)}`, 8000);
    } finally {
      delete this.sending[PR_BOX];
    }
  }

  // --- editing what's been posted ---

  /** What's being edited (by id), with the text written so far: its box is open in place of its text. */
  editing = $state<Record<string, string>>({});
  /** Open `id`'s box, with its text as posted (`body`). */
  startEdit(id: string, body: string) {
    this.editing[id] = body;
  }
  cancelEdit(id: string) {
    delete this.editing[id];
  }
  isSaving(id: string): boolean {
    return !!this.sending[`edit\n${id}`];
  }

  /** Save the text written in `id`'s box (a thing of kind `kind`), and close the box. */
  async saveEdit(kind: ReviewEditable, id: string) {
    const key = `edit\n${id}`;
    const body = this.editing[id];
    if (body === undefined || this.sending[key] || (kind !== "pull_request" && !body.trim())) return;
    this.sending[key] = true;
    try {
      const saved = await api.reviewEdit(this.repo, this.remote, kind, id, body.trim() ? body : "");
      this.changeSubject(id, { body: saved });
      this.cancelEdit(id);
    } catch (e) {
      this.host.showToast(`Couldn't save the change: ${errMsg(e)}`, 8000);
    } finally {
      delete this.sending[key];
    }
  }

  // --- deleting ---

  isDeleting(id: string): boolean {
    return !!this.sending[`delete\n${id}`];
  }

  /** Delete a comment of yours (`kind`: on the pull request, or in a thread); a thread left empty goes too. */
  async deleteComment(kind: "comment" | "thread_comment", id: string) {
    const key = `delete\n${id}`;
    if (this.sending[key]) return;
    this.sending[key] = true;
    try {
      await api.reviewDelete(this.repo, this.remote, kind, id);
      const c = this.conv;
      if (c)
        this.conv = {
          ...c,
          comments: c.comments.filter((x) => x.id !== id),
          threads: c.threads
            .map((t) =>
              t.comments.some((x) => x.id === id) ? { ...t, comments: t.comments.filter((x) => x.id !== id) } : t,
            )
            .filter((t) => t.comments.length),
        };
      this.cancelEdit(id);
    } catch (e) {
      this.host.showToast(`Couldn't delete the comment: ${errMsg(e)}`, 8000);
    } finally {
      delete this.sending[key];
    }
  }

  // --- your review on the site, not submitted yet ---

  /**
   * Your review that's on the site but not submitted yet: started there, or by another tool (a script, or an
   * assistant reviewing on your behalf). The site allows one at a time, so new comments are added to it, and
   * it's what Finish review submits. Only you can see it.
   */
  get siteReview(): Review | null {
    const c = this.conv;
    return c?.reviews.find((r) => r.state === "pending" && r.author === c.viewer) ?? null;
  }

  /** The comments in `siteReview`, with their threads: new threads, and replies to others. */
  get siteComments(): { thread: ReviewThread; comment: ReviewComment }[] {
    if (!this.siteReview) return [];
    return (this.conv?.threads ?? []).flatMap((thread) =>
      thread.comments.filter((c) => c.pending).map((comment) => ({ thread, comment })),
    );
  }

  /** How many comments your review in progress has: written here, and on the site. */
  get pendingCount(): number {
    return this.pending.length + this.siteComments.length;
  }

  /** The commit new comments in the review must have been written on: the site review's, else the head. */
  private get reviewCommit(): string | null {
    return this.siteReview?.commit ?? this.conv?.pullRequest.headSha ?? null;
  }

  // --- new comments (a review in progress) ---

  /** New comments written here, not posted yet. */
  get drafts(): DraftThread[] {
    return this.host.draftThreads[this.key] ?? [];
  }
  private setDrafts(list: DraftThread[]) {
    if (list.length) this.host.draftThreads[this.key] = list;
    else delete this.host.draftThreads[this.key];
    this.host.saveDraftThreads();
  }

  /** The comments added to the review in progress; a review is started once there's one. */
  get pending(): DraftThread[] {
    return this.drafts.filter((d) => d.inReview);
  }

  /**
   * Start a new comment on some lines (or a whole file) at `commit`; returns its id. One still being written in
   * the same place is reused.
   */
  addDraft(d: Omit<DraftThread, "id" | "body" | "inReview">): string {
    const same = this.drafts.find(
      (x) =>
        !x.inReview &&
        x.path === d.path &&
        !!x.fileLevel === !!d.fileLevel &&
        (d.fileLevel || (x.side === d.side && x.line === d.line)) &&
        x.commit === d.commit,
    );
    if (same) return same.id;
    const id = `draft-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;
    this.setDrafts([...this.drafts, { ...d, id, body: "" }]);
    return id;
  }
  setDraftBody(id: string, body: string) {
    this.setDrafts(this.drafts.map((d) => (d.id === id ? { ...d, body } : d)));
  }
  /** Add a written comment to the review in progress (starting one if there's none). */
  addToReview(id: string) {
    this.setDrafts(this.drafts.map((d) => (d.id === id && d.body.trim() ? { ...d, inReview: true } : d)));
  }
  removeDraft(id: string) {
    this.setDrafts(this.drafts.filter((d) => d.id !== id));
  }
  /** Drop the review in progress: its comments and its summary, and your review on the site if there is one. */
  async discardReview(): Promise<boolean> {
    const site = this.siteReview;
    if (site) {
      this.submitting = "discard";
      try {
        await api.reviewDelete(this.repo, this.remote, "review", site.id);
      } catch (e) {
        this.host.showToast(`Couldn't delete your review: ${errMsg(e)}`, 8000);
        return false;
      } finally {
        this.submitting = null;
      }
    }
    this.setDrafts(this.drafts.filter((d) => !d.inReview));
    this.setDraft(SUMMARY_BOX, "");
    if (site) await this.load();
    return true;
  }

  /** The review being submitted ("review") or discarded ("discard"), or the one comment posted on its own (its id). */
  submitting = $state<string | null>(null);

  /**
   * Comments in the review that were written on another version of the pull request than the review's: an older
   * head than the pull request's now, or, adding to your review on the site, another than the one it's on.
   */
  get stale(): DraftThread[] {
    const at = this.reviewCommit;
    return at ? this.pending.filter((d) => d.commit !== at) : [];
  }

  /**
   * Post the review in progress (its comments, summary and verdict), or `only` one comment on its own. Each
   * comment must have been written on the pull request's head as it is now; the site would put it on the wrong
   * lines otherwise. Returns whether it was posted.
   */
  async submit(only: string | null = null, verdict: ReviewVerdict = "comment"): Promise<boolean> {
    const conv = this.conv;
    if (!conv || this.submitting) return false;
    const posting = only
      ? this.drafts.filter((d) => d.id === only && d.body.trim())
      : this.pending.filter((d) => d.body.trim());
    const summary = only ? "" : this.draft(SUMMARY_BOX);
    if (only && !posting.length) return false;
    const site = this.siteReview;
    if (only && site) {
      this.host.showToast("You have a review in progress on the site: add the comment to it instead.", 8000);
      return false;
    }
    const head = conv.pullRequest.headSha;
    const at = this.reviewCommit ?? head;
    const stale = posting.filter((d) => d.commit !== at);
    if (stale.length) {
      const what = stale.length === 1 ? "that comment was" : `${stale.length} of these comments were`;
      const them = stale.length === 1 ? "it" : "them";
      this.host.showToast(
        site && at !== head
          ? `Your review on the site is on an older version of the pull request than ${what} written on, so ${them} could land on the wrong lines. Remove ${them}, or submit the review and comment again.`
          : `The pull request has changed since ${what} written. Look at the code again, then write ${them} again or remove ${them}.`,
        9000,
      );
      return false;
    }
    this.submitting = only ?? "review";
    try {
      const threads = posting.map(({ path, side, line, startLine, body, fileLevel }) => ({
        path,
        side,
        line,
        startLine,
        body,
        fileLevel: !!fileLevel,
      }));
      await api.reviewSubmit(
        this.repo,
        this.remote,
        conv.pullRequest.id,
        site?.id ?? null,
        head,
        verdict,
        summary,
        threads,
      );
      const sent = new Set(posting.map((d) => d.id));
      this.setDrafts(this.drafts.filter((d) => !sent.has(d.id)));
      if (!only) this.setDraft(SUMMARY_BOX, "");
      this.host.showToast(only ? "Comment posted" : "Review submitted");
      await this.load();
      return true;
    } catch (e) {
      this.host.showToast(`Couldn't post the ${only ? "comment" : "review"}: ${errMsg(e)}`, 9000);
      return false;
    } finally {
      this.submitting = null;
    }
  }
}

// The new comments are on the class below, as `drafts` and friends.
/** The pull request a branch has on the site (looked up once a session), and its conversation. */
export class BranchReview {
  /** undefined while looking; null when it has none (or the lookup failed: `error`). */
  pr = $state.raw<PullRequestSummary | null | undefined>(undefined);
  error = $state<string | null>(null);
  session = $state.raw<ReviewSession | null>(null);
  /** The head the lookup was last made for, so a new head (a push) looks again, but only once. */
  checkedHead: string | null = null;
  /** When the lookup was last made (ms), so a branch without a pull request yet is looked at again later. */
  checkedAt = 0;
}

/** Where a thread goes in a diff: after this line, on this side. */
export interface PlacedThread {
  thread: ReviewThread;
  side: "original" | "modified";
  /** 1-based, in that side's text. */
  line: number;
}

/** The text of the commented line, from the end of the thread's diff hunk (its `+`, `-` or ` ` dropped). */
function commentedText(t: ReviewThread): string | null {
  const last = t.diffHunk
    ?.split("\n")
    .filter((l) => !l.startsWith("@@") && l !== "\\ No newline at end of file")
    .pop();
  return last === undefined ? null : last.slice(1);
}

/**
 * Find `want`'s line near `line` in `lines` (0-based array of the side's text): the line itself if it matches,
 * else the nearest that does, within a window. Without text to check, `line` is trusted.
 */
function nearest(lines: string[], line: number, want: string | null, window = 300): number | null {
  if (line < 1) return null;
  if (want === null) return line <= lines.length ? line : null;
  const at = (n: number) => n >= 1 && n <= lines.length && lines[n - 1].trimEnd() === want.trimEnd();
  for (let d = 0; d <= window; d++) {
    if (at(line - d)) return line - d;
    if (d && at(line + d)) return line + d;
  }
  return null;
}

/** Thread origins found (`threadOrigins`), by repo, commit, path and line: a commit's blame never changes. */
const origins = new Map<string, Promise<LineOrigin | null>>();
const ORIGINS_MAX = 2000;

/** Where a thread's line is: in the pull request now if it's current, else where it was written. */
function threadAt(t: ReviewThread): { rev: string; line: number } | null {
  if (t.fileLevel || t.side !== "new") return null;
  if (!t.outdated && t.commit && t.line) return { rev: t.commit, line: t.line };
  if (t.originalCommit && t.originalLine) return { rev: t.originalCommit, line: t.originalLine };
  return null;
}

/**
 * For the threads on `path` (on added or unchanged lines), the commit that last changed each one's line, by
 * thread id: the commit whose diff introduced the code it's on, which may be older than the commit it was
 * written on. Threads whose commit isn't in the repo (not fetched) are left out.
 */
export async function threadOrigins(
  repo: string,
  threads: ReviewThread[],
  path: string,
): Promise<Map<string, LineOrigin>> {
  const byRev = new Map<string, { id: string; line: number; key: string }[]>();
  for (const t of threads) {
    const at = t.path === path ? threadAt(t) : null;
    if (!at) continue;
    const key = `${repo}\n${at.rev}\n${path}\n${at.line}`;
    byRev.set(at.rev, [...(byRev.get(at.rev) ?? []), { id: t.id, line: at.line, key }]);
  }
  const out = new Map<string, LineOrigin>();
  await Promise.all(
    [...byRev].map(async ([rev, want]) => {
      const missing = want.filter((w) => !origins.has(w.key));
      if (missing.length) {
        if (origins.size > ORIGINS_MAX) origins.clear();
        const read = api
          .lineOrigins(
            repo,
            rev,
            path,
            missing.map((w) => w.line),
          )
          .catch(() => null);
        missing.forEach((w, i) =>
          origins.set(
            w.key,
            read.then((all) => all?.[i] ?? null),
          ),
        );
        // Failed (the commit isn't here yet): asked again next time.
        read.then((all) => all || missing.forEach((w) => origins.delete(w.key)));
      }
      for (const w of want) {
        const o = await origins.get(w.key);
        if (o) out.set(w.id, o);
      }
    }),
  );
  return out;
}

/**
 * The threads on `path` that belong in a diff, and where. `at` says how the diff relates to the pull request:
 * - "head": its new side is the pull request's head (or the working copy on it, which may have moved lines,
 *   so each line is checked against the comment's text and looked for nearby). Current threads go on their
 *   lines; ones on removed lines only if the old side has the same text there.
 * - a commit: the diff of that one commit, which shows the threads written on it, on their original lines,
 *   current threads whose code is unchanged since it, and threads on lines it last changed (`traced`, from
 *   `threadOrigins`), wherever they were written.
 * Outdated threads and those on a whole file aren't placed (the conversation lists them).
 */
export function placeThreads(
  threads: ReviewThread[],
  path: string,
  at: "head" | { commit: string },
  original: string,
  modified: string,
  /** The diff's old side is the pull request's base (its merge base), so threads on removed lines go there. */
  baseShown: boolean,
  /** For a commit's diff: the commit that last changed each thread's line, by thread id. */
  traced?: Map<string, LineOrigin> | null,
): PlacedThread[] {
  const sides = { original: original.split("\n"), modified: modified.split("\n") };
  const out: PlacedThread[] = [];
  for (const t of threads) {
    if (t.path !== path || t.fileLevel) continue;
    const side = t.side === "old" ? "original" : "modified";
    const want = commentedText(t);
    let line: number | null = null;
    if (at === "head") {
      if (!t.outdated && t.line !== null && (side === "modified" || baseShown)) line = t.line;
    } else if (side === "modified") {
      // Written on this commit (the hunk is from it), or still current and unchanged here.
      if (t.originalCommit === at.commit && t.originalLine !== null) line = t.originalLine;
      else if (!t.outdated && t.commit === at.commit && t.line !== null) line = t.line;
      else {
        const o = traced?.get(t.id);
        if (o && o.commit === at.commit && o.path === path) line = o.line;
      }
    }
    if (line === null) continue;
    const found = nearest(sides[side], line, want);
    if (found !== null) out.push({ thread: t, side, line: found });
  }
  return out;
}
