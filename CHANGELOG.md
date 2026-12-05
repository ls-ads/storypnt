# Changelog

All notable changes to storypnt are documented in this file.
This project follows [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- The project's first files: `storypnt --help` and `storypnt --version`,
  their tests, and CI on Linux, macOS and Windows.
- `storypnt new STORY` makes a story file and `storypnt STORY` opens it.
  `new` adds the `.storypnt` ending when the name has none, and never
  replaces a file.
- The World view, in two panes: a list of everything in the story grouped by
  kind, and beside it the sheet of the object under the cursor. Characters
  and places are built in.
- Three sorts of field: a line of text, a choice from a list, and a dial
  from 0 to 10 that shows the words for its setting.
- Vim keys: `j` `k` with counts, `gg` `G` (with a count, to that line),
  `Ctrl-d` `Ctrl-u`, `l` `h`, `a`, `dd`, `u`, `Ctrl-r`, and `?` for the keys
  of the pane in focus.
- Pasting into a prompt puts the text in as one line. Where the terminal
  marks a paste as one (not the Windows console), a paste anywhere else does
  nothing, and is never run as keys. Keys that arrive together with the
  Enter that answers a prompt are dropped, with a note saying so.
- No save step: a change is on disk the moment it is made. Undo and redo
  reach across sessions, so quitting loses neither. A deleted object comes
  back with everything it held.
- The story file, format 1. It is a single SQLite database: nothing sits
  beside it once it is closed, it opens unchanged on Linux, macOS and
  Windows, and other programs can query it. A story written by a newer
  storypnt is turned away with an explanation and is not modified.
- Catppuccin Mocha colours on the terminal's own background, stepping down
  for 256-colour terminals and for `NO_COLOR`.
- The whole story model: arcs, events, chapters and parts, scenes,
  impacts, relationships held each way, facts and which characters know
  them, techniques, topics and content notes, beside characters and
  places.
  Kinds and fields of the author's own, made in place or by editing a
  kind's definition as text in the editor (`E`, `:kind`, `:define`).
- More sorts of field: long text written in the editor, numbers, tags,
  yes-or-no, points in story time, and references to other objects (`gd`
  follows one, `Ctrl-o` comes back).
- Static and dynamic characters and relationships: events change only the
  dynamic ones, a field can be held static, and `@` shows every value as
  it is just after any event you pick. An object can be locked (`L`).
- The Plot view: events in telling order or story time (`t`), arcs as
  lanes, magnitude and tension turned in place, events moved with `J` `K`
  or cut and put back with `dd` `p` `P`, chapters folded, an event's
  impacts (`i`), what caused it (`c`), fortune lines, and `:knows`, who
  knows what at an event.
- Content levels for violence, sexual content, real-world politics and
  strong language, set on anything from the whole book to a single
  event, with a ceiling on the book or on any part or chapter. A level
  above its ceiling shows both numbers, and which ceiling holds it, on the
  sheet and in the plot (`C`). `:content` lists the content notes, and
  which chapters carry each.
- The Draft view: parts, chapters and scenes with their words against
  targets, a reading pane, and `e` to write a scene in the author's own
  editor. Each save is a new version of the scene (`v` lists them); `s`
  marks a scene final. Word targets for the book, parts, chapters and
  scenes, shared out to the levels that have none.
- Prose is plain text with a small part of Markdown: emphasis, quoted
  blocks, verse and scene breaks. The reading pane shows it set out, and
  the README says how to write it.
- Versions of the story's state (`:version`, `:versions`, `:compare`) and
  of the whole book (`:draft`, `:drafts`).
- Undo that never loses anything: changing something while changes are
  undone grows a new branch, `g-` `g+` walk every state the story has
  passed through, oldest first, and `:branches` shows the end of each
  branch.
- Search with `/`, `n` and `N` in every pane. Marks: `m` and a letter,
  then `'` and the letter to come back, from any view. `y` copies what is
  under the cursor.
- A character made dynamic that no impact has moved yet is flagged at
  the top of the summary on their sheet.
- A change made to the story by another program shows at the next key.
- A test of speed on a big story: 2,000 objects, with 500,000 words of prose
  (`cargo test --release --test perf -- --ignored`).

### Changed

- The story file is format 2. A format 1 story is upgraded when it opens,
  and a copy of it as it was is kept beside it.
