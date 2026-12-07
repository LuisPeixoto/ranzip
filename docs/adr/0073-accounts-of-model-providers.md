# ADR-0073: Accounts of model providers

Status: accepted (Phase 15). Amends [ADR-0011](0011-keychain-credentials.md) and builds on [ADR-0009](0009-raw-http-adapters.md).

## Context

A provider had one key, found by its name, and the environment beat the keychain. A person with a work and a personal account, a
company key in a vault, or a cloud profile had nowhere to put them, and a run said nothing about which key it used.

## Decision

- **An account** is a record: a provider, a label, how it signs in (`key`, `env`, `command`, `entra`, `aws-*`, `google`) and what that
  method needs besides a secret (a variable name, a profile, a tenant). **It never holds a secret**: the secret is in the keychain
  under the account's id (`acct-` and twelve hex digits). Table `provider_accounts`, schema 22, one active account per provider.
- **A saved account beats the environment.** The credential of a provider is read in this order: the active account; the key kept
  under the provider's own name (an account from before this change, shown as *default*); the environment. A chosen account that
  fails fails by itself: the call does not fall through to another credential, because that would hide the failure.
  *This changes ADR-0011, where the environment came first.* A person who had both a stored key and a variable now gets the stored key.
- **The account used is named in the answer** (`execution.model.responded` carries `account`, a label, never a secret) and in the
  run's summary. `last_used_at` is noted.
- **Reading is by a `SecretStore`**, so no adapter changed: the layer that holds accounts (`ranzip-connect`) hands the adapters a store
  that finds the right secret, and a method that yields a token instead of a key (a service principal, a profile) yields it through the
  same door. An `Authorizer` that signs every request was considered and left for the one provider that needs it (Bedrock signs inside
  its adapter).
- **The keychain's namespace is shared** with integrations (`conn.`) and MCP (`mcp.`): provider names that start with `acct-`, `conn.`
  or `mcp.` are refused.
- A secret that is a structured credential (AWS keys, a Google file) is stored as one word (compact JSON, or base64), so the rules for
  a key (no spaces, bounded length) still hold.

## Security review

Refusals tested first: a bad label, too many accounts, an unknown id, a keychain that refuses to write (no account is left behind
without its key), a variable name that is not a variable, a secret with spaces. A secret never reaches the database, `providers.toml`,
an event or an error (tested with markers). Removing an account removes its secret and, when it was the active one, promotes the oldest
left; the last one leaves none. A migration test upgrades a schema-21 database and checks the one-active and one-label rules.
