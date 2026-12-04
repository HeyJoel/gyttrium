import type { HandleClientError } from "@sveltejs/kit/hooks";
import { errorMessage, logError, setLastCaught, watchErrors } from "#lib/crash.ts";

export function init() {
  watchErrors();
}

// SvelteKit's error page would only say "Internal Error": keep the real error
// for the crash screen (routes/+error.svelte).
export const handleError: HandleClientError = ({ error, kind }) => {
  if (kind !== "unknown") return;
  console.error(error);
  logError(error);
  setLastCaught(error);
  return { message: errorMessage(error) };
};
