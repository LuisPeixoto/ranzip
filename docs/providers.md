# Providers, models and routing

Ranzip talks to real AI models through **providers**. A run names a model; the **router** turns that name into a provider
call and, if you asked for it, tries another model when one fails. The runtime does not change: the same grants,
approvals, limits, checkpoints and events apply whichever model answers.

> **Data leaves your computer.** A cloud provider (Anthropic, OpenAI, Gemini, OpenRouter…) receives the conversation of
> the run: your prompt, the tool results and any file contents a tool returned. Ollama and other servers on `localhost`
> keep it on this machine. Use `--local-only` to forbid everything else.

## Providers

| Name | Kind | Talks to | Key |
|---|---|---|---|
| `anthropic` | `anthropic` | Messages API | yes |
| `openai` | `openai` | Responses API | yes |
| `gemini` | `gemini` | Generative Language API | yes |
| `ollama` | `ollama` | the local server, `http://127.0.0.1:11434` | no |

They exist without any configuration, and any of them can be [removed](connections.md#removing-a-provider), with its keys, and
added back. **Many more are one command away**: `ranzip provider connect <service>` adds any of about
three hundred services by name, the large clouds (Azure, Amazon Bedrock, Google Vertex AI), the servers on this computer (Ollama,
LM Studio, vLLM) and the Claude Code you installed. See [Connecting to model providers](connections.md). The kinds a provider can
be, in `providers.toml`:

| Kind | Speaks |
|---|---|
| `anthropic`, `openai`, `gemini`, `ollama` | their own APIs |
| `openai-chat` | Chat Completions: OpenRouter, Groq, Together, Mistral, DeepSeek and most others |
| `anthropic-compatible` | the Messages API at another address (a gateway, a regional host) |
| `lmstudio`, `vllm` | Chat Completions with their own model listings and an optional key |
| `azure` | Azure OpenAI at your resource; a model is a deployment |
| `bedrock` | Amazon Bedrock's Converse API, signed with AWS Signature Version 4 |
| `vertex` | Google Vertex AI's OpenAI-compatible endpoint |
| `claude-code` | the Claude Code program on this computer, for text |

```
ranzip provider list          # where each is, cloud or local, and whether it has a key
ranzip provider test ollama   # asks the provider which models it offers; sends no conversation
```

## Credentials

Keys live in the **system keychain** (macOS Keychain, Windows Credential Manager, the Secret Service on Linux), under
the provider's name or, for an [account](connections.md#accounts), under the account's id. They are never written to
`providers.toml`, the database, events, logs or traces.

```
ranzip provider set-key anthropic     # asks on the terminal with hidden input
echo "$KEY" | ranzip provider set-key anthropic --stdin    # for scripts
ranzip provider remove-key anthropic
```

The desktop app has the same in **AI models**: pick a provider, paste the key and choose **Test and connect**; the key goes from the field to the keychain and is never shown again.

An environment variable also works: `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY`, or the variable named by
`api_key_env` for a custom provider. **A saved account, and a key saved with `set-key`, win over the environment** (this changed in
0.15; see [ADR-0073](adr/0073-accounts-of-model-providers.md)). Set `RANZIP_SECRETS=env` to leave the keychain out (servers, CI).
`providers.toml` is refused if it contains anything that looks like a key, and a header that looks like a credential must be written
as `{env:NAME}` or `{secret:NAME}`.

## Naming a model

| You write | It means |
|---|---|
| `anthropic/claude-opus-5-5`, `ollama/qwen3:8b` | exactly that model. If it fails, the run fails: no silent switch |
| `route:<name>` | a route from `providers.toml`: an ordered list with fallback |
| `<alias>` | a name from `[alias]`, which points at any of these |
| `anthropic/claude-sonnet-5-5#high` | the same, with a [variant](connections.md#variants): a named set of settings laid over the call |
| `default` | the alias `default` if you set one; otherwise `anthropic/claude-opus-5-5` when Anthropic has a key; otherwise `demo` |
| `demo`, `script:<file>` | the simulated models of Phase 1 |

`ranzip models` lists what is known; `ranzip models --available` asks each provider that has a key (or runs here);
`ranzip models disable provider/model` keeps a model out.
In the app, **AI models › Default model** writes and clears that alias. A piece of work needs a default: without one, and without
an Anthropic key, it cannot start. For a server on this computer the list includes the models the server says it has, which the app
asks for when it opens and when the server is added.

The model of every step, and every switch, is recorded in the events and shown in `ranzip show` and the desktop run view.

## `providers.toml`

It lives in the data folder (`ranzip data-dir`). Every part is optional.

```toml
local_only = false              # true: never use a provider that is not on this computer
removed = []                    # built-in providers you removed, such as ["gemini"]

[[provider]]                    # an extra server, or a change to a built-in one (same name)
name = "openrouter"
kind = "openai-chat"
base_url = "https://openrouter.ai/api/v1"
api_key_env = "OPENROUTER_API_KEY"

[[model]]                       # tell Ranzip about a model it does not know (or correct its numbers)
provider = "openrouter"
id = "some/model"
context_window = 128000
max_output = 8192
tools = true

[alias]
default = "route:reliable"
fast = "anthropic/claude-haiku-5-5"

[[route]]
name = "reliable"
candidates = ["anthropic/claude-opus-5-5", "openrouter/some/model", "ollama/qwen3:8b"]
require = ["tools"]             # drop candidates that lack a capability: tools, vision
order = "listed"                # listed (default), best, cheapest, fastest

[[route]]
name = "tiered"                 # one model to start, a cheaper one to continue
candidates = ["anthropic/claude-sonnet-5-5"]
start = ["anthropic/claude-opus-5-5"]
continue = ["anthropic/claude-haiku-5-5"]
```

Base URLs must be `https://`, except `localhost` and other loopback addresses. Redirects are not followed. Headers, body fields,
timeouts, cache lifetimes, variants and a provider policy are described in [Connecting to model providers](connections.md#settings-of-a-provider).

## Fallback

The router filters the candidates (provider turned on, `local_only`, needed capabilities, the conversation fits the
window), orders them, and tries them in turn. It moves on after: unavailable or overloaded, rate limited, a bad or missing
key, model not found, context too long, or a refusal. It does **not** move on after an invalid request (it would fail
everywhere) or when you cancel. A model that just failed rests for a short time and goes last; a rate limit makes it rest
longer each time it comes back ([allocation](allocation.md#escalation)). Each switch is an `execution.model.fallback` event with the reason.

## Models and numbers

`models.json` ships with context windows, output limits, capabilities and, for Anthropic, prices, with an "as of" date, and the
[catalogue of services](connections.md#what-is-in-the-catalogue-and-what-is-not) adds the models of every service that is connected.
Providers do not publish prices through their APIs, so an unknown price stays **unknown**: the run is not billed
by guess. A **cost limit** needs a price: a run with one is refused before anything is sent when its model has none (a model on this computer costs nothing and is always priced), with a sentence that says to add the price to `providers.toml` or to run without the limit. Without that, every call would count as zero and the limit would never trip. Discovery fills in the models a provider reports; for Ollama it
reads the real context length and capabilities, and Ranzip asks Ollama for at most 32 768 tokens of context.

## Reasoning

When a provider gives a readable account of what its model thought, Ranzip shows it as it arrives (folded under the answer in the
chat) and keeps it with the record of the model call, which the run view shows step by step.

| Provider | Where it comes from |
|---|---|
| Anthropic | `thinking` blocks. For the models that think by themselves (Claude Fable 5, Opus 5, Sonnet 5, Haiku 5.5 families) a readable summary is asked for (`thinking.display`); nothing else about the thinking or its price changes. Other models are not asked, because asking would turn thinking on |
| OpenAI (Responses) | reasoning summaries (`reasoning.summary`); an organisation that may not have them is asked once and then answered without |
| OpenAI-compatible | `reasoning_content` or `reasoning` deltas, and `<think>` blocks written into the answer |
| Gemini 2.5 and 3 | thought summaries (`includeThoughts`) |
| Ollama | the `thinking` field, and `<think>` blocks |

It is a record for a person. It is redacted like every event, cut at 64 KiB per call, **never sent back to a model**, remembered,
summarised or counted as the answer, and it goes when retention compacts or deletes the run. The encrypted or signed turns that some
providers need replayed are separate (below).

## Replaying a model's own turn

Some providers bind a model's reasoning to the exact conversation that produced it (Anthropic's thinking blocks, Gemini's
thought signatures, OpenAI's encrypted reasoning items). Ranzip keeps each assistant turn as the provider sent it and sends
it back unchanged when the next call goes to the same model. If it has to drop old turns to fit a smaller window, or the
next step goes to another model, it sends the portable form instead. See [ADR-0012](adr/0012-native-turns-append-only.md).

## Limits of this version

- No classifier-based routing, and no image or audio generation. Batches are used to [judge evaluations](evals.md#judging-in-a-batch) only.
- Embeddings are used for [documents](knowledge.md) and [memory](memory.md) only.
- Prices are known only for some models. A model of a connected service carries the price the catalogue has, at its highest tier.
- A program that keeps running reads `providers.toml` when it starts; the desktop app reads it again [when something changes](connections.md#when-a-change-is-used).
- The Windows and Linux keychain paths are covered by CI builds, not by a hands-on run.
