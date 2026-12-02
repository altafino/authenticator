<script lang="ts" module>
  // Cache per (provider id, image_uri, size) or (account icon name, size) across rows.
  const cache: Map<string, Promise<string | null>> = ((globalThis as any).__iconCache ??= new Map());

  /** Drop cached images of a provider after its image changed. */
  export function forgetProviderIcons(providerId: number) {
    for (const k of cache.keys()) if (k.startsWith(`${providerId}:`)) cache.delete(k);
  }
</script>

<script lang="ts">
  import { api, type Provider } from "../lib/api";
  import { hue, initials } from "../lib/stores.svelte";

  let {
    provider,
    icon = null,
    size = 32,
  }: { provider: Provider; /** The account's own icon; wins over the provider's. */ icon?: string | null; size?: 32 | 96 } =
    $props();

  let src = $state<string | null>(null);
  $effect(() => {
    const key = icon ? `account:${icon}:${size}` : `${provider.id}:${provider.image_uri}:${size}`;
    let p = cache.get(key);
    if (!p) {
      p = (icon ? api.accountIcon(icon, size) : api.providerIcon(provider.id, size)).catch(() => null);
      cache.set(key, p);
    }
    let alive = true;
    src = null;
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
