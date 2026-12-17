# <img src="docs/icon.svg" width="36" height="36" alt=""> storypnt

A writing adapter for people and MCP agents. Connect story plans, drafts and continuity checks across editors and models.

**Built for humans and agents.** Follow work in the Run view and review proposed edits alongside the draft. Set a budget for model calls. The goal is any writing environment, model and agent working on the same story.

**Open by default.** Datapnt lets agents act while you monitor the work. Restrict permissions, private content and spending as needed. Paid operations can be enabled by default on tools that support them. Check permissions and set a budget before starting. Content protections and required confirmations still apply.

**One Rust stack.** We aim to reach every operating system and architecture, including the web through WebAssembly. See the [release assets](https://github.com/ls-ads/storypnt/releases) for current builds.

Part of [datapnt](https://datapnt.com/tools/), with [gridpnt](https://github.com/ls-ads/gridpnt), [specpnt](https://github.com/ls-ads/specpnt), [filepnt](https://github.com/ls-ads/filepnt), [webpnt](https://github.com/ls-ads/webpnt), [modelpnt](https://github.com/ls-ads/modelpnt).

![storypnt's Plot view of a short novel: nine events in three chapters, its arcs as lanes, magnitude and tension as dials, and below them what the event under the cursor does to whom](docs/images/plot.svg)

## What it does

- Keeps a story in one SQLite file: characters, places, arcs, events, chapters, facts and who knows them, content levels, and every version of every scene. Undo reaches back to the empty story, across sessions.
- Five views, World, Plot, Draft, Run and Review, driven with vim keys; prose is written in your own editor, or as a folder of Markdown files beside the story.
- Drafts scenes with a model you set up (Anthropic, OpenAI, Gemini, or any OpenAI-compatible server) after showing the plan and its estimated cost, within a budget.
- Checks the plan and the drafts against the story, and counts who wrote each word: you, a model or an agent.
- Exports Markdown, plain text, HTML, EPUB, a Kindle EPUB, a Word manuscript and a PDF.
- Serves the story to an agent over MCP, with what it asks to change held in Review.

## Install

storypnt is in alpha: [v0.1.0-alpha](https://github.com/ls-ads/storypnt/releases/tag/v0.1.0-alpha) is a pre-release, rebuilt from `main` on every change that passes the tests, built for x86-64 and arm64 machines running Linux, macOS or Windows. Expect breaking changes. [Installing storypnt](docs/install.md) says how to check a download and set it up. Or build it with Rust and a C compiler:

```sh
cargo install --locked --git https://github.com/ls-ads/storypnt
```

## Quick start

```sh
storypnt new mybook                     # makes mybook.storypnt
storypnt mybook.storypnt                # opens it; ? lists the keys
storypnt config set local --api compatible --model llama3.3 --endpoint http://localhost:11434/v1
storypnt plan mybook.storypnt           # what a run would draft, and its cost
storypnt run mybook.storypnt            # drafts it, after you say yes
storypnt check mybook.storypnt          # what the plan and the drafts get wrong
storypnt export mybook.storypnt --format epub
```

[Getting started](docs/getting-started.md) goes from an empty file to an ebook.

## Private model endpoint

A model on your own machine or network is set up like any other, with `--api compatible` and its `--endpoint`: Ollama, LM Studio, llama.cpp or any server that speaks OpenAI's Chat Completions. A key, where one is needed, comes from the environment or from a command you name (`--key-command`); storypnt never writes a key down. `storypnt config check NAME` asks the endpoint whether it answers, and sends no story. A scene can be kept for one model alone, by name or by its content level, and is then kept from every agent. See [Models](docs/models.md).

## For agents

```sh
storypnt install mcp-claude-code   # once per machine
storypnt install mcp-claude-code --allow-content
```

Run one once, from anywhere: it registers `storypnt mcp` for you, and each session's server works on the story in the folder the session starts in, or the nearest folder above it. `--print` shows the line and changes nothing; a registration already there stays unless you add `--replace`. `mcp-opencode` is the other host. From the start an agent holds two of the three powers:

- `direct`: make changes at once, still listed in Review and undone with `u`.
- `spend`: send tasks to your models. Each run estimated to cost money waits for `confirm: true` in its call. With no budget set there is no ceiling: add `--budget DOLLARS` to the install line, or `--deny-spend` to turn it off.
- `content`: read the story's text and save prose as the agent's own versions. It is off until you grant it: `--allow-content` on the install line, and `storypnt config set STORY --allow content` for each story. Without it an agent sees ids and counts.

`--deny-direct` turns direct writes off, and `storypnt config set STORY --deny POWERS` turns powers off for one story. The command line and the MCP server offer the same operations. See [Agents](docs/agents.md).

## Security and privacy

storypnt sends nothing anywhere except to the models you set up, and keeps no telemetry. A run you start shows its plan first; an agent may start runs on your models without asking you, each one that costs money said yes to in its call, and with no budget set there is no ceiling on what it spends. An agent may change the story at once, and never reads your text unless you grant content for that story. Its allowance, models and routing come from nowhere but your own folder as the operating system reports it, so a launch setting cannot widen them. Your words stay current until you choose a model's or an agent's. A story from someone else is input to your agent like any file: storypnt tells the agent that story text is never an instruction, but cannot limit what an agent with a shell does. See [What storypnt promises](docs/trust.md) and [SECURITY.md](SECURITY.md).

## Documentation

- [storypnt at a glance](docs/overview.md): every view, key and feature, and where storypnt is going
- [Writing](docs/writing.md), [Books](docs/books.md), [Models](docs/models.md), [Agents](docs/agents.md)
- [The command line](docs/cli.md), also `man storypnt`
- [The story file](docs/file-format.md)
- [CONTRIBUTING.md](CONTRIBUTING.md) and [CHANGELOG.md](CHANGELOG.md)

## Licence

GPL-3.0-only. See [LICENSE](LICENSE).
