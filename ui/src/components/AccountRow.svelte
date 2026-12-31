<script lang="ts">
  import type { Account, Code } from "../lib/api";
  import { selectedCode, selectWhole } from "../lib/codeSelection";
  import ProviderIcon from "./ProviderIcon.svelte";
  import Ring from "./Ring.svelte";

  let {
    account,
    code,
    now,
    pinned = false,
    showProvider = false,
    draggable = false,
    oncopy,
    onmenu,
    onopen,
    ontogglepin,
    ondragstart,
  }: {
    account: Account;
    code: Code | undefined;
    now: number;
    pinned?: boolean;
    /** Pinned rows have no group header above them, so they name the provider (D5). */
    showProvider?: boolean;
    /** False while searching (D6). */
    draggable?: boolean;
    oncopy: () => void;
    /** Right-click, Menu key or Shift+F10 anywhere on the row. */
    onmenu: (e: MouseEvent) => void;
    onopen: () => void;
    ontogglepin: () => void;
    ondragstart: (e: PointerEvent) => void;
  } = $props();

  const remaining = $derived(code?.valid_until ? Math.max(0, code.valid_until - now) : null);
  const copyTitle = $derived(account.provider.method === "hotp" ? "Copy and advance counter" : "Copy code");
  const label = $derived(showProvider ? `${account.provider.name} · ${account.name}` : account.name);

  /** A hand moves this many px while clicking. Further than that is a drag. */
  const WOBBLE = 5;
  /** Where the mouse went down. From mousedown: WebKitGTK can skip pointerdown after a right-click. */
  let down = { x: 0, y: 0 };

  /** A click copies, but the click that ends a drag-select or belongs to a double-click must not. */
  function clickBody(e: MouseEvent) {
    if (!code?.code || e.detail > 1) return;
    if ((e.target as HTMLElement).closest(".main")) return; // the button copies by itself
    if (selectedCode()) {
      if (e.shiftKey || Math.hypot(e.clientX - down.x, e.clientY - down.y) > WOBBLE) return;
      window.getSelection()?.removeAllRanges(); // a digit the wobble selected by accident
    }
    oncopy();
  }

  function openMenu(e: MouseEvent) {
    if (!code?.code) return;
    e.preventDefault();
    onmenu(e);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions (keyboard users reach the menu from the focused buttons) -->
<div class="row item" data-account-id={account.id} oncontextmenu={openMenu}>
  {#if draggable}
    <button
      class="handle reveal"
      aria-label={`Reorder ${label} (Alt+Up / Alt+Down)`}
      title="Drag to reorder"
      onpointerdown={ondragstart}
    >
      <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
        {#each [3, 8, 13] as y (y)}<circle cx="5.5" cy={y} r="1.4" /><circle cx="10.5" cy={y} r="1.4" />{/each}
      </svg>
    </button>
  {:else}
    <span class="handle-space" aria-hidden="true"></span>
  {/if}
  <ProviderIcon provider={account.provider} icon={account.icon} size={32} />
  <!-- The code sits beside the button, not in it: text inside a button can't be selected. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (the button is the keyboard way) -->
  <div
    class="body grow"
    class:copyable={!!code?.code}
    title={code?.code ? copyTitle : undefined}
    onmousedown={(e) => (down = { x: e.clientX, y: e.clientY })}
    onclick={clickBody}
  >
    <button
      class="main"
      onclick={oncopy}
      disabled={!code?.code}
      aria-labelledby={`name-${account.id} code-${account.id}`}
    >
      <span class="name" id={`name-${account.id}`}>
        {#if showProvider}<span class="prov">{account.provider.name}</span> · {account.name}{:else}{account.name}{/if}
      </span>
    </button>
    {#if code?.code}
      <!-- tabindex -1: clicking focuses the row, so Ctrl+C still works after the code rolls over. -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <span
        class="code mono"
        class:soon={remaining !== null && remaining < 5}
        id={`code-${account.id}`}
        data-code-id={account.id}
        tabindex="-1"
        ondblclick={selectWhole}>{code.code}</span
      >
    {:else}
      <span class="missing small" id={`code-${account.id}`}>{code?.error ?? "…"}</span>
    {/if}
  </div>
  <button
    class="icon pin"
    class:reveal={!pinned}
    class:on={pinned}
    aria-pressed={pinned}
    aria-label={`${pinned ? "Unpin" : "Pin"} ${label} (Ctrl+D)`}
    title={pinned ? "Unpin" : "Pin to top"}
    onclick={ontogglepin}
  >
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M10.2 1.8 14.2 5.8 12.9 6.4 10.4 8.9 10.6 12 9.4 13.2 6.6 10.4 3 14 2 14 2 13 5.6 9.4 2.8 6.6 4 5.4 7.1 5.6 9.6 3.1Z"
        fill={pinned ? "currentColor" : "none"}
        stroke="currentColor"
        stroke-width="1.3"
        stroke-linejoin="round"
      />
    </svg>
  </button>
  {#if remaining !== null && code}
    <Ring fraction={remaining / code.period} seconds={Math.ceil(remaining)} label={`${Math.ceil(remaining)} seconds left`} />
  {:else if account.provider.method === "hotp"}
    <span class="ctr small muted" title="Counter">#{account.counter}</span>
  {/if}
  <button class="icon" aria-label={`Details for ${label}`} onclick={onopen}>›</button>
</div>

<style>
  .item {
    padding: 8px 6px 8px 0;
    border-bottom: 1px solid var(--border);
    gap: 6px;
  }
  .item:last-child {
    border-bottom: none;
  }
  .handle,
  .handle-space {
    width: 24px;
    align-self: stretch;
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
    border-radius: 6px;
  }
  .handle svg {
    fill: currentColor;
  }
  .handle:hover:not(:disabled) {
    background: transparent;
    color: var(--text);
  }
  .body {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    min-width: 0;
    border-radius: 8px;
  }
  .body.copyable {
    cursor: pointer;
  }
  .body.copyable:hover {
    background: var(--surface-2);
  }
  .main {
    display: block;
    width: 100%;
    border: none;
    background: transparent;
    padding: 2px 6px 0;
    text-align: left;
  }
  .main:hover:not(:disabled) {
    background: transparent;
  }
  .main:disabled {
    opacity: 1;
  }
  .name {
    display: block;
    font-size: 14px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }
  .prov {
    color: var(--text);
  }
  .code {
    font-size: 24px;
    font-weight: 600;
    letter-spacing: 0.04em;
    color: var(--accent);
    padding: 0 6px 2px;
    cursor: text;
    -webkit-user-select: text;
    user-select: text;
    outline: none;
  }
  .code.soon {
    color: var(--danger);
  }
  .missing {
    padding: 0 6px 2px;
    color: var(--danger);
  }
  .ctr {
    min-width: 32px;
    text-align: right;
  }
  .pin {
    width: 32px;
    height: 32px;
    padding: 0;
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  .pin.on {
    color: var(--accent);
  }
  /* Quiet at rest, revealed on intent; always shown on touch-only devices (DESIGN.md, E14). */
  /* opacity, not visibility: hidden controls must stay in the Tab order. */
  .reveal {
    opacity: 0;
  }
  .item:hover .reveal,
  .item:focus-within .reveal {
    opacity: 1;
  }
  @media (hover: none) {
    .reveal {
      opacity: 1;
    }
  }
</style>
