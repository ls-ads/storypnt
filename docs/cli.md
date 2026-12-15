# The command line

This page is the manual page, storypnt(1), in Markdown: every command and
flag, the commands you type after a colon in the terminal view, and the
files and environment storypnt reads. `storypnt --help` prints the short form, and
`storypnt config --help` the short form of the model commands. The keys of
the terminal view are in [keys.md](keys.md).

## Synopsis

```sh
storypnt STORY
storypnt view STORY
storypnt new STORY [--template NAME]
storypnt status STORY
storypnt settings show STORY
storypnt settings set STORY KEY VALUE
storypnt install TARGET [STORY] [--scope user|project] [LAUNCH FLAGS] [--print] [--replace]
storypnt check STORY [--scene SCENE]
storypnt authorship STORY [--scene SCENE]
storypnt export STORY [--format FORMAT] [--out PLACE] [--chapter NAME | --part NAME]
storypnt import STORY MANUSCRIPT
storypnt send show|draft|check TARGET [--to STORY]
storypnt upgrade STORY
storypnt dump STORY [--out FILE]
storypnt load TEXT [--out STORY]
storypnt run STORY [WHAT] [--model NAME] [--budget DOLLARS] [--budget-tokens N]
             [--no-extract] [--no-check] [--batch] [--yes] [--new]
storypnt plan STORY [WHAT] [the flags of run but --yes]
storypnt lsp STORY
storypnt mcp [STORY] [--allow-content] [--deny-direct] [--deny-spend]
             [--budget DOLLARS] [--budget-tokens N]
storypnt tools
storypnt outline STORY [--cursor CURSOR] [--limit N]
storypnt kinds STORY [--kind KIND]
storypnt list STORY [--cursor CURSOR] [--kind KIND] [--limit N] [--query QUERY]
storypnt show STORY OBJECT [--at AT]
storypnt events STORY [--cursor CURSOR] [--limit N] [--order book|story]
storypnt brief STORY SCENE
storypnt prose STORY [--chapter CHAPTER] [--cursor CURSOR] [--limit N] [--offset N] [--scene SCENE] [--version N]
storypnt version list STORY SCENE
storypnt proposal add STORY CHANGES [--expect-version N] [--message MESSAGE]
storypnt save-prose STORY SCENE TEXT [--expect-version N] [--message MESSAGE]
storypnt proposal list STORY [--cursor CURSOR] [--limit N]
storypnt proposal apply STORY PROPOSALS... [--expect-version N] [--message MESSAGE]
storypnt proposal reject STORY PROPOSAL
storypnt history STORY [--cursor CURSOR] [--limit N]
storypnt revert STORY [--expect-version N] [--message MESSAGE] [--to N]
storypnt task list
storypnt task show TASK
storypnt world-from-premise STORY [--model MODEL] [--cursor CURSOR]
storypnt scene draft STORY [SCENE] [--model MODEL] [--cursor CURSOR] [--limit N] [--pending]
storypnt extract STORY [SCENE] [--model MODEL] [--cursor CURSOR] [--limit N] [--pending]
storypnt scene check STORY [SCENE] [--model MODEL] [--cursor CURSOR] [--limit N] [--pending]
storypnt find-inconsistencies STORY [--model MODEL] [--cursor CURSOR]
storypnt task submit STORY TASK REVISION --model MODEL RESULT [--message MESSAGE] [--scene SCENE]
storypnt --json TOOL STORY [ARGUMENTS]
storypnt config [COMMAND] [ARGUMENTS]
storypnt --help
storypnt --version
```

A word in capitals is one you give: STORY is a story file, such as
`tides.storypnt`. What is in square brackets you may leave out.

## Description

storypnt keeps a story as data: its characters, places, arcs, events,
chapters and scenes, what each character knows, and the plot that orders
them. A model from any vendor, or one running on your own machine, drafts
the prose from that data, and you write and revise it in your own editor.
storypnt is the program in between. It looks after the data, plans and
prices each model run before anything is sent, checks every draft against
the story, and writes the book out as an ebook or a manuscript to submit.

A story is one SQLite file, by custom ending in `.storypnt`. Every change
is written to it the moment you make it, so there is nothing to save, and
undo and redo reach back across sessions. Nothing beside the story file is
needed to open it on another machine.

No model is called unless you set one up with `storypnt config`, and no
run starts until you have seen what it will send, to which model, and what
it should cost. storypnt stores no key anywhere: it reads each from the
environment, or from a command such as a password manager's, every time it
calls the model.

## Commands

| Command | What it does |
|---|---|
| `storypnt` STORY | Open the story in the terminal view. |
| `storypnt view` STORY | Open the story in the terminal view, as `storypnt` STORY does. |
| `storypnt new` STORY | Make a new, empty story file. |
| `storypnt status` STORY | The story at a glance, from the file alone: scenes written and stale, what waits in Review, and runs by how they stand. At a terminal it also says where agents' `providers.ini` must be, when it is missing and a scene may be kept for your own model. |
| `storypnt settings show` STORY | The story's own settings: title, logline, genre, tense and the rest. |
| `storypnt settings set` STORY KEY VALUE | Set one of them, as `settings show` names it; an empty VALUE clears it. Only typed at a terminal: from a script it is refused. |
| `storypnt install` TARGET [STORY] | Register `storypnt mcp` with `mcp-claude-code` or `mcp-opencode`. With no STORY, once for every story: the server serves the story in the folder each session starts in. With a STORY, or `--scope project`, for this folder; a STORY with `--scope user` pins every session to that story. The launch flags are `storypnt mcp`'s own (`--allow-content`, `--deny-direct`, `--deny-spend`, `--budget` DOLLARS, `--budget-tokens` N) and go on its launch line as written; with `--allow-content` it also prints the `storypnt config set` line you run for each story. It runs the line it prints and nothing else; `--print` shows it and changes nothing. Each line to paste stands alone, and every other line starts with `#`. A registration already there the same way is left alone; one there differently makes install fail unless `--replace`. |
| `storypnt check` STORY | Check the plan and the drafts against the story, and print what it finds. |
| `storypnt authorship` STORY | Print who wrote the book, or one scene: you, a model or an agent. |
| `storypnt tools` | List the commands that are an agent's tools too, from `outline` to `task submit`. |
| `storypnt export` STORY | Write the book as Markdown, chapters, text, HTML, an ebook or a manuscript. |
| `storypnt upgrade` STORY | Bring a story an older storypnt made up to this one's format, keeping a copy as it was. |
| `storypnt dump` STORY | Write the whole story as one text file, for git. |
| `storypnt load` TEXT | Make a new story file from what `storypnt dump` wrote. |
| `storypnt run` STORY [WHAT] | Draft with a model, without the terminal view. |
| `storypnt plan` STORY [WHAT] | Print what `run` would do, and start nothing. |
| `storypnt mcp` STORY | Serve the story to an AI agent over MCP, on standard input and output. |
| `storypnt config` [COMMAND] | The models storypnt may call. |
| `storypnt -h`, `storypnt --help` | Print the usage, and succeed. |
| `storypnt` COMMAND `--help` | Print that command's part of the usage, and succeed. |
| `storypnt -V`, `storypnt --version` | Print the name and the version. |

After a command, `--help` or `-h` may stand anywhere: `storypnt export
tides.storypnt --help` prints the help for `export` and does nothing else.
Otherwise `--help` and `--version` come alone after `storypnt`.

A long flag takes its value after a space or after `=`: `--out book.epub`
and `--out=book.epub` are the same. A short flag takes it after a space.

## Opening a story

`storypnt` STORY opens the story in the terminal view. The name is used
exactly as you give it, with no ending added. If there is no such file,
storypnt says so, and gives the `storypnt new` command that makes one.

The terminal view needs a terminal. With its input or output sent
elsewhere, storypnt stops and says "showing a story needs a terminal, and
this is not one".

A story file whose name is a command word, such as `new` or `export`, or
starts with a dash, is opened with its folder in front, `storypnt ./new`,
or with `storypnt view new`.

A story an older storypnt made is upgraded as it opens, once a copy of it
is saved: docs/file-format.md says how. `storypnt upgrade` STORY does only
that, and says where the copy is, or that the story is already in this
storypnt's format. `storypnt mcp` never upgrades a story (see below).

## storypnt new

`storypnt new` STORY makes a new, empty story file. A name without an
ending is given `.storypnt`, so `storypnt new tides` makes
`tides.storypnt`; a name with an ending of its own keeps it. It never
replaces a file. It prints the file it made, and the command that opens
it.

`--template` NAME starts the plot from a beat template instead of nothing:
its beats come in as events, each a placeholder named for the beat, with a
note on what the beat does, to rename, move or cut. The templates are
`three-act`, `five-act`, `mystery` and `romance`. `:beats` NAME in the
terminal view adds them to a story already begun, and to the arc whose
sheet is open.

## storypnt check

`storypnt check` STORY checks the plan and the current prose of every
scene against the story, and prints what it finds. With `--scene` SCENE it
checks one scene, and the plan where it touches it. A check only reports:
it changes nothing. It exits with 1 when it finds anything, so a script can
stop on it.

After the findings it prints, apart, what a model found when it read each
scene's prose in a run. Those do not change how it exits.

## storypnt authorship

`storypnt authorship` STORY prints who wrote the book as it stands. Each
scene's words are counted by who wrote them, you, a model or an agent, from
the versions its text grew from. Every version is listed with its writer,
its date, and a model's tokens and cost. It is the record to answer a store
or a publisher that asks what a machine wrote.

`storypnt authorship` STORY `--scene` SCENE prints one scene, found by its
name, its id, or the name of the event it tells. Neither changes anything.

## storypnt export

`storypnt export` STORY writes the book as a file. It writes the newest
draft of the book, or makes a draft for the export if the book has changed
since, so every file can be traced to a draft. Without `--out` the file
goes beside the story, named for it and the draft: `tides-draft-3.md`, or
`tides-draft-3-kindle.epub` for Kindle. It writes over no file but a book
it made itself in the same format.

| Flag | What it does |
|---|---|
| `-f`, `--format` FORMAT | The format, from the table below. Without it, the format follows the ending of `--out`, or else is Markdown. |
| `-o`, `--out` PLACE | The file to write, or for `chapters`, the folder. A folder that is there already takes the file, under the name it would have had beside the story. |
| `--chapter` NAME | Only that chapter, by its name or id, from the same draft. The file is named for its place in the book: `tides-draft-3-chapter-2.md`. |
| `--part` NAME | Only that part, the same way: `tides-draft-3-part-1.md`. |

| Format | What it writes |
|---|---|
| `markdown` | One Markdown file. The default. |
| `chapters` | A folder, with a Markdown file for each chapter. |
| `text` | Plain text. |
| `html` | One HTML file, to read in a browser. |
| `epub` | An EPUB 3 ebook, for any reader or store. |
| `kindle` | The same ebook, as Kindle Direct Publishing takes it. |
| `docx` | A manuscript in standard manuscript format, to send to agents and editors, with the contact block from the publishing sheet on its first page. |
| `pdf` | A PDF for print, set by [typst](https://typst.app), which must be installed. `pdf:6x9` names the trim size: `5x8`, `5.25x8`, `5.5x8.5` (the usual), `6x9`, `a5` or `b`. It is a plain PDF, not PDF/X. |
| `typst` | The Typst source of that PDF, to set elsewhere; `typst:6x9` names the trim the same way. |
| `bible` | Not the book but the world: a Markdown story bible, every object with what its fields hold and the events in the book's order, as `tides-bible.md`. It makes no draft, and takes no `--chapter` or `--part`. It is the one format the `export` tool does not give: it is your world written out whole in your own words, which an agent with `--allow-content` already reads through `list`, `show` and `events`, and one without it may not have at all. |

An `--out` ending in `.md`, `.txt`, `.html`, `.epub`, `.docx`, `.pdf` or
`.typ` names its format, a book for print at the usual trim. `chapters`,
`kindle` and other trims are chosen only with `--format`. Without typst,
`pdf` says so in one line and makes no draft. [books.md](books.md#print)
says more about the book for print.

An ebook's cover is the JPEG or PNG beside the story named for it:
`tides-cover.jpg` or `tides-cover.png` beside `tides.storypnt`. Without
one, an `epub` gets a plain cover, and a `kindle` book none, since Kindle
Direct Publishing adds the cover you upload. [books.md](books.md) says
more.

## storypnt import

`storypnt import` STORY MANUSCRIPT brings a manuscript you have already
written into the story, after whatever it tells: make the story with
`storypnt new` first. Its prose comes in as yours, so it runs only when
typed at a terminal; from a script it is refused. A file ending `.md` or `.markdown` is read as
Markdown, one ending `.docx` as a Word document, anything else as plain
text.

| In | A part | A chapter | A scene break |
|---|---|---|---|
| Markdown | The higher of two heading levels | A heading (the next level, if there are parts) | A deeper heading, or `***`, `* * *` or `---` alone |
| Word (`.docx`) | The higher of two heading styles | A heading style (Heading 1, or Heading 2 under parts) | A deeper heading, or `***`, `* * *` or `#` alone |
| Plain text | A short line that starts `Part` | A short line that starts `Chapter` | `***`, `* * *` or `---` alone |

Text before the first heading is a chapter of its own, numbered. A Word
document's title, subtitle and byline are left out, and its italics come
in between asterisks. A book storypnt exported as DOCX comes back in as
it went out. Each
scene becomes an event told on the page, named by its first words, in its
chapter, with its text kept as your own prose, so a model's draft never
takes its place. Plain text with no blank lines has a paragraph to a
line. Everything it adds is ordinary changes: `u` in the terminal view
takes them back, one at a time.

The prose comes in with no records of the people, places and events in
it. `storypnt extract` STORY, with no scene named, has a model read each
scene for them, a page of scenes at a time, and offers what it finds in
Review; over MCP, `extract` with `model: caller` hands the same work to
the calling agent's own model.

```sh
storypnt new tides
storypnt import tides.storypnt manuscript.md
storypnt extract tides.storypnt --model opus
```

## storypnt send

`storypnt send` VERB TARGET hands a scene to a storypnt already showing
the story in a terminal, so a key in your editor can drive it:

| Verb | What the view does |
|---|---|
| `show` | Goes to the scene in Draft; anything else named opens on its sheet. |
| `draft` | Plans a draft of the scene, as `r` on it does. The plan waits for your `y`. |
| `check` | Lists the scene's findings, as Enter on them does. |

TARGET is a scene, or an event it tells, by its name or id, or the path
of the scene's file in the working copy (`:files`). The view says in one
line what it did, which `send` prints; a refusal is an error. With more
than one storypnt running, `--to` STORY picks the one showing that story,
by its file's name or path, or `--to pid:NUMBER`; inside tmux, the one in
the same window is chosen without it.

Nothing goes over the network: each running view has a folder of its own
in storypnt's state folder, which only you can reach, and a request is a
small file left there. The view looks for one whenever it acts and once a
second while idle, and while your editor has the terminal it does not
look, so `send` gives up after a few seconds and says so.

```sh
storypnt send check ~/tides-copy/01.02-the-seal.md
storypnt send draft "The stair gives way" --to tides.storypnt
```

## storypnt dump and storypnt load

`storypnt dump` STORY writes the whole story as one text file that diffs
and merges in git: its kinds, fields and objects, and the current prose of
each scene, with each earlier version it was made from, so that
`storypnt authorship` says the same of a story loaded from it. It goes
beside the story, under the story's whole name with
`.txt` after it, so `tides.storypnt` gives `tides.storypnt.txt`. The
history, the other versions of the prose, and the numbered states
and drafts are not written. It writes over no file but one `storypnt dump`
wrote.

`storypnt load` TEXT makes a new story file from what `storypnt dump`
wrote: the same story, its ids unchanged. It is named for the text less its
`.txt`, so `tides.storypnt.txt` gives `tides.storypnt` back, and
`notes.txt` gives `notes.storypnt`. It never replaces a file.

| Flag | What it does |
|---|---|
| `-o`, `--out` FILE | For `storypnt dump`: the text file to write. |
| `-o`, `--out` STORY | For `storypnt load`: the story file to make. |

## storypnt run

`storypnt run` STORY [WHAT] drafts with a model, without the terminal
view. It drafts what needs it in WHAT:

| WHAT | What it covers |
|---|---|
| `book` | The whole book. The default. |
| `stale` | The scenes whose story has changed since they were written. |
| `chapter` NAME | A chapter, by its name. |
| `part` NAME | A part, by its name. |
| `scene` NAME | A scene, by its name or the name of the event it tells. |
| `premise` | Not a draft: a model is asked for a starting state from the story's premise, a cast, places, arcs and events, which wait in Review until you apply them. |
| `inconsistencies` | Not a draft: every written scene is read together for where the book contradicts itself; what is found shows with `check`. |
| `compare` NAME | One scene drafted by each model that `-m` names, two or more: every draft is kept beside the scene's prose as a version of its own, and none replaces it. In Draft, `:compare vN vM` sets two of them side by side. |

It prints the plan, each step with its model and estimate, then asks
`Start? [y/N]`, and starts only on `y`. With `-y` or `--yes` it starts
without asking, as it must where nobody can be asked. With neither, and no
terminal to ask at, it stops: "a run waits for your yes".

Each scene written is then read by a model: for what it established that
the story does not hold, which is offered in Review, and against its
content limits and the records. `--no-extract` and `--no-check` leave
those readings out.

A run stops at its budget: one and a half times its estimate, unless
`--budget` or `--budget-tokens` says otherwise. A run that was stopped or
killed carries on where it was the next time `storypnt run` is given, unless
`--new` starts another. While one waits to be carried on, WHAT, `--model`,
`--no-extract` and `--no-check` are refused without `--new`, and storypnt
says which run has not finished.

| Flag | What it does |
|---|---|
| `-m`, `--model` NAME | The model to draft with, by its name in `providers.ini`, in place of the default. Only `compare` takes it more than once. |
| `--budget` DOLLARS | Stop the run once it has spent this much, such as `5` or `2.50`. |
| `--budget-tokens` N | Stop the run once it has used this many tokens. |
| `--no-extract` | Leave out the reading of what each scene established. |
| `--no-check` | Leave out the reading of each scene against its limits and the records. |
| `--batch` | Send what it can through the vendor's batch service, at half the price, answered within a day. docs/models.md says which steps go. |
| `-y`, `--yes` | Start without asking. |
| `--new` | Start a new run, even though one stopped before it finished. |

WHAT and the flags may come in any order after the story, and a long flag
may take its value after `=`. When a run ends without finishing,
`storypnt run` exits with 1 and says how to carry it on.

```sh
storypnt run tides.storypnt
storypnt run tides.storypnt chapter "Low Water"
storypnt run tides.storypnt stale --budget 5
storypnt run tides.storypnt premise
storypnt run tides.storypnt compare "The storm" -m claude -m local
```

## storypnt plan

`storypnt plan` STORY [WHAT] prints the plan `storypnt run` would print for
the same words and flags, and stops there: no model is asked to write
anything, no run is recorded and nothing is spent. It takes every flag
`run` takes except `--yes`, and fails as `run` would when the plan cannot
start.

```sh
storypnt plan tides.storypnt stale --budget 5
```

## storypnt mcp

`storypnt mcp` [STORY] serves a story to an AI agent over the Model
Context Protocol, on standard input and output: the one named, or the one
at or above the folder it starts in. An agent's changes are made at once,
listed in Review for you to take back, unless you turn that off. Of its three powers, content
is granted, by its flag and the story's allowance on this machine, and the
other two are on unless turned off, at launch or for the story:

| Flag | What it does |
|---|---|
| `--allow-content` | Lets the agent read the story's text: names, titles, values, briefs and prose. Without it, it gets ids, kinds, positions, counts and field keys, and `brief` and `prose` are refused. |
| `--deny-direct` | Makes its changes wait in Review, and keeps it from applying and rejecting proposals. |
| `--deny-spend` | Keeps it from sending a task (`draft_scene`, `check_scene` and the rest) to one of your models. Spending on, a run estimated to cost money starts only with `confirm: true` in the call. |
| `--budget` DOLLARS, `--budget-tokens` N | A ceiling on what it spends, for the whole connection; with neither there is none. A run estimated at more than is left is refused, and stops at what is left whatever the estimate. With a budget in dollars, a model with no price needs `--budget-tokens` too. |

`--allow-direct` and `--allow-spend` are taken and change nothing.
`--allow-content` that the story does not allow stops the server, and the
message names both halves; a power the story turned off is withheld, and
the server's instructions say so. An agent never replaces prose you wrote, whatever it holds:
its version waits beside yours. Give an agent the MCP server, not a
shell: the commands are yours and hold nothing back.
[agents.md](agents.md) says how to connect one.

Starting the server changes nothing of yours. A story in an older format
is not upgraded: the server starts all the same, and every tool answers
with one sentence saying that you run `storypnt upgrade` STORY. Only
SQLite's own files beside the story, which it needs to read, may appear.

## storypnt lsp

`storypnt lsp` STORY is a language server, on standard input and output,
for any editor that speaks the Language Server Protocol, on the files of
the story's working copy (`:files` in the terminal view makes it). In
them it gives:

| What | How |
|---|---|
| Completion | The names in the story, as you type the first letters of one. |
| Hover | A name's sheet: its kind, and each field that holds something. |
| Go to definition | An event's own scene file, or the first place anything else is named in each scene's file. |
| Diagnostics | The checks' findings on the scene, from the text as it stands in the editor, saved or not. |
| Actions | Plan a redraft of the scene in a storypnt already open on the story, for your `y` there; check the scene again; record the words selected as a fact. |

Nothing is ever sent to a model from the editor: a redraft goes to the
terminal view through `storypnt send`, and waits for you there. A fact
recorded is your own change, which `u` in the terminal view takes back.
The server writes no file: the terminal view keeps the files in step.

In Neovim, for one:

```lua
vim.lsp.start({
  name = "storypnt",
  cmd = { "storypnt", "lsp", vim.fn.expand("~/stories/tides.storypnt") },
  root_dir = vim.fn.expand("~/stories/tides-copy"),
})
```

## The agent's tools as commands

Every tool an agent is given over MCP is a command too, with the same
arguments and the same answer, so a script, or you, can do what an agent
does. `storypnt tools` lists them; `storypnt` COMMAND `--help` gives one's
usage and what it does. The arguments an agent must give follow the story,
in order; the rest are flags named as the agent's arguments are, with `-`
for `_`.

| Command | What it does |
|---|---|
| `storypnt outline` STORY | The story at a glance: its chapters and scenes in the book's order, each scene's words and writer, and whether it is stale. |
| `storypnt kinds` STORY | The kinds of object and their fields; `--kind` KIND for one in full. |
| `storypnt list` STORY | Objects, with their ids; `--kind` KIND and `--query` QUERY narrow it. |
| `storypnt show` STORY OBJECT | One object in full; `--at` AT, an event, for its values just after it. |
| `storypnt events` STORY | Events in the book's order, or `--order story` for story time. |
| `storypnt brief` STORY SCENE | What a scene's writer is told. |
| `storypnt prose` STORY | A scene's current prose (`--scene`), fifty paragraphs to a page, or a chapter's (`--chapter`), ten scenes to a page; `--version` N for an earlier one, `--offset` N to start at a paragraph or scene, counted from 0. |
| `storypnt version list` STORY SCENE | A scene's prose versions, with their writers and words. |
| `storypnt proposal add` STORY CHANGES | Ask for changes, as JSON: `'[{"add": "character", "name": "Oren"}]'`. |
| `storypnt save-prose` STORY SCENE TEXT | Keep prose for a scene as a new version; TEXT as `-` reads standard input, or leave it out and give `--from` FILE. |
| `storypnt proposal list` STORY | The proposals waiting in Review, with who asked and each change. |
| `storypnt proposal apply` STORY PROPOSALS... | Apply waiting proposals, all from one proposer, as one change. |
| `storypnt proposal reject` STORY PROPOSAL | Turn a waiting proposal down. |
| `storypnt history` STORY | Every change and every move through the history, newest first: who made each, when, and for a move such as a revert which way it went, over how many changes, and why. |
| `storypnt revert` STORY | Take back the last change, as `u` does; `--to` N takes back every change after numbered state N. Each revert is recorded in the history, with `--message` saying why, and can itself be taken back: redo brings the changes back. |
| `storypnt task list` | The tasks a model does for a story. |
| `storypnt task show` TASK | A task's instructions and the JSON Schema of its answer. |
| `storypnt world-from-premise` STORY `--model` MODEL | A starting state from the premise, offered in Review. |
| `storypnt scene draft` STORY SCENE `--model` MODEL | A scene's prose, kept as a new version. |
| `storypnt extract` STORY SCENE `--model` MODEL | What a scene's prose adds to the records, offered in Review. |
| `storypnt scene check` STORY SCENE `--model` MODEL | A scene's prose read against its limits and the records. |
| `storypnt find-inconsistencies` STORY `--model` MODEL | Every written scene read together for where the book contradicts itself. |
| `storypnt task submit` STORY TASK REVISION `--model` MODEL RESULT | Give back what your model made for a prepared task; RESULT as `-` reads standard input, or leave it out and give `--from` FILE. |

The task commands are the work `storypnt run` gives a model, one task at
a time. With `--model` NAME, a model you set up with `storypnt config`,
storypnt shows what it would send, to which model and at what cost, and
waits for your yes, as `run` does; `--yes` starts it without asking.
Without `--model`, it goes to the model `run` would choose. Without
SCENE, a scene task runs over the book's scenes ten at a time (`--limit`
says how many, `--cursor` goes on from the last page), and `--pending`
takes only the scenes that still need it: a draft where there is no prose
or it is stale, a reading where the current prose has not been read so.
Each scene's result comes with its own status. With
`--model caller`, storypnt calls no model: it prints what to send your
own, with a revision, and `task submit` takes the answer back, only while
the story still holds what it was made from. Either way the work is kept
alike: a draft as a version that never replaces yours, changes in Review,
a reading beside the checks' findings.

`status`, `plan`, `run` and `export` are tools as well, and their
commands are the ones above, with the flags each has always had: the
tool takes what the command does, a scene, chapter or part by id rather
than by name, and gives what the command's `--json` prints. An agent's
`run` estimated to cost money takes `confirm: true` where the command
takes `--yes`, and an agent's `export` is written beside the story.

These commands are for the person and have no tool:

| Command | Why it has no tool |
|---|---|
| `new`, `load` | They make a story file. An agent is served one story, which exists already. |
| `import` | It reads a file the person chooses from their disk. An agent asks for changes with `add_proposal`. |
| `dump` | It writes the whole story to a file of the person's choosing; the tools read it a piece at a time. |
| `settings` | The story's settings are the story object's fields: `show` reads them and `add_proposal` asks to change them. |
| `send` | It speaks to the person's own terminal view. |
| `config` | The person's models, keys and allowances. Only the person sets what an agent may do. |
| `install` | It changes the person's machine: their editor, shell or agent's settings. |
| `view`, `lsp`, `mcp` | They are the faces themselves. |
| `tools`, `--version` | `tools/list` and the server's own name and version say the same over MCP. |

With `--json`, anywhere on the line, a command prints the answer exactly
as an agent is sent it: one JSON object on one line, and nothing else.
Without it, the answer is words for people, with no colour.

Every other command takes `--json` too, but the terminal view and `mcp`.
`new`, `load`, `dump` and `export` give the file they made; `import`
what it brought in; `status`, `settings` and `install` what they print;
`plan` the plan, step by step, with its tokens, cost and budget in
dollars; `run` how the run ended and what it spent, its progress still in
words on standard error; `config list` and `config show NAME` the models
and one model's settings, and any other `config` command its lines under
`said`. `--json` never asks anything, so `config set` must be given all
it needs.

A long list comes a page at a time: `--limit` N says how many, and the end
of a page says the `--cursor` CURSOR for the next.

Who a command acts as depends on its standard input. Typed at a terminal,
it is you, recorded as `cli:terminal`, and it is your own work: prose
`save-prose` keeps is current, as in the viewer, and `revert` takes back
anything. With anything else on standard input it is a script, recorded
as `cli:script`, and a script is held as an agent is, since an agent may
be running it: its prose waits in Review behind yours, `proposal apply`
will not make it current, and `revert` will not take back your changes.
The viewer is recorded as `tui`. `save-prose` and `task submit` read the
text or result from `--from` FILE as well as from `-` on standard input,
so at a terminal you need no pipe, and stay yourself.

```sh
storypnt show tides.storypnt "Mira Castellan" --at "The storm"
storypnt brief tides.storypnt "The storm" > brief.txt
storypnt save-prose tides.storypnt "The storm" - < storm.md
```

## storypnt config

`storypnt config` looks after the models storypnt may call, in
`providers.ini`. A key never goes in it: storypnt reads the key from the
environment, or from a command's output, each time it calls the model, and
keeps it nowhere. [models.md](models.md) says more.

| Command | What it does |
|---|---|
| `storypnt config` | Where `providers.ini` is, and the models in it. |
| `storypnt config set` NAME [FLAGS] | Add a model, or change one. At a terminal it asks for what the flags leave out. |
| `storypnt config list` | List the models. |
| `storypnt config show` NAME | Print one model's section, and a comment line saying what its `api` stands for: `compatible` is the Chat Completions format at the endpoint named, not OpenAI's own API. |
| `storypnt config set` STORY `--allow` POWERS | Turn on powers this machine lets an agent hold for a story: `content`, `direct` and `spend` with commas between, keeping the rest; or `none`, which turns every one off. Turning one on asks you to type the story's name at a terminal. A story with nothing set has direct and spend. |
| `storypnt config set` STORY `--deny` POWERS | Turn those powers off for the story, keeping the rest. It asks nothing. |
| `storypnt config show` STORY | Print the powers allowed for a story, taking a name ending `.storypnt` as a story's. |
| `storypnt config check` [NAME] | Check `providers.ini`. With a name, ask the vendor about the model, or start an agent program to see that it is signed in: neither sends any story, and neither costs anything. |
| `storypnt config edit` | Edit a copy of `providers.ini` in `$VISUAL` or `$EDITOR`; it takes the file's place only once it checks out. |
| `storypnt config remove` NAME [`--yes`] | Remove a model, after asking; `--yes` does not ask. |
| `storypnt config path` | Print where `providers.ini` is. |
| `storypnt config --help` | Print the usage of these commands. `storypnt config -h` does the same. |

The allowances are kept in `allow.ini`, in your own folder as the system
reports it: asked of the system itself, never read from `APPDATA`,
`HOME` or `XDG_CONFIG_HOME`, so a project's settings cannot point storypnt
at a file of its own. If the system will not say, no power is allowed,
and `storypnt mcp` says why. A story with nothing set, such as one
someone sends you, has direct and spend and not content. `--allow`
turns the powers it names on and leaves the rest; `--deny` turns them
off, asking nothing; `--allow none` turns them all off. `:direct` in the
terminal view sets the same allowance for `direct`.

```sh
storypnt config set tides.storypnt --allow content
storypnt config set tides.storypnt --deny spend
storypnt mcp tides.storypnt --allow-content
```

`storypnt config set` takes these flags, and `--price-in=4` works as
`--price-in` 4:

| Flag | What it does |
|---|---|
| `--api` API | How the vendor is spoken to: `anthropic`, `openai`, `compatible` (Chat Completions, spoken by most other vendors and by local servers), `gemini`, or `agent`: a vendor's own agent program, which drafts on your subscription. |
| `--model` ID | The vendor's name for the model, such as `claude-opus-5-5`. |
| `--endpoint` URL | Where the model answers. Needed for `compatible`, such as `http://localhost:11434/v1`. |
| `--command` CMD | For `agent`, the command that starts the program speaking the Agent Client Protocol, such as `codex-acp`; [models.md](models.md#subscriptions) gives others. The program starts in an empty folder of its own, every tool it asks for is refused, and it takes no key: sign in with the program itself. |
| `--vendor` NAME | Who sells it, kept with each version it writes. Otherwise it is taken from the api or the url. |
| `--key-env` VAR | The environment variable that holds the key, if not the vendor's usual one. |
| `--env-file` PATH | An env file of `NAME=value` lines to read the key's variable from, before the environment. Only the file you name is read, it is kept by its whole path, and none of its values is written or printed. |
| `--key-command` CMD | A command that prints the key, such as a password manager's. |
| `--price-in` DOLLARS | Dollars a million tokens sent, if not those in storypnt's own table. |
| `--price-out` DOLLARS | Dollars a million tokens written back. |
| `--price-cache` DOLLARS | Dollars a million tokens read from the vendor's cache. |
| `--for` JOBS | The jobs it is for: `draft`, `check` or `extract`, several with commas between, or all of them when not given. |
| `--above` 'KEY BAND' | It drafts every scene above this content level, such as `'sex 2'`. |
| `--default` yes | The model to use when nothing says which. |
| `-f`, `--force` | Change a model that is set up already, without asking. |

Without `--force`, a model that is set up already is changed only if you
say so at a terminal. A url that holds a password is refused: give the key
with `--key-env` or `--key-command` instead. If storypnt does not know a
model's price, it says so, since no run can then be held to a limit in
money.

```sh
storypnt config set opus --api anthropic --model claude-opus-5-5
storypnt config set local --api compatible --model llama3.3 --endpoint http://localhost:11434/v1
storypnt config set codex --api agent --command codex-acp
storypnt config check opus
```

## The terminal view

There are five views, each with a number:

| View | What it shows |
|---|---|
| 1 World | Every kind of thing, and the sheet of the one under the cursor. |
| 2 Plot | The events in order, with their arcs, magnitude and tension. |
| 3 Draft | The parts, chapters and scenes of the book, with their prose. |
| 4 Run | Every model run, and its steps. |
| 5 Review | The changes agents and models have proposed. |

`gt` and `gT` go to the next view and the one before, and `3gt` to view 3.
`?` lists the keys of the pane in focus.

The keys are vim's. `j` and `k` with counts, `h` and `l`, `Ctrl-d`,
`Ctrl-u`, `gg` and `G` move. `/` searches the pane, and `n` and `N` go to
the next match and the one before. `u` and `Ctrl-r` undo and redo, across
sessions, and `g-` and `g+` move back and forth through each state the
story has passed through, across the branches of its history. `ma` marks what is under the cursor
and `'a` goes back to it. `Ctrl-c` stops a model run at once, and nothing
of the answer it was writing is kept. `Ctrl-l` reads the story again and
redraws the screen. `q` quits; every change is already saved. Each
change is on the disk before the screen shows it; if the disk takes longer
than a quarter of a second, the bottom line says `saving…` until it is done.

In Draft, `e` opens the scene in your editor, and saving it makes a new
version. `r` drafts the scene, chapter or part with a model, and `R`
rebuilds every stale scene, each after showing its plan and estimate and
waiting for `y`. `b` shows the scene's brief, `x` checks it, `c` compares
two of its versions word by word, and `v` lists its versions.

Every key is in [keys.md](keys.md).

## Commands on the : line

Type a colon in the terminal view, then the command, then Enter.

| Command | What it does |
|---|---|
| `:find` TEXT | Search every name, value and scene. Enter goes there. |
| `:state` [LABEL] | Number the state the story is in. |
| `:states` | List the numbered states, and go back to one. |
| `:compare` N [M] | What changed between two numbered states, or since one. |
| `:compare` vN [vM] | Compare versions of the scene under the cursor in Draft, or one with the current version. |
| `:compare` dN [dM] | Compare two drafts of the book, or one with the book as it stands. |
| `:draft` [LABEL] | Keep the whole book as it stands as a numbered draft. |
| `:drafts` | List the drafts, and go back to one. |
| `:branches` | Where each branch of the history ends. Enter goes there. |
| `:history` | Every change and move through the history, newest first, as `storypnt history` lists them. |
| `:kind` [NAME] | Add a kind of thing of your own. |
| `:define` [KIND] | Edit the definition of what the cursor is on, or of a kind, in your editor. |
| `:beats` NAME | Add a beat template's events at the end of the telling, in the arc whose sheet is open. |
| `:knows` | For the event under the cursor, what each character knows beside what the reader knows. |
| `:content` | The book's content notes, topic by topic: the most each is shown, and in which chapters. |
| `:stale` | Every stale scene, in the order the book tells them, with what changed. |
| `:checks` | Every finding of the checks. Enter goes to it. |
| `:authorship` [scene [NAME]] | Who wrote the book, or the scene under the cursor in Draft, or the scene called NAME, as `storypnt authorship` prints it. |
| `:files` [FOLDER] | Keep the manuscript as a folder of Markdown files, one a scene, beside the story or in FOLDER, in step with it both ways. |
| `:files off` | Stop keeping the files in step, and leave them as they are. |
| `:export` [FORMAT] [FILE] | Write the book, as `storypnt export` does. |
| `:run` WHAT | Plan a model run: `book`, `stale`, `premise`, `inconsistencies`, or `chapter`, `part` or `scene` and a name. |
| `:talk` [MODEL] [$BUDGET] | Offer to talk the story over with a model, which reads it and asks for changes through an agent's tools. |
| `:direct` on, or off | Let agents write to this story directly, on this machine only, or make them propose again. |
| `:world`, `:plot`, `:draft-view`, `:runs`, `:review` | Go to that view. `:1` to `:5` do the same. |
| `:help` | The keys. |
| `:q` | Quit. A run at work is stopped first. |
| `:q!` | Quit even while a run is at work, stopping it. |

## Writing prose

A scene is plain text with a little Markdown, as any editor writes it:

| Write | For |
|---|---|
| A blank line | A new paragraph. |
| `*words*` or `_words_` | Emphasis. |
| `***` alone on a line | A scene break. Three hyphens or three underscores do the same. |
| `>` at the start of lines | A quoted block. |
| `\|` at the start of lines | Verse, or any lines whose breaks must stay. |
| A backslash before one of those marks | The mark as itself. |

[writing.md](writing.md) says more.

## Files

| File | What it is |
|---|---|
| STORY, such as `tides.storypnt` | The story: one SQLite database, which other programs can read. While it is open, SQLite may keep `tides.storypnt-wal` and `tides.storypnt-shm` beside it; they are gone when the last program closes it. |
| `providers.ini` | The models storypnt may call, in the config folder. |
| `colors.ini` | In the same folder: a built-in theme by name (`catppuccin-mocha`, the default, `catppuccin-macchiato`, `catppuccin-frappe`, `catppuccin-latte`, `tokyo-night`, `gruvbox-dark`, `nord` or `rose-pine`), and any colour of it changed. See [colours.md](colours.md). |
| The state folder | What this machine remembers about stories, never written into them: where each one's manuscript files are kept, and which stories agents may write to directly. |

| Folder | Linux and macOS | Windows |
|---|---|---|
| Config | `$XDG_CONFIG_HOME/storypnt`, or `~/.config/storypnt` | `%APPDATA%\storypnt` |
| State | `$XDG_STATE_HOME/storypnt`, or `~/.local/state/storypnt` | `%LOCALAPPDATA%\storypnt` |

storypnt may also make these beside a story called `tides.storypnt`:

| File | What it is |
|---|---|
| `tides-draft-3.md`, and the like | A book `storypnt export` or `:export` wrote, named for the story and the draft. |
| `tides.storypnt.txt` | The story as text, from `storypnt dump`. |
| `tides-manuscript` | The folder `:files` keeps the manuscript in, unless you name another. |
| `tides.storypnt-run3.lock` | Held while run 3 is at work, so no other storypnt works on it at once. It is taken away when the run ends; one left by a storypnt that was killed holds nothing. |
| `tides.format-3.storypnt` | A story from an older storypnt is upgraded when it opens, and a copy of it as it was is kept beside it, named for its old format. |

## Environment

| Variable | What it does |
|---|---|
| `VISUAL`, `EDITOR` | The editor scenes, definitions and `providers.ini` open in, in that order. Without either, `vi`, or `notepad` on Windows. |
| `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY` | The usual place of each vendor's key, unless a model's `key_env` or `key_command` says otherwise. These three, `GOOGLE_API_KEY`, and the other variables listed in [models.md](models.md#subscriptions) are taken out of the environment of an agent program, so that it drafts on your sign-in and bills nothing by the token. |
| `ALL_PROXY`, `HTTPS_PROXY`, `HTTP_PROXY`, `NO_PROXY` | The proxy for calls to a hosted model: the first of the first three that is set, for every call, and `NO_PROXY` for hosts reached directly. Each may be in lower case. A model on this machine is never called through one. |
| `NO_COLOR` | When set and not empty, no colour. |
| `TERM`, `COLORTERM` | How many colours the terminal can show; each theme steps down to fit. `TERM=dumb` means no colour. |
| `WT_SESSION` | Set by Windows Terminal, which shows every colour. |
| `STORYPNT_HOME` | One folder for storypnt's own files on every system: `providers.ini` and `colors.ini` in it, and what this machine remembers about stories in `state` inside it. It moves files, never trust: an agent's allowance, models and routing come only from the per-user folder your system reports. |
| `XDG_CONFIG_HOME`, `XDG_STATE_HOME` | Where the config and state folders are, on Linux and macOS. |
| `APPDATA`, `LOCALAPPDATA` | Where the config and state folders are, on Windows. |
| `HOME` (`USERPROFILE` on Windows) | Your home folder: what `~` means in a place given to `:files` or `:export`, and on Linux and macOS where the folders are when the XDG variables are not set. |

## Exit status

0 on success, 1 on failure, and 2 for arguments storypnt cannot read. A
failure is reported on standard error, on a line that starts `storypnt:`;
arguments it cannot read print the usage there instead, and a value it
cannot read, such as `--budget abc` or an unknown `--format`, a line
saying which. A missing story's line says how to make it. `storypnt check` also exits with 1 when it finds
anything, and `storypnt run` when a run ends without finishing.

Standard output holds the answer and nothing else. What storypnt says on
the way there goes to standard error: `run`'s plan and progress, and any
question it asks, such as `run`'s and `config`'s. Times are UTC: with
`--json`, as RFC 3339 (`2026-12-11T22:20:05Z`).

## Examples

Start a story and open it:

```sh
storypnt new tides
storypnt tides.storypnt
```

Set up a model, then draft the book without the terminal view, within five
dollars:

```sh
storypnt config set opus --api anthropic --model claude-opus-5-5
storypnt run tides.storypnt --budget 5
```

Write an ebook, a manuscript to submit, and a record of who wrote it:

```sh
storypnt export tides.storypnt --format epub
storypnt export tides.storypnt --format docx
storypnt authorship tides.storypnt > tides-authorship.txt
```

Keep the story in git as text, and make a story file of it again:

```sh
storypnt dump tides.storypnt
storypnt load tides.storypnt.txt --out again.storypnt
```

## See also

[keys.md](keys.md) for every key, [colours.md](colours.md) for
`colors.ini`, [models.md](models.md) for `providers.ini`,
[agents.md](agents.md) for `storypnt mcp`, [books.md](books.md) for what
`storypnt export` writes, and [writing.md](writing.md) for prose.
