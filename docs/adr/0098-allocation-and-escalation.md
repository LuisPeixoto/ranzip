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
- Nothing a child can call asks for escalation: only the engine does, from a failure it classified itself, so a child cannot promote its own model.
- A failed attempt's text is data in the next attempt, bounded and quoted, never instructions, and goes through the same defusing as any other untrusted text.
- Escalation uses the parent's remaining money and the descendant cap; when the cap is reached the child stays failed and the record says "not escalated: cap".
- The policy that governs it is changed through a plan step that always asks the person, and over MCP it is read only.
- Tests cover the refusals: a disallowed model, a fallback that is not allowed, a failure kind that must not escalate, the cap, a budget that is spent, a profile that lies, and a restart in the middle.

## Consequences

- With allocation off, delegation behaves exactly as before. With it on (the default for delegations, work and the workforce), children may run on a model other than their agent's default, always within what was allowed.
- The weekly budget of a worker now also caps the runs it delegates.
