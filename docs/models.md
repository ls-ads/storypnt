# Models

storypnt calls a model to draft scenes, to read what was drafted, and to
start a story from its premise. You set up each model once, in a file
called `providers.ini`. Before a run sends anything, storypnt shows you
what it will send, to which model, and what it should cost, and waits for
your yes. A key never goes in `providers.ini`, nor anywhere else storypnt
writes.

A model is reached with a key from its vendor, on your own machine, or on a
subscription you pay for, through the vendor's own agent program: see
[Subscriptions](#subscriptions).

An AI agent you already use can work on a story too, through
`storypnt mcp`: see [Agents](agents.md).

## Set up a model

```sh
storypnt config set opus --api anthropic --model claude-opus-5-5
storypnt config set local --api compatible --model llama3.3 --endpoint http://localhost:11434/v1
storypnt config check opus
```

The word after `add` is the name you give the model. It is one word, and
you use it everywhere else: `storypnt run --model opus`, a scene's
`model` field, and the plan of a run. `config check opus` asks the vendor
whether the model answers, and sends nothing of any story.

At a terminal, `config set` asks for what the flags leave out: the API,
the vendor's name for the model, the address for `compatible`, and where
the key is. Where nobody can answer, as in a script, it asks nothing and
stops on what is missing.

It says what it set up, such as `added opus: claude-opus-5-5 (Anthropic)`.
If storypnt does not know what the model costs, it says so: add
`--price-in` and `--price-out`, or no run with that model can be held to a
limit in money.

To change a model, `add` it again with the flags to change. storypnt asks
before it changes a model that is set up already, and where nobody can
answer, it stops instead. `--force` changes it without asking. Every
setting you do not change stays as it was.

## The four APIs

`api` says how storypnt speaks to the model. Nearly every vendor speaks one
of four.

| `api` | For | Its usual key | Its address |
|---|---|---|---|
| `anthropic` | Anthropic's models | `ANTHROPIC_API_KEY` | `https://api.anthropic.com` |
| `openai` | OpenAI's models, through its Responses API | `OPENAI_API_KEY` | `https://api.openai.com/v1` |
| `compatible` | Chat Completions: most other vendors, such as OpenRouter, Mistral, xAI or DeepSeek, and servers on your own machine, such as Ollama, LM Studio or llama.cpp's server | none | none: give `url` |
| `gemini` | Google's Gemini models | `GEMINI_API_KEY` | `https://generativelanguage.googleapis.com` |

`claude`, `responses`, `chat` (or `openai-compatible`) and `google` are
read as the API they name.

A fifth `api`, `agent`, is no API: it starts a vendor's own agent program,
which drafts on your subscription. See [Subscriptions](#subscriptions).

`url` is where the vendor's own paths begin: storypnt adds
`/v1/messages` for `anthropic`, `/responses` for `openai`,
`/chat/completions` for `compatible` and `/v1beta/models/` for `gemini`.
So Ollama is `http://localhost:11434/v1`.

Every answer is streamed, and shows in the Run view as it arrives. A model
storypnt calls is given no tools: it is sent text, sends back text, and can
reach nothing else.

## Where providers.ini is

`storypnt config path` prints where it is. It sits in storypnt's config
folder:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\storypnt` |
| Linux and macOS | `$XDG_CONFIG_HOME/storypnt`, or `~/.config/storypnt` when that is not set |

`storypnt config edit` opens a copy of it in the editor `VISUAL` or
`EDITOR` names, or else `vi`, or Notepad on Windows, run as `e` runs it in
the terminal view. When the editor closes it checks the copy, and puts it
in the file's place only if it is right; otherwise the file is left as it
was, and the next `config edit` opens your copy again.

## The format of providers.ini

```ini
; the models storypnt may call
[opus]
api = anthropic
model = claude-opus-5-5
default = yes

[haiku]
api = anthropic
model = claude-haiku-5-5
for = check, extract

[local]
api = compatible
model = llama3.3
url = http://localhost:11434/v1
```

Each model is a section: its name in brackets, then one setting to a line,
as `setting = value`.

- A name is one word, and no two sections share one.
- A line that starts with `;` or `#` is a comment. So is the rest of a line
  after a space and a `;` or `#`. A value cannot hold either, then, and
  that includes a `key_command` or a `command`: `storypnt config set`
  refuses one that does, and one with a line break, and writes nothing. A
  command that needs them can go in a script.
- Setting names are read in any case, and so are the words `api`, `for`
  and `default` take. If a section gives one twice, the last counts. An empty value counts as not given.
- Lines before the first section are ignored.

storypnt checks the whole file each time it reads it, and names the section
at fault, such as `[opus]: no setting is called modle`. It reads the file
afresh for each run it plans, so a model you add is there at once.

## Settings

| Setting | What it holds |
|---|---|
| `api` | Needed. `anthropic`, `openai`, `compatible`, `gemini` or `agent`. |
| `model` | The vendor's name for the model, such as `claude-opus-5-5` or `llama3.3`. Needed, but for `agent`, where it is the name each version is recorded under, and the program's own name when left out. |
| `url` | Where the model answers, starting `https://` or `http://`. Needed for `compatible`; `agent` has none. |
| `command` | For `agent`, and needed there: the command that starts the program in its ACP mode. |
| `vendor` | Who sells it. Left out, it follows from `api`, for `compatible` from the address, and for `agent` from the program. |
| `key_env` | The environment variable that holds the key, when it is not the API's usual one. |
| `env_file` | An env file of `NAME=value` lines, by its whole path, read for the key's variable before the environment is. It goes with `key_env` (or the API's usual variable), not with `key_command`. storypnt never reads a `.env` you did not name. |
| `key_command` | A command that prints the key. A section has `key_env` or `key_command`, not both. |
| `price_in` | Dollars a million tokens sent, such as `4` or `0.20`. Given with `price_out`. |
| `price_out` | Dollars a million tokens written back. |
| `price_cache` | Dollars a million tokens read from the vendor's cache. Left out, the same as `price_in`. |
| `price_cache_write` | Dollars a million tokens written to the vendor's cache. Left out, the same as `price_in`. |
| `context` | How many tokens the model reads at most. storypnt reads and keeps it, but this version does not use it. |
| `max_output` | The longest answer the model gives, in tokens. A run never asks it for more. |
| `tools` | `yes` or `no`: whether the model can ask for tools, which a talk needs. Without it, storypnt goes by what the vendor says, then by its own table, which lists only models that can; a model nobody speaks for is offered a talk. |
| `for` | The jobs it is for: `draft`, `check` and `extract`, with commas between. Left out, all three. |
| `above` | A content level and a band, such as `sex 2`: the model drafts every scene above it. |
| `default` | `yes` for the model to use when nothing says which, or `no`. |

A token count may have commas or `_` in it, such as `128,000`. A price may
have a `$` in front.

Each version a model writes records the model and its vendor, as
`claude-opus-5-5 (Anthropic)`. For `compatible`, storypnt knows OpenRouter,
Mistral, xAI, DeepSeek, Groq, Together, Moonshot and Ollama by their
addresses. On your own machine it takes port 11434 as Ollama, 1234 as
LM Studio and 8080 as llama.cpp. Any other address is named by its host and
port, never with a name or password from it.

Some things are refused, whatever else the section says:

- a setting called `key`, `api_key`, `apikey`, `token`, `secret` or
  `password`;
- a value that looks like a key itself, in any setting but `key_command`;
- from `config set`, a `url` with a password in it.

## storypnt config

| Command | What it does |
|---|---|
| `storypnt config` | Prints where `providers.ini` is, then lists the models. |
| `storypnt config set NAME [FLAGS]` | Adds a model, or changes one. `config add` is refused, naming `set`. |
| `storypnt config list` | Lists the models: each one's name, the vendor's name for it, the vendor, and its price with where the price comes from. `ls` is the same. |
| `storypnt config show NAME` | Prints one model's section, with a line saying what its `api` stands for. |
| `storypnt config check` | Checks `providers.ini`, and counts the models. |
| `storypnt config check NAME` | Asks the vendor, with the model's key, whether the model answers, how much it reads and writes, whether it can use tools where the vendor says, and what it costs. It sends nothing of any story. |
| `storypnt config edit` | Edits a copy of `providers.ini`, which replaces it once it checks out. |
| `storypnt config remove NAME [--yes]` | Removes a model, after asking. `rm` is the same. |
| `storypnt config path` | Prints where `providers.ini` is. |

The flags of `config set`:

| Flag | Sets |
|---|---|
| `--api API` | `api` |
| `--model ID` | `model` |
| `--endpoint URL` | `url` |
| `--vendor NAME` | `vendor` |
| `--key-env VAR` | `key_env` |
| `--env-file PATH` | `env_file` |
| `--key-command CMD` | `key_command` |
| `--price-in DOLLARS` | `price_in` |
| `--price-out DOLLARS` | `price_out` |
| `--price-cache DOLLARS` | `price_cache` |
| `--for JOBS` | `for`, such as `--for check,extract` |
| `--above 'KEY BAND'` | `above`, such as `--above 'sex 2'` |
| `--default yes` | `default` |
| `-f`, `--force` | Changes a model that is set up already, without asking. |

`--price-in=4` works as `--price-in 4`. `price_cache_write`, `context`,
`max_output` and `tools` have no flag: set them with `storypnt config edit`.

At a terminal, the question about the key takes the name of an environment
variable, or `!` and a command, such as `!pass show anthropic`. An empty
answer keeps the API's usual variable; for `compatible`, it means no key.

## Keys

storypnt never keeps a key. It reads the key each time it calls a model,
holds it for that call only, and writes it nowhere: not in
`providers.ini`, and not in the story.

A key comes from one of two places:

- An environment variable: the API's usual one, as in the table above, or
  the one `key_env` names. A `compatible` model has no key unless you name
  one.
- A command: `key_command` runs through `sh -c` (`cmd /D /S /C` on
  Windows), and the first line it prints that is not blank is the key. Its
  input is closed, so a command that would ask you something fails instead
  of waiting.

```sh
storypnt config set opus --api anthropic --model claude-opus-5-5 --key-command "pass show anthropic"
storypnt config set sonnet --api anthropic --model claude-sonnet-5-5 --key-env WORK_ANTHROPIC_KEY
```

When there is no key to be had, storypnt says why, such as
`no key: ANTHROPIC_API_KEY is not set in the environment`, or
`key_command failed:` and the first line the command wrote. A plan names a
missing variable before anything starts. A `key_command` is run only when
a call is made.

## Prices

A plan, its estimate and a limit in money need a price for each model.
storypnt takes the first of these it has:

| Price | Shown as |
|---|---|
| Yours, from `price_in` and `price_out` | `at the price in providers.ini` |
| The vendor's, where the vendor says one | `at the vendor's price` |
| storypnt's own table | `at list prices of 2026-12-04, an estimate` |
| None, for a model on your own machine | `free: it runs on this machine` |

Of the four APIs, only `compatible` has vendors that say their prices,
OpenRouter among them. storypnt asks the vendor of each such model that is
not on your machine, and has no price of yours, before the first plan
the terminal view shows and before `storypnt run` plans. It sends no key
and nothing of the story, and waits ten seconds at most for them all.
Opening a story contacts nobody.

The table is storypnt's own list of what many models cost, and the most
each reads and writes, as of the date it gives. It finds a model by the
vendor's name for it, which may carry a date (`-20261101`), a tag
(`:latest`) or a router's prefix (`anthropic/`). Case and dots do not
matter. A vendor can change its prices after that date, so a price from
the table is shown as an estimate.

Your own price always comes first. To use one:

```sh
storypnt config set opus --price-in 4 --price-out 20 --price-cache 0.20 --force
```

When nothing gives a price, the plan says
`price not known: price_in and price_out in providers.ini say it`, and the
run can be held to a limit in tokens only.

The part of a brief that every scene shares is sent first, and marked for
the vendor's prompt cache, so the calls after the first pay less for it.
The estimate counts that saving, and the plan says about how much it is.
With a price of your own but no `price_cache`, tokens read from the cache
are counted at `price_in`.

Estimates are worked out on your machine: no vendor is asked to count
anything. A scene with no word target is planned at 1,500 words. Once a
model has written enough of this story, its estimates go by how much it
has written.

## Which model does what

A run has a model of its own, and a step can have another.

The run's model is the one `--model NAME` names for `storypnt run`, or
`m` chooses in the plan. Otherwise it is the default:

1. the model marked `default = yes`, unless its `for` leaves out `draft`;
2. else the first whose `for` lists `draft`;
3. else the first with no `for`;
4. else the first in the file.

A scene can name its own model in its `model` field, and that model drafts
it, whatever the run's is. If `providers.ini` has no model by that name,
the run cannot start until you set one up or leave that step out.

`above` gives a model the scenes past a content level. With
`above = violence 3`, every scene whose limit for violence is above band 3
is drafted by that model, unless the scene names its own. The level is one
of the story's content dials, such as `sex`, `violence`, `language` or
`politics`. If more than one model fits, the first in the file takes the
scene.

A reading goes to the model whose `for` lists its job: `extract` to read
for what is new, `check` to read against limits and records. Without one,
the model that wrote the scene reads it. A scene drafted by its own model,
or by an `above` model, is always read by the model that wrote it, so prose
meant for that model goes to no other.

Nor does it go to an agent, whatever powers it holds. An agent's `brief`
and `prose` of such a scene are refused, a chapter's prose names it and
leaves its text out, `find_inconsistencies` for the agent's own model
reads the book without it and says which scenes it left out by id, and an
answer the agent submits for it is not kept. Nor is anything made from
it: the next scene's brief says only that the scene before goes to your
model, with none of its events or last words; `check` refuses the scene,
and for the book leaves out what it found there and says how many scenes
it left; what a model read in it waits in Review, but `list_proposals`
does not list it; a task's note on it is kept back; and `show` refuses
the scene and the events it tells, which `events` lists by place and id
only. Nor is its name, or the name of an event it tells: wherever an
answer would say one, in the outline, the plan's titles, a later scene's
brief, an error, it reads `[kept from agents]`; `list` never finds such
a scene by its words; a change to it waiting in Review is not listed, by
the scene's routing now, not when the change was asked for; and a task
on your own model that fails there says only that it failed. If
`providers.ini` cannot be read, no scene's text goes to an agent until
it can, and no scene's or event's name either. You read it all as ever.

What routing does not keep back is your plan: the plot facts you or an
agent entered as the story's structure. A later scene's brief still says
who knows what and how people stand after a routed scene, without naming
its events. What a model read out of the routed prose stays kept back
until you accept it into the story. Names are hidden as whole words: one
shorter than three characters is not, and a scene named with a common
word hides that word wherever it stands alone.

## Proxies and certificates

A model elsewhere is reached through the proxy the environment names.
storypnt uses one proxy for every such call: the first of `ALL_PROXY`,
`HTTPS_PROXY` and `HTTP_PROXY` that is set, in capitals or not, whatever
the model's address begins with. A host that `NO_PROXY` lists is reached
directly.

A model on your own machine is never reached through a proxy, whatever the
environment says: the plan has told you that its text stays on this
machine. That is `localhost`, a name ending in `.localhost`, an address
starting `127.`, or `::1`.

A vendor's certificate is checked against your system's own store. No
redirect is followed: an address that sends the call on is reported, and
nothing goes where it points. If that is where the model is, set its `url`
to it.

## Start a run

In Draft, `r` plans a run for what is under the cursor: a scene, a
chapter, a part, or the book's own line for the whole book. `R` plans a
rebuild of every scene in the book that has gone stale.

`:run` does the same from any view, by name:

| Command | Plans |
|---|---|
| `:run book` | The whole book. `:run` alone is the same. |
| `:run stale` | A rebuild of every stale scene, as `R` does. |
| `:run chapter NAME` | One chapter. |
| `:run part NAME` | One part. |
| `:run scene NAME` | One scene, found by its own name or by the event it tells. |
| `:run premise` | A start from the premise, as "A start from the premise" below says. |

A name is written as it is, such as `:run chapter Low Water`, and may be in
quotes. `storypnt run` takes the same words.

In a run over the whole book, one part or chapter, or the stale scenes:

- A scene with no prose is drafted.
- A scene a model drafted, and still current, is left as it is. The plan
  only counts it.
- A scene a model drafted that has gone stale is drafted again if its own
  events changed. If all that changed is how the scene before it ends, only
  its opening is rewritten (`seam`). Otherwise it is revised: the model is
  sent the scene and how its brief now differs, and sends back only the
  passages to change.
- A scene whose current version a model did not write, because you wrote
  it or an agent did, is left alone. The plan says `yours`, or names the
  agent, as in `scribe's`.
- A scene marked final is left alone.

A scene you name, with `r` on it or `scene NAME`, is drafted whatever it
holds. If it held your words, the new version becomes current, and yours
stays among its versions.

If you change a scene while a model writes it, your version stays current,
and the model's is kept beside it.

## The plan

The plan opens before anything is sent. It says:

- what the run covers, such as `Draft the book.`;
- each model it uses: its name, the vendor's name for it, the vendor, and
  its price with where that comes from;
- how many scenes are to be drafted, seamed, revised or kept, and how many
  readings follow;
- how many characters it sends, whether they stay on this machine, and
  about how many words it writes;
- the estimate, in tokens and dollars, and what the vendor's cache saves;
- its limits, such as `Stops at $6.20 or 310,000 tokens, whichever comes first.`;
- how many scenes it leaves as they are, and how many are drafted and
  current already;
- anything that stops it starting, after `Cannot start:`.

Then each step, on a line of its own: what it does (`draft`, `seam`,
`revise`, `keep`, `extract`, `check` or `outline`), the scene, the model,
why, and what it should cost. Last, each scene it leaves, and why.

| Key | What it does |
|---|---|
| `y` | Starts the run. Only a `y` pressed by itself counts: one that comes with other keys, as in a paste, is ignored. |
| `Esc`, `q`, `n`, `Ctrl-c` | Leaves without starting. Nothing is sent. |
| `j` `k` | Moves between the steps. |
| `l` `h` | Changes the step under the cursor. A writing step goes round draft, revise, seam, keep and left out; a scene with no prose yet can only be drafted or left out. A reading is in or out. |
| `Space` | Leaves the step out, or puts it back. |
| `e` | Leaves out every reading for what is new, or puts them back. |
| `c` | Leaves out every reading against limits and records, or puts them back. |
| `m` | Plans the run again with the next model in `providers.ini`, keeping your changes to the steps. |

The estimate and the limits follow each change. `keep` sends nothing: it
keeps the prose as it is, and the scene is no longer stale. A reading goes
with its writing, so leaving out a draft, or keeping the prose as it is,
leaves out its readings too.

`m` changes the run's model, which drafts every scene that does not name
its own. There is no key for one step's model: to give one scene its own
model, set the scene's `model` field.

Every run first numbers the state the story is in, naming it `before run 3`
for run 3.

## Limits

Every run stops at a limit in tokens and a limit in dollars, whichever
comes first. Each is half as much again as the estimate, unless
`storypnt run` is given its own. A run whose price is not known, or that
costs nothing, has a limit in tokens only.

Before each call, storypnt checks the call fits in what is left. If it
would not, the run stops there, and says so:
`"The storm" would go over the budget: it is expected to cost $0.42, and $0.31 of the $6.20 is left`.

No call is allowed more tokens than the limits have room for. As the
answer arrives it is counted, and an answer that reaches a limit is stopped
there, and nothing of it is kept: `reached the budget of $6.20`.

In the terminal view the limits are always half as much again as the
estimate. `storypnt run` takes `--budget` in dollars and `--budget-tokens`;
each sets one limit, and the other stays as it was.

## The Run view

View 4, `4gt` or `:runs`, lists every run, the newest first, and the steps
of the run under the cursor: what each did, how it ended, and what it
spent. While a run works, its answer shows as it arrives, and the status
line shows its progress, such as `run 3 2/12`.

| Key | What it does |
|---|---|
| `j` `k` | Moves down and up. |
| `Tab`, `l`, `h` | Moves between the runs and the steps. |
| `Enter` | On a step, opens its scene in Draft. On a start from the premise, opens Review. |
| `r` | Carries on the run under the cursor. |
| `Ctrl-c` | Stops the run at work. |

Only one run works at a time in a terminal view. While one does, `r` in
Draft says `run 3 is at work: Ctrl-c stops it`.

## Stop a run

`Ctrl-c` stops a run at once, from any view: the call in flight ends, and
nothing of the answer it was writing is kept. What that call used until
then still counts as spent. The step and the run are marked stopped, with
the note `you stopped it`.

`Ctrl-c` does not quit storypnt. `q` while a run works stops the run, then
quits, and a second `q` quits at once. `:q!` quits even while a run is at
work, stopping it.

## Carry on a run

Each step is kept as it ends, so a run that was stopped, that failed, or
whose storypnt was killed, can carry on where it was.

- In the Run view, `r` on the run plans what it has left: every step that
  was waiting, failed or stopped. That includes the failed steps of a run
  that otherwise finished, such as a scene the model refused.
- `storypnt run STORY` carries on a run that did not finish, before it
  will start a new one: `Carry on run 1: the book.`

The plan opens as before, and nothing is sent until `y`. A run carried on
keeps the steps it was given, so they cannot be changed, and its limits
count from where it starts again. A scene that has left the book since is
left out of it. A model that has left `providers.ini` stops it from
starting.

While a run works, a file named for the story and the run, such as
`book.storypnt-run3.lock`, sits beside the story. Another storypnt will
not carry that run on while it is held: it says
`run 3 is at work in another storypnt`. The file goes when the run stops.
One left behind by a storypnt that was killed holds nothing.

## After a scene is written

A scene a run drafts, seams or revises is then read by a model twice. Each
reading is a step of the run, with its own model and price.

The first reads the prose for what it says that the story does not hold
yet: characters, places and groups it does not have, items, relationships,
facts and lore, who knows what, and content notes. What it finds is offered in Review as one
proposal, from `opus, from the drafts` for a model called `opus`, each
change marked with the scene it came from. Nothing goes into the story
until you apply it, even when agents may write to it directly. A change the
story cannot take is left out, and the step's note says why.

The second reads the prose against the scene's limits on violence and
sexual content, and for up to five places where it goes against the
story's records. It is a reading, never a score. What it found is kept
against the version it read, and holds only while that version is
current. It shows apart from the checks: under `x` in Draft, in `:checks`,
from `storypnt check`, and to agents. `storypnt check` prints it, but does
not fail on it.

`e` and `c` in the plan leave out either reading, as `--no-extract` and
`--no-check` do for `storypnt run`.

## Refused, cut off or failed

A call that does not finish keeps nothing as a draft. How it ended decides
what happens next:

| Ended | What happens |
|---|---|
| Refused | The model or the vendor's filter would not write it. The step fails, with `refused:` and the reason. The run goes on. |
| Cut off | The answer reached the most it was allowed. The step fails: `cut off at N tokens, the most it was allowed: not kept`. The run goes on. |
| Stopped | You stopped it, or it reached a limit. The run stops. |
| Failed | The call could not be made or the vendor answered with an error, such as no key or no connection. The run stops. |

A step also fails, and the run goes on, when the model sends back no text,
or sends a revision whose passages are not in the scene word for word.

storypnt never sends a call twice by itself. When a call fails after it
may have reached the vendor, the note says so: the vendor may have done the
work all the same, so storypnt does not ask again without you.

What storypnt says when a vendor answers with an error, before the
vendor's own words:

| Status | storypnt says |
|---|---|
| 400 | `VENDOR turned the request down` |
| 401 | `VENDOR did not accept the key`, and where it came from |
| 402 | `VENDOR asks for payment before it will answer` |
| 403 | `the key may not use MODEL` |
| 404 | `VENDOR has no model "MODEL", or nothing answers at URL` |
| 408, 504 | `VENDOR took too long` |
| 413 | `the brief is too long for VENDOR` |
| 429 | `VENDOR's rate limit was reached; wait, then try again` |
| 500 to 599 | `VENDOR had a problem (status N); try again later` |

When nothing answers, it says `cannot find HOST: check its address in providers.ini, and the network`
or `cannot connect to HOST: is it running?`.

## Why a scene is unwritten

When a run could not write a scene, Draft says so against it: `refused`,
`cut off`, `failed` or `stopped` in its state column, in place of its usual
state. The run's note is under the scene's pane, such as
`run 2: failed: refused:` and the reason. This stays until the scene has a
version made after that run began. Agents see the same in the outline.

## storypnt run

`storypnt run` runs a model with no terminal view.

```sh
storypnt run mybook.storypnt                      # the whole book
storypnt run mybook.storypnt chapter "Low Water"
storypnt run mybook.storypnt stale                # what changed since
storypnt run mybook.storypnt premise              # a start from the premise
storypnt run mybook.storypnt --model opus --budget 5 --yes
```

What to write is `book` (the default), `stale`, `premise`, or `chapter`,
`part` or `scene` and a name. The words may come before or after the flags.

| Flag | What it does |
|---|---|
| `-m`, `--model NAME` | Drafts with this model from `providers.ini`, in place of the default. |
| `--budget DOLLARS` | Stops the run at this much money, such as `5` or `2.50`. |
| `--budget-tokens N` | Stops the run at this many tokens. |
| `--no-extract` | Leaves out the readings for what is new. |
| `--no-check` | Leaves out the readings against limits and records. |
| `--batch` | Sends what it can through the vendor's batch service: see "A run in a batch" below. |
| `-y`, `--yes` | Starts without asking. Needed where nobody can answer. |
| `--new` | Starts a new run, even though an earlier one did not finish. |

`--model=NAME`, `--budget=5` and `--budget-tokens=N` work too.

`run` prints the plan, its steps and the scenes it leaves, then asks
`Start? [y/N]` on standard error. `storypnt plan` takes the same words and
flags, but not `--yes`, prints the same plan, and stops: nothing is sent
to be written and nothing is spent. Without a terminal, and without `--yes`, it stops there:
`a run waits for your yes: add --yes to start it without being asked`.

Once started, it prints a line as each step begins, such as
`[2/6] drafting "The storm" with opus, from 18,400 characters of brief`,
and one as it ends, with its tokens and cost. At the end it says how the
run ended and what it spent. A whole-book run that finishes makes a draft
of the book.

It exits with 0 when the run is done, and with 1 when it stopped or
failed, saying `storypnt run STORY carries it on`.

If an earlier run did not finish, `run` carries it on first, and takes
no words, `--model`, `--no-extract` or `--no-check` while it does. Given
any of them, it says
`run 1 (the book) has not finished: storypnt run STORY carries it on, or --new starts another`.
`--budget` and `--budget-tokens` still apply.

`run` has no stop key of its own: `Ctrl-c` ends storypnt at once, and the
next `storypnt run` carries the run on.

## A run in a batch

Anthropic and OpenAI each have a batch service: many requests sent at
once, answered within a day, at half the usual price. `storypnt run
--batch`, or the `run` tool with `batch`, sends through it each step that
needs nothing another step of the run writes:

- a scene's writing, unless the run also writes the scene before it, whose
  prose the brief carries;
- a reading of a scene, unless the run also writes that scene.

The steps that need another's writing run one by one after the batch has
ended, as any run's steps do. So does every step of a model whose vendor
has no batch service storypnt speaks, such as a `compatible` or `gemini`
model, or an agent program. The plan says which steps go in the batch, at
the batch price, and why the rest do not:

```text
  In a batch: 4 steps, at the batch rate of half the price, answered within a day.
  6 steps need what others write, so they run after the batch.
```

and each step in the batch is marked `in a batch` in the list. One budget
holds the whole run, the batch and the steps after it alike. Nothing is
sent until your yes.

A batch goes to each model in the run. `storypnt run` then asks after it,
more seldom as time goes on, until it ends, and keeps each answer as that
step's own: the scene's prose, or a reading offered in Review, as a call
gives. Each step keeps the batch's id, and `storypnt status` names every
batch a run still waits on.

An ask the batch could not do fails by itself, with the vendor's reason
and the batch's id in the step's note, and the run goes on; so does one
the batch did not reach before it expired. A failed step is carried on as
any other, one by one.

A run stopped while its batch is at work, or whose storypnt was killed,
carries on from the batch: nothing is sent again, and its answers are
kept once it ends. The `run` tool does not wait: it says the batch is at
work and stops, and the next `run` takes it up. A run left for another
with `--new` has its batch cancelled at the vendor, and its steps, if it
is ever carried on, are asked one by one.

## A start from the premise

A story with a premise and little else can start from it. Write the
premise on the story's sheet, at the top of the World view, then use
`:run premise` or `storypnt run STORY premise`.

The plan has one step, `outline`. The model is sent the story's sheet, the
premise and what the story holds already, and is asked for a cast, their
relationships, places, groups, items, facts, arcs, parts, chapters, and
the events in the order the book tells them.

It all arrives in Review as one proposal, from `opus, from the premise`
for a model called `opus`. Nothing is made until you apply it. Applying it
is one change, which one `u` takes back. What you had made already is
kept, and built around. A change the story cannot take is left out, and
the step's note says why.

## Talk with a model

`t` in the Run view lets you talk the story over with a model: ask it
about the story, ask it for ideas, or ask it to change something. It reads
what it needs through the tools an agent has, listed in
[Agents](agents.md#tools), and is held to the same rules. Whatever it asks
to change waits in Review under its name and `in a talk`, such as
`opus, in a talk`, unless `:direct on` lets agents write to this story
directly. Prose it keeps for a scene is a version marked as the model's.

First a box says which model it is and who runs it, what its first call
should cost, and where the talk stops: at a million tokens or $2,
whichever comes first. Nothing is sent until you press `y` by itself. `m`
offers the talk with the next model set up, and `Esc` leaves it.

Then a line opens at the bottom. Type what to say, and `Enter` sends it.
The answer shows under the talk's steps as it arrives, with a line for
each tool the model uses, such as `· read Bram`. `t` says more, and `T`
reads the whole talk from its start. `Ctrl-c` stops the model answering:
the call ends at once, and what you said stays said.

`:talk` offers one from any view:

| Command | The talk |
|---|---|
| `:talk` | With the model marked `default = yes`, or else the first set up. |
| `:talk NAME` | With the model called NAME in `providers.ini`. |
| `:talk NAME $5` | With that model, stopping at $5 in place of $2. |

What to know about a talk:

- It is a run of its own, listed in the Run view as `talk with` and the
  model's name. Each call is a step of it, with what the call did and
  spent: `used read, propose`, or `answered`.
- One thing you say can take several calls: the model reads, asks for a
  change, then answers. After 16 calls in a row with no answer, the talk
  stops and waits for you to say how to go on.
- Each call sends the whole talk so far, so calls cost more as a talk
  grows. storypnt asks a vendor that caches to keep what was sent before,
  which costs less to send again.
- What was said lasts as long as storypnt is open. What came of it stays
  in the story: the changes in Review and the prose in Draft. A talk is
  never carried on: `t` begins another once storypnt has started again.
- A talk is with one model from its first word to its last. `:talk` with
  another begins another talk, and the open one ends.
- An agent program is not talked with here: it works on the story through
  `storypnt mcp`, as [Agents](agents.md) describes.
- A model whose vendor says it cannot use tools is offered no talk, since
  the talk works through them. OpenRouter says so of each model it lists;
  `storypnt config check NAME` shows what the vendor said.

## Subscriptions

A paid subscription to Claude, ChatGPT, Gemini or GitHub Copilot can draft
scenes in place of an API key, where the vendor allows it. storypnt does it
through the vendor's own agent program: it starts the program, signed in as
you signed it in, and talks to it in the Agent Client Protocol (ACP), which
these programs speak. storypnt never signs you in and never touches a
program's sign-in. You sign in with the vendor's program itself, as you
would to use it on its own; for an adapter, that is the program it drives,
such as Claude Code or Codex.

Set one up with `api = agent` and the command that starts the program in
its ACP mode:

```sh
storypnt config set claude --api agent --command "npx -y @agentclientprotocol/claude-agent-acp"
storypnt config check claude
```

| Subscription | Command | What it runs |
|---|---|---|
| Claude | `npx -y @agentclientprotocol/claude-agent-acp` | Claude Code, through an ACP adapter |
| ChatGPT | `npx -y @agentclientprotocol/codex-acp` | Codex, through an ACP adapter |
| Gemini | `gemini --acp` | Gemini CLI itself |
| GitHub Copilot | `copilot --acp --stdio` | Copilot CLI itself |

Those were the commands in December 2026, and each program's own
documentation has the current one. Any other program that speaks ACP is set
up the same way. `npx -y` fetches an adapter the first time it runs;
installed with npm, the adapter's name is the command, such as `codex-acp`.

`config check` starts the program, opens a session and leaves, and sends
nothing of any story. It says whether the program starts, speaks the
protocol and is signed in, and gives the name and version the program gives
itself. When a program says it is not signed in, storypnt stops there and
names it, as in
`claude-agent-acp is not signed in: sign in with the vendor's own program, then try again`.

Each version the program writes records the section's `model`, or else the
program's name, and its vendor: Anthropic for a program whose name begins
`claude`, OpenAI for `codex`, Google for `gemini` and GitHub for `copilot`.
`vendor` names any other. Which model the program uses is its own setting.

What storypnt does to keep the program to the scene:

- It starts the program in a new, empty folder of its own, under a name
  nobody could guess and make first, and removes the folder afterwards.
- It tells the program that storypnt reads and writes no files for it and
  runs no terminals, and it gives it no tools.
- It refuses every tool the program asks leave to use, each time: never
  "always", which a program could keep in its own settings.
- It gives the program only the variables a program needs to start, find
  its own sign-in and reach the network: where programs and your files
  are (`PATH`, `HOME`, `APPDATA` and the like), the temporary folder,
  the language, any proxy and certificate settings, and
  `CLAUDE_CONFIG_DIR` and `CODEX_HOME` if you moved a sign-in. A proxy
  whose address holds a user and password (`http://user:secret@host`) is
  left out whole, and so is `XDG_RUNTIME_DIR`, where your session's
  sockets are: no program needs it to sign in. Nothing
  else in your environment reaches it, so neither a key under a name of
  your own nor any variable that would make it bill by the token, such as
  `ANTHROPIC_API_KEY`, `OPENAI_API_KEY` or `GEMINI_API_KEY`, nor a switch
  that sends it to a cloud account, such as `CLAUDE_CODE_USE_BEDROCK`. So
  the program drafts on your subscription, and storypnt never has to count
  what it cannot see.
- It sends the brief as to any model, after a line asking for the text
  alone, and keeps as the draft the last message the program wrote with any
  text in it. What the program's own tools did is in the step's note for
  you; an agent that started the run is told how the step ended without
  it, as it names your files and commands.

What it cannot do:

- Some programs use a few of their tools unasked, such as reading a file,
  and storypnt cannot stop that. The step's note names each tool the
  program was refused, each one it used after it was refused, and each
  one it used without asking, whether that use finished, failed or was
  still going, as in `the program's own tools: refused: Run rm -rf ~`. This way of drafting is
  weaker than an API, where a model has no tools at all: see
  [What storypnt promises](trust.md).
- The vendor's own instructions to its program come first, and a
  subscription has none of an API's settings, such as the longest answer.
  The same model may write differently than through its API.
- A run on a subscription costs nothing storypnt can count. The plan says
  `on your subscription, which counts it against its own limits`. A limit
  in dollars does not hold such a run; a limit in tokens does, counted from
  the brief and the words that come back. The vendor's plan has limits of
  its own, and a long run can use up what it allows for a while.

storypnt speaks version 1 of ACP, and turns away a program that speaks only
another, saying so. `Ctrl-c` in the Run view stops the program and
everything it started.

Where a vendor allows no such program, its models are reached with a key.
When the key for `anthropic`, `openai` or `gemini` is missing, storypnt
names the program that drafts on that vendor's subscription instead. An
agent you already use can also work on the story itself, through
`storypnt mcp`: see [Agents](agents.md).
