#!/usr/bin/env bats
#
# scripts/release/changelog.py, the repository's front for the vendored
# scripts/generate-changelog.py, and preflight's changelog-sections gate, against
# a throwaway workspace whose remote is a local bare repository. The workspace
# has a binary member `app` (tag line v) and a library `corelib` (tag line
# corelib-v), and `gh` is a stub that serves PR bodies and changed files from
# fixture files. GraphQL is refused, as in a cloud session, so the generator
# reads each PR over REST.

bats_require_minimum_version 1.5.0

setup() {
  REPO_ROOT="$(cd "$BATS_TEST_DIRNAME/../../.." && pwd)"
  T="$BATS_TEST_TMPDIR"
  REAL_GIT="$(command -v git)"
  JQ="$(command -v jq || command -v jaq)"
  mkdir -p "$T/bin" "$T/pr"

  cat >"$T/bin/gh" <<EOF
#!/usr/bin/env bash
case "\$1 \$2" in
  "auth status") exit 0 ;;
  "auth token") echo t; exit 0 ;;
  "api graphql") echo "GitHub GraphQL is not available (HTTP 403)" >&2; exit 1 ;;
esac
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
case "\$path" in
  repos/o/app/pulls/*/files) n="\${path#repos/o/app/pulls/}"; n="\${n%/files}"; file="$T/pr/\$n.files.json" ;;
  repos/o/app/pulls/*) n="\${path#repos/o/app/pulls/}"; file="$T/pr/\$n.json" ;;
  *) echo "gh stub: unhandled path \$path" >&2; exit 1 ;;
esac
[ -f "\$file" ] || { echo "gh: Not Found (HTTP 404)" >&2; exit 1; }
"$JQ" -r "\$filter" "\$file"
EOF
  # The scripts' shebang runs them under uv, which a runner may lack.
  cat >"$T/bin/uv" <<'EOF'
#!/usr/bin/env bash
[ "$1 $2" = "run --script" ] && shift 2
exec python3 "$@"
EOF
  if ! command -v jaq >/dev/null; then
    printf '#!/usr/bin/env bash\nexec "%s" "$@"\n' "$JQ" >"$T/bin/jaq"
  fi
  chmod +x "$T"/bin/*
  export PATH="$T/bin:$PATH" GITHUB_TOKEN=t

  "$REAL_GIT" init --quiet --bare "$T/origin.git"
  W="$T/work"
  mkdir -p "$W/crates/app/src" "$W/crates/corelib/src" "$W/scripts/release"
  printf '[workspace]\nmembers = ["crates/app", "crates/corelib"]\nresolver = "2"\n' >"$W/Cargo.toml"
  cat >"$W/crates/app/Cargo.toml" <<'EOF'
[package]
name = "app"
version = "1.1.0"
edition = "2021"
rust-version = "1.80"

[package.metadata.changelog]
heading = "Changelog (app)"
tag_prefix = "v"
changelog = "crates/app/CHANGELOG.md"
include_paths = ["crates/app/**"]
exclude_paths = ["crates/app/CHANGELOG.md"]
EOF
  cat >"$W/crates/corelib/Cargo.toml" <<'EOF'
[package]
name = "corelib"
version = "0.2.0"
edition = "2021"

[package.metadata.changelog]
heading = "Changelog (corelib)"
tag_prefix = "corelib-v"
changelog = "crates/corelib/CHANGELOG.md"
include_paths = ["crates/corelib/**"]
exclude_paths = ["crates/corelib/CHANGELOG.md"]
EOF
  echo 'fn main() {}' >"$W/crates/app/src/main.rs"
  : >"$W/crates/corelib/src/lib.rs"
  printf '[remote.github]\nowner = "o"\nrepo = "app"\n' >"$W/cliff.toml"
  printf 'target/\n' >"$W/.gitignore"
  printf '# Changelog\n\n## [1.1.0] - 2026-11-01\n\n### Added\n\n- feature two in [#2](https://github.com/o/app/pull/2)\n' \
    >"$W/crates/app/CHANGELOG.md"
  printf '# Changelog\n\n## [0.2.0] - 2026-11-01\n\n### Added\n\n- library two in [#2](https://github.com/o/app/pull/2)\n' \
    >"$W/crates/corelib/CHANGELOG.md"
  cp "$REPO_ROOT/scripts/generate-changelog.py" "$W/scripts/"
  cp "$REPO_ROOT/scripts/release/changelog.py" "$REPO_ROOT/scripts/release/preflight.sh" \
    "$REPO_ROOT/scripts/release/_lib.sh" "$W/scripts/release/"
  echo 'RELEASE_MANIFEST="crates/app/Cargo.toml"' >"$W/scripts/release/release.env"

  cd "$W" || return 1
  "$REAL_GIT" init --quiet -b main
  "$REAL_GIT" config user.name test
  "$REAL_GIT" config user.email test@example.invalid
  "$REAL_GIT" config commit.gpgsign false
  "$REAL_GIT" config tag.gpgsign false
  "$REAL_GIT" remote add origin "$T/origin.git"

  # dev's history up to the v1.1.0 release: a release before it (v1.0.0), its
  # backport, the PR v1.1.0 carried, and v1.1.0's backport.
  "$REAL_GIT" add -A
  "$REAL_GIT" commit --quiet -m "release: v1.0.0 (#1)"
  "$REAL_GIT" tag -a -m "Release v1.0.0" v1.0.0
  "$REAL_GIT" branch dev
  "$REAL_GIT" checkout --quiet dev
  commit "chore(release): sync dev after v1.0.0 (#90)"
  pr_commit 2 "feat: feature two" crates/app crates/corelib
  "$REAL_GIT" checkout --quiet main
  commit "release: v1.1.0 (#91)"
  "$REAL_GIT" tag -a -m "Release v1.1.0" v1.1.0
  "$REAL_GIT" tag -a -m "Release corelib-v0.2.0" corelib-v0.2.0
  "$REAL_GIT" checkout --quiet dev
  commit "chore(release): sync dev after v1.1.0 (#92)"

  pr_body 10 "feat: feature ten" crates/app <<'EOF'
## Changelog (app)

### Added

- ten in app
EOF
  pr_body 11 "chore(spec): refresh vendored X API spec" crates/app crates/corelib <<'EOF'
## Changelog (app)

### Changed

- the spec moved for app

## Changelog (corelib)

### Changed

- API_SPEC constants moved
EOF
  pr_body 12 "fix: twelve" crates/app <<'EOF'
## Changelog (app)

### Fixed

- twelve in app
EOF
  pr_body 13 "chore(spec): refresh vendored X API spec" crates/app crates/corelib <<'EOF'
## Changelog (app)

### Changed

- the spec moved again for app

## Changelog (corelib)

### Changed

- API_SPEC constants moved again
EOF
  pr_body 14 "feat: fourteen, with no section" crates/app <<'EOF'
Nothing here names a changelog.
EOF
}

commit() {
  "$REAL_GIT" commit --quiet --allow-empty -m "$1"
}

# pr_body N TITLE PATH...: the PR's body from stdin, its title, and the files it changed.
pr_body() {
  local n="$1" title="$2"
  shift 2
  "$JQ" -n --arg body "$(cat)" --arg title "$title" '{body: $body, title: $title, user: {login: "u"}}' >"$T/pr/$n.json"
  printf '%s\n' "$@" | "$JQ" -R '{filename: "\(.)/src/x\(input_line_number)"}' | "$JQ" -s . >"$T/pr/$n.files.json"
}

# pr_commit N TITLE DIR...: a squash commit on the checked-out branch that changes a file in each DIR.
pr_commit() {
  local n="$1" title="$2" dir
  shift 2
  for dir in "$@"; do
    echo "$n" >>"$dir/src/pr-$n"
    "$REAL_GIT" add "$dir/src/pr-$n"
  done
  "$REAL_GIT" commit --quiet -m "$title (#$n)"
}

push_all() {
  "$REAL_GIT" push --quiet --force origin main dev --tags
  "$REAL_GIT" fetch --quiet origin
}

# release_refresh N VERSION CORELIB_VERSION: a spec-refresh release of PR N cut from
# main, its two sections written through the front with --pr N, tagged with the
# note, and backported to dev.
release_refresh() {
  local n="$1" version="$2" lib="$3" sha
  push_all
  sha=$("$REAL_GIT" log dev --format='%H %s' | awk -v n="(#$n)" 'index($0, n) { print $1; exit }')
  "$REAL_GIT" checkout --quiet -b "release/v$version-spec-refresh" main
  "$REAL_GIT" cherry-pick --quiet "$sha"
  python3 scripts/release/changelog.py --from-dev-prs --crate app --tag "v$version" --pr "$n" >/dev/null
  python3 scripts/release/changelog.py --from-dev-prs --crate corelib --tag "corelib-v$lib" --pr "$n" >/dev/null
  "$REAL_GIT" add -A
  "$REAL_GIT" commit --quiet -m "release: v$version"
  "$REAL_GIT" checkout --quiet main
  "$REAL_GIT" merge --quiet --squash "release/v$version-spec-refresh"
  "$REAL_GIT" commit --quiet -m "release: v$version (#$((n + 100)))"
  "$REAL_GIT" tag -a -m "Release v$version" -m "spec-refresh-release: #$n" "v$version"
  "$REAL_GIT" tag -a -m "Release corelib-v$lib" -m "spec-refresh-release: #$n" "corelib-v$lib"
  "$REAL_GIT" checkout --quiet dev
  "$REAL_GIT" checkout main -- crates/app/CHANGELOG.md crates/corelib/CHANGELOG.md
  "$REAL_GIT" commit --quiet -m "chore(release): sync dev after v$version (#$((n + 200)))"
  push_all
}

# cut_normal VERSION: a release branch carrying all of dev, as the overlay builds one.
cut_normal() {
  push_all
  "$REAL_GIT" checkout --quiet -b "release/v$1" main
  "$REAL_GIT" checkout dev -- crates
  "$REAL_GIT" checkout main -- crates/app/CHANGELOG.md crates/corelib/CHANGELOG.md
  "$REAL_GIT" commit --quiet -m "release: v$1"
}

section() {
  awk -v v="## [$2]" 'index($0, v) == 1 { on = 1; next } on && /^## \[/ { exit } on' "$1"
}

cited() {
  section "$1" "$2" | grep -o '#[0-9][0-9]*' | sort -u | tr '\n' ' '
}

three_unreleased() {
  pr_commit 10 "feat: feature ten" crates/app
  pr_commit 11 "chore(spec): refresh vendored X API spec" crates/app crates/corelib
  pr_commit 12 "fix: twelve" crates/app
}

@test "--pr carries only the named PR's bullets into the binary's section" {
  three_unreleased
  push_all
  "$REAL_GIT" checkout --quiet -b release/v1.1.1-spec-refresh main
  run python3 scripts/release/changelog.py --from-dev-prs --crate app --pr 11
  [ "$status" -eq 0 ]
  [ "$(cited crates/app/CHANGELOG.md 1.1.1)" = "#11 " ]
  section crates/app/CHANGELOG.md 1.1.1 | grep -q 'the spec moved for app'
}

@test "--pr with --crate carries only the named PR's bullets for the library" {
  three_unreleased
  push_all
  "$REAL_GIT" checkout --quiet -b release/v1.1.1-spec-refresh main
  run python3 scripts/release/changelog.py --from-dev-prs --crate corelib --tag corelib-v0.2.1 --pr 11
  [ "$status" -eq 0 ]
  [ "$(cited crates/corelib/CHANGELOG.md 0.2.1)" = "#11 " ]
  section crates/corelib/CHANGELOG.md 0.2.1 | grep -q 'API_SPEC constants moved'
  ! section crates/corelib/CHANGELOG.md 0.2.1 | grep -q 'spec moved for app'
}

@test "--bump reads only the named PR: a Changed block is a patch, an Added block a minor" {
  three_unreleased
  push_all
  "$REAL_GIT" checkout --quiet -b release/v1.1.1-spec-refresh main
  run python3 scripts/release/changelog.py --bump --crate app --pr 11
  [ "$status" -eq 0 ]
  [ "${lines[0]}" = 1.1.1 ]
  run python3 scripts/release/changelog.py --bump --crate app --pr 10
  [ "$status" -eq 0 ]
  [ "${lines[0]}" = 1.2.0 ]
}

@test "--bump with --pr reads rust-version from the release branch, not from dev" {
  three_unreleased
  sed -i.bak 's/^rust-version = "1.80"/rust-version = "1.85"/' crates/app/Cargo.toml && rm crates/app/Cargo.toml.bak
  "$REAL_GIT" commit --quiet -am "build: raise rust-version (#15)"
  pr_body 15 "build: raise rust-version" crates/app </dev/null
  push_all
  "$REAL_GIT" checkout --quiet -b release/v1.1.1-spec-refresh main
  run python3 scripts/release/changelog.py --bump --crate app --pr 11
  [ "$status" -eq 0 ]
  [ "${lines[0]}" = 1.1.1 ]
  run python3 scripts/generate-changelog.py --bump --crate app
  [ "${lines[0]}" = 1.2.0 ]
}

@test "--pr naming a PR outside the window refuses and names it" {
  three_unreleased
  push_all
  "$REAL_GIT" checkout --quiet -b release/v1.1.1-spec-refresh main
  run python3 scripts/release/changelog.py --from-dev-prs --crate app --pr 2 --pr 11
  [ "$status" -eq 1 ]
  [[ "$output" == *"--pr #2: not among the PRs merged into dev"* ]]
  run python3 scripts/release/changelog.py --from-dev-prs --crate app --pr 77
  [ "$status" -eq 1 ]
  [[ "$output" == *"--pr #77"* ]]
}

@test "the front leaves no bytecode cache in the checkout, run with or without its shebang" {
  run python3 scripts/release/changelog.py --check --crate app
  [ ! -e scripts/__pycache__ ]
}

@test "--pr without a mode that reads PRs is refused" {
  run python3 scripts/release/changelog.py --check --pr 11
  [ "$status" -eq 1 ]
  [[ "$output" == *"--pr applies with --from-dev-prs, --bump, or --audit-sections"* ]]
}

@test "after one refresh release, a normal release lists the other PRs and not the refresh" {
  three_unreleased
  release_refresh 11 1.1.1 0.2.1
  cut_normal 1.2.0
  run python3 scripts/release/changelog.py --from-dev-prs --crate app
  [ "$status" -eq 0 ]
  [ "$(cited crates/app/CHANGELOG.md 1.2.0)" = "#10 #12 " ]
}

@test "after two refresh releases in a row, a normal release still lists the PR merged before them" {
  pr_commit 10 "feat: feature ten" crates/app
  pr_commit 11 "chore(spec): refresh vendored X API spec" crates/app crates/corelib
  release_refresh 11 1.1.1 0.2.1
  pr_commit 13 "chore(spec): refresh vendored X API spec" crates/app crates/corelib
  release_refresh 13 1.1.2 0.2.2
  pr_commit 12 "fix: twelve" crates/app
  cut_normal 1.2.0
  run python3 scripts/release/changelog.py --from-dev-prs --crate app
  [ "$status" -eq 0 ]
  [ "$(cited crates/app/CHANGELOG.md 1.2.0)" = "#10 #12 " ]
}

@test "--missed names the PR the generator alone leaves out, and passes once the front rewrites the section" {
  pr_commit 10 "feat: feature ten" crates/app
  pr_commit 11 "chore(spec): refresh vendored X API spec" crates/app crates/corelib
  release_refresh 11 1.1.1 0.2.1
  pr_commit 13 "chore(spec): refresh vendored X API spec" crates/app crates/corelib
  release_refresh 13 1.1.2 0.2.2
  pr_commit 12 "fix: twelve" crates/app
  cut_normal 1.2.0
  python3 scripts/generate-changelog.py --from-dev-prs --crate app >/dev/null
  [ "$(cited crates/app/CHANGELOG.md 1.2.0)" = "#12 " ]
  run python3 scripts/release/changelog.py --missed --crate app
  [ "$status" -eq 1 ]
  [[ "$output" == *"leaves out 1 PR(s)"*"#10"* ]]
  [[ "$output" == *"fix: scripts/release/changelog.py --from-dev-prs --tag v1.2.0 --crate app"* ]]
  python3 scripts/release/changelog.py --from-dev-prs --crate app >/dev/null
  run python3 scripts/release/changelog.py --missed --crate app
  [ "$status" -eq 0 ]
  [[ "$output" == *"no PR left out of the window"* ]]
}

@test "--missed passes a PR the widened window adds when its body gives the changelog no entry" {
  pr_body 10 "chore: nothing to say" crates/app <<'EOF'
## Changelog (app)

EOF
  pr_commit 10 "chore: nothing to say" crates/app
  pr_commit 11 "chore(spec): refresh vendored X API spec" crates/app crates/corelib
  release_refresh 11 1.1.1 0.2.1
  pr_commit 13 "chore(spec): refresh vendored X API spec" crates/app crates/corelib
  release_refresh 13 1.1.2 0.2.2
  pr_commit 12 "fix: twelve" crates/app
  cut_normal 1.2.0
  python3 scripts/generate-changelog.py --from-dev-prs --crate app >/dev/null
  run python3 scripts/release/changelog.py --missed --crate app
  [ "$status" -eq 0 ]
}

@test "with no refresh release in the history, the front writes what the generator writes" {
  three_unreleased
  cut_normal 1.2.0
  python3 scripts/generate-changelog.py --from-dev-prs --crate app >/dev/null
  cp crates/app/CHANGELOG.md "$T/generator.md"
  "$REAL_GIT" checkout --quiet -- crates/app/CHANGELOG.md
  python3 scripts/release/changelog.py --from-dev-prs --crate app >/dev/null
  diff "$T/generator.md" crates/app/CHANGELOG.md
  run python3 scripts/release/changelog.py --missed --crate app
  [ "$status" -eq 0 ]
}

@test "preflight's changelog-sections gate audits only CHANGELOG_PRS on a refresh release" {
  pr_commit 14 "feat: fourteen, with no section" crates/app
  pr_commit 11 "chore(spec): refresh vendored X API spec" crates/app crates/corelib
  push_all
  "$REAL_GIT" checkout --quiet -b release/v1.1.1-spec-refresh main
  run bash scripts/release/preflight.sh changelog-sections
  [ "$status" -eq 1 ]
  [[ "$output" == *"#14"* ]]
  CHANGELOG_PRS="#11" run bash scripts/release/preflight.sh changelog-sections
  [ "$status" -eq 0 ]
  [[ "$output" != *"#14"* ]]
  [[ "$output" != *"PR changelog window"* ]]
}

@test "preflight's changelog-sections gate fails a section that leaves out a PR the refreshes hid" {
  pr_commit 10 "feat: feature ten" crates/app
  pr_commit 11 "chore(spec): refresh vendored X API spec" crates/app crates/corelib
  release_refresh 11 1.1.1 0.2.1
  pr_commit 13 "chore(spec): refresh vendored X API spec" crates/app crates/corelib
  release_refresh 13 1.1.2 0.2.2
  cut_normal 1.2.0
  python3 scripts/generate-changelog.py --from-dev-prs --crate app >/dev/null
  run bash scripts/release/preflight.sh changelog-sections
  [ "$status" -eq 1 ]
  [[ "$output" == *"PR changelog window"*"#10"* ]]
}

@test "preflight refuses a CHANGELOG_PRS entry that is not a PR number" {
  CHANGELOG_PRS="11 abc" run bash scripts/release/preflight.sh changelog-sections
  [ "$status" -eq 1 ]
  [[ "$output" == *"CHANGELOG_PRS holds 'abc'"* ]]
}
