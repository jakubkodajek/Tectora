#!/usr/bin/env python3
"""Check docs/spec: unique rule ids, required fields, oracles that exist.

A rule is a `### ID-NNN title` heading followed by `- Status:`, `- Source:`
and, for rules a test can check, one or more `- Oracle:` lines naming
`path::test_name` or a path. Run by `make check`; `--list` prints a table.
"""

from __future__ import annotations

import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SPEC = ROOT / "docs" / "spec"
HEADING = re.compile(r"^### ([A-Z]+-\d{3}) (.+)$")
FIELD = re.compile(r"^- (Status|Source|Oracle): (.+)$")
STATUSES = ("enforced", "partial", "unenforced", "process", "retired")
# Statuses that promise a test.
TESTED = ("enforced", "partial")


@dataclass
class Rule:
    rule_id: str
    title: str
    where: str
    status: str = ""
    source: str = ""
    oracles: list[str] = field(default_factory=list)


def read_rules() -> list[Rule]:
    rules: list[Rule] = []
    for path in sorted(SPEC.glob("*.md")):
        current: Rule | None = None
        fenced = False
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if line.lstrip().startswith("```"):
                fenced = not fenced
                continue
            if fenced:
                continue
            heading = HEADING.match(line)
            if heading:
                current = Rule(heading[1], heading[2], f"{path.relative_to(ROOT)}:{number}")
                rules.append(current)
                continue
            if line.startswith("## "):
                current = None
                continue
            found = FIELD.match(line)
            if not found or current is None:
                continue
            name, value = found[1], found[2].strip()
            if name == "Status":
                current.status = value.split()[0]
            elif name == "Source":
                current.source = value
            else:
                current.oracles.append(value.strip("`"))
    return rules


def oracle_problem(oracle: str) -> str | None:
    path_text, _, test = oracle.partition("::")
    path = ROOT / path_text
    if not path.exists():
        return f"oracle path does not exist: {path_text}"
    if not test:
        return None
    if not path.is_file():
        return f"oracle names a test in something that is not a file: {oracle}"
    text = path.read_text(encoding="utf-8")
    if not re.search(rf"\bfn {re.escape(test)}\b", text):
        return f"oracle test not found: {oracle}"
    return None


def problems(rules: list[Rule]) -> list[str]:
    out: list[str] = []
    seen: dict[str, str] = {}
    for rule in rules:
        if rule.rule_id in seen:
            out.append(f"{rule.where}: {rule.rule_id} is already used at {seen[rule.rule_id]}")
        seen[rule.rule_id] = rule.where
        if rule.status not in STATUSES:
            out.append(f"{rule.where}: {rule.rule_id} needs `- Status:` one of {', '.join(STATUSES)}")
        if not rule.source and rule.status != "retired":
            out.append(f"{rule.where}: {rule.rule_id} needs `- Source:`")
        if rule.status in TESTED and not rule.oracles:
            out.append(f"{rule.where}: {rule.rule_id} is {rule.status} but names no `- Oracle:`")
        for oracle in rule.oracles:
            problem = oracle_problem(oracle)
            if problem:
                out.append(f"{rule.where}: {rule.rule_id}: {problem}")
    return out


def main() -> int:
    rules = read_rules()
    if not rules:
        print("check_spec: no rules found in docs/spec", file=sys.stderr)
        return 1
    if "--list" in sys.argv[1:]:
        for rule in rules:
            print(f"{rule.rule_id:9} {rule.status:10} {rule.title}")
    found = problems(rules)
    for line in found:
        print(line, file=sys.stderr)
    counts = {status: sum(rule.status == status for rule in rules) for status in STATUSES}
    summary = ", ".join(f"{count} {status}" for status, count in counts.items() if count)
    print(f"check_spec: {len(rules)} rules ({summary}), {len(found)} problems")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
