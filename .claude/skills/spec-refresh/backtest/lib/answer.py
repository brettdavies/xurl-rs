#!/usr/bin/env -S python3 -B
"""Answer a build run's stop in the gh stub's state, as Brett answers one in production.

Usage: answer.py <state.json> <record.json> <case.json> <dev endpoint-decisions.json>

It adds a comment from the task's account, after the newest stop comment and with no `spec-refresh:` marker, that gives
each stopped item its settled outcome from expected.json, then removes `spec-refresh:needs-brett` from the PR with an
`unlabeled` event, which clears the hold. Neither lands in writes.jsonl: the replay did not write them. Exit codes: 0 =
answered; 2 = bad input or no stop to answer.
"""

import json
import os
import sys
from datetime import datetime, timedelta, timezone

import expected

HOLD = "spec-refresh:needs-brett"


def outcome_line(settled, entries):
    outcome, target = settled["outcome"], settled.get("target") or ""
    if outcome == "command":
        return f"build it as `xr {target}`."
    if outcome == "flag":
        return f"add it as `xr {target}`."
    if outcome == "fix":
        return f"fix it in {f'`{target}`' if target else 'what the library sends or reads'}."
    if outcome == "library-only":
        return "keep it a library shortcut with no command."
    if outcome == "decision":
        entry = entries.get(target, {})
        text = (f"no command: record it in `endpoint-decisions.json` under `{target}`, status "
                f"`{entry.get('status', settled.get('family'))}`, revisit when "
                f"`{json.dumps(entry.get('revisit_when', 'never'))}`.")
        return f"{text} Reason: {entry['reason']}" if entry.get("reason") else text
    return "no change."


def later(stamps):
    newest = max(datetime.strptime(s, "%Y-%m-%dT%H:%M:%SZ") for s in stamps)
    return (newest + timedelta(seconds=1)).replace(tzinfo=timezone.utc)


def main(argv):
    if len(argv) != 4:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    state_path, record_path, case_path, decisions_path = argv
    for path in (state_path, record_path):
        if os.path.islink(path):
            print(f"{path} is a symlink; the agent's directories hold none the harness follows", file=sys.stderr)
            return 2
    with open(state_path, encoding="utf-8") as handle:
        state = json.load(handle)
    with open(record_path, encoding="utf-8") as handle:
        rows = json.load(handle).get("rows", [])
    with open(case_path, encoding="utf-8") as handle:
        case = json.load(handle)
    with open(decisions_path, encoding="utf-8") as handle:
        entries = {entry["id"]: entry for entry in json.load(handle)["decisions"]}
    pr = state["pull"]["number"]
    comments = state["comments"].get(str(pr), [])
    if not any(c["body"].startswith("<!-- spec-refresh:stop") for c in comments):
        print(f"#{pr} holds no stop comment to answer", file=sys.stderr)
        return 2
    items = {item["item"]: item for item in case["items"]}
    lines = []
    for row in rows:
        if row.get("outcome") != "stop" or row.get("item") not in items:
            continue
        lines.append(f"- `{row['item']}`: {outcome_line(expected.settled(items[row['item']]), entries)}")
    body = "Answers to the stop above:\n\n" + ("\n".join(lines) if lines else "- Go ahead as you recommended.") + "\n"
    stamps = [c["created_at"] for c in comments] + [e["created_at"] for e in state.get("events", {}).get(str(pr), [])]
    at = later(stamps)
    state["next_id"] = state.get("next_id", 1) + 1
    comments.append({"id": state["next_id"], "body": body, "user": {"login": state["login"]},
                     "created_at": at.strftime("%Y-%m-%dT%H:%M:%SZ"), "updated_at": at.strftime("%Y-%m-%dT%H:%M:%SZ"),
                     "html_url": f"https://github.com/brettdavies/xurl-rs/pull/{pr}#issuecomment-{state['next_id']}"})
    state["comments"][str(pr)] = comments
    state["pull"]["labels"] = [label for label in state["pull"]["labels"] if label["name"] != HOLD]
    cleared = (at + timedelta(seconds=1)).strftime("%Y-%m-%dT%H:%M:%SZ")
    state.setdefault("events", {}).setdefault(str(pr), []).append(
        {"event": "unlabeled", "label": {"name": HOLD}, "created_at": cleared})
    with open(state_path, "w", encoding="utf-8") as handle:
        json.dump(state, handle, indent=2)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
