#!/usr/bin/env bash
# tests/skill/run.sh: fixture-driven tests for scripts/dry-run-gate.sh and
# scripts/paginate.sh, and tests of the contract harness's own `check`
# (tests/skill/contract-lib.sh). Each script test sets up a stub `xr` on PATH
# (fixtures/bin/xr), invokes the script, and asserts on exit code +
# stdout/stderr substrings.
#
# The stub writes a body with exit 0 to stdout and a body with a non-zero
# exit to stderr, which is how the real binary splits success documents
# from error envelopes. Bodies below mirror what `xr` emits: API-backed
# successes carry no `status` key; local verbs carry `status: "ok"`.
#
# Run from any working directory:
#     bash crates/xurl-cli/tests/skill/run.sh

# Fixtures store JSON envelopes verbatim in shell variables. The quotes and
# braces are part of the literal content, not shell syntax, so shellcheck's
# default "use an array" suggestion doesn't apply here.
# shellcheck disable=SC2089,SC2090

set -u

HERE=$(cd "$(dirname "$0")" && pwd)
SKILL_DIR=$(cd "$HERE/../../skills/xurl-rs" && pwd)
PASSED=0
FAILED=0

# --- Scaffolding -----------------------------------------------------------

_stdout=""
_stderr=""
_exit=0

reset_stub() {
  unset XR_STUB_DRYRUN_BODY XR_STUB_DRYRUN_EXIT \
    XR_STUB_LIVE_BODY XR_STUB_LIVE_EXIT \
    XR_STUB_PAGES_BODIES XR_STUB_PAGES_EXITS XR_STUB_PAGES_STDERR \
    XR_STUB_ERROR_ON_STDOUT XURL_DRY_RUN XURL_JSON XURL_JSONL
  XR_STUB_PAGE_COUNTER=$(mktemp)
  export XR_STUB_PAGE_COUNTER
}

cleanup_stub() {
  [ -n "${XR_STUB_PAGE_COUNTER:-}" ] && rm -f "$XR_STUB_PAGE_COUNTER"
  unset XR_STUB_PAGE_COUNTER
}

run_script() {
  local stderr_file
  stderr_file=$(mktemp)
  _stdout=$(PATH="$HERE/fixtures/bin:$PATH" "$@" 2>"$stderr_file" </dev/null) && _exit=0 || _exit=$?
  _stderr=$(cat "$stderr_file")
  rm -f "$stderr_file"
}

assert_exit() {
  if [ "$_exit" = "$1" ]; then return 0; fi
  printf '    expected exit %s, got %s\n' "$1" "$_exit" >&2
  return 1
}

assert_stderr_contains() {
  if grep -qF -- "$1" <<<"$_stderr"; then return 0; fi
  printf '    stderr missing: %s\n' "$1" >&2
  printf '    actual stderr:\n%s\n' "$_stderr" | sed 's/^/      /' >&2
  return 1
}

assert_stdout_contains() {
  if grep -qF -- "$1" <<<"$_stdout"; then return 0; fi
  printf '    stdout missing: %s\n' "$1" >&2
  printf '    actual stdout:\n%s\n' "$_stdout" | sed 's/^/      /' >&2
  return 1
}

assert_stdout_empty() {
  if [ -z "$_stdout" ]; then return 0; fi
  printf '    stdout expected empty, got:\n%s\n' "$_stdout" | sed 's/^/      /' >&2
  return 1
}

assert_stderr_not_contains() {
  if ! grep -qF -- "$1" <<<"$_stderr"; then return 0; fi
  printf '    stderr unexpectedly contains: %s\n' "$1" >&2
  return 1
}

run_test() {
  local name=$1
  reset_stub
  if "$name"; then
    PASSED=$((PASSED + 1))
    printf 'PASS %s\n' "$name"
  else
    FAILED=$((FAILED + 1))
    printf 'FAIL %s\n' "$name"
  fi
  cleanup_stub
}

# --- contract harness `check` tests ----------------------------------------

# Runs one `check` row from tests/skill/contract-lib.sh over a fixed document and
# prints the row's verdict line (PASS or FAIL) and its diagnostics. Call it
# in a command substitution: sourcing the scaffolding redefines `run` and the
# _stdout, _stderr, and _exit this runner uses too.
#     check_row DOCUMENT ASSERTION...
check_row() {
  local document=$1
  shift
  # The harness's own state, local so this runner's counters stay its own;
  # `check`, sourced below, is what reads them.
  # shellcheck disable=SC2034
  local WORK PASSED=0 FAILED=0 ASSERTIONS=0
  WORK=$(mktemp -d)
  # shellcheck disable=SC2034
  local REQUEST_LOG="$WORK/requests.log"
  # shellcheck source=contract-lib.sh disable=SC1091
  . "$HERE/contract-lib.sh"
  check "row" 0 "$@" -- printf '%s\n' "$document" 2>&1
  rm -rf "$WORK"
}

test_check__json_field_matches_whatever_the_layout() {
  local pretty compact reordered
  pretty=$'{\n  "status": "error",\n  "reason": "auth-required",\n  "exit_code": 77\n}'
  compact='{"exit_code":77,"reason":"auth-required","status":"error"}'
  reordered=$'{\n      "exit_code": 77,\n      "reason":   "auth-required"\n}'
  local document
  for document in "$pretty" "$compact" "$reordered"; do
    _stdout=$(check_row "$document" out.json .reason auth-required out.json .exit_code 77)
    assert_stdout_contains "PASS row" || return 1
  done
}

test_check__json_field_fails_where_a_substring_matched_elsewhere() {
  # The top-level reason is `not-found`. The text `"reason": "auth-required"`
  # is still in the document, one level down, so a substring needle passes.
  local document
  document=$'{\n  "reason": "not-found",\n  "detail": {\n    "reason": "auth-required"\n  }\n}'
  _stdout=$(check_row "$document" out '"reason": "auth-required"')
  assert_stdout_contains "PASS row" || return 1
  _stdout=$(check_row "$document" out.json .reason auth-required)
  assert_stdout_contains "FAIL row" || return 1
  assert_stdout_contains "out .reason: expected auth-required, got not-found"
}

test_check__json_reads_absence_arrays_and_nested_paths() {
  local document='{"data":{"ids":["1","2"],"count":0},"meta":{"next_token":"T2"}}'
  _stdout=$(check_row "$document" \
    out.json 'has("status")' false \
    out.json .data.ids '["1","2"]' \
    out.json .data.count 0 \
    out.json .meta.next_token T2)
  assert_stdout_contains "PASS row"
}

test_check__json_fails_on_text_that_is_not_json() {
  _stdout=$(check_row "Error: not a document" out.json .reason auth-required)
  assert_stdout_contains "FAIL row" || return 1
  assert_stdout_contains "out is not JSON"
}

test_check__shape_names_the_layout() {
  _stdout=$(check_row '{"a":1}' out.shape compact)
  assert_stdout_contains "PASS row" || return 1
  _stdout=$(check_row $'{\n  "a": 1\n}' out.shape pretty)
  assert_stdout_contains "PASS row" || return 1
  _stdout=$(check_row $'{"a":1}\n{"a":2}' out.shape lines)
  assert_stdout_contains "PASS row" || return 1
  _stdout=$(check_row '{"a":1}' err.shape empty)
  assert_stdout_contains "PASS row" || return 1
  _stdout=$(check_row $'{\n  "a": 1\n}' out.shape compact)
  assert_stdout_contains "FAIL row" || return 1
  assert_stdout_contains "out shape: expected compact, got pretty"
}

test_check__text_needles_behave_as_before() {
  _stdout=$(check_row "Usage: xr post <TEXT>" out 'Usage: xr post' out '!"reason"')
  assert_stdout_contains "PASS row" || return 1
  _stdout=$(check_row "Usage: xr post <TEXT>" out 'Usage: xr reply')
  assert_stdout_contains "FAIL row" || return 1
  assert_stdout_contains "out missing: Usage: xr reply" || return 1
  _stdout=$(check_row "Usage: xr post <TEXT>" out '!Usage')
  assert_stdout_contains "FAIL row" || return 1
  assert_stdout_contains "out unexpectedly contains: Usage"
}

# --- dry-run-gate tests ----------------------------------------------------

test_gate__accept_clean() {
  XR_STUB_DRYRUN_BODY='{"status":"dry_run","would_succeed":true,"exit_code":0,"command":"post","body":"test"}'
  XR_STUB_LIVE_BODY='{"data":{"id":"1234567890","text":"test"}}'
  export XR_STUB_DRYRUN_BODY XR_STUB_LIVE_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr post "test"

  assert_exit 0 || return 1
  assert_stderr_contains "dry-run OK" || return 1
  assert_stderr_contains "running live" || return 1
  assert_stdout_contains '"id":"1234567890"' || return 1
}

test_gate__reject_would_not_succeed() {
  XR_STUB_DRYRUN_BODY='{"status":"dry_run","would_succeed":false,"exit_code":2}'
  export XR_STUB_DRYRUN_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr post "bad"

  assert_exit 1 || return 1
  assert_stderr_contains "would NOT succeed" || return 1
  assert_stderr_not_contains "running live" || return 1
}

test_gate__reject_would_not_succeed_names_reason() {
  # A preflight that fails an input check answers exit 0 with reason
  # "validation" and the check's name in `rule`.
  XR_STUB_DRYRUN_BODY='{"status":"dry_run","would_succeed":false,"exit_code":1,"command":"media-alt-text","reason":"validation","rule":"alt-text-too-long"}'
  export XR_STUB_DRYRUN_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr media alt-text 1 "too long"

  assert_exit 1 || return 1
  assert_stderr_contains "reason=validation, rule=alt-text-too-long" || return 1
  assert_stderr_not_contains "running live" || return 1
}

test_gate__positional_after_double_dash() {
  # Text that starts with `-` reaches the verb only after `--`; the gate's own
  # flags must land before that separator or the verb reads them as text.
  XR_STUB_DRYRUN_BODY='{"status":"dry_run","would_succeed":true,"exit_code":0,"command":"media-alt-text","text":"-5C"}'
  XR_STUB_LIVE_BODY='{"data":{"id":"1","associated_metadata":{}}}'
  export XR_STUB_DRYRUN_BODY XR_STUB_LIVE_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr media alt-text 1 -- "-5C on the dial"

  assert_exit 0 || return 1
  assert_stderr_contains "dry-run OK" || return 1
  assert_stdout_contains '"associated_metadata"' || return 1
}

test_gate__forbidden_flag_after_double_dash_is_text() {
  # `--output` after `--` is the verb's positional text, not a flag to refuse.
  XR_STUB_DRYRUN_BODY='{"status":"dry_run","would_succeed":true,"exit_code":0,"command":"media-alt-text"}'
  XR_STUB_LIVE_BODY='{"data":{"id":"1","associated_metadata":{}}}'
  export XR_STUB_DRYRUN_BODY XR_STUB_LIVE_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr media alt-text 1 -- "--output is a word here"

  assert_exit 0 || return 1
  assert_stderr_not_contains "do not pass --output" || return 1
}

test_gate__refuses_when_dry_run_env_set() {
  # With XURL_DRY_RUN exported the live call would only dry-run, so a gate that
  # went ahead would report a write that never happened.
  XURL_DRY_RUN=1
  XR_STUB_DRYRUN_BODY='{"status":"dry_run","would_succeed":true,"exit_code":0,"command":"post"}'
  XR_STUB_LIVE_BODY='{"data":{"id":"1","text":"x"}}'
  export XURL_DRY_RUN XR_STUB_DRYRUN_BODY XR_STUB_LIVE_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr post "x"

  assert_exit 2 || return 1
  assert_stderr_contains "XURL_DRY_RUN" || return 1
  assert_stderr_not_contains "running live" || return 1
}

test_gate__json_env_does_not_conflict() {
  XURL_JSON=1
  XR_STUB_DRYRUN_BODY='{"status":"dry_run","would_succeed":true,"exit_code":0,"command":"post"}'
  XR_STUB_LIVE_BODY='{"data":{"id":"1","text":"x"}}'
  export XURL_JSON XR_STUB_DRYRUN_BODY XR_STUB_LIVE_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr post "x"

  assert_exit 0 || return 1
  assert_stdout_contains '"id":"1"' || return 1
}

test_gate__reject_read_op_api_document() {
  # A verb with no dry run answers its document as it would live: no status key.
  XR_STUB_DRYRUN_BODY='{"data":{"id":"42","username":"alice"}}'
  export XR_STUB_DRYRUN_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr whoami

  assert_exit 2 || return 1
  assert_stderr_contains "status=absent" || return 1
  assert_stderr_contains "has no dry run" || return 1
}

test_gate__reject_read_op_local_verb() {
  # Local verbs (auth status, validate) answer status: "ok".
  XR_STUB_DRYRUN_BODY='{"status":"ok","apps":[]}'
  export XR_STUB_DRYRUN_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr auth status

  assert_exit 2 || return 1
  assert_stderr_contains "status=ok" || return 1
  assert_stderr_contains "has no dry run" || return 1
}

test_gate__reject_error_envelope_on_stderr() {
  # The real binary: error envelope on stderr, exit 77.
  XR_STUB_DRYRUN_BODY='{"status":"error","reason":"auth-required","exit_code":77,"next_step":{"action":"sign-in","command":"xr auth oauth2 --no-browser --step 1"}}'
  XR_STUB_DRYRUN_EXIT=77
  export XR_STUB_DRYRUN_BODY XR_STUB_DRYRUN_EXIT

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr post "x"

  assert_exit 1 || return 1
  assert_stderr_contains "reason=auth-required (exit 77)" || return 1
  assert_stderr_contains '"action":"sign-in"' || return 1
  assert_stderr_not_contains "running live" || return 1
}

test_gate__confirmation_required_names_force() {
  # `xr delete --dry-run` passes without --force and reports
  # confirmation_required; the live call would refuse off a TTY, so the gate
  # refuses before it.
  XR_STUB_DRYRUN_BODY='{"status":"dry_run","would_succeed":true,"exit_code":0,"command":"delete","post_id":"123","confirmation_required":true}'
  export XR_STUB_DRYRUN_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr delete 123

  assert_exit 1 || return 1
  assert_stderr_contains "confirmation_required" || return 1
  assert_stderr_contains "pass --force" || return 1
  assert_stderr_not_contains "running live" || return 1
}

test_gate__confirmation_required_with_force_goes_live() {
  XR_STUB_DRYRUN_BODY='{"status":"dry_run","would_succeed":true,"exit_code":0,"command":"delete","post_id":"123","confirmation_required":true}'
  export XR_STUB_DRYRUN_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr delete 123 --force

  assert_exit 0 || return 1
  assert_stderr_contains "running live" || return 1
}

test_gate__error_envelope_on_stdout() {
  # The `skill` verbs write their error envelope to stdout with exit 0-free
  # semantics inverted: status=error at exit 0 is still a refusal.
  XR_STUB_DRYRUN_BODY='{"status":"error","reason":"missing-host","exit_code":2}'
  export XR_STUB_DRYRUN_BODY

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr skill install

  assert_exit 1 || return 1
  assert_stderr_contains "reason=missing-host" || return 1
}

test_gate__non_json_stderr_passthrough() {
  # A clap usage error is plain text on stderr, exit 2.
  XR_STUB_DRYRUN_BODY="error: invalid value 'toml' for '--output <OUTPUT>'"
  XR_STUB_DRYRUN_EXIT=2
  export XR_STUB_DRYRUN_BODY XR_STUB_DRYRUN_EXIT

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr post "x" --bogus

  assert_exit 1 || return 1
  assert_stderr_contains "exited non-zero (2)" || return 1
  assert_stderr_contains "invalid value 'toml'" || return 1
}

test_gate__live_failure_passes_through() {
  XR_STUB_DRYRUN_BODY='{"status":"dry_run","would_succeed":true,"exit_code":0}'
  XR_STUB_LIVE_BODY='{"status":"error","reason":"rate-limited","exit_code":3}'
  XR_STUB_LIVE_EXIT=3
  export XR_STUB_DRYRUN_BODY XR_STUB_LIVE_BODY XR_STUB_LIVE_EXIT

  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr post "x"

  assert_exit 3 || return 1
  assert_stdout_empty || return 1
  assert_stderr_contains '"reason":"rate-limited"' || return 1
}

test_gate__reject_forbidden_dry_run_flag() {
  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr post "x" --dry-run

  assert_exit 2 || return 1
  assert_stderr_contains "do not pass --dry-run" || return 1
}

test_gate__reject_forbidden_output_flag() {
  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr post "x" --output json

  assert_exit 2 || return 1
  assert_stderr_contains "do not pass --output" || return 1
}

test_gate__reject_forbidden_json_shorthand() {
  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes -- xr post "x" --json

  assert_exit 2 || return 1
  assert_stderr_contains "do not pass --json" || return 1
}

test_gate__refuse_non_tty_without_yes() {
  XR_STUB_DRYRUN_BODY='{"status":"dry_run","would_succeed":true,"exit_code":0}'
  export XR_STUB_DRYRUN_BODY

  # No --yes; stdin is /dev/null (non-TTY); should refuse with exit 3.
  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" -- xr post "test"

  assert_exit 3 || return 1
  assert_stderr_contains "refusing to run without --yes" || return 1
}

test_gate__missing_args() {
  run_script "$SKILL_DIR/scripts/dry-run-gate.sh" --yes

  assert_exit 2 || return 1
  assert_stderr_contains 'missing verb invocation after "--"' || return 1
}

# --- paginate tests --------------------------------------------------------

test_paginate__single_page() {
  # A real list response: data + meta, no status key.
  XR_STUB_PAGES_BODIES='{"data":[{"id":"a"},{"id":"b"}],"meta":{"result_count":2}}'
  export XR_STUB_PAGES_BODIES

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust"

  assert_exit 0 || return 1
  assert_stdout_contains '"id":"a"' || return 1
  assert_stdout_contains '"id":"b"' || return 1
  assert_stderr_contains "last (no next_token)" || return 1
}

test_paginate__jsonl_env_does_not_conflict() {
  XURL_JSONL=1
  XR_STUB_PAGES_BODIES='{"data":[{"id":"a"}],"meta":{"result_count":1}}'
  export XURL_JSONL XR_STUB_PAGES_BODIES

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust"

  assert_exit 0 || return 1
  assert_stdout_contains '"id":"a"' || return 1
}

test_paginate__multi_page_follows_cursor() {
  # Three pages; first two carry next_token, last doesn't.
  XR_STUB_PAGES_BODIES=$'{"data":[{"id":"p1"}],"meta":{"next_token":"t1"}}\n{"data":[{"id":"p2"}],"meta":{"next_token":"t2"}}\n{"data":[{"id":"p3"}]}'
  export XR_STUB_PAGES_BODIES

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust"

  assert_exit 0 || return 1
  assert_stdout_contains '"id":"p1"' || return 1
  assert_stdout_contains '"id":"p2"' || return 1
  assert_stdout_contains '"id":"p3"' || return 1
  assert_stderr_contains "page 3 was the last" || return 1
}

test_paginate__empty_page_streams_nothing() {
  XR_STUB_PAGES_BODIES='{"meta":{"result_count":0}}'
  export XR_STUB_PAGES_BODIES

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr mentions

  assert_exit 0 || return 1
  assert_stdout_empty || return 1
  assert_stderr_contains "page 1 was the last" || return 1
}

test_paginate__error_envelope_on_stderr_passes_exit_through() {
  # The real binary: rate-limited envelope on stderr, exit 3.
  XR_STUB_PAGES_BODIES=$'{"data":[{"id":"p1"}],"meta":{"next_token":"t1"}}\n{"status":"error","reason":"rate-limited","exit_code":3}'
  XR_STUB_PAGES_EXITS="0 3"
  export XR_STUB_PAGES_BODIES XR_STUB_PAGES_EXITS

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust"

  assert_exit 3 || return 1
  assert_stdout_contains '"id":"p1"' || return 1
  assert_stderr_contains "page 2 failed: reason=rate-limited (exit 3)" || return 1
}

test_paginate__sums_the_pages_estimated_cost() {
  XR_STUB_PAGES_BODIES=$'{"data":[{"id":"p1"}],"meta":{"next_token":"t1"}}\n{"data":[{"id":"p2"}]}'
  XR_STUB_PAGES_STDERR=$'{"cost":{"basis":"estimate","currency":"USD","total":"0.500"},"status":"ok"}\n{"cost":{"basis":"estimate","currency":"USD","total":"0.250"},"status":"ok"}'
  export XR_STUB_PAGES_BODIES XR_STUB_PAGES_STDERR

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust"

  assert_exit 0 || return 1
  assert_stdout_contains '"id":"p2"' || return 1
  assert_stderr_contains "estimated cost of the pages read (2): about \$0.750" || return 1
}

test_paginate__says_nothing_of_cost_when_no_page_carried_one() {
  XR_STUB_PAGES_BODIES='{"data":[{"id":"a"}],"meta":{"result_count":1}}'
  export XR_STUB_PAGES_BODIES

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust"

  assert_exit 0 || return 1
  assert_stderr_not_contains "estimated cost" || return 1
}

test_paginate__failed_page_names_the_cursor_to_resume_from() {
  XR_STUB_PAGES_BODIES=$'{"data":[{"id":"p1"}],"meta":{"next_token":"t1"}}\n{"status":"error","reason":"rate-limited","exit_code":3}'
  XR_STUB_PAGES_EXITS="0 3"
  export XR_STUB_PAGES_BODIES XR_STUB_PAGES_EXITS

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust"

  assert_exit 3 || return 1
  assert_stderr_contains "resume with: paginate.sh --cursor t1 -- <same verb invocation>" || return 1
}

test_paginate__status_error_page_names_the_cursor_to_resume_from() {
  XR_STUB_PAGES_BODIES=$'{"data":[{"id":"p1"}],"meta":{"next_token":"t1"}}\n{"status":"error","reason":"forbidden","exit_code":1}'
  export XR_STUB_PAGES_BODIES

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust"

  assert_exit 1 || return 1
  assert_stderr_contains "resume with: paginate.sh --cursor t1 -- <same verb invocation>" || return 1
}

test_paginate__a_first_page_failure_has_no_cursor_to_name() {
  XR_STUB_PAGES_BODIES='{"status":"error","reason":"rate-limited","exit_code":3}'
  XR_STUB_PAGES_EXITS="3"
  export XR_STUB_PAGES_BODIES XR_STUB_PAGES_EXITS

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust"

  assert_exit 3 || return 1
  assert_stderr_not_contains "resume with" || return 1
}

test_paginate__partial_errors_beside_data_are_reported() {
  XR_STUB_PAGES_BODIES='{"data":[{"id":"a"}],"errors":[{"title":"Not Found Error","detail":"Could not find user with id: [9]."}],"meta":{"result_count":1}}'
  export XR_STUB_PAGES_BODIES

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust"

  assert_exit 0 || return 1
  assert_stdout_contains '"id":"a"' || return 1
  assert_stderr_contains "page 1 carried partial errors" || return 1
  assert_stderr_contains "Could not find user with id" || return 1
}

test_paginate__error_envelope_on_stdout() {
  XR_STUB_PAGES_BODIES='{"status":"error","reason":"missing-host","exit_code":2}'
  export XR_STUB_PAGES_BODIES

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr skill install

  assert_exit 1 || return 1
  assert_stderr_contains "reason=missing-host" || return 1
}

test_paginate__rejects_dry_run_document() {
  # XURL_DRY_RUN=1 in the environment turns a write verb's page into a dry_run envelope.
  XR_STUB_PAGES_BODIES='{"status":"dry_run","would_succeed":true,"exit_code":0}'
  export XR_STUB_PAGES_BODIES

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr post "x"

  assert_exit 1 || return 1
  assert_stderr_contains "status=dry_run" || return 1
}

test_paginate__stop_at_max_pages() {
  # Two pages, each with next_token; cap at 2 so we stop before the
  # logically-existing page 3.
  XR_STUB_PAGES_BODIES=$'{"data":[{"id":"p1"}],"meta":{"next_token":"t1"}}\n{"data":[{"id":"p2"}],"meta":{"next_token":"t2"}}'
  export XR_STUB_PAGES_BODIES

  run_script "$SKILL_DIR/scripts/paginate.sh" --max-pages 2 -- xr search "rust"

  assert_exit 0 || return 1
  assert_stdout_contains '"id":"p1"' || return 1
  assert_stdout_contains '"id":"p2"' || return 1
  assert_stderr_contains "stopped after 2 pages" || return 1
  assert_stderr_contains "resume with" || return 1
}

test_paginate__reject_forbidden_cursor_flag() {
  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust" --cursor TOKEN

  assert_exit 2 || return 1
  assert_stderr_contains "do not pass --cursor in the verb args" || return 1
  assert_stderr_contains 'pass --cursor TOKEN before "--"' || return 1
}

test_paginate__reject_forbidden_output_flag() {
  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search "rust" --output json

  assert_exit 2 || return 1
  assert_stderr_contains "do not pass --output" || return 1
}

test_paginate__stop_when_cursor_does_not_advance() {
  # A verb that ignores --cursor (broadcasts moderators list) answers the
  # same page, and the same next_token, on every call. Page 2 is fetched
  # with t1 and hands t1 back: stop there instead of looping to --max-pages.
  XR_STUB_PAGES_BODIES=$'{"data":[{"id":"m1"}],"meta":{"next_token":"t1"}}\n{"data":[{"id":"m1"}],"meta":{"next_token":"t1"}}\n{"data":[{"id":"m1"}],"meta":{"next_token":"t1"}}'
  export XR_STUB_PAGES_BODIES

  run_script "$SKILL_DIR/scripts/paginate.sh" --max-pages 3 -- xr broadcasts moderators list

  assert_exit 1 || return 1
  assert_stderr_contains "page 2 answered the cursor it was fetched with" || return 1
  assert_stderr_not_contains "stopped after 3 pages" || return 1
  [ "$(cat "$XR_STUB_PAGE_COUNTER")" = "2" ] || {
    printf '    expected 2 calls, got %s\n' "$(cat "$XR_STUB_PAGE_COUNTER")" >&2
    return 1
  }
}

test_paginate__positional_after_double_dash() {
  # A query that starts with `-` reaches the verb only after `--`; the flags the
  # paginator adds must land before that separator or the verb reads them as text.
  XR_STUB_PAGES_BODIES=$'{"data":[{"id":"p1"}],"meta":{"next_token":"t1"}}\n{"data":[{"id":"p2"}]}'
  XR_STUB_ARGV_LOG=$(mktemp)
  export XR_STUB_PAGES_BODIES XR_STUB_ARGV_LOG

  run_script "$SKILL_DIR/scripts/paginate.sh" -- xr search -n 10 -- --json

  local calls
  calls=$(cat "$XR_STUB_ARGV_LOG")
  rm -f "$XR_STUB_ARGV_LOG"
  unset XR_STUB_ARGV_LOG
  assert_exit 0 || return 1
  assert_stderr_not_contains "do not pass --json" || return 1
  [ "$calls" = $'search -n 10 --output json --quiet -- --json\nsearch -n 10 --cursor t1 --output json --quiet -- --json' ] || {
    printf '    unexpected calls:\n%s\n' "$calls" >&2
    return 1
  }
}

test_paginate__reject_bad_max_pages() {
  run_script "$SKILL_DIR/scripts/paginate.sh" --max-pages abc -- xr search "rust"

  assert_exit 2 || return 1
  assert_stderr_contains "--max-pages must be a positive integer" || return 1
}

# --- Run ------------------------------------------------------------------

run_test test_gate__accept_clean
run_test test_gate__reject_would_not_succeed
run_test test_gate__reject_would_not_succeed_names_reason
run_test test_gate__positional_after_double_dash
run_test test_gate__forbidden_flag_after_double_dash_is_text
run_test test_gate__refuses_when_dry_run_env_set
run_test test_gate__json_env_does_not_conflict
run_test test_gate__reject_read_op_api_document
run_test test_gate__reject_read_op_local_verb
run_test test_gate__reject_error_envelope_on_stderr
run_test test_gate__confirmation_required_names_force
run_test test_gate__confirmation_required_with_force_goes_live
run_test test_gate__error_envelope_on_stdout
run_test test_gate__non_json_stderr_passthrough
run_test test_gate__live_failure_passes_through
run_test test_gate__reject_forbidden_dry_run_flag
run_test test_gate__reject_forbidden_output_flag
run_test test_gate__reject_forbidden_json_shorthand
run_test test_gate__refuse_non_tty_without_yes
run_test test_gate__missing_args

run_test test_check__json_field_matches_whatever_the_layout
run_test test_check__json_field_fails_where_a_substring_matched_elsewhere
run_test test_check__json_reads_absence_arrays_and_nested_paths
run_test test_check__json_fails_on_text_that_is_not_json
run_test test_check__shape_names_the_layout
run_test test_check__text_needles_behave_as_before

run_test test_paginate__single_page
run_test test_paginate__jsonl_env_does_not_conflict
run_test test_paginate__multi_page_follows_cursor
run_test test_paginate__empty_page_streams_nothing
run_test test_paginate__error_envelope_on_stderr_passes_exit_through
run_test test_paginate__sums_the_pages_estimated_cost
run_test test_paginate__says_nothing_of_cost_when_no_page_carried_one
run_test test_paginate__failed_page_names_the_cursor_to_resume_from
run_test test_paginate__status_error_page_names_the_cursor_to_resume_from
run_test test_paginate__a_first_page_failure_has_no_cursor_to_name
run_test test_paginate__partial_errors_beside_data_are_reported
run_test test_paginate__error_envelope_on_stdout
run_test test_paginate__rejects_dry_run_document
run_test test_paginate__stop_at_max_pages
run_test test_paginate__stop_when_cursor_does_not_advance
run_test test_paginate__reject_forbidden_cursor_flag
run_test test_paginate__reject_forbidden_output_flag
run_test test_paginate__positional_after_double_dash
run_test test_paginate__reject_bad_max_pages

printf '\n'
if [ "$FAILED" -gt 0 ]; then
  printf '%d passed, %d failed\n' "$PASSED" "$FAILED" >&2
  exit 1
fi
printf '%d passed\n' "$PASSED"
