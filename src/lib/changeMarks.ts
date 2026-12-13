import type { editor as MonacoEditor, IDisposable } from "monaco-editor";
import { MARK_COLORS, type loadMonaco } from "./monaco.ts";

type Monaco = Awaited<ReturnType<typeof loadMonaco>>;
type LineChange = MonacoEditor.ILineChange;

/** How long the pointer rests on a mark before its card shows, and how long the card stays once it leaves. */
const SHOW_MS = 250;
const HIDE_MS = 200;
/** Lines shown in a card at most; a bigger change says how many more there were. */
const MAX_CARD_LINES = 400;

const lines = (n: number) => (n === 1 ? "1 line" : `${n} lines`);

/**
 * Change marks beside an editor's lines: a bar by added and changed lines, a notch where lines were removed,
 * the same on the scrollbar, and, while the pointer rests on a mark, a card with the lines as they were.
 * The diff pane's whole-file view and the file editor use it. The editor needs room for the marks between
 * its line numbers and its text (`lineDecorationsWidth: 12`); the marks' look is in app.css (`.gw-mark`).
 */
export class ChangeMarks {
  private marks: MonacoEditor.IEditorDecorationsCollection;
  private changes: LineChange[] = [];
  private subs: IDisposable[];
  private card: HTMLDivElement | null = null;
  /** The change the card is for, or is about to show. */
  private cardFor: LineChange | null = null;
  private showTimer: ReturnType<typeof setTimeout> | undefined;
  private hideTimer: ReturnType<typeof setTimeout> | undefined;

  /**
   * `original`: the text the changes are from, whose lines the card shows, coloured in `language` (by default
   * the original's own).
   */
  constructor(
    private monaco: Monaco,
    private ed: MonacoEditor.ICodeEditor,
    private original: () => MonacoEditor.ITextModel | null,
    private language: (() => string) | null = null,
  ) {
    this.marks = ed.createDecorationsCollection();
    const { MouseTargetType } = monaco.editor;
    this.subs = [
      ed.onMouseMove((e) => {
        const line = e.target.position?.lineNumber;
        const over = e.target.type === MouseTargetType.GUTTER_LINE_DECORATIONS && line ? this.changeAt(line) : null;
        if (over) this.hoverOn(over);
        else this.hideSoon();
      }),
      ed.onMouseLeave(() => this.hideSoon()),
      ed.onDidScrollChange(() => this.hide()),
      ed.onDidChangeModel(() => this.clear()),
      ed.onDidChangeModelContent(() => this.hide()),
    ];
  }

  /** Mark these changes (from a diff whose new side is the editor's text); null or none clears the marks. */
  set(changes: LineChange[] | null) {
    this.changes = changes ?? [];
    this.hide();
    // On the scrollbar, changed lines go in a lane of their own (added and removed on the left, changed on
    // the right), so they're told apart by place as well as colour: removed and changed can look alike with
    // colour blindness, and a mark there is too small for the gutter's shapes.
    const { Left, Right } = this.monaco.editor.OverviewRulerLane;
    const mark = (kind: "add" | "del" | "mod", from: number, to: number, cls: string) => ({
      range: new this.monaco.Range(from, 1, to, 1),
      options: {
        isWholeLine: true,
        linesDecorationsClassName: `gw-mark ${kind} ${cls}`,
        overviewRuler: { color: { id: MARK_COLORS[kind] }, position: kind === "mod" ? Right : Left },
      },
    });
    this.marks.set(
      this.changes.map((c) => {
        const start = c.modifiedStartLineNumber;
        // Removed lines: a notch under the line before them, or over line 1 if they were at the top.
        if (!c.modifiedEndLineNumber) return start ? mark("del", start, start, "below") : mark("del", 1, 1, "above");
        return mark(this.kind(c), start, c.modifiedEndLineNumber, "bar");
      }),
    );
  }

  clear() {
    this.set(null);
  }

  dispose() {
    this.hide();
    for (const s of this.subs) s.dispose();
    this.marks.clear();
  }

  private kind(c: LineChange): "add" | "del" | "mod" {
    if (!c.modifiedEndLineNumber) return "del";
    // A new file's old side is empty, which Monaco still counts as one (empty) line, so its lines come back
    // as changing that line; they're added.
    const wasEmpty = this.original()?.getValueLength() === 0;
    return c.originalEndLineNumber && !wasEmpty ? "mod" : "add";
  }

  /** The change whose mark is beside `line`: a bar on it, or else a removal's notch at its top or bottom. */
  private changeAt(line: number): LineChange | null {
    let notch: LineChange | null = null;
    for (const c of this.changes) {
      const start = c.modifiedStartLineNumber;
      if (c.modifiedEndLineNumber) {
        if (line >= start && line <= c.modifiedEndLineNumber) return c;
      } else if (line === Math.max(1, start) || line === start + 1) notch ??= c;
    }
    return notch;
  }

  private hoverOn(c: LineChange) {
    clearTimeout(this.hideTimer);
    if (this.cardFor === c) return;
    clearTimeout(this.showTimer);
    this.cardFor = c;
    // Moving from one mark to the next swaps the card at once.
    if (this.card) this.show(c);
    else this.showTimer = setTimeout(() => this.show(c), SHOW_MS);
  }

  private hideSoon() {
    clearTimeout(this.showTimer);
    if (!this.card) {
      this.cardFor = null;
      return;
    }
    clearTimeout(this.hideTimer);
    this.hideTimer = setTimeout(() => this.hide(), HIDE_MS);
  }

  private hide() {
    clearTimeout(this.showTimer);
    clearTimeout(this.hideTimer);
    this.card?.remove();
    this.card = null;
    this.cardFor = null;
  }

  /** Show the card for a change: what it did, and the lines it replaced or removed. */
  private async show(c: LineChange) {
    const kind = this.kind(c);
    const original = this.original();
    const card = document.createElement("div");
    card.className = `gw-change-card ${kind}`;
    card.setAttribute("role", "tooltip");
    // The pointer can move onto the card, to scroll it or copy from it.
    card.addEventListener("mouseenter", () => clearTimeout(this.hideTimer));
    card.addEventListener("mouseleave", () => this.hideSoon());

    const head = document.createElement("div");
    head.className = "head";
    card.append(head);
    const oldFrom = c.originalStartLineNumber;
    const oldCount = c.originalEndLineNumber ? c.originalEndLineNumber - oldFrom + 1 : 0;
    if (kind === "add" || !original || !oldCount) {
      head.textContent = `Added ${lines(c.modifiedEndLineNumber - c.modifiedStartLineNumber + 1)}`;
    } else {
      head.textContent = kind === "del" ? `Removed ${lines(oldCount)}:` : `Changed from ${lines(oldCount)}:`;
      const shown = Math.min(oldCount, MAX_CARD_LINES);
      const text = original.getValueInRange(
        new this.monaco.Range(oldFrom, 1, oldFrom + shown - 1, original.getLineMaxColumn(oldFrom + shown - 1)),
      );
      const pre = document.createElement("pre");
      pre.className = "old";
      this.ed.applyFontInfo(pre);
      // Colourised as the editor would show it; Monaco escapes the text.
      pre.innerHTML = await this.monaco.editor.colorize(text, this.language?.() ?? original.getLanguageId(), {
        tabSize: original.getOptions().tabSize,
      });
      card.append(pre);
      if (oldCount > shown) {
        const more = document.createElement("div");
        more.className = "more";
        more.textContent = `… and ${lines(oldCount - shown)} more`;
        card.append(more);
      }
    }
    // Something else happened while it was colourised: the pointer moved on, or the text changed.
    if (this.cardFor !== c) return;
    this.card?.remove();
    this.card = card;
    document.body.append(card);
    this.place(c, card);
  }

  /** Put the card just under the change, by the text's left edge, or over it if there's no room below. */
  private place(c: LineChange, card: HTMLDivElement) {
    const dom = this.ed.getDomNode();
    if (!dom) return;
    const box = dom.getBoundingClientRect();
    const layout = this.ed.getLayoutInfo();
    const scroll = this.ed.getScrollTop();
    const start = Math.max(1, c.modifiedStartLineNumber);
    const end = c.modifiedEndLineNumber || c.modifiedStartLineNumber;
    // A removal at the very top has its notch over line 1.
    const below = box.top + (end ? this.ed.getBottomForLineNumber(end) : 0) - scroll + 2;
    const above = box.top + this.ed.getTopForLineNumber(start) - scroll - 2;
    card.style.left = `${box.left + layout.contentLeft}px`;
    card.style.maxWidth = `${Math.max(240, Math.min(760, layout.contentWidth - 16))}px`;
    const h = card.getBoundingClientRect().height;
    const top = below + h > window.innerHeight - 8 && above - h > 8 ? above - h : below;
    card.style.top = `${Math.max(8, Math.min(top, window.innerHeight - h - 8))}px`;
  }
}
