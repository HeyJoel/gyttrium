/**
 * How the filter boxes match: the typed text is split into words, and an item
 * matches when it contains every word, ignoring case. So "api store" finds
 * `src/lib/store/api.ts`.
 */

/** The words typed into a filter box, lower-cased. No words means "show everything". */
export function searchTerms(text: string): string[] {
  return text.toLowerCase().split(/\s+/).filter(Boolean);
}

/**
 * Whether `lower` contains every term. `lower` must already be lower-cased:
 * long lists lower-case their items once, not on every keystroke.
 */
export function matchesTerms(lower: string, terms: string[]): boolean {
  for (const t of terms) if (!lower.includes(t)) return false;
  return true;
}
