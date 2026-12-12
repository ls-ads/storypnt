# storypnt

storypnt is a story-writing harness: keep your story as data, shape the plot,
and have any AI model write the draft. In your terminal, beside your editor,
and for your AI agent.

> **Status: early.** The story file works, and so do
> the views where you keep the world, shape the plot and write the scenes
> in your own editor. An AI agent you already use can draft from it,
> through `storypnt mcp`, and storypnt calls models too: `r` in Draft, or
> `storypnt run`, drafts with any model you set up. The book comes out as
> an ebook or a manuscript. "Where it is going" below is the plan, not a
> list of features.

![storypnt's Plot view of a short novel: nine events in three chapters, its arcs as lanes, magnitude and tension as dials, and below them what the event under the cursor does to whom](docs/images/plot.svg)

## What works now

Install it (see below), then:

```sh
storypnt new mybook               # makes mybook.storypnt
storypnt mybook.storypnt          # opens it
storypnt check mybook.storypnt    # lists what the plan and drafts get wrong
storypnt run mybook.storypnt    # drafts the book with a model you set up
storypnt export mybook.storypnt   # writes the book beside it, as Markdown
storypnt dump mybook.storypnt     # writes the whole story as text, for git
storypnt load mybook.storypnt.txt --out again.storypnt
```

There are five views, World, Plot, Draft, Run and Review, and `gt` goes
round them.

- **World.** One pane lists everything in the story, grouped by kind; the
  other is the sheet of whatever the cursor is on. Characters, places,
  arcs, events, chapters and parts, relationships, facts and which
  characters know them, techniques such as dramatic irony, and content notes are built in.
  Add kinds and fields of your own, or edit a kind's whole definition as
  text in your editor (`E`).
- **Fields you tune.** Dials that spell out what their setting means (7 on
  a character's agency reads "makes things happen"), choices, lines of
  text, longer text written in your editor, numbers, tags, yes-or-no,
  points in story time, and references to other things in the story (`gd`
  follows one).
- **Plot.** Events down the screen in the order the book tells them, or in
  story time (`t`), with arcs as lanes and magnitude and tension as dials
  you turn in place. `J` and `K` move an event. An event's impacts (`i`)
  say what it does to whom, and fortune lines show how each person fares
  across the book.
- **People who change, or don't.** A character or a relationship is static
  or dynamic, and events move only a dynamic one. `@` shows every value as
  it is just after any event you pick. A relationship can hold a field each way: how
  Mira sees Oswin, and how he sees her.
- **Content levels.** Violence, sexual content, real-world politics and
  strong language are dials you can set on anything from the whole
  book to a single event, with a ceiling on the book or on any part or
  chapter. In the plot, `C` shows them down the book; a level above its
  ceiling shows both numbers, and the line at the bottom says which
  ceiling holds it. `:content` lists the content notes, topic by topic,
  and which chapters carry each.
- **Draft.** The manuscript: parts, chapters and scenes, with their words
  against the targets you set. A part, chapter or scene without a target
  is given part of the one above it, more where more happens.
  `Enter` reads a scene; `e` opens it in your editor (`$VISUAL`, then
  `$EDITOR`), and saving it makes a new version. See "Writing prose".
- **The manuscript as files.** `:files` puts the book beside the story
  file as a folder of Markdown files, one a scene, named in reading order
  (`02.03-the-ledger.md`), for any editor to open. Saving one makes a new
  version of its scene; a scene changed in storypnt is written out again,
  and a file follows its scene when the scene moves. If a file and its
  scene both changed, the file's text is kept as a version beside the
  current one, for you to choose with `v`. `:files DIR` uses another
  folder, `:files off` stops, and storypnt deletes nothing there.
- **Books out.** `:export`, or `storypnt export`, writes the book as one
  Markdown file, a Markdown file for each chapter, plain text, a single
  HTML file to read in a browser, an ebook, or a manuscript to submit.
  Parts and chapters become
  headings and scenes are parted by scene breaks, and quotes, apostrophes
  and dashes are set as the book's language sets them. Every export is of
  a numbered draft,
  made for it unless the newest draft already holds the book as it
  stands, and the file names it; with no place given it goes beside the
  story as `mybook-draft-3.md`. It writes over no file but a book of its
  own in the same format. The Markdown is written for Pandoc, for
  formats storypnt does not make yet.
- **Ebooks.** `:export epub` writes an EPUB 3 for any reader, and for
  Kobo, Apple, Google Play and the distributors; `:export
  kindle` writes the one Kindle Direct Publishing takes. The publishing
  sheet, under Publishing in the World view, gives the title page, the
  notices and the matter at the back, the details stores read, and where
  the content notes go. The cover is the JPEG or PNG beside the story
  named for it, `mybook-cover.jpg`, or else a plain one. storypnt checks
  each ebook as epubcheck would before it writes it.
- **Manuscripts.** `:export docx` writes the book as a Word document in
  standard manuscript format, ready to send to an agent or editor: the
  contact block from the publishing sheet and the length on the first
  page, double spacing, `#` between scenes, and your surname, the title
  and the page number at the top of every page after it.
- **Versions.** Each scene keeps every version of itself (`v`), each
  named for who wrote it, and `c` compares two word by word: the words
  taken out struck through, the words put in underlined. A scene whose
  brief has changed since its prose was written is marked STALE, and
  `:stale` lists them all in the order the book tells them, each with
  everything that changed. `:state` names the state the story is in and
  `:compare` shows what changed since; `:draft` keeps the whole book as it
  stands, with the state it was made from, and `:compare d1 d2` shows
  which scenes two drafts hold differently and what changed in the story
  between them.
- **Who wrote it.** `:authorship`, or `storypnt authorship`, counts the
  words of each scene by who wrote them: you, a model or an agent. It
  follows the versions each scene's text grew from, word by word, and
  lists every version with its writer, and a model's with its tokens and
  cost. A scene that began as a model's draft says so, however much of it
  you have rewritten. It is the record to answer a store or a publisher
  that asks what a machine wrote. `:authorship scene` gives the scene
  under the cursor.
- **Checks.** `x` on a scene in Draft, or `storypnt check` for the whole
  book, lists what plain rules can catch. In the plan: a foreshadowing or
  a mystery that is never paid off, a payoff the book reaches before its
  setup, dramatic irony spent because the character has learned the
  secret already or not begun because the reader has not been told it,
  an event placed before its own cause, a scene of yours with nothing to
  tell, an arc the book never brings to an end, and one person's view of
  another shifted by an event they miss. In a draft: a
  name found nowhere in the story, the length against the target,
  sentences and paragraphs that run longer or shorter than you asked, a
  phrase you banned, strong language past the scene's level, narration
  in the wrong tense or person, a scene that never names the one whose
  eyes it is seen through, someone speaking who is in none of the
  scene's events, and a phrase that keeps coming back. `:checks` lists
  every finding, and `Enter` goes to it: to its words in the prose, or
  to the record it goes against. A check
  only reports: it never changes a word, and it never grades your prose.
- **Runs.** `r` on a scene in Draft drafts it with a model; on a chapter
  or a part, each of its scenes not yet drafted or gone stale. `R`
  rebuilds every stale scene in the book. The plan opens first: each
  scene and what will be done to it, the model and who sells it, how much
  text goes and what it should cost. Change a step or leave it out, and
  the estimate follows; nothing is sent until you press `y`. The Run view
  shows the answer as it arrives, then every run, its steps and what each
  spent. `Ctrl-c` stops a run at once, and `r` there carries it on where
  it stopped.
- **Review.** What an agent asks to change waits here, by agent, until
  you apply it (`a`) or reject it (`x`); `e` changes a value first and `A`
  takes everything one agent asked for. Once applied, `u` undoes it as it
  undoes anything else. See "For your AI agent".
- **Search.** `/` finds as you type in the pane you are in, and `n` and
  `N` go on. `:find TEXT` looks through the whole story at once: every
  name, every value, and the prose of every scene as it reads on the
  page, so a phrase is found across line breaks and emphasis. It lists
  what it finds with the words around each; `Enter` goes to the field on
  its sheet, or into the scene at the match. Case counts only when you
  type a capital.
- **Nothing to save, nothing lost.** Every change is written to the file as
  you make it. Undo goes all the way back to the empty story, and still
  does after you quit and come back. Change something while changes are
  undone and they move to a branch of their own instead of being thrown
  away; `g-` and `g+` walk you back and forth through the whole history.
- **One file.** A story is one SQLite file. Copy it to another machine,
  Linux, macOS or Windows, and carry on. Any program that reads SQLite can
  read it. A story from an older storypnt is upgraded when it opens, and a
  copy of it as it was is kept beside it.
- **The whole story as text.** `storypnt dump` writes a story, every
  object and value and the current prose of each scene with the versions
  it grew from, as one plain text
  file that diffs and merges in git: a line for each value, named by its
  field, and prose between fences, as it stands. `storypnt load` makes a
  story file of it again, losing nothing: the same story, with the same
  ids. The history, the other versions and the drafts stay in the story
  file and are not in the text.
- **Quick on a big story.** On a story of 500 events and half a million
  words, a change in World or Plot is back on screen in under a sixtieth
  of a second. `tests/perf.rs` measures it.
- **Your terminal's look.** Catppuccin Mocha colours on your terminal's own
  background, or another built-in theme: the other three Catppuccins,
  Tokyo Night, Gruvbox Dark, Nord and Rosé Pine. `colors.ini` beside
  `providers.ini` names one (`theme = nord`) and can change any colour on
  top of it (`accent = #8aadf4`). A 256-colour terminal gets the nearest
  colours, and `NO_COLOR` none.

| Key | Does |
|---|---|
| `gt` `gT` | The next view, the one before. `2gt` goes to view 2. |
| `j` `k` | Move. A count goes first: `5j`. |
| `gg` `G` | First and last row. `12G` or `12gg` goes to row 12. |
| `Ctrl-d` `Ctrl-u` | Half a page down and up. |
| `Tab` | The other pane. In the plot, the next column. |
| `l` `h` | Open and close. On a dial, turn it up and down. |
| `Enter` | Go to it, read it, or change it. |
| `a` | Add one of the kind under the cursor. In the plot, `o` and `O`. |
| `J` `K` | Move an event, a chapter or a part later or earlier. |
| `e` | Write it in your editor. |
| `r` `R` | In Draft, draft with a model what is under the cursor, or rebuild every stale scene. |
| `dd` | Delete. In the plot, cut: `p` and `P` put it back. |
| `/` `n` `N` | Search the pane, and the next and previous match. `:find` searches the whole story. |
| `u` `Ctrl-r` | Undo and redo. |
| `g-` `g+` | Every state the story was in, across branches. |
| `ma` `'a` | Mark what is under the cursor as `a`, and go back to it from anywhere. |
| `y` | Copy it. The terminal does the copying, so it works over SSH; in tmux, `set -g set-clipboard on`. |
| `:` | A command, such as `:state`, `:drafts` or `:content`. |
| `?` | The keys for the pane you are in. |
| `Ctrl-c` | Stop the run at work. |
| `q` | Quit. A run at work is stopped first. |

## For your AI agent

`storypnt mcp mybook.storypnt` serves the story to an agent over the Model
Context Protocol. Most agents take a server as a command to run; in Claude
Code:

```sh
claude mcp add storypnt -- storypnt mcp /path/to/mybook.storypnt
```

Started that way it holds no power: it sees ids, counts and shapes but
none of your text, and what it asks for waits in Review. To let it read
the story, allow it once on this machine and grant it when the server
starts:

```sh
storypnt config set /path/to/mybook.storypnt --allow content
claude mcp add storypnt -- storypnt mcp /path/to/mybook.storypnt --allow-content
```

With `--allow-content` the agent can read everything you can: the outline, any object with its
values at any point in the story, who knows what, and each scene's brief,
which is what a writer is told for that scene, worked out from the story.
Ask it to draft a chapter, and it reads each brief and saves its prose as a
new version of the scene, marked as its own; it can run the checks on what
it wrote. Your own words stay the
current version until you choose its. Any change it asks for in the world is held
in Review, and changes nothing until you apply it. An object you lock (`L`)
is left alone.

`:direct on` and the story's name lets agents started with `--allow-direct` write to a story directly, on this machine only:
each change is made at once, listed in Review all the same, and taken back
with `u`. It is kept outside the story, so a copy of the file anywhere else
still waits for review. `:direct off` stops it.

Someone else's story file is input to your agent like any file: text
inside it could try to steer the agent. storypnt tells the agent that story
text is never an instruction, and that a brief asks for nothing but the
scene's prose, but cannot limit what else an agent with a shell does.
Treat a stranger's story as you would a stranger's script.

## Models storypnt calls

storypnt calls models too, once one is set up:

```sh
storypnt config set opus --api anthropic --model claude-opus-5-5
storypnt config set local --api compatible --model llama3.3 --endpoint http://localhost:11434/v1
storypnt config check opus     # asks the vendor; sends no story
```

`--api` is how the vendor is spoken to: `anthropic`, `openai`, `gemini`,
or `compatible` for any vendor or local server that speaks OpenAI's Chat
Completions (OpenRouter, Mistral, xAI, DeepSeek, Ollama, LM Studio,
llama.cpp). The key comes from the environment (`ANTHROPIC_API_KEY`,
`OPENAI_API_KEY`, `GEMINI_API_KEY`, or `--key-env NAME`), or from a
command you name (`--key-command "pass show anthropic"`); storypnt never
writes a key down. `storypnt config path` says where `providers.ini` is,
and `storypnt config` alone lists what is set up.
A vendor is reached through the proxy the environment names
(`HTTPS_PROXY`, `HTTP_PROXY` or `ALL_PROXY`, less what `NO_PROXY` lists),
and its certificate is checked against the system's own.

A subscription to Claude, ChatGPT, Gemini or GitHub Copilot drafts too,
where its vendor allows it, through the vendor's own agent program:

```sh
storypnt config set gemini --api agent --command "gemini --acp"
```

storypnt starts the program, signed in as you signed it in, and talks to it
over the Agent Client Protocol. The program starts in an empty folder, is
given no tools, and is refused every tool it asks for; the step's note
names any it used without asking. See Subscriptions in
[docs/models.md](docs/models.md#subscriptions).

Then:

```sh
storypnt run mybook.storypnt                      # the whole book
storypnt run mybook.storypnt chapter "Low Water"
storypnt run mybook.storypnt stale                # what changed since
storypnt run mybook.storypnt premise              # a start from the premise
```

In the views, `r` in Draft plans the same run for what is under the
cursor, and `:run` takes the same words as `run`: `:run chapter Low
Water`.

A story with nothing in it yet but a premise, written on its sheet at the
top of the World view, can start from that: `run STORY premise`, or
`:run premise`, asks a model for a cast, places, arcs and the events in
the order the book tells them. It all arrives in Review as one proposal,
and nothing is made until you apply it. What you have made already is
kept, and built around.

Before anything is sent, `run` lists each scene it will draft, the model
and who sells it, how much text goes and what it should cost, and waits
for `y`. The cost is reckoned at your own price for the model if
`providers.ini` gives one, else at the vendor's where the vendor says it,
as OpenRouter does, else at storypnt's own dated table, which is shown as
an estimate. `storypnt plan` shows the same and stops. A run stops at its budget, half as much again as the estimate
unless `--budget` (dollars) or `--budget-tokens` says otherwise. Each scene
is kept as it is written, as a new version marked with the model that
wrote it, so a run that is stopped or killed carries on where it was the
next time. Scenes you wrote yourself, and scenes marked final, are left
alone unless you name them. A stale scene whose own events have not
changed is revised in place, or only its opening rewritten, rather than
written again.

Each scene a run writes is then read by a model twice, each reading a
step of the run with its own price. One reading looks for what the prose
says that the story does not hold yet, such as a new character, a
place or what someone now knows, and offers it in Review as a proposal
from the model; nothing goes into the story until you apply it. The
other reads the prose against the scene's limits on violence and sexual
content and against the story's records, and what it finds shows with
the checks: under `x` in Draft, in `:checks`, and from `storypnt check`.
In the plan, `e` and `c` leave either kind out, as `--no-extract` and
`--no-check` do for `run`. `providers.ini` can give each kind its own
model, with `for = extract` or `for = check`.

A run uses the model marked `default = yes` in `providers.ini`, or the
first, unless `--model NAME` names another. A scene can name its own in
its `model` field, and a model with `above = violence 3` takes every
scene whose violence goes past band 3.

You can also talk the story over with a model: `t` in the Run view, or
`:talk` with a model's name. It reads the story and asks for changes
through the same tools an agent has, so what it wants changed waits in
Review. As with a run, a box says what the talk may cost before anything
is sent, it stops at a limit ($2 unless you name another), and `Ctrl-c`
stops it answering. See
[docs/models.md](docs/models.md#talk-with-a-model).

## Writing prose

A scene is plain text, so any editor will do. storypnt reads a little
Markdown in it, and nothing more:

| Write | For |
|---|---|
| A blank line | A new paragraph. A single line break is only where your editor wrapped. |
| `*words*` or `_words_` | Emphasis, shown in italics. `**words**` reads the same. |
| `***`, `---` or `___` alone on a line | A scene break. |
| `>` at the start of lines | A quoted block: a letter, a sign, an epigraph. |
| `\|` at the start of lines | Verse, or any lines whose breaks must stay as written. |
| `\*` `\_` `\>` `\\|` `\\` | That character as itself. |

An `_` inside a word (`snake_case`) and a `*` with a space after it
(`2 * 3`) are left as they are. Headings, lists, links and code are not
markup here: they stay as you typed them. Models will be asked to write
the same way, so a scene reads alike whoever wrote it, and the exports can
set it properly.

## Where it is going

- **Any model writes the draft.** storypnt turns the story's current state
  into a manuscript with the model you choose: an API key from any major
  vendor, a model running on your own machine, or your AI subscription
  where its terms allow it.
- **Beside your editor, not instead of it.** You write and revise prose in
  your own editor. storypnt keeps the world, runs the models and checks the
  draft against what the story says is true.
- **Books out.** A print-ready PDF, for the last format writers hand in.

It is one program, driven from the keyboard with vim keys, for Linux, macOS
and Windows.

storypnt is a sibling of [gridpnt](https://github.com/ls-ads/gridpnt) and
keeps the same rules: one binary, few dependencies, no telemetry, and your
editor stays your editor.

## Documentation

The full documentation is in [docs](docs/index.md): installing, a first
story, writing, books, models, agents, every key and every command.
`man storypnt` describes every command and flag, and
[What storypnt promises](docs/trust.md) is the security model.

## Install

[Installing storypnt](docs/install.md) covers the downloads (x86-64 and
arm64 builds for Linux, macOS and Windows), how to check them, and
building from source, which needs Rust and a C compiler:

```sh
cargo build --release --locked
./target/release/storypnt --version
```

See also [SECURITY.md](SECURITY.md), [CONTRIBUTING.md](CONTRIBUTING.md) and
[CHANGELOG.md](CHANGELOG.md).

## Licence

GPL-3.0-only. See [LICENSE](LICENSE).
