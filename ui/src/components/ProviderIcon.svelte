<script lang="ts">
  import { api, type Provider } from "../lib/api";
  import { hue, initials } from "../lib/stores.svelte";

  let { provider, size = 32 }: { provider: Provider; size?: 32 | 96 } = $props();

  // Cache per (provider id, image_uri) across rows.
  const cache: Map<string, Promise<string | null>> = ((globalThis as any).__iconCache ??= new Map());

  let src = $state<string | null>(null);
  $effect(() => {
    const key = `${provider.id}:${provider.image_uri}:${size}`;
    let p = cache.get(key);
    if (!p) {
      p = api.providerIcon(provider.id, size).catch(() => null);
      cache.set(key, p);
    }
    let alive = true;
    p.then((v) => alive && (src = v));
    return () => (alive = false);
  });
</script>

{#if src}
  <img {src} alt="" width={size} height={size} />
{:else}
  <span
    class="fallback"
    aria-hidden="true"
    style:width="{size}px"
    style:height="{size}px"
    style:font-size="{size * 0.4}px"
    style:background="hsl({hue(provider.name)} 45% 52%)">{initials(provider.name)}</span
  >
{/if}

<style>
  img {
    border-radius: 8px;
    flex: none;
    object-fit: contain;
  }
  .fallback {
    flex: none;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: #fff;
    font-weight: 700;
  }
</style>
