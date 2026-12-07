# ADR-0079: Settings, variants and policy of a provider

Status: accepted (Phase 15). Builds on [ADR-0010](0010-catalogue-and-routing.md) and [ADR-0027](0027-model-allow-list-and-live-text.md).

## Context

Everything about how a provider is called was fixed in code: no extra header, no timeout, no way to say that a model reasons harder, no
way to turn a model off or to deny a provider.

## Decision

- **Per provider, in `providers.toml`:** extra **headers** and **body fields**, **timeouts** (to the first answer, between pieces of the
  answer, for the whole call), a **cache lifetime**, a **region** (Bedrock), and a **command** (Claude Code). A header value is text,
  `{env:NAME}` (read when the call is made) or `{secret:NAME}` (a key in the keychain). **A header that looks like a credential must be
  one of the two references**, and the keys the file already refuses (`api_key`, `token`, `authorization`…) stay refused. Fields Ranzip sets
  (`model`, `messages`, `stream`) and headers it owns (`host`, `content-type`…) cannot be overridden.
- **Per model:** a name, a kind (chat or embeddings), capabilities, limits, prices, a cache lifetime, `disabled` and variants.
- **Variants.** `provider/model#variant` lays a named set of settings (effort, a thinking budget, extra body fields) over the call: the
  built-in effort level of that name, then the provider's variant, then the model's, in that order. A variant that does not exist is
  refused before anything is sent. For Bedrock, whose top level is fixed, a variant's fields go into `additionalModelRequestFields`.
- **Policy.** `[policy]` denies providers or allows only some; a turned-off model and a denied provider are skipped by routes, with the
  reason in the event, on top of `local_only` and the model allow-list.
- **A provider can be pointed at a proxy or gateway** by changing only its address; a path prefix in the address is kept (a defect was
  found where it was not for Anthropic).

## Security review

Refusals tested first: a header that holds a credential in plain text, a reference to a variable or secret that is not named properly, a
reserved header or body field, a timeout out of range, a variant with a bad name, a budget out of range, a duplicate. A secret or variable
that is missing fails that provider's calls with an error that names it and holds no value, and nothing is sent without the header.
