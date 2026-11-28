import type { FileChange } from "./types";

export type Section = "main" | "tests";

export type FileRow =
  | {
      kind: "dir";
      path: string;
      /** Unique per section (collapse state, list keys). */
      key: string;
      name: string;
      depth: number;
      count: number;
      open: boolean;
      section: Section;
    }
  | { kind: "file"; file: FileChange; name: string; dir: string; depth: number; section: Section }
  | { kind: "section"; key: string; section: Section; count: number; open: boolean };

interface Dir {
  name: string;
  path: string;
  dirs: Map<string, Dir>;
  files: FileChange[];
  count: number;
}

/** Case-insensitive match where every space-separated term must appear in the path. */
export function matchesFilter(file: FileChange, filter: string): boolean {
  const terms = filter.toLowerCase().split(/\s+/).filter(Boolean);
  if (!terms.length) return true;
  const hay = (file.path + (file.oldPath ? "\n" + file.oldPath : "")).toLowerCase();
  return terms.every((t) => hay.includes(t));
}

function baseName(path: string) {
  return path.slice(path.lastIndexOf("/") + 1);
}

function dirName(path: string) {
  const i = path.lastIndexOf("/");
  return i === -1 ? "" : path.slice(0, i);
}

/**
 * Flatten changed files into display rows: either a plain list, or a folder
 * tree where single-child folder chains are compacted ("src/lib/utils").
 * When a filter is active every folder is shown expanded.
 */
export function buildFileRows(
  files: FileChange[],
  opts: { tree: boolean; filter: string; collapsed: Record<string, boolean>; section?: Section },
): FileRow[] {
  const section = opts.section ?? "main";
  const prefix = section === "main" ? "" : section + ":";
  const matching = files.filter((f) => matchesFilter(f, opts.filter));

  if (!opts.tree) {
    return [...matching]
      .sort((a, b) => a.path.localeCompare(b.path))
      .map((f) => ({ kind: "file", file: f, name: baseName(f.path), dir: dirName(f.path), depth: 0, section }));
  }

  const root: Dir = { name: "", path: "", dirs: new Map(), files: [], count: 0 };
  for (const f of matching) {
    const parts = f.path.split("/");
    let node = root;
    node.count++;
    for (let i = 0; i < parts.length - 1; i++) {
      let next = node.dirs.get(parts[i]);
      if (!next) {
        next = {
          name: parts[i],
          path: parts.slice(0, i + 1).join("/"),
          dirs: new Map(),
          files: [],
          count: 0,
        };
        node.dirs.set(parts[i], next);
      }
      next.count++;
      node = next;
    }
    node.files.push(f);
  }

  const rows: FileRow[] = [];
  const filtering = opts.filter.trim().length > 0;
  const cmp = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: "base" });

  const walk = (dir: Dir, depth: number) => {
    for (const child of [...dir.dirs.values()].sort((a, b) => cmp(a.name, b.name))) {
      // Compact chains of folders that only contain one folder.
      let d = child;
      let name = d.name;
      while (d.files.length === 0 && d.dirs.size === 1) {
        d = d.dirs.values().next().value!;
        name += "/" + d.name;
      }
      const key = prefix + d.path;
      const open = filtering || !opts.collapsed[key];
      rows.push({ kind: "dir", path: d.path, key, name, depth, count: d.count, open, section });
      if (open) walk(d, depth + 1);
    }
    for (const f of [...dir.files].sort((a, b) => cmp(baseName(a.path), baseName(b.path)))) {
      rows.push({ kind: "file", file: f, name: baseName(f.path), dir: dirName(f.path), depth, section });
    }
  };
  walk(root, 0);
  return rows;
}

/**
 * Rows with test files split into a collapsible section after the rest.
 * `isTest` decides which files count as tests.
 */
export function buildGroupedRows(
  files: FileChange[],
  isTest: (path: string) => boolean,
  opts: { tree: boolean; filter: string; collapsed: Record<string, boolean> },
): FileRow[] {
  const tests = files.filter((f) => isTest(f.path));
  if (!tests.length) return buildFileRows(files, opts);
  const main = files.filter((f) => !isTest(f.path));
  const testRows = buildFileRows(tests, { ...opts, section: "tests" });
  const count = testRows.filter((r) => r.kind === "file").length;
  const filtering = opts.filter.trim().length > 0;
  const open = filtering || !opts.collapsed["section:tests"];
  const rows = buildFileRows(main, opts);
  if (count) rows.push({ kind: "section", key: "section:tests", section: "tests", count, open });
  if (open) rows.push(...testRows);
  return rows;
}
