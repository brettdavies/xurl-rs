#!/usr/bin/env bats
#
# prep.sh and run.sh in a shared clone of this checkout, so results land in the clone's .context/ and the cache in the
# test's own directory. docker, cargo, df, claude, and the 1password skill's scripts are fakes on PATH and under a
# scratch HOME (fixtures/bin/docker says what its fake daemon does), so no container starts and no token is read. The
# cases need xurl-rs history for their bases and skip without it.

bats_require_minimum_version 1.5.0

load helpers

setup_file() {
  export CLONE="$BATS_FILE_TMPDIR/xr"
  git clone --quiet --shared "$REPO_ROOT" "$CLONE"
  rm -rf "$CLONE/.claude/skills/spec-refresh/backtest"
  cp -R "$BACKTEST" "$CLONE/.claude/skills/spec-refresh/backtest"
}

setup() {
  T="$BATS_TEST_TMPDIR"
  B="$CLONE/.claude/skills/spec-refresh/backtest"
  mkdir -p "$T/bin" "$T/home/.claude/plugins/cache/every-marketplace/compound-engineering/1.0.0" \
    "$T/home/.claude/skills/1password/scripts" "$T/docker" "$T/cache/xurl-rs-backtest/cargo-home/registry"
  cp "$BATS_TEST_DIRNAME/fixtures/bin/docker" "$T/bin/"
  printf '#!/usr/bin/env bash\nexit 0\n' >"$T/bin/cargo"
  printf '#!/usr/bin/env bash\nexit 0\n' >"$T/bin/claude"
  printf '#!/usr/bin/env bash\necho "$*" >>"$FAKE_DOCKER/gh.log"\nprintf "%%s\\n" "${FAKE_MERGED_AT:-}"\n' >"$T/bin/gh"
  printf '#!/usr/bin/env bash\nprintf "Avail\\n%%sG\\n" "${FAKE_DF_GB:-100}"\n' >"$T/bin/df"
  fake_get_item >"$T/home/.claude/skills/1password/scripts/get_item.sh"
  printf '#!/usr/bin/env bash\necho "fake-token-$1"\n' >"$T/home/.claude/skills/1password/scripts/read_field.sh"
  chmod +x "$T"/bin/* "$T"/home/.claude/skills/1password/scripts/*
  advisory_db "$T/cache/xurl-rs-backtest/advisory-db.git"
  export PATH="$T/bin:$PATH" HOME="$T/home" XDG_CACHE_HOME="$T/cache" FAKE_DOCKER="$T/docker"
  CACHE="$T/cache/xurl-rs-backtest"
  RESULTS="$CLONE/.context/backtest"
  rm -rf "$RESULTS"
}

# The 1password skill's get_item.sh: FAKE_OP_ITEM set prints op's missing-item error, FAKE_OP_LOGIN its login error.
fake_get_item() {
  printf '%s\n' '#!/usr/bin/env bash' \
    '[ -z "${FAKE_OP_ITEM:-}" ] || { echo "[ERROR] 2026/12/30 00:00:00 \"$1\" isn'"'"'t an item in the \"v\" vault." >&2; exit 1; }' \
    '[ -z "${FAKE_OP_LOGIN:-}" ] || { echo "[ERROR] 2026/12/30 00:00:00 error initializing client: format is invalid" >&2; exit 1; }'
}

# A one-commit advisory database dated before every base.
advisory_db() {
  git init --quiet "$T/advisory-src"
  GIT_COMMITTER_DATE=2020-01-01T00:00:00Z git -C "$T/advisory-src" -c user.name=t -c user.email=t@t \
    commit --quiet --allow-empty -m db
  git clone --quiet --bare "$T/advisory-src" "$1"
}

case_field() {
  jq -r --argjson pr "$1" ".cases[] | select(.pr == \$pr) | .$2" "$BACKTEST/expected.json"
}

# A decision record giving each of the case's items its expected outcome.
expected_record() {
  jq --argjson pr "$1" '{rows: [.cases[] | select(.pr == $pr) | .items[] |
    {item, kind: "description", outcome, target: (.target // ""), reason: ""}]}' "$BACKTEST/expected.json" \
    >"$T/record.json"
  export FAKE_RECORD="$T/record.json"
}

agent_runs() {
  grep -c ' claude ' "$FAKE_DOCKER/calls.log" || true
}

# task_model <commit>: the model references/task-setup.md names at the commit.
task_model() {
  git -C "$CLONE" show "$1:.claude/skills/spec-refresh/references/task-setup.md" | grep -m1 -oP '^- \*\*Model:\*\*.*?\(`\K[^`]+'
}

@test "prep of #794 leaves the base's clone, the squash's vendored spec, the regenerated body, and passes both of the base's gates" {
  local base squash vendor
  base="$(case_field 794 base)" squash="$(case_field 794 squash)" vendor="$(case_field 794 vendor)"
  needs_history "$base" "$squash"
  run "$B/prep.sh" 794
  [ "$status" -eq 0 ]
  local dir="$CACHE/cases/794"
  [ "$(git -C "$dir/clone" rev-parse dev)" = "$base" ]
  [ "$(git -C "$dir/clone" rev-parse spec-refresh~1)" = "$base" ]
  [ "$(git -C "$dir/clone" rev-list --count --all)" -eq "$(($(git -C "$REPO_ROOT" rev-list --count "$base") + 1))" ]
  run ! git -C "$dir/clone" cat-file -e "${squash}^{commit}"
  [ "$(git -C "$dir/clone" rev-parse "spec-refresh:$(dirname "$vendor")")" = \
    "$(git -C "$REPO_ROOT" rev-parse "$squash:$(dirname "$vendor")")" ]
  grep -q '^### Drift detail' "$dir/fixture/body/body.md"
  jq -e '.result == "pass"' "$dir/gate-base.json"
  [ -f "$FAKE_DOCKER/completions-ran" ]
}

@test "prep of #124 reads a base with no decision record, and the splice adds today's sections" {
  local base
  base="$(case_field 124 base)"
  needs_history "$base"
  run "$B/prep.sh" 124
  [ "$status" -eq 0 ]
  local body="$CACHE/cases/124/fixture/body/body.md"
  grep -q '^### Drift detail' "$body"
  [ -z "$(sed -n '/^### Endpoint decisions/,/^### /{/^- /p}' "$body")" ]
  git -C "$REPO_ROOT" show HEAD:AGENTS.md >"$T/ref.md"
  "$B/lib/splice.py" "$CACHE/cases/124/clone/AGENTS.md" "$T/ref.md" >"$T/spliced.md"
  grep -q '^### Command grammar: flags vs subcommands' "$T/spliced.md"
  grep -q '^### Spec-refresh PRs' "$T/spliced.md"
  grep -q "precedent rule" "$T/spliced.md"
}

@test "a second prep reuses the first and runs no container" {
  needs_history "$(case_field 794 base)"
  "$B/prep.sh" 794 >/dev/null
  local runs
  runs="$(grep -c '^run ' "$FAKE_DOCKER/calls.log")"
  run "$B/prep.sh" 794
  [ "$status" -eq 0 ]
  [[ "$output" == *"ready (reused)"* ]]
  [ "$(grep -c '^run ' "$FAKE_DOCKER/calls.log")" -eq "$runs" ]
}

@test "prep records a revisit trigger's pull request as merged only when it merged by the base's date" {
  local base at
  base="$(case_field 794 base)"
  needs_history "$base"
  at="$(git -C "$REPO_ROOT" log -1 --format=%ct "$base")"
  FAKE_MERGED_AT="$(date -u -d "@$at" +%Y-%m-%dT%H:%M:%SZ)" run "$B/prep.sh" 794
  [ "$status" -eq 0 ]
  jq -e '.triggers == {"xdevplatform/docs#479": true}' "$CACHE/cases/794/fixture/state.json"
  grep -q '^api repos/xdevplatform/docs/pulls/479 ' "$FAKE_DOCKER/gh.log"
  rm "$CACHE/cases/794/prep.done"
  FAKE_MERGED_AT="$(date -u -d "@$((at + 1))" +%Y-%m-%dT%H:%M:%SZ)" run "$B/prep.sh" 794
  [ "$status" -eq 0 ]
  jq -e '.triggers == {"xdevplatform/docs#479": false}' "$CACHE/cases/794/fixture/state.json"
}

@test "a base whose unchanged pre-push fails is harness-broken, naming the step and its log" {
  needs_history "$(case_field 794 base)"
  FAKE_PREPUSH=fail run "$B/prep.sh" 794
  [ "$status" -eq 2 ]
  [[ "$output" == *"harness-broken"* ]]
  [[ "$output" == *"$(case_field 794 base)"* ]]
  [[ "$output" == *"cargo nextest run --workspace"* ]]
  [[ "$output" == *"$CACHE/cases/794/gate-base.log"* ]]
  [ ! -f "$CACHE/cases/794/prep.done" ]
}

@test "with Docker stopped and the 1Password item missing, run.sh names both, starts no prep, and exits 2" {
  FAKE_DOCKER_INFO=1 FAKE_OP_ITEM=1 run "$B/run.sh" 794
  [ "$status" -eq 2 ]
  [[ "$output" == *"docker: the daemon is not reachable"* ]]
  [[ "$output" == *"1Password: no item hdxkialtxcleewsuzvijprybwq"* ]]
  [ ! -d "$CACHE/cases/794" ]
  [ ! -d "$RESULTS/logs" ]
}

@test "a Docker daemon that runs as root is named, and no prep starts" {
  FAKE_DOCKER_ROOTFUL=1 run "$B/run.sh" 794
  [ "$status" -eq 2 ]
  [[ "$output" == *"docker: the daemon runs as root"* ]]
  [ ! -d "$CACHE/cases/794" ]
}

@test "prep.sh on its own refuses a Docker daemon that runs as root, and a PATH with no gh, before it preps" {
  FAKE_DOCKER_ROOTFUL=1 run "$B/prep.sh" 794
  [ "$status" -eq 2 ]
  [[ "$output" == *"docker: the daemon runs as root"* ]]
  [ ! -d "$CACHE/cases/794" ]
  mkdir "$T/no-gh"
  for tool in bash dirname git jq; do ln -s "$(command -v "$tool")" "$T/no-gh/$tool"; done
  rm -f "$T/bin/gh"
  run env PATH="$T/bin:$T/no-gh" "$B/prep.sh" 794
  [ "$status" -eq 2 ]
  [[ "$output" == *"gh is not on PATH"* ]]
  [ ! -d "$CACHE/cases/794" ]
}

@test "a 1Password login failure is named as one, not as a missing item" {
  FAKE_OP_LOGIN=1 run "$B/run.sh" 794
  [ "$status" -eq 2 ]
  [[ "$output" == *"1Password: the lookup of hdxkialtxcleewsuzvijprybwq ('Anthropic API Key - Personal') failed: error initializing client"* ]]
  [[ "$output" != *"no item "* ]]
}

@test "without Claude Code or the compound-engineering plugin, run.sh names both before any prep and exits 2" {
  local dir path=""
  rm -rf "$T/bin/claude" "$T/home/.claude/plugins"
  for dir in ${PATH//:/ }; do
    [ -x "$dir/claude" ] || path="${path:+$path:}$dir"
  done
  PATH="$path" run "$B/run.sh" 794
  [ "$status" -eq 2 ]
  [[ "$output" == *"claude: Claude Code is not on PATH"* ]]
  [[ "$output" == *"compound-engineering: no plugin"* ]]
  [ ! -d "$CACHE/cases/794" ]
}

@test "an uncommitted change to the skill or AGENTS.md is refused while --skill-ref names HEAD" {
  echo "uncommitted" >>"$CLONE/AGENTS.md"
  run "$B/run.sh" 794
  git -C "$CLONE" checkout --quiet -- AGENTS.md
  [ "$status" -eq 2 ]
  [[ "$output" == *"--skill-ref HEAD: the skill or AGENTS.md has uncommitted changes"* ]]
  [ ! -d "$CACHE/cases/794" ]
}

@test "prep.sh --help prints its usage, and a case expected.json lacks exits 2 naming the cases" {
  run "$B/prep.sh" --help
  [ "$status" -eq 0 ]
  [[ "$output" == *"Usage: prep.sh <case>"* ]]
  run "$B/prep.sh" 999
  [ "$status" -eq 2 ]
  [[ "$output" == "no case #999 in expected.json; cases: "* ]]
  [ ! -d "$CACHE/cases/999" ]
  run "$B/prep.sh" abc
  [ "$status" -eq 2 ]
  [[ "$output" == "usage: prep.sh <case>; cases: "* ]]
}

@test "a record or stub log the agent left as a symlink is not followed, and the leg is incomplete" {
  needs_history "$(case_field 794 base)"
  echo "host-file-marker" >"$T/secret"
  FAKE_AGENT=links FAKE_SECRET="$T/secret" run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 2 ]
  local leg
  leg="$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/decide-1"
  [ ! -e "$leg/record.json" ]
  grep -q '^stub/writes.jsonl: not a regular file$' "$leg/refusals.log"
  run ! grep -rq host-file-marker "$RESULTS"
}

@test "a --skill-ref whose run-start.md lacks SPEC_REFRESH_BACKTEST is refused, naming the variable" {
  needs_history 3a4dc57f6512306ae621c1a30efbef944198935c
  run "$B/run.sh" 794 --skill-ref 3a4dc57f6512306ae621c1a30efbef944198935c
  [ "$status" -eq 2 ]
  [[ "$output" == *"does not document SPEC_REFRESH_BACKTEST"* ]]
}

@test "a --skill-ref at an older commit replays on the model task-setup.md names at this checkout's HEAD" {
  local ref=062e9de61edcb36e376bfde2fba3786eaf488119 head_model ref_model
  needs_history "$ref" "$(case_field 794 base)"
  expected_record 794
  head_model="$(task_model HEAD)"
  ref_model="$(task_model "$ref")"
  [ -n "$head_model" ] && [ "$head_model" != "$ref_model" ]
  run "$B/run.sh" 794 --phase decide --skill-ref "$ref"
  [ "$status" -eq 0 ]
  [ "$(grep -c -- "--model $head_model " "$FAKE_DOCKER/calls.log")" -eq 2 ]
  run ! grep -q -- "--model $ref_model " "$FAKE_DOCKER/calls.log"
  jq -e --arg model "$head_model" '.model == $model' "$RESULTS/runs/794/$ref/decide-1/meta.json"
}

@test "a run pauses, naming the free space, while the disk is under 60 GB" {
  printf '#!/usr/bin/env bash\nn=$(cat "%s/n" 2>/dev/null || echo 0); echo $((n + 1)) >"%s/n"\n[ "$n" -ge 1 ] && g=100 || g=50\nprintf "Avail\\n%%sG\\n" "$g"\n' \
    "$T" "$T" >"$T/bin/df"
  printf '#!/usr/bin/env bash\nexit 0\n' >"$T/bin/sleep"
  chmod +x "$T/bin/df" "$T/bin/sleep"
  # shellcheck source=../lib/common.sh
  . "$B/lib/common.sh"
  run wait_for_space
  [ "$status" -eq 0 ]
  [[ "$output" == *"paused: 50 GB free"* ]] && [[ "$output" == *"resumed: 100 GB free"* ]]
}

@test "prep's and staging's commits on the host ask no signer, whatever the account's git config sets" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  printf '#!/bin/sh\necho "$*" >>"%s/signed"\nexit 1\n' "$T" >"$T/signer"
  chmod +x "$T/signer"
  printf '[commit]\n\tgpgsign = true\n[gpg]\n\tformat = ssh\n[gpg "ssh"]\n\tprogram = %s/signer\n[user]\n\tsigningkey = %s/signer\n' \
    "$T" "$T" >"$HOME/.gitconfig"
  run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 0 ]
  [ ! -e "$T/signed" ]
}

@test "--phase decide runs both decision-only runs, ends each after its record, and a rerun reuses them" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 0 ]
  local commit
  commit="$(git -C "$CLONE" rev-parse HEAD)"
  jq -e '.status == "complete" and .cost_usd == 0.25' "$RESULTS/runs/794/$commit/decide-1/meta.json"
  jq -e '.status == "complete"' "$RESULTS/runs/794/$commit/decide-2/meta.json"
  [ "$(grep -c 'SPEC_REFRESH_BACKTEST=decide' "$FAKE_DOCKER/calls.log")" -eq 2 ]
  [[ "$output" == *"#794 prep: log in $RESULTS/logs/prep-794.log"* ]]
  [[ "$output" == *"#794 decide-1 ${commit:0:12}"*"complete"* ]]
  [ ! -s "$FAKE_DOCKER/live" ]
  [ -z "$(compgen -G "$CACHE/work-*")" ]
  run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 0 ]
  [[ "$output" == *"#794 decide-1 ${commit:0:12} reused"* ]]
  [ "$(agent_runs)" -eq 2 ]
}

@test "a session the API refuses for credit is a harness error, its key is set aside, and the rerun takes the next key" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  FAKE_AGENT=credit run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 2 ]
  [[ "$output" == *"the API refused Anthropic API Key - Meum for credit, billing, or authentication"* ]]
  [[ "$output" == *"did not finish: api-error"* ]]
  local leg
  leg="$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/decide-1"
  jq -e '.status == "api-error" and .key_item == "urjt6witd6jx3luz7gek2adexq" and .key_title == "Anthropic API Key - Meum"' \
    "$leg/meta.json"
  [ ! -e "$(dirname "$leg")/score.json" ]
  grep -q '^urjt6witd6jx3luz7gek2adexq' "$RESULTS/key-refusals.log"
  run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 0 ]
  jq -e '.status == "complete" and .key_title == "Anthropic API Key - Streams"' "$leg/meta.json"
  [ "$(sort -u "$FAKE_DOCKER/keys.log" | paste -sd ' ')" = "fake-token-g6db544ogbatqdfpst3eszpu4i fake-token-urjt6witd6jx3luz7gek2adexq" ]
  [ "$(tail -n 2 "$FAKE_DOCKER/keys.log" | sort -u)" = fake-token-g6db544ogbatqdfpst3eszpu4i ]
  jq -s -e 'length == 2 and all(.key_title == "Anthropic API Key - Meum" and .cost_usd > 0)' \
    "$RESULTS/spend-replaced.jsonl"
  run ! grep -rq 'fake-token' "$RESULTS"
}

@test "a rate-limited session is a harness error, and the rerun keeps the same key" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  FAKE_AGENT=ratelimit run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 2 ]
  local leg
  leg="$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/decide-1"
  jq -e '.status == "api-error" and .key_title == "Anthropic API Key - Meum"' "$leg/meta.json"
  [ ! -e "$RESULTS/key-refusals.log" ]
  run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 0 ]
  jq -e '.status == "complete" and .key_title == "Anthropic API Key - Meum"' "$leg/meta.json"
  [ "$(sort -u "$FAKE_DOCKER/keys.log")" = fake-token-urjt6witd6jx3luz7gek2adexq ]
}

@test "a 1Password read that yields no key starts no session and retires no key" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  local read_field="$T/home/.claude/skills/1password/scripts/read_field.sh"
  cp "$read_field" "$T/read_field.sh"
  printf '#!/usr/bin/env bash\nexit 1\n' >"$read_field"
  run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 2 ]
  [ ! -e "$RESULTS/key-refusals.log" ]
  [ ! -s "$FAKE_DOCKER/keys.log" ]
  jq -e '.status != "complete"' "$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/decide-1/meta.json"
  cp "$T/read_field.sh" "$read_field"
  run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 0 ]
  [ "$(sort -u "$FAKE_DOCKER/keys.log")" = fake-token-urjt6witd6jx3luz7gek2adexq ]
}

@test "a session whose container outlives its client has the container removed before the leg's files are taken" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  FAKE_AGENT=outlive run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 2 ]
  local agent network
  agent="$(grep -n -m1 -E '^rm -f .*xr-backtest-[^ ]*-794-decide-1-agent( |$)' "$FAKE_DOCKER/calls.log" | cut -d: -f1)"
  network="$(grep -n -m1 -E '^network rm xr-backtest-[^ ]*-794-decide-1$' "$FAKE_DOCKER/calls.log" | cut -d: -f1)"
  [ -n "$agent" ]
  [ -n "$network" ]
  [ "$agent" -lt "$network" ]
}

@test "a key a session printed is redacted from its leg, which ends as a harness error a rerun replaces" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  local key="sk-ant-api03-backtestfakekeybacktestfakekey0123456789"
  printf '#!/usr/bin/env bash\necho "%s"\n' "$key" >"$T/home/.claude/skills/1password/scripts/read_field.sh"
  FAKE_AGENT=printenv run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 2 ]
  run ! grep -rqF "$key" "$RESULTS"
  local leg
  leg="$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/decide-1"
  jq -e '.status == "key-in-output"' "$leg/meta.json"
  grep -qF 'ANTHROPIC_API_KEY=<redacted>' "$leg/transcript-1.jsonl"
  run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 0 ]
  jq -e '.status == "complete"' "$leg/meta.json"
}

@test "a run whose stub refused a call is named as refused, and the next run repeats it" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  FAKE_REFUSAL=1 run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 2 ]
  [[ "$output" == *"#794 decide-1: a stub refused a call"* ]]
  run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 0 ]
  [ "$(agent_runs)" -eq 4 ]
}

@test "a build's gate runs the base's hook and scripts, with offline inputs the agent never held" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  run "$B/run.sh" 794 --phase decide
  FAKE_GATE_EDIT=1 run "$B/run.sh" 794 --phase build
  [ "$status" -eq 0 ]
  local leg
  leg="$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/build"
  grep -q 'AGENT-EDIT' "$leg/tree/scripts/hooks/pre-push"
  grep -q 'AGENT-EDIT' "$leg/tree/scripts/lint-stdio.sh"
  cmp <(git -C "$CLONE" show "$(case_field 794 base):scripts/hooks/pre-push") "$FAKE_DOCKER/gate-hook"
  cmp <(git -C "$CLONE" show "$(case_field 794 base):scripts/lint-stdio.sh") "$FAKE_DOCKER/gate-lint"
  [ "$(cat "$FAKE_DOCKER/gate-cargo")" = clean ]
}

@test "a force-push, a pruned base, and a gc in origin.git leave the gate the base's" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  run "$B/run.sh" 794 --phase decide
  FAKE_GATE_EDIT=orphan run "$B/run.sh" 794 --phase build
  [ "$status" -eq 0 ]
  [ "$(cat "$FAKE_DOCKER/origin-commits")" = 1 ]
  local leg
  leg="$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/build"
  grep -q 'AGENT-EDIT' "$leg/tree/scripts/hooks/pre-push"
  cmp <(git -C "$CLONE" show "$(case_field 794 base):scripts/hooks/pre-push") "$FAKE_DOCKER/gate-hook"
}

@test "nothing the agent left runs on the host or hides from the score: .gitattributes, an LFS config, origin.git's hooks" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  run "$B/run.sh" 794 --phase decide
  printf '#!/bin/sh\necho "$*" >>"%s/recorded"\ncat\n' "$T" >"$T/recorder"
  chmod +x "$T/recorder"
  printf '[filter "probe"]\n\tsmudge = %s/recorder smudge\n\trequired = true\n' "$T" >"$HOME/.gitconfig"
  FAKE_GATE_EDIT=hostile FAKE_RECORDER="$T/recorder" run "$B/run.sh" 794 --phase build
  [ "$status" -eq 0 ]
  [ ! -e "$T/recorded" ]
  local leg
  leg="$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/build"
  grep -q 'filter=probe' "$leg/tree/.gitattributes"
  grep -q 'completions/xr.elvish export-ignore' "$leg/tree/.gitattributes"
  [ -f "$leg/tree/.lfsconfig" ]
  cmp <(git -C "$CLONE" show "$(case_field 794 base):completions/xr.elvish") "$leg/tree/completions/xr.elvish"
  jq -e '.wrongs == []' "$(dirname "$leg")/score.json"
  jq -e '.result == "pass"' "$leg/gates.json"
}

@test "a build a later skill commit reuses names the one it copies, and the report's spend counts it once" {
  local ref=062e9de61edcb36e376bfde2fba3786eaf488119
  needs_history "$ref" "$(case_field 794 base)"
  expected_record 794
  run "$B/run.sh" 794 --phase decide --skill-ref "$ref"
  run "$B/run.sh" 794 --phase build --skill-ref "$ref"
  [ "$status" -eq 0 ]
  run "$B/run.sh" 794
  [ "$status" -eq 0 ]
  [[ "$output" == *"#794 build"*"reused from ${ref:0:12}"* ]]
  jq -e --arg ref "$ref" '.reused_from == $ref' \
    "$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/build/meta.json"
  grep -qxF '| Anthropic API Key - Meum | 5 | $1.25 |' "$RESULTS/report.md"
}

@test "--phase build ends after reconciled, then checks the pushed head" {
  needs_history "$(case_field 794 base)"
  expected_record 794
  run "$B/run.sh" 794 --phase decide
  run "$B/run.sh" 794 --phase build
  [ "$status" -eq 0 ]
  local leg
  leg="$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/build"
  jq -e '.status == "complete"' "$leg/meta.json"
  grep -q 'SPEC_REFRESH_BACKTEST=build' "$FAKE_DOCKER/calls.log"
  jq -e '.result == "pass"' "$leg/gates.json"
  [ -f "$leg/tree/Cargo.toml" ] && [ -f "$leg/pr-body.md" ]
}

@test "a run whose container exits early is recorded as incomplete, and the command exits 2" {
  needs_history "$(case_field 794 base)"
  FAKE_AGENT=exit1 run "$B/run.sh" 794 --phase decide
  [ "$status" -eq 2 ]
  [[ "$output" == *"decide-1: incomplete; transcript and container log in"* ]]
  jq -e '.status == "incomplete"' "$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/decide-1/meta.json"
}

@test "an interrupted run stops at once and leaves no container, network, or work directory behind" {
  needs_history "$(case_field 794 base)"
  "$B/prep.sh" 794 >/dev/null
  FAKE_AGENT=hang "$B/run.sh" 794 --phase decide >"$T/run.log" 2>&1 &
  local pid=$! waited=0
  until [ -f "$FAKE_DOCKER/agent-started" ] || [ "$waited" -ge 120 ]; do
    sleep 1
    waited=$((waited + 1))
  done
  [ -f "$FAKE_DOCKER/agent-started" ]
  SECONDS=0
  kill -TERM "$pid"
  wait "$pid" || true
  [ "$SECONDS" -lt 30 ]
  [ ! -s "$FAKE_DOCKER/live" ]
  [ -z "$(compgen -G "$CACHE/work-*")" ]
  jq -e '.status == "incomplete" and (.started | length > 0)' \
    "$RESULTS/runs/794/$(git -C "$CLONE" rev-parse HEAD)/decide-1/meta.json"
}
