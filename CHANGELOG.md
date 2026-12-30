# Changelog

What each version of Sqyre brings, newest first. Releases, the app and the Flatpak all show this file.

## 3.1

### Added

- Settings has a Logging page: choose which types of messages Sqyre writes to the terminal. The ones that repeat all the time start off, and failures always show.
- The YAML Macro Builder suggests keys, action types, choices and names as you type, colours the text, numbers the lines and indents new ones for you. Tab and Shift+Tab move lines in and out.
- The top of the window names what you are working on: the macro, or the program and what you selected of it. Double-click a name there to change it.
- Line wrapping, in Settings under Appearance: turn it off to scroll long lines in large text boxes sideways instead of breaking them.

### Changed

- Variables are suggested wherever you type a `{` in a field, and names wherever you type an `@` in a macro builder, not only at the end of the text.
- On the Macros page, Run is at the top of the window, after the page tabs, whichever view of the macro shows.
- The lists and forms slide over the page from the side, one at a time. Click or tap the dimmed page beside them to close them. Selecting in the list, or a tab at its foot, leaves the list open.
- Large text boxes are as wide as the page, and the YAML Macro Builder fills it, with Save always in view at its foot.
- The Data Editor's tabs are at the foot of the page as well as of its program list, so they stay in reach while that list is closed.
- Click a problem mark, or the problem text in the status line, to go to that problem: Sqyre opens what hides it and puts the keyboard in the field. A problem mark is an icon button, red for an error and orange for a warning.
- Every search box sorts its list: click its magnifying glass for the orders to choose from. The separate sort button is gone, and pickers, Add Action, the settings, the command palette and logs can be sorted too.
- A picker's new + makes the item, mask, atlas, macro or program you did not find, named as you typed it, and puts it in the field, without leaving the form.
- Recording a key and sampling a colour moved into their pickers: the red circle beside the key search, and the dropper in the colour picker.
- An Items field is only its picker, which lists the macro's own variables below the items. The box beside it for typing them is gone.
- Forms show one field per line: names at the left, values in one column of equally wide boxes against the right edge. A point's X and Y and a search area's edges now show their names too, each on its own line.
- Point anywhere at a field's box, not only at its icon or name, to see what the field is for.
- The sections of forms and Settings have larger titles in your accent colour, each with a line to the edge, and no boxes around their fields.
- An action's tooltip is easier to read: it starts with the action's icon and type, and groups the fields under the same sections as the form.
- An action's tooltip is shorter: its pictures and item icons come first and are smaller, and numbers that only fine-tune the action, such as tolerance and blur, are left to its form.
- Pictures of the screen in tooltips, such as a search area's or a log's, are larger.
- The rows of lists, forms and the action tree are light and dark in turn, so they are easier to tell apart.
- The pills of an action are the colour of its icon, and follow the action colours you pick in Settings. A variable inside one has a thin outline.
- Action defaults in Settings lists the actions as Add Action does: under their categories, with their coloured icons.
- An action tree too deep for its panel scrolls sideways.
- The Data Editor's tabs are grouped: items with masks, then points, search areas, atlases and overlay buttons, then the tools.
- Pictures have a thin checkered border, so you can see where each one ends. Item icons look as before.
- The button that refreshes a picture now lies over its top right corner: another look at the screen, and Screen Cap's Take again. The pin that picks a search area's cells on the screen sits beside it, once the cells grid is on.

## 3.0

### Before you update

- Macros, programs and settings from earlier versions are not converted. Copy your `.sqyre` folder somewhere safe before you start 3.0.
- Earlier versions cannot update to 3.0 by themselves. Download 3.0 once from the releases page; after that, updates work as before.
- Versions are now numbered 3.0, 3.1 and so on, instead of by date.

### Added

- Templates: nine ready-made macros to start from, such as an auto clicker, reading text off the screen and clicking every slot of a grid. Click the book beside New in the macro list, pick one and press Run: it asks for what it needs.
- Prompt: an action that asks you for a point, search area, item, atlas or text during a run and saves the answers in variables. Sqyre comes to the front to ask, and brings back the window you were in once you confirm.
- Pick a search area's cells right on the screen, in an action or when a Prompt asks: click or drag over them, and press Esc when done. Picked cells are filled in see-through gold.
- Scroll: turning the mouse wheel is an action of its own.
- Point at a point or a search area anywhere it is named, in a list, a field or an action, to see where it is on the screen.
- After recording a macro, point at a recorded move or point, or at the nearby point offered instead, to see where it is, in a close-up and on the desktop.
- The markers on points and search areas blink, in Sqyre and on the desktop together, so they are easier to spot.
- On Wayland, your desktop can deliver macro hotkeys itself, where it supports that. Set it up in Settings, under Permissions.
- A macro that cannot be loaded or run is listed with the reason, and stays in your data file as it was written.
- Every action that keeps a macro from running, or names an unknown variable, is marked with the reason, once: at its field or its row in the action list, or, while that is hidden, at the closed row, macro or group it is in.
- Right-click the empty space in the action tree, or hold a finger on it, to add an action, paste, undo or redo. What you add or paste there goes to the end of the macro.
- Undo and Redo say what they did in the toolbar's status line, and their tooltips say what they would do.
- Search boxes suggest the names in their list as you type.
- Every color has a color picker: Find Pixel's target color, an overlay button's colors and the colors in Settings. Its button shows the color.
- Boxes that add tags or items suggest the ones you already use.
- What's new: these notes show in Settings, under Data, and with every update before you install it.

### Changed

- Panels, cards, windows and menus keep a smaller margin around what they hold.
- An item's icon variants show as a grid of icons. The field under them names the selected one: type there and press Enter to rename it, or pick Rename in its right-click menu.
- Rename in a program's or entity's menu, or a double click on its row, opens its form with the name ready to type. Enter still saves the name.
- A running macro's Prompt asks with the same searchable pickers as everywhere else, and shows the items you picked as icons.
- The program that holds recorded points and picked areas no longer shows in the Data Editor, and the ones no macro uses are removed when you close Sqyre.
- Sqyre is rebuilt from the ground up. Every page has the same three panels: lists on the left, the selected thing in the middle, its details on the right.
- Every field in a form and in Settings shows its icon and name, one field to a line, with the values lined up in one column. Point at the name for help. The right panel starts wider to fit them; in a narrow one, only a value too wide to fit beside its name moves under it.
- Tooltips in the action tree and the command palette line up what follows each name too.
- Form fields and search boxes are less tall, so more fit on the screen. Their text, icons and buttons keep their size.
- An action's name is the first field of its form, above Disabled and Else.
- Fields you rarely need are under Advanced, which starts closed and says how many of them differ from your defaults in Settings: in Image Search, OCR, Find Pixel, Navigate Select, a smooth Mouse Move and overlay buttons. In Settings, run limits, the log image size and how often updates are checked for are now in the right panel.
- Search boxes, a Prompt's questions, a search area's edges, a point's X and Y and the action tree's toolbar popups show an icon for each field; point at it for its name. They stand side by side, as many as there is room for.
- The side panels can no longer be widened until they cover the middle of the window.
- A side panel keeps the width you give it, whatever it shows. A Prompt's questions, and other lists in a form, stand one below the other and wrap to fit.
- Selecting something whose details show on the right opens the right panel if it is closed.
- Buttons are a quarter smaller, and the Sqyre shield in the toolbar is a little larger.
- To pick a new point or search area on the screen for an action, open the field's list and click the + at its top right. It replaces the pin beside the field.
- Every list you pick from opens as a small window with a search box, ready to type in. A Run macro's macro is picked this way too.
- Tooltips, menus and other popups keep clear of the window's edges.
- Add action has a search box, ready to type in, and lists every action by name and color, in groups: mouse and keyboard, detection and so on. Pick with the arrow keys and Enter, or a click.
- Scrolled to its end, a long action tree leaves room under its last action to right-click.
- Items are picked from a grid of their icons that stays open: click an icon to pick the item, and again to drop it.
- An Image Search shows its items as icons, grouped by tag: green for tags it includes, red for tags it excludes. Click an item to drop it.
- Tag filters are green or red. Click one to switch between including and excluding, right-click to remove it, and pick from your items' tags as you type.
- Variables show as colored chips in text boxes, tooltips, Prompt questions and the Variables view, in a warning color when the macro does not know them.
- In the Data Editor, each program shows how many items, points or other things it has on the open tab.
- In the Data Editor, lines part the tab buttons at the bottom left: programs, what a program holds, and the tools. Turn the mouse wheel over the buttons, or swipe, when they do not all fit.
- The Data Editor leaves out programs with nothing on the open tab. To list them all, turn on Show empty program headers in Settings.
- The action tree shows less text: each action is its icon and its pills. Point at an action to see its type and all its fields.
- Key presses and mouse clicks are one action, Press.
- Focus Window waits until its window is really in front before the macro goes on.
- Pause is now part of Wait, and While is now part of Loop.
- With no hotkey tag chosen, every macro hotkey works.
- The toolbar is two rows: the Sqyre shield, then a button at each end for the panel on that side, with the pages beside the left one and Undo and Redo beside the right one. A line parts each panel button from the rest of that row. The side panels slide open and shut, and a double click on a panel's edge closes it.
- Run is on the action tree's own toolbar, at its left end; Delays, Hotkey and Tags are at its right end. While a macro runs, clicking the Sqyre shield stops it from any page.
- Cut, Paste and Copy stand side by side in the right-click menu of an action. Paste there goes by the action you clicked. The Paste button is gone from the toolbar.
- Rename a macro right in the macro list: double-click it, or right-click it and pick Rename. A new macro is ready to be named the same way.
- Forms have no Revert button. Leaving a form with unsaved changes, or quitting, asks whether to save or discard them.
- The YAML builder has a Save button in place of Apply, and always shows the macro as it is saved.
- Save buttons glow yellow while there is something to save.
- Everything that loads or waits shows the same moving Sqyre S as the shield, with words for what is under way.
- Run is green while a macro can run. The Run button glow setting is gone.
- On Wayland, overlay buttons follow the program in front with next to no processor use while nothing changes.
- On COSMIC, overlay buttons follow every program, not only those that run through X11.
- An Else in the action tree can be selected, with a click or the arrow keys. Actions you add or paste then go inside it.
- An Else in the action tree stands level with its action instead of inside it, joined to it by the action's colored line.
- Move an action by the grip at its right end. Dragging anywhere else in the action tree scrolls it.
- Drag any list, form or menu with the mouse or a finger to scroll it.
- Every scrollbar stands at the very edge of its panel, menu or window.
- Scrollbars are thinner.
- What new actions start with is set in Settings, under Action defaults.
- Searching Settings shows only the settings that match, not every setting of the sections they are in.
- Settings groups permissions by what they let Sqyre do, and each on Android has a button that opens where you grant it.
- Preview images have a border, so you can see where they end.
- Point at a program, item, icon variant or search area, in a list or a picker, to see its saved image and its size.
- Icons in tooltips and in the item form are shown no larger than in the item grid.
- Drag a zoomed preview image with the left mouse button to move it, as the middle button does.
- The monitor of a point or search area is chosen from a list of your connected monitors, with their sizes. One that is not connected says so, there and in the preview.
- The preview of a search area or a point shows the live screen around it, with a thin box or marker and a button to look again.
- On Wayland, your screen is recorded only while a macro, a preview, a recording or an overlay button needs it, which saves power. There is no setting for it.
- A decimal coordinate is the nearest pixel everywhere: 100.7 is pixel 101 in a run, the editor and overlay buttons.
- An item's mask leaves its circle or rectangle out of every image search: in a macro, in Match Check and for an overlay button's "Show when found".
- A mask's preview covers exactly what a search leaves out, and its centre and size are whole percentages from 0 to 100.
- An overlay button whose point is on a monitor that is not connected goes to its own saved position.
- Problem marks stand beside the field or row they are about, red for an error and orange for a warning. Point at one to read what is wrong.
- Image searches that use Blur blur the picture in about half the time. A match's score can differ very slightly from before.

### Fixed

- An If's or a Loop's clauses, a Set's assignments, a For Each Row's sources and a Prompt's questions can be added again: click the + under them.
- On Wayland, the S on a running macro's overlay button moves.
- A horizontal scrollbar shows only when what it scrolls is too wide for its panel.
- A horizontal scrollbar at the bottom of a panel stands on the window's bottom edge.
- A recorded macro plays back in the order you did things: a click with Shift held is a Shift-click, and a drag drags.
- A key or button held down while recording is held as long when the macro plays.
- The close match distance can be set back to 0, the matcher's own distance.
- An action color in Settings that cannot be read is marked.
- Point at a button that is grayed out to read why.
- On Android, Sqyre keeps clear of the status bar, the navigation bar and the camera cutout.
- On Android, the page moves up when the keyboard opens, so you can see the field you are typing in.
- On an Android phone held sideways, the page slides up to show the field you are typing in, and back when the keyboard closes.
- On an Android phone held upright, the lists and forms slide over the page from the side, one at a time, and leave a strip of it in view. Tap the strip to close them.
- On Android, hold a finger on a button to read what it does, or on an action to open its menu.
- On Android, small buttons are easier to press: a tap beside one counts.
- Items of the same size, or with the same tags, are listed by name whatever their capitals.
- Choosing another macro or changing a setting no longer waits for the disk.
- An Image Search for several items, or over a grid of cells, is faster: it looks for them at the same time. Stopping a macro no longer waits for the whole search.
- Saving a change is many times faster in a large library, so the window no longer stutters.
- Typing and clicking stay quick while a long macro is selected.
- Find Pixel is much faster where large areas have the color it looks for.
- An Image Search with Match scale below 100% is about twice as fast when it looks for several icons.
- An Image Search for icons of many sizes needs less memory.
- On Wayland, taking a picture of the screen no longer waits for a large search to finish.
- On Wayland, the picture of the screen behind a point or a search area no longer stays black after Sqyre has not looked at the screen for a while, or when the desktop is slow to share it.
- Deleting a macro or program that cannot be loaded leaves another one alone whose name differs only in capitals.
- Changing only the capitals of a name no longer replaces a different file on Linux.
- An update never replaces another program's AppImage when Sqyre was started from it.
- Quitting during a macro, or stopping it in the middle of a click, no longer leaves a key or mouse button held down.
- OCR and Find Pixel look only in the cells you selected, not in the ones between them.
- On Wayland, hotkeys go on working after a keyboard or mouse is unplugged, and the status bar says so if none is left.
- A loop count, wait or coordinate that works out to no usable number, such as 10 divided by 0, stops the macro with an error instead of repeating for hours.

### Removed

- The performance and log settings: worker threads, saved log images, the log entry limit, memory logging and pausing capture when idle.
- Mask images: a mask is only its shape now, a rectangle or a circle. Image files you picked for masks stay in your `.sqyre` folder, unused.
- Copying a log.
- On Android, the run status text, the notification request and the choice of screenshot method.
