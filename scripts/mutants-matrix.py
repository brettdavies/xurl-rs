#!/usr/bin/env -S PYTHONDONTWRITEBYTECODE=1 uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Turn cargo-mutants runs into a mutant-by-test matrix and four lists.

Usage:
    mutants-matrix.py --out <dir> [--keep <file>] [--accepted <file>]
                      [--tip <commit>] <run>...

Run from the workspace root, since the runs' commits are compared with git. Each
<run> is a run directory holding `commit` (the commit's full SHA), optionally
`fillers` (one file path per line; the mutants of those files are ignored), and
`out/mutants.out` as cargo-mutants wrote it. No two runs at one commit may hold
the same mutant.

Each file's mutants are read from the newest run that mutated it. The tests are
those the baselines at the newest commit given list: a test only an older
baseline lists loses its catches, and stale.txt names it as `departed`.

The newest commit is the one every other run's commit is an ancestor of. A run
on a branch that a squash merge removed from the history is an ancestor of no
commit on the branch it merged into, so a set that holds one beside a run from
after the merge has no newest commit, and --tip names the commit to read the
matrix at instead, usually the base a cut starts from: one of the runs must be
at it, and each file's newest run is that run when it mutated the file, and
otherwise the newest of the runs that did. Either way a file's content at the
commit of the run its mutants come from must equal its content at the newest
commit.

--keep lists tests that are never cut, one per line: `credit` or `no-credit`, a
tab, and nextest's `<binary-id> <test-name>`. --accepted lists missed
struct-field mutants a gap pull request accepted, one per line: file, function,
field, and reason, tab-separated. In both, a line starting with `#` is a comment.

Writes into <dir>: matrix.json, list1-missed.txt, list2-inert.txt,
list3-redundant.txt, list4-sole-catchers.txt, timeouts.txt, and stale.txt.
timeouts.txt gives, under each mutant, the tests that failed before the kill and
the tests the time limit stopped (nextest's SIGTERM).

Exit codes:
    0  every file above is written
    1  a self-check failed and no list is written; one
       `self-check <name>: <mutant or file>: <what disagrees>` line per failure
    2  a wrong argument or input, named with its path (and line)

A self-check line that other runs would clear says which to add or leave out.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from collections import Counter, defaultdict
from dataclasses import dataclass, field, replace
from pathlib import Path

OUTPUTS = (
    "matrix.json",
    "list1-missed.txt",
    "list2-inert.txt",
    "list3-redundant.txt",
    "list4-sole-catchers.txt",
    "timeouts.txt",
    "stale.txt",
)

# nextest right-aligns the status word in a 12-column field, which keeps the
# indented output of a failed test from matching.
STATUS_LINE = re.compile(
    r"^(?=.{12} \[) *(?P<status>[A-Z][A-Z0-9+ -]*) \[[^\]]*\] +\([^)]*\) +"
    r"(?P<binary>\S+) +(?P<name>\S+)\s*$"
)
PROGRESS = {"START", "SLOW", "TERMINATING"}
PASSED = {"PASS", "LEAK"}
CAUSE_LINE = re.compile(r"^\s*Cause:")
FIELD_MUTANT = re.compile(r"delete field (\w+) from struct ")
XDK_SRC = "crates/xdk/src/"
FULL_SHA = re.compile(r"[0-9a-f]{40}")
SUMMARIES = {
    "CaughtMutant": "caught",
    "MissedMutant": "missed",
    "Timeout": "timeout",
    "Unviable": "unviable",
}


class BadInput(Exception):
    """A wrong argument or input file: exit 2."""


@dataclass(frozen=True)
class Mutant:
    name: str
    file: str
    function: str
    genre: str


@dataclass(frozen=True)
class Log:
    listed: frozenset[str]
    failed: frozenset[str]
    walks: frozenset[str]
    stopped: frozenset[str]


@dataclass(frozen=True)
class Record:
    mutant: Mutant
    outcome: str
    # A tree-wide matrix reads millions of result lines, so a mutant's record
    # keeps how many tests its log lists, not their names.
    listed: int
    failed: frozenset[str]
    walks: frozenset[str]
    diff: str
    ran_tests: bool
    stopped: frozenset[str]


@dataclass
class Run:
    path: Path
    commit: str
    records: dict[str, Record]
    lists: dict[str, set[str]]
    baseline: Log
    baseline_ok: bool


@dataclass
class Matrix:
    """The current records of every run, less fillers and superseded ones."""

    records: dict[str, Record] = field(default_factory=dict)
    tests: set[str] = field(default_factory=set)
    walks: set[str] = field(default_factory=set)
    # Tests an older baseline lists and the newest commit's does not.
    departed: set[str] = field(default_factory=set)


def read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError as error:
        raise BadInput(f"{path}: {error.strerror}") from error


def parse_log(path: Path) -> Log:
    listed: set[str] = set()
    failed: set[str] = set()
    walks: set[str] = set()
    stopped: set[str] = set()
    current: str | None = None
    for line in read_text(path).splitlines():
        match = STATUS_LINE.match(line)
        if match:
            status = match["status"]
            test = f"{match['binary']} {match['name']}"
            current = None
            if status in PROGRESS:
                continue
            listed.add(test)
            if status not in PASSED:
                failed.add(test)
                current = test
            if status == "SIGTERM":
                stopped.add(test)
        elif line.startswith("────"):
            current = None
        elif current and CAUSE_LINE.match(line):
            walks.add(current)
    return Log(
        frozenset(listed), frozenset(failed), frozenset(walks), frozenset(stopped)
    )


def read_records(out: Path, skipped: set[str]) -> tuple[dict[str, Record], Log, bool]:
    """Each mutant's record, and the baseline's log and success."""
    outcomes = json.loads(read_text(out / "outcomes.json"))["outcomes"]
    listed = json.loads(read_text(out / "mutants.json"))
    known = {m["name"]: m for m in listed}

    records: dict[str, Record] = {}
    empty: frozenset[str] = frozenset()
    baseline, baseline_ok = Log(empty, empty, empty, empty), False
    for outcome in outcomes:
        scenario = outcome["scenario"]
        if scenario == "Baseline":
            baseline = parse_log(out / outcome["log_path"])
            baseline_ok = outcome["summary"] == "Success"
            continue
        raw = known.get(scenario["Mutant"]["name"], scenario["Mutant"])
        if raw["file"] in skipped:
            continue
        mutant = Mutant(
            raw["name"],
            raw["file"],
            (raw.get("function") or {}).get("function_name", ""),
            raw["genre"],
        )
        summary = SUMMARIES.get(outcome["summary"])
        if summary is None:
            raise BadInput(f"{out}/outcomes.json: {mutant.name}: {outcome['summary']}")
        diff = outcome.get("diff_path")
        log = parse_log(out / outcome["log_path"])
        records[mutant.name] = Record(
            mutant,
            summary,
            len(log.listed),
            log.failed,
            log.walks,
            str(out / diff) if diff else "",
            any(p["phase"] == "Test" for p in outcome["phase_results"]),
            log.stopped,
        )
    return records, baseline, baseline_ok


def read_commit(path: Path) -> str:
    # Runs are matched by this string, so a short or symbolic name would make two
    # runs at one commit look like two commits.
    commit = read_text(path).strip()
    if not FULL_SHA.fullmatch(commit) or commit != resolve(f"{commit}^{{commit}}"):
        raise BadInput(f"{path}: not the full SHA of a commit in this repository")
    return commit


def load_run(path: Path) -> Run:
    out = path / "out" / "mutants.out"
    commit = read_commit(path / "commit")
    fillers = path / "fillers"
    skipped = set(read_text(fillers).split()) if fillers.exists() else set()
    try:
        records, baseline, baseline_ok = read_records(out, skipped)
    except (json.JSONDecodeError, AttributeError, KeyError, TypeError) as error:
        raise BadInput(f"{out}: not a cargo-mutants output ({error!r})") from error
    lists = {
        kind: {
            line
            for line in read_text(out / f"{kind}.txt").splitlines()
            if line.split(":", 1)[0] not in skipped
        }
        for kind in ("caught", "missed")
    }
    return Run(path, commit, records, lists, baseline, baseline_ok)


def git(*args: str) -> subprocess.CompletedProcess[str]:
    done = subprocess.run(["git", *args], check=False, capture_output=True, text=True)
    if done.returncode not in (0, 1):
        raise BadInput(f"git {' '.join(args)}: {done.stderr.strip()}")
    return done


def resolve(name: str) -> str:
    """The object `name` stands for, or nothing."""
    return git("rev-parse", "--quiet", "--verify", name).stdout.strip()


def newest(commits: set[str]) -> str | None:
    """The commit that every other one is an ancestor of, if there is one."""
    for candidate in commits:
        if all(
            git("merge-base", "--is-ancestor", c, candidate).returncode == 0
            for c in commits
        ):
            return candidate
    return None


def refuse_shared(runs: list[Run]) -> None:
    """Refuses a mutant that two runs at one commit hold: neither outranks the other."""
    holder: dict[tuple[str, str], Run] = {}
    for run in runs:
        for name in run.records:
            first = holder.setdefault((run.commit, name), run)
            if first is not run:
                raise BadInput(
                    f"{run.path}: {name}: {first.path} holds it too, at the same "
                    "commit; give one of the two"
                )


def read_tip(name: str | None, runs: list[Run]) -> str | None:
    """The commit `--tip` names, which one of `runs` must be at."""
    if name is None:
        return None
    commit = resolve(f"{name}^{{commit}}")
    if not commit:
        raise BadInput(f"--tip {name}: not a commit in this repository")
    if all(run.commit != commit for run in runs):
        raise BadInput(
            f"--tip {name}: no run is at {commit}; the tests the matrix lists come "
            "from a baseline there"
        )
    return commit


def merge(
    runs: list[Run], given: str | None = None
) -> tuple[Matrix, set[tuple[Path, str]], list[str]]:
    """Reads each file from the newest run that mutated it.

    Returns the matrix, the superseded (run, mutant) pairs, and the failures of the
    checks that compare runs with one another. `given` is the `--tip` commit, which
    stands for the newest of all when no commit is an ancestor of the others.
    """
    refuse_shared(runs)
    matrix = Matrix()
    superseded: set[tuple[Path, str]] = set()
    failures: list[str] = []
    tip = given or newest({run.commit for run in runs})
    by_file: dict[str, list[Run]] = defaultdict(list)
    for run in runs:
        for file in {r.mutant.file for r in run.records.values()}:
            by_file[file].append(run)
    for file, mutating in sorted(by_file.items()):
        at_tip = any(run.commit == tip for run in mutating)
        last = tip if at_tip else newest({run.commit for run in mutating})
        if tip is None:
            failures.append(
                file_content(
                    file,
                    "the runs have no newest commit; --tip names the commit to read "
                    "them at, and one of them must be at it",
                )
            )
        elif last is None:
            failures.append(file_content(file, "its runs have no newest commit"))
        elif git("diff", "--quiet", last, tip, "--", f":(top){file}").returncode:
            failures.append(file_content(file, outdated(file, last, tip, mutating)))
        for run in mutating:
            for name, record in run.records.items():
                if record.mutant.file != file:
                    continue
                if run.commit == last:
                    matrix.records[name] = record
                else:
                    superseded.add((run.path, name))
    return matrix, superseded, failures + keep_newest_tests(runs, tip, matrix)


def outdated(file: str, last: str, tip: str, mutating: list[Run]) -> str:
    """Why `file`'s records are out of date at `tip`, and what clears that."""
    if resolve(f"{tip}:{file}"):
        return (
            f"differs between {last} and {tip}; run it again at {tip} "
            "and give that run too"
        )
    paths = ", ".join(str(run.path) for run in mutating)
    return (
        f"gone at {tip}, so no run there can replace its records; leave out {paths}, "
        f"and run at {tip} what they mutated, the files that hold its code included"
    )


def keep_newest_tests(runs: list[Run], tip: str | None, matrix: Matrix) -> list[str]:
    """Limits the matrix to the tests the baselines at `tip` list."""
    listed = set().union(*(run.baseline.listed for run in runs))
    current = [run.baseline.listed for run in runs if run.commit == tip]
    matrix.tests = set().union(*current) if current else listed
    # A baseline lists only the packages its run mutates, so a package gone whole
    # means no run at `tip` mutated it, not that its tests were deleted.
    missing = {package(t) for t in listed} - {package(t) for t in matrix.tests}
    if missing:
        return [
            f"self-check baseline-partial: {name}: no baseline at {tip} lists a "
            f"test of it; give a run at {tip} that mutates one of its files"
            for name in sorted(missing)
        ]
    matrix.departed = listed - matrix.tests
    failures: list[str] = []
    for name, record in matrix.records.items():
        failed = record.failed - matrix.departed
        if record.outcome == "caught" and record.failed and not failed:
            failures.append(
                f"self-check caught-without-killer: {name}: no test that caught it "
                f"is listed at {tip}; run {record.mutant.file} again at {tip} "
                "and give that run too"
            )
        matrix.records[name] = replace(
            record, failed=failed, stopped=record.stopped - matrix.departed
        )
        matrix.walks |= record.walks - matrix.departed
    return failures


def file_content(file: str, why: str) -> str:
    return f"self-check file-content: {file}: {why}"


def self_checks(runs: list[Run], superseded: set[tuple[Path, str]]) -> list[str]:
    failures: list[str] = []

    def fail(check: str, subject: object, why: str) -> None:
        failures.append(f"self-check {check}: {subject}: {why}")

    for run in runs:
        if not run.baseline_ok or run.baseline.failed:
            for test in sorted(run.baseline.failed) or [str(run.path)]:
                fail("baseline-failed", test, f"the baseline of {run.path} failed")
        current = {
            n: r for n, r in run.records.items() if (run.path, n) not in superseded
        }
        dropped = {n for path, n in superseded if path == run.path}
        missed = {n for n, r in current.items() if r.outcome == "missed"}
        for name in sorted(missed ^ (run.lists["missed"] - dropped)):
            where = "missed.txt" if name in run.lists["missed"] else "outcomes.json"
            fail("missed-list", name, f"missed in {where} alone")
        for name in sorted(run.lists["caught"] - dropped):
            if name in current and not current[name].failed:
                fail("caught-without-killer", name, "its log shows no failed test")
        for name in sorted(missed):
            for test in sorted(current[name].failed):
                fail("missed-with-killer", name, f"its log shows {test} failing")
        expected = len(run.baseline.listed)
        for name, record in sorted(current.items()):
            counted = record.ran_tests and record.outcome != "timeout"
            if counted and record.listed != expected:
                fail(
                    "test-count",
                    name,
                    f"{record.listed} tests listed, {expected} in the baseline",
                )
    return failures


def read_list(path: Path | None, fields: int) -> list[tuple[int, list[str]]]:
    if path is None:
        return []
    rows = []
    for number, line in enumerate(read_text(path).splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) != fields:
            raise BadInput(f"{path}:{number}: {fields} tab-separated fields expected")
        rows.append((number, parts))
    return rows


def read_keep(path: Path | None) -> dict[str, bool]:
    """Each kept test, and whether its catches count."""
    keep = {}
    for number, (credit, test) in read_list(path, 2):
        if credit not in ("credit", "no-credit") or len(test.split()) != 2:
            raise BadInput(f"{path}:{number}: `credit|no-credit<tab>binary test`")
        keep[test] = credit == "credit"
    return keep


def area(file: str) -> str:
    if file.startswith(("crates/xdk/src/store/", "crates/xdk/src/auth/")):
        return "store-auth"
    if file.startswith("crates/xdk/src/webhooks/"):
        return "webhooks"
    if file.startswith(XDK_SRC):
        return "xdk-rest"
    if file.startswith("crates/xurl-cli/"):
        return "cli"
    return "other"


def package(test: str) -> str:
    return test.split()[0].split("::")[0]


def home_area(test: str, catches: set[str], matrix: Matrix) -> str | None:
    if package(test) == "xurl-rs":
        return "cli"
    if not catches:
        return None
    count = Counter(area(matrix.records[m].mutant.file) for m in catches)
    return min(count, key=lambda a: (-count[a], a))


def cover(
    wanted: set[str],
    candidates: dict[str, set[str]],
    kept: set[str],
    walks: set[str],
) -> None:
    """Adds to `kept`, greedily, candidates until they catch every wanted mutant."""
    left = set(wanted)
    for test in kept & candidates.keys():
        left -= candidates[test]
    while left:
        best = min(
            candidates,
            key=lambda t: (-len(candidates[t] & left), t not in walks, t),
        )
        if not candidates[best] & left:
            return
        kept.add(best)
        left -= candidates[best]


@dataclass
class Analysis:
    killers: dict[str, set[str]]
    catches: dict[str, set[str]]
    sole: dict[str, set[str]]
    kept: set[str]
    guard_only: set[str]
    cli_only: set[str]


def analyze(matrix: Matrix, keep: dict[str, bool]) -> Analysis:
    killers = {
        name: set(r.failed)
        for name, r in matrix.records.items()
        if r.outcome == "caught"
    }
    catches: dict[str, set[str]] = defaultdict(set)
    for name, tests in killers.items():
        for test in tests:
            catches[test].add(name)
    credited = {t: m for t, m in catches.items() if keep.get(t, True)}
    sole: dict[str, set[str]] = defaultdict(set)
    guard_only, cli_only = set(), set()
    in_xdk = {n for n in killers if matrix.records[n].mutant.file.startswith(XDK_SRC)}
    for name, tests in killers.items():
        counted = tests & credited.keys()
        if not counted:
            guard_only.add(name)
        elif len(counted) == 1:
            sole[next(iter(counted))].add(name)
        if name in in_xdk and counted and all(package(t) == "xurl-rs" for t in counted):
            cli_only.add(name)

    kept = set(keep) | set(sole)
    xdk_tests = {t: m & in_xdk for t, m in credited.items() if package(t) == "xdk-rs"}
    cover(set().union(*xdk_tests.values()), xdk_tests, kept, matrix.walks)
    cover(set().union(*credited.values()), credited, kept, matrix.walks)
    return Analysis(killers, catches, sole, kept, guard_only, cli_only)


def by_file_and_function(matrix: Matrix, names: set[str]) -> list[str]:
    lines: list[str] = []
    previous = None
    ordered = sorted(
        names,
        key=lambda n: (
            matrix.records[n].mutant.file,
            matrix.records[n].mutant.function,
            n,
        ),
    )
    for name in ordered:
        record = matrix.records[name]
        group = (record.mutant.file, record.mutant.function)
        if group != previous:
            lines.append(f"{group[0]} {group[1]}".rstrip())
            previous = group
        lines.append(f"  {name}\n    {record.diff}")
    return lines


def as_text(rows: list[str]) -> str:
    return "".join(f"{row}\n" for row in rows)


def render(
    matrix: Matrix,
    found: Analysis,
    keep: dict[str, bool],
    accepted: list[tuple[int, list[str]]],
) -> dict[str, str]:
    missed = {n for n, r in matrix.records.items() if r.outcome == "missed"}
    held: dict[str, str] = {}
    stale: list[str] = []
    for _, (file, function, name, reason) in accepted:
        matched = {
            n
            for n in missed
            if matrix.records[n].mutant.file == file
            and matrix.records[n].mutant.function == function
            and (m := FIELD_MUTANT.search(n))
            and m[1] == name
        }
        held.update(dict.fromkeys(matched, reason))
        if not matched:
            stale.append(f"accepted\t{file}\t{function}\t{name}")
    stale += [f"keep\t{t}" for t in sorted(set(keep) - matrix.tests)]
    stale += [f"departed\t{t}" for t in sorted(matrix.departed)]

    list1 = ["# Missed mutants"] + by_file_and_function(matrix, missed - held.keys())
    list1 += ["", "# Caught by no-credit tests alone"]
    list1 += by_file_and_function(matrix, found.guard_only)
    list1 += ["", "# Accepted struct-field mutants"]
    list1 += [f"{n}\n    {why}" for n, why in sorted(held.items())]
    list1 += ["", "# xdk mutants only xr's tests catch (not gaps)"]
    list1 += sorted(found.cli_only)

    inert = sorted(matrix.tests - found.catches.keys())
    list2 = [f"{t}\t(keep list)" if t in keep else t for t in inert]

    list3 = []
    for test in sorted(found.catches.keys() - found.kept):
        covering = sorted(
            {
                k
                for m in found.catches[test]
                for k in found.killers[m] & found.kept
                if keep.get(k, True)
            }
        )
        list3.append(f"{test}\n" + "\n".join(f"  {k}" for k in covering))

    list4 = [
        f"{test}\n" + "\n".join(f"  {m}" for m in sorted(names))
        for test, names in sorted(found.sole.items())
    ]

    timeouts = []
    for name, record in sorted(matrix.records.items()):
        if record.outcome == "timeout":
            timeouts.append(name)
            before = sorted(record.failed - record.stopped)
            timeouts += [f"  failed   {t}" for t in before]
            timeouts += [f"  stopped  {t}" for t in sorted(record.stopped)]

    unviable = sum(r.outcome == "unviable" for r in matrix.records.values())
    data = {
        "mutants": {n: sorted(t) for n, t in sorted(found.killers.items())},
        "tests": {
            t: {
                "catches": sorted(found.catches.get(t, ())),
                "home_area": home_area(t, found.catches.get(t, set()), matrix),
            }
            for t in sorted(matrix.tests | found.catches.keys())
        },
        "unviable": unviable,
    }
    return {
        "matrix.json": json.dumps(data, indent=1) + "\n",
        "list1-missed.txt": as_text(list1),
        "list2-inert.txt": as_text(list2),
        "list3-redundant.txt": as_text(list3),
        "list4-sole-catchers.txt": as_text(list4),
        "timeouts.txt": as_text(timeouts),
        "stale.txt": as_text(stale),
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--keep", type=Path)
    parser.add_argument("--accepted", type=Path)
    parser.add_argument("--tip", metavar="commit")
    parser.add_argument("runs", nargs="+", type=Path, metavar="run")
    args = parser.parse_args()

    try:
        args.out.mkdir(parents=True, exist_ok=True)
        # No list from an earlier call survives a failure of this one.
        for name in OUTPUTS:
            (args.out / name).unlink(missing_ok=True)
        keep = read_keep(args.keep)
        accepted = read_list(args.accepted, 4)
        runs = [load_run(path) for path in args.runs]
        matrix, superseded, failures = merge(runs, read_tip(args.tip, runs))
        failures = self_checks(runs, superseded) + failures
    except (BadInput, OSError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    if failures:
        print("\n".join(failures), file=sys.stderr)
        return 1
    files = render(matrix, analyze(matrix, keep), keep, accepted)
    for name, text in files.items():
        (args.out / name).write_text(text, encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
