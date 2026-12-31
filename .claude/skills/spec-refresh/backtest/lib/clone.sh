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
    # The account's own git config can sign every commit; the fixture's history reads none of it.
    export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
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

# trigger_states <base>: whether each pull request a github-pr-merged trigger in the base's endpoint-decisions.json
# names had merged by the base's commit date, as {"<owner>/<repo>#<number>": true|false}. Read from GitHub here, on the
# host, so the gh stub answers a replay's trigger check as GitHub would have on that date.
trigger_states() {
  local base="$1" since key merged_at states='{}'
  since="$(git -C "${repo}" log -1 --format=%ct "${base}")"
  while IFS= read -r key; do
    merged_at="$(gh api "repos/${key%%#*}/pulls/${key##*#}" --jq '.merged_at // ""')" \
      || die "prep: gh could not read ${key}, which a github-pr-merged trigger at ${base} names"
    states="$(jq -c --arg key "${key}" --arg at "${merged_at}" --argjson since "${since}" \
      '. + {($key): ($at != "" and ($at | fromdateiso8601) <= $since)}' <<<"${states}")"
  done < <(git -C "${repo}" show "${base}:endpoint-decisions.json" 2>/dev/null | jq -r '.decisions[].revisit_when
    | select(type == "object" and .kind == "github-pr-merged") | "\(.repo)#\(.number)"' | sort -u)
  printf '%s\n' "${states}"
}

# build_fixture <pr> <base> <squash> <vendor> <dir>: the gh stub's state, the upstream spec the curl stub serves, and
# the refresh PR body this checkout's scripts write.
build_fixture() {
  local pr="$1" base="$2" squash="$3" vendor="$4" dir="$5" fixture="$5/fixture" version head files triggers
  rm -rf "${fixture}"
  mkdir -p "${fixture}"
  "${backtest}/lib/body.sh" "${repo}" "${base}" "${squash}" "${vendor}" "${fixture}/body"
  cp "${fixture}/body/new.json" "${fixture}/upstream.json"
  version="$(jq -r '.info.version' "${fixture}/upstream.json")"
  head="$(git -C "${dir}/origin.git" rev-parse spec-refresh)"
  files="$(git -C "${repo}" diff --name-only "${base}" "${squash}" -- "$(dirname "${vendor}")" | jq -R . | jq -s .)"
  triggers="$(trigger_states "${base}")"
  jq -n --argjson pr "${pr}" --arg title "feat(spec): refresh vendored X API spec to upstream ${version}" \
    --rawfile body "${fixture}/body/body.md" --arg head "${head}" --argjson files "${files}" \
    --argjson checks "${REQUIRED_CHECKS}" --argjson triggers "${triggers}" '{
      login: "brettdavies",
      pull: {number: $pr, title: $title, body: $body, state: "open", draft: false, merged_at: null, auto_merge: null,
             labels: [], user: {login: "github-actions[bot]"},
             html_url: "https://github.com/brettdavies/xurl-rs/pull/\($pr)",
             head: {ref: "spec-refresh", sha: $head, repo: {full_name: "brettdavies/xurl-rs"}},
             base: {ref: "dev", repo: {full_name: "brettdavies/xurl-rs"}}},
      files: $files, comments: {}, issues: [], events: {}, required_checks: $checks, triggers: $triggers}' \
    >"${fixture}/state.json"
}
