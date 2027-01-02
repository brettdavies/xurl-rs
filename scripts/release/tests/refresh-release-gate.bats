#!/usr/bin/env bats
#
# scripts/release/refresh-release-gate.sh against fixture JSON in the shapes the
# REST API answers. It checks the gate's logic, not GitHub's real merge or its
# ruleset bypass, which the trial's first dispatch checks.

bats_require_minimum_version 1.5.0

setup() {
  REPO_ROOT="$(cd "$BATS_TEST_DIRNAME/../../.." && pwd)"
  GATE="$REPO_ROOT/scripts/release/refresh-release-gate.sh"
  T="$BATS_TEST_TMPDIR"
  JQ="$(command -v jq || command -v jaq)"
  mkdir -p "$T/bin"
  if ! command -v jaq >/dev/null; then
    printf '#!/usr/bin/env bash\nexec "%s" "$@"\n' "$JQ" >"$T/bin/jaq"
    chmod +x "$T/bin/jaq"
  fi
  export PATH="$T/bin:$PATH"

  MAIN=aaaa000000000000000000000000000000000000
  HEAD=bbbb000000000000000000000000000000000000
  SKILL_VERSION_PATCH=$'@@ -6,3 +6,3 @@ metadata:\n   name: xurl-rs\n-  xr-version: "4.10.0"\n+  xr-version: "4.10.1"'

  release_pr open
  cat >"$T/files.json" <<'EOF'
[{"filename": "crates/xdk/vendor/x-api-openapi.json"}, {"filename": "crates/xdk/vendor/spec-metadata.json"},
 {"filename": "crates/xurl-cli/Cargo.toml"}, {"filename": "crates/xdk/Cargo.toml"}, {"filename": "Cargo.toml"},
 {"filename": "Cargo.lock"}, {"filename": "crates/xurl-cli/CHANGELOG.md"}, {"filename": "crates/xdk/CHANGELOG.md"}]
EOF
  refresh_pr 734 '"2026-12-09T14:22:03Z"' dev spec-refresh "feat(spec): refresh vendored X API spec to upstream 2.175"
  cat >"$T/refresh-files.json" <<'EOF'
[{"filename": "crates/xdk/vendor/x-api-openapi.json"}, {"filename": "crates/xdk/vendor/spec-metadata.json"},
 {"filename": "crates/xdk/vendor/README.md"}]
EOF
  cat >"$T/rules.json" <<'EOF'
[{"type": "deletion"},
 {"type": "pull_request", "parameters": {"required_approving_review_count": 1}},
 {"type": "required_status_checks", "parameters": {"strict_required_status_checks_policy": true,
   "required_status_checks": [{"context": "Tests (1/4)"}, {"context": "Release scripts"}, {"context": "Guard main docs"}]}}]
EOF
  checks success success
  echo '[{"context": "Guard main docs", "state": "success", "updated_at": "2026-12-12T00:00:00Z", "id": 1}]' >"$T/statuses.json"
  echo '{"behind_by": 0, "ahead_by": 1}' >"$T/compare.json"
  printf 'v4.10.0\nxdk-rs-v0.11.0\n' >"$T/tags.txt"
}

# release_pr STATE [MERGED_AT] [HEAD] [LABEL] [BODY_FIRST_LINE]
release_pr() {
  "$JQ" -n --arg state "$1" --argjson merged "${2:-null}" --arg head "${3:-release/v4.10.1-spec-refresh}" \
    --arg label "${4-spec-refresh-release}" --arg first "${5:-<!-- spec-refresh-release: #734 -->}" \
    --arg sha "$HEAD" --arg merge "${MERGE_SHA:-$MAIN}" '
    {number: 750, state: $state, merged_at: $merged, merge_commit_sha: $merge,
     base: {ref: "main", repo: {full_name: "o/app"}},
     head: {ref: $head, sha: $sha, repo: {full_name: ($ENV.HEAD_REPO // "o/app")}},
     labels: (if $label == "" then [] else [{name: $label}] end),
     body: ($first + "\r\n\r\n## Summary\r\n\r\nRelease of the refresh.")}' >"$T/pr.json"
}

# refresh_pr NUMBER MERGED_AT BASE HEAD TITLE
refresh_pr() {
  "$JQ" -n --argjson n "$1" --argjson merged "$2" --arg base "$3" --arg head "$4" --arg title "$5" '
    {number: $n, state: (if $merged == null then "open" else "closed" end), merged_at: $merged,
     base: {ref: $base, repo: {full_name: "o/app"}},
     head: {ref: $head, repo: {full_name: ($ENV.REFRESH_HEAD_REPO // "o/app")}}, title: $title}' >"$T/refresh.json"
}

# checks TESTS_CONCLUSION RELEASE_SCRIPTS_CONCLUSION: the check runs on the head.
checks() {
  "$JQ" -n --arg a "$1" --arg b "$2" '
    def run($id; $name; $c): {id: $id, name: $name, started_at: "2026-12-12T00:00:0\($id)Z",
      status: (if $c == "pending" then "in_progress" else "completed" end),
      conclusion: (if $c == "pending" then null else $c end)};
    {check_runs: [run(1; "Tests (1/4)"; $a), run(2; "Release scripts"; $b), run(3; "Lint"; "failure")]}' >"$T/checks.json"
}

decide() {
  run "$GATE" decide --ref "${REF:-refs/heads/main}" --pr "$T/pr.json" --files "$T/files.json" \
    --checks "$T/checks.json" --statuses "$T/statuses.json" --rules "$T/rules.json" --compare "$T/compare.json" \
    --refresh "$T/refresh.json" --refresh-files "$T/refresh-files.json" --mode "${MODE-full}" \
    --manual "${MANUAL:-false}" --main-head "$MAIN" --remote-tags "$T/tags.txt"
}

refused() {
  [ "$status" -eq 1 ]
  [[ "$output" == *"error[$1]: "* ]]
  [[ "$output" == *"next: "* ]]
  [[ "$output" == *"see: RELEASES.md#$1"* ]]
}

@test "an open, labeled, current release PR with green checks naming a merged refresh is merge" {
  decide
  [ "$status" -eq 0 ]
  [ "$output" = "$(printf 'decision=merge\nversion=4.10.1\ntag=v4.10.1\nrefresh=734\nhead_sha=%s' "$HEAD")" ]
}

@test "refresh prints the number the body's first line names" {
  run "$GATE" refresh --pr "$T/pr.json"
  [ "$status" -eq 0 ]
  [ "$output" = 734 ]
}

@test "in trial, a dispatch without manual refuses naming the setting and the command that finishes it" {
  MODE=trial decide
  refused trial-needs-manual
  [[ "$output" == *"SPEC_REFRESH_RELEASE is 'trial'"* ]]
  [[ "$output" == *"gh workflow run spec-refresh-release.yml --ref main -f pr=750 -f manual=true"* ]]
}

@test "with the variable unset, a manual dispatch is merge" {
  MODE="" MANUAL=true decide
  [ "$status" -eq 0 ]
  [[ "$output" == decision=merge* ]]
  MODE="" decide
  refused trial-needs-manual
  [[ "$output" == *"is 'unset'"* ]]
}

@test "a head that is not a release/v<version>-spec-refresh branch refuses naming it" {
  release_pr open null release/v4.10.1
  decide
  refused wrong-head
  [[ "$output" == *"comes from release/v4.10.1,"* ]]
}

@test "a release PR from a fork, whatever its branch is named, refuses with wrong-head" {
  HEAD_REPO=mallory/app release_pr open
  decide
  refused wrong-head
  [[ "$output" == *"head is in mallory/app, not o/app"* ]]
  "$JQ" '.head.repo = null' "$T/pr.json" >"$T/pr2.json" && mv "$T/pr2.json" "$T/pr.json"
  decide
  refused wrong-head
  [[ "$output" == *"a deleted repository"* ]]
}

@test "a refresh merged from a fork's spec-refresh branch refuses with refresh-not-merged" {
  REFRESH_HEAD_REPO=mallory/app refresh_pr 734 '"2026-12-09T14:22:03Z"' dev spec-refresh \
    "feat(spec): refresh vendored X API spec to upstream 2.175"
  decide
  refused refresh-not-merged
  [[ "$output" == *"head: mallory/app:spec-refresh"* ]]
}

@test "a PR to another base refuses" {
  "$JQ" '.base.ref = "dev"' "$T/pr.json" >"$T/pr2.json" && mv "$T/pr2.json" "$T/pr.json"
  decide
  refused wrong-base
}

@test "a PR without the label refuses" {
  release_pr open null release/v4.10.1-spec-refresh ""
  decide
  refused missing-label
}

@test "a required check pending or failed refuses naming the check" {
  checks pending success
  decide
  refused check-not-green
  [[ "$output" == *"Tests (1/4) (in_progress)"* ]]
  checks success failure
  decide
  refused check-not-green
  [[ "$output" == *"Release scripts (failure)"* ]]
  [[ "$output" != *"Lint"* ]]
}

@test "a required check with no run or status on the head refuses naming it" {
  echo '[]' >"$T/statuses.json"
  decide
  refused check-not-green
  [[ "$output" == *"no run on the head: Guard main docs"* ]]
}

@test "a skipped or neutral check counts as green, and the newest run of a name decides" {
  checks skipped neutral
  decide
  [ "$status" -eq 0 ]
  "$JQ" '.check_runs += [{id: 9, name: "Tests (1/4)", started_at: "2026-12-12T01:00:00Z", status: "completed", conclusion: "failure"}]' \
    "$T/checks.json" >"$T/c2.json" && mv "$T/c2.json" "$T/checks.json"
  decide
  refused check-not-green
}

@test "a head behind main refuses with head-behind-main" {
  echo '{"behind_by": 1, "ahead_by": 1}' >"$T/compare.json"
  decide
  refused head-behind-main
  [[ "$output" == *"1 commit(s) behind main"* ]]
}

@test "a run on any ref but main refuses naming the ref" {
  REF=refs/heads/dev decide
  refused wrong-ref
  [[ "$output" == *"ran on refs/heads/dev"* ]]
}

@test "a closed PR that never merged refuses" {
  release_pr closed
  decide
  refused pr-not-open
}

@test "a refresh that is open, or merged from another head, refuses with refresh-not-merged" {
  refresh_pr 734 null dev spec-refresh "feat(spec): refresh vendored X API spec to upstream 2.175"
  decide
  refused refresh-not-merged
  refresh_pr 734 '"2026-12-09T14:22:03Z"' dev feat/other "feat(spec): refresh vendored X API spec to upstream 2.175"
  decide
  refused refresh-not-merged
  refresh_pr 734 '"2026-12-09T14:22:03Z"' dev spec-refresh "feat: something else"
  decide
  refused refresh-not-merged
}

@test "a body that names no refresh, or another refresh than the one read, refuses" {
  release_pr open null release/v4.10.1-spec-refresh spec-refresh-release "## Summary"
  decide
  refused refresh-not-merged
  run "$GATE" refresh --pr "$T/pr.json"
  refused refresh-not-merged
  release_pr open null release/v4.10.1-spec-refresh spec-refresh-release "<!-- spec-refresh-release: #999 -->"
  decide
  refused refresh-not-merged
  [[ "$output" == *"names refresh #999, and the refresh read was #734"* ]]
}

@test "the refresh's files plus the version carriers and changelogs is merge" {
  decide
  [ "$status" -eq 0 ]
}

@test "every carrier release.env's VERSION_CARRIERS names, the skill's frontmatter among them, is merge" {
  # shellcheck source=/dev/null
  carriers=$(. "$REPO_ROOT/scripts/release/release.env" && printf '%s' "$VERSION_CARRIERS")
  [[ " $carriers " == *" crates/xurl-cli/skills/xurl-rs/SKILL.md "* ]]
  "$JQ" --arg c "$carriers" --arg patch "$SKILL_VERSION_PATCH" '
    . + ($c | split(" ") | map(select(length > 0) | {filename: .}
      | if .filename | endswith("/SKILL.md") then .patch = $patch else . end))' "$T/files.json" \
    >"$T/f2.json" && mv "$T/f2.json" "$T/files.json"
  decide
  [ "$status" -eq 0 ]
}

@test "a SKILL.md change beyond its xr-version line, or with no patch, refuses naming it" {
  cp "$T/files.json" "$T/base-files.json"
  "$JQ" --arg patch "$SKILL_VERSION_PATCH"$'\n''-Run `xr whoami` first.'$'\n''+Run `xr post` first.' \
    '. + [{filename: "crates/xurl-cli/skills/xurl-rs/SKILL.md", patch: $patch}]' "$T/base-files.json" >"$T/files.json"
  decide
  refused unexpected-files
  [[ "$output" == *"crates/xurl-cli/skills/xurl-rs/SKILL.md"* ]]
  "$JQ" '. + [{filename: "crates/xurl-cli/skills/xurl-rs/SKILL.md"}]' "$T/base-files.json" >"$T/files.json"
  decide
  refused unexpected-files
}

@test "a rename into a carrier refuses naming the file it renamed" {
  "$JQ" '. + [{filename: "crates/xurl-cli/Cargo.toml", previous_filename: "crates/xurl-cli/src/main.rs"}]' \
    "$T/files.json" >"$T/f2.json" && mv "$T/f2.json" "$T/files.json"
  decide
  refused unexpected-files
  [[ "$output" == *"crates/xurl-cli/src/main.rs"* ]]
}

@test "a nested Cargo.toml, or a carrier the release adds, refuses naming it" {
  "$JQ" '. + [{filename: "crates/xdk-consumer-check/Cargo.toml", status: "modified"},
    {filename: "package.json", status: "added"}]' "$T/files.json" >"$T/f2.json" && mv "$T/f2.json" "$T/files.json"
  decide
  refused unexpected-files
  [[ "$output" == *"crates/xdk-consumer-check/Cargo.toml package.json"* ]]
}

@test "a release.env without VERSION_CARRIERS is a usage error, and its other names leave the gate's alone" {
  mkdir -p "$T/g"
  cp "$GATE" "$T/g/refresh-release-gate.sh"
  GATE="$T/g/refresh-release-gate.sh"
  echo 'RELEASE_MANIFEST="crates/xurl-cli/Cargo.toml"' >"$T/g/release.env"
  decide
  [ "$status" -eq 2 ]
  [[ "$output" == *"release.env: VERSION_CARRIERS is not set"* ]]
  printf '%s\n' 'VERSION_CARRIERS="Cargo.toml"' "HEAD_RE='.*'" >"$T/g/release.env"
  release_pr open null feature/elsewhere
  decide
  refused wrong-head
}

@test "a source file the refresh did not touch refuses naming it" {
  "$JQ" '. + [{filename: "crates/xurl-cli/src/main.rs"}, {filename: ".github/workflows/ci.yml"}]' "$T/files.json" \
    >"$T/f2.json" && mv "$T/f2.json" "$T/files.json"
  decide
  refused unexpected-files
  [[ "$output" == *".github/workflows/ci.yml crates/xurl-cli/src/main.rs"* ]]
}

@test "a merged PR whose merge commit is main's head, with no tag on the remote, is tag-only" {
  release_pr closed '"2026-12-12T02:00:00Z"'
  checks failure failure
  decide
  [ "$status" -eq 0 ]
  [[ "$output" == decision=tag-only* ]]
  [[ "$output" == *"tag=v4.10.1"* ]]
}

@test "a merged PR after main moved refuses with main-moved; with its tag present, already-tagged" {
  MERGE_SHA=cccc000000000000000000000000000000000000 release_pr closed '"2026-12-12T02:00:00Z"'
  decide
  refused main-moved
  release_pr closed '"2026-12-12T02:00:00Z"'
  echo v4.10.1 >>"$T/tags.txt"
  decide
  refused already-tagged
}

@test "the trial setting holds a tag-only dispatch too" {
  release_pr closed '"2026-12-12T02:00:00Z"'
  MODE=trial decide
  refused trial-needs-manual
}

@test "every refusal code has its heading in RELEASES.md" {
  local code
  for code in $(grep -o 'refuse [a-z-]*' "$GATE" | awk '{print $2}' | sort -u); do
    grep -qx "#### \`$code\`" "$REPO_ROOT/RELEASES.md" || {
      echo "no heading for $code" >&2
      return 1
    }
  done
}

@test "a missing or non-JSON input is a usage error" {
  echo 'not json' >"$T/rules.json"
  decide
  [ "$status" -eq 2 ]
  [[ "$output" == *"--rules: not JSON"* ]]
}
