<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import { errMsg } from "#lib/helpers.ts";
  import { loadMonaco } from "#lib/monaco.ts";
  import { isMarkdown, isRelative, parseSrcset, renderMarkdown, resolveRelative, slug } from "#lib/markdown.ts";

  // Rendered Markdown for one file (repo-relative `path`, which relative
  // links and images are resolved against). Images come from the working
  // copy, or from commit `rev` when the text is that commit's version.
  // `onopen` follows a link to another Markdown file; without it, such links
  // aren't followed (the quick editor's preview, which mustn't stack a
  // preview window over unsaved edits).
  let {
    text,
    path,
    worktree,
    rev = null,
    onopen,
    compact = false,
    holdRemote = false,
  }: {
    text: string;
    path: string;
    worktree: string;
    rev?: string | null;
    onopen?: (path: string) => void;
    /** Short text in a card (a comment), rather than a page: no margins, smaller type. */
    compact?: boolean;
    /**
     * Text from strangers (a pull request comment): its images from the web wait for a click, since loading
     * one tells its server who read it, and when.
     */
    holdRemote?: boolean;
  } = $props();

  let el: HTMLDivElement;
  /** The reader asked for this text's images from the web. */
  let showRemote = $state(false);
  let html = $derived(renderMarkdown(text, { holdRemote: holdRemote && !showRemote }));

  // Images read from the worktree (or `rev`), by repo-relative path, for this view's
  // life: being read, and read (so a re-render shows them at once).
  const images = new Map<string, Promise<string | null>>();
  const imageUrls = new Map<string, string | null>();
  function image(rel: string) {
    let p = images.get(rel);
    if (!p) {
      p = api.imageDataUrl(worktree, rel, rev).catch(() => null);
      p.then((url) => imageUrls.set(rel, url));
      images.set(rel, p);
    }
    return p;
  }

  // Coloured code blocks, by language and source, so a re-render while
  // typing only colours the blocks that changed.
  const colored = new Map<string, string>();
  const COLORED_MAX = 500;
  /** Bumped by each render, so an older colouring run stops. */
  let highlightRun = 0;

  // After each render: heading anchors, local images, and highlighted code.
  $effect(() => {
    html;
    if (!el) return;
    const seen = new Map<string, number>();
    for (const h of el.querySelectorAll<HTMLElement>("h1, h2, h3, h4, h5, h6")) {
      const s = slug(h.textContent ?? "");
      const n = seen.get(s) ?? 0;
      seen.set(s, n + 1);
      h.dataset.anchor = n ? `${s}-${n}` : s;
    }
    // Relative images (renderMarkdown moves their src to data-src) are read
    // from the repo.
    for (const img of el.querySelectorAll<HTMLImageElement>("img[data-src]")) {
      const target = resolveRelative(path, img.dataset.src!);
      if (!target) continue;
      const show = (url: string | null) => {
        if (url) img.src = url;
        else img.alt ||= target.path;
      };
      if (imageUrls.has(target.path)) show(imageUrls.get(target.path)!);
      else image(target.path).then((url) => img.isConnected && show(url));
    }
    // And srcsets (on <img>, and <source> in a <picture>), once every
    // candidate is read. Ones that can't be read are left out; with none
    // left, a <source> is skipped and its <picture> falls back to the <img>.
    for (const node of el.querySelectorAll<HTMLImageElement | HTMLSourceElement>("[data-srcset]")) {
      const candidates = parseSrcset(node.dataset.srcset!).map(async ({ url, descriptor }) => {
        if (!isRelative(url)) return { url, descriptor };
        const target = resolveRelative(path, url);
        if (!target) return null;
        const data = imageUrls.has(target.path) ? imageUrls.get(target.path)! : await image(target.path);
        return data ? { url: data, descriptor } : null;
      });
      Promise.all(candidates).then((list) => {
        const found = list.filter((c) => c !== null);
        if (node.isConnected && found.length) {
          node.srcset = found.map((c) => (c.descriptor ? `${c.url} ${c.descriptor}` : c.url)).join(", ");
        }
      });
    }
    // Images held back (holdRemote): a button in each one's place, saying where it's from.
    for (const img of el.querySelectorAll<HTMLImageElement>("img[data-remote-src], img[data-remote-srcset]")) {
      const url = img.dataset.remoteSrc ?? img.dataset.remoteSrcset ?? "";
      let host = "the web";
      try {
        host = new URL(url.trim().split(/\s/)[0], "https://x").host;
      } catch {}
      const button = document.createElement("button");
      button.type = "button";
      button.className = "remote-image";
      button.textContent = img.alt ? `Image: ${img.alt}` : "Image";
      const from = document.createElement("span");
      from.className = "from";
      from.textContent = ` · Load from ${host}`;
      button.append(from);
      button.title = "Images in comments load only when asked, since loading one tells its site you've read it";
      img.replaceWith(button);
    }
    highlight(el);
  });

  /** Colour fenced code blocks with Monaco's highlighter. */
  async function highlight(root: HTMLElement) {
    const run = ++highlightRun;
    const blocks = [...root.querySelectorAll<HTMLElement>("pre > code[class*='language-']")];
    if (!blocks.length) return;
    const monaco = await loadMonaco();
    const known = monaco.languages.getLanguages();
    for (const code of blocks) {
      // A newer render has replaced these blocks: leave them to its run.
      if (run !== highlightRun) return;
      const lang = /language-(\S+)/.exec(code.className)?.[1].toLowerCase();
      const id = known.find(
        (l) => l.id === lang || l.aliases?.some((a) => a.toLowerCase() === lang) || l.extensions?.includes(`.${lang}`),
      )?.id;
      if (!id) continue;
      const source = code.textContent ?? "";
      const key = `${id}\n${source}`;
      let html = colored.get(key);
      if (html === undefined) {
        html = await monaco.editor.colorize(source, id, {});
        if (colored.size >= COLORED_MAX) colored.clear();
        colored.set(key, html);
      }
      if (code.isConnected && code.textContent === source) code.innerHTML = html;
    }
  }

  async function onclick(e: MouseEvent) {
    if ((e.target as HTMLElement).closest(".remote-image")) {
      showRemote = true;
      return;
    }
    const a = (e.target as HTMLElement).closest("a");
    if (!a) return;
    // The page itself never navigates.
    e.preventDefault();
    const href = a.getAttribute("href") ?? "";
    if (href.startsWith("#")) return scrollTo(decodeURIComponent(href.slice(1)));
    if (/^(https?|mailto):/i.test(href)) {
      await openUrl(href).catch((err) => store.showToast(`Couldn't open link: ${errMsg(err)}`, 5000));
      return;
    }
    const target = resolveRelative(path, href);
    if (!target) return;
    if (target.path === path) return scrollTo(target.hash);
    if (isMarkdown(target.path) && onopen) return onopen(target.path);
    store.showToast(`Links to other files aren't followed here: ${target.path}`, 3500);
  }

  function scrollTo(anchor: string) {
    const s = slug(anchor);
    const h = [...el.querySelectorAll<HTMLElement>("[data-anchor]")].find((x) => x.dataset.anchor === s);
    h?.scrollIntoView({ block: "start" });
  }
</script>

<!-- Clicks are handled for the links inside; keys reach them as usual. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="markdown selectable" class:compact bind:this={el} {onclick}>{@html html}</div>

<style>
  .markdown {
    max-width: 880px;
    margin: 0 auto;
    padding: 20px 32px 40px;
    font-size: 14px;
    line-height: 1.6;
    color: var(--fg);
    word-wrap: break-word;
    user-select: text;
    -webkit-user-select: text;
  }
  .markdown.compact {
    max-width: none;
    margin: 0;
    padding: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .markdown.compact :global(> :last-child) {
    margin-bottom: 0;
  }
  .markdown :global(> :first-child) {
    margin-top: 0;
  }
  .markdown :global(h1),
  .markdown :global(h2),
  .markdown :global(h3),
  .markdown :global(h4),
  .markdown :global(h5),
  .markdown :global(h6) {
    margin: 24px 0 12px;
    font-weight: 600;
    line-height: 1.25;
  }
  .markdown :global(h1) {
    font-size: 2em;
    padding-bottom: 0.3em;
    border-bottom: 1px solid var(--border);
  }
  .markdown :global(h2) {
    font-size: 1.5em;
    padding-bottom: 0.3em;
    border-bottom: 1px solid var(--border);
  }
  .markdown :global(h3) {
    font-size: 1.25em;
  }
  .markdown :global(h4) {
    font-size: 1em;
  }
  .markdown :global(h5),
  .markdown :global(h6) {
    font-size: 0.875em;
  }
  .markdown :global(h6) {
    color: var(--fg-dim);
  }
  .markdown :global(p),
  .markdown :global(blockquote),
  .markdown :global(ul),
  .markdown :global(ol),
  .markdown :global(dl),
  .markdown :global(table),
  .markdown :global(pre),
  .markdown :global(details) {
    margin: 0 0 16px;
  }
  /* An image from the web, held back until asked for (holdRemote). */
  .markdown :global(.remote-image) {
    display: inline-flex;
    align-items: center;
    max-width: 100%;
    padding: 2px 8px;
    border: 1px dashed var(--border-control);
    border-radius: 4px;
    background: none;
    color: var(--fg-dim);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .markdown :global(.remote-image:hover) {
    color: var(--fg);
    border-color: var(--accent);
  }
  .markdown :global(.remote-image .from) {
    color: var(--accent);
    white-space: pre;
  }
  .markdown :global(a) {
    color: var(--accent);
    text-decoration: none;
    cursor: pointer;
  }
  .markdown :global(a:hover) {
    text-decoration: underline;
  }
  .markdown :global(ul),
  .markdown :global(ol) {
    padding-left: 2em;
  }
  .markdown :global(li + li) {
    margin-top: 0.25em;
  }
  .markdown :global(li > ul),
  .markdown :global(li > ol) {
    margin: 0.25em 0 0;
  }
  .markdown :global(li:has(> input[type="checkbox"])) {
    list-style: none;
  }
  .markdown :global(li > input[type="checkbox"]) {
    margin: 0 0.4em 0 -1.4em;
    vertical-align: middle;
    accent-color: var(--accent);
  }
  .markdown :global(blockquote) {
    padding: 0 1em;
    color: var(--fg-dim);
    border-left: 0.25em solid var(--border);
  }
  .markdown :global(code) {
    font-family: var(--mono);
    font-size: 85%;
    padding: 0.2em 0.4em;
    border-radius: 6px;
    background: color-mix(in srgb, var(--fg) 8%, transparent);
  }
  .markdown :global(pre) {
    padding: 14px 16px;
    overflow: auto;
    border-radius: 6px;
    background: var(--bg-pane);
    border: 1px solid var(--border);
    line-height: 1.45;
  }
  .markdown :global(pre code) {
    padding: 0;
    background: none;
    font-size: 12.5px;
    white-space: pre;
  }
  .markdown :global(table) {
    border-collapse: collapse;
    display: block;
    width: max-content;
    max-width: 100%;
    overflow: auto;
  }
  .markdown :global(th),
  .markdown :global(td) {
    padding: 6px 13px;
    border: 1px solid var(--border);
  }
  .markdown :global(th) {
    font-weight: 600;
  }
  .markdown :global(tr:nth-child(2n)) {
    background: var(--bg-pane);
  }
  .markdown :global(img) {
    max-width: 100%;
    box-sizing: content-box;
  }
  .markdown :global(hr) {
    height: 0.25em;
    margin: 24px 0;
    padding: 0;
    border: 0;
    background: var(--border);
  }
  .markdown :global(kbd) {
    font-family: var(--mono);
    font-size: 11px;
    padding: 3px 5px;
    border: 1px solid var(--border);
    border-bottom-width: 2px;
    border-radius: 5px;
    background: var(--bg-pane);
  }
  .markdown :global(summary) {
    cursor: pointer;
  }
</style>
