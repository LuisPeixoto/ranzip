# ADR-0078: The Claude Code on this computer as a provider

Status: accepted (Phase 15).

## Context

Many people pay for a Claude subscription and use it through Claude Code. The terms of that subscription do not allow another
application to use the subscription's sign-in; the program the person installed is theirs to run.

## Decision

- **Ranzip runs the `claude` program the person approved**, as a child process, and never touches its sign-in. The cost is the
  subscription's, so no price is known and a cost limit refuses the model.
- **Found, shown, approved.** Finding looks in `PATH` and the places Claude Code installs itself, for a file called `claude`, and runs
  nothing. The person sees the path and the version, and the approval is for **that exact path** (ADR-0074's mechanism, scope
  `executable`). A different file is a different program.
- **Alone:** an empty working folder made for the call and removed after it; its tools, plugins, skills, MCP servers and settings
  switched off (`--tools ""`, `--strict-mcp-config`, `--setting-sources ""`, `--disable-slash-commands`, no session kept); a minimal
  environment, so none of Ranzip's keys are passed on; a 10-minute limit, a 3-minute silence limit, 1 MiB per line and 64 MiB in total;
  killed when the call is cancelled. The model name is checked before it is an argument.
- **Text only.** Ranzip's tools cannot be given to it, so its models say they cannot use tools and a route that needs tools skips them.
  It is offered to work that needs none: a conversation, a summary, a judgement. A bridge that hands Ranzip's tools to the program was
  considered and is not in this version.

## Security review

Tested: a program that was not approved is never run (a marker file proves it); a bad model name, a request with tools and an empty
request are refused before anything runs; the arguments switch everything off; the program gets an empty folder that is gone after, a
minimal environment and its question on standard input; failures become errors of the right kind with no secret in them; a program
that never answers is killed when the call is cancelled; a line that is too long is refused.
