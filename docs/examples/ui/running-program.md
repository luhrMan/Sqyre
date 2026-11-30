# Running program binding

## Story

The program form identifies a bound app with one icon, and the folder opens that process path in the platform file manager.

## Rules

- The running-program row has one leading icon. A loaded process icon is that icon; otherwise it is the window glyph. Clicking it opens the window picker.
- The folder glyph is shown only when a process path is set. Its tooltip is that path.
- Clicking the folder opens the file manager at the tooltip path. A directory opens itself. A file opens the folder that contains it; Windows Explorer selects the file.
- On Android the tooltip path is the app package. The folder opens that package's system App info screen.

## Examples

- the one where no process icon is loaded → a single window glyph is the picker, and there is no folder  
  `Test: crates/sqyre-app/src/data_editor/forms/programs.rs::unbound_row_has_one_window_glyph`
- the one where a process icon is loaded → that icon replaces the window glyph, and the folder is present  
  `Test: crates/sqyre-app/src/data_editor/forms/programs.rs::process_icon_replaces_the_window_glyph`
- the one where the folder is clicked → the row asks to open the path shown in its tooltip  
  `Test: crates/sqyre-app/src/data_editor/forms/programs.rs::folder_click_reveals_the_tooltip_path`
- the one where the window glyph is clicked → the row asks to pick a window  
  `Test: crates/sqyre-app/src/data_editor/forms/programs.rs::window_glyph_click_picks_a_window`
- the one where the path is a file → Linux opens the parent directory and Windows selects the file  
  `Test: crates/sqyre-persist/src/settings/paths.rs::file_manager_directory_opens_a_directory_and_a_files_parent`  
  `Test: crates/sqyre-persist/src/settings/paths.rs::explorer_selects_a_file_and_opens_a_directory`

## Questions

_(none)_

## Out of scope

- Launching the executable itself
- Choosing a different path than the one stored on the program
