// Only the tiny worker constructor loads up-front; the worker script itself is
// fetched when Monaco first starts it.
import EditorWorker from "monaco-editor/editor/editor.worker?worker";

type Monaco = typeof import("./monaco-entry");

let loading: Promise<Monaco> | null = null;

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
      colors: { "editor.background": "#ffffff" },
    });
    monaco.editor.defineTheme("gw-dark", {
      base: "vs-dark",
      inherit: true,
      rules: [],
      colors: { "editor.background": "#1e1f22", "editorGutter.background": "#1e1f22" },
    });
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => monaco.editor.setTheme(media.matches ? "gw-dark" : "gw-light");
    apply();
    media.addEventListener("change", apply);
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
