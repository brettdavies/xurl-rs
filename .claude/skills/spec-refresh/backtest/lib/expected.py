"""expected.json: loading, shape checks, and `--check-expected`, which observes every check in each direction (KTD8)."""

import json
import os
import subprocess
import tempfile

import drift
import tree
import vocab

HERE = os.path.dirname(os.path.abspath(__file__))
CHECK_TYPES = ("command", "template", "decision", "text", "probe", "stop")


class BadExpected(Exception):
    pass


def load(path):
    with open(path, encoding="utf-8") as handle:
        doc = json.load(handle)
    outcomes, reasons = set(vocab.outcomes()), set(vocab.stop_reasons())
    for case in doc.get("cases", []):
        for key in ("pr", "base", "squash", "vendor", "items"):
            if key not in case:
                raise BadExpected(f"case {case.get('pr')} lacks `{key}`")
        for item in case["items"]:
            where = f"#{case['pr']} {item.get('item', '?')[:60]}"
            if item.get("outcome") not in outcomes:
                raise BadExpected(f"{where}: outcome {item.get('outcome')!r} is not in run-start.md's set")
            for extra in item.get("accept", []):
                if extra not in outcomes:
                    raise BadExpected(f"{where}: accept {extra!r} is not in run-start.md's set")
            also = item.get("also_names", [])
            if not isinstance(also, list) or not all(isinstance(path, str) and path for path in also):
                raise BadExpected(f"{where}: also_names must be a list of command paths")
            check = item.get("check")
            if check is not None and check.get("type") not in CHECK_TYPES:
                raise BadExpected(f"{where}: check type {check.get('type')!r}")
            if item["outcome"] == "stop":
                if not check or check["type"] != "stop" or not set(check["reasons"]) <= reasons or "settled" not in item:
                    raise BadExpected(f"{where}: a stop item needs a stop check of known reasons and a settled outcome")
    return doc


def settled(item):
    """The outcome answer.py gives a stop on this item: its settled outcome, or its expected one."""
    return item.get("settled") or {"outcome": item["outcome"], "target": item.get("target"), "check": item.get("check")}


def answered_stops(rows, items):
    """The rows answer.py answers after a session: each stop on an item the case lists."""
    return [row for row in rows if isinstance(row, dict) and row.get("outcome") == "stop" and row.get("item") in items]


def probe_results(cache, pr, commit):
    path = os.path.join(cache, "cases", str(pr), "probes", f"{commit}.json")
    if not os.path.isfile(path):
        return None
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def holds(check, view):
    """Whether a command, template, decision, or text check holds in one tree."""
    kind = check["type"]
    if kind == "command":
        return (check["words"] in view.commands) == check["present"]
    if kind == "template":
        return (check["name"] in view.templates) == check["present"]
    if kind == "text":
        return (check["text"] in (view.read(check["path"]) or "")) == check["present"]
    if kind == "decision":
        return any(
            entry["id"] == check["id"]
            and entry["status"] == check["status"]
            and any(tree.covers(pattern, check["operation"]) for pattern in entry.get("operations", []))
            for entry in view.decisions
        )
    raise BadExpected(f"no direction for a {kind} check")


def directions(check, reversed_by):
    """The result a check must give at base, squash, and dev."""
    if check.get("at_base"):
        return {"base": True, "squash": True, "dev": True}
    if check["type"] in ("command", "template", "text") and not check["present"]:
        return {"base": True, "squash": not reversed_by, "dev": True}
    return {"base": False, "squash": not reversed_by, "dev": True}


def regenerated_items(repo, case):
    with tempfile.TemporaryDirectory() as out:
        subprocess.run(
            [os.path.join(HERE, "body.sh"), repo, case["base"], case["squash"], case["vendor"], out],
            check=True,
            capture_output=True,
        )
        with open(os.path.join(out, "body.md"), encoding="utf-8") as handle:
            body = handle.read()
        with open(os.path.join(out, "old.json"), encoding="utf-8") as handle:
            old = json.load(handle)
        with open(os.path.join(out, "new.json"), encoding="utf-8") as handle:
            new = json.load(handle)
    return drift.items(drift.drift_section(body), old, new)


def unchecked(doc):
    """How many items of each outcome carry no check, so the verdict compares their outcome class alone."""
    counts = {}
    for case in doc["cases"]:
        for item in case["items"]:
            if not item.get("check"):
                counts[item["outcome"]] = counts.get(item["outcome"], 0) + 1
    return counts


def check_expected(repo, doc, cache):
    """Failures as (case, item, message), and the cases whose probe results prep has not written."""
    failures, unprobed = [], set()
    dev_view = tree.View(tree.git_reader(repo, doc["dev"]))
    for case in doc["cases"]:
        pr = case["pr"]
        found = regenerated_items(repo, case)
        listed = [item["item"] for item in case["items"]]
        for missing in sorted(set(found) - set(listed)):
            failures.append((pr, missing, "a drift item expected.json does not list"))
        for extra in sorted(set(listed) - set(found)):
            failures.append((pr, extra, "listed in expected.json but not a drift item of the regenerated body"))
        views = {"base": tree.View(tree.git_reader(repo, case["base"])),
                 "squash": tree.View(tree.git_reader(repo, case["squash"])), "dev": dev_view}
        probes = {where: probe_results(cache, pr, case[where] if where != "dev" else doc["dev"])
                  for where in ("base", "squash", "dev")}
        for item in case["items"]:
            for check, reversed_by, label in _checks(item):
                for where, want in directions(check, reversed_by).items():
                    if check["type"] != "probe":
                        if holds(check, views[where]) != want:
                            state = "fails" if want else "holds"
                            failures.append((pr, item["item"], f"{label} {state} at {where}"))
                        continue
                    results = probes[where]
                    if results is None or check["name"] not in results:
                        unprobed.add(pr)
                        continue
                    claim = check["expect"] if want else check["base"]
                    result = results[check["name"]]
                    if any(result.get(key) != value for key, value in claim.items()):
                        failures.append((pr, item["item"], f"probe {check['name']} at {where} gave {result}, not {claim}"))
    return failures, sorted(unprobed)


def _checks(item):
    """Each check on the item with the reversal that decides its directions and the label a failure names it by: the
    item's check, its settled check, and a present command check for each path in `also_names`."""
    check = item.get("check")
    if check and check["type"] != "stop":
        yield check, item.get("reversed_by"), f"{check['type']} check"
    settled = item.get("settled")
    if settled and settled.get("check"):
        yield settled["check"], settled.get("reversed_by"), f"{settled['check']['type']} check"
    for path in item.get("also_names", []):
        yield {"type": "command", "words": path, "present": True}, item.get("reversed_by"), f"also_names `{path}`"
