# Workforce › Allocation

How Ranzip chooses a model for each piece of work, what that cost and how each model did, and the policy that sets the limits.

- Built from PageHeader, Segmented, Stat, Card, Table, Badge, Callout, Field, Switch, AutonomyDial (as a three-step choice) and Input. It is the fifth view of Workforce, after *Activity*.
- **Choosing models** is a card on the right. The switch turns allocation on or off (on by default). *Most a task may reach* is Economy, Standard or Advanced. *Advanced, a week* is a cap in dollars for all workers; empty means none. *Try again on a stronger model* turns escalation on, and *Steps up at most* is a number from 0 to 4. *Models by class* shows which model each class uses, or says it is chosen from what is set up; a person may type a model for a class. **Save** applies the changes; **Back to automatic** clears them. Nothing here changes a run a person started with a model of their choice.
- **Spend** is a table grouped by model, agent, team, project, work, activity or provider, over 1, 7 or 30 days. It shows calls, cost and the share that was right on the first try. A model with no price shows *not priced*, never zero.
- **How models did** is first-try success, how often a task had to step up and what a task cost, for each kind of work and difficulty. It says that no person judged the answers: it counts checks, not opinions. A row with fewer than five tasks is dimmed and says *too few to tell*.
- **Savings** is a Callout that names where a cheaper class did as well and says it is an estimate. It never changes anything by itself.
- **Empty.** *Nothing has been spent yet. Delegated and Work runs appear here as they happen.*
- Class badges: `accent` Advanced, `info` Standard, `muted` Economy. The class always has its word.
- Model names are `mono`; money is `tnum`.
