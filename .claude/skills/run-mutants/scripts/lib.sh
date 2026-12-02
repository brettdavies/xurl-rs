# shellcheck shell=bash
# The scripts that source this file read the values and arrays it sets.
# shellcheck disable=SC2034
# Values here are plan M's (KTD16).

MUTANTS_ROOT=$HOME/.cache/xurl-rs-mutants
MUTANTS_LOCK=$HOME/dev/xurl-rs/.context/perf-measure.lock
MUTANTS_VERSION='cargo-mutants 27.1.0'
DEFAULT_FILLERS=(crates/xurl-cli/src/cli/commands/examples.rs crates/xdk-consumer-check/src/main.rs)
DEFAULT_FLOOR_GB=60
PER_JOB_GB=20
BUILD_PROCS='cargo|rustc|cargo-nextest'

usage_error() { # <script> <message>
  printf '%s: %s (see --help)\n' "$1" "$2" >&2
  exit 2
}

# Moves to the root of the checkout that holds the scripts, where every
# cargo-mutants command runs.
cd_checkout_root() {
  cd "$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse --show-toplevel)" || exit 1
}

is_count() { [[ $1 =~ ^[1-9][0-9]*$ ]]; }
is_size() { [[ $1 =~ ^[0-9]+$ ]]; }

# A run directory holds the commit preflight.sh or seed.sh wrote.
require_run() { # <script> <dir>
  [ -f "$2/commit" ] || usage_error "$1" "$2 is not a run directory: it has no commit file"
}

check_clean() {
  [ -z "$(git status --porcelain)" ] || {
    echo "$1: the tree is not clean: git status --porcelain prints lines" >&2
    return 1
  }
}

check_idle() {
  local busy
  if busy=$(pgrep -a -x "$BUILD_PROCS"); then
    echo "$1: a build is running; wait until none of $BUILD_PROCS runs:" >&2
    printf '%s\n' "$busy" | cut -c1-160 >&2
    return 75
  fi
}

check_disk() { # <script> <dir> <needed GB>
  local avail
  avail=$(df --output=avail -BG "$2" | tail -n 1 | tr -dc '0-9')
  [ "${avail:-0}" -ge "$3" ] || {
    echo "$1: ${avail:-0}G free on the volume of $2, need $3G" >&2
    return 1
  }
}

check_version() { # <script> [the version a batch ran under]
  local want=${2:-$MUTANTS_VERSION} found
  found=$(cargo mutants --version 2>&1)
  [ "$found" = "$want" ] || {
    echo "$1: found '$found', need '$want': cargo install --locked cargo-mutants --version ${want#cargo-mutants }" >&2
    return 1
  }
}

# KTD15: every build directory gets its own target directory.
check_target() {
  local target
  target=$(
    unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR
    cargo metadata --no-deps --format-version 1 | jaq -r .target_directory
  )
  [ "$target" = "$PWD/target" ] || {
    echo "$1: the target directory is $target, not $PWD/target" >&2
    return 1
  }
}

escape_re() { printf '%s' "$1" | sed 's/[][\.*^$+?(){}|]/\\&/g'; }

# Checks a file of mutant names, one per line as `cargo mutants --list` prints
# them, and fills names_flags: -f for each file the names hold and an anchored,
# escaped -F for each name (KTD20).
names_flags() { # <script> <names file>
  local name file n=0
  local -A seen=()
  names_flags=()
  if [ ! -r "$2" ] || [ ! -s "$2" ]; then usage_error "$1" "--names $2: no such file, or empty"; fi
  while IFS= read -r name || [ -n "$name" ]; do
    n=$((n + 1))
    [[ $name =~ ^[^:]+\.rs:[0-9]+:[0-9]+:\ . ]] \
      || usage_error "$1" "--names $2:$n: not a mutant name as --list prints it: $name"
    file=${name%%:*}
    if [ -z "${seen[$file]:-}" ]; then
      seen[$file]=1
      names_flags+=(-f "$file")
    fi
    names_flags+=(-F "^$(escape_re "$name")\$")
  done <"$2"
}

# Fills filler_flags from <run>/fillers: -f for each filler and, when the
# filters select by name, a -F that matches the filler's mutants, which -F
# would otherwise drop (KTD16).
filler_flags() { # <run> <filter>...
  local run=$1 file arg by_name=
  shift
  for arg in "$@"; do
    case $arg in -F* | --re | --re=*) by_name=yes ;; esac
  done
  filler_flags=()
  [ -f "$run/fillers" ] || return 0
  while IFS= read -r file; do
    filler_flags+=(-f "$file")
    [ -z "$by_name" ] || filler_flags+=(-F "^$(escape_re "$file"):")
  done <"$run/fillers"
}

# The filters a run directory records, one argument per line.
read_filters() { # <run>
  filters=()
  [ ! -s "$1/filters" ] || mapfile -t filters <"$1/filters"
}
