# storypnt

A writing adapter for people and MCP agents. Connect story plans, drafts and continuity checks across editors and models.

**Built for humans and agents.** Follow work in the Run view and review proposed edits alongside the draft. Set a budget for model calls. The goal is any writing environment, model and agent working on the same story.

**Open by default.** Follow generation in Run and inspect changes in Review. Edits may already be applied unless you start with --deny-direct. Model calls may incur charges. Use session limits or daily-budget.json for a shared daily allowance across sessions. Private prose requires a separate grant.

**One Rust stack.** We aim to reach every operating system and architecture, including the web through WebAssembly. See the [release assets](https://github.com/ls-ads/storypnt/releases) for current builds.

**First run** · [Try a scene in the browser or check a desktop draft](first-run.md)

[Installation](install.md) · [Releases](https://github.com/ls-ads/storypnt/releases) · [Changes](../CHANGELOG.md)

A story is one file. In it are the people, places, groups, objects and
lore of your world, the arcs and events of its plot, what each character
knows and when, and the chapters and scenes that tell it. A model, from
any vendor or running on your own machine, drafts the prose from what the
story holds; you write and revise in your own editor; storypnt checks each
draft against the story and writes the book out as an ebook or a
manuscript.

## The terminal view

`storypnt mybook.storypnt` opens a story in five views:

| View | What it is for |
|---|---|
| World | everything in the story, by kind, and the sheet of the one under the cursor |
| Plot | the events in the order the book tells them, and the impact each has |
| Draft | the book: parts, chapters and scenes, with each scene's prose and its versions |
| Run | a model at work, step by step, with what it has cost so far |
| Review | what agents and models have proposed, to apply or reject |

It is driven from the keyboard with vim's keys. Every change is written to
the file the moment it is made, so there is nothing to save, and undo
reaches back across sessions. Start with
[Getting started](getting-started.md); every key is in [Keys](keys.md).

World, with a character's sheet open beside the list:

![The World view: the story's characters, places, arcs and events in a list, and Ines Calder's sheet beside it, with her dials](images/world.svg)

Plot, with what the event under the cursor does to whom:

![The Plot view: nine events in three chapters, with the arcs as lanes, magnitude and tension as dials, and the impacts of the fifth event below](images/plot.svg)

Draft, reading a scene:

![The Draft view: the book's chapters and scenes, each with its words against its target, and a scene's prose on the right](images/draft.svg)

## Models

storypnt calls models through their vendors' own APIs, with your keys:
Anthropic, OpenAI, Google, and any server that speaks the Chat
Completions API, which includes models on your own machine. Before a run,
it shows you each step, the model it will use, and what it should cost,
and sends nothing until you say yes. See [Models](models.md).

## AI agents over MCP

`storypnt mcp` serves a story, over the Model Context
Protocol, to an AI agent you already use. The agent reads the story,
writes scenes from it as versions of their own, and proposes changes,
which wait for you in Review. See [Agents](agents.md).

## The book

`:export`, or `storypnt export`, writes the book as an EPUB ebook for any
store, as a Kindle ebook, as a manuscript in standard manuscript format,
or as Markdown, plain text or HTML. `storypnt authorship` reports who
wrote every scene: you, a model or an agent. See [Books](books.md).

## What storypnt promises

Nothing you wrote is lost or replaced without you; nothing is sent to a
model, or spent, without you seeing it first; storypnt keeps no keys and
reports nothing about you. [What storypnt promises](trust.md) says this
in full, and says plainly what storypnt cannot promise.

## All the pages

- [storypnt at a glance](overview.md): everything storypnt does today,
  view by view, with its keys, and where it is going.
- [Installing storypnt](install.md): downloads for Linux, macOS and
  Windows, checking them, and building from source.
- [Getting started](getting-started.md): a first story, from an empty
  file to an ebook.
- [Writing](writing.md): prose, your editor, the working copy, versions,
  undo and the checks.
- [Books](books.md): exporting, the publishing sheet, ebooks, manuscripts
  and the authorship report.
- [Models](models.md): setting up models, keys, prices and runs.
- [Agents](agents.md): `storypnt mcp`, its tools, and Review.
- [Keys](keys.md): every key in every view, and the `:` line.
- [The command line](cli.md): every command and flag; the same as
  `man storypnt`.
- [Colours](colours.md): themes and `colors.ini`.
- [The story file](file-format.md): what is inside a `.storypnt` file,
  for programs that read one.
- [What storypnt promises](trust.md): your work, your money, your keys.

storypnt is free software under the GPL-3.0, from
[GitHub](https://github.com/ls-ads/storypnt).
