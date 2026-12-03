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

/** Scroll `el` the least amount that brings row `index` fully into view. */
export function scrollRowIntoView(el: HTMLElement, index: number, rowHeight: number) {
  const top = index * rowHeight;
  if (top < el.scrollTop) el.scrollTop = top;
  else if (top + rowHeight > el.scrollTop + el.clientHeight) el.scrollTop = top + rowHeight - el.clientHeight;
}
