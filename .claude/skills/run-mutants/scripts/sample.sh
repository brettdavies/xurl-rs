#!/usr/bin/env bash
set -uo pipefail

usage() {
  cat <<'EOF'
Usage: sample.sh <run>

Plan M's KTD24 measurements beside a run; launch.sh starts it. Every 10
seconds it appends the 1-minute load, available memory, and the count of
cargo, rustc, and cargo-nextest processes to <run>/samples, and every minute
each build directory's size in MiB to <run>/sizes. It ends when
<run>/exit-code appears, or when the PID in <run>/pid has ended.

Exit codes:
  0   the run ended
  2   a wrong argument, named on stderr
EOF
}

# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
case ${1:-} in
  -h | --help)
    usage
    exit 0
    ;;
esac
[ $# -eq 1 ] || usage_error sample.sh "one argument, <run>"
run=''
require_run sample.sh "$1" run
pass=0
while [ ! -e "$run/exit-code" ]; do
  pid=$(cat "$run/pid" 2>/dev/null || true)
  [ -z "$pid" ] || kill -0 "$pid" 2>/dev/null || break
  now=$(date -Is)
  printf '%s load=%s mem_avail_kb=%s cargo_procs=%s\n' "$now" \
    "$(cut -d' ' -f1 /proc/loadavg)" \
    "$(awk '/^MemAvailable:/ {print $2}' /proc/meminfo)" \
    "$(pgrep -c -x "$BUILD_PROCS")" >>"$run/samples"
  if [ $((pass % 6)) -eq 0 ]; then
    du -s --block-size=1M "$run"/tmp/cargo-mutants-*/ 2>/dev/null \
      | sed "s|^|$now |" >>"$run/sizes"
  fi
  pass=$((pass + 1))
  sleep 10
done
