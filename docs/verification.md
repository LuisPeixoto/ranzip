# Verified quality

A green test suite is not proof that a system works. This guide describes how a work that builds a new system is held to what the person
approved: the team runs the system and uses it in a browser, every acceptance criterion has a proof, every approved screen exists in the
built system, and the code is reviewed by someone who did not write it. The decisions are in [ADR-0107](adr/0107-images-in-messages.md),
[ADR-0108](adr/0108-loopback-sandbox-and-browser.md), [ADR-0109](adr/0109-proof-at-hand-over.md) and
[ADR-0110](adr/0110-reviewer-is-not-the-author.md).

## What the team can do

| Tool | What it does |
|---|---|
| `app.start`, `app.logs`, `app.stop` | Start the system of the work in the sandbox, with one port of the loopback and nothing else of the network; read what it printed; stop it |
| `browser.open`, `browser.act`, `browser.look`, `browser.close` | Open a page in a browser that reaches nothing but that system, do what a person would (click, type, select, check, press), and look: the visible text, the controls, console errors, failed requests and a picture |
| `code.check` | Tell whether a script is well formed (shell, Python, JavaScript, Ruby, PHP, JSON, TOML) without running it |
| `image.view` | Look at an image of the copy: a screenshot, the logo the person attached |
| `work.prove`, `work.prove_screen` | Add the proofs below |
| `review.diff`, `review.verdict` | What a reviewer reads and decides |

The application and browser tools need `exec:browser` in the access the person approved, and work only where the sandbox can keep a program to
one port of the loopback (macOS today). Elsewhere they are not offered and the reason is said. A Chrome, Chromium or Edge must be installed;
`RANZIP_CHROME` names one.

## Images

A person can attach a PNG, JPEG, WebP or GIF (5 MB, 8 000 pixels a side at most) in the assistant, with `--attach` and in a work's sources; a
tool can return an image; an agent can `image.view` one. Models that can read images receive them; a model that cannot is told in words that an
image was there. Images are data, never instructions.

## The proofs

For a work built from approved requirements, each criterion of `docs/requirements.md` (`R1.1` …) needs a proof:

- a **command** that must exit 0 (the tests, a check). A program that succeeds whatever the system does, such as `echo` or `true`, is refused, and so is code written on the command line (`node -e`, `python -c`, `sh -c`): the check is a file of the work, so it is read in the diff;
- or a **walk**: Ranzip starts the system, opens a page, does the steps and looks for the words that must be there. A page that throws, logs an
  error, fails a request of its own, or is blank fails the walk. A 400, 401, 403, 409 or 422 that answers what a step did is the system refusing it (bad input, a wrong password, something not allowed, a conflict), which is right: it is said in the result and not held against it. A 404 or a 5xx is broken, so is a page that opens with any of these, and so is a 401, 403 or 409 in a walk that says no words to find.

Each approved screen (`docs/screens/*.html`) needs a **screen proof**: the built page and the approved screen are opened in the same browser,
and the built page has to hold every heading and at least 80 % of the controls of the approved one. Both pictures are kept. When the approved screen shows a state no address opens (the error a form shows, a confirmation), the proof says the steps that reach it, and they are done before the comparison.

Ranzip runs every proof itself and keeps the result; the coordinator cannot write one. A proof leaves nothing behind: the work is committed before it and the copy is put back after it, so data the system writes while it is tried never becomes part of the deliverable and no proof starts from what another left (what `.gitignore` names, such as installed dependencies, stays). The system itself, started for a proof or with `app.start`, runs in a throwaway copy of the files, and a hand-over that holds test data is refused: see [what a work hands over](work.md#what-a-work-hands-over). At hand-over all the proofs are run again on the tree
being handed over, and the hand-over is refused with the list when one fails, is missing, or was only proved on an older tree. Delivering the
branch checks once more that the proofs held on that commit.

A screen the comparison cannot settle (the approved drawing holds something the product must not have) is accepted the same way, by its file name; a page that is broken still stops the hand-over. A proof step that cannot be done fails the proof, but it does not make the page broken, so it does not undo an acceptance.

A criterion no machine can prove is **accepted by a person, by name** (the Review's *Accept*, or `ranzip work proofs <ID> --accept R3.2` at a
terminal). It is kept with who and when.

```bash
ranzip work proofs <ID>          # how each criterion and screen stands
ranzip work proofs <ID> --run    # run every proof again on the copy as it stands
```

## The review

A work whose approved envelope holds `review:code` is handed over only after an agent that **wrote none of it** has read the diff Ranzip prepared
(`review.diff`) and approved this tree (`review.verdict`). The author, any agent that ran a command in the copy, and the coordinator are refused.
Findings become problems the team must fix; a change after the review makes it stale. The assistant proposes a new system with two agents (one
builds, one reviews) and `review:code`.

## Limits

- The browser and the application run only where the sandbox can confine them to one port: macOS today.
- The screen comparison finds headings and controls by their words; it does not judge layout or colour. The pictures are there for a person.
- A reviewer that ran a command is treated as an author, since what a command wrote is not known.
- The proofs say that what was approved exists and works as walked; they do not replace a person trying the system.
- The free models of the Go catalogue cannot read images; they are told an image was there.

## Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| "No browser was found" | No Chrome, Chromium or Edge | Install one, or set `RANZIP_CHROME` to its file |
| The browser tools are not offered | The access lacks `exec:browser`, or this system cannot confine one port | Approve the work with the access; on Linux and Windows the tools wait for a confinement |
| A walk fails with "page threw" | An uncaught exception or `console.error` on the page | Fix the page; the detail says which |
| Hand-over says a proof held "on an older tree" | The copy changed after the proof | Run the proofs again (`work proofs --run`) or let the coordinator prove again |
| Hand-over says nobody reviewed it | No agent that wrote none of it gave a verdict on this tree | Have a reviewer read `review.diff` and give `review.verdict` |
