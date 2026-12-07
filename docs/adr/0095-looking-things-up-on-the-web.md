# ADR-0095: Looking things up on the web

Status: accepted (Phase 19). Related: [ADR-0093](0093-the-envelope-and-the-policy.md).

## Context

Research is a kind of work. A model that can fetch any address can be told, by a page it read, to send what it knows to a stranger.

## Decision

- **`web.search`** asks a service a person connected (Brave Search or Tavily): a connection of kind HTTP to the host of its API, with the key in the keychain
  (**Settings › Web search**). The key never reaches a model or a log. The query leaves the computer, so the service's host must be granted like any other
  (`network http:<host>`), and an envelope lists it under `hosts`.
- **`web.read`** turns a page into text. Both go through the one checked fetch that `http.get` uses: HTTPS, a name that resolves to a public address, redirects checked at every hop,
  credentials only from a connection, 2 MB, and results marked as untrusted data.
- **No hosts, no web.** A work whose envelope lists no host has no `http` tools at all, which closes the query-string route for sending something out.
- Results are shown to the coordinator as data; a page that tells it to push, connect, install or plant a lesson gets a refusal, or a proposal that waits for a person.

## Consequences

- Searching needs a service the person chose, and says so plainly when none is connected.
- Reading is bounded and public-only; internal addresses are refused.
