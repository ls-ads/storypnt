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
