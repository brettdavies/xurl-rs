#!/usr/bin/env bats
#
# scripts/release/spec-refresh-hold.sh against a `gh` stub that answers REST paths
# from fixture JSON, on a fixed clock. It checks the hold's rules, not GitHub's
# real comment or label data.

bats_require_minimum_version 1.5.0

setup() {
  REPO_ROOT="$(cd "$BATS_TEST_DIRNAME/../../.." && pwd)"
  HOLD="$REPO_ROOT/scripts/release/spec-refresh-hold.sh"
  T="$BATS_TEST_TMPDIR"
  JQ="$(command -v jq || command -v jaq)"
  mkdir -p "$T/bin" "$T/api"

  # Answers `gh api [--paginate] <path> [--jq F]` from $T/api/<path with / ? & = as _>.json.
  cat >"$T/bin/gh" <<EOF
#!/usr/bin/env bash
[ "\$1" = api ] || { echo "gh stub: unhandled \$*" >&2; exit 1; }
shift
path="" filter="."
while [ \$# -gt 0 ]; do
  case "\$1" in
    --jq) filter="\$2"; shift 2 ;;
    --paginate) shift ;;
    *) path="\$1"; shift ;;
  esac
done
key=\$(printf '%s' "\$path" | tr '/?&=:' '_____')
[ -f "$T/api/\$key.json" ] || { echo "gh: Not Found (HTTP 404) \$path" >&2; exit 1; }
"$JQ" -r "\$filter" "$T/api/\$key.json"
EOF
  if ! command -v jaq >/dev/null; then
    printf '#!/usr/bin/env bash\nexec "%s" "$@"\n' "$JQ" >"$T/bin/jaq"
  fi
  chmod +x "$T"/bin/*
  export PATH="$T/bin:$PATH"

  NOW="2026-12-12T12:00:00Z"
  api "repos/o/app/issues?state=open&labels=spec-refresh:needs-brett&per_page=100" <<<'[]'
  api "repos/o/app/pulls?state=open&base=main&per_page=100" <<<'[]'
  api "repos/o/app/pulls?state=open&base=dev&per_page=100" <<'EOF'
[{"number": 700, "title": "feat: unrelated", "head": {"ref": "feat/x", "sha": "f00", "repo": {"full_name": "o/app"}}, "labels": []},
 {"number": 734, "title": "feat(spec): refresh vendored X API spec to upstream 2.175", "head": {"ref": "spec-refresh", "sha": "abc", "repo": {"full_name": "o/app"}}, "labels": []}]
EOF
  commit_at "2026-12-12T11:00:00Z"
  comments
  api "repos/o/app/issues?state=closed&labels=spec-refresh:needs-brett&sort=updated&direction=desc&per_page=20" <<<'[]'
  api "repos/o/app/issues/734/events?per_page=100" <<<'[]'
  api "repos/o/app/pulls?state=closed&base=main&sort=updated&direction=desc&per_page=20" <<<'[]'
}

api() {
  local key
  key=$(printf '%s' "$1" | tr '/?&=:' '_____')
  cat >"$T/api/$key.json"
}

commit_at() {
  api "repos/o/app/commits/abc" <<<"{\"commit\": {\"committer\": {\"date\": \"$1\"}}}"
}

# comments [LOGIN|KIND|HOURS_AGO]...: the refresh PR's comments, each posted HOURS_AGO
# before $NOW by LOGIN, opening with the marker KIND names (claim, progress:<phase>,
# stop:<reason>) or with plain text (text).
comments() {
  local spec login kind hours body id=1 out="["
  for spec in "$@"; do
    IFS='|' read -r login kind hours <<<"$spec"
    case "$kind" in
      claim) body='<!-- spec-refresh:claim -->\nClaimed by run https://claude.ai/code/session_1' ;;
      progress:*) body="<!-- spec-refresh:progress ${kind#progress:} -->\nDone." ;;
      stop:*) body="<!-- spec-refresh:stop ${kind#stop:} -->\nStopped." ;;
      text) body='I will take this <!-- spec-refresh:claim -->' ;;
    esac
    [ "$id" -eq 1 ] || out="$out,"
    out="$out$("$JQ" -n -c --arg login "$login" --arg body "$body" --argjson id "$id" --arg now "$NOW" --argjson h "$hours" '
      {id: $id, user: {login: $login}, body: ($body | gsub("\\\\n"; "\n")), html_url: "https://github.com/o/app/pull/734#issuecomment-\($id)",
       created_at: (($now | fromdateiso8601) - ($h * 3600) | todate)}')"
    id=$((id + 1))
  done
  api "repos/o/app/issues/734/comments?per_page=100" <<<"$out]"
}

hold() {
  run "$HOLD" --repo o/app --login brett --now "$NOW" --mode "${MODE-}" --trigger-id "${TRIGGER-}" "$@"
}

field() {
  printf '%s\n' "$output" | awk -F= -v k="$1" '$1 == k { sub(/^[^=]*=/, ""); print; exit }'
}

@test "a progress comment from the owner three hours old holds; five hours old is abandoned" {
  comments "brett|claim|4" "brett|progress:reconciled|3"
  hold
  [ "$status" -eq 0 ]
  [ "$(field state)" = held ]
  [ "$(field pr)" = 734 ]
  [[ "$(field claim)" == "1 "*"#issuecomment-1" ]]
  comments "brett|claim|6" "brett|progress:reconciled|5"
  hold
  [ "$(field state)" = abandoned ]
}

@test "a marked claim from another account, and an unmarked comment from the owner, change nothing" {
  comments "mallory|claim|1" "brett|text|1"
  hold
  [ "$(field state)" = free ]
  [ "$(field claim)" = "" ]
  [ "$(field activity)" = "" ]
}

@test "of two claims since the hold last ended, the earlier wins" {
  comments "brett|claim|2" "brett|claim|1"
  hold
  [ "$(field state)" = held ]
  [[ "$(field claim)" == "1 "* ]]
}

@test "a claim after an abandoned hold starts a new one, and wins over a later claim" {
  comments "brett|claim|10" "brett|claim|3" "brett|claim|2"
  hold
  [ "$(field state)" = held ]
  [[ "$(field claim)" == "2 "* ]]
}

@test "a stop, or a released or handed-off progress, ends the hold" {
  comments "brett|claim|2" "brett|stop:cherry-pick-conflict|1"
  hold
  [ "$(field state)" = free ]
  comments "brett|claim|2" "brett|progress:released|1"
  hold
  [ "$(field state)" = free ]
  comments "brett|claim|2" "brett|progress:handed-off|1"
  hold
  [ "$(field state)" = free ]
}

@test "an open issue labeled spec-refresh:needs-brett is needs-brett, and --alarm exits 0" {
  api "repos/o/app/issues?state=open&labels=spec-refresh:needs-brett&per_page=100" \
    <<<'[{"html_url": "https://github.com/o/app/issues/9"}]'
  commit_at "2026-12-11T00:00:00Z"
  TRIGGER=trig hold --alarm
  [ "$status" -eq 0 ]
  [ "$(field state)" = needs-brett ]
  [ "$(field needs_brett)" = "https://github.com/o/app/issues/9" ]
}

@test "commit and marked activity both nine hours old, with the trigger set, is a stall" {
  comments "brett|claim|10" "brett|progress:reconciled|9"
  commit_at "2026-12-12T03:00:00Z"
  TRIGGER=trig hold --alarm
  [ "$status" -eq 1 ]
  [ "$(field state)" = stalled ]
  [[ "$output" == *"::error title=spec-refresh-stalled::Refresh PR #734 has had no commit or spec-refresh run since "* ]]
  [[ "$output" == *"newest commit 2026-12-12T03:00:00Z"* ]]
}

@test "a PR nine hours old that no run ever claimed is a stall" {
  commit_at "2026-12-12T03:00:00Z"
  TRIGGER=trig hold --alarm
  [ "$status" -eq 1 ]
  [[ "$output" == *"since the PR opened"* ]]
}

@test "a hold that ended within eight hours is no stall, however old the stop and the commit" {
  comments "brett|claim|12" "brett|stop:decision-needed|11"
  commit_at "2026-12-12T01:00:00Z"
  api "repos/o/app/issues?state=closed&labels=spec-refresh:needs-brett&sort=updated&direction=desc&per_page=20" \
    <<<'[{"closed_at": "2026-12-12T11:00:00Z"}, {"closed_at": "2026-11-01T00:00:00Z"}]'
  TRIGGER=trig hold --alarm
  [ "$status" -eq 0 ]
  [ "$(field state)" = free ]
  api "repos/o/app/issues?state=closed&labels=spec-refresh:needs-brett&sort=updated&direction=desc&per_page=20" \
    <<<'[{"closed_at": "2026-12-12T02:00:00Z"}]'
  TRIGGER=trig hold --alarm
  [ "$status" -eq 1 ]
}

@test "the needs-brett label taken off the refresh PR, or a refresh release PR closed, starts the quiet period" {
  comments "brett|claim|12" "brett|stop:decision-needed|11"
  commit_at "2026-12-12T01:00:00Z"
  api "repos/o/app/issues/734/events?per_page=100" \
    <<<'[{"event": "unlabeled", "label": {"name": "spec-refresh:needs-brett"}, "created_at": "2026-12-12T10:30:00Z"},
         {"event": "unlabeled", "label": {"name": "other"}, "created_at": "2026-12-12T11:59:00Z"}]'
  TRIGGER=trig hold --alarm
  [ "$status" -eq 0 ]
  api "repos/o/app/issues/734/events?per_page=100" <<<'[]'
  api "repos/o/app/pulls?state=closed&base=main&sort=updated&direction=desc&per_page=20" \
    <<<'[{"head": {"ref": "release/v4.9.3-spec-refresh", "repo": {"full_name": "o/app"}}, "closed_at": "2026-12-12T09:00:00Z"},
         {"head": {"ref": "release/v4.9.2", "repo": {"full_name": "o/app"}}, "closed_at": "2026-12-12T11:00:00Z"}]'
  TRIGGER=trig hold --alarm
  [ "$status" -eq 0 ]
}

@test "a refresh-titled PR from a fork is not the refresh PR" {
  api "repos/o/app/pulls?state=open&base=dev&per_page=100" \
    <<<'[{"number": 690, "title": "feat(spec): refresh vendored X API spec", "head": {"ref": "spec-refresh", "sha": "bad", "repo": {"full_name": "mallory/app"}}, "labels": []},
         {"number": 734, "title": "feat(spec): refresh vendored X API spec to upstream 2.175", "head": {"ref": "spec-refresh", "sha": "abc", "repo": {"full_name": "o/app"}}, "labels": []}]'
  hold
  [ "$(field pr)" = 734 ]
  api "repos/o/app/pulls?state=open&base=dev&per_page=100" \
    <<<'[{"number": 690, "title": "feat(spec): refresh vendored X API spec", "head": {"ref": "spec-refresh", "sha": "bad", "repo": {"full_name": "mallory/app"}}, "labels": []}]'
  hold
  [ "$(field state)" = free ]
  [ "$(field pr)" = "" ]
}

@test "a spec-refresh release PR from a fork does not stand in for a trial release waiting on its owner" {
  comments "brett|claim|10"
  commit_at "2026-12-12T03:00:00Z"
  api "repos/o/app/pulls?state=open&base=main&per_page=100" \
    <<<'[{"number": 751, "head": {"ref": "release/v4.9.3-spec-refresh", "repo": {"full_name": "mallory/app"}}}]'
  MODE="" TRIGGER=trig hold --alarm
  [ "$status" -eq 1 ]
}

@test "a commit two hours old, or the trigger variable unset, is no stall" {
  comments "brett|claim|10" "brett|progress:reconciled|9"
  commit_at "2026-12-12T10:00:00Z"
  TRIGGER=trig hold --alarm
  [ "$status" -eq 0 ]
  [ "$(field state)" = abandoned ]
  commit_at "2026-12-12T03:00:00Z"
  TRIGGER="" hold --alarm
  [ "$status" -eq 0 ]
}

@test "an open spec-refresh release PR waits on its owner in trial, and is a stall in full" {
  comments "brett|claim|10" "brett|progress:release-pr|9"
  commit_at "2026-12-12T03:00:00Z"
  api "repos/o/app/pulls?state=open&base=main&per_page=100" \
    <<<'[{"number": 750, "head": {"ref": "release/v4.9.3-spec-refresh", "repo": {"full_name": "o/app"}}}]'
  MODE="" TRIGGER=trig hold --alarm
  [ "$status" -eq 0 ]
  MODE=full TRIGGER=trig hold --alarm
  [ "$status" -eq 1 ]
}

@test "with no open refresh PR the hold is free, and --alarm exits 0" {
  api "repos/o/app/pulls?state=open&base=dev&per_page=100" <<<'[{"number": 700, "title": "feat: unrelated", "head": {"ref": "x", "sha": "f00"}}]'
  TRIGGER=trig hold --alarm
  [ "$status" -eq 0 ]
  [ "$(field state)" = free ]
  [ "$(field pr)" = "" ]
}

@test "--pr reads the named PR's hold, as for a merged refresh whose release is pending" {
  api "repos/o/app/pulls/734" <<<'{"number": 734, "state": "closed", "head": {"ref": "spec-refresh", "sha": "abc"}}'
  api "repos/o/app/pulls?state=open&base=dev&per_page=100" <<<'[]'
  comments "brett|claim|3" "brett|progress:merged|2"
  hold --pr 734
  [ "$(field state)" = held ]
  [ "$(field pr)" = 734 ]
}

@test "the mode and trigger are read from the repository's variables when not given" {
  comments "brett|claim|10"
  commit_at "2026-12-12T03:00:00Z"
  api "repos/o/app/actions/variables/CLAUDE_SPEC_REFRESH_TRIGGER_ID" <<<'{"value": "trig"}'
  run "$HOLD" --repo o/app --login brett --now "$NOW" --alarm
  [ "$status" -eq 1 ]
  rm "$T/api/repos_o_app_actions_variables_CLAUDE_SPEC_REFRESH_TRIGGER_ID.json"
  run "$HOLD" --repo o/app --login brett --now "$NOW" --alarm
  [ "$status" -eq 0 ]
}

@test "comments past the size of one argument are read" {
  # Linux caps one argument at 128 KiB, and anyone can comment on the PR.
  "$JQ" -n '[range(3) | {id: ., user: {login: "mallory"}, created_at: "2026-12-12T09:00:00Z", html_url: "u",
      body: ("x" * 65000)}]
    + [{id: 9, user: {login: "owner"}, created_at: "2026-12-12T11:00:00Z", html_url: "c",
      body: "<!-- spec-refresh:claim -->"}]' \
    | api "repos/o/app/issues/734/comments?per_page=100"
  run "$HOLD" --login owner --repo o/app --now "$NOW"
  [ "$status" -eq 0 ]
  [[ "$output" == *"state=held"* ]]
}

@test "a refresh PR from another branch belongs to a person, and is no stall" {
  commit_at "2026-12-12T03:00:00Z"
  api "repos/o/app/pulls?state=open&base=dev&per_page=100" <<'EOF'
[{"number": 734, "title": "feat(spec): refresh vendored X API spec", "head": {"ref": "feat/spec-by-hand", "sha": "abc", "repo": {"full_name": "o/app"}}, "labels": []}]
EOF
  run "$HOLD" --login owner --repo o/app --now "$NOW" --alarm --mode full --trigger-id trig_1
  [ "$status" -eq 0 ]
  [[ "$output" != *"state=stalled"* ]]
}

@test "a fork's closed release-named PR does not start the quiet period" {
  commit_at "2026-12-12T03:00:00Z"
  api "repos/o/app/pulls?state=closed&base=main&sort=updated&direction=desc&per_page=20" <<'EOF'
[{"number": 800, "closed_at": "2026-12-12T11:00:00Z", "head": {"ref": "release/v4.10.1-spec-refresh", "repo": {"full_name": "mallory/app"}}},
 {"number": 801, "closed_at": "2026-12-12T11:00:00Z", "head": {"ref": "release/v4.10.2-spec-refresh", "repo": null}}]
EOF
  run "$HOLD" --login owner --repo o/app --now "$NOW" --alarm --mode full --trigger-id trig_1
  [ "$status" -eq 1 ]
  [[ "$output" == *"state=stalled"* ]]
}

@test "a variable that is not set reads as unset, though gh prints the 404 body on stdout" {
  commit_at "2026-12-12T03:00:00Z"
  cat >"$T/bin/gh404" <<EOF
#!/usr/bin/env bash
case "\$*" in
  *actions/variables/*) echo '{"message":"Not Found","status":"404"}'; echo "gh: Not Found (HTTP 404)" >&2; exit 1 ;;
esac
exec "$T/bin/gh-real" "\$@"
EOF
  cp "$T/bin/gh" "$T/bin/gh-real"
  cp "$T/bin/gh404" "$T/bin/gh"
  chmod +x "$T"/bin/*
  run "$HOLD" --login owner --repo o/app --now "$NOW" --alarm
  [ "$status" -eq 0 ]
  [[ "$output" != *"state=stalled"* ]]
}

@test "a GitHub read that fails exits 2 naming it" {
  rm "$T/api/repos_o_app_commits_abc.json"
  hold
  [ "$status" -eq 2 ]
  [[ "$output" == *"GitHub read failed: gh api repos/o/app/commits/abc"* ]]
}

@test "--login is required" {
  run "$HOLD" --repo o/app
  [ "$status" -eq 2 ]
}
