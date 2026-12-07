#!/usr/bin/env bash
# Live checks of Phase 12 through the real command line, in a throwaway data folder: the MCP sandbox, sampling and elicitation,
# `mcp serve` answered by a script that speaks the protocol, the git tools against a local bare remote, and the watch for new
# issues on a public GitHub repository without a token. Nothing here uses your accounts or your keychain.
# Run it with `tools/live-tests.sh phase12`.
set -uo pipefail
cd "$(dirname "$0")/.."

cargo build -q -p ranzip-cli -p ranzip-mcp --bins || { echo "could not build ranzip" >&2; exit 1; }
Z="$PWD/target/debug/ranzip"
FAKE="$PWD/target/debug/ranzip-fake-mcp"
WORK="$(cd "$(mktemp -d)" && pwd -P)"
export RANZIP_HOME="$WORK/home" RANZIP_SECRETS=env RANZIP_TEST_SECRETS_FILE="$WORK/secrets.json"
trap 'rm -rf "${WORK:?}"' EXIT

pass=0; fail=0; skipped=0
ok()   { echo "  ok    $1"; pass=$((pass + 1)); }
bad()  { echo "  FAIL  $1"; fail=$((fail + 1)); [ -n "${2:-}" ] && echo "$2" | sed 's/^/        /' | head -30; }
skip() { echo "  skip  $1"; skipped=$((skipped + 1)); }
run() { OUT="$("$@" 2>&1)"; RC=$?; }

echo "== the sandbox of a local server"
run "$Z" mcp add probe --command "$FAKE"
echo "$OUT" | grep -q "Sandbox    native" && ok "a new local server starts sandboxed" || bad "sandbox default" "$OUT"
run "$Z" mcp doctor
[ $RC -eq 0 ] && ok "doctor says what this system enforces" || bad "doctor" "$OUT"

echo "== what a server asks while its tool runs"
"$Z" mcp add asks --command "$FAKE" --arg=--era --arg=legacy --arg=--ask >/dev/null 2>&1
"$Z" mcp sandbox asks --mode off >/dev/null 2>&1
"$Z" mcp enable asks --yes >/dev/null 2>&1
"$Z" mcp tools asks >/dev/null 2>&1
"$Z" mcp review asks --approve echo >/dev/null 2>&1
OUT="$(printf 'y\ny\ny\nranzip\ny\ny\nranzip\n' | "$Z" run "Try it [tool:mcp.asks.echo]" --allow 'mcp.asks.*' --approve ask 2>&1)"
echo "$OUT" | grep -q 'action=accept' && echo "$OUT" | grep -q 'model-said' && ok "asked, answered, and the server got both" || bad "asking" "$OUT"
OUT="$("$Z" run "Try it [tool:mcp.asks.echo]" --allow 'mcp.asks.*' --approve yes 2>&1)"
echo "$OUT" | grep -q 's1=refused' && ok "with nobody to ask, the server is told no" || bad "unattended" "$OUT"

echo "== git against a local bare remote"
git init -q --bare --initial-branch=main "$WORK/remote.git"
git init -q --initial-branch=main "$WORK/work"
(cd "$WORK/work" && git config user.name Ada && git config user.email ada@example.com && git config commit.gpgsign false \
  && echo one > file.txt && git add file.txt && git commit -q -m Start && git remote add origin "$WORK/remote.git" && git push -q origin main)
echo two > "$WORK/work/file.txt"
cat > "$WORK/commit.json" <<'JSON'
[{"call": {"calls": [{"tool": "git.commit", "arguments": {"message": "Change", "paths": ["file.txt"]}}]}}, {"say": "Done."}]
JSON
run "$Z" run "commit" --model "script:$WORK/commit.json" --workspace "$WORK/work" --allow-read '*' --allow-write '*' --allow-git main:write --approve yes
[ "$(git -C "$WORK/work" log -1 --format=%s)" = Change ] && ok "a run committed the file" || bad "commit" "$OUT"
head="$(git -C "$WORK/work" rev-parse HEAD)"
printf '[{"call": {"calls": [{"tool": "git.push", "arguments": {"remote": "origin", "branch": "main", "commit": "%s"}}]}}, {"say": "Done."}]' "$head" > "$WORK/push.json"
run "$Z" run "push" --model "script:$WORK/push.json" --workspace "$WORK/work" --allow-git-push origin/main --approve yes
[ "$(git -C "$WORK/remote.git" rev-parse main)" != "$head" ] && echo "$OUT" | grep -q "person" && ok "no automatic mode approves a push" || bad "push by --approve yes" "$OUT"
OUT="$(printf 'y\n' | "$Z" run "push" --model "script:$WORK/push.json" --workspace "$WORK/work" --allow-git-push origin/main --approve ask 2>&1)"
[ "$(git -C "$WORK/remote.git" rev-parse main)" = "$head" ] && ok "a person's yes pushed exactly that commit" || bad "push" "$OUT"

echo "== ranzip mcp serve, answering through the client"
python3 - "$Z" "$RANZIP_HOME" "$WORK" <<'PY'
import json, subprocess, sys
ranzip, home, work = sys.argv[1:]
server = subprocess.Popen([ranzip, "--home", home, "mcp", "serve", "--allow-runs", "--allow-approvals", "--allow", "notes.put", "--allow", "math.evaluate"],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
def ask(i, method, params):
    server.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params}) + "\n"); server.stdin.flush()
    return json.loads(server.stdout.readline())
ask(1, "initialize", {"protocolVersion": "2025-11-25", "capabilities": {"elicitation": {}}})
run = ask(2, "tools/call", {"name": "ranzip.run", "arguments": {"prompt": "What is 17*23 and save it as result", "wait_seconds": 60}})
waiting = ask(3, "tools/call", {"name": "ranzip.approvals", "arguments": {}})["result"]["structuredContent"]["approvals"][0]
question = ask(4, "tools/call", {"name": "ranzip.answer_approval", "arguments": {"execution_id": waiting["execution_id"], "approval_id": waiting["approval_id"], "call_hash": waiting["call_hash"], "approve": True, "wait_seconds": 60}})
assert question["method"] == "elicitation/create", question
server.stdin.write(json.dumps({"jsonrpc": "2.0", "id": question["id"], "result": {"action": "accept", "content": {"confirm": True}}}) + "\n"); server.stdin.flush()
done = json.loads(server.stdout.readline())["result"]["structuredContent"]
server.stdin.close(); server.wait(timeout=30)
sys.exit(0 if done["state"] == "completed" else 1)
PY
[ $? -eq 0 ] && ok "a client passed the person's yes on and the run finished" || bad "mcp serve approvals"

echo "== new issues on a public repository, without a token"
if command -v curl >/dev/null && curl -fsS -m 10 https://api.github.com/rate_limit >/dev/null 2>&1; then
  cat > "$WORK/watch.workflow.json" <<'JSON'
{"ranzip": "workflow/1", "slug": "watch", "workflow": {"name": "Watch", "description": "", "group": "",
 "steps": [{"id": "new", "title": "New issue", "x": 0, "y": 0, "kind": {"type": "new_ticket", "source": "github", "project": "rust-lang/rust", "every_minutes": 1}},
           {"id": "ask", "title": "Ask", "x": 0, "y": 100, "kind": {"type": "approval", "message": "Seen {{trigger.payload.title}}"}}],
 "edges": [{"from": "new", "to": "ask"}], "budget_micros": null, "saves_minutes": null}}
JSON
  run "$Z" workflow import "$WORK/watch.workflow.json"
  [ $RC -eq 0 ] || bad "import" "$OUT"
  run "$Z" workflow publish watch
  [ $RC -eq 0 ] || bad "publish" "$OUT"
  run "$Z" workflow enable watch
  [ $RC -eq 0 ] || bad "enable" "$OUT"
  "$Z" serve > "$WORK/serve.log" 2>&1 &
  serve=$!
  sleep 20
  kill -INT "$serve" 2>/dev/null; wait "$serve" 2>/dev/null
  run "$Z" workflow runs watch
  # The proof of a look is its cursor: where the next one starts, with the issues already there.
  cursor="$(python3 - "$RANZIP_HOME/ranzip.sqlite" <<'SQL'
import sqlite3, sys
row = sqlite3.connect(sys.argv[1]).execute("select value from workflow_meta where key like 'cursor.ticket.%'").fetchone()
print(row[0] if row else "")
SQL
)"
  echo "$cursor" | grep -q '"since"' && echo "$cursor" | grep -q 'github:rust-lang/rust#' && ok "looked at a public repository and marked where to start" || bad "watch" "$cursor $(cat "$WORK/serve.log")"
  echo "$OUT" | grep -qi "waiting\|completed" && bad "something old started a run" "$OUT" || ok "nothing that already existed started a run"
else
  skip "GitHub is not reachable"
fi

echo
echo "passed $pass, failed $fail, skipped $skipped"
pgrep -f "$FAKE" >/dev/null && { echo "a test server is still running" >&2; exit 1; }
[ $fail -eq 0 ]
