#!/usr/bin/env python3
"""Refuse a branch that breaks a rule an agent must not decide alone.

The rules in AGENTS.md that cannot be undone or that weaken the checks are
enforced here, in CI, because an instruction in a prompt is still up to the
model and project threads do not load the repository's hooks or deny rules.

    1. DACAD material (.DAD, DACAD*.exe, DLLs, help files) never enters git.
       No override.
    2. Tests are not weakened: no test file deleted, no new `#[ignore]`,
       `.skip(`, `.only(`, `test.fixme(` or `xit(`. Override: the PR label
       `human-approved:tests`.
    3. The guardrails themselves (Claude Code settings and hooks, this script,
       the gate, CI workflows, CODEOWNERS) change only with the PR label
       `human-approved:guardrails`.

CI counts a label only when the repository owner added it (guard.yml reads
the PR's label events), and the hooks deny agents the commands that set
labels. CI runs the base branch's copy of this script, so a PR cannot loosen
the guard that judges it.

Usage:
    python3 scripts/guard_pr.py --base origin/main            # report, exit 0
    python3 scripts/guard_pr.py --base origin/main --ci       # exit 1 on a refusal
CI passes the PR's labels in $PR_LABELS (comma-separated).
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

DACAD_MATERIAL = re.compile(r"(\.dad|\.hlp|\.dll|(^|/)dacad[^/]*\.exe)$", re.I)
TEST_PATH = re.compile(r"(^|/)(tests?|e2e)/|\.test\.ts$|\.spec\.ts$|_test\.rs$")
# An `#[ignore = "needs <ENV_VAR> …"]` test runs where the private DACAD
# material is present; AGENTS.md asks for exactly that, so it is not a weaker test.
NEEDS_ENV = re.compile(r'#\[ignore\s*=\s*"needs [A-Z][A-Z0-9_]+')
WEAKENING = re.compile(r"#\[ignore\b|\b(it|test|describe)\.(skip|only|fixme)\s*\(|\bxit\s*\(|\bxdescribe\s*\(")
GUARDRAILS = (
    ".claude/settings.json",
    ".claude/hooks/",
    ".claude/agents/",
    ".github/actions/",
    "Makefile",
    ".github/workflows/",
    ".github/CODEOWNERS",
    "scripts/guard_pr.py",
    "scripts/check.sh",
    "scripts/check_expected.py",
    "scripts/test_hooks.sh",
)
LABEL_TESTS = "human-approved:tests"
LABEL_GUARDRAILS = "human-approved:guardrails"


def git(*args: str) -> str:
    # quotePath=false: Czech file names come out as they are, not as "\305\231".
    done = subprocess.run(["git", "-c", "core.quotePath=false", *args], cwd=ROOT, capture_output=True, text=True)
    if done.returncode != 0:
        sys.exit(f"guard_pr: git {' '.join(args)} failed: {done.stderr.strip()}")
    return done.stdout


def changed_files(base: str) -> list[tuple[str, str]]:
    """(status, path) for every file the branch changes against its merge base.

    A rename is reported as `R` with its new path, so a moved test is not a
    deleted one; a rename with changed content still has its added lines checked.
    """
    fields = git("diff", "-z", "--name-status", "-M", f"{base}...HEAD").split("\0")
    out = []
    i = 0
    while i < len(fields) and fields[i]:
        status = fields[i][:1]
        if status in "RC":
            out.append((status, fields[i + 2]))
            i += 3
        else:
            out.append((status, fields[i + 1]))
            i += 2
    return out


def added_lines(base: str, path: str) -> list[str]:
    diff = git("diff", "-M", "--unified=0", f"{base}...HEAD", "--", path)
    return [line[1:] for line in diff.splitlines() if line.startswith("+") and not line.startswith("+++")]


def check(base: str) -> tuple[list[str], list[str], list[str]]:
    material: list[str] = []
    tests: list[str] = []
    guardrails: list[str] = []
    for status, path in changed_files(base):
        if status in "AMRC" and DACAD_MATERIAL.search(path):
            material.append(f"{path}: DACAD material must never be committed")
        if status == "D" and TEST_PATH.search(path):
            tests.append(f"{path}: test file deleted")
        if status in "AMRC" and (TEST_PATH.search(path) or path.endswith(".rs")):
            for line in added_lines(base, path):
                if WEAKENING.search(line) and not NEEDS_ENV.search(line):
                    tests.append(f"{path}: adds `{line.strip()[:80]}`")
        if any(path == g or (g.endswith("/") and path.startswith(g)) for g in GUARDRAILS):
            guardrails.append(f"{path}: guardrail changed")
    return material, tests, guardrails


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--base", default="origin/main")
    parser.add_argument("--ci", action="store_true", help="exit 1 when a rule is broken")
    args = parser.parse_args(argv)
    if subprocess.run(["git", "merge-base", args.base, "HEAD"], cwd=ROOT, capture_output=True).returncode != 0:
        print(f"guard_pr: no merge base with {args.base} (shallow or single-branch clone?); nothing checked")
        return 1 if args.ci else 0
    labels = {label.strip() for label in os.environ.get("PR_LABELS", "").split(",") if label.strip()}

    material, tests, guardrails = check(args.base)
    refused = False
    for title, items, label in (
        ("DACAD material", material, None),
        ("Weaker tests", tests, LABEL_TESTS),
        ("Guardrails", guardrails, LABEL_GUARDRAILS),
    ):
        if not items:
            continue
        approved = label is not None and label in labels
        verdict = f"approved by label {label}" if approved else (f"needs the PR label {label}" if label else "refused")
        print(f"{title}: {verdict}")
        for item in items:
            print(f"  {item}")
        refused |= not approved
    if not (material or tests or guardrails):
        print("OK: no DACAD material, no weaker tests, no guardrail change")
    if refused and args.ci:
        print("A person decides these: add the label after reading the diff, or revert the change.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
