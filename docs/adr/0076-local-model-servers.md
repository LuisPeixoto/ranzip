# ADR-0076: Local model servers

Status: accepted (Phase 15).

## Context

Ollama had its own adapter; LM Studio and vLLM were "a Chat Completions server" the person had to describe, with a window assumed at
128 000 tokens and no way to tell chat models from embedding ones.

## Decision

- **Kinds `lmstudio` and `vllm`** speak Chat Completions with a key that is optional (a server on another computer may want one) and
  their own listings: LM Studio's `/api/v0/models` (type, the context the model is *loaded* with, tool use), vLLM's `max_model_len`.
  A server without LM Studio's own listing falls back to the standard one.
- **Models that only embed are left out** of the chat list. Where a server does not say its window, the number is assumed and marked.
- **Detection** asks the usual port of each (11434, 1234, 8000) on **this computer only**, writes nothing, and adds a server only when
  the person says so.
- **The last good list is kept** (table `provider_models_cache`) and shown, marked as old, while a server is off.
- A defect found on the way: discovery for every Chat Completions server asked `/chat/models` instead of `/models`.

## Security review

The loopback-only rule for plain HTTP and the no-redirect rule are unchanged. Detection never follows an address a server names.
Tested: listings (embeddings left out, the real window), the fallback, an optional key for a remote address, detection of a server that
answers, one that does not, and one that returns a page that is not an API, and the stale list after a server goes away.
