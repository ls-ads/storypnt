# Contributing

storypnt has just started and its design is still moving. The most useful
contributions right now are ideas and criticism in
[issues](https://github.com/ls-ads/storypnt/issues): how you plan and write
long fiction, what today's tools get wrong, and what a story kept as data
should hold.

Please open an issue before writing a large pull request.

## Project principles

- **One binary, minimal dependencies.** Do not add a new crate without opening
  an issue to discuss it first.
- **Opinionated and keyboard-only.** No plugin system and no mouse-first
  interface.
- **A companion, not an editor.** storypnt works beside the writer's own
  editor and never embeds one.
- **Readable Rust.** Prefer small modules, plain names, and comments that
  explain *why*. No `unsafe` code (`unsafe_code = "forbid"`).

## Before opening a pull request

Run the checks CI runs on Linux, macOS and Windows:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

On Linux and macOS, CI also runs storypnt inside tmux and types at it with
real keys. If you have tmux, you can run the same:

```sh
cargo test --locked --test tmux -- --ignored
```

## Licensing

By contributing to storypnt, you agree that your contributions will be licensed
under the **GPL-3.0-only** licence (see [LICENSE](LICENSE)).
