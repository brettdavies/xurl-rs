#!/usr/bin/env bash
# Canonical version: 2026.12.20 (rust)
#
# Output discipline guard for a Rust CLI. Two invariants:
#
# 1. No `println!`, `eprintln!`, `print!`, `eprint!`, or a macro EXTRA_MACROS
#    names appears in the searched trees outside the files allowed to print, so
#    every user-visible line goes through the CLI's output layer. Each of those
#    allowed entries matches a file that holds such a macro, so a leftover entry
#    never exempts a file in silence.
# 2. When library globs are set, no library module reaches a terminal handle
#    (`io::stdout()`, `io::stderr()`, their types, or a raw fd): the binary owns
#    the terminal, and a library reports through its caller or `tracing`.
#
# Doc comments and ordinary comments are ignored unless MATCH_COMMENTS is true,
# in which case a commented-out macro call is a finding too. Skipping comments
# takes a lookahead, so only then does a search need a ripgrep built with PCRE2.
#
# Skeleton: set the CUSTOMIZE values below for this repository.
#
# Exit codes: 0 = clean; 1 = one or more checks failed, after every check has
# run and each failing one has printed a forbidden macro or handle with its file
# and line, or the allowed entries that no macro needs; 2 = rg is not
# installed, SEARCH_PATHS is empty, has an entry that does not exist, or has one
# this user cannot read (each such entry named, then the fix, before any search),
# its temporary file for rg's errors cannot be created, or a search failed (rg's
# own error if it printed one, then the fix: PCRE2 when rg lacks it, else a
# pointer to rg's error),
# which ends the run at once whatever failed before it. Every line the script
# prints starts with `lint-stdio:`, except rg's and mktemp's own errors.
set -euo pipefail

# CUSTOMIZE: the trees to search, the files allowed to print (rg globs, each
# relative to the repository root), the repo's own print macros to forbid
# beside the four std ones (names without the `!`, such as a retired output
# macro), and the library sources that must never reach a terminal handle
# (empty to skip invariant 2).
#
# The two members that ship are searched; the unpublished consumer-check crate
# is an embedder and prints like one. No file is allowed to print: `OutputConfig`
# owns no I/O handles, since its print methods take `&mut dyn Write`, so a file
# that trips this guard is bypassing that writer rather than needing an
# exemption. Library diagnostics are `tracing` events.
SEARCH_PATHS=(crates/xdk/src crates/xurl-cli/src)
PRINT_ALLOWED=()
EXTRA_MACROS=()
LIBRARY_GLOBS=('crates/xdk/src/**/*.rs')
MATCH_COMMENTS=false

# say LINE...: prints every line of the arguments behind the script's name, so a
# log that runs several guards shows which one spoke.
say() {
  printf '%s\n' "$@" | sed 's/^/lint-stdio: /'
}

command -v rg >/dev/null || {
  say "rg is not installed (brew install ripgrep)" >&2
  exit 2
}

cd "$(dirname "$0")/.."

if [ "${#SEARCH_PATHS[@]}" -eq 0 ]; then
  say "SEARCH_PATHS is empty" "fix: list the trees to search in SEARCH_PATHS" >&2
  exit 2
fi

# A missing or unreadable entry gets its own fix line here, before any search;
# rg alone would print its error and exit 2. A directory needs search permission
# as well as read.
missing=()
unreadable=()
for path in "${SEARCH_PATHS[@]}"; do
  if [ ! -e "$path" ]; then
    missing+=("${path:-''}")
  elif [ ! -r "$path" ] || { [ -d "$path" ] && [ ! -x "$path" ]; }; then
    unreadable+=("$path")
  fi
done
refused=0
if [ "${#missing[@]}" -gt 0 ]; then
  say "SEARCH_PATHS entries that do not exist:" "${missing[@]/#/  }" \
    "fix: correct SEARCH_PATHS; each entry is a path from the repository root" >&2
  refused=1
fi
if [ "${#unreadable[@]}" -gt 0 ]; then
  say "SEARCH_PATHS entries that exist but this user cannot read:" "${unreadable[@]/#/  }" \
    "fix: give this user read access to each entry (a directory needs search access too), or remove it from SEARCH_PATHS" >&2
  refused=1
fi
[ "$refused" -eq 0 ] || exit 2

not_comment='^(?!\s*///|\s*//!|\s*//|\s*\*)'
pcre=(--pcre2)
if [ "$MATCH_COMMENTS" = true ]; then
  not_comment=''
  pcre=()
fi

# rg's stderr lands in a file that search() reads for the fix line and then
# replays; a process substitution that tees it would write after the script's
# own lines.
rg_err=$(mktemp "${TMPDIR:-/tmp}/lint-stdio.XXXXXX") || {
  say "cannot create a temporary file in ${TMPDIR:-/tmp}" "fix: point TMPDIR at a writable directory" >&2
  exit 2
}
trap 'rm -f "$rg_err"' EXIT

# search VAR ARGS...: runs rg over the search paths and stores its matches in
# VAR. rg exits 1 when nothing matches and 2 or more on an error, such as a
# ripgrep built without PCRE2 or a directory it cannot read; an error ends the
# run, since its empty output would otherwise read as clean. rg's stderr is
# replayed unchanged first. Then comes a line that points at it, or says there
# is none when rg printed nothing or the capture could not be written, and the
# fix line: PCRE2 when that stderr says the build lacks it, else a pointer to
# rg's own error. The search paths are passed explicitly: with no path and a
# non-terminal stdin, rg searches stdin instead of the tree, and a pre-push
# hook's stdin is git's ref list.
search() {
  local var=$1 out rc=0 exited fix
  shift
  # Bash before 4.4, such as macOS's /bin/bash 3.2, reports a plain "${a[@]}" of
  # an empty array as unbound under set -u.
  out=$(rg --no-heading --line-number ${pcre[@]+"${pcre[@]}"} "$@" "${SEARCH_PATHS[@]}" 2>"$rg_err") || rc=$?
  cat "$rg_err" >&2
  if [ "$rc" -gt 1 ]; then
    if [ -s "$rg_err" ]; then
      exited="rg exited $rc; its error is above"
    else
      exited="rg exited $rc without error text that could be shown"
    fi
    if grep -qF 'PCRE2 is not available in this build of ripgrep' "$rg_err"; then
      fix="install a ripgrep built with PCRE2 (brew install ripgrep), or set MATCH_COMMENTS=true so no search needs PCRE2"
    else
      fix="correct what rg's error names, such as a path it could not read, then rerun"
    fi
    say "$exited" "fix: $fix" >&2
    exit 2
  fi
  printf -v "$var" '%s' "$out"
}

exclusions=()
for glob in ${PRINT_ALLOWED[@]+"${PRINT_ALLOWED[@]}"}; do
  exclusions+=(--glob "!$glob")
done

forbidden=(println eprintln print eprint ${EXTRA_MACROS[@]+"${EXTRA_MACROS[@]}"})
alternation=$(
  IFS='|'
  echo "${forbidden[*]}"
)

macro_call="${not_comment}.*\b(${alternation})!"
if [ "${#PRINT_ALLOWED[@]}" -gt 0 ]; then
  scope="outside ${PRINT_ALLOWED[*]}"
else
  scope="in ${SEARCH_PATHS[*]}"
fi

failed=0

search macros --glob '*.rs' ${exclusions[@]+"${exclusions[@]}"} "$macro_call"
if [ -n "$macros" ]; then
  say "FAIL: $(printf '%s!/' "${forbidden[@]}" | sed 's|/$||') $scope:" "$macros" \
    "Route the line through the CLI's output layer, or add its file to PRINT_ALLOWED." >&2
  failed=1
fi

# An entry is needed when excluding it alone removes a match. An include glob
# would not do: a directory entry excludes its files but includes none. rg's
# output order varies between runs, so the two results are compared by size.
every_macro='' without_entry=''
search every_macro --glob '*.rs' "$macro_call"
stale=()
for glob in ${PRINT_ALLOWED[@]+"${PRINT_ALLOWED[@]}"}; do
  search without_entry --glob '*.rs' --glob "!$glob" "$macro_call"
  [ "${#without_entry}" -lt "${#every_macro}" ] || stale+=("$glob")
done
if [ "${#stale[@]}" -gt 0 ]; then
  say "FAIL: PRINT_ALLOWED entries that exempt no forbidden macro in ${SEARCH_PATHS[*]}:" "${stale[@]/#/  }" \
    "A stale entry exempts a macro added there later: remove it, correct its path, or add its tree to SEARCH_PATHS." >&2
  failed=1
fi

if [ "${#LIBRARY_GLOBS[@]}" -gt 0 ]; then
  library=()
  for glob in "${LIBRARY_GLOBS[@]}"; do
    library+=(--glob "$glob")
  done
  search handles "${library[@]}" \
    "${not_comment}.*(\bio::(stdout|stderr)\(\)|\bio::(Stdout|Stderr)\b|\bfrom_raw_fd\b)"
  if [ -n "$handles" ]; then
    say "FAIL: terminal handle reached from library code (${LIBRARY_GLOBS[*]}):" "$handles" \
      "Return the output to the caller, or emit a tracing event." >&2
    failed=1
  fi
fi

[ "$failed" -eq 0 ] || exit 1

passed="OK: no stdio macros in ${SEARCH_PATHS[*]}"
[ "${#PRINT_ALLOWED[@]}" -eq 0 ] || passed+=" outside PRINT_ALLOWED (entries: ${#PRINT_ALLOWED[@]})"
say "$passed"
