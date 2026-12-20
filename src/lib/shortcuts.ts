/** Which OS the app runs on, for labels and gestures that differ. */
export const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
export const windows = typeof navigator !== "undefined" && /Win/.test(navigator.platform);

/** Modifier keys as shown in shortcut labels: `⌘R` on macOS, `Ctrl+R` elsewhere. */
export const mod = mac ? "⌘" : "Ctrl+";
export const shift = mac ? "⇧" : "Shift+";
export const alt = mac ? "⌥" : "Alt+";

/** What the OS calls the place deleted files go. */
export const trashName = windows ? "Recycle Bin" : "Trash";

/** Platform-appropriate shortcut labels for tooltips. */
export const keys = {
  sidebar: `${mod}B`,
  review: mac ? "⇧⌘↩" : "Ctrl+Shift+Enter",
  goTo: `${mod}P`,
  searchFiles: `${mod};`,
  toggleFiles: mac ? "⇧⌘E" : "Ctrl+Shift+E",
  findPullRequest: mac ? "⇧⌘O" : "Ctrl+Shift+O",
};

/** Second tooltip line pointing at review mode. */
export const reviewTip = `Tip: ${keys.review} toggles review mode, which hides the sidebar and collapses the commit list together.`;
