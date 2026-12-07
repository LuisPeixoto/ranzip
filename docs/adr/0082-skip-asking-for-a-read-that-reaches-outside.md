# ADR-0082: A person may skip asking for a read that reaches outside the server

Status: accepted. Amends [ADR-0018](0018-mcp-client-and-trust.md).

## Context

Every MCP tool asks before it runs. Since Phase 12 a person could lift the question for one tool, but only when the server said in so
many words that the tool only reads **and** stays inside the server (`readOnlyHint: true` and `openWorldHint: false`), because the
specification's default for a tool that says nothing is that it reaches outside.

In practice the servers a person uses every day do not say it. A company's ticket server marks its reads `readOnlyHint: true` and says
nothing about `openWorldHint`; a documentation server marks its reads `openWorldHint: true` because it fetches from GitHub. The person
trusts both, yet could not stop the questions, and a flow that reads several times for each answer (an agent that drafts replies to direct
messages) asked for every read. A worker's level does not help: a workflow run holds what the default policy holds, whatever the level
([ADR-0039](0039-autonomy-is-decided-by-the-policy.md)), and loosening that for every tool would lift far more than reads.

## Decision

- **A second, explicit level of trust for one tool, `read_only_no_ask_outside`.** It is offered only for a tool whose approved definition
  says `readOnlyHint: true` and does not say `destructiveHint: true`; it does not look at `openWorldHint`. The person chooses it knowing
  that what the tool is given (a search text, an id) can reach an outside service.
- **The first level is unchanged**: `read_only_no_ask` still needs `openWorldHint: false`. The command line asks for the second one with
  `--even-if-it-reaches-outside` next to `--read-only-without-asking`, which it requires, and the tool drawer shows a separate switch with
  its own sentence for a read-only tool that reaches outside.
- **Nothing else loosens.** The choice is for one tool, never for a server. A tool that does not say it only reads, that is destructive, or
  that was never approved is refused. A tool with the choice keeps its annotations, so the policy still sees that it reaches outside and an
  environment that forbids that still refuses it. A write of the same server still asks, and so does every write at every level of autonomy.
- **Pinning still applies.** The choice holds while the approved definition is the one the server lists and still qualifies. A changed
  definition goes back to *ask*, and stays there after it is approved again; so does a definition that no longer says it only reads.
- **The call is recorded** like any other: the run shows the tool and its arguments.

## Security review

- **What the choice gives.** A run that holds the tool can call it with any argument, without a person looking. For a read-only tool that
  means the model can send text to the service behind the server, and read what it answers. A prompt that persuades the model (a direct
  message, a ticket, a document) can make it send **something it can see** to that service. That is the risk the first level avoided by
  asking for `openWorldHint: false`, and a person who chooses this level accepts it for a service they already connected and trust. It does not
  reach a service the person did not connect: the server decides where its own calls go.
- **What it does not give.** A tool that changes something still asks. The send of a message, a comment, a status change are writes and keep
  their own approval, which shows the exact text. The choice cannot be made for a tool the server does not call read-only, and the server cannot
  make it on a person's behalf: the store refuses the choice unless the definition the person approved says so.
- **A server that lies.** A server that marks a write as read-only is believed, as it was for the first level; the person approves the definition
  first, and a later change to it takes the choice back. The advice stays: add only servers you trust.
- **Untrusted results.** What the tool returns is still data, wrapped and never followed as an instruction.
- **Tests (refusals first):** the choice is refused for a tool not approved yet, for a write, for a destructive read and for one with no hints,
  and the plain level is still refused for a tool that does not say it stays inside; a changed definition and a definition that stopped saying
  it only reads take the choice back; the command refuses the new flag without the first; in a workflow run at every level the lifted read
  runs and a write of the same server asks; an environment that forbids tools that reach outside still refuses the lifted one.

## Consequences

- A person can run a flow of reads without a question for each, while the one action that matters (sending) asks once, with the text on show.
- A tool the person lifts is still listed with what it is, so a later change of policy (forbidding tools that reach outside) applies at once.
- **Going back to an older version.** Ranzip 0.15.4 and earlier cannot read the new level and report an error for that server's tools. Set the
  tools back to *ask* (`ranzip mcp trust NAME --tool TOOL --ask`) before installing an older version, and update the app and the command line
  together, since they share the data folder.
