# Example Maps

Behavioral source of truth for Sqyre features (UI and runtime). Agents and humans use these maps instead of long scenario prose in agent rules or skills.

## Card legend

| Section | Meaning |
|---------|---------|
| **Story** | One-line goal for the theme |
| **Rules** | Accepted constraints / acceptance criteria |
| **Examples** | Concrete *the one where…* scenarios; each cites a `Test:` |
| **Questions** | Unresolved decisions (block or batch-ask before coding); omit the section when there are none |
| **Out of scope** | Explicit non-goals, and neighboring topics owned by a map the rules do not already link |

Rules may stand without examples when the constraint is obvious. Every **Example** must cite a real test `fn` that enforces it. New greens require a new or updated test in the same change. `crates/sqyre-app/tests/map_citations.rs` checks that every `Test: path::fn` resolves, that every bullet under `## Examples` carries one, and that every backticked Rust name (`layout::ListView`, `search_row`) still exists under `crates/`; an untested behavior belongs under **Rules**. `Test:` citations go under **Examples** only; a rule backed by a test gets an example that cites it.

Maps hold behavior only. Which helper to call and how a surface is wired live in rustdoc and in skills (`egui-layout-gotchas`, `search-timing-consistency`), not in a map. `map_citations.rs` fails on a backticked code name in a map's **Story** or **Rules**; name code only in an example's `Test:` citation.

A behavior shared by several surfaces is stated once in its **general map** (table below); surface maps link to it and keep only what is specific to them.

## When to use

- New or changed UI / feature work: open or update the relevant map under [`ui/`](ui/) or [`runtime/`](runtime/) **before** coding.
- Underspecified requests: treat missing rules/examples as **Questions**; batch-ask per root [`AGENTS.md`](../../AGENTS.md).
- Implementation: shared helpers and thin skills point here; skills teach how (tests, benches), not a second copy of acceptance criteria.

## General maps

Each owns a behavior that many surfaces share. Link here instead of restating it.

| Behavior | Map |
|----------|-----|
| Pointer gestures: press decides, click pins a hover preview, outside press dismisses, children follow their parent | [ui/dismissal.md](ui/dismissal.md) |
| Keys: top layer owns them, Esc steps back, Enter gating, shortcut gating, search focus on open | [ui/keyboard-focus.md](ui/keyboard-focus.md) |
| Size to content, hold still, card grids, scrollbars on the edge, elide with the full text on hover | [ui/surface-sizing.md](ui/surface-sizing.md) |
| Spacing and sizes come from the theme scales; pills are one role | [ui/spacing-roles.md](ui/spacing-roles.md) |
| Section headers, separators, cards, Advanced disclosure | [ui/section-layout.md](ui/section-layout.md) |
| Lists: order, filter and filter reveal, groups, ↑ / ↓ wrap, empty copy, Disable / Enable | [ui/lists.md](ui/lists.md) |
| Prompts: one modal, what asks first, action verbs | [ui/prompts.md](ui/prompts.md) |
| Entities: names, belonging, references, and what create / rename / overwrite / delete change and ask | [ui/entities.md](ui/entities.md) |
| Icon-only controls, AccessKit names, tip registries | [ui/accessible-names.md](ui/accessible-names.md) |
| `{var}` / `@` token autocomplete and value pills | [ui/var-ref-fields.md](ui/var-ref-fields.md) |
| Recorders own their keys and suspend hotkeys | [ui/recording-input.md](ui/recording-input.md) |

## Surface maps

| Surface | Map |
|---------|-----|
| App shell: side panels, pages, pickers; Macro page views (Variables, AI / YAML builders); Data Editor and Settings layout | [ui/app-shell.md](ui/app-shell.md) |
| Settings: preferences saved and searchable; Permissions | [ui/settings-preferences.md](ui/settings-preferences.md) |
| Data Editor forms: running program, atlas members, search-area cell pick, overlay buttons | [ui/data-editor-forms.md](ui/data-editor-forms.md) |
| Action tree: Else / Disable menu, drag grip, drop below, where actions go; every action field's ranges, checks, unused fields, saved values, pills | [ui/action-tree.md](ui/action-tree.md) |
| Action view tip hover / stick | [ui/action-view-tip.md](ui/action-view-tip.md) |
| Image Search include / exclude items | [ui/image-search-targets.md](ui/image-search-targets.md) |
| Commands: one dispatch path, what waits for a run, palette ranking | [ui/commands.md](ui/commands.md) |
| Action logs card grid | [ui/action-logs.md](ui/action-logs.md) |

## Runtime maps

Runtime behavior is the same on every platform Sqyre runs it on unless a rule names a platform; a map states only where platforms differ.

| Theme | Map |
|-------|-----|
| Image Search / OCR / Find Pixel wait + region defaults | [runtime/search-detection.md](runtime/search-detection.md) |
| Wait (Timed / Continue key) and Prompt: answers into variables, Stop ends every wait | [runtime/waiting-actions.md](runtime/waiting-actions.md) |
| Overlay buttons, Quick Access hub fan, hotkey chooser | [runtime/overlay-buttons.md](runtime/overlay-buttons.md) |
| Global keys: Esc order, failsafe, panic key, chords, left / right modifiers | [runtime/global-keys.md](runtime/global-keys.md) |
| Desktop marks: the recording outline and point markers on every platform | [runtime/desktop-marks.md](runtime/desktop-marks.md) |
| Playback input: keys, mouse and text on X11, Wayland and Windows | [runtime/playback-input.md](runtime/playback-input.md) |

## Discovery note

Maps encode confirmed Q&A plus current tested contracts. Amend when product intent differs; leave open items under **Questions**.
