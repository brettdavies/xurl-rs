---
title: Embedded Offline Skill Bundle - Plan
type: feat
date: 2026-12-16
artifact_contract: ce-unified-plan/v1
product_contract_source: ce-plan-bootstrap
execution: code
---

# Embedded Offline Skill Bundle - Plan

## Goal Capsule

- **Objective:** a user or agent who runs `xr skill install <host>` or `xr skill update <host>` gets the xr agent skill
  written to that host's skills directory with no network and no git. The installed skill describes the binary that
  wrote it and names that binary's version in its frontmatter.
- **Means:** the bundle and its contract harness move into xurl-rs (KD1), xr embeds the bundle's files at build time
  (KTD1), and the skill verbs write them from memory (KTD3).
- **Authority:** the Product Contract's Key Decisions outrank the R-IDs, R-IDs outrank KTDs, and KTDs outrank units.
  AGENTS.md § "Where a change goes", § "Output formats", and § "Testing" bind every unit.
- **Execution profile:** three stacked PRs in one Sonnet slot, PR1 at the bottom targeting `dev`, PR2 on top of it,
  and PR3 on top of PR2, under Brett's standing instruction to stack PRs within a slot. PR1 takes
  `/compound-engineering:ce-code-review`. PR2 takes `ce-code-review`, `/devex-review` (the skill verbs' output changes
  and loses keys), and a plain Opus security audit (update deletes a directory on the strength of what it reads there).
  PR3 takes `ce-code-review` and the adversarial rounds of its brownfield rewrite.
- **Stop conditions:** stop and report to the coordinating session when any of these holds:
  - the release-profile `xr` with the bundle embedded exceeds 11,000,000 bytes;
  - the harness shows `xr` contradicting its own README or AGENTS.md, which is an `xr` regression and not a stale bundle
    claim;
  - a step would need brettdavies/xurl-rs-skill to be reachable;
  - a fix would change a path outside the slot brief's `Touches:`.
- **Who finishes:** the slot builds the three PRs, runs their reviews, and marks them ready. The prime merges the
  reviewed, green stack into `dev` together and applies the ruleset change. Brett makes the version call in OQ1 before
  the release that carries PR2.

---

## Product Contract

### Summary

The skill's consumer files and its contract harness move from the archived skill repository into xurl-rs, and the files
are refreshed against the `xr` that `dev` builds. `xr` embeds the files, and `skill install` and `skill update` write
them from memory. The skill's frontmatter names the `xr` version it documents, which is always the version of the binary
that carries it. `skill update` replaces an unedited install, whether a new one or a clone of the old repository, and
refuses one with local edits.

### Problem Frame

Every released `xr` installs the skill by cloning brettdavies/xurl-rs-skill, which is now private and archived, so
`xr skill install` and `xr skill update` fail with `git-clone-failed` for everyone. Install also needs git and the
network. The skill text on the old repository's `main` documents `xr` 4.3.0, its `dev` documents 4.5.2, and `xr` is at
4.11.0; nothing checks the skill against the binary on an xurl-rs pull request.

### Key Decisions

- KD1. **The skill lives in xurl-rs and `xr` embeds it; install and update need no network and no git.**
  (session-settled: user-directed — chosen over keeping a separate repository that install fetches: one repository, and
  install stops depending on git and the network.) Governs R1, R4.
- KD2. **The old repository stays private, and nothing in this plan depends on reaching it.** Released `xr` 4.11.0 and
  earlier keep failing `skill install`; users get the fix by upgrading. (session-settled: user-directed — chosen over
  making it public and archived: users get the fix by upgrading.) Governs R4, R10.
- KD3. **The skill's frontmatter names the `xr` version the skill supports.** (session-settled: user-directed — chosen
  over the `VERSION` file and the body sentence naming 4.5.2: an agent reads the supported version where it reads the
  skill's name.) Governs R6, R9.
- KD4. **The skill takes `xr`'s version; its own `VERSION` file (0.6.0) goes.** (session-settled: user-approved — chosen
  over an independent skill version: the embedded copy always matches the binary that carries it.) Governs R6, R7.
- KD5. **This plan refreshes the skill against the newest binary, the `dev` build, through the create-agent-skills
  brownfield procedure.** (session-settled: user-directed — chosen over moving the 4.5.2 text unchanged: Brett asked for
  the refresh; "newest binary" was confirmed to mean the `dev` build, not 4.11.0.) Governs R2, R8.
- KD6. **`skill update` refuses a copy with local edits.** (session-settled: user-approved — chosen over replacing the
  whole directory, which update does today: an edit the user made is never deleted.) Governs R10, R11.
- KD7. **The `git-not-found` and `git-clone-failed` reasons and the `command_preview` key leave the skill verbs'
  envelope.** (session-settled: user-approved — chosen over keeping them as members nothing emits: no install path runs
  git.) Governs R13. The release version that carries this is OQ1.

### Requirements

**Skill in xurl-rs**

- R1. The consumer files (`SKILL.md`, `getting-started.md`, `references/`, `templates/`, `scripts/`) live under
  `crates/xurl-cli/skills/xurl-rs/`, inside the published crate. `SKILL.md`'s frontmatter and an SPDX line in each shell
  script name the license; the skill carries no license file.
- R2. Every claim the skill makes about `xr` holds for the binary its pull request builds, checked by the contract
  harness in CI.
- R3. No file the skill, the harness, or the evals carry names the separate CLI that shares the X app.

**Offline install**

- R4. `xr skill install <host>` and `xr skill install --all` write the embedded skill with no network access and no
  `git` on `PATH`.
- R5. An install leaves a record in the install directory of the `xr` version that wrote it and the content hash of each
  file it wrote.
- R6. The installed `SKILL.md`'s frontmatter `metadata.xr-version` equals the `xr --version` of the binary that wrote
  it.
- R7. A build whose `SKILL.md` `metadata.xr-version` differs from the `xurl-rs` crate version fails a test, and the
  release bump moves both together.

**Refresh**

- R8. The skill is refreshed against `xr` built from `dev`: each stale claim is corrected, and each `xr` regression the
  harness finds is reported rather than written into the skill.
- R9. The skill's body names no `xr` version; the frontmatter is the one place that does.
- R15. `SKILL.md` tells the agent to compare `metadata.xr-version` with `xr --version` and to run
  `xr skill update <host>` when they differ, since an `xr` upgrade leaves the installed skill describing the old binary.

**Update**

- R10. `xr skill update <host>` replaces a copy, at the destination or at Codex's legacy location, only when it is
  unedited: every regular file in it, apart from the install record, matches the content its source holds for that path.
  The source is the install record for a new install, and the old repository's `main` history for a clone whose origin
  names the old repository. Only a clone's own `.git/` is left out of the comparison; in a new install, a `.git/` is
  something the user added. A clone whose `.git/` holds a branch besides `main`, a stash, a linked worktree, a hook git
  did not ship, or a `HEAD` off `main` is edited, since replacing it would delete that work. A regular file named
  `.DS_Store`, which Finder writes, is left out of the comparison too; a link or a directory under that name is not.
- R11. `xr skill update <host>` refuses every other occupant with reason `destination-not-empty`, `refused_dir`, and a
  `fix-input` step whose `docs` is the README's "Skill Bundle" section, and changes nothing at either location. Its
  message names the first file that differs. Install's `run-command` step naming `xr skill update <host>` therefore
  never deletes what install refused to touch.
- R12. An absent or empty destination behaves as today: `update <host>` installs fresh, and `update --all` reports the
  host `skipped` with reason `not-installed`.

**Envelope**

- R13. No skill verb's dry run or failure carries `command_preview`, `git-not-found`, or `git-clone-failed`. A failed
  write reports `io` on install, its message naming the path (for a parent that could not be created, the nearest
  directory that exists) and the operating system's error, and its `fix-input` step carrying R11's `docs`; update's swap
  keeps reporting `remove-failed`.

**CI**

- R14. A CI job runs the contract harness against the binary each pull request builds, and both rulesets require it.

### Acceptance Examples

- AE1. **Covers R4, R5.** **Given** `PATH` holds no `git`, the API base URL points at a closed port, and
  `XURL_SKILL_HOME` is an empty scratch directory, **when** `xr skill install claude --output json` runs, **then**
  it exits 0 and the destination holds every embedded file, byte for byte, plus the install record listing each one's
  hash.
- AE2. **Covers R10.** **Given** the destination is a clean clone of the old repository at `92ec78c`, its origin given
  in SCP form (`git@github.com:brettdavies/xurl-rs-skill.git`), **when** `xr skill update claude` runs, **then** it
  exits 0 and the destination holds the embedded skill and its record, with no `.git`.
- AE3. **Covers R11.** **Given** a new install whose `references/auth-modes.md` the user edited, **when**
  `xr skill update claude --output json` runs, **then** it exits 1 with reason `destination-not-empty`,
  `refused_dir` names the destination, the message names `references/auth-modes.md`, `next_step.action` is `fix-input`
  with `docs` set, and the edited file is unchanged.
- AE4. **Covers R11.** **Given** a clean old clone plus a file `notes.md` the user added, **when**
  `xr skill update claude` runs, **then** it refuses as in AE3 and `notes.md` is unchanged.
- AE5. **Covers R6.** **Given** an `xr` built at crate version 4.12.0, **when** `xr skill install codex` runs, **then**
  the installed `SKILL.md` frontmatter carries `xr-version: "4.12.0"` under `metadata`.
- AE6. **Covers R10, R11.** **Given** an unedited old clone at `~/.codex/skills/xurl-rs`, **when**
  `xr skill update codex` runs, **then** the skill is written at `~/.agents/skills/xurl-rs` and the legacy copy is
  removed. **Given** instead an edited legacy copy, **then** update refuses with `refused_dir` naming it and neither
  location changes.

### Scope Boundaries

- Making the old repository public again, or any fix shipped to released `xr` 4.11.0 and earlier.
- A `skill uninstall` verb, or a verb that reports the installed skill's version.
- Carrying a user's own files across an update; update refuses a copy that holds them (R11).
- Compressing the embedded files.
- A repository-root `SKILL.md` for the agent-native audit's bundle check; the audit's score does not move with this
  plan.
- Archiving or deleting the old repository, which is Brett's.

### Outstanding Questions

- OQ1. **Release version, Brett's call; gates the release cut, not either PR.** PR2 removes the `command_preview` key
  and two reasons from the closed set, which README § "Stability" counts as a major change. Releases 4.5.0, 4.8.0,
  4.9.0, and 4.11.0 shipped breaks of similar reach as minors, each with a guide under `docs/migrating/`. U7 writes the
  guide as `docs/migrating/v4.12.0.md`; a major release renames it.

---

## Planning Contract

### Key Technical Decisions

- KTD1. **A `build.rs` table embeds the files; no new crate.** `build.rs` walks `crates/xurl-cli/skills/xurl-rs/` in
  sorted order and writes `$OUT_DIR/skill_bundle.rs`, a static slice of
  `(relative path, include_bytes!(absolute path), executable)` entries, with `cargo:rerun-if-changed` on the directory.
  A file is executable when it sits under `scripts/` and ends in `.sh`, a rule that holds on every platform and needs no
  file mode. Each path goes into the generated source through `{:?}`, so a Windows path's backslashes are escaped.
  Chosen over `include_dir`, a dependency for one table, and over a hand-written list, which drifts when a file is
  added.
- KTD2. **The skill sits at `crates/xurl-cli/skills/xurl-rs/`; the harness and evals sit at
  `crates/xurl-cli/tests/skill/`.** An `include_bytes!` path outside the package breaks a build from the published
  crate, so the files live inside `crates/xurl-cli/`, and the directory's name matches the skill's `name` so
  create-agent-skills' name check passes. `exclude = ["tests/"]` in `crates/xurl-cli/Cargo.toml` already keeps the
  harness out of the package. `.gitattributes` (`* text=auto eol=lf`) keeps the embedded bytes LF on Windows checkouts.
- KTD3. **Install writes through the staged swap in `bundle.rs`.** Install first creates the destination's missing
  parents, which `git clone` did and `Staging::beside` does not (it calls `fs::create_dir`). Every file and then the
  install record go into a directory from `Staging::beside(dest)`, and one rename puts it in place. A failed write
  leaves the destination as it was and no staging directory beside it, and reports `io`. When a parent could not be
  created, the message names the nearest directory that exists, since the one the call was given is not there. When
  update's swap cannot put the old copy back, the `remove-failed` message names the staging directory that still holds
  it, so the user can recover it; no key is added.
- KTD4. **The install record is `.xr-skill.json`:**
  `{"xr_version": "<x.y.z>", "files": {"<relative path>": "<sha256 hex>"}}`, paths always joined with `/`. `sha2` joins
  `xurl-rs`'s dependencies; it is already in the lockfile through `xdk-rs`. A newer `xr` cannot know what an older one
  wrote without this record. The reader ignores keys it does not know, so a later `xr` can add one and an earlier `xr`
  still reads the record.
- KTD5. **An old clone is recognized by its origin and a table of the old repository's `main` content.** The origin test
  stays as `Occupant::of` does it today (`same_repository`, accepting the HTTPS, SCP, and `ssh://` forms). The table
  holds `(path, sha256)` for every file in each of `main`'s 7 commits, 218 pairs, generated once from
  `~/dev/xurl-rs-skill` at `92ec78c` and committed as `crates/xurl-cli/src/cli/skill_install/legacy_clone_files.txt`,
  one `<hex>  <path>` line per pair, embedded by `build.rs`. Only `main` counts because `git clone --depth 1` and
  `git pull --ff-only` follow the default branch, so a clone on any other branch is refused, which loses nothing. The
  repository is archived and the table never changes, so no generator ships; the PR body records the command that
  produced it. The repository URL becomes a constant beside the recognition code, used only to read `.git/config`.
- KTD6. **The edit walk reads only regular files and directories.** It takes `symlink_metadata` of each entry and treats
  a symbolic link, a FIFO, a socket, or a device anywhere inside as an edit, so it never follows a link out of the
  directory or blocks on a read. A path the record or the table does not list is an edit without being read, and a file
  the walk cannot read is an edit. A file listed in the record or the table but missing from the directory is not an
  edit: replacing the copy loses nothing the user wrote.
- KTD7. **`skill.json` swaps its `git clone` commands for a `destinations` map of host to path.** `source`, `update`,
  and `uninstall` go; the other keys stay. The shape follows agentnative-cli's `skill.json`. `emit_skill_hosts` in
  `build.rs` and the `resolve_host_returns_expected_pair_for_every_variant` unit test read `destinations` instead of
  tokens 4 and 5 of a command, and `SkillEnv::clone_url`, the clone test seam, goes with `git.rs`.
- KTD8. **The version lives in the frontmatter's `metadata` map, and a test holds it to the crate.** `SKILL.md` gains
  `metadata:` with `xr-version: "<x.y.z>"`, a string-to-string map the Agent Skills specification defines. An
  integration test compares it with `env!("CARGO_PKG_VERSION")`. `scripts/release/release.env` lists the file in
  `VERSION_CARRIERS`, and RELEASES.md § "Version carriers" step 1 bumps it with the crate. The harness also asserts
  `xr --version` equals it. The vendored release scripts keep their own carrier pattern
  (`scripts/release/preflight.sh:1191`, `scripts/release/cut-release-branch.sh:385`), so preflight's diff-B lists
  `SKILL.md` as differing from `dev` on every release, a non-blocking review line; the cut's tree check runs before the
  bump and does not see it. `scripts/sync-dev-after-release.sh` writes the version into its own fixed carriers, not into
  `VERSION_CARRIERS`, and classes a `SKILL.md` that `dev` changed since the previous tag as contested, so RELEASES.md §
  "After publish: sync `dev` with the release" has the releaser bump that one line in the sync PR. Step 1 says diff-B
  names the file.
- KTD9. **The harness runs against the binary CI builds.** `contract.sh`, `contract-lib.sh`, `stub-api.py`, `run.sh`
  with `fixtures/bin/xr`, `xr-sandbox.sh`, and `core-env-guard.sh` with `core-env-allowlist.tsv` come across, and
  `XR_BIN` becomes required. `fetch-xr.sh`, `pinned-xr.sh`, and `refresh.sh` fetch a released binary, and
  `surface-diff.sh` duplicates `scripts/check-surface-bump.sh`, so all four stay behind. The harness keeps its two
  groups: a closed port for every failure envelope and `stub-api.py` for every success document.
- KTD10. **A `Skill contract` CI job mirrors the `anc` job.** It shares `anc`'s `needs: scope` and `if:` condition,
  which already fire for the skill because `scripts/cargo-inputs.sh` counts every path under `crates/` as a cargo input.
  It builds `xr` at the dev profile with `--locked`, then runs `core-env-guard.sh`, `run.sh`, `contract.sh`, and
  `shellcheck --severity=warning` over `tests/skill/fixtures/bin/xr` alone: the required `ci / Shellcheck` already lints
  every tracked `*.sh`, and that file has no extension. The harness uses `jq` and `python3` from the runner image, so
  the job installs no tool `.github/tool-versions` would have to pin. Local runs have no hook counterpart; AGENTS.md §
  "Testing" names the command.
- KTD11. **PR1 carries the skill and its harness; PR2 carries the embedding.** Embedding second means the first embedded
  copy is already refreshed. In PR1 the harness rows and the skill text for the skill verbs keep describing PR1's
  binary, and PR2 moves them with the code.

### High-Level Technical Design

From the skill's files to an installed copy:

```mermaid
flowchart TB
  A[crates/xurl-cli/skills/xurl-rs/] -->|build.rs walks, sorted| B[OUT_DIR/skill_bundle.rs table]
  L[legacy_clone_files.txt] -->|build.rs| C[legacy table]
  B --> D[xr binary]
  C --> D
  D -->|skill install / update| E[staging dir beside destination]
  E -->|files, then .xr-skill.json| F[rename into the host destination]
```

How `skill update` treats what it finds at a location:

```mermaid
flowchart TB
  S[location] --> A{exists?}
  A -->|no, or empty dir| N[install fresh; update --all skips: not-installed]
  A -->|file| R1[destination-is-file]
  A -->|directory| B{only regular files and dirs?}
  B -->|no| X[refuse: destination-not-empty, refused_dir, fix-input]
  B -->|yes| C{.xr-skill.json present?}
  C -->|yes| D{every file matches the record?}
  C -->|no| E{.git origin names the old repo?}
  E -->|no| X
  E -->|yes| G{every non-.git file in the main table?}
  D -->|yes| W[swap in the embedded skill]
  D -->|no| X
  G -->|yes| W
  G -->|no| X
```

### Output Structure

```text
crates/xurl-cli/
  skills/xurl-rs/          consumer files, embedded in xr (PR1)
    SKILL.md
    getting-started.md
    references/            8 files
    templates/             4 files
    scripts/               _common.sh, dry-run-gate.sh, paginate.sh, README.md
  tests/skill/             harness, outside the package (PR1)
    contract.sh
    contract-lib.sh
    stub-api.py
    run.sh
    fixtures/bin/xr
    xr-sandbox.sh
    core-env-guard.sh
    core-env-allowlist.tsv
    evals/                 8 evals and a README
  src/cli/skill_install/
    legacy_clone_files.txt (PR2)
```

### System-Wide Impact

- **Envelope contract.** Two reasons leave the closed set, and `command_preview` leaves the skill verbs' envelope (KD7,
  OQ1); `schema/output.schema.json`, the README's "Which Errors Carry a Step" table, and `next_step_tests.rs` follow.
- **Existing installs.** `skill update` replaces every clean clone of the old repository's `main`, which includes
  Brett's own `~/.claude/skills/xurl-rs` (a clean clone at `92ec78c`).
- **Release process.** `SKILL.md` becomes a version carrier (KTD8).
- **Required checks.** Both rulesets gain `Skill contract` (R14).

### Risks & Dependencies

| Risk                                                                                                                                                                                                                                   | Mitigation                                                                                                                   |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| The release-profile `xr` built from `dev` at `a59c3b2f` is 10,645,328 bytes against the release PR's 11,000,000-byte ceiling, and the 18 consumer files are 226,067 bytes, leaving about 128 KB for the legacy table and the new code. | U5 measures the release build before and after; going over is a stop condition, and raising the ceiling is Brett's decision. |
| A macOS `.DS_Store` or other stray file in an install makes update refuse it.                                                                                                                                                          | The refusal is safe and its message names the first file that differs, so the user knows what to move.                       |
| A host ignores or rejects the frontmatter's `metadata` map.                                                                                                                                                                            | The Agent Skills specification defines it; U3 confirms each host's documented loader accepts it.                             |
| The fixed stub port 18099 collides with another listener.                                                                                                                                                                              | The CI job runs alone on its runner; a local collision shows as a harness failure naming the port.                           |
| `Skill contract` stays advisory until the rulesets are applied.                                                                                                                                                                        | The prime applies them after PR1 merges.                                                                                     |

---

## Implementation Units

### PR1: Skill and contract harness in xurl-rs

**Waits on:** nothing. PR1 is the bottom of the stack and targets `dev`.

### U1. Copy the skill and the harness

- **Goal:** the consumer files and the harness live in xurl-rs with their content unchanged apart from paths (R1, R3).
- **Requirements:** R1, R3; KTD2, KTD9.
- **Files:** create every file under `crates/xurl-cli/skills/xurl-rs/` and `crates/xurl-cli/tests/skill/` in the Output
  Structure.
- **Approach:** take the files from `~/dev/xurl-rs-skill` at `bfcdce2` with `git archive`, naming each path: `SKILL.md`,
  `getting-started.md`, `references`, `templates`, `scripts/_common.sh`, `scripts/dry-run-gate.sh`,
  `scripts/paginate.sh`, `scripts/README.md`, `LICENSE-MIT`, and `LICENSE-APACHE` for the skill, and `tests`,
  `fixtures`, and `evals` for the harness, less the four scripts KTD9 names. `scripts/` at `bfcdce2` also holds that
  repository's release and hook tooling (13 files, about 247 KB), which KTD1's walk would embed. Re-point the harness's
  paths to the new layout and make it fail with a clear message when `XR_BIN` is unset. Commit the copy on its own, so
  the diff against `bfcdce2` reads as paths only.
- **Test scenarios:**
  - `bash crates/xurl-cli/tests/skill/run.sh` passes (the tests of `check`).
  - `bash crates/xurl-cli/tests/skill/core-env-guard.sh` passes over the harness.
  - `contract.sh` with `XR_BIN` unset exits non-zero naming the variable.
  - A case-insensitive `git grep` of both directories for the name of the separate CLI that shares the X app finds
    nothing (R3); the slot brief supplies the name. `git grep` reads every tracked file, where `rg` honors the global
    ignore file, which lists `**/AGENTS.md`.
- **Verification:** markdownlint with the repository's config and `shellcheck --severity=warning` pass over the new
  files.

### U2. Frontmatter version and its guard

- **Goal:** `SKILL.md` names the `xr` version it supports, and a test and the release bump keep it equal to the crate
  version (R6, R7).
- **Requirements:** R6, R7; KD3, KD4; KTD8.
- **Files:** `crates/xurl-cli/skills/xurl-rs/SKILL.md`, a new `crates/xurl-cli/tests/all/skill_bundle_tests.rs` with
  `mod skill_bundle_tests;` in `tests/all/main.rs`, `scripts/release/release.env`, RELEASES.md § "Version carriers",
  `crates/xurl-cli/tests/skill/contract.sh`.
- **Approach:** the test reads the file from `common::workspace_root()`, parses the frontmatter as YAML, and fails
  naming both versions and the RELEASES.md step.
- **Test scenarios:**
  - The frontmatter at the crate's version passes.
  - A frontmatter version that differs fails with both values in the message; run it against a deliberately wrong value
    and quote the failure.
  - A `SKILL.md` without `metadata.xr-version` fails.
  - The harness row fails when `XR_BIN` reports another version.
- **Verification:** the release scripts' bats suite passes, since `scripts/release/` changed.

### U3. Brownfield refresh against the dev build

- **Goal:** every claim the skill makes holds for `xr` built from PR1's base, and its body names no version (R2, R8,
  R9).
- **Requirements:** R2, R8, R9; KD5.
- **Files:** files under `crates/xurl-cli/skills/xurl-rs/`, `crates/xurl-cli/tests/skill/contract.sh`,
  `crates/xurl-cli/tests/skill/evals/`.
- **Approach:** run `/create-agent-skills` in brownfield mode, following its `references/brownfield-skill-update.md`
  steps 0 to 9, against `crates/xurl-cli/skills/xurl-rs/` with `XR_BIN=target/debug/xr`. Scope the pass to the surface
  the 4.6.0 to 4.11.0 changelog sections and the unreleased `dev` PRs add or change, and probe only through
  `tests/skill/xr-sandbox.sh`. The sections on `skill install` and `skill update` stay as they are for U7. The sentences
  naming 4.5.2 (`SKILL.md` lines 12, 158, 165) go.
- **Execution note:** run evals offline only, against the closed port or the stub; no request reaches X.
- **Test scenarios:**
  - The harness passes every row against the `dev` build.
  - `rg -n '4\.(3\.0|5\.2)' crates/xurl-cli/skills/xurl-rs` finds nothing.
  - The create-agent-skills check script passes on the skill.
  - The adversarial review rounds the brownfield procedure budgets find no open P0 or P1.
- **Verification:** each `xr` regression found is listed in the PR body and sent to the coordinating session.

### U4. The `Skill contract` CI job and the docs that name it

- **Goal:** CI runs the harness on every pull request that reaches cargo, and both rulesets require it (R14).
- **Requirements:** R2, R14; KTD10.
- **Files:** `.github/workflows/ci.yml`, `.github/rulesets/protect-dev.json`, `.github/rulesets/protect-main.json`,
  AGENTS.md.
- **Approach:** copy the `anc` job's checkout, toolchain, cache, and build steps, with its SHA pins and a
  `timeout-minutes`. In AGENTS.md, § "Testing" gains the harness command and counts the job among the CI gates with no
  hook counterpart. A short paragraph names where the skill lives and how to refresh it.
- **Test scenarios:**
  - The job passes on PR1.
  - Breaking one harness row locally makes `contract.sh` fail; quote the failure, then restore the row.
  - `actionlint` and `scripts/check-workflow-concurrency.sh` pass.
- **Verification:** `jaq` over both ruleset files shows the `Skill contract` context.

### PR2: Offline install and update from the embedded skill

**Waits on:** PR1, merge order only. PR2 stacks on PR1's branch (`gh stack link --base dev`) and builds on its files.

PR2 is a separate PR under Brett's standing instruction (2026-12-01) to stack PRs within a slot.

### U5. Embed the skill and write it on install

- **Goal:** `skill install` writes the embedded files and the install record with no network and no git (R4, R5, R6).
- **Requirements:** R4, R5, R6; KD1; KTD1, KTD3, KTD4, KTD7.
- **Files:** `crates/xurl-cli/build.rs`, `crates/xurl-cli/Cargo.toml`,
  `crates/xurl-cli/src/cli/skill_install/skill.json`, `skill_install/mod.rs`, `skill_install/bundle.rs`,
  `skill_install/destination.rs`, `crates/xurl-cli/src/cli/env.rs`, `crates/xurl-cli/tests/all/cli_tests/skill.rs`; a
  new module under `skill_install/` when `bundle.rs` would pass 200 lines.
- **Approach:** install stops building a clone command; update still clones until U6.
- **Test scenarios:**
  - AE1, with `PATH` holding no `git`, comparing the installed files with the tree under
    `crates/xurl-cli/skills/xurl-rs/` read from `common::workspace_root()`, so a walk that skips a file fails; on unix,
    the `scripts/*.sh` files are executable and the rest are not.
  - AE1's home holds no `.claude` at all, so install creates the missing parents; a parent that cannot be created gives
    `io` naming the nearest directory that exists.
  - AE5.
  - `install --all` writes every host's destination under `XURL_SKILL_HOME`.
  - A destination that is a file gives `destination-is-file`, and a non-empty one gives `destination-not-empty` with
    `run-command` `xr skill update <host>`, both as today.
  - A read-only parent directory (unix) gives `io` at exit 1, its message naming the path, with a `fix-input` step
    carrying `docs`, the destination still absent and no staging directory left.
  - `--dry-run` reports `would_succeed: true`, carries no `command_preview`, and writes nothing.
- **Verification:** the release-profile `xr` measured before and after, both sizes quoted in the PR body, at or under
  11,000,000 bytes.

### U6. Update replaces only an unedited copy

- **Goal:** update replaces an unedited new install or old clone and refuses everything else (R10, R11, R12).
- **Requirements:** R10, R11, R12; KD2, KD6; KTD5, KTD6.
- **Files:** `skill_install/update.rs`, `skill_install/bundle.rs`, `skill_install/legacy_clone_files.txt`,
  `crates/xurl-cli/build.rs`, `crates/xurl-cli/tests/all/skill_update_tests.rs`.
- **Approach:** `Occupant` gains the cases the update flowchart needs. The refusal sentence says the directory differs
  from the skill `xr` installed and names the first differing path, rather than saying the directory holds something
  other than the skill. The tests cannot reach the old repository (KD2), so they build each old clone from content whose
  hash the table holds and the test can write exactly: `VERSION` as each release wrote it (`0.6.0\n` at `92ec78c`,
  `0.5.0\n` at `f19387c`), `LICENSE-MIT`, which the old `main` and this repository's root share byte for byte, and a
  `.git/config` naming the origin.
- **Execution note:** write AE3 and AE4 first and observe them failing against PR1's update, which replaces any clone
  whose origin matches; quote the failure.
- **Test scenarios:**
  - AE2, and the same with an HTTPS origin and an `ssh://` origin.
  - A clone whose files come from two of `main`'s commits is replaced.
  - AE3, AE4, and a clone with one tracked file modified are refused.
  - An origin naming another repository is refused, as today.
  - A symbolic link inside the directory is refused, as is a link standing in for the directory.
  - A directory with neither `.xr-skill.json` nor `.git` is refused, as is one whose record does not parse.
  - An unedited new install is replaced and its record rewritten, the path every later upgrade of `xr` takes; a new
    install holding a file the user added, or a `.git/` directory, is refused.
  - A new install missing one listed file is replaced.
  - On unix, a FIFO inside the directory is refused without the walk blocking, and a file with mode `000` is refused.
  - AE6, both halves.
  - `update --all` skips a host with nothing installed and refuses an edited host while updating the others.
  - Each case under `--dry-run` reports the real run's `would_succeed` and `reason` and writes nothing.
- **Verification:** `dry_run_guard.rs` and `walk_tests.rs` pass.

### U7. Remove the git path; move the docs and the harness with the code

- **Goal:** nothing in xurl-rs installs through git or documents doing so (R13), and the skill tells an agent when to
  update it (R15).
- **Requirements:** R13, R15; KD3, KD7; KTD11.
- **Files:**
  - Delete `skill_install/git.rs`.
  - Edit `crates/xurl-cli/src/cli/families/skill.rs`: the `skill`, `skill install`, and `skill update` long help, both
    `--dry-run` helps ("Print the resolved git command without spawning", "Print the resolved plan without removing or
    cloning"), and the `Examples:` lines.
  - Edit `crates/xurl-cli/src/cli/mod.rs`, the doc comment and `after_help` of `Commands::Skill` only: it holds the
    `skill` long help and its examples, and that long help names `AGENTS.md` where the skill's file is `SKILL.md`.
  - Edit `skill_install/render.rs`, `crates/xurl-cli/src/cli/envelope.rs`, `schema/output.schema.json`,
    `crates/xurl-cli/tests/all/next_step_tests.rs`, `crates/xurl-cli/tests/all/envelope_schema_tests.rs`, and
    `crates/xurl-cli/tests/all/golden_tests.rs`.
  - Edit `crates/xurl-cli/tests/common/invoke.rs`, whose `SkillEnv` sets the `clone_url` seam, and
    `crates/xurl-cli/tests/all/walk_tests.rs`, whose two skill tests assert `command_preview` and `git-clone-failed`.
  - Delete the `reason-git-clone-failed` and `reason-git-not-found` golden fixtures, and re-bless the `help-skill*`,
    `skill-install-*`, and `skill-update-*` fixtures and the `reason-destination-is-file`,
    `reason-destination-not-empty`, `reason-home-not-set`, `reason-not-installed`, and `reason-remove-failed` fixtures,
    which carry `command_preview`, wherever their content moved.
  - Edit `crates/xurl-cli/README.md` § "Skill Bundle" and "Which Errors Carry a Step", SECURITY.md,
    `.github/ISSUE_TEMPLATE/skill-bundle.yml`, CONCEPTS.md ("Skill install", "Skill host", "Skill destination", and a
    new "Install record" entry), and AGENTS.md.
  - Create `docs/migrating/v4.12.0.md`.
  - In the skill: `SKILL.md`, `references/self-introspection.md`, `references/output-envelope.md`, and the skill-verb
    rows of `crates/xurl-cli/tests/skill/contract.sh`.
- **Approach:** re-bless only where AGENTS.md § "Adding a command family" says content moved. Regenerate completions and
  response schemas if their inputs changed. The README's "Skill Bundle" section and the migration guide tell a user who
  upgrades `xr` to run `xr skill update --all`, which replaces an unedited clone of the old repository; the guide also
  says what replaces `command_preview` and the two reasons for an agent that branched on them.
- **Test scenarios:**
  - `next_step_tests.rs` holds the closed set without the two reasons.
  - `xr skill install --help` and `xr skill update --help` mention neither git nor `AGENTS.md`.
  - A harness row asserts `SKILL.md` carries R15's instruction next to the frontmatter version it compares.
  - `git grep -n -E 'git-clone-failed|git-not-found|command_preview|xurl-rs-skill' -- ':!docs/plans' ':!**/CHANGELOG.md'
    ':!docs/migrating'` finds only the KTD5 constant and the old-clone origins in `skill_update_tests.rs`. `git grep`
    and not `rg`, because `rg` skips hidden directories such as `.github/` and honors the global ignore file, which
    lists `**/AGENTS.md`; today both AGENTS.md and `.github/ISSUE_TEMPLATE/skill-bundle.yml` hold hits `rg` misses.
  - The harness passes against PR2's binary.
- **Verification:** `scripts/generate-completions.sh` leaves `completions/` unchanged or the change is committed.

### PR3: Rewrite the skill against the embedding binary

**Waits on:** PR2, merge order only. PR3 stacks on PR2's branch and rewrites its skill files. The three PRs merge
together, so no merged state carries a skill that leaves command families out.

### U8. Rewrite the skill against the embedding binary (PR3)

- **Goal:** the skill `xr` carries describes the `xr` that carries it. Every command family is reachable from
  `SKILL.md`, and `SKILL.md` has the create-agent-skills shape: the outcome, the done condition, the boundaries, and a
  route to each reference at the point of use.
- **Requirements:** R3 and R15 hold for the rewritten text.
- **Files:** `crates/xurl-cli/skills/**` and `crates/xurl-cli/tests/skill/**`; harness rows move with the text they pin.
- **License:** the skill's `LICENSE-MIT` and `LICENSE-APACHE` are removed. `SKILL.md`'s frontmatter carries
  `license: MIT OR Apache-2.0`, and each script in `scripts/` carries the matching SPDX line. The legacy table keeps
  their hashes, since an old clone still holds both files and the swap removes them.
- **Approach:** create-agent-skills brownfield mode, all its steps. The baseline is `xr` 4.5.2, the release the old
  repository last verified the skill against; the target is the binary PR2 builds, probed only through
  `tests/skill/xr-sandbox.sh`. The binary stays the source of truth: the skill adds routing and the workflow rules
  `--help` cannot state, one route per command family and none per verb. Text that moves is relocated, not compressed.
- **Test scenarios:**
  - A harness row fails when `xr --help` lists a command that neither `SKILL.md` nor a file it routes to names; it is
    observed failing on PR2's skill text first.
  - The harness, `run.sh`, the core-env guard, ShellCheck, `skill_bundle_tests`, and the skill check pass against PR2's
    binary, and R3's check finds nothing.
  - Adversarial review rounds, each a separate read-only process, find no P0 or P1.
  - No behavior eval runs: the before-and-after trigger eval over `tests/skill/evals/` is skipped by Brett's decision,
    and PR3's body lists it under "Not in scope".

### PR4: Change the host set

**Waits on:** PR3, merge order only. PR4 stacks on PR3's branch, and the four PRs merge together.

### U9. Change the hosts `xr skill` knows (PR4)

- **Goal:** `xr skill install` and `xr skill update` know nine hosts, named as Compound Engineering names them, each
  with the skills folder its product documents: `antigravity`, `claude`, `codex`, `copilot`, `cursor`, `droid`,
  `hermes`, `openclaw`, and `opencode`. `claude_code` is `claude`, `factory` is `droid`, `kiro` is gone, and
  `antigravity`, `copilot`, `hermes`, and `openclaw` are new.
- **Requirements:** R3 and R15 hold for the changed text; the Decision ledger line of 2026-12-17 sets the host set.
- **Files:** `crates/xurl-cli/src/cli/skill_install/skill.json`, `crates/xurl-cli/src/cli/skill_install/destination.rs`,
  `crates/xurl-cli/build.rs`,
  `crates/xurl-cli/src/cli/families/skill.rs`, `crates/xurl-cli/src/cli/mod.rs` (the `Skill` doc comment and
  `after_help`), `crates/xurl-cli/src/cli/commands/examples.rs`, `crates/xurl-cli/skills/**`, `crates/xurl-cli/tests/**`,
  `completions/**`, `crates/xurl-cli/README.md`, `.github/ISSUE_TEMPLATE/skill-bundle.yml`, `MIGRATING.md`,
  `docs/migrating/v4.12.0.md`, and this plan. `AGENTS.md`, `SECURITY.md`, and `CONCEPTS.md` name no host and need no edit.
- **Approach:** the model is gstack's install hosts, with CE's names. Each new host's folder is checked against the
  product's own documentation, and a documented variable that moves it goes in `config_dir_env` or `base_dir_env` with
  its source: `COPILOT_HOME`, `HERMES_HOME`, and `OPENCLAW_STATE_DIR` replace the hidden directory, and `OPENCLAW_HOME`
  stands in for `~`, which `build.rs` accepts as a `replaces` value. An old name gets clap's ordinary unknown-host
  error, which may carry its own similar-value tip: no table of retired names and no message of `xr`'s that names a
  replacement. A copy under `~/.kiro/skills/xurl-rs` is left alone, and the `MIGRATING.md` row says so. A `products` map
  in `skill.json` names each host's product, and `skill install --help` and `skill update --help` print it as a `Hosts:`
  block, so a host whose name is not its product's (`droid`) can be found. A value of `XURL_SKILL_HOME` or of a host's
  variable that is `~` or starts with `~/` expands against the resolver's `HOME` in `skill_install/destination.rs`,
  since Hermes and OpenClaw document `~` in theirs and a literal `~` made a folder of that name below the current
  directory.
- **Test scenarios:**
  - Each host resolves to its folder, and the hosts `xr` knows are exactly the nine.
  - `OPENCLAW_STATE_DIR` wins over `OPENCLAW_HOME` and over `XURL_SKILL_HOME`; `OPENCLAW_HOME` stands in for `~` only
    while `XURL_SKILL_HOME` is unset.
  - `claude_code`, `factory`, and `kiro` are refused as any unknown word is, for `install` and for `update`.
  - `install --all` and `update --all` leave a copy under `~/.kiro` untouched and report no `kiro`.
  - A leading `~` in `XURL_SKILL_HOME`, a host's config-directory variable, or a base-directory variable resolves
    against `HOME`, also for the legacy copy; with `HOME` unset it is `home-not-set`; a `~` that does not lead the value
    stays as given.
  - The goldens, the completions, and the harness rows match, and the harness passes.
- **Not in scope:** `OPENCLAW_PROFILE`, which moves OpenClaw to `~/.openclaw-<profile>` and would need a templated
  destination; Hermes's native Windows folder, which `HERMES_HOME` reaches; the Antigravity App's folders; structured
  fields (the bad word and the valid hosts) on the unknown-host envelope, which is clap's error for every enum argument.

---

## Verification Contract

| Gate            | Command                                                                                                                                                                | Applies to              |
| --------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------- |
| Format          | `cargo fmt --check`                                                                                                                                                    | every unit              |
| Lint            | `cargo clippy --workspace -- -D warnings`                                                                                                                              | every unit              |
| Tests           | `cargo nextest run --workspace --no-fail-fast`                                                                                                                         | each PR before its push |
| Doc tests       | `cargo test --doc --workspace`                                                                                                                                         | each PR                 |
| Harness         | `XR_BIN=target/debug/xr bash crates/xurl-cli/tests/skill/contract.sh`, `bash crates/xurl-cli/tests/skill/run.sh`, `bash crates/xurl-cli/tests/skill/core-env-guard.sh` | U1 to U4, U7            |
| Shell           | `shellcheck --severity=warning` over `crates/xurl-cli/tests/skill/` and `crates/xurl-cli/skills/xurl-rs/scripts/`                                                      | PR1                     |
| Markdown        | `markdownlint-cli2` over changed `.md` files                                                                                                                           | both PRs                |
| Release scripts | the bats suite `scripts/hooks/pre-push` runs when `scripts/release/` changes                                                                                           | U2                      |
| Binary size     | `cargo build --release --bin xr`, then the byte size of `target/release/xr`, at most 11,000,000                                                                        | U5                      |
| Goldens         | `XURL_GOLDEN_BLESS=1 cargo test -p xurl-rs --test all golden_tests::`, only for fixtures whose content moved                                                           | U7                      |
| Completions     | `scripts/generate-completions.sh`                                                                                                                                      | U7                      |
| Pre-push mirror | `timeout -s INT -k 30 1500 git push`, in the background                                                                                                                | each push               |

Every `xr` the units run sets `XURL_TOKEN_STORE` to a scratch path, and no run sends a request to X: the harness uses a
closed port and `stub-api.py`.

## Definition of Done

- All four PRs are green, out of draft, with every review's verdict in a PR comment and a line in the Review log below.
- AE1 to AE6 each pass as a test.
- The release-profile `xr` is at or under 11,000,000 bytes, measured.
- The U7 `git grep` check finds only the KTD5 constant and the old-clone origins in `skill_update_tests.rs`, and R3's
  check finds nothing.
- No code from an abandoned approach remains in either diff.

| Unit | Done when                                                                                            |
| ---- | ---------------------------------------------------------------------------------------------------- |
| U1   | The copy commit's diff against `bfcdce2` shows paths only, and `run.sh` and the core-env guard pass. |
| U2   | The version test passes, and was observed failing on a wrong value.                                  |
| U3   | The harness passes against the `dev` build, and no body sentence names a version.                    |
| U4   | `Skill contract` passes on PR1, and both rulesets name it.                                           |
| U5   | AE1 and AE5 pass, and the size is measured.                                                          |
| U6   | AE2, AE3, AE4, and AE6 pass, AE3 and AE4 having been observed failing first.                         |
| U7   | The git path is gone, the goldens and docs match, and the migration guide exists.                    |
| U8   | The rewritten skill names every command family and passes its gates; PR3 records the skipped eval.   |
| U9   | The nine hosts resolve to their folders, an old name is an unknown host, and the harness passes.     |

---

## Appendix

### Sources

- Current skill verbs: `crates/xurl-cli/src/cli/skill_install/mod.rs` (pipeline, `InstallError`, `with_next_step`),
  `bundle.rs` (`Occupant::of`, `same_repository`, `Staging`, `replace_with_clone`), `update.rs` (`update_envelope`,
  `refusal_message`), `git.rs`, `render.rs`, `destination.rs`, `skill.json`, and `crates/xurl-cli/build.rs`
  (`emit_skill_hosts`).
- Envelope: `crates/xurl-cli/src/cli/envelope.rs` (the `Reason` enum and its doc list), `schema/output.schema.json`
  (`command_preview`).
- CI model: the `anc` job in `.github/workflows/ci.yml`, and `scripts/cargo-inputs.sh` rule 1.
- Release carriers: `scripts/release/release.env` (`VERSION_CARRIERS`), RELEASES.md § "Version carriers".
- Source repository: `~/dev/xurl-rs-skill` (machine-local), `dev` at `bfcdce2` for the files, `main` at `92ec78c` for
  the legacy table, and its AGENTS.md § "Refreshing the bundle against a new `xr`".
- Learnings:
  `docs/solutions/logic-errors/a-run-command-recovery-step-can-name-a-command-that-deletes-what-the-error-refused-to-touch.md`
  (R11), `docs/solutions/developer-experience/verify-cli-success-paths-with-a-stub-server-not-a-closed-port.md` (KTD9),
  `docs/solutions/developer-experience/skill-version-spdx-and-upstream-mirror-provenance.md` (KD3, KD4).
- Agent Skills specification, frontmatter fields: <https://agentskills.io/specification> (KTD8).
- Prior art for `destinations`: brettdavies/agentnative-cli `src/skill_install.rs` (KTD7).
- Refresh procedure: the create-agent-skills skill's `references/brownfield-skill-update.md` (U3).

## Developer Experience Review

### Persona

| Field        | Value                                                                                               |
| ------------ | --------------------------------------------------------------------------------------------------- |
| Who          | An AI coding agent that installs or updates the skill, then loads it to drive `xr`                  |
| Also         | A developer who runs `xr skill install <host>` once by hand                                         |
| Context      | Non-interactive shell, often no network policy guarantees, reads `--output json` and branches on it |
| Goal         | A skill on disk that matches the `xr` it drives, in one command                                     |
| Tolerance    | Low: an error without a runnable step or a `docs` link ends in a guess or an escalation             |
| Product type | CLI tool (primary) and the Claude Code skill it ships                                               |
| Mode         | DX POLISH, within the settled decisions; no new verbs or flags                                      |

### Empathy narrative

I am an agent asked to set up the X skill. I run `xr skill install claude --output json`. Today that clones a
repository that is private, so I get `git-clone-failed` and a `retry` step that fails the same way every time; on a host
without git I get `git-not-found` instead. Nothing I can run fixes it. After this plan the same command writes the files
from the binary with no network and no git, and the envelope names the destination. When I load the skill,
`metadata.xr-version` tells me which `xr` it describes, and `SKILL.md` tells me to compare it with `xr --version` and to
run `xr skill update <host>` when they differ. If I edited a file, update refuses, names the file, and points me at the
README section that explains why.

### Competitive benchmark

| Tool                  | How the skill reaches disk                     | Offline | Version recorded                 | Replaces an older copy          |
| --------------------- | ---------------------------------------------- | ------- | -------------------------------- | ------------------------------- |
| mpyw/go-skill-embed   | Embedded; `skill install`, `uninstall`, `list` | yes     | not stated                       | not stated                      |
| mpyw/rust-skill-embed | Embedded; agent-to-directory table             | yes     | not stated                       | not stated                      |
| work-cli PR #11       | Embedded `SKILL.md` and references             | yes     | not stated                       | not stated                      |
| berthy issue #338     | Embedded with `go:embed`; `--dir`              | yes     | written into the file at install | not stated                      |
| unifly PR #57         | Embedded; `--claude` or `--dir`                | yes     | not stated                       | not stated                      |
| anc                   | Downloads an archive                           | no      | not stated                       | not stated                      |
| `xr` 4.11.0           | `git clone` of a private repository            | no      | `VERSION` file (bundle's own)    | `git pull`, which now fails     |
| `xr` after this plan  | Embedded; host table                           | yes     | `metadata.xr-version` = `xr`'s   | unedited copy or old clone only |

Rank after the plan: Champion. The time to a working install goes from never (the clone fails) to one command that
finishes in well under a minute (an estimate until U5 measures it).

### Magical moment

`xr skill install claude` works with the network off, at once, and the installed `SKILL.md` names the exact `xr`
version it describes. The vehicle is the existing command; R1, R2, KD3, and AE1 carry it, and U5's test runs it with no
network and no git on `PATH`.

### Journey map

| Stage    | What the agent does                    | Friction in the plan as written                              | Resolution                    |
| -------- | -------------------------------------- | ------------------------------------------------------------ | ----------------------------- |
| Discover | Reads `xr skill --help`                | Help says it clones a repository and names `AGENTS.md`       | U7 rewrites the help          |
| Install  | `xr skill install <host>`              | A write failure did not name the path                        | R13: message names the path   |
| Load     | Reads `SKILL.md` and its frontmatter   | None                                                         | KD3, U2                       |
| Use      | Runs `xr` commands from the references | Claims stale since 4.5.2                                     | U3 refresh, the harness in CI |
| Upgrade  | Upgrades `xr`                          | Nothing tells the agent the skill now describes the old `xr` | R15                           |
| Update   | `xr skill update --all`                | An edited copy was refused without naming the file or `docs` | R11, AE3                      |
| Recover  | Reads a failed swap                    | The staging directory holding the old copy was not named     | KTD3                          |
| Migrate  | Branches on the removed reasons        | Nothing said what replaces them                              | U7 migration guide            |

### First-time confusion report

1. "Print the resolved git command" in `--dry-run` help, with no git in the product. Addressed: U7.
2. The long help names `AGENTS.md`; the file is `SKILL.md`. Addressed: U7.
3. Update refuses an edited copy without saying which file. Addressed: R11, AE3.
4. An install write failure names no path. Addressed: R13.
5. After an `xr` upgrade nothing flags the skill as stale. Addressed on the skill side: R15. An `xr`-side warning is not
   in scope.
6. An agent that branched on `git-clone-failed` or read `command_preview` loses both. Addressed: U7's migration guide.
7. A failed restore leaves the old copy in a staging directory nobody names. Addressed: KTD3.

### Error path matrix

| Path                            | Reason                  | Step                   | Before this review  | After        |
| ------------------------------- | ----------------------- | ---------------------- | ------------------- | ------------ |
| Install over an existing bundle | `destination-not-empty` | `run-command` (update) | passes              | passes       |
| Update over an edited copy      | `destination-not-empty` | `fix-input`            | no `docs`, no file  | R11, AE3     |
| Install write fails             | `io`                    | `fix-input`            | no path             | R13, U5 test |
| Update swap cannot restore      | `remove-failed`         | `fix-input`            | staging dir unnamed | KTD3         |

### NOT in scope

- A `differing_path` envelope key: the message names the file, and the smallest change adds no key.
- An `xr`-side warning when an installed skill is older than the binary: R15 puts the check in the skill.
- A `--dir` flag like berthy's and unifly's: the host table picks the directory, and the brief adds no flag.
- Moving the skill verbs' errors off stdout: a documented contract that predates this plan.
- Any fix for released `xr` 4.11.0 and earlier: KD2 settles that users upgrade.
- A repository-root `SKILL.md`.
- A test for the swap's failed restore: a rare path, covered by KTD3's message alone.

No TODOS.md entries: each item above is a scope decision, not deferred debt.

### What already exists

- `skill.json` and `destination.rs`: the host table and destinations, kept; `skill.json` trades its clone commands for a
  `destinations` map (KTD7).
- `bundle.rs`: `Occupant::of` (a `symlink_metadata` walk), `Staging`, and the swap, which the embedded write reuses.
- The `destination-not-empty` refusal with its `run-command` step for an existing bundle (R11 keeps it).
- `OutputConfig::carry` and the `--dry-run` envelope, so new steps carry the caller's format with no new code.
- The harness from the old repository: `contract.sh`, `stub-api.py`, `core-env-guard.sh`, `run.sh` (U1).
- README § "Skill Bundle", `.github/ISSUE_TEMPLATE/skill-bundle.yml`, and the three learnings in Sources.

### Implementation checklist

```text
[x] Time to a working install: one command, no network, no git (U5 measures it)
[x] Installation is one command: xr skill install <host>
[x] First run produces meaningful output: the envelope names each destination
[x] Magical moment via the existing command (AE1)
[x] Every error carries reason, exit_code, message, value, and next_step (R11, R13, KTD3)
[x] CLI naming unchanged: install, update, --all, --dry-run
[x] Defaults: the host table picks each directory
[x] Docs examples run as written (U7 rewrites them; the harness checks the skill's)
[x] Upgrade path: README and docs/migrating/v4.12.0.md (U7)
[ ] Deprecation warnings: none; the removed reasons go in one release with the guide (OQ1)
[-] TypeScript types, free tier, docs search, community channel: not applicable
[x] Works in CI: the Skill contract job (U4)
[x] Changelog: generated from each PR's Changelog section
```

## Implementation Tasks

Synthesized from this review's findings. Each task derives from a finding above. Estimates assume about 20x for a fix
with a test and 30x for docs.

- [ ] **T1 (P1, human: ~1h / CC: ~5min)**: skill: tell the agent to compare `metadata.xr-version` with `xr --version`
  - Surfaced by: Pass 5 (Upgrade), journey stage Upgrade; R15
  - Files: `crates/xurl-cli/skills/xurl-rs/SKILL.md`, `crates/xurl-cli/tests/skill/contract.sh`
  - Verify: the harness row R15 names passes
- [ ] **T2 (P1, human: ~2h / CC: ~10min)**: cli: name the first differing file and carry `docs` on update's refusal
  - Surfaced by: Pass 3 (Errors), CAP6:fix on the edited-copy refusal; R11, AE3
  - Files: `crates/xurl-cli/src/cli/skill_install/update.rs`, `crates/xurl-cli/src/cli/skill_install/mod.rs`
  - Verify: AE3's test, observed failing first
- [ ] **T3 (P1, human: ~1h / CC: ~5min)**: cli: name the path and the OS error on an install write failure
  - Surfaced by: Pass 3 (Errors), CAP6:context; R13
  - Files: `crates/xurl-cli/src/cli/skill_install/mod.rs`, `crates/xurl-cli/src/cli/skill_install/bundle.rs`
  - Verify: U5's read-only-parent test
- [ ] **T4 (P2, human: ~30min / CC: ~3min)**: cli: name the staging directory when the swap cannot restore
  - Surfaced by: Pass 3 (Errors), CAP6:recovery; KTD3
  - Files: `crates/xurl-cli/src/cli/skill_install/bundle.rs`
  - Verify: read the message in review; no test (NOT in scope)
- [ ] **T5 (P1, human: ~1h / CC: ~5min)**: cli: drop git and `AGENTS.md` from the skill family's help
  - Surfaced by: confusion items 1 and 2; U7
  - Files: `crates/xurl-cli/src/cli/families/skill.rs`, the `help-skill*` golden fixtures
  - Verify: U7's help test and the re-blessed goldens
- [ ] **T6 (P2, human: ~1h / CC: ~5min)**: docs: upgrade guidance and replacements for the removed reasons
  - Surfaced by: Pass 5 (Upgrade), confusion item 6; U7
  - Files: `crates/xurl-cli/README.md`, `docs/migrating/v4.12.0.md`
  - Verify: markdownlint, and U7's `git grep` check

From the eng review (estimates assume about 20x for a fix with a test, 50x for tests alone):

- [ ] **T7 (P1, human: ~30min / CC: ~3min)**: skill: copy only the 18 consumer files, naming each path to `git archive`
  - Surfaced by: Scope Challenge S1; U1
  - Files: `crates/xurl-cli/skills/xurl-rs/`
  - Verify: the release-profile size in U5, and `git ls-files crates/xurl-cli/skills/xurl-rs | wc -l` prints 18
- [ ] **T8 (P1, human: ~1h / CC: ~5min)**: cli: create the destination's missing parents before staging
  - Surfaced by: Architecture A1; KTD3, R13
  - Files: `crates/xurl-cli/src/cli/skill_install/bundle.rs`, `crates/xurl-cli/src/cli/skill_install/mod.rs`
  - Verify: U5's missing-parent and read-only-home tests
- [ ] **T9 (P2, human: ~15min / CC: ~2min)**: cli: read the install record with unknown keys ignored
  - Surfaced by: Architecture A2; KTD4
  - Files: `crates/xurl-cli/src/cli/skill_install/bundle.rs`
  - Verify: review of the record type, which derives no `deny_unknown_fields`
- [ ] **T10 (P1, human: ~2h / CC: ~10min)**: cli: an unlisted path and an unreadable file are edits
  - Surfaced by: Architecture A3, Test gaps G3 and G4; KTD6
  - Files: `crates/xurl-cli/src/cli/skill_install/bundle.rs`, `crates/xurl-cli/tests/all/skill_update_tests.rs`
  - Verify: U6's FIFO and mode-`000` tests
- [ ] **T11 (P2, human: ~15min / CC: ~2min)**: release: RELEASES.md step 1 says preflight's diff-B names `SKILL.md`
  - Surfaced by: Architecture A4; KTD8
  - Files: RELEASES.md
  - Verify: markdownlint
- [ ] **T12 (P2, human: ~15min / CC: ~2min)**: build: write each embedded path through `{:?}`
  - Surfaced by: Architecture A5; KTD1
  - Files: `crates/xurl-cli/build.rs`
  - Verify: `ci / Windows check` passes on PR2
- [ ] **T13 (P1, human: ~15min / CC: ~2min)**: tests: run the R3 and U7 checks with `git grep`
  - Surfaced by: Code Quality C1; U1, U7
  - Files: none (verification commands)
  - Verify: the U7 command lists only the KTD5 constant and `skill_update_tests.rs`
- [ ] **T14 (P1, human: ~1h / CC: ~10min)**: tests: move the walk helper, its two tests, and five goldens with git
  - Surfaced by: Code Quality C2; U7
  - Files: `crates/xurl-cli/tests/common/invoke.rs`, `crates/xurl-cli/tests/all/walk_tests.rs`,
    `crates/xurl-cli/tests/golden/reason-*.golden`
  - Verify: `cargo nextest run -p xurl-rs --test all walk_tests:: golden_tests::`
- [ ] **T15 (P2, human: ~15min / CC: ~2min)**: ci: the `Skill contract` job shellchecks `fixtures/bin/xr` alone
  - Surfaced by: Code Quality C3; KTD10
  - Files: `.github/workflows/ci.yml`
  - Verify: `actionlint`, and the job's log
- [ ] **T16 (P1, human: ~3h / CC: ~15min)**: tests: AE1 against the source tree, the plain update path, and fixtures
  - Surfaced by: Test gaps G1, G2, G5; U5, U6
  - Files: `crates/xurl-cli/tests/all/cli_tests/skill.rs`, `crates/xurl-cli/tests/all/skill_update_tests.rs`
  - Verify: each new test observed failing against PR1's binary where the behavior is new

## DX Review Scorecard

```text
+====================================================================+
|              DX PLAN REVIEW — SCORECARD                             |
+====================================================================+
| Dimension            | Score  | Prior  | Trend  |
|----------------------|--------|--------|--------|
| Getting Started      |  9/10  |  6/10  | +3 ↑   |
| API/CLI/SDK          |  8/10  |  8/10  |  0     |
| Error Messages       |  8/10  |  6/10  | +2 ↑   |
| Documentation        |  8/10  |  6/10  | +2 ↑   |
| Upgrade Path         |  8/10  |  6/10  | +2 ↑   |
| Dev Environment      |  8/10  |  8/10  |  0     |
| Community            |  7/10  |  7/10  |  0     |
| DX Measurement       |  7/10  |  6/10  | +1 ↑   |
+--------------------------------------------------------------------+
| TTHW                 | <1 min | never  | ↑      |
| Competitive Rank     | Champion                                    |
| Magical Moment       | designed via xr skill install <host>        |
| Product Type         | CLI tool + Claude Code skill                |
| Mode                 | POLISH                                      |
| Overall DX           |  8/10  | 6.6/10 | +1.4 ↑ |
+====================================================================+
| DX PRINCIPLE COVERAGE                                               |
| Zero Friction      | covered                                        |
| Learn by Doing     | covered                                        |
| Fight Uncertainty  | covered                                        |
| Opinionated + Escape Hatches | gap: no --dir (NOT in scope)         |
| Code in Context    | covered                                        |
| Magical Moments    | covered                                        |
| Agents Are Users   | covered                                        |
+====================================================================+
```

Prior is the plan as written, before this review. No pass is below 6; Community and DX Measurement stay at 7, since the
plan adds no channel or metric and the brief names none. TTHW `<1 min` is an estimate until U5 measures it.

Unresolved decisions: none.

## Engineering Review

### Scope challenge

The plan changes more than 8 files (about 45 across both PRs, counting goldens) and adds two pieces of state: the
install record and the legacy table. The complexity gate tripped. No feature is cut: every unit carries a settled
decision. Structure: the original arrangement stands, because no smaller one keeps the approved contracts. Recognizing
an old clone by origin alone, as today, deletes an edited clone (KD6); comparing a new install against the embedded
table instead of a record cannot judge an install an older `xr` wrote (KTD4); dropping the table leaves every old clone
refused, which strands every existing install. Decided from that evidence under the review rule that an agent answers
what evidence settles. Result: scope accepted as-is.

- **S1** [INFORMATIONAL] (confidence: 9/10) U1 — `git archive bfcdce2 … scripts` also copies the old repository's
  release and hook tooling: 13 files, about 247 KB (`scripts/release/*`, `scripts/hooks/*`,
  `scripts/generate-changelog.py`, `scripts/sync-dev-after-release.sh`, `scripts/check-workflow-concurrency.sh`). KTD1
  walks the whole directory, so they would ship inside `xr` and overrun the size ceiling. Fixed: U1 names each path.
- **S2** [INFORMATIONAL] (confidence: 10/10) Risks — the size baseline was the 4.11.0 build. Re-measured on `dev` at
  `a59c3b2f`: 10,645,328 bytes `[measured: cargo build --release --locked --bin xr]`; consumer files 226,067 bytes
  `[measured: git ls-tree -l bfcdce2]`; headroom about 128 KB `[derived]`. Fixed in the risk row.

Reality rows:

| Premise                                                   | Receipt                                                             | Verdict    |
| --------------------------------------------------------- | ------------------------------------------------------------------- | ---------- |
| `exclude = ["tests/"]` keeps the harness out of the crate | `crates/xurl-cli/Cargo.toml:15`                                     | verified   |
| Both repositories force LF                                | `.gitattributes` and the old `main`'s, `* text=auto eol=lf`         | verified   |
| `sha2` is in the lockfile through `xdk-rs`                | `Cargo.lock:2054`, `crates/xdk/Cargo.toml:73`                       | verified   |
| Origin is read from `.git/config`, never by spawning git  | `crates/xurl-cli/src/cli/skill_install/bundle.rs:86-100`            | verified   |
| `Staging::beside` needs the parent to exist               | `bundle.rs:141` (`fs::create_dir`)                                  | verified   |
| 7 commits and 218 pairs on the old `main`                 | `git rev-list --count main`; `git ls-tree -r` per commit, `sort -u` | verified   |
| `scripts/cargo-inputs.sh` counts every path under crates/ | `scripts/cargo-inputs.sh:27`                                        | verified   |
| `anc` runs on `needs: scope` with a pull-request `if:`    | `.github/workflows/ci.yml:786-789`                                  | verified   |
| `ci / Shellcheck` lints every tracked `*.sh`              | brettdavies/.github `rust-ci.yml:409-421` at `690314f`              | verified   |
| The walk helper isolates the skill home                   | `crates/xurl-cli/tests/common/invoke.rs:294-313`                    | verified   |
| `common::workspace_root()` exists                         | `crates/xurl-cli/tests/common/mod.rs:145`                           | verified   |
| The size ceiling is 11,000,000 bytes                      | `.github/workflows/ci.yml:794`                                      | verified   |
| Hosts accept the frontmatter `metadata` map               | U3 confirms against each host's documented loader                   | unverified |

```text
REALITY: premise-table pass 13 premises, unverified=1 (hosts' metadata support, U3 checks it) crates/xurl-cli/Cargo.toml:15
REALITY: already-done pass origin/dev has no commit on the skill code since 2026-12-16, only this plan's docs/plans/2026-12-16-2358-feat-embedded-offline-skill-bundle-plan.md:1
REALITY: surface-check pass skill install/update, --all, --dry-run, XURL_SKILL_HOME match their clap declarations crates/xurl-cli/src/cli/families/skill.rs:35
REALITY: binding-decisions pass no branch decision names the skill bundle; KD1 to KD7 stand crates/xurl-cli/src/cli/skill_install/mod.rs:87
REALITY: numbers finding size baseline re-measured on dev, 10,645,328 bytes and 226,067 bytes of files .github/workflows/ci.yml:794
REALITY: deferred-asks pass no linked issue; the handoff's open points are each settled in a KD or KTD scripts/release/release.env:17
REALITY: pr-count pass two stacked PRs under the standing stacking instruction; the extra PR costs one ce-code-review round crates/xurl-cli/src/cli/skill_install/bundle.rs:166
```

### Architecture

No new public module: everything stays inside `skill_install`, and the one new boundary is the install record, a format
later and earlier `xr` builds both read (A2). Red flags: the version pair in `SKILL.md` and `Cargo.toml` is a hand-kept
pair that U2's test holds together; the embedded file list is derived; the legacy table never changes. None open.

- **A1** [INFORMATIONAL] (confidence: 9/10) `bundle.rs:141` —
  `let path = dest.with_file_name(...); fs::create_dir(&path)?;` needs the destination's parent. `git clone` created
  missing parents, so on a home with no `~/.claude/skills` the embedded install fails. AE1 would catch it. Fixed: KTD3
  and R13 create the parents first and name the nearest existing directory on failure. Prior learning applied:
  `docs/solutions/logic-errors/create-dir-all-failure-names-a-missing-directory-so-name-the-nearest-one-that-exists.md`.
- **A2** [INFORMATIONAL] (confidence: 7/10) KTD4 — a reader with `deny_unknown_fields` would refuse every install a
  later `xr` writes with an added key, which update then refuses to replace. Fixed: KTD4 ignores unknown keys.
- **A3** [INFORMATIONAL] (confidence: 6/10) KTD6 — the plan did not say what a file the walk cannot read is. Treating it
  as a match would delete a file nobody verified (KD6). Fixed: it is an edit, and an unlisted path is an edit without a
  read.
- **A4** [INFORMATIONAL] (confidence: 9/10) `scripts/release/preflight.sh:1191` —
  `grep -Ev '^((.*/)?(Cargo\.toml|Cargo\.lock|package\.json|…|VERSION|CHANGELOG\.md))$'` is canon's own carrier list,
  not release.env's, so diff-B names `SKILL.md` on every release. Non-blocking; the cut's check A runs before the bump
  (`cut-release-branch.sh:379-393`), and `sync-dev-after-release.sh` does not carry the version into a contested
  `SKILL.md`. Fixed: KTD8 and RELEASES.md say so.
- **A5** [INFORMATIONAL] (confidence: 7/10) KTD1 — an absolute Windows path written raw into the generated source holds
  `\U` and fails the build on the Windows jobs. Fixed: paths go through `{:?}`.

### Code quality

- **C1** [INFORMATIONAL] (confidence: 10/10) U7 — `rg --debug` shows
  `ignoring ./AGENTS.md: … Gitignore … "**/AGENTS.md"` from the global ignore file, and `rg` skips `.github/`; AGENTS.md
  line 156 names `git-clone-failed`. The check also could not pass as written, since AE2's tests carry the old origin.
  Fixed: U1 and U7 use `git grep`, run against today's tree to confirm the pathspecs.
- **C2** [INFORMATIONAL] (confidence: 9/10) U7 Files — `tests/common/invoke.rs:304-313` sets `clone_url`,
  `tests/all/walk_tests.rs` asserts `command_preview` and `git-clone-failed`, and five `reason-*` goldens carry
  `command_preview`. A slot brief's `Touches:` built from the Files list would have its push denied. Fixed.
- **C3** [INFORMATIONAL] (confidence: 8/10) KTD10 — the job's `shellcheck` over every harness script repeats the
  required `ci / Shellcheck`. Fixed: it lints the one file that check misses, `fixtures/bin/xr`.

### Tests

Framework: cargo-nextest (AGENTS.md § Testing), plus the bash harness under CI.

```text
CODE PATHS                                              USER FLOWS
[+] skill install                                       [+] Agent installs offline
  ├── [★★★ PLANNED] absent dest → staged write (AE1)      ├── [★★★ PLANNED] no git, closed port (AE1) [→E2E] (headless)
  ├── [★★  PLANNED] missing parents created (A1)          └── [★★  PLANNED] --all over every host
  ├── [★★★ PLANNED] file / non-empty dest (as today)    [+] Agent upgrades xr, then updates
  ├── [★★  PLANNED] write fails → io, no staging left     ├── [★★★ PLANNED] unedited new install replaced (G2)
  ├── [★★  PLANNED] embedded set = source tree (G1)       ├── [★★★ PLANNED] clean old clone, 3 origin forms (AE2)
  └── [★★  PLANNED] --dry-run writes nothing              ├── [★★★ PLANNED] edited copy refused, file named (AE3)
[+] skill update                                          └── [★★★ PLANNED] Codex legacy copy, both halves (AE6)
  ├── [★★★ PLANNED] record matches → swap               [+] Error states
  ├── [★★★ PLANNED] record differs / extra file → refuse  ├── [★★  PLANNED] refusal carries fix-input + docs
  ├── [★★  PLANNED] record unparseable → refuse           └── [GAP]         restore failure names staging (NOT in scope)
  ├── [★★★ PLANNED] old clone, files of two commits
  ├── [★★  PLANNED] link, FIFO, mode 000 → refuse (G3, G4)
  ├── [★★  PLANNED] origin elsewhere / no .git → refuse
  └── [★★  PLANNED] --all mixed; dry-run parity
[+] build.rs table, frontmatter version
  ├── [★★  PLANNED] version = crate (U2), observed failing
  └── [★★  PLANNED] harness: xr --version = frontmatter

COVERAGE: 24/25 paths planned  |  GAPS: 1 (out of scope, message only)
```

Legend: ★★★ behavior + edge + error | ★★ happy path | ★ smoke check | [→E2E] = needs integration test

- **G1** AE1 compared against the embedded table proves nothing about the walk. Fixed: compare with the source tree.
- **G2** The plain unedited-install update, the path every later `xr` upgrade takes, was implied by the missing-file
  case only. Fixed: its own test, with a user-added file refused beside it.
- **G3, G4** KTD6's FIFO and unreadable-file rules had no test. Fixed: unix tests for both.
- **G5** U6's tests had no way to build an old clone without the private repository. Fixed: `VERSION` strings and
  `LICENSE-MIT` give exact content the table holds.

Regression: install over an existing bundle keeps its `run-command` step, and the file and non-empty refusals keep their
reasons, each tested "as today" in U5; the refusal sentence for update changes on purpose (U6). The test plan artifact
is at `~/.gstack/projects/brettdavies-xurl-rs/brett-dev-eng-review-test-plan-20261217-002351.md`.

### Performance

No issues. Update hashes at most the 18 listed files (226 KB) per location, and only after the path check passes;
`build.rs` reads the same 18 files and the 218-line table.

### Failure modes

| Path                      | Realistic failure        | Test                   | Seen by the user           |
| ------------------------- | ------------------------ | ---------------------- | -------------------------- |
| Install, fresh home       | Parent directory missing | U5                     | Created; or `io`, named    |
| Install, read-only home   | Parent cannot be created | U5                     | `io`, nearest directory    |
| Update, stray `.DS_Store` | Copy reads as edited     | AE4's shape            | Refusal naming the file    |
| Update, swap interrupted  | Second rename fails      | `reason-remove-failed` | `remove-failed`            |
| Update, restore fails     | Old copy left in staging | none (NOT in scope)    | Message names staging dir  |
| Release                   | Bump forgets `SKILL.md`  | U2's version test      | Red test on the release PR |

No failure mode is silent and untested: 0 critical gaps.

### NOT in scope

- A canon change so the vendored release scripts read `release.env`'s carriers; that belongs to the canon's owner.
- A lock against two `xr skill update` runs on one destination: both write the same embedded content, and the staging
  name carries the process id.

### What already exists

`Occupant::of`, `origin_url`, and `same_repository` (`bundle.rs:33-124`) carry over as the origin test; `Staging` and
the two-rename swap (`bundle.rs:129-179`) become the write path for install and update; `SkillEnv` and its
`XURL_SKILL_HOME` resolution (`destination.rs:19-44`) stay; the walk helper's temporary skill home
(`tests/common/invoke.rs:294`) keeps every walk off the real home once install succeeds offline.

### Parallelization

Sequential implementation, no parallelization opportunity: PR2 builds on PR1's files, and both sit in one slot.

### Completion summary

- Step 0: Scope Challenge — scope accepted as-is
- Reality rows: 7/7 applicable rows emitted, 1 unverified premise
- Architecture Review: 5 issues found
- Code Quality Review: 3 issues found
- Test Review: diagram produced, 5 gaps identified
- Performance Review: 0 issues found
- NOT in scope: written
- What already exists: written
- TODOS.md updates: 0 items proposed to user
- Failure modes: 0 critical gaps flagged
- Unresolved decisions: 0 in this review
- Outside voice: codex, disabled (`codex_reviews`)
- Parallelization: 1 lane, 0 parallel / 2 sequential
- Lake Score: N/A (no question asked; every finding was a correction inside an approved contract)

## Decision ledger

Every finding above is a correction inside an approved contract: a file list, a verification method, a measured number,
a safety clause that follows KD6, or proof for a behavior the plan already approved. Under the review rule, evidence
settles each, so no question went to Brett. S1, S2, A1 to A5, C1 to C3, and G1 to G5 are applied in the plan body.

Approval readiness: PASS (S1, S2, A1 to A5, C1 to C3, G1 to G5; evidence-settled, no answer pending).

- 2026-12-17: Brett chose a `license` field in `SKILL.md`'s frontmatter and an SPDX line in each shell script over
  license files shipped in the skill.
- 2026-12-17: Brett skipped the before-and-after trigger eval for U8.
- 2026-12-17: Brett chose gstack's install hosts as the model for the host set, with Compound Engineering's names; to
  keep the Codex folder at `~/.agents/skills`; and to drop Kiro and not add Gemini.

## Review log

- 2026-12-16: plan written.
- 2026-12-17: `/plan-devex-review` started.
- 2026-12-17: `/plan-devex-review` ended: 6.6/10 to 8/10, six tasks folded into R11, R13, R15, KTD3, and U7; no
  unresolved decisions.
- 2026-12-17: `/plan-eng-review` started.
- 2026-12-17: `/plan-eng-review` ended: scope accepted as-is; 13 findings (5 architecture, 3 code quality, 5 test
  gaps) plus 2 from the scope challenge, each applied in the plan body and listed as T7 to T16; 0 critical gaps; no
  unresolved decisions.
- 2026-12-17: `/compound-engineering:ce-doc-review` started.
- 2026-12-17: `/compound-engineering:ce-doc-review` ended: full depth, four lenses in-context (not independent); 4 fixes
  applied (file count 18, `.git/` compared in a new install, the Definition of Done's `git grep` check, the `skill.json`
  note); no open items.
- 2026-12-17: PR1 `/compound-engineering:ce-code-review` started at `fb5702a`.
- 2026-12-17: PR1 `/compound-engineering:ce-code-review` ended: ready with fixes, no P0 or P1; 1 P2 (RELEASES.md's
  sync step for the skill's version) and 2 P3 (`XURL_*` in the harness, `--` in `paginate.sh`), all fixed.
- 2026-12-17: PR2 `/compound-engineering:ce-code-review`, `/devex-review`, and a security audit started at `881bbe3`.
- 2026-12-17: U8 added: Brett directed a full brownfield rewrite of the skill, `SKILL.md`'s format included, before any
  of the stack merges.
- 2026-12-17: PR3 `/compound-engineering:ce-code-review` and the first adversarial review of the rewritten skill
  started at `78ba9c4`.
- 2026-12-17: PR2 `/compound-engineering:ce-code-review` ended: ready to merge, no P0 to P2; 2 P3 (a finished swap
  reported as unfinished, and update's refusal of a link that install writes through), both fixed.
- 2026-12-17: PR2 security audit ended: no P0 or P1; 2 P2 (update deleting the work in an old clone's `.git/`, and
  `build.rs` embedding hidden files and following links) and 7 P3; 8 fixed, 1 accepted as designed (the record's
  hashes are not verified, since whoever can write the record can write or delete the files beside it).
- 2026-12-17: PR2 `/devex-review` ended: 7/10, done with concerns; fixed, except writability under `--dry-run` (not in
  scope), the root `README.md` line (it links to the CLI README's section), and naming only the first differing file
  (R11).
- 2026-12-17: PR3 `/compound-engineering:ce-code-review` ended: ready with fixes, no P0 or P1; 2 P2 (a join secret
  named by the wrong field, `articles draft --body-file -` unable to pass the gate script) and 3 P3 (contract rows for
  the new `commands.md` claims, `whoami --cached` asking X, the file tree missing `commands.md`), all fixed.
- 2026-12-17: PR3 first adversarial review ended: not ready; 2 P1 (a dry run and its live call in one code block, a
  `select-app` step run verbatim), 7 P2, and 7 P3, all fixed with the 5 above, 21 in all. The two new
  behaviors of `paginate.sh` carry four tests in `run.sh`; the 15 new contract rows pin claims the binary already
  meets.
- 2026-12-17: PR3 second adversarial review started at `510d169`.
- 2026-12-17: PR3 second adversarial review ended: not ready; 2 P1 (double-quoted text rewritten by the shell, and a
  thread resume that could post a text twice), 4 P2, and 7 P3, none in `xr`; all 13 fixed. No third round runs. The
  contract harness now runs the thread template as written.
- 2026-12-17: PR4 `/compound-engineering:ce-code-review` and `/devex-review` started at `3953396`.
- 2026-12-17: PR4 `/compound-engineering:ce-code-review` ended: ready with fixes, no P0 or P1; 1 P2 (the migration
  guide gave `antigravity` a variable it lacks) and 4 P3 (the README paragraph lost a break, a literal `~` in a host
  variable, `hermetic()` keeping `OPENCLAW_HOME`, the plan still naming `claude_code`), all fixed.
- 2026-12-17: PR4 `/devex-review` ended: 7/10, no P0 or P1, 5 P2 and 3 P3. Fixed: the literal `~` (now expanded), a
  `Hosts:` block in `skill install --help` and `skill update --help`, the Codex copy that hides the OpenClaw one, the
  migration guide, the README break, the Kiro copy going stale, and the `OPENCLAW_HOME` and `XDG_CONFIG_HOME` help
  lines. Left out: structured fields on the unknown-host envelope, which is clap's error for every enum argument.

## GSTACK REVIEW REPORT

| Review         | Trigger                  | Why                             | Runs | Status      | Findings                                   |
| -------------- | ------------------------ | ------------------------------- | ---- | ----------- | ------------------------------------------ |
| CEO Review     | `/plan-ceo-review`       | Scope & strategy                | 0    | not run     | n/a                                        |
| Outside Review | codex, plan-review phase | Independent 2nd opinion         | 2    | disabled    | n/a                                        |
| Eng Review     | `/plan-eng-review`       | Architecture & tests (required) | 1    | ISSUES OPEN | 13 issues, 0 critical gaps                 |
| Design Review  | `/plan-design-review`    | UI/UX gaps                      | 0    | not run     | n/a                                        |
| DX Review      | `/plan-devex-review`     | Developer experience gaps       | 1    | CLEAR       | score: 6.6/10 → 8/10, TTHW: never → <1 min |

- **OUTSIDE COVERAGE:** codex, plan-review phase, disabled by `codex_reviews` in both the devex and eng reviews; no
  outside findings.
- **VERDICT:** DX CLEARED; eng review required. The 13 eng issues are mapped work (T7 to T16), each applied in the plan
  body; none waits on an answer.

NO UNRESOLVED DECISIONS
