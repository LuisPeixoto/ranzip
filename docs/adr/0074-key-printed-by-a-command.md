# ADR-0074: A key printed by a command

Status: accepted (Phase 15).

## Context

Keys live in password managers and company vaults (`op read …`, `pass show …`, `aws configure export-credentials`). Asking a person to
paste them into Ranzip defeats the point, but running a command to get one is running code, which this project treats with its own rules
([security, section 6](../engineering-guidelines.md#6-security-and-privacy)).

## Decision

- An account may get its key from **a command the person wrote**. It is created only through the app, the command line or an
  approved connect flow, **never from a file**: `providers.toml` has no place for it (unknown fields are refused), so a project that
  ships a configuration cannot run anything.
- **The approval is for the exact arguments.** It is the SHA-256 of the argument list, length-prefixed so `["a b"]` and `["a","b"]`
  differ, kept per provider. Changing one character, or using the same command for another provider, asks again. An approval can be
  revoked; the account then stays and refuses to work until it is approved again.
- **The command is shown before it runs**, in words that say what happens (whenever Ranzip needs the key, without a shell).
- **It runs bounded:** no shell, no input, a minimal environment (`PATH`, `HOME`, the user and locale variables, nothing else), a
  10-second timeout, at most 4 KiB of output, killed when the call ends. Only the first non-empty line is used and it must be a valid
  key; it never reaches a log, an event or an error. The key is kept in memory for five minutes so a vault is not asked for every call.
- Asking whether a provider *has* a key does not run the command (`SecretStore::present`).

## Limits

A command that starts background processes may leave them behind; the child itself is killed. A Windows path was not exercised with a
command (the tests use `sh`, so they are Unix-only); the code has no platform-specific part.

## Security review

Tested: an unapproved command never runs (a marker file proves it), approval is per provider and per exact arguments, a revoked
approval stops the account, a slow command is stopped, output too large, empty or not a key is refused without printing it, the
environment holds only what a program needs, and `providers.toml` refuses a command field.
