<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "./lib/api";
  import { ui, refreshInfo, toastError } from "./lib/stores.svelte";
  import Onboarding from "./components/Onboarding.svelte";
  import Unlock from "./components/Unlock.svelte";
  import Main from "./components/Main.svelte";
  import Toasts from "./components/Toasts.svelte";

  let loadError = $state<string | null>(null);

  onMount(async () => {
    try {
      await refreshInfo();
    } catch (e) {
      loadError = String(e);
    }
  });

  // Auto-lock on idle (upstream `auto-lock` + `auto-lock-timeout` minutes).
  let lastActivity = Date.now();
  const bump = () => (lastActivity = Date.now());
  onMount(() => {
    const events = ["pointermove", "keydown", "pointerdown", "wheel"];
    events.forEach((e) => window.addEventListener(e, bump, { passive: true }));
    const timer = setInterval(async () => {
      const info = ui.info;
      if (!info || info.locked || !info.has_password || !info.settings.auto_lock) return;
      if (Date.now() - lastActivity > info.settings.auto_lock_timeout * 60_000) {
        try {
          await api.lock();
          await refreshInfo();
        } catch (e) {
          toastError(e);
        }
      }
    }, 5000);
    return () => {
      clearInterval(timer);
      events.forEach((e) => window.removeEventListener(e, bump));
    };
  });

  const view = $derived.by(() => {
    const info = ui.info;
    if (!info) return "loading";
    if (info.locked) return "locked";
    if (!info.settings.onboarded || !info.db_path) return "onboarding";
    return "main";
  });
</script>

{#if loadError}
  <div class="center"><p>Failed to start: {loadError}</p></div>
{:else if view === "loading"}
  <div class="center muted">Loading…</div>
{:else if view === "locked"}
  <Unlock />
{:else if view === "onboarding"}
  <Onboarding />
{:else}
  <Main />
{/if}
<Toasts />

<style>
  .center {
    height: 100%;
    display: grid;
    place-items: center;
    padding: 16px;
  }
</style>
