# shellcheck shell=bash
# The stub default-scan.sh needs on top of no-signals.bash: a cargo-mutants that
# lists SCAN_ALL under `--no-config`, every mutant the source gives, and
# SCAN_CONFIGURED otherwise, the mutants .cargo/mutants.toml leaves in the run.

source "$(dirname "${BASH_SOURCE[0]}")/no-signals.bash"

cargo() {
  printf 'cargo %s\n' "$*" >>"$NO_SIGNALS_LOG"
  case " $* " in
    *" --no-config "*) cat "$SCAN_ALL" ;;
    *) cat "$SCAN_CONFIGURED" ;;
  esac
}
