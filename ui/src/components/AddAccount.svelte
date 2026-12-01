<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { readImage } from "@tauri-apps/plugin-clipboard-manager";
  import { api, type Algorithm, type Method, type Provider, type Scanned } from "../lib/api";
  import { ui, toast, toastError } from "../lib/stores.svelte";
  import Modal from "./Modal.svelte";
  import Camera from "./Camera.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let providers = $state<Provider[]>([]);
  let issuer = $state("");
  let name = $state("");
  let secret = $state("");
  let website = $state("");
  let method = $state<Method>("totp");
  let algorithm = $state<Algorithm>("sha1");
  let digits = $state(6);
  let period = $state(30);
  let counter = $state(1);
  let showAdvanced = $state(false);
  let uri = $state("");
  let camera = $state(false);
  let busy = $state(false);

  onMount(async () => {
    providers = await api.providers().catch(() => []);
  });

  // Selecting a known provider pre-fills its settings (upstream completion).
  const known = $derived(providers.find((p) => p.name === issuer.trim()));
  $effect(() => {
    if (known) {
      method = known.method;
      algorithm = known.algorithm;
      digits = known.digits;
      period = known.period;
      counter = known.default_counter;
      website = known.website ?? "";
    }
  });
  $effect(() => {
    if (method === "steam") {
      digits = 5;
      period = 30;
      algorithm = "sha1";
    }
  });

  async function applyScan(s: Scanned) {
    if (s.kind === "migration") {
      if (!confirm(`This Google Authenticator export contains ${s.count} account(s). Import them all?`)) return;
      const r = await api.importText(s.data);
      toast(`Imported ${r.adopted + r.created}, skipped ${r.skipped}, failed ${r.failed}`);
      onclose();
      return;
    }
    issuer = s.issuer;
    name = s.name;
    secret = s.secret;
    method = s.method;
    algorithm = s.algorithm;
    if (s.digits) digits = s.digits;
    if (s.period) period = s.period;
    if (s.counter !== null) counter = s.counter;
    showAdvanced = s.method !== "totp" || s.algorithm !== "sha1" || (s.digits ?? 6) !== 6 || (s.period ?? 30) !== 30;
    toast("Account details filled in — check and save");
  }

  async function wrap(f: () => Promise<Scanned | null | undefined | void>) {
    busy = true;
    try {
      const s = await f();
      if (s) await applyScan(s);
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }

  const fromUri = () => wrap(() => api.parseUri(uri.trim()));
  const fromFile = () =>
    wrap(async () => {
      const p = await open({ multiple: false, title: "Select QR code", filters: [{ name: "Image", extensions: ["png", "jpg", "jpeg", "gif", "bmp", "webp"] }] });
      return typeof p === "string" ? api.scanImageFile(p) : null;
    });
  const fromScreenshot = () => wrap(() => api.scanScreenshot());
  const fromClipboard = () =>
    wrap(async () => {
      const img = await readImage();
      const { width, height } = await img.size();
      const rgba = await img.rgba();
      return api.scanRgba(width, height, Array.from(rgba));
    });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    try {
      await api.addAccount({
        issuer: issuer.trim(),
        name: name.trim(),
        secret,
        method,
        algorithm,
        digits: showAdvanced || known ? digits : null,
        period: showAdvanced || known ? period : null,
        counter: method === "hotp" ? counter : null,
        website: website.trim() || null,
      });
      toast("Account added");
      onclose();
    } catch (err) {
      toastError(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Add a new account" {onclose}>
  {#if camera}
    <Camera
      onresult={(s) => {
        camera = false;
        applyScan(s);
      }}
      oncancel={() => (camera = false)}
    />
  {:else}
    <div class="stack">
      <div class="scan">
        <button disabled={busy} onclick={() => (camera = true)}>📷 Camera</button>
        {#if ui.info?.platform === "linux"}
          <button disabled={busy} onclick={fromScreenshot}>🖥 Screenshot</button>
        {/if}
        <button disabled={busy} onclick={fromFile}>🖼 QR image…</button>
        <button disabled={busy} onclick={fromClipboard}>📋 Paste image</button>
      </div>
      <div class="row">
        <input class="grow" placeholder="otpauth://…" aria-label="otpauth URI" bind:value={uri} />
        <button disabled={!uri.trim() || busy} onclick={fromUri}>Use link</button>
      </div>
      <hr />
      <form id="add-form" class="stack" onsubmit={save}>
        <label class="field">
          Provider
          <input list="providers" required bind:value={issuer} autocomplete="off" />
          <datalist id="providers">
            {#each providers as p (p.id)}<option value={p.name}></option>{/each}
          </datalist>
        </label>
        <label class="field">Account <input required bind:value={name} autocomplete="off" /></label>
        <label class="field">
          Token (Base32 secret)
          <input class="mono" required bind:value={secret} autocomplete="off" spellcheck="false" />
        </label>
        {#if !known}
          <label class="field">Website (optional) <input type="url" bind:value={website} /></label>
        {/if}
        <button type="button" class="link" onclick={() => (showAdvanced = !showAdvanced)} aria-expanded={showAdvanced}>
          {showAdvanced ? "▾" : "▸"} Advanced
        </button>
        {#if showAdvanced}
          {#if known}
            <p class="small muted">
              Changing these updates the “{known.name}” provider for all its accounts, as GNOME Authenticator does.
            </p>
          {/if}
          <div class="grid">
            <label class="field">
              Method
              <select bind:value={method}>
                <option value="totp">Time-based</option>
                <option value="hotp">Counter-based</option>
                <option value="steam">Steam</option>
              </select>
            </label>
            <label class="field">
              Algorithm
              <select bind:value={algorithm} disabled={method === "steam"}>
                <option value="sha1">SHA-1</option>
                <option value="sha256">SHA-256</option>
                <option value="sha512">SHA-512</option>
              </select>
            </label>
            <label class="field">Digits <input type="number" min="1" max="9" bind:value={digits} disabled={method === "steam"} /></label>
            {#if method === "hotp"}
              <label class="field">Counter <input type="number" min="0" bind:value={counter} /></label>
            {:else}
              <label class="field">Period (s) <input type="number" min="1" bind:value={period} disabled={method === "steam"} /></label>
            {/if}
          </div>
        {/if}
      </form>
    </div>
  {/if}
  {#snippet footer()}
    {#if !camera}
      <button onclick={onclose}>Cancel</button>
      <button class="primary" type="submit" form="add-form" disabled={busy}>Add</button>
    {/if}
  {/snippet}
</Modal>

<style>
  .scan {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 8px;
  }
  hr {
    border: none;
    border-top: 1px solid var(--border);
    width: 100%;
    margin: 0;
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .link {
    border: none;
    background: none;
    padding: 0;
    text-align: left;
    color: var(--accent);
  }
  p {
    margin: 0;
  }
</style>
