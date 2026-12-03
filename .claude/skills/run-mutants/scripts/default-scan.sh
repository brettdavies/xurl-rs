#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: default-scan.sh [--type <T>]... -- <cargo-mutants filter>...

Plan M's KTD22 check before an area's first batch. Lists the area's mutants
with and without .cargo/mutants.toml, and names each that replaces a body with
a value built from Default::default() of a listed type: its return type names
the type, or it returns Self from the type's own impl. The list is read from
the source, so a mutant that cannot compile is named too. Prints one line per
mutant, tab-separated:
  excluded  <name>   an exclude_re entry already keeps it out of the run
  open      <name>   it would run, and its tests might get the real store or X

Options:
  --type <T>   a type whose default() reaches the real home directory, the real
               token store, or X's production host, repeatable (default Config
               and EnvOverrides: Config::default() is Config::new(), which reads
               the process environment, and EnvOverrides::default() names no
               override, so a client built on either sends to https://api.x.com).
               Find others by reading what
               rg -n 'impl Default for|derive\(.*Default' crates/*/src lists.

Exit codes:
  0   no mutant is open
  1   a mutant is open: give it a safety entry (KTD22) before the batch runs,
      unless reading shows its default() never reaches the store or X, such as
      one that calls the mutated function again and recurses
  2   a wrong argument, named on stderr: cargo-mutants refused the filters, or
      they list no mutant
EOF
}

# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
me=default-scan.sh
types=() filters=()
while [ $# -gt 0 ]; do
  case $1 in
    -h | --help)
      usage
      exit 0
      ;;
    --type)
      [ $# -ge 2 ] || usage_error $me "--type needs a value"
      [[ $2 =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] || usage_error $me "--type $2: not a type name"
      types+=("$2")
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
[ ${#filters[@]} -gt 0 ] || usage_error $me "the area's filters are required after --"
[ ${#types[@]} -gt 0 ] || types=(Config EnvOverrides)

cd_checkout_root
list() { # [--no-config]
  local out
  out=$(
    unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR
    cargo mutants --workspace --list "$@" "${filters[@]}"
  ) || usage_error $me "cargo mutants --list $* failed, as printed above"
  [ -n "$out" ] || usage_error $me "the filters list no mutant: ${filters[*]}"
  printf '%s\n' "$out"
}
# usage_error ends only the command substitution; || exit carries its code.
configured=$(list) || exit
all=$(list --no-config) || exit
replaced='^[^:]+:[0-9]+:[0-9]+: replace (.+) -> (.+) with (.*Default::default\(\).*)$'
open=0
while IFS= read -r name; do
  [[ $name =~ $replaced ]] || continue
  fn=${BASH_REMATCH[1]} ret=${BASH_REMATCH[2]}
  for type in "${types[@]}"; do
    names_type="(^|[^A-Za-z0-9_])$type([^A-Za-z0-9_]|\$)"
    names_self='(^|[^A-Za-z0-9_])Self([^A-Za-z0-9_]|$)'
    in_impl="^($type::|<impl .* for $type>::)"
    if [[ $ret =~ $names_type ]] || { [[ $ret =~ $names_self ]] && [[ $fn =~ $in_impl ]]; }; then
      if grep -qxF -- "$name" <<<"$configured"; then
        printf 'open\t%s\n' "$name"
        open=$((open + 1))
      else
        printf 'excluded\t%s\n' "$name"
      fi
      break
    fi
  done
done <<<"$all"
[ "$open" -eq 0 ] || {
  echo "$me: open mutants: $open" >&2
  exit 1
}
