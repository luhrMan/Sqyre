# Surfaces size to their content and hold still

## Story

Windows, dialogs, tips, popups and panes take the size their content needs, capped by what they are given, and keep that size from frame to frame. Text that does not fit is cut short with the full text a hover away, never pushed into a wider surface or a sideways scrollbar.

## Rules

### Size

- A surface's size comes from its content, capped by its viewport or parent. A surface with narrow content hugs it; it does not grow toward the window or the constrain rect.
- No child claims more than it measured: available space is never a minimum, a scroll region claims at most `min(content, viewport)`, a right-anchored button row takes its own width and one row of height, and a fill row keeps its trailing control inside the pane.
- Size holds still frame to frame unless the content changed, in both directions: nothing grows every frame toward the screen edge, and tips, popups and menus do not shrink until wrapped text collapses toward one-character rows.
- A body above a footer, form or status line reserves what that content measured last frame, so the body shrinks to fit it.
- Fixed media (previews, images) fit the visible budget, not a hard-coded size.
- A grid of cards keeps a maximum card width: a few cards do not stretch across the pane, many wrap onto more rows at the same size, and a wider pane adds columns before cards grow.
- A surface that scrolls keeps its scrollbar on its own edge at every UI scale: not in the frame padding, and not across its stroke.
- A size that is not measured (an icon side, a minimum width, a pane cap) is a step of the theme's size scale, never a number at the call site; measuring, capping and reserving are done by layout helpers (see [spacing-roles.md](spacing-roles.md)).

### Text that does not fit

- Names and labels that do not fit elide, and hovering the elided text shows the full text in a tip. Every surface that elides a name does this.
- A long option or row truncates; it does not widen its popup, list or pane, and does not add a horizontal scrollbar.

## Examples

### Size

- the one where a dialog body tries `set_min_width(available)` inside `fill_resize_body` → window width stays stable and far below the constrain rect  
  `Test: crates/sqyre-ui/src/layout/dialogs.rs::fill_resize_body_stops_available_as_min_from_growing_window`
- the one where a confirm footer is right-aligned in a wide offered rect → row min width does not reach the right edge  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::confirm_row_right_aligns_without_inflating_width`
- the one where a Save row sits in a column above more content → it uses one control row, so the content below stays right under it  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::save_row_in_a_column_is_one_row_tall`
- the one where a column inside a padded frame is narrower than the frame → scroll does not expand past the gap or inflate the parent  
  `Test: crates/sqyre-ui/src/layout/scroll.rs::column_bound_scroll_does_not_expand_past_a_gap`
- the one where a fill-row hosts TextEdit + trailing button → parent pane is not widened past its max  
  `Test: crates/sqyre-ui/src/layout/trailing.rs::fill_row_keeps_trailing_inside_pane_and_parent_unwidened`
- the one where a header row ends in a right-aligned tail → the tail sits at the row's right end and does not overlap the leading content  
  `Test: crates/sqyre-ui/src/layout/trailing.rs::align_right_packs_against_the_row_end`
- the one where a footer wraps to more rows → the body above it shrinks on the next frame and the footer stays on screen  
  `Test: crates/sqyre-ui/src/layout/footer.rs::a_taller_footer_shrinks_the_body_next_frame`
- the one where a body has a footer under a rule → exactly one rule separates them  
  `Test: crates/sqyre-ui/src/layout/footer.rs::a_ruled_footer_draws_one_rule`
- the one where an item icon, preview error, collection image file, or locked name-tag tip paints for many frames → its width does not shrink frame to frame  
  `Test: crates/sqyre-ui/src/pickers/icon_grid.rs::item_tooltip_width_does_not_ratchet`  
  `Test: crates/sqyre-ui/src/preview_tooltip/paint.rs::preview_error_tip_width_does_not_ratchet`  
  `Test: crates/sqyre-ui/src/data_editor/preview.rs::collection_image_file_hover_tip_does_not_ratchet`  
  `Test: crates/sqyre-ui/src/widgets/tags.rs::locked_name_tag_tooltip_width_does_not_ratchet`
- the one where the delay popup is open → width hugs the three delay rows  
  `Test: crates/sqyre-app/src/shell/toolbar.rs::delay_popup_opens_from_timer_icon`

- the one where few action-log item cards are logged → cards stay at max width  
  `Test: crates/sqyre-ui/src/action_logs_ui/gallery.rs::few_items_stay_at_max_card_width`
- the one where many action-log item cards are logged → cards fill the row and wrap  
  `Test: crates/sqyre-ui/src/action_logs_ui/gallery.rs::many_items_fill_row_and_wrap`
- the one where the action-log window is wider → another column appears  
  `Test: crates/sqyre-ui/src/action_logs_ui/gallery.rs::wider_window_adds_columns`

### Text that does not fit

- the one where a list-choice option is longer than its popup → it truncates instead of widening the popup  
  `Test: crates/sqyre-ui/src/widgets/list_choice.rs::rows_span_the_list_and_long_text_does_not_widen_it`
- the one where a side panel is dragged narrower → its search row and list rows re-lay at the new width, labels elide and trailing counts stay inside  
  `Test: crates/sqyre-ui/src/layout/list_view.rs::rows_shrink_with_their_pane`
- the one where Built-ins descriptions are long → they elide, no horizontal scrollbar  
  `Test: crates/sqyre-ui/src/variables_panel.rs::builtins_list_has_no_horizontal_scrollbar`

## Out of scope

- Cell selection stroke geometry (see [data-editor-forms.md](data-editor-forms.md))
- Overlay picker layout in `sqyre-overlay` (cannot import `sqyre-app`; share portable pieces through `sqyre-ui`, keep overlay-only policy local)
- Modal prompts and when Delete / overwrite must confirm (see [prompts.md](prompts.md))
- Action view tip follow / pin (see [action-view-tip.md](action-view-tip.md))
