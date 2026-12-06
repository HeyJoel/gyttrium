/** Small helpers shared by the store and its views. */

/** Read a JSON value saved in localStorage, filling missing fields from `fallback`. */
export function loadJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? { ...fallback, ...JSON.parse(raw) } : fallback;
  } catch {
    return fallback;
  }
}

export function saveJson(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* ignore */
  }
}

/** An error's message, for toasts and dialogs. */
/** A local branch's upstream as it's shown: `origin/feature`. */
export function upstreamName(b: { upstreamRemote: string | null; upstreamRef: string | null }): string | null {
  if (!b.upstreamRemote || !b.upstreamRef) return null;
  return `${b.upstreamRemote}/${b.upstreamRef.replace(/^refs\/heads\//, "")}`;
}

export function errMsg(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}
