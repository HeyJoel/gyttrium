// Keyboard focus for modal dialogs: `use:dialogFocus` on a dialog's element.
//
// - On opening, the focus goes to the dialog itself (where Enter and Esc work, and Tab reaches its first
//   control), unless the dialog has already put it somewhere (a name field, an editor).
// - Tab and Shift+Tab go round the dialog's controls rather than out to the window behind it.
// - On closing, the focus goes back to where it was, unless something else has taken it (another dialog).
//
// Dialogs can open over dialogs (a confirm over a settings dialog), so only the top one keeps Tab in.

/** Open dialogs, the top one last. */
const stack: HTMLElement[] = [];

const FOCUSABLE =
  "a[href], button:not(:disabled), input:not(:disabled):not([type=hidden]), textarea:not(:disabled), [tabindex]:not([tabindex='-1'])";

/** The dialog's controls that Tab reaches, in order: shown ones only. */
function focusables(node: HTMLElement): HTMLElement[] {
  return [...node.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => el.getClientRects().length > 0);
}

/** Whether the focus is nowhere in particular: on the page itself, or inside `node` (which is going away). */
const adrift = (node: HTMLElement) => {
  const a = document.activeElement;
  return !a || a === document.body || node.contains(a);
};

/** Where `node` is among the open dialogs, from 0 at the bottom: each sits above the ones under it. */
export const dialogDepth = (node: HTMLElement) => Math.max(0, stack.indexOf(node));

/** Whether `node` is the top dialog, the one that answers Enter and Esc. */
export const isTopDialog = (node: HTMLElement | undefined) => !!node && stack[stack.length - 1] === node;

export function dialogFocus(node: HTMLElement) {
  const returnTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  stack.push(node);
  if (!node.hasAttribute("tabindex")) node.tabIndex = -1;

  // After the dialog's own mount code, which may focus something itself (a name field, an editor).
  Promise.resolve().then(() => {
    if (node.isConnected && !node.contains(document.activeElement)) node.focus({ preventScroll: true });
  });

  function onkeydown(e: KeyboardEvent) {
    // An editor that takes Tab (Monaco inserts one) has already handled it.
    if (e.key !== "Tab" || e.defaultPrevented || stack[stack.length - 1] !== node) return;
    const list = focusables(node);
    const active = document.activeElement;
    if (!list.length) {
      e.preventDefault();
      node.focus();
      return;
    }
    const first = list[0];
    const last = list[list.length - 1];
    const inside = !!active && node.contains(active) && active !== node;
    if (e.shiftKey && (!inside || active === first)) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && (!inside || active === last)) {
      e.preventDefault();
      first.focus();
    }
  }
  document.addEventListener("keydown", onkeydown);

  return {
    destroy() {
      document.removeEventListener("keydown", onkeydown);
      const i = stack.lastIndexOf(node);
      if (i >= 0) stack.splice(i, 1);
      if (adrift(node) && returnTo?.isConnected) returnTo.focus({ preventScroll: true });
    },
  };
}
