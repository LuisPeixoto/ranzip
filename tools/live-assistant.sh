#!/usr/bin/env bash
# Checks of the assistant through the real `ranzip` command line in a throwaway data folder. Nothing here uses your accounts, your keychain
# or your data folder, and the model is a script, so nothing leaves this computer. Run it with `tools/live-tests.sh assistant`.
#
#   scripted   always: the assistant answers and proposes a plan and changes nothing; a plan cannot be approved from a pipe or with a
#              flag; a person at a terminal approves what they were shown and it is applied; a step that asks again waits for its own
#              answer and a refusal leaves it undone; a plan can be rejected and stopped without a terminal; the same facts as JSON;
#              and `ranzip mcp serve` offers the assistant only when asked, and a client that cannot ask approves nothing.
#
# A plan is approved here through `RANZIP_TEST_TERMINAL=1`, which only a debug build (this script builds one) honours: it makes what is
# typed count as typed by a person at a terminal. A release build has no such switch.
set -uo pipefail
cd "$(dirname "$0")/.."

cargo build -q -p ranzip-cli || { echo "could not build ranzip" >&2; exit 1; }
Z="$PWD/target/debug/ranzip"
WORK="$(mktemp -d)"
export RANZIP_HOME="$WORK/home" RANZIP_SECRETS=env RANZIP_TEST_SECRETS_FILE="$WORK/secrets.json"
trap 'rm -rf "${WORK:?}"' EXIT

pass=0; fail=0
ok()  { echo "  ok    $1"; pass=$((pass + 1)); }
bad() { echo "  FAIL  $1"; fail=$((fail + 1)); [ -n "${2:-}" ] && echo "$2" | sed 's/^/        /' | head -30; }
run() { OUT="$("$@" 2>&1)"; RC=$?; }
has() { echo "$OUT" | grep -q -- "$1"; }
typed() { local line="$1"; shift; OUT="$(echo "$line" | RANZIP_TEST_TERMINAL=1 "$@" 2>&1)"; RC=$?; }

# A scripted model that reads a little, proposes a plan with these steps, and says so.
script() {
  python3 - "$WORK/$1.json" "$2" <<'PY'
import json, sys
steps = [{"operation": op} for op in json.loads(sys.argv[2])]
turns = [
  {"call": {"calls": [{"tool": "agents.list", "arguments": {}}]}},
  {"call": {"calls": [{"tool": "plan.propose", "arguments": {"title": "A plan", "steps": steps}}]}},
  {"say": "The plan waits for you."},
]
json.dump(turns, open(sys.argv[1], "w"))
PY
}
plan_id() { "$Z" plan list --json | python3 -c "import json,sys; print(json.load(sys.stdin)[0]['id'])"; }

"$Z" agent add --template writer >/dev/null 2>&1

echo "== the assistant answers and proposes, and changes nothing"
script shop '[{"op": "create_project", "key": "SHOP", "name": "Shop"}]'
run "$Z" assistant "Set up a shop" --model "script:$WORK/shop.json"
if [ $RC -eq 0 ] && has "The plan waits for you" && has "key: SHOP" && has "ranzip plan approve"; then ok "it answered, showed the plan and said how to approve it"; else bad "ask" "$OUT"; fi
run "$Z" project list
if ! has "SHOP"; then ok "proposing changed nothing"; else bad "nothing changed" "$OUT"; fi
PLAN="$(plan_id)"

echo "== nobody approves from a pipe, and a flag does not approve"
run bash -c "echo y | \"$Z\" plan approve $PLAN"
if [ $RC -ne 0 ] && has "needs you at a terminal"; then ok "a pipe cannot approve"; else bad "pipe" "$OUT"; fi
run "$Z" plan approve "$PLAN" --yes
if [ $RC -eq 2 ]; then ok "there is no --yes"; else bad "--yes" "$OUT"; fi
typed n "$Z" plan approve "$PLAN"
if [ $RC -eq 3 ] && ! "$Z" project list 2>&1 | grep -q SHOP; then ok "a no at the terminal approves nothing"; else bad "no" "$OUT"; fi

echo "== a person at a terminal approves what they were shown"
typed y "$Z" plan approve "$PLAN"
if [ $RC -eq 0 ] && has "key: SHOP" && has "The plan is done"; then ok "the plan was shown, approved and applied"; else bad "approve" "$OUT"; fi
run "$Z" project list
if has "SHOP"; then ok "the project exists now"; else bad "applied" "$OUT"; fi
run "$Z" plan show "$PLAN" --json
if [ "$(echo "$OUT" | python3 -c "import json,sys; d=json.load(sys.stdin); print(d['status'], d['decided_by'].split(':')[0])")" = "done cli" ]; then ok "it is recorded as done, answered by the command line"; else bad "recorded" "$OUT"; fi

echo "== a step that asks again waits for its own answer"
script archive '[{"op": "create_project", "key": "DOCS", "name": "Docs"}, {"op": "archive_agent", "agent": "writer"}]'
run "$Z" assistant "Tidy up" --model "script:$WORK/archive.json"
PLAN="$(plan_id)"
typed y "$Z" plan approve "$PLAN"
if [ $RC -eq 3 ] && has "Step 2 waits for your own answer"; then ok "the plan's yes stopped at the step that asks again"; else bad "waiting" "$OUT"; fi
run "$Z" agent list
if has "writer"; then ok "the agent is not archived yet"; else bad "still there" "$OUT"; fi
run "$Z" plan step refuse "$PLAN" 2
if [ $RC -eq 0 ]; then ok "a refusal needs no terminal"; else bad "refuse" "$OUT"; fi
run "$Z" plan show "$PLAN" --json
if [ "$(echo "$OUT" | python3 -c "import json,sys; d=json.load(sys.stdin); print(d['steps'][1]['status'])")" = "refused" ]; then ok "the step is recorded as refused and was not done"; else bad "refused" "$OUT"; fi

echo "== a plan can be rejected without a terminal"
script nothing '[{"op": "create_project", "key": "NOPE", "name": "Nope"}]'
run "$Z" assistant "Something else" --model "script:$WORK/nothing.json"
PLAN="$(plan_id)"
run "$Z" plan reject "$PLAN"
if [ $RC -eq 0 ]; then ok "rejected"; else bad "reject" "$OUT"; fi
typed y "$Z" plan approve "$PLAN"
if [ $RC -ne 0 ] && ! "$Z" project list 2>&1 | grep -q NOPE; then ok "a plan that was rejected cannot be approved"; else bad "rejected stays rejected" "$OUT"; fi

echo "== the facts as JSON"
run "$Z" plan list --json
if echo "$OUT" | python3 -c "import json,sys; d=json.load(sys.stdin); assert len(d) >= 3 and all('hash' in p for p in d)" 2>/dev/null; then ok "plans list as JSON, each with its fingerprint"; else bad "json" "$OUT"; fi

echo "== the assistant over MCP is offered only when asked"
tools_of() {
  python3 - "$Z" "$@" <<'PY'
import json, subprocess, sys
z, *args = sys.argv[1:]
p = subprocess.Popen([z, "mcp", "serve", *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
def ask(i, method, params): p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params}) + "\n"); p.stdin.flush(); return json.loads(p.stdout.readline())
ask(1, "initialize", {"protocolVersion": "2025-11-25", "capabilities": {}})
names = sorted(t["name"] for t in ask(2, "tools/list", {})["result"]["tools"] if "plan" in t["name"] or "assistant" in t["name"])
p.stdin.close(); p.wait(timeout=10)
print(",".join(names))
PY
}
if [ -z "$(tools_of)" ] && [ -z "$(tools_of --allow-runs)" ]; then ok "a plain server and one that runs offer no assistant"; else bad "not offered" "$(tools_of)"; fi
if [ "$(tools_of --allow-runs --allow-assistant)" = "ranzip.assistant,ranzip.plans" ]; then ok "--allow-assistant offers it and the plans, and no way to answer them"; else bad "offered" "$(tools_of --allow-runs --allow-assistant)"; fi
if [ "$(tools_of --allow-runs --allow-assistant --allow-approvals)" = "ranzip.answer_plan,ranzip.assistant,ranzip.plans" ]; then ok "answering needs --allow-approvals too"; else bad "answer" "$(tools_of --allow-runs --allow-assistant --allow-approvals)"; fi

echo
echo "$pass passed, $fail failed"
[ "$fail" -eq 0 ]
