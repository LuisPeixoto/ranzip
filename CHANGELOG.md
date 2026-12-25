# Changelog

All notable changes are documented here. The format follows [Keep a Changelog](https://keepachangelog.com) and the
project follows [Semantic Versioning](https://semver.org).

## [Unreleased]

## [0.29.0] - 2026-12-24

A real system, Oficina, was built from the app with a real model, delivered, used in every role and maintained
([audit](docs/audits/phase-28-building-oficina.md), [the run](docs/evidence/phase-28/README.md)). What blocked the run is fixed here; the other
findings are [#202](https://github.com/LuisPeixoto/ranzip/issues/202) to [#210](https://github.com/LuisPeixoto/ranzip/issues/210).

### Fixed

- **Testing a provider no longer erases prices.** A provider that only lists model names (OpenCode Go and most OpenAI-compatible services) replaced what the catalogue knew, so a model lost its price and context window and a money limit could not hold.
- **An answer typed to a question of a work stays in the box.** The screen behind reads the work again every few seconds, and each
  read cleared what had been typed and the option chosen, so an answer in your own words could not be written.
- **A question with options no longer offers a box for your own words.** Only the offered options are accepted, so whatever was
  typed there was refused.
- A piece of work no longer commits the temporary file of a write that was interrupted (the app closed in the middle of it), and
  takes out one that an earlier round committed.

## [0.28.0] - 2026-12-23

Ready for the real test: what would have spoiled building a real system from the app is fixed
([audit](docs/audits/phase-27-ready-for-the-real-test.md)). A change during the build, real use of a delivered system and a maintenance
request were not rehearsed with the simulated model; the next phase runs them first.

For an upgrade: the database is copied before a migration changes it.

### Added

- **A copy of the database before it is upgraded** ([#147](https://github.com/LuisPeixoto/ranzip/issues/147)), with the way back in
  [persistence](docs/persistence.md) ([ADR-0115](docs/adr/0115-a-copy-before-an-upgrade.md)). The two newest copies are kept; see and delete them in **Settings › Your data** or on the command line. A
  copy still holds what you delete later.
- **Leave a reported problem as it is** from the review in the app, with a reason ([#189](https://github.com/LuisPeixoto/ranzip/issues/189)). The team
  cannot reopen or rewrite what a person decided.
- An end-to-end scenario takes a piece of work from the request to the delivery with a scripted model
  ([#175](https://github.com/LuisPeixoto/ranzip/issues/175)), and `docs/evidence/` holds the rules and the script of the real-world phases.

### Fixed

- **Test data is not delivered** ([#193](https://github.com/LuisPeixoto/ranzip/issues/193), [ADR-0114](docs/adr/0114-what-a-work-hands-over.md)). The running
  system and the page proofs use a throwaway copy, files that hold accounts, sessions or databases are held back until a person accepts them, and the delivered
  branch is rewritten by the platform, one commit per round, without the files that are not in its final version. An old version of a **code** file
  with an account written by hand stays in the history.
- **An agent that repeats a call with the same result** is warned and then the round ends with the reason ([runtime](docs/runtime.md)).
  Running the tests again after an edit does not count.
- **A model at its provider's limit is routed around** ([#187](https://github.com/LuisPeixoto/ranzip/issues/187)): it rests, longer each time, and a task tries
  another model of the same class before a higher one.
- **A round cut short is taken up** ([#177](https://github.com/LuisPeixoto/ranzip/issues/177)); in a contained work a command interrupted inside the copy no longer
  asks a person, and the commands that start a round say how it goes on.
- **No round is spent without a model** ([#190](https://github.com/LuisPeixoto/ranzip/issues/190)): the last round's model is used, or nothing starts and the reason
  is shown.
- **The default model can be chosen in the app**, under AI models. Without it a piece of work could not start with any provider but
  Anthropic unless `providers.toml` was edited by hand. The models a server on this computer says it has can be chosen too.
- A design that waits for **Start** is listed in the Inbox as waiting for your review, not as out of room.
- The delivery names the branch, not its commit.
- After **Start** the coordinator is told its round of the build; it counted the design rounds against the build's limit.
- The Work screen counts the rounds of the build against the build's limits (the suggested wider limit was refused), offers **Deliver** and
  **Continue** only when they can work, and gives confirmations and problems room to be read.

### Changed

- **Roadmap.** Six phases of real-world testing and stabilisation (27 to 32), up to a 1.0 release candidate, come before the Command Center and the Marketplace,
  which are now Phases 33 and 34, after 1.0 and with no version yet. The known gaps in the engineering guidelines no longer list what is already done.

## [0.27.0] - 2026-12-22

A guided interface: the app can be used without knowing its words ([ADR-0113](docs/adr/0113-a-guided-interface.md)). Workflows, projects,
teams, the workforce, integrations, memory and documents keep their layout for now.

### Changed

- **Home.** The app opens on a greeting and one box for your request. Someone who has just arrived finds ideas, ready-made agents and three
  steps to get ready; once there are tasks, what waits for you, the figures of the period, the recent tasks and the spend per day.
- **A top bar that says where you are.** Back and forward arrows, the screen or item on show, *Connect an AI* or the tasks running, a bell
  with what waits for you, a theme menu, and a search that finds every task and can start a new one. The window can be dragged by it.
- **Settings by subject.** General holds what most people change (theme with a picture of each, language, your data and the assistant);
  History, Other apps, Advanced, Permissions and About hold the rest, and a box finds a setting by name. How much the assistant may work is
  *Little*, *Normal* or *A lot*.
- **Settings you choose instead of typing.** Steps, cost, periods, ports and permission limits are lists, pills and steppers. Most choices
  save at once; the permissions ceiling and turning on the deletion of old runs still ask first.
- **AI models is now *Choose your AI*.** A card for each provider, three steps to connect it (keys page, paste, test) and what you will be
  able to use, with prices. The full list of models opens from there; accounts, backup routes, local servers, search by meaning, local models
  only and the catalogue are under *Advanced*.
- **Choose who answers in the chat.** The assistant has the choice of AI under the message box, and asks you to pick one there when none is
  chosen.
- **A default spending limit.** A new task in the app and an answer of the assistant may cost US$ 0.50 until you choose another value or *No
  limit*. A model with no known price gets no default limit, and the command line starts tasks as before.
- **Plain backgrounds and one focus outline.** The accent haze behind headers and empty states is gone, and fields no longer draw a second
  rectangle inside their border.
- **Servers at a glance.** A card shows the state, a switch, how many tools may be used and the one next step (sign in, choose tools, open or refresh).
  For a tool that only reads, *Ask first* or *Don't ask* is a visible choice, and a tool that changes things says it always asks. *Connections* is now
  *Services and accounts*.
- **New task in steps.** What to do, who does it, what it may use and the model with its limits are numbered; tools are switched by group (with *Read
  only* and *Recommended*), the model is a card, cost, time and steps are pills and steppers, the folder is chosen with the system dialog, and the
  summary says what will ask for approval next to the start button. *Start run* is now **Start task**.
- **Run titles without internal markers.** A run made from outside text no longer shows `<data source="…">` in its title; the stored prompt is unchanged.
- **A clearer shell** ([ADR-0113](docs/adr/0113-a-guided-interface.md)). *New run* is now **New task**; the Inbox, Work and the runs are tabs of **Activity**; *Providers* is **AI models**; the sidebar is grouped as Automate, AI team and Connect, with the mark and version at its foot instead of the spend box; buttons and the logo lost their shadows.
- **The READMEs present the product.** In all four languages: a hero, the journey, the approval card and a closing band drawn from the logo, the fonts and the sentences of the website, with a short motion that rests when reduced motion is asked for; the idea, how it works and control up front, the highlights in five groups, every screenshot by area, the downloads of the latest release, and all 23 crates in the layout. `node site/readme-art.mjs --check` verifies the pictures ([the website guide](docs/website.md#the-art-of-the-readme)).

### Added

- **A website at [ranzip.com](https://ranzip.com)**, published with GitHub Pages ([the guide](docs/website.md)): a landing page in English, Português (Brasil), Español and 简体中文, with the colours of the logo, a journey from a sentence to a delivered branch with screenshots of the real app, and a demonstration of an approval that computes a real fingerprint in the browser. The 39 guides are pages of the site, with a table of contents, search, a light reading theme and links that stay on the site; the guides stay in English on every language, with a notice ([#198](https://github.com/LuisPeixoto/ranzip/issues/198)).
- The build of the site is checked before it goes out: translations that lose a placeholder, broken links and anchors, titles and descriptions, the sitemap with real dates, the contrast of every colour pair, the social cards and the icons. CI runs it on every change, and the site is published again on every release.

## [0.26.0] - 2026-12-14

Phase 26: architects plan a new system before anyone programs. The roadmap's Command Center and Marketplace move to Phases 27 and 28.

For an upgrade: **the database schema goes from 31 to 32** (a task may mirror a task of a work; a program older than 0.26 refuses it).

**Know before you merge a work's branch:** what a team writes while it tries the system is committed with the work unless the repository ignores it,
and a team may commit sample data or test accounts so that a screen finds what its drawing shows. The team is told not to; nothing enforces it
yet. Look for data files in the branch.

### Added

- **An architecture stage** ([ADR-0111](docs/adr/0111-architects-and-plan-before-code.md)): a chief architect, and product, data, backend, frontend and security architects as the size of the system asks, close the API and the data model and split the build into small tasks with an owner, what each waits for and how to know it is done. Six ready-made agents.
- The review shows the plan in plain words: who does what, what each may reach, size and expected cost, assumptions and decisions. `work revise --plan` changes only the plan.
- The build follows the plan: a task is delegated only to its owner once what it waits for is done; a task too big for one run is split. Only
  the tasks build it: the coordinator changes only `docs/`, a task is done only after its owner wrote it, and nothing is handed over with a task
  left.
- **The tasks of a plan are tasks of a project**, moved by the work ([ADR-0112](docs/adr/0112-project-link-and-replanning.md)).
- **Change what is being built**: `work replan`, `work replan-approve`, `work replan-drop`, the Plan card and an assistant step. Only the tasks a change touches wait, and you approve what changes.
- `ranzip work plan`, the tasks of a work over MCP (read only), and [Architects and the plan](docs/planning.md), a guide.

### Changed

- The stages before a build have 14 rounds and 180 minutes.
- The `software-engineer` starter may take 40 steps, 80 tool calls and 15 minutes in a run.

### Fixed

- A work no longer stops saying that two rounds changed nothing when they did: a round whose changes a proof had already
  committed counts as one that worked.
- A work changed after it was delivered can be delivered again: the branch it put in your repository is moved forward, only
  while it is still what was delivered and you do not have it checked out.
- An agent a piece of work delegates to waits for one model call as long as the work does, not the 60 seconds of a run alone:
  a slow model no longer ends it early.
- A work whose system keeps data in its own folder can be handed over: what a proof writes is thrown away, so it no longer changes the commit that was reviewed.
- A screen a person accepted by name no longer holds the hand-over because a step of its old proof cannot be done.
- A screen or walk proof no longer fails because the system answered a step with 401, 403 or 409: a wrong password, a refused page or a conflict is the system doing its job.
- The steps of a plan that start or change work no longer need more stack than the desktop app's threads have in a debug build.
- The work screen says why a piece of work waits now, instead of the failure of an older round, and says it once before the build.
- The names of the steps of a flow are no longer cut in a narrow column: there the current step is named under the numbers.
- `workspace.search` looks in one file when its path names one, instead of refusing it.
- A screen index that names files other than `.html` pages is told so, and where the screens are linked, instead of only that no requirement has a screen.
- A plan under review no longer shows tasks as done because of the notes the coordinator kept during the design.

## [0.25.0] - 2026-12-13

Phase 25: what a team builds is run and checked before it is handed over. The roadmap's Command Center and Marketplace move to Phases 26 and 27.

For an upgrade: **the database schema goes from 30 to 31** (a table of images; a program older than 0.25 refuses it).

### Added

- **Images in messages** ([ADR-0107](docs/adr/0107-images-in-messages.md)): agents receive screenshots, logos and the person's pictures, for the models that read images; the others are told an image was there. `image.view`, pictures attached in the assistant, with `--attach` and in `docs/sources/`.
- **The system runs, and a browser uses it, inside the work** ([ADR-0108](docs/adr/0108-loopback-sandbox-and-browser.md), with its security review): `app.start`, `browser.open`, `browser.act`, `browser.look`. One port of the loopback is open, nothing else of the network; a dead proxy, resolver rules and a request guard keep the browser to the application. macOS for now; needs `exec:browser`.
- **Proof at hand-over** ([ADR-0109](docs/adr/0109-proof-at-hand-over.md)): every acceptance criterion needs a proof that held, every approved screen is compared with the built one, and a broken interface (an exception, a console error, a failed request, a blank page) stops the hand-over and the delivery. A person can accept a criterion by name. `work.prove`, `work.prove_screen`, `ranzip work proofs`, a **Proof** section in the Review.
- **The reviewer is never the author** ([ADR-0110](docs/adr/0110-reviewer-is-not-the-author.md)): `review:code`, `review.diff` (the diff, prepared by Ranzip) and `review.verdict`; a hand-over needs an approving review of its tree by an agent that wrote none of it. The assistant proposes a builder and a reviewer.
- `code.check` tells whether a script is well formed without running it.
- [Verified quality](docs/verification.md), a guide.

### Changed

- A `command` proof that cannot fail (`echo`, `true` …) or that is code written on the command line (`node -e`, `sh -c` …) is refused. Delivering the branch checks that the proofs held on the commit being delivered.

### Fixed

- What a person reported (`work problem`) can no longer be set aside or made less serious by the team; only the person leaves it as it is (`work problem --set-aside N`).
- A person can accept an approved screen by its file name when the comparison cannot settle it; a broken page still stops the hand-over. The team and the reviewer are told not to make the product show things only so that a check passes.
- A 400 or 422 that answers what a proof typed or clicked no longer counts as a broken interface.
- A screen proof can do steps before comparing, so an approved screen that shows an error or a confirmation can be found in the built system.
- The organisation of a work no longer stretches the whole window, which let the keyboard scroll the app out of view.
- The Review no longer goes blank when a review found nothing, and a screen a person accepted counts as holding, on the screen and in `work proofs`.
- A screen index written as a list is now answered with the table it has to be, with an example, instead of "R1 is not in the index" with R1 in plain sight.

## [0.24.0] - 2026-12-13

Phase 24: a new system goes through requirements and screens before any code, and the person approves the build once, on what they reviewed. The roadmap's Command Center and Marketplace move to Phases 25 and 26.

For an upgrade: **the database schema goes from 29 to 30** (records only: a work may be in a stage before its build; the program refuses to run on it before 0.24). A work written before reads as building and behaves as it did.

### Added

- **Requirements and screens first** ([guide](docs/requirements-and-screens.md), [ADR-0105](docs/adr/0105-requirements-and-screens-before-code.md)): asking for a new system starts an interview (at most three questions a message, until the users, roles, data, rules and what is left out are clear), then a `design_work` step that confirms the summary. The team writes `docs/requirements.md` with numbered acceptance criteria, `docs/plan.md`, and HTML screens with an index that links every requirement to its screens; Ranzip checks them itself.
- **Stages enforced by the platform:** requirements, screens, awaiting approval, building. Before the build a work reads, writes only under `docs/`, runs no command, reaches no host, hands nothing over, and has a cost limit of its own (`design.max_cost`, US$ 1.00 by default). A system with no interface skips the screens.
- **One approval, bound to the content:** **Start the build** on the review (or `ranzip work start <ID> --hash <HASH>` at a terminal) approves the proposed build envelope with the exact files shown; a changed file makes Start refuse. Only a person starts a build. Changes are asked for by talking (`work revise`, *Ask for this change*, or a `revise_work` step), and a new review follows.
- **A review screen in the app** with the stages, the requirements, the screens and their index, the plan and the cost, and an **isolated preview** of the screens ([ADR-0106](docs/adr/0106-an-isolated-preview-of-the-screens.md)): no script, no network, no access to the app.
- **Two ready-made agents:** the *requirements analyst* and the *UX designer*, added by themselves when a new system needs them (nineteen ready-made agents in all).
- **Attach** in the assistant's message box, and files attached in the conversation copied to `docs/sources/` of the work. A new project can be made in a new or empty folder (`git init`, no hooks).
- `ranzip work review|start|revise`; `ranzip settings set design.max_cost`; the coordinator's `work.stage_done`; MCP `ranzip.works` shows the stage and the review hash.

### Changed

- The assistant says whether it took a request as a new system or as a small change; a `start_work` for software in a folder with nothing committed is refused unless the step says it is a small change (`skip_design`).
- The assistant's evaluation checks now take the list of operations from its catalogue.
- A question that goes on in a conversation reads the files attached earlier in it (the newest copy of each name), within the same limits as files attached now.
- A plan step whose fields cannot be read is refused with the example of that operation, so a model knows what to write; a missing agent that is ready-made is named as one to add with `agent_from_template`. The ready-made agents a `design_work` build names are installed with the step.
- `ranzip work show` says *none (no exec access)* for an envelope that runs no command, and the live view of a run shows why a call was refused before it ran.

### Fixed

- A software work whose envelope ran no command could do its job and never be handed over, since software is handed over only with a
  check that passed. Such a work is now refused when it is proposed and when it is made, with the way out (give it `exec:workspace`, or
  make its kind `other`).
- The stepper of the app said *(done)* and *(current)* in English to a screen reader whatever the language.

## [0.23.0] - 2026-12-12

Phase 23: a work is approved once and runs without asking; what would leave the computer waits for you. The roadmap's Command Center and Marketplace move to Phases 24 and 25.

For an upgrade: **the database schema goes from 28 to 29** (the outbox table; the program refuses to run on it before 0.23, and opening a schema-28 database upgrades it in one step). A work written before keeps the mode it has; plans the assistant writes from now on are `contained`. On Windows nothing changes: commands still ask, until [ADR-0104](docs/adr/0104-isolating-commands-on-windows.md) is built.

### Added

- **The `contained` permission mode** ([ADR-0103](docs/adr/0103-permissions-without-interruption.md)): any command runs inside the copy and the operating system's sandbox with the network off, with no question, where the confinement is seen to work (tried once per process); a call the envelope does not allow is refused with what to do instead.
- **A ceiling** you set once (`Allowance`, Settings › Permissions, `ranzip allowance show|set`): the most money, time, rounds, agents and disk, the access, the hosts and the kinds of send that a work may ask for. A plan past it is refused; the first plan proposes one and approving it saves it.
- **A crew** on the envelope: the assistant sets what each agent may use, up to the envelope. **`access.request`**: an agent that lacks an access asks, and the nearest agent above that holds it gives it at once, by rule, on the record (`decided_by: agent:<name>@<run>`).
- **An outbox**: pushes, pull requests, messages, calls to a web address and other things that leave the computer are kept exactly as asked and never run by an agent; `ranzip work outbox list|send|discard|doubt`, the new event `execution.tool.queued` and the `outbox` table. Only a person sends, each item once, bound to the hash of the call.
- **A check before starting** (the ceiling, the coordinator's model, the programs, the size of the repository, the tools the outbox names, the remotes a push goes to), in one list; and `limits` (steps, tool calls) on the tasks `agents.delegate` gives out.
- **Every refusal says what the agent can do instead**, and who refused.
- **The end of a work in the app**: a Review section with what changed, the problems, what agents above decided and what waits; **Deliver** takes the branch and sends what you chose; **Undo delivery** (and `ranzip work undo`) removes the branch again while it is what was delivered.
- [ADR-0103](docs/adr/0103-permissions-without-interruption.md) with its security review, and [ADR-0104](docs/adr/0104-isolating-commands-on-windows.md), the proposal for isolating commands on Windows.

### Changed

- A plan from the assistant is approved once: a `contained` `start_work` no longer asks a second time. `extend_work` and the other modes still ask.
- README and SECURITY say what a work now promises, and what it still does not.

### Known limits

Windows still asks before commands. Dependencies are not fetched once at the start yet (`exec.install` for a listed registry, or a problem). The only restore point is the undo of a delivery; changes made directly in a folder that is not a Ranzip copy are not journaled. The MCP server does not list the outbox. This phase was proved with scripted models, real tools and the real sandbox (a whole task runs after one approval with no question), and then with **one real run** on free models (`docs/audits/phase-23-permissions.md`): the first attempt stopped with one question because the coordinator was told every command asks the person, which is fixed; the second ran with no question, two superior approvals and two items waiting in the outbox. It did not exercise a priced model, a release of the items, Linux or Windows, and the screens were type-checked, tested and built but not looked at on a display. See [the guidelines' known gaps](docs/engineering-guidelines.md#known-gaps).

## [0.22.0] - 2026-12-11

Phase 22: Ranzip was put to one real test, a whole piece of software built from a request with real models and no simulated step (SupportHub, a help desk; the run, its cost and what it found are in [the audit](docs/audits/phase-22-supporthub.md)), and was fixed where the flow stopped.

For an upgrade: **the database schema does not change** (it stays at 28). A piece of work whose envelope was written before the permission modes has no mode and is read as `automatic`, the new default; say `ranzip work mode <ID> manual` to keep every call for a person.

### Added

- Permission modes of a work ([ADR-0102](docs/adr/0102-permission-modes-of-a-work.md)): `manual` (a person decides every call the envelope does not allow), `automatic` (the default: the coordinator at the top decides, approving only what stays inside the copy of the repository, and hands a person the rest) and `bypass` (nobody is asked; every agent of the work may use all the envelope grants). Chosen with the envelope, changed with `ranzip work mode`; the mode is part of what the person approves. The coordinator's decisions and their cost are kept with the work.
- **Autonomous engineering** ([the guide](docs/autonomous-engineering.md)): how to ask for a whole piece of software, what a run costs and what it cannot do yet, and [the audit](docs/audits/phase-22-supporthub.md) of the first real run (SupportHub, ten rounds, $7.92, 2,976 model calls, 60 problems) with [the report of the run](docs/audits/phase-22-supporthub-report.md) made by `ranzip work report`.
- `ranzip work problem`: report a problem found from outside a work (a person, or a check run in a real browser). It starts open and the next round has to fix it and prove it; before, a finished work could not be told about a defect.
- `ranzip work calls <ID> [--failed]`: the history of the calls a work made to models, with retries and failures, read from the events of its runs.
- `ranzip work report <ID> [--out FILE]`: the report of a piece of work in Markdown, made only from records (goal, organisation, rounds, problems, proof, cost by agent, model and provider, tries and escalations, journal).
- **Problems with a life** ([ADR-0101](docs/adr/0101-problems-with-a-life.md)): the coordinator of a work records problems with `work.problem`, each with a severity, an owner, a cause, a fix and a
  status. A problem is verified only by a command of the round that ran after the fix and exited 0, read from the record of the run. `ranzip work show`, the assistant and MCP show them.
- **`exec.install`** ([ADR-0100](docs/adr/0100-installing-packages-inside-the-envelope.md)): adds npm packages of the public registry to a project and installs them, with no install scripts. A piece of work whose
  envelope holds `exec:install:npm` runs it without asking at every call, so a new project can get its dependencies; the packages are checked as plain names and versions, and everything that points elsewhere asks a person.
  `exec.fetch` is unchanged and still always asks.

### Fixed

- A work that had recorded 100 problems dropped the oldest one to make room, even an open critical one, which took it out of the check that stops a hand-over. A closed problem goes first, then an open low one, then an open medium one; a critical or high problem that is still open is never dropped, and with only those left the new problem is refused.
- The check that stops a hand-over while a critical or high problem stands was made on one read and not again when the hand-over was written, and a problem recorded after it (by the coordinator in the same round, or by a person while it ran) still let the work end as done. It is checked again on the fresh read that is written, and a work with a deliverable and such a problem goes on to another round instead of finishing.
- In automatic mode a model that could not be reached while the coordinator decided an approval (a rate limit, an outage) made the call be refused for good, because a failed run was read as an empty answer. It is now asked again, with its own key each time, and after three tries the call goes to a person; it is refused only for an answer that arrived and could not be read. Judging also stops when the work is no longer running that round.
- `exec.install` read only the `.npmrc` of the folder it was called in. npm takes the settings and the dependencies of the project's own folder, so a `.npmrc` at the root of the repository, or a dependency in `package.json` or a lock file that points to an address, a git repository or a path, went unseen and was fetched with the network on and no person asked. The call now checks every folder up to the workspace root, the dependencies of `package.json` and the addresses of the lock file, and refuses what is not the public registry.
- A work can no longer be handed over (`work.deliver`) while a critical or high problem is open, being looked at, or fixed without proof: the call is refused with the list, and the coordinator must prove each fix with a command that ran after it, or leave it as it is on purpose with the reason (`wont_fix`). The first SupportHub run ended "done" with a high problem open and its final audit blocked.
- An agent a work delegates to no longer gets only the steps its coordinator had left: a coordinator that delegated late (at step 180 of 200) gave a reviewer or a fixer 20 steps, and the task died half done. Inside a work every member gets at least 120 steps; the money share, the time, the tool calls and the 32 descendants of the work still bound it.
- The class an allocation policy sets for each rank is now used when neither the agent nor the run that delegates names a list of models. Two lists that both meant "any model" were taken as sharing none, so allocation gave up and every agent of a work ran on the default model (the strongest), whatever its rank.
- An agent given `read:PATTERN` or `write:PATTERN` can now use the file tools on those files. Before, the entry granted the files but not the `workspace.*` tools, so agents a plan made with `read:*` and `write:*` could not read or change a single file and the coordinator did all the work.
- A work no longer stops for a person on every call its envelope does not name: that is now decided by its permission mode (see Added).
- A round of a long build is told what the last three rounds decided in full (4,000 characters each, from 1,200) and the older ones in short, and the coordinator is told to keep what later rounds must know in `docs/` of the repository, because the shared notebook lasts one round.
- The assistant may work 30 minutes on one answer instead of 10. A plan of dozens of steps, written by a slow model and sent back by the checks, did not fit in ten.
- A delegated task whose model is gone, or that the provider kept limiting or failing through every retry, is tried again on the next class like a task a
  stronger model could do better (`Failure.unavailable`, ADR-0098). Before, a rate-limited free model ended the activity. A wrong key, a refusal and an invalid request still stop it.
- A piece of work can start in a repository with no commit yet. The copy begins with an empty commit of its own and the branch is delivered as usual; before, a new
  project had to be given a first commit by hand.
- `ranzip work continue --wait` no longer waits for ever when a round is waiting for an approval. It says who asked for what and how to answer, and exits 3, which
  also frees the data folder that `ranzip approve` needs. `WorkService::pending_approvals` gives the same list to other programs.
- A provider that needs a key and has none no longer offers its models to allocation. Before, a task whose class the policy did not list could be given a
  built-in cloud model with no key and fail with an authentication error. A person who names such a model still gets that error, which says what is missing.

## [0.21.0] - 2026-12-09

Phase 21: a hierarchical workforce and intelligent model allocation. Workers have a rank, delegated work gets the class of model it needs, a task that
fails for want of capability is tried again on a stronger model, and what each model costs and how well it does is kept and reported.

For an upgrade: **the database moves to schema 28** (two new tables, `model_usage` and `assignments`) the first time 0.21.0 opens a data folder, and
0.20.0 and older refuse it afterwards. Nothing already there changes; the figures of runs that already exist are filled in from their events and are
marked approximate.

### Added

- **Ranks, classes and structures** ([ADR-0097](docs/adr/0097-ranks-classes-and-structures.md)): a worker may carry a rank (Strategic, Specialist or
  Operational), a class of model (Economy, Standard or Advanced) and a preferred model. A piece of work has a structure of its agents. Nothing is required; a
  missing rank is derived from who reports to the worker.
- **Model allocation** ([ADR-0098](docs/adr/0098-allocation-and-escalation.md), [the guide](docs/allocation.md)): an agent that delegates says what kind of task it is, how complex and how risky, and
  Ranzip chooses the cheapest class that is enough, within what the agent, the run above it and the policy allow. Each choice records why. It applies to
  delegated tasks, to the rounds of a piece of work and to the runs the workforce starts for a worker. A run you start with a model keeps that model.
- **Escalation**: a delegated task that fails for want of capability (an answer its check keeps rejecting, a tool that keeps failing, or running out of steps or
  tool calls) is tried again once on the next class, up to two times by default. Outages, refusals, limits of cost, tokens or time, and cancels do not escalate.
  The event `execution.child.escalated` records it, and `execution.child.settled` now carries the model, class, attempts and why a task was not tried again.
- **Usage ledger** ([ADR-0099](docs/adr/0099-the-usage-ledger-and-quality.md)): every model response is recorded with the model that answered. `ranzip usage`
  reports spend by agent, team, project, work, activity, model or provider over a day, a week or a month; `ranzip usage quality`, `savings` and `estimate` show how each
  model did on each kind of task, where a cheaper class did as well, and what a kind of task costs.
- **The policy** of allocation is set with `ranzip org policy`, in the Allocation tab of Workforce, or by the assistant in a plan step that asks you first.
- **Work organisation**: `ranzip work show` prints the arrangement of the agents of a piece of work. Its coordinator may rearrange the envelope's agents (ranks, who
  reports to whom, lower a class), and every change is written to the journal. The Work screen has an Organisation card.
- **Command line**: `ranzip worker hire` and `ranzip worker edit` take `--rank`, `--class` and `--model`; `ranzip org policy` and `ranzip usage` are new.
- **Assistant**: `set_allocation_policy`; `edit_worker` takes `rank`, `class` and `model`; `start_work` takes a `structure`; the reads `workers.list`, `org.structure`
  and `usage.report`.
- **MCP**: `ranzip.usage`, read only, offered with `--allow-runs --allow-read-runs`.
- **Desktop**: Workforce › Allocation (the policy, usage by a period and grouping, how models did, savings); rank and class badges on the org chart and the worker's
  page; the rank, class and preferred model of a worker are editable there; the plan card of a policy change. Translated into Português (Brasil), Español and 简体中文.

### Changed

- **A worker's weekly budget now also caps the runs it delegates.** A run the workforce starts is held to what is left of the week (or to what was asked, when
  that is less), and what it delegates shares that limit. Their spend is counted once, as before.
- **Delegated tasks may run on a model other than their agent's own**, always one the agent and the run above it allow. Turn it off with `ranzip org policy --off`
  to get the agent's own model back.
- **Database schema 28** is forward-only: a program older than 0.21 refuses a database made by 0.21, because it would delete a run and leave its figures behind.

### Security

- **Allocation and escalation are reviewed in [ADR-0098](docs/adr/0098-allocation-and-escalation.md)**: a model's own statement of a task's kind, complexity and risk
  can raise its class by one step, within the caps, and nothing more; the labels that record an allocation are written by the planner only, and an agent's
  own labels of that kind are dropped; a failed attempt's message reaches the next attempt as quoted data, cut and stripped of control characters; the cap on
  advanced models is reserved when a task is planned; and a worker's preferred model must be one its agent allows.
- **The usage ledger keeps numbers and ids only**, checked as they come in, and erasing a run keeps its numbers and removes what says what it was part of.

## [0.20.0] - 2026-12-07

Phase 20: Ranzip. A new name, a new logo and colours, and screens that use the whole window.

### Changed (breaking)

- **The product is now Ranzip** ([ADR-0096](docs/adr/0096-the-product-is-called-ranzip.md)). The command is `ranzip`, the environment variables start `RANZIP_`, the MCP tools are `ranzip.*`, the webhook headers are `X-Ranzip-*`,
  files you export carry the `ranzip:` key, and the desktop app is a new application (`dev.ranzip.app`) that installs beside the earlier one.
- **Nothing written under the earlier name is read:** no data folder, keychain entry, environment variable or exported file. You start with an empty data folder and add your keys again.

If you used an earlier version, do these four things:

1. **Rename your ignore files to `.ranzipignore` before you add a folder to knowledge.** An ignore file under the earlier name is not read, so what it excluded would be indexed.
2. **Archive or delete the earlier data folder, and uninstall the earlier app.** Ranzip's sandbox protects only its own data folder, and the earlier app does not protect Ranzip's.
3. **Delete the keychain entries under the earlier name**, and revoke the sign-ins you no longer use. They are left as they were.
4. **Update scripts, MCP client configurations and webhook receivers** that use the earlier variables, tool names or headers. A script that still sets the earlier variable for the data folder now uses the default one.

### Added

- **The organisation chart takes the room it is given** and can be zoomed from 50% to 200%, with a button to fit it again.

### Changed

- **A new logo and colours.** The mark is a flame, the accent comes from its background, and the dark theme is a lighter grey. The app icon, the toolbar, the documentation and the design system show them.
- **Screens use their window.** No screen is a narrow column in the middle any more: lists add columns as the window widens, empty screens fill their area, forms take two columns, and Settings has a section menu in wide windows.
- **Teams:** *Import* and *New team* moved to the header, and with no team yet the ready-made ones are shown in the middle of the screen.

### Security

- **A sandboxed local server could read credentials through a wide folder, on Linux and in containers.** Giving it a folder that held your keys or Ranzip's data, such as your home, opened them to it, against what the guide said
  (versions 0.12.0 to 0.19.0 under the earlier name). Such a server no longer starts: give it a narrower folder ([ADR-0050](docs/adr/0050-sandbox-of-local-mcp-servers.md)).
- **On macOS too, when a credential folder is a link** (`~/.ssh` kept among your dotfiles): a server given the folder it leads to could read the keys. The place it leads to is now refused as well.
- **A container is no longer given a folder where a local service listens** (the SSH agent, the session's keyring, Docker).

### Fixed

- The table of models in **Providers** keeps every column in view in a window of the default size: the variants and the use of a model move under its name when the panel is narrow.

## [0.19.0] - 2026-12-07

Phase 19: work. You give Ranzip a goal; agents do it in rounds, on a copy of your repository, inside limits you approved once, and hand you something you can check.

For an upgrade: **the database moves to schema 27** (two new tables, `works` and `work_events`) the first time 0.19.0 opens a data folder, and 0.18.0 and older refuse it afterwards.
Nothing already there changes.

### Added

- **Work** ([the guide](docs/work.md), [ADR-0092](docs/adr/0092-work-and-its-rounds.md)): a goal with its criteria, activities, the questions that wait for you, problems found, a deliverable and a journal, kept
  across rounds. Close the app and say *continue*: it goes on from where it stopped. A question ends the round and the next one starts with your answer; a failure is told to the next round; three failed
  rounds, or two that change nothing, ask you.
- **An envelope you approve once** ([ADR-0093](docs/adr/0093-the-envelope-and-the-policy.md)): money, time, rounds, agents, what they may reach and the commands they may run without asking. Starting work is always a step of its own
  in a plan, and approving it is approving the envelope. Pushing, pull requests, messages, deleting, connecting and fetching dependencies are outside every envelope. Only you widen it, and only from the next round.
- **Real work on a copy** ([ADR-0094](docs/adr/0094-commands-and-the-isolated-copy.md)): the agents work in a clone of your repository on a branch of its own, run commands (`exec.run`, no shell) in the operating system's
  sandbox with the network off, and hand over a branch. The proof that tests passed is read from the commands that ran. *Take the branch* adds it to your repository as a new branch; nothing is merged or pushed.
  New tools: `workspace.search`, `workspace.edit`, `workspace.read` by range, `exec.run`, `exec.fetch` (always asks).
- **Research on the web** ([ADR-0095](docs/adr/0095-looking-things-up-on-the-web.md)): `web.search` through Brave Search or Tavily, which you connect in **Settings › Web search**, and `web.read`, only on hosts an envelope lists.
- **Lessons that wait for you**: what a job taught is proposed to memory and used nowhere until you approve it; approved lessons are offered to later work on the same repository, with their age.
- **The Work screen**, a work card under the conversation that started it, questions and spent envelopes in the **Inbox** and the bell, and **Settings › Web search**.
- **The assistant starts work**: `start_work` (always asks), `continue_work`, `extend_work` (always asks), `stop_work`, and reads it with `works.list` and `works.get`.
- **`ranzip work`** (`list`, `show`, `continue [--wait]`, `pause`, `stop`, `extend`, `answer`, `diff`, `deliver`, `discard`): answering, widening, taking the branch and deleting the copy need you at a terminal, with no `--yes`.
  **`ranzip mcp serve`** adds `ranzip.works`, `ranzip.work_control` and, with `--allow-approvals`, `ranzip.answer_work`; starting work and widening an envelope are never offered.
- **Conversations with the assistant can be renamed and deleted**, and the list reads every run, not the newest 500 ([#163](https://github.com/LuisPeixoto/ranzip/issues/163), [#160](https://github.com/LuisPeixoto/ranzip/issues/160)).
- **Tests for it**: scripted scenarios with real services (research, continuing, a failed round, a coordinator that tries more than it may), refusals next to every success, a test that every built-in tool is in the tools guide and that
  the assistant's catalogue agrees with the sensitivity table ([#164](https://github.com/LuisPeixoto/ranzip/issues/164)) ([the audit](docs/audits/phase-19-work.md)).

### Changed

- The sandbox of local MCP servers moved to `ranzip-sandbox`, with the same behaviour; the commands of work use it too.
- The roadmap: the Command Center is now Phase 20 and the Marketplace Phase 21.

### Security

- `serde_json` is updated to 1.0.157, for two advisories (RUSTSEC-2026-0649 and RUSTSEC-2026-0650: unchecked `RawValue`, and a stack overflow when parsing untrusted input).

### Known limits

- On Windows the sandbox cannot limit files or the network, so a command always asks you.
- A copy starts from the last commit, not from your uncommitted changes.
- Work was run with a real model once, on one small task, and not on larger ones ([#161](https://github.com/LuisPeixoto/ranzip/issues/161)); `exec.run` was not run on a real Windows machine ([#173](https://github.com/LuisPeixoto/ranzip/issues/173)); the Portuguese, Spanish and Chinese texts were not read by native speakers ([#174](https://github.com/LuisPeixoto/ranzip/issues/174)).
- The other gaps are issues [#166](https://github.com/LuisPeixoto/ranzip/issues/166) to [#172](https://github.com/LuisPeixoto/ranzip/issues/172) and [#175](https://github.com/LuisPeixoto/ranzip/issues/175).

## [0.18.0] - 2026-12-06

Phase 18: the assistant. A conversation that knows Ranzip and sets things up through plans you approve.

For an upgrade: **the database moves to schema 26** (one new table, `plans`) the first time 0.18.0 opens a data folder, and 0.17.0 and older refuse it afterwards.
Nothing already there changes.

### Added

- **The assistant** ([the guide](docs/assistant.md), [ADR-0090](docs/adr/0090-the-assistant-and-its-plans.md)): say what you want in plain words; it reads your agents, teams, workflows,
  projects, tasks, workers, integrations, runs and memory, and answers, or proposes a **plan**. It has **no tool that writes**: nothing it reads can change anything by itself.
- **Plans you read before anything happens**: numbered steps from a closed list of operations, what is reused, what Ranzip cannot do yet, what will ask you again and what is left for you
  (signing in never passes through the assistant). Only you approve a plan, bound to its fingerprint; a plan that was replaced is refused. A deterministic executor applies it, step by step,
  and picks it up where it was after a crash without doing a step twice. You can stop it, or ask for changes, while it runs.
- **Steps that still ask you**: deleting or archiving, widening access or a permission level, rewriting the instructions of an agent that acts without asking, adding a server, starting a run,
  moving a task to *In progress*, turning on a workflow that starts by itself, and a worker's autonomy or budget. A table in the code decides, and it is worked out again when the step is applied.
- **The Assistant screen**, now where the app starts, with your conversations and the plan card; **⌘J** (Ctrl+J elsewhere) opens the same conversation over any screen, aware of which screen
  you are on; plans and steps that wait for you are in the **Inbox**; **Settings › Assistant** chooses its model and the limits of an answer.
- **`ranzip assistant` and `ranzip plan`** (`list`, `show`, `approve`, `reject`, `stop`, `step approve|refuse`): approving needs you at a terminal, with no `--yes`. **`ranzip mcp serve --allow-assistant`**
  adds `ranzip.assistant` and `ranzip.plans`, and `ranzip.answer_plan` with `--allow-approvals`, which puts the whole plan to you through the client.
- **A catalogue of what Ranzip can do** ([ADR-0091](docs/adr/0091-the-capability-catalogue.md), [the reference](docs/assistant-capabilities.md)): a test fails when an operation or a read tool is not described.
- **Tests for it**: the five scenarios of the phase, text planted to steer the assistant, evaluations of what a good plan has, the command line through the real binary, `tools/live-tests.sh assistant`,
  and an end-to-end layout scenario ([the audit](docs/audits/phase-18-assistant.md)).
- The assistant in **Português (Brasil)**, **Español** and **简体中文**, and what it and its plans say from the backend.

### Changed

- The app starts on **Assistant** instead of Runs.
- A page header has a `tight` option, and Settings, Memory, Documents and Workforce use it, so the space under the title is the design's, not twice as much
  ([#156](https://github.com/LuisPeixoto/ranzip/issues/156)). The Drawer has a panel width.

### Fixed

- **A call cancelled while you were being asked about it could still run** (`ranzip mcp serve`): a cancellation sent while the question was open, or right behind the call, was ignored, and a later yes ran the tool. It is now never started.
- **A run could go on after the client cancelled the call waiting for it** (`ranzip.run`, `ranzip.run_agent`): the call was dropped before it had stopped the run. The run is now stopped whenever the call is given up on.
- A cancelled call that was waiting for your answer now takes its question back, and a second call cannot reuse the id of one still running.
- `ranzip assistant` now shows the answer of a run that ended before the command looked, and follows every run an answer started.
- Text that could hide, reorder or draw on a terminal is written out before a plan reaches the screen.

## [0.17.0] - 2026-12-05

Phase 17: interface and languages. Every screen audited and finished, and the app in three more languages.

For an upgrade: **there is no schema change**; data made by 0.16.0 opens as it is, and 0.16.0 can still open it.

### Added

- **Three languages** ([the guide](docs/desktop.md#text-and-languages), [ADR-0089](docs/adr/0089-languages.md)): **Português (Brasil)**, **Español** and **简体中文**. Ranzip follows the system's language until you choose one in *Settings › Appearance*; each language is written in its own name. Dates, numbers, money and lists use the language's own format, Portuguese counts zero as a plural, and Chinese uses the system's fonts. The translations are new and a native speaker's corrections are welcome ([translating](docs/translating.md)).
- **The macOS menu bar and file dialogs in the language** you chose; the dialogs and the context menu may need the next start, and the app says so.
- **What the backend says is translated where it is shown** ([ADR-0088](docs/adr/0088-translating-what-the-backend-says.md)): validation, why a call waits for approval, why a run failed and what a call would do, from a table generated from the Rust sources. The command line keeps saying the same sentences in English.
- **The catalogues the program ships in your language**: MCP servers, ready-made agents, teams and workflows. An agent, team or workflow made from a template is named and described in your language; the agent's instructions stay in English, so evaluations do not change.
- **Checks in CI**: the translations against English (keys, placeholders, plural forms, the glossary and translations made from older English), the table of backend sentences, the READMEs' version, and the desktop shell's own tests.
- **An end-to-end scenario for layout**: every screen in every language at the smallest, a usual and a wide window, failing on a page that scrolls sideways, a control outside the window, text cut without an ellipsis and a placeholder or a raw key on screen.
- The README in **Português (Brasil)**, **Español** and **简体中文**, with screenshots in each language.

### Changed

- Every sentence of every screen is in the text catalogue. A stricter lint fails on single words, plurals chosen by hand, labels built around values and tooltips; sentences made of pieces are whole messages with named values.
- Prices, dates, percentages, lists and the initials of the days follow the language's format, and typed amounts accept the language's decimal comma.
- The catalogue holds only text: classes, selectors, queries, key names and path data are back in the code, and a test refuses them in the catalogue.
- The audit of every screen ([the audit](docs/audits/phase-17-interface.md)) fixed the content's room in the smallest window, a run's age that wrapped in longer languages, the shapes of the memory graph named where there was no room, the owner's figures and long model names.

### Fixed

- The MCP catalogue filter showed nothing outside English.
- A visually hidden label inside a table cell could make the whole page scroll sideways on Linux.
- Updated wasmtime to 50.0.4 for three advisories in the code sandbox.

## [0.16.0] - 2026-12-04

Phase 16: agents under your control. Permission levels for every agent, memory that learns and can be seen as a graph, agents made from scratch, from a description or with a picture, and deleting what you no longer want.

For an upgrade: **the database goes to schema 25 on first start and an older Ranzip will not open it again**; the file is rewritten once, which needs free room of about its size. The agents you already have stay *careful* and do not learn until you change that.

### Added

- **The memory graph** ([the guide](docs/memory.md#the-memory-graph)): what is remembered drawn as a graph of who holds it, what it is about, where it was learned and what it replaced, with search, filters, the memory picked beside it, and a timeline that shows it growing. It works by keyboard and as a list. Command line: `ranzip memory graph`.
- **Agents that learn** ([the guide](docs/memory.md#memory-that-learns), [ADR-0085](docs/adr/0085-memory-that-learns.md)): after a run, an agent can keep facts, preferences and what it found out. What comes from your own words is saved; what may come from a file, a website or a server waits for you in the Inbox. Choose *off*, *suggests* or *on its own*, and a cheaper model if you like; new agents learn on their own, the ones you have stay as they were. Every learned memory shows the words and the run it came from and can be edited, undone or forgotten, also everything since a day. What learning costs is shown and counted in the day's spend. Command line: `ranzip agent learning`, `ranzip memory waiting|approve|refuse|undo|forget-learned`.
- **Create an agent by describing it** ([the guide](docs/agents.md#make-one), [ADR-0087](docs/adr/0087-drafting-an-agent.md)): say what you need, pick a model, and read the draft on the creation page before anything is saved. A draft can only read, run Python in the sandbox, use MCP servers you have on and reach websites you named; it is never trusted, and what was left out is listed. Command line: `ranzip agent draft`.
- **Twelve more ready-made agents** ([the list](docs/agents.md#ready-made-agents)): software engineer, QA, bug triage, DevOps, product manager, project planner, meeting notes, SQL analyst, finance, translator, marketing writer and support, each with three evaluation cases. Templates are grouped by kind of work, with a search, in the app and in `ranzip agent templates`.
- **Pictures for agents and teams** ([the guide](docs/agents.md#its-picture), [ADR-0084](docs/adr/0084-pictures-of-agents-and-teams.md)): choose a PNG, JPEG or WebP, cut it square in the app, and see it wherever the agent appears; or `ranzip agent avatar`. Exported files carry it (the file limit is now 768 KB). Emoji can be searched or typed, and colours are chosen from swatches.
- **Make an agent from scratch** ([the guide](docs/agents.md#make-one)): **New agent** opens the definition form empty, suggests the short name as you type and saves nothing until you create it; templates are offered in the same dialog. **Duplicate** on any agent copies its definition and evaluation cases. Command line: `ranzip agent duplicate`, and `agent new` as another name for `create`. A short name that is taken is refused.
- **Permissions for each agent** ([the guide](docs/agents.md#what-it-may-do-without-asking), [ADR-0083](docs/adr/0083-agent-permissions.md)): *only suggests*, *careful*, *reads freely* or *trusted*, with tools that always ask, always run or are turned off. New agents read freely; the agents you have stay as they were. Command line: `ranzip agent permissions` and `ranzip agent create --level`. Chosen on the *Definition* tab of an agent.
- **What an agent may do is chosen, not typed** ([the guide](docs/agents.md#choosing-what-it-may-do-in-the-app)): a switch for each MCP server, with its tools and what each does without asking; Ranzip's tools by group; checked fields for websites, folders, repositories, databases, other agents and projects; a summary of what the agent can do, built from the same policy that decides during a run; and every entry that will not work, named with the reason. Models it may use are picked from a list. The text is still there, under *Advanced*.
- **Approve and don't ask again:** from an approval in a run, the chat or a sub-run's question, `ranzip approve --remember` or `a` at the terminal. The tool stops asking in that run and the agent gets a new version that always allows it; it is offered only where that would change something.
- Delete everything you make: **agents** (also archived ones, from a new *Archived* filter; the question says where the agent is used and offers deleting its conversations and memory), **workflows** and single **workflow runs**, **evaluation runs**, **records of past work**, and several **memories** at once. Teams, projects, workers and MCP servers can be deleted from their lists too. Command line: `ranzip agent remove --conversations --memory`, `workflow run-delete`, `eval run-delete`, `memory forget-work` and `memory forget` with several ids ([ADR-0086](docs/adr/0086-deleting-what-a-person-chooses.md)).
- Rename and delete agent conversations, one or all of them, from the chat or with `ranzip conversation`, with a choice to forget what was remembered from them.
- Providers, keys, accounts, turned-off models, *local only* and a new catalogue are used from the next call on: the desktop app no longer asks to be restarted ([#139](https://github.com/LuisPeixoto/ranzip/issues/139)).
- Remove any provider, built-in ones included, with its accounts and keys, from **Providers** or with `ranzip provider remove`. It says first what goes, which routes and aliases change and which agents use it; **Add provider** brings a built-in one back ([connections](docs/connections.md#removing-a-provider)). Ranzip 0.15 cannot read a `providers.toml` with a removed built-in provider.
- Delete runs: one from its page or the list, several selected, or every finished one (`ranzip delete`). What they asked, read and answered is removed for good, including from the database file; when they were and what they cost stay, so spend and budgets do not change. A run that is still going is stopped first, and one a workflow or a task still needs is left with the reason ([ADR-0086](docs/adr/0086-deleting-what-a-person-chooses.md)).

### Changed

- Every removal now asks the same way, saying what is deleted for good and what is kept. Connections and skills, which went without asking, ask now.
- `ranzip workflow remove` needs `--yes`, and `--stop` when a run is still going.
- The database moves to schema 25. Ranzip 0.15 cannot open it once 0.16 has. On the first start the file is rewritten once, which needs free room of about its size; without it, Ranzip tries again later.

### Fixed

- Three sentences in the app still said that nothing is remembered without your approval, which stopped being true for agents you let learn.
- The description of the tool a model uses to propose a memory reached it with stray backslashes and spaces.
- Text that had been deleted could stay readable in the free space of the database file: the connection that writes runs did not overwrite what it freed.
- The memory switches of an agent ran side by side, and the three tools of the shared notes were named in lower case.
- A change could fail with *database is locked* while another part of Ranzip was writing, and opening the app and the command line together right after an update could fail to bring the database up to date.
- Chips with an icon, such as the routes on **Providers**, drew the icon above the text.
- The *Add* buttons for templates, the integrations catalogue and a few forms read *Add {name}*.
- Forms kept resetting while you typed: *Hire a worker*, the organisation settings, a team, a project, an evaluation case and other dialogs filled their fields again every time the screen behind them refreshed. A dialog now fills its fields only when it opens.
- A dialog or side panel opened from inside a form could leave a bright strip at the bottom of the window.

## [0.15.5] - 2026-12-03

### Added

- A read-only tool of an MCP server that does not promise to stay inside the server (a ticket server that says nothing, a documentation server that fetches from GitHub) can now run without asking, as an explicit choice for that one tool: `ranzip mcp trust NAME --tool TOOL --read-only-without-asking --even-if-it-reaches-outside`, or the second switch in the tool drawer. A write of the same server still asks, and so does a tool that is not read-only ([ADR-0082](docs/adr/0082-skip-asking-for-a-read-that-reaches-outside.md)).

### Compatibility

- Ranzip 0.15.4 and earlier cannot read the new choice. Update the app and the command line together, and set those tools back to *ask* before going back to an older version.

## [0.15.4] - 2026-12-02

### Fixed

- `slack.read_dms` failed altogether when Slack listed a direct message it would not open. That one is now skipped and counted.

## [0.15.3] - 2026-12-02

### Added

- Slack direct messages: the grant `slack:dm` covers every direct message between two people (and nothing else), and the tool `slack.read_dms` reads what others wrote in all of them since a time. Sending still asks before every message ([ADR-0081](docs/adr/0081-direct-messages-on-slack.md)).

## [0.15.2] - 2026-12-02

### Fixed

- OpenCode Go and OpenCode answered "missing_session_id": their services need the id of the conversation in a header, and Ranzip now sends it (to them only).

## [0.15.1] - 2026-12-02

### Fixed

- The catalogue of services lists OpenCode Go and OpenCode, which were left out; a service whose models repeat its own address is no longer left without models. The catalogue was regenerated from the current registry, so it also lists the services added there since 0.15.0.

## [0.15.0] - 2026-12-02

Phase 15: many more ways to connect to a model ([the guide](docs/connections.md)). The database goes to schema 22 on first start; an older Ranzip will not open it again.

For an upgrade: **a saved account, and a key saved with `ranzip provider set-key`, are now used before an environment variable** such as `ANTHROPIC_API_KEY` (they were used after it); see [ADR-0073](docs/adr/0073-accounts-of-model-providers.md).

### Added

- **`ranzip provider connect <service>`** and **Add provider** in the app: connect to any of 310 services by name with a key, an environment variable or a command you wrote (shown and approved first), or the clouds' own sign-in. `provider catalogue` searches the catalogue and `--update` updates it when you ask, showing what changes ([ADR-0075](docs/adr/0075-catalogue-of-services.md)).
- **Accounts** for each provider, with one in use, switched, renamed and removed by `provider accounts|use|rename|disconnect` or on the Providers screen; each run records which account it used ([ADR-0073](docs/adr/0073-accounts-of-model-providers.md), [ADR-0074](docs/adr/0074-key-printed-by-a-command.md)). Database schema 22.
- **Azure OpenAI**, **Amazon Bedrock** (AWS Signature Version 4 and streaming) and **Google Vertex AI**, with a service principal, the Azure CLI, access keys, a profile, single sign-on, a web identity, a Bedrock key, a service account or application default credentials ([ADR-0077](docs/adr/0077-cloud-credentials.md)).
- **LM Studio** and **vLLM** next to Ollama, found at their usual ports by `provider detect`, with the last good list kept while a server is off ([ADR-0076](docs/adr/0076-local-model-servers.md)).
- **Claude Code on this computer** as a provider for text, approved by its exact path ([ADR-0078](docs/adr/0078-claude-code-as-a-provider.md)).
- Per provider: extra **headers** and **body fields**, **timeouts**, a **cache lifetime**, an `anthropic-compatible` kind and a **policy** that denies or allows providers; per model: `disabled`, `kind`, a cache lifetime and **variants**, used as `provider/model#variant` ([ADR-0079](docs/adr/0079-provider-settings-variants-and-policy.md)). `provider enable|disable` and `models enable|disable`.
- The `ranzip.providers` tool for MCP clients lists providers and accounts, never a secret. The desktop app has a switch for *only this computer*.
- A new crate, `ranzip-connect`, holds accounts, the catalogue, the sign-in methods and the connect flow.

### Changed

- A saved account and a stored key are used before the environment (see above).
- Temporary AWS access key ids (`ASIA…`) are hidden in logs and events like long-lived ones.
- Provider names cannot start with `acct-`, `conn.` or `mcp.`.

### Fixed

- An Anthropic provider behind a proxy or gateway lost the path of its address when it listed models or used batches, and an address without a trailing slash lost its last segment.
- The models of a Chat Completions server (OpenRouter, Groq, vLLM, LM Studio…) were asked for at `/chat/models` instead of `/models`.

### Not done

- Signing in with a ChatGPT, GitHub Copilot or Grok subscription: it works only by presenting another company's app ([ADR-0080](docs/adr/0080-no-sign-in-with-a-subscription-of-another-service.md)).
- Claude on Vertex AI, SAP AI Core, IBM watsonx.ai and GitLab Duo; Ranzip's tools for Claude Code.

## [0.14.0] - 2026-12-01

Phase 14: workflows, projects and the workforce audited against the engineering guidelines ([the audit](docs/audits/phase-14-workflows-projects-workforce.md)) and completed. The database goes to schema 21 on first start; an older Ranzip will not open it again.

For an upgrade: a workflow run of a worker now takes that worker's level, *still asks* list and weekly budget, so a step that ran alone may now ask.

### Added

- **Skills that need packages** ([ADR-0064](docs/adr/0064-skills-with-packages.md)): declare exact PyPI and npm packages, `ranzip skill lock` them, approve once per version; pure packages run in the sandbox, native Python ones in a container with no network ([#113](https://github.com/LuisPeixoto/ranzip/issues/113)). Database schema 20.
- **Workflow budgets per day, week or month** ([ADR-0065](docs/adr/0065-workflow-period-budgets.md)), a step that **runs another workflow** ([ADR-0066](docs/adr/0066-sub-workflows.md)), and a **Make a task** step and **Task changes** trigger ([ADR-0067](docs/adr/0067-workflow-tasks.md)).
- **A project's own lanes** ([ADR-0068](docs/adr/0068-project-lanes.md)), **repeating tasks** ([ADR-0069](docs/adr/0069-repeating-tasks.md)) and **project export and import** ([ADR-0070](docs/adr/0070-project-files.md)). Database schema 21.
- **Teams as workers** ([ADR-0071](docs/adr/0071-teams-as-workers.md)), a **Departments** view where workers are moved by dragging or with the keyboard, and **org chart export and import** from JSON or CSV ([ADR-0072](docs/adr/0072-org-chart-import.md)).
- The day a week of budgets and spend starts can be chosen; a wait can name its time zone.

### Fixed

- A captured, signed webhook delivery can no longer be replayed by changing its id, and a webhook token followed by zeros is not accepted.
- A test run no longer sends approval reminders, and a step's confirmation is checked again before it sends on its own.
- Workflow runs of a worker now respect its level, *still asks* list and budget.
- A skill's files are checked every time they are used.
- Steps running side by side share the run's budget instead of each getting all of it; what a cancelled step or task run cost is kept.
- Schedules: a fire still within two minutes runs after older missed ones; "last fired" only records runs that started; a zone change is picked up.
- Loops over a path written without braces work; spend figures are no longer cut off; the department lead must belong to the department.
- Sign-in to an MCP server on this computer and the OCR model download no longer go through a system proxy.
- The first Python program no longer times out: installing Python also compiles it for this computer.
- A folder given to a container through a symbolic link is no longer empty inside.

## [0.13.0] - 2026-11-30

Phase 13: agents, teams and orchestration audited against the engineering guidelines ([the audit](docs/audits/phase-13-agents-teams-orchestration.md)) and completed. The database goes to schema 19 on first start; an older Ranzip will not open it again. Skills that need packages moved to a later release ([#113](https://github.com/LuisPeixoto/ranzip/issues/113)).

For an upgrade: `agents.delegate` has a new argument, so a run that started before the upgrade is told the tool changed if it asks to delegate again; start it again.

### Added

- **Judging in batches** ([ADR-0063](docs/adr/0063-judging-in-batches.md)): `eval run --batch` sends the judge's work to Anthropic's or OpenAI's batch API at half the price; `eval collect` or *Check now* fetches the verdicts.
- **Quality suites**: judges may grade weighted criteria against a reference answer; `ranzip eval suite` runs several agents' cases and compares them with a baseline; `ranzip eval run --model script:<file>` evaluates with a scripted model. The starter agents' suites now run in CI.
- **Replay on another model** ([ADR-0061](docs/adr/0061-replaying-a-run.md)): `ranzip replay` or *Replay on another model* runs a finished run again, answering its tools from the record (nothing executes) or running them live, and compares the two.
- **Team versions and team files** ([ADR-0060](docs/adr/0060-team-versions-and-files.md)): see, compare and restore a team's versions, and export or import a team as a `team/1` file. An import that adds a member or changes the lead asks first. Database schema 19.
- **Shared notes** ([ADR-0059](docs/adr/0059-a-notebook-for-a-tree.md)): the agents of one task can leave notes for each other (`scratch.list`, `scratch.read`, `scratch.write`), shown in the run view. Database schema 18.
- **Budgets that adapt** ([ADR-0058](docs/adr/0058-adaptive-budget-shares.md)): a delegating model may give a task a larger share (`weight`), a sub-run that needs more takes what its finished siblings left unspent, and the work tree shows what each sub-run still has.
- **Reasoning, live and kept** ([ADR-0057](docs/adr/0057-reasoning-shown-and-kept.md)): what a model thinks appears folded under the answer as it arrives, and each model step of a run keeps it (redacted, at most 64 KiB, never sent back to a model). Anthropic, OpenAI, Gemini, Ollama and OpenAI-compatible servers.

### Changed

- Importing an agent file over an agent you already have now stops when the file would give it more (tools, access, models, skill content or limits) until you accept it: `--accept-wider` on the command line, *Accept and import* in the app.

### Fixed

- Cancelling a run while it was handing work to sub-runs now cancels it for good: before, it could wake up again and carry on.
- Errors from the agent, team and evaluation case editors have their own codes, so they can be translated, and the field they are about is marked by code instead of by looking for English words.
- The evaluations tab no longer says there are no cases while it is still loading; a run says when the runs below it could not be loaded; a team's recent work now reaches back over older runs; the work tree tells screen readers each run's place, and a delegation error is no longer announced over and over.
- Words on the agent, team, run and work-tree screens that were written in the code (plurals, key names, "added" and "removed" for screen readers) are now translatable like the rest.
- Evaluations: the tool checks now see what delegated agents did, the agents an evaluation asks no longer use their own memory, and a cost check fails on a model with no known price instead of passing at $0.
- What a cancelled tree spent is now added to its root, so the department spend and the cost of each run are right.
- A tree of runs now respects the root's time and step limits: what the children worked counts against the parent, a child gets only the steps the parent has left, and a delegation that cannot give every sub-run some of the remaining budget is refused. The last step of a run is now counted in its active time.
- A stop of the program just after a run handed work over no longer leaves the tree stuck: recovery starts the sub-runs that were not started, and a retry no longer counts its own sub-runs against the cap.
- Sub-runs that delegate at the same moment can no longer push a tree past its 32 sub-runs.
- Archived agents no longer run when asked directly (command line, app, workflows or `ranzip mcp serve`), and a team with an archived agent no longer runs.
- `ranzip agent import --skills DIR` no longer follows a skill name in the file out of that folder, and agent files over 512 KB are refused before they are read whole.
- Delegation: the list of models of the top of a tree now holds at every depth. A child of a child could use a model the first agent did not allow.
- Delegation: a child is told only about the agents and skills that the access left to it allows.

## [0.12.0] - 2026-11-28

Phase 12: the tools, integrations and sandbox audited against the engineering guidelines (thirty-eight findings, [the audit](docs/audits/phase-12-tools-integrations-sandbox.md)) and completed.

### Added

- **New ticket trigger** ([ADR-0056](docs/adr/0056-new-ticket-trigger.md)): a workflow starts when an issue is created on GitHub, GitLab or Jira, looked for every few minutes; nothing old fires, each ticket once.
- **Pull requests** ([ADR-0055](docs/adr/0055-pull-requests.md)): open them, read their changed files and comment on a line, on GitHub and GitLab, and a workflow **Pull request** step whose repository and target branch are written in the step.
- **Git tools** ([ADR-0054](docs/adr/0054-git-tool.md)): `git.status`, `git.diff`, `git.log`, `git.branch`, `git.commit` and `git.push` on the repository of the workspace, with their own grants (`--allow-git`, `--allow-git-push`), nothing the repository configures ever run, and approvals that show the diff. A push sends exactly the approved commit and is never forced.
- **Sign in to GitHub, GitLab and Jira** ([ADR-0053](docs/adr/0053-sign-in-for-native-integrations.md)) instead of pasting a token: a device code for GitHub, your browser for GitLab and Jira, with Ranzip's app ids when a build has them or your own. Tokens are renewed and kept in the keychain; pasted tokens keep working. Slack keeps taking a bot token.
- **MCP sampling and elicitation** ([ADR-0051](docs/adr/0051-sampling-and-elicitation.md)): while one of its tools runs, a server may ask to use your model, ask you a question or ask you to open a page. Each request waits for your answer (a card in the run and the Inbox, or a prompt on the terminal), nothing is asked when nobody is watching, a model call is charged to the run, and refusals are in the server's log and the run's events ([#77](https://github.com/LuisPeixoto/ranzip/issues/77)).
- **See, answer and stop runs from another MCP client** ([ADR-0052](docs/adr/0052-runs-and-approvals-over-mcp.md)): `ranzip mcp serve --allow-runs` adds `ranzip.runs`, `ranzip.approvals` and `ranzip.cancel`, and offers runs and agents as resources. With `--allow-approvals` the client can pass your answer to a waiting call, and each answer is confirmed by you, with the exact call shown; without that, approvals stay in Ranzip. The app builds the command in *Settings*.
- **Local MCP servers are sandboxed** ([ADR-0050](docs/adr/0050-sandbox-of-local-mcp-servers.md)): a new one reads the system, its own folder and the folders you give it, writes only there, cannot read your keys, credentials, keychain or Ranzip's data, cannot reach other programs' services (keyring, Docker, SSH agent), and has the network only when it has to download its package. macOS and Linux enforce it; Windows confines processes and memory only, and says so. In the drawer (*Details › Sandbox*), `ranzip mcp sandbox` and `ranzip mcp doctor`. Servers you added before keep running as before until you choose. **Changed:** the database moves to schema 17. A **container mode** runs a server with Docker or Podman instead (read-only, no capabilities, only its folders, images pinned by digest), which also confines files and the network on Windows.
- **Eleven more MCP servers in the catalogue** (22 in all): Neon, Supabase, Vercel, Asana, Stripe, Hugging Face, Context7, and the reference *Git*, *Memory*, *Sequential thinking* and *Time* servers, each tried against its real address or package on the day.
- **Local catalogue servers are pinned to one exact version** (`@playwright/mcp` was `@latest`, the others unpinned), so the code behind the tools you approved does not change under you. A server added before keeps its command ([#75](https://github.com/LuisPeixoto/ranzip/issues/75)).
- **Sandbox escape tests on every system**: paths that name the host, links that lead out of a folder the program was shown, mounts that try to take another's place and writes where only reading was allowed are tried by a program inside the sandbox, on macOS, Linux and Windows ([#79](https://github.com/LuisPeixoto/ranzip/issues/79)). None found a way out.

### Changed

- **The database is upgraded to schema 17 the first time 0.12 opens it** (each local MCP server gets its sandbox setting). A 0.11 program refuses the upgraded data folder, so back it up first if you may go back ([persistence](docs/persistence.md)).
- **A local MCP server you add now starts sandboxed.** One you added before keeps running as before until you choose; a server that needs a folder or the network gets it in *Details › Sandbox* or with `ranzip mcp sandbox`.
- **`ranzip serve` starts the MCP servers you left on**, as the app does.
- **`ranzip mcp serve --allow-runs` follows only the runs it started**; `--allow-read-runs` opens the others.
- **Some things that were accepted are refused now**: a grant with a `*` glued to a host name, a short Windows file name such as `NOTES~1.TXT`, a workflow HTTP step whose host comes from run data, and anything written inside a `.git` folder.

### Fixed

- **Focusing a switch or a checkbox no longer makes the app disappear.** Reaching one with the keyboard could scroll the whole window away with no way back ([#89](https://github.com/LuisPeixoto/ranzip/issues/89)).
- **A run that resumes when Ranzip opens waits for its MCP server** instead of being told the tool does not exist, and `ranzip serve` now starts the servers you left on ([#87](https://github.com/LuisPeixoto/ranzip/issues/87)).
- **A run granted one MCP tool by name gets its server started** by the command line ([#88](https://github.com/LuisPeixoto/ranzip/issues/88)).
- **A folder of a server's sandbox written through a link showed twice**, and switching writing off on one row left it on through the other. Folders are kept by their real path, once ([#86](https://github.com/LuisPeixoto/ranzip/issues/86)).
- **Errors about MCP servers and connections are the interface's own sentences**: they carry codes that a translation can write, and the app no longer shows them after "Invalid request:". The command line prints the same text as before ([#26](https://github.com/LuisPeixoto/ranzip/issues/26)).
- **A run could plant a git hook**: `workspace.write` could write inside `.git` (a hook, or a `config` that names a program), which git then ran as you. Nothing is written inside a `.git` folder now, by name or through a link ([#84](https://github.com/LuisPeixoto/ranzip/issues/84)).
- **A Jira search could be widened to other projects** by a query whose parentheses did not close (`x = 1) OR project = OTHER OR (x = 1`): the person's part is wrapped in a group, and a `)` ended the wrap. A query that does not balance, or a sort clause that is more than field names, is now refused before anything is sent, and the project must be a project key ([#52](https://github.com/LuisPeixoto/ranzip/issues/52)).
- **A workflow's HTTP step could be aimed at any machine by the data that started it**: the step's grant came from its own address, which can be filled in from a webhook payload, so `https://{{trigger.payload.host}}/…` reached `localhost`, the cloud metadata address and the local network with nobody asked. The scheme and the host must now be written in the step (saving, starting and running all refuse it); text from data may only come after the host ([#53](https://github.com/LuisPeixoto/ranzip/issues/53)).
- **A remote MCP server could make Ranzip call private addresses while signing in**: the addresses of discovery and of the token calls come from the server, and any HTTPS address (a private one, the cloud metadata address) or any loopback port was accepted. A server that is not on a private network may no longer name one; the name is resolved and checked, and the connection goes to the address that was checked ([#56](https://github.com/LuisPeixoto/ranzip/issues/56)).
- **Any program on this computer could end an OAuth sign-in** by sending a request to the callback port: only an answer with the sign-in's own `state` ends the wait now ([#62](https://github.com/LuisPeixoto/ranzip/issues/62)).
- **A `*` at the end of a host grant covered hosts somebody else can register**: `--allow-http 'api.example.com*'` also allowed `api.example.com.evil.net`. A `*` is now accepted alone, or after a `.` or a `:` (`docs.*`, `localhost:*`); a name with a `*` glued to it is refused with the reason, and a grant built that way by hand matches only itself. **Changed:** a stored grant of the refused form no longer loads; write the host in full ([#57](https://github.com/LuisPeixoto/ranzip/issues/57)).
- **A connection could point at an address where no service lives**: the address of GitHub Enterprise, GitLab, Jira, Slack or Discord was checked only for HTTPS, so a mistyped or imported address could aim a token at the cloud metadata address and its neighbours. Link-local, multicast, broadcast and reserved addresses are refused, as written and as what a name resolves to; private networks stay allowed ([#59](https://github.com/LuisPeixoto/ranzip/issues/59)).
- **Approving an MCP tool approved whatever the server listed at the click, not what you had read**: a server could change a tool's description between your reading it and pressing *Approve*. The approval now carries the hash of the definition on screen and is refused, with the reason, if the server lists another one ([#60](https://github.com/LuisPeixoto/ranzip/issues/60)).
- **A read-only MCP tool that did not say whether it reaches outside the server could be set to run without asking**, although the specification's default is that it does. It must now say `openWorldHint: false`; earlier choices that do not qualify are withdrawn ([#61](https://github.com/LuisPeixoto/ranzip/issues/61)).
- **`ranzip mcp serve --allow-runs` let a client read any run of the data folder**: `ranzip.status` and `ranzip.result` accepted any execution id, so a client could read the prompts and answers of every run you ever made in Ranzip. They now follow only the runs that server started (and their sub-runs); `--allow-read-runs` opens the others, and a run that is not the client's is refused the same way as one that does not exist ([#63](https://github.com/LuisPeixoto/ranzip/issues/63)).
- **The workspace path rules were not the same on every system**: `COM0`, `LPT0`, `CONIN$`, `CONOUT$`, the superscript-digit device names, `CON .txt` and the characters `< > " | ? *` were accepted, and a short Windows name such as `RANZIP~1` (which on a volume that keeps short names is `.ranzip`) walked around the reserved folder. They are refused on every system now, so the rules do not depend on the volume ([#74](https://github.com/LuisPeixoto/ranzip/issues/74)). A file named like `NOTES~1.TXT` cannot be used by its short form any more; use its own name.
- **A streamed MCP answer could grow without limit**: only each line was capped, so an event of endless `data:` lines, or a stream of small events that never answers, was read until the call timed out. One event is now at most 4 MiB and a whole streamed answer 16 MiB ([#64](https://github.com/LuisPeixoto/ranzip/issues/64)).
- **An MCP result had no ceiling on the number of items or on its structured content**: a body full of empty items cost memory, and a huge `structuredContent` crowded out the text. At most 100 items are passed on (saying how many were left out) and structured content over 32 KiB becomes a note ([#65](https://github.com/LuisPeixoto/ranzip/issues/65)).
- **A very long line on a server's error stream garbled the next one**: the rest of the long line is skipped to its newline, and no further ([#70](https://github.com/LuisPeixoto/ranzip/issues/70)).
- **A stopped MCP server could leave what it had started running**: on Windows the real program behind `npx.cmd` outlived its server (no Job Object), and on macOS and Linux a server that left by itself or crashed left its helpers behind, and stopping never asked (SIGTERM) before it killed. Servers now go with everything they started ([#66](https://github.com/LuisPeixoto/ranzip/issues/66)). The Windows part is checked by compiling and by the cross-platform test on the Windows runner of CI.
- **A stdio MCP server that named no folder started in the folder Ranzip was started from** (the comment said the data folder): each server now gets a folder of its own under `<data folder>/mcp` ([#67](https://github.com/LuisPeixoto/ranzip/issues/67)).
- **A remote MCP server that forgot its session stayed broken until restarted by hand** (legacy Streamable HTTP): every call after the server's 404 failed. The connection now ends, and the manager starts a new one with a new `initialize` and no session id, as the specification asks ([#68](https://github.com/LuisPeixoto/ranzip/issues/68)).
- **MCP conformance details**: a timeout no longer cancels `initialize` (the specification forbids it), a request given up on over HTTP now tells a server that has a session with `notifications/cancelled`, and a server that echoes an id as a string (`"7"` for `7`) is understood instead of timing out ([#69](https://github.com/LuisPeixoto/ranzip/issues/69)). The documented "era is cached" was not true and is corrected: the era is probed at every start.
- **Two environment variables of an MCP server that differ only by case shared one secret**: `FOO` and `foo` are one variable on Windows and one keychain entry in Ranzip, so one value silently replaced the other. A server that lists both, or a name that is not a variable name, is now refused when it is added, imported or changed ([#72](https://github.com/LuisPeixoto/ranzip/issues/72)).
- **A workflow's *Send message* step to Discord never worked**: it sent `channel` and `text`, and the Discord tool reads `channel_id` and `content`. Both are sent with their own names now, and a Discord id that is not 5 to 25 digits is refused inside the tool as well, so it can never carry a `/`, a `..` or a `?` into the path of a request ([#73](https://github.com/LuisPeixoto/ranzip/issues/73)).
- **An HTTP step with an explicit port always failed**: the workflow granted `host:port` and the tool asked for `host`. A grant may name the host (any port) or the host and one port, and a step names the port it was written with ([#73](https://github.com/LuisPeixoto/ranzip/issues/73)).
- **The database tool could hold a huge answer in memory before cutting it, and `db.execute` could write a copy of a SQLite database anywhere**: Postgres rows are now read as they arrive and reading stops at the limits (`SHOW` and `EXPLAIN` included), and `VACUUM INTO` (which wrote a copy wherever it was told) is refused in both SQLite tools ([#78](https://github.com/LuisPeixoto/ranzip/issues/78)). A Postgres role that may call functions with effects outside the tables is still the person's to limit, and the guide says so.
- **A remote MCP server that asked for more permission got the same sign-in again**: after a `403 insufficient_scope`, signing in again asked for the scopes that had already been refused. The missing scope is remembered, and the next sign-in asks for what was granted and what was missing ([#71](https://github.com/LuisPeixoto/ranzip/issues/71)).
- **The app took any `npx` server for the *Filesystem* entry of the catalogue** (they all start with `-y`): it showed its mark and marked it as added whatever you had added. A server is now recognised by the package it runs, whatever its version, and the catalogue marks the entry itself ([#81](https://github.com/LuisPeixoto/ranzip/issues/81)).
- **An MCP server that failed to start gave no reason**: a program that wrote why (a missing dependency, a wrong argument) and exited was reported as *"The server is not running"* with an empty log. The reason now ends with the last lines it wrote (secrets removed) and the status it ended with, and the log keeps all of it ([#82](https://github.com/LuisPeixoto/ranzip/issues/82)).
- **On Windows a file could not be read while another run was writing it**: `workspace.read` answered *outside the workspace* or *no such file* for the instant in which the file was being replaced. It now asks again for a few milliseconds ([#83](https://github.com/LuisPeixoto/ranzip/issues/83)).
- **A symbolic link inside the workspace routed around a grant and the reserved folder**: with the grant `workspace:docs/*`, a link `docs/shortcut` to `private/notes.txt` was read, and a link to `.ranzip` reached Ranzip's own folder, because the grant and the reservation were checked on the text of the request and only the containment on the real path. The place a link leads to now needs its own grant and cannot be reserved; a listing hides `.ranzip` in any case ([#55](https://github.com/LuisPeixoto/ranzip/issues/55)).
- **A write's temporary file followed a link and two files could share one**: its name was the target's with a new extension, so a link left at that name sent the write elsewhere, and `a.txt` and `a.md` used the same name. It is now created new, with a name of its own ([#58](https://github.com/LuisPeixoto/ranzip/issues/58)).
- **A workflow action skipped the checks a model's tool call gets**: its arguments were not validated against the tool's schema (a Discord channel went into the request path as it came) and the policy's refusals did not apply. Both now do, through the same code as a run's calls ([#54](https://github.com/LuisPeixoto/ranzip/issues/54)).

## [0.11.0] - 2026-11-27

Phase 11: the runtime, providers and memory audited against the engineering guidelines (thirteen findings, [the audit](docs/audits/phase-11-runtime-providers-memory.md)) and completed.

### Added

- **Files can be given to a run**: with the *Attach* button, with `@` in the prompt (a menu of indexed documents and files of the workspace folder), by dropping them on the window, or with `ranzip run --attach FILE`, in New run and in the chat with an agent. Each file is checked before anything is read (a regular file, no private name even through a link, not under a folder of credentials, at most 1 MB of text or a 25 MB PDF, at most ten files), cleaned of secret-looking text, and given to the run after the task as an untrusted document that cannot close its wrapper or speak as you, cut in proportion when together they would take more than half the model's window. A file outside the workspace is allowed because you chose it, and the run still cannot open anything else. The estimate counts the files. Compacting an old run drops the text and keeps the name and the size ([ADR-0049](docs/adr/0049-files-attached-to-a-run.md)).
- **Scanned PDFs are read on this computer** (off until you turn on *Reading scans*): the text of a PDF that is pictures of pages is read out of them by an OCR engine in pure Rust, with two small models (about 12 MB) that are downloaded once, checked against fixed hashes and never used if they are not the exact files expected. A scan is cited by page like any PDF, a folder shows *N via OCR* and *N scans not read*, and a scan that failed is not tried again until its file changes. Pages, pixel counts, text and time are bounded before anything is allocated. Documents › Reading scans, `ranzip settings set knowledge.ocr on` ([ADR-0048](docs/adr/0048-watching-folders-and-reading-scans.md)).
- **Folders of documents are watched**: a change is read again a few seconds after the files stop changing, while the app is open (or `ranzip knowledge watch` runs), with one sync for a burst of changes, nothing for hidden files, and a ten-minute check for a folder the system cannot watch, which the screen explains. New folders are watched; mark an older one with *Watch* or `ranzip knowledge add --watch`. Database schema 16 ([ADR-0048](docs/adr/0048-watching-folders-and-reading-scans.md)).
- **A vector index for large collections of documents**: above 20,000 visible pieces, search by meaning ranks one-bit codes kept in memory and in a file next to the database and rereads only the best few hundred vectors for the exact order, so it takes 7 ms over 50,000 pieces and 49 ms over 490,000 instead of scanning every vector (188 ms over 50,000), and no longer holds the store's connection while it scans. About 96 to 98% of the exact top ten is kept on the benchmark's data. The limit rises from 200,000 to 500,000 pieces per installation. Database schema 15 ([ADR-0047](docs/adr/0047-index-of-document-vectors.md)).
- **OpenTelemetry export** of the spans of each run (`invoke_agent`, `chat`, `execute_tool`) to a collector you run, over HTTP: off by default; `https`, or `http` for a collector on this computer; a header the collector needs is kept in the system keychain; and only the runtime's spans with the model, token counts, cost, tool names and outcomes, never a prompt, an answer or an argument (a test checks the bytes sent). Settings › General › Telemetry, `ranzip settings set telemetry.endpoint` and `telemetry.header` ([ADR-0046](docs/adr/0046-opentelemetry-export.md)).
- **An estimate before a run starts**: what it will probably cost and how long it will take, from the median of your last similar runs, or a rough guess (and it says so) when there are fewer than three. A model with no price shows *cost unknown*, never $0. New run shows it in *Before you start* and gains *Limits* (budget, time, steps; an agent's can only be narrowed); `ranzip run --estimate` prints it and `--max-cost` limits the spend ([ADR-0045](docs/adr/0045-estimates-before-a-run.md)).
- **Retention of finished runs** (off until you set a number of days): old runs are **compacted** (their events, steps, approvals and recall go; the request, the answer, the cost and the time stay, so spend and budgets do not change) or **deleted**, whole trees at a time and never what is still moving. It runs ten minutes after the app starts and then daily, and on demand with a preview first: Settings › General › Keep runs, `ranzip retention show` and `ranzip retention run`. Database schema 14 ([ADR-0044](docs/adr/0044-retention-of-finished-runs.md)).
- **Long conversations are summarised** instead of cut: when the history of a run no longer fits the model's window, the oldest turns become a summary that stands where they were, written by the run's model, kept in the run's checkpoint (so a resume shows the same text), shown to the model as untrusted data, and counted in the run's usage and limits. An `execution.context.summarised` event says how much was folded and what it cost. On by default; `ranzip settings set context.summaries off` turns it off ([ADR-0043](docs/adr/0043-summaries-of-long-conversations.md)).

- A place for the program's settings in the database (schema 13), `ranzip settings show` and `ranzip settings set`, and the commands the desktop app will use: long-conversation summaries, how long runs are kept, a telemetry address and reading scanned pages. All of them are off, or conservative, until a person changes them.

### Changed

- **The database is upgraded to schema 16 the first time 0.11 opens it** (past work gets its agent, the records of past work are written again at the first start, three tables are added, and the document index and the watch switch get their columns). A 0.10 program refuses the upgraded data folder, so back it up first if you may go back ([persistence](docs/persistence.md)).
- The reason a scanned PDF is left out reads *it is a scan, with no text to read (turn on reading scans in Settings to read it)*; a script that matched the old words (*a scan needs OCR, which is not included*) needs the new ones.
- The limit of a model call is time **without progress**, not the whole call (see Fixed), and the interface's Settings > General holds the new cards (long conversations, how long runs are kept, telemetry).
- The cost shown for a model with no known price is *cost unknown*, never $0.00.

### Fixed

- Syncing a large folder no longer loads the text of every piece that needs a vector just to count them (it can be hundreds of megabytes), and writing a file no longer counts every piece of the tenant first. Both are measured by `ranzip-bench` now.

- A cost limit (a run's, or a worker's weekly budget) never tripped on a model with no known price, because every call counted as zero. The run is now refused before anything is sent, with the way out; models on this computer, which cost nothing, are not affected.

- A document folder's sync cut a file into pieces again whenever its modification time changed, even when its content was the same (a copy, a checkout, a touch). The content hash is compared now, so such a file keeps its pieces and the next sync skips it without reading it.

- The 60-second limit of a model call counted the whole answer, so a long answer that was still arriving was cut and paid for again. It is now the time **without progress**: an answer that keeps arriving is never cut, one that goes quiet is, and a call ends after ten minutes whatever it does ([runtime](docs/runtime.md#limits)).

- A run whose lease was taken by another engine kept calling models and tools beside it; it stops now, writes nothing more and leaves the execution to the engine that holds the lease. Every commit a run makes is checked against the lease.

- **Security:** when a changed file was indexed again, its old pieces stayed in the saved context of the runs that had read them, so removing the folder later left an old version of the text behind. They are scrubbed now, as a removed file's are.

- **Security:** the past work of an agent that has memory of its own was recalled by every other agent and by plain runs in the same project. It now belongs to its agent ([memory](docs/memory.md#agent-memory)); records already stored are assigned to their agents when the database is opened. Database schema 11.
- **Security:** the record of a finished run kept the first arguments of each tool as plain text, so a value under a key like `password` or `authorization` was stored in past work and recalled into later runs. Values under secret keys are now replaced before the text is made. Records made before this release are written again from their runs when the database is opened (schema 12).
- **Security:** text redaction now also replaces the value of `password=…`, `"client_secret": "…"` and `Authorization: Basic …` pairs, PEM private key blocks, and Google, Stripe, GitLab and other GitHub token shapes. The history of a project, the history of the organisation and the reports of a manager were stored without any redaction; they pass through it now.

## [0.10.0] - 2026-11-24

The quality foundation: the tools every audit uses, and seven security fixes. See the [roadmap](docs/roadmap.md#-phase-10--quality-foundation--v0100).

### Changed

- The [roadmap](docs/roadmap.md) now puts quality and completion phases (10 to 15) before the Command Center (16) and the
  Marketplace (17). Documentation that described shipped features as missing was corrected.

### Fixed

- Schedules and the workforce's week no longer use the unmaintained `chrono` and `chrono-tz` crates, nor `croner`: they run on `jiff` with an evaluator of our own for cron (ADR-0041), which gives the same fires as before for every documented form (checked against 2,300 saved answers). **What changed:**
  a cron expression with `L`, `W`, `#` or `?`, or with an empty item in a list (`0 0 ,1 * *`), was accepted by the old library and is now refused with a message. Nothing in Ranzip used them.
- The lists of a conversation's runs, an agent's runs and the runs in one state are 20 to 200 times faster on a large history: each has an index that ends in the order the list is shown in. Database schema 10.
- **Security:** the data wrapper's defusing now sees a closing tag however many slashes and spaces sit between the `<` and its name (`<//data>` was left live). Found by the new fuzz target.
- **Security:** `.RANZIP` (and any other capital letters) was not recognised as the reserved `.ranzip` folder, which is the same folder on macOS and Windows; the file tools now refuse it.
  A server's description of an MCP tool is cut at 4,000 characters, and the evaluation judge now defuses its `rubric`, `task` and `answer` wrappers in any case.
- A full disk is now said in words ("The disk is full, so Ranzip could not save…") with what to do, in every store. The run that was interrupted continues with `ranzip recover` once there is room.
- A model that **declines** to answer, or whose answer **ran out of room**, no longer ends the execution as a success: a refusal fails it with the model's own words, and a cut-off answer
  is sent back once and then fails. Text that a cut stream had already written is forgotten before the retry, so a reader never sees it twice.
- **Security:** a webhook delivery that carries the sender's delivery id (`X-GitHub-Delivery` and the like) starts a workflow once: a retry or a replayed request answers `200` and
  starts nothing. Database schema 9.
- **Security:** the wrappers around data (tool results, documents, past work, task and trigger text) now defuse every tag of Ranzip in any case and spacing, opening
  as well as closing, and keep attribute values inside their attribute. Before, only the exact lower-case closing tag was defused. One implementation
  serves all four wrappers, and property tests check it against arbitrary hostile text.
- **Security:** the web tools now also refuse IPv6 addresses that tunnel to a private IPv4 address or to a network of their own (6to4, Teredo,
  ISATAP, IPv4-compatible and the local NAT64 prefix). They could pass the check as ordinary public addresses while a translator or tunnel
  on the network sent them to a private IPv4 address.
- **Security:** an approval answer must name the call it is for. Before, an answer without the call's hash was accepted, so it could have been
  applied to a call the person never saw. A test now edits the stored call and approval and shows that an altered call asks again.
- **Security:** what a webhook, a workflow step, a request's input or a task says now reaches the model wrapped as untrusted data. Before, a
  prompt template put those values in as if the workflow's author had written them, so a webhook body could give instructions.
- Dependencies with known vulnerabilities were updated: `wasmtime-wasi` (a WASI filesystem sandbox escape on Windows),
  `url` (a stack overflow on nested `blob:` URLs) and `cookie` (a repeated nonce after a fork).
- The documented minimum Rust version is 1.97, which the dependencies already required.

### Added

- A workflow that installs each installer silently on a fresh Linux, macOS and Windows runner, starts the installed app, uninstalls and checks nothing is left; and a per-release checklist for what only a person can see ([distribution](docs/distribution.md)).
- End-to-end tests of the built app: a WebDriver client of our own and five scenarios, run on Linux in CI; macOS and Windows start the app and wait for it to load. `RANZIP_SMOKE=1` makes an app say it has loaded and close ([testing](docs/testing.md#end-to-end-tests)).
- Errors have stable codes: a failed command in the app tells the interface a code and its values, so the sentence can be written in the person's language. The command line prints what it always did.
- **The interface's text is in one catalogue** ([ADR-0040](docs/adr/0040-interface-text-and-error-reasons.md), [guide](docs/desktop.md#text-and-languages)): about 1,900 sentences moved out of the components, with plural forms,
  a pseudo-locale (`en-XA`) that shows text that does not fit, `Intl` formatters for money, numbers, dates and lists, and a lint (`tools/check-text.mjs`) that fails on a sentence written in a component. The window's language is announced to the browser.
  The English the app shows is the same, except that numbers have the grouping of their language (token counts were written with French spaces, and are `12,345` now) and money has thousands separators.
- A coverage report per crate in CI, with the first numbers and what they show ([testing](docs/testing.md#coverage)).
- `ranzip-bench`: a data folder of realistic size (10,000 runs, a million events, 50,000 pieces of documents) built through the real stores and timed, with a tenth of it checked in CI against limits ([testing](docs/testing.md#benchmarks)).
- Fuzzing: `fuzz/` has 14 targets for every reader of text or bytes from outside, with a seed corpus, and a weekly workflow runs them ([testing](docs/testing.md#fuzzing)).
- CI audits the dependencies (`cargo deny`, `npm audit`) and runs CodeQL.
- The [engineering guidelines](docs/engineering-guidelines.md) and `AGENTS.md`: the rules every change follows, with where
  Ranzip enforces each and the gaps that are still open. The pull request template carries their checklist.

## [0.9.0] - 2026-11-22

**Workforce**: your agents in an organisation, with levels of autonomy and weekly budgets ([guide](docs/workforce.md)).

### Added
- Workers: an agent with a role, a department, someone to answer to, a level, a weekly budget, a time for each task and what always asks. Every chain ends at you, and a worker cannot be freer or
  spend more than the one it reports to ([ADR-0038](docs/adr/0038-workers-are-records-over-agents.md)). Database schema 8.
- Autonomy decided by the policy: Suggest records a proposal instead of running a call, Ask asks for every change, and Notify, Budgeted and Full let a call that only the default would hold run, recorded with
  its arguments. A tool a person must approve, an explicit rule and the worker's own list always ask. Budgets narrow the run, and a spent week starts it at Ask
  ([ADR-0039](docs/adr/0039-autonomy-is-decided-by-the-policy.md)).
- A virtual manager plans the week and writes the report with the new `org.team` tool, on demand or on a schedule that is off until you turn it on. Plans, reports, proposals, unattended calls and budget
  warnings reach a new section of the Inbox.
- Figures from real data: open tasks, the share done on time (a task now remembers the day it went to Done), the latest eval, spend this week without counting anything twice, and what waits for a person.
- `ranzip org` and `ranzip worker`; the workforce ticker runs in the app and under `ranzip serve`; `tools/live-tests.sh workforce`: 28 checks through the real command line.
- The Workforce screens: the org chart, a list, the activity, the worker panel and page, *Hire a worker* and *Org settings*; kit `OrgChart`, `WorkerCard`, `AutonomyDial`, `MetricTile` and `LogStream`; a
  status dot on avatars. The design system gained these screens (logged in `design/local-additions.md`).

## [0.8.0] - 2026-11-21

**Projects**: tasks for you and your agents, on a board, a list and a timeline ([guide](docs/projects.md)).

### Added
- Projects and tasks, with keys (`OPS-38`), four fixed lanes, priority, who has them, progress, dates, dependencies, links, deliverables and a history. A task given to an agent or a team starts an
  ordinary run when it moves to *In progress*; a finished run sends it to *Review* with the answer as a deliverable, a failed run says so, and a task waits for the tasks it depends on
  ([ADR-0036](docs/adr/0036-projects-and-tasks-are-records-that-create-runs.md)). Database schema 7.
- A manager: an agent that plans a project through the tools `tasks.list`, `tasks.get`, `tasks.create`, `tasks.update`, `tasks.move` and `tasks.comment`. Every write asks, a move asks a person who is
  looking, and the grant is one project. A task's own run can report progress and add deliverables with `task.*`, on that task only
  ([ADR-0037](docs/adr/0037-project-tools-and-the-manager.md)).
- `ranzip project` and `ranzip task`; the task ticker runs in the app and under `ranzip serve`; `tools/live-tests.sh projects`: 17 checks through the real command line.
- The Projects screens: the index, the board (drag with the pointer or the keyboard), the list, the timeline with dependency arrows, deliverables, history and the task drawer; kit `TaskCard`,
  `TaskBoard`, `Timeline`, `AvatarStack` and a round avatar for people; tasks that need you in the Inbox; tasks in ⌘K search; *From task* on a run. The design system gained these screens and the
  timeline arrows (logged in `design/local-additions.md`).

### Fixed
- A write that read before it wrote could fail with "database is locked" when the engine wrote at the same moment; project writes now wait for each other.

## [0.7.0] - 2026-11-21

**Workflows**: triggers, steps and people joined into a graph that runs by itself and stops where a person must decide ([guide](docs/workflows.md)).

### Added
- Workflows are versioned graphs (a draft and published versions, a hash, rollback as a new version, and a readable diff) that create ordinary runs through the hub
  ([ADR-0033](docs/adr/0033-workflows-are-versioned-graphs-that-create-executions.md)). Steps: agent, team, condition, loop, wait, approval, question, message (Slack, Discord) and HTTP request.
  Values pass with `{{…}}` templates that fail loudly, and conditions use a small safe expression language. Database schema 6.
- Triggers: schedules (every N minutes, at times on chosen days, or cron, in a time zone), webhooks (a secret address, an optional signature, 1 MB cap, off by default), agent and team runs that
  ended, and another workflow ending, with a chain cut at 4. They run in the app while it is open or under the new **`ranzip serve`**; a schedule missed while nothing ran is recorded, not
  replayed ([ADR-0034](docs/adr/0034-the-workflow-host-and-triggers.md)).
- People: approvals and questions are waits bound to a fingerprint of what was shown, with time-outs and an optional Slack reminder. Actions ask first; a step that runs without asking is confirmed
  when publishing and the version records it. An action interrupted by a stop asks instead of repeating ([ADR-0035](docs/adr/0035-people-steps-and-unattended-actions.md)).
- `ranzip workflow` (list, show, create, edit, import, export, versions, diff, publish, rollback, enable, run, runs, answer, webhook, templates…), `.workflow.json` files, and three starters.
- The Workflows screens (list, editor with a canvas, run view), kit `TriggerChip`, `WorkflowNode` and `WorkflowCanvas`, workflow waits in the Inbox, *Run as › Workflow* and *Save as workflow* in New run,
  and Settings › General for webhooks. The design system gained the *Workflow run* screen (logged in `design/local-additions.md`).
- `tools/live-tests.sh workflows`: 17 checks through the real command line, including a signed webhook against `ranzip serve`.

## [0.6.1] - 2026-11-21

**Design system v3**: the app follows the design system strictly, and every later phase will.

### Added
- The design system is vendored in `design/` (tokens, a specification for each component, the surfaces of the product and 17 assembled screens as images) and is the contract
  for every screen ([ADR-0032](docs/adr/0032-design-system-v3-is-the-contract.md)).
- `tools/design-tokens.mjs` writes the tokens of `app.css` from `design/tokens.json` (`--check` in the gates and CI), and `tools/check-design.mjs` fails on colour literals,
  arbitrary values for colour, type, radius, shadow and duration, transitions over 200 ms and emoji in the interface. New tokens: chart series, workflow node kinds and task
  priorities, plus twenty icons for the phases to come.
- Kit: `BrandMark` and `HealthGrid`; every other component corrected to its specification (Tabs underlined, Badge, Chip, Switch, Segmented, Card, Callout, Stat, Stepper, Kbd, Avatar,
  EmptyState and the primary button's surface).
- An **Inbox** with everything waiting for a person (tool approvals anywhere in a tree of runs, and servers whose tools or sign-in need a review) and an approvals bell that opens it.
- A **Runs** page, **Documents** and **Settings** (General, Appearance, About) as screens of their own, ⌘N for a new run, and spend today and runs in progress at the foot of the sidebar.
- Run screen: the stat row, tabs for Work tree, Steps, Events, Context and Cost, and a *This run* panel. New run: *Run as* plain, agent or team, chips that mark what asks, where the
  conversation goes, and *Before you start*. Providers: a models table. Memory: *To approve*. Integrations: failures and an attention filter. Agent chat: a rail with the team and the cost.

### Changed
- The sidebar follows the design system's groups (Work, Organisation, Connect, Operate) and lists only what has shipped. Documents moved out of Memory, and Teams out of the Agents switch.
- Attention counts and the *asks* mark pass WCAG AA contrast; "Review" names what it opens. [Known differences](docs/design-system.md#known-differences) from the design system's screens are listed with their reasons.
- The roadmap details phases 7 to 11 from the design system's screens.

## [0.6.0] - 2026-11-20

**Multi-Agent Orchestration**: agents that ask other agents, without ever being allowed more than the one who asked.

### Added
- **Delegation** with the `agents.delegate` tool: one to eight tasks per call, run at the same time, up to three levels deep and 32 runs below a root. Each task can carry
  structured input, an expected output (a JSON Schema), notes and workspace patterns. The parent receives, per task, the answer, the structured result, steps, tool calls, cost
  and the child's id. A child that failed or was cancelled is **reported**, not raised.
- A new lifecycle state, **`waiting_for_children`** (eleven states, fifteen triggers): a parent that waits holds no worker, so nested delegation cannot deadlock. Recovery reconciles
  parents whose children finished while Ranzip was stopped; a call is never delegated twice.
- Rules that only **shrink** down the tree: a child's grants are its agent's grants intersected with the parent's; the parent's remaining cost, tokens and tool calls are split
  among the children and rolled up when they finish; loops, archived agents and models the parent may not use are refused with a reason.
- **Approvals rise to the root**: a sub-run's approval keeps the whole tree waiting and is answered from the run you started (`ranzip approve ROOT`, the app's *Waiting in the tree*).
  **Cancelling a root cancels its tree.**
- **Teams**: a lead and the agents it may ask, run with `ranzip run --team`, from the app, or over MCP. The lead's instructions get an `<available_agents>` index. A ready-made
  **research desk** (`research-lead`, `researcher`, `writer`) installs only what is missing.
- Evaluations: a `delegated` check, and the whole tree refuses approvals during an evaluation.
- **Command line**: `ranzip team …`, `run --team`, `tree`, `list` of root runs (`--all` for every run), `show` with sub-runs, a follow view that merges the streams of sub-runs.
- **MCP**: `team` on `ranzip.run_agent`, teams in `ranzip.agents`, sub-runs in `ranzip.status`.
- **Desktop**: delegation cards in the chat with live text and inline approvals, a *Work tree* card and *Waiting in the tree* approvals in the run view, the Teams gallery, team page and
  editor, teams in *Run as* and ⌘K, and a sub-run count in the run list. Design system: TreeView, DelegationCard and Sparkbar.
- Database schema 5 (`parent` and `root` on executions, with indexes, and a `teams` table). A 0.5 database upgrades in one transaction.
- `tools/live-tests.sh orchestration`, and the guides [orchestration](docs/orchestration.md) and [teams](docs/teams.md), with ADRs 0029 to 0031.

### Fixed
- The in-memory repository now honours the agent filter like the SQLite one.
- An agent's versions list is shown newest first in the command line and the app.

## [0.5.0] - 2026-11-19

The **AI Agent Engine**: reusable agents that you can version, evaluate and trust to change.

### Added
- **Agents**: a name and face, instructions, skills, tools and access, memory of their own, the models they may use and limits. Stored in the database, **versioned**
  (a new version only when the content changed; rollback writes a new version) and exported and imported as one deterministic Markdown file. A run made by an
  agent records the agent, version and hash, and can only **narrow** the agent's grants, limits and memory.
- **Skills** in the open **Agent Skills** format (`SKILL.md` plus files), content-addressed in a library, pinned by hash, loaded on demand with `skill.load`,
  `skill.read` and `skill.run`; scripts run only in the WebAssembly sandbox with the skill mounted read-only. Imports from a folder or a zip are bounded and atomic.
- An **agent memory scope**: facts only one agent sees, approved by a person like every memory.
- A **model allow-list** per agent, enforced by the router (a fallback can never leave it) and again by the runtime.
- **Live text**: answers appear as they are written (Anthropic, OpenAI chat and responses, Gemini, Ollama), through a `TextSink` and `ExecutionEngine::live()`;
  never stored.
- **Evaluations**: deterministic checks (text, regex, JSON Schema, tools, steps, cost), an optional judge with a rubric, runs per version and model, comparison
  (fixed, broke), and a safe way to run them (no writes, no approvals, not recorded as past work).
- Four **starter agents** (researcher, code reviewer, data analyst, writer), each with a skill and an evaluation suite.
- **Agents over MCP**: `ranzip.agents`, and `ranzip.run_agent` with `--allow-runs`, limited to what the server's flags allow (new `--allow-access`).
- **Command line**: `ranzip agent …`, `ranzip skill …`, `ranzip eval …`, `ranzip run --agent`, `ranzip list --agent`, `ranzip memory --scope agent:<name>`.
- **Desktop**: the Agents gallery and agent page (chat with live text, tool cards and inline approvals; definition; skills; versions with a diff and rollback;
  evals with a score matrix; memory), a *Run as* picker in New run, an *agent · vN* chip in the run view, and an Agent filter in Memory.
- **Design system**: Avatar, Markdown (safe, never raw HTML), ChatBubble, Composer, ToolCallCard, ScoreMatrix and VersionTimeline.
- Database schema 4 (agents, versions, skills, evaluations, and an agent column on executions).

### Changed
- `ModelGateway` gained `generate_live`, and the engine contract `live()`, both with defaults, so existing gateways keep working.
- `ranzip mcp serve` always offers `ranzip.agents`.

### Security
- A skill's `allowed-tools` is shown and never granted; skill scripts have no network and no workspace.
- An agent file or skill cannot widen what a person allowed: grants only narrow, and an import whose pinned skill is missing is refused.
- Markdown from a model is rendered as a tree, never as HTML; only http, https and mailto links open.

## [0.4.0] - 2026-11-19

The **Tool & Integration Engine**: Ranzip reaches the outside world, and you decide how far.

### Added
- **MCP client** for both protocol eras (the 2026-07-28 stateless revision and the handshake revisions up to 2025-11-25), over
  stdio and Streamable HTTP, with OAuth 2.1 (PKCE, protected-resource and authorization-server metadata, dynamic client
  registration, refresh) and tokens in the keychain. Tool definitions are **pinned**; a changed description withdraws the tool
  until you review it; runs keep the definitions they started with. Servers are off until confirmed, every MCP tool asks first,
  sampling, elicitation and roots are refused. A reviewed catalogue, import from Claude Desktop, VS Code and Cursor.
- **Native integrations**: `http.get`/`http.request` (SSRF-guarded), signed outbound `webhook.send`, GitHub, GitLab, Jira, Slack,
  Discord, SQLite (read-only) and Postgres (verified TLS, read-only transactions), behind grants per resource; connections with
  tests and secrets in the keychain.
- **Code sandbox**: JavaScript (QuickJS) and Python (CPython for WASI, downloaded and checksum-verified) in WebAssembly, with no
  network and limits on memory, time, output and scratch files; the workspace is mounted read-only only when granted.
- **`ranzip mcp serve`**: Ranzip's memory, documents and past work over MCP on standard input and output, read-only and lock-free
  by default; `--allow-runs` adds `ranzip.run`, `ranzip.status` and `ranzip.result` (approvals stay in Ranzip).
- **Command line**: `ranzip mcp …`, `ranzip connect …`, `ranzip sandbox …`, and `--allow-http`, `--allow-repo`, `--allow-jira`,
  `--allow-chat`, `--allow-db`, `--allow-code` on `run`. `ranzip tools` shows every tool and where it comes from.
- **Desktop**: the Integrations screens (connected servers with live state, catalogue, connections, sandbox), a server drawer to
  review tools and changes, guided add/connect/import flows, a servers-and-services picker in New run, approval cards for MCP
  tools, web requests, repositories and tickets, messages, SQL and code, and a command palette (⌘K).
- **Design system v2**: depth tokens, glass, motion, and the Drawer, CommandPalette, BrandLogo, StatusPill, CodeBlock, DiffView,
  Stepper, KeyValue and ToggleRow components. Brand marks are CC0 Simple Icons ([NOTICE](NOTICE.md)).
- Database schema 3 (servers, tool pins, connections); events carry the tool's source, and approvals the pinned definition hash.
- `tools/live-tests.sh integrations`: the real command line against real servers.

### Changed
- `ranzip tools` lists more than the built-in tools; commands that change integrations lock the data folder like the other
  writing commands.
- The tool registry can change while Ranzip runs; an execution pins the tools it was offered.

### Security
- A Postgres connection that asks for verified TLS no longer falls back to plain text when the server does not offer it.
- See SECURITY.md for the model of MCP servers, integrations and the sandbox.

### Known limits
- A stdio MCP server runs as you without a sandbox. Postgres is tested against a real server in CI, not locally. Legacy HTTP
  MCP servers do not push tool-list changes live (they are seen at start or on refresh). HTTP+SSE (2024-11-05) and MCP client
  ID metadata documents are not supported; Slack and GitHub OAuth need a pre-registered client id (the catalogue uses a token for
  GitHub). Python is the 3.12 build of December 2023. MCP messages over SSE are limited to 1 MB. The catalogue has eleven entries.

## [0.3.0] - 2026-11-17

The **Context & Memory Engine**: Ranzip remembers, and you decide what.

### Added

- **Memory** in four kinds: the **conversation** (earlier runs of the same conversation), **facts and preferences**, **documents**
  and **past work**, each with its own share of the context budget. Scopes: global, project, conversation. See [memory](docs/memory.md).
- **A model proposes, a person approves.** `memory.remember` can never be approved automatically (the engine refuses it, so
  `--approve yes` leaves the run waiting); `memory.search`, `knowledge.search` and `history.search` are read-only.
- **Hybrid search**: SQLite FTS5 (BM25) always, plus vectors when an embeddings model is chosen (Ollama, OpenAI, Gemini), fused by
  reciprocal rank fusion with a relevance gate so unrelated questions find nothing.
- **Frozen recall per run**: what was retrieved is saved and every step and resume sends the same text; the run view and
  `ranzip show --context` show the facts, exchanges and document pieces used and what each part cost.
- **Documents**: folders of text, code, HTML and PDF (text layer; no OCR), respecting `.gitignore`, skipping private files,
  cut into pieces with citations, synced on demand with progress, cancel and resume. See [documents](docs/knowledge.md).
- **Token calibration**: real usage from providers teaches a factor per model, replacing characters ÷ 4 (`ranzip calibration`).
- **Command line**: `memory`, `knowledge`, `embeddings`, `calibration`, `show --context`, and `run --no-memory --no-knowledge
  --no-conversation`; `--conversation` now carries earlier runs forward.
- **Desktop app**: a Memory screen (facts, documents, past work), a layout for approving a proposal, memory switches and Continue,
  a Context panel in the run view and an Embeddings card in Providers & keys.
- **Design system** for the desktop app: tokens, Light (default), Dark and System themes, bundled Inter and JetBrains Mono, a typed
  component kit, an app shell with a custom toolbar, and a Design system screen. See [design system](docs/design-system.md).
- Research, five ADRs (0013 to 0017) and opt-in live tests (`tools/live-tests.sh embeddings`).

### Changed

- The context builder keeps the start of the prompt stable: when any part is dropped while provider-native turns are being
  replayed, the history is treated as edited (fixes a latent cache and signature problem).
- Database schema 2 (opening a 0.2 database upgrades it). The demo model picks the task, not memory messages.

### Security

- Memory never enters without approval; retrieved text is untrusted data; a cloud embeddings model needs an explicit opt-in and
  receives your text; deleting a fact or folder removes it from every table and saved context (not from transcripts or providers).

## [0.2.0] - 2026-11-15

The **AI Provider Engine**: real models behind the same runtime.

### Added

- **Providers**: Anthropic (Messages API), OpenAI (Responses API), OpenAI-compatible servers (Chat Completions: OpenRouter,
  Groq, vLLM, LM Studio) and Google Gemini, all over raw HTTPS, plus **Ollama** for local models (native API, real
  context length and capabilities discovered).
- **Credentials** in the system keychain (or environment variables); `ranzip provider set-key` reads from a hidden prompt.
  Keys never reach files, the database, events, logs or the interface.
- **Routing**: `provider/model`, aliases and `route:<name>` from `providers.toml`, ordered candidates with capability and
  context filters, **fallback** on provider failures with cooldowns, route phases (start, continue, retry) and `--local-only`.
- **Catalogue** with context windows, limits, capabilities and prices (as of 2026-11-15), overridable in `providers.toml`.
- **Runtime awareness**: the context budget comes from the model's window; usage counts cache and reasoning tokens; cost in
  millionths of a dollar when the price is known; `execution.model.fallback` events; provider and model per step.
- **Native turn replay** so providers that bind reasoning to the conversation (Anthropic thinking, Gemini thought
  signatures, OpenAI reasoning items) keep working across tool calls.
- **Command line**: `--model`, `--local-only`, `models [--available]`, `provider list|set-key|remove-key|test`, `route list`.
- **Desktop app**: a model picker, a Providers & keys screen, and the model and provider of every step in the run view.
- **Tests**: mock-server suites for every adapter (no network in CI) and opt-in live tests (`tools/live-tests.sh`).
- Documentation: [providers guide](docs/providers.md), research and four new ADRs (0009 to 0012).

### Changed

- `--model` accepts any model reference, not only `demo` and `script:<file>`. With no `--model`, a run uses the `default`
  alias, or Anthropic when it has a key, and the demo model otherwise, so 0.1 commands behave as before.
- Secrets and redaction moved to `ranzip-core` (still re-exported by `ranzip-runtime`).

### Known limits

- **Data leaves the computer** when a cloud provider is used; `--local-only` forbids it.
- Answers arrive complete; text is not shown live yet.
- Verified against a real server only for Ollama (qwen3:1.7b, including a forced fallback and a whole tool loop). The
  Anthropic, OpenAI and Gemini adapters are verified against mock servers built from their documentation, and their live
  tests run when you store a key.
- Installers are still **not signed or notarized**.

## [0.1.0] - 2026-11-15

The first release: the **Harness Runtime**, a command line and a minimal desktop app. No real model provider yet; the
runtime is driven by simulated models.

### Added

- **Executions** with a strict, validated lifecycle (`created`, `queued`, `running`, `waiting_for_model`,
  `waiting_for_tool`, `waiting_for_approval`, `paused`, `completed`, `failed`, `cancelled`).
- **The execution loop**: context building from ordered, budgeted sources; model calls behind a provider-neutral
  `ModelGateway`; retries with backoff; timeouts; limits on iterations, tool calls, tokens, cost and working time;
  cancel, pause and resume; validation of final answers, including structured output against a JSON Schema.
- **Tools**: an MCP-shaped contract, a registry, and an executor with schema validation, timeouts and output caps.
- **Permissions and policy**: deny-by-default grants, a policy engine evaluated when a call runs, and **human approval**
  that suspends an execution and is bound to the exact call it names.
- **Prompt-injection containment**: tool output is labelled untrusted and cannot change grants or policy.
- **Events**: an ordered, versioned, persisted stream that can be replayed and followed live without gaps.
- **Persistence and recovery** on SQLite: atomic commits, checkpoints, leases, idempotent creation, and crash recovery
  that never repeats a finished tool and asks a person before repeating one that is not safe to repeat.
- **Observability**: trace spans named after the OpenTelemetry GenAI conventions, secret redaction, and an execution
  summary with step timings and usage.
- **Simulated models**: scripted, failure-injecting and a rule-based demo model.
- **Built-in demo tools**: clock, calculator, text statistics, a per-tenant notebook, and file tools confined to a workspace.
- **`ranzip` command line**: `run`, `list`, `show`, `events`, `approve`, `deny`, `cancel`, `resume`, `recover`, `tools`,
  `data-dir`, with JSON output and exit codes.
- **Desktop app** (Tauri 2, Svelte 5): runs list, new run form, live run view with an approval card, pause, resume and cancel.
- CI on Linux, macOS and Windows, and a release workflow for installers, command line archives and checksums.
- Documentation, eight architecture decision records, and a comparison of the agent runtimes studied.

### Known limits

- Installers are **not signed or notarized**, and there are no automatic updates yet.
- File tools confine paths; there is no sandbox for tools that run code, and no such tool exists yet.
- Token counts are estimates until real providers arrive.
- One program at a time per data folder; no accounts or shared store.
