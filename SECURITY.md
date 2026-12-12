# Security Policy

## Reporting a vulnerability

Please **do not open a public issue** for a security problem. Report it
privately by emailing `andrew@datapnt.com`, with the steps to reproduce it.

A fix goes into a new release, and the changelog says what was fixed once
that release is out.

## Supported versions

Only the newest release gets security fixes. storypnt has no installer
and no update check, so updating means downloading the new release: see
[Installing storypnt](docs/install.md).

## Security model

[What storypnt promises](docs/trust.md) is the security model in full:
what storypnt guarantees about your work, your money and your keys, and
what it cannot. In short:

- storypnt stores no key. It reads one from the environment, or from a
  command you name such as a password manager's, each time it calls a
  model, and keeps it nowhere.
- Your story's text goes to the models named in a run's plan, and only
  once you accept it. To price a plan before you see it, storypnt may ask
  a model's vendor for its list of models, when you have set no price of
  your own: that request carries no key and nothing of the story.
  storypnt contacts nothing else: there is no telemetry, update check or
  crash reporting.
- An AI agent working through `storypnt mcp` proposes changes, which wait
  for you in Review, and cannot replace prose you wrote. Its other tools,
  such as a shell, are outside storypnt's reach.
- The command line is you only when a terminal is on its standard input;
  run any other way it is a script, held as an agent is. This guards
  against an agent confined to `storypnt mcp`, and against accidents. It
  does not guard against an agent with a shell of its own, which can run
  storypnt as you would, at a terminal it makes.
- Words from a model, an agent or the story itself are never run as a
  command, and never name a file anywhere but the story file and the
  folder of its working copy.

Every build has no `unsafe` code (`unsafe_code = "forbid"`).

## Checking a release

Each release carries `SHA256SUMS.txt` and a provenance attestation for
every archive, and its programs are built twice, on two machines, and
must match before they are published. The Windows programs of a final
release are signed. [Installing storypnt](docs/install.md) says how to
check a download, and [CONTRIBUTING.md](CONTRIBUTING.md) how to rebuild a
release yourself.
