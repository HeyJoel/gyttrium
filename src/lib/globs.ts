/**
 * Minimal gitignore-style globs for repo-relative paths (forward slashes):
 *   `**` any number of folders, `*` anything except `/`, `?` one character.
 * A pattern without a `/` matches the file name anywhere (like .gitignore).
 * Blank lines and lines starting with `#` are ignored. Case-sensitive.
 */
export function compileGlobs(text: string): (path: string) => boolean {
  const regexes: RegExp[] = [];
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    try {
      regexes.push(globToRegex(line));
    } catch {
      /* skip invalid patterns */
    }
  }
  if (!regexes.length) return () => false;
  return (path) => regexes.some((r) => r.test(path));
}

export function globToRegex(glob: string): RegExp {
  let g = glob.replace(/^\/+/, "");
  // No slash: match the name at any depth.
  if (!g.includes("/")) g = "**/" + g;
  let re = "";
  for (let i = 0; i < g.length; i++) {
    const c = g[i];
    if (c === "*") {
      if (g[i + 1] === "*") {
        // "**/" = zero or more folders; trailing "**" = anything.
        if (g[i + 2] === "/") {
          re += "(?:.*/)?";
          i += 2;
        } else {
          re += ".*";
          i += 1;
        }
      } else re += "[^/]*";
    } else if (c === "?") re += "[^/]";
    else re += c.replace(/[.+^${}()|[\]\\]/g, "\\$&");
  }
  return new RegExp("^" + re + "$");
}

export const DEFAULT_TEST_PATTERNS = `# .NET test projects (any folder with "Tests" in its name)
**/*Tests*/**
**/*Test/**
# Conventional test folders
**/test/**
**/tests/**
**/__tests__/**
# Test files next to the code they test (JS/TS, Go, Python, Ruby)
*.test.*
*.spec.*
*_test.*
test_*.py
*_spec.rb`;
