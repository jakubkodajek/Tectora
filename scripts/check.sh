#!/usr/bin/env bash
# The gate. An agent runs it before it calls work done, the Stop hook
# (.claude/hooks/on-stop.sh) runs it in cloud sessions, and CI runs the same
# steps on every pull request.
#
#   scripts/check.sh            the whole gate (make check)
#   scripts/check.sh --changed  only the parts that the branch's changes
#                               (against origin/main, plus uncommitted and
#                               untracked files) can break
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

if [ "${1:-}" != "--changed" ]; then
  exec make check
fi

if ! base=$(git merge-base HEAD origin/main 2>/dev/null); then
  echo "check.sh: no merge base with origin/main; checking only uncommitted and untracked files" >&2
  base=$(git rev-parse HEAD)
fi
files=$( { git diff --name-only "$base"; git ls-files --others --exclude-standard; } | sort -u)
if [ -z "$files" ]; then
  echo "check.sh: nothing changed against origin/main"
  exit 0
fi

has() { grep -Eq "$1" <<<"$files"; }
step() { echo "== $*"; "$@" || { echo "check.sh: FAILED: $*" >&2; exit 1; }; }

exclude=""
if [ "$(uname -s)" = "Linux" ] && ! pkg-config --exists webkit2gtk-4.1 2>/dev/null; then
  exclude="--exclude tectora-app"
fi

# Cargo tests also read docs (parity list, schema, spec), the end-user skill
# and UI sources (commands, texts), so those run them too.
if has '\.rs$|(^|/)Cargo\.(toml|lock)$|^(tests|crates|docs|integrations)/|^app/(src/lib|src-tauri)/'; then
  step cargo fmt --all --check
  # shellcheck disable=SC2086
  step cargo clippy --workspace --all-targets $exclude -- -D warnings
  # shellcheck disable=SC2086
  step cargo test --workspace $exclude
fi
if has '^app/'; then
  step bash -c 'cd app && npm run check'
  step bash -c 'cd app && npm test'
  step bash -c 'cd app && npm run build'
  step make sweeps
fi
if has '^(\.claude|\.agents|\.codex|\.github/agents|scripts|memory)/|^\.mcp\.json$|^(AGENTS|CLAUDE)\.md$'; then
  step make agents
fi
step make spec
step python3 scripts/guard_pr.py --base "$base"
echo "check.sh: OK"
