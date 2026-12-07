# ADR-0092: Work, done in rounds

Status: accepted (Phase 19). Related: [ADR-0090](0090-the-assistant-and-its-plans.md), [ADR-0093](0093-the-envelope-and-the-policy.md), [ADR-0094](0094-commands-and-the-isolated-copy.md).

## Context

A plan of the assistant is at most 60 steps in a conversation, and a run it starts is "start and forget": the result never came back, and
nothing followed a job across a closed window or a failed attempt. Real work (change a repository until its tests pass, research a question and
recommend) takes many model turns, several agents, questions to the person and sometimes a second try. A run that is suspended for days waiting
for an answer holds a lease, a budget and a context for nobody.

## Decision

- **Work is a record** (`ranzip_core::work::Work`, table `works`, migration 27): the goal and how to tell it was met, a kind (`software`,
  `research`, `automation`, `other`), the envelope a person approved ([ADR-0093](0093-the-envelope-and-the-policy.md)), the copy of the
  repository when there is one, **rounds**, activities (title, owner, state, dependencies; no cycles), the **decisions** that wait for a person,
  problems found, the deliverable and a journal (`work_events`, only added to, secrets redacted). Every change is a compare-and-set on the
  record's revision, so two programs cannot both move it.
- **A round is one run of a built-in coordinator.** Its instructions live in code (`ranzip-work/src/coordinator.rs`) and no file or message can
  change them. It gets the tools its envelope gives it plus four of its own, `work.progress`, `work.ask`, `work.deliver` and `work.lesson`, which
  are reserved: only a run that holds `execute work:round` sees them, and a tool re-checks the right and that the call comes from the round that
  is going. It splits the goal, delegates in parallel to the agents the envelope names, has one review another's work (the instructions require
  it for software), and hands over.
- **A question ends the round.** `work.ask` records a question bound to its hash and the round finishes; the next round starts with the answer.
  Nothing is suspended for days. Only a person answers, once, with the question's hash; an answer marked automatic is refused.
- **The next step is decided from the record alone** (`next_step`): a deliverable ends the work, an open question or a spent limit asks a person,
  three failed rounds or two that changed nothing ask a person, a failure that can be tried again waits (30 s, doubling to 10 minutes) and then
  begins another round. The round that follows a failure is told why.
- **Proof is read, never taken.** `work.deliver` carries a summary and the ids of the `exec.run` calls that prove it. The service reads each call
  from the record of the runs of that round: it must be a command that ran and ended by itself, with its exit code. Software is handed over only
  with a command that exited 0. The diff is worked out by the service from the copy, not told by an agent. What is handed over is also kept in the
  round's summary, because a deliverable belongs to the round that made it and a work that goes on starts from the record.
- **The service owns the clock.** A `WorkTicker` runs in the workflow host (the app, or `ranzip serve`) and reconciles every work; a command-line call
  reconciles its own work (`ranzip work continue --wait`). A round has a key (`work:<id>:round:<n>`), so the app and `ranzip serve` cannot both start it,
  and a round written before its run was made is started when the program comes back. Pausing, stopping, answering and widening name the states
  they expect, so a decision made a moment before never overrules a person's stop.
- **Limits come from what is left.** A round's limits (money, time, iterations) are computed from the envelope minus what rounds already spent;
  ending a round (a pause, a stop) still charges what it used, so a person's pause-resume loop cannot spend without limit. A spent limit puts the work in
  `waiting_you` with the reason; only a person widens the envelope.
- **Three faces on one service:** the assistant starts, continues, widens and stops work by plan steps and reads it with `works.list` and `works.get`;
  `ranzip work …` and MCP (`ranzip.works`, `ranzip.work_control`, `ranzip.answer_work`) read it and keep it going; the desktop has a Work screen. Starting
  work and widening an envelope are never offered to a tool, a client of MCP or a model: they are plan steps a person approves, with the envelope in front of them.
- **Lessons wait.** `work.lesson` proposes a lesson into long-term memory as a waiting item (`MemoryStore::propose_memory`), in the scope of the
  repository or everywhere. A waiting item is used nowhere; once a person approves it in Memory, later rounds on that repository are offered it with its age.
  At most 50 wait in one scope.

## Consequences

- Closing the app in the middle of work loses nothing: the record says where it was, and a round that was interrupted is reconciled when the program returns.
- A model can ask but never answer, widen or approve. What it writes into the record (a summary, a question, an activity) is shown as data on one line
  and is never written as if it were a section of the prompt of the next round.
- Work needs the coordinator's model: `Settings › Assistant` model, or `--model`. With none, a round cannot start and the work waits for a person.
- Known limits, tracked in issues: runs are kept by retention without knowing which work refers to them (a Running work whose run is gone is failed, not stuck);
  the evidence says a command exited 0, not that it covers the criteria; a round that spends a lot of disk is checked while it runs, not prevented.
