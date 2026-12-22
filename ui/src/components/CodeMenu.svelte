<script module lang="ts">
  export interface MenuPos {
    x: number;
    y: number;
  }

  /** Where to open the menu: at the pointer, or under the element when opened by keyboard (Menu key, Shift+F10). */
  export function menuPos(e: MouseEvent): MenuPos {
    if (e.clientX || e.clientY) return { x: e.clientX, y: e.clientY };
    const r = (e.target as HTMLElement).getBoundingClientRect();
    return { x: r.left, y: r.bottom };
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";

  let { pos, label, oncopy, onclose }: {
    pos: MenuPos;
    label: string;
    oncopy: () => void;
    onclose: () => void;
  } = $props();

  let menu: HTMLDivElement;
  let width = $state(0);
  let height = $state(0);
  // Keep the whole menu inside the window.
  const left = $derived(Math.max(4, Math.min(pos.x, window.innerWidth - width - 4)));
  const top = $derived(Math.max(4, Math.min(pos.y, window.innerHeight - height - 4)));

  onMount(() => {
    const before = document.activeElement as HTMLElement | null;
    menu.querySelector("button")?.focus({ preventScroll: true });

    const outside = (e: Event) => {
      if (!menu.contains(e.target as Node)) onclose();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape" || e.key === "Tab") {
        // Only the menu closes, not the dialog it may be in.
        e.preventDefault();
        e.stopPropagation();
        onclose();
      }
    };
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("scroll", onclose, true);
    window.addEventListener("resize", onclose);
    window.addEventListener("blur", onclose);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("scroll", onclose, true);
      window.removeEventListener("resize", onclose);
      window.removeEventListener("blur", onclose);
      window.removeEventListener("keydown", key, true);
      if (before?.isConnected) before.focus({ preventScroll: true });
    };
  });
</script>

<div
  class="menu card"
  role="menu"
  tabindex="-1"
  bind:this={menu}
  bind:offsetWidth={width}
  bind:offsetHeight={height}
  style:left={`${left}px`}
  style:top={`${top}px`}
  oncontextmenu={(e) => e.preventDefault()}
>
  <button
    role="menuitem"
    onclick={() => {
      oncopy();
      onclose();
    }}>{label}</button
  >
</div>

<style>
  .menu {
    position: fixed;
    z-index: 30;
    padding: 6px;
    min-width: 160px;
    display: flex;
    flex-direction: column;
  }
  button {
    border: none;
    text-align: left;
  }
</style>
