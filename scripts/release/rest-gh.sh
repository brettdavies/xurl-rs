#!/usr/bin/env bash
#
# Answers the `gh` calls the release scripts make that go through GitHub's
# GraphQL API with the REST API instead, and hands every other call to the real
# `gh`. A Claude cloud session refuses GraphQL (HTTP 403), so the unattended
# spec-refresh run puts this directory first on PATH before it runs
# scripts/sync-dev-after-release.sh or scripts/release/postflight.sh, which are
# vendored verbatim from github-repo-setup and stay unchanged:
#
#   PATH="$PWD/scripts/release/rest-gh:$PATH" scripts/release/postflight.sh ...
#
# scripts/release/rest-gh/gh is the program that PATH finds; it runs this file.
#
# The calls it answers, and what each reads instead:
#
#   gh release view TAG [--repo R] --json F,... [--jq EXPR]
#       repos/R/releases/tags/TAG; fields isDraft, isPrerelease, assets, tagName,
#       url, name, publishedAt
#   gh pr create --base B --head H --title T --body-file FILE [--repo R]
#       POST repos/R/pulls; prints the new PR's URL, as gh does
#   gh pr list [--repo R] [--base B] [--state merged|closed|open|all]
#       [--limit N] [--search TERM] --json F,... [--jq EXPR]
#       repos/R/pulls; TERM matches the title, case aside, where gh would run a
#       search; fields number, title, mergedAt, headRefName, url, state
#   gh repo view [R] --json nameWithOwner [--jq EXPR]
#       repos/R
#
# Any other subcommand, flag, or field goes to the real gh unchanged, except a
# --json field outside the lists above on a call this answers, which it refuses
# by name rather than answer without it. Without --repo, R is the repository gh
# resolves from the checkout ({owner}/{repo}).

set -euo pipefail

# The directory that holds the `gh` front, which the search for the real gh skips.
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/rest-gh" && pwd)"

real_gh() {
  local dir found=""
  local IFS=:
  for dir in $PATH; do
    [[ -n "$dir" ]] || continue
    [[ "$(cd "$dir" 2>/dev/null && pwd)" == "$here" ]] && continue
    if [[ -x "$dir/gh" && ! -d "$dir/gh" ]]; then
      found="$dir/gh"
      break
    fi
  done
  [[ -n "$found" ]] || {
    echo "rest-gh: no gh on PATH besides $here/gh" >&2
    exit 127
  }
  printf '%s\n' "$found"
}

GH="$(real_gh)"

die() {
  echo "rest-gh: $*" >&2
  exit 1
}

# pick FIELDS: keep only the named keys of the object on stdin, refusing any
# name the mapped object lacks.
pick() {
  local fields="$1" jq_expr="$2"
  jq --arg fields "$fields" '
    . as $all
    | ($fields | split(",") | map(select(. != ""))) as $want
    | ($want - ($all | keys)) as $unknown
    | if ($unknown | length) > 0 then
        error("unsupported --json field(s): \($unknown | join(","))")
      else
        reduce $want[] as $k ({}; .[$k] = $all[$k])
      end' | if [[ -n "$jq_expr" ]]; then jq -r "$jq_expr"; else cat; fi
}

pick_each() {
  local fields="$1" jq_expr="$2"
  jq --arg fields "$fields" '
    ($fields | split(",") | map(select(. != ""))) as $want
    | map(. as $all
        | ($want - ($all | keys)) as $unknown
        | if ($unknown | length) > 0 then
            error("unsupported --json field(s): \($unknown | join(","))")
          else
            reduce $want[] as $k ({}; .[$k] = $all[$k])
          end)' | if [[ -n "$jq_expr" ]]; then jq -r "$jq_expr"; else cat; fi
}

release_view() {
  local tag="" repo="{owner}/{repo}" fields="" jq_expr=""
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --repo | -R) repo="$2"; shift 2 ;;
      --json) fields="$2"; shift 2 ;;
      --jq | -q) jq_expr="$2"; shift 2 ;;
      -*) exec "$GH" release view "$@" ;;
      *) tag="$1"; shift ;;
    esac
  done
  [[ -n "$fields" ]] || exec "$GH" release view ${tag:+"$tag"} --repo "$repo"
  "$GH" api "repos/$repo/releases/tags/$tag" --jq '{
      isDraft: .draft,
      isPrerelease: .prerelease,
      tagName: .tag_name,
      url: .html_url,
      name: .name,
      publishedAt: .published_at,
      assets: [.assets[] | {name, size, url: .browser_download_url, contentType: .content_type}]
    }' | pick "$fields" "$jq_expr"
}

pr_create() {
  local repo="{owner}/{repo}" base="" head="" title="" body_file=""
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --repo | -R) repo="$2"; shift 2 ;;
      --base | -B) base="$2"; shift 2 ;;
      --head | -H) head="$2"; shift 2 ;;
      --title | -t) title="$2"; shift 2 ;;
      --body-file | -F) body_file="$2"; shift 2 ;;
      *) die "pr create: unsupported argument $1 (supported: --repo --base --head --title --body-file)" ;;
    esac
  done
  [[ -n "$base" && -n "$head" && -n "$title" && -n "$body_file" ]] \
    || die "pr create needs --base, --head, --title, and --body-file"
  [[ -r "$body_file" ]] || die "pr create: cannot read $body_file"
  "$GH" api -X POST "repos/$repo/pulls" \
    -f base="$base" -f head="$head" -f title="$title" -F body=@"$body_file" \
    --jq .html_url
}

pr_list() {
  local repo="{owner}/{repo}" base="" state="open" limit=30 search="" fields="" jq_expr=""
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --repo | -R) repo="$2"; shift 2 ;;
      --base | -B) base="$2"; shift 2 ;;
      --state | -s) state="$2"; shift 2 ;;
      --limit | -L) limit="$2"; shift 2 ;;
      --search | -S) search="$2"; shift 2 ;;
      --json) fields="$2"; shift 2 ;;
      --jq | -q) jq_expr="$2"; shift 2 ;;
      *) die "pr list: unsupported argument $1" ;;
    esac
  done
  [[ -n "$fields" ]] || die "pr list needs --json"
  local api_state="$state"
  case "$state" in
    merged) api_state=closed ;;
    open | closed | all) ;;
    *) die "pr list: unsupported --state $state" ;;
  esac
  local query="state=${api_state}&sort=updated&direction=desc&per_page=100"
  [[ -z "$base" ]] || query="${query}&base=${base}"
  "$GH" api "repos/$repo/pulls?${query}" --jq '[.[] | {
      number,
      title,
      state: (if .merged_at then "MERGED" else (.state | ascii_upcase) end),
      mergedAt: .merged_at,
      headRefName: .head.ref,
      url: .html_url
    }]' | jq --arg state "$state" --arg search "$search" --argjson limit "$limit" '
      map(select($state != "merged" or .mergedAt != null))
      | map(select($search == "" or (.title | ascii_downcase | contains($search | ascii_downcase))))
      | .[:$limit]' | pick_each "$fields" "$jq_expr"
}

repo_view() {
  local repo="{owner}/{repo}" fields="" jq_expr=""
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --json) fields="$2"; shift 2 ;;
      --jq | -q) jq_expr="$2"; shift 2 ;;
      -*) exec "$GH" repo view "$@" ;;
      *) repo="$1"; shift ;;
    esac
  done
  [[ -n "$fields" ]] || exec "$GH" repo view "$repo"
  "$GH" api "repos/$repo" --jq '{nameWithOwner: .full_name, url: .html_url, defaultBranchRef: {name: .default_branch}}' \
    | pick "$fields" "$jq_expr"
}

case "${1:-} ${2:-}" in
  "release view") shift 2; release_view "$@" ;;
  "pr create") shift 2; pr_create "$@" ;;
  "pr list") shift 2; pr_list "$@" ;;
  "repo view") shift 2; repo_view "$@" ;;
  *) exec "$GH" "$@" ;;
esac
