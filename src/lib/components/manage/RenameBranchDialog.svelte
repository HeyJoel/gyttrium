<script lang="ts">
  import RichText from "../RichText.svelte";
  import { code } from "#lib/richText.ts";
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { store } from "#lib/store.svelte.ts";
  import Modal from "./Modal.svelte";
  import Callout from "../form/Callout.svelte";
  import Option from "../form/Option.svelte";
  import Field from "../form/Field.svelte";

  let { repo, branch, onclose }: { repo: string; branch: string; onclose: () => void } = $props();

  let name = $state("");
  let unsetUpstream = $state(false);
  let upstream = $state<string | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let input: HTMLInputElement;

  onMount(() => {
    name = branch;
    // Select the last path segment, the part usually being renamed.
    requestAnimationFrame(() => {
      input.focus();
      input.setSelectionRange(branch.lastIndexOf("/") + 1, branch.length);
    });
    api
      .pushInfo(repo, branch)
      .then((i) => (upstream = i.hasUpstream ? `${i.upstreamRemote}/${i.upstreamBranch}` : null))
      .catch(() => {});
  });

  let changed = $derived(name.trim() !== "" && name.trim() !== branch);

  async function rename() {
    if (!changed || busy) return;
    busy = true;
    error = null;
    try {
      await store.renameBranch(repo, branch, name.trim(), unsetUpstream);
      onclose();
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<Modal title="Rename branch" size="s" {busy} {onclose}>
  <Field>
    {#snippet label()}New name for <RichText text={code(branch)} />{/snippet}
    <input
      aria-label="New name for {branch}"
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
      type="text"
      class="text-field mono"
      bind:this={input}
      bind:value={name}
    />
  </Field>
  {#if upstream}
    <p class="note">
      This renames the local branch only; <RichText text={code(upstream)} /> keeps its name and pushes still go there.
    </p>
    <Option
      bind:checked={unsetUpstream}
      description="The next push then creates the branch on the remote under its new name."
    >
      Stop tracking <RichText text={code(upstream)} />
    </Option>
  {/if}
  {#if error}<Callout kind="error">{error}</Callout>{/if}

  {#snippet actions()}
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class="primary" disabled={!changed || busy} onclick={rename}>{busy ? "Renaming…" : "Rename"}</button>
  {/snippet}
</Modal>
