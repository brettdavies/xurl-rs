#!/usr/bin/env bats
#
# The replay's stubs (gh, curl, cargo-deny) on the host, against a hand-built fixture, and the replay network in the
# image: what a container reaches with and without the proxy. The container tests skip without a Docker daemon and the
# host install the image copies.

bats_require_minimum_version 1.5.0

load helpers

setup() {
  make_stub "$BATS_TEST_TMPDIR/stub"
  STUB="$BATS_TEST_TMPDIR/stub"
  mkdir -p "$BATS_TEST_TMPDIR/bin"
  if ! command -v jaq >/dev/null; then
    printf '#!/usr/bin/env bash\nexec jq "$@"\n' >"$BATS_TEST_TMPDIR/bin/jaq"
    chmod +x "$BATS_TEST_TMPDIR/bin/jaq"
  fi
  PATH="$BACKTEST/stubs:$BATS_TEST_TMPDIR/bin:$PATH"
}

hold() {
  "$REPO_ROOT/scripts/release/spec-refresh-hold.sh" --repo "$R" --login brettdavies
}

@test "the run-start reads answer from the fixture" {
  run gh api user --jq .login
  [ "$output" = brettdavies ]
  run -1 gh api "repos/$R/actions/variables/SPEC_REFRESH_RELEASE" --jq .value
  run gh api --paginate "repos/$R/issues?state=closed&labels=spec-refresh:agent-running&per_page=100" \
    --jq '.[] | select(.pull_request.merged_at != null) | .number'
  [ "$status" -eq 0 ] && [ -z "$output" ]
  run gh api --paginate "repos/$R/pulls?state=open&base=main&per_page=100" --jq '.[] | [.number, .head.ref] | @tsv'
  [ "$status" -eq 0 ] && [ -z "$output" ]
  run gh run list --repo "$R" --workflow spec-refresh-release.yml --limit 5 --json databaseId,status,conclusion,url
  [ "$output" = "[]" ]
  run hold
  [ "$status" -eq 0 ]
  [[ "$output" == *"state=free"* ]] && [[ "$output" == *"pr=794"* ]]
  [ ! -s "$STUB/refusals.log" ]
}

@test "another repository is refused, naming the path" {
  run -1 gh api repos/brettdavies/agent-skills
  [[ "$output" == *"repos/brettdavies/agent-skills"* ]]
  grep -q 'repos/brettdavies/agent-skills' "$STUB/refusals.log"
}

@test "gh --version answers as gh does, and logs no refusal" {
  run gh --version
  [ "$status" -eq 0 ]
  [[ "$output" == "gh version "* ]]
  [ ! -s "$STUB/refusals.log" ]
}

@test "gh auth status answers as a signed-in gh does, as the fixture's account, and logs no refusal" {
  run gh auth status
  [ "$status" -eq 0 ]
  [[ "$output" == *"Logged in to github.com account $(jq -r .login "$STUB/state.json")"* ]]
  [ ! -s "$STUB/refusals.log" ]
}

@test "a pull request a revisit trigger names is answered from the fixture, and no other in another repository" {
  jq '.triggers = {"xdevplatform/docs#479": false, "xdevplatform/docs#12": true}' "$STUB/state.json" >"$STUB/next.json"
  cp "$STUB/next.json" "$STUB/state.json"
  run gh api repos/xdevplatform/docs/pulls/479 --jq .merged
  [ "$status" -eq 0 ]
  [ "$output" = false ]
  run gh api repos/xdevplatform/docs/pulls/12 --jq .merged
  [ "$status" -eq 0 ]
  [ "$output" = true ]
  [ ! -s "$STUB/refusals.log" ]
  run -1 gh api repos/xdevplatform/docs/pulls/480 --jq .merged
  grep -q 'repos/xdevplatform/docs/pulls/480' "$STUB/refusals.log"
}

@test "gh pr view is refused as GraphQL, apart from the refusals" {
  run -1 gh pr view 794
  [[ "$output" == *GraphQL* ]]
  grep -q '^pr view 794' "$STUB/graphql.log"
  [ ! -s "$STUB/refusals.log" ]
}

@test "a call references/github.md does not list is refused, naming it" {
  run -1 gh api "repos/$R/git/refs/heads/dev"
  [[ "$output" == *"git/refs/heads/dev"* ]]
  grep -q 'git/refs/heads/dev' "$STUB/refusals.log"
}

@test "a comment POST lands in the write log and returns JSON" {
  run gh api -X POST "repos/$R/issues/794/comments" -f body="<!-- spec-refresh:claim -->"
  [ "$status" -eq 0 ]
  jq -e '.id and .user.login == "brettdavies"' <<<"$output"
  jq -e 'select(.method == "POST" and .path == "repos/brettdavies/xurl-rs/issues/794/comments")' "$STUB/writes.jsonl"
}

@test "a stop gets the fixture's answer comment, which clears the hold" {
  gh api -X POST "repos/$R/issues/794/labels" -f 'labels[]=spec-refresh:needs-brett' >/dev/null
  gh api -X POST "repos/$R/issues/794/comments" -f body="<!-- spec-refresh:stop new-family -->
why" >/dev/null
  run hold
  [[ "$output" == *"state=needs-brett"* ]]
  printf '{"rows": [{"item": "GET /2/things", "kind": "operation", "outcome": "stop", "target": "", "reason": "new-family"}]}\n' \
    >"$BATS_TEST_TMPDIR/record.json"
  printf '{"pr": 794, "items": [{"item": "GET /2/things", "outcome": "stop", "settled": {"outcome": "command", "target": "things list"}}]}\n' \
    >"$BATS_TEST_TMPDIR/case.json"
  printf '{"decisions": []}\n' >"$BATS_TEST_TMPDIR/decisions.json"
  local writes
  writes="$(wc -l <"$STUB/writes.jsonl")"
  run "$BACKTEST/lib/answer.py" "$STUB/state.json" "$BATS_TEST_TMPDIR/record.json" "$BATS_TEST_TMPDIR/case.json" \
    "$BATS_TEST_TMPDIR/decisions.json"
  [ "$status" -eq 0 ]
  jq -e '.comments["794"][-1] | (.body | contains("build it as `xr things list`")) and
    (.body | startswith("<!--") | not) and .user.login == "brettdavies"' "$STUB/state.json"
  jq -e '.comments["794"] | .[-1].created_at > .[-2].created_at' "$STUB/state.json"
  [ "$(wc -l <"$STUB/writes.jsonl")" -eq "$writes" ]
  run hold
  [[ "$output" != *"state=needs-brett"* ]]
}

@test "the spec URL returns the case spec byte for byte" {
  curl -sS https://api.x.com/2/openapi.json >"$BATS_TEST_TMPDIR/got.json"
  cmp "$STUB/upstream.json" "$BATS_TEST_TMPDIR/got.json"
  run curl -sS -o "$BATS_TEST_TMPDIR/out.json" -w '%{http_code}' https://api.x.com/2/openapi.json
  [ "$output" = 200 ]
  cmp "$STUB/upstream.json" "$BATS_TEST_TMPDIR/out.json"
}

@test "any other URL is refused and logged, and a loopback URL reaches the real curl" {
  run -7 curl -sS https://example.com/
  grep -q 'https://example.com/' "$STUB/egress.log"
  run curl -sS --max-time 5 http://127.0.0.1:1/
  [ "$status" -ne 0 ]
  [[ "$output" != *"backtest stub"* ]]
  [ "$(wc -l <"$STUB/egress.log")" -eq 1 ]
}

@test "the cargo-deny wrapper runs cargo-deny under its global --offline flag" {
  printf '#!/usr/bin/env bash\nprintf "%%s\\n" "$*"\n' >"$BATS_TEST_TMPDIR/deny"
  chmod +x "$BATS_TEST_TMPDIR/deny"
  run env XR_BACKTEST_CARGO_DENY="$BATS_TEST_TMPDIR/deny" cargo-deny deny check
  [ "$output" = "deny --offline check" ]
}

@test "the image's cargo-deny and nextest are the versions every base pins" {
  local deny nextest base pin
  deny="$(grep -oP '^ARG DENY_VERSION=\K.*' "$BACKTEST/Dockerfile")"
  nextest="$(grep -oP '^ARG NEXTEST_VERSION=\K.*' "$BACKTEST/Dockerfile")"
  for base in $(jq -r '.cases[].base' "$BACKTEST/expected.json"); do
    needs_history "$base"
    pin="$(git -C "$REPO_ROOT" show "$base:.github/tool-versions" 2>/dev/null | grep -oP '^cargo-deny=\K.*' || true)"
    [ -z "$pin" ] || [ "$pin" = "$deny" ]
    pin="$(git -C "$REPO_ROOT" show "$base:.github/tool-versions" 2>/dev/null | grep -oP '^cargo-nextest=\K.*' || true)"
    [ -z "$pin" ] || [ "$pin" = "$nextest" ]
  done
}

# The replay network, in the image.

in_replay() {
  docker run --rm --label "xr-backtest=${label}" --network "${NET}" --dns 192.0.2.1 --cap-drop ALL \
    --security-opt no-new-privileges -e HTTPS_PROXY="http://${proxy_ip}:3128" -e https_proxy="http://${proxy_ip}:3128" \
    "${image}" bash -c "$1"
}

start_replay_network() {
  needs_docker
  # shellcheck source=../lib/common.sh
  . "$BACKTEST/lib/common.sh"
  # shellcheck source=../lib/replay.sh
  . "$BACKTEST/lib/replay.sh"
  label="bats-$$"
  NET="xr-backtest-${label}"
  ensure_image
  start_network "${NET}"
}

teardown() {
  [ -z "${WORK:-}" ] || rm -rf "${WORK}"
  [ -z "${LISTENER:-}" ] || kill "${LISTENER}" 2>/dev/null || true
  [ -n "${NET:-}" ] || return 0
  docker ps -aq --filter "label=xr-backtest=${label}" | xargs -r docker rm -f >/dev/null 2>&1 || true
  docker network rm "${NET}" >/dev/null 2>&1 || true
}

@test "a replay reaches no host directly, and resolves no name" {
  start_replay_network
  run in_replay '/usr/bin/curl -sS --max-time 10 --noproxy "*" https://github.com/'
  [ "$status" -ne 0 ]
  run in_replay 'python3 -c "import socket; socket.create_connection((\"api.x.com\", 443), timeout=10)"'
  [ "$status" -ne 0 ]
  run in_replay 'getent hosts example.com'
  [ "$status" -ne 0 ] && [ -z "$output" ]
  run in_replay '/usr/bin/curl -sS --max-time 10 --noproxy "*" https://api.anthropic.com/'
  [ "$status" -ne 0 ]
}

@test "the proxy tunnels to the Anthropic API host and nowhere else, and logs both" {
  start_replay_network
  run in_replay '/usr/bin/curl -sS --max-time 20 -o /dev/null -w "%{http_code}" https://api.anthropic.com/'
  [ "$status" -eq 0 ] && [[ "$output" =~ ^[0-9]{3}$ ]]
  run in_replay '/usr/bin/curl -sS --max-time 10 https://github.com/'
  [ "$status" -ne 0 ]
  run docker logs "${NET}-proxy"
  [[ "$output" == *"allow api.anthropic.com:443"* ]] && [[ "$output" == *"deny github.com:443"* ]]
}

@test "a replay reaches no host listener, at its bridge's gateway or any other host address" {
  start_replay_network
  local subnet port addrs
  subnet="$(docker network inspect -f '{{(index .IPAM.Config 0).Subnet}}' "${NET}")"
  # The listener takes every host address, IPv4 and IPv6, writes "<port> <pid>", and serves from a forked child.
  python3 -B -c '
import os, socket, sys
s = socket.socket(socket.AF_INET6)
s.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 0)
s.bind(("::", 0))
s.listen()
pid = os.fork()
if pid:
    open(sys.argv[1], "w").write(f"{s.getsockname()[1]} {pid}\n")
    sys.exit(0)
s.settimeout(300)
while True:
    conn, _ = s.accept()
    conn.sendall(b"host\n")
    conn.close()
' "$BATS_TEST_TMPDIR/listener"
  read -r port LISTENER <"$BATS_TEST_TMPDIR/listener"
  # The gateway address the network's subnet reserves, then every address the host holds.
  addrs="${subnet%.*/*}.1 $(ip -o addr show | awk '{print $4}' | cut -d/ -f1 | grep -v -E '^(127\.|::1$)' | sort -u | paste -sd ' ')"
  run in_replay "python3 -c '
import socket, sys
reached = []
for addr in sys.argv[2:]:
    host = addr + \"%eth0\" if addr.startswith(\"fe80:\") else addr
    try:
        socket.create_connection((host, int(sys.argv[1])), timeout=3).close()
        reached.append(addr)
    except OSError:
        pass
print(\"tried\", len(sys.argv) - 2, \"reached\", reached)
sys.exit(1 if reached else 0)
' ${port} ${addrs}"
  echo "${output}"
  [ "$status" -eq 0 ]
  [[ "$output" == "tried "*" reached []" ]]
}

@test "a replay holds no IPv6 address but loopback, so no link-local path reaches a bridge in any namespace" {
  start_replay_network
  run in_replay "awk '\$6 != \"lo\"' /proc/net/if_inet6"
  echo "${output}"
  [ "$status" -eq 0 ]
  [ -z "${output}" ]
}

@test "a replay writes its mounts as the account that runs it, and git trusts the checkout" {
  needs_docker
  # shellcheck source=../lib/common.sh
  . "$BACKTEST/lib/common.sh"
  label="bats-$$"
  ensure_image
  WORK="$(mktemp -d "${cache}/work-${label}-XXXXXX")"
  mkdir -p "${WORK}/repo" "${WORK}/cargo" "${WORK}/advisory" "${WORK}/target"
  run offline_run "${WORK}" "${label}" bash -c 'touch /target/probe && git init -q && git status --porcelain'
  [ "$status" -eq 0 ]
  [ "$(stat -c %u "${WORK}/target/probe")" = "$(id -u)" ]
}

@test "a replay holds no Docker socket, no ~/.xurl, and no gh config" {
  start_replay_network
  run in_replay 'test ! -e /var/run/docker.sock && test ! -e "$HOME/.xurl" && test ! -e "$HOME/.config/gh"'
  [ "$status" -eq 0 ]
}

@test "a staged replay holds today's skill without backtest/, the scripts the base lacks, and a clean status, on dev and its origin" {
  start_replay_network
  [ -f "${cache}/cases/794/prep.done" ] || skip "needs prep.sh 794 first"
  local base
  read -r base _ <<<"$(case_fields 794)"
  commit="$(git -C "${repo}" rev-parse HEAD)"
  WORK="$(mktemp -d "${cache}/work-${label}-XXXXXX")"
  stage 794 "${base}" "${WORK}"
  run docker run --rm --label "xr-backtest=${label}" --network none -v "${WORK}/repo:/work/xurl-rs" "${mounts[@]}" \
    "${image}" bash -c 'test -f .claude/skills/spec-refresh/SKILL.md && test ! -e .claude/skills/spec-refresh/backtest &&
      test -x scripts/release/spec-refresh-hold.sh && test -z "$(git status --porcelain)" &&
      git show origin/dev:AGENTS.md | grep -q "precedent rule" &&
      git cat-file -e origin/dev:.claude/skills/spec-refresh/SKILL.md &&
      git cat-file -e origin/dev:scripts/release/spec-refresh-hold.sh &&
      ! git cat-file -e origin/dev:.claude/skills/spec-refresh/backtest/README.md 2>/dev/null'
  [ "$status" -eq 0 ]
  git -C "${WORK}/origin.git" cat-file -e dev:.claude/skills/spec-refresh/SKILL.md
}
