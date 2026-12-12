# Writing

storypnt keeps the prose of every scene, and every version of it, but you
write it in your own editor. This page covers how prose is written, how it
reaches storypnt, the versions kept of each scene and of the whole story,
undo, and what the checks catch. [getting-started.md](getting-started.md)
walks through a first scene.

## Prose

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
markup here: they stay as you typed them. Models are asked to write the
same way, so a scene reads alike whoever wrote it, and the exports can set
it properly.

A scene break can be longer, and spaced: any line of three or more of the
same mark, `*`, `-` or `_`, and nothing else. Type straight quotes, two
hyphens and three stops as you like: they stay as typed in the story, and
the exports other than Markdown set them as the book's language does (see
[books.md](books.md)).

## Your editor

`e` on a scene in Draft opens its prose in your editor. On a sheet in
World, `Enter` or `e` on a field of longer text does the same.

The editor is the one `$VISUAL` names, or else `$EDITOR`, or else Notepad
on Windows and vi elsewhere. It is run through the shell, as git runs it,
so the variable can hold a program with its arguments, such as
`code --wait`, or a quoted path with spaces in it.

The text waits in a file ending in `.md`, in the system's temporary folder,
readable only by you where the system allows it. The file is removed as
soon as storypnt has what it holds.

- Saving makes a new version of the scene: "saved as version 3 · 1,204
  words · u takes it back". A planned scene becomes a scene the first time
  you save it.
- Closing the editor without a change makes none: "unchanged: nothing to
  save".
- If the editor ends with an error after you saved, as Vim's `:cq` does on
  purpose, storypnt asks whether to keep what it saved.
- A file storypnt cannot read, such as one saved in another encoding, is
  kept where it is, and storypnt tells you where.

## The manuscript as files

`:files` puts the book on disk as a folder of Markdown files, one a scene,
and keeps them in step with the story while storypnt runs. For
`mybook.storypnt` the folder is `mybook-manuscript`, beside it. Open the
files in any editor.

- A file you save becomes a new version of its scene, written by you:
  "took in 01.01-the-stair-gives-way.md as a new version".
- A scene that changes in storypnt, as when a model drafts it or you make
  another version current, is written out to its file again.
- If a file and its scene both changed, neither is lost. What the file
  holds becomes a version beside the current one, for you to choose with
  `v`, and the file then shows the current one.
- A save made while storypnt was closed is taken in when the story next
  opens. storypnt keeps a record of what it last wrote in `.storypnt-copy`,
  in the folder.

Files are named in reading order: the chapter's number, the scene's number
in it, and the scene's title, as `01.01-the-stair-gives-way.md` or
`02.03-the-ledger.md`. Scenes in no chapter take the number after the last
chapter's. A title is cut down to lower-case letters, digits and hyphens,
40 characters at most, and two scenes whose titles come out the same are
told apart by `-2`, `-3` and so on. When a scene moves or is renamed, its
file is renamed to match, and a save your editor makes under the old name
is still taken in.

- `:files DIR` uses another folder. `~` is your home, and a path that is not
  full is read from the story's folder. A folder that holds another story's
  files is refused.
- `:files off` stops keeping the files in step, and leaves them where they
  are.

In an editor that speaks the Language Server Protocol, `storypnt lsp`
completes names in these files, shows the checks' findings as you write,
and more: [cli.md](cli.md#storypnt-lsp) says how.

storypnt remembers the folder on this machine, never in the story file, and
takes it up again when the story opens. It deletes nothing in the folder
and writes over no file it did not make. A file whose scene has left the
book stays as it is, and saving it makes no new scene. A file that is not
UTF-8 text is left alone, and storypnt says so.

## Versions of a scene

Every save of a scene, yours, a model's or an agent's, is kept as a new
version, and none is thrown away. Draft shows where each scene stands:

| Status | Means |
|---|---|
| planned | It has no prose yet. |
| drafted | A model or an agent wrote the current version. |
| edited | You wrote the current version. |
| final | You marked it done with `s`. |
| STALE | Its brief has changed since its prose was written. This shows over the others. |

While the last run left no version of a scene, the scene shows how that run
ended instead: refused, cut off, failed or stopped.

- `v` lists the scene's versions, newest first, each with its writer and
  length, as `v2 · you · 1,204 words · current`. The writer is you, or the
  model or agent by its name. `Enter` makes the one under the cursor
  current, and `c` compares it with the current one.
- `c` on a scene compares the current version with the newest of the
  others, word by word: the words taken out struck through, the words put
  in underlined. `c` again goes back to the prose.
- `:compare v2` compares version 2 of the scene under the cursor in Draft
  with its current version, and `:compare v2 v3` compares any two.
- `s` marks a scene final, or not.

A run of a model over the book, a chapter or a part leaves alone the scenes
you or an agent wrote and the scenes marked final. A scene you name by itself, with `r`
on it, is drafted whatever it holds, and your version stays among its
versions. `:authorship` counts who wrote the words of each scene: see
[books.md](books.md).

## Versions of the story

The story's state is every object in it and every value, less the book
itself: the scenes that hold prose belong to the book, which drafts keep.
`:state` numbers the state the story is in now, with a label if
you give one, as `:state before the rewrite`. storypnt says "made state
3: :states lists them". The top line names the newest state, with a `+`
once the story has changed since, as `state 3+`.

- `:states` lists them. `Enter` goes back to one, as one new change: "back
  to state 2: 14 changes (u undoes it)". The states after it stay. Going
  back leaves the book alone: the scenes that hold prose, and which version
  of each is current.
- `:compare 2` shows what differs between state 2 and now, and
  `:compare 2 3` between two states, a line for each value that changed.

A numbered state is also made before every run of a model, and before a
draft when the story has changed since the newest one.

## Drafts of the book

A draft keeps the whole book as it stands: the current version of every
scene, and the state the story was in.

- `:draft` makes one, with a label if you give one: "made draft 2: :drafts
  lists them". If the story has changed since the newest numbered state, one
  is made first, so every draft names both, as `draft 2 · state 5`.
- `:drafts` lists them, with their words. `Enter` goes back to one: each
  scene's version in that draft is current again, as one change, and a
  scene the draft held no prose for has none current. Nothing is lost: the
  versions it replaces stay, and `u` takes it back. `c` in the list compares
  a draft with the book as it stands.
- `:compare d1 d2` lists the scenes that two drafts hold different versions
  of, and what changed in the story between the states they were made in.
  `:compare d1` compares draft 1 with the book as it stands.

An export is always made from a draft (see [books.md](books.md)), and a
model's run through the whole book makes one when it finishes.

## Undo and branches

- `u` undoes and `Ctrl-r` redoes, with a count if you like: `3u`. storypnt
  says what it undid, as "undone: role on Mira Castellan". Undo reaches back
  across sessions, all the way to the empty story. While there is something
  to redo, the bottom line shows `↶` and how many.
- Change something while changes are undone, and they are not thrown away:
  they stay on a branch of their own. The status line says so, with how
  many undone changes it kept, and that `g-` reaches them.
- `g-` and `g+` walk through each state the story has passed through,
  across every branch, a change at a time: "back in time: …". At the ends
  they say "that is the oldest state" and "that is the newest state".
- `:branches` shows the end of every branch; `Enter` goes to one.
- `:history` lists every change and every move, newest first, so a
  revert an agent made is there to see, with who made it and why.

Undo takes back any change: a value, a deletion, whose object comes back
with everything it held, a save of prose, or going back to a state or a
draft.

## Stale scenes

Every version of a scene keeps its brief as it read when the version was
made, whoever wrote it. The brief is what a writer is told for the scene,
worked out from the story, and `b` in Draft shows it as it reads now. When
it would now read differently, the scene is STALE, and the line under its
prose names the first change: "stale: … · and 2 more · b shows the brief".
A scene's brief says where it stands in the book, but scenes added or taken
away elsewhere do not make it stale.

- `:stale` lists every stale scene in the order the book tells them, each
  with every part of its brief that reads differently: what it said, on a
  line marked `was`, and what it says now, on one marked `now`.
- A scene you wrote is brought up to date by writing it again with `e`: the
  new version keeps the brief as it reads now.
- `R` in Draft rebuilds every stale scene a model drafted. Each gets a step:
  draft, when the events it tells have changed; revise, which changes only
  the passages the brief's changes reach; or seam, which rewrites only its
  opening, when the scene before it now ends differently. In the plan, `h`
  and `l` change a step's action, and keep leaves the words as they are and
  marks them as built from the story as it stands, at no cost. Scenes you
  wrote, and scenes marked final, are left as they are.

## Checks

The checks read the story, and the prose of each scene that has some, and
list what plain rules can catch. A check only reports: it never changes a
word, and it never grades your prose.

- `x` on a scene in Draft shows its findings in place of the prose: its
  draft's, and the plan's that fall in it. `Enter` lists them, and `Enter`
  on one goes to it. `x` again goes back to the prose.
- `:checks` lists every finding in the book, the plan's first, then each
  scene's in the order the book tells them. `Enter` on a finding in a draft
  opens the scene's prose at the words it found, and `n` goes on to the
  next place they come. `Enter` on a finding about the plan opens the
  record it goes against.
- `storypnt check mybook.storypnt` prints them all and changes nothing. It
  exits with 1 when it finds anything, so a script can stop on it.

What the checks find in the plan:

| Finding | What it means |
|---|---|
| scene with no event | A scene you made tells no event, so the plan says nothing of what happens in it. |
| effect before cause | An event happens, in story time, before an event it is caused by. |
| setup with no payoff | A foreshadowing, mystery, red herring or ticking clock is set up and names no event where it ends. |
| payoff before setup | The book tells a technique's payoff before its setup. |
| irony already spent | Dramatic irony turns on someone not knowing a fact, yet they already know it at the event it starts from. |
| irony kept from the reader | For dramatic irony the reader must know a fact where the irony starts, and the book has not told them. |
| changed while away | An event changes how one character sees another while the first is absent from it. |
| arc with no ending | The book tells an arc in fewer than two events, so it never both starts and ends on the page. |
| dead but there | An event has a character in its `who` whom an earlier event, in story time, left with `alive` at no. The event of the death itself is not one: they are there for it. A static character is never changed by an event, so one who dies must be dynamic. |

What the checks find in a draft:

| Finding | What it means |
|---|---|
| name not in the story | A word with a capital, not at the start of a sentence, that is in no name or text the story holds. |
| length | The draft is more than 20% longer or shorter than its target. |
| sentences, paragraphs | Narration's sentences or paragraphs run longer or shorter than their target. |
| banned phrase | A phrase in the story's `banned` field. |
| strong language | A word stronger than the scene's language level allows. |
| tense | Narration in the other tense from the story's. |
| person | "I" in narration more than four times in a book told in the third person; or, in 200 words of narration or more, "I" once or never in a book told in the first person, or "you" in one told in the second. |
| point of view | The scene is seen through a character's eyes and never names them. |
| speaker not in the scene | Someone speaks who is in none of the events the scene tells. |
| dead but speaks | Someone speaks who is dead when the scene begins. |
| repeated phrase | A phrase of four words that comes three times or more in the scene. |
| stray mark | A mark the prose may not carry, which the book would print as it is: bold (`**`) or underscores (`__`), a heading line starting with `#`, or backticks. A scene's own marks are `*words*` for emphasis, `***` alone on a line for a break, `>` for a quoted block and `|` for verse. |

Some of these need a closer word.

- Sentences and paragraphs are measured in narration. What is inside
  quotation marks is left out of a sentence, and a paragraph with speech in
  it is left out of the paragraphs. Quoted blocks and verse count only as
  words. A sentence target needs ten sentences of narration to go on, and a
  paragraph target four paragraphs. The typical length is a finding when it
  is further from the target than the spread you set, or a quarter of the
  target if you set none, and so is a scatter where fewer than half fall
  within the spread you set.
- The tense, the person and the point of view read only the narration,
  outside speech and thought set in italics. A scene that opens and closes
  in the story's tense is told in it, so a flashback is no slip.
- A speaker is checked only when the scene's events name who is in them.
- A character's name, such as Dick, is not strong language. `O'Brien` in
  the story matches `O’Brien` in a draft, and an accent typed as a separate
  mark matches the letter.
- The names, strong language, tense, person, point of view, speakers and
  repeated phrases read the prose as English. They run when the story's
  `spelling` is empty or names English, in words or as a tag such as
  en-GB, and are left out for any other language.

Each scene a run writes is also read by a model against the scene's limits
and the story's records. What it finds is listed beside the findings as
"read by a model", but it is a judgement, not a rule: it is counted apart,
and `storypnt check` prints it after the findings without letting it change
how the command exits.

## Word targets

Set a target in words with the `words` field: on the story's sheet for the
whole book, or on any part, chapter or scene. A level you leave unset is
given part of the one above, in proportion to how much happens in it, the
magnitude of its events, so the big moments get the room. An event whose
magnitude is not set counts as the middle of the dial. Numbers you set come
first: shares divide only what is left.

Draft shows each level's words against its target, as `21,480 / 90,000`,
with `~` before a share, as `0 / ~2,400`. With the cursor on a level whose
target differs from what the targets one step below it add up to, the
bottom line says so first, as "targets below: 1,000 words short". A
scene's brief asks for its length, and the length check finds a draft more
than 20% off it.

The story, each chapter and each scene also have fields for the length of
sentences and paragraphs:

- `sentence`, a typical length in words, and `sentence spread`, how far
  sentences stray from it;
- `paragraph` and `paragraph spread`, the same in sentences.

A scene takes each from the nearest that sets it: itself, its chapter, then
the story. Its brief passes them to the writer, and the checks hold
narration to them.

## Content levels and notes

There are four content dials, each with a name for every level:

| Level | sex | violence | language | politics |
|---|---|---|---|---|
| 0 | none | none | none | none |
| 1 | kissing | off the page | mild | in the background |
| 2 | closed door | on page, not graphic | moderate | a theme |
| 3 | on page, not explicit | graphic | strong | at the centre |
| 4 | explicit | very graphic | | |
| 5 | very explicit | | | |

They sit on the story, and on characters, relationships, arcs, events,
parts, chapters and scenes. A level is the most the prose may show there,
never something it has to show. The story, a part and a chapter also have a
ceiling for each, such as `violence ceiling`: the most anything under it
may reach. A level above its ceiling is held down to it, and the sheet and
Plot show both numbers and say which ceiling holds it. In Plot, `C` shows
the content dials down the book in place of magnitude and tension.

A scene's limit on each dial is its own level. Failing that, it is the
highest set on its events, their arcs, its people or their relationships,
and failing those, the nearest set on its chapter, its part or the story.
An event can move a level, and a scene takes each as it stands when the
scene begins. The limit is then held under the lowest ceiling above the
scene. The scene's brief gives the writer each limit, and the strong
language check holds a draft to the language one.

Whatever the levels say, a brief allows nothing beyond kissing unless
everyone in the scene is on record as an adult: by an `age` of at least 18,
or, where the age gives no number, by the `adult` flag. An age in words counts, such as "late forties", and an age with a
number decides, whatever the flag says. Everyone the scene's events name is
in it, and the members of any group they name.

Content notes mark subjects some readers want to be warned about. A story
comes with eleven topics, under Topics in World: abuse, addiction,
bigotry, death of an animal, death of a child, death of a parent,
pregnancy loss, self-harm, sexual assault, suicide and torture. Add your
own there. A content note, under Content notes, names a topic, the event
or scene it is `on`, and how it is `shown`: only mentioned, on the page,
or in detail.

- `:content` lists each topic once, with the most it is shown and which
  chapters hold it, as `suicide · only mentioned · chapters 3, 7`. `Enter`
  goes to the chapter in Draft.
- A scene's brief names the notes on it and on its events, and how each is
  to be handled.
- An ebook can list the notes for its readers, before the text or after it:
  see [books.md](books.md).
