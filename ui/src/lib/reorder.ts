// Reordering helpers for the account list (docs/plans/pin-and-reorder.md).
// The backend owns the ordering rules (eng E4); this file only moves items
// for instant feedback and runs the pointer drag.
//
// Pointer events, not HTML5 drag-and-drop: HTML5 drop events are unreliable
// in WebKitGTK/Tauri (bugs.webkit.org 265857) and don't work for touch.

/** Move the item at `from` to index `to` (indices into the list after removal). */
export function move<T>(list: readonly T[], from: number, to: number): T[] {
  const out = list.slice();
  if (from < 0 || from >= out.length) return out;
  const [item] = out.splice(from, 1);
  out.splice(Math.max(0, Math.min(to, out.length)), 0, item);
  return out;
}

/** Target index for Alt+↑/↓, or null at the top/bottom (no-op). */
export function step(length: number, from: number, delta: -1 | 1): number | null {
  const to = from + delta;
  return to < 0 || to >= length ? null : to;
}

export interface DragOptions {
  /** The element being moved (a row, or a whole group section). */
  item: HTMLElement;
  /** Selector for the item and its siblings inside `item.parentElement`. */
  selector: string;
  /** The scrolling container (auto-scrolls near its edges). */
  scroller: HTMLElement;
  /** Called once with the final indices; not called if nothing moved or the drag was cancelled. */
  onDrop: (from: number, to: number) => void;
}

const EDGE = 40; // px from the scroller edge where auto-scroll starts (eng E13)
const MAX_SPEED = 14; // px per frame at the very edge

/** Start a pointer drag from a handle's pointerdown event. */
export function startDrag(e: PointerEvent, opts: DragOptions) {
  if (e.button !== 0) return;
  e.preventDefault();
  const { item, selector, scroller, onDrop } = opts;
  const parent = item.parentElement!;
  const siblings = () => Array.from(parent.querySelectorAll<HTMLElement>(`:scope > ${selector}`));
  const from = siblings().indexOf(item);
  if (from < 0) return;

  const handle = e.currentTarget as HTMLElement;
  try {
    handle.setPointerCapture(e.pointerId);
  } catch {
    // Not an active pointer (synthetic events in tests); window listeners below still track it.
  }
  const startY = e.clientY;
  const startScroll = scroller.scrollTop;
  let pointerY = e.clientY;
  let to = from;
  let frame = 0;

  const line = document.createElement("div");
  line.className = "drop-line";
  line.setAttribute("aria-hidden", "true");
  parent.appendChild(line);
  item.classList.add("lifted");
  document.body.classList.add("dragging");

  function update() {
    item.style.transform = `translateY(${pointerY - startY + scroller.scrollTop - startScroll}px)`;
    const others = siblings().filter((el) => el !== item);
    to = others.filter((el) => {
      const r = el.getBoundingClientRect();
      return r.top + r.height / 2 < pointerY;
    }).length;
    const parentTop = parent.getBoundingClientRect().top;
    const y =
      to < others.length
        ? others[to].getBoundingClientRect().top - parentTop
        : others.length
          ? others[others.length - 1].getBoundingClientRect().bottom - parentTop
          : 0;
    line.style.top = `${y - 1}px`;
  }

  function autoscroll() {
    const r = scroller.getBoundingClientRect();
    let speed = 0;
    if (pointerY < r.top + EDGE) speed = -MAX_SPEED * Math.min(1, (r.top + EDGE - pointerY) / EDGE);
    else if (pointerY > r.bottom - EDGE) speed = MAX_SPEED * Math.min(1, (pointerY - (r.bottom - EDGE)) / EDGE);
    if (speed) {
      scroller.scrollTop += speed;
      update();
    }
    frame = requestAnimationFrame(autoscroll);
  }

  function onMove(ev: PointerEvent) {
    pointerY = ev.clientY;
    update();
  }

  function finish(commit: boolean) {
    cancelAnimationFrame(frame);
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onCancel);
    window.removeEventListener("keydown", onKey, true);
    line.remove();
    item.classList.remove("lifted");
    item.style.transform = "";
    document.body.classList.remove("dragging");
    if (commit && to !== from) onDrop(from, to);
  }
  const onUp = () => finish(true);
  const onCancel = () => finish(false);
  const onKey = (ev: KeyboardEvent) => {
    if (ev.key === "Escape") {
      ev.preventDefault();
      finish(false);
    }
  };

  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onCancel);
  window.addEventListener("keydown", onKey, true);
  update();
  frame = requestAnimationFrame(autoscroll);
}
