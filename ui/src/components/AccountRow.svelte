<script lang="ts">
  import type { Account, Code } from "../lib/api";
  import ProviderIcon from "./ProviderIcon.svelte";
  import Ring from "./Ring.svelte";

  let { account, code, now, oncopy, onopen }: {
    account: Account;
    code: Code | undefined;
    now: number;
    oncopy: () => void;
    onopen: () => void;
  } = $props();

  const remaining = $derived(code?.valid_until ? Math.max(0, code.valid_until - now) : null);
</script>

<div class="row item">
  <ProviderIcon provider={account.provider} size={32} />
  <button class="main grow" onclick={oncopy} title={account.provider.method === "hotp" ? "Copy and advance counter" : "Copy code"} disabled={!code?.code}>
    <span class="name">{account.name}</span>
    {#if code?.code}
      <span class="code mono" class:soon={remaining !== null && remaining < 5}>{code.code}</span>
    {:else}
      <span class="missing small">{code?.error ?? "…"}</span>
    {/if}
  </button>
  {#if remaining !== null && code}
    <Ring fraction={remaining / code.period} label={`${Math.ceil(remaining)} seconds left`} />
  {:else if account.provider.method === "hotp"}
    <span class="ctr small muted" title="Counter">#{account.counter}</span>
  {/if}
  <button class="icon" aria-label={`Details for ${account.name}`} onclick={onopen}>›</button>
</div>

<style>
  .item {
    padding: 8px 6px 8px 12px;
    border-bottom: 1px solid var(--border);
  }
  .item:last-child {
    border-bottom: none;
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
</style>
