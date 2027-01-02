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
[{"filename": "crates/xdk/vendor/x-api-openapi.json", "status": "modified", "sha": "5bec"},
 {"filename": "crates/xdk/vendor/spec-metadata.json", "status": "modified", "sha": "3e7a", "patch": "@@ -1 +1 @@\n-a\n+b"},
 {"filename": "crates/xurl-cli/Cargo.toml", "status": "modified", "sha": "c1",
  "patch": "@@ -3 +3 @@\n name = \"xurl-rs\"\n-version = \"4.10.0\"\n+version = \"4.10.1\""},
 {"filename": "crates/xdk/Cargo.toml", "status": "modified", "sha": "c2",
  "patch": "@@ -3 +3 @@\n-version = \"0.11.0\"\n+version = \"0.11.1\""},
 {"filename": "Cargo.toml", "status": "modified", "sha": "c3",
  "patch": "@@ -9 +9 @@\n-xdk-rs = { version = \"0.11.0\", path = \"crates/xdk\" }\n+xdk-rs = { version = \"0.11.1\", path = \"crates/xdk\" }"},
 {"filename": "Cargo.lock", "status": "modified", "sha": "c4",
  "patch": "@@ -7 +7 @@\n-version = \"0.11.0\"\n+version = \"0.11.1\"\n@@ -20 +20 @@\n-version = \"4.10.0\"\n+version = \"4.10.1\""},
 {"filename": "crates/xurl-cli/CHANGELOG.md", "status": "modified", "sha": "c5", "patch": "@@ -1 +1,2 @@\n+## [4.10.1]"},
 {"filename": "crates/xdk/CHANGELOG.md", "status": "modified", "sha": "c6", "patch": "@@ -1 +1,2 @@\n+## [0.11.1]"}]
EOF
  refresh_pr 734 '"2026-12-09T14:22:03Z"' dev spec-refresh "feat(spec): refresh vendored X API spec to upstream 2.175"
  cat >"$T/refresh-files.json" <<'EOF'
[{"filename": "crates/xdk/vendor/x-api-openapi.json", "status": "modified", "sha": "5bec"},
 {"filename": "crates/xdk/vendor/spec-metadata.json", "status": "modified", "sha": "3e7a", "patch": "@@ -1 +1 @@\n-a\n+b"},
 {"filename": "crates/xdk/vendor/README.md", "status": "modified", "sha": "4ead", "patch": "@@ -1 +1 @@\n-c\n+d"}]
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
  echo '[]' >"$T/holds.json"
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

# add_files FILE ENTRIES: append the JSON array ENTRIES to the file list FILE.
add_files() {
  "$JQ" --argjson add "$2" '. + $add' "$1" >"$1.new" && mv "$1.new" "$1"
}

# patch_of FILE PATCH: replace the patch the release's file list gives FILE.
patch_of() {
  "$JQ" --arg f "$1" --arg patch "$2" 'map(if .filename == $f then .patch = $patch else . end)' "$T/files.json" \
    >"$T/f2.json" && mv "$T/f2.json" "$T/files.json"
}

# The PR counts the files listed, unless CHANGED_FILES says otherwise.
decide() {
  "$JQ" --argjson n "${CHANGED_FILES:-$("$JQ" length "$T/files.json")}" '.changed_files = $n' "$T/pr.json" \
    >"$T/pr2.json" && mv "$T/pr2.json" "$T/pr.json"
  # The API names the head in each entry, and the parent commit in a removed file's.
  "$JQ" --arg sha "$HEAD" 'map(.contents_url = (.contents_url
    // "https://api.github.com/repos/o/app/contents/f?ref=\(if .status == "removed" then "parent" else $sha end)"))' \
    "$T/files.json" >"$T/f3.json" && mv "$T/f3.json" "$T/files.json"
  run "$GATE" decide --ref "${REF:-refs/heads/main}" --pr "$T/pr.json" --files "$T/files.json" \
    --checks "$T/checks.json" --statuses "$T/statuses.json" --rules "$T/rules.json" --compare "$T/compare.json" \
    --refresh "$T/refresh.json" --refresh-files "$T/refresh-files.json" --holds "$T/holds.json" --mode "${MODE-full}" \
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
    map(.filename) as $listed
    | . + ($c | split(" ") | map(select(length > 0) | select(. as $f | any($listed[]; . == $f) | not)
      | {filename: ., status: "modified", patch: (if endswith("/SKILL.md") then $patch
          else "@@ -1 +1 @@\n-version = \"4.10.0\"\n+version = \"4.10.1\"" end)}))' "$T/files.json" \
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
  printf '%s\n' 'RELEASE_MANIFEST="Cargo.toml"' 'VERSION_CARRIERS="Cargo.toml"' "HEAD_RE='.*'" >"$T/g/release.env"
  release_pr open null feature/elsewhere
  decide
  refused wrong-head
}

@test "a source file the refresh did not touch refuses naming it" {
  "$JQ" '. + [{filename: "crates/xurl-cli/src/main.rs"}, {filename: "AGENTS.md"}]' "$T/files.json" \
    >"$T/f2.json" && mv "$T/f2.json" "$T/files.json"
  decide
  refused unexpected-files
  [[ "$output" == *"AGENTS.md crates/xurl-cli/src/main.rs"* ]]
}

@test "a refresh's file the release changes another way refuses naming it" {
  add_files "$T/refresh-files.json" '[{"filename": "crates/xdk/src/api/shortcuts.rs", "status": "modified", "sha": "aa",
    "patch": "@@ -10 +10 @@\n-old\n+new"}]'
  add_files "$T/files.json" '[{"filename": "crates/xdk/src/api/shortcuts.rs", "status": "modified", "sha": "bb",
    "patch": "@@ -10 +10,2 @@\n-old\n+new\n+extra"}]'
  decide
  refused unexpected-files
  [[ "$output" == *"crates/xdk/src/api/shortcuts.rs"* ]]
}

@test "a refresh's change passes at another line number, or on the same blob with no patch" {
  add_files "$T/refresh-files.json" '[{"filename": "crates/xdk/src/api/shortcuts.rs", "status": "modified", "sha": "aa",
    "patch": "@@ -10 +10 @@ fn a\n ctx\n-old\n+new"}]'
  add_files "$T/files.json" '[{"filename": "crates/xdk/src/api/shortcuts.rs", "status": "modified", "sha": "bb",
    "patch": "@@ -7 +7 @@ fn b\n ctx\n-old\n+new"}]'
  decide
  [ "$status" -eq 0 ]
  # The spec's diff is often past the size the API gives a patch for.
  "$JQ" 'map(if .filename | endswith("openapi.json") then .sha = "0ther" else . end)' "$T/files.json" >"$T/f2.json" \
    && mv "$T/f2.json" "$T/files.json"
  decide
  refused unexpected-files
  [[ "$output" == *"crates/xdk/vendor/x-api-openapi.json"* ]]
}

@test "a refresh's changed lines between other lines refuse, since they can do something else there" {
  add_files "$T/refresh-files.json" '[{"filename": "crates/xdk/src/api/shortcuts.rs", "status": "modified", "sha": "aa",
    "patch": "@@ -10 +10,2 @@\n fn preview() {\n+    return Ok(());"}]'
  add_files "$T/files.json" '[{"filename": "crates/xdk/src/api/shortcuts.rs", "status": "modified", "sha": "bb",
    "patch": "@@ -90 +90,2 @@\n fn confirm() {\n+    return Ok(());"}]'
  decide
  refused unexpected-files
  [[ "$output" == *"crates/xdk/src/api/shortcuts.rs"* ]]
}

@test "a file list read from another commit than the head refuses; a removed file names its parent" {
  add_files "$T/refresh-files.json" '[{"filename": "crates/xdk/src/old.rs", "status": "removed", "sha": "aa"}]'
  add_files "$T/files.json" '[{"filename": "crates/xdk/src/old.rs", "status": "removed", "sha": "aa"}]'
  decide
  [ "$status" -eq 0 ]
  "$JQ" '.[0].contents_url = "https://api.github.com/repos/o/app/contents/f?ref=cccc"' "$T/files.json" >"$T/f2.json" \
    && mv "$T/f2.json" "$T/files.json"
  decide
  refused unexpected-files
  [[ "$output" == *"bbbb00000000"* ]]
}

@test "a completion script the release regenerates passes; any other file beside them refuses" {
  add_files "$T/files.json" '[{"filename": "completions/xr.bash", "status": "modified", "sha": "aa"}]'
  decide
  [ "$status" -eq 0 ]
  add_files "$T/files.json" '[{"filename": "completions/_extra.sh", "status": "added", "sha": "bb"}]'
  decide
  refused unexpected-files
  [[ "$output" == *"completions/_extra.sh"* && "$output" != *"completions/xr.bash"* ]]
}

@test "a version line that carries anything but a version refuses" {
  cp "$T/files.json" "$T/base-files.json"
  add_files "$T/files.json" '[{"filename": "crates/xurl-cli/skills/xurl-rs/SKILL.md", "status": "modified", "sha": "aa",
    "patch": "@@ -6 +6 @@\n-  xr-version: \"4.10.0\"\n+  xr-version: \"run this first\""}]'
  decide
  refused unexpected-files
  cp "$T/base-files.json" "$T/files.json"
  patch_of Cargo.toml $'@@ -9 +9 @@\n-xdk-rs = { version = "0.11.0", path = "crates/xdk" }\n+xdk-rs = { version = ">=0", path = "crates/xdk" }'
  decide
  refused unexpected-files
  [[ "$output" == *"Cargo.toml"* ]]
}

@test "a file the release removes, or a changelog whose mode it changes, refuses" {
  cp "$T/files.json" "$T/base-files.json"
  "$JQ" '.[1].status = "removed"' "$T/base-files.json" >"$T/files.json"
  decide
  refused unexpected-files
  [[ "$output" == *"crates/xdk/vendor/spec-metadata.json"* ]]
  "$JQ" 'map(if .filename == "crates/xdk/CHANGELOG.md" then .status = "changed" | del(.patch) else . end)' \
    "$T/base-files.json" >"$T/files.json"
  decide
  refused unexpected-files
  [[ "$output" == *"crates/xdk/CHANGELOG.md"* ]]
}

@test "a manifest or lockfile change beyond its version lines refuses, unless the refresh made it" {
  local dep=$'@@ -3 +3 @@\n-version = "0.11.0"\n+version = "0.11.1"\n@@ -30 +30,2 @@\n+evil = "1"'
  patch_of crates/xdk/Cargo.toml "$dep"
  decide
  refused unexpected-files
  [[ "$output" == *"crates/xdk/Cargo.toml"* ]]
  add_files "$T/refresh-files.json" '[{"filename": "crates/xdk/Cargo.toml", "status": "modified", "sha": "aa",
    "patch": "@@ -30 +30,2 @@\n+evil = \"1\""}]'
  decide
  [ "$status" -eq 0 ]
  patch_of Cargo.lock $'@@ -7 +7 @@\n-version = "1.0.0"\n-checksum = "aa"\n+version = "0.9.0"\n+checksum = "bb"'
  decide
  refused unexpected-files
  [[ "$output" == *"Cargo.lock"* ]]
}

@test "a workflow, a script, a cargo config, or the toolchain refuses even when the refresh changed it" {
  local path
  for path in .github/workflows/release.yml scripts/release/tag-release.sh .cargo/config.toml rust-toolchain.toml; do
    cp "$T/files.json" "$T/keep-files.json"
    cp "$T/refresh-files.json" "$T/keep-refresh.json"
    add_files "$T/files.json" "[{\"filename\": \"$path\", \"status\": \"modified\", \"sha\": \"aa\"}]"
    add_files "$T/refresh-files.json" "[{\"filename\": \"$path\", \"status\": \"modified\", \"sha\": \"aa\"}]"
    decide
    refused unexpected-files
    [[ "$output" == *"$path"* ]]
    mv "$T/keep-files.json" "$T/files.json"
    mv "$T/keep-refresh.json" "$T/refresh-files.json"
  done
}

@test "an empty or cut-off file list refuses with both counts" {
  CHANGED_FILES=9 decide
  refused unexpected-files
  [[ "$output" == *"lists 8 of PR #750's 9 changed files"* ]]
  echo '[]' >"$T/files.json"
  decide
  refused unexpected-files
}

@test "a manifest that does not move to the branch's version refuses naming both" {
  patch_of crates/xurl-cli/Cargo.toml $'@@ -3 +3 @@\n-version = "4.10.0"\n+version = "4.11.0"'
  decide
  refused wrong-head
  [[ "$output" == *"crates/xurl-cli/Cargo.toml"* ]]
  [[ "$output" == *"4.10.1"* ]]
}

@test "an open needs-brett issue or PR refuses naming it, in every mode and on the tag-only path" {
  echo '[{"number": 9, "html_url": "https://github.com/o/app/issues/9"}]' >"$T/holds.json"
  decide
  refused needs-brett
  [[ "$output" == *"https://github.com/o/app/issues/9"* ]]
  MODE=trial MANUAL=true decide
  refused needs-brett
  release_pr closed '"2026-12-12T02:00:00Z"'
  decide
  refused needs-brett
}

@test "a ruleset that requires no checks refuses" {
  echo '[{"type": "deletion"}]' >"$T/rules.json"
  checks failure failure
  decide
  refused check-not-green
  [[ "$output" == *"requires no checks"* ]]
}

@test "a check the ruleset pins to an app counts only from that app" {
  "$JQ" -n '[{type: "required_status_checks", parameters: {required_status_checks:
    [{context: "Tests (1/4)", integration_id: 15368}]}}]' >"$T/rules.json"
  "$JQ" -n 'def run($id; $app; $c): {id: $id, name: "Tests (1/4)", app: {id: $app}, status: "completed",
      started_at: "2026-12-12T00:00:0\($id)Z", conclusion: $c};
    {check_runs: [run(1; 15368; "failure"), run(2; 99; "success")]}' >"$T/checks.json"
  decide
  refused check-not-green
  [[ "$output" == *"Tests (1/4) (failure)"* ]]
  "$JQ" '.check_runs |= map(select(.app.id == 99))' "$T/checks.json" >"$T/c2.json" && mv "$T/c2.json" "$T/checks.json"
  decide
  refused check-not-green
  [[ "$output" == *"no run on the head: Tests (1/4)"* ]]
}

@test "a merged PR whose merge commit is main's head, with no tag on the remote, is tag-only" {
  release_pr closed '"2026-12-12T02:00:00Z"'
  decide
  [ "$status" -eq 0 ]
  [[ "$output" == decision=tag-only* ]]
  [[ "$output" == *"tag=v4.10.1"* ]]
}

@test "a merged PR whose required checks are not green is not tagged" {
  release_pr closed '"2026-12-12T02:00:00Z"'
  checks failure success
  decide
  refused check-not-green
  [[ "$output" == *"Tests (1/4) (failure)"* ]]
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
