#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: preflight.sh --area <label> [--jobs <n>] [--floor <GB>] [--filler <file>]...
                    [--names <file>] [-- <cargo-mutants filter>...]

Plan M's KTD16 steps 1 to 4. Checks the tree, the machine, the disk, and the
cargo-mutants version, then makes the batch's run directory,
~/.cache/xurl-rs-mutants/<label>-<short sha>-<YYYYMMDD-HHMM>/, and prints its
path on stdout. It runs from the root of the checkout that holds it.

Options:
  --area <label>    the area or batch, first in the directory's name (required;
                    letters, digits, '.', '_', '-')
  --jobs <n>        cargo-mutants jobs (default 2, step 9)
  --floor <GB>      free space the run keeps; the check needs <GB> plus 20 per job,
                    and launch.sh and seed.sh read it from the run directory
                    (default 60, step 3)
  --filler <file>   a filler file, repeatable; any given replace the defaults,
                    crates/xurl-cli/src/cli/commands/examples.rs and
                    crates/xdk-consumer-check/src/main.rs. A run with no filters
                    and no --names takes none.
  --names <file>    mutant names, one per line as --list prints them: adds -f for
                    each file and an escaped -F '^<name>$' for each (KTD20)
  -- <filter>...    the area's cargo-mutants filters (-f, -e, -F, -E)

Writes commit, cargo-mutants-version, jobs, floor, fillers, filters, names,
and list.txt (the batch's --list, fillers included) into the run directory.

Exit codes:
  0   the run directory's path is on stdout
  1   a check failed, named on stderr: the tree is not clean, too little free
      space, cargo-mutants is not 27.1.0, the target directory is shared, the
      filters list no mutant, or the run directory exists
  2   a wrong argument, named on stderr
  75  a build is running (cargo, rustc, or cargo-nextest): wait for an idle
      machine, then run it again
EOF
}

# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
me=preflight.sh

area='' jobs=2 floor=$DEFAULT_FLOOR_GB names='' fillers=() filters=()
while [ $# -gt 0 ]; do
  case $1 in
    -h | --help)
      usage
      exit 0
      ;;
    --area | --jobs | --floor | --filler | --names)
      [ $# -ge 2 ] || usage_error $me "$1 needs a value"
      case $1 in
        --area) area=$2 ;;
        --jobs) jobs=$2 ;;
        --floor) floor=$2 ;;
        --filler) fillers+=("$2") ;;
        --names) names=$(realpath -e "$2" 2>/dev/null) || usage_error $me "--names $2: no such file" ;;
      esac
      shift 2
      ;;
    --)
      shift
      filters=("$@")
      break
      ;;
    *) usage_error $me "unknown argument: $1 (cargo-mutants filters go after --)" ;;
  esac
done

[ -n "$area" ] || usage_error $me "--area is required"
[[ $area =~ ^[A-Za-z0-9._-]+$ ]] || usage_error $me "--area $area: use letters, digits, '.', '_', '-'"
is_count "$jobs" || usage_error $me "--jobs $jobs: not a positive whole number"
is_size "$floor" || usage_error $me "--floor $floor: not a whole number of GB"
for arg in "${filters[@]}"; do
  case $arg in
    -j* | --jobs* | --output* | -o* | --iterate | --workspace | --list* | --in-diff*)
      usage_error $me "filter $arg: the scripts set this flag themselves, or no run passes it"
      ;;
  esac
done

cd_checkout_root
names_flags=() filler_flags=()
[ -z "$names" ] || names_flags $me "$names"
if [ ${#filters[@]} -eq 0 ] && [ ${#names_flags[@]} -eq 0 ]; then
  [ ${#fillers[@]} -eq 0 ] || usage_error $me "--filler needs filters: a run over the whole tree takes no fillers"
else
  [ ${#fillers[@]} -gt 0 ] || fillers=("${DEFAULT_FILLERS[@]}")
fi
for file in "${fillers[@]}"; do
  [ -f "$file" ] || usage_error $me "--filler $file: no such file in $PWD"
done

check_clean $me || exit 1
check_idle $me || exit $?
mkdir -p "$MUTANTS_ROOT"
need=$((floor + PER_JOB_GB * jobs))
check_disk $me "$MUTANTS_ROOT" "$need" || exit 1
check_version $me || exit 1
check_target $me || exit 1

sha=$(git rev-parse HEAD)
run=$MUTANTS_ROOT/$area-${sha:0:7}-$(date +%Y%m%d-%H%M)
[ ! -e "$run" ] || {
  echo "$me: $run exists; wait a minute or change --area" >&2
  exit 1
}

refuse() {
  echo "$me: $1" >&2
  trash "$run"
  exit 1
}

mkdir -p "$run/tmp"
echo "$sha" >"$run/commit"
cargo mutants --version >"$run/cargo-mutants-version"
echo "$jobs" >"$run/jobs"
echo "$floor" >"$run/floor"
[ ${#fillers[@]} -eq 0 ] || printf '%s\n' "${fillers[@]}" >"$run/fillers"
all=("${filters[@]}" "${names_flags[@]}")
[ ${#all[@]} -eq 0 ] || printf '%s\n' "${all[@]}" >"$run/filters"
[ -z "$names" ] || cp "$names" "$run/names"
filler_flags "$run" "${all[@]}"
err=$(
  unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR
  cargo mutants --workspace --list "${all[@]}" "${filler_flags[@]}" 2>&1 >"$run/list.txt"
) || refuse "cargo mutants --list failed: $(tail -n 3 <<<"$err")"
own=$(wc -l <"$run/list.txt")
[ ${#fillers[@]} -eq 0 ] || own=$(grep -c -v -F -f <(printf '%s:\n' "${fillers[@]}") "$run/list.txt" || true)
[ "$own" -gt 0 ] || refuse "the filters list no mutant outside the fillers"
if [ -n "$names" ]; then
  missing=$(sort -u "$run/names" | comm -23 - <(sort -u "$run/list.txt"))
  [ -z "$missing" ] || refuse "names --list does not print, so -F matches none of them (KTD20):
$missing"
fi
echo "$me: $(wc -l <"$run/list.txt") mutants, $own outside the fillers; ${need}G free needed" >&2
echo "$run"
