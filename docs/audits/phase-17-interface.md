# Audit: the interface and its languages (Phase 17)

2026-12-04 · commits `78009a3` (v0.16.0) to `6d48f99` · audited by reading the catalogue and the screens' code, by lints made
stricter as findings showed where they were blind, and by running the app (debug build, throwaway data folder with agents, runs,
approvals, a project, workers, a workflow, memory and a watched folder) in the pseudo-locale at the smallest window (960×600),
the default (1280×820) and a large one (2240×1195), light and dark.

## Scope

Looked at: every screen of the app (runs, a run, new run, inbox, workflows and the editor, projects, board and timeline, agents,
chat, teams, workforce, providers, integrations and the catalogue, memory with the graph, documents, settings), the catalogue
and the formats, and what the backend says that reaches them.

Left out: the command line and what a model reads, which stay in English; the behaviour of the engine behind the screens, audited
in Phases 11 to 14.

## Findings

Every finding is an issue in the milestone [v0.17.0](https://github.com/LuisPeixoto/ranzip/milestone/6).

| # | Section | Finding | Severity | Issue | Fixed in |
|---|---|---|---|---|---|
| F1 | 11 | Classes, CSS selectors, media queries, key names and the brand marks were catalogue messages; translated, the arrow keys, the focus trap, the system theme and the buttons would stop working | High | [#148](https://github.com/LuisPeixoto/ranzip/issues/148) | `fix/catalogue-holds-only-text`, with a test that refuses code in the catalogue |
| F2 | 11 | Single words, plurals built with a suffix, sentences inside attributes (46 the lint did not read) and sentences made of pieces (65) stayed in the code; 94 messages had placeholders named `{value}` | High | [#111](https://github.com/LuisPeixoto/ranzip/issues/111) | `feat/text-catalogue-complete`: whole sentences with named values (`Rich` for marked parts); the lint is strict everywhere |
| F3 | 11 | Dates printed from UTC, token counts in a French locale, prices with a dot, week spend cut at ".00", a comma typed in a budget refused | Medium | [#149](https://github.com/LuisPeixoto/ranzip/issues/149) | `fix/values-in-the-persons-format`, with tests of how typed numbers are read |
| F4 | 11 | About a thousand sentences of the backend, and the shipped catalogues, would stay in English | High | [#150](https://github.com/LuisPeixoto/ranzip/issues/150) | `feat/translate-backend-sentences`, `feat/catalogue-text-by-id` ([ADR-0088](../adr/0088-translating-what-the-backend-says.md)); giving codes in Rust stays [#26](https://github.com/LuisPeixoto/ranzip/issues/26) |
| F5 | 11 | Seen in the pseudo-locale: run filters, "0 of 3 tasks", the project history and the owner's figures stayed English | Medium | [#151](https://github.com/LuisPeixoto/ranzip/issues/151) | `fix/labels-built-with-values`; the lint now sees labels built with values, plurals chosen by hand and words joined to values |
| F6 | 3 | The MCP catalogue showed "nothing matches" outside English: "every category" was compared with the word "All" | High | [#152](https://github.com/LuisPeixoto/ranzip/issues/152) | `fix/catalogue-filter-in-any-language`, with a test under the pseudo-locale |
| F7 | 4, 11 | At 960×600 the workflow canvas was a sliver, the agent header left no room for the chat, a waiting approval sat below the steps and page actions squeezed titles | Medium | [#153](https://github.com/LuisPeixoto/ranzip/issues/153) | `fix/small-window-layouts`: an icon palette that keeps its names for tooltips and screen readers, a shorter header in short windows, the approval first, actions that wrap |
| F8 | 4 | Model names broke across lines in the providers table | Low | [#154](https://github.com/LuisPeixoto/ranzip/issues/154) | `fix/small-window-layouts` |
| F9 | 4 | Names of the memory graph covered each other and shapes; run ages wrapped in longer languages | Low | [#155](https://github.com/LuisPeixoto/ranzip/issues/155) | `fix/captions-and-times`, with a test of which names are drawn |
| F10 | 4 | The space between a page header and its underline tabs (Settings, Memory) is about twice the design's | Low | [#156](https://github.com/LuisPeixoto/ranzip/issues/156) | The space: `fix/page-title-gap` (0.18.0, [audit](phase-18-assistant.md)). The control stays the kit's underline tabs where the design draws a segmented control, listed in the [known differences](../design-system.md#known-differences) |
| F11 | 2, 11 | Parts of the Phase 16 screens were never exercised by hand | — | [#145](https://github.com/LuisPeixoto/ranzip/issues/145) | open, see below |

## Checked, nothing found

- **States:** empty lists have their empty state with a way forward (workflows, inbox, documents); a run waiting for a person, a
  completed run and a server that is off show their state in words, not only in colour.
- **Dark theme:** the run with its approval, new run, the workflow editor and the catalogue read well.
- **Accessibility:** `svelte-check` reports no accessibility warning, the contrast of the tokens is tested, and the icon-only
  palette of narrow windows keeps each step's name for tooltips and screen readers.
- **Backend sentences in place:** the reason of an approval is shown in the language.

## Not verified

- No screen was read with a screen reader (VoiceOver), and nothing was operated with a mouse: the graph's dragging and pointing,
  Keep/Refuse/Undo on learned memories, the delete dialogs with every sentence, and choosing a picture
  ([#145](https://github.com/LuisPeixoto/ranzip/issues/145)).
- Loading and failure states were not provoked screen by screen.
- Only macOS was looked at by eye; Linux gets the layout checks of the end-to-end job, Windows only starts the app.
- Windows wider than 2240 points were not tried.
