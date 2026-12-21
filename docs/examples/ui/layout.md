# Layout: theme scales and sections

## Story

Every space, size, colour, stroke, radius and text style comes from the theme, so the same kind of thing looks the same on every surface; and every page titles its blocks of content one way, with the common path first.

## Rules

### Theme

- Every pad, gap, margin and fixed size is a step of the theme's spacing or size scale, and every colour, stroke, radius and text style is the theme's. Only the theme makes them; no surface writes one as a number. The theme sets egui's style from them once, so egui's own widgets already follow it.
- Two surfaces that show the same kind of thing use the same step. A new kind of thing is a new named step.
- A number that is not a size or a space (a zoom, a rate, a hold time) has its own unit, so it can never be used as one.
- Pills are one look: summary pills, tag chips, `+N` markers and label chips share one radius and padding; a variable chip inside a pill is the one smaller pill.

### Buttons and button areas

- Every button is icon-only and one widget at one size: no text is drawn on a button, because its words live in its accessible name and hover tooltip. A button that deletes or clears is danger-red; one that adds or creates is success-green; every other button is neutral. The tint is the widget's, from the button's kind — a call site never picks a presentation.
- Every panel, form and area has its own button area: the toolbar holds navigation (page tabs, palette, panel toggles) in spaced clusters and is always visible; a panel's view switches sit in a pinned foot strip at the panel's bottom, always visible while its list scrolls; a form's Save/Revert (and the form's own extra actions) sit in a pinned foot strip at the form panel's bottom; the action tree's Add/Record sits in the centre panel's pinned foot. Buttons are never left at the end of scrolling content where scrolling hides them.
- Clusters in one area are separated by the theme's wide space step; within a cluster, buttons sit at the regular item spacing.

### Form alignment

- Every field row's label sits in one fixed theme column; a label that does not fit is cut short there (whole text as its accessible name and tooltip), and a field's problem mark sits inside the column at its right edge, reserving its width — so every editor in a form starts at the same x, problem or not.
- An editor paired with trailing icon buttons (a reference's picker, a coordinate's picker and pin, a colour's sample pin, a key's record, a row's remove) is one bordered pair: a single hairline frame around the editor and its icons, the editor frameless inside it. The pair's right edge is the row's uniform editor end.
- A search field is the same bordered pair: the magnifier inside at the left, the clear button inside at the right in a slot that is always reserved, so typing or clearing never resizes the field (see [lists.md](lists.md)).
- Controls on one row share one plane: a later control does not sit lower than the one before it. A field that shows several pairs stacks those pairs, or wraps whole pairs onto the next row; each pair on a row shares that plane.

### Sections

- A section of a page or panel has a bold body-size title; a group inside a section has a bold small title. No other heading size titles a section; the large title is only for what a prompt asks.
- A section's count shows as a weak `(n)` after its title, its help is a tooltip on the title, and its actions sit at the right end of the title row.
- A framed group is one card; nothing frames a group any other way.
- Common controls come first. Rarely needed ones sit in one Advanced group, collapsed by default and never inside another collapsed group.

## Examples

- the one where theme steps are measured as points → each step of the spacing, size and radius scales converts to its one point value, and steps add and subtract as points
  `Test: crates/next/sqyre-next-ui/src/widgets/drawn.rs::points_convert_theme_steps_and_arithmetic`
- the one where a pill is drawn → its text renders at the pill's measured size, neither wider nor narrower than the text needs
  `Test: crates/next/sqyre-next-ui/src/test.rs::pill_renders_its_text_at_a_measured_size`
- the one where a form holds common fields beside a rarely needed one → the common fields show first, the rare one sits collapsed under Advanced below them until Advanced is opened
  `Test: crates/next/sqyre-next-ui/src/test.rs::advanced_group_is_collapsed_until_opened_and_sits_last`
- the one where a section is titled → its bold title carries a weak count, its help waits on hover, and its action sits at the right end of the title row
  `Test: crates/next/sqyre-next-ui/src/test.rs::section_heading_shows_count_help_and_actions`
- the one where buttons of every kind and form are drawn → glyph and painted buttons, neutral, danger and create alike, measure one same box
  `Test: crates/next/sqyre-next-ui/src/widgets/button.rs::every_icon_button_is_the_same_size`
  `Test: crates/next/sqyre-next-ui/src/widgets/button.rs::kinds_tint_distinctly`
- the one where spacing is installed → the style's gaps, control height and scrollbar widths are the theme steps, the scrollbar thin with no outer gap
  `Test: crates/next/sqyre-next-ui/src/shell.rs::spacing_comes_from_theme_steps`
- the one where a form's editor rows are measured → a short-labelled field's editor row and a longer one's start at the same x, past the one fixed label column
  `Test: crates/next/sqyre-next-ui/src/test.rs::form_rows_align_on_the_label_column`
- the one where every action type, a macro's settings and an Image Search with three items are shown → each field's editor and its trailing remove share one plane, and a keys field's pairs share one top edge
  `Test: crates/next/sqyre-next-ui/src/test.rs::every_field_kinds_row_controls_share_one_plane`
- the one where a search field is typed into → the field keeps its width when Clear appears, and Clear stands inside the field at its right edge
  `Test: crates/next/sqyre-next-ui/src/test.rs::search_field_width_is_stable_and_clear_sits_inside`
- the one where a long list stands in its panel → the panel's view-switch tabs still render at the panel's bottom, pinned in its foot
  `Test: crates/next/sqyre-next-app/src/lib.rs::panel_foot_tabs_stay_visible_with_a_long_list`
- the one where a bounded editor stands in an auto-sized window or modal → its width settles at the theme's widest editor instead of drifting frame after frame
  `Test: crates/next/sqyre-next-ui/src/widgets/text_edit.rs::bounded_editors_settle_in_auto_sized_containers`

## Out of scope

- Which surfaces exist and how they close (see [surfaces.md](surfaces.md))
- A filter opening Advanced when it matches a setting (see [lists.md](lists.md))
