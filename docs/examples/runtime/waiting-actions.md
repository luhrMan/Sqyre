# Waiting actions: Wait and Prompt

## Story

A run can pause until time passes, until a continue chord, or until the user answers a Prompt; answers land in variables, and Stop or Cancel always ends the wait.

## Rules

### Every wait

- Every blocking wait (timed Wait, continue-key Wait, Prompt, detection waits) returns promptly when the run is stopped. Cancelling a Prompt stops the run.

### Detection waits

- An Image Search, OCR or Find Pixel that waits or repeats looks for up to its **Wait seconds**; with none set it has no time limit and waits until found (or gone) or stopped, and 0 seconds looks once.
- It pauses its **Interval** between looks: a whole number of milliseconds from 1, or, unset, the platform's own (500 ms on Android).
- A repeat makes at most its **Max iterations** passes, a whole number from 1; unset, it makes up to the run's loop limit, the same limit an empty Loop count runs to (100,000 unless changed in settings).
- On Android, how close together a run's looks can be decides how it sees the screen. When every wait or repeat pauses at least 333 ms, it takes screenshots and asks nothing; when any pauses less, it records the screen from its first look and asks for that permission. The macros it runs count, actions that are off do not. Android 10 has no such screenshots, so there every run that looks records. While a recording is already up, every look uses it. There is no setting for this.
- No time, interval or limit is a stand-in 0: a saved 0 interval or limit is refused.

### Wait

- Wait has two modes: **Timed** (sleep **Time** ms) and **Continue key** (**Message**, **Continue keys**). The other mode's fields are unused ([action-tree.md](../ui/action-tree.md)); Continue key requires a chord.
- Blank Wait seeds Timed with the default duration.
- On Android, which has no keys to press, the Continue button on the screen ends a Continue-key Wait ([overlay-buttons.md](overlay-buttons.md)).

### Prompt

- Prompt is its own action in the Wait category. It opens one dialog in the main window with a section per question: a text field, or a button that shows the answer and opens the searchable picker of its kind ([lists.md](../ui/lists.md)), as a field of a form does.
- A search area's cell grid ([data-editor-forms.md](../ui/data-editor-forms.md#search-area-cells)) stands under its button once an area is picked. Picking the same area again keeps the cells. The picker of items stays open for several, and those picked show as icons under its button, and the menu of one (right-click or Shift+F10) removes it, as in a form.
- A question can have a preset of its kind: **Preset text**, **Preset point**, **Preset search area** with or without cells, **Preset items**, or **Preset program** and **Preset atlas**. It is the answer from the start, to keep or change. A preset's variables are read when the Prompt is reached; outside a text, a variable is the whole reference, as in any other action. A preset that names nothing there is leaves the answer empty.
- **Search area on desktop** asks for a search area too, but its cells are picked on the desktop itself ([recording-input.md](../ui/recording-input.md)): at once for a preset area, one question after the other, else when the area is chosen in the dialog. Esc ends the pick; then the run goes on as after Confirm when every question has its answer, else the dialog comes to the front for the rest. An area that is not on the desktop now is not picked there, and its dialog shows.
- For such a pick the window stays out of the way: a preset area does not bring it to the front, and a window that has the keyboard hides until the pick ends, whatever **hide during recording** says. On Android, which cannot pick over other apps, the question is asked as a Search area.
- A picker open over the dialog has the keys: Enter picks and confirms nothing, and Esc or a click outside closes the picker alone. Questions with the same words each have their own.
- When a run reaches a Prompt, but for a pick on the desktop, Sqyre's window comes to the front, whether it was hidden in the tray, minimized or behind another.
- After Confirm, the window that was in front when the Prompt was reached comes back, and the next action waits until it is there, as after a Focus Window ([window-focus.md](window-focus.md)). One that cannot come back (closed, or the desktop refuses) is logged and the run goes on. Cancel brings nothing back.
- The dialog is as tall as its questions. Past half the window they scroll together, with Confirm and Cancel in view below them.
- Confirm is disabled until every question has a non-empty answer.
- Confirm writes each answer into the named variable, creating it if undeclared (as Set Variable does). Cancel writes nothing.
- Every answer is one string: catalog ref, cell-suffixed search-area ref, newline-separated item refs, or typed text.
- Consumers expand `{var}` before resolving coordinate refs, Image Search targets (newlines split entries), and OCR targets.

## Examples

### Every wait

- the one where a run is stopped during a 10-second timed Wait, then at a continue-key Wait → each ends the run at once, without an error, and the actions after it do not run  
  `Test: crates/sqyre-executor/src/run/tests.rs::a_stop_during_a_timed_wait_ends_the_run_without_an_error`  
  `Test: crates/sqyre-executor/src/run/tests.rs::a_stop_during_a_continue_key_wait_ends_the_run`
- the one where a Prompt is answered, then cancelled → the answer is in its variable (and not in the log), then the run stops  
  `Test: crates/sqyre-executor/src/run/tests.rs::a_prompt_writes_its_answers_and_cancel_stops_the_run`
- the one where a run reaches a Prompt → its questions paint on the prompt surface over the catalog the run launched with, and Confirm hands the typed answers to the waiting run  
  `Test: crates/sqyre-app/src/run/tests.rs::a_prompt_answer_reaches_the_waiting_run`

### Detection waits

- the one where a Wait Until Found has no seconds, then 0.5, then 0 → it waits with no time limit, then for half a second, then looks once  
  `Test: crates/sqyre-domain/src/action/model.rs::a_wait_without_seconds_has_no_time_limit_and_zero_looks_once`
- the one where a Repeat Until Found has no max iterations, then 3 → it runs to the run's loop limit of 100,000, then 3 times  
  `Test: crates/sqyre-domain/src/action/model.rs::a_repeat_without_a_cap_runs_to_the_loop_limit`
- the one where run options name a loop limit, Run Macro depth, close-match distance or log image edge of 0 → they do not load  
  `Test: crates/sqyre-domain/src/run_options.rs::zero_is_never_read_as_a_limit`
- the one where a Find Pixel waits with no seconds for a target that shows on the 31st look, then waits 0 seconds → it looks past any limit until found, then looks once and never sleeps  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_wait_without_seconds_has_no_limit_and_zero_seconds_looks_once`
- the one where a wait sets a 30 ms interval, then none → it pauses 30 ms between looks, then the platform's own  
  `Test: crates/sqyre-executor/src/detect/tests.rs::the_pause_between_looks_is_the_actions_else_the_platforms`
- the one where a detection sets no Interval → it pauses 500 ms on Android, 100 ms elsewhere  
  `Test: crates/sqyre-app/src/services.rs::an_unset_detection_interval_uses_the_platforms_own_pause`
- the one where a macro repeats a look every 400 ms and every 200 ms, or runs one that repeats every 50 ms → before it starts, its closest looks are known to be 200 ms apart, or 50; a repeat that is off does not count, and a macro that looks once has none  
  `Test: crates/sqyre-executor/src/run/tests.rs::a_run_says_how_close_together_its_looks_can_be`
- the one where a wait of 0.2 seconds has no Interval → its looks are 200 ms apart, not the platform's 500  
  `Test: crates/sqyre-domain/src/action/model.rs::the_gap_between_looks_is_the_interval_or_a_shorter_time_limit`
- the one where a run on Android looks once, or every 333 ms, then every 332 ms → screenshots keep up with the first two; the last records  
  `Test: crates/sqyre-android/src/screenshot.rs::screenshots_keep_up_with_looks_a_third_of_a_second_apart`
- the one where a Repeat Until Found never finds, with max iterations 3, then none under a loop limit of 4 → it looks 3 times, then 4  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_repeat_makes_at_most_its_max_iterations_else_the_loop_limit`
- the one where a Find Pixel waits with no time limit and the run is stopped on its third pause → the run ends at once, after three looks, without an error  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_stop_ends_a_detection_wait_promptly`
- the one where a detection saves an interval or max-iterations of 0 → it does not load; the same keys at 5 do
  `Test: crates/sqyre-serialize/tests/actions.rs::a_saved_zero_interval_or_max_iterations_does_not_load`

### Wait

- the one where a Continue-key Wait holds no chord → validation requires its continue key, the other mode's fields standing unused
  `Test: crates/sqyre-validate/src/lib.rs::validate_action_continue_key_wait_requires_continue_key`
- the one where a blank Wait is made → it seeds as Timed with the default duration
  `Test: crates/sqyre-domain/src/action/model.rs::omitted_wait_time_defaults_to_one_second`

- the one where Android continue is requested while a Continue-key Wait waits → the wait ends at once
  `Test: crates/sqyre-app/src/android/mod.rs::continue_reaches_a_waiting_run`

### Prompt answers

- the one where a consumer's setting holds a variable of item lines → the variable expands first, newline-split, before the search resolves its targets
  `Test: crates/sqyre-executor/src/text/tests.rs::item_targets_read_a_variable_line_by_line`
- the one where a Move's point is one variable holding Game~Spot → the variable is read as the reference and the point resolves live
  `Test: crates/sqyre-executor/src/coords/tests.rs::a_position_that_reads_a_variable_is_already_live`
- the one where an OCR target is one variable holding gold → the variable expands before the search looks for it
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_target_variable_expands_before_the_search`
- the one where the prompt's variable already holds a value and the prompt is cancelled → it still holds that value
  `Test: crates/sqyre-executor/src/run/tests.rs::a_cancelled_prompt_writes_nothing`
- the one where a Prompt asks point, search-area, item and atlas questions over Game → each is picked from its searchable popup by typing and Enter, and Close, Grid with its one cell, Gem and Sword, and Grid answer "Game~Close", "Game~Grid@1,1-1,1", the two item references joined by a newline, and "Game~Grid"
  `Test: crates/sqyre-app/src/run/tests.rs::prompt_pickers_answer_every_kind`
- the one where every question is answered and a picker is open → Enter, Esc and clicks beside it, in the dialog or not, close only the picker; the next Esc cancels the Prompt
  `Test: crates/sqyre-app/src/run/tests.rs::a_prompts_open_picker_has_the_keys_and_the_click_outside`
- the one where two questions are both labelled Where → one picker opens at a time, and each keeps its own answer
  `Test: crates/sqyre-app/src/run/tests.rs::questions_with_the_same_label_have_a_picker_each`
- the one where the pointer is on the point Far in a Prompt's picker → its tooltip pictures the place, and nothing is marked on the desktop while the macro runs
  `Test: crates/sqyre-app/src/run/tests.rs::a_prompts_options_show_their_place`
- the one where a search-area question's cells are picked on the desktop, over a 3×4 Grid → the answer holds them once Esc ends the pick, the Prompt is still open, and Confirm hands it over
  `Test: crates/sqyre-app/src/run/tests.rs::a_prompts_cells_are_picked_on_the_desktop`
- the one where a run reaches a Prompt while Sqyre is hidden in the tray, then another while it is behind a window → the window shows and is asked to the front, each time
  `Test: crates/sqyre-app/src/surfaces/tests.rs::a_run_prompt_brings_the_window_to_the_front`
- the one where a Prompt is reached with the game in front, and is confirmed, then cancelled → the game is in front again before the next action; cancelled, Sqyre stays in front
  `Test: crates/sqyre-executor/src/run/tests.rs::an_answered_prompt_returns_to_the_window_before_it`
- the one where the game's window is closed meanwhile, or the desktop refuses → the Prompt's log says so and the run goes on; a stop meanwhile ends the run
  `Test: crates/sqyre-executor/src/run/tests.rs::a_window_that_does_not_return_is_logged_and_the_run_goes_on`
- the one where a Prompt asks four questions, then forty → the dialog keeps its height while it is open, and Confirm stays in the window
  `Test: crates/sqyre-app/src/run/tests.rs::a_prompt_keeps_its_size_and_its_buttons_in_view`
- the one where a text question is preset to ten, a point to one that is gone, and a search area to Game~Grid → the answers start as ten, empty, and Game~Grid with its cell grid open  
  `Test: crates/sqyre-app/src/run/tests.rs::a_preset_fills_its_answer`
- the one where a question of each kind holds a preset of every kind → only its own kind's is shown and answers  
  `Test: crates/sqyre-domain/tests/derive_fields.rs::a_prompt_question_has_the_preset_of_its_kind`
- the one where a preset is {last}, which holds Game~Grid@1,1-1,1, then {gone}, which nothing set, then Game~{last} → the answer starts as Game~Grid@1,1-1,1, then empty, then empty  
  `Test: crates/sqyre-executor/src/run/tests.rs::a_presets_variables_are_read_when_asked`
- the one where two questions ask for a Search area on desktop, both preset to Game~Grid → each is picked in turn with the window hidden, and the second Esc hands both answers to the run without Confirm  
  `Test: crates/sqyre-app/src/run/tests.rs::a_preset_area_on_the_desktop_is_picked_without_the_dialog`
- the one where such a pick opens while the window is behind another, then while it has the keyboard → it stays as it is, then hides  
  `Test: crates/sqyre-app/src/run/tests.rs::a_window_behind_stays_there_for_a_pick_on_the_desktop`
- the one where a Search area on desktop without a preset is asked with a text → choosing Grid in the dialog hides the window and opens the pick, and Esc brings the dialog back for the text  
  `Test: crates/sqyre-app/src/run/tests.rs::an_area_chosen_in_the_dialog_is_picked_on_the_desktop`
- the one where the run is stopped while its Prompt's cells are picked → the pick ends and hotkeys resume
  `Test: crates/sqyre-app/src/run/tests.rs::a_stopped_run_ends_its_prompts_pick`
- the one where Confirm is clicked while any answer is still empty → nothing is handed back and the dialog stays; once every question has its pick, Confirm hands the answers over
  `Test: crates/sqyre-app/src/run/tests.rs::prompt_pickers_answer_every_kind`

## Out of scope

- Editor form for authoring Prompt questions
- Overlay-side pickers (`sqyre-overlay` cannot reuse app pickers)
- Navigate Select chord navigation (it expands atlas input itself)
