# The evidence of the real-world phases

Phases 28 to 32 of the [roadmap](../roadmap.md) build a real system, Oficina, with Ranzip. This folder holds what shows that it happened: what
was done in Ranzip, what came out of it, and what went wrong.

## The rules

- **Every step has a pair of pictures** with the same number and name: Ranzip's screen in `phase-NN/ranzip/`, and the screen of the project
  being built in `phase-NN/oficina/`. Until there is a running system, the second one is the document or drawing that was generated.
- **The steps** are preparation, interview, requirements and screens, architecture, the build (each round), errors (the defect and its fix), a
  change that was asked for (before and after), proofs and review, delivery, real use (every screen, every role, on a computer and on a phone)
  and maintenance.
- **A journal entry for each step**, in `phase-NN/journal.md`, from [the template](journal-template.md): what was expected, what happened, the
  pair of pictures, the run id and the problem opened. A failure is written down before it is fixed.
- **Every round exports** the work report, the calls, the proofs and the usage, into `phase-NN/rounds/NN/`.
- **A throwaway `RANZIP_HOME`**, made-up data, and no key in any picture or file. Pictures are of the application's window only, never of the
  whole screen, and each is looked at before it is kept.
- **The result** is an illustrated document, from the first request to the system in use (`phase-NN/README.md`), and the audit of the phase in
  [`docs/audits/`](../audits).

## The layout

```text
docs/evidence/phase-28/
  README.md            the illustrated document
  journal.md           one entry per step
  ranzip/01-preparation.png
  oficina/01-preparation.png
  rounds/01/report.md  calls.txt  proofs.txt  usage.txt
```

## Exporting a round

With the application closed (it holds the data folder):

```bash
cargo build -p ranzip-cli
node tools/evidence-round.mjs "$RANZIP_HOME" <WORK-ID> docs/evidence/phase-28/rounds/01
```

The command writes the four files and then reads every text file of the phase looking for what looks like a key. It names the file and line,
never the key, and fails. It does not read pictures: looking at them is yours.

## The scripts

- [Phase 28](phase-28-script.md): the numbered steps. The run is in [`phase-28/`](phase-28/README.md).

A script can be rehearsed with a model that is not real: `node tools/e2e/fake-model.mjs SCRIPT.mjs PORT LOG` serves a script of answers over
the same protocol as any provider ([testing](../testing.md)). The rehearsal of phase 27 is in [`phase-27/`](phase-27/README.md).
