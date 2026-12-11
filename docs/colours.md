# Colours

storypnt draws in the colours of a theme, Catppuccin Mocha unless you
choose another, on your terminal's own background. `colors.ini` chooses
the theme, and can change any of its colours on top of it.

## Where colors.ini lives

`colors.ini` sits beside `providers.ini`, in storypnt's config folder:

| System | Folder |
|---|---|
| Linux and macOS | `$XDG_CONFIG_HOME/storypnt`, or `~/.config/storypnt` when `XDG_CONFIG_HOME` is not set |
| Windows | `%APPDATA%\storypnt` |

`storypnt config path` prints where `providers.ini` is, and `colors.ini`
goes in the same folder. Without a `colors.ini`, storypnt uses the default
theme and says nothing. It reads the file when it opens a story, so a
change shows the next time you open one.

## Themes

Eight themes are built in. Name one with `theme = NAME`, by its full name
or its short one, in any case.

| Theme | Short name |
|---|---|
| `catppuccin-mocha` | `mocha`. The default. |
| `catppuccin-macchiato` | `macchiato` |
| `catppuccin-frappe` | `frappe` |
| `catppuccin-latte` | `latte` |
| `tokyo-night` | `tokyonight` |
| `gruvbox-dark` | `gruvbox` |
| `nord` | |
| `rose-pine` | `rosepine` |

`catppuccin-latte` has dark text, for a terminal with a light background.
The others have light text, for a dark one.

## Slots

Each theme fills the same twelve slots, and `colors.ini` can set any of
them.

| Slot | What it colours |
|---|---|
| `text` | Ordinary text: names, values, prose, and what you type. |
| `subtext` | Quieter text: field labels, the words beside a dial, messages on the bottom line, the story's name at the top right, quoted blocks in prose. |
| `overlay` | The quietest text: hints on the bottom line, the views not on screen in the top line, values not set, planned scenes, scene breaks, the footers of boxes. |
| `surface2` | The border of a pane without focus, the empty part of a dial, and the row under the cursor in the pane with focus. |
| `surface0` | The row under the cursor in a pane without focus. |
| `crust` | Text on a coloured badge: the number and name of the view on screen. |
| `mauve` | The accent: the border of the pane with focus and of boxes over the screen, the badge of the view on screen, the filled part of a dial, the label of a prompt, a run at work in the Run view. `accent` is another name for it. |
| `red` | Errors on the bottom line, words taken out in a comparison, runs and steps that failed. |
| `peach` | What wants your eye: STALE scenes, the badges at the bottom right (a run at work, changes to review, changes to redo), tension, words more than a tenth over a target, the marks for static, locked and cut, levels held down by a ceiling. |
| `green` | Final scenes, finished runs, applied changes, words put in in a comparison. |
| `teal` | The world tag on events, the note of the event that set a value on a sheet shown after an event, and the dial lines over the book in Plot. |
| `blue` | Headings in a brief, and the mark of an event with an impact on an arc it is not on. |

## How the file is read

- One setting to a line: `theme = NAME`, or a slot and its colour, such as
  `blue = #89b4fa`. Spaces around the `=` do not matter.
- `theme` chooses a built-in theme, and the slots change it. It is applied
  first, wherever it stands in the file; if there are several, the last
  wins. With no `theme` line, the slots change Catppuccin Mocha.
- A colour is written `#RRGGBB`: a `#` and six hexadecimal digits, in
  either case, such as `#8aadf4`.
- Names of slots and themes may be in any case.
- A line that starts with `#` or `;` is a comment, and so is the rest of a
  line after a space and a `;`. A `#` after the `=` starts a colour, so it
  cannot start a comment there.
- A heading such as `[colors]` may stand above the settings. It is passed
  over.
- Blank lines, and settings with nothing after the `=`, are passed over.

## When something is wrong

If anything in `colors.ini` is wrong, storypnt uses the default theme for
the whole file, and the bottom line names the problem until you press a
key. Your story opens as always. The message names the file, then the
first thing wrong in it, by its line, and ends `; the default colours are
used`.

| In the file | What storypnt says |
|---|---|
| `accent #8aadf4`, a line with no `=` | `` `accent #8aadf4` is not `slot = #RRGGBB` or `theme = NAME` `` |
| `theme = dracula`, a theme that is not built in | `` there is no theme `dracula`: the built-in ones are catppuccin-mocha, catppuccin-macchiato, catppuccin-frappe, catppuccin-latte, tokyo-night, gruvbox-dark, nord, rose-pine `` |
| `red = ff0000`, a colour without its `#` | `` `ff0000` for `red` is not a colour: write it as #RRGGBB `` |
| `purple = #cba6f7`, a slot there is not | `` there is no colour `purple`: the slots are text, subtext, overlay, surface2, surface0, crust, mauve (or accent), red, peach, green, teal and blue `` |

A file storypnt cannot read at all is reported the same way, as
`cannot read`, the file, and why.

## Fewer colours

Not every terminal shows every colour. storypnt works out what yours shows
from the environment, taking the first of these that holds:

| What storypnt finds | What it shows |
|---|---|
| `NO_COLOR` set, and not empty | No colour. |
| `TERM` set to `dumb` | No colour. |
| `COLORTERM` holding `truecolor` or `24bit` | Every colour as written. |
| `WT_SESSION` set, as Windows Terminal sets it | Every colour as written. |
| A `TERM` such as `xterm-direct`, whose name ends in a hyphen and `direct` | Every colour as written. |
| A `TERM` holding `256color`, such as `xterm-256color` or `tmux-256color` | The nearest of 256 colours. |
| None of these | Every colour as written on Windows, and the nearest of 256 colours elsewhere. |

With 256 colours, each colour of the theme becomes the nearest in the
standard palette's colour cube or its ramp of greys. The first 16 colours
of the palette, which your terminal's own theme sets, are never used.

There is no step for 16 colours. A terminal that shows only 16 is sent the
256-colour step, or every colour on Windows; where that does not show
well, set `NO_COLOR` to turn colour off.

With no colour, text is drawn in your terminal's own colours, and the
highlights that a background marks use reverse video and underline
instead:

| Highlight | With colour | With no colour |
|---|---|---|
| The view on screen, in the top line | `crust` on `mauve`, in bold | Reverse video, in bold |
| The row under the cursor, in the pane with focus | `surface2` behind it | Reverse video |
| The row under the cursor, in a pane without focus | `surface0` behind it | Underlined |

In a comparison, words taken out are struck through and words put in are
underlined, with colour or without.

```sh
NO_COLOR=1 storypnt tides.storypnt
```

## Backgrounds

storypnt paints no background but its highlights: the badge of the view on
screen, and the row under the cursor, in a pane or in a box over the
screen. Everything else is drawn on your terminal's own background,
transparent or not. A theme chooses the colours of text and lines, never
of the window behind them.

## An example

```ini
# colors.ini, in the folder storypnt config path names
[colors]
theme = nord
accent = #8aadf4 ; the focused border, the dials, the prompt
red = #ff6c6b
```

This takes Nord, then gives it another accent and another red. Every other
slot keeps Nord's colour.
