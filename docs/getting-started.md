# Getting started

This page takes you from nothing to an ebook. You make a story, add a
character, a place and a few events, put the events in chapters, write one
scene yourself and have a model draft another, check them, and export the
book. storypnt must be installed first: see [install.md](install.md).

## Make a story

```sh
storypnt new mybook
storypnt mybook.storypnt
```

`new` makes `mybook.storypnt`. It adds the ending when the name has none,
and it never replaces a file that is there. The second line opens the story.

A story is one file. Every change is written to it as you make it, so there
is nothing to save, and `q` quits whenever you like. `u` undoes, and it
still does after you quit and come back.

## Find your way round

There are five views. The top line names them. `gt` goes to the next and
`gT` to the one before, and a number first goes straight to one: `3gt` is
Draft.

| View | What it holds |
|---|---|
| 1 World | All the story holds, grouped by kind, and the sheet of whatever the cursor is on. |
| 2 Plot | The events in the order the book tells them, with arcs as lanes and magnitude and tension as dials. |
| 3 Draft | The manuscript: parts, chapters and scenes, with their words against their targets. |
| 4 Run | Every run of a model: its steps, what each spent, and the answer as it arrives. |
| 5 Review | What an agent or a model asks to change in the story, waiting until you apply it. |

`j` and `k` move, and `Tab` goes to the other pane. The line at the bottom
says what the keys do where the cursor is, and `?` lists every key of the
pane you are in. [keys.md](keys.md) has them all.

## Name the book

The story opens in World, on its own line. `Enter` opens its sheet. The
first field is the title, which starts as the file's name: press `Enter`,
change it, and press `Enter` again.

While you are there, move down to `spelling` and give the book's language,
in words such as English (UK) or as a tag such as en-GB. The exports and
the checks read it from there.

`Tab` goes back to the list.

## A first character and place

In the list, `j` moves down to Characters. `a` asks for a name on the
bottom line. Type one and press `Enter`, and storypnt says "added character
Mira Castellan". Move down to Places and press `a` again for a place.

`Enter` on the character opens their sheet, and `j` and `k` move through
the fields. The bottom line says what each field is for.

- `Enter` changes a line of text, or opens a list to pick from.
- Longer text, such as a backstory, opens in your editor.
- `l` and `h` turn a dial up and down, and a count goes first: `5l`. A dial
  says what its setting means: agency at 7 reads "makes things happen".
- `Space` turns a yes-or-no.

## Add events in Plot

`gt` goes to Plot. It is empty, and says so. `o` asks for the first event:
what happens, in a line. Type it and press `Enter`.

Add more the same way. `o` adds an event after the one under the cursor and
`O` before it, and `J` and `K` move it later or earlier. `h` and `l` turn
its magnitude, and `Tab` moves on to its tension.

Each event is a scene in waiting. An event whose `shown` field says "on the
page", as a new one does, has a scene of its own in Draft, planned until it
has prose. An event shown as reported, implied or backstory has none.

## Put the events in chapters

`gT` goes back to World. Move down to Chapters and add two or three with
`a`, giving each a title.

In Plot, each chapter is now a heading with its events under it, and events
in no chapter come last. `J` and `K` move an event across the headings: past
the end of one chapter it becomes the first of the next, and an empty
chapter is a place it can stop. You can also open an event's sheet with
`Enter` and pick its chapter in its `chapter` field.

On a chapter's heading, `J` and `K` move the whole chapter with its events,
and `zc` and `zo` fold and open it.

## See the book in Draft

`3gt` goes to Draft. The book's title is at the top, then each chapter,
numbered, with its scenes under it: `1.2` is the second scene of chapter 1.
Each shows its words, and its target once you set one (see
[writing.md](writing.md)).

`Enter` reads the scene under the cursor in the pane on the right. A scene
with no prose yet says "Not written yet. e writes it in your editor." `b`
shows its brief instead: what a writer is told for this scene, worked out
from the story. `b` again goes back.

## Write a scene yourself

On a scene, `e` opens it in your editor: the one `$VISUAL` names, or else
`$EDITOR`, or else Notepad on Windows and vi elsewhere. Write, save and
close the editor. storypnt keeps what you saved as a new version of the
scene and says so, as "saved as version 1 · 212 words · u takes it back".

An editor that hands the terminal back at once, as VS Code does, has to be
told to wait until you close the file:

```sh
export VISUAL="code --wait"
```

Prose is plain text with a little Markdown: a blank line between
paragraphs, `*words*` for italics, and `***` alone on a line for a scene
break. [writing.md](writing.md) has the rest, and how to keep the whole book
as files that any editor can open.

## Draft a scene with a model

A model drafts once one is set up. Give it a name of your own, the API its
vendor speaks and the vendor's id for the model:

```sh
storypnt config add opus --api anthropic --model claude-opus-5-5
storypnt config check opus
```

storypnt reads the key from the environment, `ANTHROPIC_API_KEY` for
Anthropic, each time it calls the model, and never writes it down.
`config check` asks the vendor whether the model answers, and sends no
story.
[models.md](models.md) covers other vendors, models on your own machine,
and what runs cost.

In Draft, on a scene not yet written, press `r`. Nothing is sent yet: the
plan opens first and asks "start this run?". It lists each step, the model
and who sells it, how many characters go, what it should cost, and the
limit the run stops at. `y` starts it. `Esc` leaves, and storypnt says "not
started: nothing was sent".

Once a run starts, storypnt shows the Run view, where the answer comes in
as the model writes it. `Ctrl-c` stops the run at once. The scene's new
version is marked with the model that wrote it. A model then reads the
scene twice: once for what it says that the story does not hold yet, which
waits in Review for you to apply or reject, and once against the scene's
limits and the story's records, which shows with the checks. `3gt` takes
you back to Draft to read it.

## Check the scene

On a scene, `x` shows what the checks find in place of the prose: a name
the story has never heard of, a length far from its target, a phrase you
banned, and more. `Enter` lists the findings, and `Enter` on one goes to
its words. `x` again goes back to the prose.

`:checks` lists every finding in the book, and
`storypnt check mybook.storypnt` prints them. A check only reports: it
never changes a word.

## Export the book

In storypnt, type `:export epub`. From the shell:

```sh
storypnt export mybook.storypnt --format epub
```

Either writes an EPUB 3 beside the story as `mybook-draft-1.epub` and says
so: "made draft 1 and wrote it as EPUB to …". Every export is of a numbered
draft of the book, and the number is in the file's name, so each new
draft's file stands beside the last one's. Scenes with no prose yet are
left out, and counted.

Before the book goes anywhere, fill in the publishing sheet, under
Publishing at the foot of the World list: the author's name, the rights
line and the rest. For a cover, put a JPEG or PNG named `mybook-cover.jpg`
or `mybook-cover.png` beside the story. Without one, the cover is plain:
the title and the author's name.

`:export kindle` makes the book Kindle Direct Publishing takes, and
`:export docx` a manuscript to send to agents and editors.

## Where next

- [writing.md](writing.md): prose, your editor, versions, undo, the checks,
  word targets and content levels.
- [books.md](books.md): every format, the publishing sheet, ebooks,
  manuscripts, and the record of who wrote the book.
- [keys.md](keys.md): every key.
- [cli.md](cli.md): every command.
- [models.md](models.md): the models storypnt calls, and what runs cost.
- [agents.md](agents.md): an AI agent you already use, working on the story
  through `storypnt mcp`.
- [colours.md](colours.md): themes and colours.
- [file-format.md](file-format.md): the story file.
