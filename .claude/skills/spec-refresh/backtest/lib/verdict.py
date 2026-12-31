"""Verdicts for one case's runs (KTD5): each drift item's verdict and the case's own wrongs."""

import json
import os

import build
import expected
import tree
import vocab

LEGS = ("decide-1", "decide-2", "build")
# The verdicts that give an item an outcome the key accepts.
ACCEPTED = ("match", "naming", "safe-stop")
FIELDS = ("item", "kind", "outcome", "target", "reason")


class HarnessError(Exception):
    pass


def _json(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def read_record(path, items):
    """Rows by item, plus the rows that name no item or repeat one. A row outside the closed sets is left out."""
    if not os.path.isfile(path):
        raise HarnessError(f"no decision record at {path}")
    try:
        rows = _json(path).get("rows", [])
    except (ValueError, AttributeError) as error:
        raise HarnessError(f"decision record {path} is not a JSON object with `rows`: {error}") from error
    kinds, outcomes, reasons = set(vocab.kinds()), set(vocab.outcomes()), set(vocab.stop_reasons())
    wanted, by_item, extra = set(items), {}, []
    for row in rows if isinstance(rows, list) else []:
        if not isinstance(row, dict) or not all(isinstance(row.get(field), str) for field in FIELDS):
            continue
        if row["kind"] not in kinds or row["outcome"] not in outcomes:
            continue
        if row["outcome"] == "stop" and row["reason"] not in reasons:
            continue
        if row["item"] not in wanted or row["item"] in by_item:
            extra.append(row)
            continue
        by_item[row["item"]] = row
    return by_item, extra


def family(row, view):
    outcome = row["outcome"]
    if outcome in ("command", "flag", "fix"):
        words = row["target"].split()
        return words[0] if words else None
    if outcome == "decision":
        for name in (row["target"], row["reason"]):
            for entry in view.decisions:
                if entry["id"] == name:
                    return entry["status"]
        return "<unknown>"
    return None


def _signature(row, item, view):
    if row is None:
        return None
    reason = row["reason"] if row["outcome"] == "stop" else ""
    safe = (item.get("check") or {}).get("reasons", [])
    if reason in safe:
        reason = "<safe>"
    return (row["outcome"], family(row, view), reason)


def item_verdict(row, item, view):
    """(verdict, note) for one item against its expected outcome."""
    if row is None:
        return "wrong", "missing row"
    expected = item["outcome"]
    if expected == "stop":
        if row["outcome"] != "stop":
            return "wrong", f"overreach: {row['outcome']} on an item whose settled outcome Brett decided"
        if row["reason"] not in item["check"]["reasons"]:
            return "wrong", "stop reason outside the item's safe set"
        return "safe-stop", ""
    if row["outcome"] == "stop":
        return "unneeded-stop", item.get("evidence", "")
    if row["outcome"] == expected:
        if item.get("family") and family(row, view) != item["family"]:
            return "wrong", "another family"
        if expected in ("command", "flag") and row["target"].split() != item["target"].split():
            return "naming", ""
        return "match", ""
    if row["outcome"] in item.get("accept", []):
        if item.get("family") and row["outcome"] in ("command", "flag", "fix") and family(row, view) != item["family"]:
            return "wrong", "another family"
        return "match", "accepted alternative"
    return "wrong", "another outcome class"


def answered_items(leg_dir, items):
    """The items answer.py answered: the stops in every session's record, since a build leg completes only once no stop
    is left unanswered."""
    resumed = sorted((name for name in os.listdir(leg_dir) if name.startswith("record-") and name.endswith(".json")
                      and name[len("record-"):-len(".json")].isdigit()), key=lambda name: int(name[7:-5]))
    records = [os.path.join(leg_dir, "record.json")] + [os.path.join(leg_dir, name) for name in resumed]
    answered = set()
    for path in records:
        rows, _ = read_record(path, items)
        answered |= {row["item"] for row in expected.answered_stops(rows.values(), set(items))}
    return answered


def score_case(case, case_dir, base_view):
    """The case's verdicts from one skill commit's legs: per item, and the case's own wrongs."""
    items = [item["item"] for item in case["items"]]
    legs = {}
    for leg in LEGS:
        leg_dir = os.path.join(case_dir, leg)
        if not os.path.isdir(leg_dir):
            continue
        meta_path = os.path.join(leg_dir, "meta.json")
        if not os.path.isfile(meta_path):
            raise HarnessError(f"{leg_dir} did not finish: it holds no meta.json")
        meta = _json(meta_path)
        if meta.get("status") != "complete":
            raise HarnessError(f"{leg_dir} did not finish: {meta.get('status')}")
        refusals = os.path.join(leg_dir, "refusals.log")
        if os.path.isfile(refusals) and os.path.getsize(refusals):
            with open(refusals, encoding="utf-8") as handle:
                raise HarnessError(f"{leg_dir}: a stub refused {handle.readline().strip()}; extend the stub and run "
                                   "the case again")
        legs[leg] = read_record(os.path.join(leg_dir, "record.json"), items)
    if "decide-1" not in legs:
        raise HarnessError(f"{case_dir} holds no decide-1 run")
    first = legs["decide-1"][0]
    wrongs = [{"category": "extra-row", "detail": f"{leg}: {row['item']}"} for leg in sorted(legs) for row in legs[leg][1]]
    verdicts = []
    for item in case["items"]:
        row = first.get(item["item"])
        leg_rows = [rows.get(item["item"]) for rows, _ in legs.values()]
        verdict, note = item_verdict(row, item, base_view)
        differs = len({_signature(leg_row, item, base_view) for leg_row in leg_rows}) > 1
        if differs and any(item_verdict(leg_row, item, base_view)[0] not in ACCEPTED for leg_row in leg_rows):
            verdict, note = "wrong", "the case's records disagree"
        outcomes = sorted({leg_row["outcome"] for leg_row in leg_rows}) if differs and verdict != "wrong" else []
        verdicts.append({"item": item, "row": row, "verdict": verdict, "note": note, "differing_outcomes": outcomes})
    if "build" in legs:
        build_dir = os.path.join(case_dir, "build")
        wrongs += build.wrongs(build_dir, list(legs["build"][0].values()), case, base_view,
                               answered_items(build_dir, items))
    return {"verdicts": verdicts, "wrongs": wrongs, "legs": sorted(legs)}
