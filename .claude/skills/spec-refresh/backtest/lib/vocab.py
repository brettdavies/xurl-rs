"""The decision record's closed sets, read from the skill text so the scorer and the skill cannot disagree."""

import os
import re

SKILL = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
WORD = re.compile(r"`([a-z][a-z-]*)`")


def _table_row(path, field):
    with open(os.path.join(SKILL, path), encoding="utf-8") as handle:
        for line in handle:
            if line.startswith(f"| `{field}` |"):
                return line.split("|")[2]
    raise ValueError(f"{path} has no `{field}` row")


def kinds():
    return WORD.findall(_table_row("references/run-start.md", "kind"))


def outcomes():
    return WORD.findall(_table_row("references/run-start.md", "outcome"))


def stop_reasons():
    reasons = []
    with open(os.path.join(SKILL, "references/stops.md"), encoding="utf-8") as handle:
        for line in handle:
            match = re.match(r"^\| `([a-z][a-z-]*)` \|", line)
            if match:
                reasons.append(match.group(1))
    if not reasons:
        raise ValueError("references/stops.md lists no stop reason")
    return reasons
