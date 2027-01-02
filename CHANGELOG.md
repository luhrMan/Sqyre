# Changelog

What each version of Sqyre brings, newest first. Releases, the app and the Flatpak all show this file.

## 3.2

### Window and layout

- Everything themed takes your accent colour and changes with it at once, now also the shield, the window and tray icons, the Quick Access Hub, overlay buttons and the boxes drawn on the desktop. In Settings each can have a colour of its own instead.
- The left panel is now a narrow bar of icons that stays at the window's edge: your favorite macros and tag groups, your programs, or the Settings sections. Click an icon to pick it, or to open a group's macros beside it. A favorite is a star, or the emoji in its name. The magnifier on top, or `/`, opens the whole list by name with its search. For macros that is one plain A to Z list, each macro once, and a search finds them by tag too.
- The Data Editor's tabs are at the bottom of the left bar, as the Macros page's views are.
- The green + that adds something new is now inside the search box, at its right end, in every list and picker that has one.
- Typing in the search box of a list only narrows the list. The suggestions that opened over it are gone.
- The closed right panel keeps a thin strip at the window's edge, with a picture of what its form edits, and a mark at the top if anything in it has a problem. Rest the pointer on the strip for half a second, or leave the window by that side, to slide the panel out; a click in it keeps it open. Pointing beside the open panel still marks a place on the desktop; a click there closes the panel. Turn off Settings → Appearance → Open panels on hover to open it with a click instead. The toolbar no longer has buttons for the side panels.
- The right panel can be dragged as narrow as a twentieth of the window.
- How many things a tab, a list row, a group or a section holds shows in the same small bubble everywhere, over its top right corner.
- The questions before overwriting, restoring or reloading explain each answer in short bullets under its name.
- A problem is marked on the field to fix, its action and its macro in the list, all at once. Clicking a mark opens the form at that field, and a failed run's error stays on the action that failed until the macro runs again.
- A request that was refused or just did not work, such as pasting when the clipboard holds no actions, is a warning that goes away by itself after 10 seconds.

### Macros

- A search over a macro's actions finds them by name, type, item, variable or text, and shows only those and the actions they sit in. The + that adds an action is now inside that search.
- The Templates button is now at the bottom of the left bar, under the Macros page's views.
- Right-click a macro and pick Favorite to have it at the top of the left bar.
- Macros and tags can be renamed in the left bar's popouts: double-click one, or right-click it and pick Rename. A tag's new name goes everywhere the tag is used, and a click on a macro now leaves the popout open.
- Right-click a macro and pick Disable hotkey to turn off its hotkey alone. The hotkey stays set for when you enable it again.
- In the macro list, the hotkey button at the right end of a group's row switches its hotkeys on or off. Clicking the rest of the row, or ← and →, opens and closes the group. Each open group has a tinted block behind what it holds.
- Cells of a search area are chosen in a popup from the program icon at the front of the field. The icon turns into a grid once cells are chosen. A Prompt shows the cells right away.
- In the Logs window, clicking a section's name opens and closes it.
- A Prompt's question can have a preset answer, and a Prompt can ask for a search area on the desktop: you pick the cells on your screen, and Esc goes on when everything is answered.
- The action tree no longer shows a scrollbar when all its actions fit.
- Clicking empty space of the action tree or the variables list unselects the action or variable. The macro stays.
- Mouse 4 and Mouse 5 can be recorded as keys, for a macro hotkey, the panic key, or a wait.

### Actions

- A Press can click Mouse 4 or Mouse 5.
- Follow Path moves the mouse through a recorded mouse path, at the speed it was recorded. Recording a macro keeps the mouse's real movement as such paths, and a program's Mouse Paths tab in the Data Editor lists them, draws them and records new ones.

### Action tree

- A Press of the right mouse button fills only that button on the mouse icon.
- The short line to each action in the tree is in that action's colour. The line down from the action that holds it keeps its own.

### Forms

- Names can have emojis, in full colour once you install Colour emojis in Settings. The smiley button at the end of a name field has them all, with a search.
- Click anywhere in a program, macro, mask, atlas, point or search area field to pick it. Type in the picker's search, pick a variable from the same list, or pick Not set to empty the field. A program's running window is picked the same way.
- Clicking an item that an action or a Prompt already holds no longer removes it. Right-click it and pick Remove, or click it again in the picker.
- A point's X and Y, a search area's edges, a wait's time and a row range have the number arrows and drag like other numbers. The button after each switches it to a variable or a typed expression, and back to the number it held.
- An accented letter in a color no longer closes Sqyre. The color shows as a problem instead.

### Data Editor

- Programs, items and icon variants show as their icons in lists, pickers, the title and the palette. Point at one to see its name.
- Overlay buttons, points and search areas in the list show a small picture of how they look on screen.
- An item's form shows its icons once, in their grid, and item icons no longer have a checkered background.
- Clicking empty space of a program's entity list, the item grid or an item's icon variants unselects what was selected. The program stays.
- Editing the Quick Access Hub's button shows one hub on the desktop, and it follows the form before Save. On a scaled display the hub stays where you drop it.

### Settings

- The download is about 17 MB smaller. Text recognition, which OCR needs, and colour emojis are installed from Settings, Optional downloads. Until then your OCR actions are marked, and a click on the mark takes you there.
- Searching the settings no longer opens the right panel and pulls the list away while you type.
- Preview desktop outline is on for new setups. It marks every point and search area on your screen while you edit it or point at anything that names it, including in a list, also while a side panel is open.
- Clicking empty space of Action defaults unselects the action type. The section stays.

### Speed

- An Image Search for several items over a range of cells is up to twice as fast.

### Wayland

- What you agreed to share is remembered in your data folder, also when you have moved it. If you have, your desktop asks once more.
- An X11 session with a Wayland desktop running inside it is treated as X11 throughout, hotkeys and overlay buttons included.

### Android

- Swipe left anywhere on the page to bring the right panel out. It follows your finger, and a swipe the other way puts it back.
- Failures in calls from the Android shell are written to the diagnostic log file.
- Sqyre has an icon in the status bar while its accessibility service is on. Tap its notification to open Sqyre, or press Quit there.
- A Stop button is on the screen while a macro runs, with Continue beside it when the macro waits for you. Only your finger presses them, never the macro. Drag them where you like, or turn them off in Settings, Overlay. They replace the buttons on the screen recording notification.
- Overlay buttons are as large as their size says on any screen, and stay where you placed them.
- An overlay button starts its macro again after the last run has ended, without opening Sqyre in between.
- Sqyre asks once to show notifications, which its status bar icon needs, when its accessibility service is on.
- Overlay buttons come back when the accessibility service is turned off and on again.

## 3.1

### Window and layout

- The top of the window names the macro, or the program and selection, you are working on. Double-click a name there to change it.
- On the Macros page, Run is at the top of the window after the page tabs, in every view of the macro.
- Lists and forms slide over the page from the side, one at a time. Click or tap the dimmed page to close them. Selecting in the list or using a tab at its foot keeps it open.
- Rows in lists, forms and the action tree alternate light and dark, so they are easier to tell apart.

### Macros

- The YAML Macro Builder suggests keys, action types, choices and names as you type, colors the text, numbers lines and indents new ones. Tab and Shift+Tab move lines in and out.
- The YAML Macro Builder fills the page, with Save always in view at its foot.
- When the YAML Macro Builder cannot save, or opens a macro that does not load, the line that causes it is marked, with what is wrong beside it. A click on the problem goes to that line. A key it does not know is now refused, not dropped.

### Action tree

- An action's tooltip is shorter and clearer: its icon and type, then smaller pictures and item icons, then its fields in the same sections as its form.
- Numbers that only fine-tune an action, such as tolerance and blur, show in its form and no longer in its tooltip.
- An action's pills take the color of its icon and follow your action colors in Settings. A variable inside a pill has a thin outline.
- An action tree too deep for its panel scrolls sideways.

### Forms

- Forms show one field per line, names on the left and equally wide boxes in one column on the right. A point's X and Y and a search area's edges now show their names this way too.
- Sections in forms and Settings have larger titles in your accent color, each with a line to the edge, and no boxes around their fields.
- Point anywhere on a field's box to see what the field is for.
- Problem marks are icon buttons, red for errors and orange for warnings. Click one, or the problem text in the status line, and Sqyre reveals the problem and puts the cursor in its field.
- Typing `{` anywhere in a field suggests variables, and typing `@` anywhere in a macro builder suggests names.
- Large text boxes are as wide as the page. Turn off the new Line wrapping setting in Settings under Appearance to scroll long lines sideways.

### Search and pickers

- Click any search box's magnifying glass to choose a sort order. This replaces the separate sort button and adds sorting to pickers, Add action, Settings, the command palette and logs.
- A picker's new + creates the item, mask, atlas, macro or program you searched for, with the name you typed, and fills in the field without leaving the form.
- Record a key with the red circle beside the search in its picker, and sample a color with the dropper in the color picker.
- An Items field is now only its picker, which lists the macro's variables below the items. The typing box beside it is gone.

### Data Editor

- The tabs are grouped: items and masks, then points, search areas, atlases and overlay buttons, then the tools.
- The tabs are at the foot of the page as well as of its program list, so they stay in reach while that list is closed.

### Previews and pictures

- Pictures have a thin checkered border that shows where they end. Item icons look as before.
- A picture's refresh button, including Screen Cap's Take again, sits over its top right corner. With the cells grid on, the pin for picking a search area's cells on screen sits beside it.
- Screen pictures in tooltips, such as a search area's or a log's, are larger.

### Settings

- The new Logging page chooses which types of messages Sqyre writes to the terminal. Constantly repeating ones start off, and failures always show.
- Action defaults lists actions by category with their colored icons, as Add action does.

## 3.0

### Before you update

- Macros, programs and settings from earlier versions are not converted. Copy your `.sqyre` folder somewhere safe before you start 3.0.
- Earlier versions cannot update to 3.0 by themselves. Download 3.0 once from the releases page; later updates work as before.
- Versions are now numbered 3.0, 3.1 and so on, instead of by date.

### Window and layout

- Sqyre is rebuilt from the ground up. Every page has the same three panels: lists on the left, the selection in the middle and its details on the right.
- The toolbar has two rows: the Sqyre shield, then a button at each end for that side's panel, set off by a line, with the pages by the left one and Undo and Redo by the right.
- Side panels slide open and shut, keep the width you give them, and can no longer cover the middle. Double-click a panel's edge to close it.
- Selecting something with details opens the right panel if it is closed.
- Undo and Redo report what they did in the status line, and their tooltips say what they would do.
- Buttons are a quarter smaller, margins in panels, cards, windows and menus are smaller, and the Sqyre shield is a little larger.
- Tooltips, menus and other popups keep clear of the window's edges.
- Point at a grayed-out button to read why.
- Everything that loads or waits shows the shield's moving Sqyre S, with words for what is under way.
- Drag any list, form or menu with the mouse or a finger to scroll it.
- Scrollbars are thinner and sit at the very edge. Horizontal ones show only when needed, and one at the bottom of a panel sits on the window's bottom edge.

### Macros

- Templates: nine ready-made macros, such as an auto clicker, reading screen text and clicking every slot of a grid. Click the book beside New in the macro list, pick one and press Run; it asks for what it needs.
- Run is at the left of the action tree's toolbar, with Delays, Hotkey and Tags at the right. Click the Sqyre shield to stop a macro from any page.
- Run is green while a macro can run. The Run button glow setting is gone.
- Double-click a macro in the list, or right-click it and pick Rename, to rename it there. New macros are named the same way.
- The YAML Macro Builder has Save in place of Apply and always shows the macro as saved.
- With no hotkey tag chosen, every macro hotkey works.
- A macro that cannot be loaded or run is listed with the reason and stays in your data file as written.
- Recorded macros play back in the right order and hold keys and buttons as long as you did, so Shift-clicks and drags work.
- Quitting during a macro, or stopping it mid-click, no longer leaves a key or mouse button held down.

### Actions

- Prompt is a new action that asks for a point, search area, item, atlas or text during a run and saves the answers in variables.
- Sqyre comes to the front for a Prompt, uses the usual searchable pickers, shows picked items as icons, and returns to your window when you confirm.
- Scroll, which turns the mouse wheel, is a new action of its own.
- Key presses and mouse clicks are one action, Press. Pause is now part of Wait, and While is part of Loop.
- Focus Window waits until its window is really in front before the macro goes on.
- Variables show as colored chips in text boxes, tooltips, Prompt questions and the Variables view, in a warning color when unknown to the macro.
- A decimal coordinate is the nearest pixel in runs, the editor and overlay buttons: 100.7 is pixel 101.
- A loop count, wait or coordinate with no usable number, such as 10 divided by 0, now stops the macro with an error instead of repeating for hours.
- OCR and Find Pixel now look only in the cells you selected, and skip the ones between them.
- An item's mask leaves its circle or rectangle out of every image search: in macros, in Match Check and for an overlay button's "Show when found".
- Close match distance can be set back to 0, the matcher's own distance.

### Action tree

- Each action shows only its icon and pills. Point at it to see its type and all its fields.
- Add action lists every action by name and color in groups such as mouse and keyboard or detection. Search as soon as it opens, and pick with the arrow keys and Enter or a click.
- Right-click or long-press empty space in the tree, which a long tree leaves under its last action, to add, paste, undo or redo. Added and pasted actions go to the end.
- Move an action by the grip at its right end. Dragging anywhere else scrolls the tree.
- Cut, Paste and Copy sit side by side in an action's right-click menu, and Paste goes by that action. The toolbar's Paste button is gone.
- An Else sits level with its action, joined by the action's colored line. Select it with a click or the arrow keys to add or paste actions inside it.
- Tooltips in the action tree and the command palette line up what follows each name.

### Forms

- Every field in forms and Settings shows its icon and name on its own line, with values in one column. Point at the name for help.
- The right panel starts wider for forms. In a narrow one, only a value too wide to fit moves under its name.
- Form fields and search boxes are less tall, while their text, icons and buttons keep their size.
- An action's name is the first field of its form, above Disabled and Else.
- Rarely used fields of Image Search, OCR, Find Pixel, Navigate Select, smooth Mouse Move and overlay buttons sit under Advanced, which starts closed and counts those that differ from your defaults.
- Search boxes, Prompt questions, search area edges, a point's X and Y and the action tree's toolbar popups show an icon per field, side by side as room allows. Point at an icon for its name.
- Lists inside a form, such as a Prompt's questions, stack their entries and wrap to fit.
- The + under an If's or Loop's clauses, a Set's assignments, a For Each Row's sources and a Prompt's questions adds an entry again.
- Every color has a color picker, whose button shows the color: Find Pixel's target, overlay buttons and Settings.
- Save buttons glow yellow while there is something to save. Revert is gone: leaving a changed form, or quitting, asks whether to save or discard.
- Problem marks sit beside their field or row, red for errors and orange for warnings. Point at one to read what is wrong.
- Each action that blocks a run or names an unknown variable is marked once. While its field or row is hidden, the mark is on the closed row, macro or group that holds it.

### Search and pickers

- Every list you pick from, including a Run Macro's macro, opens as a small window with a search box ready for typing.
- Search boxes suggest names from their list, and boxes that add tags or items suggest ones you already use.
- To pick a new point or search area on screen for an action, open the field's list and click the + at its top right. It replaces the pin beside the field.
- Items are picked from a grid of icons that stays open. Click an icon to pick it and again to drop it.
- An Image Search shows its items as icons grouped by tag, green for included tags and red for excluded ones. Click an item to drop it.
- Click a tag filter to switch between including (green) and excluding (red), or right-click to remove it. Your items' tags are suggested as you type.

### Data Editor

- Lines divide the tab buttons at the bottom left into programs, what a program holds, and the tools. Use the mouse wheel or swipe over them when they do not fit.
- Each program shows how many items, points or other things it has on the open tab.
- Programs with nothing on the open tab are hidden. Turn on Show empty program headers in Settings to list them all.
- The program holding recorded points and picked areas is hidden, and those no macro uses are removed when you close Sqyre.
- Rename in a program's or entity's menu, or a double-click on its row, opens its form ready to type the name. Enter still saves it.
- An item's icon variants show as a grid. Rename the selected one in the field below and press Enter, or use Rename in its right-click menu.
- Items of the same size or with the same tags are now sorted by name regardless of capitals.
- Choose a point's or search area's monitor from a list of connected monitors and their sizes. The list and the preview say when one is not connected.
- An overlay button whose point is on a disconnected monitor goes to its own saved position.
- A mask's preview covers exactly what a search leaves out. Its center and size are whole percentages from 0 to 100.

### Previews and pictures

- Point at a point or search area wherever it is named, in a list, field or action, to see where it is on screen.
- After recording, point at a recorded move or point, or the nearby point offered in its place, to see it close up and on the desktop.
- Markers on points and search areas blink together in Sqyre and on the desktop, so they are easier to spot.
- A point's or search area's preview shows the live screen around it, with a thin box or marker and a button to look again.
- Pick a search area's cells on screen, in an action or a Prompt: click or drag over them and press Esc when done. Picked cells are filled with see-through gold.
- Point at a program, item, icon variant or search area in a list or picker to see its saved image and size.
- Preview images have a border. Icons in tooltips and the item form are no larger than in the item grid.
- Drag a zoomed preview with the left mouse button to move it, as with the middle button.

### Settings

- What new actions start with is set under Action defaults.
- Run limits, the log image size and how often to check for updates are now in the right panel.
- Searching Settings shows only the matching settings.
- Permissions are grouped by what they let Sqyre do. On Android, each has a button that opens where you grant it.
- An action color that cannot be read is now marked.

### Saved data and updates

- What's new: these notes appear in Settings under Data, and with every update before you install it.
- Deleting a macro or program that cannot be loaded no longer touches another whose name differs only in capitals.
- Changing only the capitals of a name no longer replaces a different file on Linux.
- An update never replaces another program's AppImage when Sqyre was started from it.

### Speed

- Saving in a large library is many times faster, so the window no longer stutters.
- Choosing another macro or changing a setting no longer waits for the disk, and typing and clicking stay quick with a long macro selected.
- An Image Search for several items or over a grid looks for them at the same time. Stopping a macro no longer waits for the whole search.
- An Image Search for several icons with Match scale below 100% is about twice as fast, and one for icons of many sizes needs less memory.
- Image searches with Blur blur the picture in about half the time. A match's score can differ very slightly.
- Find Pixel is much faster where large areas have the color it looks for.

### Wayland

- Your desktop can deliver macro hotkeys itself, where supported. Set it up in Settings under Permissions.
- Hotkeys keep working after a keyboard or mouse is unplugged, and the status bar says so if none is left.
- The screen is recorded only while a macro, preview, recording or overlay button needs it, which saves power. There is no setting for it.
- Taking a picture of the screen no longer waits for a large search.
- The screen behind a point or search area no longer stays black after a while without looking, or when the desktop is slow to share it.
- Overlay buttons follow the program in front with next to no processor use while nothing changes. On COSMIC they follow every program, including those outside X11.
- The S on a running macro's overlay button now moves.

### Android

- Sqyre keeps clear of the status bar, navigation bar and camera cutout.
- When the keyboard opens, the page moves up to show the field you are typing in. Held sideways, it slides up and returns when the keyboard closes.
- On a phone held upright, lists and forms slide over the page from the side, one at a time. Tap the visible strip of the page to close them.
- Hold a finger on a button to read what it does, or on an action to open its menu. A tap beside a small button counts too.

### Removed

- The performance and log settings: worker threads, saved log images, the log entry limit, memory logging and pausing capture when idle.
- Mask images: a mask is only a rectangle or circle now. Image files you picked for masks stay unused in your `.sqyre` folder.
- Copying a log.
- On Android, the run status text, the notification request and the choice of screenshot method.
