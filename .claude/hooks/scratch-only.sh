#!/usr/bin/env bash
# PreToolUse hook for Edit|Write in the frontmatter of read-only subagents
# (reviewers, bug hunter, planner): allows a write only under the folders
# given as arguments, relative to the project root, e.g.
#   scratch-only.sh target/review target/work
# Exit code 2 blocks the tool call and shows stderr to the agent.
set -euo pipefail
# shellcheck source=.claude/hooks/lib.sh
. "$(dirname "$0")/lib.sh"

file=$(json_field '.tool_input.file_path')
[ -z "$file" ] && exit 0
root=${CLAUDE_PROJECT_DIR:-$PWD}
case "$file" in
  /*) rel=${file#"$root/"} ;;
  *) rel=${file#./} ;;
esac

block() {
  echo "Blocked by .claude/hooks/scratch-only.sh: $rel - $1" >&2
  exit 2
}

# A path that climbs out of its folder is refused whatever it starts with.
case "/$rel/" in
  */../*) block "path contains '..'" ;;
esac

for allowed in "$@"; do
  case "$rel" in
    "${allowed%/}"/*) exit 0 ;;
  esac
done

block "this agent writes only under: $*. Report the change you wanted instead of making it."
