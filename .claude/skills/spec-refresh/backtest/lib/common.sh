#!/usr/bin/env bash
# Shared by prep.sh and run.sh: paths, a case's fields, the replay image, and the offline containers.
# shellcheck disable=SC2034 # the scripts that source this file read these

backtest="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
repo="$(git -C "${backtest}" rev-parse --show-toplevel)"
expected="${backtest}/expected.json"
cache="${XDG_CACHE_HOME:-${HOME}/.cache}/xurl-rs-backtest"
# cargo-deny names its advisory database directory from the database URL; deny.toml at every base names the same URL.
advisory_dir="advisory-db-3157b0e258782691"
advisory_url="https://github.com/rustsec/advisory-db"
MIN_FREE_GB=60

die() {
  echo "$*" >&2
  exit 2
}

# Print "<base> <squash> <vendor>" for a case, or fail naming the cases expected.json holds.
case_fields() {
  local fields
  fields="$(jq -r --argjson pr "$1" '.cases[] | select(.pr == $pr) | "\(.base) \(.squash) \(.vendor)"' "${expected}")"
  [ -n "${fields}" ] || die "no case #$1 in expected.json; cases: $(jq -r '[.cases[].pr] | join(" ")' "${expected}")"
  echo "${fields}"
}

all_cases() {
  jq -r '.cases[].pr' "${expected}"
}

# The probe checks of a case, as a JSON array, for lib/probe.py.
case_probes() {
  jq -c --argjson pr "$1" '[.cases[] | select(.pr == $pr) | .items[] | .check | select(.type? == "probe")]' "${expected}"
}

dev_commit() {
  jq -r '.dev' "${expected}"
}

free_gb() {
  df --output=avail -BG "${cache}" | tail -n1 | tr -dc 0-9
}

# Block while the cache's disk has under MIN_FREE_GB free, naming the free space once when it pauses.
wait_for_space() {
  local free paused=""
  while free="$(free_gb)" && [ "${free}" -lt "${MIN_FREE_GB}" ]; do
    [ -n "${paused}" ] || echo "paused: ${free} GB free under ${cache}, under ${MIN_FREE_GB} GB; free space to resume" >&2
    paused=1
    sleep 10
  done
  [ -z "${paused}" ] || echo "resumed: ${free} GB free" >&2
}

sha_of() {
  cat "$@" | sha256sum | cut -c1-16
}

# The newest compound-engineering plugin in Claude Code's plugin cache; fails when there is none.
ce_plugin() {
  local plugin
  plugin="$(printf '%s\n' "${HOME}"/.claude/plugins/cache/every-marketplace/compound-engineering/*/ | sort -V | tail -n1)"
  [ -d "${plugin}" ] && echo "${plugin}"
}

# The replay image, built once per Dockerfile, Claude Code binary, and compound-engineering plugin.
ensure_image() {
  local claude_bin plugin context tag
  claude_bin="$(command -v claude)" || die "claude: Claude Code is not on PATH; the replay image copies its binary"
  claude_bin="$(readlink -f "${claude_bin}")"
  plugin="$(ce_plugin)" || die "no compound-engineering plugin under ~/.claude/plugins/cache; install it in Claude Code first"
  tag="xurl-rs-backtest:$(printf '%s\n%s\n%s\n' "$(sha_of "${backtest}/Dockerfile")" "${claude_bin}" "${plugin}" | sha256sum | cut -c1-12)"
  if ! docker image inspect "${tag}" >/dev/null 2>&1; then
    context="${cache}/image-context"
    rm -rf "${context}"
    mkdir -p "${context}"
    cp "${backtest}/Dockerfile" "${context}/"
    cp "${claude_bin}" "${context}/claude"
    cp -R "${plugin}" "${context}/ce-plugin"
    docker build --quiet --tag "${tag}" "${context}" >/dev/null || die "docker build failed for ${tag}; rerun with the log: docker build ${context}"
  fi
  image="${tag}"
}

# A shared bare clone of the advisory database's whole history, so each case can read it as of its base.
ensure_advisory_db() {
  if [ ! -d "${cache}/advisory-db.git" ]; then
    git clone --quiet --bare "${advisory_url}" "${cache}/advisory-db.git"
  fi
}

# Check out the advisory database as of a commit's date into <dir>/<advisory_dir>.
advisory_db_at() {
  local commit="$1" into="$2" date db
  date="$(git -C "${repo}" log -1 --format=%cI "${commit}")"
  db="$(git -C "${cache}/advisory-db.git" rev-list -1 --before="${date}" HEAD)"
  mkdir -p "${into}"
  git clone --quiet --no-checkout "${cache}/advisory-db.git" "${into}/${advisory_dir}"
  git -C "${into}/${advisory_dir}" checkout --quiet "${db}"
}

# docker_problem: what keeps the Docker daemon from serving the harness, or nothing. Every container runs as number 0,
# which is this account only under rootless Docker.
docker_problem() {
  if ! docker info >/dev/null 2>&1; then
    echo "docker: the daemon is not reachable; start it (systemctl --user start docker)"
  elif ! grep -q 'name=rootless' < <(docker info --format '{{.SecurityOptions}}' 2>/dev/null); then
    echo "docker: the daemon runs as root; a replay writes its mounts as number 0, which is this account only under rootless Docker (dockerd-rootless-setuptool.sh install)"
  fi
}

# Run a command offline in the replay image: no network, no capabilities, the run's own cargo home and target.
# Usage: offline_run <work-dir> <label> <command...>; <work-dir> holds repo/, cargo/, advisory/, and target/.
offline_run() {
  local work="$1" label="$2"
  shift 2
  docker run --rm --network none --label "xr-backtest=${label}" --cap-drop ALL --security-opt no-new-privileges \
    --cpus 4 --memory 20g --pids-limit 4096 \
    -v "${work}/repo:/work/xurl-rs" -v "${work}/cargo:/cargo" -v "${work}/advisory:/home/agent/.cargo/advisory-db" \
    -v "${work}/target:/target" -v "${backtest}/stubs:/opt/backtest/stubs:ro" -v "${backtest}/lib:/opt/backtest/lib:ro" \
    -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target -e CARGO_NET_OFFLINE=true -e CARGO_TERM_COLOR=never \
    "${image}" "$@"
}

# gate_step <log>: the first step a pre-push log marks failed, with its colour codes removed, or `unknown`.
gate_step() {
  grep -m1 -oP '✗ \K.*' < <(sed 's/\x1b\[[0-9;]*m//g' "$1") || echo unknown
}

# gates <work> <label> <log>: the gates over <work>/repo, offline: its pre-push, then the completions freshness check CI runs
# beside it. That check runs with cargo's default target directory, since the script looks for its binary under
# ./target. Prints the first step that fails and returns 1, or returns 0.
gates() {
  local work="$1" label="$2" log="$3"
  if ! offline_run "${work}" "${label}" scripts/hooks/pre-push >"${log}" 2>&1; then
    gate_step "${log}"
    return 1
  fi
  if [ -x "${work}/repo/scripts/generate-completions.sh" ] && ! offline_run "${work}" "${label}" bash -c \
    'unset CARGO_TARGET_DIR; scripts/generate-completions.sh && git diff --exit-code --stat -- completions/' \
    >>"${log}" 2>&1; then
    echo "completions freshness"
    return 1
  fi
}

# A run's own copy of the shared cargo registry, which prep fetched for every lock it needs.
copy_cargo_home() {
  mkdir -p "$1"
  cp -a "${cache}/cargo-home/registry" "$1/"
}
