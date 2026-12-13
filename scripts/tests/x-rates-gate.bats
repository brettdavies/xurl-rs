#!/usr/bin/env bats
#
# scripts/x-rates-gate.sh over a saved `gh pr view` answer for the rate card
# pull request, the card its head holds, and the card the job validated.

setup() {
  REPO_ROOT="$(cd "$BATS_TEST_DIRNAME/../.." && pwd)"
  GATE="$REPO_ROOT/scripts/x-rates-gate.sh"
  T="$BATS_TEST_TMPDIR"
  PR="$T/pr.json"
  CARD="$T/card.json"
  VALIDATED="$T/validated.json"
  cp "$BATS_TEST_DIRNAME/fixtures/rates-pr.json" "$PR"
  cp "$REPO_ROOT/pricing/x-api-rates.json" "$CARD"
  cp "$CARD" "$VALIDATED"
  export GITHUB_REPOSITORY=brettdavies/xurl-rs
}

gate() { run "$GATE" "$PR" "$CARD" "$VALIDATED" xurl-rs-rates; }

edit_pr() { jq "$1" "$BATS_TEST_DIRNAME/fixtures/rates-pr.json" >"$PR"; }

refused() {
  [ "$status" -eq 1 ]
  [ "${#lines[@]}" -eq 1 ]
  [[ $output == "x-rates-gate: refused: "*"$1"* ]]
}

@test "the job's own pull request passes and prints the head it checked" {
  gate
  [ "$status" -eq 0 ]
  [ "$output" = 0123456789abcdef0123456789abcdef01234567 ]
}

@test "another head branch is refused" {
  edit_pr '.headRefName = "rates/x-api-rates-dev"'
  gate
  refused 'the head branch is "rates/x-api-rates-dev"'
}

@test "a head in a fork is refused" {
  edit_pr '.headRepository.nameWithOwner = "someone/xurl-rs"'
  gate
  refused 'the head is in "someone/xurl-rs"'
}

@test "a deleted head repository is refused" {
  edit_pr '.headRepository = null'
  gate
  refused 'the head is in ""'
}

@test "another author is refused" {
  edit_pr '.author = {"is_bot": true, "login": "app/dependabot"}'
  gate
  refused 'the author is "app/dependabot"'
}

@test "a person who took the app's login is refused" {
  edit_pr '.author = {"is_bot": false, "login": "app/xurl-rs-rates"}'
  gate
  refused 'the author is'
}

@test "a second changed file is refused" {
  edit_pr '.files += [{"path": ".github/workflows/ci.yml", "changeType": "MODIFIED"}]'
  gate
  refused 'MODIFIED .github/workflows/ci.yml'
}

@test "a card renamed, deleted, or added is refused" {
  for change in RENAMED DELETED ADDED; do
    edit_pr ".files[0].changeType = \"$change\""
    gate
    refused "$change pricing/x-api-rates.json"
  done
}

@test "a pull request that changes another file in the card's place is refused" {
  edit_pr '.files[0].path = "pricing/x-api-rates.schema.json"'
  gate
  refused 'MODIFIED pricing/x-api-rates.schema.json'
}

@test "a card of 256 KiB is refused and one byte less is not" {
  size=$(wc -c <"$CARD")
  printf '%*s' $((262144 - size)) '' >>"$CARD"
  cp "$CARD" "$VALIDATED"
  gate
  refused '262144 bytes'
  truncate -s 262143 "$CARD"
  cp "$CARD" "$VALIDATED"
  gate
  [ "$status" -eq 0 ]
}

@test "a head card that differs from the validated card is refused" {
  jq '.reads[0].price = "9.000"' "$VALIDATED" >"$CARD"
  gate
  refused "not the card the job validated"
}

@test "a missing argument, repository name, or file is a setup error" {
  run "$GATE" "$PR" "$CARD" "$VALIDATED"
  [ "$status" -eq 2 ]
  run "$GATE" "$PR" "$T/absent.json" "$VALIDATED" xurl-rs-rates
  [ "$status" -eq 2 ]
  run "$GATE" "$PR" "$CARD" "$T/absent.json" xurl-rs-rates
  [ "$status" -eq 2 ]
  echo 'not json' >"$PR"
  gate
  [ "$status" -eq 2 ]
  cp "$BATS_TEST_DIRNAME/fixtures/rates-pr.json" "$PR"
  unset GITHUB_REPOSITORY
  gate
  [ "$status" -eq 2 ]
}
