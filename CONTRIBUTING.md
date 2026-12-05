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

Releases are made by the maintainer, from a tag.

1. Set the new version in `Cargo.toml`, and run `cargo build` so that
   `Cargo.lock` agrees.
2. In `CHANGELOG.md`, rename `[Unreleased]` to the version and the date,
   such as `## [0.2.0] - 2027-01-15`, and start a new `[Unreleased]` above
   it. The release notes are taken from that section, and a final release
   without one is refused.
3. Commit, then tag the commit `v` and the version, and push the tag:
   `git tag v0.2.0 && git push origin v0.2.0`. A tag with a hyphen, such as
   `v0.2.0-rc.1`, makes a prerelease.

The `release` workflow then builds and publishes the release. Running it
by hand from the Actions tab rehearses everything on the branch you pick
and publishes nothing; its archives are kept with the run for a week.

### Signing the Windows programs

A final release is refused until its Windows programs can be signed. The
workflow signs them with [Azure Artifact
Signing](https://learn.microsoft.com/azure/artifact-signing/), signing in
through GitHub's OpenID Connect, so no secret is stored. Setting it up,
once:

1. Make an Artifact Signing account and a certificate profile in Azure.
2. Make an app registration in Microsoft Entra ID, and give it a federated
   credential for GitHub Actions: organisation `ls-ads`, repository
   `storypnt`, entity type Environment, environment `release`.
3. Give the app registration the Artifact Signing Certificate Profile
   Signer role on the certificate profile.
4. In the repository's settings, under Secrets and variables, Actions,
   Variables, set:

   | Variable | Value |
   |---|---|
   | `AZURE_CLIENT_ID` | the app registration's client (application) id |
   | `AZURE_TENANT_ID` | the directory (tenant) id |
   | `AZURE_SUBSCRIPTION_ID` | the subscription that holds the signing account |
   | `SIGNING_ENDPOINT` | the account's endpoint, such as `https://eus.codesigning.azure.net/` |
   | `SIGNING_ACCOUNT` | the signing account's name |
   | `SIGNING_PROFILE` | the certificate profile's name |

The signing job runs only when `SIGNING_ENDPOINT` is set. A rehearsal
signs too, which is a cheap way to try the set-up before a release.

### How a release is checked

Every program is built twice, on two separate machines, from two
different folders, with its crates downloaded to two different places.
The two must be the same to the byte, or nothing is published. The
release also carries `SHA256SUMS.txt`, the checksums of its archives, and
a provenance attestation for each archive, which says it was built by this
workflow from the tagged commit:

```sh
gh attestation verify storypnt-v0.2.0-linux-x86_64.tar.gz --repo ls-ads/storypnt
```

To rebuild a release yourself and compare, you need the same compilers it
used: the Rust version set as `RUST_VERSION` in
`.github/workflows/release.yml`, and the C compiler and linker of the
runner image named in the release run's log, since SQLite and parts of the
TLS library are written in C. Paths are written as fixed names, so where
you build does not matter. On Linux or macOS:

```sh
git checkout v0.2.0
rust=1.100.1   # RUST_VERSION in .github/workflows/release.yml, at the tag
rustup toolchain install "$rust" --profile minimal
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
flags="--remap-path-prefix=$PWD=/storypnt --remap-path-prefix=$cargo_home=/cargo"
if [ "$(uname)" = Darwin ]; then flags="$flags -C link-arg=-Wl,-reproducible"; fi
RUSTFLAGS="$flags" cargo "+$rust" build --release --locked
shasum -a 256 target/release/storypnt
```

On Windows, in PowerShell:

```powershell
git checkout v0.2.0
$rust = "1.100.1"   # RUST_VERSION in .github/workflows/release.yml, at the tag
rustup toolchain install $rust --profile minimal
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:RUSTFLAGS = "--remap-path-prefix=$PWD=/storypnt --remap-path-prefix=$cargo=/cargo -C target-feature=+crt-static -C link-arg=/Brepro"
cargo "+$rust" build --release --locked
Get-FileHash target\release\storypnt.exe
```

Compare the result with `BUILT-SHA256SUMS.txt` in the release, which
holds each program as it was built, before the Windows programs were
signed.

## Licensing

By contributing to storypnt, you agree that your contributions will be licensed
under the **GPL-3.0-only** licence (see [LICENSE](LICENSE)).
