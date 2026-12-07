# ADR-0057: Showing and keeping what a model thinks

Status: accepted (Phase 13). Builds on [ADR-0012](0012-native-turns-append-only.md).

## Context

Models that reason can spend a long time before the first word of an answer, and a person sees nothing. Providers give a readable
account of that thinking (a summary, or the text itself), which Ranzip received in part and threw away.

## Decision

- A `TextSink` takes reasoning apart from text (ignored unless a sink shows it), and a live event of its own carries it. Thinking
  counts as progress, so a long thought is not mistaken for a model that stopped answering.
- A response may carry its `reasoning`. The runtime records it in the payload of `execution.model.responded` and nowhere else: no
  new table and no migration, so it is redacted like every event and goes when retention compacts the run.
- It is cut at 64 KiB per call, with a mark that says so.
- Each adapter asks for the readable form only where that changes nothing else. For Anthropic this means only the models that
  think by themselves: sending `thinking` to the others would turn it on and change the price of a run.
- On by default; there is no setting. The thinking happens and is billed either way, and the record is local.

## Security review

- Reasoning is **model output, untrusted**. It is drawn as plain text, never as Markdown or HTML, so it cannot make links,
  images or markup.
- It is **redacted** with the same rules as every event before it is stored. The live pieces are not redacted, as the live text of
  the answer is not: they are shown to the person whose run it is and never written down.
- It is **never an input**: not in the transcript, so it is not replayed to any model, not in memory, past work or summaries, and
  not in a sub-run's result. A test checks that no later request carries it. The signed and encrypted turns that providers require
  back keep their own path, unchanged.
- It is not exported by OpenTelemetry, which carries no event payloads.
- Bounded: 64 KiB per call stored; the live channel drops pieces for a slow reader as it does for text.
