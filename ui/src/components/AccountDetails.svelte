<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { ask, open } from "@tauri-apps/plugin-dialog";
  import { api, type Account, type Code, type Provider } from "../lib/api";
  import { toast, toastError, ui } from "../lib/stores.svelte";
  import { selectWhole } from "../lib/codeSelection";
  import CodeMenu, { menuPos, type MenuPos } from "./CodeMenu.svelte";
  import Modal from "./Modal.svelte";
  import ProviderIcon, { forgetProviderIcons } from "./ProviderIcon.svelte";

  let {
    account,
    code,
    now,
    pinned,
    dbPath,
    ontogglepin,
    oncopy,
    onchanged,
    onclose,
  }: {
    account: Account;
    code: Code | undefined;
    now: number;
    pinned: boolean;
    dbPath: string;
    ontogglepin: () => Promise<void> | void;
    oncopy: () => void;
    /** An icon changed: reload the list (and this account). */
    onchanged: () => Promise<void> | void;
    onclose: () => void;
  } = $props();

  let name = $state(untrack(() => account.name));
  let providerName = $state(untrack(() => account.provider.name));
  let counter = $state(untrack(() => account.counter));
  let providers = $state<Provider[]>([]);
  let secret = $state<{ secret: string; uri: string; qr_svg: string } | null>(null);
  let busy = $state(false);
  let menu = $state<MenuPos | null>(null);

  // Copying an HOTP code here advances the stored counter; Save must not write the old one back.
  let storedCounter = untrack(() => account.counter);
  $effect(() => {
    if (account.counter !== storedCounter) counter = storedCounter = account.counter;
  });

  onMount(async () => {
    providers = await api.providers().catch(() => []);
  });

  const qrUrl = $derived(secret ? "data:image/svg+xml;base64," + btoa(secret.qr_svg) : null);

  async function reveal() {
    try {
      secret = await api.accountSecret(account.id);
    } catch (e) {
      toastError(e);
    }
  }

  async function save() {
    busy = true;
    try {
      await api.updateAccount({
        id: account.id,
        name,
        provider_name: providerName,
        counter: account.provider.method === "hotp" ? counter : null,
      });
      toast("Saved");
      onclose();
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }

  const IMAGE_FILTER = [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico"] }];

  async function pickImage(): Promise<string | null> {
    const path = await open({ multiple: false, directory: false, filters: IMAGE_FILTER });
    return typeof path === "string" ? path : null;
  }

  async function iconChange(run: () => Promise<void>, done: string) {
    busy = true;
    try {
      await run();
      await onchanged();
      toast(done);
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }

  async function chooseAccountIcon() {
    const path = await pickImage();
    if (path) await iconChange(() => api.setAccountIcon(dbPath, account.id, path), "Account icon set");
  }

  const removeAccountIcon = () => iconChange(() => api.setAccountIcon(dbPath, account.id, null), "Account icon removed");

  async function chooseProviderImage() {
    const path = await pickImage();
    if (!path) return;
    await iconChange(async () => {
      await api.setProviderImage(account.provider.id, path);
      forgetProviderIcons(account.provider.id);
    }, "Provider image set");
  }

  const resetProviderImage = () =>
    iconChange(async () => {
      await api.setProviderImage(account.provider.id, null);
      forgetProviderIcons(account.provider.id);
    }, "Provider image reset");

  async function remove() {
    const ok = await ask(`Delete “${account.name}” (${account.provider.name})? This cannot be undone. The secret is removed from this app's secret store.`, {
      title: "Delete account",
      kind: "warning",
      okLabel: "Delete",
    });
    if (!ok) return;
    try {
      await api.deleteAccount(account.id);
      toast("Account deleted");
      onclose();
    } catch (e) {
      toastError(e);
    }
  }
</script>

<Modal title="Account details" {onclose}>
  <div class="stack">
    <div class="row head">
      <ProviderIcon provider={account.provider} icon={account.icon} size={96} />
      <div class="grow">
        {#if code?.code}
          <!-- svelte-ignore a11y_no_static_element_interactions (tabindex makes the menu reachable by keyboard) -->
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <span
            class="code mono"
            data-code-id={account.id}
            tabindex="0"
            ondblclick={selectWhole}
            oncontextmenu={(e) => {
              e.preventDefault();
              menu = menuPos(e);
            }}>{code.code}</span
          >
        {:else}
          <div class="code mono">—</div>
        {/if}
        {#if code?.valid_until}<div class="small muted">{Math.ceil(code.valid_until - now)} s left</div>{/if}
        {#if !account.has_secret}<div class="small danger-text">Secret missing — import it from a backup</div>{/if}
      </div>
    </div>

    <div class="row">
      <button aria-pressed={pinned} onclick={ontogglepin}>{pinned ? "Unpin from top" : "Pin to top"}</button>
      <span class="small muted">Ctrl+D in the list</span>
    </div>

    <section class="icons stack" aria-labelledby="det-icon-h">
      <h3 id="det-icon-h" class="small muted">Icon</h3>
      <div class="row icon-row">
        <span class="grow">This account only</span>
        <button disabled={busy} onclick={chooseAccountIcon}>{account.icon ? "Change…" : "Choose image…"}</button>
        {#if account.icon}<button disabled={busy} onclick={removeAccountIcon}>Remove</button>{/if}
      </div>
      <div class="row icon-row">
        <span class="grow">
          All “{account.provider.name}” accounts
          <span class="small muted">· also shown in GNOME Authenticator</span>
        </span>
        <button disabled={busy || ui.info?.db_read_only} onclick={chooseProviderImage}>Choose image…</button>
        {#if account.provider.image_uri}
          <button disabled={busy || ui.info?.db_read_only} onclick={resetProviderImage} title="Use the website's icon again">Reset</button>
        {/if}
      </div>
    </section>

    <label class="field">Account <input bind:value={name} /></label>
    <label class="field">
      Provider
      <input list="det-providers" bind:value={providerName} />
      <datalist id="det-providers">{#each providers as p (p.id)}<option value={p.name}></option>{/each}</datalist>
    </label>
    {#if account.provider.method === "hotp"}
      <label class="field">Counter <input type="number" min="0" bind:value={counter} /></label>
    {/if}
    <p class="small muted">
      {account.provider.method === "hotp" ? "Counter-based" : account.provider.method === "steam" ? "Steam" : "Time-based"}
      · {account.provider.algorithm.toUpperCase()} · {account.provider.digits} digits
      {#if account.provider.method !== "hotp"}· {account.provider.period} s{/if}
    </p>
    {#if account.provider.website || account.provider.help_url}
      <div class="row">
        {#if account.provider.website}<button onclick={() => openUrl(account.provider.website!)}>Website</button>{/if}
        {#if account.provider.help_url}<button onclick={() => openUrl(account.provider.help_url!)}>How to set up</button>{/if}
      </div>
    {/if}

    {#if account.has_secret}
      {#if secret && qrUrl}
        <div class="qr stack">
          <img src={qrUrl} alt="QR code for this account" width="220" height="220" />
          <code class="mono small secret">{secret.secret}</code>
          <div class="row">
            <button onclick={() => writeText(secret!.secret).then(() => toast("Secret copied"))}>Copy secret</button>
            <button onclick={() => writeText(secret!.uri).then(() => toast("Link copied"))}>Copy otpauth link</button>
            <button onclick={() => (secret = null)}>Hide</button>
          </div>
        </div>
      {:else}
        <button onclick={reveal}>Show QR code and secret</button>
      {/if}
    {/if}
  </div>
  {#snippet footer()}
    <button class="danger" onclick={remove}>Delete</button>
    <span class="grow"></span>
    <button onclick={onclose}>Cancel</button>
    <button class="primary" disabled={busy || !name.trim() || !providerName.trim()} onclick={save}>Save</button>
  {/snippet}
  <!-- Inside the dialog: everything outside a modal dialog is inert. -->
  {#if menu}
    <CodeMenu
      pos={menu}
      label={account.provider.method === "hotp" ? "Copy code and advance counter" : "Copy code"}
      {oncopy}
      onclose={() => (menu = null)}
    />
  {/if}
</Modal>

<style>
  .head {
    gap: 14px;
  }
  .icons {
    gap: 6px;
  }
  .icons h3 {
    margin: 0;
    font-weight: 600;
  }
  .icon-row {
    flex-wrap: wrap;
    gap: 6px;
  }
  .code {
    font-size: 30px;
    font-weight: 700;
    color: var(--accent);
    -webkit-user-select: text;
    user-select: text;
  }
  span.code {
    cursor: text;
    border-radius: 6px;
  }
  span.code:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .danger-text {
    color: var(--danger);
  }
  .qr {
    align-items: center;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 12px;
  }
  .qr img {
    background: #fff;
    border-radius: 8px;
  }
  .secret {
    overflow-wrap: anywhere;
    text-align: center;
    user-select: all;
  }
  p {
    margin: 0;
  }
</style>
