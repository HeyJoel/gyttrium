export const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);

/** Platform-appropriate shortcut labels for tooltips. */
export const keys = {
  sidebar: mac ? "⌘B" : "Ctrl+B",
  review: mac ? "⇧⌘↩" : "Ctrl+Shift+Enter",
};

/** Second tooltip line pointing at review mode. */
export const reviewTip = `Tip: ${keys.review} toggles review mode, which hides the sidebar and collapses the commit list together.`;
