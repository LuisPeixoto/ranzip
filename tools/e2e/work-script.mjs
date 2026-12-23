// What the fake model says while a small system is taken from the request to the delivered branch: the interview, the plan, the
// requirements and screens, a change before Start, the build, a question, an envelope that is spent, a reported problem, the review,
// the proofs and the hand-over. The build leaves a file with an account and its password and removes it later, so that the delivered
// history can be checked for it. Used by the end-to-end scenario and by a rehearsal of the phase 28 script.

/** What the person types and reads on the way. */
export const WORDS = {
  request: "Build a system to book meeting rooms.",
  question: "Who books the rooms, and who manages them?",
  reply: "Staff book rooms and one admin manages them. No payments.",
  title: "Room bookings",
  change: "Put the admin screen first.",
  ask: "May a booking be longer than one hour?",
  answer: "No, one hour at most.",
  problem: "A booking of zero minutes is accepted.",
  reason: "Nobody can ask for one from the screens.",
  done: "Rooms can be booked, with the check passing.",
  secret: "p4ssw0rd-of-the-test-account",
};

export const SCREENS = ["book.html", "index.html", "rooms.html"];

const REQUIREMENTS = `# Room bookings

## Users and roles

- Staff book rooms; an admin manages them.

## Data

- Rooms, bookings.

## Rules

- Two bookings of one room never overlap.

## Requirements

## R1 — Book a room

- R1.1 Staff pick a room and a time.
- R1.2 An overlapping booking is refused with a reason.

## R2 — Manage rooms

- R2.1 The admin adds and removes rooms.

## Out of scope

- Payments.
`;
const PLAN = "# Plan\n\nBuild the booking list first, then the overlap rule with a check for R1.2, then the room admin screens.\n";
const INDEX = "| Requirement | Screens |\n| --- | --- |\n| R1 | index.html, book.html |\n| R2 | rooms.html |\n";
const screen = (title) => `<!doctype html><html><head><title>${title}</title></head><body><h1>${title}</h1><a href="book.html">Book</a> <a href="rooms.html">Rooms</a></body></html>\n`;
const DECISIONS = "# Decisions\n\n## D1 — One file\nOwner: chief-architect\nBased on: docs/requirements.md, docs/plan.md\nDecision: Keep rooms and bookings in one file.\nWhy: One office.\n\n## Conflicts\nNone.\n\n## Assumptions\n- One process writes.\n";
const API = "| Id | Method | Path | Input | Output | Errors | Requirements |\n|---|---|---|---|---|---|---|\n| A1 | POST | /bookings | {room, time} | 201 | 409 | R1.1 |\n";
const DATA = "## E1 — Booking\n| Field | Type | Required | Rules |\n|---|---|---|---|\n| room | string | yes | exists |\n";
const task = (id, title, files, more) => ({ id, title, owner: "software-engineer", acceptance: ["the check passes"], files, estimate: { steps: 8, tool_calls: 12 }, ...more });
const TASKS = JSON.stringify({
  tasks: [
    task("T1", "Keep bookings", ["src/store.js"], { requirements: ["R1.2", "R2.1"], provides: ["E1"] }),
    task("T2", "Book a room", ["src/server.js"], { depends_on: ["T1"], requirements: ["R1.1"], provides: ["A1"], uses: ["E1"] }),
  ],
});

const say = (text) => ({ say: text });
const call = (tool, args = {}) => ({ call: [tool, args] });
const write = (path, content) => call("workspace.write", { path, content });
const run = (program, ...args) => call("exec.run", { program, args });
const delegate = (agent, text, more = {}) => call("agents.delegate", { tasks: [{ agent, task: text, ...more }] });
const progress = (id, title, status) => call("work.progress", { activities: [{ id, title, owner: "software-engineer", status }] });

/** The lanes for a work on the empty repository at `repository`. */
export function lanes(repository) {
  const brief = {
    summary: "A system to book meeting rooms.",
    users: ["Staff"],
    roles: ["Staff book; the admin manages rooms."],
    data: ["Rooms and bookings."],
    rules: ["No overlapping bookings."],
    out_of_scope: ["Payments."],
    interface: true,
  };
  const envelope = {
    max_cost_micros: 5_000_000,
    max_active_minutes: 30,
    max_rounds: 2,
    max_agents: 2,
    agents: ["software-engineer", "code-reviewer"],
    access: ["read:*", "write:*", "exec:workspace", "review:code"],
    commands: [["node", "tests/check.mjs"]],
    hosts: [],
    disk_mb: 512,
    permissions: "contained",
  };
  const design = { op: "design_work", brief, title: WORDS.title, goal: WORDS.request, criteria: ["the check passes"], kind: "software", repository, new_repository: false, envelope };

  const architecture = () => [delegate("chief-architect", "Close the design.", { files: ["docs/requirements.md", "docs/plan.md"] }), call("work.stage_done"), say("The plan is ready.")];
  const architect = () => [
    // An architect may decide only on what it read.
    call("workspace.read", { path: "docs/requirements.md" }),
    call("workspace.read", { path: "docs/plan.md" }),
    write("docs/architecture/decisions.md", DECISIONS),
    write("docs/architecture/api.md", API),
    write("docs/architecture/data-model.md", DATA),
    write("docs/architecture/tasks.json", TASKS),
    say("The design is closed."),
  ];

  const coordinator = [
    // Requirements.
    write("docs/requirements.md", REQUIREMENTS),
    write("docs/plan.md", PLAN),
    call("work.stage_done"),
    say("The requirements and the plan are written."),
    // Screens.
    ...SCREENS.map((name) => write(`docs/screens/${name}`, screen(name === "index.html" ? "Room bookings" : name === "book.html" ? "Book a room" : "Rooms"))),
    write("docs/screens/index.md", INDEX),
    call("work.stage_done"),
    say("The screens are drawn."),
    ...architecture(),
    // The change asked for before Start.
    write("docs/plan.md", `${PLAN}\nThe admin screen comes first, as asked.\n`),
    call("work.stage_done"),
    say("Changed the plan."),
    ...architecture(),
    // Build, first round: both tasks, a problem, a question.
    delegate("software-engineer", "Keep the bookings.", { plan_task: "T1" }),
    progress(1, "Keep bookings", "done"),
    delegate("software-engineer", "Serve a booking.", { plan_task: "T2" }),
    progress(2, "Book a room", "done"),
    call("work.problem", { action: "record", severity: "high", text: WORDS.problem }),
    call("work.ask", { question: WORDS.ask, options: ["Yes", WORDS.answer] }),
    say("Both tasks are built. One question is open."),
    // Second round: the test data is removed. The envelope's two rounds are then spent.
    run("rm", "data/users.json"),
    say("The test account is removed. The review and the proofs are still to do."),
    // Third round, after the envelope is widened.
    delegate("code-reviewer", "Read the change and give your verdict."),
    call("work.prove", { criteria: ["R1.1", "R1.2", "R2.1"], command: { program: "node", args: ["tests/check.mjs"] } }),
    run("node", "tests/check.mjs"),
    call("work.deliver", { summary: WORDS.done, evidence: ["call_3_0"] }),
    say(WORDS.done),
  ];

  const engineer = [
    write("src/store.js", "export const bookings = [];\nexport const free = (room, time) => !bookings.some((b) => b.room === room && b.time === time);\n"),
    write("tests/check.mjs", "import { readFileSync } from 'node:fs';\nif (!readFileSync('src/store.js', 'utf8').includes('export const free')) process.exit(1);\nif (!readFileSync('src/server.js', 'utf8').includes('201')) process.exit(1);\n"),
    write("data/users.json", JSON.stringify([{ email: "ana@example.test", password: WORDS.secret }])),
    say("The bookings are kept."),
    write("src/server.js", "import { bookings, free } from './store.js';\nexport const book = (room, time) => (free(room, time) ? (bookings.push({ room, time }), 201) : 409);\n"),
    say("A room can be booked."),
  ];
  // `data/users.json` is what testing by hand leaves behind: the team removes it later, and it must not be in the delivered history.

  return [
    { name: "chief-architect", match: /You are the chief architect/, turns: [...architect(), ...architect()] },
    { name: "code-reviewer", match: /You review code the way/, turns: [call("review.diff"), call("review.verdict", { verdict: "approve", summary: "It does what was asked." }), say("Approved.")] },
    { name: "software-engineer", match: /You write code the way/, turns: engineer },
    { name: "coordinator", match: /You are the coordinator of one piece of work/, turns: coordinator },
    {
      name: "assistant",
      match: /You are the Ranzip assistant/,
      turns: [say(WORDS.question), call("plan.propose", { title: "A room booking system", steps: [{ operation: design }] }), say("The plan waits for you.")],
    },
  ];
}
