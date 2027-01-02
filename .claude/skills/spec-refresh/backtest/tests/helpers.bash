# Shared by the backtest suites: paths, a gh stub state and bare origin built by hand, and the skips for suites that
# need xurl-rs history or a Docker daemon.

BACKTEST="$(cd "$BATS_TEST_DIRNAME/.." && pwd)"
REPO_ROOT="$(git -C "$BACKTEST" rev-parse --show-toplevel)"
R=brettdavies/xurl-rs

# make_stub <dir>: a gh stub state for refresh PR #794 whose bare origin holds dev and spec-refresh, as prep leaves it.
make_stub() {
  local dir="$1" src="$1/src"
  mkdir -p "$dir"
  git init --quiet --bare "$dir/origin.git"
  git init --quiet "$src"
  git -C "$src" -c user.name=t -c user.email=t@t commit --quiet --allow-empty -m base
  git -C "$src" branch -M dev
  git -C "$src" push --quiet "$dir/origin.git" dev
  git -C "$src" checkout --quiet -b spec-refresh
  git -C "$src" -c user.name=t -c user.email=t@t commit --quiet --allow-empty -m "feat(spec): refresh"
  git -C "$src" push --quiet "$dir/origin.git" spec-refresh
  printf '{"openapi": "3.0.0", "info": {"version": "2.999"}}\n' >"$dir/upstream.json"
  jq -n --arg head "$(git -C "$src" rev-parse HEAD)" '{
    login: "brettdavies",
    pull: {number: 794, title: "feat(spec): refresh vendored X API spec to upstream 2.999", body: "### Drift detail\n",
           state: "open", draft: false, merged_at: null, auto_merge: null, labels: [],
           user: {login: "github-actions[bot]"}, html_url: "https://github.com/brettdavies/xurl-rs/pull/794",
           head: {ref: "spec-refresh", sha: $head, repo: {full_name: "brettdavies/xurl-rs"}},
           base: {ref: "dev", repo: {full_name: "brettdavies/xurl-rs"}}},
    files: ["crates/xdk/vendor/x-api-openapi.json"], comments: {}, issues: [], events: {},
    required_checks: ["ci / Fmt, clippy"]}' >"$dir/state.json"
  touch "$dir/writes.jsonl" "$dir/refusals.log" "$dir/graphql.log" "$dir/egress.log"
  export XR_BACKTEST_STUB="$dir" XR_BACKTEST_ORIGIN="$dir/origin.git"
}

needs_history() {
  local commit
  for commit in "$@"; do
    git -C "$REPO_ROOT" cat-file -e "${commit}^{commit}" 2>/dev/null \
      || skip "needs xurl-rs history: ${commit:0:12} is not in this checkout"
  done
}

# Container suites need the daemon and the host install the replay image copies: Claude Code and the plugin.
needs_docker() {
  docker info >/dev/null 2>&1 || skip "needs a reachable Docker daemon"
  command -v claude >/dev/null || skip "needs Claude Code on PATH, which the replay image copies"
  compgen -G "$HOME/.claude/plugins/cache/every-marketplace/compound-engineering/*/" >/dev/null \
    || skip "needs the compound-engineering plugin, which the replay image copies"
}
