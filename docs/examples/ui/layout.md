# Layout: theme scales and sections

## Story

Every space, size, colour, stroke, radius and text style comes from the theme, so the same kind of thing looks the same on every surface; and every page titles its blocks of content one way, with the common path first.

## Rules

### Theme

- Every pad, gap, margin and fixed size is a step of the theme's spacing or size scale, and every colour, stroke, radius and text style is the theme's. Only the theme makes them; no surface writes one as a number. The theme sets egui's style from them once, so egui's own widgets already follow it.
- The spacing density is compact, normal, or spacious. The zero step stays zero. Every other space step is that density's one gap: compact 2 pt, normal 4 pt, spacious 6 pt. Horizontal and vertical gaps are the same value. A panel, window and menu, and a tag filter's card, keeps that gap around what it holds. A panel's bottom is the zero step, so its foot meets the window.
- A checkbox's check and a group's open/closed arrow are one mark size, 12 pt in the 18 pt icon square, at every spacing density.
- Two surfaces that show the same kind of thing use the same step. A new kind of thing is a new named step.
- A number that is not a size or a space (a zoom, a rate, a hold time) has its own unit, so it can never be used as one.
- Pills are one look: summary pills, tag chips, `+N` markers and label chips share one radius and padding; a variable chip inside a pill is the one smaller pill. A pill is filled with the accent colour, an action's with the colour of its icon, or a tag filter's with its green or red, solid, with text that reads on it; a variable chip inside has its own fill, one for a known variable and the warning's for an unknown one, and a thin outline that sets it off the pill. A count on a button ([shell.md](shell.md)) is no pill but a smaller round bubble in the page's own colour, with a thin accent outline.

### Buttons and button areas

- The split S on a number ([fields.md](fields.md)) is part of its editor, not a button beside it: one column at the mark size, as tall as the editor.
- Every button is icon-only and one widget; all but the toolbar's Sqyre shield are one size, three quarters of the height of a text box or list row, whose centre it shares: no text is drawn on a button, because its words live in its accessible name and hover tooltip. A button that deletes or clears is danger-red; one that adds or creates is success-green; a problem mark is danger-red for an error and warning-orange for a warning; every other button is neutral, but for a Save that glows and Run that is green while it can be pressed. A button that records is one filled danger-red circle. The tint is the widget's, from the button's kind — a call site never picks a presentation.
- The Sqyre shield is the one larger button: its icon is 22 pt, where a list's or a field's is 18 pt and any other button's 13.5 pt.
- A preview that can be looked at or taken anew has its refresh button over the top right corner of its picture; another button that works on that picture, as the pin that picks a search area's cells on the desktop, stands in a row to its left. These have no frame or fill, hovered or not: hovering or focusing one changes only the glyph's colour, and the glyph is edged so it reads on light and dark pictures. Each has a button's size, name, tooltip and keyboard reach, and it takes the pointer: pressing or dragging on it does nothing to the picture under it.
- A button that saves glows while there is something to save: its icon is yellow, with a yellow halo that stays inside the button, whatever the accent colour. It stands still.
- Run is green while it can be pressed: its play icon uses the start green. While it cannot, it is gray like any other disabled button.
- Every panel, form and area has its own button area: the toolbar holds navigation (page tabs, palette) with Run (on Macros), Undo and Redo in spaced clusters and stays in view; a page's view switches sit in a pinned foot strip, in view while what is above it scrolls: the Macros page's and the Data Editor's at the left bar's bottom ([shell.md](shell.md)); a form's Save (and the form's own extra actions) sit in a pinned foot strip at the form panel's bottom, or under a popup's form; the action tree's Record, Delays, Hotkey and Tags sit in the centre panel's pinned foot. Buttons are never left at the end of scrolling content where scrolling hides them.
- Where the system draws over the window's edges (Android's status and navigation bars, its keyboard while that is open, and a display's cutout), everything Sqyre shows keeps clear of them, and the panels' background reaches the window's edges behind them. Where it covers nothing, as on a desktop, the panels have the whole window.
- When the room a field scrolls in changes while it is typed in, as when Android's keyboard opens or closes or the phone is turned, the field keeps the keyboard and scrolls into view; an editor taller than the room shows its text cursor. Scrolling the field out of sight does not close the keyboard.
- An on-screen keyboard that covers more than a quarter of a window wider than it is tall, as on a phone held sideways, leaves the page too little height. The page then keeps its height under the keyboard and slides up only as far as it takes to show the field being typed in, or its text cursor when the field is taller than the room; it is back in its place when the keyboard closes. While the page is touched it stays where it is, and the next key shows the field again. Upright, the whole page fits above the keyboard and nothing slides.
- The left bar stands at the window's left edge, beside the middle, and is always there, at one width: 1.5 percent of the window, but never narrower than an icon in its highlight, with the padding of any row, 2 pt on each side and the lines at its edges. The highlight of an icon, selected or pointed at, stays at least 2 pt from the line at the window's edge. It cannot be dragged wider, opened or closed. It shows icons alone, one under the other, and scrolls when they are many. On top is a magnifier, for the page's whole list. Under it stand what is picked most: on Macros each favorite, then each outermost tag group, with a separator under the magnifier and another under the favorites; in the Data Editor each program; in Settings each section. The view tabs stand at its foot, one under the other, scrolling where they would take more than half of it, and on Macros the templates' button is the last under them, after a separator.
- The icon of a favorite, a program or a section selects it with a click or tap, as its row in the list does. The magnifier, or `/`, opens the whole list with its search and its buttons as a submenu, and the keyboard is in the search; the magnifier is lit while the submenu is open or a search filters the page. A group's icon opens a submenu with that group alone: its name, as its icon is on the bar already, its macros, and the groups in it. A submenu stands against the bar, beside its icon, over the middle, and is as wide whatever it lists. One is open at a time. While one is open, the pointer moving onto another icon that has one switches to that, and the click that may follow leaves it open; while a macro or a tag is renamed in it, only a click switches. Resting on an icon opens nothing and shows its name; the tooltips of everything in the bar stand against it, as a submenu does. Picking a macro leaves the submenu open, so that a double click on it renames it ([lists.md](lists.md#selection-and-keys)); picking a row of any other list closes it. So do Esc, a click or tap on its icon or anywhere outside it, and leaving the page. Stepping through its rows with the arrows, and opening or closing groups in it, do not. Closing it ends a search for macros or programs; a settings search goes on, as it picks out settings in the middle too. Anything else that opens closes the submenu, but for one in which a macro's or a tag's name is typed and not saved yet.
- An icon of the left bar is a program's icon, a Settings section's, a tag group's (the saved icon of the program with that name or tag, the Programs glyph when that program has none that can be read, and a tag when no program has that name or tag), and for a macro the first emoji of its name, or without one a star for a favorite and one and the same icon for every other macro. Its name, with a group's count, is its tooltip. The icon of what is selected is marked as a selected row is, a group's too while the selected macro is in it. A group's count and a problem mark stand over the icon's corners, the count on a ground of its own and the mark with nothing behind it, no nearer to the bar's line than the highlight may be; a group's mark is the worst of its macros'. A favorite's icon has the row menu of its macro.
- The right panel slides over the middle from the window's right side. Closed, it keeps a strip there, a fiftieth of the window wide but never narrower than an icon, and nothing of the middle is under it. The strip has the panel's face and edge line, and at its top one problem mark for everything in the panel: red if anything there has an error, else orange if anything has a warning, else none. Under the mark, or from the top without one, it has the saved image or face of what the form edits, or else its icon. A click or tap on the strip opens the panel. With Open panels on hover on, as it is at first, resting the pointer on the strip for half a second, or leaving the window by its side and staying out for half a second, slides the panel out. Leaving the strip for somewhere else in the window, or coming back into the window, before that half second leaves it closed. Once it is out, it slides back once the pointer leaves it for somewhere else in the window: out of the window, it waits; a click or tap in it while it is out opens it, and it stays until a click beside it. However it comes out, it shows the form of what is selected. With the setting off, and on a touch screen, only a click, a tap or a swipe opens it. A panel that closes with the pointer where its strip is, as after a drag that shuts it, stays closed until the pointer has left the strip. The rest of the middle beside it is dimmed: pointing at a place drawn there still marks it on the desktop, and a click or tap there only closes the panel. The left bar is not dimmed and can be used all the while, its submenus too.
- A finger that swipes sideways anywhere on the page moves the right panel: to the left it brings the panel out, to the right it puts it back; a swipe that way with the panel already there does nothing. The panel's edge follows the finger. Let go, the panel slides on the way the finger was going, or from a resting finger to the nearer end, and is open or closed only then. A drag that starts more up or down than sideways, or with two fingers, or over an open menu, submenu, prompt or window, moves no panel. What scrolls sideways scrolls while it has more to show that way; a swipe that begins at its end moves the panel. What has a drag of its own keeps it, the open panel's edge too. On Android the edge of the closed panel is no handle, so a swipe may begin on it; the mouse never swipes.
- On a window taller than it is wide, the right panel takes 85 percent of what the left bar leaves. On any other window an open right panel takes 5 to 40 percent of the window's width. Only the user sets its width: what it holds, wide or narrow, never does. It starts 300 pt wide, within those shares, so a form's names fit beside their values.
- On Android a press up to 12 pt beside a button or a field is that button's or field's, the nearest one's; elsewhere it is 5 pt.
- The foot strips of the centre and right panels are one height at one level, and each strip's separator, the left bar's too, reaches both edges of its panel.
- Clusters in one area and the buttons within a cluster sit at the density's one gap.

### Form alignment

- A form's field is its icon, its name, then its value in one bordered pair, on a line of its own. The icon and name stand at the form's left edge. Every value ends at one x at the form's right edge, and all are equally wide, whatever their kind and whatever they hold: as wide as the theme's widest editor with its icon and one button, or as the room beside the names where that is less. So the values start at one x too, in every section and under Advanced, open or closed, and a wide form leaves room between the names and the values. Fields shown around the form, as the panic key in Settings or an entity's name in the Data Editor, share these edges. The icon shows what the field does; fields that mean the same thing share one across forms, and two fields of one section never do. The field's name is the icon's accessible name, and its name, with its help where it has any, is the one tooltip of the icon, the name and everything in the pair, but for a button there that does something of its own (Clear, Increase, Pick a colour), which says that. A box that names a place shows the place's picture under it. A nested group's name stays a text heading above its fields.
- Inside a pair, a text box takes all the room its buttons leave, and the buttons (a number's switch to a variable, a colour's palette, a number's split S, a clear) stand at the pair's right end. A checkbox's tick stands at its left. A choice, a picker's button and a number start at the left of the pair like typed text, with the same room before them, so the values of a form start at one x; dragging a number or typing one does not move it. Buttons outside a form, in dialogs and toolbars, keep their text in the middle.
- In a panel with too little room, a name takes a second line and is cut short after that. A value that does not fit beside the column even then stands on the line under its own name, against the same right edge and no wider than the others may get, and the form's other values stay beside theirs. How much room a value needs is what its own kind can hold, with the buttons it has.
- Some fields show their icon alone, inside the pair at its left, with the name only on the tooltip: a search field, the fields of an entry in a rows block, and the fields of a toolbar popup.
- How wide a value is never follows from what it holds, so typing in one moves no other. A problem mark takes its room at the right end of its own field's pair and moves no other field, so no form keeps room for marks it does not show; only a line with no room for it breaks sooner.
- The entries of a rows block stand one below the other. The fields of one entry stand like any form's, beside its remove button, which stands at the left of the entry's first line.
- A hairline separator stands between a pair's leading icon and its editor, in the frame's own colour, with the density's one gap on each side. An icon that belongs to the value (a program's or an item's saved icon) sits on the editor's side, and a pair with no icon inside has no separator.
- A pair is only as tall as a control and its frame's two lines: the control has its own padding, so the frame adds none above or below it, and the separator reaches the frame at both ends. At the sides the frame keeps the density's one gap.
- An editor with trailing icon buttons (a number's switch to a variable, a colour's picker, a row's remove) keeps those icons inside the same pair, the editor frameless. Inside a pair, the icon, the editor and its buttons sit at the density's one gap, and the editor's text is centred in the editor.
- In a popup, a prompt or any other surface that takes its size from what it holds, a form is as wide as the theme's widest editor with its icon and two buttons, or as the window allows, and stays that wide whatever is typed. A toolbar popup, whose fields show their icon alone, is only as wide as those fields. A running Prompt's pickers are as wide as its text answers, and show the answer from the left too.
- What a field collects still flows: a tags field's pills under its entry box, a keys field's keys and the items of an items field stand side by side and wrap in the value's own room. A field that shows several pairs leads them with its icon and name on the same row, and those that wrap stay under the first. A rows block and a nested action stand under their icon and name instead, with the form's whole width. The field icon is not repeated inside them.
- A search field is the same bordered pair: the magnifier inside at the left, then the separator, the clear button inside at the right in a slot that is always reserved, so typing or clearing never resizes the field (see [lists.md](lists.md)). The **+** of what can be added to stands inside it too, last at its right end. The search row is only as tall as that pair, and it stays that tall. In a panel too narrow for the field and the list's other actions, those stand at the right end of a line of their own under it.
- A row that is a text and the buttons after it, as an atlas's member, cuts the text short ([surfaces.md](surfaces.md)) before it pushes a button out of the panel.
- Controls on one row share one vertical centre, a field's icon with its editor included. A field that shows several pairs stacks those pairs, or wraps whole pairs onto the next row; each pair on a row shares that centre.
- **Rows are light and dark in turn.** Every other row of a form, list or tree has a dark background, across the whole width of the panel or popup it is in, and meets the rows above and below it. The first row of each list and form is light, and the turn follows the rows shown, on through a form's sections, whose titles are no rows. A field is one row with all it holds under its name or box, and so are an entry of a rows block and the line of the + under them. The background moves and resizes nothing; what marks a row (selected, pointed at, focused, disabled, a problem, a drop) shows over it. A grid of icons has no rows.

### Sections

- A section of a page, panel or form has its title in the heading size, larger than its fields' names and in the accent colour, or in white where the accent is too dark to read, with two gaps more above it than between rows. A thin line runs on from the title to the edge of its panel or popup, or to the actions at the row's end. A group inside a section has a bold body-size title. No other size titles either, but in an action's tooltip, whose sections have the same titles and lines in the small size, one gap below what is above them. A title too wide for its panel wraps.
- A problem mark is one warning triangle on an icon button, red for an error and orange for a warning. It stands beside what it marks, in the same row: after a field's pair, a list row or an action's pills, and beside the icon of a field that holds a list. It is never part of the text, pair or highlight it marks. Its tooltip and accessible name give each problem, errors first; several problems share one mark, in the colour of the worst.
- A problem mark is a button. A click goes to the actual problem it stands for: it opens the page, panel, view, tab, group, closed row, hidden Else and Advanced group that hide it, selects what holds it, and puts the keyboard in the field when the problem is at a field, scrolling that field into view. When several problems share one mark, the click goes to the worst, then the newest of those. A click on the mark does not count as a click on the row beside it.
- An error stays while its cause does. What was refused or failed once and left nothing to fix, such as a paste with no actions in it, a folder that did not open or a request made while a macro runs, is a warning that goes by itself after 10 seconds; asked for again, it starts over. Dismiss warnings drops it sooner.
- How many things a tab, a list row, a group, a section or an Else holds shows in one look everywhere, a small bubble over the top right corner of its button or, where it has none, of its name. It covers no text.
- A section's count shows in its bubble at the top right corner of its title, its help is a tooltip on the title, and its actions sit at the right end of the title row.
- A form's related fields stand together in titled sections, in the order its first field comes, with no frame or colour around them: the title, its line and the room above it set a section off. Which section a field is in is part of the field, so every form of that value groups them alike. Fields in no section stand untitled.
- The name of what a form edits, where the form has a field for it, is its first field: an action's stands above Disabled and Else.
- A page, panel or menu whose content is taller than its space scrolls it, and a row's editor gives way to the buttons after it, so nothing is out of reach. What a page or panel holds is laid out to its width first, wrapping where it can; only what cannot get that narrow scrolls sideways.
- A text box of several lines is as wide as what holds it, whatever is in it. With line wrapping on ([settings-preferences.md](settings-preferences.md#appearance)) it breaks a line that does not fit. With it off, the box scrolls sideways, to where is typed too, and its scrollbar stays in view, but only while a line does not fit.
- The YAML builder's box fills the page and scrolls in it, with Save, or Import, in the page's pinned foot. Any other box of several lines is as tall as its text, and the page scrolls.
- Whatever scrolls also scrolls by dragging it with the mouse or a finger: it follows, slides on when let go while moving, and springs back when pulled past its end. A drag that begins on a button or a row presses and selects nothing. What has a drag of its own keeps it: a grip, text being selected, a number, a preview image, a grid of cells, a panel's edge.
- A vertical scrollbar stands on the edge of the panel, popup or window it scrolls, in the padding beside the content, so it covers none of the content until it is pointed at. A horizontal scrollbar at the bottom of a panel, popup or window stands on that container's bottom edge the same way, including a panel's foot at the window's bottom.
- The one framed group is a tag filter's items: a card in that filter's colour, as wide as they are.
- A preview image has a ring one hairline wide of the transparency checkerboard just outside what shows of it, light and dark squares alternating, so its edges are plain at every zoom: round the image while it is smaller than its box, round the box once it is zoomed past it. This holds wherever one shows: a form, a tool, a place's screen, a log, Match Check, a mask's preview or a tooltip. An item's and a program's icons, in grids, forms and tooltips, keep a hairline border instead, with no checkerboard behind them: what is clear in one shows what it stands on. An icon beside a name has none.
- A preview of an icon or a mask in a form or a tooltip is no larger than a cell of the item grid, on its longer side; a smaller one is enlarged to that. A picture of the screen (a search area, a log, a tool) is shown larger, and so is the mask editor.
- While a preview image is zoomed in, dragging it with the left or middle button moves it; the right button does not.
- A popup or prompt is only as large as what it holds, and grows and shrinks with it.
- Everything that loads or that Sqyre waits for shows the Sqyre S that animates in the shield while a macro runs ([shell.md](shell.md)), in the accent colour, beside words for what is under way: the window list, the permissions, looking for or installing an update, a backup, the dialogs for a backup, a folder or an icon image, Screen Cap's picture, Match Check's first look and a canvas's or a place tooltip's look at its monitor (the tooltip shows the S alone, in its picture's corner). No other loading mark is used. Looks that only replace a picture that shows are not marked.
- Common controls come first. Rarely needed ones sit in one Advanced group, collapsed by default and never inside another collapsed group. The fields a switch turns on, as Show when found's, are a form of their own, with their own Advanced group.
- An Advanced group's title counts the fields in it that a new one has otherwise, as "Advanced (2 changed)", and none when there are none. A new one is as Settings has it: its type's default in Action defaults, or a new overlay button's look and time between looks. Changing those can change the count on what was made before. The forms in Action defaults compare with a blank action. Fields the form hides as unused are not counted. In Settings the advanced settings are in the right panel, with no title or count.
- A section with fields on both sides shows its title on both, once each.

## Examples

- the one where something loads → the S and what is under way show, and the S keeps moving
  `Test: crates/sqyre-ui/src/test.rs::spinner_shows_and_keeps_repainting`
- the one where updates are looked for → that is under way until it ends
  `Test: crates/sqyre-app/src/updates/tests.rs::looking_for_updates_is_under_way_until_it_ends`
- the one where Screen Cap saves its picture, then takes another → it says which is under way
  `Test: crates/sqyre-app/src/data/tools/tests.rs::screen_cap_says_what_is_under_way`
- the one where Match Check looks, then looks again → only the first look is marked
  `Test: crates/sqyre-app/src/data/tools/tests.rs::match_check_says_only_of_its_first_look_that_it_is_under_way`
- the one where a form is clean, then edited, with a blue accent → Save does not glow, then glows yellow
  `Test: crates/sqyre-ui/src/widgets/button.rs::save_glows_yellow_only_while_it_can_save`
- the one where Run can be pressed, then cannot → its play icon is green, then gray
  `Test: crates/sqyre-ui/src/widgets/button.rs::run_is_green_only_while_it_can_run`
- the one where theme steps are measured as points → each step of the spacing, size and radius scales converts to its one point value, and steps add and subtract as points
  `Test: crates/sqyre-ui/src/widgets/drawn.rs::points_convert_theme_steps_and_arithmetic`
- the one where spacing density is compact, normal, then spacious → the zero step stays zero, and every other space step is 2 pt, then 4 pt, then 6 pt
  `Test: crates/sqyre-theme/src/scale.rs::density_remaps_every_positive_space_step_to_one_gap`
- the one where a pill and the variable chips inside it are drawn → each one's text reads on its fill, the chip's outline stands off an action's pill, and a pill in the accent colour stands off the panel
  `Test: crates/sqyre-theme/src/palette.rs::pills_and_their_chips_read`
- the one where a pill is drawn → its text renders at the pill's measured size, neither wider nor narrower than the text needs
  `Test: crates/sqyre-ui/src/test.rs::pill_renders_its_text_at_a_measured_size`
- the one where a form holds common fields beside a rarely needed one → the common fields show first, the rare one sits collapsed under Advanced below them until Advanced is opened
  `Test: crates/sqyre-ui/src/test.rs::advanced_group_is_collapsed_until_opened_and_sits_last`
- the one where a problem is gone to whose field is in a closed Advanced → Advanced opens
  `Test: crates/sqyre-ui/src/test.rs::going_to_a_problem_opens_the_advanced_group_it_is_in`
- the one where a new Image Search's Advanced is opened, and its Blur and Match scale are changed and put back → its title counts 1, then 2, then none, and it stays open throughout
  `Test: crates/sqyre-ui/src/test.rs::advanced_counts_the_fields_changed_from_a_new_value`
- the one where an action of each type is new → none of its advanced fields counts as changed, Navigate Select's variables included
  `Test: crates/sqyre-domain/src/action/fields.rs::an_advanced_field_is_changed_when_a_blank_has_it_otherwise`
- the one where Image Search's default is given another Blur, one is added, and the default is reset → the default's form counts 1, the added one none, then 1 after the reset
  `Test: crates/sqyre-app/src/settings/action_defaults/tests.rs::advanced_counts_against_the_default_of_the_type`
- the one where Settings gives new overlay buttons another corner radius and time between looks, and a button is made and shown when found → neither Advanced group counts any, until the radius in Settings changes again
  `Test: crates/sqyre-app/src/overlay/tests.rs::a_new_buttons_advanced_counts_against_the_settings_look`
- the one where every action type's form is shown → each section's title shows once over its common fields, and once over those under Advanced
  `Test: crates/sqyre-ui/src/test.rs::every_blank_action_type_renders_each_visible_label_once`
- the one where the form of every action type is shown → an action that has a name shows it once, above Disabled, Add else and every other field
  `Test: crates/sqyre-ui/src/test.rs::an_actions_name_is_the_first_field_of_its_form`
- the one where a popup holds a section and a long tag is typed in it, then added → the popup and its entry box keep one width, the box filling the popup
  `Test: crates/sqyre-ui/src/test.rs::a_popup_keeps_its_width_whatever_its_fields_hold`
- the one where a long row and a field being typed in gain a warning, then an error → each has one mark after it on the same centre, the row's label cut short before it, and the field keeps the keyboard
  `Test: crates/sqyre-ui/src/test.rs::a_problem_mark_stands_beside_its_row_and_field_and_keeps_focus`
- the one where the same request is refused twice, beside a warning with a lasting cause → it is said once, its 10 seconds start over, and only the lasting warning is left after them
  `Test: crates/sqyre-ui/src/problem.rs::a_passing_warning_goes_by_itself`
- the one where a warning and an error share a place → one error mark says both, the error first, each once
  `Test: crates/sqyre-ui/src/problem.rs::a_mark_takes_the_worst_severity_and_says_each_problem_once`
- the one where an Image Search's form shows → each section's title is larger than its fields' names, with more room above it than below, a line runs on from it to the form's edge, and a group's title is smaller than a section's  
  `Test: crates/sqyre-ui/src/test.rs::a_forms_section_titles_stand_out`
- the one where a problem mark is clicked → it asks to go to the problem it stands for
  `Test: crates/sqyre-ui/src/test.rs::a_problem_mark_asks_to_go_to_its_problem`
- the one where the value and the icon of a field with help are hovered, then its Clear button, then a tick without help and the room beside it → the first two show the field's name and help, Clear says Clear, and the tick and its room show the field's name  
  `Test: crates/sqyre-ui/src/test.rs::a_fields_value_has_the_tooltip_of_its_icon`
- the one where a section is titled → its bold title carries its count in a bubble, its help waits on hover, and its action sits at the right end of the title row, where the title's line ends
  `Test: crates/sqyre-ui/src/test.rs::section_heading_shows_count_help_and_actions`
- the one where the accent is gold, a dark violet or the panel's own gray → a section's title reads, in gold for gold and in white for the dark ones
  `Test: crates/sqyre-theme/src/palette.rs::section_titles_read_with_any_accent`
- the one where buttons of every kind and form are drawn → glyph and painted buttons, neutral, danger and create alike, measure one same box
  `Test: crates/sqyre-ui/src/widgets/button.rs::every_icon_button_is_the_same_size`
  `Test: crates/sqyre-ui/src/widgets/button.rs::kinds_tint_distinctly`
- the one where a search area's cells popup is opened and the pin over its preview is clicked → the pin stands left of the refresh button, asks for the pick, and picks no cell
  `Test: crates/sqyre-ui/src/test.rs::the_cells_pin_lies_over_the_preview_left_of_refresh`
- the one where a point's or an area's preview shows, and its refresh button is hovered, clicked and dragged from → the button is bare over the picture's top right corner, the click looks again, and neither moves the point or the area
  `Test: crates/sqyre-ui/src/test.rs::the_refresh_button_lies_over_the_preview_and_takes_the_pointer`
- the one where a button and the Sqyre shield are drawn at compact, normal, then spacious spacing → the button is three quarters of a control's height each time, and the shield's button is taller than a control
  `Test: crates/sqyre-ui/src/widgets/button.rs::buttons_are_smaller_than_a_control_and_the_brand_is_larger`
- the one where spacing is installed → the style's horizontal and vertical gaps are the density's one gap, control height and scrollbar widths are the theme steps, and the scrollbar is thin with no outer gap
  `Test: crates/sqyre-ui/src/shell.rs::spacing_comes_from_theme_steps`
- the one where a text too long for it is shown in each side panel, the middle, a window and a popup → its scrollbar stands on that container's right edge
  `Test: crates/sqyre-ui/src/test.rs::a_scrollbar_stands_on_its_containers_edge`
- the one where a row too wide for its panel stands in the panel's foot → its horizontal scrollbar stands on the window's bottom edge
  `Test: crates/sqyre-ui/src/test.rs::a_horizontal_scrollbar_stands_on_the_windows_bottom`
  `Test: crates/sqyre-app/src/macros/meta/tests.rs::the_tree_toolbar_has_its_buttons_in_order`
- the one where spacing density is compact, normal, then spacious → the check and the open/closed arrow keep the one mark size
  `Test: crates/sqyre-ui/src/shell.rs::icon_marks_keep_their_size_at_every_density`
- the one where an Image Search's form with a tag and Advanced open is narrow, then wide → its rows alternate from a light first one on through the sections and Advanced, no section title is dark, the tag stands in its field's row, and each dark row reaches both sides of the panel  
  `Test: crates/sqyre-ui/src/test.rs::a_forms_rows_are_striped_through_its_sections`
- the one where rows of unlike heights are shown at each density, with two accents → every other one is dark, up to halfway to its neighbours, and all stand where they would without  
  `Test: crates/sqyre-ui/src/widgets/stripe.rs::every_other_row_is_striped_where_it_stood`
- the one where the accent is gold, blue or white → a dark row stands off a light one, its text reads on it, and a selected one still stands out  
  `Test: crates/sqyre-theme/src/palette.rs::striped_rows_stand_apart_and_read`
- the one where a form's editor rows are measured → the pairs that begin two sections start at the same x, each field's icon stands before its pair, and the icon shares its editor's vertical centre
  `Test: crates/sqyre-ui/src/test.rs::form_rows_align_on_the_field_icon`
- the one where every action's and program entity's form, its choices at their widest, is shown in panels from 200 to 1200 wide → each value has a line of its own, all start at one x, end at one x at the form's right edge and are no wider than the widest editor's pair, their texts, choices and numbers start equally far in, and nothing leaves the panel or reaches into another
  `Test: crates/sqyre-ui/src/test.rs::a_forms_values_share_their_edges_at_every_width`
- the one where a number is dragged, then typed in → it starts at the left of its pair, and stays there throughout
  `Test: crates/sqyre-ui/src/test.rs::a_number_keeps_its_place_while_it_is_changed`
- the one where a running Prompt asks for a text, a point, an area, an atlas and items → every answer's box and button has the same left and right edge
  `Test: crates/sqyre-app/src/run/tests.rs::a_prompts_answers_are_equally_wide`
- the one where Image Search's form is shown in a panel 180 wide → Search area's value stands on the line under its name, and Tolerance's and Blur's stay beside theirs
  `Test: crates/sqyre-ui/src/test.rs::a_value_with_no_room_beside_its_name_stands_under_it`
- the one where every form, its choices at their widest, is shown in a panel 290 wide → every value stands beside its name
  `Test: crates/sqyre-ui/src/test.rs::every_value_stands_beside_its_name_in_a_panel_as_it_starts`
- the one where a long expression is typed in a search area's Left → its box keeps its width and scrolls, and no other field moves
  `Test: crates/sqyre-ui/src/test.rs::typing_in_a_small_field_moves_no_other`
- the one where Image Search's Tolerance gains an error → the mark stands after its pair, where the pair ended, and Search area stays where it was
  `Test: crates/sqyre-ui/src/test.rs::a_mark_takes_its_room_from_its_own_pair`
- the one where a popup holds the three delays → they stand one below the other, as wide as each other and with the same room at both sides, frame after frame
  `Test: crates/sqyre-ui/src/test.rs::a_popups_fields_fill_its_width`
- the one where every action's, macro's and program entity's form is listed → each field has an icon, and no two in one section share it  
  `Test: crates/sqyre-ui/src/test.rs::every_form_field_has_its_own_icon`
- the one where every Settings section is listed → each field has an icon, and no two under one heading share it  
  `Test: crates/sqyre-app/src/settings/tests.rs::every_setting_has_its_own_icon`
- the one where a Prompt question's Label and a search field are drawn → one separator stands between each one's icon and its editor, one density gap from the editor
  `Test: crates/sqyre-ui/src/test.rs::a_separator_stands_between_a_pairs_icon_and_its_editor`
- the one where every action type, a macro's settings and an Image Search with three items are shown → each field's editor and its trailing remove share one vertical centre, and a keys field's pairs share that centre
  `Test: crates/sqyre-ui/src/test.rs::every_field_kinds_row_controls_share_one_centre`
- the one where a search field is typed into → the field keeps its width when Clear appears, and Clear stands inside the field at its right edge
  `Test: crates/sqyre-ui/src/test.rs::search_field_width_is_stable_and_clear_sits_inside`
- the one where a search field holds a query → the editor and Clear share one vertical centre, and the gap between them is the density's one gap
  `Test: crates/sqyre-ui/src/test.rs::search_field_centres_its_row_and_uses_the_small_gap`
- the one where a search row has stood for several frames → the row is only as tall as the search pair, and that height stays put
  `Test: crates/sqyre-ui/src/test.rs::search_row_stays_as_tall_as_its_pair`
- the one where a list that can be added to shows in a panel 100 wide, then a wide one → the search field ends inside the panel each time, with New inside it at its right end, after Clear
  `Test: crates/sqyre-ui/src/test.rs::new_ends_the_search_field_in_a_narrow_panel`
- the one where an entry box is empty, then holds a short text, a longer one, and one longer than the box → it fills its pair each time, but for its buttons
  `Test: crates/sqyre-ui/src/widgets/text_edit.rs::an_entry_box_fills_its_pair`
- the one where a pair is drawn at compact, normal, then spacious density → it is 24, 28, then 32 pt tall, a control and the frame's two lines
  `Test: crates/sqyre-ui/src/widgets/text_edit.rs::a_pair_is_a_control_and_its_frame_lines_tall`
- the one where a pair's editor holds text → the text sits at the editor's vertical centre
  `Test: crates/sqyre-ui/src/widgets/text_edit.rs::a_pair_editors_text_sits_at_its_vertical_centre`
- the one where a long list stands in its panel → the panel's view-switch tabs still render at the panel's bottom, pinned in its foot
  `Test: crates/sqyre-app/src/macros/list/tests.rs::panel_foot_tabs_stay_visible_with_a_long_list`
- the one where the left, centre and right panels each have a foot strip → the three separators stand at one height, and each reaches both edges of its panel
  `Test: crates/sqyre-ui/src/layout/mod.rs::panel_feet_share_one_line_across_the_window`
- the one where the system covers part of all four edges of a zoomed window → the toolbar and panels fill what is clear, and one background fills the window behind them
  `Test: crates/sqyre-ui/src/shell.rs::a_page_keeps_clear_of_the_edges_the_system_covers`
- the one where the system covers no edge → the window is painted as if nothing had been asked
  `Test: crates/sqyre-ui/src/shell.rs::a_window_with_no_covered_edges_is_painted_as_before`
- the one where a keyboard, then a taller one, opens over a text, a number and a many-line field being typed in, and closes again → each scrolls clear of it, the many-line one at least with its cursor, keeps the focus all the while, and is back where it was
  `Test: crates/sqyre-ui/src/shell.rs::an_editor_stays_in_view_when_the_keyboard_covers_it`
- the one where a field low in a form is typed in while a keyboard opens over a wide window, a navigation bar covers its edge, or a keyboard opens over a tall one → only in the first does the toolbar slide up out of the way, and each time the field is in view; there, dragging the form leaves the page where it is, the next key shows the field again, and closing the keyboard puts the toolbar back
  `Test: crates/sqyre-ui/src/shell.rs::the_page_slides_up_to_what_is_typed_in_when_the_keyboard_leaves_no_room`
- the one where Variables is clicked in the left bar, an action is selected, then the form and the dimmed middle beside it are clicked, in a wide window and on a phone held upright → the action's form slides in beside the bar, which stays as it is; the click beside the form closes it  
  `Test: crates/sqyre-app/src/tests.rs::the_form_slides_over_the_middle_beside_the_bar`
- the one where a search area's form is open and another row in the list is pointed at → the other area is outlined  
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::a_list_row_beside_the_open_form_is_outlined`
- the one where a phone is held upright and Rename is picked for a program, then for an item in the middle → the program's form takes the keyboard in the middle, then the item's form slides in and keeps the keyboard; a question the rename asks stays up  
  `Test: crates/sqyre-app/src/data/entities/tests.rs::rename_on_an_upright_phone_shows_the_panel_with_the_name`
- the one where a field in a side panel is typed in while a phone is turned sideways, then back → the field keeps the keyboard
  `Test: crates/sqyre-ui/src/layout/mod.rs::a_field_in_a_side_panel_keeps_the_keyboard_when_the_phone_turns`
- the one where a phone is held upright and a side panel opens for the first time → it slides in from its side, up to 85 percent of the width
  `Test: crates/sqyre-ui/src/layout/mod.rs::a_drawer_slides_in_the_first_time_it_opens`
- the one where a finger swipes left twice, then right twice, on a phone held upright and sideways → the right panel opens and stays, then goes back and stays closed  
  `Test: crates/sqyre-ui/src/layout/swipe.rs::a_swipe_opens_and_closes_the_right_panel`
- the one where a page on a phone is swiped over its actions → the right panel opens and closes, saved as such  
  `Test: crates/sqyre-app/src/tests.rs::a_swipe_over_the_page_opens_and_closes_the_right_panel`
- the one where a finger swipes 60 pt and rests → the panel stands 60 pt out, not open yet, and goes back when the finger is lifted  
  `Test: crates/sqyre-ui/src/layout/swipe.rs::a_swiped_panel_follows_the_finger`
- the one where a swiped panel is let go short of halfway, then past it → it slides back, then out, without a jump  
  `Test: crates/sqyre-ui/src/layout/swipe.rs::a_panel_let_go_slides_the_rest_of_its_way`
- the one where a finger flicks 50 pt and is lifted while it moves → the panel goes all the way  
  `Test: crates/sqyre-ui/src/layout/swipe.rs::a_flick_moves_a_panel_all_the_way`
- the one where a drag starts upward and then goes sideways → no panel moves  
  `Test: crates/sqyre-ui/src/layout/swipe.rs::a_drag_up_or_down_moves_no_panel`
- the one where something wider than the middle is swiped twice each way → it scrolls to its end, then the panel comes; what has a drag of its own moves no panel  
  `Test: crates/sqyre-ui/src/layout/swipe.rs::what_moves_sideways_itself_goes_before_the_panel`
- the one where a swipe on Android begins on the closed right panel's strip → it brings the panel out like any other, and a tap on the strip still opens it  
  `Test: crates/sqyre-ui/src/layout/swipe.rs::a_swipe_may_begin_on_a_closed_panel`
- the one where the pointer rests on a closed panel's strip, moves into the panel, then leaves it → the panel slides out and stays out while the pointer is in it, then slides back to its strip, closed all the while  
  `Test: crates/sqyre-ui/src/layout/mod.rs::a_closed_panel_peeks_out_while_the_pointer_rests_on_its_strip`
- the one where the pointer rests on a closed panel's strip for less than half a second, then leaves it → the panel stays closed  
  `Test: crates/sqyre-ui/src/layout/mod.rs::a_short_rest_on_a_strip_leaves_the_panel_closed`
- the one where a panel peeks out, the pointer leaves the window, comes back into the panel, leaves the window again, and comes back beside the panel → it stays out until the pointer is back beside it, then slides back to its strip  
  `Test: crates/sqyre-ui/src/layout/mod.rs::a_peeking_panel_waits_while_the_pointer_is_out_of_the_window`
- the one where the pointer leaves the window quickly by a closed panel's side, without resting on its strip, then by the other way → after half a second the first slides the panel out, the second leaves it closed  
  `Test: crates/sqyre-ui/src/layout/mod.rs::a_pointer_leaving_by_a_panels_side_slides_it_out`
- the one where the pointer leaves the window by a closed panel's side and comes back beside it before half a second → the panel stays closed  
  `Test: crates/sqyre-ui/src/layout/mod.rs::coming_back_before_the_hover_delay_leaves_the_panel_closed`
- the one where a panel peeks out, is clicked in, and the pointer leaves it, then the middle is clicked → the click opened it, it stays out, and the click beside it closes it back to its strip  
  `Test: crates/sqyre-ui/src/layout/mod.rs::a_click_in_a_peeking_panel_keeps_it_open`
- the one where an item, an action, then a variable is selected, the right panel closes, and the pointer rests on its strip → each time the panel slides out with the form of what is selected, closed all the while  
  `Test: crates/sqyre-app/src/forms/tests.rs::a_closed_panel_slides_out_with_the_form_of_what_is_selected`
- the one where an open panel closes and the pointer is on its strip, leaves it, then rests on it again → only the last slides the panel out  
  `Test: crates/sqyre-ui/src/layout/mod.rs::a_panel_closed_under_the_pointer_stays_closed_until_it_leaves`
- the one where Open panels on hover is off and the pointer rests on a strip, then clicks it → resting does nothing, and the click opens the panel  
  `Test: crates/sqyre-ui/src/layout/mod.rs::with_hover_off_a_click_on_the_strip_opens_the_panel`
- the one where a window is 400 pt wide, then 3000 pt → the right panel's strip is an icon wide, 18 pt, then a fiftieth of it, 60 pt  
  `Test: crates/sqyre-ui/src/layout/mod.rs::a_strip_is_a_fiftieth_of_the_window_and_holds_an_icon`
- the one where the closed right panel's strip shows with nothing wrong, then with an error in it, then with a warning → its picture alone, then under a red mark, then under an orange one  
  `Test: crates/sqyre-ui/src/layout/mod.rs::a_strip_shows_its_panels_picture_and_worst_mark`
- the one where windows 4000, 3000 and 800 pt wide show the left bar, and its edge is dragged → it is 60 and 45 pt wide, and in the last as wide as an icon in its highlight, 2 pt on each side and the lines at its edges, and the drag changes nothing  
  `Test: crates/sqyre-ui/src/layout/mod.rs::the_left_bar_keeps_its_width`
- the one where the macro list has farm potions and Morning 🐔 eggs as favorites and an error in Wheat, one of four macros in Crops, and Variables, then farm potions, is clicked in the left bar → the bar has the magnifier, a line, farm potions as a star, the eggs as their emoji, a line, Crops with its count and a small mark, Untagged, then the views, one under the other and none nearer than 2 pt to the line at the window's edge; the clicks show the variables and select farm potions, and open nothing  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::the_left_bar_has_the_favorites_then_the_groups`
- the one where Game has no saved icon and is tagged Farm, and macros are tagged Game, Farm and Mine → on the left bar Game and Farm have the Programs glyph, and Mine a tag  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_group_of_a_program_without_an_icon_has_the_programs_glyph`
- the one where the pointer rests on Farm's icon, which is then clicked twice and once more, moves to Mine's icon, which is clicked twice, and Farm is opened again twice, for Esc and for a click on its Barley → resting opens nothing and shows the name against the bar, as resting on Templates at its foot does, level with the icon; the clicks open Farm's macros against the bar, close them and open them again; the pointer switches to Mine's, its first click leaves them open and the second closes them; Esc closes Farm's, and the click selects Barley and leaves them open  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_groups_icon_opens_its_macros`
- the one where the icon of Game, a program with a saved icon, is clicked with compact headers on → the submenu is headed by the name Game, without the icon  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_groups_submenu_is_headed_by_its_name`
- the one where the magnifier, then `/`, opens the macro list, and "wheat" is typed before a click beside it → the keyboard is in the search each time, and closing the list ends the search  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::the_magnifier_opens_the_list_and_its_search`
- the one where Game's icon is clicked in the Data Editor, then the magnifier, "mine" is typed and Mine's row is clicked → Game is selected by its icon, the list has the names, and the pick selects Mine, closes the list and ends the search  
  `Test: crates/sqyre-app/src/data/lists/tests.rs::programs_are_picked_by_icon_or_by_name`
- the one where a macro's name is half typed in the list and a run asks its Prompt → the list stays open under the Prompt, with what was typed  
  `Test: crates/sqyre-app/src/surfaces/tests.rs::a_name_being_typed_keeps_its_submenu`
- the one where Overlay's icon is clicked in Settings, then Logging is searched for in the list and picked → each shows its section, and the pick closes the list  
  `Test: crates/sqyre-app/src/settings/tests.rs::the_sections_icons_and_their_list_select_them`
- the one where an item with a saved image, then one without, is selected → the right strip has the image, then the Items tab's icon  
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_forms_strip_has_the_selected_items_image`
- the one where a finger lands 8 pt beside a button, on Android and elsewhere → on Android the button is pressed, elsewhere nothing is
  `Test: crates/sqyre-ui/src/test.rs::a_finger_beside_a_button_presses_it`
- the one where the right panel's edge is dragged across a wide window → the panel goes from 5 to 40 percent of it and leaves the middle as it is  
  `Test: crates/sqyre-ui/src/layout/mod.rs::the_right_panel_keeps_to_its_share_of_the_window`
- the one where the left bar and the right panel hold something wider than the window, then something narrow → both keep their width  
  `Test: crates/sqyre-ui/src/layout/mod.rs::contents_too_wide_for_a_side_panel_leave_its_width_alone`
- the one where a Prompt with three questions is shown in a narrow, a middling and a wide panel → the questions stand one below the other, each field on its own line, equally wide, against the panel's right edge and right of the question's remove button
  `Test: crates/sqyre-ui/src/test.rs::the_entries_of_a_rows_block_fill_the_panel`
- the one where every form, its lists filled, is shown in panels from 200 to 1200 wide, with its names and by icon alone → no text or pair is cut off at a panel's side or over another, no name breaks inside a word, and no two pairs are closer than one gap
  `Test: crates/sqyre-ui/src/layout/wrapping_tests.rs::every_form_wraps_inside_its_panel_at_every_width`
- the one where every Settings section, macro view and Data Editor form is shown in windows from 500 to 1900 wide, with an atlas member and a program's window title too long for their rows → the same holds, and those two are cut short before their buttons
  `Test: crates/sqyre-app/src/tests/wrapping.rs::every_page_wraps_inside_its_panels_at_every_width`
- the one where a program, an item with a variant, a point, a search area, then a mask is open → its Name's value starts and ends where the form's other values do
  `Test: crates/sqyre-app/src/tests/wrapping.rs::an_entitys_name_stands_where_its_forms_values_do`
- the one where a panel holds something three times its width, and the wheel is turned sideways over it → it scrolls sideways; something that fits does not  
  `Test: crates/sqyre-ui/src/test.rs::only_content_too_wide_for_its_panel_scrolls_sideways`
- the one where a row fills its panel, and a form fills its panel, on a display whose scale is not a whole number → neither shows a horizontal scrollbar; a row wider than the panel still does  
  `Test: crates/sqyre-ui/src/test.rs::a_fitting_panel_shows_no_horizontal_bar_at_a_fractional_scale`
- the one where a form and a row of tabs too wide for its panel are dragged with the mouse, the tabs from on a tab → each follows the mouse, and no tab opens
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_mouse_drags_a_form_and_the_tabs`
- the one where a square picture is shown fitted in its box, then zoomed past it → four sides of checkerboard one hairline wide go round the picture, then round the inside of the box, with nothing over them
  `Test: crates/sqyre-ui/src/widgets/image_view.rs::a_preview_has_a_checkered_ring_at_every_zoom`
- the one where an item's icon is shown → it has a hairline border, not the ring, and no checkerboard behind it
  `Test: crates/sqyre-ui/src/widgets/image_view.rs::an_item_icon_is_bordered_with_a_hairline`
- the one where a 32×32 icon, a 128×256 icon and a 720×540 search area picture show in a tooltip → each icon stops at a grid cell's size, keeping its proportions, and the picture keeps its larger box
  `Test: crates/sqyre-ui/src/widgets/image_view.rs::an_icons_preview_is_no_larger_than_a_grid_cell`
- the one where a place's preview has no picture of its screen yet, then has one → it has one checkered ring either way
  `Test: crates/sqyre-ui/src/widgets/coord.rs::a_place_preview_is_bordered`
- the one where a zoomed preview is dragged with the left button, the middle one, then the right one → it follows the first two alike and stays put for the third
  `Test: crates/sqyre-ui/src/widgets/image_view.rs::a_zoomed_preview_is_dragged_with_the_left_or_middle_button`
- the one where a bounded editor stands in an auto-sized window or modal → its width settles instead of drifting frame after frame
  `Test: crates/sqyre-ui/src/widgets/text_edit.rs::bounded_editors_settle_in_auto_sized_containers`

- the one where a box of several lines holds nothing, a word or 500 words, in 300 pt and in 1500 pt → it is as wide as its room each time, and only with line wrapping on is the long line broken
  `Test: crates/sqyre-ui/src/widgets/multiline.rs::a_box_of_several_lines_is_as_wide_as_its_container`
- the one where line wrapping is off and a line is typed on past the edge of a box, in a page and filling one → the box alone gets a sideways scrollbar, in view, and the text cursor stays in view; a short text, and any text with line wrapping on, has none
  `Test: crates/sqyre-ui/src/test.rs::a_box_scrolls_sideways_to_what_is_typed`
- the one where a box of several lines with a long line stands in a popup or a window → it keeps one size, inside the window
  `Test: crates/sqyre-ui/src/test.rs::a_box_of_several_lines_settles_in_a_popup_and_a_window`
- the one where the YAML builder shows a text of 300 lines, one of them long → the box is as wide as the page and Save is in view; with line wrapping off one sideways scrollbar stands at the box's foot, and goes once every line fits
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::the_yaml_fills_the_page_and_long_lines_wrap_or_scroll`
- the one where the box that fills the page is typed in over a phone's keyboard, held upright and sideways → its text cursor is in view
  `Test: crates/sqyre-ui/src/shell.rs::a_box_that_fills_the_page_shows_what_is_typed_over_a_keyboard`

## Out of scope

- Which surfaces exist and how they close (see [surfaces.md](surfaces.md))
- A filter opening Advanced when it matches a setting (see [lists.md](lists.md))
