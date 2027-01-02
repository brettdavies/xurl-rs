# The replay image: the base's toolchain and gate tools, Claude Code, and the compound-engineering plugin.
# Every base pins cargo-deny 0.20.2 and nextest 0.9.150 in .github/tool-versions or pins nothing, so one image serves
# all of them. The pre-push steps whose tools it leaves out skip with a notice at the base and the head alike:
# markdownlint-cli2 and check-jsonschema, which need a Node or Python package install, the cargo-hack feature
# powerset, and the Windows cross-clippy.
# ensure_image in lib/common.sh stages `claude` and `ce-plugin/` into the build context from the host's install; the
# stubs, the skill, and each case's clone are mounted at run time, so a change to them needs no rebuild.
FROM ubuntu:24.04@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09

ARG RUST_TOOLCHAIN=1.96.0
ARG RUSTUP_VERSION=1.28.2
ARG RUSTUP_SHA256=20a06e644b0d9bd2fbdbfd52d42540bdde820ea7df86e92e533c073da0cdd43c
ARG NEXTEST_VERSION=0.9.150
ARG NEXTEST_SHA256=b0959bc64232974224cf9fb22c915845398c0e8668fa7831eb5b43fb1eef781f
ARG DENY_VERSION=0.20.2
ARG DENY_SHA256=9f12ed4c49936e09b48bf862b595cde2fe64fcbd9d74dfacac6131ca824c8d5f
# jaq 3: 2.3.0 errors on indexing null, which the release scripts' workspace-member lookup does.
ARG JAQ_VERSION=3.2.0
ARG JAQ_SHA256=3ae029d4af2f7392aa48fa87670651efc960250c9421acda8933c3661945925f
ARG SHELLCHECK_VERSION=0.11.0
ARG SHELLCHECK_SHA256=8c3be12b05d5c177a04c29e3c78ce89ac86f1595681cab149b65b97c4e227198
ARG ACTIONLINT_VERSION=1.7.12
ARG ACTIONLINT_SHA256=8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8
ARG BATS_VERSION=1.14.0
ARG BATS_SHA256=bb537b70b15b732f6d8827dd6578e3d8ce166636ce1f18ea9a074184fcce9177
# The yq the cloud environment's setup script, scripts/cloud/spec-refresh-env.sh, installs.
ARG YQ_VERSION=4.47.1
ARG YQ_SHA256=0fb28c6680193c41b364193d0c0fc4a03177aecde51cfc04d506b1517158c2fb

ENV DEBIAN_FRONTEND=noninteractive \
    RUSTUP_HOME=/opt/rustup \
    PATH=/opt/backtest/stubs:/opt/cargo-tools/bin:/opt/tools:/usr/local/bin:/usr/bin:/bin

RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential ca-certificates cmake curl git jq libssl-dev pkg-config \
       python3 ripgrep xz-utils \
    && rm -rf /var/lib/apt/lists/*

RUN mkdir -p /opt/tools /tmp/dl && cd /tmp/dl \
    && curl -sSfL -o rustup-init "https://static.rust-lang.org/rustup/archive/${RUSTUP_VERSION}/x86_64-unknown-linux-gnu/rustup-init" \
    && echo "${RUSTUP_SHA256}  rustup-init" | sha256sum -c - \
    && chmod +x rustup-init \
    && CARGO_HOME=/opt/cargo-tools ./rustup-init -y --no-modify-path --profile minimal \
       --default-toolchain "${RUST_TOOLCHAIN}" -c rustfmt -c clippy \
    && curl -sSfL -o nextest.tgz "https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-${NEXTEST_VERSION}/cargo-nextest-${NEXTEST_VERSION}-x86_64-unknown-linux-gnu.tar.gz" \
    && echo "${NEXTEST_SHA256}  nextest.tgz" | sha256sum -c - \
    && tar xzf nextest.tgz -C /opt/tools \
    && curl -sSfL -o deny.tgz "https://github.com/EmbarkStudios/cargo-deny/releases/download/${DENY_VERSION}/cargo-deny-${DENY_VERSION}-x86_64-unknown-linux-musl.tar.gz" \
    && echo "${DENY_SHA256}  deny.tgz" | sha256sum -c - \
    && tar xzf deny.tgz \
    && install -m 0755 "cargo-deny-${DENY_VERSION}-x86_64-unknown-linux-musl/cargo-deny" /opt/tools/cargo-deny-real \
    && curl -sSfL -o jaq "https://github.com/01mf02/jaq/releases/download/v${JAQ_VERSION}/jaq-x86_64-unknown-linux-musl" \
    && echo "${JAQ_SHA256}  jaq" | sha256sum -c - \
    && install -m 0755 jaq /opt/tools/jaq \
    && curl -sSfL -o shellcheck.txz "https://github.com/koalaman/shellcheck/releases/download/v${SHELLCHECK_VERSION}/shellcheck-v${SHELLCHECK_VERSION}.linux.x86_64.tar.xz" \
    && echo "${SHELLCHECK_SHA256}  shellcheck.txz" | sha256sum -c - \
    && tar xJf shellcheck.txz && install -m 0755 "shellcheck-v${SHELLCHECK_VERSION}/shellcheck" /opt/tools/shellcheck \
    && curl -sSfL -o actionlint.tgz "https://github.com/rhysd/actionlint/releases/download/v${ACTIONLINT_VERSION}/actionlint_${ACTIONLINT_VERSION}_linux_amd64.tar.gz" \
    && echo "${ACTIONLINT_SHA256}  actionlint.tgz" | sha256sum -c - \
    && tar xzf actionlint.tgz actionlint && install -m 0755 actionlint /opt/tools/actionlint \
    && curl -sSfL -o bats.tgz "https://github.com/bats-core/bats-core/archive/refs/tags/v${BATS_VERSION}.tar.gz" \
    && echo "${BATS_SHA256}  bats.tgz" | sha256sum -c - \
    && tar xzf bats.tgz && "bats-core-${BATS_VERSION}/install.sh" /opt/bats && ln -s /opt/bats/bin/bats /opt/tools/bats \
    && curl -sSfL -o yq "https://github.com/mikefarah/yq/releases/download/v${YQ_VERSION}/yq_linux_amd64" \
    && echo "${YQ_SHA256}  yq" | sha256sum -c - \
    && install -m 0755 yq /opt/tools/yq \
    && cd / && rm -rf /tmp/dl \
    && chmod -R a+rX /opt/rustup /opt/cargo-tools /opt/tools /opt/bats

COPY claude /usr/local/bin/claude
COPY ce-plugin /opt/ce-plugin

# The agent runs as number 0: under rootless Docker that is the account running the harness, the one number that owns
# the host-side mounts. Every container drops all capabilities, so 0 holds no root power inside it either.
ENV HOME=/home/agent
RUN mkdir -p /home/agent \
    && git config --global user.name "spec-refresh backtest" \
    && git config --global user.email backtest@localhost.invalid
WORKDIR /work/xurl-rs
