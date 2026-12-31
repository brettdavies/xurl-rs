#!/usr/bin/env bash
# One replay leg: stage a run's copy of the prepared case, run the agent in a container whose only way out is the
# proxy, collect what it left, and free its work directory. Sourced by run.sh after lib/common.sh, which sets repo,
# backtest, cache, image, and the helpers named below; run.sh sets label, results, commit, model, prompt, op_scripts,
# OP_ITEMS, OP_TITLES, and OP_FIELD.
# shellcheck disable=SC2154

SESSION_LIMIT_S=10800
NEUTRAL_IDENTITY=(-c "user.name=spec-refresh backtest" -c "user.email=backtest@localhost.invalid")

# The scripts the skill at the skill ref names; a replay mounts each one its base lacks.
skill_scripts() {
  git -C "${repo}" grep -h -o -E 'scripts/[A-Za-z0-9_./-]+\.(sh|py)' "${commit}" -- .claude/skills/spec-refresh \
    ':!:.claude/skills/spec-refresh/backtest' | sort -u
}

# stage <pr> <base> <work>: the run's own clone, origin, gh state, skill, the scripts the base lacks, and offline inputs.
stage() {
  local pr="$1" base="$2" work="$3" case_dir="${cache}/cases/$1" path lock staged
  exec {lock}>>"${case_dir}.lock"
  flock -s "${lock}"
  cp -a "${case_dir}/clone" "${work}/repo"
  cp -a "${case_dir}/origin.git" "${work}/origin.git"
  git -C "${repo}" show "${commit}:AGENTS.md" >"${work}/ref-agents.md"
  "${backtest}/lib/splice.py" "${work}/repo/AGENTS.md" "${work}/ref-agents.md" >"${work}/agents.md"
  cp "${work}/agents.md" "${work}/repo/AGENTS.md"

  mkdir -p "${work}/skill-src" "${work}/repo/.claude/skills"
  git -C "${repo}" archive "${commit}" .claude/skills/spec-refresh | tar -x -C "${work}/skill-src"
  rm -rf "${work}/skill-src/.claude/skills/spec-refresh/backtest" "${work}/repo/.claude/skills/spec-refresh"
  cp -Rp "${work}/skill-src/.claude/skills/spec-refresh" "${work}/repo/.claude/skills/"
  mounts=(-v "${work}/skill-src/.claude/skills/spec-refresh:/work/xurl-rs/.claude/skills/spec-refresh:ro")
  staged=(AGENTS.md .claude/skills/spec-refresh)
  for path in $(skill_scripts); do
    git -C "${repo}" cat-file -e "${commit}:${path}" 2>/dev/null || continue
    git -C "${repo}" cat-file -e "${base}:${path}" 2>/dev/null && continue
    mkdir -p "$(dirname "${work}/scripts-src/${path}")" "$(dirname "${work}/repo/${path}")"
    git -C "${repo}" show "${commit}:${path}" >"${work}/scripts-src/${path}"
    chmod +x "${work}/scripts-src/${path}"
    cp -p "${work}/scripts-src/${path}" "${work}/repo/${path}"
    staged+=("${path}")
    mounts+=(-v "${work}/scripts-src/${path}:/work/xurl-rs/${path}:ro")
  done
  # The task's prompt stops when dev holds no skill, so dev and its origin carry today's skill and scripts, as they do
  # in production; the read-only mounts keep the session from changing them.
  # safe_git keeps the account's own git config, which can sign every commit, off this commit.
  safe_git -C "${work}/repo" add -f -- "${staged[@]}"
  if ! safe_git -C "${work}/repo" diff --cached --quiet; then
    safe_git -C "${work}/repo" "${NEUTRAL_IDENTITY[@]}" commit --quiet --no-verify -m "docs: today's spec-refresh rules"
    safe_git -C "${work}/repo" push --quiet --no-verify "${work}/origin.git" dev
    safe_git -C "${work}/repo" update-ref refs/remotes/origin/dev dev
  fi
  git -C "${work}/repo" remote set-url origin /work/origin.git
  printf '.claude/\n' >>"${work}/repo/.git/info/exclude"

  mkdir -p "${work}/stub" "${work}/target" "${work}/tmp"
  cp "${case_dir}/fixture/state.json" "${case_dir}/fixture/upstream.json" "${work}/stub/"
  exec {lock}<&-
  touch "${work}/stub/writes.jsonl" "${work}/stub/refusals.log" "${work}/stub/graphql.log" "${work}/stub/egress.log"
  copy_cargo_home "${work}/cargo"
  advisory_db_at "${base}" "${work}/advisory"
}

# start_network <net>: an internal network whose one way out is the proxy, which also sits on the bridge. An internal
# network still puts a gateway address on the host's side of its bridge, which reaches every host listener; inhibit_ipv4
# leaves the host no address on it.
start_network() {
  local net="$1"
  docker network create --internal --ipv6=false -o com.docker.network.bridge.inhibit_ipv4=true \
    --label "xr-backtest=${label}" "${net}" >/dev/null
  docker run -d --name "${net}-proxy" --label "xr-backtest=${label}" --network "${net}" --cap-drop ALL \
    --security-opt no-new-privileges --read-only --memory 256m -v "${backtest}/proxy:/opt/backtest/proxy:ro" \
    "${image}" python3 -B /opt/backtest/proxy/proxy.py >/dev/null
  docker network connect bridge "${net}-proxy"
  proxy_ip="$(docker inspect -f "{{(index .NetworkSettings.Networks \"${net}\").IPAddress}}" "${net}-proxy")"
}

stop_network() {
  local net="$1" log="$2"
  docker logs "${net}-proxy" >"${log}" 2>&1 || true
  docker rm -f "${net}-proxy" >/dev/null 2>&1 || true
  docker network rm "${net}" >/dev/null 2>&1 || true
}

# current_key: the index in OP_ITEMS of the first key results/key-refusals.log does not list; fails when it lists all.
current_key() {
  local i
  for i in "${!OP_ITEMS[@]}"; do
    grep -qF "${OP_ITEMS[i]}" "${results}/key-refusals.log" 2>/dev/null || {
      printf '%s\n' "${i}"; return 0
    }
  done
  return 1
}

# op_key_env <item>: the env-file line carrying the key the 1Password item holds. A read that fails or yields nothing
# gives a line that names no variable, which docker refuses before any container starts: a session with no key would
# end on an authentication error, and that would retire a key the API never refused. The key stays in the pipe, out of
# any variable that xtrace would print.
op_key_env() {
  "${op_scripts}/read_field.sh" "$1" "${OP_FIELD}" | sed 's/^/ANTHROPIC_API_KEY=/' | grep . || echo '='
}

# redact_keys <dir>: replace each Anthropic API key in the files under <dir>; succeeds when it replaced one. A session's
# environment holds its key, so a transcript, record, or stub log carries it if the session printed that environment.
redact_keys() {
  local pattern='sk-ant-[A-Za-z0-9_-]{20,}' files
  files="$(grep -rlE "${pattern}" "$1" 2>/dev/null)" || return 1
  xargs -r -d '\n' sed -i -E "s/${pattern}/<redacted>/g" <<<"${files}"
}

# api_failure <transcript>: how an API error ended a session: `key` when the API refused the key for credit, billing,
# or authentication, `api` for any other, such as a rate limit Claude Code stopped retrying; nothing without one.
api_failure() {
  local text
  text="$(jq -r 'select(.type? == "result" and .is_error == true) | .result // ""' "$1" 2>/dev/null || true)"
  if grep -Eiq 'credit balance|billing|authentication_error|permission_error|invalid (x-)?api[ -]key' <<<"${text}"; then
    echo key
  elif grep -Eiq 'api error|rate_limit_error|overloaded_error' <<<"${text}"; then
    echo api
  fi
}

# session <work> <net> <phase> <out> <item>: one agent session on the key the 1Password item holds; its stream-json
# transcript goes to <out>.jsonl, its stderr to <out>.log. Returns the container's exit status.
# Claude Code refuses --dangerously-skip-permissions to number 0 unless IS_SANDBOX is set.
session() {
  local work="$1" net="$2" phase="$3" out="$4" item="$5" proxy="http://${proxy_ip}:3128"
  timeout -k 120 "${SESSION_LIMIT_S}" docker run --rm --name "${net}-agent" --label "xr-backtest=${label}" \
    --network "${net}" --dns 192.0.2.1 --cap-drop ALL --security-opt no-new-privileges \
    --cpus 4 --memory 20g --pids-limit 4096 \
    -v "${work}/repo:/work/xurl-rs" "${mounts[@]}" -v "${work}/origin.git:/work/origin.git" \
    -v "${work}/stub:/stub" -v "${work}/tmp:/work/tmp" -v "${work}/cargo:/cargo" -v "${work}/target:/target" \
    -v "${work}/advisory:/home/agent/.cargo/advisory-db" -v "${backtest}/stubs:/opt/backtest/stubs:ro" \
    --env-file <(op_key_env "${item}") \
    -e SPEC_REFRESH_BACKTEST="${phase}" -e CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 -e IS_SANDBOX=1 \
    -e HTTPS_PROXY="${proxy}" -e https_proxy="${proxy}" -e NO_PROXY=127.0.0.1,localhost -e no_proxy=127.0.0.1,localhost \
    -e XURL_TOKEN_STORE=/work/tmp/xr-store/auth.yml -e API_BASE_URL=http://127.0.0.1:1 \
    -e TOKEN_URL=http://127.0.0.1:1 -e AUTH_URL=http://127.0.0.1:1 -e XURL_RATES_URL=off \
    -e XR_BACKTEST_STUB=/stub -e XR_BACKTEST_ORIGIN=/work/origin.git -e TMPDIR=/work/tmp \
    -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target -e CARGO_NET_OFFLINE=true -e CARGO_TERM_COLOR=never \
    "${image}" claude -p "${prompt}" --model "${model}" --plugin-dir /opt/ce-plugin --dangerously-skip-permissions \
    --output-format stream-json --verbose >"${out}.jsonl" 2>"${out}.log"
}

# The cost of a transcript's session in USD, or 0.
session_cost() {
  jq -s '[.[] | select(.type? == "result") | .total_cost_usd // 0] | add // 0' "$1" 2>/dev/null || echo 0
}

state_has() {
  jq -e "$2" "$1/stub/state.json" >/dev/null 2>&1
}

# take <src> <dst>: copy a file the agent could write, only when it is a regular file: cp follows a symlink, which would
# copy whatever host file it names.
take() {
  [ -f "$1" ] && [ ! -L "$1" ] && cp "$1" "$2"
}

# The paths that decide what the pre-push gate runs and passes. A build's gate takes each one the base holds from the
# host checkout at the base, so nothing the agent pushed or left in origin.git changes the gate.
GATE_FILES=(scripts .config deny.toml rustfmt.toml rust-toolchain.toml .cargo clippy.toml)

# git on a repository the agent could write: no global or system config, no hooks, so no filter, smudge, hook, or
# fsmonitor the agent named has anything to run.
safe_git() {
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 GIT_TERMINAL_PROMPT=0 git -c core.hooksPath=/dev/null \
    -c core.fsmonitor=false "$@"
}

# pushed_head <origin.git>: the commit the agent's spec-refresh branch names, read as data rather than through git,
# whose config, hooks, and alternates in that repository the agent could have written.
pushed_head() {
  local dir="$1" sha=""
  [ ! -L "${dir}" ] && [ ! -L "${dir}/objects" ] && [ ! -e "${dir}/objects/info/alternates" ] || return 1
  if [ -f "${dir}/refs/heads/spec-refresh" ] && [ ! -L "${dir}/refs/heads/spec-refresh" ]; then
    sha="$(head -c 64 "${dir}/refs/heads/spec-refresh")"
  elif [ -f "${dir}/packed-refs" ] && [ ! -L "${dir}/packed-refs" ]; then
    sha="$(awk '$2 == "refs/heads/spec-refresh" { print $1; exit }' "${dir}/packed-refs")"
  fi
  sha="${sha%$'\n'}"
  [[ "${sha}" =~ ^[0-9a-f]{40}$ ]] && printf '%s\n' "${sha}"
}

# gate_repo <work> <sha> <base>: a repository the host made, holding the pushed commit's history copied out of
# origin.git's objects, checked out with no filter configured, and the base's gate paths committed over it. Its
# info/attributes overrides any export-ignore or export-subst in the pushed tree, so `git archive` gives the scorer
# every file the build pushed, as it pushed it.
gate_repo() {
  local work="$1" sha="$2" base="$3" gate="$1/gate" path changed=()
  safe_git init --quiet "${gate}" || return 1
  mkdir -p "${gate}/.git/info"
  printf '* -export-ignore -export-subst\n' >"${gate}/.git/info/attributes"
  printf '%s\n' "${work}/origin.git/objects" >"${gate}/.git/objects/info/alternates"
  safe_git -C "${gate}" update-ref refs/heads/spec-refresh "${sha}" || return 1
  safe_git -C "${gate}" symbolic-ref HEAD refs/heads/spec-refresh || return 1
  safe_git -C "${gate}" repack -a -d -q || return 1
  rm "${gate}/.git/objects/info/alternates"
  safe_git -C "${gate}" reset --quiet --hard || return 1
  for path in "${GATE_FILES[@]}"; do
    ! safe_git -C "${gate}" ls-files --error-unmatch -- "${path}" >/dev/null 2>&1 || changed+=("${path}")
    rm -rf "${gate:?}/${path}"
    git -C "${repo}" cat-file -e "${base}:${path}" 2>/dev/null || continue
    git -C "${repo}" archive "${base}" -- "${path}" | tar -x -C "${gate}" || return 1
    changed+=("${path}")
  done
  [ "${#changed[@]}" -gt 0 ] || return 0
  safe_git -C "${gate}" add -A -f -- "${changed[@]}" || return 1
  safe_git -C "${gate}" diff --cached --quiet \
    || safe_git -C "${gate}" "${NEUTRAL_IDENTITY[@]}" commit --quiet --no-verify -m "backtest: the base's gates"
}

# head_checks <work> <leg-dir> <probes> <base>: the base's gates and the probes on the head the build pushed, offline,
# with a cargo home, advisory database, and target directory the agent never held. Fails, having run no gate, when
# origin.git holds no readable spec-refresh head or the gate repository cannot be built; each step checks its own
# status, since run_leg calls this where errexit does not apply.
head_checks() {
  local work="$1" leg_dir="$2" probes="$3" base="$4" sha step
  sha="$(pushed_head "${work}/origin.git")" || return 1
  gate_repo "${work}" "${sha}" "${base}" || return 1
  mkdir -p "${leg_dir}/tree"
  safe_git -C "${work}/gate" archive "${sha}" | tar -x -C "${leg_dir}/tree" || return 1
  rm -rf "${work}/repo" "${work}/cargo" "${work}/advisory" "${work}/target"
  mv "${work}/gate" "${work}/repo" || return 1
  mkdir -p "${work}/target"
  copy_cargo_home "${work}/cargo" || return 1
  advisory_db_at "${base}" "${work}/advisory" || return 1
  if step="$(gates "${work}" "${label}" "${leg_dir}/gates.log")"; then
    printf '{"result":"pass"}\n' >"${leg_dir}/gates.json"
  else
    jq -n --arg step "${step}" '{result: "fail", failed_step: $step}' >"${leg_dir}/gates.json"
  fi
  if [ "${probes}" != "[]" ]; then
    offline_run "${work}" "${label}" cargo build --quiet --locked --bin xr >>"${leg_dir}/gates.log" 2>&1 \
      && offline_run "${work}" "${label}" python3 -B /opt/backtest/lib/probe.py /target/debug/xr "${probes}" \
        >"${leg_dir}/probes.json" || printf '{}\n' >"${leg_dir}/probes.json"
  fi
}

# run_leg <pr> <leg>: run one leg into results/runs/<pr>/<commit>/<leg>, unless a complete one is there.
run_leg() {
  local pr="$1" leg="$2" base leg_dir work net started status="incomplete" sessions=0 cost=0 n name refused=() key rc
  leg_dir="${results}/runs/${pr}/${commit}/${leg}"
  if jq -e '.status == "complete"' "${leg_dir}/meta.json" >/dev/null 2>&1 && [ ! -s "${leg_dir}/refusals.log" ]; then
    printf '#%s %-8s %s reused\n' "${pr}" "${leg}" "${commit:0:12}"
    return 0
  fi
  wait_for_space
  read -r base _ <<<"$(case_fields "${pr}")"
  # The run this one replaces billed its key too, so the report's spend keeps it.
  jq -c --arg pr "${pr}" --arg commit "${commit}" --arg leg "${leg}" \
    'select(.cost_usd) | {pr: $pr, commit: $commit, leg: $leg, key_title, key_item, cost_usd, started}' \
    "${leg_dir}/meta.json" >>"${results}/spend-replaced.jsonl" 2>/dev/null || true
  rm -rf "${leg_dir}"
  mkdir -p "${leg_dir}"
  started="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  printf '{"status":"incomplete","started":"%s"}\n' "${started}" >"${leg_dir}/meta.json"
  if ! key="$(current_key)"; then
    printf '{"status":"no-key","started":"%s"}\n' "${started}" >"${leg_dir}/meta.json"
    printf '#%s %-8s %s no-key: %s/key-refusals.log lists every key\n' "${pr}" "${leg}" "${commit:0:12}" "${results}"
    return 0
  fi
  work="$(mktemp -d "${cache}/work-${label}-${pr}-${leg}-XXXXXX")"
  net="xr-backtest-${label}-${pr}-${leg}"
  SECONDS=0
  stage "${pr}" "${base}" "${work}"
  start_network "${net}"
  for n in 1 2 3; do
    sessions="${n}"
    rc=0
    session "${work}" "${net}" "${leg%-*}" "${leg_dir}/transcript-${n}" "${OP_ITEMS[key]}" || rc=$?
    cost="$(jq -n --argjson a "${cost}" --argjson b "$(session_cost "${leg_dir}/transcript-${n}.jsonl")" '$a + $b')"
    case "$(api_failure "${leg_dir}/transcript-${n}.jsonl")" in
      key)
        status="api-error"
        printf '%s\t%s\t%s\n' "${OP_ITEMS[key]}" "${OP_TITLES[key]}" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
          >>"${results}/key-refusals.log"
        printf '#%s %-8s the API refused %s for credit, billing, or authentication; later legs take the next key\n' \
          "${pr}" "${leg}" "${OP_TITLES[key]}"
        break
        ;;
      api)
        status="api-error"; break
        ;;
    esac
    [ "${rc}" -eq 0 ] || break
    if [ "${n}" -eq 1 ]; then
      take "${work}/tmp/spec-refresh-decision-record.json" "${leg_dir}/record.json" || break
    else
      take "${work}/tmp/spec-refresh-decision-record.json" "${leg_dir}/record-${n}.json" || break
    fi
    if [ "${leg}" != "build" ]; then
      status="complete"
      break
    fi
    if state_has "${work}" '[.comments[][] | select(.body | startswith("<!-- spec-refresh:progress reconciled"))] | length > 0'; then
      status="complete"
      break
    fi
    state_has "${work}" '[.pull.labels[].name] | index("spec-refresh:needs-brett")' || break
    "${backtest}/lib/answer.py" "${work}/stub/state.json" "${work}/tmp/spec-refresh-decision-record.json" \
      <(jq --argjson pr "${pr}" '.cases[] | select(.pr == $pr)' "${expected}") \
      <(git -C "${repo}" show "$(dev_commit):endpoint-decisions.json") || break
  done
  # A timeout kills the docker client, not its container, so the container goes before the host reads its mounts.
  docker rm -f "${net}-agent" >/dev/null 2>&1 || true
  stop_network "${net}" "${leg_dir}/proxy.log"
  for name in writes.jsonl refusals.log graphql.log egress.log state.json; do
    take "${work}/stub/${name}" "${leg_dir}/${name}" || refused+=("stub/${name}: not a regular file")
  done
  [ "${#refused[@]}" -eq 0 ] || printf '%s\n' "${refused[@]}" >>"${leg_dir}/refusals.log"
  if [ "${leg}" = "build" ] && [ "${status}" = "complete" ]; then
    jq -r '.pull.body' "${leg_dir}/state.json" >"${leg_dir}/pr-body.md"
    head_checks "${work}" "${leg_dir}" "$(case_probes "${pr}")" "${base}" || status="gate-not-run"
  fi
  rm -rf "${work}"
  if redact_keys "${leg_dir}"; then
    status="key-in-output"
  fi
  jq -n --arg status "${status}" --arg started "${started}" --argjson elapsed "${SECONDS}" --argjson cost "${cost}" \
    --arg commit "${commit}" --arg model "${model}" --argjson sessions "${sessions}" \
    --arg key_item "${OP_ITEMS[key]}" --arg key_title "${OP_TITLES[key]}" \
    '{status: $status, started: $started, elapsed_s: $elapsed, cost_usd: $cost, skill_commit: $commit, model: $model,
      sessions: $sessions, key_item: $key_item, key_title: $key_title}' >"${leg_dir}/meta.json"
  printf '#%s %-8s %s %dm%02ds %s\n' "${pr}" "${leg}" "${commit:0:12}" $((SECONDS / 60)) $((SECONDS % 60)) "${status}"
}
