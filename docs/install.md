# Installing storypnt

storypnt is one program with nothing else to install: no runtime, no
database server, no fonts. Each release has a build for Linux, macOS and
Windows, on both x86-64 and arm64 (Apple silicon, and Arm laptops and
servers).

## Downloading a release

storypnt is in alpha. It has one release on GitHub,
[v0.1.0-alpha](https://github.com/ls-ads/storypnt/releases/tag/v0.1.0-alpha),
a pre-release rebuilt from `main` on every change that passes the tests and
replaced each time, so expect breaking changes. `storypnt --version` names
the commit and the day a build is from. The file names stay the same
across rebuilds, so a link to one keeps working:

| Platform | Archive |
|---|---|
| Linux, x86-64 | `storypnt-v0.1.0-alpha-linux-x86_64.tar.gz` |
| Linux, arm64 | `storypnt-v0.1.0-alpha-linux-arm64.tar.gz` |
| macOS, Apple silicon | `storypnt-v0.1.0-alpha-macos-arm64.tar.gz` |
| macOS, Intel | `storypnt-v0.1.0-alpha-macos-x86_64.tar.gz` |
| Windows, x86-64 | `storypnt-v0.1.0-alpha-windows-x86_64.zip` |
| Windows, arm64 | `storypnt-v0.1.0-alpha-windows-arm64.zip` |

Each archive holds a folder of the same name, with the program, its
licence, the README and the man page, `storypnt.1`. Nothing is signed yet.
The other way to install is to build it, below, or with
`cargo install --locked --git https://github.com/ls-ads/storypnt`.

## Checking a download

`SHA256SUMS.txt`, in the same release, has the SHA-256 checksum of every
archive. Compare the line for yours with what your system computes:

```sh
sha256sum storypnt-v0.1.0-alpha-linux-x86_64.tar.gz       # Linux
shasum -a 256 storypnt-v0.1.0-alpha-macos-arm64.tar.gz    # macOS
```

```powershell
Get-FileHash storypnt-v0.1.0-alpha-windows-x86_64.zip     # Windows
```

Each archive also carries a provenance attestation: a record, signed by
GitHub, that it was built by storypnt's release workflow from the commit
the release was built from. With the [GitHub CLI](https://cli.github.com)
installed, check it with:

```sh
gh attestation verify storypnt-v0.1.0-alpha-linux-x86_64.tar.gz --repo ls-ads/storypnt
```

## Linux

Unpack the archive, then put the program on your `PATH` and the man page
where `man` finds it. Without administrator rights, use your home folder:

```sh
tar -xzf storypnt-v0.1.0-alpha-linux-x86_64.tar.gz
cd storypnt-v0.1.0-alpha-linux-x86_64
install -D -m 755 storypnt ~/.local/bin/storypnt
install -D -m 644 storypnt.1 ~/.local/share/man/man1/storypnt.1
storypnt --version
```

Most distributions put `~/.local/bin` on your `PATH` once it exists; if
`storypnt --version` is not found, log out and in again, or add it to
your shell's start-up file. To install for every user instead:

```sh
sudo install -D -m 755 storypnt /usr/local/bin/storypnt
sudo install -D -m 644 storypnt.1 /usr/local/share/man/man1/storypnt.1
```

The Linux builds need glibc, which every mainstream distribution has.

## macOS

```sh
tar -xzf storypnt-v0.1.0-alpha-macos-arm64.tar.gz
cd storypnt-v0.1.0-alpha-macos-arm64
sudo mkdir -p /usr/local/bin /usr/local/share/man/man1
sudo install -m 755 storypnt /usr/local/bin/storypnt
sudo install -m 644 storypnt.1 /usr/local/share/man/man1/storypnt.1
storypnt --version
```

storypnt is not notarised by Apple. A program downloaded through a web
browser is marked as coming from the internet, and macOS will refuse to
open it. Either download the archive with `curl`, which adds no mark, or
remove the mark before you run it:

```sh
xattr -d com.apple.quarantine /usr/local/bin/storypnt
```

## Windows

In PowerShell, unpack the archive into a folder of your own and put that
folder on your `PATH`:

```powershell
Unblock-File storypnt-v0.1.0-alpha-windows-x86_64.zip
Expand-Archive storypnt-v0.1.0-alpha-windows-x86_64.zip -DestinationPath $env:LOCALAPPDATA\Programs
Rename-Item $env:LOCALAPPDATA\Programs\storypnt-v0.1.0-alpha-windows-x86_64 storypnt
$folder = "$env:LOCALAPPDATA\Programs\storypnt"
$path = [Environment]::GetEnvironmentVariable("Path", "User")
[Environment]::SetEnvironmentVariable("Path", "$path;$folder", "User")
```

Open a new terminal, then run `storypnt --version`. To update storypnt
later, replace `storypnt.exe` in that folder.

The program for each final release is signed with an Authenticode
certificate, so Windows can tell who published it. A prerelease may be
unsigned, and Windows, or a company's security settings, may stop an
unsigned program from running. If that happens, use a final release.

storypnt runs in Windows Terminal and in the older console. Under WSL,
install the Linux build instead.

## Building from source

You need Rust, from [rustup](https://rustup.rs), and a C compiler, since
SQLite and parts of the TLS library are written in C: on Linux, `gcc` or
`clang`; on macOS, the Xcode command line tools
(`xcode-select --install`); on Windows, the Visual Studio Build Tools
with the C++ workload, which rustup offers to install.

```sh
cargo install --locked --git https://github.com/ls-ads/storypnt
```

That puts `storypnt` in Cargo's own folder, `~/.cargo/bin`, which rustup
has already put on your `PATH`. The man page is `man/storypnt.1` in the
repository.

## Your terminal

storypnt uses true colour where the terminal says it has it: `COLORTERM`
set to `truecolor` or `24bit`, Windows Terminal, or a `TERM` ending in
`-direct`; on Windows, also a terminal that says nothing of its colours.
Elsewhere it uses the 256 standard colours. `NO_COLOR` set and not empty,
or `TERM=dumb`, turns colour off. It works inside tmux, even
when that tmux runs inside another. To change its colours, see
[colours](colours.md).

## What storypnt keeps, and removing it

Your stories are wherever you saved them, one file each. Beside them,
storypnt keeps:

- a config folder with `providers.ini`, the models you have set up, and
  `colors.ini`, if you have one;
- a state folder, with the few things it remembers on this machine, such as
  which stories let agents write directly.

`storypnt config path` prints where `providers.ini` is, and so where the
config folder is. [cli](cli.md) lists both folders on each platform. To
remove storypnt, delete the program, the man page and those two folders.
Your stories stay where they are.
