# storypnt

storypnt is a story-writing harness: keep your story as data, shape the plot,
and have any AI model write the draft. In your terminal, beside your editor,
and for your AI agent.

> **Status: just started.** The design is under way and nothing is usable
> yet. What follows is the plan, not a list of features.

## The plan

- **Your story as data.** Characters, places, plot arcs, events, world
  events and the techniques you use, such as dramatic irony or
  foreshadowing, are records with attributes you can tune. They are not
  notes buried in a document.
- **A plot you can move.** A plot view where you reorder events and change
  how much each one weighs, and see what that does to the shape of the book.
- **Any model writes the draft.** storypnt turns the story's current state
  into a manuscript with the model you choose: an API key from any major
  vendor, a model running on your own machine, or your AI subscription
  where its terms allow it.
- **Beside your editor, not instead of it.** You write and revise prose in
  your own editor. storypnt keeps the world, runs the models and checks the
  draft against what the story says is true.
- **For your AI agent.** `storypnt mcp` will give an agent such as Claude
  Code or OpenCode the same story tools you have.
- **One file per story.** Each story is a single SQLite file that you can
  copy to another machine and carry on.
- **Books out.** Export to the formats writers hand in and publish:
  manuscript, e-book and print.

It will be one program, driven from the keyboard with vim keys, for Linux,
macOS and Windows.

storypnt is a sibling of [gridpnt](https://github.com/ls-ads/gridpnt) and
keeps the same rules: one binary, few dependencies, no telemetry, and your
editor stays your editor.

## Build

```sh
cargo build --release --locked
./target/release/storypnt --version
```

See also [SECURITY.md](SECURITY.md), [CONTRIBUTING.md](CONTRIBUTING.md) and
[CHANGELOG.md](CHANGELOG.md).

## Licence

GPL-3.0-only. See [LICENSE](LICENSE).
