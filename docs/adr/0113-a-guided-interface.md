# 0113. A guided interface

Date: 2026-12-21. Status: accepted.

## Context

Every feature of 0.26 was reachable, but a person who had not built Ranzip got lost. Five entries led to the same work, settings were
typed as text (a model as `provider/model`, budgets and periods as numbers), and records such as ids and hashes were the main content of
screens. A first proposal that removed content to look simple was rejected: the redesign has to keep the richness of the product and
make it easier to act on.

## Decision

- The product keeps its look (the tokens, the icons, the kit) and evolves it. Buttons, segmented controls and the logo are flat.
- The sidebar starts with **New task**. **Activity** gathers the Inbox, Work and the list of runs as tabs. The mark and version sit at the
  foot of the sidebar; spend is shown where it can be read with its history, not in the shell.
- A setting is **chosen** where the choices are known (cards, presets, steppers, switches). Text is typed only where it is free: names,
  prompts, keys, addresses.
- A model is offered only from what the connected providers have. A label such as *Free* comes from the price; an unknown price is said to
  be unknown, never guessed.
- The design is shown to the person who asked before it is built, and each screen is specified in `design/` before the code changes.

## Consequences

Screens are redone one at a time: the shell, Settings, AI models, Integrations, Home and New task. The others keep their layout and take
the new shell and controls. Choosing from prices needs `list_models` to return them. No rule of the engine changes: approvals, grants and
limits stay in Rust.
