# Events

Everything that happens to an execution is an **event**: ordered, numbered, stored, and published. Interfaces, the CLI
and later modules follow executions through events, with one mechanism ([ADR-0005](adr/0005-events.md)).

## Shape

```json
{ "seq": 14, "execution_id": "01a1e0db-…", "at": 1794775417686, "schema_version": 1,
  "kind": "execution.tool.completed", "payload": { "call_id": "call_2_0", "tool": "notes.put", "duration_ms": 1, "output_bytes": 18 } }
```

- `seq` is global and strictly increasing, so a subscriber can resume after the last one it saw.
- `at` is milliseconds since the Unix epoch (UTC).
- `schema_version` is `1`. Adding fields keeps it; changing what a field means will raise it.
- Payloads never contain secrets (see [permissions](permissions.md#credentials)).

## Kinds

| Kind | When | Payload (main fields) |
|---|---|---|
| `execution.created` | Stored | `model`, `prompt_chars`, `conversation`, `parent`, `grants` |
| `execution.queued` | Waiting for a worker | |
| `execution.started` / `execution.resumed` | A worker took it | |
| `execution.progress` | After each model answer that asks for tools | `iteration`, `tool_calls_requested`, `active_ms` |
| `execution.model.requested` | A model call starts | `iteration`, `model`, `messages`, `tools`, `estimated_input_tokens`, `estimated_tool_tokens`, `token_factor`, `history_edited`, `segments` (each context segment: `origin`, `tokens`, `kept`) |
| `execution.model.responded` | The model answered | `iteration`, `model`, `finish`, `text_chars`, `tool_calls`, `usage`, `reasoning` (what the model thought, when the provider gives it: redacted, at most 64 KiB), `reasoning_cut` |
| `execution.context.summarised` | Turns that no longer fit were summarised ([ADR-0043](adr/0043-summaries-of-long-conversations.md)) | `folded_messages`, `covers`, `summary_chars`, `input_tokens`, `output_tokens`, `cost_micros` (never the text) |
| `execution.budget.extended` | A sub-run took what its finished siblings left ([ADR-0058](adr/0058-adaptive-budget-shares.md)) | `tool_calls`, `tokens`, `cost_micros` |
| `execution.model.retrying` | A temporary model error | `attempt`, `delay_ms`, `error` |
| `execution.tool.requested` | The model asked for a tool | `call_id`, `tool`, `arguments` (redacted), `call_hash`, `source` (`builtin`, `memory`, `mcp:<server>`, `integration:<connection>`, `sandbox`) |
| `execution.tool.denied` | Refused (policy, person, or unknown tool) | `call_id`, `tool`, `reason`, `by` |
| `execution.tool.unattended` | A call ran without asking because of the worker's level (ADR-0039) | `call_id`, `tool`, `arguments`, `call_hash`, `level`, `reason`, `summary` |
| `execution.tool.suggested` | A worker at the Suggest level proposed a call instead of making it | `call_id`, `tool`, `arguments`, `reason`, `summary`, `by` |
| `execution.tool.started` | A tool run begins | `call_id`, `tool`, `attempt` |
| `execution.tool.completed` | It returned | `call_id`, `tool`, `duration_ms`, `output_bytes` |
| `execution.tool.failed` | Invalid arguments or the tool failed | `call_id`, `tool`, `error` |
| `execution.waiting_approval` | Suspended for a person | `approval_id`, `call_id`, `tool`, `arguments`, `call_hash`, `reason`, `person_only` (true: only a person may answer, as for `memory.remember`), `source`, `definition_hash` (the pinned definition of the tool), `summary` (a sentence about this call, from the tool), `outcome_unknown: true` after a crash |
| `execution.waiting_children` | Suspended for the agents it asked | `call_id`, `children` (ids), `tasks` |
| `execution.child.started` | A sub-run was created and started (one per task) | `child`, `agent`, `depth`, `task` (first 200 characters) |
| `execution.child.settled` | A sub-run finished and its result was handed back | `child`, `agent`, `state`, `steps`, `tool_calls`, `cost_micros`, `model`, `class`, `attempts`, `not_escalated` |
| `execution.child.escalated` | A delegated task failed in a way a stronger model can change and was started again on the next class (ADR-0098) | `child` (the new attempt), `from` (the one that failed), `agent`, `attempt`, `from_class`, `to_class`, `from_model`, `to_model`, `reason` |
| `execution.approval.granted` / `.denied` | A person answered, or (in a contained work) an agent above did | `approval_id`, `tool`, `decided_by` (`agent:<name>@<run>` for an agent above), `note` |
| `execution.tool.queued` | A call that would leave the computer was kept in the outbox of its work instead of run (ADR-0103) | `call_id`, `tool`, `call_hash`, `item` |
| `execution.result.rejected` | A validator rejected the answer | `validator`, `reason`, `attempt` |
| `execution.checkpoint` | A durability point before suspending | `step` |
| `execution.paused` | Stopped at a step boundary | `step` |
| `execution.recovered` | Put back in the queue after a restart | |
| `execution.completed` | Finished with a result | `result_chars`, `iterations`, `tool_calls`, `usage` |
| `execution.failed` | Finished with an error | `kind`, `message`, `limit`, `usage` |
| `execution.cancelled` | Stopped on request | `reason` |

The fields of the two child events, in short: `execution.child.settled` gives the `model` and `class` the child ran on, and `attempts` (1 when it
was not tried again). Its `not_escalated` is set only when a stronger model was the way out and could not be used: `tried_enough`, `at_the_top`,
`no_room` or `no_money`. In `execution.child.escalated`, `reason` is the failure kind that allowed the new attempt (`validation`, `tool` or
`limit_exceeded`). See [allocation](allocation.md#escalation).

Live text and live reasoning (what a model is writing, and thinking, while it is still at it) are **not events**: they are never stored and have no sequence number. It reaches a
screen through `ExecutionEngine::live()`, pieces may be dropped when a reader is slow, and the stored `execution.model.responded` is the record that replaces
whatever was drawn. Runs made by an agent record it in the execution (`agent`, `version`, `hash`) and in `execution.created`; evaluation runs carry the metadata
label `ranzip.eval`.

## Following an execution

```rust
let mut events = engine.subscribe(&tenant, id, 0).await?;   // stored events, then live ones
while let Some(event) = events.next().await { /* … */ }     // ends after completed, failed or cancelled
```

The stream replays what is stored after `after_seq`, then follows live, **without gaps or repeats**, even if the
subscriber falls behind: the in-process bus only wakes subscribers up, and what they emit always comes from the store.

From the terminal: `ranzip events <id> --follow`. In the desktop app, the timeline is this stream.

## Guarantees

- An event is written **in the same transaction** as the change it describes. A crash cannot leave a state change without
  its event.
- Events of one execution are in the order the changes were committed.
- Publishing happens after the commit and never fails the execution.
