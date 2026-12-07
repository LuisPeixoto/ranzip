# ADR-0077: Credentials of the large clouds

Status: accepted (Phase 15). Builds on [ADR-0073](0073-accounts-of-model-providers.md).

## Context

Azure, Amazon Bedrock and Google Vertex AI each have their own protocol and sign-in. A key in a header is not enough.

## Decision

- **Azure OpenAI** is Chat Completions at the person's resource (`https://<resource>.openai.azure.com/openai/v1`), where a model is a
  *deployment* (the models are the deployments of the resource that succeeded). A key goes in `api-key`; a Microsoft Entra ID token (it
  looks like a JWT) goes in `Authorization`. Entra ID by **service principal** (client credentials) or by the **Azure CLI** (a command,
  approved as in ADR-0074).
- **Amazon Bedrock** is the Converse API with streaming. Requests are signed with **AWS Signature Version 4 written here**, checked
  against the signature in AWS's own test suite and against a second, independent implementation; the answer is AWS's event-stream
  framing, parsed with every length checked and every checksum verified before it is used. Credentials: access keys, **a profile**
  (the AWS files are read only after this method is chosen, only that profile, and the account says which file), **single sign-on**
  (the cached sign-in token is exchanged for the role's keys), **a web identity**, or a **Bedrock key** (a bearer token). A profile that
  runs a program (`credential_process`) or assumes a role from another profile is refused with a sentence that says how to connect instead.
- **Vertex AI** is reached through its OpenAI-compatible endpoint (Gemini and the partner models that endpoint serves, named
  `publisher/model`). A **service account** signs a request for a token (RS256, with `ring`); a person's **application default
  credentials** renew theirs with the refresh token. The file is read once, checked, and kept in the keychain as one secret.
- **Tokens are exchanged for credentials and kept in memory** until a minute before they expire; nothing is written to disk.
- **Left out, with the reason said:** Claude on Vertex AI (Vertex's prediction protocol), SAP AI Core, IBM watsonx.ai and GitLab Duo
  (their own protocols).

## Security review

Addresses are made only from values checked against a shape (resource names, regions, projects, locations, tenants, applications), and
a token endpoint is held to the rules of `ranzip-oauth` (HTTPS or loopback, a private address refused unless the server is itself
private, no redirects). Tested first: hostile resource names, regions and projects, an authority that is plain HTTP, a credentials file
that is not one, a token endpoint that refuses or answers with a token that is not a bearer token, an expired or missing sign-in, and
that no secret, token or refresh token appears in an error. The event-stream parser is fed truncated, flipped, oversized and random
bytes and never panics.
