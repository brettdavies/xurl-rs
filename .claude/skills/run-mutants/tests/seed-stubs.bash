# shellcheck shell=bash
# The stubs seed.sh needs past its guards, on top of no-signals.bash: a
# cargo-mutants that answers its version and lists from SEED_LIST, an idle
# machine, and free space. `--iterate` lists what cargo-mutants would still run:
# SEED_LIST less the names in the output directory's previously_caught.txt, or
# the file SEED_ITERATE names when a test sets it, for a resume that is not that.

source "$(dirname "${BASH_SOURCE[0]}")/no-signals.bash"

cargo() {
  printf 'cargo %s\n' "$*" >>"$NO_SIGNALS_LOG"
  local arg prev='' out=''
  for arg in "$@"; do
    [ "$prev" != --output ] || out=$arg
    prev=$arg
  done
  case " $* " in
    *" --version "*) echo "cargo-mutants 27.1.0" ;;
    *" --iterate "*)
      if [ -n "${SEED_ITERATE:-}" ]; then
        cat "$SEED_ITERATE"
      else
        grep -v -x -F -f "$out/mutants.out/previously_caught.txt" "$SEED_LIST" || true
      fi
      ;;
    *" --list "*) cat "$SEED_LIST" ;;
  esac
}
pgrep() { return 1; }
df() { printf 'Avail\n9999G\n'; }
