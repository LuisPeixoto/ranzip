# ADR-0098: Allocation of models and escalation

Status: accepted (Phase 21). Related: [ADR-0010](0010-catalogue-and-routing.md), [ADR-0029](0029-delegation-and-waiting-for-children.md), [ADR-0030](0030-budgets-permissions-and-approvals-down-the-tree.md), [ADR-0058](0058-adaptive-budget-shares.md), [ADR-0079](0079-provider-settings-variants-and-policy.md), [ADR-0097](0097-ranks-classes-and-structures.md).

## Context

A child of a delegation used its agent's default model whatever the task was, so a routine lookup and a hard design used the same one, and a child that could not do its task failed, leaving
the parent to decide. The router already has tiers, prices and failover, but failover is for outages, not for capability.

## Decision

**Allocation.** `agents.delegate` tasks may say a `kind` (plan, research, code, review, write, operate, other), a `complexity` and a `risk` (low, medium, high) and the `activity` of a work they belong to.
They are enumerations and an id, never text. A pure function chooses a model class and then a model from, in order: the activity, the worker's model, the worker's class, the class of the worker's rank
(strategic: advanced for planning and hard work; specialist: standard; operational: economy); high complexity or risk raises it one class, low lowers it. The result is capped by the policy's highest
class, by the cap on advanced models for the week and by what fits the child's share of the cost. When the record shows a cheaper class succeeding at the first attempt on this kind of activity (at least
five recent samples and 90 %), the cheaper class is used; a model below 50 % is skipped; a small, deterministic share of choices tries a cheaper class so that it is measured. Every choice comes with typed
reasons, which are recorded on the child and shown. A run a person starts, and a model a person names, are never changed.

**The choice only narrows.** The chosen model must be one the child's agent allows and the run that asked it allows, and every model its route could fall back to must be allowed too (the check that
already exists for the agent's own model, applied to the chosen one). A model nobody may use is never returned, whatever the policy says.

**Escalation.** When a child fails and the failure is one that a stronger model can change (a rejected answer or a failed tool call that kept going wrong, or running out of steps or tool calls), the engine
creates a new child for the same task on the next class, once per step and at most as many times as the policy allows (two by default). Outages, internal errors, refusals, running out of money, tokens or time,
cancellations and denials never escalate. The new child is made by the same planner as any other, so its permissions, models and limits are narrowed again from the parent; it is never a copy of the failed one.
It receives the task, the context and, as quoted and bounded data that is told to be untrusted, the failed attempt's error and last answer. Its money is what the child was given minus what the attempt spent.
It is created under a key made from the parent, the call, the position and the attempt, so a restart adopts it instead of making another. The failed attempt's cost stays in the parent's total, and the reason is
recorded in an event.

## Security review

- A model that says a task is complex or risky can only raise its own class by one step, inside the caps above; it cannot widen models, permissions, autonomy, approvals or money. The fields are enumerations.
- Nothing a child can call asks for escalation: only the engine does, from a failure it classified itself. A child can still fail in a way that is a capability failure, so it can cause a retry; that is bounded by the tries the policy allows, the money, tokens and time the task has left, the descendant cap, and the lists, so the worst it can do is spend its own share on a stronger class. The labels that say a model was allocated, and on which class, are written only by the planner: an agent author's own labels of that kind are dropped when a run is prepared, and a failure with no known class is never escalated.
- A failed attempt's message is data in the next attempt: cut to 400 characters, with controls, separators, zero-width and direction marks and the invisible tag block removed, our own tags defused, and put in a block that says it is data. Only the message is quoted, not a partial answer.
- Escalation uses what the task has left. Money, tokens and time are shared by all attempts of a task (the next gets the share minus what the failed one used); steps and tool calls start again with each attempt, so a task may use up to one attempt's worth of them for each try the policy allows. When the descendant cap is reached, or nothing is left, or a new attempt cannot be made, the task stays failed and the record says why (`not_escalated`). The call is settled with what it has: it never waits for an attempt that was not made.
- The policy that governs it is changed through a plan step that always asks the person, and over MCP it is read only.
- Money is held when it cannot be shown to hold. A model with no known price never goes to a task with a limited share (its calls would be recorded as free, so no limit could stop them) and is never an advanced choice under a weekly cap. A task is given an advanced model under a cap only when its share is limited and the week's spend plus that share stays under the cap, so the cap is reserved at planning time rather than found out afterwards. A week of spend that cannot be read is taken as spent, and an organisation that cannot be read leaves the agent's own model.
- What is left open, on purpose: the siblings of one call each see the same recorded spend, so together they can overshoot the cap by at most the sum of their shares, which the parent's own budget bounds. The class a run is counted under comes from run metadata that a local caller sets, so the ledger is a record for the person running Ranzip, not a boundary against them. Allocation respects the agent's allowed list and the router's local-only setting, but with an open list (the default) a child may go to any connected provider; a person who needs a child to stay on one provider lists it in the agent's allowed models. The activity and kind a model states feed attribution and learning only, bounded to one class step and never for a risky task.
- What a plan may change about allocation always asks the person on its own step: the policy, and for a worker its rank, class or model, because a rank is read as a class for planning and hard tasks. A change of who a worker reports to also changes its derived rank; that step asks as before only for the autonomy and budget it touches, and the money it can raise is bounded by the caps above. The policy is changed under the workforce's lock, so a budget or a department changed at the same moment is not put back. A model is listed in one class only, so the class it is recorded and capped under does not depend on the order of the lists. A person who writes `class_models` decides which class a model counts as: that is a person's choice, shown in the step, not something a model can do. An arrangement a plan gives to a piece of work is never labelled as derived, and an empty one is the same as none.
- A spend report holds 500 lines at most; one at its limit says its total is a lower bound.
- Tests cover the refusals: a disallowed model, a fallback that is not allowed, a failure kind that must not escalate, the cap, a budget that is spent, a profile that lies, and a restart in the middle.

## Consequences

- With allocation off, delegation behaves exactly as before. With it on (the default for delegations, work and the workforce), children may run on a model other than their agent's default, always within what was allowed.
- The weekly budget of a worker now also caps the runs it delegates.
