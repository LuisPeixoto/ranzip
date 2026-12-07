# ADR-0071: Teams as workers

Status: accepted (Phase 14). Amends [ADR-0038](0038-workers-are-records-over-agents.md) and [ADR-0039](0039-autonomy-is-decided-by-the-policy.md).

## Context

A task or a workflow step given to a team counted in nobody's figures, and a team could not have a level or a budget of its own
([#132](https://github.com/LuisPeixoto/ranzip/issues/132)).

## Decision

- **A worker is a record over an agent or a team** (`kind`, absent for agents). Names stay unique among workers, so reports, leads and
  the store keys are unchanged.
- **A team run is held to the team's record** when the team is a worker, and otherwise to its lead's as before. Its *still asks* list is
  joined with the lead's, so hiring a team never drops a restriction put on its lead.
- **A team's tree is the team's**: every run under a team run counts for the team's spend, figures and activity, and not again for the
  members.
- A team cannot be a manager (its lead plans) and nobody reports to one; the other rules of the organisation (freedom, budget) apply.

## Security review

The team's level can be freer than its lead's: hiring it is a person's explicit choice, validated against whoever the team reports to.
The lead's standing refusals still apply (`a_hired_team_is_held_to_its_own_record_and_its_leads_standing_refusals_and_counts_its_whole_tree`).
