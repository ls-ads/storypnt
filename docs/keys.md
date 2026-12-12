# Keys

storypnt is driven from the keyboard, with vim's keys. `?` shows the keys
of the pane you are in, then the keys that work everywhere. This page lists
them all, view by view. The command line is in [cli.md](cli.md).

A count goes before a key: `5j` moves five lines, and `12G` goes to line
12. A count has up to five digits, and a leading `0` is not one. What you
have typed of a count or a two-key command shows at the right of the bottom
line, and `Esc` lets go of it.

## Everywhere

| Key | What it does |
|---|---|
| `gt` | The next view. |
| `gT` | The view before. |
| `1gt` to `5gt` | View 1 to 5: World, Plot, Draft, Run, Review. |
| `j` `k` | Down, up. Down and Up do the same. |
| `gg` `G` | The first line, the last. `12G` or `12gg` goes to line 12. |
| `Ctrl-d` `Ctrl-u` | Half a page down, up. |
| `Ctrl-w h` `Ctrl-w l` | The first pane, the second: the list and the sheet in World, the events and their impacts in Plot, the list and the scene in Draft, the runs and the steps in Run. Left and Right after `Ctrl-w` do the same. |
| `Ctrl-w w` | The other pane. |
| `Tab` `Shift-Tab` | The other pane, in every view that has two. |
| `/` | Search this pane. The cursor goes to the first match as you type, and `Esc` takes it back to where it was. |
| `n` `N` | The next match, the one before. The search goes round from the end to the start. |
| `u` `Ctrl-r` | Undo and redo, back to the empty story, across sessions. |
| `g-` `g+` | Move back and forth through each state the story has passed through, across the branches of its history. |
| `ma` | Mark what is under the cursor as `a`: an object in World, an event in Plot, a scene in Draft. Any letter from `a` to `z` will do. |
| `'a` | Go back to mark `a`, from any view. A backtick in place of the quote does the same. |
| `Ctrl-l` | Read the story again from its file and draw the whole screen afresh, as after something else has drawn over it. |
| `?` | The keys of the pane in focus, then these. |
| `Ctrl-c` | Stop the run at work. The call ends at once, and nothing of the answer it was writing is kept. With nothing at work, quit, as `q` does. |
| `q` | Quit. Every change is already saved. A run at work is stopped first, and `q` again quits at once. |
| `Esc` | Let go of a count, or of the first key of a two-key command. |

A colon opens the command line at the bottom: see "The : line" below.

A search ignores case unless you type a capital, and straight and curly
quotes find each other. Marks last until you quit. Going to a mark on an
object in World works as `gd` does, so `Ctrl-o` comes back.

`y` copies, in each view, what the tables below say. storypnt asks your
terminal to do the copying, so it works over SSH too, where the terminal
allows it; under tmux, tmux's `set-clipboard` option must be on. Text of
more than 75 KB is not sent, and storypnt says so.

## World: the list

The list on the left: every kind of thing, and the things themselves.

| Key | What it does |
|---|---|
| `j` `k` | Down, up. `5j` moves five lines. |
| `gg` `G` | The first line, the last. `12G` or `12gg` goes to line 12. |
| `Ctrl-d` `Ctrl-u` | Half a page down, up. |
| `l` `h` | Open a kind, or step into it; step out, or fold it. Right and Left do the same. |
| `Enter` | Fold or unfold a kind. On an object, go to its sheet. |
| `Tab` | The sheet. `Shift-Tab` and `Ctrl-w l` do the same. |
| `a` | Add one of the kind under the cursor. For a relationship, you pick the two people. |
| `dd` | Delete the object under the cursor. `u` brings it back. |
| `L` | Lock it against models and agents, or unlock it. |
| `y` | Copy its name. |
| `E` | Edit the kind's definition in your editor. |
| `@` | Show values as they stand after an event. |

## World: the sheet

The sheet on the right: the fields of the object under the cursor, one to a
line.

| Key | What it does |
|---|---|
| `j` `k` | Down, up. `5j` moves five fields. |
| `gg` `G` | The first field, the last. |
| `Ctrl-d` `Ctrl-u` | Half a page down, up. |
| `l` `h` | Turn a dial up, down. `5l` turns it up five. Right and Left do the same. |
| `Enter` `e` | Edit the field: a line to type, a pick from a list, or your editor, as the field is. On a dial, type its number. On a line that points somewhere, go there. |
| `Space` | Turn a yes-or-no over. |
| `gd` | Go to what the field points at. If it points at several, pick one. |
| `Ctrl-o` | Come back from where `gd` went. |
| `a` | Add a field of your own to this kind. |
| `dd` | Remove a field of your own. A built-in field stays: `Enter` and an empty value clears it. |
| `s` | Hold the field static on a dynamic character, so no event changes it. `s` again lets it change. |
| `L` | Lock the object against models and agents, or unlock it. |
| `y` | Copy the value. |
| `E` | Edit the field's definition in your editor. |
| `@` | Show values as they stand after an event. |
| `Tab` | The list. `Shift-Tab` and `Ctrl-w h` do the same. |

`@` lists the events in story time, with the opening, before any event, at
the top. Pick one, and the sheet gives every value as it is just after
that event. An edit still changes the opening value. `@@` goes back to the
opening values.

## Plot: events

The plot: events down the screen, arcs as lanes, and magnitude and tension
as dials.

| Key | What it does |
|---|---|
| `j` `k` | Move between events. `5j` moves five. |
| `J` `K` | Move it later, earlier. `5J` moves it five. On a chapter's heading, move the chapter. In story time, move the event in time. |
| `v` | Select several: move, then `J` `K` or `dd` act on them together. `v` again lets go. |
| `dd` | Cut the event, or the events selected. |
| `p` `P` | Put what was cut after, before the event under the cursor. |
| `h` `l` | Lower, raise the dial lit in the heading. Left and Right do the same. |
| `w` `b` | The next column, the one before: the arc lanes, then the dials. `0` goes to the first. |
| `Space` | On a lane: the event joins that arc, or leaves it. |
| `i` `Tab` | Its impacts, in the pane below. `Shift-Tab` does the same. |
| `o` `O` | A new event after, before this one. |
| `c` | Tick the earlier events that caused it. |
| `t` | Telling order, or story time. `↶` flags a flashback or a flash-forward. |
| `C` | The content dials in place of magnitude and tension, or back. |
| `zc` `zo` `za` | Fold, open, or turn over this chapter. |
| `zM` `zR` | Fold every chapter, open every chapter. |
| `Enter` | The event's whole sheet, in World. On a chapter's heading, fold it or open it. |
| `gs` | The scene that tells it, in Draft. |
| `y` | Copy its summary. |
| `Esc` | Let go of the selection. With nothing selected, let go of what was cut: `u` brings it back. |

A chapter is not cut with `dd`: delete it from its sheet in World.

## Plot: impacts

The pane below the plot: what the event does to someone or something.

| Key | What it does |
|---|---|
| `j` `k` | The next impact, the one before. |
| `a` | A new impact: pick who or what it is on, a character, relationship, arc, group, place or item. |
| `h` `l` | Worse off, better off, from −5 to +5. Left and Right do the same. |
| `e` | What changes, in a few words. |
| `f` | A field of theirs it changes, and to what: `+2` or `−1` moves a dial, and anything else is the new value. It works on someone or something dynamic. |
| `dd` | Remove the impact. |
| `Enter` | Its whole sheet, in World. |
| `Esc` `i` `Tab` | Back to the events. |

A brief shows the story as it stands when its scene begins. So something
gained partway through the book, an item or a mark, is set by the event
that brings it: leave an item's `held by` empty, and give that event an
impact on the item whose field is `held by`. Scenes before it do not show
the item, and scenes after it show it held. A mark on a character's
`appearance` is the same, with an impact on the character.

## Draft

The manuscript: parts, chapters and scenes, with their words against their
targets. A scene is planned (no prose yet), drafted (a model or agent wrote
it), edited (you wrote it) or final. It is STALE when its brief has changed
since its prose was written, and the pane on the right says what changed.

| Key | What it does |
|---|---|
| `j` `k` | Down, up. In the pane on the right, scroll. |
| `l` `h` | Open a part or chapter, or step in; step out, or fold. Right and Left do the same. |
| `Enter` | Show the scene's prose in the right-hand pane. On a part or chapter, fold it or open it. |
| `Tab` | The other pane. |
| `e` | Write the scene in your editor. Saving makes a new version. |
| `r` | Draft the scene with a model, or what a chapter or part has not drafted or has let go stale; on the book's line, the book. The plan comes first: see "A run's plan" below. |
| `R` | Rebuild every stale scene in the book. Each one's step can be changed, or left out, before `y`. |
| `b` | The brief: what a writer is told for the scene. `b` again goes back to the prose. |
| `x` | Check the scene against the story: what its draft and the plan get wrong. `Enter` there lists the findings, and goes to the words one found or the record it goes against. `x` again goes back to the prose. |
| `c` | Compare the current version with the newest other one: words taken out struck through, words put in underlined. `c` again goes back to the prose. |
| `v` | The scene's versions. `Enter` makes one current, and `c` compares the one under the cursor with the current one. |
| `s` | Mark the scene final, or not. |
| `J` `K` | On a part or chapter: move it later, earlier. |
| `y` | Copy what the pane on the right holds: the scene's prose, its brief or its findings, the newer side of a comparison, or a part's or chapter's summary. |

While you read in the pane on the right, `Tab`, `h`, Left and `Esc` go back
to the list, and `e`, `r`, `R`, `b`, `x`, `c` and `y` work as above. `v`,
`s`, `J` and `K` work from the list.

## Run

Every run of a model through the story, the newest first, and the steps of
the run under the cursor: what each did, how it ended, what it spent. While
a run works, its answer shows under its steps as it arrives.

| Key | What it does |
|---|---|
| `j` `k` | Down, up. |
| `Tab` | The steps, or the runs. |
| `l` `h` | The steps, the runs. Right and Left do the same. |
| `Enter` | On a run, its steps. On a step, its scene, in Draft; on the step of a `premise` run, Review. |
| `r` | Carry on the run under the cursor where it stopped. |
| `t` | Talk the story over with a model: what the talk sends and may cost shows first. Once a talk is open, say something more in it. |
| `T` | Read the whole talk. |
| `Ctrl-c` | Stop the run at work, or the model answering in a talk. The call ends at once, and nothing of the answer it was writing is kept. |

`:run` plans a run by name: `:run book`, `:run stale`, `:run chapter` NAME,
`:run part` NAME, `:run scene` NAME, or `:run premise` for a starting state
from the premise. `r` and `R` in Draft plan them too.

## A talk

`t` in Run, or `:talk`, offers a talk with a model in a box over the
screen: the model and who runs it, what the first call should cost, and
where the talk stops. Nothing is sent until you press `y`.

| Key | What it does |
|---|---|
| `y` | Begin the talk, and open the line for what to say. It must be pressed by itself. |
| `m` | Offer the talk with the next model set up. |
| `Esc` | Leave: nothing is sent. `q`, `n` and `Ctrl-c` do the same. |

What you say goes when you press `Enter`, and the answer shows under the
talk's steps as it comes. [Models](models.md#talk-with-a-model) says more.

## A run's plan

Before a run starts, its plan opens in a box over the screen: what the run
covers, each model and who sells it, how much text goes, what it should
cost and where it stops, then each step and why. Nothing is sent until you
press `y`, and the estimate follows every change you make.

| Key | What it does |
|---|---|
| `y` | Start the run. It must be pressed by itself: a `y` that comes with other keys, as in a paste, starts nothing. |
| `j` `k` | The next step, the one before. Down and Up do the same. |
| `l` `h` | Change what the step does. A scene with prose can be drafted again, revised, seamed or kept, or left out; a scene with none can be drafted or left out; a reading is in the run or out of it. Right and Left do the same. |
| `Space` | Leave the step out, or put it back. |
| `e` | Leave out every reading for what the scenes established, or put them back. |
| `c` | Leave out every reading against the limits and the records, or put them back. |
| `m` | Plan it again with the next model set up, keeping the changes you made. |
| `Esc` | Leave the plan: nothing is sent. `q`, `n` and `Ctrl-c` do the same. |

| Step | What it does |
|---|---|
| draft | Write the scene from its brief. |
| revise | Change only the passages that its brief's changes reach. |
| seam | Rewrite only its opening, so it follows on from the scene before, which now ends differently. |
| keep | Leave its words as they are, marked as built from the story as it stands. It costs nothing. |
| extract | Read the prose for what it established that the story does not hold, and offer that in Review. |
| check | Read the prose against the scene's limits and the story's records. |
| outline | For `premise`: propose a starting state from the story's premise, offered in Review. |

A run carried on keeps the steps it was given: `y` carries it on, and
`Esc` leaves it.

## Review

What agents and models propose waits here, by proposer, until you apply it
or reject it.

| Key | What it does |
|---|---|
| `j` `k`, `gg` `G` | Move. |
| `Enter` `a` | Apply the change under the cursor. |
| `x` `d` | Reject it. On a rejected one, bring it back. |
| `A` | Apply everything waiting from this proposer. |
| `e` | On a value a waiting change sets: change it, then apply. An add or a delete is applied or rejected whole. |
| `gd` | Go to what it changes. |
| `u` | Take back the last decision made here. With none made here, undo as anywhere else. |

`:direct` on lets agents write to this story directly, on this machine
only: each change is made at once, listed here all the same, and taken back
with `u`. `:direct` off makes them propose again, and `:direct` alone says
which is in force.

## The : line

A colon opens a line at the bottom for a command. `Enter` runs it, and
`Esc` leaves it.

| Command | What it does |
|---|---|
| `:find` TEXT | Search every name, every value and the prose of every scene. A list shows what it finds, with the words around each, the first 500 at most. `Enter` goes to the field on its sheet, or into the scene at the match, and then `n` and `N` find it again in the pane. |
| `:state` [LABEL] | Number the state the story is in, with a label if you give one. If the story is as it was at the last one, nothing is made. |
| `:states` | List the numbered states. `Enter` goes back to one, and `u` undoes that. |
| `:compare` N [M] | What changed between state N and state M, or since state N. |
| `:compare` vN [vM] | In Draft: compare two versions of the scene under the cursor, or version N with the current one. |
| `:compare` dN [dM] | Compare two drafts of the book, or draft N with the book as it stands: which scenes they hold differently, and what changed in the story between them. |
| `:draft` [LABEL] | Keep the whole book as it stands as a numbered draft. |
| `:drafts` | List the drafts. `Enter` goes back to one, and `c` compares the one under the cursor with now. |
| `:branches` | Where each branch of the history ends. `Enter` goes there. |
| `:history` | Every change and every move through the history, newest first: who made each and when, and for a move such as a revert or an undo, which way it went and why. The `history` command and tool list the same. |
| `:kind` [NAME] | Add a kind of thing of your own. Without a name, it asks for one: the name for one of it, such as ship. |
| `:define` [KIND] | Edit a kind's definition in your editor, the kind found by its name, its plural or its key. Without one, in World: the kind under the cursor in the list, or the field under the cursor on the sheet. |
| `:beats` NAME | Add the events of a beat template (`three-act`, `five-act`, `mystery`, `romance`) at the end of the telling, as placeholders to rename and move. With an arc's sheet open in World, they belong to that arc. `u` takes them all back. |
| `:knows` | What each character knows beside what the reader knows, at the event under the cursor: in Plot, the event; in Draft, the scene's first event; in Run, the step's scene; in World, an event's or a scene's sheet. |
| `:content` | The book's content notes, topic by topic: the most each is shown, and in which chapters. `Enter` goes to the chapter. |
| `:stale` | Every stale scene, in the order the book tells them, with all that changed. |
| `:checks` | Every finding of the checks in the book. `Enter` goes to it: to its words in the prose, or to the record it goes against. |
| `:authorship` | Who wrote the book, as `storypnt authorship` prints it. |
| `:authorship scene` [NAME] | Who wrote the scene under the cursor in Draft, or the scene called NAME. |
| `:files` [FOLDER] | Keep the manuscript as a folder of Markdown files, one a scene, in step with the story both ways. Without a folder, the one it was kept in before, or `tides-manuscript` beside `tides.storypnt`. |
| `:files off` | Stop keeping the files in step. The files stay. |
| `:export` [FORMAT] [FILE] | Write the book, as `storypnt export` does: Markdown, unless a format or the file's ending says otherwise. The view goes on answering while a long book is set out, and `Ctrl-c` stops it before anything is written. |
| `:run` [WHAT] | Plan a model run: `book` (the default), `stale`, `premise`, or `chapter`, `part` or `scene` and a name. The name may be in quotes. |
| `:talk` [MODEL] [$BUDGET] | Offer to talk the story over with a model: the one named, or the usual one, stopping at the budget named, or at $2. |
| `:direct` on, or off | Let agents write to this story directly, on this machine only, or make them propose again. |
| `:world` `:plot` `:draft-view` `:runs` `:review` | Go to that view. `:1` to `:5` do the same. |
| `:help` | The keys of the pane in focus, as `?` shows them. `:h` does the same. |
| `:w` | Says that every change is already saved. `:write` does the same. |
| `:q` | Quit, as `q` does: a run at work is stopped first. `:quit`, `:wq` and `:x` do the same. |
| `:q!` | Quit at once, even while a run is at work. The run stops as on `Ctrl-c`, and what it finished is kept. |

A folder given to `:files`, or a file given to `:export`, is taken from the
story's folder, and `~` is your home folder.

## Prompts, lists and boxes

A prompt is a line to type in at the bottom: a search, a command, a name, a
value.

| Key | What it does |
|---|---|
| `Enter` | Take what is typed. |
| `Esc` | Leave, changing nothing. `Ctrl-c` does the same. A search goes back to where it started. |
| Left, Right | Move the cursor. `Ctrl-b` and `Ctrl-f` do the same. |
| Home, End | The start of the line, the end. `Ctrl-a` and `Ctrl-e` do the same. |
| Backspace | Delete the character before the cursor. `Ctrl-h` does the same. |
| Delete | Delete the character under the cursor. |
| `Ctrl-u` | Delete back to the start of the line. |
| `Ctrl-k` | Delete to the end of the line. |
| `Ctrl-w` | Delete the word before the cursor. |

There is no completion: `Tab` does nothing in a prompt. In a terminal that
marks pastes, as most do outside Windows, a paste goes into an open prompt
as one line, and anywhere else is not read at all, so pasted text never
runs as keys.

A list opens over the screen to pick from: the versions of a scene, the
drafts, what `:find` found.

| Key | What it does |
|---|---|
| `j` `k` | Down, up. Down and Up do the same. |
| `Ctrl-d` `Ctrl-u` | Ten lines down, up. |
| `g` `G` | The first line, the last. Home and End do the same. |
| `Space` | In a list where you tick several: tick or untick the line, and move down. |
| `Enter` | Choose the line, or take what is ticked. |
| `Esc` | Leave, choosing nothing. `q` and `Ctrl-c` do the same. |
| `c` | In a scene's versions, compare the one under the cursor with the current one. In the drafts, compare the one under the cursor with now. |
| `@` | In the list `@` opens: the opening values, before any event. |

A box of text, such as what `?`, `:stale` or `:knows` shows, scrolls with
`j` and `k` (or Down and Up), and `Ctrl-d` and `Ctrl-u` scroll ten lines.
Any other key closes it.
