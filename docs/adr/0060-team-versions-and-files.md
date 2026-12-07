# ADR-0060: Versions of teams, and the team file

Status: accepted (Phase 13). Amends [ADR-0031](0031-teams-and-the-handoff-format.md).

## Context

A team was a single editable record: a change could not be seen or undone, a run did not say which team it was made with, and a
team could not travel to another machine.

## Decision

- Every change of a team's content (name, description, look, lead, members) is a new **version**, kept whole in
  `team_versions` (migration 19); saving the same content makes none. Teams that were there before become version 1. Going back
  copies an old version into a new one. A run records the team and its version, as it records its agent's.
- A team is one file, `ranzip: team/1`, the front matter of an agent file with `lead` and `members` and nothing after it.
- Over a team that is already here, a file that adds a member or changes the lead is **refused until accepted**
  (`--accept-wider`, or *Accept and import*).

## Security review

- A team grants: its lead may ask its members. That is why an import that widens it asks, naming the lead and each new member.
- The file is read with the agent file's reader: bounded at 512 KB, unknown settings refused, agent names checked, and the team
  must pass the same checks as one made by hand (the members must be agents that exist and are not archived).
- A file cannot set grants: only names of agents, whose own access is theirs.
