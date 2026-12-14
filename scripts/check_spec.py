#!/usr/bin/env python3
"""Check docs/spec: unique rule ids, required fields, oracles that exist.

A rule is a `### ID-NNN title` heading followed by `- Status:`, `- Source:`
and, for rules a test can check, one or more `- Oracle:` lines naming
`path::test_name` or a file. A named test must carry `#[test]` and must not
be ignored. Run by `make check`; `--list` prints a table.
"""

from __future__ import annotations

import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SPEC = ROOT / "docs" / "spec"
HEADING = re.compile(r"^### ([A-Z]+-\d{3}) (\S.*)$")
FIELD = re.compile(r"^- (Status|Kind|Source|Oracle): (.+)$")
FENCE = re.compile(r"^\s*(```|~~~)")
STATUSES = ("enforced", "partial", "unenforced", "process", "proposed", "open", "retired")
KINDS = ("dacad-fixture", "closed-form", "metamorphic", "invariant", "decision")
# Agent-facing files: every rule id they name must exist, and none may
# restate what the spec replaced.
AGENT_FILES = ("AGENTS.md", "REVIEW.md", "CONTRIBUTING.md", "CLAUDE.md")
AGENT_DIRS = (".claude/agents", ".claude/skills", ".claude/rules")
RULE_ID = re.compile(r"\b(CORE|GEO|DEP|INP|DATA|PAR|PROD|DEV|OPEN|MODEL)-(\d{3})\b")
# Sentences the spec replaced. A file that needs one of them names
# `docs/spec` or a rule id on the same line or the two around it.
SUPERSEDED = (
    (re.compile(r"differs from (a |the |its )?DACAD", re.I), "a difference from DACAD is not by itself a defect"),
    (re.compile(r"DACAD is the ground truth", re.I), "DACAD is the reference for the port only"),
    (re.compile(r"identical to (its |the )?DACAD\S* (fixture )?is \*?not\*? a (defect|bug)", re.I), "what is accepted is listed in docs/spec/deviations.md"),
)
# Statuses that promise a test.
TESTED = ("enforced", "partial")


@dataclass
class Rule:
    rule_id: str
    title: str
    where: str
    status: str = ""
    status_note: str = ""
    kind: str = ""
    source: str = ""
    oracles: list[str] = field(default_factory=list)
    errors: list[str] = field(default_factory=list)


def read_rules(spec: Path, root: Path) -> tuple[list[Rule], list[str]]:
    rules: list[Rule] = []
    stray: list[str] = []
    for path in sorted(spec.glob("*.md")):
        current: Rule | None = None
        fenced = False
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            where = f"{path.relative_to(root)}:{number}"
            if FENCE.match(line):
                fenced = not fenced
                continue
            if fenced:
                continue
            if line.startswith("#"):
                heading = HEADING.match(line)
                current = None
                if heading:
                    current = Rule(heading[1], heading[2], where)
                    rules.append(current)
                elif line.startswith("### "):
                    stray.append(f"{where}: heading is not `### ID-NNN title`: {line}")
                continue
            found = FIELD.match(line)
            if not found:
                continue
            if current is None:
                stray.append(f"{where}: `- {found[1]}:` outside a rule")
                continue
            name, value = found[1], found[2].strip()
            if name == "Status":
                if current.status:
                    current.errors.append("has two `- Status:` lines")
                word, _, note = value.partition(" ")
                current.status, current.status_note = word, note.strip()
            elif name == "Kind":
                if current.kind:
                    current.errors.append("has two `- Kind:` lines")
                current.kind = value
            elif name == "Source":
                if current.source:
                    current.errors.append("has two `- Source:` lines")
                current.source = value
            else:
                current.oracles.append(value.strip("`"))
    return rules, stray


def attribute_block(lines: list[str], index: int) -> str:
    """The attributes, doc lines and comments directly above line `index`."""
    block: list[str] = []
    above = index - 1
    while above >= 0:
        line = lines[above].strip()
        # A blank line or the end of other code ends the block.
        if not line or line.endswith(("}", ";", "{")):
            break
        if not line.startswith("//"):
            block.append(line)
        above -= 1
    return " ".join(reversed(block))


def macro_slot_state(text: str, slot: str) -> str:
    """What the instantiations of a macro put into the attribute slot `slot`."""
    # The macro's pattern names the key that fills the slot:
    # `placement: [$($place:meta),*]`.
    key = re.search(rf"(\w+):\s*\[\$\(\${re.escape(slot)}:meta\)", text)
    name = key[1] if key else slot
    fills = [
        found[1].strip()
        for found in re.finditer(rf"\b{re.escape(name)}:\s*\[([^\n]*)", text)
        if "$" not in found[1]
    ]
    if not fills:
        return "conditional"
    ignored = [fill.startswith("ignore") for fill in fills]
    if all(ignored):
        return "ignored"
    return "conditional" if any(ignored) else "run"


def test_state(text: str, test: str) -> str | None:
    """`run`, `ignored` or `conditional` for a test fn; None when there is none."""
    lines = text.splitlines()
    state: str | None = None
    for index, line in enumerate(lines):
        if line.lstrip().startswith("//"):
            continue
        if not re.search(rf"\bfn {re.escape(test)}\b", line):
            continue
        block = attribute_block(lines, index)
        if not re.search(r"#\[(\w+::)*test\]", block):
            continue
        if re.search(r"#\[ignore\b", block):
            found = "ignored"
        else:
            found = "run"
            for slot in re.findall(r"\$\(#\[\$(\w+)\]\)\*", block):
                filled = macro_slot_state(text, slot)
                if filled == "ignored" or (filled == "conditional" and found == "run"):
                    found = filled
        if state is None or found == "run":
            state = found
    return state


def oracle_problem(oracle: str, status: str, root: Path) -> str | None:
    path_text, _, test = oracle.partition("::")
    path = root / path_text
    if not path.is_file():
        return f"oracle is not a file: {path_text}"
    if not test:
        return None
    state = test_state(path.read_text(encoding="utf-8"), test)
    if state is None:
        return f"oracle is not a `#[test]` in its file: {oracle}"
    if state == "ignored":
        return f"oracle is `#[ignore]`d and proves nothing: {oracle}"
    if state == "conditional" and status == "enforced":
        return f"oracle is ignored for some instantiations of its macro: {oracle}; the rule is `partial` at most"
    return None


def problems(rules: list[Rule], root: Path) -> list[str]:
    out: list[str] = []
    seen: dict[str, str] = {}
    for rule in rules:
        say = lambda text, rule=rule: out.append(f"{rule.where}: {rule.rule_id} {text}")
        if rule.rule_id in seen:
            say(f"is already used at {seen[rule.rule_id]}")
        seen[rule.rule_id] = rule.where
        for error in rule.errors:
            say(error)
        if rule.status not in STATUSES:
            say(f"needs `- Status:` one of {', '.join(STATUSES)}")
        if (rule.status == "open") != rule.rule_id.startswith("OPEN-"):
            say("status `open` is for OPEN items, and only for them")
        if rule.status == "partial" and not rule.status_note:
            say("is partial: say what is missing after the word")
        if rule.status not in ("open", "retired") and rule.kind not in KINDS:
            say(f"needs `- Kind:` one of {', '.join(KINDS)}")
        if not rule.source and rule.status != "retired":
            say("needs `- Source:`")
        if rule.status in TESTED and not rule.oracles:
            say(f"is {rule.status} but names no `- Oracle:`")
        for oracle in rule.oracles:
            problem = oracle_problem(oracle, rule.status, root)
            if problem:
                say(problem)
    return out


def agent_text_problems(rules: list[Rule], root: Path) -> list[str]:
    """Dangling rule ids and superseded sentences in the files agents read."""
    known = {rule.rule_id for rule in rules}
    files = [root / name for name in AGENT_FILES]
    for folder in AGENT_DIRS:
        files += sorted((root / folder).rglob("*.md"))
    out: list[str] = []
    for path in files:
        if not path.is_file():
            continue
        lines = path.read_text(encoding="utf-8").splitlines()
        for number, line in enumerate(lines, 1):
            where = f"{path.relative_to(root)}:{number}"
            for found in RULE_ID.finditer(line):
                if found[0] not in known:
                    out.append(f"{where}: names {found[0]}, which docs/spec does not have")
            near = " ".join(lines[max(0, number - 2) : number + 1])
            if "docs/spec" in near or RULE_ID.search(near):
                continue
            for pattern, why in SUPERSEDED:
                if pattern.search(line):
                    out.append(f"{where}: restates a rule docs/spec replaced ({why}): {line.strip()}")
    return out


def main(argv: list[str]) -> int:
    root = ROOT
    if "--root" in argv:
        root = Path(argv[argv.index("--root") + 1]).resolve()
    rules, stray = read_rules(root / "docs" / "spec", root)
    if not rules:
        print("check_spec: no rules found in docs/spec", file=sys.stderr)
        return 1
    if "--list" in argv:
        for rule in rules:
            print(f"{rule.rule_id:9} {rule.status:10} {rule.title}")
    found = stray + problems(rules, root) + agent_text_problems(rules, root)
    for line in found:
        print(line, file=sys.stderr)
    counts = {status: sum(rule.status == status for rule in rules) for status in STATUSES}
    summary = ", ".join(f"{count} {status}" for status, count in counts.items() if count)
    print(f"check_spec: {len(rules)} entries ({summary}), {len(found)} problems")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
