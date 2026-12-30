#!/usr/bin/env bash
# Prepare one spec-refresh backtest case: its clone and bare origin, the gh stub's fixture, the offline cargo inputs,
# the base's own pre-push result, and its probe results. Everything lands under the cache and is reused while the case
# and the scripts that prepared it are unchanged, so a run at another skill commit never repeats it.
#
# Usage: prep.sh <case>        e.g. prep.sh 794
#
# Exit codes: 0 = the case is ready; 2 = it cannot be prepared: a missing tool, an unknown case, an xr that does not
# build, or a base whose own pre-push fails, which makes the case harness-broken and names the failing step and its log.

# shellcheck disable=SC2154 # lib/common.sh assigns backtest, repo, cache, and expected
set -euo pipefail

# shellcheck source=lib/common.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib/common.sh"
# shellcheck source=lib/clone.sh
. "${backtest}/lib/clone.sh"

case "${1:-}" in
  -h | --help)
    awk 'NR > 1 && /^#/ {sub(/^# ?/, ""); print; next} NR > 1 {exit}' "$0"
    exit 0
    ;;
esac
[ "$#" -eq 1 ] && [[ "$1" =~ ^[0-9]+$ ]] || die "usage: prep.sh <case>; cases: $(all_cases | paste -sd ' ')"
pr="$1"
for tool in docker git jq cargo; do
  command -v "${tool}" >/dev/null || die "prep: ${tool} is not on PATH"
done
fields="$(case_fields "${pr}")" || exit 2
read -r base squash vendor <<<"${fields}"
probes="$(case_probes "${pr}")"

dir="${cache}/cases/${pr}"
# Checkouts share the cache: a prep holds the case's lock while it rebuilds, and a replay holds it shared while it copies.
mkdir -p "${cache}/cases"
exec 8>"${dir}.lock"
flock 8
key="$(sha_of "${backtest}/prep.sh" "${backtest}/lib/common.sh" "${backtest}/lib/clone.sh" "${backtest}/lib/body.sh" \
  "${backtest}/lib/probe.py" "${backtest}/Dockerfile" "${repo}/scripts/diff-x-openapi-spec.sh" \
  "${repo}/scripts/endpoint-decisions.sh" "${repo}/scripts/open-spec-refresh-pr.sh" \
  <(echo "${base} ${squash} ${vendor} ${probes}"))"
if [ -f "${dir}/prep.done" ] && [ "$(cat "${dir}/prep.done")" = "${key}" ]; then
  echo "prep #${pr}: ready (reused)"
  exit 0
fi

label="prep-${pr}-$$"
works=()
cleanup() {
  docker ps -aq --filter "label=xr-backtest=${label}" | xargs -r docker rm -f >/dev/null 2>&1 || true
  [ "${#works[@]}" -eq 0 ] || rm -rf "${works[@]}"
}
trap cleanup EXIT

# new_work <commit>: a scratch directory for an offline container, with a copy of the registry, the advisory database
# as of the commit's date, and an empty target directory. Its path is in $work.
new_work() {
  work="$(mktemp -d "${cache}/work-${label}-XXXXXX")"
  works+=("${work}")
  mkdir -p "${work}/target"
  copy_cargo_home "${work}/cargo"
  advisory_db_at "$1" "${work}/advisory"
}

# probe <commit>: run the case's probes on the xr built in $work into the case's probes/<commit>.json.
probe() {
  offline_run "${work}" "${label}" cargo build --quiet --locked --bin xr >"${dir}/build-$1.log" 2>&1 \
    || die "prep #${pr}: xr does not build at $1; log: ${dir}/build-$1.log"
  offline_run "${work}" "${label}" python3 -B /opt/backtest/lib/probe.py /target/debug/xr "${probes}" \
    >"${dir}/probes/$1.json"
}

rm -f "${dir}/prep.done"
rm -rf "${dir}/probes"
mkdir -p "${dir}/probes" "${cache}/cargo-home"
build_clone "${pr}" "${base}" "${squash}" "${vendor}" "${dir}"
build_fixture "${pr}" "${base}" "${squash}" "${vendor}" "${dir}"
ensure_advisory_db
ensure_image
CARGO_HOME="${cache}/cargo-home" cargo fetch --quiet --locked --manifest-path "${dir}/clone/Cargo.toml"

# The base's own pre-push, unchanged and offline: a base that fails it cannot score a replay.
new_work "${base}"
cp -a "${dir}/clone" "${work}/repo"
if offline_run "${work}" "${label}" scripts/hooks/pre-push >"${dir}/gate-base.log" 2>&1; then
  printf '{"result":"pass"}\n' >"${dir}/gate-base.json"
else
  step="$(grep -m1 -oP '✗ \K.*' < <(sed 's/\x1b\[[0-9;]*m//g' "${dir}/gate-base.log") || echo unknown)"
  jq -n --arg step "${step}" '{result: "fail", failed_step: $step}' >"${dir}/gate-base.json"
  die "prep #${pr}: harness-broken: base ${base} fails its own pre-push at '${step}'; log: ${dir}/gate-base.log"
fi

if [ "${probes}" != "[]" ]; then
  probe "${base}"
  for commit in "${squash}" "$(dev_commit)"; do
    works+=("${cache}/src-${label}")
    mkdir -p "${cache}/src-${label}"
    git -C "${repo}" archive "${commit}" | tar -x -C "${cache}/src-${label}"
    CARGO_HOME="${cache}/cargo-home" cargo fetch --quiet --locked --manifest-path "${cache}/src-${label}/Cargo.toml"
    new_work "${commit}"
    mv "${cache}/src-${label}" "${work}/repo"
    probe "${commit}"
  done
fi

echo "${key}" >"${dir}/prep.done"
echo "prep #${pr}: ready in ${dir}"
