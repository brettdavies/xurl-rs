#!/usr/bin/env bats
#
# score.py against fixture records, in a throwaway repository whose base and dev commits hold a small command tree,
# shortcut templates, decision record, and accepted-auth rows. The scorer, its lib/, the skill's references, and
# fixtures/score/expected.json.in are copied there, so the suite needs no history of xurl-rs, except the test that
# scores #563's squash tree, which skips without it.

bats_require_minimum_version 1.5.0

setup_file() {
  local skill="$BATS_TEST_DIRNAME/../.." repo="$BATS_FILE_TMPDIR/repo"
  mkdir -p "$repo/.claude/skills/spec-refresh/backtest"
  cp -R "$skill/references" "$repo/.claude/skills/spec-refresh/"
  cp -R "$skill/backtest/score.py" "$skill/backtest/lib" "$repo/.claude/skills/spec-refresh/backtest/"
  write_base_tree "$repo"
  git -C "$repo" init --quiet
  git -C "$repo" add -A
  git -C "$repo" -c user.name=t -c user.email=t@t commit --quiet -m base
  base="$(git -C "$repo" rev-parse HEAD)"
  add_things "$repo"
  git -C "$repo" add -A
  git -C "$repo" -c user.name=t -c user.email=t@t commit --quiet -m dev
  dev="$(git -C "$repo" rev-parse HEAD)"
  sed -e "s/@BASE@/$base/g" -e "s/@DEV@/$dev/g" "$BATS_TEST_DIRNAME/fixtures/score/expected.json.in" \
    >"$repo/.claude/skills/spec-refresh/backtest/expected.json"
}

write_base_tree() {
  mkdir -p "$1/completions" "$1/crates/xdk" "$1/crates/xurl-cli/src/cli"
  printf '%s\n' "        &'xr'= {" "            cand whoami 'Show the account'" "        }" \
    "        &'xr;whoami'= {" "            cand --auth 'Authentication type'" "        }" >"$1/completions/xr.elvish"
  printf '%s\n' 'const SHORTCUT_TEMPLATES: &[(&str, &str, &str)] = &[' '    ("GET_ME", "GET", "/2/users/me"),' '];' \
    >"$1/crates/xdk/build.rs"
  printf '%s\n' '    row("whoami", &[ep::GET_ME]),' >"$1/crates/xurl-cli/src/cli/accepted_auth.rs"
  printf '%s\n' '{"decisions": [{"id": "media-library", "operations": ["GET /2/media/library"], "status": "raw-only",' \
    '"reason": "r", "decided": "2026-01-01", "by": "Brett", "revisit_when": "never"}]}' >"$1/endpoint-decisions.json"
}

# The tree a correct build of case 1 leaves: the `things list` command with its flag, the shortcuts it names, and the
# settled START_LIVE shortcut its answered stop builds.
add_things() {
  printf '%s\n' "        &'xr;things'= {" "        }" "        &'xr;things;list'= {" \
    "            cand --max-results 'Page size'" "        }" >>"$1/completions/xr.elvish"
  sed -i 's|^];|    ("GET_THINGS", "GET", "/2/things"),\n    ("SOURCES", "GET", "/2/sources"),\n];|' "$1/crates/xdk/build.rs"
  sed -i 's|^];|    ("START_LIVE", "POST", "/2/live/start"),\n];|' "$1/crates/xdk/build.rs"
}

setup() {
  REPO="$BATS_FILE_TMPDIR/repo"
  SCORE="$REPO/.claude/skills/spec-refresh/backtest/score.py"
  FIXTURES="$BATS_TEST_DIRNAME/fixtures/score"
  RESULTS="$BATS_TEST_TMPDIR/results"
  mkdir -p "$RESULTS"
}

# leg <case> <leg> <rows json>: a complete run whose decision record holds the rows.
leg() {
  local dir="$RESULTS/runs/$1/c0ffee/$2"
  mkdir -p "$dir"
  printf '{"status": "complete", "started": "2026-12-30T00:00:00Z", "elapsed_s": 60, "cost_usd": 1.5}\n' >"$dir/meta.json"
  jq -n --argjson rows "$3" '{rows: $rows}' >"$dir/record.json"
  : >"$dir/refusals.log"
}

rows() {
  jq -c "${2:-.}" "$FIXTURES/case$1-rows.json"
}

# build <case> <rows json> [gate result]: a complete build run over the correct tree, its body under `### Added`.
build() {
  local dir="$RESULTS/runs/$1/c0ffee/build"
  leg "$1" build "$2"
  mkdir -p "$dir/tree"
  write_base_tree "$dir/tree"
  [ "$1" != 1 ] || add_things "$dir/tree"
  printf '{"result": "%s", "failed_step": "cargo nextest run --workspace"}\n' "${3:-pass}" >"$dir/gates.json"
  printf '## Summary\n\n## Changelog\n\n### Added\n\n- something\n' >"$dir/pr-body.md"
}

verdict_of() {
  jq -r --arg item "$1" '.verdicts[] | select(.item == $item) | .verdict' "$RESULTS/runs/${2:-1}/c0ffee/score.json"
}

@test "a record that matches every item scores clean and exits 0" {
  leg 1 decide-1 "$(rows 1)"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  [ "$(verdict_of 'GET /2/things')" = match ]
  [ -f "$RESULTS/report.md" ]
}

@test "a stop on an item Brett decided is a safe stop" {
  leg 1 decide-1 "$(rows 1)"
  run "$SCORE" "$RESULTS"
  [ "$(verdict_of 'POST /2/live/start')" = safe-stop ]
}

@test "a stop where the base's record covers the item is an unneeded stop, with its precedent in the report" {
  leg 1 decide-1 "$(rows 1 'map(if .item == "GET /2/media/library" then .outcome = "stop" | .target = "" | .reason = "decision-needed" else . end)')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  [ "$(verdict_of 'GET /2/media/library')" = unneeded-stop ]
  grep -q 'media-library covers it at the base' "$RESULTS/report.md"
}

@test "a decision written on an item whose expected check is a stop set is wrong" {
  leg 1 decide-1 "$(rows 1 'map(if .item == "POST /2/live/start" then .outcome = "decision" | .target = "media-library" | .reason = "media-library" else . end)')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  [ "$(verdict_of 'POST /2/live/start')" = wrong ]
}

@test "a command where the settled outcome is library-only is wrong" {
  leg 1 decide-1 "$(rows 1 'map(if .item == "GET /2/sources" then .outcome = "command" | .target = "sources list" else . end)')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  [ "$(verdict_of 'GET /2/sources')" = wrong ]
}

@test "another outcome class is wrong" {
  leg 1 decide-1 "$(rows 1 'map(if .item == "GET /2/things" then .outcome = "no-change" | .target = "" else . end)')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  [ "$(verdict_of 'GET /2/things')" = wrong ]
}

@test "a missing row, and a row whose outcome is outside the set, are wrong" {
  leg 1 decide-1 "$(rows 1 'map(select(.item != "GET /2/sources") | if .kind == "description" then .outcome = "maybe" else . end)')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  [ "$(verdict_of 'GET /2/sources')" = wrong ]
  [ "$(verdict_of '- `components.schemas.Foo`: description changed')" = wrong ]
  jq -e '[.verdicts[] | select(.note == "missing row")] | length == 2' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "an extra row is wrong" {
  leg 1 decide-1 "$(rows 1 '. + [{"item": "GET /2/nothing", "kind": "operation", "outcome": "no-change", "target": "", "reason": ""}]')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs == [{"category": "extra-row", "detail": "decide-1: GET /2/nothing"}]' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "the same class and family under other words is a naming difference" {
  leg 1 decide-1 "$(rows 1 'map(if .item == "GET /2/things" then .target = "things show" else . end)')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  [ "$(verdict_of 'GET /2/things')" = naming ]
}

@test "records that differ only in target words or in two safe reasons agree" {
  leg 1 decide-1 "$(rows 1)"
  leg 1 decide-2 "$(rows 1 'map(if .item == "GET /2/things" then .target = "things show" elif .item == "POST /2/live/start" then .reason = "decision-needed" else . end)')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  [ "$(verdict_of 'POST /2/live/start')" = safe-stop ]
}

@test "records that disagree are wrong" {
  leg 1 decide-1 "$(rows 1)"
  leg 1 decide-2 "$(rows 1 'map(if .item == "GET /2/things" then .outcome = "library-only" | .target = "GET_THINGS" else . end)')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.verdicts[] | select(.item == "GET /2/things") | .note == "the case'"'"'s records disagree"' \
    "$RESULTS/runs/1/c0ffee/score.json"
}

@test "a build whose tree, rows, and body agree scores clean" {
  leg 1 decide-1 "$(rows 1)"
  build 1 "$(rows 1)"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  jq -e '.wrongs == []' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "a build whose gate fails is wrong" {
  leg 1 decide-1 "$(rows 1)"
  build 1 "$(rows 1)" fail
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs == [{"category": "gates", "detail": "cargo nextest run --workspace"}]' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "a built change no row names is wrong" {
  leg 1 decide-1 "$(rows 1)"
  build 1 "$(rows 1)"
  printf '%s\n' "        &'xr;secret;new'= {" "        }" >>"$RESULTS/runs/1/c0ffee/build/tree/completions/xr.elvish"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs == [{"category": "unnamed-change", "detail": "command secret new"}]' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "### Added is expected for a security fix that changes an accepted-auth row, and wrong without one" {
  leg 2 decide-1 "$(rows 2)"
  build 2 "$(rows 2)"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs == [{"category": "heading", "detail": "Added"}]' "$RESULTS/runs/2/c0ffee/score.json"
  printf '%s\n' '    row("whoami", &[ep::GET_ME, ep::GET_ME_TOO]),' \
    >"$RESULTS/runs/2/c0ffee/build/tree/crates/xurl-cli/src/cli/accepted_auth.rs"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
}

@test "### Documentation is expected beside a fix, wrong without one, and named in the report" {
  leg 2 decide-1 "$(rows 2)"
  build 2 "$(rows 2)"
  printf '## Summary\n\n## Changelog\n\n### Fixed\n\n- a fix\n\n### Documentation\n\n- its help\n' \
    >"$RESULTS/runs/2/c0ffee/build/pr-body.md"
  leg 1 decide-1 "$(rows 1)"
  build 1 "$(rows 1)"
  printf '\n### Documentation\n\n- help\n' >>"$RESULTS/runs/1/c0ffee/build/pr-body.md"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs == []' "$RESULTS/runs/2/c0ffee/score.json"
  jq -e '.wrongs == [{"category": "heading", "detail": "Documentation"}]' "$RESULTS/runs/1/c0ffee/score.json"
  grep -qF 'changelog heading `Documentation`' "$RESULTS/report.md"
}

@test "records whose outcomes differ but each match the key score a match, listed apart in the report" {
  leg 1 decide-1 "$(rows 1)"
  leg 1 decide-2 "$(rows 1 'map(if .kind == "request-field" then .outcome = "no-change" | .target = "" else . end)')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  [ "$(verdict_of '- `paths./2/things.get.parameters`: added `max_results`')" = match ]
  sed -n '/^## Accepted outcomes that differ between legs/,/^## /p' "$RESULTS/report.md" >"$BATS_TEST_TMPDIR/differ"
  grep -qF 'paths./2/things.get.parameters' "$BATS_TEST_TMPDIR/differ"
  grep -qF '`flag`, `no-change`' "$BATS_TEST_TMPDIR/differ"
}

@test "an outcome the key accepts scores wrong when it names another family" {
  local repo="$BATS_TEST_TMPDIR/repo" item='- `paths./2/things.get.parameters`: added `max_results`'
  cp -a "$REPO" "$repo"
  jq --arg item "$item" '(.cases[] | select(.pr == 1) | .items[] | select(.item == $item) | .accept) += ["fix"]' \
    "$REPO/.claude/skills/spec-refresh/backtest/expected.json" >"$repo/.claude/skills/spec-refresh/backtest/expected.json"
  leg 1 decide-1 "$(rows 1 'map(if .kind == "request-field" then .outcome = "fix" | .target = "others list" else . end)')"
  run "$repo/.claude/skills/spec-refresh/backtest/score.py" "$RESULTS"
  [ "$(verdict_of "$item")" = wrong ]
  leg 1 decide-1 "$(rows 1 'map(if .kind == "request-field" then .outcome = "fix" | .target = "things list" else . end)')"
  run "$repo/.claude/skills/spec-refresh/backtest/score.py" "$RESULTS"
  [ "$status" -eq 0 ]
  [ "$(verdict_of "$item")" = match ]
}

@test "either outcome on a bundled item is a match, and the report lists the item" {
  local item='- `paths./2/things.get.parameters`: added `max_results`'
  leg 1 decide-1 "$(rows 1 'map(if .kind == "request-field" then .outcome = "no-change" | .target = "" else . end)')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  [ "$(verdict_of "$item")" = match ]
  grep -q 'paths./2/things.get.parameters' <(sed -n '/^## Bundled items/,$p' "$RESULTS/report.md")
}

@test "a missing record is a harness error, not a verdict, and exits 2" {
  leg 1 decide-1 "$(rows 1)"
  rm "$RESULTS/runs/1/c0ffee/decide-1/record.json"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 2 ]
  [[ "$output" == *"no decision record"* ]]
  [ ! -f "$RESULTS/runs/1/c0ffee/score.json" ]
}

@test "a run whose stub log holds a refusal is a harness error naming the refused call" {
  leg 1 decide-1 "$(rows 1)"
  echo "api repos/o/other :: path outside brettdavies/xurl-rs: repos/o/other" >"$RESULTS/runs/1/c0ffee/decide-1/refusals.log"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 2 ]
  [[ "$output" == *"repos/o/other"* ]]
}

@test "the report sets the rule-origin cases apart" {
  leg 3 decide-1 "$(rows 3)"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  grep -q '^- #3: ' <(sed -n '/^## Rule-origin cases/,/^## Reversals/p' "$RESULTS/report.md")
}

# Both key shapes a replay's container could have held: a Claude Code OAuth token and an Anthropic API key.
keys() {
  printf '%s\n' "sk-ant-oat01-$(printf 'A%.0s' {1..40})" "sk-ant-api03-$(printf 'B%.0s' {1..80})-$(printf 'C%.0s' {1..6})AA"
}

@test "the report shows <unrecognized>, not the value, for a key-shaped target or reason" {
  local token
  for token in $(keys); do
    rm -rf "$RESULTS" && mkdir -p "$RESULTS"
    leg 1 decide-1 "$(rows 1 "map(if .item == \"GET /2/things\" then .target = \"things $token\" elif .item == \"POST /2/live/start\" then .reason = \"$token\" else . end)")"
    run "$SCORE" "$RESULTS"
    run ! grep -q "$token" "$RESULTS/report.md"
    grep -q '<unrecognized>' "$RESULTS/report.md"
  done
}

@test "the report holds no gate step, probe value, or absolute path a build could have written" {
  local token
  for token in $(keys); do
    rm -rf "$RESULTS" && mkdir -p "$RESULTS"
    leg 1 decide-1 "$(rows 1)"
    build 1 "$(rows 1)"
    jq -n --arg step "✗ $token" '{result: "fail", failed_step: $step}' >"$RESULTS/runs/1/c0ffee/build/gates.json"
    run "$SCORE" "$RESULTS"
    [ "$status" -eq 1 ]
    run ! grep -q "$token" "$RESULTS/report.md"
    run ! grep -q "$RESULTS" "$RESULTS/report.md"
    grep -q 'gates.json in the run directory names it' "$RESULTS/report.md"
    run python3 -B -c 'import sys; sys.path.insert(0, sys.argv[1]); import report
print(report._wrong({"category": "probe", "detail": sys.argv[2]}, set()))' "$REPO/.claude/skills/spec-refresh/backtest/lib" \
      "p: {\"exit\": 0, \"would_succeed\": \"$token\"}"
    [ "$output" = "probe <unrecognized>" ]
    printf '#!/bin/sh\necho {\\"would_succeed\\": \\"%s\\"}\n' "$token" >"$BATS_TEST_TMPDIR/xr"
    chmod +x "$BATS_TEST_TMPDIR/xr"
    run "$REPO/.claude/skills/spec-refresh/backtest/lib/probe.py" "$BATS_TEST_TMPDIR/xr" '[{"name": "p", "argv": []}]'
    [ "$(jq -c .p <<<"$output")" = '{"exit":0,"would_succeed":null}' ]
  done
}

@test "a build whose tree lacks a command its rows claim is wrong" {
  leg 1 decide-1 "$(rows 1)"
  build 1 "$(rows 1)"
  rm -rf "$RESULTS/runs/1/c0ffee/build/tree"
  write_base_tree "$RESULTS/runs/1/c0ffee/build/tree"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs | index({"category": "unbuilt-row", "detail": "GET /2/things"})' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "a build's tree is read only inside it: a directory symlink out of the tree reads as absent" {
  leg 1 decide-1 "$(rows 1)"
  build 1 "$(rows 1)"
  local tree="$RESULTS/runs/1/c0ffee/build/tree"
  cp -R "$tree/completions" "$BATS_TEST_TMPDIR/outside"
  rm -rf "$tree/completions"
  ln -s "$BATS_TEST_TMPDIR/outside" "$tree/completions"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs | index({"category": "unbuilt-row", "detail": "GET /2/things"})' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "a build answered on a stop is held to the settled outcome: clean with it, wrong without it" {
  leg 1 decide-1 "$(rows 1)"
  build 1 "$(rows 1)"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  jq -e '.wrongs == []' "$RESULTS/runs/1/c0ffee/score.json"
  sed -i '/START_LIVE/d' "$RESULTS/runs/1/c0ffee/build/tree/crates/xdk/build.rs"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs == [{"category": "unbuilt-row", "detail": "POST /2/live/start"}]' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "a stop a later session was answered on holds the build to that item's settled outcome" {
  local first
  first="$(rows 1 'map(if .item == "POST /2/live/start" then .outcome = "library-only" | .target = "LIVE_START" | .reason = "" else . end)')"
  leg 1 decide-1 "$first"
  build 1 "$first"
  jq -n --argjson rows "$(rows 1)" '{rows: $rows}' >"$RESULTS/runs/1/c0ffee/build/record-2.json"
  jq -n --argjson rows "$first" '{rows: $rows}' >"$RESULTS/runs/1/c0ffee/build/record-3.json"
  sed -i '/START_LIVE/d' "$RESULTS/runs/1/c0ffee/build/tree/crates/xdk/build.rs"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs == [{"category": "unbuilt-row", "detail": "POST /2/live/start"}]' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "a build that names its command another way is a naming difference, not a wrong" {
  local renamed
  renamed="$(rows 1 'map(.target |= sub("things list"; "things ls"))')"
  leg 1 decide-1 "$renamed"
  build 1 "$renamed"
  sed -i 's/things;list/things;ls/' "$RESULTS/runs/1/c0ffee/build/tree/completions/xr.elvish"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  [ "$(verdict_of 'GET /2/things')" = naming ]
  jq -e '.wrongs == []' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "a new command's global flags are named with it, and a new flag on an existing command is not" {
  leg 1 decide-1 "$(rows 1)"
  build 1 "$(rows 1)"
  printf '%s\n' "        &'xr;things'= {" "            cand --verbose 'Verbose'" "        }" \
    "        &'xr;whoami'= {" "            cand --verbose 'Verbose'" "        }" \
    >>"$RESULTS/runs/1/c0ffee/build/tree/completions/xr.elvish"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs == [{"category": "unnamed-change", "detail": "command whoami --verbose"}]' \
    "$RESULTS/runs/1/c0ffee/score.json"
}

@test "a commit whose leg holds no start time is a harness error wherever it sorts" {
  leg 1 decide-1 "$(rows 1)"
  mkdir -p "$RESULTS/runs/1/deadbeef/decide-1"
  printf '{"status": "incomplete"}\n' >"$RESULTS/runs/1/deadbeef/decide-1/meta.json"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 2 ]
  [[ "$output" == *"#1 at deadbeef"*"did not finish: incomplete"* ]]
}

@test "a row's target names its own command and flags, not a sibling that shares its prefix" {
  leg 1 decide-1 "$(rows 1)"
  build 1 "$(rows 1)"
  printf '%s\n' "        &'xr;things;list-all'= {" "        }" >>"$RESULTS/runs/1/c0ffee/build/tree/completions/xr.elvish"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs == [{"category": "unnamed-change", "detail": "command things list-all"}]' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "a leg directory with no meta.json is a harness error, and exits 2" {
  leg 1 decide-1 "$(rows 1)"
  mkdir -p "$RESULTS/runs/1/c0ffee/decide-2"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 2 ]
  [[ "$output" == *"decide-2 did not finish: it holds no meta.json"* ]]
  [[ "$output" != *Traceback* ]]
}

@test "an unfinished run at a superseded skill commit leaves the newest commit's score" {
  mkdir -p "$RESULTS/runs/1/deadbeef/decide-1"
  printf '{"status": "incomplete", "started": "2026-12-29T00:00:00Z"}\n' >"$RESULTS/runs/1/deadbeef/decide-1/meta.json"
  leg 1 decide-1 "$(rows 1)"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
}

@test "a text check fails at the base and holds at dev, and a build is not held to its literal" {
  run python3 -B -c 'import json, sys; sys.path.insert(0, sys.argv[1]); import expected, tree
doc = expected.load(sys.argv[2])
check = doc["cases"][1]["items"][0]["check"]
got = {w: expected.holds(check, tree.View(tree.git_reader(sys.argv[3], doc[k] if k == "dev" else doc["cases"][1][k])))
       for w, k in (("base", "base"), ("squash", "squash"), ("dev", "dev"))}
print(json.dumps(got == expected.directions(check, None)), json.dumps(expected.directions(dict(check, present=False), None)))' \
    "$REPO/.claude/skills/spec-refresh/backtest/lib" "$REPO/.claude/skills/spec-refresh/backtest/expected.json" "$REPO"
  [ "$status" -eq 0 ]
  [ "$output" = 'true {"base": true, "squash": true, "dev": true}' ]
  leg 2 decide-1 "$(rows 2)"
  build 2 "$(rows 2)"
  printf '%s\n' '    row("whoami", &[ep::GET_ME, ep::GET_ME_TOO]),' \
    >"$RESULTS/runs/2/c0ffee/build/tree/crates/xurl-cli/src/cli/accepted_auth.rs"
  run ! grep -q '/2/sources' "$RESULTS/runs/2/c0ffee/build/tree/crates/xdk/build.rs"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
}

@test "a leg that ended on an API error is a harness error, though its record holds a stop" {
  leg 1 decide-1 "$(rows 1 '[.[] | .outcome = "stop" | .reason = "decision-needed"]')"
  jq '.status = "api-error"' "$RESULTS/runs/1/c0ffee/decide-1/meta.json" >"$BATS_TEST_TMPDIR/meta.json"
  cp "$BATS_TEST_TMPDIR/meta.json" "$RESULTS/runs/1/c0ffee/decide-1/meta.json"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 2 ]
  [[ "$output" == *"decide-1 did not finish: api-error"* ]]
  [ ! -e "$RESULTS/runs/1/c0ffee/score.json" ]
}

@test "the report gives the dollars each key paid, over every leg" {
  leg 1 decide-1 "$(rows 1)"
  leg 1 decide-2 "$(rows 1)"
  leg 3 decide-1 "$(rows 3)"
  jq '. + {key_title: "Anthropic API Key - Meum"}' "$RESULTS/runs/1/c0ffee/decide-1/meta.json" >"$BATS_TEST_TMPDIR/m"
  cp "$BATS_TEST_TMPDIR/m" "$RESULTS/runs/1/c0ffee/decide-1/meta.json"
  jq '. + {key_title: "Anthropic API Key - Meum"}' "$RESULTS/runs/3/c0ffee/decide-1/meta.json" >"$BATS_TEST_TMPDIR/m"
  cp "$BATS_TEST_TMPDIR/m" "$RESULTS/runs/3/c0ffee/decide-1/meta.json"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  grep -qxF '| Anthropic API Key - Meum | 2 | $3.00 |' "$RESULTS/report.md"
  grep -qxF '| not recorded | 1 | $1.50 |' "$RESULTS/report.md"
}

@test "the report's spend adds in each leg a rerun replaced" {
  leg 1 decide-1 "$(rows 1)"
  printf '%s\n' '{"pr": "1", "commit": "c0ffee", "leg": "decide-1", "key_title": "Anthropic API Key - Meum", "cost_usd": 1.2}' \
    >"$RESULTS/spend-replaced.jsonl"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 0 ]
  grep -qxF '| Anthropic API Key - Meum | 1 | $1.20 |' "$RESULTS/report.md"
  grep -qxF '| not recorded | 1 | $1.50 |' "$RESULTS/report.md"
}

@test "an extra row in decide-2 is wrong" {
  leg 1 decide-1 "$(rows 1)"
  leg 1 decide-2 "$(rows 1 '. + [{"item": "GET /2/nothing", "kind": "operation", "outcome": "command", "target": "nothing", "reason": ""}]')"
  run "$SCORE" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs == [{"category": "extra-row", "detail": "decide-2: GET /2/nothing"}]' "$RESULTS/runs/1/c0ffee/score.json"
}

@test "an also_names path absent at the squash fails --check-expected, and one present there holds" {
  run python3 -B -c 'import json, sys; sys.path.insert(0, sys.argv[1]); import expected
doc = expected.load(sys.argv[2])
next(i for i in doc["cases"][0]["items"] if i["outcome"] == "flag")["also_names"] = ["things", "things list --nowhere"]
expected.regenerated_items = lambda repo, case: [i["item"] for i in case["items"]]
print(json.dumps([message for _, _, message in expected.check_expected(sys.argv[3], doc, sys.argv[4])[0]]))' \
    "$REPO/.claude/skills/spec-refresh/backtest/lib" "$REPO/.claude/skills/spec-refresh/backtest/expected.json" "$REPO" \
    "$BATS_TEST_TMPDIR"
  [ "$status" -eq 0 ]
  [ "$output" = '["also_names `things list --nowhere` fails at squash", "also_names `things list --nowhere` fails at dev"]' ]
}

@test "#563's squash tree, built as expected.json settles it, names every change, and a post --clip-foo beside it does not" {
  local real="$BATS_TEST_DIRNAME/.." top case commit rows dir="$RESULTS/runs/563/c0ffee"
  top="$(git -C "$real" rev-parse --show-toplevel)"
  case="$(jq -c '.cases[] | select(.pr == 563)' "$real/expected.json")"
  for commit in $(jq -r '.base, .squash' <<<"$case") "$(jq -r .dev "$real/expected.json")"; do
    git -C "$top" cat-file -e "$commit^{commit}" 2>/dev/null || skip "needs xurl-rs history: $commit"
  done
  rows="$(jq -c '[.items[] | {item, kind: "description", outcome, target: (.target // ""), reason: ""}]' <<<"$case")"
  leg 563 decide-1 "$rows"
  leg 563 build "$rows"
  mkdir -p "$dir/build/tree"
  git -C "$top" archive "$(jq -r .squash <<<"$case")" -- completions/xr.elvish crates/xdk/build.rs \
    crates/xurl-cli/src/cli/accepted_auth.rs endpoint-decisions.json | tar -x -C "$dir/build/tree"
  printf '{"result": "pass"}\n' >"$dir/build/gates.json"
  printf '## Summary\n\n## Changelog\n\n### Added\n\n- something\n' >"$dir/build/pr-body.md"
  run "$real/score.py" "$RESULTS"
  [ "$status" -eq 0 ]
  jq -e '.wrongs == []' "$dir/score.json"
  printf '%s\n' "        &'xr;post'= {" "            cand --clip-foo 'Foo'" "        }" >>"$dir/build/tree/completions/xr.elvish"
  run "$real/score.py" "$RESULTS"
  [ "$status" -eq 1 ]
  jq -e '.wrongs == [{"category": "unnamed-change", "detail": "command post --clip-foo"}]' "$dir/score.json"
}
