# Security Policy

## Reporting a vulnerability

Please **do not open a public issue** for a security problem. Report it
privately by emailing `andrew@datapnt.com`, with the steps to reproduce it.

## Security model

storypnt has just started and has no released version. Its security model
will be written here before the first release: how it handles the
credentials for AI models, what leaves your machine when a model writes, and
what an AI agent may change in a story.

Already true of every build: no `unsafe` code (`unsafe_code = "forbid"`) and
no telemetry.
