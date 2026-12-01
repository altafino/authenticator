// App-wide reactive state (Svelte 5 runes).
import { api, errorText, type AppInfo } from "./api";

export interface Toast {
  id: number;
  text: string;
  kind: "info" | "error";
}

let nextToast = 1;

export const ui = $state({
  info: null as AppInfo | null,
  toasts: [] as Toast[],
});

export function toast(text: string, kind: Toast["kind"] = "info") {
  const id = nextToast++;
  ui.toasts.push({ id, text, kind });
  setTimeout(() => {
    const i = ui.toasts.findIndex((t) => t.id === id);
    if (i >= 0) ui.toasts.splice(i, 1);
  }, kind === "error" ? 6000 : 3000);
}

export function toastError(e: unknown) {
  toast(errorText(e), "error");
}

export async function refreshInfo() {
  ui.info = await api.appInfo();
  applyTheme(ui.info.settings.theme);
}

export function applyTheme(theme: string) {
  const root = document.documentElement;
  if (theme === "system") root.removeAttribute("data-theme");
  else root.setAttribute("data-theme", theme);
}

/** Group digits like upstream already does in Rust; split for spacing in Steam codes too. */
export function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  return ((parts[0]?.[0] ?? "?") + (parts[1]?.[0] ?? "")).toUpperCase();
}

/** Stable hue from a provider name for the fallback avatar. */
export function hue(name: string): number {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) % 360;
  return h;
}
