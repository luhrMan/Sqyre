# Window focus: which window a binding means

## Story

A Focus Window action, or a program bound to an app, names a window by its app and title. Sqyre finds the open window it means the same way on X11, Wayland and Windows.

## Rules

- A binding is the app's process path and, optionally, a window title. One rule decides whether an open window is the binding's, on every OS. The OS code only lists windows, reports the focused one and activates one it listed.
- The process matches by its full path ignoring case.
- Otherwise it matches by the executable's file name, ignoring case and whichever separator the path uses, so a game copied to another folder or drive still matches.
- A window whose path the OS cannot read (another sandbox) matches by its process name.
- `wine-preloader` and `wine64-preloader` are one process, since Proton reports either for one game.
- When the picker stored the window's title as the process key (it could not read a path), the title matches as the process.
- A binding with a title matches only a window with exactly that title (trimmed). A binding with no title matches any window of the app, and a binding with no app matches any app.
- Focusing a binding activates the first open window that matches. When none does, the action fails, names the binding, and activates nothing.
- After a Focus Window, to a binding or back to the previous window, the next action waits until that window is in front, however long that takes; after a second the action's log says it is waiting. A stop ends the wait. So does a window that can no longer get there (closed, or its title changed), or a desktop that does not tell what is in front: that is logged and the run goes on.
- A window that closes while Sqyre is reading the open windows is left out. Sqyre keeps running.

## Examples

- the one where a binding is `/OPT/demo/bin/demogame` and the window's app is `/opt/demo/bin/DemoGame` → it matches; `/opt/other/OtherApp` does not  
  `Test: crates/sqyre-ports/src/window_binding/tests.rs::a_process_matches_by_its_path_ignoring_case`
- the one where a binding is `D:\Copy\Game.exe` and the window's app is `C:\Games\Demo\Game.exe` → it matches by the file name, as `/elsewhere/demogame` matches `/opt/demo/bin/DemoGame`  
  `Test: crates/sqyre-ports/src/window_binding/tests.rs::a_process_matches_by_its_executable_name_on_every_os`
- the one where a sandboxed window has no path, only the process name `DemoGame` → a binding `demogame` or `/opt/demo/bin/DemoGame` matches it  
  `Test: crates/sqyre-ports/src/window_binding/tests.rs::a_window_without_a_path_matches_by_its_process_name`
- the one where a game bound under `wine64-preloader` runs as `wine-preloader` → it matches  
  `Test: crates/sqyre-ports/src/window_binding/tests.rs::the_wine_preloaders_are_one_process`
- the one where a Flatpak picker stored `demo game` as the app of the window titled `Demo Game` → it matches  
  `Test: crates/sqyre-ports/src/window_binding/tests.rs::a_title_stored_as_the_process_key_matches_the_title`
- the one where a binding names title `Lobby` and the app's windows are `Lobby` and `Match` → only `Lobby` matches; `lobby` matches neither; no title matches both  
  `Test: crates/sqyre-ports/src/window_binding/tests.rs::a_title_must_match_exactly_when_the_binding_has_one`
- the one where two windows match → the first listed is focused  
  `Test: crates/sqyre-ports/src/window_binding/tests.rs::pick_takes_the_first_window_that_matches`
- the one where no open window matches → the focus fails naming `"Menu" of "/opt/game"`, and nothing is activated  
  `Test: crates/sqyre-ports/src/window_binding/tests.rs::focus_lists_picks_and_activates`
- the one where the window a Focus Window names, or goes back to, comes to the front four seconds later, or is closed first → the next action runs once it is there, or once it is gone, with the action's log saying so; a stop meanwhile ends the run  
  `Test: crates/sqyre-executor/src/run/tests.rs::a_focused_window_is_in_front_before_the_next_action`
- the one where an X11 window closes before Sqyre reads its title → it has no title, and the next request still works  
  `Test: crates/sqyre-capture/src/linux/x11/errors.rs::reading_a_closed_window_is_not_fatal`

## Out of scope

- Focus Window's fields and the window picker: [ui/action-tree.md](../ui/action-tree.md)
- The program form's app binding: [ui/data-editor-forms.md](../ui/data-editor-forms.md)
