// A slimmed-down Monaco: the core editor + diff editor, the handful of
// contributions useful for read-only viewing, and Monarch syntax highlighting
// for ~80 languages. The heavy TS/JSON/CSS/HTML language services (and their
// workers) are deliberately left out — we only need highlighting.
import "monaco-esm/base/browser/ui/codicons/codicon/codicon.css";
import "monaco-esm/base/browser/ui/codicons/codicon/codicon-modifiers.css";
import "monaco-esm/editor/browser/widget/diffEditor/diffEditor.contribution.js";
import "monaco-esm/editor/contrib/bracketMatching/browser/bracketMatching.js";
import "monaco-esm/editor/contrib/clipboard/browser/clipboard.js";
import "monaco-esm/editor/contrib/contextmenu/browser/contextmenu.js";
import "monaco-esm/editor/contrib/folding/browser/folding.js";
import "monaco-esm/editor/contrib/fontZoom/browser/fontZoom.js";
import "monaco-esm/editor/contrib/hover/browser/hoverContribution.js";
import "monaco-esm/editor/contrib/lineSelection/browser/lineSelection.js";
import "monaco-esm/editor/contrib/multicursor/browser/multicursor.js";
import "monaco-esm/editor/contrib/smartSelect/browser/smartSelect.js";
import "monaco-esm/editor/contrib/stickyScroll/browser/stickyScrollContribution.js";
import "monaco-esm/editor/contrib/wordHighlighter/browser/wordHighlighter.js";
import "monaco-esm/editor/contrib/wordOperations/browser/wordOperations.js";
import "monaco-esm/editor/contrib/readOnlyMessage/browser/contribution.js";
import "monaco-esm/editor/standalone/browser/quickAccess/standaloneGotoLineQuickAccess.js";
import "monaco-esm/features/find/register.js";
import "monaco-esm/basic-languages/monaco.contribution.js";

import { errorHandler, isCancellationError } from "monaco-esm/base/common/errors.js";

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

export * from "monaco-esm/editor/editor.api.js";
