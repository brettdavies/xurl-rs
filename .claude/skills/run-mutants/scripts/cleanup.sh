#!/usr/bin/env bash
set -uo pipefail

usage() {
  cat <<'EOF'
Usage: cleanup.sh <run>

Plan M's KTD16 step 8, after every run, whatever its exit code. Lists each
process whose working directory is <run>/tmp or under it (cargo, nextest, and test
processes cargo-mutants left in their own process groups), sends each group
SIGINT, then SIGKILL after 30 seconds, until none is left. Then empties each
build directory with cargo clean and trashes it, and trashes <run>/tmp.
<run>/out stays. <run> must be a run directory under ~/.cache/xurl-rs-mutants/,
checked before the scan.

Exit codes:
  0   nothing is left running, and no build directory is left
  1   the run is live (stop it first: kill -INT "$(cat <run>/pid)"), a process
      survived three rounds (listed on stdout, nothing trashed), or a build
      directory is left
  2   a wrong argument, named on stderr: <run> is missing, empty, not a
      directory, not under ~/.cache/xurl-rs-mutants/, or holds no commit file;
      nothing is signalled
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
[ $# -eq 1 ] || usage_error cleanup.sh "one argument, <run>"
run=''
require_run cleanup.sh "$1" run
if [ ! -e "$run/exit-code" ] && [ -s "$run/pid" ] && kill -0 "$(cat "$run/pid")" 2>/dev/null; then
  echo "cleanup.sh: the run is live; stop it first: kill -INT $(cat "$run/pid")" >&2
  exit 1
fi
own=$(ps -o pgid= -p $$ | tr -d ' ')

# "pid pgid command" for every process whose working directory is <run>/tmp or under it.
scan() {
  local proc cwd pid
  for proc in /proc/[0-9]*; do
    cwd=$(readlink "$proc/cwd" 2>/dev/null) || continue
    case $cwd/ in
      "$run"/tmp/*)
        pid=${proc#/proc/}
        printf '%s %s %s\n' "$pid" "$(ps -o pgid= -p "$pid" | tr -d ' ')" \
          "$(tr '\0' ' ' <"$proc/cmdline" 2>/dev/null | cut -c1-160)"
        ;;
    esac
  done
}

groups_of() { awk '{print $2}' <<<"$1" | sort -u | grep -vx -e "$own" -e 0 -e 1; }

echo "scan:"
found=$(scan)
echo "${found:-  (nothing)}"
for _ in 1 2 3; do
  [ -z "$found" ] && break
  for pgid in $(groups_of "$found"); do
    echo "kill -INT -- -$pgid"
    kill -INT -- "-$pgid" 2>/dev/null
  done
  for _ in 1 2 3; do
    sleep 10
    [ -z "$(scan)" ] && break
  done
  found=$(scan)
  for pgid in $(groups_of "$found"); do
    echo "kill -KILL -- -$pgid"
    kill -KILL -- "-$pgid" 2>/dev/null
  done
  found=$(scan)
done
echo "scan after:"
echo "${found:-  (nothing)}"
[ -z "$found" ] || exit 1

for dir in "$run"/tmp/cargo-mutants-*; do
  [ -d "$dir" ] || continue
  (
    unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR
    cargo clean --manifest-path "$dir/Cargo.toml"
  )
  trash "$dir"
done
[ ! -d "$run/tmp" ] || trash "$run/tmp"
left=$(find "$run" -maxdepth 2 -type d -name 'cargo-mutants-*' | wc -l)
echo "build directories left: $left"
[ "$left" -eq 0 ]
