#!/usr/bin/env bash
# Checks of what Phase 14 added that need the network or a container, through the real `zorix` command line in a throwaway data
# folder: a skill's packages are locked against the real Python Package Index and npm registry, approved (fetched and checked) and
# run in the sandbox, a package with native code runs in a container (when Docker or Podman runs), and a changed file is refused.
# Nothing here uses your accounts, your keychain or your data folder. Run it with `tools/live-tests.sh phase14`.
set -uo pipefail
cd "$(dirname "$0")/.."

command -v sqlite3 >/dev/null || { echo "this needs the sqlite3 program" >&2; exit 1; }
cargo build -q -p zorix-cli || { echo "could not build zorix" >&2; exit 1; }
Z="$PWD/target/debug/zorix"
WORK="$(mktemp -d)"
export ZORIX_HOME="$WORK/home" ZORIX_SECRETS=env ZORIX_TEST_SECRETS_FILE="$WORK/secrets.json"
trap 'rm -rf "${WORK:?}"' EXIT

pass=0; fail=0
ok()  { echo "  ok    $1"; pass=$((pass + 1)); }
bad() { echo "  FAIL  $1"; fail=$((fail + 1)); [ -n "${2:-}" ] && echo "$2" | sed 's/^/        /' | head -30; }
run() { OUT="$("$@" 2>&1)"; RC=$?; }
has() { grep -q -- "$1" <<<"$OUT"; }
newest() { "$Z" --json list 2>/dev/null | python3 -c 'import json,sys; print(json.loads(sys.stdin.read().splitlines()[-1])[0]["id"])'; }

# A skill folder: $1 name, $2 dependency lines, then pairs of file name and content.
skill() {
  local dir="$WORK/$1" name="$1" deps="$2"
  shift 2
  mkdir -p "$dir/scripts"
  printf -- '---\nname: %s\ndescription: Uses packages.\ndependencies:\n%b---\nRun the scripts.\n' "$name" "$deps" >"$dir/SKILL.md"
  while [ $# -gt 1 ]; do printf '%s\n' "$2" >"$dir/scripts/$1"; shift 2; done
}

# The record of the newest run's skill call (events carry no tool output, the record does).
record() { sqlite3 "$ZORIX_HOME/zorix.sqlite" "select doc from tool_calls where execution_id = '$(newest)'"; }

# Run script $2 of skill $1 through an agent that has it; the call's record is left in OUT.
use() {
  printf '[{"call":{"calls":[{"tool":"skill.run","arguments":{"name":"%s","script":"scripts/%s"}}]}},{"say":"done"}]' "$1" "$2" >"$WORK/use.json"
  run "$Z" run "use it" --agent "agent-$1" --model "script:$WORK/use.json" --approve yes
  OUT=$(record)
}

add_skill() {
  run "$Z" skill lock "$WORK/$1"
  if [ $RC -eq 0 ] && grep -q "sha256\|[0-9a-f]\{64\}" "$WORK/$1/SKILL.md"; then ok "$1: locked against the registry"; else bad "$1: lock" "$OUT"; return 1; fi
  run "$Z" skill import "$WORK/$1"
  [ $RC -eq 0 ] || { bad "$1: import" "$OUT"; return 1; }
  run "$Z" agent create "agent-$1" --name "$1" --model demo --instructions "Use the skill." --skill "$1" --access code:python --access code:javascript
  [ $RC -eq 0 ] || { bad "$1: agent" "$OUT"; return 1; }
}

echo "== the Python runtime of the sandbox"
run "$Z" sandbox install python
if [ $RC -eq 0 ]; then ok "installed"; else bad "sandbox install python" "$OUT"; fi

echo "== pure packages: PyPI and npm, locked, approved and run in the sandbox"
skill pure '  - pypi six==1.17.0\n  - npm is-plain-obj==4.1.0\n' \
  a.py 'import six; print("six", six.__version__)' \
  b.js "import isPlainObject from 'is-plain-obj'; console.log('plain', isPlainObject({}), isPlainObject([]));"
if add_skill pure; then
  use pure a.py
  if has "has to approve the packages"; then ok "a script waits for the approval of its packages"; else bad "before approval" "$OUT"; fi
  run "$Z" skill approve pure --yes
  if [ $RC -eq 0 ]; then ok "approved: the files were fetched and checked"; else bad "approve" "$OUT"; fi
  use pure a.py
  if has "six 1.17.0"; then ok "the Python wheel is imported in the sandbox"; else bad "python run" "$OUT"; fi
  use pure b.js
  if has "plain true false"; then ok "the npm module is imported by name in the sandbox"; else bad "javascript run" "$OUT"; fi
  # Package files are kept by their SHA-256. Change every one: whichever a script uses is checked again.
  for file in "$ZORIX_HOME"/packages/*; do printf 'x' >>"$file"; done
  use pure a.py
  if has '"status":"failed"' && ! has "six 1.17.0"; then ok "a changed package file is refused: $(sed 's/.*"error":"\([^"]\{0,80\}\).*/\1/' <<<"$OUT")"; else bad "a changed package file still ran" "$OUT"; fi
fi

echo "== a wheel with native code, in a container"
if command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
  skill native '  - pypi markupsafe==3.0.2\n' \
    a.py 'import markupsafe, socket
print("escaped", markupsafe.escape("<x>"))
try:
    socket.create_connection(("1.1.1.1", 443), timeout=3); print("NETWORK")
except OSError:
    print("no network")'
  if add_skill native; then
    run "$Z" skill approve native --yes
    if [ $RC -eq 0 ]; then ok "approved: the wheels and the image were fetched"; else bad "approve native" "$OUT"; fi
    use native a.py
    if has "escaped &lt;x&gt;" && has "no network" && ! has "NETWORK"; then ok "the native wheel ran with no network"; else bad "container run" "$OUT"; fi
  fi
else
  echo "  skip  no container program is running"
fi

echo
echo "$pass passed, $fail failed"
[ "$fail" -eq 0 ]
