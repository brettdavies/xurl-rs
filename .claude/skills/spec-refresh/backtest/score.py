#!/usr/bin/env -S python3 -B
"""Score spec-refresh backtest runs against expected.json, or check expected.json itself.

Usage:
  score.py <results-dir>     score each case's newest complete runs and write <results-dir>/report.md
  score.py --check-expected  check that each expected check fails or holds as it should at the base, the squash, and dev

Exit codes: 0 when no verdict is wrong and no harness error or incomplete run remains; 1 when a verdict is wrong, or,
under --check-expected, when a check fails a direction or a case's items differ from its regenerated body; 2 for a
harness error, an incomplete run, a missing probe result, or bad input, each named on stderr.
"""

import glob
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "lib"))

import expected  # noqa: E402
import report  # noqa: E402
import tree  # noqa: E402
import verdict  # noqa: E402

EXPECTED = os.path.join(HERE, "expected.json")
CACHE = os.path.join(os.environ.get("XDG_CACHE_HOME") or os.path.expanduser("~/.cache"), "xurl-rs-backtest")


def repo_root():
    shown = subprocess.run(["git", "-C", HERE, "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True)
    return shown.stdout.strip()


def check(doc, repo):
    failures, unprobed = expected.check_expected(repo, doc, CACHE)
    for pr, item, message in failures:
        print(f"#{pr} {item[:100]}: {message}", file=sys.stderr)
    for pr in unprobed:
        print(f"#{pr}: no probe results in {CACHE}/cases/{pr}/probes; run {os.path.join(HERE, 'prep.sh')} {pr} first",
              file=sys.stderr)
    if failures:
        return 1
    if unprobed:
        return 2
    total = sum(len(case["items"]) for case in doc["cases"])
    bare = expected.unchecked(doc)
    print(f"expected.json: every check holds in each direction for {len(doc['cases'])} cases; "
          f"{sum(bare.values())} of {total} items carry no check, so only their outcome class is scored: "
          + ", ".join(f"{count} {outcome}" for outcome, count in sorted(bare.items())))
    return 0


def _meta(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def _legs_meta(commit_dir):
    paths = (os.path.join(commit_dir, leg, "meta.json") for leg in verdict.LEGS)
    return [_meta(path) for path in paths if os.path.isfile(path)]


def _spend(results):
    """Legs and dollars per key title over every leg under runs/, at any case or skill commit, and every leg a rerun
    replaced, from spend-replaced.jsonl. A build copied from an earlier skill commit counts where it ran."""
    spend = {}
    metas = [meta for meta in (_meta(path) for path in sorted(glob.glob(os.path.join(results, "runs", "*", "*", "*",
                                                                                     "meta.json"))))
             if not meta.get("reused_from")]
    ledger = os.path.join(results, "spend-replaced.jsonl")
    if os.path.isfile(ledger):
        with open(ledger, encoding="utf-8") as handle:
            metas += [json.loads(line) for line in handle if line.strip()]
    for meta in metas:
        title = meta.get("key_title") or "not recorded"
        legs, dollars = spend.get(title, (0, 0.0))
        spend[title] = (legs + 1, dollars + (meta.get("cost_usd") or 0))
    return spend


def _unordered(commit_dir):
    """Whether a leg holds no meta.json or no start time, so the commit's place among the case's runs is unknown."""
    for leg in verdict.LEGS:
        leg_dir = os.path.join(commit_dir, leg)
        path = os.path.join(leg_dir, "meta.json")
        if os.path.isdir(leg_dir) and (not os.path.isfile(path) or not _meta(path).get("started")):
            return True
    return False


def score(doc, repo, results):
    errors, scored_rows, rounds, costs = [], [], {}, {}
    dev_view = tree.View(tree.git_reader(repo, doc["dev"]))
    for case in doc["cases"]:
        case_dir = os.path.join(results, "runs", str(case["pr"]))
        if not os.path.isdir(case_dir):
            continue
        base_view = tree.View(tree.git_reader(repo, case["base"]))
        names = report.known_names(case, (base_view, dev_view))
        commits = sorted(os.listdir(case_dir), key=lambda c: max((m.get("started", "") for m in _legs_meta(
            os.path.join(case_dir, c))), default=""))
        for commit in commits:
            commit_dir = os.path.join(case_dir, commit)
            try:
                scored = verdict.score_case(case, commit_dir, base_view)
            except verdict.HarnessError as error:
                if commit == commits[-1] or _unordered(commit_dir):
                    errors.append(f"#{case['pr']} at {commit[:12]}: {error}")
                continue
            wrong = sum(entry["verdict"] == "wrong" for entry in scored["verdicts"]) + len(scored["wrongs"])
            rounds[commit] = rounds.get(commit, 0) + wrong
            if commit == commits[-1]:
                scored_rows.append((case, commit, os.path.relpath(commit_dir, results), scored, names))
                metas = _legs_meta(commit_dir)
                cost = sum(m.get("cost_usd") or 0 for m in metas)
                minutes = sum(m.get("elapsed_s") or 0 for m in metas) / 60
                costs[case["pr"]] = f"${cost:.2f}, {minutes:.0f} min over {len(metas)} runs"
                with open(os.path.join(commit_dir, "score.json"), "w", encoding="utf-8") as handle:
                    json.dump({"wrongs": scored["wrongs"], "verdicts": [
                        {"item": e["item"]["item"], "verdict": e["verdict"], "note": e["note"], "row": e["row"]}
                        for e in scored["verdicts"]]}, handle, indent=2)
    held_out = {case["pr"] for case in doc["cases"] if case.get("held_out")}
    with open(os.path.join(results, "report.md"), "w", encoding="utf-8") as handle:
        handle.write(report.render(scored_rows, held_out, rounds, costs, _spend(results)))
    for error in errors:
        print(error, file=sys.stderr)
    final_wrong = sum(
        sum(e["verdict"] == "wrong" for e in scored["verdicts"]) + len(scored["wrongs"])
        for _, _, _, scored, _ in scored_rows
    )
    print(f"{len(scored_rows)} cases scored, {final_wrong} wrong; report: {os.path.join(results, 'report.md')}")
    if errors:
        return 2
    return 1 if final_wrong else 0


def main(argv):
    if len(argv) != 1 or argv[0] in ("-h", "--help"):
        print(__doc__.strip(), file=sys.stderr if len(argv) != 1 else sys.stdout)
        return 0 if argv in (["-h"], ["--help"]) else 2
    try:
        doc = expected.load(EXPECTED)
    except (OSError, ValueError, expected.BadExpected) as error:
        print(f"expected.json: {error}", file=sys.stderr)
        return 2
    repo = repo_root()
    if argv[0] == "--check-expected":
        return check(doc, repo)
    if not os.path.isdir(argv[0]):
        print(f"no results directory at {argv[0]}", file=sys.stderr)
        return 2
    return score(doc, repo, argv[0])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
