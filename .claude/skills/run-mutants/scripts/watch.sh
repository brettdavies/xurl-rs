#!/usr/bin/env bash
set -uo pipefail

usage() {
  cat <<'EOF'
Usage: watch.sh <run>

Plan M's KTD16 step 10. Start it in the background under a bound, and again
each time it ends with 124:
  timeout -k 10 6600 bash watch.sh <run>
Every 10 seconds it reads <run>, and exits 0 with one line on stdout once
any holds:
  finished: <code>: <step 7's reading>  <run>/exit-code exists
  quiet: ...                            nothing under <run>/out was written for
                                        30 minutes, nor <run>/pid since the
                                        launch, a stall: read the tail of the
                                        newest file in <run>/out/mutants.out/log/,
                                        then stop the run with
                                        kill -INT "$(cat <run>/pid)"
  died: ...                             no exit-code, and no live run for three
                                        checks in a row: read <run>/launch.log,
                                        then cleanup.sh, or the canary's
                                        reading when <run>/store-canary exists
<run> must be a run directory under ~/.cache/xurl-rs-mutants/.

Exit codes:
  0    the run finished, went quiet, or died
  2    a wrong argument, named on stderr
  124  timeout's bound: start it again
EOF
}

# KTD16 step 7's reading of <run>/exit-code. A tripped canary outranks the
# code, since a run can end 0, 2, 3, 124, or 137 with the trip in it.
meaning() { # <run> <code>
  local run=$1
  if [ -e "$run/store-canary" ]; then
    echo "the canary tripped, so something wrote where the run must not: cleanup.sh, then stop and report; the batch does not resume"
    return
  fi
  case $2 in
    0 | 2 | 3) echo "results (0 all caught, 2 some missed, 3 some timed out): cleanup.sh, then mutants-matrix.py" ;;
    4) echo "the baseline failed in the copy: read $run/out/mutants.out/log/baseline.log (KTD9's class), cleanup.sh, then stop and report" ;;
    1)
      if [ -e "$run/disk-floor" ]; then
        echo "the disk floor tripped: cleanup.sh, free space, then seed.sh"
      elif grep -q interrupted < <(tail -n 5 "$run/cargo-mutants.log"); then
        echo "interrupted: cleanup.sh, then seed.sh"
      else
        echo "a usage error, or the memory-limited scope did not start: read $run/cargo-mutants.log"
      fi
      ;;
    75) echo "another run holds the lock and nothing started: make a new run directory once it is free; never remove the lock" ;;
    124) echo "the bound was reached: cleanup.sh, then seed.sh, sized by outcomes.json's per-mutant time" ;;
    137) echo "cargo-mutants was killed 5 minutes after the bound: cleanup.sh, then seed.sh" ;;
    *) echo "an internal error, or timeout could not start the command: cleanup.sh, then stop and report $run/cargo-mutants.log" ;;
  esac
}

# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
case ${1:-} in
  -h | --help)
    usage
    exit 0
    ;;
esac
[ $# -eq 1 ] || usage_error watch.sh "one argument, <run>"
run=''
require_run watch.sh "$1" run
dead=0
while :; do
  # -s: launch.sh's write truncates the file before it holds the code.
  if [ -s "$run/exit-code" ]; then
    code=$(cat "$run/exit-code")
    echo "finished: $code: $(meaning "$run" "$code")"
    exit 0
  fi
  if run_live "$run"; then
    dead=0
  else
    dead=$((dead + 1))
  fi
  if [ "$dead" -ge 3 ]; then
    if [ -e "$run/store-canary" ]; then
      echo "died: no exit-code, and no live run: $(meaning "$run" died)"
    else
      echo "died: no exit-code, and no live run: read $run/launch.log, then cleanup.sh"
    fi
    exit 0
  fi
  # seed.sh writes <run>/out before the run starts, and <run>/pid marks the start.
  if [ -d "$run/out" ] && [ -z "$(find "$run/out" "$run/pid" -mmin -30 -print -quit 2>/dev/null)" ]; then
    echo "quiet: nothing under $run/out written for 30 minutes"
    exit 0
  fi
  sleep 10
done
