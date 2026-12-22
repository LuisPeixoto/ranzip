# Connecting to model providers

[Providers](providers.md) explains how a run turns a model name into a call. This guide is about the other side: **getting
connected**. Ranzip knows about three hundred services by name, signs in to them in the way each one allows, keeps several accounts
per provider, finds the servers on your own computer and lets you turn off what you do not want. Everything a run does after that
is unchanged: the same grants, approvals, limits, routes, fallback and events.

> **Data leaves your computer.** A cloud provider receives the conversation of a run. A model on this computer does not. Use
> `local_only` to forbid every provider that is not on this computer.

## Connect to a service

```
ranzip provider catalogue groq            # find a service by name: its id, its protocol, how many models it has
ranzip provider connect groq              # asks for the key (hidden), adds the provider and an account for it
ranzip provider test groq                 # asks the provider which models it has; sends no conversation
```

In the desktop app it is **AI models → Other provider**: search the catalogue, choose how to sign in, fill in what the service asks
for (see the [design](../design/components/ScreenConnectProvider/README.md)). The provider is added to `providers.toml`, the account
to the database and the secret to the keychain. A new provider is used after the app starts again, and the screen says so.

Services that need more than a key ask for it: `--set key=value` on the command line, a field in the app.

| Service | Asks for |
|---|---|
| Cloudflare Workers AI | `cloudflare_account_id` |
| Cloudflare AI Gateway | `account`, `gateway` |
| Snowflake Cortex | `snowflake_account` |
| Azure OpenAI, Azure AI services | `resource` (the name of your resource) |
| Amazon Bedrock | `region` |
| Google Vertex AI | `project`, `location` |

Every value is checked against a shape before it becomes part of an address (no slashes, spaces or `..`), and the finished address
follows the usual rules: HTTPS, or HTTP to this computer, never a name and password in it.

### What is in the catalogue, and what is not

The catalogue comes from a public registry of services and models (MIT licence) and ships with the release, pinned by size and
SHA-256: its notice is in the data file. Prices are US dollars per million tokens; **a model with price tiers carries the highest
tier**, so an estimate is never lower than the bill, and a model with no price has none. `ranzip provider catalogue --update` (or
*Advanced → List of services and prices → **Update catalogue*** in the app) downloads a newer one **when you ask**, checks it, shows what changes and keeps it beside your data
only when you agree. Nothing is fetched during a run.

A few services are listed but cannot be connected yet, and say why: **Claude on Vertex AI** (Vertex's own prediction protocol),
**SAP AI Core**, **IBM watsonx.ai** and **GitLab Duo** (their own protocols). `ranzip provider catalogue` marks them *not in this
version*.

![Connect a provider](screenshots/providers-connect-light.png)

![Connect Amazon Bedrock](screenshots/providers-connect-bedrock-light.png)

## How to sign in

| `--method` | What happens | Secret |
|---|---|---|
| `key` (default) | A hidden prompt (or `--stdin`) | in the keychain |
| `env --variable NAME` | The key is read from the variable when a call is made | never stored |
| `command -- <command…>` | The command prints the key; it is shown and approved first ([below](#a-key-printed-by-a-command)) | in memory for five minutes |
| `entra --entra-tenant T --client-id C` | Azure: a service principal of Microsoft Entra ID; its secret is asked for | client secret in the keychain, token in memory |
| `azure-cli` | Azure: the Azure CLI prints a token (a command, approved first) | in memory |
| `aws-keys` | Bedrock: an access key id, a secret key and, for temporary keys, a session token | in the keychain |
| `aws-profile --profile P` | Bedrock: the keys of a profile in your AWS files | read when needed, in memory |
| `aws-sso --profile P` | Bedrock: single sign-on of such a profile (after `aws sso login`) | in memory |
| `aws-web-identity --role-arn R --token-file F --set region=…` | Bedrock: a token in a file exchanged for a role | in memory |
| `google --file credentials.json` | Vertex AI: a service account key file or application default credentials | file kept in the keychain, token in memory |

Amazon Bedrock also takes a **Bedrock key** (an API key) with `--method key`.

### A key printed by a command

For keys that live in a password manager or a company vault (`op read op://vault/anthropic/key`, `pass show anthropic`):

```
ranzip provider connect anthropic --label vault --method command -- op read op://vault/anthropic/key
```

This runs code, so it is bound tightly ([ADR-0074](adr/0074-key-printed-by-a-command.md)): Ranzip shows the command and asks; the
approval is for **those exact arguments** (change one character and it asks again); it runs **without a shell**, with no input, a
minimal environment, a 10-second limit and 4 KiB of output; only the first line is used and it never reaches a log or an event.
There is no way to put a command in `providers.toml` or in a project: it exists only in the account you made.

### AWS files

A profile, single sign-on and a web identity read the files of the AWS command line (`~/.aws/config`, `~/.aws/credentials`,
`~/.aws/sso/cache`) **only after you chose that method**, only the one profile, and the account says which file. Nothing is scanned
for and nothing is written there. A profile that gets its keys from a program (`credential_process`) or assumes a role from another
profile is refused with a sentence that says what to do instead.

## Accounts

A provider can have several accounts, each with a label (`work`, `personal`); one is **in use**. Every run records which account it
used (the label, never a secret) in its events, and `last_used_at` is noted.

```
ranzip provider accounts                    # * marks the account in use
ranzip provider connect anthropic --label home --stdin
ranzip provider use anthropic/home          # switch
ranzip provider rename anthropic/home personal
ranzip provider disconnect anthropic/personal   # removes the account and its secret
```

**A saved account beats the environment** ([ADR-0073](adr/0073-accounts-of-model-providers.md)). A key saved with `set-key` before
accounts existed is the provider's *default* account. The credential of a provider is: the account in use, then that default key,
then the environment variable. A chosen account that cannot give its secret fails by itself instead of falling through to another one.
This is a change from earlier versions, where the environment came first.

## Local servers

**LM Studio** and **vLLM** join Ollama. Ranzip asks the usual port of each (11434, 1234, 8000) on this computer only:

```
ranzip provider detect          # what answered
ranzip provider detect --add    # add what answered to providers.toml
```

Models that only embed are left out of the chat list; LM Studio's real *loaded* context and vLLM's `max_model_len` are read;
the last good list is kept while a server is off and shown as old. Any other server that speaks Chat Completions (llama.cpp, for
one) is a custom provider: give its address in `providers.toml` (or `--set` where the catalogue has it). A server on another
computer takes an address and an optional key.

## Claude Code on this computer

```
ranzip provider connect claude-code
```

Ranzip finds the `claude` program you installed, shows its path and version, and asks. It then runs **that exact program** to answer in
**text**, in an empty folder made for the call, with its own tools, plugins, skills, servers and settings switched off, a minimal
environment and a time limit ([ADR-0078](adr/0078-claude-code-as-a-provider.md)). It uses your own sign-in and your subscription;
Ranzip never sees them. It cannot use Ranzip's tools, so a route that needs tools skips it; it is meant for conversations, summaries and
judgements. Its cost is the subscription's, so no price is known and a cost limit refuses it.

## Signing in with a subscription

Ranzip does **not** sign in with a ChatGPT, GitHub Copilot or Grok subscription: those sign-ins work only by presenting the client id of
the service's own app, which is pretending to be another program ([ADR-0080](adr/0080-no-sign-in-with-a-subscription-of-another-service.md)).
Each of those services has an API key or a token that connects by name, and a Claude subscription is used through Claude Code, above.

## Settings of a provider

In `providers.toml`, on a `[[provider]]` ([ADR-0079](adr/0079-provider-settings-variants-and-policy.md)):

```toml
[[provider]]
name = "gateway"
kind = "openai-chat"                     # or anthropic-compatible, azure, bedrock, vertex, lmstudio, vllm, claude-code
base_url = "https://gateway.example.com/v1"   # a proxy or gateway: change only the address
cache_ttl = "1h"                         # how long the provider keeps a cached prompt: 5m or 1h (Anthropic's format)

[provider.headers]
x-team = "blue"
x-gateway-token = "{secret:gateway}"     # a header that holds a credential must be {env:NAME} or {secret:NAME}

[provider.body]
safety_identifier = "ranzip"              # extra top-level fields; model, messages and stream cannot be overridden

[provider.timeout]
first_answer_ms = 20000                  # until the answer starts
between_pieces_ms = 60000                # between two pieces of a streamed answer
total_ms = 300000                        # for the whole call
```

A `{secret:NAME}` or `{env:NAME}` that is missing fails that provider's calls with a message that names it and holds no value.
Provider names cannot start with `acct-`, `conn.` or `mcp.`, which the keychain keeps for Ranzip's own entries.

Per model, in `[[model]]`: `name`, `kind` (`chat` or `embeddings`), `tools`, `vision`, `thinking`, the limits, prices (`input`,
`output`, `cache_read`, `cache_write`), `cache_ttl`, `disabled = true`, and variants.

### Variants

`provider/model#variant` lays a named set of settings over the call. The effort levels `#low`, `#medium`, `#high`, `#xhigh` and `#max`
exist for every model that thinks; you can define your own:

```toml
[[provider.variant]]                     # for every model of the provider
name = "deep"
effort = "max"
thinking_budget = 8000                   # tokens, for providers that take a budget

[[model]]
provider = "anthropic"
id = "claude-sonnet-5-5"
context_window = 1000000
max_output = 64000
[[model.variant]]                        # laid over the provider's variant of the same name
name = "deep"
thinking_budget = 16000
```

Use them anywhere a model is named: `anthropic/claude-sonnet-5-5#deep`, in a route, an alias or an agent. The layers apply in order:
the built-in level of that name, the provider's variant, the model's variant. A variant that does not exist is refused before
anything is sent.

### Policy and turning things off

```toml
[policy]
deny_providers = ["gateway"]             # never used
allow_providers = ["anthropic", "ollama"]  # when not empty, only these
```

`ranzip provider disable NAME` / `enable NAME` turns a provider off and on; `ranzip models disable provider/model` keeps one model out
of routes and out of reach by name. All of it adds to `local_only` and to [the model allow-list of an agent](agents.md); a call
that is refused says which rule refused it.

## Removing a provider

Any provider can be removed, the built-in ones included: **Providers → Remove provider**, or `ranzip provider remove <name>`. Before
it asks, it says what goes and where the provider is used. What goes:

- its entry in `providers.toml`, and the numbers written for its models;
- its accounts and their secrets, the key kept under its name, the approvals of its commands and the models it listed;
- its candidates in routes, a route that has no other, and aliases that only pointed at what is gone.

Runs and what they cost stay, and so do keys in environment variables. Agents that use the provider are not changed: their runs fail,
saying there is no such provider, until they are given another model. The `deny_providers` and `allow_providers` lists are left as
they are, so removing a provider never allows another one.

A removed built-in provider is written as `removed = ["gemini"]` in `providers.toml`. **Other provider** offers to bring it back, and so
does `ranzip provider enable gemini`; connecting a service under that name brings it back too.

## When a change is used

In the desktop app a new provider, a key, an account, a provider or model turned off, *local only* and a new catalogue are used
from the next call to a model on, without starting again. A call that is already under way finishes as it started, so a run that
is going uses the new settings from its next step. A configuration that cannot be used is not written, and nothing changes.

A `providers.toml` edited by hand, or changed with the command line while the app is open, is read again when **Providers** is
opened. The command line reads the file for every command; a program that keeps running (the MCP server, a workflow host) read it
when it started.

## Limits of this version

- Claude Code answers in text only; there is no bridge that gives it Ranzip's tools.
- Claude on Vertex AI, SAP AI Core, IBM watsonx.ai and GitLab Duo are not connected yet (see above).
- A profile that runs a program, and a role that is assumed from another profile, are not used.
- A command that starts background processes may leave them running; the command itself is stopped.
- Real accounts were tried only where a key existed (see the [testing guide](testing.md#live-tests)); the clouds are tested against
  servers that speak their protocols, with AWS's own signature vectors.
