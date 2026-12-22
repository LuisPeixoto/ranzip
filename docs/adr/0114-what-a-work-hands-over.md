# 0114. What a work hands over

Date: 2026-12-22. Status: accepted (Phase 27). Amends [ADR-0094](0094-commands-and-the-isolated-copy.md) and
[ADR-0109](0109-proof-at-hand-over.md). Related: [#193](https://github.com/LuisPeixoto/ranzip/issues/193).

## Context

A team that builds a system also tries it, and a system that is tried keeps data: accounts, sessions, sample records, a database. That data
reached the person's repository in three ways. `app.start` ran the system in the work's own copy, so what it wrote was committed. Delivery
fetched the whole branch, so a file removed by a later round was still in the history. And the only rule against either was a sentence in the
coordinator's prompt.

## Decision

The platform keeps this, not an instruction to a model.

1. **The system is tried in a throwaway copy.** `app.start` and the walk and screen proofs copy the files of the work (on APFS the content is
   shared until it changes) and run there, confined to it. Command proofs still run in the work's copy and are put back, so builds are not
   made again each time. The names of the files added or changed in a throwaway copy are kept beside it, where nothing in the sandbox writes.
2. **Some files are held back.** A hand-over and a delivery are refused while the work adds or changes a file that running the system wrote,
   a SQLite database, or a JSON, CSV, TSV, YAML or SQL file that holds an account with its password, a password hash or sessions. The refusal
   names each file and why.
3. **A person may accept a file by name**, in the Review or with `ranzip work proofs <ID> --accept <path>`, for the content it has then. An
   agent cannot.
4. **The delivered history is made again.** Each commit keeps its message, author and date, and holds: a file of the reviewed tree as that
   commit had it, except data and binary files, which appear only as reviewed; a file that is not in the reviewed tree only as the repository
   had it before the work. A commit the filtering empties is dropped. The last tree is the reviewed one, or nothing is delivered. A history
   that needs no filtering is delivered unchanged.

## Consequences

- An application started by an agent does not see later edits and starts without the data of the run before. The tool says so.
- A system that rewrites a file the repository ships (a JSON store with seed data) is held back, and a person accepts it or the team changes
  where the system writes.
- Data files have no history on the delivered branch: each commit shows their final version.

## Security review

| Threat | What stops it | Test |
|---|---|---|
| Data written by the running system is committed | It runs in a throwaway copy | `ranzip-browser/tests/real.rs`, `ranzip-sandbox` `trial.rs` |
| An agent writes the same data into the copy by another tool | The file is held back by what it holds | `ranzip-core` `leftover.rs`, `ranzip-work/tests/rounds.rs` |
| Data removed later stays in the history | The history is made again from the reviewed tree | `ranzip-tools/tests/copy.rs` |
| An agent accepts its own file | `accept_file` refuses an agent's name; only the window and the CLI call it, from a person | `rounds.rs` |
| A file changes after it was accepted | The acceptance is of one content, by the name git gives it | `ranzip-core` `work.rs` |
| The list of written files is edited by the system being tried | It is kept outside every folder the sandbox lets a program write | `trial.rs` |
| The rewriting delivers something else than what was reviewed | The tree of the last commit is compared with the reviewed tree before anything is fetched | `copy.rs` |

**Residual risks.** Detection is by form, so it misses what has another form: an account written in code, a password in a plain text or
`.env` file, a token under a key of its own, data past the first 2 MiB of a file. Code keeps its history, so an account written into code by
hand and removed later stays in an earlier commit of the delivered branch. A `.gitignore`d file the system writes is not held back, because it
is not committed. The person still reads the branch before merging it.
