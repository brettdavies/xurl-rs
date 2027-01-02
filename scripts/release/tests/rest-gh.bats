#!/usr/bin/env bats
#
# scripts/release/rest-gh.sh, reached through its scripts/release/rest-gh/gh
# front, against a stub `gh` that stands in for the real CLI. The stub logs every
# call and answers `gh api` from fixture files, so each test checks both what the
# shim asked GitHub's REST API and what it printed.

bats_require_minimum_version 1.5.0

setup() {
  REPO_ROOT="$(cd "$BATS_TEST_DIRNAME/../../.." && pwd)"
  T="$BATS_TEST_TMPDIR"
  SHIM_DIR="$REPO_ROOT/scripts/release/rest-gh"
  mkdir -p "$T/bin" "$T/api"

  # Logs its arguments, one call per line. `gh api [-X M] <path> ... [--jq F]`
  # answers from $T/api/<path with / and ? and & as _>.json, the filter applied
  # with jq; a missing fixture is a 404. Any other call prints "real gh: <args>".
  cat >"$T/bin/gh" <<EOF
#!/usr/bin/env bash
printf '%s\n' "\$*" >>"$T/gh.log"
if [ "\$1" != api ]; then
  echo "real gh: \$*"
  exit 0
fi
shift
path="" filter="."
while [ \$# -gt 0 ]; do
  case "\$1" in
    -X) shift 2 ;;
    -f | -F) shift 2 ;;
    --jq) filter="\$2"; shift 2 ;;
    *) path="\$1"; shift ;;
  esac
done
key=\$(printf '%s' "\$path" | tr '/?&=' '____')
[ -f "$T/api/\$key.json" ] || { echo "gh: Not Found (HTTP 404)" >&2; exit 1; }
jq -r "\$filter" "$T/api/\$key.json"
EOF
  chmod +x "$T/bin/gh"
  export PATH="$SHIM_DIR:$T/bin:$PATH"
}

api_fixture() {
  local key
  key=$(printf '%s' "$1" | tr '/?&=' '____')
  cat >"$T/api/$key.json"
}

release_fixture() {
  api_fixture "repos/o/app/releases/tags/$1" <<EOF
{"tag_name": "$1", "draft": ${2:-false}, "prerelease": false, "name": "$1",
 "html_url": "https://github.com/o/app/releases/tag/$1", "published_at": "2026-12-01T00:00:00Z",
 "assets": [{"name": "a.tar.gz", "size": 3, "browser_download_url": "u1", "content_type": "application/gzip"},
            {"name": "b.zip", "size": 4, "browser_download_url": "u2", "content_type": "application/zip"}]}
EOF
}

@test "release view answers isDraft from the REST release, as the backport script reads it" {
  release_fixture v1.2.0 false
  run gh release view v1.2.0 --repo o/app --json isDraft --jq .isDraft
  [ "$status" -eq 0 ]
  [ "$output" = false ]
  grep -qx 'api repos/o/app/releases/tags/v1.2.0 --jq .*' "$T/gh.log"
}

@test "release view without --repo reads the checkout's repository" {
  api_fixture "repos/{owner}/{repo}/releases/tags/v1.2.0" <<'EOF'
{"tag_name": "v1.2.0", "draft": true, "prerelease": false, "name": "", "html_url": "", "published_at": null, "assets": []}
EOF
  run gh release view v1.2.0 --json isDraft --jq .isDraft
  [ "$status" -eq 0 ]
  [ "$output" = true ]
}

@test "release view prints the fields postflight reads as one JSON object" {
  release_fixture v1.2.0
  run gh release view v1.2.0 --repo o/app --json isDraft,isPrerelease,assets
  [ "$status" -eq 0 ]
  [ "$(jq -r .isDraft <<<"$output")" = false ]
  [ "$(jq -r .isPrerelease <<<"$output")" = false ]
  [ "$(jq -r '.assets | length' <<<"$output")" = 2 ]
  [ "$(jq -r 'keys | join(",")' <<<"$output")" = "assets,isDraft,isPrerelease" ]
}

@test "release view of a tag with no release fails and prints nothing on stdout" {
  run --separate-stderr gh release view v9.9.9 --repo o/app --json isDraft --jq .isDraft
  [ "$status" -ne 0 ]
  [ -z "$output" ]
}

@test "release view refuses a field it cannot answer instead of leaving it out" {
  release_fixture v1.2.0
  run gh release view v1.2.0 --repo o/app --json isDraft,author
  [ "$status" -ne 0 ]
  [[ "$output" == *"unsupported --json field(s): author"* ]]
}

@test "pr create posts to the pulls endpoint and prints the new PR's URL" {
  printf 'body text\n' >"$T/body.md"
  api_fixture "repos/{owner}/{repo}/pulls" <<'EOF'
{"number": 12, "html_url": "https://github.com/o/app/pull/12"}
EOF
  run gh pr create --base dev --head sync/v1.2.0 --title "chore(release): sync dev after v1.2.0" \
    --body-file "$T/body.md"
  [ "$status" -eq 0 ]
  [ "$output" = "https://github.com/o/app/pull/12" ]
  grep -qF "api -X POST repos/{owner}/{repo}/pulls -f base=dev -f head=sync/v1.2.0 -f title=chore(release): sync dev after v1.2.0 -F body=@$T/body.md --jq .html_url" "$T/gh.log"
}

@test "pr create refuses a flag it does not translate" {
  printf 'x\n' >"$T/body.md"
  run gh pr create --base dev --head h --title t --body-file "$T/body.md" --draft
  [ "$status" -ne 0 ]
  [[ "$output" == *"pr create: unsupported argument --draft"* ]]
  [ ! -f "$T/gh.log" ]
}

@test "pr list --state merged keeps merged PRs that match the search, newest first, up to the limit" {
  api_fixture "repos/o/app/pulls?state=closed&sort=updated&direction=desc&per_page=100&base=dev" <<'EOF'
[
 {"number": 30, "title": "chore(release): sync dev after v1.2.0", "merged_at": "2026-12-02T00:00:00Z", "state": "closed", "head": {"ref": "sync/v1.2.0"}, "html_url": "u30"},
 {"number": 29, "title": "chore(release): sync dev after v1.2.0", "merged_at": null, "state": "closed", "head": {"ref": "sync/v1.2.0-old"}, "html_url": "u29"},
 {"number": 28, "title": "feat: unrelated", "merged_at": "2026-12-01T00:00:00Z", "state": "closed", "head": {"ref": "feat/x"}, "html_url": "u28"},
 {"number": 27, "title": "Chore(release): sync dev after V1.2.0", "merged_at": "2026-11-30T00:00:00Z", "state": "closed", "head": {"ref": "sync/old"}, "html_url": "u27"}
]
EOF
  run gh pr list --repo o/app --base dev --state merged --limit 20 --search v1.2.0 \
    --json number,title,mergedAt,headRefName
  [ "$status" -eq 0 ]
  [ "$(jq -c '[.[].number]' <<<"$output")" = "[30,27]" ]
  [ "$(jq -r '.[0].headRefName' <<<"$output")" = sync/v1.2.0 ]
  run gh pr list --repo o/app --base dev --state merged --limit 1 --search v1.2.0 --json number --jq '.[].number'
  [ "$output" = 30 ]
}

@test "repo view answers nameWithOwner from the REST repository" {
  api_fixture "repos/{owner}/{repo}" <<'EOF'
{"full_name": "o/app", "html_url": "https://github.com/o/app", "default_branch": "main"}
EOF
  run gh repo view --json nameWithOwner --jq .nameWithOwner
  [ "$status" -eq 0 ]
  [ "$output" = o/app ]
}

@test "every other call reaches the real gh with its arguments unchanged" {
  run gh run list --repo o/app --workflow release.yml --limit 5 --json databaseId
  [ "$status" -eq 0 ]
  [ "$output" = "real gh: run list --repo o/app --workflow release.yml --limit 5 --json databaseId" ]
  run gh release view v1.2.0 --repo o/app
  [ "$output" = "real gh: release view v1.2.0 --repo o/app" ]
}

@test "the shim finds the real gh past its own directory, even when that directory is listed twice" {
  PATH="$SHIM_DIR:$SHIM_DIR:$T/bin:$PATH" run gh auth status
  [ "$status" -eq 0 ]
  [ "$output" = "real gh: auth status" ]
}

@test "without a real gh on PATH the shim says so instead of calling itself" {
  # A PATH holding only the shim and the two programs it needs to start, since a
  # runner's /usr/bin can hold a real gh.
  mkdir -p "$T/tools"
  ln -s "$(command -v bash)" "$T/tools/bash"
  ln -s "$(command -v dirname)" "$T/tools/dirname"
  PATH="$SHIM_DIR:$T/tools" run -127 "$SHIM_DIR/gh" auth status
  [[ "$output" == *"rest-gh: no gh on PATH besides"* ]]
}
