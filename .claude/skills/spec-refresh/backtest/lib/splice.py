#!/usr/bin/env -S python3 -B
"""Print a base's AGENTS.md with today's spec-refresh rules spliced in by heading (KTD6).

Usage: splice.py <base AGENTS.md> <skill-ref AGENTS.md>

Each section named in SECTIONS is replaced by the same section at the skill ref, or appended when the base has none. A
section runs from its heading to the next heading of the same or a higher level.
"""

import re
import sys

SECTIONS = ("Command grammar: flags vs subcommands", "Spec-refresh PRs")
HEADING = re.compile(r"^(#+) (.*?)\s*$")


def find(lines, title):
    for start, line in enumerate(lines):
        match = HEADING.match(line)
        if match and match.group(2) == title:
            level = len(match.group(1))
            for end in range(start + 1, len(lines)):
                after = HEADING.match(lines[end])
                if after and len(after.group(1)) <= level:
                    return start, end
            return start, len(lines)
    return None


def splice(base, ref):
    lines, ref_lines = base.splitlines(keepends=True), ref.splitlines(keepends=True)
    for title in SECTIONS:
        span = find(ref_lines, title)
        if span is None:
            raise ValueError(f"the skill ref's AGENTS.md has no section `{title}`")
        section = ref_lines[span[0]:span[1]]
        here = find(lines, title)
        if here is None:
            lines += ["\n"] + section
        else:
            lines[here[0]:here[1]] = section
    return "".join(lines)


def main(argv):
    if len(argv) != 2:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    with open(argv[0], encoding="utf-8") as base, open(argv[1], encoding="utf-8") as ref:
        try:
            sys.stdout.write(splice(base.read(), ref.read()))
        except ValueError as error:
            print(error, file=sys.stderr)
            return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
