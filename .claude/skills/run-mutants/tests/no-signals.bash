# shellcheck shell=bash
# The suite runs each script with BASH_ENV naming this file. Each command that
# signals, waits, or deletes records its arguments in NO_SIGNALS_LOG instead of
# running, so a script that scans or cleans the wrong directory reaches no
# process or file outside the test, and the test reads what it would have done.

kill() { printf 'kill %s\n' "$*" >>"$NO_SIGNALS_LOG"; }
trash() { printf 'trash %s\n' "$*" >>"$NO_SIGNALS_LOG"; }
cargo() { printf 'cargo %s\n' "$*" >>"$NO_SIGNALS_LOG"; }
sleep() { :; }
