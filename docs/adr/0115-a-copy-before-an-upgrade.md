# 0115. A copy of the database before an upgrade

Date: 2026-12-22. Status: accepted (Phase 27). Related: [#147](https://github.com/LuisPeixoto/ranzip/issues/147).

## Context

Migrations ran on the only copy of the database. A migration that went wrong, or a person who wanted the earlier version back, had nothing to
return to, and the earlier version refuses a newer schema. Ranzip is about to be used for months of real work.

## Decision

- Before the first pending migration of a database that already has a schema, `VACUUM INTO` writes a consistent copy to a temporary file, which
  is checked (`quick_check`), flushed and renamed to `ranzip.sqlite.schema-<N>.bak`.
- No copy, no upgrade: opening fails and says why.
- The two newest copies are kept. A person lists and deletes them; a script cannot delete them.
- Putting the copy in the place of the database is the way back. It is a documented manual step, not a button: the program that would offer it is
  the newer one, which would upgrade the database again as soon as it opened it.

## Consequences

An upgrade needs free space for a second database. A large one opens more slowly the first time.

## Security review

| Threat | What stops it |
|---|---|
| Others on the computer read the copy | It is made with mode 0600 before anything is written into it; on Windows it inherits the folder's permissions, as the database does |
| Data deleted or expired later survives in a copy | Said in the guide and next to the button; copies can be deleted, and only two are kept |
| A half-written copy is taken for a good one | It has a temporary name until it is checked and flushed |
| Two programs upgrade at once | Each writes its own temporary file; one that finds the upgrade finished discards its copy |
| A migration fails | Each step is a transaction, and the copy stays |

Secrets are not in the database, so they are not in a copy. Prompts, results and memory are.
