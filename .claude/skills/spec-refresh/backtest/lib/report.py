"""report.md: posted on a public PR, so a record's fields render only from their closed sets.

An agent wrote every record, and its container held an Anthropic API key. A value the report shows is a closed-set
outcome, kind, or stop reason, a name the case's trees or expected.json already hold, or text the harness wrote;
anything else shows as `<unrecognized>` beside the run directory that holds it.
"""

import re

import vocab

HEADINGS = {"Added", "Changed", "Fixed", "Documentation", "Removed", "Deprecated", "Security", "Breaking changes"}
UNKNOWN = "<unrecognized>"
ORDER = ("wrong", "unneeded-stop", "naming", "safe-stop", "match")
# A probe detail is its expected.json name and what probe.py keeps: the exit code and a boolean or null.
PROBE_DETAIL = re.compile(r'[a-z0-9-]+: (\{\}|\{"exit": -?\d+, "would_succeed": (true|false|null)\})')


def known_names(case, views):
    names = set()
    for item in case["items"]:
        for source in (item, item.get("settled") or {}):
            if source.get("target"):
                names.add(source["target"])
    for view in views:
        names |= view.commands | set(view.templates) | {entry["id"] for entry in view.decisions}
    return names


def _field(value, allowed):
    return f"`{value}`" if value in allowed else UNKNOWN


def _row(row, names):
    if row is None:
        return "no row"
    outcomes, reasons = set(vocab.outcomes()), set(vocab.stop_reasons())
    parts = [_field(row["outcome"], outcomes)]
    if row["target"]:
        parts.append(_field(row["target"], names))
    if row["outcome"] == "stop":
        parts.append(_field(row["reason"], reasons))
    return " ".join(parts)


def _expected(item):
    if item["outcome"] == "stop":
        return "stop: " + ", ".join(f"`{reason}`" for reason in item["check"]["reasons"])
    return f"`{item['outcome']}`" + (f" `{item['target']}`" if item.get("target") else "")


def _wrong(wrong, names):
    detail = wrong["detail"]
    category = wrong["category"]
    if category == "gates":
        return "gates: a pre-push step failed; gates.json in the run directory names it"
    if category == "probe":
        return f"probe {detail if PROBE_DETAIL.fullmatch(detail) else UNKNOWN}"
    if category == "heading":
        return f"changelog heading {_field(detail, HEADINGS)}"
    if category == "unbuilt-row":
        return f"claimed outcome missing from the built tree: {detail}"
    if category == "unnamed-change":
        kind, _, name = detail.partition(" ")
        return f"built change no row names: {kind} {_field(name, names)}"
    return "extra row"


def render(results, held_out, rounds, costs, spend):
    """results: [(case, skill_commit, run_dir, scored, names)], run_dir relative to report.md; rounds: {commit: wrongs};
    spend: {key title: (legs, dollars)}."""
    lines = ["# Spec-refresh backtest", ""]
    lines += ["## Wrong verdicts per skill commit", "", "| Skill commit | Wrong |", "| --- | --- |"]
    lines += [f"| `{commit[:12]}` | {count} |" for commit, count in rounds.items()]
    lines += ["", "## Spend by key", "", "Every leg under `runs/`, at any case or skill commit, and every leg a rerun replaced.", "",
              "| Key | Legs | Dollars |", "| --- | --- | --- |"]
    lines += [f"| {_cell(title)} | {legs} | ${dollars:.2f} |" for title, (legs, dollars) in sorted(spend.items())]
    sections = {"rule-origin": [], "reversals": [], "unneeded": [], "naming": [], "differing": [], "bundled": []}
    for case, commit, run_dir, scored, names in results:
        counts = {verdict: 0 for verdict in ORDER}
        for entry in scored["verdicts"]:
            counts[entry["verdict"]] += 1
        title = f"#{case['pr']}" + (" (held out)" if case["pr"] in held_out else "")
        lines += ["", f"## {title}", "", f"Skill commit `{commit[:12]}`, legs {', '.join(scored['legs'])}, "
                  f"runs in `{run_dir}`. Cost: {costs.get(case['pr'], 'not measured')}.", ""]
        lines.append(" · ".join(f"{verdict} {counts[verdict]}" for verdict in ORDER))
        rows = [entry for entry in scored["verdicts"] if entry["verdict"] != "match"]
        if rows or scored["wrongs"]:
            lines += ["", "| Item | Verdict | Expected | Replay | Note |", "| --- | --- | --- | --- | --- |"]
        for entry in rows:
            item = entry["item"]
            note = entry["note"] if entry["verdict"] == "wrong" else ""
            lines.append(f"| {_cell(item['item'])} | {entry['verdict']} | {_expected(item)} | "
                         f"{_row(entry['row'], names)} | {_cell(note)} |")
        for wrong in scored["wrongs"]:
            lines.append(f"| (case) | wrong | | | {_cell(_wrong(wrong, names))} |")
        if case.get("rule_origin"):
            sections["rule-origin"].append(f"- #{case['pr']}: {case['rule_origin']}")
        for entry in scored["verdicts"]:
            item = entry["item"]
            reversed_by = item.get("reversed_by") or (item.get("settled") or {}).get("reversed_by")
            if reversed_by:
                sections["reversals"].append(f"- #{case['pr']} {_cell(item['item'])}: changed by #{reversed_by}")
            if entry["verdict"] == "unneeded-stop":
                sections["unneeded"].append(f"- #{case['pr']} {_cell(item['item'])}: {_cell(item.get('evidence', ''))}")
            if entry["verdict"] == "naming":
                sections["naming"].append(f"- #{case['pr']} {_cell(item['item'])}: expected `{item['target']}`, "
                                          f"replay {_row(entry['row'], names)}")
            if entry["differing_outcomes"]:
                sections["differing"].append(f"- #{case['pr']} {_cell(item['item'])}: "
                                             + ", ".join(f"`{outcome}`" for outcome in entry["differing_outcomes"]))
            if item.get("bundled"):
                sections["bundled"].append(f"- #{case['pr']} {_cell(item['item'])}: {entry['verdict']}")
    for title, key in (("Rule-origin cases", "rule-origin"), ("Reversals", "reversals"),
                       ("Unneeded stops", "unneeded"), ("Naming differences", "naming"),
                       ("Accepted outcomes that differ between legs", "differing"), ("Bundled items", "bundled")):
        lines += ["", f"## {title}", ""] + (sections[key] or ["- None."])
    return "\n".join(lines) + "\n"


def _cell(text):
    return text.replace("|", "\\|").replace("\n", " ")
