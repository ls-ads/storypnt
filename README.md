# storypnt

storypnt is a story-writing harness: keep your story as data, shape the plot,
and have any AI model write the draft. In your terminal, beside your editor,
and for your AI agent.

> **Status: early.** The first piece works: a story file, and a terminal
> view where you keep characters and places and tune them. No model writes
> anything yet. "Where it is going" below is the plan, not a list of
> features.

## What works now

Build it (see below), then:

```sh
storypnt new mybook        # makes mybook.storypnt
storypnt mybook.storypnt   # opens it
```

It opens on the World view. One pane lists everything in the story, grouped
by kind; the other is the sheet of whatever the cursor is on.

- **Fields you tune.** A sheet is made of lines of text, choices from a
  list, and dials from 0 to 10. A dial spells out what its setting means (7
  on a character's agency reads "makes things happen"), because a number on
  its own tells nobody much.
- **Nothing to save.** Every change is written to the file as you make it.
  Undo goes all the way back to the empty story, and still does after you
  quit and come back.
- **One file.** A story is one SQLite file. Copy it to another machine,
  Linux, macOS or Windows, and carry on. Any program that reads SQLite can
  read it.
- **Your terminal's look.** Catppuccin Mocha colours on your terminal's own
  background. `NO_COLOR` is honoured.

| Key | Does |
|---|---|
| `j` `k` | Move. A count goes first: `5j`. |
| `gg` `G` | First and last row. `12G` or `12gg` goes to row 12. |
| `Ctrl-d` `Ctrl-u` | Half a page down and up. |
| `Tab` | The other pane. |
| `l` `h` | In the list: open and close. On a dial: turn it up and down. |
| `Enter` | In the list: go to the sheet. On a field: change it. |
| `a` | Add one of the kind under the cursor. |
| `dd` | Delete the object under the cursor. |
| `u` `Ctrl-r` | Undo and redo. |
| `?` | The keys for the pane you are in. |
| `q` | Quit. |

## Where it is going

- **Your story as data.** Characters, places, plot arcs, events, world
  events and the techniques you use, such as dramatic irony or
  foreshadowing, are records with attributes you can tune. They are not
  notes buried in a document.
- **A plot you can move.** A plot view where you reorder events and change
  how much each one weighs, and see what that does to the shape of the book.
- **Any model writes the draft.** storypnt turns the story's current state
  into a manuscript with the model you choose: an API key from any major
  vendor, a model running on your own machine, or your AI subscription
  where its terms allow it.
- **Beside your editor, not instead of it.** You write and revise prose in
  your own editor. storypnt keeps the world, runs the models and checks the
  draft against what the story says is true.
- **For your AI agent.** `storypnt mcp` will give an agent such as Claude
  Code or OpenCode the same story tools you have.
- **One file per story.** Each story is a single SQLite file that you can
  copy to another machine and carry on.
- **Books out.** Export to the formats writers hand in and publish:
  manuscript, e-book and print.

It is one program, driven from the keyboard with vim keys, for Linux, macOS
and Windows.

storypnt is a sibling of [gridpnt](https://github.com/ls-ads/gridpnt) and
keeps the same rules: one binary, few dependencies, no telemetry, and your
editor stays your editor.

## Build

```sh
cargo build --release --locked
./target/release/storypnt --version
```

See also [SECURITY.md](SECURITY.md), [CONTRIBUTING.md](CONTRIBUTING.md) and
[CHANGELOG.md](CHANGELOG.md).

## Licence

GPL-3.0-only. See [LICENSE](LICENSE).
