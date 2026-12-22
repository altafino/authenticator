<script lang="ts">
  import { onMount, tick } from "svelte";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api, errorText, type Account, type AccountsView, type Code, type Section } from "../lib/api";
  import { ui, refreshInfo, toast, toastError } from "../lib/stores.svelte";
  import { move, startDrag, step } from "../lib/reorder";
  import { selectedCode } from "../lib/codeSelection";
  import AccountRow from "./AccountRow.svelte";
  import CodeMenu, { menuPos, type MenuPos } from "./CodeMenu.svelte";
  import AddAccount from "./AddAccount.svelte";
  import AccountDetails from "./AccountDetails.svelte";
  import Preferences from "./Preferences.svelte";
  import Providers from "./Providers.svelte";
  import ImportExport from "./ImportExport.svelte";
  import About from "./About.svelte";

  let view = $state<AccountsView | null>(null);
  let codes = $state<Record<number, Code>>({});
  let query = $state("");
  let now = $state(Date.now() / 1000);
  let dialog = $state<null | "add" | "prefs" | "providers" | "backup" | "about">(null);
  let details = $state<Account | null>(null);
  let menuOpen = $state(false);
  let codeMenu = $state<{ pos: MenuPos; account: Account } | null>(null);
  let searchEl = $state<HTMLInputElement>();
  let scroller = $state<HTMLElement>();
  let announcement = $state("");

  const allAccounts = $derived(view ? [...view.pinned, ...view.groups.flatMap((g) => g.accounts)] : []);
  const pinnedIds = $derived(new Set(view?.pinned.map((a) => a.id) ?? []));

  async function load() {
    try {
      const next = await api.accounts();
      // E8: a different DB means different ids; drop stale codes before rendering.
      if (view && next.db_path !== view.db_path) codes = {};
      view = next;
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
    window.addEventListener("keydown", onKey);
    document.addEventListener("copy", onCopySelection);
    return () => {
      clearInterval(t);
      window.removeEventListener("keydown", onKey);
      document.removeEventListener("copy", onCopySelection);
    };
  });

  function onKey(e: KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key === "f") {
      e.preventDefault();
      searchEl?.focus();
    } else if (mod && e.key === "n") {
      e.preventDefault();
      dialog = "add";
    } else if (mod && e.key === "l") {
      e.preventDefault();
      lockNow();
    } else if (mod && e.key === "p") {
      e.preventDefault();
      dialog = "providers";
    } else if (mod && e.key === ",") {
      e.preventDefault();
      dialog = "prefs";
    } else if (mod && (e.key === "q" || e.key === "w")) {
      e.preventDefault();
      getCurrentWindow().close();
    } else if (mod && e.key === "d" && !dialog && !details) {
      const id = focusedAccountId();
      if (id !== null) {
        e.preventDefault();
        togglePin(id);
      }
    } else if (mod && e.key === "c" && !dialog && !details && window.getSelection()?.isCollapsed !== false) {
      // Nothing selected: copy the focused account's code. Selected text goes through the "copy" event.
      const a = allAccounts.find((x) => x.id === focusedAccountId());
      if (a) {
        e.preventDefault();
        copy(a);
      }
    } else if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown") && !dialog && !details) {
      if (keyboardMove(e.key === "ArrowUp" ? -1 : 1)) e.preventDefault();
    }
  }

  function focusedAccountId(): number | null {
    const el = (document.activeElement as HTMLElement | null)?.closest<HTMLElement>("[data-account-id]");
    return el ? Number(el.dataset.accountId) : null;
  }

  // ------------------------------------------------------------ search (D6)

  const terms = $derived(query.toLowerCase().split(/\s+/).filter(Boolean));
  const searching = $derived(terms.length > 0);

  // upstream: every term must match the account or provider name
  const matches = (a: Account) =>
    terms.every((t) => a.name.toLowerCase().includes(t) || a.provider.name.toLowerCase().includes(t));

  const shown = $derived.by(() => {
    if (!view) return { pinned: [] as Account[], groups: [] as AccountsView["groups"] };
    if (!searching) return { pinned: view.pinned, groups: view.groups };
    return {
      pinned: view.pinned.filter(matches),
      groups: view.groups
        .map((g) => ({ ...g, accounts: g.accounts.filter(matches) }))
        .filter((g) => g.accounts.length > 0),
    };
  });
  const nothingShown = $derived(shown.pinned.length === 0 && shown.groups.length === 0);

  // ------------------------------------------------------------ actions

  async function copy(a: Account) {
    const c = codes[a.id];
    if (!c?.code) return;
    try {
      await writeText(c.code.replace(/\s/g, ""));
      await copied(a);
    } catch (e) {
      toastError(e);
    }
  }

  /** After a code was copied, however it was copied: HOTP codes are used up. */
  async function copied(a: Account) {
    toast("Code copied");
    if (a.provider.method === "hotp") {
      await api.hotpAdvance(a.id);
      if (details) await refreshDetails();
      else await load();
    }
  }

  /** The system copy command on selected digits: put them on the clipboard without the display space. */
  function onCopySelection(e: ClipboardEvent) {
    const sel = selectedCode();
    if (!sel || !e.clipboardData) return;
    e.clipboardData.setData("text/plain", sel.text);
    e.preventDefault();
    const a = allAccounts.find((x) => x.id === sel.id);
    if (a && sel.whole) copied(a).catch(toastError);
  }

  function openMenu(e: MouseEvent, account: Account) {
    codeMenu = { pos: menuPos(e), account };
  }

  async function togglePin(id: number) {
    if (!view) return;
    const pin = !pinnedIds.has(id);
    try {
      await api.setPinned(view.db_path, id, pin);
    } catch (e) {
      toast(`Couldn't save pin: ${errorText(e)}`, "error");
      return load();
    }
    const a = allAccounts.find((x) => x.id === id);
    await load();
    if (a) announce(`${a.provider.name} · ${a.name} ${pin ? "pinned" : "unpinned"}`);
  }

  function announce(text: string) {
    // Re-set so screen readers repeat identical messages.
    announcement = "";
    setTimeout(() => (announcement = text), 30);
  }

  /** Apply a new order on screen, save it, and revert + toast on failure (D9). */
  async function saveOrder(section: Section, ids: number[], apply: () => void, revert: AccountsView) {
    if (!view) return;
    apply();
    try {
      await api.setOrder(view.db_path, section, ids);
    } catch (e) {
      view = revert;
      toast(`Couldn't save order: ${errorText(e)}`, "error");
      if (errorText(e).includes("database changed")) await load();
      return false;
    }
    return true;
  }

  async function reorderAccounts(section: Section, from: number, to: number) {
    if (!view) return null;
    const before = $state.snapshot(view) as AccountsView;
    const list = section.kind === "pinned" ? view.pinned : view.groups.find((g) => section.kind === "group" && g.provider.id === section.provider_id)?.accounts;
    if (!list) return null;
    const next = move(list, from, to);
    const ok = await saveOrder(
      section,
      next.map((a) => a.id),
      () => {
        if (section.kind === "pinned") view!.pinned = next;
        else {
          const g = view!.groups.find((g) => section.kind === "group" && g.provider.id === section.provider_id);
          if (g) g.accounts = next;
        }
      },
      before,
    );
    return ok ? next : null;
  }

  async function reorderGroups(from: number, to: number) {
    if (!view) return null;
    const before = $state.snapshot(view) as AccountsView;
    const next = move(view.groups, from, to);
    const ok = await saveOrder({ kind: "groups" }, next.map((g) => g.provider.id), () => (view!.groups = next), before);
    return ok ? next : null;
  }

  function sectionOf(id: number): { section: Section; list: Account[]; name: string } | null {
    if (!view) return null;
    if (pinnedIds.has(id)) return { section: { kind: "pinned" }, list: view.pinned, name: "Pinned" };
    const g = view.groups.find((g) => g.accounts.some((a) => a.id === id));
    return g ? { section: { kind: "group", provider_id: g.provider.id }, list: g.accounts, name: g.provider.name } : null;
  }

  /** Alt+↑/↓ on the focused row or group header (D14). Returns true if handled. */
  function keyboardMove(delta: -1 | 1): boolean {
    if (!view || searching) return false;
    const active = document.activeElement as HTMLElement | null;
    const header = active?.closest<HTMLElement>("[data-group-header]");
    if (header) {
      const pid = Number(header.dataset.groupHeader);
      const from = view.groups.findIndex((g) => g.provider.id === pid);
      const to = from < 0 ? null : step(view.groups.length, from, delta);
      if (to === null) return true;
      const name = view.groups[from].provider.name;
      reorderGroups(from, to).then(async (next) => {
        if (!next) return;
        await tick();
        document.querySelector<HTMLElement>(`[data-group-header="${pid}"] .handle`)?.focus();
        announce(`${name} moved to position ${to + 1} of ${next.length} in groups`);
      });
      return true;
    }
    const id = focusedAccountId();
    if (id === null) return false;
    const where = sectionOf(id);
    if (!where) return false;
    const from = where.list.findIndex((a) => a.id === id);
    const to = step(where.list.length, from, delta);
    if (to === null) return true;
    const a = where.list[from];
    const focusedClass = (active?.classList.contains("handle") && "handle") || (active?.classList.contains("pin") && "pin") || "main";
    reorderAccounts(where.section, from, to).then(async (next) => {
      if (!next) return;
      await tick();
      document.querySelector<HTMLElement>(`[data-account-id="${id}"] .${focusedClass}`)?.focus();
      announce(`${a.provider.name} · ${a.name} moved to position ${to + 1} of ${next.length} in ${where.name}`);
    });
    return true;
  }

  function dragRow(e: PointerEvent, section: Section) {
    const item = (e.currentTarget as HTMLElement).closest<HTMLElement>("[data-account-id]")!;
    startDrag(e, {
      item,
      selector: "[data-account-id]",
      scroller: scroller!,
      onDrop: (from, to) => reorderAccounts(section, from, to),
    });
  }

  function dragGroup(e: PointerEvent) {
    const item = (e.currentTarget as HTMLElement).closest<HTMLElement>("[data-group]")!;
    startDrag(e, {
      item,
      selector: "[data-group]",
      scroller: scroller!,
      onDrop: (from, to) => reorderGroups(from, to),
    });
  }

  async function lockNow() {
    if (!ui.info?.has_password) {
      toast("Set a password in Preferences to enable locking");
      return;
    }
    await api.lock();
    await refreshInfo();
  }

  /** Reload after an icon change and point the open details at the fresh row. */
  async function refreshDetails() {
    const id = details?.id;
    await load();
    details = allAccounts.find((a) => a.id === id) ?? null;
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
          <button role="menuitem" onclick={() => ((dialog = "about"), (menuOpen = false))}>About</button>
        </div>
      {/if}
    </div>
  </header>

  {#if ui.info?.db_read_only}
    <p class="warn banner">This database was written by a newer GNOME Authenticator; it is opened read-only.</p>
  {/if}

  <main bind:this={scroller}>
    {#if view && allAccounts.length === 0}
      <div class="empty stack">
        <h2>No accounts yet</h2>
        <p class="muted">Add one, or import your GNOME Authenticator backup.</p>
        <div class="row" style="justify-content:center">
          <button class="primary" onclick={() => (dialog = "add")}>Add account</button>
          <button onclick={() => (dialog = "backup")}>Import</button>
        </div>
      </div>
    {:else if view && nothingShown}
      <p class="empty muted">No results for “{query}”.</p>
    {:else if view}
      {#if shown.pinned.length}
        <section class="group pinned" aria-labelledby="pinned-h">
          <h3 class="provider" id="pinned-h">
            <span class="handle-space" aria-hidden="true"></span>
            <svg width="12" height="12" viewBox="0 0 16 16" aria-hidden="true"><path d="M10.2 1.8 14.2 5.8 12.9 6.4 10.4 8.9 10.6 12 9.4 13.2 6.6 10.4 3 14 2 14 2 13 5.6 9.4 2.8 6.6 4 5.4 7.1 5.6 9.6 3.1Z" fill="currentColor" /></svg>
            Pinned
          </h3>
          <div class="card list">
            {#each shown.pinned as a (a.id)}
              <AccountRow
                account={a}
                code={codes[a.id]}
                {now}
                pinned
                showProvider
                draggable={!searching}
                oncopy={() => copy(a)}
                onmenu={(e) => openMenu(e, a)}
                onopen={() => (details = a)}
                ontogglepin={() => togglePin(a.id)}
                ondragstart={(e) => dragRow(e, { kind: "pinned" })}
              />
            {/each}
          </div>
        </section>
      {/if}
      <div class="groups">
        {#each shown.groups as g (g.provider.id)}
          <section class="group" data-group={g.provider.id} aria-label={g.provider.name}>
            <h3 class="provider row" data-group-header={g.provider.id}>
              {#if !searching}
                <button class="handle" aria-label={`Reorder group ${g.provider.name} (Alt+Up / Alt+Down)`} title="Drag to reorder" onpointerdown={dragGroup}>
                  <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
                    {#each [3, 8, 13] as y (y)}<circle cx="5.5" cy={y} r="1.4" /><circle cx="10.5" cy={y} r="1.4" />{/each}
                  </svg>
                </button>
              {:else}
                <span class="handle-space" aria-hidden="true"></span>
              {/if}
              {g.provider.name}
            </h3>
            <div class="card list">
              {#each g.accounts as a (a.id)}
                <AccountRow
                  account={a}
                  code={codes[a.id]}
                  {now}
                  draggable={!searching}
                  oncopy={() => copy(a)}
                  onmenu={(e) => openMenu(e, a)}
                  onopen={() => (details = a)}
                  ontogglepin={() => togglePin(a.id)}
                  ondragstart={(e) => dragRow(e, { kind: "group", provider_id: g.provider.id })}
                />
              {/each}
            </div>
          </section>
        {/each}
      </div>
    {/if}
  </main>
  <div class="sr-only" aria-live="polite">{announcement}</div>
</div>

{#if dialog === "add"}<AddAccount onclose={closeAll} />{/if}
{#if dialog === "prefs"}<Preferences onclose={closeAll} dbPath={view?.db_path ?? null} canResetOrder={view?.can_reset_order ?? false} />{/if}
{#if dialog === "providers"}<Providers onclose={closeAll} />{/if}
{#if dialog === "backup"}<ImportExport onclose={closeAll} />{/if}
{#if dialog === "about"}<About onclose={closeAll} />{/if}
{#if details}
  <AccountDetails
    account={details}
    code={codes[details.id]}
    {now}
    pinned={pinnedIds.has(details.id)}
    dbPath={view?.db_path ?? ""}
    ontogglepin={() => togglePin(details!.id)}
    oncopy={() => copy(details!)}
    onchanged={refreshDetails}
    onclose={closeAll}
  />
{/if}

{#if codeMenu}
  <CodeMenu
    pos={codeMenu.pos}
    label={codeMenu.account.provider.method === "hotp" ? "Copy code and advance counter" : "Copy code"}
    oncopy={() => copy(codeMenu!.account)}
    onclose={() => (codeMenu = null)}
  />
{/if}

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
  .groups,
  .list {
    position: relative;
  }
  .group {
    margin-bottom: 14px;
  }
  .provider {
    font-size: 13px;
    color: var(--muted);
    font-weight: 600;
    margin: 4px 6px 6px 0;
    display: flex;
    align-items: center;
    gap: 4px;
    min-height: 24px;
  }
  .handle,
  .handle-space {
    width: 24px;
    height: 24px;
    flex: none;
  }
  .handle {
    border: none;
    background: transparent;
    padding: 0;
    color: var(--muted);
    cursor: grab;
    touch-action: none;
    display: grid;
    place-items: center;
    opacity: 0;
  }
  .handle svg {
    fill: currentColor;
  }
  .provider:hover .handle,
  .provider:focus-within .handle {
    opacity: 1;
  }
  @media (hover: none) {
    .handle {
      opacity: 1;
    }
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
