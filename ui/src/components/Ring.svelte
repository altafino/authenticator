<script lang="ts">
  let { fraction, label, size = 26 }: { fraction: number; label: string; size?: number } = $props();
  const r = 10;
  const c = 2 * Math.PI * r;
</script>

<svg width={size} height={size} viewBox="0 0 24 24" role="img" aria-label={label}>
  <circle cx="12" cy="12" r={r} fill="none" stroke="var(--border)" stroke-width="3" />
  <circle
    cx="12"
    cy="12"
    r={r}
    fill="none"
    stroke={fraction < 0.17 ? "var(--danger)" : "var(--accent)"}
    stroke-width="3"
    stroke-linecap="round"
    stroke-dasharray={c}
    stroke-dashoffset={c * (1 - Math.max(0, Math.min(1, fraction)))}
    transform="rotate(-90 12 12)"
  />
</svg>
