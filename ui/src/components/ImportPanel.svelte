<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type AdoptReport, type FormatInfo, type ImportSummary } from "../lib/api";
  import { ui, toastError } from "../lib/stores.svelte";

  let { ondone }: { ondone?: () => void } = $props();

  let formats = $state<FormatInfo[]>([]);
  let format = $state<string>("auto");
  let password = $state("");
  let path = $state<string | null>(null);
  let pasted = $state("");
  let busy = $state(false);
  let summary = $state<ImportSummary | null>(null);
  let adopt = $state<AdoptReport | null>(null);
  let adoptPassword = $state(true);

  onMount(async () => {
    formats = await api.restoreFormats();
  });

  const encryptable = $derived(
    format === "auto" || formats.find((f) => f.id === format)?.encryptable === true,
  );

  async function pick() {
    const p = await open({ multiple: false, directory: false, title: "Select a backup file" });
    if (typeof p === "string") path = p;
  }

  async function runFile() {
    if (!path) return;
    busy = true;
    summary = null;
    try {
      summary = await api.importFile(path, format === "auto" ? null : format, password || null);
      ondone?.();
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }

  async function runText() {
    busy = true;
    summary = null;
    try {
      summary = await api.importText(pasted);
      pasted = "";
      ondone?.();
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }

  async function runAdopt() {
    busy = true;
    adopt = null;
    try {
      adopt = await api.adoptFlatpak(adoptPassword);
      ondone?.();
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="stack">
  {#if ui.info?.adopt_available}
    <section class="card pad stack">
      <h3>Adopt GNOME Authenticator (Flatpak) secrets</h3>
      <p class="small muted">
        Reads the secrets of the installed GNOME Authenticator flatpak (with the key its secret portal keeps in your
        login keyring) and stores them in this app's secret store under the same IDs. The shared database is not
        changed and no export file is needed.
      </p>
      <label class="row small"><input type="checkbox" bind:checked={adoptPassword} style="width:auto" /> Also adopt its lock password (if this app has none)</label>
      <button class="primary" disabled={busy} onclick={runAdopt}>Adopt secrets</button>
      {#if adopt}
        <p class="small" role="status">
          Adopted {adopt.adopted}, already present {adopt.already_present}, missing {adopt.missing}
          {#if adopt.orphan_tokens}, {adopt.orphan_tokens} keyring tokens without an account{/if}
          {#if adopt.password_adopted}; lock password adopted (takes effect on next lock){/if}.
        </p>
      {/if}
    </section>
  {/if}

  <section class="card pad stack">
    <h3>Import a backup file</h3>
    <p class="small muted">
      In GNOME Authenticator use <em>Backup</em> → Aegis (optionally encrypted), andOTP, or “Authenticator” (plain-text
      otpauth list). Backups from Aegis, andOTP, Bitwarden, FreeOTP+, Google Authenticator, Raivo and Yandex work too.
    </p>
    <div class="row">
      <button onclick={pick}>Choose file…</button>
      <span class="grow small mono path">{path ?? "No file selected"}</span>
    </div>
    <label class="field">
      Format
      <select bind:value={format}>
        <option value="auto">Detect automatically</option>
        {#each formats as f (f.id)}<option value={f.id}>{f.title} — {f.subtitle}</option>{/each}
      </select>
    </label>
    {#if encryptable}
      <label class="field">
        Password (only for encrypted backups)
        <input type="password" bind:value={password} autocomplete="off" />
      </label>
    {/if}
    <button class="primary" disabled={!path || busy} onclick={runFile}>{busy ? "Importing…" : "Import"}</button>
  </section>

  <section class="card pad stack">
    <h3>Paste otpauth:// links</h3>
    <textarea rows="3" placeholder="otpauth://totp/… (one per line) or otpauth-migration://…" bind:value={pasted}></textarea>
    <button disabled={!pasted.trim() || busy} onclick={runText}>Import pasted text</button>
  </section>

  {#if summary}
    <section class="card pad stack" role="status">
      <h3>Import result ({summary.format})</h3>
      <p class="small">
        <strong>{summary.adopted + summary.created}</strong> imported
        ({summary.adopted} re-attached to existing accounts, {summary.created} new),
        {summary.skipped} already present, {summary.failed} failed.
      </p>
      {#if summary.failed}
        <ul class="small">
          {#each summary.results.filter((r) => r.outcome === "failed") as r, i (i)}
            <li>{r.issuer} / {r.account}: {r.error}</li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
</div>

<style>
  .pad {
    padding: 14px;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  p {
    margin: 0;
  }
</style>
