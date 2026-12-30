#!/usr/bin/env -S python3 -B
"""Whether a case's decision-only records agree, which gates its build run.

Usage: agree.py <expected.json> <repo> <case> <record>...

Two records agree when every drift item takes the same (outcome, family, reason) in each, the KTD5 signature, with two
reasons from the item's safe stop set counting as one. Exit codes: 0 = they agree; 1 = they differ, each differing item
named on stdout; 2 = bad input.
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import tree  # noqa: E402
import verdict  # noqa: E402


def main(argv):
    if len(argv) < 4:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    path, repo, pr, records = argv[0], argv[1], int(argv[2]), argv[3:]
    with open(path, encoding="utf-8") as handle:
        case = next((c for c in json.load(handle)["cases"] if c["pr"] == pr), None)
    if case is None:
        print(f"no case #{pr} in {path}", file=sys.stderr)
        return 2
    items = [item["item"] for item in case["items"]]
    try:
        rows = [verdict.read_record(record, items)[0] for record in records]
    except verdict.HarnessError as error:
        print(error, file=sys.stderr)
        return 2
    view = tree.View(tree.git_reader(repo, case["base"]))
    differ = [item["item"] for item in case["items"]
              if len({verdict._signature(r.get(item["item"]), item, view) for r in rows}) > 1]
    for item in differ:
        print(item[:160])
    return 1 if differ else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
