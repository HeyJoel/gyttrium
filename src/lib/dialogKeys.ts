/**
 * Whether a keydown should trigger a dialog's main button. Plain Enter
 * counts, except where Enter already means something: a focused button or
 * link (it clicks that), or a textarea (a new line). Cmd/Ctrl+Enter counts
 * everywhere, including textareas.
 */
export function isSubmitKey(e: KeyboardEvent): boolean {
  if (e.key !== "Enter" || e.isComposing || e.shiftKey || e.altKey) return false;
  if (e.metaKey || e.ctrlKey) return true;
  const t = e.target as HTMLElement | null;
  return !t?.closest?.("textarea, button, a, summary, [contenteditable]");
}
