#!/usr/bin/env bash
# Open the spec-refresh PR to dev, or update the open one, for the upstream X
# API spec the drift check fetched.
#
# Caller: .github/workflows/spec-drift.yml, step "Open or update spec refresh
# PR", on a scheduled or dispatched run that found drift.
#
# Inputs, from the environment:
#   UPSTREAM_SPEC      path of the fetched upstream spec (steps.fetch.outputs.tmp)
#   REFRESH_PR_NUMBER  number of the open refresh PR, empty when there is none
#                      (steps.dedupe.outputs.number)
#   REFRESH_BRANCH, VENDOR_PATH, UPSTREAM_URL  the job's env
#   GH_TOKEN           the token gh pushes and opens the PR with
#
# Outputs, to $GITHUB_OUTPUT: changed=true and number=<PR> when the run opened the
# PR or changed its content, which is when spec-drift.yml starts the spec-refresh
# task; nothing on a run that left the content as it was.

# The braces make bash read the whole body before running it: the git switch
# below rewrites the working tree, this file included. Errexit is on, as in the
# `bash -e` shell GitHub gives a workflow's inline run step.
{
set -euo pipefail
upstream_version="$(jq -r '.info.version' "${UPSTREAM_SPEC}")"
title="feat(spec): refresh vendored X API spec to upstream ${upstream_version}"
existing_num="${REFRESH_PR_NUMBER}"

# The drift gate compares against this run's own ref (main on the
# cron), but the PR lands on dev, so the refresh branch is cut from
# origin/dev. The no-change guard below stands down when dev
# already carries the upstream revision.
git fetch --depth 1 origin dev:refs/remotes/origin/dev
git switch -c "${REFRESH_BRANCH}" origin/dev
# The gate's report compared against this run's own ref (main on
# the cron); the body's detail regenerates here against dev, the
# revision this PR actually changes.
body_dev="$(mktemp)"
scripts/diff-x-openapi-spec.sh "${VENDOR_PATH}" "${UPSTREAM_SPEC}" "${UPSTREAM_URL}" > "${body_dev}"
decisions_dev="$(mktemp)"
scripts/endpoint-decisions.sh covered "${VENDOR_PATH}" "${UPSTREAM_SPEC}" > "${decisions_dev}"
scripts/refresh-x-openapi.sh
# The refresh is script-only by design: the auth-method matrix
# regenerates from the vendored spec inside the opened PR's own CI
# build, which fails there if a shortcut template no longer
# resolves, and schema/responses/ derives from crate types a
# spec-only change cannot move.
git add crates/xdk/vendor/

# Both no-change checks compare the spec alone: the refresh stamps
# today's date into spec-metadata.json and vendor/README.md, so a
# whole-directory compare reads every new day as new content and
# stacks a date-only commit that also rewrites an agent-owned body.
if git diff --cached --quiet -- "${VENDOR_PATH}"; then
  echo "Refresh produced no change against dev; nothing to open." >> "$GITHUB_STEP_SUMMARY"
  exit 0
fi
# shellcheck disable=SC2016 # backticks are literal markdown
changed_files="$(git diff --cached --name-only | sed 's/^/- `/; s/$/`/')"

# dev requires verified signatures, so the commit is created with
# the createCommitOnBranch mutation: GitHub signs commits it
# creates, where a workflow-side git commit stays unsigned and
# unmergeable.
result=""
dev_sha="$(git rev-parse origin/dev)"
if [ -n "${existing_num}" ]; then
  # Update stacks the new commit on the branch head: resetting the
  # branch to the dev tip first would momentarily empty the PR,
  # and GitHub auto-closes a PR whose head reaches its base.
  git fetch --depth 1 origin "${REFRESH_BRANCH}:refs/remotes/origin/${REFRESH_BRANCH}"
  head_sha="$(git rev-parse "refs/remotes/origin/${REFRESH_BRANCH}")"
  if git diff --cached --quiet "refs/remotes/origin/${REFRESH_BRANCH}" -- "${VENDOR_PATH}"; then
    result="current"
    echo "Open refresh PR #${existing_num} already carries this upstream revision; branch content untouched." >> "$GITHUB_STEP_SUMMARY"
  fi
else
  head_sha="${dev_sha}"
  gh api -X POST "repos/${GITHUB_REPOSITORY}/git/refs" \
    -f ref="refs/heads/${REFRESH_BRANCH}" -f sha="${dev_sha}" >/dev/null 2>&1 \
    || gh api -X PATCH "repos/${GITHUB_REPOSITORY}/git/refs/heads/${REFRESH_BRANCH}" \
      -f sha="${dev_sha}" -F force=true >/dev/null
fi

if [ -z "${result}" ]; then
  # File contents route through files, never argv: a single
  # argument caps at 128KB on Linux and the base64 spec is ~1.2MB.
  additions_file="$(mktemp)"
  git diff --cached --name-only | while IFS= read -r f; do
    b64="$(mktemp)"
    base64 -w0 "$f" > "${b64}"
    jq -n --arg p "$f" --rawfile c "${b64}" '{path: $p, contents: $c}'
  done | jq -s . > "${additions_file}"
  payload="$(mktemp)"
  jq -n \
    --arg repo "${GITHUB_REPOSITORY}" \
    --arg branch "${REFRESH_BRANCH}" \
    --arg head "${head_sha}" \
    --arg msg "${title}" \
    --slurpfile additions "${additions_file}" \
    '{query: "mutation($input: CreateCommitOnBranchInput!) { createCommitOnBranch(input: $input) { commit { oid } } }",
      variables: {input: {branch: {repositoryNameWithOwner: $repo, branchName: $branch}, expectedHeadOid: $head, message: {headline: $msg}, fileChanges: {additions: $additions[0]}}}}' \
    > "${payload}"
  # GraphQL returns HTTP 200 with an errors array, so a swallowed
  # response hides a failed mutation.
  resp="$(mktemp)"
  gh api graphql --input "${payload}" > "${resp}"
  if jq -e '.errors' "${resp}" >/dev/null 2>&1; then
    echo "createCommitOnBranch failed:" >&2
    jq -r '.errors[].message' "${resp}" >&2
    exit 1
  fi
fi

# The body holds this refresh's data and points at the procedure, the
# spec-refresh skill on dev, rather than the repo PR template: the agent that
# reconciles the codebase rewrites it to .github/pull_request_template.md when the
# PR is merge-ready. The marker on the first line records that the workflow still
# owns the body; the tail below rewrites only marker-owned bodies on a no-change
# run, so an agent's template rewrite survives until a real content update
# invalidates the reconciliation.
body_marker='<!-- spec-drift-runbook -->'
pr_body="$(mktemp)"
{
  echo "${body_marker}"
  echo ""
  echo "## Spec refresh"
  echo ""
  echo "This PR vendors upstream ${upstream_version}. The diff carries only vendored artifacts; the codebase is reconciled to them on this branch before merge, by the procedure in [\`.claude/skills/spec-refresh/SKILL.md\`](${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}/blob/dev/.claude/skills/spec-refresh/SKILL.md) on \`dev\`. The spec-refresh task runs it when this workflow changes the PR; to run it by hand, ask an agent in a \`dev\` checkout to triage and fix this PR with that skill."
  echo ""
  echo "Latest workflow pass: [run ${GITHUB_RUN_ID}](${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}/actions/runs/${GITHUB_RUN_ID}) on $(date -u +%Y-%m-%d)."
  echo ""
  echo "### Files in this PR"
  echo ""
  printf '%s\n' "${changed_files}"
  echo ""
  echo "### Drift detail"
  echo ""
  cat "${body_dev}"
  echo ""
  echo "### Endpoint decisions"
  echo ""
  echo "Operations this refresh adds that \`endpoint-decisions.json\` already decides. Build a \`planned\` one with the rest of the refresh; build no command for a \`raw-only\` or \`not-supported\` one while it holds. The skill decides an added operation no decision covers. The daily run's summary reports a decision whose trigger has fired."
  echo ""
  cat "${decisions_dev}"
  echo ""
  echo "### Open decisions"
  echo ""
  echo "(none yet; each entry gives the question, the recommendation, and the precedent behind it. Brett answers with a reply comment: a later run that vendors newer upstream content rewrites this body.)"
  echo ""
  echo "### Breaking changes"
  echo ""
  echo "(none yet; each user-observable change is added here as it is made)"
  echo ""
  echo "A later run that vendors newer upstream content rewrites this body and restarts the reconciliation. A no-change run refreshes only the run-link line, so sections appended under the marker survive."
} > "${pr_body}"

if [ "${result}" = "current" ]; then
  # Refresh only the run-link line: a full rewrite would wipe the
  # Open decisions and Breaking changes sections an agent appends
  # while reconciling under the marker.
  existing_body="$(mktemp)"
  gh pr view "${existing_num}" --json body --jq '.body | gsub("\r"; "")' > "${existing_body}"
  if [ "$(head -n1 "${existing_body}")" = "${body_marker}" ] && grep -q '^Latest workflow pass:' "${existing_body}"; then
    sed -i "s|^Latest workflow pass:.*|Latest workflow pass: [run ${GITHUB_RUN_ID}](${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}/actions/runs/${GITHUB_RUN_ID}) on $(date -u +%Y-%m-%d).|" "${existing_body}"
    gh pr edit "${existing_num}" --body-file "${existing_body}"
  else
    echo "PR #${existing_num} body is agent-owned; left untouched." >> "$GITHUB_STEP_SUMMARY"
  fi
elif [ -n "${existing_num}" ]; then
  gh pr edit "${existing_num}" --title "${title}" --body-file "${pr_body}"
  printf 'changed=true\nnumber=%s\n' "${existing_num}" >> "$GITHUB_OUTPUT"
else
  url="$(gh pr create --base dev --head "${REFRESH_BRANCH}" --title "${title}" --body-file "${pr_body}")"
  printf 'changed=true\nnumber=%s\n' "${url##*/}" >> "$GITHUB_OUTPUT"
fi
exit
}
