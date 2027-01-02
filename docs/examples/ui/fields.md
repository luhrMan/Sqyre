# Fields: every field edits, checks, saves and shows one way

## Story

Every form in Sqyre (an action, a macro, a program entity, a setting) is built from its type's fields, so a field of one kind edits, checks, saves and shows the same way wherever it is, and a rule about fields holds for all of them at once.

## Rules

### Editing

- A choice holds one of its listed values, shown by its label. A choice of an icon variant shows that variant's icon, with its name in the tooltip. In a macro or program file, any other value does not load, and its load error names the field and the values it allows ([entities.md](entities.md)); nothing falls back to a default. A setting holding any other value is kept as written and its row says why instead ([settings-preferences.md](settings-preferences.md)).
- A field that names one thing (a program, macro, mask, atlas, point, search area or mouse path) is a picker: clicking anywhere in its value opens it ([lists.md](lists.md#filter)), and nothing is typed in the field. Its first option, **Not set**, empties the field; while a search is typed it shows only when nothing else matches. The picker of a point, a search area or a mouse path has the macro's own variables too, under the heading Variables, the same ones an items field's picker has. A name that is not there, or a variable the macro does not know, shows in the field until another is picked. A name too long for the field is cut short ([surfaces.md](surfaces.md)).
- A field naming a program, or a reference into a program, leads its value with that program's saved icon when it has one (in a search area's field that icon is the button of its cells, [data-editor-forms.md](data-editor-forms.md#search-area-cells)). A program, item or icon variant in a picker is only its icon, and so is the closed button of a picker that chooses one; the name is the tooltip ([lists.md](lists.md)).
- A number shows its value with its unit, to type or drag, then the brand S split into its two strokes in the accent colour: the upper increases the value and the lower decreases it. Typing, dragging and stepping stay in the field's range; a stored value outside it shows as it is until edited.
- A field that takes a number or an expression (a point's X and Y, a search area's edges, a wait's time, a row range) is that number entry while it holds a number, and a text box with `{variable}` completion while it holds anything else or nothing. The button after it switches: on a number it opens the known variables and "Type an expression", which empties the box; on text it puts back the number the field held before, or 0. Typing a plain number into the text box makes it a number again.
- A colour is typed or picked, wherever it is a field. Its button is a swatch of the colour it holds, or a palette while it holds none (empty, a variable, or text that is no colour), and opens a colour picker over the form, which stays open while colours are tried and writes each into the field. Opening it changes nothing. Picking replaces a variable, and turns on a colour that was off. Where a colour can be sampled off the screen (Find Pixel's), the picker has a dropper at its top right, which closes it and starts the sample ([recording-input.md](recording-input.md)); nothing beside the field does.
- A field that holds tags is an entry box, then one pill for each tag on the lines under it ([layout.md](layout.md)), wrapping when a line is full. Enter, a comma or leaving the box adds what was typed, and Enter keeps the box ready for the next tag. A tag may hold spaces; a blank one, or one already in the field, is not added. Clicking a pill removes its tag.
- A tag filter field is the same, but its pills say what they do: green with a `+` for a tag it includes, red with a `−` for one it excludes. Clicking a pill turns one into the other; its menu (right-click or Shift+F10) does too, or removes it. A tag is filtered on once: typing it again with the other sign changes its pill. While a tag is typed, the tags items have are offered below the box.
- A field that holds rows (an If's or a Loop's clauses, a Set's assignments, a For Each Row's sources, a Prompt's questions) shows each row after its own remove button, and a green + under the last row, or under the field's name while there are none. The + adds an empty row at the end.

### Alignment

- Every field is its icon and name, then one bordered pair around its value, against the form's right edge and as wide as every other; which fields show their icon alone, and how the names line up, is in [layout.md](layout.md). The problem mark stands after the pair. Trailing icon buttons stay inside the same pair.
- An entry box that adds to a list suggests what it could add as it is typed in, but nothing the list holds already: a macro's or a program's tags those that macros have, an item's tags and a tag priority those that items have.
- A keys field leads its row with that field's icon and name, then each key as its own pair, then the field's add picker. A key's pair holds its name as plain text, not an entry box, and its remove, and is only as wide as those two. Those pairs and the picker sit on one row and wrap as whole pairs when the row is full; every pair on a row shares one vertical centre ([layout.md](layout.md)).
- The picker of a field that holds a key or keys has the red record circle at its top right, where another picker has its **+** ([lists.md](lists.md)). It closes the picker and records ([recording-input.md](recording-input.md)); nothing beside the field does. The panic key's setting keeps its Record key button, as it has no picker until that is pressed.
- An items field leads with that field's icon and name, then the field's picker, the one way to add to it. Nothing is typed there; a reference that names no item, or a variable the macro no longer knows, stays until it is dropped. Under the picker, and under its name, its items show only as icons, in cells of the item grid ([lists.md](lists.md)) as wide as the form; a variable, or a reference no item answers, is a chip after them. The menu of an icon or a chip (right-click or Shift+F10) removes it from the field; clicking one does nothing. An icon's tooltip names the item. An Image Search groups them ([action-tree.md](action-tree.md)). The picker is a grid of icon cells ([lists.md](lists.md)), those of the picked items selected; clicking a cell picks its item, or drops it when it was picked, and the grid stays open. Below the items, under the heading Variables, stand the macro's own variables, those it declares and those its actions write, but neither what is always a number (a place found, a row, a column, a length) nor what Sqyre sets while it runs (`{Cols}`, `{monitor1Width}`), all of which `{` completion offers elsewhere; a variable of the macro's own with such a name is there. Each is a row reading `{name}`, picked, dropped and lit as an item is; with none there is no such section, and one of Sqyre's that the field already holds stays a chip like any other. A run's Prompt that asks for items offers no variables.

### Checks

- A check names the thing and the field as the form labels them ("Mouse Move: set Point", "Image Search: Blur must be between 0 and 99"); a field in a row names the row ("Prompt: set Variable in Questions 1").
- A required field that is empty is reported as "set", "record" (keys) or "add" (rows). An empty reference (a point, search area, cell range or macro) can be saved: it is reported, and the macro won't run until it is set. Any other required field refuses saving.

### Saving

- A form's Save is available exactly while what it holds differs from what is saved, whichever part differs: an action's Disabled and Else count as its fields do.
- A form holds unsaved edits only while it shows. Whatever hides it (selecting something else, another page, view or tab, closing its popup or its panel) asks first ([surfaces.md](surfaces.md#prompts)): **Save** saves them and goes on, **Discard** drops them and any problem they had and goes on, **Cancel** stays with them. A save that does not land stays with them too. There is no Revert. A field's picker, a recorder or a prompt over the form does not hide it, and neither does hiding Sqyre's window.
- The same question comes before anything else that would lose unsaved edits: quitting, by the tray or by closing the window; cutting what is being edited; an Undo or Redo that removes it, where Save saves and undoes nothing; picking another macro for an overlay button; saving a macro's YAML while one of its actions is edited. A delete asks already, and says which unsaved edits go with it.
- A name may hold emojis, which show in their own colours everywhere in the window once the colour emojis are installed ([settings-preferences.md](settings-preferences.md#optional-downloads)). One can be typed, pasted, or picked with the button at the end of every field for the name of an entity, a macro, an action or a picture. It opens every emoji in Unicode's groups, but for the single skin tones, under a search that finds those whose name has every word typed. Picking one puts it in place of what is selected in the field, or at the text cursor, and at the end of a field not typed in yet. The field has the keyboard again when the popup closes, and a name being typed in a row or the title is not left meanwhile.
- Spaces typed around a name stay in its field as typed; alone they are no edit, and saving drops them.
- A name typed and not yet saved with Enter is an unsaved edit, and so is changed text in the YAML builder. A name typed in a macro's row is dropped without asking by its Cancel rename and by Esc. One typed for an icon variant is asked about before another variant is selected.
- When something else changes what a form shows (Undo, a rename), a form with no unsaved edits shows the new value; one with edits keeps them and says so.
- A field is left out of the saved file only while it holds its default; any other value, an emptied one included, is saved as it is and reloads the same.
- An output variable left empty writes nothing when its action runs.

### Pills and tips

- A row's pills and its tooltip show its fields as the form labels them, in the form's order: a choice by its label ("Right", "Tap"), a checked box by its own label ("Append"), a number with its unit ("250 ms", "12%").
- An action's tooltip says what the action does, not how it is tuned. A number shows only where it is what the action does: a wait's time, a detection's seconds, a loop's count, the rows a For Each Row runs, a variable's value. Tolerance, blur, the match method, a glide's speeds and delay, and the delay between typed characters show only in the form.
- An action's tooltip groups its fields under the titles of the form's sections, in the form's order, an advanced field beside the others of its section; a section with nothing to show is left out, and fields in no section stand untitled.
- In a tooltip the colons after the names stand at one x in every section, set by the longest name, with a gap on both sides, the values are brighter than the names, and a value too long for its line goes on under its own start.
- An empty field the thing needs shows "Not set"; an unset point, search area or cell range shows "(unset)" instead; other empty fields are left out.

### Variables in fields

- Every field that takes a value takes `{variable}` references the same way: an unfinished `{…` before the text cursor opens suggestions of the known variables, picking one replaces just that token (with the `}` that closes it, if there is one) and puts the cursor after it, and the suggestions wrap like every list ([lists.md](lists.md)). `{` after `$`, and `{{`, open nothing, nor does a cursor inside a word or a finished reference. The AI and YAML builders complete `@` the same way.
- A reference to a variable the macro does not know is a warning, shown on the field and in its tooltip; it never stops a save.
- A point, search-area or cells field holds a reference ([entities.md](entities.md#references)) or exactly one `{variable}` whose value is read as a reference when the macro runs; a variable inside other text (`Game~{name}`) is not accepted.
- Variable names compare as names do ([entities.md](entities.md#names)): `{count}`, `{COUNT}` and `{ Count }` are one variable, and a name Sqyre sets while running is reserved in any case.
- A variable shows as a chip wherever a value holds one, with the unknown-variable warning colour where it applies: in a pill, a tooltip, the text box it is typed in, an items field, a Prompt's question and the runtime and built-in lists of the Variables view. A variable an action writes to is a chip in its pills and tooltip too. So is one in the YAML builder's text. The AI builder shows plain text.

### The YAML builder's text

- Its lines are numbered, each once however it is broken, with the text cursor's line brighter. Keys, quoted or many-line text, and numbers and `true`, `false` and `null` each have a colour of their own; dashes, colons and comments are weak.
- It offers what may stand at the text cursor: the keys its action, or whatever it is in, does not have yet; the action types; a choice's words; the names a reference may have; and the variables an action may write to. `{…` and `@…` offer the variables. What begins with what is typed comes first. Nothing is offered inside a word, for a whole word, or where Sqyre does not know what belongs.
- The suggestions stand at the text cursor, here and in the AI builder, and open only for typing, never for moving through the text. ↑ and ↓ move through them, Enter, Tab or a click picks one, and Esc closes them and leaves the keyboard in the text. A pick replaces just what was typed, with quotes around a name that needs them; a variable's braces are completed by the rule for fields ([above](#variables-in-fields)). After a key is picked its values are offered at once.
- Enter indents the new line to where the next key or list entry goes; on an empty list entry it leaves the list. Tab moves the line's rest, or the selected lines, one step in, and Shift+Tab moves them out.
- Save refuses what the AI import refuses, a key Sqyre does not know included. A Save that is refused marks the line that causes it: the problem mark stands in place of its number, the message in its colour after the line's text, cut short to the room there is, and the box scrolls to it. The mark's tooltip has the whole message. Editing the text takes the mark away; the next Save checks again. Nothing is checked while typing.
- A macro that does not load opens with the line that causes it marked in the same way, before anything is edited; when another macro's name is the cause, that is the name's line.
- A click on the problem anywhere else, as in the status line or on the macro's row, scrolls to that line again and puts the text cursor at its start.

## Examples

- the one where an Image Search's Blur is stepped → the S's upper stroke stands right above its lower one, the upper adds 1 and the lower takes it back
  `Test: crates/sqyre-ui/src/test.rs::a_number_entry_steps_by_the_split_s`
- the one where a point's X of 10 is stepped up, then given the variable `{target}`, then switched back, then given "{target} + 5" by Type an expression → it is 11, then `{target}` with no split S, then 11 again, then the typed text
  `Test: crates/sqyre-ui/src/test.rs::a_number_or_expression_field_switches_between_number_and_variable`
- the one where "+Big Farm" is typed into a tags field twice, each ended by a comma, then "-raid night" and the field is left → it shows two pills, and clicking the first leaves only "-raid night"; macro and item tags and tag priority all do so
  `Test: crates/sqyre-ui/src/test.rs::every_tags_field_takes_several_tags_as_pills`
- the one where "+Big Farm", "-holy" and "-big farm" are typed as tag filters → there is one pill for each tag, both excluding; a click on holy includes it, and big farm's menu removes it
  `Test: crates/sqyre-ui/src/test.rs::a_tag_filters_pill_flips_and_its_menu_removes_it`
- the one where the + of an If's clauses, a Loop's, a Set's assignments, a For Each Row's sources or a Prompt's questions is clicked twice, then the last row's remove → two empty rows are added at the end, with the + under them, then the last one goes
  `Test: crates/sqyre-ui/src/test.rs::every_rows_field_adds_and_removes_rows`
- the one where "-ra" is typed as a tag filter and items are tagged "rare" and "Rare" → "Rare" is offered once, and picking it excludes it
  `Test: crates/sqyre-app/src/data/lists/tests.rs::a_tag_filter_offers_the_items_tags`
- the one where macro Farm has the tag "crops" and macro Barn "crates", and "cr" is typed into Farm's tags → "crates" is suggested and "crops" is not, and picking it adds it
  `Test: crates/sqyre-app/src/macros/meta/tests.rs::a_macros_tags_suggest_those_of_other_macros`
- the one where macros have the tags "Farm/Raid" and "Farm / Raids", and "farm / raid" is typed into another's tags → it is the whole tag Farm/Raid, so nothing is suggested and Enter adds it
  `Test: crates/sqyre-app/src/macros/meta/tests.rs::a_whole_tag_spelled_another_way_is_not_completed`
- the one where a suggested tag is pressed and held for half a second before it is let go → the suggestions stay until then, and it is added
  `Test: crates/sqyre-ui/src/test.rs::a_suggestion_held_down_is_picked_when_let_go`
- the one where twenty tags are suggested for "f" and the suggestions' scrollbar is clicked → nothing is added, and they stay
  `Test: crates/sqyre-ui/src/test.rs::a_click_beside_the_suggestions_keeps_the_keyboard_in_the_box`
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
- the one where a Find Pixel's Target color is #102030, empty, "{Shade}" or "red", or an overlay button has no colours of its own, and a colour's picker is opened, then pressed in twice → nothing changes until the first press, the picker stays open, and only that colour is set
  `Test: crates/sqyre-ui/src/test.rs::every_colour_of_a_form_has_a_picker`
- the one where each colour in Settings (the accent, each themed part, each action colour, a new button's icon) is picked → it alone is set, as `#rrggbb`
  `Test: crates/sqyre-app/src/settings/tests.rs::every_colour_setting_has_a_picker`
- the one where the settings file's colour for Wait actions is "nothex" → the Wait colour's own row is marked
  `Test: crates/sqyre-app/src/settings/tests.rs::an_unusable_action_colour_is_reported_at_its_row`
- the one where a Mouse Move has no point, or an Image Search's Blur is out of range → the check names the thing and the field as the form labels them ("Mouse Move: set Point", "Image Search: Blur must be between 0 and 99")
  `Test: crates/sqyre-validate/src/message_snapshot.rs::message_snapshot_matches`
- the one where a required field is empty → it is reported as "set", "record" or "add" by its kind, an empty reference can still save but the macro will not run, and any other required field refuses saving
  `Test: crates/sqyre-validate/src/message_snapshot.rs::message_snapshot_matches`
- the one where a form with an unsaved edit and a problem is left for another page, view, tab or selection, or its panel is closed → it asks first: Cancel stays with both, Discard goes and both are gone when back, Save goes with the edit saved (an action, a variable, an item, a program)  
  `Test: crates/sqyre-app/src/forms/tests.rs::hiding_an_actions_form_asks_about_its_edits`  
  `Test: crates/sqyre-app/src/forms/tests.rs::hiding_a_variables_form_asks_about_its_edits`  
  `Test: crates/sqyre-app/src/forms/tests.rs::hiding_a_data_editor_form_asks_about_its_edits`
- the one where Delays holds an unsaved edit and is closed, or Hotkey is opened in its place → it asks; Cancel opens Delays again with the edit, Discard goes on without it  
  `Test: crates/sqyre-app/src/forms/tests.rs::closing_a_macro_settings_popup_asks_about_its_edits`
- the one where a macro's, then an item's name is typed without Enter and the page is left → it asks about the name; Save renames, Discard shows the saved name  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::a_typed_name_is_asked_about`
- the one where a macro's name is typed in its row and another macro is renamed, or the list is closed → it asks about the name first; with nothing typed, clicking another macro just closes the field
  `Test: crates/sqyre-app/src/macros/list/tests.rs::an_unfinished_rename_is_asked_about_before_another_macro`
- the one where a tag's name is typed at its header and its submenu is closed, or a macro is renamed → it asks about the tag's name first; Save renames the tag, and an empty name is refused  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::an_unfinished_tag_name_is_asked_about`
- the one where macro Barn is renamed in its row, the emoji button is clicked and Esc pressed, then a space is typed, the button clicked again, "rice sheaf" typed and Enter pressed → the field keeps the keyboard and the name both times, and then says "Barn 🌾"  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_renamed_macro_takes_an_emoji_at_the_cursor`
- the one where "SWED flag" is searched in the emojis of a name field not typed in yet and the flag of Sweden is clicked → the flag stands whole at the name's end  
  `Test: crates/sqyre-ui/src/test.rs::a_name_field_takes_an_emoji_picked_by_name`
- the one where each emoji offered is drawn with the colour emojis installed → each is one glyph in its own colours  
  `Test: crates/sqyre-ui/src/emoji.rs::every_emoji_offered_draws_as_one_coloured_glyph`
- the one where a space, then "Two" is typed after macro Farm's name, and a space after item Gem's → both spaces stay as typed; the macro saves as "Farm Two", and leaving Gem asks nothing
  `Test: crates/sqyre-app/src/unsaved/tests.rs::a_space_after_a_saved_name_stays_and_is_no_edit`
- the one where Save is answered but the typed name is taken, or a macro is running → the page stays, with the edit and why it was not saved  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::a_save_that_does_not_land_stays`
- the one where an action and Delays are both edited and the page is left → one question names both, and Save saves both  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::several_edits_are_one_question`
- the one where an action is added inside one that is being edited, and Save is answered → the edit is saved and the new action is in it  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::saving_after_adding_inside_an_edited_action_keeps_both`
- the one where Sqyre is quit from the tray, or its window closed, with an action edited → it asks, in front of other windows; Cancel stays open and calls off an update's restart, Save saves and quits  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::quitting_asks_about_unsaved_edits`  
  `Test: crates/sqyre-ui/src/shell.rs::a_closed_window_stays_while_the_app_has_something_to_ask`
- the one where an edited overlay button is given another macro → it asks, and Save keeps the edit on the button's new macro  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::moving_an_edited_overlay_button_asks_first`
- the one where an edited action is deleted, cut, or its making is undone → Delete's prompt names the edits that go; the others ask, and Save instead of an Undo keeps the action  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::removing_what_is_edited_asks_or_says_so`
- the one where "Shiny" is typed for the variant Gold and Original is clicked, then Rename picked in Silver's row menu → each asks; Cancel stays with "Shiny", and Save renames Gold and goes on to Silver's name
  `Test: crates/sqyre-app/src/data/entities/tests.rs::an_icon_variants_typed_name_is_asked_about`
- the one where "Half" is typed for item Bag and Rename is picked for another entry → it asks; Cancel stays with "Half", and Discard goes on to that entry's name
  `Test: crates/sqyre-app/src/data/entities/tests.rs::rename_asks_about_the_edits_it_would_hide`
- the one where Delays is edited and a delete's prompt opens over it → the delete is answered first, then the question about Delays shows  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::the_question_waits_for_a_prompt_in_front`
- the one where an edited action's form stands beside the YAML builder → the edit is still there  
  `Test: crates/sqyre-app/src/forms/tests.rs::what_leaves_the_form_on_show_keeps_its_edits`
- the one where an action is saved, then Undo is pressed with its form untouched → the form shows the old value and has nothing to save  
  `Test: crates/sqyre-app/src/forms/tests.rs::a_form_without_edits_follows_undo`
- the one where the right panel is closed and an action is disabled from its row menu → it is saved at once  
  `Test: crates/sqyre-app/src/forms/tests.rs::a_row_menu_edit_saves_while_the_form_is_hidden`
- the one where a field is emptied after holding a value → only the default writes nothing; the emptied value saves as it is and reloads the same
  `Test: crates/sqyre-domain/tests/wire_defaults.rs::every_default_writes_only_the_keys_without_one`
- the one where an action's Disabled is checked, unchecked, then checked and saved, and Add else is checked and saved → the form is dirty, clean, then dirty until Save; each save lands
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::an_actions_flags_make_its_form_dirty_and_save`
- the one where an action's output variable is left empty → running the action writes no variable
  `Test: crates/sqyre-executor/src/text/tests.rs::an_empty_output_writes_nothing`
- the one where a field references a variable the macro does not know → the field warns, a mark after it in its row says why on hover, saving still lands, and fixing the text clears the warning
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::unknown_variable_warnings_show_on_the_field_and_never_block_save`
  `Test: crates/sqyre-validate/src/lib.rs::action_warnings_name_unknown_variables_at_their_fields`
- the one where a blank Move stands in the tree → its row pills "(unset)" for its Point and hovering it tips Point as "(unset)"; a blank Image Search tips its Wait mode line and no Blur
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::tree_rows_carry_field_pills_and_tips`
- the one where a named Image Search is hovered → its tooltip has Name untitled, then Area and Wait, each with its own fields
  `Test: crates/sqyre-app/src/view/summary/tests.rs::a_tooltip_has_the_sections_of_the_form`
- the one where a gliding Move, a Find Pixel and a Wait are hovered → the Move shows its Point and Smooth but no speeds or delay, the Find Pixel no tolerance, and the Wait its time
  `Test: crates/sqyre-app/src/view/summary/tests.rs::a_tooltip_leaves_tuning_numbers_to_the_form`
- the one where a tooltip names a short field and a long one → their values start at the same x
  `Test: crates/sqyre-ui/src/widgets/names.rs::values_led_by_names_start_at_one_x`
- the one where a form's fields are measured across name lengths → the pairs that begin two sections start at the same x, and the field's icon names the field
  `Test: crates/sqyre-ui/src/test.rs::form_rows_align_on_the_field_icon`
- the one where a macro hotkey holds Ctrl, Shift and A → the three key pairs and the add picker sit on one row and share one vertical centre
  `Test: crates/sqyre-ui/src/test.rs::hotkey_keys_share_one_centre`
- the one where a key field's and a hotkey's picker are opened → no record button stood beside either; the red circle is right of the picker's search, and a click on it closes the picker and asks to record
  `Test: crates/sqyre-ui/src/test.rs::a_key_is_recorded_from_its_picker`
- the one where a Find Pixel's colour picker is opened and its dropper clicked → no sample button stood beside the field, the picker closes and the sample on the screen starts; an overlay button's colours have no dropper
  `Test: crates/sqyre-ui/src/test.rs::a_colour_is_sampled_from_its_picker`
- the one where a macro hotkey holds Ctrl, Shift and A → each key is plain text with no entry box, its remove stands right after it, and A's pair is narrower than Shift's
  `Test: crates/sqyre-ui/src/test.rs::a_hotkeys_keys_are_text_as_wide_as_their_names`
- the one where a keys field holding Ctrl, Shift and Alt is shown in panels from 200 to 420 wide → its picker starts the next line exactly when the line before has no room for it
  `Test: crates/sqyre-ui/src/layout/wrapping_tests.rs::a_keys_picker_wraps_whole`
- the one where a Wait stands in Continue Key mode with no chord → the empty needed field's tip line reads "Not set"
  `Test: crates/sqyre-app/src/view/summary/tests.rs::summaries_join_clauses_and_name_empty_needed_fields`
- the one where a Prompt has no questions, a condition no clauses and a Set no assignments → each of those lines reads "Not set"; a For Each Row with no lists has no line for them
  `Test: crates/sqyre-app/src/view/summary/tests.rs::an_empty_list_reads_not_set_or_is_left_out`
- the one where an Image Search's Items picker is open over Bag and Rope, and Bag, Rope and Bag again are clicked → the grid stays open throughout, and only Rope is picked
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_items_picker_is_a_grid_that_toggles_and_stays_open`
- the one where an Image Search holds twelve items in a narrow, a middling and a wide panel → their icons start at the form's left edge and fill its rows, and the field has its picker and no entry box
  `Test: crates/sqyre-ui/src/test.rs::held_items_fill_the_width_of_their_form`
- the one where an Image Search holds Bag, `{loot}` and an item that is gone → Bag is an icon and the others are chips; a click on each leaves it, and its menu's Remove removes it
  `Test: crates/sqyre-app/src/data/lists/tests.rs::a_targets_menu_removes_it_and_a_click_does_not`
- the one where a field names program Quest and its picker is open over Quest and Farm → Not set stands above their icons; "st" finds Quest but not Not set, and clicking Not set empties the field
  `Test: crates/sqyre-ui/src/test.rs::not_set_empties_a_field_and_is_not_found_beside_an_option`
- the one where an Image Search's Search area names `Game~Gone`, which is not there, and the macro declares spot → the field shows `Game~Gone`; its picker, opened from the value, has `{spot}` but not `{foundX}`, a number, under Variables, and picking that, then a search area, then Not set leaves the field holding each, the last nothing; with cells of a search area chosen, the picker opens on that area
  `Test: crates/sqyre-app/src/data/lists/tests.rs::a_place_is_picked_from_its_whole_value`
- the one where the macro declares count and loot, and `{loot}` is clicked twice in an Image Search's Items picker → the first click adds `{loot}` and lights its row, the second drops it, and the picker stays open
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_items_picker_offers_the_known_variables`
- the one where an Image Search that writes `{foundX}` holds `{Cols}`, which Sqyre sets → its Items picker lists neither and has no Variables section, `{Cols}` is a chip that a click drops, and a gold the macro then declares is listed; a `cols` of the macro's own counts as its own
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_items_picker_leaves_out_what_sqyre_sets`
  `Test: crates/sqyre-domain/src/known_vars.rs::a_macros_own_names_leave_the_builtins_out`
- the one where a run's Prompt asks for items while the macro knows a variable → its picker has the items and no variables
  `Test: crates/sqyre-app/src/run/tests.rs::a_prompt_for_items_offers_no_variables`
- the one where an overlay button shows while Gem is on screen → its form shows Gem's icon, and none of the selected action's items
  `Test: crates/sqyre-app/src/data/draft/tests.rs::an_overlay_buttons_items_are_icons`
- the one where Bag has Gold and Original icons → Bag's option and palette jump are Original, and in an Image Search's items Bag shows both and `Game~Bag~Gold` only Gold
  `Test: crates/sqyre-app/src/data/lists/tests.rs::an_items_own_icon_leads_its_option_jump_and_target_row`
- the one where Game has a saved icon → the program option and the option of an item in Game with no icon of its own are that icon, and Game's palette jump is it too
  `Test: crates/sqyre-app/src/data/lists/tests.rs::palette_and_ref_options_carry_the_saved_program_icon`
- the one where a field ends in an unfinished `{sco` and a known variable is `score` → the suggestion hangs below the editor, and picking it leaves `plus {score}` with just the token replaced; in the YAML builder an unfinished `@sco` typed completes the same way to `@score`
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::brace_completion_replaces_just_the_token`
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::at_completion_in_the_yaml_builder_replaces_just_the_token`
- the one where a field ends in a dollar brace or a double brace → no suggestion opens
  `Test: crates/sqyre-ui/src/widgets/combo.rs::unfinished_tokens_open_and_close_by_the_rules`
- the one where "two @s" is typed as the second line of a many-line box → the suggestions stand under the text cursor; ↑ goes to the last and Enter picks it without a new line; after Esc moving the cursor opens nothing and the next letter does; Tab and a click pick too, and typing goes on after the pick
  `Test: crates/sqyre-ui/src/test.rs::suggestions_stand_at_the_text_cursor_of_a_box_of_several_lines`
- the one where a long text with an action type "wiat" is saved in the YAML builder → its line, scrolled to, has the mark and the message; once the text is edited they are gone
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::a_refused_yaml_save_marks_its_line`
- the one where a macro whose last of many keys is unknown does not load and its row is clicked → the builder opens scrolled to that key's line, which has the mark; scrolled away, a click on the problem in the status line or on the row's mark goes back, with the text cursor in the line
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::a_macro_that_does_not_load_opens_at_its_line`
- the one where the text is not YAML, or a macro that cannot run → the line named is that of the unclosed quote, the repeated or unknown key, the wrong value or the action
  `Test: crates/sqyre-serialize/src/document_lines.rs::text_that_cannot_be_read_names_its_line`
- the one where "root:", Enter and "ty" are typed in the YAML builder and the suggestion is picked → the text is `root:`, then `type: ` one step in, and the action types are offered at once; moving the cursor there later offers nothing
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::the_yaml_builder_offers_what_may_stand_there_while_typing`
- the one where every field of every action type is typed in turn → each with a list of choices or names offers its own
  `Test: crates/sqyre-ui/src/widgets/yaml/context.rs::every_field_with_known_values_offers_them`
- the one where an Image Search has targets → its other keys are offered, targets and those of other actions are not
  `Test: crates/sqyre-ui/src/widgets/yaml/context.rs::keys_are_those_the_mapping_still_lacks`
- the one where "pot" and "stone" are typed as targets and `Shop~Health potion` and `Shop~Stone: big` are picked → only the second gets quotes
  `Test: crates/sqyre-ui/src/widgets/yaml/mod.rs::a_pick_replaces_what_was_typed`
- the one where Enter is pressed after `subactions:`, after an entry's key and on an empty entry → a new entry, a key under the first, and out of the list
  `Test: crates/sqyre-ui/src/widgets/yaml/context.rs::enter_stands_where_the_next_line_goes`
- the one where two lines are selected and Tab is pressed, then Shift+Tab → both move in, then back
  `Test: crates/sqyre-ui/src/widgets/yaml/context.rs::the_lines_of_a_selection_move_in_and_out`
- the one where a many-line text holds "b: 1" and `{score}` → it is all text, not a key, and score is a chip
  `Test: crates/sqyre-ui/src/widgets/yaml/highlight.rs::the_shown_text_is_the_text`
- the one where "{s" is typed before " + 1" in a field, or "@s" before other text and lines in a builder → the suggestions open; ↑ and ↓ move through them, Enter picks speed, and typing goes on right after it with the rest kept
  `Test: crates/sqyre-ui/src/test.rs::names_complete_in_the_middle_of_a_text`
- the one where the cursor is before the brace of `{sc}` in the YAML builder and score is picked → `{score}`, with the cursor after its brace; inside `{my var}` nothing is offered
  `Test: crates/sqyre-ui/src/widgets/multiline.rs::a_token_is_completed_at_the_cursor`
- the one where the cursor is in `{sco}` before its brace, inside the word `score`, or in the finished `{my var}` → only the first is completed, brace and all
  `Test: crates/sqyre-ui/src/widgets/combo.rs::a_variable_completes_at_the_cursor`
- the one where a text box holds "{SCORE} + {gone}" and score is known → each reference has a chip, gone's in the warning colour
  `Test: crates/sqyre-ui/src/widgets/text_edit.rs::an_editors_references_have_chips`
- the one where a Set row's pill reads "{score} + {missing}" with score declared → score chips as a known reference and missing in the warning colour, the pill's own text unchanged
  `Test: crates/sqyre-ui/src/widgets/pill.rs::pill_runs_split_references_and_mark_the_unknown`
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::tree_pills_with_variable_references_paint_as_chips`

## Out of scope

- How each action type behaves (see [action-tree.md](action-tree.md))
