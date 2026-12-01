<script lang="ts">
  import { onMount } from "svelte";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api, type Account, type Code } from "../lib/api";
  import { ui, refreshInfo, toast, toastError } from "../lib/stores.svelte";
  import AccountRow from "./AccountRow.svelte";
  import AddAccount from "./AddAccount.svelte";
  import AccountDetails from "./AccountDetails.svelte";
  import Preferences from "./Preferences.svelte";
  import Providers from "./Providers.svelte";
  import ImportExport from "./ImportExport.svelte";

  let accounts = $state<Account[]>([]);
  let codes = $state<Record<number, Code>>({});
  let query = $state("");
  let now = $state(Date.now() / 1000);
  let dialog = $state<null | "add" | "prefs" | "providers" | "backup">(null);
  let details = $state<Account | null>(null);
  let menuOpen = $state(false);
  let searchEl = $state<HTMLInputElement>();

  async function load() {
    try {
      accounts = await api.accounts();
      await loadCodes();
    } catch (e) {
      toastError(e);
    }
  }

  async function loadCodes() {
    const list = await api.codes();
    codes = Object.fromEntries(list.map((c) => [c.id, c]));
  }

  onMount(() => {
    load();
    const t = setInterval(() => {
      now = Date.now() / 1000;
      const expired = Object.values(codes).some((c) => c.valid_until !== null && c.valid_until <= now);
      if (expired) loadCodes().catch(toastError);
    }, 250);
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "f") {
        e.preventDefault();
        searchEl?.focus();
      } else if ((e.ctrlKey || e.metaKey) && e.key === "n") {
        e.preventDefault();
        dialog = "add";
      } else if ((e.ctrlKey || e.metaKey) && e.key === "l") {
        e.preventDefault();
        lockNow();
      } else if ((e.ctrlKey || e.metaKey) && e.key === "p") {
        e.preventDefault();
        dialog = "providers";
      } else if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        dialog = "prefs";
      } else if ((e.ctrlKey || e.metaKey) && (e.key === "q" || e.key === "w")) {
        e.preventDefault();
        getCurrentWindow().close();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      clearInterval(t);
      window.removeEventListener("keydown", onKey);
    };
  });

  const filtered = $derived.by(() => {
    const terms = query.toLowerCase().split(/\s+/).filter(Boolean);
    if (!terms.length) return accounts;
    // upstream: every term must match the account or provider name
    return accounts.filter((a) =>
      terms.every((t) => a.name.toLowerCase().includes(t) || a.provider.name.toLowerCase().includes(t)),
    );
  });

  const groups = $derived.by(() => {
    const m = new Map<number, Account[]>();
    for (const a of filtered) {
      const g = m.get(a.provider.id);
      if (g) g.push(a);
      else m.set(a.provider.id, [a]);
    }
    return [...m.values()];
  });

  async function copy(a: Account) {
    const c = codes[a.id];
    if (!c?.code) return;
    try {
      await writeText(c.code.replace(/\s/g, ""));
      toast("Code copied");
      if (a.provider.method === "hotp") {
        await api.hotpAdvance(a.id);
        await load();
      }
    } catch (e) {
      toastError(e);
    }
  }

  async function lockNow() {
    if (!ui.info?.has_password) {
      toast("Set a password in Preferences to enable locking");
      return;
    }
    await api.lock();
    await refreshInfo();
  }

  function closeAll() {
    dialog = null;
    details = null;
    load();
    refreshInfo();
  }
</script>

<div class="shell">
  <header class="bar row">
    <button class="icon" aria-label="Add account (Ctrl+N)" title="Add account" onclick={() => (dialog = "add")}>＋</button>
    <input
      class="grow search"
      type="search"
      placeholder="Search"
      aria-label="Search accounts"
      bind:this={searchEl}
      bind:value={query}
    />
    {#if ui.info?.has_password}
      <button class="icon" aria-label="Lock (Ctrl+L)" title="Lock" onclick={lockNow}>🔒</button>
    {/if}
    <div class="menu-wrap">
      <button class="icon" aria-label="Main menu" aria-haspopup="menu" aria-expanded={menuOpen} onclick={() => (menuOpen = !menuOpen)}>☰</button>
      {#if menuOpen}
        <div class="menu card" role="menu">
          <button role="menuitem" onclick={() => ((dialog = "providers"), (menuOpen = false))}>Providers</button>
          <button role="menuitem" onclick={() => ((dialog = "backup"), (menuOpen = false))}>Import / Export</button>
          <button role="menuitem" onclick={() => ((dialog = "prefs"), (menuOpen = false))}>Preferences</button>
        </div>
      {/if}
    </div>
  </header>

  {#if ui.info?.db_read_only}
    <p class="warn banner">This database was written by a newer GNOME Authenticator; it is opened read-only.</p>
  {/if}

  <main>
    {#if accounts.length === 0}
      <div class="empty stack">
        <h2>No accounts yet</h2>
        <p class="muted">Add one, or import your GNOME Authenticator backup.</p>
        <div class="row" style="justify-content:center">
          <button class="primary" onclick={() => (dialog = "add")}>Add account</button>
          <button onclick={() => (dialog = "backup")}>Import</button>
        </div>
      </div>
    {:else if filtered.length === 0}
      <p class="empty muted">No results for “{query}”.</p>
    {:else}
      {#each groups as g (g[0].provider.id)}
        <section class="group">
          <h3 class="provider">{g[0].provider.name}</h3>
          <div class="card list">
            {#each g as a (a.id)}
              <AccountRow
                account={a}
                code={codes[a.id]}
                {now}
                oncopy={() => copy(a)}
                onopen={() => (details = a)}
              />
            {/each}
          </div>
        </section>
      {/each}
    {/if}
  </main>
</div>

{#if dialog === "add"}<AddAccount onclose={closeAll} />{/if}
{#if dialog === "prefs"}<Preferences onclose={closeAll} />{/if}
{#if dialog === "providers"}<Providers onclose={closeAll} />{/if}
{#if dialog === "backup"}<ImportExport onclose={closeAll} />{/if}
{#if details}<AccountDetails account={details} code={codes[details.id]} {now} onclose={closeAll} />{/if}

<svelte:window onclick={(e) => { if (menuOpen && !(e.target as HTMLElement).closest(".menu-wrap")) menuOpen = false; }} />

<style>
  .shell {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  .bar {
    padding: 8px 10px;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
    position: sticky;
    top: 0;
    z-index: 5;
  }
  .search {
    padding: 6px 10px;
  }
  .menu-wrap {
    position: relative;
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    display: flex;
    flex-direction: column;
    padding: 6px;
    min-width: 180px;
    z-index: 10;
  }
  .menu button {
    border: none;
    text-align: left;
  }
  main {
    flex: 1;
    overflow: auto;
    padding: 12px 12px 32px;
  }
  .group {
    margin-bottom: 14px;
  }
  .provider {
    font-size: 13px;
    color: var(--muted);
    font-weight: 600;
    margin: 4px 6px 6px;
  }
  .list {
    overflow: hidden;
  }
  .empty {
    text-align: center;
    margin-top: 18vh;
  }
  .empty p {
    margin: 0;
  }
  .banner {
    margin: 8px 12px 0;
  }
</style>
