---
name: ui-usability
description: >-
  Apply the Sqyre usability checklist when adding, changing, or reviewing visible
  UI in sqyre-app or sqyre-overlay. Use for desktop panels, overlays, trays,
  dialogs, pickers, lists, tooltips, settings, keyboard interaction, empty
  states, density, accessibility labels, and beginner/advanced disclosure.
---

# UI usability

Apply when **adding, changing, or reviewing** any user-visible UI in `sqyre-app` or `sqyre-overlay` (desktop, overlays, trays, dialogs, pickers, tooltips). Prefer existing helpers over one-off widgets.

**Maps (SoT):** pick the matching story map from the **Product UX** and **Interaction / layout** tables in [`docs/examples/README.md`](../../../docs/examples/README.md) (`lists`, `section-layout`, `accessible-names`, `settings-preferences`, …).

**Agent behavior:** if a change or existing panel violates a map or this checklist, **warn and suggest** a concrete fix—do not refuse the work or invent large refactors unless asked. When touching a list/panel, briefly audit neighbors on the same surface.

Audience: casual automation beginners first. Prefer existing `sqyre_ui::theme::*` / `sqyre_ui::layout::*` / `sqyre_ui::widgets::*` / `pickers::*` / `tip_*` helpers; extend opts instead of raw egui where a helper applies.

## Checklist (new or touched UI)

Rules live in the maps; this is a pointer checklist, not a second copy. Open/update the map first (`example-mapping`).

- [ ] Reused shared tokens/widgets; layout matches a sibling of the same kind
- [ ] Spacing uses roles/tokens, not raw floats ([`spacing-roles`](../../../docs/examples/ui/spacing-roles.md))
- [ ] Stable ids in loops (`id_salt` / domain id, never row index)
- [ ] Lists sorted + filterable; empty/no-match copy ([`lists`](../../../docs/examples/ui/lists.md))
- [ ] Keyboard + Esc layering ([`keyboard-focus`](../../../docs/examples/ui/keyboard-focus.md)); recording hygiene ([`recording-input`](../../../docs/examples/ui/recording-input.md))
- [ ] Icon-first + AccessKit-labeled ([`accessible-names`](../../../docs/examples/ui/accessible-names.md)); `h::`/`ht::` tips (same map)
- [ ] Reachable and operable by keyboard as well as pointer; labels and hover tips in plain language, no jargon
- [ ] Beginner path first; Advanced collapsed ([`section-layout`](../../../docs/examples/ui/section-layout.md))

## Out of scope unless asked

- New **global** application hotkey schemes
- Brand / theme redesigns
