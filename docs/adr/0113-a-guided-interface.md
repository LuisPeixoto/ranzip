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

## A default spending limit

A new task in the app and an answer of the assistant may cost US$ 0.50 until the person chooses otherwise. *No limit* is one choice away,
and it is remembered. A model with no known price gets no default, because a run with a limit on it is refused before anything is sent.
The command line starts tasks as before: there a limit is what was asked for.

**Security review.** The default only lowers what a run may spend. It grants no tool, path or permission, and it cannot raise a limit: an
agent's own limit still wins when it is smaller. Tests cover the default, its removal, a chosen number and the model without a price.

## Starting a task from Home

Home has one box and a **Start** button, which starts a task without opening New task.

**Security review.** It grants what New task grants before the person touches anything: the built-in and memory tools, without the file
and git tools, and no connected server, database, host or folder. A call that changes something still waits for approval, and the
default spending limit applies. *Permissions* opens New task with what was typed, to grant more or less. Tests cover what is refused:
file and git tools, and tools of connected servers.
