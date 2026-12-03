#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: check-names.sh <run>...

Plan M's KTD20 check on a by-name rerun. Reads the expected names from the
first <run>'s names file (preflight.sh --names writes it) and the outcomes of
every <run> given, a batch and its resumes, from out/mutants.out/outcomes.json.
Prints one line per expected name, tab-separated: its outcome (caught, missed,
timeout, unviable), or absent when no run tested it. Mutants outside the names,
such as the struct-field mutants of the named files and the fillers', are not
judged here.

Exit codes:
  0   every expected name has an outcome
  1   a name is absent: the rerun does not count; refresh the file (KTD20)
  2   a wrong argument, named on stderr
EOF
}

# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
me=check-names.sh
case ${1:-} in
  -h | --help)
    usage
    exit 0
    ;;
esac
[ $# -ge 1 ] || usage_error $me "one <run> or more"
runs=() files=() run=''
for arg in "$@"; do
  require_run $me "$arg" run
  [ -f "$run/out/mutants.out/outcomes.json" ] || usage_error $me "$run has no out/mutants.out/outcomes.json"
  runs+=("$run")
  files+=("$run/out/mutants.out/outcomes.json")
done
[ -s "${runs[0]}/names" ] || usage_error $me "${runs[0]} has no names file: it was not a by-name run"

# One input stream, since jaq runs its program over each file apart. A later
# run's outcome for a name replaces an earlier one's.
lines=$(cat "${files[@]}" | jaq -rn --rawfile names "${runs[0]}/names" '
  ([inputs | .outcomes[] | select(.scenario | type == "object") | {(.scenario.Mutant.name): .summary}]
    | add // {}) as $o
  | $names | split("\n")[] | select(length > 0) | "\($o[.] // "absent")\t\(.)"')
sed -e 's/^CaughtMutant\t/caught\t/' -e 's/^MissedMutant\t/missed\t/' \
  -e 's/^Timeout\t/timeout\t/' -e 's/^Unviable\t/unviable\t/' <<<"$lines"
absent=$(grep -c '^absent' <<<"$lines" || true)
[ "$absent" -eq 0 ] || {
  echo "$me: expected names with no outcome: $absent" >&2
  exit 1
}
