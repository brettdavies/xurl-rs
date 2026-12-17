#!/usr/bin/env -S PYTHONDONTWRITEBYTECODE=1 uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Run scripts/generate-changelog.py with this repository's rules for which PRs a release carries.

Usage:
    scripts/release/changelog.py [generate-changelog.py options] [--pr N]...
    scripts/release/changelog.py --missed [--crate NAME] [--tag TAG] [--dev-branch dev] [repo-path]

scripts/generate-changelog.py is vendored verbatim from github-repo-setup and
stays unchanged. This front loads it, changes two of its rules, and runs it with
the remaining arguments, so every option it documents works here the same way.

1. A spec-refresh release is not a boundary of the carried-over window.
   A release whose tag annotation holds a `spec-refresh-release: #<n>` line
   carried one refresh PR and nothing else from the integration branch. The
   generator carries over only the PRs merged between the previous two
   backports, so after two such releases in a row a PR merged before the first
   would reach no changelog. Here the window reaches back across consecutive
   refresh releases to the backport before the newest release that carried the
   whole branch, and the generator's own rule still drops every PR the changelog
   already lists.

2. `--pr N`, repeatable, carries only the named PRs. It applies with
   `--from-dev-prs`, `--bump`, and `--audit-sections`, with or without
   `--crate`, and narrows the PRs those modes read to the ones named. A named PR
   that is outside the window, because a release already carried it or it never
   merged into the integration branch, is refused by number. With `--bump`, the
   rust-version comparison reads the checked-out release branch rather than the
   integration branch, since only the named PRs ship; the generator's report
   still names `origin/<dev-branch>` on that line.

`--missed` writes nothing. It names the PRs rule 1 adds to the window that the
version section neither cites nor could leave out, because their bodies give
this changelog an entry. It exits 1 when there are any, which is what a section
written by the generator alone after two refresh releases looks like; rerun this
front with `--from-dev-prs` to write them in. It exits 0 without reading GitHub
when rule 1 adds nothing.
"""

from __future__ import annotations

import argparse
import importlib.util
import re
import sys
from pathlib import Path

GENERATOR = Path(__file__).resolve().parent.parent / "generate-changelog.py"

# Loading the generator as a module would otherwise leave scripts/__pycache__ in
# the checkout when this runs without the shebang's PYTHONDONTWRITEBYTECODE, and
# a release branch with an untracked file fails the scripts that need a clean tree.
sys.dont_write_bytecode = True

# The line a spec-refresh release's tag annotation carries, written by
# scripts/release/tag-release.sh --note.
REFRESH_NOTE_RE = re.compile(r"^spec-refresh-release: #\d+\s*$", re.MULTILINE)


def load_generator():
    spec = importlib.util.spec_from_file_location("generate_changelog", GENERATOR)
    if spec is None or spec.loader is None:
        print(f"error: cannot load {GENERATOR}", file=sys.stderr)
        sys.exit(1)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


gc = load_generator()
generator_carried_over = gc.carried_over_pr_numbers
generator_unreleased = gc.unreleased_pr_numbers
generator_rust_version_at = gc.rust_version_at

PICKED: list[int] = []
DEV_BRANCH = "dev"


def refresh_release(tag: str) -> bool:
    """Whether TAG's annotation marks a release that carried one refresh PR alone."""
    message = gc.run(["git", "tag", "-l", "--format=%(contents)", tag]).stdout
    return bool(REFRESH_NOTE_RE.search(message))


def carried_over_pr_numbers(
    base: str, prev_tag: str | None, cited: set[int] | None = None
) -> list[int]:
    """The generator's carried-over PRs, with refresh releases left out as boundaries.

    The window ends at the previous release's backport, as the generator's does,
    and opens at the backport before the newest release on the same line that
    was not a refresh release. With no refresh release at the end of the
    history, that is the generator's own window, and its answer stands.
    """
    anchor = gc.release_anchor(base, prev_tag)
    if not anchor:
        return generator_carried_over(base, prev_tag, cited)
    line: str | None = None
    whole_release_seen = False
    start: str | None = None
    proc = gc.run(["git", "log", f"origin/{base}", "--format=%H %s"])
    for entry in proc.stdout.splitlines():
        sha, _, subject = entry.partition(" ")
        found = gc.BOUNDARY_RE.match(subject)
        if line is None:
            if sha != anchor:
                continue
            if not found or not refresh_release(found.group(1)):
                return generator_carried_over(base, prev_tag, cited)
            line = gc.release_line(found.group(1))
        elif found and gc.release_line(found.group(1)) == line:
            if whole_release_seen:
                start = sha
                break
            if not refresh_release(found.group(1)):
                whole_release_seen = True
    if not start:
        return generator_carried_over(base, prev_tag, cited)
    return gc.pr_numbers_in(f"{start}..{anchor}")


def unreleased_pr_numbers(
    base: str, prev_tag: str | None, content: str, version: str | None, prefix: str = ""
) -> list[int]:
    """The generator's unreleased PRs, narrowed to the PRs `--pr` names."""
    numbers = generator_unreleased(base, prev_tag, content, version, prefix)
    if not PICKED:
        return numbers
    outside = [n for n in PICKED if n not in numbers]
    if outside:
        named = ", ".join(f"#{n}" for n in outside)
        gc.fail(
            f"--pr {named}: not among the PRs merged into {base} that no release on "
            f"this tag line carried (since {prev_tag or 'the start'}); a release already "
            "carried it, it never merged there, or the changelog's section for this "
            "release lists it and --tag does not name that release"
        )
    return [n for n in numbers if n in PICKED]


def rust_version_at(ref: str, manifest: str):
    """The generator's reader, pointed at the release branch when only named PRs ship."""
    if PICKED and ref == f"origin/{DEV_BRANCH}":
        ref = "HEAD"
    return generator_rust_version_at(ref, manifest)


gc.carried_over_pr_numbers = carried_over_pr_numbers
gc.unreleased_pr_numbers = unreleased_pr_numbers
gc.rust_version_at = rust_version_at


def missed_mode(args) -> int:
    repo = Path(args.repo_path).resolve()
    cliff_toml = repo / "cliff.toml"
    changelog = repo / "CHANGELOG.md"
    prefix = ""
    crate_config: dict | None = None
    if args.crate:
        crate_config = gc.read_crate_changelog_config(repo, args.crate)
        changelog = crate_config["changelog"]
        prefix = crate_config["tag_prefix"]
    tag = args.tag or gc.release_branch_tag()[1]
    if not tag:
        gc.fail("--missed needs --tag, or a release/vX.Y.Z branch checked out")
    version = gc.version_from_tag(tag, prefix)
    prev = gc.previous_tag(tag, prefix)
    content = changelog.read_text() if changelog.exists() else ""

    wide = set(unreleased_pr_numbers(args.dev_branch, prev, content, version, prefix))
    gc.carried_over_pr_numbers = generator_carried_over
    try:
        narrow = set(generator_unreleased(args.dev_branch, prev, content, version, prefix))
    finally:
        gc.carried_over_pr_numbers = carried_over_pr_numbers
    cited = set(gc.pr_numbers_from_section(gc.extract_version_section(content, version)))
    candidates = sorted(wide - narrow - cited)
    label = crate_config["heading"] if crate_config else "Changelog"
    if not candidates:
        print(f"{changelog.relative_to(repo)} {version}: no PR left out of the window")
        return 0

    owner, repo_name = gc.read_remote_github(cliff_toml)
    if not (owner and repo_name):
        gc.fail("--missed needs [remote.github] owner/repo in cliff.toml")
    if not gc.have("gh"):
        gc.fail("--missed needs the gh CLI")
    gc.ensure_github_token()
    gc.prefetch_prs(owner, repo_name, candidates)
    if crate_config:
        candidates, _ = gc.member_pr_numbers(owner, repo_name, candidates, crate_config)
    heading = rf"^## {re.escape(label)}\s*$"
    missed = [n for n in candidates if gc.collect_entries(owner, repo_name, [n], heading)]
    if not missed:
        print(f"{changelog.relative_to(repo)} {version}: no PR left out of the window")
        return 0
    print(
        f"{changelog.relative_to(repo)} {version} leaves out {len(missed)} PR(s) merged into "
        f"{args.dev_branch} before a spec-refresh release that no release carried: "
        + ", ".join(f"#{n}" for n in missed)
    )
    rerun = ["scripts/release/changelog.py", "--from-dev-prs", "--tag", tag]
    if args.crate:
        rerun += ["--crate", args.crate]
    bump = ["scripts/release/changelog.py", "--bump", "--tag", tag]
    if args.crate:
        bump += ["--crate", args.crate]
    print(f"fix: {' '.join(rerun)}, then check the version against {' '.join(bump)}")
    return 1


def main() -> int:
    global DEV_BRANCH
    front = argparse.ArgumentParser(add_help=False)
    front.add_argument("--pr", action="append", type=int, default=[])
    front.add_argument("--missed", action="store_true")
    front.add_argument("--dev-branch", default="dev")
    ours, rest = front.parse_known_args()
    DEV_BRANCH = ours.dev_branch
    PICKED.extend(dict.fromkeys(ours.pr))

    if ours.missed:
        if PICKED:
            gc.fail("--missed reads the whole window; it takes no --pr")
        missed = argparse.ArgumentParser(prog="changelog.py --missed")
        missed.add_argument("--crate")
        missed.add_argument("--tag")
        missed.add_argument("repo_path", nargs="?", default=".")
        args = missed.parse_args(rest)
        args.dev_branch = ours.dev_branch
        return missed_mode(args)

    if PICKED and not any(m in rest for m in ("--from-dev-prs", "--bump", "--audit-sections")):
        gc.fail("--pr applies with --from-dev-prs, --bump, or --audit-sections")
    sys.argv = [str(GENERATOR), "--dev-branch", ours.dev_branch, *rest]
    return gc.main()


if __name__ == "__main__":
    sys.exit(main())
