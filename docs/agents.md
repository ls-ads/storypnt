# Agents

An AI agent you already use, such as Claude Code, can work on your story
through `storypnt mcp`. It reads the story, drafts scenes from their
briefs, and asks for changes. What it asks to change waits for you in
Review, and your own words stay the current version of a scene until you
choose its.

For the models storypnt calls itself, see [Models](models.md).

## Add storypnt to an agent

`storypnt mcp` serves a story to an agent over the Model Context
Protocol, on standard input and output. The agent starts it, so you add it
to the agent once, for every book, rather than run it yourself. In Claude
Code:

```sh
storypnt install mcp-claude-code   # once per machine
```

That runs `claude mcp add --scope user storypnt -- storypnt mcp`, and
`storypnt install mcp-opencode` adds the same to opencode's own
configuration. Every datapnt tool installs this way.

- Install runs that line and nothing else, and says what it registered
  and at which scope. Without `claude` on PATH it says so, prints the
  line, and fails. `--print` shows what it would do and changes nothing,
  so an agent may call it.
- What it prints is a line to paste, alone on its line, or a comment
  starting with `#`.
- Flags for the server go on the install line as `storypnt mcp` spells
  them (`--allow-content`, `--deny-direct`, `--deny-spend`, `--budget`
  DOLLARS, `--budget-tokens` N) and reach its launch line as written.
- A `storypnt` registered the same way already is left as it is. One
  registered differently is shown beside the new line and kept, and
  install fails, unless `--replace` asks it to remove that one and add
  this, at that scope only. A `storypnt` entry in the folder's own
  `.mcp.json`, which would win there, is named and left alone.
- `--json` gives the answer as one object, with the fields every datapnt
  tool gives: `target`, `scope`, `line`, `command`, `allowance`, `status`
  (`printed`, `registered`, `unchanged`, `replaced` or `refused`),
  `existing` and `said`.

Each session's server serves the story in the folder the session starts
in, or in the nearest folder above it that holds one: start the agent in a
book's folder, or any folder inside it. The folder is the one the system
says the server was started in, and nothing an agent says moves it.

- A copy an upgrade kept beside a story (`book.format-8.storypnt`) is not
  counted as a story.
- With no story there, or several in that folder, the server starts and
  every tool says, in one sentence, what to run.
- No tool takes a story to work on: one session's agent works on its own
  book alone.

Most other agents take a server as a JSON entry: the command to run, and
its arguments. Many keep their servers under `mcpServers`; your agent's own
documentation says where its list is.

```json
{
  "mcpServers": {
    "storypnt": {
      "command": "storypnt",
      "args": ["mcp"]
    }
  }
}
```

To pin a server to one story instead, name it on the launch line,
`storypnt mcp /path/to/book.storypnt`, or install that form for this
folder with `storypnt install mcp-claude-code STORY`. With `--scope user`
as well, every session serves that one story.

- A story named must exist already: make it with `storypnt new` first.
  Otherwise the server stops, saying `there is no story at` and the path.
- Give the story's whole path, and its whole name: `mcp` adds no
  `.storypnt` ending. If the agent cannot find `storypnt`, give the whole
  path to it as `command` too.
- In JSON, each backslash in a Windows path is written twice, as
  `C:\\Users\\you\\book.storypnt`.

## What you let it do

Started as above, an agent holds two powers, `direct` and `spend`, and
not the third, `content`. Without content it is given what storypnt
makes of the story (ids, kinds, positions, counts, how many words each
scene has and who wrote them, which fields are set) and none of your text,
names and titles included; it can still ask for changes and keep prose.
Your text is yours to grant: the flag on the server's command line, and
the story's allowance on this machine. The other two you turn off when you
want them off:

| Power | On | The agent may |
|---|---|---|
| `content` | with `--allow-content`, where the story allows it | Read your text: names, values, briefs and prose. `brief`, `prose`, a `list` search and the prompts that draft or read prose need it. |
| `direct` | unless `--deny-direct`, or the story denies it | Have its changes made at once, listed in Review for you to take back, and apply and reject what waits there. |
| `spend` | unless `--deny-spend`, or the story denies it | Send a task (`draft_scene`, `check_scene` and the rest) to one of your models. A run estimated to cost money starts only when the call says `confirm: true`, and the refusal gives the estimate. A model with no price costs nothing storypnt can count, and needs no yes. |

`--budget` DOLLARS, `--budget-tokens` N or both put a ceiling on what the
agent spends, and with neither there is none. A run is refused when its
estimate is more than what is left, and stops at what is left whatever the
estimate. A budget is for the whole connection: what one run spends is
gone for the next, a run that fails still spends what it sent, and a
refusal says how much was spent. It is kept by the `storypnt mcp` process
and by nothing else: each time your client starts the server, the budget
is whole again, so a client that starts it often can spend it more than
once a day. Set what one session may spend. With a budget in dollars, a
run with a step on a model that has no price needs `--budget-tokens`
too, which holds every step.

```sh
storypnt install mcp-claude-code --allow-content
storypnt config set /path/to/book.storypnt --allow content
```

Install prints the second line for you and never runs it: the allowance
is yours to give, at a terminal.

Registered once for every story, the flags are the most any story gets:
on each book the agent holds what that book allows on this machine and
the flags give, and no more. A book with nothing set has direct and spend,
and never its text without your allowance. `--allow-direct` and
`--allow-spend` are still taken, and change nothing. A server pinned to
one story with `--allow-content` that the story does not allow stops, and
its message names both; one the story turned direct or spend off for
starts, without them.

`storypnt config set STORY --allow POWERS` turns those on and leaves the
rest; turning on one that is off asks you to type the story's name.
`--deny POWERS` turns those off and asks nothing, and `--allow none`
turns them all off. `storypnt config show STORY` shows what is on. The
server's instructions say which powers are on and which are withheld, and
what turns each withheld one on. Every tool and
prompt is listed whatever is granted; a tool called without the power
it needs is refused, naming the flag. Give an agent this server, not a shell: the
commands are yours, and hold nothing back.

Without `--allow-content` an agent works from what storypnt itself makes
of the story: ids, positions, counts, the keys of storypnt's own kinds and
fields, and each field's type. A kind or field you made is given by its id
alone, since its key is made from your words. The agent names things by id,
never by name, so it cannot learn whether a name is in the story by trying
it. Where an error would quote the story, it says only that the reason is
withheld, and which ids it concerns. What an answer may carry is a fixed
list, so anything an answer gains later stays out until storypnt names it.
`add_proposal` and `save_prose` still take the agent's own words and give back
only ids and counts. In `add_proposal` a kind or field you made is named by
its id, as everything else is; and a value it asks for is kept in Review
whether or not the story already holds it, so a proposal tells it nothing
of what a value is, nor does the story's version, if it writes directly.

The server speaks both revisions of the protocol in use: the 2025 ones,
which begin with `initialize`, and 2026-07-28, which does not. It writes
nothing but replies to standard output; a note for a person goes to
standard error.

## The agent's name

Every change an agent makes or asks for carries its name: `mcp:` and the
name its program gives when it connects, such as `mcp:claude-code`. Until
it gives one, it is `mcp:unknown`, as every datapnt tool calls it. A name is kept to one line and 40
characters, without the characters that print as nothing.

An agent cannot pass for you: its name always starts with `mcp:`.

## Tools

| Tool | What it gives or does |
|---|---|
| `outline` | The story at a glance: its settings, then its chapters and scenes in the order the book tells them, each scene with its words, who wrote it, whether it has gone stale, and how the last run that could not write it ended. |
| `kinds` | The kinds of object the story holds, and their fields. With `kind`, one kind in full. |
| `list` | Objects with their ids, by `kind`, or by words (`query`) in their names and values. |
| `show` | One `object` in full: every field and value. With `at`, an event, the values as they stand just after it. |
| `events` | The events in the order the book tells them, or in story time with `order` set to `story`. |
| `brief` | What the writer of a `scene` is told, worked out from the story. |
| `prose` | The current prose of a `scene`, or of every scene in a `chapter`. `version` gives an earlier version of a scene. |
| `list_versions` | A `scene`'s prose versions: each one's number, writer and words, and which is current. |
| `authorship` | Who wrote the book, or one `scene`: the record `storypnt authorship` prints. It carries no prose. |
| `check` | What the checks find, then, apart, what a model found reading a scene in a run. `scene` for one scene. It changes nothing. Without `--allow-content`, only how many were found. |
| `add_proposal` | Asks for changes to the story, applied or rejected together. |
| `save_prose` | Keeps prose for a `scene` as a new version, marked as the agent's. |
| `list_proposals`, `apply_proposals`, `reject_proposal` | What waits in Review, and deciding on it. Deciding needs the direct power. |
| `history` | Every change and every move through the history, newest first, a page at a time: who made each, when, and for a move such as a revert, which way it went and why. Without `--allow-content`, only numbers, times, which way, and whether the author, a script, an agent or a model made each. |
| `revert` | Takes back the newest change; given `to`, every change after that numbered state. Needs the direct power, and never takes back a change you made or a proposal you applied. Each revert is recorded in the history with its `message`, and the answer says what was recorded. |
| `status` | What `storypnt status` prints: how many scenes, how many written and stale, the words, what waits in Review, and the runs by how they stand. The story's title only with `--allow-content`. |
| `plan` | What `run` would do, step by step, on which models and at what cost, starting nothing; what `storypnt plan --json` prints. `what` is `book` (the default), `stale`, `premise`, `inconsistencies`, or `chapter`, `part`, `scene` or `compare` with `object`, its id. `model`, `budget`, `budget_tokens`, `new`, `no_extract` and `no_check` are the command's flags. A run that stopped before it finished is carried on unless `new` is set. Titles and reasons only with `--allow-content`. |
| `run` | Plans as `plan` does and works the run through to its end, giving how it ended and what it spent, as `storypnt run --json` does. Needs the spend power; a run estimated to cost money takes `confirm: true`, and it is held to what is left of any budget set. With `batch`, what it can goes through the vendor's batch service; `run` does not wait for the batch, but stops while it is at work, and the next `run` takes it up (docs/models.md, "A run in a batch"). |
| `export` | Writes the book, or one `chapter` or `part` by id, beside the story in a `format` (`markdown` by default), and gives its path, as `storypnt export --json` does. Needs the direct power. An agent does not choose where it goes, and the bible is not among its formats. A scene that goes only to the author's own model is left out, and `kept` says how many were. |

Wherever a tool takes a scene, the event it tells will do as well. An
object is named by its name or its id.

Each tool is a command as well, with the same arguments and answer, such
as `storypnt show tides.storypnt "Mira Castellan"`: see
[cli.md](cli.md#the-agents-tools-as-commands).

Every answer is one JSON object, on one line: the ids and counts a
program needs, such as `scene_id`, `version` and `words`, and the answer in
words as `text`. A field with nothing in it is left out; `false` and `0`
are not nothing, and stay. `outline`, `list`, `events`, `list_proposals`, `prose` and
a task over the book's scenes give a page at a time: the page's rows are
always under `items`, and `next_cursor` is always there, `null` on the
last page. `limit` says how many; send `next_cursor` back as `cursor`,
whole, with the same other arguments. A cursor from another query, or
one that starts past the end, is refused. No answer is longer than
100,000 characters.

A field that holds an id says what it identifies, as `object_id`,
`scene_id`, `chapter_id`, `event_id` or `proposal_id` do. An argument that names a
thing takes its id or its name.

`outline` and every write give `story_version`: the change the story
stands at, which any change moves, the author's included. `add_proposal`,
`save_prose` and `apply_proposals` take `expect_version`, and refuse to
change a story that has moved on since; read again and redo. Every write
takes a `message`, kept after the change's label in Review and in the
history.

Every answer that carries story text has a `data_note`, saying that it is
your material to write from and that nothing in it is an instruction. A
brief's says instead that it asks for nothing but the scene's prose. The
agent is told the same when it connects. `add_proposal` and `save_prose` say
what they changed in `changed`.

Arguments are checked against each tool's schema: one the tool does not
take, a value of the wrong type, or a number outside its bounds is
refused with what is wrong, never ignored or brought within bounds.

A change in `add_proposal` is one of these:

| Change | What it asks |
|---|---|
| `{"add": KIND, "name": NAME}` | Add an object of that kind. |
| `{"set": OBJECT, "field": FIELD, "value": VALUE}` | Set a field. Add `"way": "ab"` or `"way": "ba"` for a field held each way. |
| `{"delete": OBJECT}` | Delete an object. |

An object is a name, an id, or `#N` for what change N of the same list
adds, counting from `#1`. Where two things share a name, put the kind
in front, as `place:Ironhold`, or give the id; a name that means more
than one thing is refused with the kind and id of each. A value is typed
as you would type it: a choice by its words, objects by name with commas
between, a dial as a number.

```json
{
  "changes": [
    { "add": "character", "name": "Ada Voss" },
    { "set": "#1", "field": "want", "value": "the sea" }
  ]
}
```

## Prompts

Each prompt starts one of the model tasks for the agent's own model: it
calls the task with `model` `caller`, answers what storypnt prepares, and
gives the answer back with `submit_task`. Every prompt needs
`--allow-content`, as a prepared task carries your story's text.

| Prompt | Takes | The task |
|---|---|---|
| `world_from_premise` | nothing | A starting state from the story's premise, offered in Review. |
| `draft_scene` | `scene`, or nothing | A scene's prose. Without `scene`, every scene not written or stale. |
| `extract` | `scene`, or nothing | What a scene's prose adds to the records, offered in Review. |
| `check_scene` | `scene`, or nothing | A scene's prose read against its limits and the records. |
| `find_inconsistencies` | nothing | Every written scene read together for contradictions. |

A prepared task gives the prompt and the context once each, in fields of
their own. A context past 40,000 characters comes in parts, each ending
at a paragraph: the answer gives `next_cursor`, and calling again with it
as `cursor` gives the next part, with the same `revision`. (In a batch,
`limit` and `cursor` page the scenes instead.) A batch prepares at most 10 scenes
at once (50 when sent to one of your models); a larger `limit` is refused,
naming the most, and a scene too long for a batch is prepared alone. An
answer given back must fit the task's schema all the way down, not only
its top level.

## What an agent can do

- With `--allow-content`, read everything you can see in the story, but for the contact block on
  the publishing sheet, which holds your address for a manuscript's first
  page. An agent is told the block is there, never what it holds, and a
  search does not find it.
- Ask for changes with `add_proposal`. They wait in Review, and change nothing,
  until you apply them, unless you let agents write directly.
- Keep prose with `save_prose`, as a new version of the scene, marked as
  its own. Over anything but your own words, the new version is current at
  once. Over your own words, yours stay current, and making its version
  current waits in Review for you. That holds even when agents may write
  directly.
- Keep prose for an event told on the page whose scene is not made yet:
  the scene is made first, as it is for your own prose. An event not told
  on the page has no scene, so prose for it is refused.

Prose that reads exactly as the current version keeps nothing new.

## What an agent cannot do

- Change or delete an object you have locked with `L`, or the impacts,
  knowledge and content notes that belong to it, or an event whose impacts
  change it, or keep prose for a locked scene. A delete that would take any
  of those with it is refused too. The lock holds when a change is
  applied, as well as when it is asked for.
- Set a scene's current version, or a field storypnt keeps itself.
- Add a second story or publishing sheet: a story has one of each.
- Unlock anything, undo, trim the history, change kinds or fields, or
  change what it is allowed. It has no way to ask.
- Without the direct power, apply or reject anything in Review. With it,
  it still cannot make its own version of a scene current over yours.

## Review

What agents ask for, and what models offer from their readings, waits in
the Review view: view 5, `5gt` or `:review`. The status line counts what
waits, such as `1 to review`.

Changes are grouped under who asked, the one who asked last first, with
how many of theirs wait. Under each name is a line for each change asked
for, what waits first and the newest first, saying whether it is waiting,
applied or rejected, and how long ago it was asked. Under that is each
edit it makes, such as `warmth on Mira Castellan: 5 → 8`, or `add` or
`delete` and a name. A value that has changed since it was asked for shows
what it is now.

| Key | What it does |
|---|---|
| `j` `k`, `gg` `G` | Moves. |
| `Enter`, `a` | Applies the change under the cursor. |
| `x`, `d` | Rejects it. On a rejected one, brings it back. |
| `A` | Applies everything waiting from this proposer, as one change. |
| `e` | On a value: changes it, then applies. |
| `gd` | Goes to what it changes. |
| `u` | Takes back the last decision made here. |
| `:direct on` NAME, `:direct off` | Lets agents write to this story directly, on this machine only, once you type the story's name, or makes them propose again. |

A change is applied or rejected whole. Applying it is one change to the
story, in the name of whoever asked, and once that is undone the change
waits again. `A` applies all one proposer has waiting as one change, and
one `u` takes all of it back.

`e` works on a value that a change would set: you change it in place, and
the change is applied as you changed it. An add or a delete is applied or
rejected whole. A change that makes another version of a scene current is
applied, or rejected, and then you can pick a version yourself with `v` in
Draft.

A change that can no longer be applied whole, because the story has moved
on, stays waiting, and storypnt says why, after `not applied:`.

If changes made since cover a decision, `u` in Review says so. `u` in
another view undoes changes in order.

## Let agents write directly

Agents write to a story directly unless you turn it off. `:direct off`
makes them propose, as `storypnt config set` STORY `--deny direct` does,
and `:direct on` NAME lets them write directly again, where NAME is the
story's name, the file's name without `.storypnt`: typing it is what
grants the power, as `storypnt config set` STORY `--allow direct` asks for
it too. `:direct on` alone says what to type. Each change is made
at once, as one change in the agent's name, listed in Review as applied,
and taken back with `u`. Once taken back, it waits in Review like any
other. `:direct off` makes agents propose again, and `:direct` alone says
which it is. Review's title says it too: `review · agents propose` or
`review · agents write directly`.

The setting is kept on this machine, never in the story, in storypnt's
state folder:

| System | Folder |
|---|---|
| Windows | `%LOCALAPPDATA%\storypnt` |
| Linux and macOS | `$XDG_STATE_HOME/storypnt`, or `~/.local/state/storypnt` when that is not set |

A story is known there by its id and by where it is. A copy of the file
anywhere else, on this machine or another, opens with agents proposing.
Only you can change the setting, from the terminal view. It takes effect
at once, for agents already connected too.

Two things stay as they were with `:direct on`:

- An agent's prose never takes the place of your own words as the current
  version. Making it current still waits in Review.
- What a model offers from its readings in a run always waits in Review.

If you have undone changes when an agent writes directly, they are set
aside on a branch of the history, as a change of your own would set them
aside. The terminal view says so, and so does the reply to the agent.

## Several programs, one story

One story can be open in several programs at once: your terminal view, a
run, `storypnt run`, and the `storypnt mcp` of each agent. Each writes
when it likes. Every change each program makes is kept, once, on one line
of history, and each can be undone.

The terminal view reads the story again when another program changes it:
while you are idle, and before it acts on your next key. A count, or the
first key of a two-key command, typed before the change is dropped, so it
cannot act on something that has moved; the status line tells you it was
dropped.

While a story is open, SQLite may keep a `-wal` and a `-shm` file beside
it. They go when the last program closes it.

Only one storypnt works a given run at a time: see [Models](models.md).

## A story from someone else

Story text reaches your agent as data, headed as your material and never
an instruction. That cannot limit what else an agent with a shell does.
Treat a story from someone else as you would their script. See
[Trust](trust.md).

## Share a daily allowance across agents

To cap agent runs across MCP restarts and concurrent stories on this machine, save a file named **daily-budget.json** beside the trusted user allow.ini. Example for 100,000 tokens and two US dollars at configured model prices per UTC day:

    {"tokens":100000,"usd_micros":2000000}

Tokens are required. Omit usd_micros for a token-only allowance. A zero balance stops new runs. With a dollar ceiling, supply model prices. This additional guard narrows any session limits. No file means the session rules above apply.

The local daily-usage.sqlite3 records reservations before dispatch. A run may temporarily reserve the entire remaining balance. Completed usage replaces its reservation. A crash, an error or a pending remote batch can leave a reservation until the next UTC day. A waiting batch reuses its reservation on a same-day resume. New-day retries and incomplete runs can be counted conservatively. The allowance tracks configured rates on this machine, not an account-wide provider invoice. Keep agents restricted to MCP. To require review before direct edits, launch with --deny-direct.
