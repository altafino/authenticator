<script lang="ts">
  import { untrack } from "svelte";
  import { ask, open, save } from "@tauri-apps/plugin-dialog";
  import { api, type Settings } from "../lib/api";
  import { ui, applyTheme, refreshInfo, toast, toastError } from "../lib/stores.svelte";
  import Modal from "./Modal.svelte";

  let {
    onclose,
    dbPath = null,
    canResetOrder = false,
  }: { onclose: () => void; dbPath?: string | null; canResetOrder?: boolean } = $props();

  let orderCustomised = $state(untrack(() => canResetOrder));

  async function resetOrder() {
    if (!dbPath) return;
    const ok = await ask("Sort all groups and accounts alphabetically again? Pinned accounts stay pinned.", {
      title: "Reset order",
      kind: "warning",
      okLabel: "Reset",
    });
    if (!ok) return;
    try {
      await api.resetOrder(dbPath);
      orderCustomised = false;
      toast("Order reset");
    } catch (e) {
      toastError(e);
    }
  }

  const info = $derived(ui.info!);
  let settings = $state<Settings>({ ...ui.info!.settings });
  let current = $state("");
  let next = $state("");
  let repeat = $state("");

  async function persist() {
    try {
      await api.saveSettings(settings);
      applyTheme(settings.theme);
      await refreshInfo();
    } catch (e) {
      toastError(e);
    }
  }

  async function setPassword(e: SubmitEvent) {
    e.preventDefault();
    if (next !== repeat) return toast("Passwords do not match", "error");
    try {
      await api.setPassword(info.has_password ? current : null, next);
      current = next = repeat = "";
      toast("Password saved");
      await refreshInfo();
    } catch (err) {
      toastError(err);
    }
  }

  async function removePassword() {
    try {
      await api.removePassword(current);
      current = "";
      settings.auto_lock = false;
      await persist();
      toast("Password removed");
    } catch (err) {
      toastError(err);
    }
  }

  async function switchDb(kind: "flatpak" | "default" | "open" | "new") {
    try {
      let path: string | null = null;
      let create = false;
      if (kind === "flatpak") path = info.flatpak_db_path;
      if (kind === "default") {
        path = info.default_db_path;
        create = !info.default_db_exists;
      }
      if (kind === "open") {
        const p = await open({ multiple: false, title: "Select authenticator.db" });
        path = typeof p === "string" ? p : null;
      }
      if (kind === "new") {
        path = await save({ title: "Create a new database", defaultPath: "authenticator.db" });
        create = true;
      }
      if (!path) return;
      await api.chooseDb(path, create);
      await refreshInfo();
      toast("Database switched");
    } catch (e) {
      toastError(e);
    }
  }
</script>

<Modal title="Preferences" {onclose}>
  <div class="stack">
    <section class="stack">
      <h3>Appearance</h3>
      <label class="field">
        Theme
        <select bind:value={settings.theme} onchange={persist}>
          <option value="system">Follow system</option>
          <option value="light">Light</option>
          <option value="dark">Dark</option>
        </select>
      </label>
      <label class="row"><input type="checkbox" style="width:auto" bind:checked={settings.download_favicons} onchange={persist} /> Download provider icons</label>
    </section>

    <section class="stack">
      <h3>List</h3>
      <div class="row">
        <button disabled={!orderCustomised || !dbPath} onclick={resetOrder}>Reset order to alphabetical</button>
      </div>
      <p class="small muted">Pins and order are stored only in this app. GNOME Authenticator keeps its own A–Z list.</p>
    </section>

    <section class="stack">
      <h3>Privacy</h3>
      <form class="stack" onsubmit={setPassword}>
        {#if info.has_password}
          <label class="field">Current password <input type="password" bind:value={current} autocomplete="current-password" /></label>
        {/if}
        <label class="field">{info.has_password ? "New password" : "Password"} <input type="password" bind:value={next} autocomplete="new-password" /></label>
        <label class="field">Repeat <input type="password" bind:value={repeat} autocomplete="new-password" /></label>
        <div class="row">
          <button class="primary" disabled={!next || (info.has_password && !current)}>{info.has_password ? "Change password" : "Set password"}</button>
          {#if info.has_password}<button type="button" class="danger" disabled={!current} onclick={removePassword}>Remove password</button>{/if}
        </div>
      </form>
      <label class="row">
        <input type="checkbox" style="width:auto" bind:checked={settings.auto_lock} disabled={!info.has_password} onchange={persist} />
        Lock automatically when idle
      </label>
      <label class="field">
        Auto-lock after (minutes)
        <input type="number" min="1" max="120" bind:value={settings.auto_lock_timeout} disabled={!settings.auto_lock} onchange={persist} />
      </label>
    </section>

    <section class="stack">
      <h3>Data</h3>
      <p class="small mono path">{info.db_path}</p>
      {#if info.db_read_only}<p class="warn">Opened read-only: the database has newer migrations than this app knows.</p>{/if}
      <p class="small muted">Secrets: {info.store_backend ?? info.store_error}</p>
      <div class="dbs">
        {#if info.flatpak_db_exists && info.db_path !== info.flatpak_db_path}
          <button onclick={() => switchDb("flatpak")}>Use GNOME Flatpak DB</button>
        {/if}
        {#if info.default_db_path && info.db_path !== info.default_db_path}
          <button onclick={() => switchDb("default")}>{info.default_db_exists ? "Use default DB" : "Create default DB"}</button>
        {/if}
        <button onclick={() => switchDb("open")}>Open other…</button>
        <button onclick={() => switchDb("new")}>Create new…</button>
      </div>
      <p class="small muted">
        HOTP counters can drift when GNOME Authenticator and this app both generate codes from the same database. Keep
        one app as the primary for counter-based accounts.
      </p>
    </section>
  </div>
  {#snippet footer()}<button onclick={onclose}>Close</button>{/snippet}
</Modal>

<style>
  section + section {
    border-top: 1px solid var(--border);
    padding-top: 14px;
  }
  .path {
    overflow-wrap: anywhere;
    margin: 0;
  }
  .dbs {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  p {
    margin: 0;
  }
</style>
