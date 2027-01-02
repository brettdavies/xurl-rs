#!/usr/bin/env bash
#
# Decide whether spec-refresh-release.yml may merge a spec-refresh release PR to
# main and tag it, from what the workflow read about it over the REST API.
#
# Usage:
#   scripts/release/refresh-release-gate.sh refresh --pr FILE
#   scripts/release/refresh-release-gate.sh decide --ref REF --pr FILE --files FILE
#       --checks FILE --statuses FILE --rules FILE --compare FILE --refresh FILE
#       --refresh-files FILE --holds FILE --mode MODE --manual true|false
#       --main-head SHA --remote-tags FILE
#
# `refresh` prints the number of the refresh PR the release PR's body names in
# its first line, `<!-- spec-refresh-release: #<n> -->`.
#
# `decide` prints `key=value` lines for $GITHUB_OUTPUT: `decision` (`merge` or
# `tag-only`), `version`, `tag`, `refresh`, and `head_sha`. `merge` answers an
# open PR that every check below passes; `tag-only` answers a PR that passes them
# and already merged as main's head while its tag is missing from the remote,
# which is a merge whose tag-release.sh failed.
#
# Inputs, each a file the workflow wrote from the API:
#   --ref REF            The ref the workflow runs on ($GITHUB_REF).
#   --pr FILE            repos/{o}/{r}/pulls/{n}: the release PR.
#   --files FILE         Its changed files: one JSON array of pulls/{n}/files entries.
#   --checks FILE        commits/{head}/check-runs: the check runs on its head.
#   --statuses FILE      commits/{head}/statuses: the commit statuses on its head.
#   --rules FILE         rules/branches/main: the rules main's rulesets apply.
#   --compare FILE       compare/main...{head}: how far the head is behind main.
#   --refresh FILE       pulls/{n} of the refresh PR the body names.
#   --refresh-files FILE Its changed files, as for --files.
#   --holds FILE         The open issues and PRs labeled spec-refresh:needs-brett,
#                        as one JSON array.
#   --mode MODE          The SPEC_REFRESH_RELEASE variable: `full`, or `trial` or
#                        empty, which mean trial.
#   --manual BOOL        The dispatch's `manual` input.
#   --main-head SHA      main's head commit.
#   --remote-tags FILE   The remote's tag names, one per line.
#
# Exit codes:
#   0 = a decision is printed
#   1 = a refusal: `error[<code>]:` on stderr with the values behind it, a
#       `next:` line, and a `see:` line naming the RELEASES.md heading for the code
#   2 = a usage error or an input file that is missing or not JSON

set -euo pipefail

DOCS="RELEASES.md"
REFRESH_TITLE="refresh vendored X API spec"
HEAD_RE='^release/v([0-9]+\.[0-9]+\.[0-9]+)-spec-refresh$'
MARKER_RE='^<!-- spec-refresh-release: #([0-9]+) -->$'
# The files a release adds to what its refresh changed: release.env's
# VERSION_CARRIERS (the manifests, the changelogs, and the skill's frontmatter),
# the lockfile, and the completions the release regenerates.
RELEASE_ENV="${BASH_SOURCE[0]%/*}/release.env"
[[ -f "$RELEASE_ENV" ]] || {
  echo "no such file: $RELEASE_ENV" >&2
  exit 2
}
# Read in a subshell, so the file cannot reset this script's own settings.
# shellcheck source=/dev/null
VERSION_CARRIERS=$(. "$RELEASE_ENV" && printf '%s' "${VERSION_CARRIERS:-}")
[[ -n "$VERSION_CARRIERS" ]] || {
  echo "$RELEASE_ENV: VERSION_CARRIERS is not set" >&2
  exit 2
}
CARRIERS="$VERSION_CARRIERS Cargo.lock"
# shellcheck source=/dev/null
RELEASE_MANIFEST=$(. "$RELEASE_ENV" && printf '%s' "${RELEASE_MANIFEST:-}")
[[ -n "$RELEASE_MANIFEST" ]] || {
  echo "$RELEASE_ENV: RELEASE_MANIFEST is not set" >&2
  exit 2
}
# SKILL.md ships inside xr, and `xr skill install` writes it where agents read
# it as instructions, so a release may move only its frontmatter's version line.
SKILL_VERSION_LINE_RE='^[+-]  xr-version: "[0-9]+\.[0-9]+\.[0-9]+"$'
# The lines a release moves in a manifest or the lockfile: a package's version,
# and the CLI's bound on the library. A dependency's lockfile entry also carries a
# checksum line, so its version cannot move under this.
MANIFEST_VERSION_LINE_RE='^[+-](version = "[0-9]+\.[0-9]+\.[0-9]+"|xdk-rs = \{ version = "[0-9]+\.[0-9]+\.[0-9]+", path = "crates/xdk" \})$'
# The scripts a required check regenerates and compares. Every release archive
# carries the whole completions/ directory, so no other file there passes.
COMPLETION_RE='^completions/xr\.(bash|elvish|fish|powershell|zsh)$'
# What the next release runs from main, or builds with. No refresh release ships
# a change to these, even one its refresh merged into dev.
REFUSED_RE='^(\.github|scripts)/|(^|/)(\.cargo/|rust-toolchain(\.toml)?$)'

usage() {
  sed -n '3,/^$/{s/^# \{0,1\}//;p}' "$0" >&2
  exit 2
}

# refuse CODE MESSAGE NEXT: the one way this script stops on a check.
refuse() {
  printf 'error[%s]: %s\n' "$1" "$2" >&2
  printf 'next: %s\n' "$3" >&2
  printf 'see: %s#%s\n' "$DOCS" "$1" >&2
  exit 1
}

json_file() {
  [[ -f "$2" ]] || {
    echo "$1: no such file: $2" >&2
    exit 2
  }
  jaq -e . "$2" >/dev/null 2>&1 || {
    echo "$1: not JSON: $2" >&2
    exit 2
  }
}

# The refresh PR number in the first non-empty line of the body of the PR JSON file $1, or nothing.
marker_number() {
  local line
  line=$(jaq -r '.body // ""' "$1" | sed 's/\r$//' | awk 'NF { print; exit }')
  [[ "$line" =~ $MARKER_RE ]] && printf '%s\n' "${BASH_REMATCH[1]}"
  return 0
}

refresh_cmd() {
  local pr=""
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --pr)
        [[ $# -ge 2 ]] || usage
        pr="$2"
        shift 2
        ;;
      *) usage ;;
    esac
  done
  [[ -n "$pr" ]] || usage
  json_file --pr "$pr"
  local n
  n=$(marker_number "$pr")
  [[ -n "$n" ]] || refuse refresh-not-merged \
    "PR #$(jaq -r .number "$pr")'s body does not open with <!-- spec-refresh-release: #<n> -->, so it names no refresh PR" \
    "open the body with the marker naming the refresh PR this release carries, then dispatch again"
  printf '%s\n' "$n"
}

decide_cmd() {
  local ref="" pr="" files="" checks="" statuses="" rules="" compare="" refresh="" refresh_files="" holds=""
  local mode="" manual="" main_head="" remote_tags=""
  while [[ $# -gt 0 ]]; do
    [[ $# -ge 2 ]] || usage
    case "$1" in
      --ref) ref="$2" ;;
      --pr) pr="$2" ;;
      --files) files="$2" ;;
      --checks) checks="$2" ;;
      --statuses) statuses="$2" ;;
      --rules) rules="$2" ;;
      --compare) compare="$2" ;;
      --refresh) refresh="$2" ;;
      --refresh-files) refresh_files="$2" ;;
      --holds) holds="$2" ;;
      --mode) mode="$2" ;;
      --manual) manual="$2" ;;
      --main-head) main_head="$2" ;;
      --remote-tags) remote_tags="$2" ;;
      *) usage ;;
    esac
    shift 2
  done
  local flag
  for flag in ref pr files checks statuses rules compare refresh refresh_files holds manual main_head remote_tags; do
    [[ -n "${!flag}" ]] || {
      echo "decide: --${flag//_/-} is required" >&2
      exit 2
    }
  done
  json_file --pr "$pr"
  json_file --files "$files"
  json_file --checks "$checks"
  json_file --statuses "$statuses"
  json_file --rules "$rules"
  json_file --compare "$compare"
  json_file --refresh "$refresh"
  json_file --refresh-files "$refresh_files"
  json_file --holds "$holds"
  [[ -f "$remote_tags" ]] || {
    echo "--remote-tags: no such file: $remote_tags" >&2
    exit 2
  }

  local number state merged base head label head_sha merge_sha head_repo base_repo
  number=$(jaq -r .number "$pr")
  state=$(jaq -r .state "$pr")
  merged=$(jaq -r '.merged_at != null' "$pr")
  base=$(jaq -r .base.ref "$pr")
  head=$(jaq -r .head.ref "$pr")
  head_sha=$(jaq -r .head.sha "$pr")
  merge_sha=$(jaq -r '.merge_commit_sha // ""' "$pr")
  label=$(jaq -r '[.labels[]?.name] | any(. == "spec-refresh-release")' "$pr")
  # A fork's head repository can carry any branch name, so a release or refresh PR
  # counts only when its head lives in the repository it targets.
  head_repo=$(jaq -r '(.head.repo // {}).full_name // ""' "$pr")
  base_repo=$(jaq -r '(.base.repo // {}).full_name // ""' "$pr")

  [[ "$ref" == refs/heads/main ]] || refuse wrong-ref \
    "the workflow ran on $ref; it merges and tags only from refs/heads/main" \
    "dispatch it with --ref main"
  local held
  held=$(jaq -r '.[].html_url' "$holds" | paste -sd' ')
  [[ -z "$held" ]] || refuse needs-brett \
    "spec-refresh:needs-brett holds the work, so nothing merges or tags: $held" \
    "settle what it asks, close the issue or take the label off the PR, then dispatch again"
  if [[ "$state" != open && "$merged" != true ]]; then
    refuse pr-not-open "PR #$number is $state and never merged" \
      "open a new release PR for the refresh, or reopen this one, then dispatch again"
  fi
  [[ "$base" == main ]] || refuse wrong-base "PR #$number targets $base, not main" \
    "retarget the PR to main, then dispatch again"
  [[ -n "$head_repo" && "$head_repo" == "$base_repo" ]] || refuse wrong-head \
    "PR #$number's head is in ${head_repo:-a deleted repository}, not $base_repo; a release PR comes from a branch of this repository" \
    "only a spec-refresh release cut in this repository goes through this workflow"
  [[ "$head" =~ $HEAD_RE ]] || refuse wrong-head \
    "PR #$number comes from $head, not a release/v<version>-spec-refresh branch" \
    "only a spec-refresh release goes through this workflow; release any other branch by hand (RELEASES.md § Tagging and publishing)"
  local version="${BASH_REMATCH[1]}"
  local tag="v$version"
  [[ "$label" == true ]] || refuse missing-label "PR #$number does not carry the spec-refresh-release label" \
    "add the label if the PR is a spec-refresh release, then dispatch again"
  if [[ "$mode" != full && "$manual" != true ]]; then
    refuse trial-needs-manual \
      "SPEC_REFRESH_RELEASE is '${mode:-unset}', so the release runs only from a dispatch with manual=true" \
      "gh workflow run spec-refresh-release.yml --ref main -f pr=$number -f manual=true"
  fi

  local n
  n=$(marker_number "$pr")
  [[ -n "$n" ]] || refuse refresh-not-merged \
    "PR #$number's body does not open with <!-- spec-refresh-release: #<n> -->, so it names no refresh PR" \
    "open the body with the marker naming the refresh PR this release carries, then dispatch again"
  local r_number r_merged r_base r_head r_title r_head_repo r_base_repo
  r_number=$(jaq -r .number "$refresh")
  r_merged=$(jaq -r '.merged_at != null' "$refresh")
  r_base=$(jaq -r .base.ref "$refresh")
  r_head=$(jaq -r .head.ref "$refresh")
  r_title=$(jaq -r .title "$refresh")
  r_head_repo=$(jaq -r '(.head.repo // {}).full_name // ""' "$refresh")
  r_base_repo=$(jaq -r '(.base.repo // {}).full_name // ""' "$refresh")
  [[ "$r_number" == "$n" ]] || refuse refresh-not-merged \
    "PR #$number names refresh #$n, and the refresh read was #$r_number" \
    "dispatch again; the workflow reads the PR the body names"
  if [[ "$r_merged" != true || "$r_base" != dev || "$r_head" != spec-refresh || "$r_title" != *"$REFRESH_TITLE"* \
    || -z "$r_head_repo" || "$r_head_repo" != "$r_base_repo" || "$r_base_repo" != "$base_repo" ]]; then
    refuse refresh-not-merged \
      "#$n is not a refresh merged into dev from this repository's spec-refresh (merged: $r_merged, base: $r_base, head: ${r_head_repo:-?}:$r_head, title: $r_title)" \
      "merge the refresh into dev first, or name the refresh this release carries in the body's first line"
  fi

  local changed listed
  changed=$(jaq -r '.changed_files // 0' "$pr")
  listed=$(jaq -r length "$files")
  [[ "$listed" -gt 0 && "$listed" == "$changed" ]] || refuse unexpected-files \
    "the API lists $listed of PR #$number's $changed changed files, so the rest cannot be checked" \
    "dispatch again; if the counts still differ, release by hand (RELEASES.md § Tagging and publishing)"
  # The PR and its files are separate reads, and the head can move between them. A
  # removed file's entry names the parent commit, so it proves nothing here.
  # shellcheck disable=SC2016  # $sha is a jaq binding
  jaq -e --arg sha "$head_sha" \
    'all(.[] | select(.status != "removed"); (.contents_url // "") | endswith("?ref=" + $sha))' "$files" >/dev/null || refuse unexpected-files \
    "the files read are not those of PR #$number's head ${head_sha:0:12}, which moved while the workflow read it" \
    "dispatch again once nothing pushes to the release branch"

  local refused
  # shellcheck disable=SC2016  # $re is a jaq binding
  refused=$(jaq -r --arg re "$REFUSED_RE" \
    '.[] | (.filename, (.previous_filename // empty)) | select(test($re))' "$files" | sort -u)
  [[ -z "$refused" ]] || refuse unexpected-files \
    "PR #$number changes files no refresh release ships, whether or not refresh #$n changed them: $(paste -sd' ' <<<"$refused")" \
    "release this refresh by hand (RELEASES.md § Tagging and publishing), or drop those changes from the release branch"

  local unexpected
  # A release edits carriers and never creates one, and a rename is judged by
  # both its paths.
  # shellcheck disable=SC2016  # $carriers and $refresh are jaq bindings
  unexpected=$(jaq -r -n --arg carriers "$CARRIERS" --arg skill_line "$SKILL_VERSION_LINE_RE" \
    --arg manifest_line "$MANIFEST_VERSION_LINE_RE" --arg completion "$COMPLETION_RE" --slurpfile refresh "$refresh_files" --slurpfile release "$files" '
      def changes: (.patch // "") | split("\n") | map(select(test("^[+-]")));
      # A change with the lines around it, since the same line can do something else
      # in another place. Its line numbers differ where main and dev do.
      def hunks: .patch | split("\n") | map(if startswith("@@") then "@@" else . end);
      # A pick that takes the refresh side of a vendored file keeps the whole blob,
      # and the API gives no patch for a large diff, which leaves the blob to compare.
      def same_as($r): .status == $r.status and .previous_filename == $r.previous_filename
        and ((.sha != null and .sha == $r.sha)
          or (.patch != null and $r.patch != null and hunks == ($r | hunks)));
      def version_bump($f; $r): .status == "modified" and .previous_filename == null
        and (($f | endswith("/CHANGELOG.md"))
          or ((if $f | endswith("/SKILL.md") then $skill_line else $manifest_line end) as $line
            | .patch != null and (changes | map(select(test($line) | not)))
              == ($r | changes | map(select(test($line) | not)))));
      ($carriers | split(" ") | map(select(length > 0))) as $carriers
      | $refresh[0] as $refresh
      | $release[0][]
      | .filename as $f
      | ([$refresh[] | select(.filename == $f)] | first) as $r
      | select((
          (.status == "modified" and ($f | test($completion)))
          or ($r != null and same_as($r))
          or (any($carriers[]; . == $f) and version_bump($f; $r // {}))) | not)
      | ($f, (.previous_filename // empty))' | sort -u)
  [[ -z "$unexpected" ]] || refuse unexpected-files \
    "PR #$number changes files in a way refresh #$n did not, beyond the version lines, changelogs, and completion scripts a release moves: $(paste -sd' ' <<<"$unexpected")" \
    "drop those changes from the release branch; a refresh release ships only what its refresh merged into dev"

  # tag-release.sh tags the version main's manifest carries, not the branch's.
  # shellcheck disable=SC2016  # $m and $line are jaq bindings
  jaq -e --arg m "$RELEASE_MANIFEST" --arg line "+version = \"$version\"" \
    'any(.[] | select(.filename == $m) | (.patch // "") | split("\n")[]; . == $line)' "$files" >/dev/null || refuse wrong-head \
    "PR #$number's branch names $version, and its $RELEASE_MANIFEST does not move to that version" \
    "cut the release branch again so its name and its manifest carry the same version"

  local required context app verdict missing=() failing=()
  # shellcheck disable=SC2016  # jaq program
  required=$(jaq -r '[.[] | select(.type == "required_status_checks") | .parameters.required_status_checks[]
    | [.context, (.integration_id // "")]] | unique | .[] | @tsv' "$rules")
  [[ -n "$required" ]] || refuse check-not-green \
    "main's ruleset requires no checks, so nothing vouches for PR #$number's head ${head_sha:0:12}" \
    "restore the required checks on main's ruleset, then dispatch again"
  while IFS=$'\t' read -r context app; do
    # The newest check run of that name, else the newest status of that context.
    # A check the ruleset pins to an app counts only from it, and a status names
    # no app.
    # shellcheck disable=SC2016  # $c and $app are jaq bindings
    verdict=$(jaq -r -n --arg c "$context" --arg app "$app" --slurpfile runs "$checks" --slurpfile statuses "$statuses" '
      ([$runs[0].check_runs[]? | select(.name == $c and ($app == "" or "\(.app.id)" == $app))]
        | sort_by([.started_at // "", .id]) | last) as $run
      | ([$statuses[0][]? | select(.context == $c and $app == "")] | sort_by([.updated_at // "", .id]) | last) as $status
      | if $run != null then
          (if $run.status != "completed" then $run.status
           elif any(("success", "neutral", "skipped"); . == $run.conclusion) then "ok"
           else $run.conclusion end)
        elif $status != null then
          (if $status.state == "success" then "ok" else $status.state end)
        else "missing" end')
    case "$verdict" in
      ok) ;;
      missing) missing+=("$context") ;;
      *) failing+=("$context ($verdict)") ;;
    esac
  done <<<"$required"
  if [[ ${#missing[@]} -gt 0 || ${#failing[@]} -gt 0 ]]; then
    local detail=""
    [[ ${#failing[@]} -eq 0 ]] || detail="not green: $(printf '%s, ' "${failing[@]}")"
    [[ ${#missing[@]} -eq 0 ]] || detail="${detail}no run on the head: $(printf '%s, ' "${missing[@]}")"
    refuse check-not-green "the checks main's ruleset requires are not all green on PR #$number's head ${head_sha:0:12}; ${detail%, }" \
      "wait for the checks to pass, or fix the release branch, then dispatch again"
  fi

  if [[ "$merged" == true ]]; then
    [[ "$merge_sha" == "$main_head" ]] || refuse main-moved \
      "PR #$number merged as ${merge_sha:0:12}, and main's head is now ${main_head:0:12}" \
      "tag the release by hand from its merge commit (RELEASES.md § Tagging and publishing), or cut a new refresh release"
    if grep -qxF "$tag" "$remote_tags"; then
      refuse already-tagged "PR #$number merged and $tag is already on the remote" \
        "nothing to release; the release chain runs from the tag (RELEASES.md § What the tags start)"
    fi
    printf 'decision=tag-only\nversion=%s\ntag=%s\nrefresh=%s\nhead_sha=%s\n' "$version" "$tag" "$n" "$head_sha"
    return 0
  fi

  local behind
  behind=$(jaq -r '.behind_by // 0' "$compare")
  [[ "$behind" == 0 ]] || refuse head-behind-main \
    "PR #$number's head ${head_sha:0:12} is $behind commit(s) behind main" \
    "cut the release branch again from origin/main, or rebase it, then dispatch again"

  printf 'decision=merge\nversion=%s\ntag=%s\nrefresh=%s\nhead_sha=%s\n' "$version" "$tag" "$n" "$head_sha"
}

command -v jaq >/dev/null || {
  echo "jaq is not on PATH" >&2
  exit 2
}
[[ $# -ge 1 ]] || usage
sub="$1"
shift
case "$sub" in
  refresh) refresh_cmd "$@" ;;
  decide) decide_cmd "$@" ;;
  -h | --help)
    sed -n '3,/^$/{s/^# \{0,1\}//;p}' "$0"
    exit 0
    ;;
  *) usage ;;
esac
