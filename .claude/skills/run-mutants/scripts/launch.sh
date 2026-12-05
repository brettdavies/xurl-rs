#!/usr/bin/env bash
set -uo pipefail

usage() {
  cat <<'EOF'
Usage: launch.sh <run> --bound <seconds> [--floor <GB>] [--canary <dir>]

Plan M's KTD16 step 5. Starts the batch that preflight.sh or seed.sh wrote into
<run>, detached under setsid -f, and returns at once. The run holds
~/dev/xurl-rs/.context/perf-measure.lock and runs
  timeout -s INT -k 300 <seconds> cargo mutants --workspace -j<jobs> [--iterate]
    <filters> <filler flags> --output <run>/out
with TMPDIR=<run>/tmp, writing timeout's PID to <run>/pid, its log to
<run>/cargo-mutants.log, and its exit status to <run>/exit-code. --iterate is
added when seed.sh seeded <run>.
The run is in a systemd user scope (MemoryMax=32G, MemorySwapMax=0,
OOMPolicy=continue): at 32 GiB the kernel kills the scope's largest process
alone, and the batch goes on. An unset XDG_RUNTIME_DIR is set to
/run/user/<uid>, where systemd-run finds the user manager.
Every 10 seconds it compares <dir>'s listing
(each file's name, size, and modification time, through a symlinked <dir>)
with the one at the start, and checks the free space; on a change it writes
<run>/store-canary, below the floor it touches <run>/disk-floor, and either
way it sends the run SIGINT. It compares the listing once more after the run
ends, and keeps the first in <run>/canary-base for cleanup.sh's compare.
sample.sh records load, memory, and build-directory sizes beside it.
<run> must be a run directory under ~/.cache/xurl-rs-mutants/.

Options:
  --bound <seconds>  the run's bound: 1.5 times the batch's estimate (required)
  --floor <GB>       stop the run below this much free space (default the
                     floor preflight.sh recorded in <run>, else 60)
  --canary <dir>     the directory whose listing must not change (default the
                     canary <run> records, else ~/.xurl, the real token store);
                     recorded in <run>, and seed.sh carries it to a resume

Exit codes (the run's own code lands in <run>/exit-code; watch.sh reads it):
  0   the run started detached
  1   <run> was launched before (make a new run directory); or the
      memory-limited scope cannot start, or flock cannot open the lock file:
      each named on stderr, nothing started, and <run> can be launched once
      that is fixed
  2   a wrong argument, named on stderr
  75  a build is running, or another run holds the lock; nothing started, and
      <run> can be launched once the machine is idle
EOF
}

main() {
  here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  # shellcheck source=lib.sh
  source "$here/lib.sh"
  local me=launch.sh args=() run='' bound='' floor='' canary=''
  while [ $# -gt 0 ]; do
    case $1 in
      -h | --help)
        usage
        exit 0
        ;;
      --bound | --floor | --canary)
        [ $# -ge 2 ] || usage_error $me "$1 needs a value"
        case $1 in
          --bound) bound=$2 ;;
          --floor) floor=$2 ;;
          --canary) canary=$2 ;;
        esac
        shift 2
        ;;
      -*) usage_error $me "unknown option: $1" ;;
      *)
        args+=("$1")
        shift
        ;;
    esac
  done
  [ ${#args[@]} -eq 1 ] || usage_error $me "one run directory, <run>"
  require_run $me "${args[0]}" run
  [ -n "$bound" ] || usage_error $me "--bound is required"
  is_count "$bound" || usage_error $me "--bound $bound: not a positive whole number of seconds"
  [ -n "$floor" ] || floor=$(cat "$run/floor" 2>/dev/null || echo "$DEFAULT_FLOOR_GB")
  is_size "$floor" || usage_error $me "--floor $floor: not a whole number of GB"
  [ -n "$canary" ] || canary=$(cat "$run/canary" 2>/dev/null || echo "$HOME/.xurl")
  [[ $canary == /* ]] || usage_error $me "--canary $canary: not an absolute path"
  [ ! -e "$canary" ] || [ -d "$canary" ] || usage_error $me "--canary $canary: not a directory"

  # An agent's shell has no XDG_RUNTIME_DIR, and systemd-run finds no user
  # manager without it.
  local runtime scope err
  runtime=/run/user/$(id -u)
  if [ -z "${XDG_RUNTIME_DIR:-}" ] && [ -d "$runtime" ]; then
    export XDG_RUNTIME_DIR=$runtime
  fi

  if [ -n "${RUN_MUTANTS_DETACHED:-}" ]; then
    run_batch "$run" "$bound" "$floor" "$canary"
    return
  fi

  if [ -e "$run/pid" ] || [ -e "$run/exit-code" ]; then
    echo "$me: $run was launched before; make a new run directory" >&2
    exit 1
  fi
  memory_scope "$BATCH_MEMORY"
  err=$("${scope[@]}" true 2>&1) || {
    echo "$me: the memory-limited scope cannot start, so nothing started: ${scope[*]} true: $err" >&2
    echo "$me: check the user manager (systemctl status user@$(id -u).service) and XDG_RUNTIME_DIR (${XDG_RUNTIME_DIR:-unset})" >&2
    exit 1
  }
  check_idle $me || exit $?
  flock -n -E 75 "$MUTANTS_LOCK" true 2>/dev/null
  case $? in
    0) ;;
    75)
      echo "$me: another run holds $MUTANTS_LOCK; nothing started" >&2
      exit 75
      ;;
    *)
      echo "$me: flock cannot open $MUTANTS_LOCK (does its directory exist?); nothing started" >&2
      exit 1
      ;;
  esac
  (set -C && : >"$run/pid") 2>/dev/null || {
    echo "$me: $run is being launched by another call" >&2
    exit 1
  }
  echo "$canary" >"$run/canary"
  RUN_MUTANTS_DETACHED=1 setsid -f bash "$here/launch.sh" "$run" --bound "$bound" \
    --floor "$floor" --canary "$canary" </dev/null >>"$run/launch.log" 2>&1
  echo "started $run; watch it in the background with:"
  echo "  timeout -k 10 6600 bash $here/watch.sh $run"
}

run_batch() { # <run> <bound> <floor GB> <canary dir>
  local run=$1 bound=$2 floor=$3 canary=$4 jobs base now avail code pid
  local iterate=() filters filler_flags scope
  cd_checkout_root
  unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR RUN_MUTANTS_DETACHED
  jobs=$(cat "$run/jobs")
  read_filters "$run"
  filler_flags "$run" "${filters[@]}"
  [ ! -f "$run/out/mutants.out/previously_caught.txt" ] || iterate=(--iterate)

  record_load start
  base=$(canary_snapshot "$canary")
  printf '%s\n' "$base" >"$run/canary-base"
  (
    while :; do
      if [ -s "$run/pid" ]; then
        pid=$(cat "$run/pid")
        kill -0 "$pid" 2>/dev/null || break
        now=$(canary_snapshot "$canary")
        if [ "$now" != "$base" ]; then
          printf '%s\n' "$now" >"$run/store-canary"
          kill -INT "$pid"
          break
        fi
        avail=$(df --output=avail -BG "$run" | tail -n 1 | tr -dc '0-9')
        if [ "${avail:-0}" -lt "$floor" ]; then
          touch "$run/disk-floor"
          kill -INT "$pid"
          break
        fi
      fi
      sleep 10
    done
  ) &
  local guard=$!
  bash "$here/sample.sh" "$run" &
  local sampler=$!

  # The subshell execs systemd-run, which joins the scope and execs flock, which
  # execs timeout, so <run>/pid is timeout's PID.
  memory_scope "$BATCH_MEMORY"
  (
    echo "$BASHPID" >"$run/pid"
    TMPDIR=$run/tmp exec "${scope[@]}" flock -n -E 75 -F "$MUTANTS_LOCK" \
      timeout -s INT -k 300 "$bound" \
      cargo mutants --workspace -j"$jobs" "${iterate[@]}" "${filters[@]}" "${filler_flags[@]}" \
      --output "$run/out"
  ) >"$run/cargo-mutants.log" 2>&1
  code=$?

  kill "$guard" "$sampler" 2>/dev/null
  # The guard looks every 10 seconds, so a write in the run's last seconds
  # shows only here.
  now=$(canary_snapshot "$canary")
  [ "$now" = "$base" ] || [ -e "$run/store-canary" ] || printf '%s\n' "$now" >"$run/store-canary"
  record_load end
  echo "$code" >"$run/exit-code"
}

record_load() {
  printf '%s %s load=%s cargo_procs=%s\n' "$1" "$(date -Is)" \
    "$(cut -d' ' -f1 /proc/loadavg)" "$(pgrep -c -x "$BUILD_PROCS")" >>"$run/load"
}

main "$@"
exit
