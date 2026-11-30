// A slimmed-down Monaco: the core editor + diff editor, the handful of
// contributions useful for read-only viewing, and Monarch syntax highlighting
// for ~80 languages. The heavy TS/JSON/CSS/HTML language services (and their
// workers) are deliberately left out — we only need highlighting.
import "#monaco-esm/base/browser/ui/codicons/codicon/codicon.css";
import "#monaco-esm/base/browser/ui/codicons/codicon/codicon-modifiers.css";
import "monaco-editor/editor/browser/widget/diffEditor/diffEditor.contribution.js";
import "monaco-editor/editor/contrib/bracketMatching/browser/bracketMatching.js";
import "monaco-editor/editor/contrib/clipboard/browser/clipboard.js";
import "monaco-editor/editor/contrib/contextmenu/browser/contextmenu.js";
import "monaco-editor/editor/contrib/folding/browser/folding.js";
import "monaco-editor/editor/contrib/fontZoom/browser/fontZoom.js";
import "monaco-editor/editor/contrib/hover/browser/hoverContribution.js";
import "monaco-editor/editor/contrib/lineSelection/browser/lineSelection.js";
import "monaco-editor/editor/contrib/multicursor/browser/multicursor.js";
import "monaco-editor/editor/contrib/smartSelect/browser/smartSelect.js";
import "monaco-editor/editor/contrib/stickyScroll/browser/stickyScrollContribution.js";
import "monaco-editor/editor/contrib/wordHighlighter/browser/wordHighlighter.js";
import "monaco-editor/editor/contrib/wordOperations/browser/wordOperations.js";
import "monaco-editor/editor/contrib/readOnlyMessage/browser/contribution.js";
import "monaco-editor/editor/standalone/browser/quickAccess/standaloneGotoLineQuickAccess.js";
import "monaco-editor/features/find/register.js";
import "monaco-editor/basic-languages/monaco.contribution.js";

import { errorHandler, isCancellationError } from "monaco-editor/base/common/errors.js";

// Monaco reports cancelled diff computations (e.g. when options or models
// change mid-diff) as errors; they're expected, so keep them out of the log.
errorHandler.unexpectedErrorHandler = (e: unknown) => {
  if (isCanceled(e)) return;
  console.error(e);
};
// Matched by name too: Vite can load more than one copy of Monaco's errors
// module, so `instanceof` checks alone miss some of them.
const isCanceled = (e: unknown) =>
  isCancellationError(e) || (e instanceof Error && e.name === "Canceled" && e.message === "Canceled");
window.addEventListener("unhandledrejection", (e) => {
  if (isCanceled(e.reason)) e.preventDefault();
});

export * from "monaco-editor/editor/editor.api.js";
