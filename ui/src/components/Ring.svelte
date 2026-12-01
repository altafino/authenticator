<script lang="ts">
  let {
    fraction,
    label,
    seconds = null,
    size = 26,
  }: { fraction: number; label: string; seconds?: number | null; size?: number } = $props();
  const r = 10;
  const c = 2 * Math.PI * r;
</script>

<svg width={size} height={size} viewBox="0 0 24 24" role="img" aria-label={label}>
  <circle cx="12" cy="12" r={r} fill="none" stroke="var(--border)" stroke-width="2.5" />
  <circle
    cx="12"
    cy="12"
    r={r}
    fill="none"
    stroke={fraction < 0.17 ? "var(--danger)" : "var(--accent)"}
    stroke-width="2.5"
    stroke-linecap="round"
    stroke-dasharray={c}
    stroke-dashoffset={c * (1 - Math.max(0, Math.min(1, fraction)))}
    transform="rotate(-90 12 12)"
  />
  {#if seconds !== null}
    <text x="12" y="12" text-anchor="middle" dominant-baseline="central" aria-hidden="true">{seconds}</text>
  {/if}
</svg>

<style>
  text {
    font-size: 9px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    fill: var(--muted);
  }
</style>
