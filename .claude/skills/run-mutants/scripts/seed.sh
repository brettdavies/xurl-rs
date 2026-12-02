#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: seed.sh <run> <next> [--floor <GB>]

Plan M's KTD16 step 11. Makes <next>, a new run directory for the rest of the
stopped batch in <run>, on the same commit, version, jobs, fillers, filters,
and names. Every mutant <run> finished goes into
<next>/out/mutants.out/previously_caught.txt, less the fillers' mutants, so
launch.sh <next> runs the rest with --iterate and the fillers again. Prints
the counts on stderr and <next> on stdout; then run launch.sh <next>.

Options:
  --floor <GB>   free space the run keeps; the check needs <GB> plus 20 per job
                 (default 60)

Exit codes:
  0   <next> is seeded, and its path is on stdout
  1   a check failed, named on stderr: <next> exists, HEAD is not the batch's
      commit, the tree is not clean, too little free space, cargo-mutants is
      not the batch's version, or nothing is left to run (<next> is not kept)
  2   a wrong argument, named on stderr
  75  a build is running: wait for an idle machine, then run it again
EOF
}

# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
me=seed.sh
args=() floor=$DEFAULT_FLOOR_GB
while [ $# -gt 0 ]; do
  case $1 in
    -h | --help)
      usage
      exit 0
      ;;
    --floor)
      [ $# -ge 2 ] || usage_error $me "--floor needs a value"
      floor=$2
      shift 2
      ;;
    -*) usage_error $me "unknown option: $1" ;;
    *)
      args+=("$1")
      shift
      ;;
  esac
done
[ ${#args[@]} -eq 2 ] || usage_error $me "two arguments, <run> and <next>"
is_size "$floor" || usage_error $me "--floor $floor: not a whole number of GB"
require_run $me "${args[0]}"
run=$(realpath "${args[0]}")
next=$(realpath -m "${args[1]}")
[ -d "$run/out/mutants.out" ] || usage_error $me "$run has no out/mutants.out: it never ran"
[ -d "$(dirname "$next")" ] || usage_error $me "$next: its parent directory does not exist"

cd_checkout_root
[ ! -e "$next" ] || {
  echo "$me: $next exists" >&2
  exit 1
}
[ "$(git rev-parse HEAD)" = "$(cat "$run/commit")" ] || {
  echo "$me: HEAD is not $(cat "$run/commit"), the batch's commit" >&2
  exit 1
}
check_clean $me || exit 1
check_idle $me || exit $?
check_disk $me "$(dirname "$next")" $((floor + PER_JOB_GB * $(cat "$run/jobs"))) || exit 1
check_version $me "$(cat "$run/cargo-mutants-version")" || exit 1

mkdir -p "$next/tmp" "$next/out/mutants.out"
for file in commit cargo-mutants-version jobs fillers filters names; do
  [ ! -f "$run/$file" ] || cp "$run/$file" "$next/"
done
filters=() filler_flags=()
read_filters "$next"
filler_flags "$next" "${filters[@]}"
# A filler stays in the resumed run, or its baseline would drop that crate.
# previously_caught.txt carries what a resumed <run> was itself seeded with.
done_names=$(cat "$run"/out/mutants.out/{caught,missed,timeout,unviable,previously_caught}.txt 2>/dev/null || true)
if [ -f "$next/fillers" ]; then
  done_names=$(grep -v -F -f <(sed 's/$/:/' "$next/fillers") <<<"$done_names" || true)
fi
printf '%s\n' "$done_names" | sed '/^$/d' >"$next/out/mutants.out/previously_caught.txt"

list() {
  (
    unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR
    cargo mutants --workspace --list "$@" "${filters[@]}" "${filler_flags[@]}"
  )
}
batch=$(list | wc -l)
list --iterate --output "$next/out" >"$next/list.txt"
left=$(wc -l <"$next/list.txt")
echo "$me: seeded $(wc -l <"$next/out/mutants.out/previously_caught.txt") names; batch $batch, left to run $left" >&2
own=$left
[ ! -f "$next/fillers" ] || own=$(grep -c -v -F -f <(sed 's/$/:/' "$next/fillers") "$next/list.txt" || true)
[ "$own" -gt 0 ] || {
  echo "$me: nothing is left to run outside the fillers: $run holds the whole batch" >&2
  trash "$next"
  exit 1
}
echo "$next"
