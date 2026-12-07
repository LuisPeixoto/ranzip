# ADR-0096: The product is called Ranzip

Status: accepted (Phase 20). Related: [ADR-0032](0032-design-system-v3-is-the-contract.md).

## Context

The maintainer renamed the product and gave it a new mark. The earlier name was not only on screens: it was in the data folder, the database and
lock file names, the keychain service, environment variables, the keys of exported files, permission resources, MCP tool names, webhook headers,
git branches in a person's repository and the desktop bundle identifier.

## Decision

- The name is written **Ranzip**. Binaries, crates, folders, keys and identifiers use `ranzip`; environment variables use `RANZIP_`.
- **A clean break.** Ranzip reads nothing written under the earlier name: no data folder, database, keychain entry, environment variable or file
  key, and no fallback or migration code. The maintainer chose this over a one-time migration.
- The desktop bundle identifier is `dev.ranzip.app`, so the operating system treats it as a new application that installs beside the old one.
- A check in CI (`tools/check-name.mjs`) fails when a tracked file or path carries the earlier name again.

## Consequences

- A person who used an earlier version starts with an empty data folder and adds their keys again. Their old folder and keychain entries are left
  untouched, and the changelog says so.
- MCP client configurations, webhook receivers and scripts that name the old tools, headers or variables must be updated.
- Releases already published keep their old asset names, and git history keeps the old name.
