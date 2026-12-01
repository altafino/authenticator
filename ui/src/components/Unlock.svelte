<script lang="ts">
  import { api } from "../lib/api";
  import { refreshInfo, toastError } from "../lib/stores.svelte";

  let password = $state("");
  let wrong = $state(false);
  let busy = $state(false);

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    try {
      const ok = await api.unlock(password);
      wrong = !ok;
      password = "";
      if (ok) await refreshInfo();
    } catch (err) {
      toastError(err);
    } finally {
      busy = false;
    }
  }
</script>

<div class="wrap">
  <form class="stack" onsubmit={submit}>
    <div class="lock" aria-hidden="true">🔒</div>
    <h2>Authenticator is locked</h2>
    <!-- svelte-ignore a11y_autofocus -->
    <input
      type="password"
      placeholder="Password"
      aria-label="Password"
      bind:value={password}
      autofocus
      aria-invalid={wrong}
    />
    {#if wrong}<p class="err small" role="alert">Wrong password</p>{/if}
    <button class="primary" disabled={busy || !password}>Unlock</button>
  </form>
</div>

<style>
  .wrap {
    height: 100%;
    display: grid;
    place-items: center;
    padding: 16px;
  }
  form {
    width: min(320px, 100%);
    text-align: center;
  }
  .lock {
    font-size: 48px;
  }
  .err {
    color: var(--danger);
    margin: 0;
  }
</style>
