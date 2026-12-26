# Example Maps

The behaviour spec for Sqyre, UI and runtime: what Sqyre decides, stated once, each rule where it belongs. The crates are built to these maps.

## Card legend

| Section | Meaning |
|---------|---------|
| **Story** | One-line goal for the theme |
| **Rules** | Accepted constraints / acceptance criteria |
| **Examples** | Concrete *the one where…* scenarios; each cites a `Test:` |
| **Questions** | Unresolved decisions (block or batch-ask before coding); omit the section when there are none |
| **Out of scope** | Explicit non-goals, and neighbouring topics owned by another map |

- Every **Example** cites a real test `fn`, `Test: crates/<crate>/<path>::<fn>`. A behaviour with no test yet is a **Rule**; it gets its example when the work adds the test. `crates/sqyre-app/tests/map_citations.rs` checks that every citation resolves under `crates/`, that every example carries one, and that a map's **Story** and **Rules** name no code.
- **Rules follow from types.** Forms, lists and trees are built from types, so a rule that holds for every field, action type, entity kind or list is written once in its general map and tested once, by a table test over all of them; a screen map adds only what is its own.
- **egui's behaviour is not restated.** Every surface is an egui container used as egui ships it ([surfaces.md](ui/surfaces.md)). How it opens, closes, stacks, blocks, sizes and scrolls is egui's, so no map rules on it and no test of ours checks it.
- Maps hold behaviour only. Which helper to call and how a surface is wired live in rustdoc and in skills.

## When to use

- New or changed UI or runtime work: open or update its map **before** coding.
- Underspecified requests: missing rules or examples are **Questions**; batch-ask per root [`AGENTS.md`](../../AGENTS.md).

## General maps

Each owns behaviour many screens share. Link here instead of restating it.

| Behaviour | Map |
|-----------|-----|
| The four surfaces, which surface and field get the keys, what asks first, elided text, accessible names | [ui/surfaces.md](ui/surfaces.md) |
| Theme scales (space, size, colour, stroke, radius, text), pills, section headers, cards, Advanced | [ui/layout.md](ui/layout.md) |
| The one list and tree view: rows, name order, filter, groups, selection, keys, Disable | [ui/lists.md](ui/lists.md) |
| Every field: editors, ranges, checks, unused fields, saving, pills, `{variable}` references | [ui/fields.md](ui/fields.md) |
| Entities: kinds, names, belonging, references, rename, overwrite, delete, files | [ui/entities.md](ui/entities.md) |

## Screen maps

| Screen | Map |
|--------|-----|
| Shell: three panels per page, pages, loading, builders, commands and the palette | [ui/shell.md](ui/shell.md) |
| Action tree: selection, Else and Disable, moving, where actions go, action types | [ui/action-tree.md](ui/action-tree.md) |
| Data Editor forms: running program, atlas members, search-area cells, masks, overlay buttons | [ui/data-editor-forms.md](ui/data-editor-forms.md) |
| Settings: saved and searchable preferences, panic key, permissions | [ui/settings-preferences.md](ui/settings-preferences.md) |
| Recording: recorders own their keys and suspend hotkeys | [ui/recording-input.md](ui/recording-input.md) |
| Action logs: one list per action, finds on images and the desktop | [ui/action-logs.md](ui/action-logs.md) |

## Runtime maps

Runtime behaviour is the same on every platform Sqyre runs it on unless a rule names a platform; a map states only where platforms differ.

| Theme | Map |
|-------|-----|
| Image Search / OCR / Find Pixel wait + region defaults | [runtime/search-detection.md](runtime/search-detection.md) |
| Screen capture: when the screen is recorded and when it rests | [runtime/screen-capture.md](runtime/screen-capture.md) |
| Wait (Timed / Continue key) and Prompt: answers into variables, Stop ends every wait | [runtime/waiting-actions.md](runtime/waiting-actions.md) |
| Overlay buttons, Quick Access hub fan, hotkey chooser | [runtime/overlay-buttons.md](runtime/overlay-buttons.md) |
| Global keys: Esc order, failsafe, panic key, chords, left / right modifiers | [runtime/global-keys.md](runtime/global-keys.md) |
| Desktop marks: the recording outline and point markers on every platform | [runtime/desktop-marks.md](runtime/desktop-marks.md) |
| Playback input: keys, mouse and text on X11, Wayland and Windows | [runtime/playback-input.md](runtime/playback-input.md) |
| Window focus: which open window a Focus Window or program binding means, on every OS | [runtime/window-focus.md](runtime/window-focus.md) |

## Discovery note

Maps encode confirmed Q&A plus tested contracts. Amend when product intent differs; leave open items under **Questions**.
