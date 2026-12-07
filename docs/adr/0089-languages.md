# ADR-0089: Languages

Status: accepted (Phase 17)

## Context

The catalogue and the formats were made ready for more languages (ADR-0040), and the backend's sentences are translated where they
are shown (ADR-0088). Phase 17 adds Português (Brasil), Español and 简体中文.

## Decision

- **Each language is one file per catalogue** (`messages.<code>.ts` and `backend.<code>.ts`), shipped in the app and typed so that a
  missing key does not compile. English is the source.
- **The system's language until a person chooses.** `pt*` is shown in Português (Brasil), `es*` in Español, Simplified Chinese in
  简体中文. Traditional Chinese is not answered with Simplified: the next language the system lists is tried, and English at the end.
- **The choice is in Settings › Appearance**, with each language written in its own name. It is kept in the window's storage, and
  choosing reloads the window. The engine runs in the program, not in the window, so runs carry on.
- **Plurals follow the language** (`Intl.PluralRules`), except that Portuguese counts nothing in the plural, as people write it.
- **Chinese uses the system's fonts** (PingFang SC, Microsoft YaHei, Noto Sans CJK SC), named at the end of the design system's
  font stacks. No Chinese font is shipped: it would add several megabytes, and a Linux system without one shows boxes, which the
  troubleshooting guide says how to fix. Chinese text is never slanted by the browser.
- **On macOS the menu bar is built in the language** (Windows and Linux show none), and a bundled app writes its own language
  preference, the one System Settings writes per app, so file dialogs and the menu of a text field follow the next time it opens. It
  only removes a preference Ranzip wrote, takes one of four fixed names, and does nothing outside an app bundle, so a development
  build never touches the installed app's preferences.
- **The pseudo-locale `en-XA`** stays a tool for tests and screenshots, never offered to a person.

## Consequences

- Adding a language is two catalogue files, a glossary, an entry in `LANGUAGE_NAMES` and one in `TRANSLATIONS`.
- The window holds every language it ships; a few hundred kilobytes each, read from disk.
- A command-line tool, the logs and what a model reads stay in English.
