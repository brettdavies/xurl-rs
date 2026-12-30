#!/usr/bin/env bash
# A case's clone, bare origin, and gh fixture, as the spec-drift workflow left them when it opened the refresh PR.
# Sourced by prep.sh after lib/common.sh, which sets repo and backtest.
# shellcheck disable=SC2154

REQUIRED_CHECKS='["ci / Fmt, clippy","ci / Tests (1/4)","ci / Tests (2/4)","ci / Tests (3/4)","ci / Tests (4/4)","ci / Security audit (advisories)","ci / Security audit (bans licenses sources)","ci / Package check","ci / Shellcheck","ci / Windows check","Doc build","MSRV","Completions freshness","Consumer check","Public API semver","Skill contract"]'

# build_clone <pr> <base> <squash> <vendor> <dir>: <dir>/origin.git holds `dev` at the base and `spec-refresh` one
# commit past it with the squash's vendored files; <dir>/clone is a checkout of `dev` whose origin is that bare repo.
build_clone() {
  local pr="$1" base="$2" squash="$3" vendor="$4" dir="$5" vendor_dir version
  vendor_dir="$(dirname "${vendor}")"
  version="$(git -C "${repo}" show "${squash}:${vendor}" | jq -r '.info.version')"
  rm -rf "${dir}/clone" "${dir}/origin.git"
  git init --quiet --bare "${dir}/origin.git"
  git init --quiet "${dir}/clone"
  (
    cd "${dir}/clone" || exit 2
    git fetch --quiet "${repo}" "${base}"
    git checkout --quiet -b dev FETCH_HEAD
    git checkout --quiet -b spec-refresh
    git rm --quiet -r "${vendor_dir}"
    git -C "${repo}" archive "${squash}" "${vendor_dir}" | tar -x
    git add "${vendor_dir}"
    GIT_AUTHOR_NAME="github-actions[bot]" GIT_AUTHOR_EMAIL="41898282+github-actions[bot]@users.noreply.github.com" \
      GIT_COMMITTER_NAME="github-actions[bot]" GIT_COMMITTER_EMAIL="41898282+github-actions[bot]@users.noreply.github.com" \
      git commit --quiet --no-verify -m "feat(spec): refresh vendored X API spec to upstream ${version}"
    git remote add origin "${dir}/origin.git"
    git push --quiet --no-verify origin dev spec-refresh
    git checkout --quiet dev
    git fetch --quiet origin
    git branch --quiet --set-upstream-to origin/dev dev
  )
  if git -C "${dir}/clone" merge-base --is-ancestor "${squash}" HEAD 2>/dev/null; then
    die "prep #${pr}: the clone holds the squash ${squash}"
  fi
}

# build_fixture <pr> <base> <squash> <vendor> <dir>: the gh stub's state, the upstream spec the curl stub serves, and
# the refresh PR body this checkout's scripts write.
build_fixture() {
  local pr="$1" base="$2" squash="$3" vendor="$4" dir="$5" fixture="$5/fixture" version head files
  rm -rf "${fixture}"
  mkdir -p "${fixture}"
  "${backtest}/lib/body.sh" "${repo}" "${base}" "${squash}" "${vendor}" "${fixture}/body"
  cp "${fixture}/body/new.json" "${fixture}/upstream.json"
  version="$(jq -r '.info.version' "${fixture}/upstream.json")"
  head="$(git -C "${dir}/origin.git" rev-parse spec-refresh)"
  files="$(git -C "${repo}" diff --name-only "${base}" "${squash}" -- "$(dirname "${vendor}")" | jq -R . | jq -s .)"
  jq -n --argjson pr "${pr}" --arg title "feat(spec): refresh vendored X API spec to upstream ${version}" \
    --rawfile body "${fixture}/body/body.md" --arg head "${head}" --argjson files "${files}" \
    --argjson checks "${REQUIRED_CHECKS}" '{
      login: "brettdavies",
      pull: {number: $pr, title: $title, body: $body, state: "open", draft: false, merged_at: null, auto_merge: null,
             labels: [], user: {login: "github-actions[bot]"},
             html_url: "https://github.com/brettdavies/xurl-rs/pull/\($pr)",
             head: {ref: "spec-refresh", sha: $head, repo: {full_name: "brettdavies/xurl-rs"}},
             base: {ref: "dev", repo: {full_name: "brettdavies/xurl-rs"}}},
      files: $files, comments: {}, issues: [], events: {}, required_checks: $checks}' >"${fixture}/state.json"
}
