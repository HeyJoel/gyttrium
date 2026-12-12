// Only the tiny worker constructor loads up-front; the worker script itself is
// fetched when Monaco first starts it.
import EditorWorker from "monaco-editor/editor/editor.worker?worker";

type Monaco = typeof import("./monaco-entry");

let loading: Promise<Monaco> | null = null;

type CodeEditor = import("monaco-editor").editor.ICodeEditor;
type EditorMouseEvent = import("monaco-editor").editor.IEditorMouseEvent;

/**
 * The lines a right-click in an editor is about: the selected ones, or the one clicked if that's outside
 * them. 1-based and inclusive.
 */
export function menuLines(ed: CodeEditor, e: EditorMouseEvent): [number, number] {
  const sel = ed.getSelection();
  let a = sel?.startLineNumber ?? 1;
  let z = sel?.endLineNumber ?? a;
  if (sel && sel.endColumn === 1 && z > a) z--; // a selection ending at a line's start doesn't include it
  const clicked = e.target.position?.lineNumber;
  if (clicked && (clicked < a || clicked > z)) a = z = clicked;
  return [a, z];
}

/**
 * The whole-file view's change marks on the scrollbar (`DiffView`): app.css's --add, --del and --mod.
 * The overview ruler takes theme colours, not CSS, so they're repeated here for each theme.
 */
export const MARK_COLORS = { add: "gyttrium.markAdd", del: "gyttrium.markDel", mod: "gyttrium.markMod" } as const;
function markColors(add: string, del: string, mod: string) {
  return { [MARK_COLORS.add]: add, [MARK_COLORS.del]: del, [MARK_COLORS.mod]: mod };
}

export type DiffColors = "redgreen" | "blueorange";
let diffColors: DiffColors = "redgreen";
let applyTheme: (() => void) | null = null;

/** Switch the status colours (Settings › Appearance) in every Monaco editor, now and when it loads. */
export function setMonacoDiffColors(colors: DiffColors) {
  diffColors = colors;
  applyTheme?.();
}

/**
 * Blue and orange diffs, as app.css's data-diff="blueorange": Monaco's red and green line and text
 * backgrounds, overridden with `add` and `del` (a vivid blue and orange, as faint tints), and the
 * whole-file view's marks in app.css's --add, --del and --mod (`marks`).
 */
function blueOrange(add: string, del: string, line: string, text: string, marks: [string, string, string]) {
  return {
    "diffEditor.insertedLineBackground": add + line,
    "diffEditor.insertedTextBackground": add + text,
    "diffEditor.removedLineBackground": del + line,
    "diffEditor.removedTextBackground": del + text,
    "diffEditorGutter.insertedLineBackground": add + line,
    "diffEditorGutter.removedLineBackground": del + line,
    "diffEditorOverview.insertedForeground": add + "99",
    "diffEditorOverview.removedForeground": del + "99",
    ...markColors(...marks),
  };
}

/** Lazily load Monaco the first time a diff is shown. */
export function loadMonaco(): Promise<Monaco> {
  loading ??= (async () => {
    (self as any).MonacoEnvironment = {
      getWorker: () => new EditorWorker(),
    };
    const monaco = await import("./monaco-entry");
    // The app's editor themes, shared by every Monaco instance, following
    // the system light/dark setting.
    monaco.editor.defineTheme("gw-light", {
      base: "vs",
      inherit: true,
      rules: [],
      colors: { "editor.background": "#ffffff", ...markColors("#1a7f37", "#a40e26", "#9a6700") },
    });
    monaco.editor.defineTheme("gw-light-blueorange", {
      base: "vs",
      inherit: true,
      rules: [],
      colors: {
        "editor.background": "#ffffff",
        ...blueOrange("#0969da", "#bc4c00", "1f", "40", ["#0a347f", "#801a00", "#9a6700"]),
      },
    });
    monaco.editor.defineTheme("gw-dark", {
      base: "vs-dark",
      inherit: true,
      rules: [],
      colors: {
        "editor.background": "#1e1f22",
        "editorGutter.background": "#1e1f22",
        ...markColors("#6bdc85", "#f0656b", "#e0b341"),
      },
    });
    monaco.editor.defineTheme("gw-dark-blueorange", {
      base: "vs-dark",
      inherit: true,
      rules: [],
      colors: {
        "editor.background": "#1e1f22",
        "editorGutter.background": "#1e1f22",
        ...blueOrange("#58a6ff", "#db6d28", "26", "59", ["#8fd3ff", "#ef6a33", "#f9e49a"]),
      },
    });
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    applyTheme = () => {
      const base = media.matches ? "gw-dark" : "gw-light";
      monaco.editor.setTheme(diffColors === "redgreen" ? base : `${base}-${diffColors}`);
    };
    applyTheme();
    media.addEventListener("change", applyTheme);
    return monaco;
  })();
  return loading;
}

let extMap: Map<string, string> | null = null;
let nameMap: Map<string, string> | null = null;

/** Pick a Monaco language id from a file path. */
export function languageFor(monaco: Monaco, path: string): string {
  if (!extMap || !nameMap) {
    extMap = new Map();
    nameMap = new Map();
    for (const lang of monaco.languages.getLanguages()) {
      for (const ext of lang.extensions ?? []) extMap.set(ext.toLowerCase(), lang.id);
      for (const fn of lang.filenames ?? []) nameMap.set(fn.toLowerCase(), lang.id);
    }
    // Common extras Monaco doesn't map out of the box.
    for (const [ext, id] of [
      [".csproj", "xml"],
      [".props", "xml"],
      [".targets", "xml"],
      [".resx", "xml"],
      [".config", "xml"],
      [".nuspec", "xml"],
      [".xaml", "xml"],
      [".axaml", "xml"],
      [".razor", "razor"],
      [".cshtml", "razor"],
      [".sln", "ini"],
      [".editorconfig", "ini"],
      [".mts", "typescript"],
      [".cts", "typescript"],
      [".json", "javascript"],
      [".jsonc", "javascript"],
      [".svelte", "html"],
      [".vue", "html"],
      [".toml", "ini"],
      [".lock", "ini"],
      [".gitignore", "ini"],
    ] as const) {
      if (!extMap.has(ext)) extMap.set(ext, id);
    }
  }
  const name = path.split("/").pop()!.toLowerCase();
  if (nameMap.has(name)) return nameMap.get(name)!;
  if (name.startsWith(".") && extMap.has(name)) return extMap.get(name)!;
  // Try longest extension first, e.g. ".d.ts" before ".ts".
  const parts = name.split(".");
  for (let i = 1; i < parts.length; i++) {
    const ext = "." + parts.slice(i).join(".");
    if (extMap.has(ext)) return extMap.get(ext)!;
  }
  return "plaintext";
}
