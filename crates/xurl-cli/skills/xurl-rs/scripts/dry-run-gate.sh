#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# dry-run-gate.sh: enforce the dry-run-then-live discipline for `xr` write ops.
#
# Runs the verb with `--dry-run --output json --quiet` first. Refuses to
# proceed unless the envelope reports `status=dry_run`, `would_succeed=true`,
# and `exit_code=0`, and, when it reports `confirmation_required`, unless
# `--force` is among the verb's args. Prompts for confirmation on a TTY, or
# honors `--yes`, then re-runs without `--dry-run` so the response lands on
# stdout.
#
# xr writes error envelopes to stderr with a non-zero exit; the gate captures
# that stream during the preflight so the refusal names the `reason`. The
# live call is exec'd directly: its success document (the X API document, no
# `status` key) goes to stdout and any failure envelope to stderr, exactly
# as the bare verb would emit them.
#
# Usage:
#     scripts/dry-run-gate.sh [--yes] -- xr <write-verb> [args...]
#
# Exit codes:
#     0   live call succeeded (verb's own 0)
#     1   dry-run rejected (would_succeed=false, confirmation_required
#         without --force, error envelope, or non-zero exit from the dry-run
#         call itself)
#     2   usage error (missing args, forbidden flag, a verb with no dry run,
#         or XURL_DRY_RUN set, which would turn the live call into a dry run)
#     3   refused (non-TTY without --yes)
#     4   user declined at the prompt
#     *   verb's own non-zero exit code on the live call
#
# Requires: jaq (preferred) or jq

set -euo pipefail

PROG=${0##*/}
ASSUME_YES=0
JQ_BIN=""

# shellcheck source=_common.sh disable=SC1091
. "${BASH_SOURCE[0]%/*}/_common.sh"

usage() {
  cat >&2 <<EOF
$PROG: gate an xr write op behind a mandatory --dry-run preflight.

Usage:
    $PROG [--yes] -- xr <write-verb> [args...]

Options:
    --yes        Skip the interactive confirmation. The caller is responsible
                 for having obtained user confirmation already.
    -h, --help   This help.

A verb that reads a secret from stdin cannot be gated: the preflight consumes
it. Give it a file path, or run it directly after its own --dry-run.

The gate adds --dry-run and --output json itself; do NOT pass either in args.
Verbs that ask for confirmation (delete, auth clear, auth apps remove, and
the other removes) need --force in args: their dry run reports
confirmation_required, the live call refuses without --force, and the gate
is the confirmation step.

Text that starts with "-" goes after the verb's own "--"; the gate adds its
flags before that separator.

Examples:
    $PROG -- xr post "Shipping today."
    $PROG --yes -- xr reply 1234567890 "Congrats!"
    $PROG -- xr delete 1234567890 --force
    $PROG -- xr media alt-text 1234567890 -- "-5C on the dial at the finish"
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --yes)
      ASSUME_YES=1
      shift
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    --)
      shift
      break
      ;;
    *)
      printf '%s: unexpected option before "--": %s\n' "$PROG" "$1" >&2
      usage
      exit 2
      ;;
  esac
done

if [ $# -eq 0 ]; then
  printf '%s: missing verb invocation after "--"\n' "$PROG" >&2
  usage
  exit 2
fi

# Arguments from the verb's own `--` on are positionals (alt text may start
# with `-`), so the gate inspects and extends only the flags before it.
VERB=()
POSITIONAL=()
while [ $# -gt 0 ]; do
  if [ "$1" = "--" ]; then
    POSITIONAL=("$@")
    break
  fi
  VERB+=("$1")
  shift
done

if [ ${#VERB[@]} -eq 0 ]; then
  printf '%s: missing verb before the verb'"'"'s own "--"\n' "$PROG" >&2
  usage
  exit 2
fi

for arg in "${VERB[@]}"; do
  case "$arg" in
    --dry-run | --dry-run=*)
      printf '%s: do not pass --dry-run; the gate adds it for the preflight.\n' "$PROG" >&2
      exit 2
      ;;
    --output | --output=*)
      printf '%s: do not pass --output; the gate forces --output json.\n' "$PROG" >&2
      exit 2
      ;;
    --json | --jsonl)
      printf '%s: do not pass %s; the gate forces --output json.\n' "$PROG" "$arg" >&2
      exit 2
      ;;
  esac
done

case "$(printf '%s' "${XURL_DRY_RUN:-}" | tr '[:upper:]' '[:lower:]')" in
  "" | 0 | false | no | off) ;;
  *)
    printf '%s: XURL_DRY_RUN is set, so the live call would only dry-run; unset it to run the verb live.\n' "$PROG" >&2
    exit 2
    ;;
esac

# Some xr releases reject XURL_JSON / XURL_JSONL beside the --output this gate
# passes.
unset XURL_JSON XURL_JSONL

if ! pick_jq; then
  print_jq_install_advice "$PROG"
  exit 2
fi

ERR_FILE=$(mktemp)
trap 'rm -f "$ERR_FILE"' EXIT

printf '%s: dry-run preflight…\n' "$PROG" >&2

DRY_OUTPUT=""
EC=0
DRY_OUTPUT=$("${VERB[@]}" --dry-run --output json --quiet ${POSITIONAL[@]+"${POSITIONAL[@]}"} 2>"$ERR_FILE") || EC=$?
if [ "$EC" -ne 0 ]; then
  REASON=$(envelope_reason "$ERR_FILE" "$JQ_BIN")
  if [ -n "$REASON" ]; then
    printf '%s: dry-run refused: reason=%s (exit %d).\n' "$PROG" "$REASON" "$EC" >&2
  else
    printf '%s: dry-run call exited non-zero (%d).\n' "$PROG" "$EC" >&2
  fi
  if [ -s "$ERR_FILE" ]; then
    cat "$ERR_FILE" >&2
  fi
  if [ -n "$DRY_OUTPUT" ]; then
    printf '%s\n' "$DRY_OUTPUT" >&2
  fi
  exit 1
fi

if [ -z "$DRY_OUTPUT" ]; then
  printf '%s: dry-run produced no output.\n' "$PROG" >&2
  exit 1
fi

STATUS=$(printf '%s' "$DRY_OUTPUT" | "$JQ_BIN" -r '.status // ""')
case "$STATUS" in
  dry_run)
    WOULD=$(printf '%s' "$DRY_OUTPUT" | "$JQ_BIN" -r '.would_succeed')
    EXIT_CODE=$(printf '%s' "$DRY_OUTPUT" | "$JQ_BIN" -r '.exit_code')
    if [ "$WOULD" != "true" ] || [ "$EXIT_CODE" != "0" ]; then
      REASON=$(printf '%s' "$DRY_OUTPUT" | "$JQ_BIN" -r '.reason // "unstated"')
      # A validation refusal names its check in `rule`; `reason` is `validation`.
      RULE=$(printf '%s' "$DRY_OUTPUT" | "$JQ_BIN" -r '.rule // ""')
      printf '%s: dry-run says the live call would NOT succeed (would_succeed=%s, exit_code=%s, reason=%s%s).\n' \
        "$PROG" "$WOULD" "$EXIT_CODE" "$REASON" "${RULE:+, rule=$RULE}" >&2
      printf '%s\n' "$DRY_OUTPUT" >&2
      exit 1
    fi
    CONFIRM=$(printf '%s' "$DRY_OUTPUT" | "$JQ_BIN" -r '.confirmation_required // false')
    if [ "$CONFIRM" = "true" ]; then
      FORCED=0
      for arg in "${VERB[@]}"; do
        [ "$arg" = "--force" ] && FORCED=1
      done
      if [ "$FORCED" != "1" ]; then
        printf '%s: the dry run reports confirmation_required, and the live call refuses without --force.\n' "$PROG" >&2
        printf '%s\n' "$DRY_OUTPUT" >&2
        printf '%s: pass --force in the verb args; the gate is the confirmation.\n' "$PROG" >&2
        exit 1
      fi
    fi
    ;;
  "" | ok)
    printf '%s: the preflight answered a plain response (status=%s), not a dry_run envelope.\n' \
      "$PROG" "${STATUS:-absent}" >&2
    printf '%s: this verb has no dry run, so it already ran (a local read such as xr auth status). Run it directly.\n' "$PROG" >&2
    exit 2
    ;;
  error)
    REASON=$(printf '%s' "$DRY_OUTPUT" | "$JQ_BIN" -r '.reason // ""')
    printf '%s: dry-run returned error (reason=%s).\n' "$PROG" "$REASON" >&2
    printf '%s\n' "$DRY_OUTPUT" >&2
    exit 1
    ;;
  *)
    printf '%s: unexpected envelope status: "%s".\n' "$PROG" "$STATUS" >&2
    printf '%s\n' "$DRY_OUTPUT" >&2
    exit 1
    ;;
esac

printf '%s: dry-run OK (would_succeed=true, exit_code=0).\n' "$PROG" >&2
printf '%s: dry-run envelope follows on stderr; live response will land on stdout.\n' "$PROG" >&2
printf '%s\n' "$DRY_OUTPUT" >&2

if [ "$ASSUME_YES" != "1" ]; then
  if [ -t 0 ] && [ -t 1 ]; then
    printf '%s: proceed with the LIVE call? [y/N] ' "$PROG" >&2
    REPLY=""
    read -r REPLY </dev/tty
    case "$REPLY" in
      y | Y | yes | YES) ;;
      *)
        printf '%s: declined; not running the live call.\n' "$PROG" >&2
        exit 4
        ;;
    esac
  else
    printf '%s: refusing to run without --yes when not on a TTY.\n' "$PROG" >&2
    exit 3
  fi
fi

printf '%s: running live…\n' "$PROG" >&2
rm -f "$ERR_FILE"
exec "${VERB[@]}" --output json ${POSITIONAL[@]+"${POSITIONAL[@]}"}
