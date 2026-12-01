# Hotkey conflict chooser groups pending macros

## Story

When several macros share a chord, the chooser groups them and still starts overlay macros that have no hotkey directly.

## Rules

- Same chord + trigger groups into one chooser row set.
- Different triggers stay separate groups.
- Duplicate pending names are deduped.
- Overlay macros without a hotkey start directly (not via the chooser).

## Examples

- the one where two macros share a chord → they group together  
  `Test: crates/sqyre-app/src/hotkey_chooser.rs::groups_same_chord_together`
- the one where triggers differ → groups stay separate  
  `Test: crates/sqyre-app/src/hotkey_chooser.rs::different_triggers_stay_separate`
- the one where the same pending name repeats → it is deduped  
  `Test: crates/sqyre-app/src/hotkey_chooser.rs::dedups_repeated_pending_names`
- the one where an overlay macro has no hotkey → it starts directly  
  `Test: crates/sqyre-app/src/hotkey_chooser.rs::overlay_macros_without_hotkey_start_directly`

## Questions

_(none)_

## Out of scope

- Chord recording UI (hotkey_record / key_record)
- Palette open-macro commands (see [command-palette.md](command-palette.md))
