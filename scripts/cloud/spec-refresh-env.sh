#!/usr/bin/env bash
#
# Sets up a Claude cloud environment for the spec-refresh task: the tools the
# spec-refresh skill (.claude/skills/spec-refresh/) and scripts/hooks/pre-push
# call, at the versions .github/tool-versions pins where it lists the tool. It
# installs no X credentials: unattended runs send nothing to X.
#
# Usage, from a checkout of this repository, as the environment's setup script:
#   bash scripts/cloud/spec-refresh-env.sh [--dry-run]
#
# It installs into /usr/local/bin when that is writable, else ~/.local/bin, and
# skips a tool already at its version, so a rerun changes nothing. It needs the
# network allowlist .claude/skills/spec-refresh/references/task-setup.md names.
#
# Tools the list does not pin are pinned here: cargo-binstall at the release CI's
# binstall action installs, and yq, uv, Vale, and cargo-semver-checks at the
# versions below.
#
# Exit codes: 0 = every tool is installed, 1 = an install failed, named, 2 = usage.

set -euo pipefail

BINSTALL_VERSION=1.29.0
BINSTALL_SHA256=c8e8f2b51819b8b58603d38419898a610b9e571182a3344afe5e728004c62609
YQ_VERSION=4.47.1
YQ_SHA256=0fb28c6680193c41b364193d0c0fc4a03177aecde51cfc04d506b1517158c2fb
VALE_VERSION=3.12.0
VALE_SHA256=3f4ea05cd1f2291b660ecf11a77cbb6b544b0f3b780604ad183f63285611321b
UV_VERSION=0.13.14
SEMVER_CHECKS_VERSION=0.52.0

cd "$(dirname "$0")/../.."
[[ -f .github/tool-versions && -f rust-toolchain.toml ]] || {
  echo "run this from a checkout of xurl-rs" >&2
  exit 2
}

DRY_RUN=""
case "${1:-}" in
  "") ;;
  --dry-run) DRY_RUN=1 ;;
  -h | --help)
    sed -n '3,/^$/{s/^# \{0,1\}//;p}' "$0"
    exit 0
    ;;
  *)
    echo "unknown argument: $1" >&2
    exit 2
    ;;
esac

if [[ -w /usr/local/bin ]]; then
  BIN=/usr/local/bin
else
  BIN="$HOME/.local/bin"
  mkdir -p "$BIN"
fi
export PATH="$BIN:$HOME/.cargo/bin:$PATH"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

pin() { bash scripts/tool-version.sh "$1"; }

failed=""
# step NAME COMMAND...: run one install, naming it and going on after a failure.
step() {
  local name="$1"
  shift
  if [[ -n "$DRY_RUN" ]]; then
    printf 'would install %s\n' "$name"
    return 0
  fi
  if "$@"; then
    printf 'ok      %s\n' "$name"
  else
    printf 'FAILED  %s\n' "$name" >&2
    failed="$failed $name"
  fi
}

# has VERSION COMMAND...: whether the command prints VERSION.
has() {
  local want="$1"
  shift
  grep -qF "$want" < <("$@" 2>/dev/null)
}

# fetch URL FILE [SHA256]: download a file. One whose checksum differs is removed,
# since `step` runs an install without `set -e` and the next command would use it.
fetch() {
  curl -fsSL --retry 3 -o "$2" "$1" || return 1
  [[ $# -eq 3 ]] || return 0
  echo "$3  $2" | sha256sum -c --quiet - || {
    rm -f "$2"
    return 1
  }
}

rust() {
  command -v rustup >/dev/null || {
    fetch https://sh.rustup.rs "$WORK/rustup.sh"
    sh "$WORK/rustup.sh" -y --profile minimal --default-toolchain none
  }
  # rust-toolchain.toml names the version and its components.
  rustup show active-toolchain >/dev/null 2>&1 || rustup toolchain install
  rustup show active-toolchain
}

binstall() {
  has "$BINSTALL_VERSION" cargo binstall -V && return 0
  fetch "https://github.com/cargo-bins/cargo-binstall/releases/download/v${BINSTALL_VERSION}/cargo-binstall-x86_64-unknown-linux-musl.tgz" \
    "$WORK/binstall.tgz" "$BINSTALL_SHA256"
  tar -xzf "$WORK/binstall.tgz" -C "$HOME/.cargo/bin"
}

# crate NAME VERSION PROBE...: a Rust tool through binstall.
crate() {
  local name="$1" version="$2"
  shift 2
  has "$version" "$@" && return 0
  cargo binstall --no-confirm --force "${name}@${version}"
}

ripgrep() {
  local v
  v="$(pin ripgrep)"
  has "$v" rg --version && return 0
  fetch "https://github.com/BurntSushi/ripgrep/releases/download/${v}/ripgrep-${v}-x86_64-unknown-linux-musl.tar.gz" \
    "$WORK/rg.tgz" "$(pin "ripgrep-${v}-sha256")"
  tar -xzf "$WORK/rg.tgz" -C "$WORK"
  install -m 0755 "$WORK/ripgrep-${v}-x86_64-unknown-linux-musl/rg" "$BIN/rg"
}

jaq() {
  local v
  v="$(pin jaq)"
  has "$v" command jaq --version && return 0
  fetch "https://github.com/01mf02/jaq/releases/download/v${v}/jaq-x86_64-unknown-linux-gnu" "$WORK/jaq" \
    "$(pin "jaq-${v}-sha256")"
  install -m 0755 "$WORK/jaq" "$BIN/jaq"
}

shellcheck() {
  local v
  v="$(pin shellcheck)"
  has "$v" command shellcheck --version && return 0
  fetch "https://github.com/koalaman/shellcheck/releases/download/v${v}/shellcheck-v${v}.linux.x86_64.tar.xz" \
    "$WORK/sc.txz" "$(pin "shellcheck-${v}-sha256")"
  tar -xJf "$WORK/sc.txz" -C "$WORK"
  install -m 0755 "$WORK/shellcheck-v${v}/shellcheck" "$BIN/shellcheck"
}

actionlint() {
  local v
  v="$(pin actionlint)"
  has "$v" command actionlint --version && return 0
  fetch "https://github.com/rhysd/actionlint/releases/download/v${v}/actionlint_${v}_linux_amd64.tar.gz" \
    "$WORK/al.tgz" "$(pin "actionlint-${v}-sha256")"
  tar -xzf "$WORK/al.tgz" -C "$WORK" actionlint
  install -m 0755 "$WORK/actionlint" "$BIN/actionlint"
}

bats() {
  local v
  v="$(pin bats-core)"
  has "$v" command bats --version && return 0
  fetch "https://github.com/bats-core/bats-core/archive/refs/tags/v${v}.tar.gz" "$WORK/bats.tgz" \
    "$(pin "bats-core-${v}-sha256")"
  tar -xzf "$WORK/bats.tgz" -C "$WORK"
  "$WORK/bats-core-${v}/install.sh" "$(dirname "$BIN")" >/dev/null
}

markdownlint() {
  local v
  v="$(pin markdownlint-cli2)"
  has "$v" markdownlint-cli2 --help && return 0
  npm install --global --silent "markdownlint-cli2@${v}"
}

yq() {
  has "$YQ_VERSION" command yq --version && return 0
  fetch "https://github.com/mikefarah/yq/releases/download/v${YQ_VERSION}/yq_linux_amd64" "$WORK/yq" "$YQ_SHA256"
  install -m 0755 "$WORK/yq" "$BIN/yq"
}

uv() {
  has "$UV_VERSION" command uv --version && return 0
  python3 -m pip install --quiet --break-system-packages "uv==${UV_VERSION}"
}

vale() {
  has "$VALE_VERSION" command vale --version && return 0
  fetch "https://github.com/errata-ai/vale/releases/download/v${VALE_VERSION}/vale_${VALE_VERSION}_Linux_64-bit.tar.gz" \
    "$WORK/vale.tgz" "$VALE_SHA256"
  tar -xzf "$WORK/vale.tgz" -C "$WORK" vale
  install -m 0755 "$WORK/vale" "$BIN/vale"
}

# The dependencies the workspace locks, fetched once so the hooks and the release
# scripts that run cargo --offline resolve.
deps() {
  cargo fetch --locked
}

step "rust toolchain (rust-toolchain.toml)" rust
step "cargo-binstall $BINSTALL_VERSION" binstall
step "cargo-nextest $(pin cargo-nextest)" crate cargo-nextest "$(pin cargo-nextest)" cargo nextest --version
step "cargo-deny $(pin cargo-deny)" crate cargo-deny "$(pin cargo-deny)" cargo deny --version
step "cargo-hack $(pin cargo-hack)" crate cargo-hack "$(pin cargo-hack)" cargo hack --version
step "agentnative $(pin agentnative)" crate agentnative "$(pin agentnative)" anc --version
step "cargo-semver-checks $SEMVER_CHECKS_VERSION" crate cargo-semver-checks "$SEMVER_CHECKS_VERSION" cargo semver-checks --version
step "ripgrep $(pin ripgrep)" ripgrep
step "jaq $(pin jaq)" jaq
step "shellcheck $(pin shellcheck)" shellcheck
step "actionlint $(pin actionlint)" actionlint
step "bats-core $(pin bats-core)" bats
step "markdownlint-cli2 $(pin markdownlint-cli2)" markdownlint
step "yq $YQ_VERSION" yq
step "uv $UV_VERSION" uv
step "vale $VALE_VERSION" vale
step "cargo fetch --locked" deps

if [[ -n "$failed" ]]; then
  echo "spec-refresh-env: failed:$failed" >&2
  exit 1
fi
