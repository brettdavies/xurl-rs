"""Drift items, by the rule in `references/run-start.md` § The decision record."""

import re

METHODS = ("get", "post", "put", "patch", "delete")
DRIFT_START = "### Drift detail"
DRIFT_END = "### Endpoint decisions"


def operations(spec):
    return {
        f"{method.upper()} {path}"
        for path, entry in spec.get("paths", {}).items()
        for method in entry
        if method in METHODS
    }


def _method_only_path_line(line):
    match = re.match(r"^- `paths\.(/[^`.]*)`: (.*)$", line)
    if not match:
        return False
    changes = re.findall(r"[+\-~]`([^`]+)`", match.group(2))
    return bool(changes) and all(change in METHODS for change in changes)


def drift_section(body):
    """The Drift detail section of a refresh PR body."""
    start = body.index(DRIFT_START) + len(DRIFT_START)
    end = body.index(DRIFT_END, start)
    return body[start:end]


def items(drift, old_spec, new_spec):
    """Every drift item: added operations, removed operations, then the section's list lines."""
    old, new = operations(old_spec), operations(new_spec)
    found = sorted(new - old) + sorted(old - new)
    for line in drift.splitlines():
        if line.startswith("- ") and not _method_only_path_line(line):
            found.append(line)
    return found


def added_operations(old_spec, new_spec):
    return operations(new_spec) - operations(old_spec)
