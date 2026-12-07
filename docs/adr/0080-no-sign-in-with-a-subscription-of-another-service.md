# ADR-0080: No sign-in with a subscription of another service

Status: accepted (Phase 15).

## Context

Some services let a person use a consumer subscription (a chat assistant, a code assistant) from other tools by signing in. Several of
those sign-ins work only by presenting the **client id of the service's own app**, so the service believes its own app is asking. That is
pretending to be another program, and the terms of those subscriptions do not allow it.

## Decision

- **Ranzip does not sign in to a subscription by presenting another company's app.** A sign-in is built only where the service lets a
  third-party application register its own app, or where the person supplies the client id of an app of their own.
- **Left out, with the reason in the documentation:** signing in with a ChatGPT subscription, with GitHub Copilot, and with the
  subscription of a chat assistant such as Grok. None has a way for Ranzip to register an app of its own today.
- **What is offered instead:** every one of those services has an API key or a token, which connect by name from the catalogue; and a
  Claude subscription is used through the **Claude Code installed on this computer** ([ADR-0078](0078-claude-code-as-a-provider.md)), which
  is the person running their own program.
- When a service opens a way for Ranzip to register an app, the sign-in is added on the shared device-code and browser flows of
  `ranzip-oauth`, with its own ADR and security review.

## Security review

There is nothing to review in code. The decision removes a class of risk: a client id that is not Ranzip's, shipped in the program,
would let anyone who reads it impersonate that program, and would put the person's account at the mercy of the other company's rules.
