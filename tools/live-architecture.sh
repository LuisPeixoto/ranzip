#!/usr/bin/env bash
# Checks of architects and plan before code through the real `ranzip` command line in a throwaway data folder. Nothing here uses your
# accounts, your keychain or your data folder, and the model is a script, so nothing leaves this computer. Run it with
# `tools/live-tests.sh architecture`.
#
#   scripted   always: a new system is asked of the assistant; the requirements and the architecture are written; the review shows the
#              tasks and only a person at a terminal starts the build; the build follows the plan and the board follows the build; a
#              change asked for after Start is planned by the architects, waits for its own yes under its hash, and then the plan and
#              the board have it.
#
# Approvals are typed here through `RANZIP_TEST_TERMINAL=1`, which only a debug build (this script builds one) honours: it makes what
# is typed count as typed by a person at a terminal. A release build has no such switch.
set -uo pipefail
cd "$(dirname "$0")/.."

cargo build -q -p ranzip-cli || { echo "could not build ranzip" >&2; exit 1; }
Z="$PWD/target/debug/ranzip"
WORK="$(cd "$(mktemp -d)" && pwd -P)"
export RANZIP_HOME="$WORK/home" RANZIP_SECRETS=env RANZIP_TEST_SECRETS_FILE="$WORK/secrets.json"
trap 'rm -rf "${WORK:?}"' EXIT

# A delegated member asks for the computer's default model: in this folder that is the script too.
mkdir -p "$RANZIP_HOME"
printf '[alias]\ndefault = "sim/script"\n' > "$RANZIP_HOME/providers.toml"

pass=0; fail=0
ok()  { echo "  ok    $1"; pass=$((pass + 1)); }
bad() { echo "  FAIL  $1"; fail=$((fail + 1)); [ -n "${2:-}" ] && echo "$2" | sed 's/^/        /' | head -40; }
run() { OUT="$("$@" 2>&1)"; RC=$?; }
has() { grep -q -- "$1" <<<"$OUT"; }
typed() { local line="$1"; shift; OUT="$(echo "$line" | RANZIP_TEST_TERMINAL=1 "$@" 2>&1)"; RC=$?; }
field() { python3 -c "import json,sys; d=json.load(sys.stdin); print($1)"; }

# The scripts of the model: what each round is answered, in order.
python3 - "$WORK" <<'PY'
import json, sys
work = sys.argv[1]
call = lambda tool, **arguments: {"call": {"calls": [{"tool": tool, "arguments": arguments}]}}
say = lambda text: {"say": text}
write = lambda path, content: call("workspace.write", path=path, content=content)
delegate = lambda agent, task, **more: call("agents.delegate", tasks=[dict(agent=agent, task=task, **more)])
save = lambda name, turns: json.dump(turns, open(f"{work}/{name}.json", "w"))

brief = {"summary": "A system for staff to book meeting rooms.", "users": ["Office staff"], "roles": ["Staff book rooms"],
         "data": ["Bookings"], "rules": ["Bookings never overlap"], "out_of_scope": ["Payments"], "interface": False}
envelope = {"max_cost_micros": 5_000_000, "max_active_minutes": 120, "max_rounds": 20, "max_agents": 3,
            "agents": ["software-engineer", "code-reviewer"], "access": ["read:*", "write:*", "exec:workspace", "review:code"],
            "hosts": [], "disk_mb": 1024, "permissions": "contained",
            "crew": {"software-engineer": ["read:*", "write:*", "exec:workspace"], "code-reviewer": ["read:*", "review:code"]}}
design = {"op": "design_work", "brief": brief, "title": "Room bookings", "goal": "Build the room booking system.",
          "criteria": ["the tests pass"], "kind": "software", "repository": f"{work}/rooms", "new_repository": True,
          "envelope": envelope}
save("propose", [call("plan.propose", title="Room bookings", steps=[{"operation": design}]), say("The plan waits for you.")])

requirements = """# Room bookings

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
"""
plan = "# Plan\n\nKeep the bookings first, then the booking endpoint on top of them, and run the tests of both.\n"
decisions = ("# Decisions\n\n## D1 — One file\nOwner: chief-architect\nBased on: docs/requirements.md, docs/plan.md\n"
             "Decision: Keep rooms and bookings in one file.\nWhy: One office.\n\n## Conflicts\nNone.\n\n## Assumptions\n- One process writes.\n")
api = "| Id | Method | Path | Input | Output | Errors | Requirements |\n|---|---|---|---|---|---|---|\n| A1 | POST | /bookings | {room, time} | 201 | 409 | R1.1 |\n"
data = "## E1 — Booking\n| Field | Type | Required | Rules |\n|---|---|---|---|\n| room | string | yes | exists |\n"
task = lambda i, title, **more: dict(id=i, title=title, owner="software-engineer", estimate={"steps": 6, "tool_calls": 10}, **more)
tasks = [task("T1", "Keep bookings", requirements=["R1.2", "R2.1"], provides=["E1"], acceptance=["overlaps are refused"], files=["src/store.js"]),
         task("T2", "Book a room", depends_on=["T1"], requirements=["R1.1"], provides=["A1"], uses=["E1"], acceptance=["a booking is made"], files=["src/server.js"])]
filtered = tasks + [task("T3", "Filter bookings by room", depends_on=["T1"], uses=["E1"], acceptance=["bookings are filtered"], files=["src/filter.js"])]

save("design", [
    write("docs/requirements.md", requirements), write("docs/plan.md", plan), call("work.stage_done"), say("The requirements are written."),
    delegate("chief-architect", "Close the design."),
    call("workspace.read", path="docs/requirements.md"), call("workspace.read", path="docs/plan.md"),
    write("docs/architecture/decisions.md", decisions), write("docs/architecture/api.md", api),
    write("docs/architecture/data-model.md", data), write("docs/architecture/tasks.json", json.dumps({"tasks": tasks})),
    say("The design is closed."), call("work.stage_done"), say("Planned."),
])
build = lambda n, title, path: [
    delegate("software-engineer", title, plan_task=f"T{n}"), write(path, "export const done = true;\n"), say("Written."),
    call("work.progress", activities=[{"id": n, "title": title, "status": "done"}]), say(f"T{n} is built."),
]
save("build", build(1, "Keep bookings", "src/store.js"))
save("replan", [
    delegate("chief-architect", "Plan the change."), write("docs/architecture/tasks.json", json.dumps({"tasks": filtered})),
    say("The filter is a task of its own."), call("work.stage_done"), say("The change waits for you."),
])
save("quiet", [{"delay": {"ms": 600000, "then": say("Waiting.")}}])
PY

echo "== a new system is asked of the assistant"
run "$Z" assistant "A room booking system" --model "script:$WORK/propose.json"
PLAN="$("$Z" plan list --json | field 'd[0]["id"]')"
typed y "$Z" plan approve "$PLAN" --model "script:$WORK/quiet.json"
ID="$("$Z" work list --json | field 'd[0]["id"]')"
if [ -n "$ID" ]; then ok "the approved plan made a piece of work"; else bad "work" "$OUT"; fi
"$Z" work stop "$ID" >/dev/null 2>&1

echo "== the requirements and the architecture are written before the person is asked"
run "$Z" work continue "$ID" --wait --model "script:$WORK/design.json"
run "$Z" work review "$ID" --json
HASH="$(echo "$OUT" | field 'd["hash"]')"
if [ "$(echo "$OUT" | field 'd["stage"], len(d["tasks"]), d["architects"], d["problems"]')" = "awaiting_approval 2 ['chief-architect'] []" ]; then ok "two tasks, one architect, no problem"; else bad "review" "$OUT"; fi
run "$Z" work review "$ID"
if has "tasks, by who does them" && has "after: T1" && has "what each may reach" && has "assumed: " && has "A1 POST /bookings"; then ok "the review says who does what, after what, with the contracts and assumptions"; else bad "review text" "$OUT"; fi
run "$Z" work start "$ID" --hash "$HASH"
if [ $RC -ne 0 ] && has "at a terminal"; then ok "a pipe cannot start the build"; else bad "pipe start" "$OUT"; fi

echo "== the build follows the plan, and the board follows the build"
typed y "$Z" work start "$ID" --hash "$HASH" --model "script:$WORK/quiet.json"
if [ $RC -eq 0 ]; then ok "a person started it under the hash they read"; else bad "start" "$OUT"; fi
"$Z" work stop "$ID" >/dev/null 2>&1
run "$Z" work continue "$ID" --wait --model "script:$WORK/build.json"
run "$Z" work plan "$ID" --json
PROJECT="$(echo "$OUT" | field 'd["project"]')"
if [ "$(echo "$OUT" | field 'd["states"]["T1"].split(",")[0], d["states"]["T2"].split(",")[0]')" = "done todo" ]; then ok "T1 is done and T2 waits"; else bad "states" "$OUT"; fi
run "$Z" task list "$PROJECT" --json
if [ "$(echo "$OUT" | field 'sorted((t["task"]["work"]["task"], t["task"]["state"]) for t in d)')" = "[('T1', 'done'), ('T2', 'backlog')]" ]; then ok "the project $PROJECT shows the two tasks where they stand"; else bad "board" "$OUT"; fi

echo "== a change after Start is planned, and waits for its own yes"
"$Z" work stop "$ID" >/dev/null 2>&1
run "$Z" work replan "$ID" "Filter the bookings by room."
if [ $RC -ne 0 ] && has "at a terminal"; then ok "a pipe cannot ask for a change"; else bad "pipe replan" "$OUT"; fi
typed y "$Z" work replan "$ID" "Filter the bookings by room." --model "script:$WORK/quiet.json"
"$Z" work stop "$ID" >/dev/null 2>&1
run "$Z" work continue "$ID" --wait --model "script:$WORK/replan.json"
run "$Z" work review "$ID" --json
CHANGE="$(echo "$OUT" | field 'd["change"]["hash"]')"
if [ "$(echo "$OUT" | field 'd["change"]["diff"]["added"], d["change"]["diff"]["affected"], len(d["tasks"])')" = "['T3'] ['T3'] 2" ]; then ok "only the new task is touched, and nothing changed yet"; else bad "change" "$OUT"; fi
typed y "$Z" work replan-approve "$ID" --hash "$(printf '0%.0s' {1..64})"
if [ $RC -ne 0 ] && has "not the change that waits"; then ok "another hash approves nothing"; else bad "stale hash" "$OUT"; fi
typed y "$Z" work replan-approve "$ID" --hash "$CHANGE" --model "script:$WORK/quiet.json"
if [ $RC -eq 0 ]; then ok "a person approved the change they read"; else bad "approve change" "$OUT"; fi
"$Z" work stop "$ID" >/dev/null 2>&1
run "$Z" work plan "$ID" --json
if [ "$(echo "$OUT" | field 'len(d["tasks"]), d["states"]["T1"].split(",")[0]')" = "3 done" ]; then ok "the plan has the new task and keeps what was built"; else bad "plan after" "$OUT"; fi
run "$Z" task list "$PROJECT" --json
if [ "$(echo "$OUT" | field 'len(d)')" = "3" ]; then ok "the board has it too"; else bad "board after" "$OUT"; fi

echo
echo "$pass passed, $fail failed"
[ "$fail" -eq 0 ]
