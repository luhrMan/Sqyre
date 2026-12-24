# Fields: every field edits, checks, saves and shows one way

## Story

Every form in Sqyre (an action, a macro, a program entity, a setting) is built from its type's fields, so a field of one kind edits, checks, saves and shows the same way wherever it is, and a rule about fields holds for all of them at once.

## Rules

### Editing

- A choice holds one of its listed values, shown by its label. In a macro or program file, any other value does not load, and its load error names the field and the values it allows ([entities.md](entities.md)); nothing falls back to a default. A setting holding any other value is kept as written and its row says why instead ([settings-preferences.md](settings-preferences.md)).
- A field naming a program, or a reference into a program, leads its editor and its picker's options with that program's saved icon when it has one, and an item reference with the item's own icon, or the named variant's ([lists.md](lists.md)).
- A number shows its value with its unit, to type or drag, then the brand S split into its two strokes in the accent colour: the upper increases the value and the lower decreases it. Typing, dragging and stepping stay in the field's range; a stored value outside it shows as it is until edited.
- A field that holds tags is an entry box followed by one pill for each tag ([layout.md](layout.md)), wrapping when the row is full. Enter, a comma or leaving the box adds what was typed, and Enter keeps the box ready for the next tag. A tag may hold spaces; a blank one, or one already in the field, is not added. Clicking a pill removes its tag.

### Alignment

- Every field is one bordered pair led by that field's icon; the field's name is the icon's accessible name and tooltip, and the problem mark sits on the icon ([layout.md](layout.md)). Trailing icon buttons stay inside the same pair.
- A keys field leads its row with that field's icon, then each key as its own pair, then the field's add picker and record. A key's pair holds its name as plain text, not an entry box, and its remove, and is only as wide as those two. Those pairs, the picker and the record sit on one row and wrap as whole pairs when the row is full; every pair on a row shares one vertical centre ([layout.md](layout.md)).
- An items field leads its stack with that field's icon, then stacks each item as its own pair with that item's remove, then the field's add picker; each pair shares one vertical centre with its remove ([layout.md](layout.md)).

### Checks

- A check names the thing and the field as the form labels them ("Mouse Move: set Point", "Image Search: Blur must be between 0 and 99"); a field in a row names the row ("Prompt: set Variable in Questions 1").
- A required field that is empty is reported as "set", "record" (keys) or "add" (rows). An empty reference (a point, search area, cell range or macro) can be saved: it is reported, and the macro won't run until it is set. Any other required field refuses saving.

### Saving

- A form's Save and Revert are available exactly while what it holds differs from what is saved, whichever part differs: an action's Disabled and Else count as its fields do.
- A field is left out of the saved file only while it holds its default; any other value, an emptied one included, is saved as it is and reloads the same.
- An output variable left empty writes nothing when its action runs.

### Pills and tips

- A row's pills and its tooltip show its fields as the form labels them, in the form's order: a choice by its label ("Right", "Tap"), a checked box by its own label ("Append"), a number with its unit ("250 ms", "12%").
- An empty field the thing needs shows "Not set"; an unset point, search area or cell range shows "(unset)" instead; other empty fields are left out.

### Variables in fields

- Every field that takes a value takes `{variable}` references the same way: typing an unfinished `{…` opens suggestions of the known variables, picking one replaces just that token, and the suggestions wrap like every list ([lists.md](lists.md)). `{` after `$`, and `{{`, open nothing. The AI and YAML builders complete `@` the same way.
- A reference to a variable the macro does not know is a warning, shown on the field and in its tooltip; it never stops a save.
- A point, search-area or cells field holds a reference ([entities.md](entities.md#references)) or exactly one `{variable}` whose value is read as a reference when the macro runs; a variable inside other text (`Game~{name}`) is not accepted.
- Variable names compare as names do ([entities.md](entities.md#names)): `{count}`, `{COUNT}` and `{ Count }` are one variable, and a name Sqyre sets while running is reserved in any case.
- Pills that show a value holding references draw each reference as a chip, with the unknown-variable warning colour where it applies.

## Examples

- the one where an Image Search's Blur is stepped → the S's upper stroke stands right above its lower one, the upper adds 1 and the lower takes it back
  `Test: crates/sqyre-ui/src/test.rs::a_number_entry_steps_by_the_split_s`
- the one where "+Big Farm" is typed into a tags field twice, each ended by a comma, then "-raid night" and the field is left → it shows two pills, and clicking the first leaves only "-raid night"; macro and item tags, tag priority and tag filters all do so
  `Test: crates/sqyre-ui/src/test.rs::every_tags_field_takes_several_tags_as_pills`
- the one where "Big Farm" and "raid" are typed into a program's tags, each followed by Enter → the program holds both tags
  `Test: crates/sqyre-app/src/data/draft/tests.rs::enter_adds_each_of_a_programs_tags`
- the one where a variable is set as "Straße", then as " STRASSE ", then read and deleted as "strasse" → it is one variable, keeping its first spelling; "Count" and "COUNT" are one known name  
  `Test: crates/sqyre-domain/src/variables.rs::a_variable_is_one_name_per_key`
- the one where a variable is declared "ROWCOUNT" or "Monitor2WIDTH" → it is a reserved name; "monitorxwidth" is not  
  `Test: crates/sqyre-domain/src/variables.rs::builtin_names_are_reserved_in_any_case`
- the one where a point is "{Target}" or a For Each Cell's cells are "{Area}" → each is a variable, and validation accepts it before the variable has a value  
  `Test: crates/sqyre-domain/src/coord_ref.rs::references_parse_once_into_their_parts`  
  `Test: crates/sqyre-validate/src/lib.rs::for_each_cell_takes_its_cells_from_a_variable`
- the one where a saved choice holds a value its list does not offer → the file does not load, and the load error names the field and the values it allows, with nothing falling back to a default
  `Test: crates/sqyre-serialize/src/wire_check.rs::reports_each_problem_at_its_path`
- the one where settings hold unknown choices and out-of-range numbers → they load as written, their rows are marked unusable, and saving another change writes them back unchanged
  `Test: crates/sqyre-persist/src/settings/mod.rs::unusable_values_load_as_written_mark_their_rows_and_save_back_unchanged`
- the one where a Mouse Move has no point, or an Image Search's Blur is out of range → the check names the thing and the field as the form labels them ("Mouse Move: set Point", "Image Search: Blur must be between 0 and 99")
  `Test: crates/sqyre-validate/src/message_snapshot.rs::message_snapshot_matches`
- the one where a required field is empty → it is reported as "set", "record" or "add" by its kind, an empty reference can still save but the macro will not run, and any other required field refuses saving
  `Test: crates/sqyre-validate/src/message_snapshot.rs::message_snapshot_matches`
- the one where a field is emptied after holding a value → only the default writes nothing; the emptied value saves as it is and reloads the same
  `Test: crates/sqyre-domain/tests/wire_defaults.rs::every_default_writes_only_the_keys_without_one`
- the one where an action's Disabled is checked, unchecked, then checked and saved, and Add else is checked and saved → the form is dirty, clean, then dirty until Save; each save lands
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::an_actions_flags_make_its_form_dirty_and_save`
- the one where an action's output variable is left empty → running the action writes no variable
  `Test: crates/sqyre-executor/src/text/tests.rs::an_empty_output_writes_nothing`
- the one where a field references a variable the macro does not know → the field warns and shows its mark, saving still lands, and fixing the text clears the warning
  `Test: crates/sqyre-app/src/macros/variables/tests.rs::unknown_variable_warnings_show_on_the_field_and_never_block_save`
  `Test: crates/sqyre-validate/src/lib.rs::action_warnings_name_unknown_variables_at_their_fields`
- the one where a blank Move stands in the tree → its row pills "(unset)" for its Point and hovering it tips "Point: (unset)"; a blank Image Search tips its Wait mode line and Blur with no Blur pill
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::tree_rows_carry_field_pills_and_tips`
- the one where a form's fields are measured across name lengths → each field pair starts at the same x, and the field's icon names the field
  `Test: crates/sqyre-ui/src/test.rs::form_rows_align_on_the_field_icon`
- the one where a macro hotkey holds Ctrl, Shift and A → the three key pairs, the add picker and Record sit on one row, the pairs sharing one vertical centre
  `Test: crates/sqyre-ui/src/test.rs::hotkey_keys_share_one_centre`
- the one where a macro hotkey holds Ctrl, Shift and A → each key is plain text with no entry box, its remove stands right after it, and A's pair is narrower than Shift's
  `Test: crates/sqyre-ui/src/test.rs::a_hotkeys_keys_are_text_as_wide_as_their_names`
- the one where a Wait stands in Continue Key mode with no chord → the empty needed field's tip line reads "Not set"
  `Test: crates/sqyre-app/src/view/summary/tests.rs::summaries_join_clauses_and_name_empty_needed_fields`
- the one where Bag has Gold and Original icons → Bag's option, palette jump and Image Search row lead with Original, and a row naming `Game~Bag~Gold` leads with Gold
  `Test: crates/sqyre-app/src/data/lists/tests.rs::an_items_own_icon_leads_its_option_jump_and_target_row`
- the one where Game has a saved icon → the program option and the option of an item in Game with no icon of its own carry that icon, and Game's palette jump carries it too
  `Test: crates/sqyre-app/src/data/lists/tests.rs::palette_and_ref_options_carry_the_saved_program_icon`
- the one where a field ends in an unfinished `{sco` and a known variable is `score` → the suggestion hangs below the editor, and picking it leaves `plus {score}` with just the token replaced; in the YAML builder an unfinished `@sco` completes the same way to `@score`
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::brace_completion_replaces_just_the_token`
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::at_completion_in_the_yaml_builder_replaces_just_the_token`
- the one where a field ends in a dollar brace or a double brace → no suggestion opens
  `Test: crates/sqyre-ui/src/widgets/combo.rs::unfinished_tokens_open_and_close_by_the_rules`
- the one where a Set row's pill reads "{score} + {missing}" with score declared → score chips as a known reference and missing in the warning colour, the pill's own text unchanged
  `Test: crates/sqyre-ui/src/widgets/pill.rs::pill_runs_split_references_and_mark_the_unknown`
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::tree_pills_with_variable_references_paint_as_chips`

## Out of scope

- How each action type behaves (see [action-tree.md](action-tree.md))
- Free text editors with no fields: the YAML builder's document
