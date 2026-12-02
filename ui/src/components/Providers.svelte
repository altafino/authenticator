<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type Algorithm, type Method, type Provider } from "../lib/api";
  import { toast, toastError, ui } from "../lib/stores.svelte";
  import Modal from "./Modal.svelte";
  import ProviderIcon, { forgetProviderIcons } from "./ProviderIcon.svelte";

  let { onclose }: { onclose: () => void } = $props();

  type Draft = {
    id: number | null;
    name: string;
    website: string;
    help_url: string;
    period: number;
    digits: number;
    default_counter: number;
    algorithm: Algorithm;
    method: Method;
  };

  let providers = $state<Provider[]>([]);
  let query = $state("");
  let draft = $state<Draft | null>(null);

  async function load() {
    providers = await api.providers().catch((e) => (toastError(e), []));
  }
  onMount(load);

  const filtered = $derived(
    providers
      .filter((p) => p.name.toLowerCase().includes(query.toLowerCase()))
      .sort((a, b) => a.name.localeCompare(b.name))
      .slice(0, 200),
  );

  function edit(p: Provider | null) {
    draft = p
      ? { id: p.id, name: p.name, website: p.website ?? "", help_url: p.help_url ?? "", period: p.period, digits: p.digits, default_counter: p.default_counter, algorithm: p.algorithm, method: p.method }
      : { id: null, name: "", website: "", help_url: "", period: 30, digits: 6, default_counter: 1, algorithm: "sha1", method: "totp" };
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!draft) return;
    try {
      await api.saveProvider({ ...draft, website: draft.website || null, help_url: draft.help_url || null });
      toast("Provider saved");
      draft = null;
      await load();
    } catch (err) {
      toastError(err);
    }
  }

  /** The provider being edited, as last loaded (for its current image). */
  const editing = $derived(draft?.id ? providers.find((p) => p.id === draft!.id) ?? null : null);

  async function setImage(reset: boolean) {
    if (!editing) return;
    let path: string | null = null;
    if (!reset) {
      const picked = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico"] }],
      });
      if (typeof picked !== "string") return;
      path = picked;
    }
    try {
      await api.setProviderImage(editing.id, path);
      forgetProviderIcons(editing.id);
      await load();
      toast(reset ? "Provider image reset" : "Provider image set");
    } catch (err) {
      toastError(err);
    }
  }

  async function remove() {
    if (!draft?.id) return;
    try {
      await api.deleteProvider(draft.id);
      toast("Provider deleted");
      draft = null;
      await load();
    } catch (err) {
      toastError(err);
    }
  }
</script>

<Modal title={draft ? (draft.id ? "Edit provider" : "New provider") : "Providers"} {onclose}>
  {#if draft}
    <form id="prov-form" class="stack" onsubmit={save}>
      {#if editing}
        <div class="row image-row">
          <ProviderIcon provider={editing} size={96} />
          <div class="stack">
            <div class="row">
              <button type="button" disabled={ui.info?.db_read_only} onclick={() => setImage(false)}>Choose image…</button>
              {#if editing.image_uri}
                <button type="button" disabled={ui.info?.db_read_only} onclick={() => setImage(true)} title="Use the website's icon again">Reset</button>
              {/if}
            </div>
            <span class="small muted">Shown for every account of this provider, also in GNOME Authenticator.</span>
          </div>
        </div>
      {/if}
      <label class="field">Name <input required bind:value={draft.name} /></label>
      <label class="field">Website <input type="url" bind:value={draft.website} /></label>
      <label class="field">Help URL <input type="url" bind:value={draft.help_url} /></label>
      <div class="grid">
        <label class="field">
          Method
          <select bind:value={draft.method}>
            <option value="totp">Time-based</option>
            <option value="hotp">Counter-based</option>
            <option value="steam">Steam</option>
          </select>
        </label>
        <label class="field">
          Algorithm
          <select bind:value={draft.algorithm}>
            <option value="sha1">SHA-1</option>
            <option value="sha256">SHA-256</option>
            <option value="sha512">SHA-512</option>
          </select>
        </label>
        <label class="field">Digits <input type="number" min="1" max="9" bind:value={draft.digits} /></label>
        {#if draft.method === "hotp"}
          <label class="field">Default counter <input type="number" min="0" bind:value={draft.default_counter} /></label>
        {:else}
          <label class="field">Period (s) <input type="number" min="1" bind:value={draft.period} /></label>
        {/if}
      </div>
      <p class="small muted">Changes apply to every account of this provider.</p>
    </form>
  {:else}
    <div class="stack">
      <div class="row">
        <input class="grow" type="search" placeholder="Search {providers.length} providers" bind:value={query} aria-label="Search providers" />
        <button onclick={() => edit(null)}>New</button>
      </div>
      <ul class="list card">
        {#each filtered as p (p.id)}
          <li>
            <button class="row item" onclick={() => edit(p)}>
              <ProviderIcon provider={p} size={32} />
              <span class="grow">{p.name}</span>
              <span class="small muted">{p.method.toUpperCase()}</span>
            </button>
          </li>
        {/each}
      </ul>
    </div>
  {/if}
  {#snippet footer()}
    {#if draft}
      {#if draft.id}<button class="danger" onclick={remove}>Delete</button>{/if}
      <span class="grow"></span>
      <button onclick={() => (draft = null)}>Back</button>
      <button class="primary" type="submit" form="prov-form">Save</button>
    {:else}
      <button onclick={onclose}>Close</button>
    {/if}
  {/snippet}
</Modal>

<style>
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 50vh;
    overflow: auto;
  }
  .item {
    width: 100%;
    border: none;
    border-radius: 0;
    border-bottom: 1px solid var(--border);
    background: transparent;
    text-align: left;
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  p {
    margin: 0;
  }
  .image-row {
    gap: 14px;
    align-items: center;
  }
</style>
