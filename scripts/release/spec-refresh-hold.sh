#!/usr/bin/env bash
#
# Read the hold on the spec-refresh work: whether a spec-refresh run holds the
# refresh PR, whether a stop waits on its owner, and, with --alarm, whether the
# work has stalled. The spec-refresh skill reads it at the start of every run,
# and spec-drift.yml runs it with --alarm on every scheduled run, so both judge a
# hold by the same rules. It reads GitHub over REST only, as a Claude cloud
# session must.
#
# Usage:
#   scripts/release/spec-refresh-hold.sh --login LOGIN [--repo OWNER/REPO] [--pr N]
#       [--mode MODE] [--trigger-id ID] [--now TIME] [--alarm]
#
# Options:
#   --login LOGIN     The account the spec-refresh task acts as. Only its marked
#                     comments count: the repository is public, so anyone can post
#                     a comment that reads like a claim.
#   --repo OWNER/REPO The repository (default: $GITHUB_REPOSITORY, else the
#                     checkout's GitHub remote).
#   --pr N            Read this PR's hold instead of the open refresh PR's, such as
#                     a merged refresh PR whose release is pending.
#   --mode MODE       SPEC_REFRESH_RELEASE. Read from the repository's variables
#                     when not given; unreadable or unset means trial.
#   --trigger-id ID   CLAUDE_SPEC_REFRESH_TRIGGER_ID, read the same way. Only
#                     --alarm reads it: an empty one means setup has not finished.
#   --now TIME        The current time, as epoch seconds or ISO 8601 (for tests).
#   --alarm           Also report a stall, and exit 1 when there is one.
#
# The rules. A marked comment opens with one of these lines, and counts only
# when LOGIN wrote it:
#   <!-- spec-refresh:claim -->               a run takes the work
#   <!-- spec-refresh:progress <phase> -->    it finished a phase; `released`, and
#                                             `handed-off` from a run that ended
#                                             with work only someone else can
#                                             move, end the hold
#   <!-- spec-refresh:stop <reason> -->       it stopped for its owner; the hold ends
# A claim starts a hold when none stands; while one stands, a later claim loses,
# so the earliest claim since the hold last ended wins. A hold whose newest claim
# or progress comment is more than four hours old is abandoned, and the next
# claim starts a new one. An open issue or PR labeled spec-refresh:needs-brett
# holds everything until it closes or loses the label.
#
# Output, as key=value lines:
#   state=free|held|abandoned|needs-brett|stalled
#   pr=N                 the PR read, empty when no refresh PR is open
#   claim=ID TIME URL    the winning claim of a hold that stands or was abandoned
#   activity=TIME        the newest marked claim or progress comment
#   commit=TIME          the PR's newest commit
#   needs_brett=URL...   the open issues and PRs that carry the label
# `stalled` is reported only under --alarm, and only when CLAUDE_SPEC_REFRESH_TRIGGER_ID
# is set, a refresh PR from the spec-refresh branch is open, nothing carries
# spec-refresh:needs-brett, no release/v*-spec-refresh PR is open while the mode
# is not `full`, and the PR's newest commit and newest marked claim or progress
# comment are both more than eight hours old: the six-hourly backstop plus a
# margin, twice the abandonment. Since nothing moves while a hold stands, the
# eight hours also count from the newest end of a hold: a needs-brett issue
# closed, the label removed from the refresh PR, or a spec-refresh release PR
# closed.
#
# Exit codes: 0 = the state is printed, 1 = --alarm found a stall, 2 = a usage
# error or a GitHub read that failed.

set -euo pipefail

REFRESH_TITLE="refresh vendored X API spec"
ABANDON_SECS=$((4 * 3600))
STALL_SECS=$((8 * 3600))

usage() {
  sed -n '3,/^$/{s/^# \{0,1\}//;p}' "$0" >&2
  exit 2
}

LOGIN=""
REPO="${GITHUB_REPOSITORY:-}"
PR=""
MODE=""
MODE_GIVEN=""
TRIGGER=""
TRIGGER_GIVEN=""
NOW=""
ALARM=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --alarm)
      ALARM=1
      shift
      continue
      ;;
    -h | --help)
      sed -n '3,/^$/{s/^# \{0,1\}//;p}' "$0"
      exit 0
      ;;
  esac
  [[ $# -ge 2 ]] || usage
  case "$1" in
    --login) LOGIN="$2" ;;
    --repo) REPO="$2" ;;
    --pr) PR="$2" ;;
    --mode)
      MODE="$2"
      MODE_GIVEN=1
      ;;
    --trigger-id)
      TRIGGER="$2"
      TRIGGER_GIVEN=1
      ;;
    --now) NOW="$2" ;;
    *) usage ;;
  esac
  shift 2
done
[[ -n "$LOGIN" ]] || usage
[[ -z "$PR" || "$PR" =~ ^[0-9]+$ ]] || usage
command -v jaq >/dev/null || {
  echo "jaq is not on PATH" >&2
  exit 2
}
command -v gh >/dev/null || {
  echo "gh is not on PATH" >&2
  exit 2
}
if [[ -z "$REPO" ]]; then
  REPO=$(git remote get-url origin 2>/dev/null | sed -E 's#^.*github\.com[:/]##; s#\.git$##')
fi
[[ "$REPO" =~ ^[^/]+/[^/]+$ ]] || {
  echo "cannot tell the repository; pass --repo OWNER/REPO" >&2
  exit 2
}

if [[ -z "$NOW" ]]; then
  NOW=$(date -u +%s)
elif [[ ! "$NOW" =~ ^[0-9]+$ ]]; then
  # shellcheck disable=SC2016  # $t is a jaq binding
  NOW=$(jaq -n -r --arg t "$NOW" '$t | fromdateiso8601')
fi

api() {
  gh api "$@" || {
    echo "GitHub read failed: gh api $*" >&2
    exit 2
  }
}

# A repository variable's value, or nothing when it is unset or unreadable.
# gh prints an error's JSON body on stdout, so the output counts only on success.
variable() {
  local value
  if value=$(gh api "repos/$REPO/actions/variables/$1" --jq .value 2>/dev/null); then
    printf '%s\n' "$value"
  fi
}

needs=$(api --paginate "repos/$REPO/issues?state=open&labels=spec-refresh:needs-brett&per_page=100" \
  --jq '.[].html_url')

if [[ -n "$PR" ]]; then
  pr_json=$(api "repos/$REPO/pulls/$PR")
else
  # A fork's PR can carry the title and any branch name, so only a PR whose head
  # lives in this repository is the refresh.
  # shellcheck disable=SC2016  # $t and $repo are jaq bindings
  pr_json=$(api --paginate "repos/$REPO/pulls?state=open&base=dev&per_page=100" \
    | jaq -s -c --arg t "$REFRESH_TITLE" --arg repo "$REPO" '
      add // [] | map(select((.title | contains($t)) and ((.head.repo // {}).full_name // "") == $repo))
      | sort_by(.number) | first // empty')
fi

number=""
head_ref=""
commit_time=""
comments="[]"
if [[ -n "$pr_json" ]]; then
  number=$(jaq -r .number <<<"$pr_json")
  head_ref=$(jaq -r .head.ref <<<"$pr_json")
  head_sha=$(jaq -r .head.sha <<<"$pr_json")
  commit_time=$(api "repos/$REPO/commits/$head_sha" --jq .commit.committer.date)
  comments=$(api --paginate "repos/$REPO/issues/$number/comments?per_page=100" | jaq -s -c 'add // []')
fi

# The hold, from the marked comments LOGIN wrote, in the order they were posted.
# They go in on stdin: anyone can comment, and Linux caps one argument at 128 KiB.
# shellcheck disable=SC2016  # jaq program
hold=$(jaq -c --arg login "$LOGIN" \
  --argjson now "$NOW" --argjson abandon "$ABANDON_SECS" '
  [.[]
    | select(.user.login == $login)
    | (.body // "" | capture("^<!-- spec-refresh:(?<kind>claim|progress|stop)(?: (?<arg>[a-z-]+))? -->")) as $m
    | {kind: $m.kind, arg: ($m.arg // ""), id, url: .html_url, at: .created_at, t: (.created_at | fromdateiso8601)}]
  | sort_by([.t, .id])
  | reduce .[] as $c ({claim: null, last: null, activity: null};
      if $c.kind == "claim" then
        .activity = $c
        | if .claim == null or ($c.t - .last.t) > $abandon then .claim = $c | .last = $c else . end
      elif $c.kind == "progress" then
        .activity = $c
        | if .claim != null then .last = $c else . end
        | if $c.arg == "released" or $c.arg == "handed-off" then .claim = null | .last = null else . end
      else .claim = null | .last = null end)
  | {state: (if .claim == null then "free"
             elif ($now - .last.t) > $abandon then "abandoned"
             else "held" end),
     claim: (if .claim == null then "" else "\(.claim.id) \(.claim.at) \(.claim.url)" end),
     activity: ((.activity // {}).at // "")}' <<<"$comments")
state=$(jaq -r .state <<<"$hold")
claim=$(jaq -r .claim <<<"$hold")
activity=$(jaq -r .activity <<<"$hold")
[[ -n "$number" ]] || state=free
[[ -z "$needs" ]] || state="needs-brett"

# A refresh PR from another branch belongs to a person, and runs leave it alone.
if [[ -n "$ALARM" && "$state" != needs-brett && "$state" != held && "$head_ref" == spec-refresh ]]; then
  [[ -n "$TRIGGER_GIVEN" ]] || TRIGGER=$(variable CLAUDE_SPEC_REFRESH_TRIGGER_ID)
  [[ -n "$MODE_GIVEN" ]] || MODE=$(variable SPEC_REFRESH_RELEASE)
  waiting=""
  if [[ "$MODE" != full ]]; then
    waiting=$(api --paginate "repos/$REPO/pulls?state=open&base=main&per_page=100" \
      --jq ".[] | select((.head.ref | test(\"^release/v[0-9.]+-spec-refresh\$\")) and .head.repo.full_name == \"$REPO\") | .number")
  fi
  # Nothing moves while a hold stands: runs post nothing and the drift workflow
  # leaves the PR alone. So the quiet period also starts when a hold last ended:
  # a needs-brett issue closed, the label taken off the refresh PR, or a
  # spec-refresh release PR closed.
  cleared=$(
    {
      api "repos/$REPO/issues?state=closed&labels=spec-refresh:needs-brett&sort=updated&direction=desc&per_page=20" \
        --jq '.[].closed_at'
      api --paginate "repos/$REPO/issues/$number/events?per_page=100" \
        --jq '.[] | select(.event == "unlabeled" and .label.name == "spec-refresh:needs-brett") | .created_at'
      api "repos/$REPO/pulls?state=closed&base=main&sort=updated&direction=desc&per_page=20" \
        --jq ".[] | select((.head.ref | test(\"^release/v[0-9.]+-spec-refresh\$\")) and .head.repo.full_name == \"$REPO\") | .closed_at"
    } | sed '/^null$/d; /^$/d' | sort | tail -n 1
  )
  # shellcheck disable=SC2016  # jaq program
  quiet=$(jaq -n -r --arg commit "$commit_time" --arg activity "$activity" --arg cleared "$cleared" \
    --argjson now "$NOW" --argjson stall "$STALL_SECS" '
    def old($t): $t == "" or ($now - ($t | fromdateiso8601)) > $stall;
    old($commit) and old($activity) and old($cleared)')
  if [[ -n "$TRIGGER" && -z "$waiting" && "$quiet" == true ]]; then
    state=stalled
  fi
fi

printf 'state=%s\n' "$state"
printf 'pr=%s\n' "$number"
printf 'claim=%s\n' "$claim"
printf 'activity=%s\n' "$activity"
printf 'commit=%s\n' "$commit_time"
printf 'needs_brett=%s\n' "$(paste -sd' ' <<<"$needs")"

if [[ "$state" == stalled ]]; then
  printf '::error title=spec-refresh-stalled::Refresh PR #%s has had no commit or spec-refresh run since %s (newest commit %s). Check that the spec-refresh task is enabled and its trigger token valid at claude.ai/code/routines, then start a run with its run-now control or the /fire command in .claude/skills/spec-refresh/references/task-setup.md; or open an issue labeled spec-refresh:needs-brett, which holds the work and silences this alarm.\n' \
    "$number" "${activity:-the PR opened}" "$commit_time"
  exit 1
fi
