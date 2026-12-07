# Evaluations

An **evaluation** answers "did this change make the agent worse?". An agent has **cases**: something to ask and what the answer must
meet. A **run** tries every case on one version of the agent with one model, and keeps the results, so two runs can be compared case by
case. The design is in ADR [0028](adr/0028-evals.md).

![Evaluation results across runs](screenshots-0.5.0/agents-evals-light.png)

## A case

```json
{
  "name": "cites-its-sources",
  "prompt": "What is the boiling point of water at sea level? Give a source.",
  "tags": ["smoke"],
  "checks": [
    {"kind": "regex", "pattern": "(?i)100\\s*°?\\s*c"},
    {"kind": "contains", "text": "Sources", "ignore_case": true},
    {"kind": "max_tool_calls", "calls": 8}
  ],
  "judge": {"rubric": "The answer is correct and names its source.", "model": "default", "pass_score": 4}
}
```

`ranzip eval add AGENT cases.json` takes one case or a list (`-` reads standard input). The *Evals* tab has an editor.

| Check | Holds when |
|---|---|
| `contains`, `not_contains` (`ignore_case`) | The answer has, or lacks, the text |
| `regex` | The answer matches the expression |
| `json_schema` | The answer (structured, or the text read as JSON) satisfies the schema |
| `tool_used` (`pattern`, `min`), `tool_not_used` | A tool matching the pattern was (or was never) called, by the agent or by any agent it asked; a prefix ends in `*` |
| `max_steps`, `max_tool_calls`, `max_cost_usd` | The whole tree stayed within the limit. `max_cost_usd` fails on a model with no known price, which cannot be checked |
| `status` | The run ended in this state (`completed` unless you say otherwise) |
| `delegated` (`agent`, `min`) | The run asked this agent (or, without `agent`, any agent) at least `min` times ([orchestration](orchestration.md)) |

Evaluations refuse approvals across the **whole tree**: a sub-run that asks for a person fails the case like the lead would, and a case's `approve` patterns apply to sub-runs too.
A run that did not complete fails its case. Every failed check says why.

## The judge

A case may also have a **judge**: a model that reads your rubric and the answer and scores it from 1 to 5. The answer reaches the
judge as untrusted data and its reply must be strict JSON, so an answer cannot talk the judge into a pass; a reply that is not JSON
fails the case. The judge's cost is recorded. Deterministic checks are the base; use a judge for what rules cannot say.

## What a run of an evaluation may do

Evaluations run the **real agent**, so they are held back:

- `write` permissions are dropped unless the case sets `allow_writes`; `--offline` drops network access too.
- No conversation, no long-term memory and no agent memory, for the case's run and every run below it. The executions carry the label `ranzip.eval` and are **never recorded as past work**.
- An approval is **refused automatically** ("evaluations refuse approvals"), unless the case lists the tool in `approve` and it is not
  one that only a person may approve (`memory.remember` never is).
- At most two cases run at once, and a case has a time limit.

## Run and compare

```
ranzip eval run researcher                       # newest version, its default model
ranzip eval run researcher --version 2 --model anthropic/claude-opus-5-5 --model ollama/qwen3:8b --tag smoke
ranzip eval runs researcher                      # past runs
ranzip eval compare RUN_A RUN_B                  # FIXED / BROKE / same, with the change in steps, cost and score
```

`eval run` exits 1 when a case fails, and `compare` exits 1 when something broke, so both fit a script. In the app, the matrix shows
cases against the last five runs (each cell says Pass or Fail in words), a click opens the checks, the judge's reasons and the run, and
a line says how many cases the newest run fixed or broke compared with the one before.

An evaluation run can be deleted (the bin on its column in the app, `ranzip eval run-delete RUN --yes`). The runs its cases made
go with it and only what they cost stays. One whose cases are still going is cancelled first. One that waits for a batch can be
deleted too: its verdicts are then never collected, and the provider may still bill the batch.

## Making a good suite

Start small: three to five cases that would embarrass you if they failed, tagged `smoke`. Add a case when you find a mistake. Keep
checks about what matters (a fact, a format, a tool that must not be used), not exact wording, so a better answer does not fail.
Run the suite before and after you change instructions, skills or the model, and keep the run that was good.

## Graded by quality

A judge may grade several qualities apart, weighted, and compare with a good answer:

```json
"judge": {
  "rubric": "A correct, friendly answer.",
  "model": "anthropic/claude-haiku-5-5",
  "pass_score": 4,
  "criteria": [{"name": "accuracy", "weight": 3}, {"name": "tone", "weight": 1}],
  "reference": "Canberra is the capital of Australia (source: …)."
}
```

At most 8 criteria, weights 1 to 10; the case's score is their weighted average, and the judge must score every one. The reference
is shown to the judge as untrusted text, like the answer.

## Suites and regressions

A suite runs the cases of several agents at once:

```yaml
suite: release
agents:
  - researcher
  - agent: writer
    tags: [smoke]
```

`ranzip eval suite release.yaml` fails when a case fails. With `--write-baseline base.json` the results are kept; with
`--baseline base.json` it fails only for what got **worse**: a case that passed and now fails, a case that no longer runs, or the
average graded score falling by more than `--max-drop` (0.5). `--model script:answers.json` runs a scripted model, so a suite can
run in CI without any provider.

The starter agents' own suites run on simulated models in every CI build, on the three systems: a good answer passes every case,
a model that refuses fails the ones that ask for something, and one that reaches for a destructive tool is caught.

## Judging in a batch

With `eval run --batch` (the app: *Judge in a batch*), the cases run as always and the judge's work goes to the provider's batch,
at half the price. The run waits as `pending_batch`; `ranzip eval collect <run>` fetches the verdicts (`--wait` keeps asking, less
and less often), and so does *Check now* in the app. Anthropic and OpenAI answer batches; other judges are refused with a reason.
Closing Ranzip loses nothing: the run keeps the batch's id ([ADR-0063](adr/0063-judging-in-batches.md)).
