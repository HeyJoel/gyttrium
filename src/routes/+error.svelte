<script lang="ts">
  // Errors SvelteKit catches itself (the page's own boundary in +page.svelte
  // catches most first).
  import "../app.css";
  import { page } from "$app/state";
  import CrashScreen from "#lib/components/CrashScreen.svelte";
</script>

<CrashScreen error={page.error ?? `Error ${page.status}`} />
