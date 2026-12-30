#!/usr/bin/env bats
#
# score.py against fixture records, in a throwaway repository whose base and dev commits hold a small command tree,
# shortcut templates, decision record, and accepted-auth rows. The scorer, its lib/, the skill's references, and
# fixtures/score/expected.json.in are copied there, so the suite needs no history of xurl-rs.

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

# The tree a correct build of case 1 leaves: the `things list` command with its flag, and the shortcuts it names.
add_things() {
  printf '%s\n' "        &'xr;things'= {" "        }" "        &'xr;things;list'= {" \
    "            cand --max-results 'Page size'" "        }" >>"$1/completions/xr.elvish"
  sed -i 's|^];|    ("GET_THINGS", "GET", "/2/things"),\n    ("SOURCES", "GET", "/2/sources"),\n];|' "$1/crates/xdk/build.rs"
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
  jq -e '.wrongs == [{"category": "extra-row", "detail": "GET /2/nothing"}]' "$RESULTS/runs/1/c0ffee/score.json"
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

@test "the report shows <unrecognized>, not the value, for a token-shaped target or reason" {
  local token="sk-ant-oat01-$(printf 'A%.0s' {1..40})"
  leg 1 decide-1 "$(rows 1 "map(if .item == \"GET /2/things\" then .target = \"things $token\" elif .item == \"POST /2/live/start\" then .reason = \"$token\" else . end)")"
  run "$SCORE" "$RESULTS"
  ! grep -q "$token" "$RESULTS/report.md"
  grep -q '<unrecognized>' "$RESULTS/report.md"
}
