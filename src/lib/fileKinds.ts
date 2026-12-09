import type { CODICONS } from "./components/Codicon.svelte";

type Glyph = keyof typeof CODICONS;

// What kind of file a name is, shown as a codicon's shape. Kinds are told
// apart by shape only, never colour: in the file lists colour means git
// status, and that has to keep standing out.

/** Whole file names (lowercased) with a kind of their own. */
const NAMES: Record<string, Glyph> = {
  license: "law",
  licence: "law",
  "license.md": "law",
  "license.txt": "law",
  copying: "law",
  ".gitignore": "sourceControl",
  ".gitattributes": "sourceControl",
  ".gitmodules": "sourceControl",
  ".git-blame-ignore-revs": "sourceControl",
  "package-lock.json": "lock",
  "pnpm-lock.yaml": "lock",
  "yarn.lock": "lock",
  "bun.lockb": "lock",
  dockerfile: "gear",
  makefile: "terminal",
  justfile: "terminal",
};

const GROUPS: [Glyph, string][] = [
  [
    "fileCode",
    "ts tsx mts cts js jsx mjs cjs svelte vue astro rs go py rb php java kt kts scala swift m mm c h cc cpp cxx hpp hh cs fs fsx vb dart lua zig nim ex exs erl hrl clj cljs elm hs ml r jl pl html htm xml xaml css scss sass less glsl wgsl hlsl sol",
  ],
  ["markdown", "md mdx markdown"],
  ["fileText", "txt text rst adoc asciidoc org log"],
  ["json", "json jsonc json5 jsonl"],
  ["gear", "toml yaml yml ini cfg conf config properties env plist editorconfig prettierrc eslintrc npmrc nvmrc"],
  ["fileMedia", "png jpg jpeg gif webp avif bmp tif tiff ico icns svg heic psd mp3 wav ogg flac mp4 mov webm mkv avi"],
  ["terminal", "sh bash zsh fish ps1 psm1 bat cmd"],
  ["table", "csv tsv xls xlsx ods"],
  ["database", "sql sqlite sqlite3 db"],
  ["fileZip", "zip tar gz tgz bz2 xz zst 7z rar jar war dmg pkg deb rpm msi"],
  ["filePdf", "pdf"],
  ["fileBinary", "exe dll so dylib a o lib obj wasm bin class pyc"],
  ["key", "pem key crt cer p12 pfx pub asc gpg"],
  ["lock", "lock lockb"],
  ["textSize", "ttf otf woff woff2 eot"],
];

const EXTENSIONS = new Map<string, Glyph>(GROUPS.flatMap(([g, exts]) => exts.split(" ").map((e) => [e, g] as const)));

/** The codicon for a file of this name. */
export function fileGlyph(name: string): Glyph {
  const lower = name.toLowerCase();
  const byName = NAMES[lower];
  if (byName) return byName;
  // ".prettierrc" is all extension; "foo.d.ts" goes by its last one.
  const ext = lower.slice(lower.lastIndexOf(".") + 1);
  return (lower.includes(".") && EXTENSIONS.get(ext)) || "file";
}

/**
 * A file name split into its stem and extension (".ts"), for showing the
 * extension dimmed. Names that start with their only dot (".gitignore") and
 * names without one have no extension.
 */
export function splitExtension(name: string): [string, string] {
  const dot = name.lastIndexOf(".");
  return dot > 0 && dot < name.length - 1 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
}
