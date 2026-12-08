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

Rules may stand without examples when the constraint is obvious. Every **Example** must cite a real test `fn` that enforces it. New greens require a new or updated test in the same change. `crates/sqyre-app/tests/map_citations.rs` checks that every `Test: path::fn` resolves and that every bullet under `## Examples` carries one; an untested behavior belongs under **Rules**. `Test:` citations go under **Examples** only; a rule backed by a test gets an example that cites it.

Maps hold behavior only. Which helper to call and how a surface is wired live in rustdoc and in skills (`egui-layout-gotchas`, `search-timing-consistency`), not in a map.

A behavior shared by several surfaces (dismissal, Esc, shortcut gating, sizing, elision, Disable, filter reveal, accessible names) is stated once in its general map; surface maps link to it and keep only what is specific to them.

## When to use

- New or changed UI / feature work: open or update the relevant map under [`ui/`](ui/) or [`runtime/`](runtime/) **before** coding.
- Underspecified requests: treat missing rules/examples as **Questions**; batch-ask per root [`AGENTS.md`](../../AGENTS.md).
- Implementation: shared helpers and thin skills point here; skills teach how (tests, benches), not a second copy of acceptance criteria.

## UI maps

### Interaction / layout

| Theme | Map |
|-------|-----|
| Pointer gestures: press decides, outside press dismisses, children follow their parent | [ui/dismissal.md](ui/dismissal.md) |
| Keyboard focus: top layer owns keys, Esc steps back, shortcut gating, search focus on open | [ui/keyboard-focus.md](ui/keyboard-focus.md) |
| Recording capture owns keys | [ui/recording-input.md](ui/recording-input.md) |
| Surfaces size to content, hold still, elide text | [ui/surface-sizing.md](ui/surface-sizing.md) |
| Spacing is egui's; chrome sizes and pills come from the theme | [ui/spacing-roles.md](ui/spacing-roles.md) |
| Section headers, separators, cards, Advanced disclosure | [ui/section-layout.md](ui/section-layout.md) |
| App shell push panels (Main / DE / Settings) | [ui/app-shell.md](ui/app-shell.md) |

### Product UX

| Theme | Map |
|-------|-----|
| Lists: one constructor, sort / filter reveal / groups / keys / empty / Disable | [ui/lists.md](ui/lists.md) |
| Icon-only controls, AccessKit names, tip registries | [ui/accessible-names.md](ui/accessible-names.md) |
| Running program icon and folder | [ui/running-program.md](ui/running-program.md) |
| Preferences + layout chrome save / nav / search | [ui/settings-preferences.md](ui/settings-preferences.md) |
| Variable-ref fields, pills, `{var}` / `@` token autocomplete | [ui/var-ref-fields.md](ui/var-ref-fields.md) |
| Prompts: one modal, what asks first, action verbs | [ui/prompts.md](ui/prompts.md) |
| Action tree: Else / Disable menu, drag grip, drop below | [ui/action-tree.md](ui/action-tree.md) |
| Collections: atlas members, search-area cell pick | [ui/collections.md](ui/collections.md) |
| Action view tip hover / stick | [ui/action-view-tip.md](ui/action-view-tip.md) |
| Image Search include / exclude items | [ui/image-search-targets.md](ui/image-search-targets.md) |
| Commands: one dispatch path, palette ranking / gates | [ui/commands.md](ui/commands.md) |
| Variables panel layout | [ui/variables-panel.md](ui/variables-panel.md) |
| Permissions panel rows | [ui/permissions-panel.md](ui/permissions-panel.md) |
| Action logs card grid | [ui/action-logs.md](ui/action-logs.md) |
| AI / YAML macro builders | [ui/macro-builders.md](ui/macro-builders.md) |

## Runtime maps

| Theme | Map |
|-------|-----|
| Image Search / OCR / Find Pixel wait + region defaults | [runtime/search-detection.md](runtime/search-detection.md) |
| Wait (Timed / Continue key) and Prompt: answers into variables, Stop ends every wait | [runtime/waiting-actions.md](runtime/waiting-actions.md) |
| Overlay buttons, Quick Access hub fan, hotkey chooser | [runtime/overlay-buttons.md](runtime/overlay-buttons.md) |

## Discovery note

Maps encode confirmed Q&A plus current tested contracts. Amend when product intent differs; leave open items under **Questions**.
