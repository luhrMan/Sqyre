# Layout: theme scales and sections

## Story

Every space, size, colour, stroke, radius and text style comes from the theme, so the same kind of thing looks the same on every surface; and every page titles its blocks of content one way, with the common path first.

## Rules

### Theme

- Every pad, gap, margin and fixed size is a step of the theme's spacing or size scale, and every colour, stroke, radius and text style is the theme's. Only the theme makes them; no surface writes one as a number. The theme sets egui's style from them once, so egui's own widgets already follow it.
- Two surfaces that show the same kind of thing use the same step. A new kind of thing is a new named step.
- A number that is not a size or a space (a zoom, a rate, a hold time) has its own unit, so it can never be used as one.
- Pills are one look: summary pills, tag chips, `+N` markers and label chips share one radius and padding; a variable chip inside a pill is the one smaller pill.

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

## Out of scope

- Which surfaces exist and how they close (see [surfaces.md](surfaces.md))
- A filter opening Advanced when it matches a setting (see [lists.md](lists.md))
