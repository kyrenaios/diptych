# Notes and saved questions

**Why.** Close reading should build up: returning to a passage shows the
reader's earlier work.

**Goals**

- Underline words of the original or the translation, or whole lines, with or
  without a note. Written by the reader, or proposed by the AI when asked.
- Save a question with its answer. It comes first among the suggestions of its
  passage, and opens without the AI.

**Not goals.** Selecting with the mouse across lines, sharing or syncing,
notes that the AI adds by itself.

**Approaches**

1. *On the text as it is shown now* (chosen): each line stays a label of its
   own. Words are selected in a line; several lines by their numbers, with
   Shift.
2. One large text area: dragging across lines, but the two sides, their
   shared widths and the clicks for the dictionary would have to be redone.
3. Notes in the settings file: simpler, but fragile as they grow.

**Design**

- Several words selected: a small card with Underline and Add note. One word:
  the same two in the dictionary card. A click on an underline shows its note.
- The Notes tab has the reader's notes above those of Humanitext. They are
  written, changed and deleted there; a draft is kept as the page is turned.
- Asked for notes, the AI ends its answer with a block of them. Each is looked
  for in the passage. Those found can be added, one by one or all; the others
  are flagged. A note says which model wrote it.
- An answer has Save, Ask again and Add as note. A saved question belongs to
  its passage, since the answer cites its lines.
- `notes.sqlite` stands apart from the pages, which can be downloaded again.
  A note keeps its number and its words, to be found again if a page changes;
  one that is not found is still listed.

**Calls made while building.** A page's saved questions can be reached in the
middle of a conversation with Start over. Notes are in the same light Markdown
as answers.
