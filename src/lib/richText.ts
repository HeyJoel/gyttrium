/**
 * Text that shows names (branches, refs, remotes, paths) as code chips, so they stand out from the words around
 * them however they're spelled. Names are marked as values rather than with characters in the text, so any name
 * is safe, backticks and all. `RichText.svelte` draws it.
 *
 *     msg`${code(from)} has been merged into ${code(into)}.`
 */

export type RichPart = string | { code: string };
/** Plain text, or text with code parts. */
export type Rich = string | RichPart[];

/** A name to show as code. */
export const code = (text: string): RichPart => ({ code: text });

/**
 * Build Rich text from a template. Values can be plain text (numbers too), `code(...)` parts, or other Rich text,
 * which is spliced in (for messages put together from pieces). `null`, `undefined` and `false` add nothing.
 */
export function msg(strings: TemplateStringsArray, ...values: (Rich | RichPart | number | null | undefined | false)[]) {
  const parts: RichPart[] = [];
  const add = (p: RichPart) => {
    if (typeof p === "string") {
      if (!p) return;
      const last = parts[parts.length - 1];
      if (typeof last === "string") parts[parts.length - 1] = last + p;
      else parts.push(p);
    } else parts.push(p);
  };
  strings.forEach((s, i) => {
    add(s);
    if (i >= values.length) return;
    const v = values[i];
    if (v === null || v === undefined || v === false) return;
    if (typeof v === "number") add(String(v));
    else if (Array.isArray(v)) v.forEach(add);
    else add(v);
  });
  return parts;
}

/** The text without the chips, e.g. for a tooltip or an accessible name. */
export function plain(text: Rich): string {
  return typeof text === "string" ? text : text.map((p) => (typeof p === "string" ? p : p.code)).join("");
}
