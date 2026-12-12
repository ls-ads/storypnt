# Contributing

storypnt is young and its design still moves. The most useful
contributions are ideas and criticism in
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

A new command, flag or key needs a word in the man page, `man/storypnt.1`.
`tests/docs.rs` fails when the page lacks a command or a flag that
`storypnt --help` names, or names one storypnt does not take.

The performance tests are ignored by default, since their limits mean
something only in a release build:

```sh
cargo test --release --locked --test perf -- --ignored
```

## Making a release

Until the maintainer decides on a release candidate, storypnt has one
release: the pre-release `v0.1.0-alpha`, version `0.1.0-alpha` in
`Cargo.toml`. Nobody tags it by hand. When the `ci` workflow passes on
`main`, the `release` workflow builds that commit on six platforms, moves
the tag `v0.1.0-alpha` to it, and replaces the release's files, whose
names stay the same. It can also be run by hand from the Actions tab, on
`main`, for a commit whose `ci` passed. A commit whose `ci` failed or has
not finished is never released, and pushing a tag releases nothing.

Each program must start and print `storypnt 0.1.0-alpha (COMMIT DATE)`,
and hold nothing of the tests' sandbox, or nothing is published. Nothing
is signed yet; the Azure Artifact Signing set-up the workflow once had is
in the history of `.github/workflows/release.yml`, for when it is wanted.

### How a release is checked

Every program is built twice, on two separate machines, from two
different folders, with its crates downloaded to two different places.
The two must be the same to the byte, or nothing is published. The
release also carries `SHA256SUMS.txt`, the checksums of its archives, and
a provenance attestation for each archive, which says it was built by this
workflow from the commit the notes name:

```sh
gh attestation verify storypnt-v0.1.0-alpha-linux-x86_64.tar.gz --repo ls-ads/storypnt
```

To rebuild a release yourself and compare, you need the same compilers it
used: the Rust version set as `RUST_VERSION` in
`.github/workflows/release.yml`, and the C compiler and linker of the
runner image named in the release run's log, since SQLite and parts of the
TLS library are written in C. Paths are written as fixed names, so where
you build does not matter. On Linux or macOS:

```sh
git checkout v0.1.0-alpha
rust=1.100.1   # RUST_VERSION in .github/workflows/release.yml, at the tag
export STORYPNT_BUILD_COMMIT="$(git rev-parse --short=7 HEAD)"
export STORYPNT_BUILD_DATE="$(TZ=UTC git log -1 --date=format-local:%Y-%m-%d --format=%cd)"
rustup toolchain install "$rust" --profile minimal
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
flags="--remap-path-prefix=$PWD=/storypnt --remap-path-prefix=$cargo_home=/cargo"
if [ "$(uname)" = Darwin ]; then flags="$flags -C link-arg=-Wl,-S"; fi
RUSTFLAGS="$flags" cargo "+$rust" build --release --locked
shasum -a 256 target/release/storypnt
```

On Windows, in PowerShell:

```powershell
git checkout v0.1.0-alpha
$rust = "1.100.1"   # RUST_VERSION in .github/workflows/release.yml, at the tag
$env:STORYPNT_BUILD_COMMIT = git rev-parse --short=7 HEAD
$env:TZ = "UTC"; $env:STORYPNT_BUILD_DATE = git log -1 --date=format-local:%Y-%m-%d --format=%cd
rustup toolchain install $rust --profile minimal
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:RUSTFLAGS = "--remap-path-prefix=$PWD=/storypnt --remap-path-prefix=$cargo=/cargo -C target-feature=+crt-static -C link-arg=/Brepro"
cargo "+$rust" build --release --locked
Get-FileHash target\release\storypnt.exe
```

Compare the result with `BUILT-SHA256SUMS.txt` in the release, which
holds each program as it was built.

## Licensing

By contributing to storypnt, you agree that your contributions will be licensed
under the **GPL-3.0-only** licence (see [LICENSE](LICENSE)).
