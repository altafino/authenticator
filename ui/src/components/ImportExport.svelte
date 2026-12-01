<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { api, type ExportFormat } from "../lib/api";
  import { toast, toastError } from "../lib/stores.svelte";
  import Modal from "./Modal.svelte";
  import ImportPanel from "./ImportPanel.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let tab = $state<"import" | "export">("import");
  let format = $state<ExportFormat>("aegis");
  let password = $state("");
  let repeat = $state("");
  let result = $state<{ exported: number; missing: string[] } | null>(null);

  const names: Record<ExportFormat, [string, string]> = {
    aegis: ["Aegis JSON", "aegis-backup.json"],
    and_otp: ["andOTP JSON (plain text)", "andotp-backup.json"],
    otpauth_list: ["otpauth:// list (plain text, FreeOTP+ compatible)", "authenticator-backup.txt"],
  };

  async function run() {
    if (format === "aegis" && password !== repeat) return toast("Passwords do not match", "error");
    const path = await save({ title: "Export accounts", defaultPath: names[format][1] });
    if (!path) return;
    try {
      result = await api.exportFile(path, format, format === "aegis" && password ? password : null);
      toast(`Exported ${result.exported} account(s)`);
    } catch (e) {
      toastError(e);
    }
  }
</script>

<Modal title="Import / Export" {onclose}>
  <div class="tabs row" role="tablist">
    <button role="tab" aria-selected={tab === "import"} class:on={tab === "import"} onclick={() => (tab = "import")}>Import</button>
    <button role="tab" aria-selected={tab === "export"} class:on={tab === "export"} onclick={() => (tab = "export")}>Export</button>
  </div>
  {#if tab === "import"}
    <ImportPanel />
  {:else}
    <div class="stack">
      <label class="field">
        Format
        <select bind:value={format}>
          {#each Object.entries(names) as [id, [label]] (id)}<option value={id}>{label}</option>{/each}
        </select>
      </label>
      {#if format === "aegis"}
        <label class="field">Password (leave empty for an unencrypted file) <input type="password" bind:value={password} autocomplete="new-password" /></label>
        {#if password}<label class="field">Repeat password <input type="password" bind:value={repeat} autocomplete="new-password" /></label>{/if}
      {/if}
      {#if format !== "aegis" || !password}
        <p class="warn">This file will contain your secrets in plain text. Store it safely and delete it when done.</p>
      {/if}
      <button class="primary" onclick={run}>Export…</button>
      <p class="small muted">GNOME Authenticator can restore all three formats.</p>
      {#if result?.missing.length}
        <div class="warn">
          {result.missing.length} account(s) were skipped because their secret is not in this app's store:
          <ul>{#each result.missing as m, i (i)}<li>{m}</li>{/each}</ul>
        </div>
      {/if}
    </div>
  {/if}
  {#snippet footer()}<button onclick={onclose}>Close</button>{/snippet}
</Modal>

<style>
  .tabs {
    margin-bottom: 14px;
  }
  .tabs button {
    flex: 1;
  }
  .tabs button.on {
    background: var(--accent);
    color: var(--accent-text);
    border-color: transparent;
  }
  p {
    margin: 0;
  }
</style>
