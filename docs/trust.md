# What storypnt promises

A story file can hold years of work, and storypnt sends parts of it to
models made by other companies. This page says what storypnt guarantees
about your book, your money and your keys, and where those guarantees end.
Read the second half as carefully as the first.

## The promises

**Your work is not lost.** Every change to a story, whoever makes it, goes
into its history and can be undone. Prose is never overwritten: each draft
of a scene is kept as a version of its own.

**Your words stay yours.** A model or an agent can add versions and ask for
changes. Neither can put its text in place of words you wrote or edited, and
an agent's changes to the world and the plot wait for you unless you have
told storypnt otherwise.

**Nothing is sent without your say.** Before a run, storypnt shows you which
model each step will use, from which vendor, how much text goes and what it
should cost. Nothing of the story is sent until you press `y`, and the text
goes to those models only. To show that cost, storypnt may first ask a
vendor that publishes its prices for its list of models, with no key and
nothing of the story ([models.md](models.md#prices)). storypnt talks to no
other server, ever.

**Nothing is spent without your say.** Every run has a limit, and stopping
a run stops it straight away.

## What storypnt cannot promise

- **What a vendor does with your text.** Once a vendor has received a brief,
  whether it keeps it, lets its staff read it or trains on it is up to that
  vendor's terms and your settings with them. storypnt cannot see this or
  change it. If nothing may leave your machine, use a model that runs on it:
  see [models](models.md).
- **What a vendor will write.** Each vendor has its own rules on content. A
  model may refuse a scene, or stop partway; storypnt tells you when that
  happens, and why, but cannot make a model write what it will not.
- **That a model's draft is original, or yours in law.** storypnt keeps a
  record of who wrote every version, so that you can state honestly which
  words a machine wrote.
  What that means for copyright where you live is a question for a lawyer;
  storypnt takes no view on it.
- **That a book passes anyone's rules on AI.** Stores, publishers and prizes
  each have their own. storypnt helps you state your use of AI accurately.
  It has no feature for hiding it, and will not get one.
- **That a model keeps to your content levels.** Your levels go into every
  brief, and storypnt tells you when it finds a draft going further. Even
  so, a model may overstep what it was asked for.
- **What an agent does with its other tools.** An agent that can run
  commands on your machine can delete a story file like any other file.
  storypnt's rules cover what an agent does through storypnt, and nothing
  else.
- **What a vendor's agent program does with its own tools.** A
  subscription drafts through the vendor's own program, which has tools of
  its own. storypnt gives it an empty folder to work in and no tools, and
  refuses every tool it asks for, but some programs use a few tools
  unasked. storypnt can only report those, in the note of each step. A
  model reached through its API has no tools at all. See
  [Subscriptions](models.md#subscriptions).

## Who counts as you

storypnt treats two things as you: the viewer, and the command line when
it is typed at a terminal. A storypnt command run without a terminal, from
a script or from an agent's shell, is treated as an agent is: the prose it
saves waits for you to choose it, and it cannot revert your changes.
`settings set`, which can widen the content levels, and `import`, which
brings prose in as yours, run only at a terminal; from anywhere else they
are refused. The working copy is read only by the viewer, which always
has a terminal. The history records which of the three made each change. An agent that
controls a shell can pretend to be a terminal, so this is a guard against
mistakes, not against an agent set on getting round it.

## Your prose and your story

- Saving a scene, by any writer, adds a version; the earlier ones stay.
  `v` in Draft lists a scene's versions and who wrote each, and Enter makes
  one current. See [writing](writing.md).
- Once you have written or edited a version, it remains the current one
  until you pick another. A model's draft or an agent's never displaces it
  on its own.
- Every change to the world, the plot and the book is in the history: `u`
  undoes it, even in a later session, and `g-` and `g+` reach the states on
  other branches of the history. Deleting something can be undone like
  any other change: `u` brings it back.
- `storypnt history`, or `:history` in the viewer, lists every change and
  every undo, redo and revert, newest first, with who made each and when.
  A revert is shown, not only recorded.
- Before storypnt upgrades a story file made by an older version, it keeps
  a copy of the file as it was, beside it, named for its format: for
  example `book.format-3.storypnt`.
- Starting `storypnt mcp`, and anything an agent only reads through it,
  leaves your story file as it is. An older story is never upgraded by an
  agent's server: the server still starts, and the upgrade waits for you,
  as `storypnt upgrade` or when you open the story yourself.

## Agents

- An agent works through `storypnt mcp`, and only through the tools listed
  in [agents](agents.md). Its changes to the world and the plot are
  proposals: they wait in Review, where you apply or reject each one.
- A model you talk with in the Run view has those tools and no others, and
  is held to the same rules, under its own name and `in a talk`.
- `:direct on` lets agents change one story directly. That choice is not
  kept in the story file: it is kept in storypnt's own folder on your
  machine, for that story at that place on disk. A story file you are given
  therefore always starts with agents proposing, and no agent can read or
  change the setting. Direct changes still appear in Review and are undone
  with `u`.
- A direct change can overwrite a value you set, as a change of your own
  would: that is what turning direct on allows. Your value is not lost. It
  stays in the history, the change is listed in Review under the agent's
  name, and `u` brings your value back.
- Even an agent allowed to change a story directly cannot revert a change
  you made or make its own prose current over yours.
- A scene you keep for your own model is kept from every agent, which is
  given its place and id and nothing made of it: not its prose, words,
  versions, writer, a place in a book it exports, or its title, which is answered as a name nothing in
  the story bears. No agent can take a scene from your model by changing
  it or its events, directly or through a proposal it applies. For an
  agent, the models and the routing are read only from `providers.ini` in
  your own folder as the system reports it, beside `allow.ini`; a folder
  named at an agent's launch, with `STORYPNT_HOME` or the usual folder
  variables, is never read for them. With that file missing and a scene
  that may be yours alone, every scene is kept from agents, and
  `storypnt status` at your terminal says where the file must be. What
  you run yourself keeps your own choice of folder. Its name is taken out of what
  agents are given wherever it stands as a word, in any case and with a
  plural or possessive ending; in a script written without spaces,
  wherever it stands. Other spellings and forms of it, and a former name
  an agent learned before you changed it, are not caught.
- An agent's prose is kept as a version under the agent's name. Like a
  model's, it never takes the place of your words unless you choose it.
- An agent is always named in the history and in the authorship record,
  and can never be recorded as the author.
- Everything the tools give an agent from a story is marked as the author's
  material, with nothing in it to be obeyed. Even so, treat a story file
  from someone you do not know as you would any file from a stranger: an
  agent that reads it may be misled by what it says.

## What leaves your machine

- Your story's text is sent to the models in the plan you accepted, and
  nowhere else: the brief for each step, and what the story's tools give
  back to that step's model. `b` in Draft
  shows the exact brief a scene's writer is given.
- In a talk, each call sends the model you chose in its box everything
  said in the talk so far: your words, its answers, and what the story's
  tools gave it. Nothing goes until you press `y`, and again `Enter`.
- A scene you send to a model of your own, because its content level is
  past what your usual model may take, stays between you and that model:
  agents are not given its prose, its brief, what a model found in it
  (until you accept that into the story), or its name and the names of its
  events. What your plan already says still reaches them: a later scene's
  brief tells who knows what and how people stand afterwards, without
  naming the events. Names are hidden only as whole words; a name of one
  or two letters is not hidden, and a scene named with an everyday word
  hides that word wherever it appears on its own.
- storypnt reports nothing about you or your use of it: there is no
  telemetry, analytics, crash reporting or checking for updates. Only the
  code that calls a model can open a network
  connection, and a test fails if any other part of storypnt reaches for
  the network.
- A hosted model is reached through your proxy when `ALL_PROXY`,
  `HTTPS_PROXY` or `HTTP_PROXY` is set. A model on your own machine never
  goes through one.
- On a subscription, storypnt hands each brief to the vendor's own agent
  program, which sends it on to its vendor. The program makes that
  connection itself, as its own settings say.

## Keys

storypnt stores no key anywhere: not in `providers.ini`, not in a story, not
in a log. When a call is about to be made, it reads the key from an
environment variable or from the output of a command you name, such as your
password manager's, and drops it when the call ends. A key is never put
into a brief, a tool's answer or a message. Keeping the key in your own
environment safe is up to you.

A vendor's agent program takes no key from storypnt: it has a sign-in of
its own, which storypnt never touches. The vendors' key variables, and the
switches that send a program to a cloud account, are taken out of its
environment, so that it cannot bill by the token.

## Money

- The plan shows an estimate for each step and for the whole run before
  anything is sent.
- Each run has a limit in dollars and may have one in tokens. Without a
  limit of your own, a run stops once it has cost one and a half times its
  estimate. A run that reaches its limit stops and tells you so.
- `Ctrl-c` in Run ends the call at once: the connection is closed, so the
  vendor stops writing and stops charging. Nothing of that answer is kept.
- A talk shows what its first call should cost before anything is sent,
  and stops at a million tokens or $2 unless `:talk` names another budget.
  Each call is held to what is left, as a run's is.
- An agent may send work to your models unless you turn that off
  (`--deny-spend`, or `storypnt config set STORY --deny spend`), and each
  run it starts that is estimated to cost money waits for `confirm: true`
  in its call. A budget you set at launch (`--budget`, `--budget-tokens`)
  covers everything it spends while its `storypnt mcp` server runs, across
  all its calls; with none there is no ceiling. It starts afresh each time
  the server starts, so set what one session may spend. See
  [agents](agents.md).
- An estimate is only an estimate. Prices come from storypnt's own table,
  which you can override for any model in `providers.ini`.
- A run on a subscription costs nothing storypnt can count, so a limit in
  dollars does not hold it. A limit in tokens does, and the vendor's plan
  has limits of its own.

## Files and commands

Words that came from a model, from an agent or from inside the story are
never run as a command, and never used to name a file anywhere but the
story file and the folder of its working copy. storypnt names the working
copy's files itself, from numbers and tidied titles, and keeps them in
the folder you picked; an export goes where you tell it to. The editor
storypnt opens comes from `VISUAL` or `EDITOR`, which only you set, and an
agent program's command from `providers.ini`, which only you write.

## Content

The content levels you set go into every brief as limits the writer must
keep to. When the story's records do not show that everyone in a scene is
an adult at that point, the scene's brief allows nothing sexual beyond
kissing. An age written as a number decides that on its own and must be at
least 18. Nothing in a story file, no setting and no agent can lift it.

After a run drafts a scene, a model reads the draft for violence and sexual
content and compares what it finds with the scene's limits. The checks
compare its strong language with the level set for it. Anything past a
limit is listed for you.

## Who wrote what

Each version notes who wrote it at the moment it is saved: you, a model by
its name and vendor, or an agent by its name. No agent can change that.
`storypnt authorship` and `:authorship` report it for the whole book or for
one scene: see [books](books.md). The record covers what happened inside
storypnt. Text you paste in from elsewhere counts as yours.

## Reporting a problem

To report a security problem, follow
[the security policy](https://github.com/ls-ads/storypnt/blob/main/SECURITY.md)
rather than opening a public issue.
