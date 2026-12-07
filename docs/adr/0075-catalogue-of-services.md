# ADR-0075: The catalogue of services and its update

Status: accepted (Phase 15).

## Context

Four built-in providers and one generic kind left every other service to a hand-written `providers.toml`. Hundreds of services speak
the Chat Completions or Messages protocol and differ only in an address, a key variable and their models.

## Decision

- **A catalogue of services as data**, converted from a public registry of services and models (MIT licence; the notice travels with
  the data) by `tools/provider-catalogue.mjs` into `crates/ranzip-connect/data/services.json` and a manifest with its size and SHA-256.
  A person chooses a service by name; the address, the key variable, the models, their limits, capabilities and prices come with it.
  What Ranzip cannot speak is **listed with the reason**, never dropped quietly. Models of another protocol than their service, deprecated
  models and the ones that are not text or embeddings are left out and counted in the manifest.
- **Prices are US dollars per million tokens, and a model with price tiers carries the highest tier**, so an estimate is never lower than
  the bill. A model with no price has none: it is never guessed.
- **Settings** (an account id, a gateway, a region, a project, a host) become part of an address, so each value is checked against a
  shape before it is used and the finished address is checked by the usual rules (HTTPS, or loopback; no credentials in it).
- **The file is untrusted input**: a size limit, a strict schema, limits on every list, and the manifest's size and hash are checked
  every time it is loaded, not only when it is fetched.
- **Update on request.** `ranzip provider catalogue --update` and a button download the catalogue from a fixed address, refuse it if it
  fails its checks or is older than the one in use, show **what changes** (services and models added and removed, prices that moved) and
  keep it beside the data only when the person agrees. The copy that ships is never overwritten; a damaged kept copy is ignored and the
  reason is said. Nothing runs during a run: a router uses the catalogue that was on disk when it was built.
- **Models of a service never replace one that is already known**, and what is written in `providers.toml` always wins.

## Security review

Tested first: a tampered file, a wrong size, an oversize file, a wrong shape, a duplicate id, an address that names a setting that is not
listed, negative prices, a setting that tries to change the host (`evil.com/x`, `a@b`, `../x`), a catalogue older than the one in use,
a source that is plain HTTP to another computer, and that a refused update leaves nothing on disk. The update address is a constant;
only its folder is a parameter (for tests).
