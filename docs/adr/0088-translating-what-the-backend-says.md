# ADR-0088: The interface translates the sentences the backend says

Status: accepted (Phase 17)

## Context

Phase 17 shows the app in other languages. Text the interface writes is in its catalogue (ADR-0040), and typed errors carry a code and
values. About a thousand other sentences are plain English written by the Rust side: validation of workflows, projects, providers and
skills, why a call waits for approval, what a call would do, why a run or a step failed. They reach the screen as they are.

Giving each of them a code in Rust ([#26](https://github.com/LuisPeixoto/ranzip/issues/26)) means changing hundreds of call sites,
the type of dozens of validators and many tests, and it would still leave the sentences already stored in records (a run's failure, an
approval's reason) in English.

## Decision

- **The sentences stay where they are, in English.** The command line, the model, the database and the logs are unchanged.
- **Their table is generated from the sources.** `tools/backend-sentences.mjs` reads the Rust files, finds the literals that build what a
  person reads (refusals, validation problems, errors, reasons, descriptions of a call) and writes `lib/i18n/backend.en.ts`, one entry
  per sentence with its values named. What the extractor cannot see is listed in `tools/backend-sentences-extra.json`, with the file
  that writes it. `--check` fails in CI when the table is stale, so a new sentence cannot ship without a translation.
- **The interface recognises a sentence where it shows it** (`said()` in `lib/i18n`), takes its values out and writes it again from the
  catalogue of the person's language. A value that is itself a sentence is said too. English is shown byte for byte as it came, and a
  text that matches nothing (what a library, the operating system, a server or a model wrote) is shown as it is.
- **A test fills every sentence in and recognises it again**, so a looser sentence can never shadow a stricter one.

## The catalogues the program ships

The MCP server catalogue, the ready-made agents, teams and workflows carry names, summaries and help in English data files. The same
tool puts those words in the table, and the interface localizes them as it reads them (`lib/localized.ts`). Something made from a
template in another language is named and described in it (`TemplateWords`); its instructions stay as the template writes them, since
its evaluation cases were written against those words and a model reads them in any language.

## Security review

- Translation changes only what is drawn. What an approval is bound to (the tool, the exact arguments and their hash), what is stored
  and what a model receives are the English values the backend made.
- The approval card still shows the exact arguments; the translated sentence is an explanation beside them.
- Values taken from a sentence are drawn as text, never as markup, and never choose which message is used: only the fixed words of
  a sentence do. A name or an argument chosen by a model can at worst make its own explanation read oddly.

## Consequences

- Records made before this version are translated too, and nothing needs a migration.
- Rewording a sentence in Rust changes its key: its translations go stale and the checks say so.
- Matching by words is less exact than a code. A sentence made only of values cannot be recognised, and two that differ only in the
  name of a value are one entry. Giving codes to errors remains worthwhile where a program, not a person, must tell them apart
  ([#26](https://github.com/LuisPeixoto/ranzip/issues/26) stays open for that).
