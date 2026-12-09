# ADR-0097: Ranks, model classes and structures

Status: accepted (Phase 21). Related: [ADR-0038](0038-workers-are-records-over-agents.md), [ADR-0039](0039-autonomy-is-decided-by-the-policy.md), [ADR-0071](0071-teams-as-workers.md), [ADR-0092](0092-work-and-its-rounds.md).

## Context

The organisation of Phase 9 is read when a run starts (autonomy, budget, time) and drawn on a screen. It does not say which responsibility an agent carries, which kind of model the
responsibility deserves, or how a piece of work is arranged. "Level" already means autonomy and agent permissions, "team" means a lead with members, and "capability" is the catalogue
of what the assistant can do, so new words are needed.

## Decision

- A **rank** says how much responsibility a worker carries: `strategic` (plans and decides), `specialist` (specialised work), `operational` (routine work). It is optional on a worker. When absent
  it is derived: a worker that others report to is strategic, any other is a specialist. A rank grants nothing: it never changes autonomy, permissions, budgets or who may be asked.
- A **model class** says how capable a model must be: `economy`, `standard`, `advanced`. A model's class comes from the catalogue's tier (1 and 2, 3, 4 and 5) and, for a model of unknown tier, is `standard`.
  A worker may carry a class and a preferred model, both optional and checked against the models its agent allows, when written and again when a model is chosen.
- A **structure** is the arrangement of members for one project or one piece of work: for each member the agent, its rank, who it reports to inside the structure, its class and a sentence on its responsibility.
  It is an optional field of the project and of the work, so no table is added. It is **never** part of the envelope, whose hash is unchanged. When none is given, Ranzip derives one from the
  organisation and from the agents of the envelope. A structure can only name agents the person already allows (the envelope's agents for work); it never hires, creates or widens.
- Nothing is mandatory. A person who sets no rank, class or structure gets a derived one, and the organisation of Phase 9 keeps working as it did.

## Consequences

- Workers written before 0.21 open as they were: the new fields default to absent. The `org/1` import and export formats read and write the new fields only when present.
- Rank and class are labels that the allocation of [ADR-0098](0098-allocation-and-escalation.md) reads. They are not a security boundary.
