---
name: Authenticator (altafino)
source: ui/src/app.css
colors:
  bg: { light: "#fafafb", dark: "#1e1e22" }
  surface: { light: "#ffffff", dark: "#2a2a2f" }
  surface-2: { light: "#f0f0f3", dark: "#34343a" }
  border: { light: "#dcdce1", dark: "#45454d" }
  text: { light: "#1d1d21", dark: "#f2f2f4" }
  muted: { light: "#6b6b75", dark: "#a2a2ac" }
  accent: { light: "#2f6fd0", dark: "#78aeed" }
  accent-text: { light: "#ffffff", dark: "#10203a" }
  danger: { light: "#c01c28", dark: "#ff7b85" }
  warn-bg: { light: "#fdf3d8", dark: "#3d3412" }
  warn-text: { light: "#6b4e00", dark: "#f5d77a" }
rounded:
  control: 8px
  card: 12px
shadow:
  rest: "0 1px 2px rgba(0,0,0,.06), 0 2px 8px rgba(0,0,0,.05)"
  lift: "0 4px 10px rgba(0,0,0,.12), 0 10px 24px rgba(0,0,0,.10)"
type:
  ui: "Inter, Cantarell, system-ui"
  mono: "JetBrains Mono, DejaVu Sans Mono, ui-monospace"
  base: 15px
---

# Authenticator design system

A calm, utilitarian desktop utility in the GNOME/libadwaita family. One accent colour; codes are the loudest thing
on screen. Every value below exists as a CSS custom property in `ui/src/app.css` (light values on `:root`, dark
values under `prefers-color-scheme: dark` and `[data-theme="dark"]`). Components use tokens only, never raw colours.

## Principles

1. **The code is the content.** The 6-digit code (24px, 600, mono, `--accent`) is the only large text in a row.
2. **One accent.** `--accent` marks the primary action, live codes, focus, and "this is on/selected". Nothing else
   is coloured except `--danger` (destructive, expiring, errors).
3. **Quiet at rest, revealed on intent.** Secondary controls (drag handle, outline pin) appear on hover or
   `:focus-within`; on touch-only devices (`@media (hover: none)`) they are always visible.
4. **Depth means movement.** `--shadow` for resting cards; `--shadow-lift` only for an item being dragged.

## Tokens

| Token | Use |
|---|---|
| `--bg` | window background |
| `--surface` | cards, buttons, inputs, header bar, lifted row |
| `--surface-2` | hover fill |
| `--border` | 1px separators, card and control outlines, ring track |
| `--text` / `--muted` | primary text / labels, account names, group headers, secondary icons |
| `--accent` / `--accent-text` | codes, primary buttons, focus outline (2px), filled pin, insertion line |
| `--danger` | destructive buttons, code in last 5 s, ring in last 17% |
| `--radius` (12px) / 8px | cards / controls |
| `--shadow` / `--shadow-lift` | resting card / dragged row |

Spacing: 4px base; rows pad 8px vertical, 12px left; sections are 14px apart; group header has 4px above and 6px
below (closer to its card than to the previous one).

Type: UI 15px; labels and group headers 13px (headers 600); account name 14px `--muted`; code 24px mono 600 with
0.04em tracking; small numbers use `font-variant-numeric: tabular-nums`.

## Components

### Account row
Provider icon 32px · name (14px muted, ellipsis) over code (24px accent mono) · countdown ring · details chevron.
Clicking anywhere except the handle and buttons copies the code. The code is selectable text: a drag selects without copying, a
double-click selects all of it, and Ctrl+C copies the selection without the display space (or the focused account's code
when nothing is selected). Right-click, the Menu key or Shift+F10 opens a "Copy code" menu.

### Pinned row label
In the Pinned section the name reads `Provider · account` (provider in `--text`, ` · account` in `--muted`),
single line, ellipsis.

### Pin button
`button.icon`, 32×32 hit area, 16px glyph.
- Unpinned: outline pin in `--muted`; hidden at rest, shown on row hover / `:focus-within` / `hover: none`.
- Pinned: filled pin in `--accent`, always visible. `aria-pressed="true"`.

### Drag handle
Six dots (2 columns × 3), 16px glyph in `--muted` inside a 24px-wide button that spans the row height. Cursor
`grab` / `grabbing`. Visibility follows the pin button rule. Hidden while a search is active.

### Group header
13px 600 `--muted`, with the drag handle to its left on hover/focus.

### Drag feedback
- Dragged row: `--surface` background, `--shadow-lift`, `--radius`, follows the pointer vertically.
- Insertion line: 2px `--accent`, full card width, between the rows where the item will land.
- The list auto-scrolls within 40px of its top/bottom edge.

### Countdown ring
26px SVG; track `--border`, arc `--accent` (`--danger` in the last 17%). The whole seconds left sit centred inside
in 9px tabular-nums `--muted`.

### Toasts, modals, buttons
Unchanged: see `Toasts.svelte`, `Modal.svelte` and the `button` rules in `app.css`.
