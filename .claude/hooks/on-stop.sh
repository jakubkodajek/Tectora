#!/usr/bin/env bash
# Stop hook: before Claude ends its turn in a cloud session, run the parts of
# the gate the branch's changes can break (scripts/check.sh --changed).
#   exit 0  passed, nothing changed since the last pass, or not a cloud session
#   exit 2  failed: stderr (the log's tail) goes back to Claude, which keeps working
# After three failed stops in a row in one session it lets Claude stop and
# tells the person, so a check Claude cannot fix does not loop for ever.
# Local sessions opt in with TECTORA_STOP_CHECK=1.
set -uo pipefail
# shellcheck source=.claude/hooks/lib.sh
. "$(dirname "$0")/lib.sh"

[ "${CLAUDE_CODE_REMOTE:-}" = "true" ] || [ "${TECTORA_STOP_CHECK:-}" = "1" ] || exit 0

root=${CLAUDE_PROJECT_DIR:-$PWD}
cd "$root" || exit 0
git rev-parse --git-dir >/dev/null 2>&1 || exit 0
session=$(json_field '.session_id')
state="$root/target/check"
mkdir -p "$state"

# What the check would see: the commit, the uncommitted diff, and the names
# and contents of untracked files.
fingerprint=$( {
  git rev-parse HEAD
  git diff HEAD
  git ls-files -z --others --exclude-standard | xargs -0 -r git hash-object --no-filters --
  git ls-files --others --exclude-standard
} | cksum | cut -d' ' -f1)
# Passed already, or given up on after three tries: do not run it again
# until something changes.
for mark in passed given-up; do
  if [ -f "$state/$mark" ] && [ "$(cat "$state/$mark")" = "$fingerprint" ]; then
    exit 0
  fi
done

log="$state/last.log"
if scripts/check.sh --changed >"$log" 2>&1; then
  echo "$fingerprint" >"$state/passed"
  rm -f "$state/tries"
  exit 0
fi

tries=0
if [ -f "$state/tries" ] && [ "$(head -1 "$state/tries")" = "$session" ]; then
  tries=$(sed -n 2p "$state/tries")
fi
tries=$((tries + 1))
printf '%s\n%s\n' "$session" "$tries" >"$state/tries"

if [ "$tries" -gt 3 ]; then
  rm -f "$state/tries"
  echo "$fingerprint" >"$state/given-up"
  printf '{"systemMessage": "The gate (scripts/check.sh --changed) still fails after three tries; see target/check/last.log. Tell the person what fails instead of calling the work done."}\n'
  exit 0
fi

{
  echo "The gate failed (try $tries of 3): scripts/check.sh --changed. Fix the cause, do not skip or loosen a check. Last lines of target/check/last.log:"
  tail -n 40 "$log"
} >&2
exit 2
