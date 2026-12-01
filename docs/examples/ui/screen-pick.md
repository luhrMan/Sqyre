# Screen pick loupe chrome uses shared tokens

## Story

Point / region screen picking paints a loupe whose stroke and padding come from shared theme tokens so pick chrome stays consistent with the rest of the app.

## Rules

- Loupe stroke width matches the shared dense chrome token (`SPACE_2`).

## Examples

- the one where loupe chrome is defined → stroke equals shared `SPACE_2`  
  `Test: crates/sqyre-app/src/screen_pick_chrome.rs::loupe_chrome_uses_shared_tokens`

## Questions

_(none — interaction map for loupe navigation can grow when headless pick tests land)_

## Out of scope

- Portal / capture session plumbing
- Recording overlay HUD (see [recording-input.md](recording-input.md))
