/** Helpers for codes shown as selectable text. Code elements carry `data-code-id`. */

const plain = (s: string) => s.replace(/\s/g, "");

export interface CodeSelection {
  id: number;
  /** Selected digits, without the display spacing. */
  text: string;
  /** True when the whole code is selected, not just some digits. */
  whole: boolean;
}

/** The current text selection, if it lies inside one code. */
export function selectedCode(): CodeSelection | null {
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed || sel.rangeCount === 0) return null;
  const node = sel.getRangeAt(0).commonAncestorContainer;
  const el = (node instanceof Element ? node : node.parentElement)?.closest<HTMLElement>("[data-code-id]");
  const text = plain(sel.toString());
  if (!el || !text) return null;
  return { id: Number(el.dataset.codeId), text, whole: text === plain(el.textContent ?? "") };
}

/** Double-click selects the whole code; the browser would stop at the display space. */
export function selectWhole(e: MouseEvent) {
  window.getSelection()?.selectAllChildren(e.currentTarget as HTMLElement);
}
