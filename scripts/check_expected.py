#!/usr/bin/env python3
"""Refuse a change of expected values that names no rule and no reason.

Expected values (fixtures, the file schema, generated parity files) are the
other half of every oracle. Rewriting them from the code they check makes
the test agree with whatever the code does. A branch that touches them must
carry, in one of its commit messages, a trailer

    Expected-values: <RULE-ID> <why the expected values change>

naming a rule of docs/spec. Run by `make check` and by CI on pull requests.
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GUARDED = ("tests/fixtures/", "docs/tectora.schema.json")
TRAILER = re.compile(r"^Expected-values: ([A-Z]+-\d{3}) \S.{9,}$", re.M)
HEADING = re.compile(r"^### ([A-Z]+-\d{3}) ", re.M)


def git(*args: str) -> str | None:
    done = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    return done.stdout if done.returncode == 0 else None


def main(argv: list[str]) -> int:
    base_ref = argv[argv.index("--base") + 1] if "--base" in argv else "origin/main"
    base = git("merge-base", base_ref, "HEAD")
    if base is None:
        print(f"check_expected: no merge base with {base_ref}, skipped")
        return 0
    base = base.strip()
    # Without rename detection a fixture moved away shows as deleted here.
    names = (git("diff", "--name-only", "--no-renames", base) or "").splitlines()
    names += (git("ls-files", "--others", "--exclude-standard") or "").splitlines()
    touched = sorted(name for name in names if name.startswith(GUARDED))
    if not touched:
        print("check_expected: no expected values changed")
        return 0
    known = set()
    for path in (ROOT / "docs" / "spec").glob("*.md"):
        known.update(HEADING.findall(path.read_text(encoding="utf-8")))
    log = git("log", "--format=%B", f"{base}..HEAD") or ""
    named = [rule for rule in TRAILER.findall(log)]
    good = [rule for rule in named if rule in known]
    if good:
        print(f"check_expected: {len(touched)} expected-value files changed under {', '.join(sorted(set(good)))}")
        return 0
    for name in touched[:20]:
        print(f"  {name}", file=sys.stderr)
    if len(touched) > 20:
        print(f"  ... and {len(touched) - 20} more", file=sys.stderr)
    unknown = [rule for rule in named if rule not in known]
    if unknown:
        print(f"check_expected: the trailer names {', '.join(unknown)}, which docs/spec does not have", file=sys.stderr)
    print(
        "check_expected: expected values changed. Add to a commit message of this branch:\n"
        "  Expected-values: <RULE-ID> <why they change>\n"
        "A DACAD fixture changes only by the owner's decision (CORE-003).",
        file=sys.stderr,
    )
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
