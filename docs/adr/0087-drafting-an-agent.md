# ADR-0087: Drafting an agent from a description

Status: accepted. Adds to [ADR-0024](0024-agents-and-versions.md) and [ADR-0083](0083-agent-permissions.md).

## Context

Writing the instructions of an agent and choosing what it may reach is the hardest part of making one. A model can propose both
from a sentence. That proposal decides what an agent may do, so a model, or text it picked up, must not be able to give an
agent more than a person would have chosen without looking.

## Decision

- **One call, nothing else.** The description and the names of the MCP servers that are on, with the ids of their approved tools,
  go to a model the person chose, with a JSON schema for the answer. The call has no tools, is not a run, and is waited for at
  most two minutes. What looks like a credential is removed from the description first.
- **The code builds the definition.** The answer is read field by field; what the schema does not name is ignored. A draft can
  hold only: reading files of the workspace (`read:*`), Python in the sandbox (`code:python`), MCP servers that are on
  (`mcp:NAME`), and websites (`http:HOST`) **whose host name the person wrote in the description**. It names no tool pattern, no
  skill, no other agent, no connection, and nothing that writes, pushes or sends.
- **Never trusted.** The level is *only suggests*, *careful* or *reads freely*; any other word becomes *careful*. A draft has no
  *always allow*.
- **Said, not hidden.** What the model asked for and did not get is listed, and so is what it says the job also needs. That list
  is the model's own words: it is shown as plain text and does nothing.
- **Nothing is saved.** The app opens the draft on the creation page; `ranzip agent draft` prints it as an agent file. A person
  creates it. The short name is chosen so that no agent, archived ones included, already has it.
- **Text is cut and cleaned.** Name, description and instructions have the limits of an agent; control characters are removed;
  the face is an emoji and one of the six colours.

## Security review

| Risk | What stops it |
|---|---|
| The model, or an injected sentence, gives the agent more access | The definition is built from a closed list; writes, pushes, tools and connections cannot be expressed |
| It invents a website to send data to | A website needs its whole host name in the person's own description; wildcards are refused |
| It makes itself trusted | The schema does not offer it and the code turns it into *careful* |
| A server's name or tool id carries instructions | Only approved tools of servers that are on are listed, between tags the text cannot close |
| The instructions it writes are hostile | They are shown for reading before anything exists; they cannot widen access, which the runtime checks on every call |
| A key pasted in the description leaves the computer | It is redacted before the call; redaction recognises known shapes only |
| Terminal escape sequences in the answer | Control characters are removed before anything is printed |

## Consequences

- Drafting costs one model call. Its cost is shown with the draft; it is not a run, so it is not in the day's spend.
- A draft gives less than some jobs need. The person adds it on the creation page, where every entry is checked.
- The simulated `demo` model cannot draft.
