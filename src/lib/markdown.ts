// Markdown to safe HTML, for the preview. A README may come from anyone, and
// script in this webview could call the app's commands, so everything marked
// produces goes through DOMPurify before it reaches the page.
import { Marked } from "marked";
import DOMPurify from "dompurify";

const marked = new Marked({ gfm: true, async: false });

/** Whether an image URL names a file in the repo, rather than the web or inline data. */
export const isRelative = (url: string) => !/^(https?:|data:)/i.test(url);

/** Whether a URL is on the web (or could be: `//host/…` takes the page's scheme). */
const isRemote = (url: string) => /^(https?:)?\/\//i.test(url.trim());

/** Set while `renderMarkdown` holds back what would load from the web (see its `holdRemote`). */
let holding = false;

// Relative image sources name files in the repo, which the page can't load
// itself: move them to data-src / data-srcset, for the preview to fill in
// from the repo. A <picture>'s <source srcset> counts too: a README's
// light and dark screenshots are usually one.
DOMPurify.addHook("afterSanitizeAttributes", (node) => {
  if (holding) holdRemote(node);
  if (node.tagName !== "IMG" && node.tagName !== "SOURCE") return;
  const src = node.getAttribute("src");
  if (node.tagName === "IMG" && src && isRelative(src)) {
    node.removeAttribute("src");
    node.setAttribute("data-src", src);
  }
  const srcset = node.getAttribute("srcset");
  if (srcset && parseSrcset(srcset).some((c) => isRelative(c.url))) {
    node.removeAttribute("srcset");
    node.setAttribute("data-srcset", srcset);
  }
});

/**
 * The candidates in a srcset: a URL and an optional descriptor (`2x`,
 * `800w`). Candidates are split at a comma followed by a space, so the comma
 * inside a data: URL stays put.
 */
export function parseSrcset(srcset: string): { url: string; descriptor: string }[] {
  return srcset
    .split(/,\s+/)
    .map((c) => c.trim().replace(/,$/, ""))
    .filter(Boolean)
    .map((c) => {
      const [url, ...rest] = c.split(/\s+/);
      return { url, descriptor: rest.join(" ") };
    });
}

/**
 * Keep an element from loading anything from the web: its URL moves to a `data-remote-` attribute, where
 * nothing reads it. An image keeps it as `data-remote-src`, for the view to offer to load.
 */
function holdRemote(node: Element) {
  for (const attr of ["src", "poster", "href", "xlink:href"]) {
    const v = node.getAttribute(attr);
    // Links (an <a>'s href) load nothing until clicked; an SVG <image> or <use> loads its href at once.
    if (attr.endsWith("href") && !/^(image|use|feimage)$/i.test(node.tagName)) continue;
    if (v && isRemote(v)) {
      node.removeAttribute(attr);
      node.setAttribute(`data-remote-${attr.replace(":", "-")}`, v);
    }
  }
  const srcset = node.getAttribute("srcset");
  if (srcset && parseSrcset(srcset).some((c) => isRemote(c.url))) {
    node.removeAttribute("srcset");
    node.setAttribute("data-remote-srcset", srcset);
  }
}

/**
 * The site text with held-back images (`holdRemote`) comes from, such as a pull request's. Its own images
 * load without asking: the site already knows who reads the text, since that's who it was read for.
 */
export interface ImageSite {
  /** The site's host, e.g. `github.com` (with its port, if it has one). */
  host: string;
  /**
   * A file attached on the site, read with the site's sign-in (kept, unless `fresh`): a data URL, or unless
   * `data`, perhaps a signed URL that loads it for a few minutes, which the page can show but not read back.
   * Rejects for anything else.
   */
  attachment(url: string, fresh?: boolean, data?: boolean): Promise<string>;
}

/**
 * Where an image is, for `site`: on the site itself (which may need its sign-in), on another host of its
 * own (a subdomain, or GitHub's content host), or somewhere else (null).
 */
export function imageOnSite(url: string, site: ImageSite): "site" | "own" | null {
  let u: URL;
  try {
    u = new URL(url);
  } catch {
    return null;
  }
  if (u.protocol !== "https:" || u.username || u.password) return null;
  const host = site.host.toLowerCase();
  if (u.host === host) return "site";
  const name = host.replace(/:\d+$/, "");
  const own = (domain: string) => u.hostname === domain || u.hostname.endsWith(`.${domain}`);
  return own(name) || (name === "github.com" && own("githubusercontent.com")) ? "own" : null;
}

/** The URL a held image (`holdRemote`) would load: its src, else its srcset's first. */
export function heldImageUrl(img: HTMLImageElement): string | null {
  const src = img.dataset.remoteSrc ?? (img.dataset.remoteSrcset && parseSrcset(img.dataset.remoteSrcset)[0]?.url);
  return src ? src.trim() : null;
}

/**
 * Markdown rendered to HTML with anything active removed. `holdRemote`: nothing in it loads from the web
 * (images, video posters): for text from strangers, such as pull request comments, whose images would tell
 * their server who read them, and when.
 */
export function renderMarkdown(text: string, { holdRemote = false } = {}): string {
  const html = marked.parse(text) as string;
  holding = holdRemote;
  try {
    return DOMPurify.sanitize(html, {
      // Styles could restyle the whole app; forms and buttons do nothing here.
      FORBID_TAGS: ["style", "form", "button", "textarea", "select", "dialog"],
      FORBID_ATTR: ["style", "id", "name", "target"],
    });
  } finally {
    holding = false;
  }
}

/** GitHub's heading anchors: lower case, punctuation dropped, spaces to dashes. */
export function slug(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, "")
    .replace(/\s/g, "-");
}

/**
 * Where a link or image in the Markdown file at `from` (repo-relative)
 * points: a repo-relative path and #fragment, or null if it's outside the
 * repo or not a plain relative path.
 */
export function resolveRelative(from: string, href: string): { path: string; hash: string } | null {
  if (/^[a-z][a-z0-9+.-]*:/i.test(href) || href.startsWith("//")) return null;
  const base = "file:///repo/";
  let url: URL;
  try {
    // A link starting with / is from the repo's root, as on GitHub.
    url = href.startsWith("/") ? new URL("." + href, base) : new URL(href, base + from);
  } catch {
    return null;
  }
  if (!url.pathname.startsWith("/repo/")) return null;
  const p = url.pathname.slice("/repo/".length);
  try {
    return { path: decodeURIComponent(p).replace(/\/$/, ""), hash: decodeURIComponent(url.hash.slice(1)) };
  } catch {
    return null;
  }
}

export const isMarkdown = (path: string) => /\.(md|markdown|mdown|mkd|mdx)$/i.test(path);
