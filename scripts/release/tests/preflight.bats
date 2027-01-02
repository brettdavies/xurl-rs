#!/usr/bin/env bats
#
# scripts/release/preflight.sh's smoke and multi-app gates, offline: how they
# address the token store, never what X answers. `xr` is a stub that logs each
# call with the store's state at that moment and writes a store the way xr's
# registration commands do, `cargo` and the 1Password reader are stubs, and HOME
# and TMPDIR sit under the test's own directory.
#
# The canon-drift gate runs against a stubbed `gh` that serves a tarball of a
# fixture tree, whose check-canonical-drift.sh prints canned records: the tests
# hold how the gate fetches, runs, and reads that check, never canon's own
# verdicts.

setup() {
  REPO_ROOT="$(cd "$BATS_TEST_DIRNAME/../../.." && pwd)"
  T="$BATS_TEST_TMPDIR"
  JQ="$(command -v jq || command -v jaq)"
  mkdir -p "$T/bin" "$T/op" "$T/home/tmp"

  if ! command -v jaq >/dev/null; then
    printf '#!/usr/bin/env bash\nexec "%s" "$@"\n' "$JQ" >"$T/bin/jaq"
  fi

  cat >"$T/bin/xr" <<'EOF'
#!/usr/bin/env bash
store="${XURL_TOKEN_STORE:?}"
printf 'store=%s default=%s dev_without_oauth2=%s prod_without_oauth2=%s args=%s\n' "$store" \
  "$(yq '.default_app' "$store" 2>/dev/null)" \
  "$(yq '.apps.bird_dev.oauth2_tokens == null' "$store" 2>/dev/null)" \
  "$(yq '.apps.bird_prod.oauth2_tokens == null' "$store" 2>/dev/null)" "$*" >>"$STUB_XR_LOG"
line="$store $*"
if [[ -n "${STUB_XR_FAIL:-}" && "$line" == $STUB_XR_FAIL ]]; then
  echo "stub: refused by the test" >&2
  exit 1
fi
if [[ -n "${STUB_XR_HANG:-}" && "$line" == $STUB_XR_HANG ]]; then
  : >"$STUB_XR_LOG.hung"
  exec sleep 30
fi
# Makes a link to STUB_XR_LINK_TO where the smoke gate's empty home was, once
# that gate has shredded it.
if [[ -n "${STUB_XR_LINK_AT:-}" && "$line" == $STUB_XR_LINK_AT ]]; then
  ln -s "$STUB_XR_LINK_TO" "$(sed -n 's|^store=\(.*/xr-smoke-empty-[^/]*\)/.*|\1|p' "$STUB_XR_LOG" | head -n 1)"
fi
app=""
args=("$@")
for ((i = 0; i < ${#args[@]}; i++)); do
  [[ "${args[i]}" == --app ]] && app="${args[i + 1]}"
done
# As xr does under --output json: a run X answered prints its document on
# stdout and closes stderr with a status document; a refusal prints its
# envelope on stderr.
answered() {
  echo "$1"
  echo '{"status":"ok","cost":{"usd":0.005}}' >&2
}
refused() {
  echo "$1" >&2
  exit "$2"
}
case "$*" in
  "auth apps add "*)
    mkdir -p "$(dirname "$store")"
    touch "$store"
    NAME="$4" yq -i '.apps[strenv(NAME)] = {} | .default_app = (.default_app // strenv(NAME))' "$store"
    ;;
  "auth app "*) APP="$app" yq -i '.apps[strenv(APP)].bearer = "stub"' "$store" ;;
  "auth oauth1 "*) APP="$app" yq -i '.apps[strenv(APP)].oauth1 = {"consumer_key": "stub"}' "$store" ;;
  "whoami --app bird_dev --output json")
    if [ -n "${STUB_XR_FAIL_WINDOW:-}" ]; then
      echo "stub: refused by the test" >&2
      exit 1
    fi
    answered '{"data":{"username":"stub"}}'
    ;;
  "whoami --auth app "*) refused '{"reason":"auth-method-mismatch"}' 2 ;;
  "whoami --app bird_prod --auth oauth1 "*) refused '{"reason":"auth-required","message":"TokenNotFound"}' 77 ;;
  "whoami --app bird_prod --output json")
    if [ "$(yq '.apps.bird_prod.oauth2_tokens == null' "$store")" = true ]; then
      refused '{"reason":"auth-method-mismatch"}' 2
    fi
    answered '{"data":{"username":"stub"}}'
    ;;
  "search x "*) refused '{"other_apps_with_creds":["bird_dev"]}' 2 ;;
  whoami*) answered '{"data":{"username":"stub"}}' ;;
  search*) answered '{"data":[{"id":"1"}]}' ;;
  media*) answered '{"data":{"id":"9"}}' ;;
esac
EOF

  cat >"$T/bin/cargo" <<'EOF'
#!/usr/bin/env bash
echo "cargo store=${XURL_TOKEN_STORE-unset} $*" >>"$STUB_XR_LOG"
if [[ -n "${STUB_CARGO_HANG:-}" && "$*" == $STUB_CARGO_HANG ]]; then
  : >"$STUB_XR_LOG.hung"
  exec sleep 30
fi
if [[ -n "${STUB_CARGO_RM_GIT_LINK:-}" && "$(basename "$PWD")" == prev ]]; then
  rm -f "$PWD/.git"
fi
EOF

  cat >"$T/op/read_field.sh" <<'EOF'
#!/usr/bin/env bash
echo "$1|$2" >>"$STUB_OP_LOG"
[ -z "${STUB_OP_FAIL:-}" ] || exit 1
echo "stub-value"
EOF
  chmod +x "$T"/bin/* "$T/op/read_field.sh"
}

refute_in() {
  ! grep -q -e "$1" "$2"
}

teardown() {
  [[ -z "${OUTSIDE_TMP:-}" ]] || rm -rf -- "$OUTSIDE_TMP"
}

preflight() {
  cd "${PF_REPO:-$REPO_ROOT}" && HOME="${PF_HOME:-$T/home}" TMPDIR="${PF_TMPDIR:-${PF_HOME:-$T/home}/tmp}" BIN_PATH="$T/bin/xr" OP_SKILL="$T/op" \
    PATH="$T/bin:$PATH" STUB_XR_LOG="$T/xr.log" STUB_OP_LOG="$T/op.log" \
    run bash scripts/release/preflight.sh "$@"
}

# A store in the directory layout, as xr keeps it at ~/.xurl/auth.yml: both
# apps hold an OAuth2 login, and the default is the prod app.
named_store() {
  mkdir -p "$1/.xurl"
  yq -n '.default_app = "bird_prod"
    | .apps.bird_dev.oauth2_tokens.someone = {"type": "oauth2"}
    | .apps.bird_dev.default_user = "someone"
    | .apps.bird_prod.oauth2_tokens.someone = {"type": "oauth2"}' >"$1/.xurl/auth.yml"
  chmod 600 "$1/.xurl/auth.yml"
}

@test "a store --smoke-home names in the directory layout is the one both gates run against, and both leave it as found" {
  named_store "$T/home"
  cp -p "$T/home/.xurl/auth.yml" "$T/before.yml"
  for gate in smoke multi-app; do
    preflight --smoke-home "$T/home" --no-cleanup "$gate"
    [ "$status" -eq 0 ]
  done
  cmp "$T/before.yml" "$T/home/.xurl/auth.yml"
  [ ! -e "$T/home/.xurl/auth.yml.bak" ]
  [ -z "$(find "$T/home/tmp" -name 'xr-preflight-*')" ]
  refute_in "OAuth2 (" "$T/op.log"
  grep -q "^store=$T/home/.xurl/auth.yml default=default .*args=search x " "$T/xr.log"
  grep -q "^store=$T/home/.xurl/auth.yml default=bird_prod dev_without_oauth2=false prod_without_oauth2=true args=whoami --app bird_prod --output json" "$T/xr.log"
  grep -q "^store=$T/home/.xurl/auth.yml default=bird_prod dev_without_oauth2=true prod_without_oauth2=false args=whoami --app bird_dev --output json" "$T/xr.log"
  [ "$(grep -vc -e "^store=$T/home/.xurl/auth.yml " -e "^store=$T/home/tmp/" -e '^cargo ' "$T/xr.log" || true)" -eq 0 ]
}

@test "a store with no default app has none after the smoke gate" {
  named_store "$T/home"
  yq -i 'del(.default_app)' "$T/home/.xurl/auth.yml"
  cp -p "$T/home/.xurl/auth.yml" "$T/before.yml"
  preflight --smoke-home "$T/home" --no-cleanup smoke
  [ "$status" -eq 0 ]
  grep -q "^store=$T/home/.xurl/auth.yml default=default .*args=search x " "$T/xr.log"
  cmp "$T/before.yml" "$T/home/.xurl/auth.yml"
}

@test "a call that fails inside the multi-app window leaves the store as found" {
  named_store "$T/home"
  cp -p "$T/home/.xurl/auth.yml" "$T/before.yml"
  STUB_XR_FAIL_WINDOW=1 preflight --smoke-home "$T/home" --no-cleanup multi-app
  grep -q "^store=$T/home/.xurl/auth.yml default=bird_prod dev_without_oauth2=true prod_without_oauth2=false args=whoami --app bird_dev --output json" "$T/xr.log"
  cmp "$T/before.yml" "$T/home/.xurl/auth.yml"
  [ ! -e "$T/home/.xurl/auth.yml.bak" ]
}

@test "a --smoke-home that holds no store refuses naming the path it read, calls nothing, and is not shredded" {
  for gate in smoke multi-app; do
    mkdir -p "$T/home/named"
    echo keep >"$T/home/named/notes.txt"
    preflight --smoke-home "$T/home/named" "$gate"
    [ "$status" -eq 2 ]
    [[ "$output" == *"no token store at $T/home/named/.xurl/auth.yml"* ]]
    [ ! -e "$T/xr.log" ]
    [ ! -e "$T/op.log" ]
    [ -z "$(find "$T/home/tmp" -name 'xr-preflight-*')" ]
    [ "$(cat "$T/home/named/notes.txt")" = keep ]
  done
}

@test "a single-file store at <home>/.xurl is not read as the store, and is left alone" {
  yq -n '.default_app = "bird_prod"' >"$T/home/.xurl"
  cp -p "$T/home/.xurl" "$T/before.yml"
  preflight --smoke-home "$T/home" --no-cleanup smoke
  [ "$status" -eq 2 ]
  [[ "$output" == *"no token store at $T/home/.xurl/auth.yml"* ]]
  [ ! -e "$T/xr.log" ]
  cmp "$T/before.yml" "$T/home/.xurl"
}

@test "a store the gate seeds is written in the directory layout, through the store path xr takes" {
  preflight --no-cleanup smoke
  [ "$status" -eq 0 ]
  seeded=$(find "$T/home/tmp" -maxdepth 1 -name 'xr-preflight-*')
  [ -n "$seeded" ]
  [ -f "$seeded/.xurl/auth.yml" ]
  [ "$(yq '.apps | keys | join(",")' "$seeded/.xurl/auth.yml")" = "bird_dev,bird_prod" ]
  [ "$(yq '.default_app' "$seeded/.xurl/auth.yml")" = bird_dev ]
  refute_in "^store=$seeded/.xurl " "$T/xr.log"
  grep -q "^cargo store=$seeded/.xurl/auth.yml test -p xdk-rs --test all live_smoke:: -- --ignored$" "$T/xr.log"
}

@test "a store the gate seeds is shredded on exit unless --no-cleanup is given" {
  preflight smoke
  [ "$status" -eq 0 ]
  [ -z "$(find "$T/home/tmp" -maxdepth 1 -name 'xr-preflight-*')" ]
}

@test "a seed 1Password cannot serve skips the gate with the reason, makes no home, and calls no xr" {
  for gate in smoke multi-app; do
    : >"$T/op.log"
    STUB_OP_FAIL=1 preflight "$gate"
    [ "$status" -eq 0 ]
    [[ "$output" == *"$gate gates: 1Password gave no value for the seed's dev_cid"* ]]
    [ "$(grep -c . "$T/op.log")" -eq 12 ]
  done
  [ -z "$(find "$T/home/tmp" -maxdepth 1 -name 'xr-preflight-*')" ]
  [ ! -s "$T/xr.log" ]
}

@test "a seed on a machine without the 1password skill skips, naming where it looked" {
  rm "$T/op/read_field.sh"
  preflight smoke
  [ "$status" -eq 0 ]
  [[ "$output" == *"smoke gates: 1Password gave no value for the seed's dev_cid: read_field.sh names why above, or no 1password skill is installed at $T/op"* ]]
  [ ! -s "$T/xr.log" ]
}

@test "under --smoke-home, a 1Password read that comes back empty skips its own checks and the rest run" {
  named_store "$T/home"
  STUB_OP_FAIL=1 preflight --smoke-home "$T/home" smoke
  [ "$status" -eq 0 ]
  [[ "$output" == *"Bearer env one-shot: 1Password gave no value for the dev app's bearer token"* ]]
  [[ "$output" == *"✓ Bearer stored (per-app)"* ]]
  STUB_OP_FAIL=1 preflight --smoke-home "$T/home" multi-app
  [ "$status" -eq 0 ]
  [[ "$output" == *"First-registered default and promotion idempotence: 1Password gave no value for the fresh store's dev_cid"* ]]
  [[ "$output" == *"✓ Auth-error envelope surfaces TokenNotFound"* ]]
  [ -z "$(find "$T/home/tmp" -maxdepth 1 \( -name 'xr-smoke-empty-*' -o -name 'xr-multi-fresh-*' \))" ]
  refute_in "args=auth " "$T/xr.log"
}

# gate_dirs_left: the directories a gate made under TMPDIR that no gate removed.
gate_dirs_left() {
  find "$T/home/tmp" -maxdepth 1 \( -name 'xr-preflight-*' -o -name 'xr-smoke-empty-*' -o -name 'xr-multi-fresh-*' -o -name 'xr-api-empty-*' -o -name 'xr-api-??????' \)
}

@test "a smoke gate whose command fails partway shreds its own directory and the home it seeded" {
  STUB_XR_FAIL='*/xr-smoke-empty-*' preflight smoke
  [ "$status" -ne 0 ]
  grep -q "^store=$T/home/tmp/xr-smoke-empty-[^/]*/\.xurl/auth\.yml .*args=search rust " "$T/xr.log"
  [ -z "$(gate_dirs_left)" ]
}

@test "a gate that fails partway still shreds its own directory under --no-cleanup, and keeps only the home it seeded" {
  STUB_XR_FAIL='*/xr-smoke-empty-*' preflight --no-cleanup smoke
  [ "$status" -ne 0 ]
  grep -q "^store=$T/home/tmp/xr-smoke-empty-[^/]*/\.xurl/auth\.yml " "$T/xr.log"
  [ -z "$(find "$T/home/tmp" -maxdepth 1 -name 'xr-smoke-empty-*')" ]
  [ -f "$(find "$T/home/tmp" -maxdepth 1 -name 'xr-preflight-*')/.xurl/auth.yml" ]
}

@test "a multi-app gate whose command fails partway shreds the store it seeded and leaves the --smoke-home it was given" {
  named_store "$T/home/named"
  echo keep >"$T/home/named/notes.txt"
  cp -p "$T/home/named/.xurl/auth.yml" "$T/before.yml"
  STUB_XR_FAIL='*/xr-multi-fresh-*/.xurl/auth.yml auth oauth1 *' preflight --smoke-home "$T/home/named" multi-app
  [ "$status" -ne 0 ]
  grep -q "^store=$T/home/tmp/xr-multi-fresh-[^/]*/\.xurl/auth\.yml .*args=auth oauth1 " "$T/xr.log"
  [ -z "$(gate_dirs_left)" ]
  cmp "$T/before.yml" "$T/home/named/.xurl/auth.yml"
  [ ! -e "$T/home/named/.xurl/auth.yml.bak" ]
  [ "$(cat "$T/home/named/notes.txt")" = keep ]
}

# The api-contract gate adds a worktree of the previous tag to the repository it
# runs in, so these tests run it in a throwaway one: a copy of the scripts and a
# single tag. Its stubbed cargo builds nothing, so the gate's next command, the
# previous release's xr, is the one that fails.
api_repo() {
  PF_REPO="$T/repo"
  mkdir -p "$PF_REPO/scripts"
  cp -R "$REPO_ROOT/scripts/release" "$PF_REPO/scripts/release"
  git -C "$PF_REPO" init --quiet
  git -C "$PF_REPO" config user.name test
  git -C "$PF_REPO" config user.email test@example.invalid
  git -C "$PF_REPO" config commit.gpgsign false
  git -C "$PF_REPO" config tag.gpgsign false
  git -C "$PF_REPO" add -A
  git -C "$PF_REPO" commit --quiet -m base
  git -C "$PF_REPO" tag v0.0.0
}

# worktrees_left: the worktrees of the throwaway repository beyond its own.
worktrees_left() {
  git -C "$PF_REPO" worktree list --porcelain | grep -c '^worktree ' | awk '{print $1 - 1}'
}

@test "an api-contract gate whose command fails partway removes its worktree and its directory" {
  api_repo
  preflight --tag v0.0.0 api-contract
  [ "$status" -ne 0 ]
  grep -q '^cargo .* build --release --bin xr$' "$T/xr.log"
  [ -z "$(gate_dirs_left)" ]
  [ "$(worktrees_left)" -eq 0 ]
  [ -z "$(find "$PF_REPO/.git/worktrees" -mindepth 1 -maxdepth 1 2>/dev/null)" ]
}

# Without its .git link the worktree fails git's validation, so `git worktree
# remove` refuses it and only the prune after the directory goes drops the entry.
@test "an api-contract gate that fails once its worktree has lost its .git link leaves no registration" {
  api_repo
  STUB_CARGO_RM_GIT_LINK=1 preflight --tag v0.0.0 api-contract
  [ "$status" -ne 0 ]
  [ -z "$(gate_dirs_left)" ]
  [ "$(worktrees_left)" -eq 0 ]
  [ -z "$(find "$PF_REPO/.git/worktrees" -mindepth 1 -maxdepth 1 2>/dev/null)" ]
}

# The run gets its own session, so the signal reaches the whole group and not
# the test runner. SIGINT is left out: a background job of this shell starts with
# it ignored, and bash cannot trap what it inherited as ignored.
@test "a SIGTERM that ends a gate mid-run shreds the directory it made and the home it seeded" {
  command -v setsid >/dev/null || skip "setsid is not installed"
  cd "$REPO_ROOT"
  HOME="$T/home" TMPDIR="$T/home/tmp" BIN_PATH="$T/bin/xr" OP_SKILL="$T/op" PATH="$T/bin:$PATH" \
    STUB_XR_LOG="$T/xr.log" STUB_OP_LOG="$T/op.log" STUB_XR_HANG='*/xr-smoke-empty-*' \
    setsid bash -c 'echo $$ >"$1"; shift; exec bash scripts/release/preflight.sh "$@"' _ "$T/pgid" smoke >"$T/out" 2>&1 &
  run_pid=$!
  for _ in $(seq 100); do
    [ -e "$T/xr.log.hung" ] && break
    sleep 0.1
  done
  [ -e "$T/xr.log.hung" ]
  [ -n "$(gate_dirs_left)" ]
  kill -TERM -- "-$(cat "$T/pgid")"
  wait "$run_pid" || true
  [ -z "$(gate_dirs_left)" ]
}

@test "a SIGTERM that ends an api-contract gate mid-build removes its worktree and its directory" {
  command -v setsid >/dev/null || skip "setsid is not installed"
  api_repo
  cd "$PF_REPO"
  HOME="$T/home" TMPDIR="$T/home/tmp" BIN_PATH="$T/bin/xr" OP_SKILL="$T/op" PATH="$T/bin:$PATH" \
    STUB_XR_LOG="$T/xr.log" STUB_OP_LOG="$T/op.log" STUB_CARGO_HANG='build *' \
    setsid bash -c 'echo $$ >"$1"; shift; exec bash scripts/release/preflight.sh "$@"' _ "$T/pgid" --tag v0.0.0 api-contract >"$T/out" 2>&1 &
  run_pid=$!
  for _ in $(seq 100); do
    [ -e "$T/xr.log.hung" ] && break
    sleep 0.1
  done
  [ -e "$T/xr.log.hung" ]
  [ -n "$(gate_dirs_left)" ]
  [ "$(worktrees_left)" -eq 1 ]
  kill -TERM -- "-$(cat "$T/pgid")"
  wait "$run_pid" || true
  [ -z "$(gate_dirs_left)" ]
  [ "$(worktrees_left)" -eq 0 ]
}

# TMPDIR outside /tmp and $HOME is where macOS keeps it, and a TMPDIR under
# $HOME can be a link that resolves outside both. Each home a gate made is read
# from the stub's log: a count under TMPDIR proves nothing once the homes sit
# elsewhere.
@test "every directory a gate makes is removed on exit when TMPDIR resolves outside /tmp and \$HOME, and a --smoke-home survives" {
  OUTSIDE_TMP=$(mktemp -d /var/tmp/xr-preflight-bats-XXXXXX)
  ln -s "$OUTSIDE_TMP" "$T/home/tmp-link"
  for PF_TMPDIR in "$OUTSIDE_TMP" "$T/home/tmp-link"; do
    for gate in smoke multi-app; do
      rm -f "$T/xr.log"
      preflight "$gate"
      [[ "$output" != *"refusing to shred"* ]]
      [ "$status" -eq 0 ]
      homes=$(grep -oE 'store=[^ ]+/\.xurl/auth\.yml' "$T/xr.log" | sed -e 's/^store=//' -e 's|/\.xurl/auth\.yml$||' | sort -u)
      [ "$(printf '%s\n' "$homes" | wc -l)" -eq 2 ]
      while IFS= read -r home; do
        [ ! -e "$home" ]
      done <<<"$homes"
    done
  done
  named_store "$T/home/named"
  echo keep >"$T/home/named/notes.txt"
  cp -p "$T/home/named/.xurl/auth.yml" "$T/before.yml"
  preflight --smoke-home "$T/home/named" smoke
  [ "$status" -eq 0 ]
  cmp "$T/before.yml" "$T/home/named/.xurl/auth.yml"
  [ "$(cat "$T/home/named/notes.txt")" = keep ]
}

# The exit trap keeps one directory per line, so a newline in TMPDIR would split
# a record into a directory the run never made.
@test "a TMPDIR whose name holds a newline leaves the directory its first line names" {
  mkdir -p "$T/home/a" "$T/home/a"$'\n'"b"
  echo keep >"$T/home/a/notes.txt"
  PF_TMPDIR="$T/home/a"$'\n'"b" preflight smoke
  [ "$status" -eq 0 ]
  [ "$(cat "$T/home/a/notes.txt")" = keep ]
}

# A gate's directory stays in the exit trap's record after the gate shreds it,
# and another user can make a link under that name in a shared /tmp.
@test "a link made where a gate's shredded directory was is not followed at exit" {
  mkdir -p "$T/home/victim"
  echo keep >"$T/home/victim/notes.txt"
  STUB_XR_LINK_AT='* search rust --max-results 1 --auth app --app bird_dev *' STUB_XR_LINK_TO="$T/home/victim" \
    preflight smoke
  [ "$status" -eq 0 ]
  [ -n "$(find "$T/home/tmp" -maxdepth 1 -type l -name 'xr-smoke-empty-*')" ]
  [ "$(cat "$T/home/victim/notes.txt")" = keep ]
}

@test "a --smoke-home survives exit without --no-cleanup, and the live test gets its store" {
  named_store "$T/home"
  echo keep >"$T/home/notes.txt"
  cp -p "$T/home/.xurl/auth.yml" "$T/before.yml"
  preflight --smoke-home "$T/home" smoke
  [ "$status" -eq 0 ]
  cmp "$T/before.yml" "$T/home/.xurl/auth.yml"
  [ "$(cat "$T/home/notes.txt")" = keep ]
  grep -q "^cargo store=$T/home/.xurl/auth.yml test -p xdk-rs --test all live_smoke:: -- --ignored$" "$T/xr.log"
}

@test "a home the caller names survives exit when no gate runs, and when SMOKE_HOME names it" {
  named_store "$T/home"
  cp -p "$T/home/.xurl/auth.yml" "$T/before.yml"
  preflight --smoke-home "$T/home" --help
  [ "$status" -eq 0 ]
  cmp "$T/before.yml" "$T/home/.xurl/auth.yml"
  SMOKE_HOME="$T/home" preflight smoke
  [ "$status" -eq 0 ]
  cmp "$T/before.yml" "$T/home/.xurl/auth.yml"
}

# A named home is read, never shredded, whichever way it spells $HOME. The home
# sits outside /tmp so that only the $HOME arm of the shred guard could pass it.
@test "a --smoke-home that names \$HOME by another spelling is read and left alone" {
  OUTSIDE_TMP=$(mktemp -d /var/tmp/xr-preflight-bats-XXXXXX)
  PF_HOME="$OUTSIDE_TMP"
  mkdir -p "$PF_HOME/tmp" "$PF_HOME/sub"
  for spelling in "$PF_HOME/" "$PF_HOME/sub/.." "$PF_HOME//./"; do
    named_store "$PF_HOME"
    echo keep >"$PF_HOME/notes.txt"
    preflight --smoke-home "$spelling" smoke
    [ "$status" -eq 0 ]
    [[ "$output" != *"refusing to shred"* ]]
    [ -f "$PF_HOME/.xurl/auth.yml" ]
    [ "$(cat "$PF_HOME/notes.txt")" = keep ]
  done
}

IN_SYNC='{"reason":"in-sync","dest":".editorconfig","message":"matches","copy_stamp":null,"source_stamp":null,"copy_variant":null,"source_variant":null}
{"reason":"in-sync","dest":"rustfmt.toml","message":"matches","copy_stamp":null,"source_stamp":null,"copy_variant":null,"source_variant":null}
{"reason":"repo-owned","dest":"scripts/generate-completions.sh","message":"declared repo-owned in the copy","copy_stamp":"2026.06.22","source_stamp":null,"copy_variant":"rust","source_variant":null}
{"reason":"skeleton","dest":"scripts/hooks/pre-push","message":"present","copy_stamp":null,"source_stamp":null,"copy_variant":null,"source_variant":null}
{"reason":"absent","dest":"cliff.toml","message":"not vendored in this repo","copy_stamp":null,"source_stamp":null,"copy_variant":null,"source_variant":null}'
DRIFTED='{"reason":"drift","dest":"scripts/cargo-inputs.sh","message":"differs from skills:rust-tool-release/scripts/cargo-inputs.sh (copy stamp 2026.11.03 (rust), source stamp 2026.11.05 (rust)); refresh: cp /gone/cargo-inputs.sh /repo/scripts/cargo-inputs.sh","copy_stamp":"2026.11.03","source_stamp":"2026.11.05","copy_variant":"rust","source_variant":"rust"}'
SHA=0123456789abcdef0123456789abcdef01234567

# canon_fixture RECORDS EXIT: `gh` answers the commit lookup with $SHA and the
# tarball request with a tree, under a top directory as GitHub names it, whose
# check prints RECORDS and exits EXIT. The check logs its arguments and the
# credential and home it was given.
canon_fixture() {
  local top="brettdavies-agent-skills-0123456" check
  CANON="$T/canon/$top"
  check="$CANON/github-repo-setup/scripts/check-canonical-drift.sh"
  mkdir -p "$(dirname "$check")"
  printf '%s\n' "$1" >"$CANON/records.jsonl"
  printf '%s\n' "$2" >"$CANON/exit"
  cat >"$check" <<EOF
#!/usr/bin/env bash
printf 'args=%s\n' "\$*" >>"$T/check.log"
printf 'gh_token=%s\n' "\${GH_TOKEN-unset}" >>"$T/check.log"
printf 'home=%s\n' "\$HOME" >>"$T/check.log"
cat "\$(dirname "\$0")/../../records.jsonl"
exit "\$(cat "\$(dirname "\$0")/../../exit")"
EOF
  cat >"$T/bin/gh" <<EOF
#!/usr/bin/env bash
echo "gh \$*" >>"$T/gh.log"
ps -o pgid= -p \$\$ >"$T/gh.pgid"
[ -z "\${STUB_GH_FAIL:-}" ] || { echo "gh: HTTP 404: Not Found" >&2; exit 1; }
[ -z "\${STUB_GH_KILLED:-}" ] || exit 137
[[ -z "\${STUB_GH_STALL:-}" || "\$*" != *"\$STUB_GH_STALL"* ]] || exec sleep 5
case "\$*" in
  "api repos/brettdavies/agent-skills/commits/heads/main --jq .sha") echo $SHA ;;
  "api repos/brettdavies/agent-skills/tarball/$SHA") tar -czf - -C "$T/canon" "$top" ;;
  *) echo "stub gh: \$*" >&2; exit 1 ;;
esac
EOF
  chmod +x "$check" "$T/bin/gh"
}

canon_tree_left() {
  find "$T/home/tmp" -maxdepth 1 -name 'preflight-canon-*'
}

@test "canon-drift passes when every copy is in sync, names the canon commit, and hands the check no token variable" {
  canon_fixture "$IN_SYNC" 0
  GH_TOKEN=leak-canary preflight canon-drift
  [ "$status" -eq 0 ]
  [[ "$output" == *"canon: brettdavies/agent-skills main at $SHA"* ]]
  [[ "$output" == *"2 copies match brettdavies/agent-skills at ${SHA:0:12}; declared repo-owned, so not compared: scripts/generate-completions.sh"* ]]
  grep -qx "args=--json $REPO_ROOT" "$T/check.log"
  grep -qx "gh_token=unset" "$T/check.log"
  grep -qx "home=$T/home" "$T/check.log"
  [ -z "$(canon_tree_left)" ]
}

@test "canon-drift fails a drifted copy, naming the file, both stamps, and the source, and removes the tree" {
  canon_fixture "$IN_SYNC
$DRIFTED" 1
  preflight canon-drift
  [ "$status" -eq 1 ]
  [[ "$output" == *"main at $SHA"* ]]
  [[ "$output" == *"scripts/cargo-inputs.sh: drift, copy stamp 2026.11.03 (rust), canon stamp 2026.11.05 (rust)"* ]]
  [[ "$output" == *"differs from skills:rust-tool-release/scripts/cargo-inputs.sh"* ]]
  [[ "$output" != *"refresh: cp"* ]]
  [[ "$output" == *"fix: refresh each file from its source in brettdavies/agent-skills at ${SHA:0:12}"* ]]
  [ -z "$(canon_tree_left)" ]
}

@test "canon-drift fails a copy whose canonical source the check could not read, though the check exits 0" {
  canon_fixture "$IN_SYNC
"'{"reason":"source-missing","dest":".editorconfig","message":"canonical source not found: ~/dotfiles/stow/claude/dot-editorconfig","copy_stamp":null,"source_stamp":null,"copy_variant":null,"source_variant":null}' 0
  preflight canon-drift
  [ "$status" -eq 1 ]
  [[ "$output" == *".editorconfig: source-missing, copy stamp none, canon stamp none"* ]]
  [[ "$output" == *"fix: for each source-missing file, put the source its message names on this machine"*"do not declare the copy repo-owned"* ]]
}

@test "canon-drift fails when the check prints something other than JSON records" {
  canon_fixture "not json" 0
  preflight canon-drift
  [ "$status" -eq 1 ]
  [[ "$output" == *"the check's output is not JSON records"*"fix: run github-repo-setup/scripts/check-canonical-drift.sh"* ]]
  [ -z "$(canon_tree_left)" ]
}

# The script exits between making the canon tree's directory and filling it,
# and that directory cannot be removed. A failing command in the exit trap
# would end the trap under set -e and turn the exit status into its own.
@test "a canon tree that cannot be removed does not end the exit trap" {
  local real_mkdir real_rm
  real_mkdir="$(command -v mkdir)"
  real_rm="$(command -v rm)"
  cat >"$T/bin/mkdir" <<EOF
#!/usr/bin/env bash
[[ "\${!#}" != */preflight-canon-*/tree ]] || exit 7
exec "$real_mkdir" "\$@"
EOF
  cat >"$T/bin/rm" <<EOF
#!/usr/bin/env bash
[[ "\${!#}" != */preflight-canon-* ]] || exit 1
exec "$real_rm" "\$@"
EOF
  chmod +x "$T/bin/mkdir" "$T/bin/rm"
  canon_fixture "$IN_SYNC" 0
  preflight canon-drift
  [ "$status" -eq 7 ]
}

@test "canon-drift fails when canon cannot be fetched, runs no check, and says how to log in" {
  canon_fixture "$IN_SYNC" 0
  STUB_GH_FAIL=1 preflight canon-drift
  [ "$status" -eq 1 ]
  [[ "$output" == *"could not read the current commit of brettdavies/agent-skills main"* ]]
  [[ "$output" == *"HTTP 404"* ]]
  [[ "$output" == *"fix: check gh auth status"* ]]
  [ ! -e "$T/check.log" ]
  [ -z "$(canon_tree_left)" ]
}

@test "canon-drift fails a commit read or a tarball fetch that outlasts the bound, naming the variable" {
  command -v timeout >/dev/null || command -v gtimeout >/dev/null || skip "no timeout or gtimeout"
  local stalled
  canon_fixture "$IN_SYNC" 0
  for stalled in "/commits/=could not read the current commit of brettdavies/agent-skills main" \
    "/tarball/=could not fetch and extract the tarball of brettdavies/agent-skills at $SHA"; do
    STUB_GH_STALL="${stalled%%=*}" CANON_FETCH_TIMEOUT_SECONDS=1 preflight canon-drift
    [ "$status" -eq 1 ]
    [[ "$output" == *"${stalled#*=}: the fetch did not finish in 1s"* ]]
    [[ "$output" == *"fix: check that this machine reaches api.github.com; if the fetch is only slow, rerun as CANON_FETCH_TIMEOUT_SECONDS=3 scripts/release/preflight.sh canon-drift"* ]]
    [ ! -e "$T/check.log" ]
    [ -z "$(canon_tree_left)" ]
  done
}

@test "canon-drift keeps the slow-fetch suggestion inside the range it accepts" {
  # A bound above 333333 s cannot expire in a test, so an exported timeout function
  # advances the script's clock past the bound and reports the kill.
  timeout() {
    [[ "$*" != "--foreground 1 true" ]] || return 0
    SECONDS=$((SECONDS + 400000))
    return 124
  }
  export -f timeout
  canon_fixture "$IN_SYNC" 0
  CANON_FETCH_TIMEOUT_SECONDS=400000 preflight canon-drift
  [ "$status" -eq 1 ]
  [[ "$output" == *"the fetch did not finish in 400000s"* ]]
  [[ "$output" == *"rerun as CANON_FETCH_TIMEOUT_SECONDS=999999 scripts/release/preflight.sh canon-drift"* ]]
  [ -z "$(canon_tree_left)" ]
}

@test "canon-drift does not read a kill before the bound as a timeout" {
  canon_fixture "$IN_SYNC" 0
  STUB_GH_KILLED=1 preflight canon-drift
  [ "$status" -eq 1 ]
  [[ "$output" != *"did not finish in"* ]]
  [[ "$output" == *"fix: check gh auth status"* ]]
  [ -z "$(canon_tree_left)" ]
}

@test "canon-drift fails a bound that is not a whole number of seconds from 1 to 999999, naming it and the range" {
  local value
  canon_fixture "$IN_SYNC" 0
  for value in 2m 1.5 0 abc 18446744073709551615 1000000; do
    CANON_FETCH_TIMEOUT_SECONDS=$value preflight canon-drift
    [ "$status" -eq 1 ]
    [[ "$output" == *"CANON_FETCH_TIMEOUT_SECONDS is '$value', not a whole number of seconds from 1 to 999999"* ]]
    [[ "$output" == *"fix: unset it for the 60s default"* ]]
  done
  [ ! -e "$T/gh.log" ]
}

@test "canon-drift fetches unbounded where timeout has no --foreground" {
  local tool
  canon_fixture "$IN_SYNC" 0
  for tool in timeout gtimeout; do
    printf '#!/usr/bin/env bash\necho "unrecognized option: --foreground" >&2\nexit 1\n' >"$T/bin/$tool"
    chmod +x "$T/bin/$tool"
  done
  preflight canon-drift
  [ "$status" -eq 0 ]
}

@test "canon-drift keeps gh in the script's process group, so Ctrl-C reaches it" {
  canon_fixture "$IN_SYNC" 0
  preflight canon-drift
  [ "$status" -eq 0 ]
  [ "$(tr -d ' ' <"$T/gh.pgid")" = "$(ps -o pgid= -p "$BASHPID" | tr -d ' ')" ]
}

@test "canon-drift fails when the tarball is not a tree with the check in it" {
  canon_fixture "$IN_SYNC" 0
  rm -f "$CANON/github-repo-setup/scripts/check-canonical-drift.sh"
  preflight canon-drift
  [ "$status" -eq 1 ]
  [[ "$output" == *"has no github-repo-setup/scripts/check-canonical-drift.sh"* ]]
  [ -z "$(canon_tree_left)" ]
}

@test "canon-drift fails when the check cannot run, and when it compares nothing" {
  canon_fixture "$IN_SYNC" 2
  preflight canon-drift
  [ "$status" -eq 1 ]
  [[ "$output" == *"the check exited 2 before it compared the copies"* ]]
  canon_fixture '{"reason":"absent","dest":"cliff.toml","message":"not vendored in this repo","copy_stamp":null,"source_stamp":null,"copy_variant":null,"source_variant":null}' 0
  preflight canon-drift
  [ "$status" -eq 1 ]
  [[ "$output" == *"the check reported no copy in sync, so it compared nothing"* ]]
  [ -z "$(canon_tree_left)" ]
}

@test "canon-drift is a subcommand, is listed in --help, and is run by all" {
  preflight --help
  [ "$status" -eq 0 ]
  [[ "$output" == *"canon-drift"* ]]
  sed -n '/^  all)/,/^    ;;/p' "$REPO_ROOT/scripts/release/preflight.sh" | grep -qx '    gate_canon_drift'
}
