# ADR-0063: Judging evaluations in batches

Status: accepted (Phase 13). Amends [ADR-0028](0028-evals.md).

## Context

Judged suites cost a judge call per case. Anthropic and OpenAI answer batches at half the price, minutes to hours later.

## Decision

- `ModelGateway` gained `batch_submit` and `batch_poll`, unsupported by default; Anthropic (Message Batches) and OpenAI (the Batch
  API over the Responses endpoint, uploading its input file) implement them, and the router sends a batch to the first provider a
  request would go to, with no fallback.
- Evaluations may batch the **judge's** work (`eval run --batch`, *Judge in a batch*). The cases themselves still run one by one:
  their answers are executions, with records, permissions and limits, and a batch has none of that. So the saving is on judging.
- The run stays `pending_batch`, with the batch ids and each judgement's judge stored in the run itself, so a restart loses
  nothing and no migration was needed. `eval collect <run>` (`--wait` asks less and less often) or *Check now* finishes it.
- Verdicts are matched to cases **by id only**; a missing, failed or unreadable verdict fails its case with the reason. The cost
  recorded is half the catalogue price.

## Security review

- The addresses of a batch's status and results are built from the provider's configured address and a checked id: the key is never
  sent to an address a response names (a test serves a hostile `results_url`).
- Results are bounded by the response size limit; a line that does not parse is skipped, and its case then has no verdict.
- The judge's input is wrapped and defused exactly as for a single call.
