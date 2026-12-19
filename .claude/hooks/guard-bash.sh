#!/usr/bin/env bash
# PreToolUse hook for Bash: blocks destructive, history-rewriting or
# secret-printing commands, and staging DACAD material.
# Exit code 2 blocks the tool call and shows stderr to the agent.
set -euo pipefail
# shellcheck source=.claude/hooks/lib.sh
. "$(dirname "$0")/lib.sh"

command=$(json_field '.tool_input.command')

block() {
  echo "Blocked by .claude/hooks/guard-bash.sh: $1" >&2
  echo "If this is really needed, ask the human to run it." >&2
  exit 2
}

# Normalise whitespace for matching.
cmd=$(printf '%s' "$command" | tr -s '[:space:]' ' ')

case "$cmd" in
  *"rm -rf /"|*"rm -rf / "*|*"rm -rf /*"*|*"rm -rf ~"|*"rm -rf ~/"|*"rm -rf \$HOME"*|*"rm -rf ."|*"rm -rf . "*|*"rm -rf *"*|*"rm -rf .."*)
    block "recursive delete of a root, home or whole working directory" ;;
  *"git push --force"*|*"git push -f "*|*"git push -f"|*"git push"*" +"*)
    block "force push" ;;
  *"git reset --hard origin"*|*"git clean -fdx"*|*"git clean -xfd"*|*"git checkout -- ."*)
    block "discarding all local work" ;;
  *"git commit"*"--no-verify"*|*"git push"*"--no-verify"*)
    block "skipping git hooks" ;;
  *"git add -f"*|*"git add --force"*)
    block "force-adding ignored files (DACAD material is ignored on purpose)" ;;
  *"git add"*".DAD"*|*"git add"*".dad"*|*"git add"*"DACAD"*".exe"*|*"git add"*".HLP"*|*"git add"*".hlp"*)
    block "staging DACAD material; it must never be committed" ;;
  *"curl "*"| sh"*|*"curl "*"| bash"*|*"wget "*"| sh"*|*"wget "*"| bash"*)
    block "piping a remote script into a shell" ;;
  *"chmod -R 777"*|*"mkfs"*|*"dd if="*" of=/dev/"*)
    block "dangerous system command" ;;
  *"cat .env"*|*"printenv"*|*"echo \$"*TOKEN*|*"echo \$"*KEY*|*"echo \$"*SECRET*)
    block "printing secrets" ;;
esac

# Expected values are rewritten only with the rule and the reason named
# (docs/spec/README.md, "Changing the spec").
reason='TECTORA_WRITE_REASON=["'"'"']?[A-Z]+-[0-9]{3} +[^ ]'
case "$cmd" in
  *cargo*TECTORA_WRITE_*=*|*TECTORA_WRITE_*=*cargo*)
    if [[ $cmd =~ $reason ]]; then exit 0; fi
    echo "Blocked by .claude/hooks/guard-bash.sh: rewriting expected values without a reason." >&2
    echo "Name the docs/spec rule and why, e.g. TECTORA_WRITE_REASON='DATA-001 format 6 adds x' TECTORA_WRITE_SCHEMA=1 cargo test ...," >&2
    echo "and put the same text in the commit as 'Expected-values: DATA-001 format 6 adds x'." >&2
    exit 2 ;;
esac

# What only the owner does: merge, push a release tag, publish a release,
# set the approval labels that CI's guard reads. Matched as regular
# expressions, because these commands have many spellings.
matches() { grep -Eq -- "$1" <<<"$cmd"; }
if matches '(^|[;&|] *)git push( |$)'; then
  matches 'git push.* (--tags|--follow-tags|tag)( |$)|refs/tags/|[ :+]v[0-9]+(\.[0-9]+)*( |$)' &&
    block "pushing a tag publishes a release to every installed app; the owner pushes tags"
fi
if matches '(^|[;&|] *)git restore( |$)'; then
  { matches 'git restore.*(--worktree|-W)( |$)' || ! matches 'git restore.*(--staged|-S)( |$)'; } &&
    block "git restore discards uncommitted work (only --staged is allowed)"
fi
if matches '(^|[;&|] *)gh '; then
  matches 'gh pr merge|gh api .*(pulls/[0-9]+/merge|/merges( |$)|auto_merge)' &&
    block "only the owner merges"
  matches 'gh release (create|upload|delete|edit)|gh api .*releases.*(-X|--method) *(POST|PATCH|PUT|DELETE)|gh api .*(-X|--method) *(POST|PATCH|PUT|DELETE).*releases' &&
    block "only the owner publishes releases"
  matches 'gh (pr|issue) (create|edit).* (--add-label|--remove-label|--label|-l)( |=)|gh api .*labels.* (-f|-F|--field|--raw-field|--input|-X|--method)( |=)|gh api .* (-f|-F|--field|--raw-field) *labels' &&
    block "labels approve changes in CI; only the owner sets them"
fi

exit 0
