#!/usr/bin/env bash
# Replay past spec-refresh runs in isolated containers and score their decisions against expected.json.
#
# Usage: run.sh <case|all> [--phase decide|build] [--skill-ref <commit>]
#
#   <case>        a refresh PR number expected.json holds, such as 794, or `all` for every case
#   --phase       decide: the two decision-only runs; build: the build run alone. With neither, the two decision-only
#                 runs, then the build when their records agree.
#   --skill-ref   the commit whose skill and AGENTS.md spec-refresh sections the replays read (default: HEAD). The
#                 model is the one references/task-setup.md names at this checkout's HEAD, whatever --skill-ref names.
#
# Each case is prepared first (prep.sh). Results land under <repo>/.context/backtest/: runs/<case>/<skill-commit>/<leg>/
# for each run, logs/ for prep, and report.md from score.py. A complete run for the same case, leg, and skill commit is
# reused, so running the same command again after an interruption carries on where it stopped. Four replays run at once.
#
# Exit codes: 0 = no verdict is wrong; 1 = a verdict is wrong; 2 = a missing prerequisite, a harness-broken case, a run
# that did not finish, or a harness error the scorer met, each named on stderr.

# shellcheck disable=SC2154 # lib/common.sh assigns backtest, repo, cache, and expected
set -euo pipefail

# shellcheck source=lib/common.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib/common.sh"
# shellcheck source=lib/replay.sh
. "${backtest}/lib/replay.sh"

# The 1Password items holding an Anthropic API key, named by UUIDs a rename leaves unchanged, in the order replays use
# them. A key serves until the API refuses it for credit, billing, or authentication; results/key-refusals.log records
# that, and later legs take the next key.
OP_ITEMS=(urjt6witd6jx3luz7gek2adexq g6db544ogbatqdfpst3eszpu4i hdxkialtxcleewsuzvijprybwq)
OP_TITLES=("Anthropic API Key - Meum" "Anthropic API Key - Streams" "Anthropic API Key - Personal")
OP_FIELD="credential"
PARALLEL=4
op_scripts="${HOME}/.claude/skills/1password/scripts"
results="${repo}/.context/backtest"
label="run-$$"

usage() {
  awk 'NR > 1 && /^#/ {sub(/^# ?/, ""); print; next} NR > 1 {exit}' "$0"
}

target="" phase="" skill_ref="HEAD"
while [ "$#" -gt 0 ]; do
  case "$1" in
    --phase)
      [ "${2:-}" = decide ] || [ "${2:-}" = build ] || die "--phase takes decide or build, not '${2:-}'"
      phase="$2"
      shift 2
      ;;
    --skill-ref)
      [ -n "${2:-}" ] || die "--skill-ref takes a commit"
      skill_ref="$2"
      shift 2
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    -*) die "unknown flag $1; run.sh --help lists the flags" ;;
    *)
      [ -z "${target}" ] || die "run.sh takes one case or \`all\`, given '${target}' and '$1'"
      target="$1"
      shift
      ;;
  esac
done
[ -n "${target}" ] || {
  usage >&2
  exit 2
}

# Every prerequisite is checked before any prep, and every missing one is named at once.
mkdir -p "${cache}"
problems=()
command -v jq >/dev/null || problems+=("jq: not on PATH; install it")
command -v gh >/dev/null || problems+=("gh: not on PATH; prep reads the pull requests the bases' revisit triggers name")
if ! docker info >/dev/null 2>&1; then
  problems+=("docker: the daemon is not reachable; start it (systemctl --user start docker)")
elif ! grep -q 'name=rootless' < <(docker info --format '{{.SecurityOptions}}' 2>/dev/null); then
  problems+=("docker: the daemon runs as root; a replay writes its mounts as number 0, which is this account only under rootless Docker (dockerd-rootless-setuptool.sh install)")
fi
command -v claude >/dev/null || problems+=("claude: Claude Code is not on PATH; the replay image copies its binary")
ce_plugin >/dev/null || problems+=("compound-engineering: no plugin under ~/.claude/plugins/cache; install it in Claude Code")
if [ ! -x "${op_scripts}/get_item.sh" ]; then
  problems+=("1Password: the 1password skill's scripts are not at ${op_scripts}")
else
  for i in "${!OP_ITEMS[@]}"; do
    op_error="$("${op_scripts}/get_item.sh" "${OP_ITEMS[i]}" 2>&1 >/dev/null)" && continue
    if grep -q "isn't an item" <<<"${op_error}"; then
      problems+=("1Password: no item ${OP_ITEMS[i]} ('${OP_TITLES[i]}'); it holds an Anthropic API key in its ${OP_FIELD} field")
    else
      problems+=("1Password: the lookup of ${OP_ITEMS[i]} ('${OP_TITLES[i]}') failed: $(grep -m1 . <<<"${op_error}" | sed -E 's/^\[ERROR\] [0-9/]+ [0-9:]+ //')")
    fi
  done
fi
free="$(free_gb)"
[ "${free:-0}" -ge "${MIN_FREE_GB}" ] || problems+=("disk: ${free:-0} GB free under ${cache}; free at least ${MIN_FREE_GB} GB")
run_start=".claude/skills/spec-refresh/references/run-start.md"
if ! commit="$(git -C "${repo}" rev-parse --verify --quiet "${skill_ref}^{commit}")"; then
  problems+=("--skill-ref ${skill_ref}: not a commit in ${repo}")
elif ! grep -q SPEC_REFRESH_BACKTEST < <(git -C "${repo}" show "${commit}:${run_start}" 2>/dev/null); then
  first="$(git -C "${repo}" log --format=%h --reverse -S SPEC_REFRESH_BACKTEST -- "${run_start}" | head -n1)"
  problems+=("--skill-ref ${skill_ref}: ${run_start} does not document SPEC_REFRESH_BACKTEST; the first commit that does is ${first:-none on this checkout}")
else
  setup="$(git -C "${repo}" show "${commit}:.claude/skills/spec-refresh/references/task-setup.md")"
  prompt="$(awk '/^- \*\*Prompt:\*\*/ {p = 1; next} p && /^  ```text/ {t = 1; next} t && /^  ```/ {exit}
    t {sub(/^  /, ""); print}' <<<"${setup}")"
  [ -n "${prompt}" ] || problems+=("--skill-ref ${skill_ref}: references/task-setup.md names no prompt")
  if [ "${commit}" = "$(git -C "${repo}" rev-parse HEAD)" ] && [ -n "$(git -C "${repo}" status --porcelain -- \
    .claude/skills/spec-refresh ':!.claude/skills/spec-refresh/backtest' AGENTS.md)" ]; then
    problems+=("--skill-ref ${skill_ref}: the skill or AGENTS.md has uncommitted changes, and a run replays the commit; commit them first")
  fi
fi
# The replay model is the production task's, as this checkout's HEAD names it, so a run at an older --skill-ref
# changes the skill alone.
model="$(grep -m1 -oP '^- \*\*Model:\*\*.*?\(`\K[^`]+' \
  < <(git -C "${repo}" show HEAD:.claude/skills/spec-refresh/references/task-setup.md 2>/dev/null) || true)"
[ -n "${model}" ] || problems+=("HEAD's .claude/skills/spec-refresh/references/task-setup.md names no model")
if [ "${target}" = all ]; then
  cases="$(all_cases)"
elif jq -e --argjson pr "${target}" 'any(.cases[]; .pr == $pr)' "${expected}" >/dev/null 2>&1; then
  cases="${target}"
else
  problems+=("case ${target}: not in expected.json; cases: $(all_cases | paste -sd ' ')")
fi
if [ "${#problems[@]}" -gt 0 ]; then
  printf 'run.sh: %s\n' "${problems[@]}" >&2
  exit 2
fi

# descendants <pid>: every process under <pid>, deepest first, so a docker client goes before the leg that started it.
descendants() {
  local child
  for child in $(pgrep -P "$1"); do
    [ "${child}" != "${BASHPID}" ] || continue
    descendants "${child}"
    echo "${child}"
  done
}

cleanup() {
  trap - EXIT INT TERM
  local pids
  pids="$(descendants $$)"
  xargs -r kill <<<"${pids}" 2>/dev/null || true
  wait 2>/dev/null || true
  docker ps -aq --filter "label=xr-backtest=${label}" | xargs -r docker rm -f >/dev/null 2>&1 || true
  docker network ls -q --filter "label=xr-backtest=${label}" | xargs -r docker network rm >/dev/null 2>&1 || true
  rm -rf "${cache}/work-${label}-"*
}
trap cleanup EXIT
trap 'exit 130' INT TERM

ensure_image
mkdir -p "${results}/logs"
fifo="${cache}/slots-${label}"
mkfifo "${fifo}"
exec 3<>"${fifo}"
rm -f "${fifo}"
for _ in $(seq "${PARALLEL}"); do echo >&3; done

# in_slot <command...>: run under errexit in a background job while holding one of the PARALLEL slots. Its status is
# in $slot_status, since a caller that tested it would switch errexit off inside it.
in_slot() {
  slot_status=0
  read -r -u 3
  "$@" &
  wait "$!" || slot_status=$?
  echo >&3
}

leg_dir() {
  echo "${results}/runs/$1/$2/$3"
}

# complete <pr> <commit> <leg>: the leg finished, and no stub refused a call, which a rerun after the stub's fix repeats.
complete() {
  local dir
  dir="$(leg_dir "$1" "$2" "$3")"
  jq -e '.status == "complete"' "${dir}/meta.json" >/dev/null 2>&1 && [ ! -s "${dir}/refusals.log" ]
}

# reuse_build <pr>: copy an earlier skill commit's build when its decision record matches this commit's and it scored
# no wrong verdict (KTD7).
reuse_build() {
  local pr="$1" earlier dir dest
  for dir in "${results}/runs/${pr}"/*/; do
    earlier="$(basename "${dir}")"
    if [ "${earlier}" = "${commit}" ] || ! complete "${pr}" "${earlier}" build; then
      continue
    fi
    jq -e '(.wrongs | length) == 0 and all(.verdicts[]; .verdict != "wrong")' "${dir}score.json" >/dev/null 2>&1 \
      || continue
    "${backtest}/lib/agree.py" "${expected}" "${repo}" "${pr}" "$(leg_dir "${pr}" "${commit}" decide-1)/record.json" \
      "${dir}decide-1/record.json" >/dev/null 2>&1 || continue
    dest="$(leg_dir "${pr}" "${commit}" build)"
    rm -rf "${dest}" "${dest}.tmp"
    cp -a "${dir}build" "${dest}.tmp"
    mv "${dest}.tmp" "${dest}"
    printf '#%s %-8s %s reused from %s\n' "${pr}" build "${commit:0:12}" "${earlier:0:12}"
    return 0
  done
  return 1
}

case_worker() {
  local pr="$1" one two
  echo "#${pr} prep: log in ${results}/logs/prep-${pr}.log"
  in_slot "${backtest}/prep.sh" "${pr}" >"${results}/logs/prep-${pr}.log" 2>&1
  if [ "${slot_status}" -ne 0 ]; then
    echo "#${pr} prep failed: $(tail -n1 "${results}/logs/prep-${pr}.log")" >&2
    return 1
  fi
  if [ "${phase}" != build ]; then
    in_slot run_leg "${pr}" decide-1 &
    one=$!
    in_slot run_leg "${pr}" decide-2 &
    two=$!
    wait "${one}" "${two}" || true
  fi
  [ "${phase}" != decide ] || return 0
  if [ -z "${phase}" ]; then
    complete "${pr}" "${commit}" decide-1 && complete "${pr}" "${commit}" decide-2 || return 0
    if ! "${backtest}/lib/agree.py" "${expected}" "${repo}" "${pr}" \
      "$(leg_dir "${pr}" "${commit}" decide-1)/record.json" "$(leg_dir "${pr}" "${commit}" decide-2)/record.json" \
      >"${results}/logs/disagree-${pr}.log"; then
      echo "#${pr} build skipped: the decision records disagree ($(wc -l <"${results}/logs/disagree-${pr}.log") items)"
      return 0
    fi
    complete "${pr}" "${commit}" build || reuse_build "${pr}" || in_slot run_leg "${pr}" build
  else
    in_slot run_leg "${pr}" build
  fi
}

workers=()
for pr in ${cases}; do
  case_worker "${pr}" &
  workers+=("$!")
done
failed=0
for worker in "${workers[@]}"; do
  wait "${worker}" || failed=1
done

legs=(decide-1 decide-2 build)
[ "${phase}" != decide ] || legs=(decide-1 decide-2)
[ "${phase}" != build ] || legs=(build)
for pr in ${cases}; do
  for name in "${legs[@]}"; do
    dir="$(leg_dir "${pr}" "${commit}" "${name}")"
    if [ -s "${dir}/refusals.log" ]; then
      echo "#${pr} ${name}: a stub refused a call ($(head -n1 "${dir}/refusals.log")); extend the stub and run the case again" >&2
      failed=1
    elif [ -d "${dir}" ] && ! complete "${pr}" "${commit}" "${name}"; then
      echo "#${pr} ${name}: incomplete; transcript and container log in ${dir}" >&2
      failed=1
    fi
  done
done

status=0
"${backtest}/score.py" "${results}" || status=$?
[ "${failed}" -eq 0 ] || status=2
exit "${status}"
