#!/usr/bin/env python3
"""Generate agent and skill definitions for other tools from `.claude/`.

Single source of truth:
    .claude/agents/*.md        Claude Code subagents
    .claude/skills/*/SKILL.md  Agent skills

Generated (do not edit by hand):
    .github/agents/<name>.agent.md   GitHub Copilot custom agents
    .codex/agents/<name>.toml        OpenAI Codex custom subagents
    .agents/skills/<name>/...        Codex skill discovery path

Usage:
    python3 scripts/sync_agents.py          # write generated files
    python3 scripts/sync_agents.py --check  # exit 1 if generated files are stale (CI)
"""

from __future__ import annotations

import argparse
import re
import shutil
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CLAUDE_AGENTS = ROOT / ".claude" / "agents"
CLAUDE_SKILLS = ROOT / ".claude" / "skills"
GENERATED_HEADER = "Generated from .claude/{src} by scripts/sync_agents.py - do not edit."

REQUIRED_AGENT_FIELDS = ("name", "description")

# Claude Code ignores a frontmatter field it does not know without reporting
# an error (https://code.claude.com/docs/en/sub-agents, "Supported frontmatter
# fields"), so a typo such as `disallowedtools` or `Model` would silently
# change nothing. The sync refuses unknown fields instead.
AGENT_FIELDS = frozenset(
    {
        "name", "description", "tools", "disallowedTools", "model", "permissionMode",
        "maxTurns", "autoCompactWindow", "skills", "mcpServers", "hooks", "memory",
        "background", "omitClaudeMd", "effort", "isolation", "color", "initialPrompt",
        "experimental",
    }
)  # fmt: skip
# https://code.claude.com/docs/en/skills, "Frontmatter reference".
SKILL_FIELDS = frozenset(
    {
        "name", "description", "when_to_use", "argument-hint", "arguments",
        "disable-model-invocation", "user-invocable", "allowed-tools", "disallowed-tools",
        "model", "effort", "context", "agent", "background", "hooks", "paths", "shell",
        "metadata", "license", "compatibility",
    }
)  # fmt: skip
# Fields of the Agent Skills format that every tool reads; the rest is Claude
# Code's own and is left out of the copies under `.agents/skills/`.
PORTABLE_SKILL_FIELDS = frozenset({"name", "description", "license", "compatibility", "metadata", "allowed-tools"})
MODEL_ALIASES = frozenset({"fable", "opus", "sonnet", "haiku", "inherit"})
EFFORT_LEVELS = frozenset({"low", "medium", "high", "xhigh", "max"})
# The skill listing cuts description + when_to_use at this many characters.
SKILL_LISTING_CHARS = 1536
# An agent named in running text: `tectora-<role>` with one of these endings.
AGENT_NAME = re.compile(r"\btectora-(?:[a-z]+-)*(?:reviewer|hunter|verifier|planner|implementer|engineer|keeper)\b")
HOOK_COMMAND = re.compile(r"\.claude/hooks/([A-Za-z0-9_.-]+\.sh)")


@dataclass(frozen=True)
class AgentDef:
    """A parsed Claude Code subagent definition."""

    source: Path
    meta: dict[str, str]
    body: str

    @property
    def name(self) -> str:
        return self.meta["name"]


def parse_frontmatter(text: str, source: Path) -> tuple[dict[str, str], str]:
    """Parse simple `key: value` YAML frontmatter without third-party deps."""
    if not text.startswith("---\n"):
        raise ValueError(f"{source}: missing frontmatter (file must start with '---')")
    try:
        header, body = text[4:].split("\n---\n", 1)
    except ValueError as exc:
        raise ValueError(f"{source}: unterminated frontmatter") from exc
    meta: dict[str, str] = {}
    lines = header.splitlines()
    i = 0
    while i < len(lines):
        line = lines[i]
        line_no = i + 2
        i += 1
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if line.startswith((" ", "\t", "-")):
            # Nested YAML (lists/maps) is allowed but not needed for generation.
            continue
        if ":" not in line:
            raise ValueError(f"{source}:{line_no}: invalid frontmatter line: {line!r}")
        key, value = line.split(":", 1)
        value = value.strip()
        if value in (">", ">-", "|", "|-"):
            # Block scalar: gather the indented continuation lines.
            block: list[str] = []
            while i < len(lines) and (lines[i].startswith((" ", "\t")) or not lines[i].strip()):
                block.append(lines[i].strip())
                i += 1
            joiner = " " if value.startswith(">") else "\n"
            value = joiner.join(part for part in block if part)
        meta[key.strip()] = value.strip('"').strip("'")
    return meta, body.lstrip("\n")


def check_common(meta: dict[str, str], known: frozenset[str], source: Path) -> None:
    """Refuse frontmatter that Claude Code would accept and silently ignore."""
    unknown = sorted(set(meta) - known)
    if unknown:
        raise ValueError(f"{source}: unknown frontmatter field(s): {', '.join(unknown)}")
    model = meta.get("model")
    if model is not None and model not in MODEL_ALIASES and not model.startswith("claude-"):
        raise ValueError(f"{source}: model '{model}' is not an alias ({', '.join(sorted(MODEL_ALIASES))}) or a claude-* id")
    effort = meta.get("effort")
    if effort is not None and effort not in EFFORT_LEVELS:
        raise ValueError(f"{source}: effort '{effort}' is not one of {', '.join(sorted(EFFORT_LEVELS))}")


def check_references(text: str, agent_names: set[str], source: Path) -> None:
    """Every agent and hook script a file names must exist."""
    for name in sorted(set(AGENT_NAME.findall(text)) - agent_names):
        raise ValueError(f"{source}: names agent '{name}', which is not in .claude/agents/")
    for script in sorted(set(HOOK_COMMAND.findall(text))):
        if not (ROOT / ".claude" / "hooks" / script).is_file():
            raise ValueError(f"{source}: names hook '.claude/hooks/{script}', which does not exist")


def load_agents() -> list[AgentDef]:
    agents: list[AgentDef] = []
    names: set[str] = set()
    for path in sorted(CLAUDE_AGENTS.glob("*.md")):
        meta, body = parse_frontmatter(path.read_text(encoding="utf-8"), path)
        missing = [f for f in REQUIRED_AGENT_FIELDS if not meta.get(f)]
        if missing:
            raise ValueError(f"{path}: missing required field(s): {', '.join(missing)}")
        if meta["name"] != path.stem:
            raise ValueError(f"{path}: name '{meta['name']}' must match filename '{path.stem}'")
        if meta["name"] in names:
            raise ValueError(f"{path}: duplicate agent name '{meta['name']}'")
        check_common(meta, AGENT_FIELDS, path)
        names.add(meta["name"])
        agents.append(AgentDef(path, meta, body))
    for agent in agents:
        check_references(agent.source.read_text(encoding="utf-8"), names, agent.source)
    return agents


def validate_skills(agent_names: set[str]) -> list[Path]:
    skill_dirs: list[Path] = []
    for skill_md in sorted(CLAUDE_SKILLS.glob("*/SKILL.md")):
        meta, _ = parse_frontmatter(skill_md.read_text(encoding="utf-8"), skill_md)
        check_common(meta, SKILL_FIELDS, skill_md)
        listing = len(meta.get("description", "")) + len(meta.get("when_to_use", ""))
        if listing > SKILL_LISTING_CHARS:
            raise ValueError(f"{skill_md}: description is {listing} characters; the skill listing cuts it at {SKILL_LISTING_CHARS}")
        for doc in sorted(skill_md.parent.glob("*.md")):
            check_references(doc.read_text(encoding="utf-8"), agent_names, doc)
        if not meta.get("description"):
            raise ValueError(f"{skill_md}: missing 'description'")
        if meta.get("name", skill_md.parent.name) != skill_md.parent.name:
            raise ValueError(f"{skill_md}: name must match directory name")
        skill_dirs.append(skill_md.parent)
    return skill_dirs


def portable_skill(text: str) -> str:
    """Return a SKILL.md with only the frontmatter fields every tool reads."""
    header, body = text[4:].split("\n---\n", 1)
    kept: list[str] = []
    keep = True
    for line in header.splitlines():
        if line and not line.startswith((" ", "\t", "-", "#")) and ":" in line:
            keep = line.split(":", 1)[0].strip() in PORTABLE_SKILL_FIELDS
        if keep:
            kept.append(line)
    return "---\n" + "\n".join(kept) + "\n---\n" + body


def toml_string(value: str) -> str:
    """Return a TOML basic string literal."""
    escaped = value.replace("\\", "\\\\").replace('"', '\\"')
    return f'"{escaped}"'


def toml_multiline(value: str) -> str:
    """Return a TOML multi-line literal string (no escaping inside)."""
    if "'''" in value:
        raise ValueError("agent body must not contain ''' (TOML literal delimiter)")
    return f"'''\n{value.rstrip()}\n'''"


def render_copilot(agent: AgentDef) -> str:
    header = GENERATED_HEADER.format(src=f"agents/{agent.source.name}")
    return (
        "---\n"
        f"name: {agent.name}\n"
        f"description: {toml_string(agent.meta['description'])}\n"
        "---\n\n"
        f"<!-- {header} -->\n\n"
        f"{agent.body.rstrip()}\n"
    )


def render_codex(agent: AgentDef) -> str:
    header = GENERATED_HEADER.format(src=f"agents/{agent.source.name}")
    return (
        f"# {header}\n"
        f"name = {toml_string(agent.name.replace('-', '_'))}\n"
        f"description = {toml_string(agent.meta['description'])}\n"
        f"developer_instructions = {toml_multiline(agent.body)}\n"
    )


def build(out_root: Path) -> None:
    agents = load_agents()
    skills = validate_skills({agent.name for agent in agents})
    for agent in agents:
        copilot = out_root / ".github" / "agents" / f"{agent.name}.agent.md"
        codex = out_root / ".codex" / "agents" / f"{agent.name}.toml"
        for target, content in ((copilot, render_copilot(agent)), (codex, render_codex(agent))):
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(content, encoding="utf-8")
    for skill_dir in skills:
        copy = out_root / ".agents" / "skills" / skill_dir.name
        shutil.copytree(skill_dir, copy)
        skill_md = copy / "SKILL.md"
        skill_md.write_text(portable_skill(skill_md.read_text(encoding="utf-8")), encoding="utf-8")


GENERATED_DIRS = (Path(".github/agents"), Path(".codex/agents"), Path(".agents/skills"))


def snapshot(root: Path) -> dict[str, bytes]:
    files: dict[str, bytes] = {}
    for rel_dir in GENERATED_DIRS:
        base = root / rel_dir
        if base.exists():
            for path in base.rglob("*"):
                if path.is_file():
                    files[str(path.relative_to(root))] = path.read_bytes()
    return files


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="fail if generated files are out of date")
    args = parser.parse_args()

    with tempfile.TemporaryDirectory() as tmp:
        tmp_root = Path(tmp)
        try:
            build(tmp_root)
        except ValueError as err:
            print(f"error: {err}", file=sys.stderr)
            return 1
        expected = snapshot(tmp_root)

        if args.check:
            actual = snapshot(ROOT)
            stale = sorted(set(expected) ^ set(actual) | {k for k in expected if actual.get(k) != expected[k]})
            if stale:
                print("Generated agent files are out of date. Run: python3 scripts/sync_agents.py", file=sys.stderr)
                for path in stale:
                    print(f"  {path}", file=sys.stderr)
                return 1
            print(f"OK: {len(expected)} generated files up to date.")
            return 0

        for rel_dir in GENERATED_DIRS:
            shutil.rmtree(ROOT / rel_dir, ignore_errors=True)
        for rel, content in expected.items():
            target = ROOT / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(content)
        print(f"Wrote {len(expected)} generated files.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
