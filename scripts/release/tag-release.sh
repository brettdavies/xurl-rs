#!/usr/bin/env bash
#
# Tag the release on main and push every tag it needs in one push.
#
# Usage:
#   scripts/release/tag-release.sh [--dry-run] [--force] [--remote NAME] [--note TEXT]
#
# Runs after the release/v<version> -> main PR merges, from a clean checkout of
# main that equals origin/main. It tags the release package's version as
# `v<version>`, and each publishable workspace member whose version has no tag
# yet as its own `<crate>-v<version>`, all on main's head. The tags are
# annotated, so the repository's tag-signing configuration applies, and go out
# in one atomic push: either every tag reaches the remote or none does.
#
# Before it creates a tag it lists the queued and in-progress workflow runs in
# every repository the signed-in account owns and has not archived, because
# those runs share the account's concurrent-job limit with the release. An
# in-progress run, a queued run under 24 hours old, and a queued run of any age
# that has a job hold the cut, unless --force. A queued run 24 hours old or more
# with no job holds nothing: the script prints it as skipped. Inside GitHub
# Actions, the workflow run that called the script (GITHUB_REPOSITORY and
# GITHUB_RUN_ID) holds nothing either: it is the caller, and it prints as such.
#
# Options:
#   --dry-run       Run every check and print the tags; create and push nothing.
#   --force         Push while runs hold the account's runners, or when they
#                   could not be read.
#   --remote NAME   The remote to push to (default: origin).
#   --note TEXT     A paragraph to add to each tag's annotation after its
#                   `Release <tag>` line. A spec-refresh release passes
#                   `spec-refresh-release: #<n>`, which scripts/release/changelog.py
#                   reads to tell that release from one that carried all of dev.
#   -h, --help      This text.
#
# Exit codes:
#   0 = the tags are pushed (under --dry-run: every check passed)
#   1 = a check failed: runs hold the account's runners, or the push failed,
#       in which case the tags this run created are deleted
#   2 = a refusal or setup error: a dirty worktree, main not at origin/main, a
#       remote that does not answer, a workspace cargo cannot read, a tag that
#       already exists, an unreadable runner check, or a missing tool
#
# Each refusal prints `error[<code>]:` on stderr with the values behind it, the
# next step, and the RELEASES.md section that answers it.

set -euo pipefail

# shellcheck disable=SC1091  # sibling _lib.sh, always vendored alongside
. "$(dirname "$0")/_lib.sh"

usage() {
  print_usage_header
  exit "${1:-2}"
}

DRY_RUN=""
FORCE=""
REMOTE="origin"
NOTE=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --force)
      FORCE=1
      shift
      ;;
    --remote)
      [[ $# -ge 2 ]] || usage
      REMOTE="$2"
      shift 2
      ;;
    --note)
      [[ $# -ge 2 && -n "$2" ]] || usage
      NOTE="$2"
      shift 2
      ;;
    -h | --help) usage 0 ;;
    *)
      echo "unknown argument: $1" >&2
      usage
      ;;
  esac
done

DOCS="RELEASES.md"

# refuse CODE EXIT MESSAGE NEXT: the one way this script stops on a check.
refuse() {
  printf '%serror[%s]%s: %s\n' "$C_RED" "$1" "$C_RST" "$3" >&2
  printf 'next: %s\n' "$4" >&2
  printf 'see: %s#%s\n' "$DOCS" "$1" >&2
  exit "$2"
}

indent() { sed 's/^/  /'; }

require_bin git
require_bin gh
require_bin cargo
require_bin jaq

cd "$(git rev-parse --show-toplevel)"

# Preconditions -------------------------------------------------------------

header "Checkout"

if [[ -n "$(git status --porcelain)" ]]; then
  refuse dirty-tree 2 "the working tree has uncommitted changes:
$(git status --porcelain | indent)" "commit or stash them, then run this again"
fi
gate_pass "working tree clean"

branch=$(git symbolic-ref --quiet --short HEAD || echo "a detached HEAD")
if [[ "$branch" != "main" ]]; then
  refuse main-not-current 2 "the checkout is on ${branch}, not main" "git checkout main && git pull --ff-only"
fi
git fetch --quiet "$REMOTE" main 2>/dev/null \
  || refuse remote-unreachable 2 "git fetch ${REMOTE} main failed" "git remote -v and the network, then run this again"
local_head=$(git rev-parse HEAD)
remote_head=$(git rev-parse "$REMOTE/main")
if [[ "$local_head" != "$remote_head" ]]; then
  read -r ahead behind < <(git rev-list --left-right --count "HEAD...$REMOTE/main")
  if [[ "$ahead" -eq 0 ]]; then
    refuse main-not-current 2 "main is ${behind} commit(s) behind ${REMOTE}/main" "git pull --ff-only"
  fi
  refuse main-not-current 2 "main carries ${ahead} commit(s) ${REMOTE}/main does not (and lacks ${behind}), so a tag on it would release a commit the remote's main never received" \
    "a person decides: reset main to ${REMOTE}/main, or land those commits through a pull request first"
fi
gate_pass "main is at ${REMOTE}/main (${local_head:0:12})"

# Tags ----------------------------------------------------------------------

header "Tags"

version=$(project_version)
[[ -n "$version" ]] || {
  echo "no version in $(release_manifest); set RELEASE_MANIFEST in scripts/release/release.env" >&2
  exit 2
}

# release_members reads cargo metadata and answers nothing when cargo fails,
# which would cut the binary's tag without the library's.
if ! metadata_err=$(cargo metadata --format-version 1 --no-deps 2>&1 >/dev/null); then
  refuse workspace-unreadable 2 "cargo metadata failed, so the workspace members to tag are unknown:
$(indent <<<"$metadata_err")" "fix what cargo names, then run this again"
fi

remote_tags=$(git ls-remote --tags --refs "$REMOTE" 2>/dev/null | sed 's#.*refs/tags/##') \
  || refuse remote-unreachable 2 "git ls-remote --tags ${REMOTE} failed" "git remote -v and the network, then run this again"
on_remote() { grep -qxF "$1" <<<"$remote_tags"; }
on_local() { git rev-parse --quiet --verify "refs/tags/$1" >/dev/null; }

binary_tag="v${version}"
if on_remote "$binary_tag"; then
  refuse tag-exists 2 "${binary_tag} is already on ${REMOTE}: this version was cut" \
    "bump the version for a new release, or follow the release already running: scripts/release/postflight.sh --tag ${binary_tag} all"
fi
if on_local "$binary_tag"; then
  refuse tag-exists 2 "${binary_tag} exists in this checkout but not on ${REMOTE}" \
    "git tag -d ${binary_tag}, then run this again"
fi

tags=()
while IFS=$'\t' read -r name _manifest prefix _changelog member_version; do
  [[ -n "$name" ]] || continue
  tag="${prefix}${member_version}"
  if on_remote "$tag"; then
    gate_pass "${name} ${member_version} is already tagged ${tag}"
    continue
  fi
  if on_local "$tag"; then
    refuse tag-exists 2 "${tag} exists in this checkout but not on ${REMOTE}" \
      "git tag -d ${tag}, then run this again"
  fi
  tags+=("$tag")
done < <(release_members)
tags+=("$binary_tag")

for tag in "${tags[@]}"; do
  gate_pass "will tag ${tag} on ${local_head:0:12}"
done

# Runners -------------------------------------------------------------------

header "Runners"

# One repository's queued and in-progress runs, each as hold, skip, or self, then
# repo, workflow, status, URL, created_at. A queued run 24 hours old or more with
# no job is skip: GitHub can leave a run created during an incident queued with
# zero jobs, and no API cancels or deletes it. Inside Actions, the run that called
# this script is self: it waits on the push, so holding the cut on it would refuse
# every time. Inside Actions the output lands in a log anyone can read for a public
# repository, so a run in a private repository ($2 is true) prints with its
# repository, workflow, and URL withheld.
list_active_runs() {
  local private=${2:-false} status runs id age r_repo r_name r_status r_url r_created verdict jobs
  for status in queued in_progress; do
    runs=$(gh api --paginate "repos/$1/actions/runs?status=${status}&per_page=100" \
      --jq '.workflow_runs[] | [.id, (if .status == "queued" and now - (.created_at | fromdateiso8601) >= 86400 then "old" else "new" end), .repository.full_name, (.name | if . == null or . == "" then "-" else . end), .status, .html_url, .created_at] | @tsv') || return 1
    while IFS=$'\t' read -r id age r_repo r_name r_status r_url r_created; do
      [[ -n "$id" ]] || continue
      verdict=hold
      if [[ "${GITHUB_ACTIONS:-}" == true && "$1" == "${GITHUB_REPOSITORY:-}" && "$id" == "${GITHUB_RUN_ID:-}" ]]; then
        verdict=self
      elif [[ "$age" == old ]]; then
        jobs=$(gh api "repos/$1/actions/runs/${id}/jobs?per_page=1" --jq .total_count) \
          || { echo "(reading the jobs of run ${id} in $1)" >&2; return 1; }
        if [[ "$jobs" == 0 ]]; then
          verdict=skip
        fi
      fi
      if [[ "$private" == true && "${GITHUB_ACTIONS:-}" == true ]]; then
        r_repo="a private repository" r_name="-" r_url="-"
      fi
      printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$verdict" "$r_repo" "$r_name" "$r_status" "$r_url" "$r_created"
    done <<<"$runs"
  done
}
export -f list_active_runs

# What a failed GitHub read printed. That text can name a private repository, and
# inside Actions anyone can read the log of a public one, so there only the HTTP
# status goes out.
read_error() {
  if [[ "${GITHUB_ACTIONS:-}" != true ]]; then
    tr '\n' ' ' <"$check_err"
    return
  fi
  printf 'the error is withheld inside Actions'
  grep -oE 'HTTP [0-9]{3}' "$check_err" | sort -u | sed 's/^/, /' | tr -d '\n' || true
}

if [[ -n "$FORCE" ]]; then
  gate_skip "account runners" "not checked (--force)"
else
  check_err=$(mktemp)
  trap 'rm -f "$check_err"' EXIT
  # One line per repository: its full name, then true when it is private.
  if ! repos=$(gh api --paginate 'user/repos?type=owner&per_page=100' \
    --jq '.[] | select(.archived | not) | "\(.full_name) \(.private == true)"' 2>"$check_err"); then
    refuse runner-check-failed 2 "could not list the account's repositories: $(read_error)" \
      "gh auth status, then run this again; or pass --force to push without the check"
  fi
  # shellcheck disable=SC2016  # $1 and $2 expand in the child bash, not here
  if ! active=$(printf '%s\n' "$repos" | xargs -r -P 8 -n 2 bash -c 'list_active_runs "$1" "$2"' _ 2>"$check_err"); then
    refuse runner-check-failed 2 "could not read the runs and jobs of every repository: $(read_error)" \
      "gh auth status, then run this again; or pass --force to push without the check"
  fi
  held=$(awk -F'\t' '$1 == "hold" { print substr($0, 6) }' <<<"$active")
  skipped=$(awk -F'\t' '$1 == "skip" { print substr($0, 6) }' <<<"$active")
  caller=$(awk -F'\t' '$1 == "self" { print substr($0, 6) }' <<<"$active")
  while IFS=$'\t' read -r run_repo run_name _ run_url _; do
    [[ -n "$run_repo" ]] || continue
    printf '  %s⊝%s calling run in %s: %s, %s\n' "$C_YLW" "$C_RST" "$run_repo" "$run_name" "$run_url"
  done <<<"$caller"
  while IFS=$'\t' read -r run_repo run_name _ run_url run_created; do
    [[ -n "$run_repo" ]] || continue
    printf '  %s⊝%s skipped run in %s: %s, queued since %s with no job, %s\n' \
      "$C_YLW" "$C_RST" "$run_repo" "$run_name" "$run_created" "$run_url"
  done <<<"$skipped"
  if [[ -n "$held" ]]; then
    count=$(grep -c . <<<"$held")
    refuse runners-busy 1 "${count} workflow run(s) hold the account's runners:
$(indent <<<"$held")" \
      "run this again once they finish, or pass --force to push now"
  fi
  gate_pass "no queued or in-progress run holds the account's runners in the $(grep -c . <<<"$repos") repositories the account owns"
fi

# Push ----------------------------------------------------------------------

repo=$(gh repo view --json nameWithOwner --jq .nameWithOwner 2>/dev/null || git remote get-url "$REMOTE")

if [[ -n "$DRY_RUN" ]]; then
  print_summary
  printf '\nDry run: would tag %s on %s and push to %s. Nothing was created.\n' \
    "${tags[*]}" "${local_head:0:12}" "$REMOTE"
  [[ -z "$NOTE" ]] || printf 'Each annotation would add: %s\n' "$NOTE"
  exit 0
fi

header "Push"

created=()
for tag in "${tags[@]}"; do
  annotation=(-m "Release ${tag}")
  [[ -z "$NOTE" ]] || annotation+=(-m "$NOTE")
  git tag -a "${annotation[@]}" "$tag" "$local_head"
  created+=("$tag")
done

refspecs=()
for tag in "${created[@]}"; do
  refspecs+=("refs/tags/${tag}")
done
if ! push_out=$(git push --atomic "$REMOTE" "${refspecs[@]}" 2>&1); then
  git tag -d "${created[@]}" >/dev/null
  refuse push-failed 1 "git push to ${REMOTE} failed, and the tags ${created[*]} were deleted here; ${REMOTE} received none:
$(indent <<<"$push_out")" "fix what git names, then run this again"
fi
gate_pass "pushed ${created[*]} to ${REMOTE}"
print_summary

printf '\nNext:\n\n  1. Watch the runs the tags started:\n'
for tag in "${created[@]}"; do
  printf '       gh run list --repo %s --branch %s\n' "$repo" "$tag"
done
if grep -q '^  workflow_dispatch:' .github/workflows/release.yml 2>/dev/null; then
  printf '       gh run list --repo %s --workflow release.yml --event workflow_dispatch --limit 3\n' "$repo"
fi
printf '  2. When each finishes:\n'
for tag in "${created[@]}"; do
  printf '       scripts/release/postflight.sh --tag %s all\n' "$tag"
done
