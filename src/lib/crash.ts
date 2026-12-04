// What the crash screen shows and copies: the error that broke the page, plus
// the last few errors before it, which often explain it. Kept free of the
// store, since the store may be what failed.

import { getVersion } from "@tauri-apps/api/app";

type Logged = { time: Date; text: string };

const RECENT = 8;
const recent: Logged[] = [];

/** An error's message and stack, as one block of text. */
export function describeError(e: unknown): string {
  if (e instanceof Error) {
    const head = `${e.name}: ${e.message}`;
    const stack = e.stack ?? "";
    if (!stack) return head;
    // WebKit stacks leave the message out; Chromium's start with it.
    return stack.includes(e.message) ? stack : `${head}\n${stack}`;
  }
  if (typeof e === "string") return e;
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}

/** The message alone, for the screen's headline. */
export function errorMessage(e: unknown): string {
  if (e instanceof Error) return e.message || e.name;
  if (e && typeof e === "object" && "message" in e && typeof e.message === "string") return e.message;
  return typeof e === "string" ? e : describeError(e);
}

/** Note an error, so a later crash report can include it. */
export function logError(e: unknown) {
  recent.push({ time: new Date(), text: describeError(e) });
  if (recent.length > RECENT) recent.shift();
}

/** The error SvelteKit last caught (see hooks.client.ts). */
let lastCaught: unknown = null;
export function setLastCaught(e: unknown) {
  lastCaught = e;
}

/**
 * The error to report. SvelteKit hands boundaries and its error page the
 * `{ status, message }` that `handleError` made, without the stack; the
 * original is kept from the hook.
 */
export function originalError(e: unknown): unknown {
  const shaped = !!e && typeof e === "object" && !(e instanceof Error) && "status" in e;
  return shaped && lastCaught ? lastCaught : e;
}

let installed = false;
/** Collect uncaught errors and rejections from now on (once). */
export function watchErrors() {
  if (installed || typeof window === "undefined") return;
  installed = true;
  window.addEventListener("error", (e) => logError(e.error ?? e.message));
  window.addEventListener("unhandledrejection", (e) => logError(e.reason));
}

/** A plain-text report to paste into a bug report. */
export async function crashReport(error: unknown): Promise<string> {
  const version = await getVersion().catch(() => "unknown");
  const lines = [
    `Gyttrium ${version}`,
    `Platform: ${navigator.platform} · ${navigator.userAgent}`,
    `Time: ${new Date().toISOString()}`,
    "",
    "Error:",
    describeError(error),
  ];
  const before = recent.filter((r) => r.text !== describeError(error));
  if (before.length) {
    lines.push("", "Earlier errors:");
    for (const r of before) lines.push(`[${r.time.toISOString()}] ${r.text}`);
  }
  return lines.join("\n");
}
