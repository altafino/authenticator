<script lang="ts">
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { api } from "../lib/api";
  import { ui, refreshInfo, toastError } from "../lib/stores.svelte";
  import ImportPanel from "./ImportPanel.svelte";

  let step = $state<"db" | "secrets">(ui.info?.db_path ? "secrets" : "db");
  let busy = $state(false);
  let ack = $state(false);

  const info = $derived(ui.info!);
  const usingFlatpakDb = $derived(!!info.db_path && info.db_path === info.flatpak_db_path);

  async function choose(path: string | null, create: boolean) {
    if (!path) return;
    busy = true;
    try {
      await api.chooseDb(path, create);
      await refreshInfo();
      if (ui.info?.db_error) throw ui.info.db_error;
      step = "secrets";
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }

  async function pickExisting() {
    const p = await open({ multiple: false, title: "Select authenticator.db", filters: [{ name: "SQLite", extensions: ["db", "sqlite"] }] });
    if (typeof p === "string") await choose(p, false);
  }

  async function pickNew() {
    const p = await save({ title: "Create a new database", defaultPath: "authenticator.db" });
    if (p) await choose(p, true);
  }

  async function finish() {
    try {
      await api.saveSettings({ ...info.settings, onboarded: true, shared_db_warning_ack: ack || info.settings.shared_db_warning_ack });
      await refreshInfo();
    } catch (e) {
      toastError(e);
    }
  }
</script>

<div class="page">
  <header>
    <h1>Welcome to Authenticator</h1>
    <p class="muted">Two-factor codes that share their data with GNOME Authenticator.</p>
  </header>

  {#if step === "db"}
    <section class="stack">
      <h2>1. Choose the database</h2>
      <p class="small muted">
        The account list lives in a SQLite database with GNOME Authenticator's format. Point this app at the same file to
        see the same accounts in both. The file is backed up once before this app first writes to it.
      </p>
      {#if info.flatpak_db_exists}
        <button class="option primary" disabled={busy} onclick={() => choose(info.flatpak_db_path, false)}>
          <strong>Use GNOME Authenticator's database (Flatpak)</strong>
          <span class="small mono">{info.flatpak_db_path}</span>
        </button>
      {/if}
      {#if info.default_db_exists}
        <button class="option" disabled={busy} onclick={() => choose(info.default_db_path, false)}>
          <strong>Use the existing database at the default location</strong>
          <span class="small mono">{info.default_db_path}</span>
        </button>
      {:else if info.default_db_path}
        <button class="option" disabled={busy} onclick={() => choose(info.default_db_path, true)}>
          <strong>Create a new database at the default location</strong>
          <span class="small mono">{info.default_db_path}</span>
        </button>
      {/if}
      <div class="row">
        <button disabled={busy} onclick={pickExisting}>Open another file…</button>
        <button disabled={busy} onclick={pickNew}>Create new file…</button>
      </div>
      {#if info.store_error}
        <p class="warn" role="alert">The secret store is unavailable: {info.store_error}</p>
      {:else}
        <p class="small muted">Secrets are kept in: {info.store_backend}</p>
      {/if}
    </section>
  {:else}
    <section class="stack">
      <h2>2. Bring your secrets</h2>
      <p class="small muted">
        The database only holds account names and settings; each secret lives in a secret store. Import them once — from
        GNOME Authenticator directly (if offered) or from one of its backup files. Accounts without a secret show as
        “secret missing” until imported.
      </p>
      <ImportPanel />
      {#if usingFlatpakDb || info.flatpak_db_exists}
        <div class="warn stack">
          <span>
            <strong>Using both apps on one database:</strong> time-based (TOTP/Steam) accounts work in both. Counter-based
            (HOTP) accounts can drift if you generate codes in both apps — pick one app as the primary for HOTP.
          </span>
          <label class="row"><input type="checkbox" bind:checked={ack} style="width:auto" /> I understand</label>
        </div>
      {/if}
      <div class="row">
        <button onclick={() => (step = "db")}>Back</button>
        <span class="grow"></span>
        <button class="primary" disabled={(usingFlatpakDb || info.flatpak_db_exists) && !ack} onclick={finish}>Continue</button>
      </div>
    </section>
  {/if}
</div>

<style>
  .page {
    max-width: 560px;
    margin: 0 auto;
    padding: 24px 16px 48px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  header p {
    margin: 4px 0 0;
  }
  h1 {
    font-size: 22px;
  }
  .option {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    text-align: left;
    padding: 12px 14px;
  }
  .option .mono {
    opacity: 0.85;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
  }
</style>
