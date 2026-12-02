<script lang="ts">
  import type { Account, Code } from "../lib/api";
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
    onopen: () => void;
    ontogglepin: () => void;
    ondragstart: (e: PointerEvent) => void;
  } = $props();

  const remaining = $derived(code?.valid_until ? Math.max(0, code.valid_until - now) : null);
  const label = $derived(showProvider ? `${account.provider.name} · ${account.name}` : account.name);
</script>

<div class="row item" data-account-id={account.id}>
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
  <button class="main grow" onclick={oncopy} title={account.provider.method === "hotp" ? "Copy and advance counter" : "Copy code"} disabled={!code?.code}>
    <span class="name">
      {#if showProvider}<span class="prov">{account.provider.name}</span> · {account.name}{:else}{account.name}{/if}
    </span>
    {#if code?.code}
      <span class="code mono" class:soon={remaining !== null && remaining < 5}>{code.code}</span>
    {:else}
      <span class="missing small">{code?.error ?? "…"}</span>
    {/if}
  </button>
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
  .main {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    border: none;
    background: transparent;
    padding: 2px 6px;
    text-align: left;
  }
  .main:disabled {
    opacity: 1;
  }
  .name {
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
  }
  .code.soon {
    color: var(--danger);
  }
  .missing {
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
