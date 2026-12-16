# Notes

## What this page is

Your notebook: bank details, instructions, password hints, ideas. Notes and folders form a tree of any depth, and a note can contain its own nested notes, like in Notion. Everything saves by itself as soon as you stop typing.

## What you can do here

- create folders and notes and nest them as deep as you like;
- write formatted text: headings, lists, checklists, tables, code, links;
- add photos, audio, video and other files right into the text, and a banner above the title;
- give a folder or note an icon — over 7,000 line icons searchable in Ukrainian or English, or any emoji;
- add important items to <kbd>Favorites</kbd> — they always stay at the top left;
- link notes with `[[Title]]` and see at the bottom which notes link here;
- mark notes with `#tags` and find every note with a tag;
- quickly find a note by a word from its title or text;
- create notes from templates (meeting minutes, reconciliation) with the date filled in for you;
- look through earlier versions of a note and restore the one you need;
- set a reminder about a note — it pops up on time and opens the note;
- bring notes over from Obsidian or another `.md` folder, and save all notes as plain files;
- put a chat entry into notes with one button;
- move unneeded items to the trash and restore them within 30 days.

## How to create a note

1. Click <kbd>New note</kbd> at the top. To create it inside a folder or another note, right-click it and choose <kbd>New note inside</kbd>.
2. Type a title and press <kbd>Enter</kbd>: the cursor moves to the text.
3. Write. Formatting buttons are on the bar under the title. Your text saves by itself ("Saved" at the top right).

## How to organize notes

1. Drag a note with the mouse: onto another row — it goes inside; onto the top or bottom edge of a row — it goes before or after it.
2. Or right-click (or <kbd>⋯</kbd> in the row) and choose <kbd>Move to…</kbd>.
3. The same menu has <kbd>Rename</kbd>, <kbd>Change icon</kbd>, <kbd>Add to favorites</kbd>, <kbd>Duplicate</kbd>, <kbd>Move to trash</kbd>.

## How to find a note

1. Press <kbd>Ctrl+P</kbd> on any page or click the <kbd>Search notes</kbd> field.
2. Start typing: matching notes appear right below with a piece of text and the folder they are in.
3. Pick one with <kbd>↑</kbd> <kbd>↓</kbd> and press <kbd>Enter</kbd>.

## How to add a photo, audio, video or file

1. Drag a file into the note's text — or click the paper clip on the bar above the text and pick files. You can also copy a file in the file manager or a picture in the browser and paste it into the text (<kbd>Ctrl+V</kbd>).
2. A photo appears in the text, audio and video come with a play button. Any other file (PDF, spreadsheet) becomes a link: click it to open.
3. To remove one, click the picture or player and press <kbd>Delete</kbd>.

Files up to 200 MB. In the profile files are encrypted together with notes; in a regular folder they go into the `assets` subfolder and Obsidian shows them.

## How to add a banner

1. At the top of the note click <kbd>Banner</kbd> and pick a picture.
2. The banner stays put, so you can't shift it by accident. To choose which part of the picture is visible, hover over it, click <kbd>Reposition</kbd>, drag the picture up or down and click <kbd>Save position</kbd> (or <kbd>Cancel</kbd>).
3. Also there: <kbd>Change</kbd> — another picture, <kbd>Remove</kbd> — no banner.

## How to link notes

1. In a note's text type `[[` — a list of notes appears.
2. Type part of a title, pick with <kbd>↑</kbd> <kbd>↓</kbd> and press <kbd>Enter</kbd>. If there is no such note yet, pick <kbd>Create note “…”</kbd>.
3. Click a link to go there. A link to a missing note offers to create it.
4. At the bottom of every note is <kbd>Linked here</kbd>: the notes that link to it.

Renamed a note — links to it in other notes update by themselves (if only this note had the old title). Obsidian understands the same `[[…]]` links.

## How to tag notes

1. Write `#` and a word without spaces in the text: `#bank`, `#urgent`. For a subtopic use a slash: `#work/bank`.
2. The tag gets highlighted. Click it — the search shows every note with that tag.
3. Or type `#` in the <kbd>Search notes</kbd> box: all your tags appear with note counts. `#work` also finds `#work/bank`.

## How to create a note from a template

1. Click <kbd>From template</kbd> at the top (or <kbd>From template</kbd> in a folder's right-click menu — the note goes into it).
2. Pick a template. A new note appears with its text and icon.
3. To turn your own note into a template, right-click it and choose <kbd>Save as template</kbd>. Templates are ordinary notes in the <kbd>Templates</kbd> folder: edit or delete them there.
4. Templates may contain `{{date}}`, `{{time}}` and `{{title}}` — today's date, the time and the title are filled in. Your own date format: `{{date:DD.MM.YYYY}}`.

![A new note from a template](../../img/notes-templates.png)

## How to restore an earlier version

1. Open the note and click <kbd>History</kbd> at the top right.
2. Saved versions with their dates are on the left, how the note looked is on the right.
3. Pick one and click <kbd>Restore this version</kbd>. The current text is not lost — it goes into history too.

A version is kept when you change the note 5 minutes or more after the previous save, so continuous typing does not clutter the history. The latest 100 versions are kept.

![Note history](../../img/notes-history.png)

## How to remind yourself about a note

1. Open the note and click <kbd>Remind</kbd> at the top right.
2. Choose the day, time and how early to remind — as for any event. The title is the note's title; you can change it.
3. When the reminder pops up, click <kbd>Note</kbd> — that very note opens. In the <kbd>Planner</kbd> and in the day's events such an event has a sheet button that opens the note too.

## How to put a chat entry into notes

1. In the chat, under the entry, click the sheet button — <kbd>To notes</kbd>.
2. The note appears in the <kbd>From chat</kbd> folder: its title is the entry's first line, files included. The chat entry itself does not change.

## How to change an icon

1. Click the icon next to the note title (or <kbd>Change icon</kbd> in the right-click menu).
2. On the <kbd>Icons</kbd> tab start typing a word: "money", "call", "cat" — Ukrainian works too. The featured set comes first, then the full Lucide and Tabler sets; the <kbd>Featured</kbd>, <kbd>Lucide</kbd>, <kbd>Tabler</kbd> buttons keep only one set.
3. For an emoji switch to the <kbd>Emoji</kbd> tab: search, groups, and your recent ones first.
4. <kbd>No icon</kbd> brings back the plain folder or sheet.

## How to bring notes from another folder or save them as files

1. Click <kbd>⋯</kbd> at the top right.
2. <kbd>Import from folder…</kbd> — pick a folder with `.md` files (for example, an Obsidian vault). The notes appear in a new <kbd>Import</kbd> folder with the date — with all subfolders, photos and files. To put them into a particular folder, right-click it and choose <kbd>Import here…</kbd>. The picked folder itself is not changed.
3. <kbd>Export to folder…</kbd> — all notes are saved as `.md` files with photos and files in a new folder “Workflowice — notes <date>” inside the one you pick. These files are not encrypted: keep them where others have no access.
4. <kbd>Open the “Inbox” folder</kbd> (available when notes are kept in the profile): drop `.md` files, folders with them or any other files (PDF, photos) there. As soon as you open the <kbd>Notes</kbd> tab or come back to the window, the app takes them into the <kbd>Inbox</kbd> notes folder, encrypts them and removes the originals.

![Import, export and Inbox](../../img/notes-import.png)

## Where notes are kept

By default — encrypted in the profile together with everything else. In <kbd>Settings</kbd> → <kbd>Notes</kbd> you can choose a regular folder with `.md` files instead: then other apps such as Obsidian can open them. They are not encrypted there. When moving, photos and files from notes move along with them, and the old notes stay in the old place as a spare copy.

## If something went wrong

- **"Notes are unavailable right now".** The chosen folder was not found (for example, the USB drive is not plugged in) or it is open on another computer. Plug in the drive or close the app on the other PC and click <kbd>Try again</kbd>, or choose another place in settings.
- **Deleted the wrong thing.** Right after it press <kbd>Undo</kbd> in the message at the bottom, or open <kbd>Trash</kbd> at the bottom of the tree and click <kbd>Restore</kbd>.
- **Changed a note in another app.** Switch back to the Workflowice window: the changes are picked up by themselves. If you had unsaved edits in that note at the time, a question appears at the top: <kbd>Keep mine</kbd> (your text overwrites the changed one) or <kbd>Take the changed one</kbd> (your latest edits are dropped).
- **History is empty.** The note has not been changed 5 minutes after a previous save yet. History fills in over time by itself.
- **A file from Inbox did not show up.** The app waits a few seconds for a file to finish copying. Come back to the window again in a minute.
- **No templates.** Click <kbd>Create the “Templates” folder</kbd> in the <kbd>From template</kbd> window and put a ready-made note there, or use <kbd>Save as template</kbd> in a note's menu.
- **A link offers to create a note instead of opening one.** The note it points to was renamed or deleted. Click the link — the app offers to create a note with that title, or fix the title in the link.
