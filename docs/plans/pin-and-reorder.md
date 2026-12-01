# Plan: pinned accounts and manual ordering

Status: design-reviewed and eng-reviewed 2026-12-01; implemented on `dev` (T1–T9).
Decision labels: `D3`–`D15` are design-review decisions; `E2`–`E14` are eng-review decisions (see "Eng Review" below).

## Request

> user should be able to pin certain entries, to be showed before all the others unpinned. and inside the pinned can order them by drag and drop. same inside of provider groups

## Hard constraint (from the project brief)

The shared GNOME Authenticator database (`authenticator.db`) must not change schema or gain columns. Pins and
order therefore live **only in this app's `settings.json`**; the GNOME app never sees them, and reordering never
writes to the database.

Storage shape (new `layout` field on `Settings`, keyed by DB path so switching databases keeps separate layouts):

```json
"layout": {
  "/path/to/authenticator.db": {
    "pinned":        [12, 4, 31],
    "group_order":   [7, 2, 19],
    "account_order": { "7": [5, 9, 6] }
  }
}
```

`pinned` is account ids in display order; `group_order` is provider ids; `account_order` maps a provider id to its
account ids. Rules (all owned by the backend, E4):

- Ids that no longer exist (deleted by either app) are skipped when building sections and pruned on the next write.
- In an arranged section, ids missing from the saved order follow it in **ascending id order** (= creation order;
  ids are `AUTOINCREMENT`, never reused) (E12). Never-arranged sections stay A–Z.
- `set_order` **merges** the visible permutation into the saved order; ids hidden at the time (pinned away, all-pinned
  group) keep their slots (E11).
- `layout` is writable only through `set_pinned` / `set_order` / `reset_order`; `save_settings` keeps the stored
  `layout` the way it already keeps `db_path` (E3). `app_info` never returns `layout` (E10).
- Every settings write builds a candidate, writes it atomically, and only then replaces the in-memory settings (E7).
- Layout commands take the `db_path` the UI rendered; a mismatch with the active DB returns "database changed,
  reload" (E8). They also require the app to be unlocked, like every other account command.
- One running instance only (`tauri-plugin-single-instance`; a second launch focuses the window) (E9).

## Architecture (eng-reviewed)

```
 UI (Svelte)                                   Backend (Rust, src-tauri)
 ───────────                                   ─────────────────────────
 Main.svelte ── api.accounts() ─────────────▶  accounts(): DB rows + layout[active db]
   │                                             └─ build_sections()  ◀── single owner of ordering rules (E4)
   │  ◀─ { db_path, can_reset_order,                 skip stale ids · unseen ids ascending (E12) · A–Z fallback
   │       pinned:[Account], groups:[{provider, accounts}] }
   │
   ├─ reorder.ts: move(list, i, j)  (optimistic UI, Alt+↑/↓, pointer drag + edge auto-scroll E13)
   │
   ├─ api.setPinned(db_path, id, on)  ─────────▶  set_pinned  ┐  check unlocked + db_path (E8)
   ├─ api.setOrder(db_path, section, ids) ─────▶  set_order   ├─ merge visible order (E11)
   └─ api.resetOrder(db_path) ─────────────────▶  reset_order ┘  candidate → atomic write → swap (E7)
        on Err: revert optimistic move + toast (D9)
 Preferences.svelte ── save_settings ──────────▶  keeps stored layout + db_path (E3)
 App start ── single-instance plugin (E9) ──────▶  second launch focuses the existing window
```

## Information architecture (decided)

```
┌ header: [+] [ Search…                ] [🔒] [☰] ┐
│                                                 │
│  📌 Pinned                 ← only when ≥1 pinned │
│  ┌───────────────────────────────────────────┐  │
│  │ ⠿ [ico] GitHub · stefan     482 913  (18) 📌 › │
│  │ ⠿ [ico] Proton · personal   729 461  (23) 📌 › │
│  └───────────────────────────────────────────┘  │
│  ⠿ Google                  ← group header, draggable │
│  ┌───────────────────────────────────────────┐  │
│  │ ⠿ [ico] work                642 516  (12)    › │
│  │ ⠿ [ico] personal            807 349  (27)    › │
│  └───────────────────────────────────────────┘  │
│  ⠿ Hetzner …                                     │
└─────────────────────────────────────────────────┘
⠿ and the outline pin show on hover/focus only (always on touch-only devices, E14); the filled pin is always shown on pinned rows.
```

1. **Pinned** section first, only when at least one account is pinned (D7).
2. A pinned account **moves** out of its provider group; a group whose accounts are all pinned is hidden (D3).
3. Pinned rows are labelled **`Provider · account`** (e.g. "GitHub · stefan"), with an ellipsis when truncated (D5).
4. Then provider groups. **Group order is user-draggable** by a handle on the group header; groups never
   arranged stay A–Z (D4).
5. Accounts inside Pinned and inside each provider group are user-orderable (the request).

## Interaction (decided)

| Action | Behaviour |
|---|---|
| Pin / unpin | Outline pin button on row hover/focus (filled + always visible when pinned); "Pin / Unpin" in Account Details; **Ctrl+D** on the focused row (D10) |
| Start a drag | **Only** from the six-dot handle (left edge of row; on group headers); 24px wide, full-row-height hit area. Clicking elsewhere on the row still copies instantly (D11) |
| Drop target | Within the dragged item's own section only: Pinned↔Pinned, Google↔Google, group header↔group headers. No cross-section drops, so dragging never pins and never changes an account's provider (D12) |
| During drag | Lifted row with stronger shadow; a 2px insertion line in the accent colour where it will land; the list auto-scrolls when the pointer is within 40px of its top/bottom edge, faster nearer the edge (E13) |
| Keyboard reorder | **Alt+↑ / Alt+↓** moves the focused row or group header one place; focus stays on the moved item; a polite live region announces "GitHub · stefan moved to position 2 of 3 in Pinned" (D14) |
| Search active | Sections kept (matching pinned rows first, then matching groups); **handles hidden, drag and Alt+↑/↓ disabled**; the pin button still works (D6) |
| New account / new provider | Appended at the **end** of its group / of the group list, in creation order (D8, E12); never-arranged groups stay A–Z |
| Reset | Preferences → "Reset order to alphabetical" with a confirm dialog; clears `group_order` and `account_order`, **keeps pins** (D15) |
| Touch-only devices | `@media (hover: none)`: handles and outline pins always visible (E14) |
| Second launch | Focuses the running window instead of opening another (E9) |
| Countdown ring | Shows the seconds left as a number inside the ring (approved variant B) |

## States

| Feature | Loading | Empty | Error | Success | Partial |
|---|---|---|---|---|---|
| Pinned section | Rendered with the list (no separate load) | Section absent until first pin | n/a | Section slides in on first pin, out on last unpin | Stale pinned ids skipped |
| Pin toggle | n/a | n/a | Revert on screen + toast "Couldn't save pin: <reason>" (D9); memory unchanged (E7) | Row moves to/from Pinned | n/a |
| Drag / Alt+↑↓ reorder | n/a | Single-item section: handle shown but no-op | Revert + toast "Couldn't save order: <reason>" (D9, E7) | Order persisted; live-region announcement | During search: disabled (D6) |
| Reset order | n/a | Button disabled when `can_reset_order` is false (E10) | Toast with reason | Toast "Order reset"; list re-sorts A–Z | n/a |
| DB switched mid-action | n/a | n/a | "Database changed, reload" toast; list reloads (E8) | n/a | n/a |

## User journey

| Step | User does | User feels | Plan specifies |
|---|---|---|---|
| 1 | Opens app (existing data, no pins) | Familiar: same list as GNOME | No Pinned section (D7) |
| 2 | Hovers their most-used row, sees outline pin | Discovers the feature | Hover/focus pin (D10) |
| 3 | Clicks pin | In control; it's now on top | Row moves to Pinned, labelled "Provider · account" (D3, D5) |
| 4 | Pins two more, drags to taste | Ownership | Handle-only drag inside Pinned (D11, D12) |
| 5 | 2FA prompt: clicks top row | Fast, certain | Click always copies; no accidental drag (D11) |
| 6 | Adds a new account later | Finds it at the bottom of its group | Append rule (D8, E12) |
| 7 | Unpins an account | It returns to its old slot | Merge rule (E11) |
| 8 | List got messy | Relief | Reset in Preferences, pins kept (D15) |

## Design system

**Prerequisite (D13): write `DESIGN.md` before styling the new elements.** The user chose a design-consultation pass
first over mapping straight onto `ui/src/app.css` tokens. The new elements to define there: pin button (outline and
filled), six-dot drag handle, insertion line, lifted-row shadow, countdown number inside the ring, and the
"Provider · account" label style. `/design-consultation` is not installed in this session's skill list; run it after
`/gstack-upgrade`, or write DESIGN.md by hand from `app.css`.

## Accessibility & responsive

- Handle and pin are real `<button>`s with `aria-label`s ("Reorder GitHub · stefan", "Pin GitHub · stefan" /
  "Unpin …", `aria-pressed` on the pin).
- Alt+↑/↓ keyboard reorder plus a polite `aria-live` announcement (D14); Ctrl+D pin toggle (D10).
- Pointer events (not HTML5 drag-and-drop, which is unreliable in WebKitGTK: bugs.webkit.org/show_bug.cgi?id=265857)
  so touch screens can drag too; handles visible on touch-only devices (E14).
- Hover-revealed controls are also revealed on `:focus-within`.
- Narrow windows: same row layout; the pinned label truncates with an ellipsis.

## NOT in scope

- Dragging between sections (drag-to-pin, moving an account to another provider): rejected in D12.
- Syncing pins or order to the GNOME app: impossible without a schema change (hard constraint).
- A main-menu reset entry: Preferences only (D15).
- A TypeScript unit-test runner: `reorder.ts` is covered by E2E (E6).
- Multiple simultaneous windows: replaced by single-instance focus (E9).
- E2E on macOS/Windows: WebKitWebDriver harness runs on Linux only (E5).

## What already exists

- `ui/src/components/Main.svelte`: grouping (`groups` derived, to be replaced by backend sections per E4), search
  filter, keyboard shortcuts, toasts.
- `ui/src/components/AccountRow.svelte`: row layout, copy-on-click, `Ring`.
- `ui/src/components/AccountDetails.svelte`, `Preferences.svelte`, `Modal.svelte`, `Toasts.svelte`.
- `src-tauri/src/settings.rs` (`Settings`, atomic tmp+rename save) and `save_settings` command (`commands.rs:106`,
  already preserves `db_path`; E3 extends the same guard); backend A–Z sort in `accounts` (`commands.rs:175-200`),
  which becomes `build_sections` (E4).
- The WebDriver E2E approach (WebKitWebDriver, `TAURI_WEBVIEW_AUTOMATION=true`, temp XDG dirs, memory secret backend)
  proven during M3; currently not committed. E5 commits it.
- `tauri-plugin-single-instance` (official Tauri plugin) for E9.

## Approved Mockups

| Screen/Section | Mockup Path | Direction | Notes |
|---|---|---|---|
| Account list with Pinned | /home/stefan/.gstack/projects/authenticator/designs/pinned-list-20261201/variant-B.png | Pinned section on top, filled/outline pins, drag handle, lifted row + insertion line, seconds number inside ring | Review changed: pins hover-only (D10), "Provider · account" label (D5), draggable group headers (D4). Regenerate after DESIGN.md. Mockup canvas is wider than the real window. |

## Failure modes

| New path | Realistic failure | Handling | Test | User sees |
|---|---|---|---|---|
| set_pinned / set_order / reset_order | settings.json not writable | Err returned; memory unchanged (E7) | Rust: read-only file | Revert + toast (D9) |
| save_settings (Preferences) | UI sends stale layout | Stored layout kept (E3) | Rust: stale layout ignored | Nothing (correct) |
| Layout command after DB switch | ids belong to the other DB | db_path mismatch → Err (E8) | Rust: two DBs, overlapping ids | "Database changed, reload" toast |
| Two app copies | one copy's save erases the other's pin | Second launch focuses window (E9) | Manual/E2E launch twice | Existing window focused |
| build_sections | account deleted by GNOME app | Stale id skipped, pruned on write | Rust | No gap row |
| Pin → reorder → unpin | hidden slot lost | Merge rule (E11) | Rust: both sequences | Account returns to its slot |
| Two new accounts | Alpha jumps before Zulu | Ascending-id rule (E12) | Rust: add Zulu then Alpha | Newest last |
| Long drag | target off screen | Edge auto-scroll (E13) | E2E: last group header → first | List scrolls |
| Locked app | layout command while locked | `s.unlocked()` Err | Rust | No change |

Critical gaps (no test AND no handling AND silent): **0**.

## Worktree parallelization strategy

| Step | Modules touched | Depends on |
|---|---|---|
| T1 DESIGN.md | repo root docs | none |
| T2 backend layout + commands | src-tauri/ | none |
| T8 single instance | src-tauri/ | none |
| T3 sections UI | ui/src/components, ui/src/lib | T2 |
| T4 reorder + drag | ui/src/lib, ui/src/components | T3 |
| T5 pin controls, T6 reset, T7 ring | ui/src/components | T3, T1 (styling) |
| T9 E2E harness + cases | tests/e2e, Makefile | T3–T6 |

Lane A: T2 → T8 (both src-tauri, sequential). Lane B: T1 (independent). Then T3 → T4 → T5/T6/T7 (shared ui/ modules,
sequential). Then T9. Execution order: launch A + B; merge; then the UI chain; then T9.
Conflict flags: T3/T4/T5 all touch `Main.svelte`; keep them sequential.

## Implementation Tasks

Synthesized from the design and eng reviews. Effort assumes feature-type work (~30x human:CC), tests ~50x.

- [x] **T1 (P1, human: ~1 day / CC: ~30min)** DESIGN.md: write the design system (tokens from `app.css`) and specify the pin, handle, insertion line, lift shadow, ring number and pinned label
  - Surfaced by: design Pass 5, D13
  - Files: `DESIGN.md`
  - Verify: every new element in this plan cites a DESIGN.md token
- [x] **T2 (P1, human: ~1 day / CC: ~40min)** Backend: `layout` on Settings (skipped by `app_info`), `build_sections` in `accounts` (returns `db_path`, `can_reset_order`, sections), `set_pinned` / `set_order` (merge) / `reset_order` taking `db_path`, unlocked check, candidate-then-swap writes, `save_settings` keeps stored layout
  - Surfaced by: E3, E4, E7, E8, E10, E11, E12; design D8, D9, D15
  - Files: `src-tauri/src/settings.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/state.rs`, `src-tauri/src/lib.rs`, `ui/src/lib/api.ts`
  - Verify: `cargo test -p authenticator` with tests: stale ids skipped; two unseen ids in creation order; pin→reorder→unpin restores slot; all-pinned hidden group keeps slot; reset keeps pins; stale layout via save_settings ignored; read-only settings file leaves memory unchanged; db_path mismatch rejected (two DBs, overlapping ids); locked → Err; `app_info` has no layout; `authenticator.db` bytes unchanged after reorder
- [x] **T3 (P1, human: ~4h / CC: ~15min)** Main.svelte: render backend sections (Pinned with "Provider · account" label, groups, hidden empty groups); search filters within sections; clear rows/codes on DB switch
  - Surfaced by: E4, E8; design D3, D4, D5, D6, D7
  - Files: `ui/src/components/Main.svelte`, `ui/src/components/AccountRow.svelte`
  - Verify: T9 E2E cases (copy, HOTP, search, empty state, pin)
- [x] **T4 (P1, human: ~1 day / CC: ~30min)** Reorder: `reorder.ts` move(i, j); pointer-event drag from handle only, same-section drops, insertion line + lift, edge auto-scroll; Alt+↑/↓ with live region; disabled during search; optimistic update with revert + toast on Err
  - Surfaced by: E6, E13; design D6, D9, D11, D12, D14
  - Files: new `ui/src/lib/reorder.ts`, `ui/src/components/Main.svelte`
  - Verify: T9 E2E: drag persists across restart; Alt+↑ at top / Alt+↓ at bottom no-op; last group header dragged to first with auto-scroll; click still copies
- [x] **T5 (P2, human: ~2h / CC: ~10min)** Pin controls: hover/focus pin button (filled when pinned), always visible under `@media (hover: none)`; Pin/Unpin in Details; Ctrl+D on focused row
  - Surfaced by: E14; design D10
  - Files: `AccountRow.svelte`, `AccountDetails.svelte`, `Main.svelte`
  - Verify: keyboard-only Ctrl+D pins; `aria-pressed` read; touch emulation shows handles
- [x] **T6 (P2, human: ~1h / CC: ~5min)** Preferences: "Reset order to alphabetical" with confirm, disabled when `can_reset_order` is false
  - Surfaced by: design D15, E10
  - Files: `ui/src/components/Preferences.svelte`
  - Verify: T9 E2E reset re-sorts A–Z and keeps pins
- [x] **T7 (P2, human: ~1h / CC: ~5min)** Ring: seconds-left number inside the countdown ring (approved variant B)
  - Surfaced by: design Step 0.5 approved mockup
  - Files: `ui/src/components/Ring.svelte`
  - Verify: visual check light/dark; number matches remaining seconds
- [x] **T8 (P1, human: ~1h / CC: ~5min)** Single instance: add `tauri-plugin-single-instance`; second launch focuses the existing window
  - Surfaced by: E9 (Codex #3)
  - Files: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`
  - Verify: launch the app twice; one window, focused
- [x] **T9 (P1, human: ~1 day / CC: ~40min)** E2E: commit the WebDriver harness (`tests/e2e`, `make e2e`, Linux CI job) with regression cases (copy without spaces, HOTP advance, multi-term search, empty state, locked shows no codes) and feature cases (pin, drag persistence, Alt bounds, long drag auto-scroll, reset keeps pins, save failure reverts)
  - Surfaced by: E5 (regression rule), E6, E13
  - Files: `tests/e2e/`, `Makefile`, `.github/workflows/ci.yml`
  - Verify: `make e2e` green locally and in the Linux CI job

## Design Review Completion Summary

```
  +====================================================================+
  |         DESIGN PLAN REVIEW: COMPLETION SUMMARY                      |
  +====================================================================+
  | System Audit         | no DESIGN.md; UI scope: list, row, details, |
  |                      | preferences                                 |
  | Step 0               | 3/10 initial; all 7 passes                  |
  | Pass 1  (Info Arch)  | 4/10 → 9/10 after fixes                     |
  | Pass 2  (States)     | 3/10 → 9/10 after fixes                     |
  | Pass 3  (Journey)    | 5/10 → 9/10 after fixes                     |
  | Pass 4  (AI Slop)    | 8/10 → 8/10 (no issues)                     |
  | Pass 5  (Design Sys) | 5/10 → 6/10 (DESIGN.md pending, T1)         |
  | Pass 6  (Responsive) | 3/10 → 8/10 after fixes                     |
  | Pass 7  (Decisions)  | 1 resolved, 0 deferred                      |
  +--------------------------------------------------------------------+
  | NOT in scope         | written (3 items)                           |
  | What already exists  | written                                     |
  | TODOS.md updates     | 0 items proposed                            |
  | Approved Mockups     | 3 generated, 1 approved                     |
  | Decisions made       | 13 added to plan                            |
  | Decisions deferred   | 0                                           |
  | Overall design score | 3/10 → 6/10                                 |
  +====================================================================+
```

Overall is capped at 6/10 by Pass 5: the user chose to write DESIGN.md (T1) before styling. Once T1 lands, re-run
`/plan-design-review` to lift Pass 5.

## Eng Review (plan-eng-review, 2026-12-01)

Target: `docs/plans/pin-and-reorder.md` (this file).

### Scope record

feature answers: none proposed (no cuts; every component traces to design decisions D3–D15);
structure: A (Original arrangement) per E2; accepted scope: `ui/src/lib/reorder.ts` + `set_pinned` / `set_order` /
`reset_order` commands, ~11 files, 1 new module, later widened by approved remedies E5 (E2E harness) and E9 (plugin);
pending remedies: none. Scope Challenge result: scope accepted as-is.

### Reality rows

- REALITY: premise-table pass 6 premises, unverified=1 (pointer-event drag in WebKitGTK unproven on target) `src-tauri/src/settings.rs:54`
  | premise | receipt | verdict |
  |---|---|---|
  | settings save is atomic (tmp + rename) | `src-tauri/src/settings.rs:48-54` | true |
  | backend sorts providers then accounts A–Z | `src-tauri/src/commands.rs:196` | true |
  | `groups` derived in Main.svelte | `ui/src/components/Main.svelte:81` | true |
  | Ctrl+D unused (taken: N F L P , Q W) | `ui/src/components/Main.svelte:45-63` | true |
  | account/provider ids never reused | `crates/core/migrations/2019-09-02-103718_create_accounts/up.sql:3` (AUTOINCREMENT) | true |
  | pointer events work for drag in Tauri/WebKitGTK | none (search found HTML5 DnD broken: bugs.webkit.org 265857) | unverified |
- REALITY: already-done pass no commits on origin/main touching ui/src or src-tauri/src since 2026-12-01; origin/main head 96321fd
- REALITY: surface-check pass existing surfaces `save_settings` `src-tauri/src/commands.rs:106`, `api.saveSettings` `ui/src/lib/api.ts:115`; new commands are proposals
- REALITY: binding-decisions pass design decisions D3–D15 (this file, "Interaction") outrank defaults; none overruled `docs/plans/pin-and-reorder.md:56`
- REALITY: numbers pass effort figures `[estimated]`; 24px/44px handle sizes `[estimated]` design targets `docs/plans/pin-and-reorder.md:61`
- REALITY: deferred-asks pass no linked issue; request quoted at `docs/plans/pin-and-reorder.md:7`
- REALITY: pr-count pass no `.gstack/ship-policy.json`; default one PR for this feature `docs/plans/pin-and-reorder.md:128`

### Findings

Scope Challenge: no issues found. Research [Layer 1]: HTML5 drag events are unreliable in WebKitGTK/Tauri
(bugs.webkit.org 265857; Tauri `dragDropEnabled` intercepts on Windows), confirming the plan's pointer-event choice.

Section 1, Architecture (2):
- [CRITICAL] (confidence: 9/10) `src-tauri/src/commands.rs:109` `s.settings = settings;` replaces all settings with the UI's copy; `Preferences.svelte:17` / `Onboarding.svelte:41` send an `app_info` snapshot, so a `layout` field would be overwritten by a stale copy. → E3.
- [INFORMATIONAL] (confidence: 8/10) plan T2/T3: ordering rules split between `settings.rs` (prune) and `Main.svelte`/`reorder.ts` (merge); red flags 2 (leakage) and 5 (split ownership). Shapes: (1) frontend merge, (2) backend `build_sections`; picked (2) for one owner behind one `accounts` call. → E4.

Section 2, Code quality: no issues found (stale-during-drag and missing-secret rows are covered by E4's normalise-on-read; layout commands inherit the existing `s.unlocked()` contract, `commands.rs:177`).

Section 3, Tests: 16 gaps, 0 covered (no UI runner; E2E harness uncommitted). Regression risk on copy/HOTP/search/empty state from the `accounts` shape change → E5; `reorder.ts` runner → E6. Test plan: `/home/stefan/.gstack/projects/authenticator/stefan-dev-eng-review-test-plan-20261201-091238.md`.

```
CODE PATHS                                         USER FLOWS
[+] build_sections (commands.rs)                   [+] Pin / unpin
  ├── [GAP→Rust] stale ids skipped                   ├── [GAP→E2E] pin moves row to Pinned
  ├── [GAP→Rust] unseen ids ascending (E12)          └── [GAP→E2E] last unpin hides section
  ├── [GAP→Rust] merge keeps hidden slots (E11)    [+] Reorder
  └── [GAP→Rust] reset keeps pins                    ├── [GAP→E2E] drag persists across restart
[+] layout commands                                  ├── [GAP→E2E] Alt bounds no-op
  ├── [GAP→Rust] locked → Err                        ├── [GAP→E2E] long drag auto-scrolls (E13)
  ├── [GAP→Rust] db_path mismatch → Err (E8)         └── [GAP→E2E] search disables drag
  ├── [GAP→Rust] write fails → memory unchanged    [+] Existing list (REGRESSION, E5)
  └── [GAP→Rust] save_settings keeps layout (E3)     ├── [GAP→E2E] click copies / HOTP advances
[+] app_info  [GAP→Rust] no layout (E10)             └── [GAP→E2E] multi-term search, empty state
COVERAGE: 0/16 now → 16/16 planned (10 Rust, 9 E2E incl. 3 regression)
```

Section 4, Performance: no issues found (53 accounts, ~1,150 providers already loaded per `accounts`; layout apply is linear [estimated]; one small atomic write per move).

Outside voice (Codex, completed): 7 findings (3 High, 4 Medium); all 7 accepted as E7–E14 (7 split into E13 + E14).

### Decision ledger

Process note: these records were written after the answers, not saved before each question as the review
procedure requires. The questions, options and answers below are copied from the conversation.

| ID | Finding | Choice (answer) | State | Accepted scope |
|---|---|---|---|---|
| E2 | Complexity gate: 11 files / 1 new module | A) Original arrangement | approved | reorder.ts + set_pinned/set_order/reset_order |
| E3 | save_settings clobbers layout (commands.rs:109) | A) Guard like db_path | approved | save_settings keeps stored layout; Rust test |
| E4 | Ordering rules split TS/Rust | A) Backend owns ordering | approved | `accounts` returns sections; reorder.ts = move only |
| E5 | Regression risk, no UI tests | A) Rust + committed E2E | approved | Rust sections tests + tests/e2e, make e2e, Linux CI |
| E6 | reorder.ts runner | B) Cover via E2E | approved | no Vitest; E2E asserts bounds + persistence |
| E7 | Codex #1 failed save sticks in memory | A) Apply | approved | candidate → write → swap for all settings writes; Rust test |
| E8 | Codex #2 DB switch targets wrong ids | A) Apply | approved | db_path on layout commands; mismatch Err; clear on switch; two-DB test |
| E9 | Codex #3 two instances overwrite settings | A) Single-instance | approved | tauri-plugin-single-instance; focus existing window |
| E10 | Codex #4 layout visible pre-unlock | A) Apply | approved | app_info omits layout; can_reset_order with sections; Rust test |
| E11 | Codex #5 hidden positions erased | A) Apply | approved | set_order merges; hidden keep slots; 2 Rust tests |
| E12 | Codex #6 second new account order | A) Apply | approved | unseen ids ascending; untouched A–Z; Rust test |
| E13 | Codex #7a off-screen drag targets | A) Apply | approved | 40px edge auto-scroll; E2E long drag |
| E14 | Codex #7b no hover on touch | A) Apply | approved | `@media (hover: none)` shows handles/pins |

Approval readiness: PASS (E2–E14, each with its own answer in this session; regression contract E5 approved).

### Eng Review Completion Summary

- Step 0: Scope Challenge: scope accepted as-is
- Reality rows: 7/7 applicable rows emitted (`PLAN_REALITY: complete`), 1 unverified premise (pointer drag on WebKitGTK; covered by T9 E2E)
- Architecture Review: 2 issues found (E3, E4)
- Code Quality Review: 0 issues found
- Test Review: diagram produced, 16 gaps identified (all mapped to Rust/E2E via E5, E6)
- Performance Review: 0 issues found
- NOT in scope: written
- What already exists: written
- TODOS.md updates: 0 items proposed to user
- Failure modes: 0 critical gaps flagged
- Unresolved decisions: 0 in this review
- Outside voice: codex, completed (7 findings, all accepted)
- Parallelization: 2 lanes, 2 parallel / 7 sequential
- Lake Score: 10/11 = answers picking the 10/10 option / answers scored for completeness (E6 chose 9/10)

## GSTACK REVIEW REPORT

| Review | Trigger | Why | Runs | Status | Findings |
|--------|---------|-----|------|--------|----------|
| CEO Review | `/plan-ceo-review` | Scope & strategy | 0 | n/a | n/a |
| Outside Review | codex via `/plan-eng-review` | Independent 2nd opinion | 1 | completed | 7 findings, 7 accepted |
| Eng Review | `/plan-eng-review` | Architecture & tests (required) | 1 | issues_open | 18 issues, 0 critical gaps |
| Design Review | `/plan-design-review` | UI/UX gaps | 1 | issues_open | score: 3/10 → 6/10, 13 decisions |
| DX Review | `/plan-devex-review` | Developer experience gaps | 0 | n/a | n/a |

- **OUTSIDE COVERAGE:** eng phase: codex completed, 7 findings (3 High, 4 Medium), all accepted (E7–E14). Design phase: outside voices skipped by user choice.
- **VERDICT:** no review CLEAR; eng review ISSUES OPEN means mapped work (all 18 issues have approved remedies in T2–T9), not open decisions. Design review open only on the DESIGN.md prerequisite (T1). Ready to implement per the task list.

NO UNRESOLVED DECISIONS
