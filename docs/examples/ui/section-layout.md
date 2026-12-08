# Sections and disclosure look the same on every surface

## Story

Panels, pages, tips and dialogs title their blocks of content one way, so a
section in Settings reads like a section in the Variables panel, the Data
Editor, the recorder or the logs, and the common path always comes first.

## Rules

- **Two header levels, both bold.** A section of a panel or page has a
  body-size bold title (`layout::Section::new`). A group inside a section has a
  small bold title (`layout::Section::sub`). No other heading sizes title a
  section; `text::title` is only for what a prompt asks.
- **Separators come from the layout.** A section header draws a separator
  above itself when something precedes it in the same container; the first
  section in a container has none. Subsections never draw one. Call sites do
  not put a `section_separator` next to a header.
- **One header row.** A count shows as a weak `(n)` right after the title;
  hover help sits on the title; actions sit at the right edge of the title row
  and drop to their own right-aligned row when the pane is too narrow.
- **One card.** A framed group uses `layout::card` (full-width content) or
  `layout::wrapped_card` (compact fields that wrap); a card restyled per item
  starts from `layout::card_frame`. No plain `Frame::group` / `ui.group`.
- **Common path first.** Beginner / common controls come first. Expert or
  rarely needed knobs live under `Advanced` (or a named feature group),
  collapsed by default. An Advanced group is never nested inside another
  disclosure.

## Examples

- the one where a container starts with a section → no separator above it  
  `Test: crates/sqyre-ui/src/layout/section.rs::first_section_has_no_separator`
- the one where three sections follow each other → one separator above each later section  
  `Test: crates/sqyre-ui/src/layout/section.rs::later_sections_get_one_separator_each`
- the one where a section holds groups → the group headers draw no separators  
  `Test: crates/sqyre-ui/src/layout/section.rs::subsections_never_draw_separators`
- the one where a section and a group are titled → body bold and small bold  
  `Test: crates/sqyre-ui/src/layout/section.rs::section_title_is_body_bold_and_sub_is_small_bold`
- the one where "Declared variables" with Add fits the pane → Add shares the title row  
  `Test: crates/sqyre-ui/src/layout/section.rs::actions_share_the_title_row_when_they_fit`
- the one where the pane is too narrow → Add drops below the title  
  `Test: crates/sqyre-ui/src/layout/section.rs::actions_drop_below_the_title_when_narrow`

## Questions

_(none)_

## Out of scope

- Settings search forcing Advanced open when a query hits a knob (see [settings-preferences.md](settings-preferences.md))
- Separators between list rows (`list_item_separator`, see [spacing-roles.md](spacing-roles.md))
- Prompt and dialog titles (see [surface-sizing.md](surface-sizing.md))

## Implementation note (not acceptance criteria)

Collapsed groups use `layout::Disclosure::advanced` (or `Disclosure::new` for a named group; `tip_advanced` in the edit tip, `SettingsRows::advanced` in Settings — both build on it) — never raw `ui.collapsing` / `CollapsingHeader` for that role.
