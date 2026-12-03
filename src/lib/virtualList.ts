/**
 * Helpers for the long, virtualised lists (commits, changed files, file
 * browser). Every row has the same fixed height, so which rows are on screen
 * follows from the scroll position alone, and only those (plus a margin) are
 * put in the DOM.
 */

/**
 * The rows to render: indices `first` up to (not including) `last`, covering
 * the visible area plus `overscan` rows either side so fast scrolling doesn't
 * show gaps.
 */
export function visibleRange(
  scrollTop: number,
  viewHeight: number,
  rowHeight: number,
  rowCount: number,
  overscan = 12,
): { first: number; last: number } {
  const first = Math.max(0, Math.floor(scrollTop / rowHeight) - overscan);
  const last = Math.min(rowCount, Math.ceil((scrollTop + viewHeight) / rowHeight) + overscan);
  return { first, last };
}

/** A tab's saved scroll positions, by list (View.scroll). */
export type SavedScroll = Record<string, { key: string; top: number }>;

/**
 * Svelte action: keep a scrolling list's position on its tab, and put it
 * back when the tab is shown again (each tab gets new components).
 *
 * - `saved` and `name`: where to keep it (the view's `scroll`, and which list).
 * - `key`: what the list shows (a worktree, a selection). A position saved
 *   for something else isn't restored.
 * - `rows`: the row count. The list may still be loading when it's created,
 *   so the position is put back once there are enough rows for it, unless
 *   the user has scrolled or the list has moved on to something else.
 */
export function keepScroll(node: HTMLElement, opts: { saved: SavedScroll; name: string; key: string; rows: number }) {
  const startKey = opts.key;
  const slot = opts.saved[opts.name];
  let pending = slot && slot.key === startKey && slot.top > 0 ? slot.top : null;
  // The list's height can lag its rows by a frame, so keep trying each frame
  // until the position fits, giving up a while after the rows last changed.
  let frame = 0;
  let giveUpAt = performance.now() + 3000;
  const tryRestore = () => {
    if (pending === null) return;
    if (opts.key !== startKey || performance.now() > giveUpAt) return void (pending = null);
    node.scrollTop = pending;
    if (Math.abs(node.scrollTop - pending) < 1) pending = null;
    else if (!frame) {
      frame = requestAnimationFrame(() => {
        frame = 0;
        tryRestore();
      });
    }
  };
  const save = () => {
    if (pending === null) opts.saved[opts.name] = { key: opts.key, top: node.scrollTop };
  };
  const userScrolled = () => (pending = null);
  node.addEventListener("scroll", save);
  for (const e of ["wheel", "pointerdown", "keydown"]) node.addEventListener(e, userScrolled);
  tryRestore();
  return {
    update(next: typeof opts) {
      opts = next;
      giveUpAt = performance.now() + 3000;
      tryRestore();
    },
    destroy() {
      cancelAnimationFrame(frame);
      node.removeEventListener("scroll", save);
      for (const e of ["wheel", "pointerdown", "keydown"]) node.removeEventListener(e, userScrolled);
    },
  };
}

/** Scroll `el` the least amount that brings row `index` fully into view. */
export function scrollRowIntoView(el: HTMLElement, index: number, rowHeight: number) {
  const top = index * rowHeight;
  if (top < el.scrollTop) el.scrollTop = top;
  else if (top + rowHeight > el.scrollTop + el.clientHeight) el.scrollTop = top + rowHeight - el.clientHeight;
}
