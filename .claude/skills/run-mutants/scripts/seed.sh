#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: seed.sh <run> <next> [--floor <GB>]

Plan M's KTD16 step 11. Makes <next>, a new run directory for the rest of the
stopped batch in <run>, on the same commit, version, jobs, floor, canary,
fillers, filters, and names. Every mutant <run> finished goes into
<next>/out/mutants.out/previously_caught.txt, less the fillers' mutants, so
launch.sh <next> runs the rest with --iterate and the fillers again. Prints
the counts on stderr and <next> on stdout; then run launch.sh <next>. Both
paths must be under ~/.cache/xurl-rs-mutants/.

The resume's --list must be <run>'s list less what <run> finished. A --shard
batch fails that, since cargo-mutants drops the finished mutants before it
slices, so the slice moves: seed.sh then writes the remainder to <next>.names
for a by-name run (preflight.sh --names) and keeps no <next>.

Options:
  --floor <GB>   free space the run keeps; the check needs <GB> plus 20 per job
                 (default the floor <run> records, else 60)

Exit codes:
  0   <next> is seeded, and its path is on stdout
  1   a check failed, named on stderr: <run> holds store-canary (the batch
      does not resume), <next> exists, HEAD is not the batch's commit, the
      tree is not clean, too little free space, cargo-mutants is not the
      batch's version, cargo mutants --list failed, nothing is left to run,
      or the resume would not run the remainder (<next> is not kept)
  2   a wrong argument, named on stderr
  75  a build is running: wait for an idle machine, then run it again
EOF
}

# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
me=seed.sh
args=() floor='' run='' next=''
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
require_run $me "${args[0]}" run
under_root $me "${args[1]}" next
[ -n "$floor" ] || floor=$(cat "$run/floor" 2>/dev/null || echo "$DEFAULT_FLOOR_GB")
is_size "$floor" || usage_error $me "--floor $floor: not a whole number of GB"
[ -d "$run/out/mutants.out" ] || usage_error $me "$run has no out/mutants.out: it never ran"
[ -d "$(dirname "$next")" ] || usage_error $me "$next: its parent directory does not exist"

cd_checkout_root
[ ! -e "$run/store-canary" ] || {
  echo "$me: $run/store-canary exists: the canary tripped, so the batch does not resume; stop and report (SKILL.md § 4.1)" >&2
  exit 1
}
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
# A <next> this script made and did not finish seeding is not kept.
trap 'trash "$next"' EXIT
for file in commit cargo-mutants-version jobs floor canary fillers filters names; do
  [ ! -f "$run/$file" ] || cp "$run/$file" "$next/"
done
filters=() filler_flags=()
read_filters "$next"
filler_flags "$next" "${filters[@]}"
# The names on stdin less the fillers' mutants.
not_fillers() {
  if [ -f "$next/fillers" ]; then
    grep -v -F -f <(sed 's/$/:/' "$next/fillers") || true
  else
    cat
  fi
}
# A filler stays in the resumed run, or its baseline would drop that crate.
# previously_caught.txt carries what a resumed <run> was itself seeded with.
cat "$run"/out/mutants.out/{caught,missed,timeout,unviable,previously_caught}.txt 2>/dev/null \
  | not_fillers | sed '/^$/d' >"$next/out/mutants.out/previously_caught.txt" || true

list() {
  (
    unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR
    cargo mutants --workspace --list "$@" "${filters[@]}" "${filler_flags[@]}"
  )
}
batch=$(list | wc -l)
list --iterate --output "$next/out" >"$next/list.txt"
echo "$me: seeded $(wc -l <"$next/out/mutants.out/previously_caught.txt") names; batch $batch, left to run $(wc -l <"$next/list.txt")" >&2
got=$(not_fillers <"$next/list.txt" | sort -u)
[ -n "$got" ] || {
  echo "$me: nothing is left to run outside the fillers: $run holds the whole batch" >&2
  exit 1
}
want=$(not_fillers <"$run/list.txt" | sort -u | comm -23 - <(sort -u "$next/out/mutants.out/previously_caught.txt"))
[ "$got" = "$want" ] || {
  printf '%s\n' "$want" >"$next.names"
  echo "$me: the resume would run $(comm -13 <(echo "$want") <(echo "$got") | wc -l) mutants outside the batch's remainder and skip $(comm -23 <(echo "$want") <(echo "$got") | wc -l) of it, as a --shard batch does; run the remainder by name: preflight.sh --area <area> --names $next.names" >&2
  exit 1
}
trap - EXIT
echo "$next"
