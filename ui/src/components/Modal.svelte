<script lang="ts">
  import type { Snippet } from "svelte";

  let { title, onclose, children, footer }: {
    title: string;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
  } = $props();

  let dialog: HTMLDialogElement;
  $effect(() => {
    dialog.showModal();
  });
</script>

<dialog
  bind:this={dialog}
  aria-label={title}
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
>
  <header class="row">
    <h2 class="grow">{title}</h2>
    <button class="icon" aria-label="Close" onclick={onclose}>✕</button>
  </header>
  <div class="body">{@render children()}</div>
  {#if footer}<footer class="row">{@render footer()}</footer>{/if}
</dialog>

<style>
  dialog {
    border: 1px solid var(--border);
    border-radius: 16px;
    background: var(--bg);
    color: var(--text);
    padding: 0;
    width: min(460px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    display: flex;
    flex-direction: column;
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.3);
  }
  dialog::backdrop {
    background: rgba(0, 0, 0, 0.4);
  }
  header {
    padding: 14px 12px 8px 18px;
  }
  .body {
    padding: 8px 18px 16px;
    overflow: auto;
  }
  footer {
    padding: 10px 18px 16px;
    justify-content: flex-end;
  }
</style>
