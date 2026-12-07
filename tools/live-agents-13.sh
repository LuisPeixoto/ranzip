#!/usr/bin/env bash
# Checks of what Phase 13 added, through the real `ranzip` command line in a throwaway data folder. Nothing here uses your
# accounts, your keychain or your data folder. Run it with `tools/live-tests.sh phase13`.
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
has() { grep -q "$1" <<<"$OUT"; }
script() { printf '%s' "$2" > "$WORK/$1.json"; echo "script:$WORK/$1.json"; }
newest() { "$Z" --json list 2>/dev/null | python3 -c 'import json,sys; print(json.loads(sys.stdin.read().splitlines()[-1])[0]["id"])'; }

echo "== replay from the record, then compare"
first=$(script first '[{"call":{"calls":[{"tool":"notes.put","arguments":{"key":"k","value":"v"}}]}},{"say":"saved"}]')
run "$Z" run "save it" --model "$first" --allow notes.put --approve yes
[ $RC -eq 0 ] || bad "the run to replay" "$OUT"
id=$(newest)
again=$(script again '[{"call":{"calls":[{"tool":"notes.put","arguments":{"key":"other","value":"v"}}]}},{"say":"different"}]')
run "$Z" replay "$id" --model "$again"
if [ $RC -eq 0 ] && has "original"; then ok "the replay finished and was compared"; else bad "replay" "$OUT"; fi
run "$Z" --json events "$(newest)"
if has "not in the recording"; then ok "a call the original never made ran nothing"; else bad "unrecorded call" "$OUT"; fi

echo "== a team as a file, with versions"
run "$Z" team add --template research-desk
run "$Z" team export research-desk -o "$WORK/desk.md"
if [ $RC -eq 0 ] && grep -q "ranzip: team/1" "$WORK/desk.md"; then ok "the team was written as team/1"; else bad "team export" "$OUT"; fi
run "$Z" agent create extra --name Extra --model demo --instructions x
python3 - "$WORK/desk.md" <<'PY'
import sys
p = sys.argv[1]
s = open(p).read().replace("members:\n", "members:\n  - extra\n")
open(p, "w").write(s)
PY
run "$Z" team import "$WORK/desk.md"
if [ $RC -ne 0 ] && has "accept-wider"; then ok "a wider team file is refused until accepted"; else bad "widening" "$OUT"; fi
run "$Z" team import "$WORK/desk.md" --accept-wider
run "$Z" team versions research-desk
if has "v2" && has "v1"; then ok "the change is a new version"; else bad "versions" "$OUT"; fi

echo "== a suite with a baseline"
printf '{"name":"says-yes","prompt":"Say yes.","checks":[{"kind":"contains","text":"yes"}]}' > "$WORK/case.json"
run "$Z" eval add extra "$WORK/case.json"
printf 'suite: live\nagents:\n  - extra\n' > "$WORK/suite.yaml"
run "$Z" eval suite "$WORK/suite.yaml" --model "$(script yes '[{"say":"yes"}]')" --write-baseline "$WORK/base.json"
if [ $RC -eq 0 ]; then ok "the suite passed and kept a baseline"; else bad "suite" "$OUT"; fi
run "$Z" eval suite "$WORK/suite.yaml" --model "$(script no '[{"say":"no"}]')" --baseline "$WORK/base.json"
if [ $RC -ne 0 ] && has "passed before and fails now"; then ok "a regression fails the run"; else bad "regression" "$OUT"; fi

echo
echo "$pass passed, $fail failed"
echo "Not checked here: batches against real providers (they need keys and take hours); reasoning from a real model."
[ $fail -eq 0 ]
