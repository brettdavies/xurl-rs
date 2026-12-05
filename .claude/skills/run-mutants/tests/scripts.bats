#!/usr/bin/env bats
#
# The run-mutants scripts' guards: the run-directory check every script that
# takes <run> makes, watch.sh's reading of a tripped canary, seed.sh's refusal
# to resume one and its carry and by-name checks, cleanup.sh's last compare of
# the canary, default-scan.sh's split of the mutants it names into excluded
# and open, and launch.sh's memory-limited scope. Every run directory and canary
# is a scratch one, and every script runs with no-signals.bash, so none signals,
# waits, or deletes, but for the launch.sh runs under make_launch_stubs, whose
# stand-ins on PATH keep a batch from starting.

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
  stubs=$(BASH_ENV="$BATS_TEST_DIRNAME/seed-stubs.bash" NO_SIGNALS_LOG="$LOG" bash -c 'type -t kill trash cargo sleep pgrep df' | sort -u)
  [ "$stubs" = function ] || {
    echo "seed-stubs.bash did not load its stubs; seed.sh runs no further without them" >&2
    return 1
  }
  stubs=$(BASH_ENV="$BATS_TEST_DIRNAME/scan-stubs.bash" NO_SIGNALS_LOG="$LOG" bash -c 'type -t kill trash cargo sleep' | sort -u)
  [ "$stubs" = function ] || {
    echo "scan-stubs.bash did not load its stubs; default-scan.sh runs no further without them" >&2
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

# A scratch git checkout that holds a copy of the scripts at one commit, so
# seed.sh's HEAD and clean-tree checks read a tree this test owns. Sets
# CHECKOUT_SCRIPTS.
make_checkout() {
  mkdir -p "$T/checkout"
  cp -R "$SCRIPTS" "$T/checkout/scripts"
  git -C "$T/checkout" init -q
  git -C "$T/checkout" add scripts
  git -C "$T/checkout" -c user.name=test -c user.email=test@example.invalid \
    -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -q -m scripts
  CHECKOUT_SCRIPTS="$T/checkout/scripts"
}

# A stopped run on the scratch checkout's commit with one filler crate, whose
# outcome files and list the test writes.
make_seed_run() { # <name>
  local dir
  dir=$(make_run "$1")
  git -C "$T/checkout" rev-parse HEAD >"$dir/commit"
  echo 'cargo-mutants 27.1.0' >"$dir/cargo-mutants-version"
  echo 1 >"$dir/jobs"
  echo 0 >"$dir/floor"
  echo crates/filler/src/f.rs >"$dir/fillers"
  mkdir -p "$dir/out/mutants.out"
  echo "$dir"
}

mutant() { printf 'crates/xdk/src/%s.rs:1:1: replace %s -> bool with true\n' "$1" "$1"; }
filler_mutant() { printf 'crates/filler/src/f.rs:3:3: replace f -> bool with true\n'; }

# seed.sh on the scratch checkout, with cargo-mutants listing SEED_LIST for the
# batch, and for the resume what SEED_LIST holds less the names seed.sh seeded,
# unless SEED_ITERATE names a different list.
seed_script() { # <run> <next>
  BASH_ENV="$BATS_TEST_DIRNAME/seed-stubs.bash" NO_SIGNALS_LOG="$LOG" \
    SEED_LIST="$SEED_LIST" SEED_ITERATE="${SEED_ITERATE:-}" \
    timeout 20 bash "$CHECKOUT_SCRIPTS/seed.sh" "$@"
}

@test "seed.sh carries the caught, missed, timeout, unviable, and previously caught names into <next>, less the fillers'" {
  local dir
  make_checkout
  dir=$(make_seed_run carry)
  mutant caught_a >"$dir/out/mutants.out/caught.txt"
  mutant missed_b >"$dir/out/mutants.out/missed.txt"
  mutant timeout_c >"$dir/out/mutants.out/timeout.txt"
  mutant unviable_d >"$dir/out/mutants.out/unviable.txt"
  { mutant earlier_p; mutant earlier_q; filler_mutant; } >"$dir/out/mutants.out/previously_caught.txt"
  {
    mutant caught_a; mutant missed_b; mutant timeout_c; mutant unviable_d
    mutant earlier_p; mutant earlier_q; mutant rest_r; filler_mutant
  } >"$dir/list.txt"
  SEED_LIST="$dir/list.txt" SEED_ITERATE=""
  run seed_script "$dir" "$ROOT/carry-next"
  [ "$status" -eq 0 ]
  [ "$(sort "$ROOT/carry-next/out/mutants.out/previously_caught.txt")" \
    = "$({ mutant caught_a; mutant missed_b; mutant timeout_c; mutant unviable_d; mutant earlier_p; mutant earlier_q; } | sort)" ]
}

@test "seed.sh prints <next> and writes no names when the resume runs exactly the remainder" {
  local dir
  make_checkout
  dir=$(make_seed_run match)
  mutant caught_a >"$dir/out/mutants.out/caught.txt"
  { mutant caught_a; mutant rest_b; mutant rest_c; filler_mutant; } >"$dir/list.txt"
  SEED_LIST="$dir/list.txt" SEED_ITERATE=""
  run seed_script "$dir" "$ROOT/match-next"
  [ "$status" -eq 0 ]
  [ "${lines[-1]}" = "$ROOT/match-next" ]
  [ ! -e "$ROOT/match-next.names" ]
  run grep -qx "trash $ROOT/match-next" "$LOG"
  [ "$status" -eq 1 ]
}

@test "seed.sh refuses a resume that is not the remainder, writes it to <next>.names, and keeps no <next>" {
  local dir
  make_checkout
  dir=$(make_seed_run shard)
  { mutant caught_a; mutant caught_b; } >"$dir/out/mutants.out/caught.txt"
  { mutant caught_a; mutant caught_b; mutant rest_c; mutant rest_d; filler_mutant; } >"$dir/list.txt"
  { mutant rest_c; mutant outside_x; filler_mutant; } >"$T/iterate.txt"
  SEED_LIST="$dir/list.txt" SEED_ITERATE="$T/iterate.txt"
  run seed_script "$dir" "$ROOT/shard-next"
  [ "$status" -eq 1 ]
  [[ $output == *"the resume would run 1 mutants outside the batch's remainder and skip 1 of it"* ]]
  [[ $output == *"run the remainder by name: preflight.sh --area <area> --names $ROOT/shard-next.names"* ]]
  [ "$(cat "$ROOT/shard-next.names")" = "$({ mutant rest_c; mutant rest_d; } | sort)" ]
  grep -qx "trash $ROOT/shard-next" "$LOG"
}

# default-scan.sh with cargo-mutants listing SCAN_ALL without the config and
# SCAN_CONFIGURED with it.
scan_script() { # <arg>...
  BASH_ENV="$BATS_TEST_DIRNAME/scan-stubs.bash" NO_SIGNALS_LOG="$LOG" \
    SCAN_ALL="$SCAN_ALL" SCAN_CONFIGURED="$SCAN_CONFIGURED" \
    timeout 20 bash "$SCRIPTS/default-scan.sh" "$@"
}

@test "default-scan.sh names a Default::default() mutant of Config or EnvOverrides excluded or open, and exits 1 for an open one" {
  local from_env from_overrides
  from_env='crates/xdk/src/config/mod.rs:193:9: replace EnvOverrides::from_env -> Self with Default::default()'
  from_overrides='crates/xdk/src/config/mod.rs:243:9: replace Config::from_overrides -> Self with Default::default()'
  SCAN_ALL="$T/all.txt" SCAN_CONFIGURED="$T/configured.txt"
  printf '%s\n' "$from_env" "$from_overrides" >"$SCAN_ALL"
  printf '%s\n' "$from_overrides" >"$SCAN_CONFIGURED"
  run scan_script -- -f crates/xdk/src/config/mod.rs
  [ "$status" -eq 1 ]
  [ "$output" = "$(printf 'excluded\t%s\nopen\t%s\ndefault-scan.sh: open mutants: 1' "$from_env" "$from_overrides")" ]
  grep -qx 'cargo mutants --workspace --list -f crates/xdk/src/config/mod.rs' "$LOG"
  grep -qx 'cargo mutants --workspace --list --no-config -f crates/xdk/src/config/mod.rs' "$LOG"
}

# Puts a stand-in on PATH for every command launch.sh could start a batch with,
# each recording its arguments in LOG. pgrep reads the machine as idle.
# systemd-run records its PID and XDG_RUNTIME_DIR in LOG.scope, runs nothing,
# and fails as it does with no user manager.
make_launch_stubs() {
  local name code
  mkdir -p "$T/bin" "$T/canary"
  for name in pgrep flock setsid cargo; do
    code=0
    [ "$name" != pgrep ] || code=1
    printf '#!/usr/bin/env bash\necho "%s $*" >>"$NO_SIGNALS_LOG"\nexit %s\n' "$name" "$code" >"$T/bin/$name"
  done
  cat >"$T/bin/systemd-run" <<'EOF'
#!/usr/bin/env bash
echo "systemd-run $*" >>"$NO_SIGNALS_LOG"
echo "$$ ${XDG_RUNTIME_DIR-unset}" >>"$NO_SIGNALS_LOG.scope"
echo 'Failed to connect to bus: No such file or directory' >&2
exit 1
EOF
  chmod +x "$T"/bin/*
  for name in systemd-run pgrep flock setsid cargo; do
    [ "$(PATH="$T/bin:$PATH" bash -c 'command -v "$1"' _ "$name")" = "$T/bin/$name" ] || {
      echo "$name is not the stand-in; launch.sh does not run without it" >&2
      return 1
    }
  done
}

launch_script() { # <arg>...
  PATH="$T/bin:$PATH" NO_SIGNALS_LOG="$LOG" timeout 30 bash "$SCRIPTS/launch.sh" "$@"
}

# The XDG_RUNTIME_DIR launch.sh gives systemd-run when its caller has none.
default_runtime_dir() {
  local dir
  dir=/run/user/$(id -u)
  [ -d "$dir" ] || dir=unset
  echo "$dir"
}

@test "launch.sh refuses a batch whose memory-limited scope cannot start, and leaves <run> unlaunched" {
  local dir
  make_launch_stubs
  dir=$(make_run noscope)
  unset XDG_RUNTIME_DIR
  run launch_script "$dir" --bound 60 --canary "$T/canary"
  [ "$status" -eq 1 ]
  [[ $output == *"the memory-limited scope cannot start, so nothing started"*"Failed to connect to bus"* ]]
  [ ! -e "$dir/pid" ]
  run grep -E '^(setsid|flock|cargo) ' "$LOG"
  [ "$status" -eq 1 ]
  [ "$(cut -d' ' -f2 "$LOG.scope")" = "$(default_runtime_dir)" ]
}

@test "launch.sh runs the batch only through the memory-limited scope, in the process <run>/pid names" {
  local dir
  make_launch_stubs
  dir=$(make_run scoped)
  mkdir "$dir/tmp"
  echo 1 >"$dir/jobs"
  # The canary guard's sleep outlives the run, so nothing here may hold bats's
  # output or fd 3.
  RUN_MUTANTS_DETACHED=1 launch_script "$dir" --bound 60 --floor 0 --canary "$T/canary" \
    >"$T/batch.log" 2>&1 3>&-
  grep -qE "^systemd-run --user --scope --expand-environment=no -p MemoryMax=32G -p MemorySwapMax=0 -p OOMPolicy=continue -- flock -n -E 75 -F [^ ]+ timeout -s INT -k 300 60 cargo mutants --workspace -j1 --output $dir/out\$" "$LOG"
  [ "$(cut -d' ' -f1 "$LOG.scope")" = "$(cat "$dir/pid")" ]
  [ "$(cat "$dir/exit-code")" = 1 ]
  run grep '^cargo ' "$LOG"
  [ "$status" -eq 1 ]
}
