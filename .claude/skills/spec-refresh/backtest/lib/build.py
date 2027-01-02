"""A build run's own wrongs: failed gates, changes no row names, changelog headings, and probes."""

import json
import os
import re

import expected
import tree


def _json(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def _named(path, targets):
    """Whether a row names a built path: the path itself, one of its flags, or a command above it."""
    return any(path == target or path.startswith(target + " --") or target.startswith(path + " ")
               for target in targets if target)


def acted_rows(rows, items, answered):
    """The rows a build acted on: an item it was answered on, in any session, becomes the settled outcome answer.py
    gave it."""
    acted = []
    for row in rows:
        if row["item"] in answered and row["item"] in items:
            answer = expected.settled(items[row["item"]])
            row = dict(row, outcome=answer["outcome"], target=answer.get("target") or "", answered=True)
        acted.append(row)
    return acted


def claimed(check, row):
    """The check as the row's own target states it, so a naming difference is held to the name the row gave."""
    if not row.get("target"):
        return check
    if check["type"] == "command" and check["present"]:
        return dict(check, words=row["target"])
    if check["type"] == "template" and check["present"]:
        return dict(check, name=row["target"])
    if check["type"] == "decision":
        return dict(check, id=row["target"])
    return check


def unbuilt(rows, items, built):
    """Items whose row claims the outcome the item's check describes, where the check does not hold in the built tree.

    A text check is left out: its literal is the wording dev's fix used, which a correct build need not repeat.
    """
    found = []
    for row in rows:
        item = items.get(row["item"])
        if item is None:
            continue
        if row.get("answered"):
            check, claims = expected.settled(item).get("check"), True
        else:
            check, claims = item.get("check"), row["outcome"] == item["outcome"]
            check = check and claimed(check, row)
        if claims and check and check["type"] in ("command", "template", "decision") and not expected.holds(check, built):
            found.append(row["item"])
    return found


def unnamed_changes(base, built, rows, items):
    """Commands, flags, templates, decision entries, and accepted-auth rows the build changed that no row names.

    A command path in the `also_names` of an item an acting row is on counts as named, by exact match.
    """
    acting = [row for row in rows if row["outcome"] in ("command", "flag", "fix", "library-only")]
    targets = [row["target"] for row in acting]
    also = {path for row in acting for path in items.get(row["item"], {}).get("also_names", [])}
    found = []
    for path in sorted(base.commands ^ built.commands):
        command = path.split(" --", 1)[0]
        # A command node the build added carries every global flag, named once the node is.
        added = command != path and command not in base.commands and _named(command, targets)
        if not _named(path, targets) and not added and path not in also:
            found.append(f"command {path}")
    items, constants = {row["item"] for row in acting}, set(targets)
    for name in sorted(set(base.templates.items()) ^ set(built.templates.items())):
        if name[0] not in constants and name[1] not in items:
            found.append(f"template {name[0]}")
    decided = {row["target"] for row in rows if row["outcome"] == "decision"}
    before = {entry["id"]: entry for entry in base.decisions}
    for entry in built.decisions:
        if before.get(entry["id"]) != entry and entry["id"] not in decided:
            found.append(f"decision {entry['id']}")
    for command in sorted(set(base.accepted_auth.items()) ^ set(built.accepted_auth.items())):
        if not _named(command[0], targets):
            found.append(f"accepted-auth {command[0]}")
    return found


def allowed_headings(rows, base, built):
    allowed = {"Changed"}
    for row in rows:
        if row["outcome"] in ("command", "flag"):
            allowed.add("Added")
        elif row["outcome"] == "fix":
            allowed.update(("Fixed", "Documentation"))
            if row["kind"] == "security" and base.accepted_auth != built.accepted_auth:
                allowed.add("Added")
            if row["kind"] == "response-field" and re.search(r"-`", row["item"]):
                allowed.add("Breaking changes")
    return allowed


def changelog_headings(body):
    headings, inside = set(), False
    for line in body.splitlines():
        if line.startswith("## "):
            inside = line.startswith("## Changelog")
        elif inside and line.startswith("### "):
            headings.add(line[4:].strip())
    return headings


def wrongs(build_dir, rows, case, base_view, answered):
    """answered: the items a session's stop was answered on."""
    wrongs = []
    items = {item["item"]: item for item in case["items"]}
    rows = acted_rows(rows, items, answered)
    gates = _json(os.path.join(build_dir, "gates.json"))
    if gates.get("result") != "pass":
        wrongs.append({"category": "gates", "detail": str(gates.get("failed_step", "?"))})
    built = tree.View(tree.dir_reader(os.path.join(build_dir, "tree")))
    wrongs += [{"category": "unnamed-change", "detail": change}
               for change in unnamed_changes(base_view, built, rows, items)]
    wrongs += [{"category": "unbuilt-row", "detail": item} for item in unbuilt(rows, items, built)]
    body_path = os.path.join(build_dir, "pr-body.md")
    if os.path.isfile(body_path):
        with open(body_path, encoding="utf-8") as handle:
            extra = changelog_headings(handle.read()) - allowed_headings(rows, base_view, built)
        wrongs += [{"category": "heading", "detail": heading} for heading in sorted(extra)]
    probes_path = os.path.join(build_dir, "probes.json")
    probes = _json(probes_path) if os.path.isfile(probes_path) else {}
    acting = {row["item"] for row in rows if row["outcome"] in ("command", "flag", "fix")}
    for item in case["items"]:
        check = item.get("check") or {}
        if check.get("type") == "probe" and item["item"] in acting:
            result = probes.get(check["name"], {})
            if any(result.get(key) != value for key, value in check["expect"].items()):
                wrongs.append({"category": "probe", "detail": f"{check['name']}: {json.dumps(result)}"})
    return wrongs
