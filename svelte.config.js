// Tauri doesn't have a Node.js server to do proper SSR
// so we use adapter-static with a fallback to index.html to put the site in SPA mode
// See: https://svelte.dev/docs/kit/single-page-apps
// See: https://v2.tauri.app/start/frontend/sveltekit/ for more info
import adapter from "@sveltejs/adapter-static";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";

/** @type {import('@sveltejs/kit').Config} */
const config = {
  preprocess: vitePreprocess(),
  kit: {
    adapter: adapter({
      fallback: "index.html",
    }),
    alias: {
      // Monaco's package "exports" don't expose the raw ESM tree we need for a
      // slimmed-down build, so point straight at it.
      "monaco-esm": "node_modules/monaco-editor/esm/vs",
      "monaco-esm/*": "node_modules/monaco-editor/esm/vs/*",
    },
  },
};

export default config;
