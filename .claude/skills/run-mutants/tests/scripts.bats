#!/usr/bin/env bats
#
# The run-mutants scripts' guards: the run-directory check every script that
# takes <run> makes, watch.sh's reading of a tripped canary, seed.sh's refusal
# to resume one, and cleanup.sh's last compare of the canary. Every run
# directory and canary is a scratch one under RUN_MUTANTS_ROOT, and every
# script runs with no-signals.bash, so none signals, waits, or deletes.

setup() {
  SCRIPTS="$(cd "$BATS_TEST_DIRNAME/../scripts" && pwd)"
  T="$BATS_TEST_TMPDIR"
  mkdir -p "$T/root"
  ROOT="$(cd "$T/root" && pwd -P)"
  export RUN_MUTANTS_ROOT="$ROOT"
  LOG="$T/no-signals.log"
  : >"$LOG"
  STANDIN=""
  STANDIN_DIR=""
  # Bash skips a BASH_ENV file it cannot read without a word, so a test stops
  # here unless every stub loads, before any script runs unstubbed.
  local stubs
  stubs=$(BASH_ENV="$BATS_TEST_DIRNAME/no-signals.bash" bash -c 'type -t kill trash cargo sleep' | sort -u)
  [ "$stubs" = function ] || {
    echo "no-signals.bash did not load its stubs; no script runs without them" >&2
    return 1
  }
}

teardown() {
  if [ -n "$STANDIN" ]; then
    kill "$STANDIN" 2>/dev/null || true
  fi
  if [ -n "$STANDIN_DIR" ]; then
    rmdir "$STANDIN_DIR"
  fi
}

# Runs scripts/<name>.sh under the stubs, bounded so a script that loops ends.
script() { # <name> <arg>...
  local name=$1
  shift
  BASH_ENV="$BATS_TEST_DIRNAME/no-signals.bash" NO_SIGNALS_LOG="$LOG" \
    timeout 20 bash "$SCRIPTS/$name.sh" "$@"
}

# require_run's answer for <path>: the refusal and exit 2, or the resolved path.
guard() { # <path>
  bash -c 'source "$1/lib.sh"; require_run test "$2" run; echo "accepted $run"' _ "$SCRIPTS" "$1"
}

make_run() { # <name>
  mkdir -p "$ROOT/$1"
  echo 0000000 >"$ROOT/$1/commit"
  echo "$ROOT/$1"
}

# A run directory outside the root. Its pid and exit-code stop a script that
# skips the root check before it launches or waits on anything.
make_outside() {
  mkdir -p "$T/outside/tmp"
  echo 0000000 >"$T/outside/commit"
  echo 1 >"$T/outside/pid"
  echo 0 >"$T/outside/exit-code"
  echo "$T/outside"
}

# A finished run whose canary is a scratch directory, with the listing
# launch.sh takes as the run begins in canary-base.
make_watched_run() { # <name>
  local dir canary="$T/canary-$1"
  dir=$(make_run "$1")
  echo 0 >"$dir/exit-code"
  mkdir -p "$canary"
  touch "$canary/auth.yml"
  echo "$canary" >"$dir/canary"
  bash -c 'source "$1/lib.sh"; canary_snapshot "$2"' _ "$SCRIPTS" "$canary" >"$dir/canary-base"
  echo "$dir"
}

refused_outside() {
  [ "$status" -eq 2 ] && [[ $output == *"is not under $ROOT"* ]]
}

@test "require_run refuses an empty path, and the refusal ends the calling shell" {
  run guard ''
  [ "$status" -eq 2 ]
  [[ $output == *"the run directory argument is empty"* ]]
  [[ $output != *accepted* ]]
}

@test "require_run refuses a path that does not exist, and a file" {
  run guard "$ROOT/missing"
  [ "$status" -eq 2 ]
  [[ $output == *"is not a directory"* ]]
  touch "$ROOT/file"
  run guard "$ROOT/file"
  [ "$status" -eq 2 ]
  [[ $output == *"is not a directory"* ]]
}

@test "require_run refuses a run directory outside the root, the root itself, and a path that climbs out" {
  make_run run >/dev/null
  run guard "$(make_outside)"
  refused_outside
  echo 0000000 >"$ROOT/commit"
  run guard "$ROOT"
  refused_outside
  run guard "$ROOT/run/../../outside"
  refused_outside
}

@test "require_run refuses a symlink under the root that leads out of it" {
  ln -s "$(make_outside)" "$ROOT/link"
  run guard "$ROOT/link"
  refused_outside
}

@test "require_run accepts a run directory under the root, through a symlink, as its resolved path" {
  make_run run >/dev/null
  ln -s "$ROOT/run" "$T/into"
  run guard "$T/into"
  [ "$status" -eq 0 ]
  [ "$output" = "accepted $ROOT/run" ]
}

@test "cleanup.sh refuses a run directory outside the root and signals or trashes nothing" {
  run script cleanup "$(make_outside)"
  refused_outside
  [ ! -s "$LOG" ]
}

@test "cleanup.sh with no run directory, an empty one, or /tmp signals nothing under /tmp" {
  STANDIN_DIR=$(mktemp -d /tmp/run-mutants-bats.XXXXXX)
  (cd "$STANDIN_DIR" && exec sleep 300) >/dev/null 2>&1 3>&- &
  STANDIN=$!
  run script cleanup
  [ "$status" -eq 2 ]
  run script cleanup ''
  [ "$status" -eq 2 ]
  run script cleanup /tmp
  [ "$status" -eq 2 ]
  [ ! -s "$LOG" ]
  kill -0 "$STANDIN"
}

@test "every other script that takes a run directory refuses one outside the root" {
  local outside
  outside=$(make_outside)
  run script launch "$outside" --bound 60
  refused_outside
  run script watch "$outside"
  refused_outside
  run script sample "$outside"
  refused_outside
  run script check-names "$outside"
  refused_outside
  run script seed "$outside" "$ROOT/next"
  refused_outside
  make_run run >/dev/null
  run script seed "$ROOT/run" "$T/next"
  refused_outside
  [ ! -e "$T/next" ]
  [ ! -s "$LOG" ]
}

@test "watch.sh reads a tripped canary ahead of every exit code" {
  local code dir
  for code in 0 1 2 3 4 75 124 137 99; do
    dir=$(make_run "code$code")
    echo "$code" >"$dir/exit-code"
    echo 'auth.yml 0 1.0' >"$dir/store-canary"
    run script watch "$dir"
    [ "$status" -eq 0 ]
    [[ $output == "finished: $code: the canary tripped"* ]] || {
      echo "exit code $code read as: $output"
      false
    }
  done
}

@test "watch.sh's died: line reads a tripped canary first" {
  local dir
  dir=$(make_run died)
  mkdir "$dir/out"
  echo 'auth.yml 0 1.0' >"$dir/store-canary"
  run script watch "$dir"
  [ "$status" -eq 0 ]
  [[ $output == "died: "*"the canary tripped"* ]]
}

@test "seed.sh refuses a run whose canary tripped and makes no <next>" {
  local dir
  dir=$(make_run tripped)
  mkdir -p "$dir/out/mutants.out"
  echo 'auth.yml 0 1.0' >"$dir/store-canary"
  run script seed "$dir" "$ROOT/tripped-resume"
  [ "$status" -eq 1 ]
  [[ $output == *"store-canary exists: the canary tripped, so the batch does not resume"* ]]
  [ ! -e "$ROOT/tripped-resume" ]
}

@test "cleanup.sh's last compare trips on a canary write after the run ended" {
  local dir
  dir=$(make_watched_run late)
  touch "$T/canary-late/late"
  run script cleanup "$dir"
  [ "$status" -eq 1 ]
  [[ $output == *"the canary changed since the run began"* ]]
  grep -q '^late ' "$dir/store-canary"
  run grep -qx "trash $dir/canary-base" "$LOG"
  [ "$status" -eq 1 ]
}

@test "cleanup.sh compares once: an unchanged canary trashes canary-base" {
  local dir
  dir=$(make_watched_run quiet)
  run script cleanup "$dir"
  [ "$status" -eq 0 ]
  [ ! -e "$dir/store-canary" ]
  grep -qx "trash $dir/canary-base" "$LOG"
}
