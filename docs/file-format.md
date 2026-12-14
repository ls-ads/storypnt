# The story file

A story is one SQLite database, kept in one file that by custom ends in
`.storypnt`. This page describes what is in it, so that your own program
can read one through any SQLite library, and you can query it with the
`sqlite3` command. Reading is safe at any time. Writing is storypnt's job:
see "Leave the writing to storypnt" below.

## One SQLite file

The file is an ordinary SQLite database. Two numbers in its header say what
it is:

- `PRAGMA application_id` is 1936748148, which is 0x73706E74, the letters
  `spnt`. storypnt opens no database without it.
- `PRAGMA user_version` is the story format, now 4. See "Formats" below.

Every table is `STRICT`, so SQLite turns away a value of the wrong type,
and reading a story takes SQLite 3.37.0, from 2021, or later: an older one
cannot read the file at all. A column declared `ANY` holds text or a whole number, never a fraction or a
blob; storypnt reads either of those as not set. Every time is a whole
number of seconds since the start of 1970, in UTC. Money is in millionths
of a dollar, so a `cost` of 41000 is 4.1 cents.

**Write-ahead logging.** storypnt works on a story in SQLite's write-ahead
logging mode, and the file keeps the setting: `PRAGMA journal_mode` says
`wal`. While a story is open, two more files sit beside it:

- `mybook.storypnt-wal`, the log, where each change is written first;
- `mybook.storypnt-shm`, an index to the log.

When the last program closes the story, the log is folded back into it and
both files go. Until then the story is the file and its log together. If
storypnt is killed, or the power fails, the log holds the latest changes,
and whoever opens the story next takes them in. So never delete a `-wal`
file, and never copy the story file alone while it may be open. Let SQLite
make the copy instead, which then holds every change, including any still
in the log:

```sh
sqlite3 -readonly mybook.storypnt "VACUUM INTO 'copy.storypnt'"
```

That is how storypnt keeps its own copy before an upgrade. A story that no
program has open is the one file, and copying it is enough.

While storypnt works a run, it keeps a lock file beside the story too,
`mybook.storypnt-run3.lock` for run 3, so that no second storypnt works
the same run. It is removed when the run stops, and one left behind by a
storypnt that was killed holds nothing.

**Reading while storypnt works.** Several programs can read a story while
one writes to it. Open it read-only, as `sqlite3 -readonly` does. Each
statement sees the story at one moment; to see one moment across several
statements, put them between `BEGIN;` and `COMMIT;`. A read-only program
that is the last to close the story cannot fold the log back in, so it can
leave an empty `-wal` file and a `-shm` file behind. They do no harm, and
go the next time storypnt opens and closes the story.

**What is not in it.** storypnt writes no folder, user name or machine name
into the file: your own changes are recorded as made by `author`. It keeps
no API key there, and `providers.ini` and the `:direct` setting live
outside it. What you type into the story is in it, of course, including the
contact block on its publishing sheet.

## Formats

The file's `user_version` is its story format, and storypnt reads every
format up to its own.

**A newer format** is refused, and the file is left exactly as it is:
"mybook.storypnt was made by a newer storypnt (story format 9; this one
reads up to 8). Update storypnt to open it."

**An older format** is upgraded as the story opens:

1. storypnt keeps a copy of the file as it was, beside it and named for its
   format: `mybook.format-3.storypnt`, or `mybook.format-3-2.storypnt` and
   so on if that name is taken.
2. It brings the story up to format 9 in one transaction, through every
   format between, and adds any built-in kind or field the story lacks. The
   upgrade finishes, or the file is left as it was and the copy is removed.
3. It tells you where the copy is: "upgraded to story format 9; the file as
   it was is kept as mybook.format-3.storypnt".

`storypnt upgrade` STORY upgrades a story and does nothing else.
`storypnt mcp` never upgrades one: its tools say to run that command.

An older storypnt cannot open the upgraded story, but it can open the copy.
Two storypnts that open the same old story at once upgrade it once.

storypnt also refuses a missing file, a folder, a file that is not a
story, a format below 1, and a story it cannot write to, since it saves
every change the moment it is made.

| Format | What it brought |
|---|---|
| 1 | Kinds, fields, bands, choices, objects, values, a history in one line, and `meta`. A field was a `line`, a `dial` or a `choice`. |
| 2 | The history as a tree, in `change` and `edit`; values held each way; an object for the story itself; the other field types; fields held static, in `held`; and the tables for prose versions, state versions, drafts, proposals and runs. |
| 3 | A step of a run can end `stopped`, and a scene can name the model that writes it, in its `model` field. |
| 4 | No table changed. The built-in `publishing` kind arrived, with its one object. |
| 5 | No table changed. A character has the built-in `alive` field, yes or no, which an impact changes like any other. A character with no value in it is alive. Text that `storypnt dump` wrote in format 4 still loads, and gains the field. |
| 6 | `change` keeps who decided a change, in `decided`, apart from who asked for it, and every revert, undo and redo is a row of `move`. |
| 7 | `proposal` keeps the agent, the model and the profile that asked, apart, in `actor`, `model` and `profile`. |
| 8 | A step of a run can be sent in a vendor's batch, and `run_step` keeps the batch's id in `batch`. A proposal keeps the scene a model read to offer it, in `scene`. A move keeps the newest change there was, in `newest`. |

## How a story is kept

**Kinds and fields.** Everything in a story is an object of some kind: a
character, a place, an event, a scene. A kind is a row of `kind`, and the
fields each of its objects has are rows of `field`. A new story has twenty
built-in kinds, by key: `story`, `character`, `relationship`, `place`,
`group`, `item`, `lore`, `scenario`, `arc`, `event`, `impact`, `fact`,
`knowledge`, `technique`, `part`, `chapter`, `scene`, `topic`,
`content_note` and `publishing`. You can add kinds and fields of your own.
Ids differ from one story to the next, even for the built-in kinds and
fields, so find a kind or a field by its `key`.

A story holds exactly one `story`, its own sheet, and one `publishing`,
what goes out with the book. Most kinds have one field that names their
objects, marked `is_name` and with the key `name`; its label says what the
name is, such as an event's summary or a scene's title. A relationship
without a name goes by its two characters' names, and a scene without a
title by the summary of the first event it tells that is still in the
story. An `impact`, a `knowledge` and a `content_note` have no name field:
storypnt names them from what they join.

**Objects.** Each thing in the story is a row of `object`. Deleting one
only sets its `deleted` flag, and the row and its values stay, so a delete
can always be undone. An object is in the story while neither it nor its
kind is deleted. A `locked` object is one that models and agents must leave
alone.

**Values.** What an object holds for a field is a row of `value`. No row
means the field is not set: clearing a field removes its row, and an empty
text is never stored. How the row holds the value depends on the field's
type:

| Type | What it is | How `value` holds it |
|---|---|---|
| `line` | One line of text | Text; a line break or other control character becomes a space |
| `when` | A moment in story time, in your words | Text, as for `line` |
| `prose` | Longer text, written in your editor | Text, with `\n` line breaks and no blank space at the end |
| `tags` | Short labels | Text: the labels joined by a comma and a space |
| `dial` | A setting on a scale | A whole number from the field's `low` to its `high` |
| `number` | A whole number, such as a word target | A whole number |
| `order` | A place in an order storypnt keeps | A whole number |
| `flag` | Yes or no | 1 or 0 |
| `choice` | One option of a list | The option's id, from `choice` |
| `ref` | One other object | Its id |
| `refs` | Other objects, in order | Their ids, in order, joined by single spaces |
| `field` | A field: what an impact changes | The field's id |

A dial's settings are described in words, a stretch at a time, in `band`:
7 and 8 on a character's agency read "makes things happen". A field marked
`each_way`, such as a relationship's trust, is held twice: side `ab` runs
from the relationship's first character, its `a`, to its second, its `b`,
and side `ba` the other way. Every other value has an empty side.

A character's `alive` is yes until an impact on an event makes it no: from
the next event on, in story time, they are dead, and the checks flag them
where the story still has them.

A character's or a relationship's `over_time` says whether it is static or
dynamic, and events change only a dynamic one; a row of `held` keeps one field
static on a dynamic object. `value` holds what you set. What an object is
like after a given event is worked out from the events' impacts each time
storypnt reads the story, and is not stored. Nor is the order of the book:
an event names its `chapter` and a chapter its `part`, hidden fields of
type `order` hold their places (`order` on parts and chapters, and on
events `telling` for the book and `time` for story time), and storypnt
works the orders out from those.

**References.** A `ref` or `refs` value holds the ids of other objects. A
field's `target`, when set, is the kind they must be. A reference keeps its
id after the object it names is deleted, or its kind taken away: storypnt
passes over such ids, and so should you.

**Prose.** A scene's prose is kept in `version`, a row for each version,
numbered from 1 for each scene. A version is never changed or removed. The
version that stands is the one the scene's hidden `current` field names, so
undo moves it like any other value. The text is plain, with the little
Markdown that [Writing](writing.md) describes.

Every version says who wrote it. `writer` is `author`, `model` or `agent`,
and `name` says which:

- for your own words, `name` is empty;
- for a model's, it is the model's id and its vendor, such as
  `claude-opus-5-5 (Anthropic)`, and `tokens_in`, `tokens_out` and `cost`
  say what the version took;
- for an agent's, it is the name the agent gives itself, after `mcp:`
  over MCP, such as `mcp:claude-code`, cut to 40 characters, with `agent`
  put in front of one that reads as `author` or `you`.

`based_on` is the version that stood when a version was made, and
`storypnt authorship` follows it back to count who wrote each word. Each
version also keeps, word for word, the brief it was made from, and a
fingerprint of it, which is how storypnt tells that a scene has gone stale.

Neither a model nor an agent puts your words aside unasked. An agent's
version stands at once unless your own words stand; then making it current
waits in Review, as a proposal. A model's version, written in a run,
stands, unless you changed the scene while the model wrote: then it is kept
beside yours.

**Drafts.** A draft is a numbered version of the whole book, a row of
`draft`, with a row of `draft_scene` for each scene that had prose, naming
the version it had. `:draft` makes one, a run through the whole book makes
one when it is done, and an export makes one unless the newest draft holds
the book as it stands.

**State versions.** A state version is a numbered record of every object,
value and held field as they stood, a row of `state_version`. It is stored
as what changed since the version before, rows of `state_delta`, so state
version 5 is rebuilt by applying the differences of versions 1 to 5 in
order. storypnt makes one for `:state`, before each run, before it keeps
an agent's prose, and for each draft, unless the story is as the newest one
left it.

**History.** Every change to the story, whoever makes it, is a row of
`change`, and the edits it is made of are rows of `edit`, each with what
was there before and after. The changes form a tree. Each was made on the
change that was current, its `parent`, and `meta` keeps the current one's
`seq` as `head`, 0 before the first. Undo takes the head's edits back, last
first, and moves the head to its parent; redo goes to the child visited
last. A change made while something is undone starts a branch of its own,
and nothing is thrown away. The changes on the way from the start to the
head are `applied`, and the rest `undone`.

Undo does not reach `version`, `state_version`, `draft` or `run`, which are
records, kept as things happen. It moves which version of a scene stands,
and leaves the versions be.

**Runs.** A run is a model at work on the book, a row of `run`, with a row
of `run_step` for each job it does. `draft` writes a scene from its brief,
`seam` rewrites only its opening, `revise` only the passages its brief's
changes reach, and `keep` marks its words as built from the story as it
stands: a new version with the same words, writer and name, at no cost.
`extract` reads the prose afterwards for what it establishes that the story
does not hold yet, `check` reads it against the scene's limits and the
story's records, and `outline` offers a starting state from the story's
premise. A run and its steps are saved as they go, so a run that was
stopped or killed carries on where it was, and each records what it spent.
A talk with a model in the Run view is a run as well, with the scope
`talk` and a `talk` step for each call the model made. What was said in it
is not in the file, and a talk is never carried on.

**Proposals.** A change an agent asks for waits in `proposal` until you
apply it or reject it, and so does what a model offers from a reading or
from the premise. Its edits are in `proposal_edit`, in the shape of `edit`.
Applied, it becomes an ordinary change, made by whoever proposed it, and
`change_seq` names that change. If the change is undone, the proposal waits
again: its `state` still says `applied`, and its change's says `undone`.
With `:direct on`, an agent's change is made at once and kept as an applied
proposal all the same.

## Tables: kinds, fields and objects

`kind`: a kind of thing the story holds.

| Column | Type | Meaning |
|---|---|---|
| `id` | TEXT | The kind's id. |
| `key` | TEXT | Its name for programs, such as `content_note`; no two kinds share one. |
| `label` | TEXT | What one of it is called on screen, such as `content note`. |
| `plural` | TEXT | What several are called, such as `Content notes`. |
| `position` | INTEGER | Its place among the kinds. |
| `built_in` | INTEGER | 1 for a kind storypnt brings, 0 for one of yours. |
| `folded` | INTEGER | 1 if it starts folded in the World view. |
| `single` | INTEGER | 1 if the story holds exactly one, as with `story` and `publishing`. |
| `deleted` | INTEGER | 1 once the kind is taken away; the row stays. |

`field`: a field that every object of a kind has.

| Column | Type | Meaning |
|---|---|---|
| `id` | TEXT | The field's id. |
| `kind_id` | TEXT | The kind it belongs to. |
| `key` | TEXT | Its name for programs, such as `want`; unique within its kind. |
| `label` | TEXT | Its name on the sheet. |
| `hint` | TEXT | A few words on what it is for. |
| `type` | TEXT | What it holds: one of the twelve types under "Values" above. |
| `is_name` | INTEGER | 1 for the field that names the kind's objects: always a `line`, and at most one a kind. |
| `position` | INTEGER | Its place on the sheet. |
| `built_in` | INTEGER | 1 for a field storypnt brings, 0 for one of yours. |
| `low` | INTEGER | A dial's lowest setting; NULL for every other type. |
| `high` | INTEGER | A dial's highest setting; NULL for every other type. |
| `step` | INTEGER | How far one turn moves a dial; NULL for every other type. |
| `target` | TEXT | For a `ref` or `refs`, the kind it must point at; NULL for any kind. |
| `each_way` | INTEGER | 1 if it is held twice, once each way, as on a relationship. |
| `content` | TEXT | For a content dial, what it measures, such as `violence`; NULL for any other field. |
| `ceiling` | INTEGER | 1 if this content dial is a ceiling rather than a level. |
| `hidden` | INTEGER | 1 if storypnt keeps it and the sheet does not show it. |
| `start` | ANY | The value a new object starts with; NULL for none. |
| `deleted` | INTEGER | 1 once the field is taken away; the row stays. |

`band`: the words for one stretch of a dial.

| Column | Type | Meaning |
|---|---|---|
| `field_id` | TEXT | The dial. |
| `low` | INTEGER | The lowest setting the words cover. |
| `high` | INTEGER | The highest setting they cover. |
| `words` | TEXT | What those settings mean, such as `makes things happen`. |

`choice`: one option of a `choice` field.

| Column | Type | Meaning |
|---|---|---|
| `id` | TEXT | The option's id, which a value of the field holds. |
| `field_id` | TEXT | The field. |
| `label` | TEXT | The option as shown, such as `protagonist`. |
| `position` | INTEGER | Its place in the list. |
| `deleted` | INTEGER | 1 once the option is removed; an object that holds it keeps it. |

`object`: one thing in the story.

| Column | Type | Meaning |
|---|---|---|
| `id` | TEXT | The object's id. |
| `kind_id` | TEXT | Its kind. |
| `position` | INTEGER | Its place among the objects of its kind. |
| `created` | INTEGER | When it was made. |
| `deleted` | INTEGER | 1 once deleted; the row and its values stay. |
| `locked` | INTEGER | 1 if models and agents must leave it alone. |

`value`: what one object holds for one field. No row means not set.

| Column | Type | Meaning |
|---|---|---|
| `object_id` | TEXT | The object. |
| `field_id` | TEXT | The field, one of the object's kind. |
| `side` | TEXT | `ab` or `ba` for a field held each way; empty for any other. |
| `value` | ANY | The value, held as "Values" above says for the field's type. |

`held`: a field held static on one dynamic object, which no event then
changes there.

| Column | Type | Meaning |
|---|---|---|
| `object_id` | TEXT | The object. |
| `field_id` | TEXT | The field. |

## Tables: history

`change`: one change to the story, in the tree of changes.

| Column | Type | Meaning |
|---|---|---|
| `seq` | INTEGER | Counts the changes as they were made, in this copy of the story. |
| `id` | TEXT | The change's id, the same in every copy. |
| `parent` | INTEGER | The `seq` of the change that was current when it was made; NULL if none was. |
| `at` | INTEGER | When it was made. |
| `who` | TEXT | Who made it: `author`, or the agent or model that made or proposed it. |
| `label` | TEXT | The change in a few words, as the screen reports it. |
| `state` | TEXT | `applied` if it lies on the way from the start to the head, `undone` if not. |
| `visited` | INTEGER | Rises each time it becomes the current change, so redo can follow the branch walked last. |
| `decided` | TEXT | Who decided it: `author` for an agent's proposal the author applied, and for whatever the author does from the command line; otherwise the same as `who`. An agent may never take back a change the author made or decided. A change made before format 6 is taken to be `author`'s, as who decided it was not kept. |

`move`: one move through the history, an undo, a redo, a revert or a
step to another branch. Moving changes no row of `change`, so this is
where a revert is recorded.

| Column | Type | Meaning |
|---|---|---|
| `seq` | INTEGER | Counts the moves as they were made. |
| `at` | INTEGER | When it was made. |
| `actor` | TEXT | Who moved: `author`, an agent, or the command line. |
| `message` | TEXT | Why, in the mover's words; empty if none were given. |
| `left_at` | INTEGER | The `seq` of the change the story stood at before; 0 for none. |
| `reached` | INTEGER | The `seq` of the change it stands at after; 0 for none. |
| `newest` | INTEGER | The `seq` of the newest change there was when the move was made, which places it among the changes in `history`. A move from before format 8 has the later of `left_at` and `reached`. |

An agent's `story_version` is the number of rows in `change` and `move`
together, so every change and every move raises it.

`edit`: one edit of a change.

| Column | Type | Meaning |
|---|---|---|
| `change_seq` | INTEGER | The change. |
| `n` | INTEGER | Its place in the change, counted from 0. |
| `what` | TEXT | What it did: `add`, `delete`, `set`, `hold`, `lock`, `kind`, `field`, `choice` or `define`. |
| `object_id` | TEXT | The object for the first five; the kind, field or option for the next three; the kind for `define`. |
| `field_id` | TEXT | The field set, held or defined; for `add`, the kind's name field; NULL where none applies. |
| `side` | TEXT | `ab` or `ba` for a value held each way; empty otherwise. |
| `before` | ANY | What was there before: a value; 1 or 0 for shown, held or locked; or a definition as text. |
| `after` | ANY | What is there after, in the same way; for `add`, the new object's name. |

`meta`: facts about the file itself, one to a row.

| Column | Type | Meaning |
|---|---|---|
| `key` | TEXT | Which fact. |
| `value` | TEXT | The fact. |

The keys are `story_id`, the story's own id, which every copy of it keeps;
`made_with`, the storypnt that made the file, such as `storypnt 0.1.0`;
`head`, the `seq` of the current change, 0 before the first; and one for
each run, such as `run 3 began`, noting where the story stood as that run
began, so that a run carried on later can tell its own work from what
came since.

## Tables: prose, state versions and drafts

`version`: one version of a scene's prose. A version is never changed or
removed.

| Column | Type | Meaning |
|---|---|---|
| `id` | TEXT | The version's id, which the scene's `current` value names when it stands. |
| `scene_id` | TEXT | The scene. |
| `number` | INTEGER | Counts the scene's versions, from 1. |
| `writer` | TEXT | `author`, `model` or `agent`. |
| `name` | TEXT | Which model or agent wrote it; empty for the author. |
| `made` | INTEGER | When it was made. |
| `state_version` | INTEGER | The state version that was newest when it was made; 0 if there was none. |
| `fingerprint` | TEXT | A fingerprint of `brief`, to tell when the scene has gone stale; empty with no brief. |
| `based_on` | TEXT | The version that stood when it was made; NULL if none did. |
| `words` | INTEGER | Its length in words. |
| `tokens_in` | INTEGER | Tokens a model was sent to write it; otherwise 0. |
| `tokens_out` | INTEGER | Tokens the model sent back; otherwise 0. |
| `cost` | INTEGER | What it cost, in millionths of a dollar. |
| `text` | TEXT | The prose. |
| `brief` | TEXT | The scene's brief when it was made, word for word; empty if it had none. |
| `model` | TEXT | The model as the endpoint or the calling agent named it; empty for words a person kept. |
| `profile` | TEXT | The profile in `providers.ini` that sent it, or `caller` for a calling agent's own model; empty otherwise. |
| `actor` | TEXT | Who asked for it: `author`, an agent such as `mcp:claude-code`, or the command line. Empty before format 5. |

`state_version`: a numbered record of every object, value and held field.

| Column | Type | Meaning |
|---|---|---|
| `number` | INTEGER | Its number, from 1. |
| `label` | TEXT | What it was made for, such as `before run 3`, `draft 2`, or a label you gave. |
| `made` | INTEGER | When it was made. |
| `who` | TEXT | Who it was made for: `author`, or an agent's name. |
| `head` | INTEGER | The `seq` of the change that was current then; 0 before the first. |

`state_delta`: one difference from the state version before.

| Column | Type | Meaning |
|---|---|---|
| `number` | INTEGER | The state version. |
| `what` | TEXT | `value`, `object` or `held`. |
| `object_id` | TEXT | The object. |
| `field_id` | TEXT | The field, for `value` and `held`; empty for `object`. |
| `side` | TEXT | `ab` or `ba` for a value held each way; empty otherwise. |
| `value` | ANY | For `value`, the value, NULL once cleared; for `object` and `held`, 1 if there and 0 if not. |

`draft`: a numbered version of the whole book.

| Column | Type | Meaning |
|---|---|---|
| `number` | INTEGER | Its number, from 1. |
| `label` | TEXT | What it was made for: a label you gave, an export, or a run through the book. |
| `made` | INTEGER | When it was made. |
| `state_version` | INTEGER | The state version of the story when it was made. |
| `words` | INTEGER | The book's length: the words of its scenes' versions added up. |
| `cost` | INTEGER | What those versions cost together, in millionths of a dollar. |

`draft_scene`: the version of one scene that a draft holds.

| Column | Type | Meaning |
|---|---|---|
| `draft` | INTEGER | The draft's `number`. |
| `scene_id` | TEXT | The scene. |
| `version_id` | TEXT | The version the scene had. |

## Tables: proposals and runs

`proposal`: a change an agent or a model asks for.

| Column | Type | Meaning |
|---|---|---|
| `seq` | INTEGER | Counts the proposals as they were made, in this copy of the story. |
| `id` | TEXT | The proposal's id. |
| `at` | INTEGER | When it was made. |
| `who` | TEXT | Who asks: an agent's name, or a model's, such as `opus, from the drafts`. |
| `label` | TEXT | What it asks for, in a few words. |
| `state` | TEXT | `waiting`, `applied` or `rejected`. |
| `change_seq` | INTEGER | The change that applied it; NULL until then. |
| `actor` | TEXT | Who asked, kept apart: the agent, or whoever started the run. Empty before format 7. |
| `model` | TEXT | The model that made it, as its vendor reported it; empty for an agent's own edits. |
| `profile` | TEXT | The entry in `providers.ini` it came through, or `caller` for the agent's own model; empty for an agent's own edits. |
| `scene` | TEXT | The scene whose prose a model read to offer it; empty for any other proposal, and for every one before format 8. |

`proposal_edit`: one edit a proposal would make, in the shape of `edit`.

| Column | Type | Meaning |
|---|---|---|
| `proposal_seq` | INTEGER | The proposal. |
| `n` | INTEGER | Its place in the proposal, counted from 0. |
| `what` | TEXT | `add`, `delete` or `set`. |
| `object_id` | TEXT | The object; for `add`, the id the new object will have. |
| `field_id` | TEXT | The field to set; for `add`, the new object's kind. |
| `side` | TEXT | `ab` or `ba` for a value held each way; empty otherwise. |
| `before` | ANY | For `set`, the value when it was proposed. |
| `after` | ANY | The value it asks for; for `add`, the new object's name. |

`run`: a model at work on the book.

| Column | Type | Meaning |
|---|---|---|
| `seq` | INTEGER | The run's number: run 3 has the `seq` 3. |
| `id` | TEXT | The run's id. |
| `started` | INTEGER | When it started. |
| `model` | TEXT | The model it writes with where a scene names none, by its name in `providers.ini`. |
| `scope` | TEXT | What it covers: `book`, `stale`, `premise`, or `scene`, `chapter` or `part` and an id; `talk` for a talk. |
| `state` | TEXT | `running`, `stopped`, `done` or `failed`; the table allows `planned` too. |
| `limit_tokens` | INTEGER | The most tokens it may spend; 0 for no limit. |
| `limit_cost` | INTEGER | The most it may cost, in millionths of a dollar; 0 for no limit. |
| `tokens_in` | INTEGER | Tokens sent so far, over all its steps. |
| `tokens_out` | INTEGER | Tokens received so far, over all its steps. |
| `cost` | INTEGER | What it has cost so far, in millionths of a dollar. |
| `estimate` | INTEGER | What it was expected to cost when it started, in millionths of a dollar. |
| `note` | TEXT | Why it ended as it did; empty while it runs. |
| `model_id` | TEXT | The model its endpoint is asked for, beside `model`, which names the profile. |
| `actor` | TEXT | Who started it, as for a version. |

`run_step`: one job of a run.

| Column | Type | Meaning |
|---|---|---|
| `run_seq` | INTEGER | The run. |
| `n` | INTEGER | Its place in the run, counted from 1. |
| `job` | TEXT | `draft`, `seam`, `revise`, `keep`, `extract`, `check`, `outline` or `talk`, as "Runs" above describes. |
| `scene_id` | TEXT | The scene; the event it tells, if it has no object yet; the story's own object, for `outline`; empty for `talk`. |
| `model` | TEXT | The model that does it, by its name in `providers.ini`. |
| `state` | TEXT | `waiting`, `done`, `failed`, `stopped` part way through the answer, or `skipped`. |
| `tokens_in` | INTEGER | Tokens sent, over every try. |
| `tokens_out` | INTEGER | Tokens received, over every try. |
| `cost` | INTEGER | What it cost over every try, in millionths of a dollar. |
| `version_id` | TEXT | The version it kept or read; NULL if none. |
| `note` | TEXT | How it went, in words; for a `check`, a line to sum up and then one for each finding; for a `talk`, the tools the call used, or `answered`. |
| `batch` | TEXT | NULL for a step asked on its own. For one sent in a vendor's batch, empty until the batch has gone, then the batch's id, by which a stopped run finds its answers again. |

## Reading a story with sqlite3

These examples use the `sqlite3` command; any SQLite library takes the
same SQL. Open the story read-only, with a heading over each column:

```sh
sqlite3 -readonly -header -column mybook.storypnt
```

**The characters.** A kind is found by its `key`, and an object's name is
its value for its kind's name field:

```sql
SELECT object.id, value.value AS name
FROM object
JOIN kind ON kind.id = object.kind_id
JOIN field ON field.kind_id = kind.id AND field.is_name = 1
LEFT JOIN value ON value.object_id = object.id AND value.field_id = field.id
WHERE kind.key = 'character' AND kind.deleted = 0 AND object.deleted = 0
ORDER BY object.position, object.id;
```

This lists each character still in the story, with its id. Put another
kind's key in place of `character` for that kind, except for the three with
no name field.

**Everything one object holds.** Put in an id the first query gave. A
choice shows as its option's label, and a reference stays the id of the
object it names:

```sql
SELECT field.key, value.side, COALESCE(choice.label, value.value) AS value
FROM value
JOIN field ON field.id = value.field_id AND field.deleted = 0
LEFT JOIN choice ON choice.id = value.value AND field.type = 'choice'
WHERE value.object_id = 'd03854cc6ea5c0dd'
ORDER BY field.position, value.side;
```

On a relationship, a field held each way gives two rows, one with the side
`ab` and one with `ba`.

**The scenes, and who wrote the words that stand.** A scene's name is its
title, or else the summary of the first event its `tells` value names, and
its prose is the version its `current` value names:

```sql
SELECT scene.id,
       COALESCE(title.value, summary.value) AS scene,
       version.number, version.writer, version.name, version.words
FROM object AS scene
JOIN kind ON kind.id = scene.kind_id AND kind.key = 'scene'
LEFT JOIN value AS title ON title.object_id = scene.id
  AND title.field_id IN (SELECT id FROM field WHERE is_name = 1)
LEFT JOIN value AS tells ON tells.object_id = scene.id
  AND tells.field_id IN (SELECT id FROM field WHERE key = 'tells')
LEFT JOIN value AS summary ON summary.object_id =
    substr(tells.value || ' ', 1, instr(tells.value || ' ', ' ') - 1)
  AND summary.field_id IN (SELECT id FROM field WHERE is_name = 1)
LEFT JOIN value AS current ON current.object_id = scene.id
  AND current.field_id IN (SELECT id FROM field WHERE key = 'current')
LEFT JOIN version ON version.id = current.value
WHERE scene.deleted = 0;
```

A scene with no prose yet shows no version. storypnt passes over a first
event that has been deleted, and this query does not.

**A scene's prose as it stands.** Put in a scene's id:

```sql
SELECT version.text
FROM value
JOIN field ON field.id = value.field_id AND field.key = 'current'
JOIN version ON version.id = value.value
WHERE value.object_id = '7ce603cd31de5076';
```

**Every version of a scene.** `datetime` turns a time into a date, and
dividing by a million turns money into dollars:

```sql
SELECT number, writer, name, datetime(made, 'unixepoch') AS made,
       words, tokens_in + tokens_out AS tokens, cost / 1e6 AS dollars
FROM version
WHERE scene_id = '7ce603cd31de5076'
ORDER BY number;
```

These are the records that `storypnt authorship` counts from.

## Leave the writing to storypnt

Read a story as often as you like, but do not write to it from another
program, and above all not while storypnt may have it open:

- **The history would not know.** storypnt saves every change together with
  its record in `change` and `edit`, or not at all, so undo can always
  reach it. A row you write has no record. Undo cannot take it back, and
  undoing an earlier change to the same value puts that change's `before`
  back over yours without a word.
- **Nothing would check it.** storypnt checks a value before it stores it:
  a dial's range, a choice's options, the kind a reference may point at,
  and whether an object is locked against models and agents. The tables'
  own checks catch only some of that.
- **storypnt would have to wait.** While another program holds the story's
  write lock, storypnt waits for it, and after five seconds gives up the
  change it was making and reports the story as locked.

The promises in [What storypnt promises](trust.md) cover what goes through
storypnt, and nothing written to the file behind its back.

Instead:

- **For a program that changes a story,** serve the story over MCP with
  `storypnt mcp mybook.storypnt`. The program's changes then go through
  storypnt's checks, carry its name, and are listed in Review, waiting
  there for you when `:direct` is off. See [Agents](agents.md).
- **For a story as text,** `storypnt dump mybook.storypnt` writes it as one
  plain text file, `mybook.storypnt.txt`, that diffs and merges in git, and
  `storypnt load mybook.storypnt.txt --out again.storypnt` makes a new
  story file from that, with the same ids. A story read back has no
  history, none of the versions of its prose that the current ones were
  not made from, no state versions or drafts,
  and no proposals or runs. `load` never replaces a file, and reads only a
  dump in its own format. See [The command line](cli.md).
- **For the book itself,** use `storypnt export`. See [Books](books.md).

## Ids

Every id is 16 lowercase hexadecimal digits, such as `d03854cc6ea5c0dd`:
64 random bits, made by SQLite as `lower(hex(randomblob(8)))`. Ids are
random rather than counted, so that rows made in two copies of a story do
not share them.

An id never changes. A delete sets a flag and keeps the row, an upgrade
keeps every id, and `storypnt dump` and `storypnt load` carry every id
through the text, with the story's own id in `meta`. An id your program
keeps goes on naming the same thing.

Some columns are counts rather than ids: `seq` in `change`, `proposal` and
`run`; `number` in `version`, for each scene, and in `state_version` and
`draft`; and `n` in `edit`, `proposal_edit` and `run_step`. A count
belongs to one copy of a story: `change.seq` orders the changes in this
copy, while `change.id` names a change in every copy.

The built-in kinds and fields have different ids in every story: find them
by `key`.
