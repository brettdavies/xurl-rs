---
title: Mutation Testing and Test Cuts - Plan
type: test
date: 2026-11-27
artifact_contract: ce-unified-plan/v1
product_contract_source: ce-plan-bootstrap
execution: code
---

# Mutation Testing and Test Cuts - Plan

## Goal Capsule

- **Objective:** cut the xurl-rs test count a great deal without losing coverage, and find the code that no test checks.
- **Means:** cargo-mutants makes small deliberate bugs in `src` and runs the whole workspace suite against each one with
  nextest, never stopping at the first failure. A log-to-matrix script turns each mutant's log into the tests that
  killed it. The matrix gives four lists: missed mutants, tests that catch no mutant, redundant tests, and load-bearing
  tests. Missed mutants become gap tests at the public boundary. Redundant and inert tests become cuts, and each cut PR
  is confirmed by a rerun that loses no caught mutant.
- **Authority:** KTD1 to KTD8 and KTD21 are Brett's decisions and are not reopened. KTD9, KTD10, and KTD22 are decisions
  of xurl-plan-prime, the coordinating session, which owns the code calls, and KTD16's filler rule is one of
  xurl-rs-prime's, which coordinates the implementing slots. The rest are this plan's own, each with its evidence.
- **Execution profile:** a run of pull requests to `dev`, each from a `feat/` or `fix/` branch cut from `dev`, under the
  branch, commit, and review rules in `AGENTS.md` and the contributor's global instructions. Mutation runs happen on the
  16-CPU Linux server, never in CI.
- **Stop conditions:** stop and report when a baseline fails in the copied tree, when a cut PR's rerun ends with a
  mutant missed that its baseline caught, when a gap test needs a change under `src` other than an `exclude_re` entry
  (that change is its own `fix` or `refactor` PR), when free disk space falls below the floor, or when a cut would touch
  a golden fixture, a wire-format test, or a source-reading guard.
- **Who finishes:** each implementing slot opens its pull request and runs its reviews. The prime merges to `dev`.
  Release PRs are outside this plan.

---

## Product Contract

### Summary

A committed `.cargo/mutants.toml` makes a plain `cargo mutants` from the workspace root run the right way: nextest, the
whole workspace suite, no fail-fast, a `mutants` cargo profile without debug info, the `.git` directory copied, the
unviable constructor guesses and `Debug` impls left out, and the output outside the checkout. A pilot on
`crates/xdk/src/webhooks/` measures the cost and yields the first matrix, from which the log-to-matrix script is
written. The areas then run one at a time behind the changes that move their lines. Each area gets a PR of gap tests and
a PR of cuts.

### Problem Frame

The suite is large, and nothing measures which of its tests matter. At `dev` 492e187:

| Measure                | Count                                                                                                           |
| ---------------------- | --------------------------------------------------------------------------------------------------------------- |
| Test functions         | 2,335 (1,928 in `tests/`, 407 unit)                                                                             |
| Integration-test files | 141                                                                                                             |
| Golden fixtures        | 349 (197 help, 85 dry-run)                                                                                      |
| Test code              | 70.7k lines, against 55.5k lines of `src`                                                                       |
| Largest test files     | `cli_tests.rs` 208, `store_tests.rs` 100, `api_tests.rs` 94, `oauth2_flow_tests.rs` 81, `spec_validation.rs` 80 |

No existing tool finds deletion candidates in bulk. The gstack `test-audit` skill optimizes for confidence over deletion
count, defaults to 10 candidates per run, and its near-duplicate pre-filter works on whole files, so it can't see two
duplicate tests inside one 208-test file. `ce-simplify-code`'s test-value reviewer names the right class (the same
contract asserted at several layers) but prefers a few well-evidenced findings. Both are good at gating one deletion
with proof. Neither finds candidates in bulk.

Earlier hand audits have already landed: the 15 process-boundary copies of golden fixtures (#482), the 6
environment-mutating tests whose cover runs without one (#484), and the `.twurlrc` import tests moved onto the shipped
constructor (#485). What remains is too large for a hand audit.

Where a large cut would come from, read from the suite's shape and not yet measured:

1. **Hand-written tests that a walk already covers.** The walks run every command over every store shape and assert one
   property each: `dry_run_guard`, `credential_step_walk`, `rerun_walk`, `validation_value_guard`, `post_id_guard`, and
   `help_claims_guard`. A per-command test of the same property duplicates them by construction. 90 test functions in
   `crates/*/tests/*.rs` outside the walks and guards have `dry_run` in their name, and 27 test files there outside the
   walks and guards mention `next_step` (`rg -l next_step crates/*/tests/*.rs`, less the files named for a guard or
   walk). Some of them pin a value no walk checks.
2. **The same contract at several layers:** the library (`crates/xdk/tests`), the CLI driven in-process
   (`run_with_store_path`), the spawned binary (`common::xr()`), and a golden fixture. A dry-run envelope pinned by its
   golden and by field assertions in `cli_tests.rs` is the typical case.

Mutation testing turns "break the behavior and see whether a test fails" into a command, and its matrix of mutants
against killing tests is the evidence each cut and each gap test rests on.

### Requirements

**Configuration**

- R1. A plain `cargo mutants` from the workspace root, in any clone, runs the whole workspace suite under nextest
  against each mutant, with `--no-fail-fast`, the `mutants` cargo profile, the `.git` directory copied, and the two
  exclusions, and writes nothing inside the checkout.
- R2. The `mutants` cargo profile builds without debug info and keeps the dependency opt-levels in `.cargo/config.toml`.

**Runs**

- R3. Every run holds the cost guardrails: a disk-space floor, a hard `timeout -k` bound, `-j2` or `-j3`, an overnight
  batch size, its scratch directories cleaned when it ends, and no start while another slot builds.
- R4. A run's results are used only against the `src` they ran on. A file whose content has changed since its run is run
  again before a cut relies on it.

**The matrix**

- R5. A log-to-matrix script reads the output of one or more runs and writes the mutant-by-test matrix and the four
  lists. It checks itself against cargo-mutants' own outcome files and fails, naming the mismatch, when they disagree.

**Pilot and areas**

- R6. The pilot runs on `crates/xdk/src/webhooks/` after #645 to #647 merge and after R's lever 8 and merged test layout
  land. It measures the per-mutant cost, the unviable and timeout rates, the cost of `--no-fail-fast`, and a build
  directory's disk use.
- R7. Whether to write a project-local skill is decided after the pilot, from what the pilot needed.
- R8. After the pilot, the areas run one at a time: `store` and `auth` after F's fix PRs, then the rest of `xdk`, then
  the CLI after R's source splits. Each area run starts only after every change that moves its `src` lines has landed.

**Gap tests and cuts**

- R9. Each area gets one PR of gap tests. A missed mutant gets a test at the public boundary that fails on it, or an
  `exclude_re` entry naming its file and function with the reason, when it changes no behavior, no deterministic test
  can show any difference it makes, or its tests would open the real token store (KTD22, xurl-rs-prime). Every missed
  mutant is checked against the doctests first. `xdk`'s gap PR for the rest of `xdk` carries the `url_authority.rs`
  property test.
- R10. Each area gets one PR of cuts. Its candidates come from the four lists and from discovery classes 1 and 2. Each
  deleted test carries a retirement card (`detects`, `stronger_proof`, `history`, `validation`), and a rerun shows that
  no caught mutant is lost.
- R11. Golden fixtures, wire-format tests, and source-reading guards are never cut, and the CLI's cuts land before R's
  `cli_tests.rs` split.

### Acceptance Examples

- AE1. In a fresh clone at M1's merge commit, `cargo mutants --workspace --list | wc -l` prints the count M1's PR body
  records (4,473 at 492e187), and `git status --porcelain` prints nothing afterwards.
- AE2. In that clone, `cargo mutants --workspace -f crates/xdk/src/webhooks/signing.rs -F '^<escaped name>$'`, with the
  name escaped as KTD20 says, KTD16's two filler files added with a `-F` each, and the same filters under `--list`
  printing exactly three lines first, passes its baseline in the copied tree over all three workspace packages, tests
  the three mutants, and writes `mutants.out` under the output directory (`/tmp/xurl-rs-mutants` for a plain run), with
  nothing new inside the checkout. Its `outcomes.json` holds the baseline and those three: an `-F` that matches nothing
  exits 0 having tested nothing, so the exit code alone proves no mutant ran. An unescaped name is such a miss:
  `-F 'crates/xdk/src/webhooks/signing.rs:68:9: replace SigningSecrets::crc_secret -> Option<&str> with Some("")'` lists
  nothing at 492e187, because `("")` reads as a regex group. `signing.rs` holds no struct-field mutant, which `-F` would
  not filter out (KTD10), so the run tests exactly one of its mutants.
- AE3. `cargo build -p anstyle-parse --profile mutants -v` shows `-C opt-level=3` and `-C strip=debuginfo` on the
  `anstyle_parse` compile line, and no `-C debuginfo`.
- AE4. On the pilot's output, the script's missed list equals `missed.txt` line for line, and every mutant in
  `caught.txt` has at least one killing test in the matrix.
- AE5. A cut PR's rerun ends with every rerun mutant caught, or, for one of the area's timeouts, timed out as its run
  recorded it (KTD20), and its body quotes the summary line.
- AE6. A gap test is seen failing on its mutant's diff before the gap PR is pushed, and the PR body quotes that failure.

### Scope Boundaries

- **Out of scope, as decided (KTD7):** golden fixtures, wire formats, and source-reading guards. Mutants model some bug
  kinds only. Exact golden bytes, wire formats, ordering, and the structural guards that read source catch no mutants by
  design, so the matrix says nothing about their value. They stay, and they seed the keep set (KTD19).
- **Not in any plan, each needing Brett's say-so:** a CI `--in-diff` mutation job; splitting the other large test files
  (`oauth2_flow_tests.rs`, `api_tests.rs`, `golden_tests.rs`, `store_tests.rs`); a doc-comment accuracy audit; the media
  upload chart.
- **`crates/xdk-consumer-check`** (25 mutants) is in no area. It exists so CI's `Consumer check` compiles an embedder
  against the documented surface, and its mutants change what that example prints.
- **The skill's design.** M4 holds the decision point only.
- **The attribute form of a skip.** `#[mutants::skip]` needs the `mutants` crate as a dependency, which takes Brett's
  say-so (KTD22).
- **A run wrapper outside the skill.** The run procedure (KTD16) is a list of steps, and the project skill
  `.claude/skills/run-mutants/` holds their commands as scripts (M4). No script under `scripts/` and no CI job runs a
  batch. The pre-push hook and CI's `Release scripts` job run the scripts' guard suite, `tests/` beside them, with
  every signal stubbed.
- **Pinning cargo-mutants in `.github/tool-versions` and `scripts/dev-setup.sh`.** Runs happen on one server and never
  in CI, so KTD16's step 1, which stops on any version but 27.1.0 and names the install command, guards the version.
- **CI.** No workflow runs cargo-mutants. CI's `Release scripts` job runs the run-mutants scripts' guard suite, which
  starts no batch.

### Sources

- Brett's decisions for this plan, relayed in the coordinating session's brief of 2026-11-27 (KTD1 to KTD8), and
  xurl-plan-prime's calls on KTD9, KTD10, and KTD22.
- The cleanup order-of-events note of 2026-11-26: Phase 5 is this plan, and its phases 0 to 4 and its order rules set
  this plan's gates. Its plan R is the refactor plan,
  `docs/plans/2026-11-27-0026-refactor-file-splits-and-test-layout-plan.md` on `dev`: lever 8 is its U1, the merged test
  layout its U2, the source splits its U5 to U8 (`response/types.rs` is U8), the `hints.rs` test move its U9, and the
  `cli_tests.rs` split its U10. Its plan F is the formal-verification plan,
  `docs/plans/2026-11-27-0031-test-formal-verification-plan.md`, whose fix PRs for `auth` and `store` are its U5. This
  plan cites the order note's phases and steps beside those units.
- The pstack skills audit of 2026-11-26, § "Tests" through § "Do we want our own skill for it?": suite size, discovery
  classes, the gate, the four lists, the three wrong-answer traps, and the skill question.
- The test audit of 2026-11-03 (CI plan U2): its decision list (batches A to C, landed as #482, #484, #485), its
  retention list, and its timings.
- The tests wall-clock spike of 2026-11-25: lever 8 (the hermetic skill clone) and the merged test layout's measured
  gains and guard inventory.
- cargo-mutants 27.1.0, the installed binary (`cargo mutants --help`, `--emit-schema=config`), its book (`book/src`),
  and its `src/`, read at tag `v27.1.0` (`f2820cd`). The book pages this plan relies on are the same at `6c720ae` except
  for a link in `output.md`.
- The repo at 492e187: `AGENTS.md`, `.config/nextest.toml`, `.cargo/config.toml`, the root `Cargo.toml`,
  `crates/xurl-cli/tests/nextest_config_guard.rs`, `crates/xdk/build.rs`, `crates/xdk/tests/build_info.rs`,
  `crates/xurl-cli/tests/cargo_inputs_tests.rs`, `scripts/cargo-inputs.sh`, `crates/xdk/src/api/request/call.rs`,
  `crates/xdk/src/api/url_authority.rs`, and `docs/plans/2026-10-27-0058-perf-ci-scoping-and-speed-plan.md` (U6).
- `qmd query` over the solutions corpus for mutation testing, test pruning, and nextest. The documents it surfaced that
  bear on this plan: "Triage the test suite when you tombstone a subject" (incidental coverage lost to a deletion), "A
  nextest log's (n/N) counter is finish order" (a CPU-bound test's time depends on what shares its machine), and "Batch
  expensive verification at unit boundaries".

---

## Planning Contract

### Key Technical Decisions

KTD1 to KTD8 are Brett's decisions.

- KTD1. **`.cargo/mutants.toml` is committed by a later PR.** It sets `test_tool = "nextest"` and
  `test_workspace = true`; an `exclude_re` for the unviable `Call::` constructor guesses in
  `crates/xdk/src/api/shortcuts.rs` and for `fmt` impls; `profile = "mutants"`, for a cargo profile `mutants` with
  `debug = "none"`; and an output location outside the tree. (session-settled: user-directed.) Governs R1, R2. M1.
- KTD2. **Every run passes `--no-fail-fast` through to nextest.** (session-settled: user-directed, chosen over
  cargo-mutants' fail-fast default: the matrix needs every failing test, not the first.) Governs R1, R5.
- KTD3. **A log-to-matrix script turns each mutant's log into the tests that killed it**, written during the pilot from
  the pilot's real logs, and yields four lists: missed mutants, tests that catch no mutant, redundant tests, and
  load-bearing tests. (session-settled: user-directed.) Governs R5. M3.
- KTD4. **The pilot runs on `crates/xdk/src/webhooks/` (151 mutants after the exclusions)**, after PRs #645 to #647
  merge and after R's lever 8 and merged test layout land. (session-settled: user-directed, chosen over `store`: neither
  R nor F touches `webhooks`, so the pilot's lists stay valid.) Governs R6. M2.
- KTD5. **Whether to write a project-local skill is decided only after the pilot.** (session-settled: user-directed.)
  Governs R7. M4.
- KTD6. **The areas run one at a time: `store` and `auth` after F's fixes, then the rest of `xdk`, then the CLI after
  R's source splits. Each area gets a PR of cuts confirmed by a rerun that loses no caught mutant, and a PR of gap tests
  at the public boundary. The `url_authority.rs` property test goes in `xdk`'s gap PR.** (session-settled:
  user-directed.) Governs R8 to R10. M5 to M9.
- KTD7. **Out of scope: golden fixtures, wire formats, and source-reading guards**, and the order note's "Not in any
  plan" items. (session-settled: user-directed.) Governs R11.
- KTD8. **Cost guardrails: a disk-space floor, `timeout -k`, `-j2` or `-j3`, overnight batches, scratch directories
  cleaned after each run, and no runs while other slots build.** (session-settled: user-directed.) Governs R3. KTD16
  turns each one into a step.

The decisions below settle what the sources leave open.

- KTD9. **`copy_vcs = true`.** (xurl-plan-prime.) cargo-mutants copies the tree into a temp directory without `.git` by
  default (book, `build-dirs.md`: "files or directories matching these patterns are not copied ... `.git` ... If your
  tree's build or tests require the VCS directory then it can be copied with `--copy-vcs=true` or by setting
  `copy_vcs = true` in `.cargo/mutants.toml`"; `src/copy_tree.rs` skips `VCS_DIRS` unless `copy_vcs`). Four tests fail
  outside a git checkout, so without it the baseline fails and the run tests no mutant (exit 4):
  - `build_info::crate_git_sha_is_set_in_git_checkout` expects `CRATE_GIT_SHA`, which `crates/xdk/build.rs` reads with
    `git rev-parse HEAD` (`run_git`, which returns `None` outside a checkout);
  - the three `cargo_inputs_tests`, whose `scripts/cargo-inputs.sh` exits with "not inside a git work tree" (line 80)
    and lists tracked Rust files with `git ls-files`;
  - the spike saw exactly these four fail in a scratch copy with no `.git`. The slot clone's `.git` is 8.4 MB, copied
    once per build directory.
- KTD10. **The exclusions are `with Call::` and `<impl (std::)?fmt::Debug for`.** (xurl-plan-prime, on the count to use
  and on keeping user-visible `fmt` impls.) § "Counts" gives the commands and totals: 7,196 mutants at 492e187, 4,473
  after both exclusions.
  - `with Call::` matches 2,703 mutants: 2,686 in `shortcuts.rs` (1,004 `Call::new(...)`, 841 `Call::from(...)`, 841
    `Call::from_iter(...)`) and 17 in `crates/xurl-cli/src/cli/commands/mod.rs`. None can compile: `Call`'s only
    constructor is `pub(crate) fn new(client: &Client, request: RequestOptions)`
    (`crates/xdk/src/api/request/call.rs:245`), and `Call` implements no `Default`, `From`, or `FromIterator`. The regex
    names the replacement, not the file, so it keeps matching after R splits `commands/mod.rs`.
  - `<impl (std::)?fmt::Debug for` matches the 20 hand-written `Debug` impls (`Client`, `ClientBuilder`, `Call`,
    `Config`, `EnvOverrides`, `Auth`, `TokenStore`, the store's `App`, `Token`, `OAuth1Token`, and `OAuth2Token`,
    `OAuth1Credential`, `OAuth2Credential`, `SigningSecrets`, `UrlTarget`, `StreamLines`, `StreamSourceCreated`,
    `StreamSourceKey`, `MediaUpload`, `MockX`). They are developer diagnostics. Several redact secrets, and the only
    mutant cargo-mutants makes of them prints nothing, which cannot leak one.
  - The four `Display` impls stay in the run, because each renders text a user reads: `AuthMismatch`
    (`crates/xdk/src/error.rs:465`, the auth-mismatch message), `NoTempFile` (`crates/xdk/src/store/atomic.rs:158`),
    `ForwardFailure` (`crates/xdk/src/webhooks/forward.rs:36`, why a webhook forward failed), and `ProgramFailure`
    (`crates/xurl-cli/src/cli/commands/webhooks_program.rs:42`, why a `webhooks listen` program failed).
  - Genres of the 4,473: 2,608 function-value, 980 binary-operator, 322 match-arm, 295 unary-operator, 144 match-guard,
    124 struct-field. `--list` builds nothing (23 s, 83 MB) and leaves `git status` clean.
  - No name regex reaches a struct-field mutant (`delete field <f> from struct <S> expression in <fn>`). cargo-mutants
    27.1.0 pushes that genre without the `allows_mutant` check every other genre passes (`src/visit.rs:747` against
    `src/visit.rs:335`, read at `v27.1.0`), so neither `-F`/`examine_re` nor `-E`/`exclude_re` filters it. Probe at
    492e187: `cargo mutants --workspace --list -f 'crates/xdk/src/webhooks/**' -F '^no such mutant$'` exits 0 and lists
    `crates/xdk/src/webhooks/budget.rs:102:16: delete field first_wait from struct Self expression in
    RetryBudget::with_first_wait`, and `-E 'delete field'` leaves it listed. All 124 struct-field mutants are in the
    4,473: 95 in the CLI, 26 in the rest of `xdk`, 2 in `store`, 1 in `webhooks`, none in `auth`. A file filter (`-f`,
    `-e`) does reach them. KTD20 and KTD22 work around the gap.
  - The gap is reported upstream: sourcefrog/cargo-mutants#632 ("Struct-field deletion mutants ignore --re and
    --exclude-re"), closed as completed on 2026-10-08 by #634 (`b00aff0`, "Fix name filters for struct-field deletion
    mutants"), and #666, open, which names the same push at `src/visit.rs:747`. #634's fix reaches #666's path: on
    `main` at `6c720ae`, which contains `b00aff0`, `visit_expr_struct` hands each struct-field mutant to
    `push_mutant_if_allowed`, the `allows_mutant` gate `collect_mutant` uses, and a comment on #666 shows
    `--list -E 'delete field'` and `-F` leaving them out on a build of that commit. No release ships it: v27.1.0
    (2026-06-02) is the latest, and `main` is 27 commits past it. The workaround holds until a release after 27.1.0
    ships the fix and `cargo mutants --workspace --list -f 'crates/xdk/src/webhooks/**' -E 'delete field'` lists no
    `delete field` mutant. Then KTD20's struct-field handling and KTD22's accepted list go, and a struct-field mutant
    takes an `exclude_re` entry like any other. KTD20's name check stays, because a `-F` that matches nothing exits 0 in
    any release.
- KTD11. **`[profile.mutants]` lives in the root `Cargo.toml`, beside `[profile.release]`, with `inherits = "test"` and
  `debug = "none"`.** The cargo-mutants book suggests that table there (`performance.md`). `.cargo/config.toml` already
  holds the ten `[profile.dev.package.*]` opt-levels from #641, and its comment says CI's cache key hashes that file and
  not the virtual root manifest, so a profile in the root manifest leaves CI's cache untouched.
  `crates/xurl-cli/tests/release_profile_guard.rs` compares `[profile.release]` only, so a new root profile doesn't trip
  it. Cargo merges the config file's `dev` profile before a custom profile inherits from `test` and, through it, `dev`,
  so the opt-levels carry over. Measured with the profile given on the command line, which cargo merges as it would a
  config file (`cargo build -p anstyle-parse --profile mutants --config 'profile.mutants.inherits="test"' --config
  'profile.mutants.debug="none"' -v`): `anstyle_parse` compiles with `-C opt-level=3`, `utf8parse` with none, both with
  `-C strip=debuginfo` and no `-C debuginfo`, into `target/mutants/`. M1 runs the same check against the committed root
  placement (AE3). `debug = "none"` leaves `debug-assertions` on, which `debug_assert!` in `rerun.rs` needs, and no test
  asserts on backtrace content.
- KTD12. **`--no-fail-fast` goes in `additional_cargo_test_args`, not after `--` on each command line.** A key in the
  committed config holds for every run, a plain `cargo mutants` included, which "every run" (KTD2) needs. cargo-mutants
  appends that key only to the test phase (`src/cargo.rs`, `cargo_argv`:
  `if phase == Phase::Test { cargo_args.extend(options.additional_cargo_test_args...) }`), so each mutant's test command
  is `cargo nextest run --cargo-profile=mutants --verbose --workspace --no-fail-fast`. The book warns about mixing that
  key with a second `--` for test-binary arguments. No run here passes any.
- KTD13. **Runs use nextest's `default` profile, and no nextest profile is added.** The `ci` profile sets `retries = 1`
  and `fail-fast = false`. A retry costs time and changes no outcome here, because `flaky-result = "fail"` holds in
  every profile. `default` stops at the first failure, which `--no-fail-fast` overrides, and ends a hung test after 5
  minutes (`slow-timeout = { period = "60s", terminate-after = 5 }`), which nextest reports as that test failing.
  `nextest_config_guard.rs` holds every profile to both rules and is untouched.
- KTD14. **Output stays outside the checkout two ways.** The committed config sets `output = "/tmp/xurl-rs-mutants"` for
  a plain run, and every run in this plan passes `--output <run>/out` (KTD16), which beats the config value (book,
  `config-file.md`: for scalar options, the command line takes precedence). The `output` value is used as written: a
  relative path is relative to the current directory (`src/main.rs`,
  `output_parent_dir = options.output_in_dir ... unwrap_or(workspace.root())`), and nothing expands `~` or a variable.
  So the only value that is outside every clone from any directory is an absolute path, and `/tmp` exists on Linux and
  macOS. cargo-mutants creates the last path component itself (`create_dir`, not `create_dir_all`, in `src/output.rs`).
  The default it replaces is `mutants.out` in the workspace root, which would need a `.gitignore` entry to hide. The
  shared `/tmp/xurl-rs-mutants` holds one plain run at a time: a second plain run, from any clone, moves the first to
  `mutants.out.old` and a third deletes that, and two at once wait on `lock.json` (`OutputDir::new`,
  `src/output.rs:116-135`). No run this plan relies on is a plain run, and each run's own `<run>/out` is never reused,
  so a rerun never rotates a run's output away.
- KTD15. **A run never shares a target directory between jobs.** cargo-mutants 27.1.0 neither sets nor clears
  `CARGO_TARGET_DIR`: no file in its `src/` names it, and it only adjusts `CARGO_ENCODED_RUSTFLAGS`. With the variable
  exported, or `build.target-dir` set in a cargo config, every job would build into one directory, and one job's tests
  could run another job's mutated binaries. Each run unsets `CARGO_TARGET_DIR` and `CARGO_BUILD_TARGET_DIR` in its own
  subshell and, before it starts, checks that `cargo metadata --no-deps --format-version 1` reports `target_directory`
  as the checkout's own `target`, which catches a config file setting as well.
- KTD16. **The run procedure.** Each guardrail of KTD8 is a step. A run is one cargo-mutants invocation over one area or
  one part of an area (a batch).

  **Filler mutants** (xurl-rs-prime). cargo-mutants 27.1.0's baseline tests only the packages that hold the run's
  mutants, whatever `test_workspace` says (`run_baseline` in `src/lab.rs`; sourcefrog/cargo-mutants#662, open, and
  `main` still does it), while each mutant's test phase runs `--workspace`. A run filtered to one crate then takes its
  test list from, proves the copy with, and sets its test timeout by that crate's tests alone: at a091ab1 with M1's
  config, one `webhooks` mutant's baseline ran 971 `xdk-rs` tests in 12 s, its test phase ran 3,078 in 51 s, and the
  timeout came out at 60 s. So every filtered run also takes one file from each crate it does not otherwise mutate, with
  as few mutants as the crate offers: `crates/xurl-cli/src/cli/commands/examples.rs` and
  `crates/xdk-consumer-check/src/main.rs`, one mutant each. The run lists them in `<run>/fillers`, one path per line,
  step 5 adds each to its filters with `-f`, and a run that filters by name also adds a `-F '^<escaped path>:'` for
  each, since `-F` would drop its mutant otherwise. Nothing judges a filler's mutant (KTD18, KTD20). A plain unfiltered
  run needs none, and the rule retires once a release fixes #662 and a filtered run's `baseline.log` names every
  package. Two limits shape M8, which mutates no `xdk-rs` file: `xdk-rs` has no one-mutant file (the fewest is
  `crates/xdk/src/testing/webhooks.rs`, with 2), and `--shard` splits the filtered list, so a filler would land in one
  shard only. M8 splits by file.

  1. **Clean start.** `git status --porcelain` prints nothing. The run directory is
     `~/.cache/xurl-rs-mutants/<area>-<short sha>-<YYYYMMDD-HHMM>/` (`<run>` below), made with `mkdir -p <run>/tmp`
     before anything writes into it: `TMPDIR` must name a directory that exists, and cargo-mutants creates `--output`'s
     directory only when its parent exists (`OutputDir::new`, `src/output.rs`). The run writes `git rev-parse HEAD` to
     `<run>/commit`, `cargo mutants --version` to `<run>/cargo-mutants-version`, its fillers to `<run>/fillers`, and its
     job count to `<run>/jobs`, and stops unless the version is 27.1.0: KTD10, KTD14, KTD18, and KTD20 rest on that
     version's source, and another version means reading those points again first (install:
     `cargo install --locked cargo-mutants --version 27.1.0`). cargo-mutants copies untracked and ignored files as well
     (`gitignore` filtering is off by default since 25.0.2, and only the top-level `target` is skipped,
     `src/copy_tree.rs`), so a dirty tree would be mutated as found; the ignored files in the prime (`.context/`,
     `.claude/`, `.gstack/`, `TODO.md`, and the `docs/solutions` link) come to 23 MB and change no test.
  2. **Idle machine.** `pgrep -a -x 'cargo|rustc|cargo-nextest'` prints nothing (it exits 1 then, and 0 when something
     is building). The run holds `~/dev/xurl-rs/.context/perf-measure.lock`, the lock the spike's measurements held, for
     its whole length (step 5), so two runs started at once can't both pass the check: the second ends at once with
     `exit-code` 75 and starts nothing. The 1-minute load (`/proc/loadavg`) and the `pgrep` count are written to
     `<run>/load` at the start and the end. The idle check reads build processes, not load: on the 16-CPU server the
     load sat between 27 and 113 for over an hour with agents running (solutions: "A loaded server fails dotfiles
     pre-push several ways with no regression"), and was 49 with no cargo process when this plan was reviewed. So a
     run's per-mutant time is reported beside its load samples, and a pilot whose load exceeded 16 says so where it
     reports the time later batches are sized from. An agent waiting for an idle machine backgrounds a check every 10
     seconds that exits when `pgrep` prints nothing, bounded at 12 hours as a chain of waits of at most 110 minutes each
     (a Claude Code background task is stopped at 2 hours), then reports.
  3. **Disk floor.** The volume holding the run directory has at least 60 GB free, plus one build directory's peak size
     per job. The first job reuses the baseline's directory and each other job copies its own (`src/lab.rs`). The
     preflight takes 20 GB each, about six times the peak the pilot measures (§ "Pilot measurements"), so `-j2` needs
     100 GB. The check is `df --output=avail -BG <run>`. The watcher in step 5's command reads it every 10 seconds while
     the run lives, touches `<run>/disk-floor`, and sends the run `SIGINT` if free space falls below 60G.
  4. **No shared target directory** (KTD15).
  5. **The run itself, detached, under a bound.** From the workspace root, with `<bound>` 1.5 times the batch's estimate
     in seconds and `<filters>` the area's `-f` and `-e` flags and the fillers', the run starts under `setsid -f`, which
     returns at once and leaves the run outside the caller's shell and session. A Claude Code background task is stopped
     at 2 hours, shorter than a batch, and a stopped task's shell dies while what it started runs on, reparented
     (solutions: "Stopping a Claude Code background task leaves the processes it started running"), so a run started as
     a background task would lose its exit code past 2 hours and keep running unseen. The detached shell unsets
     `CARGO_TARGET_DIR` and `CARGO_BUILD_TARGET_DIR` (KTD15) and runs `TMPDIR=<run>/tmp systemd-run --user --scope
     --expand-environment=no -p MemoryMax=32G -p MemorySwapMax=0 -p OOMPolicy=continue -- flock -n -E 75 -F
     ~/dev/xurl-rs/.context/perf-measure.lock timeout -s INT -k 300 <bound> cargo mutants --workspace -j<jobs> <filters>
     --output <run>/out`, with `<jobs>` read from `<run>/jobs` (step 9) and its output going to
     `<run>/cargo-mutants.log`. It writes that command's PID to `<run>/pid` and, once it ends, its exit status to
     `<run>/exit-code`. `systemd-run --scope` execs `flock`, and `flock -F` execs `timeout` in place of forking it, so
     `<run>/pid` is `timeout`'s PID, and `kill -INT "$(cat <run>/pid)"` is how anything stops the run: `timeout` passes
     the signal on, and cargo-mutants stops cleanly and deletes its build directories (it handles Ctrl-C,
     `src/interrupt.rs`). `-k 300` kills cargo-mutants if it hasn't stopped 5 minutes after the bound. `TMPDIR` points
     cargo-mutants' build directories, which it makes with `tempfile` in the system temp directory, at the run's own
     directory, so cleanup touches nothing another session owns. While the run lives, the same shell runs step 3's check
     every 10 seconds, and below the floor it touches `<run>/disk-floor` and sends the run `SIGINT`. In the same check
     it compares the real token store's directory, `~/.xurl`, with what it held when the run started (each file's name,
     size, and modification time), and on any change touches `<run>/store-canary` and sends the run `SIGINT`: KTD22's
     safety entries keep each known mutant that reaches the real store out of the run, and the canary stops the run
     after the first write of one they miss. M1 writes the command, proves it in its step-5 scenarios, and quotes it in
     its PR body. The scope holds the batch's processes to 32 GiB of memory and no swap, so a mutant that allocates
     without end runs out inside the batch: at the limit the kernel kills the scope's largest process alone, and
     `OOMPolicy=continue` keeps the batch going (KTD22). `--expand-environment=no` leaves a filter's `$` as written. The
     scope needs the user's systemd manager, which `systemd-run` finds through `XDG_RUNTIME_DIR`. An agent's shell has
     none, so the run sets it to `/run/user/<uid>`, and it starts nothing when the scope cannot start. Restarting that
     manager (`user@<uid>.service`) ends a running batch.
  6. **Overnight batch size.** A batch's estimate (mutants times the measured per-mutant time, divided by the measured
     `-j` gain) is at most 6 hours, so its bound fits a night. The CLI area splits into batches by file on one commit
     (M8, KTD23).
  7. **Read `<run>/exit-code`.** cargo-mutants' codes come through `timeout` unchanged; `timeout` and `flock` add three.
     - **0, 2, 3:** results (all caught, some missed, some timed out). Step 8, then the script (KTD18).
     - **4:** the baseline failed in the copy. Stop and read `<run>/out/mutants.out/log/baseline.log`; a test that needs
       a file or state the copy lacks is KTD9's class.
     - **1:** a usage error, or the run was interrupted: cargo-mutants returns its `interrupted` error from `main`
       (`check_interrupted`, `src/interrupt.rs:22`, and `fn main() -> Result<ExitCode>`, `src/main.rs:495`, at
       `v27.1.0`), and Rust exits 1 for an `Err` from `main`. When `<run>/disk-floor` exists the floor tripped: step 8,
       free space, then step 11. When the log's last lines name `interrupted`: step 8, then step 11. Otherwise stop and
       read the log.
     - **75:** the lock is held by another run, and nothing started. A run directory is launched once, so once the lock
       is free a new one is made (steps 1 to 4, or step 11's seeding for a resume) and launched; the lock is never
       removed by hand.
     - **124:** the bound was reached. Step 8, then step 11, with the per-mutant time read again from `outcomes.json`
       before the rest is sized.
     - **137:** cargo-mutants was killed 5 minutes after the bound. Step 8 with its leftover scan, then step 11.
     - **5, 6, 70, 125 to 127:** `--in-diff` errors (no run here passes it), an internal error, or `timeout` could not
       start the command (127: not on `PATH`). Stop and report the log.
  8. **Cleanup, every time.** cargo-mutants starts each cargo in a process group of its own (`command.process_group(0)`,
     `src/process_unix.rs:37` at `v27.1.0`), so the KILL of `timeout -k` reaches cargo-mutants alone and leaves its
     cargo, nextest, and test processes running. They are found by working directory, which is under `<run>/tmp`: a scan
     reads `/proc/<pid>/cwd` with `readlink` for every process and lists each one whose working directory starts with
     `<run>/tmp/`, with its group (`ps -o pgid= -p <pid>`) and its command line. Each group it names is sent
     `kill -INT -- -<pgid>`, then `-KILL` after 30 seconds, until the scan lists nothing. Then any
     `<run>/tmp/cargo-mutants-*` directory left behind is emptied with `cargo clean --manifest-path <dir>/Cargo.toml`,
     because `trash` keeps the space on the same volume, then trashed, and `<run>/tmp` is trashed. `<run>/out` holds
     only logs, diffs, and JSON, and stays until every PR that reads it has merged. M1 writes the scan, proves it in its
     124 scenario, and quotes it in its PR body.
  9. **Jobs.** `-j2` is the pilot's setting. Later batches use `-j3` only when the pilot's load and memory show room: 16
     CPUs and 93 GB of memory, with nextest running up to 16 test threads in each job. The pilot shows no CPU for a
     third job (§ "Pilot measurements"), so later batches keep `-j2`.
  10. **Watch.** The agent that started the run backgrounds a watcher under `timeout 6600`, and starts it again each
      time it ends with 124. Every 10 seconds it checks two conditions and exits 0 on either: `<run>/exit-code` exists
      (step 7), or `<run>/out` exists and `find <run>/out -mmin -30 -print -quit` prints nothing, so nothing under it
      has been written for 30 minutes. cargo-mutants streams each build's and test's output into its log, a test phase
      ends at five times the baseline's test time, and a build has no limit by default (`src/timeouts.rs`), so a quiet
      half hour is a stall. On a stall, the agent reads the tail of the newest file in `<run>/out/mutants.out/log/` and
      step 8's scan, then stops the run with `kill -INT "$(cat <run>/pid)"` and goes on at step 7, where the code is 1
      and the log names `interrupted`. M1 writes the watcher, runs its exit test against a finished, a quiet, and a busy
      directory (the first two exit 0, and the busy one ends only at its bound), and quotes it in its PR body.
  11. **Resume.** An interrupted batch's results stand for every mutant it finished: cargo-mutants writes
      `outcomes.json` and the outcome lists after each mutant (`add_scenario_outcome`, `src/output.rs`), and a mutant in
      flight at the interrupt has a log and no outcome. The rest runs as a new batch, on the same commit, in a new run
      directory `<next>`, seeded so that `--iterate` skips what finished. `--iterate` drops from the batch every name in
      `caught.txt`, `unviable.txt`, and `previously_caught.txt` of the `--output` directory's `mutants.out`
      (`load_previously_caught`, `src/output.rs:272`, called from `src/main.rs:578`, at `v27.1.0`). So `<next>/tmp` and
      `<next>/out/mutants.out` are made first, and the first run's `caught.txt`, `missed.txt`, `timeout.txt`, and
      `unviable.txt` are concatenated into `<next>/out/mutants.out/previously_caught.txt`, less every name of a filler's
      mutant, so the resumed run mutates the fillers again and its baseline stays whole. `<next>` takes the first run's
      `fillers` and `jobs`. Before anything runs,
      `cargo mutants --workspace --list --iterate <filters> --output <next>/out | wc -l` prints the batch's count less
      the finished ones other than the fillers': seeding three `webhooks` names at 492e187 cut the list from 151 names
      to 148 names. Seeding refuses unless `HEAD` is the commit in `<run>/commit`, the tree is clean, and cargo-mutants'
      version is the batch's. Then step 5 runs with `--iterate` added and `<next>` for `<run>`, and the script reads
      both run directories. `--iterate` on the same `--output` is never used: it moves the first attempt to
      `mutants.out.old`, and a second resume deletes that, with the logs the matrix needs. M1 writes the seeding, checks
      it with that `--list` count, and quotes it in its PR body.

- KTD17. **Every missed mutant is checked against the doctests before it counts as a gap.** nextest doesn't run
  doctests, so a bug that only a doctest catches shows as missed. Only a doctest that runs can catch a mutant that
  compiles: a `no_run` block is compiled and never run, a `compile_fail` block passes on code that fails to build, and a
  `text` block is not a test. At 492e187 four doctests run, all over `xdk::webhooks`:
  `crates/xdk/src/webhooks/budget.rs:52`, `crates/xdk/src/webhooks/checkpoint.rs:156`,
  `crates/xdk/src/webhooks/signing.rs:125`, and `crates/xdk/src/testing/webhooks.rs:21`. The other Rust blocks are 18
  `rust,no_run` (`shortcuts.rs` 4, one each in ten other `src` files, and the 4 in `crates/xdk/README.md`, which
  `crates/xdk/src/lib.rs:1` includes) and one `compile_fail` (`call.rs`); `credential_step.rs`'s and `hints.rs`'s blocks
  are `text`. Each run recounts the code fences in `crates/*/src` doc comments and in `crates/xdk/README.md` with `rg`,
  reading each fence's info string. For each missed mutant in a function a running doctest reaches, apply its diff from
  `mutants.out/diff/` in a scratch clone at the run's commit and run `cargo test --doc -p <package>`. A diff is applied
  with `patch -p0 < <diff>` from the scratch clone's root. `git apply` refuses it, because cargo-mutants writes the
  change's description as the `+++` label in place of a path (`Mutant::diff`, `src/mutant.rs`): at 492e187,
  `git apply --check` on a `signing.rs` mutant's diff reports
  `replace SigningSecrets::is_empty -> bool with true: No such file or directory`, and `patch --dry-run -p0` takes it.
  Every step of this plan that applies a mutant's diff (KTD24's sample, the red-first check of each gap test) does it
  this way. A doctest that fails catches it. The mutant is then recorded as caught by that doctest, with no gap test. An
  area that no running doctest reaches skips the check and says so in its gap PR. Doctests are never cut.
- KTD18. **The log-to-matrix script is `scripts/mutants-matrix.py`**, a stdlib-only `uv run --script` with the shebang
  `scripts/generate-changelog.py` uses (`#!/usr/bin/env -S PYTHONDONTWRITEBYTECODE=1 uv run --script`), so it leaves no
  virtual environment, lock file, or bytecode in the tree. Python rather than shell, because a set cover and JSON joins
  over thousands of mutants are unreadable in `jq`.
  - **Invocation:** `scripts/mutants-matrix.py --out <dir> [--keep <file>] [--accepted <file>] [--tip <commit>]
    <run>...`, from the workspace root, since it compares the runs' commits with `git`. Each `<run>` is a run directory
    of KTD16. The script writes into `<dir>`, creating it when absent and replacing the files it writes, by convention
    `~/.cache/xurl-rs-mutants/matrix-<area>-<short sha>/`. It takes `--out` because most of its calls read several runs
    (the CLI's batches, a batch and its resume, M9's tree-wide matrix), so "the run directory" would name none of them.
    It needs `uv` on `PATH`: without it, `env` reports `uv` missing and the shebang exits 127.
  - **Input:** for each run, `<run>/commit` (KTD16 step 1), the commit's full SHA, which the runs are matched by, and
    `<run>/out/mutants.out`, holding `mutants.json` (each mutant's name, file, function, and genre), `outcomes.json`
    (each scenario's summary, `log_path`, `diff_path`, and per-phase durations), `caught.txt`, `missed.txt`,
    `timeout.txt`, `unviable.txt`, and `log/`. The log directory is `log/` (`src/output.rs:139`), not the `logs/` the
    book names. The scenarios come from `outcomes.json`, so an interrupted run is read as far as it got, and a log with
    no outcome, the mutant in flight at the interrupt, is skipped. The mutants of the files `<run>/fillers` names
    (KTD16) are dropped from that run before any list or self-check, so a filler that ends missed or timed out fails
    nothing and appears nowhere. Each run's baseline log supplies the full test list. No two runs at one commit may hold
    the same mutant, since neither outranks the other: KTD16's batches and resumes hold none in common, and a rerun at a
    run's own commit (KTD24) is not given beside that run. An optional keep list names tests that are never cut, one per
    line as `credit` or `no-credit`, a tab, and nextest's `<binary-id> <test-name>` (KTD19). An optional accepted list
    names missed struct-field mutants a gap PR accepted (KTD22), one per line as file, function, field, and reason,
    tab-separated, which list 1 reports apart. In both, a line starting with `#` is a comment. Both lists are plain text
    in `~/.cache/xurl-rs-mutants/lists/`, beside the runs they serve, and each PR that relies on them quotes the entries
    it adds.
  - **Parsing:** in each mutant's log, every nextest result line that ends a test unsuccessfully (`FAIL`, `TIMEOUT`, a
    signal, or whatever else the pilot's logs show) counts as a kill by that test, keyed by nextest's
    `<binary-id> <test-name>`. The pilot's logs fix the exact line shapes. The script is written from them, not from
    this list.
  - **Output**, written into `--out`, over the tests the baselines at the newest commit given list (a test only an older
    baseline lists, deleted or renamed since, loses its catches): the matrix as `matrix.json` (each caught mutant mapped
    to its killing tests, and each test mapped to the mutants it kills, with its home area per KTD19), and the four
    lists as text, in `list1-missed.txt`, `list2-inert.txt`, `list3-redundant.txt`, and `list4-sole-catchers.txt`:
    1. missed mutants, by file and function, with their diff paths, and apart from them the mutants that only
       `no-credit` tests catch (KTD19), which are gap candidates too;
    2. tests that catch no mutant;
    3. redundant tests: those outside the keep set KTD19 chooses, each with the kept tests that cover its catches;
    4. load-bearing tests: each test that is the only catcher of a mutant, with those mutants.
  - **Timeouts and unviable mutants:** timeout mutants are listed apart, in `timeouts.txt`, with any tests their logs
    show failing before the kill. Unviable mutants are counted and dropped. A keep entry that names no test of the
    matrix, an accepted entry that matches no missed mutant, and each test the newest baselines no longer list, as
    `departed`, go in `stale.txt` and fail nothing.
  - **Self-checks, which fail the script and name the mutant:** the missed list must equal `missed.txt` (`missed-list`);
    every mutant in `caught.txt` must show at least one killing test (`caught-without-killer`); no missed mutant's log
    may show one (`missed-with-killer`); the baseline log must show no failure (`baseline-failed`); every mutant log
    that ran tests must list as many tests as the baseline, timeouts excepted (`test-count`), which fails a run that
    took no fillers, since its baseline lists only the mutated crates' tests; and each mutated file's mutants are read
    from the newest run that mutated it, which must hold the file's content at the newest commit given, the one every
    other run's commit is an ancestor of (`git merge-base --is-ancestor`, then `git diff --quiet`), or the file fails
    (`file-content`, R4). So a per-file refresh (KTD20) passed beside the run it refreshes supersedes that run's records
    of the file, runs at one commit (batches, a batch and its resume) are read together, and a set of runs with no such
    newest commit fails on every file. A `file-content` line says what clears it: a run of the file at the newest commit
    beside the others, or, for a file gone at that commit, which no run there can mutate, leaving out the runs that
    mutated it and running what they mutated there. `--tip <commit>` names the newest commit when no commit is an
    ancestor of the rest, as when an area's runs sit on branches whose squash merges left their commits outside `dev`'s
    history. One run must be at it, and the call exits 2 naming the commit when none is or when it is no commit. A run
    at it is the newest run of each file it mutated, so it supersedes every other run's records of that file, and each
    other file still reads from the newest run that mutated it, whose commit must hold the file's content at the tip. A
    caught mutant left with no catching test in the matrix fails `caught-without-killer` too, naming the file to run
    again, and a package an older baseline lists and no newest one does fails `baseline-partial`, since a baseline lists
    only the packages its run mutates (#662). The other self-checks compare against cargo-mutants' lists less the
    superseded and filler records.
  - **Exit codes and what follows them.** 0: every file above is written. 1: a self-check failed, and no list is
    written, so no stale list survives beside a failed check. Each failure is one stderr line,
    `self-check <name>: <mutant or file>: <what disagrees>`, under the names above. Running the script again on the same
    input fails the same way. A line that says which runs to add or leave out (`file-content`, `baseline-partial`, and
    `caught-without-killer` after a test left the matrix) is cleared by doing that (KTD20's per-file refresh). Every
    other line is stopped and reported, since it means the logs and cargo-mutants' own lists disagree or the parser
    misread a line shape. 2: an argument or input is wrong (a `<run>` with no `commit` or no
    `out/mutants.out/outcomes.json`, a `commit` that is not the full SHA of a commit here, two runs at one commit
    holding the same mutant, an unreadable list, a malformed list line), named with its path and line; it is fixed and
    the script run again.
  - **How it is checked:** against the pilot's real output, with the self-checks, and by hand on ten mutants' logs. It
    gets no test file of its own. It proposes and doesn't decide: the cut PRs' rerun (KTD20) catches a wrong redundancy
    call, and the self-checks catch a wrong missed list.
- KTD19. **The keep set is a greedy set cover, crate by crate.** A library behavior is proved at the library's public
  boundary: AGENTS.md makes `xdk` "consumable from downstream Rust crates" with `xr` as one consumer, and discovery
  class 2 keeps the strongest boundary.
  1. Seed the keep set with the keep list (golden fixture tests, wire-format tests, source-reading guards, chosen at
     triage by reading), every load-bearing test, and every gap test. A source-reading guard is kept with `no-credit`:
     its catches cover no mutant in steps 2 and 3 and make no test load-bearing in list 4. Such a guard reads the
     mutated copy's `src` as text, so it fails on a mutant that changes the text it scans whatever the behavior does:
     `crates/xurl-cli/tests/dispatch_guard.rs` reads `crates/xurl-cli/src/cli/commands/*.rs` (`source`, lines 13-16) and
     matches `Commands::<Variant>` in each group module, so a mutant that replaces a group's `run` body or deletes one
     of its arms fails it. With credit, that catch would mark the behavioral test of the same command redundant, and
     KTD20's rerun would still find the mutant caught, by the guard. `parse_path_guard.rs`
     (`crates/xurl-cli/src/cli/parse.rs`), `http_client_guard.rs` (`crates/xdk/src`), the `spec_validation.rs` tests
     that read the `response/types/` files by path, and every other test that reads a `src` file are `no-credit` too,
     chosen at triage by reading. Golden fixture and wire-format tests keep `credit`, because they fail on what the code
     outputs.
  2. Cover the mutants in `crates/xdk/src` with `xdk`'s own tests (its `tests/` and its unit tests), greedily: at each
     step keep the test that catches the most mutants not yet covered, with ties going to a walk (a test whose failure
     message carries a `Cause:` line), then by name for a stable order. A CLI test's catches of `xdk` mutants don't
     count toward this cover. So an `xdk` test is never cut because a CLI test also catches its mutants.
  3. Cover every remaining caught mutant, CLI and `xdk`, with any test, by the same rule.
  4. Every test outside the keep set is a redundant-test candidate (list 3). A test's home area is the area holding most
     of its catches for an `xdk` test, and the CLI area for every CLI test. A test that catches nothing takes the area
     its file tests, read at triage. Cuts are grouped into PRs by home area.
  5. An `xdk` mutant that only CLI tests catch is not a gap, since it is caught. A library test for it would add to the
     count, against the goal, so it is listed and not filled.
- KTD20. **A cut PR's rerun covers exactly the mutants a deleted test catches.** On the cut branch, run every mutant, in
  every area run so far, whose catchers include a deleted test, plus the area's timeouts, by name
  (`-F '^<escaped name>$'` for each), with `-f <file>` for each file that holds one. A name is escaped with
  `sed 's/[][\.*^$+?(){}|]/\\&/g'`, since `-F` reads a regex and the names hold `(`, `[`, `*`, `+`, and `|`; over the 19
  names in `signing.rs` at 492e187, each escaped name under `--list` matched exactly its own mutant. Every named mutant
  must end caught, except that one of the area's timeouts may end timed out again, as its run recorded it: a hang that
  cargo-mutants' test timeout ends is not caught in its terms, and the timeout repeats with the deleted test gone, so
  only a timeout that now ends missed means a deleted test was needed. Two cargo-mutants behaviors shape the check. `-F`
  reaches no struct-field mutant (KTD10), so the file filter keeps the run to the named files and their struct-field
  mutants come along: each of those is judged against its recorded outcome, and only a named mutant must end caught. A
  `-F` that matches nothing exits 0 having tested nothing (`--list -F '^no such mutant$'` exits 0), so a name that
  drifted (a rebase onto a base whose `src` moved) would pass the rerun silently: before the rerun counts, the sorted
  names in its `outcomes.json` must include every expected name (`comm -13` of the two lists prints nothing), and a
  missing name sends the cut back to the per-file refresh below. The rerun's filters also take KTD16's fillers, which
  are neither among the expected names nor judged. Deleting a unit test moves no mutant today: in each of the 51 `src`
  files with `#[cfg(test)]`, the test module sits after every mutated line or in its own file. Deleting a test can't
  change the outcome of a mutant whose catchers were all kept: nextest runs each test in its own process, so a kept test
  that failed on a mutant fails on it again. A full rerun of the area would add only mutants that can't change. Before
  choosing cuts, every file whose content changed since its run (`git diff --quiet <run sha> <base> -- <file>`) is run
  again at the base, so every name in the matrix exists at the base (R4), and the matrix is read with `--tip <base>`,
  since the runs of earlier areas sit on branches that squash merges left outside `dev`'s history. A rerun mutant that
  ends missed means a deleted test was needed: restore one that caught it, rerun that mutant, and record it on the card.
  After a cut PR merges, its deleted tests leave the matrix once the run at the tip is at a commit without them: a `dev`
  commit that holds the merge (KTD18), or the cut branch's own commit when `--tip` names it. That run mutates an
  `xdk-rs` file and takes the fillers, so its baseline lists every package; `-f crates/xdk/src/testing/webhooks.rs`, 2
  mutants, is the cheapest.
- KTD21. **When a cut PR may open: `xdk`'s cut PRs once all three `xdk` areas have run, and the CLI's once the CLI has
  run.** (Brett: option C, chosen over B and A below.) A cut in one area can delete the only test that catches a mutant
  in an area not yet run, and that cut's rerun can't see it, because a run records catches only in the files it mutates.
  `xdk`'s tests reach no CLI code (`crates/xdk/Cargo.toml` has no dependency on `xurl-rs`), while the CLI's tests reach
  every `xdk` area. Under KTD19 an `xdk` test's cut depends only on `xdk`'s tests and `xdk`'s mutants, all of which are
  known once `xdk` has run, so `xdk`'s cuts are as safe as cuts from one tree-wide matrix and don't wait on R's CLI
  source splits. Gap PRs follow each area's run.
  - **B, not chosen:** every cut PR waits for the CLI run, so one tree-wide matrix and one set cover serve all 4,448
    area mutants, and no cut merges before R's CLI splits.
  - **A, not chosen:** each area's cut PR follows its own run, and each later area's run reruns its missed mutants in a
    scratch clone with every earlier cut reverted, bringing back in that area's gap PR a reverted test that catches one.
- KTD22. **A missed mutant that changes no behavior gets an `exclude_re` entry, not an attribute.** (xurl-plan-prime.)
  The entry names the file and the function with no line number
  (`'crates/xdk/src/<file>\.rs:[0-9]+:[0-9]+: replace <function> '` and narrower when one mutant of the function is
  meant), with a TOML comment giving the reason. It adds no dependency. The attribute form
  (`#[cfg_attr(test, mutants::skip)]` with `mutants` as a dev-dependency, `attrs.md`) keeps the reason beside the code
  but adds a crate to both manifests, and switching to it needs Brett's say-so. A renamed function stops matching its
  entry, and its mutants show up as missed again on the next run, so the drift shows. An entry may also cover a mutant
  whose every difference needs timing or a socket state that no deterministic test can set up, when reading the code
  confirms it is right and a test catches the other side of the same branch. (xurl-rs-prime.) The same holds for a
  mutant whose every difference needs a file-system failure the test's file system cannot be made to produce (a link
  that fails on a file system without hard links, a directory sync a FUSE or network file system refuses) or a crash
  before the disk syncs; a failure a test can set up, such as a directory without read permission, takes a test.
  (xurl-rs-prime.) An entry may also cover a mutant that only the real home directory reaches, which no test may resolve
  (`store_isolation_guard.rs`), when reading confirms the code is right and a test of the function it hands off to
  catches the rest. (xurl-rs-prime.) So may a mutant in code behind a `cfg` the run's host never compiles, such as
  `#[cfg(not(unix))]` on the Linux host: the build the run tests does not contain the mutated code. Its comment names
  the `cfg` and says that no test job runs that code on any platform. (xurl-rs-prime.) A mutant whose tests would open
  the real token store or send a request to X takes an entry whether or not the suite catches it, with a comment that
  names it a safety entry. `TokenStore` has no `Default`, so a store constructor or `Auth::token_store` replaced by
  `Default::default()` does not compile. `EnvOverrides::from_env` replaced by `Default::default()` drops the loopback
  URLs `common::xr()` gives a spawned `xr`, which then sends its requests to X under its stored login, and
  `env::from_process` replaced the same way drops `XURL_TOKEN_STORE`, so a spawned `xr` falls back to the real store.
  Each area's run finds these before its first batch by reading which tests write through a path a mutated function
  returns or send through a URL it returns. (xurl-rs-prime.) A struct-field mutant cannot take an entry, because
  `exclude_re` never reaches that genre (KTD10). One that changes no behavior goes in the accepted list (KTD18) by file,
  function, and field, with its reason, and the gap PR body quotes it. The script reports it apart from list 1 on every
  later run, and an accepted entry that matches no missed mutant is reported too, so it is dropped once a test catches
  it or the field goes. A mutant whose only effect is to run out of memory has no class here. Under the batch's memory
  limit (KTD16 step 5), the test that allocates without end is killed with `SIGKILL`, which counts as that test failing,
  so the matrix counts the mutant as caught.
- KTD23. **The areas and their sizes,** with `-E` as in KTD10, at 492e187. "Serial" estimates 46 s per viable mutant: a
  build of about 6 s once R's merged test layout lands (the spike measured the rebuild of every test target after an
  `xdk` edit falling from 66.7 s and 56.5 s to 5.9 s and 6.0 s) plus a full suite of about 40 s (39.3 s locally after
  spike levers 1 to 3, and 1 s more with the merged layout). A batch is sized by what the pilot measures (§ "Pilot
  measurements"). § "Counts" gives each area's glob, count, and estimate.

  - `store` and `auth` run as one area because F changes both and their tests overlap.
  - `-j2` or `-j3` cuts the wall time by somewhat less than 2 or 3 times, so the whole tree is about four to six
    overnight batches.
  - The CLI area runs as batches on one commit, each kept as its own `out` directory, and the script reads them
    together.
  - The counts move with R's splits and the fix PRs, and each run records its own.

- KTD24. **The pilot is the first area.** Its gap PR (M5) follows the pilot. Its cuts go through M9 like every area's.
  The pilot also measures:
  - per-mutant build and test time, from `outcomes.json`'s phase durations;
  - the unviable rate after the exclusions, and the timeout rate;
  - the peak size of one build directory, which sets the disk floor for later batches;
  - the size of the `out` directory per mutant, since every area's `out` stays until its cut PR merges (for an `xdk`
    area, after M7's run, KTD21) and a caught mutant's log holds the output of every test it fails under
    `--no-fail-fast`;
  - load and memory at `-j2`, which decide `-j3`;
  - **the cost of `--no-fail-fast`**, outside cargo-mutants so that every cargo-mutants run still passes it: for ten
    caught mutants spread over the five `webhooks` files, apply each diff (`patch -p0`, KTD17) in a scratch clone at the
    pilot's commit and time `cargo nextest run --workspace --cargo-profile mutants` with and without `--no-fail-fast`,
    alternating (ABBA);
  - **spurious catches:** each list-4 mutant is rerun once at `-j1`. A sole catch that doesn't repeat is a flake, and it
    hides a gap, so that mutant joins list 1. List 4 is the script's output, and the script is written from the pilot's
    logs (M3), so this rerun runs once M3's script has read the pilot's output, as M5's first step. Later areas repeat
    this only if the pilot finds one;
  - **spurious timeouts:** each timeout is rerun alone at `-j1`. One that passes there means `-j2` slowed the suite past
    the bound, and `timeout_multiplier` goes into the config for later runs.
- KTD25. **The comment sweep and the pilot's lists.** The order note's Phase 4 sweep deletes plain `//` comment lines,
  which leaves the mutant set as it was and shifts line numbers, so names change. A sweep landing after the pilot leaves
  its gap PR unaffected, since gap tests target functions, not lines. Before `webhooks`' cut PR, KTD20's refresh reruns
  each `webhooks` file the sweep changed, at most 151 mutants, about two hours. The pilot's timing doesn't move. Every
  later area runs after the sweep has landed in its files, under the order note's first rule.
- KTD26. **PR types.** M1 is `build(mutants): ...`, M3 is `build(scripts): ...`, the gap PRs are `test(<crate>): ...`,
  and the cut PRs are `test(<crate>): retire ...`. Branches are `feat/` or `fix/`, as #482 was
  (`fix/retire-golden-fixture-copies`). None of them is user-facing, so their `## Changelog` sections stay empty, and
  the `cliff.toml` filter drops these types anyway. A missed mutant that exposes a defect is fixed in its own `fix(...)`
  PR with a changelog entry, and the area's runs wait for it (R8).

### Counts

Measured at `dev` 492e187 with cargo-mutants 27.1.0. Each command is run from the workspace root.

| Command                                                                               | Mutants |
| ------------------------------------------------------------------------------------- | ------: |
| `cargo mutants --workspace --list`                                                    |   7,196 |
| `cargo mutants --workspace --list -E 'with Call::' -E '<impl (std::)?fmt::Debug for'` |   4,473 |
| the same with `-f 'crates/xdk/src/webhooks/**'`                                       |     151 |

The areas, each with the same two `-E` flags. "Serial" is KTD23's estimate of 46 s per viable mutant.

| Area               | `-f` glob (with `-e` for the rest of `xdk`)                                                                                                                         |   Mutants | Serial, estimated |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------: | ----------------: |
| Pilot              | `crates/xdk/src/webhooks/**`                                                                                                                                        |       151 |             1.9 h |
| `store` and `auth` | `crates/xdk/src/store/**` (381), `crates/xdk/src/auth/**` (322)                                                                                                     |       703 |             9.0 h |
| Rest of `xdk`      | `crates/xdk/src/**`, `-e` store, auth, webhooks: `api` 910 (`shortcuts.rs` 422, `media.rs` 90), `error.rs` 89, `time.rs` 82, `testing` 21, `config` 16, `yaml.rs` 6 |     1,124 |            14.4 h |
| CLI                | `crates/xurl-cli/src/**`: `commands` 1,000, `output` 419, `hints.rs` 188, `skill_install` 159, `runner.rs` 113, `classify.rs` 113, the rest 478                     |     2,470 |            31.6 h |
| **Total**          |                                                                                                                                                                     | **4,448** |        **56.9 h** |

`crates/xdk-consumer-check` holds the other 25 of the 4,473 and is in no area.

### Pilot measurements

The pilot runs `crates/xdk/src/webhooks/**` at `dev` 74e456d on the 16-CPU server at `-j2` with both fillers: 94.4 min
for 166 mutants, 164 of them in `webhooks`. Its 1-minute load has a median of 45 and is above 16 in 79% of 553 samples,
from its own two suites and other work on the machine, so every `-j2` time here is a loaded machine's.

| Outcome  | Mutants | Share of 164 | Median build and test per mutant |
| -------- | ------: | -----------: | -------------------------------: |
| Caught   |      68 |        41.5% |                           74.8 s |
| Missed   |      14 |         8.5% |                           72.6 s |
| Timeout  |      21 |        12.8% |                          229.4 s |
| Unviable |      61 |        37.2% |                            1.6 s |

- **Sizing a batch:** 34.1 s of wall time per mutant at `-j2`, every outcome counted, which puts the 4,448 area mutants
  at about 42 h. The timeouts take about 43% of the job time, and another area's share of timeouts differs.
- **Timeouts:** each of the 21, rerun alone at `-j1` with a median load of 9.3, times out again at a 220 s test timeout,
  so `-j2` causes none and the config sets no `timeout_multiplier`. Their tests wait with no bound: 10 runs stop with
  2,134 of 3,078 tests never started, and 11 start every test and hang on a few.
- **Baseline:** 3,078 tests, 36.6 s to build and 44.1 s to test, and a test timeout of 221 s.
- **Disk:** a build directory peaks at 3.2 GiB (3,322 MiB). `out/` is 150 MiB, 927 KiB per mutant.
- **Memory:** at least 72.9 GiB stays free at `-j2`.
- **`--no-fail-fast`:** over ten caught mutants, two from each file, each timed twice both ways (ABBA, load 11 to 52),
  the suite takes a median 40.9 s with it and 17.2 s without. About 23 s more per caught mutant buys every killing test
  in place of the first.
- **Result lines:** `START`, `PASS`, `FAIL`, `SLOW`, and `SIGTERM`, the last on the tests the time limit stops. No line
  reads `TIMEOUT`, since the suite's own limit is longer than cargo-mutants'.
- **Spurious catches:** each of the 15 list-4 mutants, rerun at `-j1`, is caught again by the same single test, so no
  later area repeats the check.
- **Doctests:** `crates/xdk` holds 4 that run, all over `xdk::webhooks`, 17 `no_run`, and 1 `compile_fail`. None catches
  a missed mutant: those of `checkpoint.rs` and `mod.rs`, applied, leave every doctest passing, and no running doctest
  reaches the code of `forward.rs`'s.

### `store` and `auth` measurements

M6 runs `crates/xdk/src/store/**` and `crates/xdk/src/auth/**` at `-j2` with both fillers, in two batches on the 16-CPU
server: `store` at `4f966b3` and `auth` at `34a7e0d`.

| Batch   | Mutants | Caught | Missed | Timeout | Unviable | Wall time | Wall time per mutant |
| ------- | ------: | -----: | -----: | ------: | -------: | --------: | -------------------: |
| `store` |     397 |    290 |     31 |       9 |       67 | 221.4 min |               33.5 s |
| `auth`  |     334 |    219 |     23 |      57 |       35 | 261.6 min |               47.0 s |

- **Resumed batch:** the `store` row is the resume of an interrupted run, which caught 13 mutants and missed 5 that the
  resume does not test again: `TokenStore::with_credentials`, which #690 excludes, and the four `from_home` mutants,
  which the tests of #691 catch.
- **List 1:** 57 mutants, the 52 that the two batches miss other than the fillers plus the interrupted run's 5. 43 are
  caught by 25 new tests, 4 by the `from_home` unit tests of #691, 9 are excluded by 8 `exclude_re` entries, and 1 is
  excluded by #690.
- **Timeouts:** each of the 66, rerun at `-j1` with a median load of 13.4 and a 257 s test timeout, times out again, so
  `-j2` causes none and the config still sets no `timeout_multiplier`. 59 of them hang in at least one of 12 tests:
  `oauth2_flow_tests::step2_whose_error_answer_breaks_off_is_a_network_error_that_names_the_exchange` (23 mutants),
  `refresh_failure_tests::a_refresh_whose_error_answer_breaks_off_is_a_network_error_that_names_the_refresh` and
  `refresh_failure_tests::a_refresh_whose_success_breaks_off_is_a_network_error` (21 each), and nine more flow and
  sign-in tests (18 each, 2 for one). 2 hang only in `store` unit tests, and the logs of the other 5 name no hung test.
- **Timeout cost:** an `auth` timeout takes 224 s of wall time at the batch's 215 s test timeout, and 265 s at `-j1`
  with 257 s. The 57 take about 41% of the batch's job time.
- **Baseline:** the `auth` batch's suite takes 37.7 s to build and 42.9 s to test; the rerun's, on a busier machine,
  51.5 s and 51.3 s.
- **Disk:** a build directory peaks at 3.2 GiB in the `auth` batch and 2.8 GiB in the rerun. `out/` is 1.3 MiB per
  mutant in the `auth` batch and 1.6 MiB in the rerun.
- **Memory:** at least 70.6 GiB stays free.
- **Load:** the 1-minute load is above 16 in 88% of the `auth` batch's samples and 48% of the rerun's.
- **By-name rerun:** 114 mutants at `-j1` in 347.9 min, 183 s of wall time per mutant, 66 of them timeouts: the 111
  expected names, the two fillers, and the struct-field mutant `types.rs:258:13` that `-f` brings along.
- **Second by-name rerun:** 8 mutants in 11 min: the 6 expected names and 2 fillers, of which 7 are caught and the
  consumer-check filler is missed, as it was in the first rerun.
- **Doctests:** no doctest that runs reaches `store` or `auth`. The one `rust,no_run` fence under them, in
  `store/mod.rs`, only compiles, and `auth/` has no fence.
- **Run outputs:** the run directories of the `store` and `auth` batches are gone, and `store/` differs in 2 files and
  `auth/` in 4 from their commits (#697, #698, #703, #706). M9 builds the area's matrix from a run of the whole area at
  its cut's base, 757 mutants at `41a0efc` and about 7 h in two batches. (xurl-rs-prime.)

### Rest of `xdk` measurements

M7 runs `crates/xdk/src/**` less `store`, `auth`, and `webhooks` with both fillers on the 16-CPU server, split by file.
Batch A takes `api/shortcuts.rs`, `api/media.rs`, and `api/media_upload.rs` and batch B the rest, 1,146 mutants at
`41a0efc`. Batch B stops 34 mutants short, so batch C at `0b95652` runs its unfinished files, `api/request/url.rs`,
`api/response/types/mod.rs`, and `api/response/vocabulary.rs`, along with `time.rs`, which gains a test row after batch
A. The first two reruns are at `0a79fc0`, the gap PR's branch with `dev` at `166db03` merged, and the third is
at `89a3d64`, which also holds the paused-clock test for `wait_for_media_processing`.

| Run           | Commit    | Jobs | Mutants | Caught | Missed | Timeout | Unviable | Wall time | Per mutant |
| ------------- | --------- | ---: | ------: | -----: | -----: | ------: | -------: | --------: | ---------: |
| Batch A       | `41a0efc` |    2 |     541 |    426 |     78 |       2 |       35 | 335.6 min |     37.2 s |
| Batch B       | `41a0efc` |    2 |     571 |    398 |     46 |       8 |      119 | 312.1 min |     32.8 s |
| Batch C       | `0b95652` |    2 |     151 |    141 |      1 |       2 |        7 | 137.7 min |     54.7 s |
| By-name rerun | `0a79fc0` |    2 |     111 |    110 |      1 |       0 |        0 |  79.8 min |     43.2 s |
| Timeout rerun | `0a79fc0` |    1 |      31 |     22 |      1 |       8 |        0 |  57.2 min |    110.7 s |
| Fix rerun     | `89a3d64` |    2 |      22 |     21 |      1 |       0 |        0 |  30.0 min |     78.3 s |

- **Misses:** read together, batches A to C miss 120 mutants outside the fillers. 19 take an `exclude_re` entry. The
  by-name rerun catches 100 of the other 101, their names in `shortcuts.rs` moved to the lines #709 leaves them at. The
  101st, `>` replaced by `>=` in `wait_for_media_processing`, is caught by
  `a_next_check_that_starts_on_the_deadline_is_made` in the rerun at `89a3d64`, which ran twice: the first stopped at
  its 15-minute bound with 7 of the 22 mutants done, and its resume finished the rest. In every run one miss is the
  consumer-check filler.
- **Doctests:** one running doctest sits in the area, on `deliver_signed_sample`, and it reaches no missed mutant.
- **Timeouts:** ten across batches A to C. Alone at `-j1`, `>` in `wait_for_media_processing` replaced by `<` and by
  `==` are caught, since the media waits are bounded. The other eight time out again at a 259 s test timeout: six in
  `api/request/transport.rs`, in `Client::rate_limit_pause` and `StreamLines`, and `+=` replaced by `-=` and by `*=` in
  `render_template_path` (`url.rs`). None passes alone, so the config takes no `timeout_multiplier` (KTD24).
- **Baseline:** the suite takes 36.8 to 55.6 s to build and 41.5 to 66.6 s to test.
- **Load:** the batches' 1-minute load has medians of 62 to 72 and is above 16 in at least 99% of samples, from their
  own suites and other work on the machine. The timeout rerun's median is 31, and the fix rerun's two runs have
  medians of 80 and 63.
- **Disk:** batch A's `out/` is 1.4 MiB per mutant.
- **Memory:** batch A keeps at least 70.7 GiB available. `render_template_path` with `+=` replaced by `*=` stops the
  loop index, so every test that renders a URL template grows without bound: in batch B available memory falls from 75
  GiB to 2 GiB and the kernel kills processes outside the batch, the user's systemd manager among them. Each batch
  therefore runs in a memory-capped scope (KTD16 step 5, Brett). Under it, batch C and the timeout rerun keep at least
  45 GiB available while the kernel kills 34 and 26 processes inside their scopes.

### CLI measurements

M8 runs `crates/xurl-cli/src/**` with `--filler crates/xdk/src/testing/webhooks.rs` and `--filler
crates/xdk-consumer-check/src/main.rs` on the 16-CPU server, split by file into six batches on one commit, `6ad4267`.
Batches 1 to 6 take 8, 26, 21, 24, 8, and 14 files and run 2,485 mutants outside the fillers: the six `--list` outputs
share no mutant and together hold every mutant of the area's `--list`. The by-name rerun is at `c38b89f`, which is the
gap PR's branch without the `word_names` test, five of its `exclude_re` entries, and the removal of an unneeded test
module in `process_tree.rs`, on a tree that matches `dev` at `d8d4ae0` apart from the PR's own files.

| Run           | Commit    | Jobs | Mutants | Caught | Missed | Timeout | Unviable | Wall time | Per mutant |
| ------------- | --------- | ---: | ------: | -----: | -----: | ------: | -------: | --------: | ---------: |
| Batch 1       | `6ad4267` |    2 |     417 |    221 |     18 |       0 |      178 | 158.5 min |     22.8 s |
| Batch 2       | `6ad4267` |    2 |     428 |    150 |     46 |       0 |      232 | 136.5 min |     19.1 s |
| Batch 3       | `6ad4267` |    2 |     419 |    236 |     30 |       3 |      150 | 195.0 min |     27.9 s |
| Batch 4       | `6ad4267` |    2 |     393 |    312 |     14 |       1 |       66 | 229.8 min |     35.1 s |
| Batch 5       | `6ad4267` |    2 |     416 |    360 |     32 |      10 |       14 | 308.0 min |     44.4 s |
| Batch 6       | `6ad4267` |    2 |     430 |    344 |     12 |       7 |       67 | 281.0 min |     39.2 s |
| By-name rerun | `c38b89f` |    2 |     174 |    162 |     12 |       0 |        0 | 134.5 min |     46.4 s |
| Timeout rerun | `358a9aa` |    1 |      74 |     58 |      1 |      15 |        0 | 165.9 min |    134.5 s |
| Format rerun  | `b43bd78` |    2 |      34 |     29 |      5 |       0 |        0 |  29.8 min |     52.6 s |

- **Misses:** read together, the batches miss 146 mutants outside the fillers. 31 were first given an `exclude_re`
  entry, so the by-name rerun ran the other 115, and one of the 31, `panic_hook::report`'s, takes a test instead, since
  `panic_hook_tests` runs the hook. The new tests catch 104 of them. Of the 11 it still misses, five take an
  `exclude_re` entry (`ProcessTree::release`, `move_after_command` at 88:25, `colorize_json`'s `>` for `>=`, and the two
  guard mutants of the missing-app check in `oauth2`), one is a struct-field mutant on the accepted list (`dwSize` in
  `windows::resume`, which `exclude_re` does not reach), one is caught once
  `a_word_after_the_separator_that_spells_a_flag_the_command_never_read_has_no_move` is added, and four are the
  `colorize_json` mutants below. In the rerun one miss is the consumer-check filler.
- **Outcome of the 146:** 106 take a test, 35 an `exclude_re` entry, and one the accepted list. Four differ only where
  `colorize_json` split a line at a colon inside a key or a string element, a bug of its own (KTD26) that `key_colon`
  fixes in its own PR, so no test of correct output caught them. After the fix the same four still show missed in a
  rerun of all of `output/format.rs` at `b43bd78` (34 mutants with the fillers: 29 caught, 5 missed, 0 timeouts; the
  five are the four and the consumer-check filler). They take one `exclude_re` group, since for the pretty-printed text
  of a `serde_json::Value` none changes a byte of the output. 30,017 documents of generated JSON, with strings holding
  colons, quotes, brackets, and empty containers, print the same bytes under each of the four and under the fixed code,
  where the unfixed code differs on 10,854 of them.
- **Doctests:** one `rust,no_run` block sits in the area, on `OutputConfig`. It compiles and never runs, so no doctest
  runs here (KTD17).
- **Timeouts:** 21 across batches 3 to 6 (3, 1, 10, and 7). Alone at `-j1`, with the `word_names` mutant, six are
  caught: the `Commands::Posts` arm of `run` (`reads.rs`), `+` replaced by `*` and by `-` in `short_type_name`
  (`validate.rs`), `+` replaced by `*` in `move_after_command`, and `declares` and `share_a_single_group` replaced by
  `true` (`settings.rs`); `word_names` is caught too. The other 15 time out again at a 332 s test timeout:
  `OutputFormat::is_structured` (3 mutants), five `OutputConfig` builders replaced by `Default::default()`,
  `OutputConfig::info` and `print_stream_line` replaced by `()`, and five in `settings.rs` (`resolve_output` and
  `decide`). In each, `xr webhooks listen` tests in `webhooks_forward_tests`, `webhooks_program_tests`, and
  `webhooks_tests` fail after 259 to 296 s with `listen ended without listening`, since `listen_watched` in
  `tests/common/listen.rs` reads for the announcement with no deadline of its own: 8 mutants leave 16 such tests waiting
  and 7 leave 2, `webhooks_forward_tests::text_output_says_how_many_attempts_a_delivery_took` and
  `webhooks_tests::listen_in_text_prints_the_test_command_on_stderr`. None passes alone, so the config takes no
  `timeout_multiplier` (KTD24). The rerun's 74 mutants are the 22 named, the 49 struct-field mutants of their files that
  come along (all caught), and 3 filler mutants, of which one is missed.
- **Baseline:** the suite takes 37.4 to 39.6 s to build and 42.7 to 52.6 s to test.
- **Load:** the batches' 1-minute load has medians of 61 to 66 and is above 16 in at least 98% of samples, from their
  own suites and other work on the machine. The by-name rerun's median is 68 and the timeout rerun's 19, above 16 in 55%
  of its samples. The format rerun's median is 71, above 16 in 97%.
- **Disk:** each batch's `out/` is 0.95 MiB per mutant.
- **Memory:** every batch keeps at least 45.6 GiB available, the by-name rerun 70.3 GiB, the timeout rerun 68.6 GiB, and
  the format rerun 74.1 GiB.
- **Store canary:** it does not trip in any batch or in any rerun.

### Test counts

`cargo nextest list --workspace --message-format oneline`, run at each PR's merge commit on `dev` and at its first
parent, in a clone. "Removed" and "added" are test names in the two lists, so an rstest case whose number changed counts
in both.

| PR   | Unit | Parent    | Merge     | Before | After | Removed | Added |  Net |
| ---- | ---- | --------- | --------- | -----: | ----: | ------: | ----: | ---: |
| #688 | M5   | `d7ee522` | `0b6e607` |  3,078 | 3,086 |       0 |     8 |   +8 |
| #690 | M6   | `6e28b28` | `34a7e0d` |  3,086 | 3,086 |       0 |     0 |    0 |
| #691 | M6   | `acbf6f7` | `fb8b1e0` |  3,086 | 3,088 |       0 |     2 |   +2 |
| #695 | M6   | `7abd5ff` | `7218a3c` |  3,088 | 3,113 |       0 |    25 |  +25 |
| #696 | M4   | `7218a3c` | `bcfca3b` |  3,113 | 3,113 |       0 |     0 |    0 |
| #716 | M7   | `166db03` | `5c4d635` |  3,156 | 3,174 |       9 |    27 |  +18 |
| #722 | M8   | `05be87f` | `e2386ea` |  3,175 | 3,249 |       0 |    74 |  +74 |
| #733 | M8   | `c14f5d7` | `6b7dc28` |  3,250 | 3,250 |       0 |     0 |    0 |
| #737 | M9   | `6f10a8d` | `107ee1a` |  3,250 | 2,945 |     310 |     5 | -305 |
| #738 | M9   | `949a5fe` | `30d10f8` |  2,945 | 2,445 |     509 |     9 | -500 |
| #739 | M9   | `30d10f8` | `6ace23d` |  2,445 | 2,435 |      10 |     0 |  -10 |
| #740 | M9   | `6ace23d` | `251860a` |  2,435 | 2,431 |       4 |     0 |   -4 |

`dev` held 3,078 tests before M5 (`d7ee522`, the parent of #688) and holds 2,431 after M9 (`251860a`). The gap PRs net
+127 and the cut PRs net -819, so the twelve PRs net -692; 45 further tests came from PRs outside the plan that merged
between them, 43 of them between #696 and #716.

- The gap PRs remove no test, except #716, whose 9 removed names are the cases of `test_extract_media_id`: a tenth case
  joins them and the case numbers take two digits. Of the added names, #688's 8 are 6 new tests and 2 new cases of
  `a_url_that_cannot_be_forwarded_to_is_refused_before_any_request`; #722's 74 are 72 new tests and 2 new cases of
  `a_raw_target_keeps_the_url_error`; #716's 27 are 15 new tests, 2 new cases of `test_resolve_post_id`, and the 10
  cases of `test_extract_media_id`, one of them new.
- The cut PRs add no test. Their added names (5 in #737, 9 in #738) are cases that follow a deleted case in an rstest
  table and take a new number. Their net is the number of cases retired, matching each PR's body.
- #690, #696, #733 change no test. #700, #717, and #726 merged into the branches of #696, #716, and #722, so their tests
  are in those rows.
- #688's body gives 3,080 and 3,088, each 2 above the measured 3,078 and 3,086; its 8 added tests match.

### Assumptions

- R's merged test layout (R's U2, U6 of the CI speed plan) gives each crate two integration-test binaries, `tests/all/`
  and `tests/isolated/` (the environment-mutating tests in `xdk-rs` and `parse_stack_tests` in `xurl-rs`), so nextest
  names tests as `xurl-rs::all <module>::<test>` and `xurl-rs::isolated <module>::<test>`, or the layout's real binary
  names. The script keys tests by what the pilot's logs show.
- R's lever 8 removes every network access from the suite, so no mutant's run depends on anything outside the machine.
- Tests share no fixed port or path across processes: the `localhost:8080` strings in the tests are URLs that nothing
  binds, and every bind found in the tests uses port 0. A clash between two jobs would show as a flake (KTD24).
- The 16-CPU server stays the place runs happen. cargo-mutants on macOS or Windows is not planned. KTD16's commands use
  what that server has: GNU `timeout` (exit 124 at the bound, 137 after the kill), util-linux `flock` (`-E` and `-F`)
  and `setsid -f`, GNU `df --output` and `find -mmin`, `/proc` for the leftover scan, and `patch`. The script needs
  `uv`. cargo-mutants 27.1.0 is installed there (`/home/linuxbrew/.linuxbrew/bin/cargo-mutants`).
- A Claude Code background task is stopped at 2 hours (the Bash tool's `run_in_background` limit, 7,200,000 ms), and its
  processes run on after the stop. KTD16's step 5 detaches each run for that reason, and step 10's watcher and step 2's
  idle wait stay under 110 minutes per wait.

### High-Level Technical Design

```text
M1 config PR ──► M2 pilot run (webhooks, 151) ──► M3 script PR (from M2's logs)
                       │                                   │
                       └────────► M4 skill decision ◄──────┤
                                                           │
M5 webhooks gap PR ◄───────────────────────────────────────┘
M6 store+auth run ──► gap PR      (after F's fix PRs and the sweep)
M7 rest-of-xdk run ──► gap PR     (after #648, R's types.rs split, and the sweep)
M8 CLI run (batches) ──► gap PR   (after R's source splits and the sweep)
M9 cut PRs, one per area          (gate: KTD21) ──► R's cli_tests.rs split
```

Each run's `out` directory feeds the script. The script's matrix feeds the gap PR (list 1, after the doctest check) and,
at M9, the cut PRs (lists 2 to 4 and the set cover). Each PR's own verification goes through cargo-mutants again: the
gap PR reruns its mutants and finds them caught, and the cut PR's rerun finds none lost.

### Alternative Approaches Considered

- **`cargo test` as the test tool.** It skips no doctests, but under cargo-mutants it runs each test binary's tests in
  one process and stops at the first failing binary unless given `--no-fail-fast`. Today's 141 binaries, or R's merged
  layout, would make a log of one binary's failures in each mutant. The suite is built for nextest, which CI runs.
- **A `mutants` nextest profile.** It would only restate `default` and would have to keep `nextest_config_guard.rs`'s
  two rules. `--no-fail-fast` in the config does the one thing a profile would add.
- **`--in-place`.** It mutates the checkout itself and can't run `-j2`. The copy is the safer default, and KTD9 makes it
  pass.
- **`exclude_globs` for `shortcuts.rs`.** That would also drop its 422 viable mutants: the validators, the query
  builders, and the field lists.
- **A full area rerun for each cut PR.** It costs as much as the area's run, and the mutants it adds can't change
  outcome (KTD20).
- **Per-test coverage instead of reading** to split list 2 into "asserts too little" and "never reaches the code."
  Reading is cheap at triage. Coverage tooling would be a new harness.

### Risks & Dependencies

| Risk                                                                                                                                               | Mitigation                                                                                        |
| -------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| The baseline fails in the copied tree, on a file or a state the copy lacks                                                                         | M1's AE2 run, with its fillers, proves the baseline before any overnight batch                    |
| A filtered run's baseline covers only the crates it mutates, so its timeout is short and its test list partial                                     | KTD16's fillers, and KTD18's `test-count` check fails a run without them                          |
| Jobs share a target directory and run each other's binaries                                                                                        | KTD15's unset and `cargo metadata` check                                                          |
| The disk fills: one build directory per job plus the baseline                                                                                      | KTD16's floor, the 10-second watcher, `cargo clean` before `trash`, and the pilot's measured peak |
| Other slots build during a run and skew its timing or cause spurious timeouts                                                                      | KTD16's idle check and lock, the recorded load, and KTD24's `-j1` rerun of timeouts               |
| A flaky test fails under a mutant and hides a real gap                                                                                             | KTD24's `-j1` rerun of list-4 mutants                                                             |
| The script misreads a log                                                                                                                          | KTD18's self-checks against cargo-mutants' own lists, and KTD20's rerun                           |
| `src` changes between a run and the cut that relies on it                                                                                          | KTD20's per-file refresh                                                                          |
| A cut removes the only catcher of a mutant in an area not yet run                                                                                  | KTD21's gate                                                                                      |
| A library behavior ends up tested only through the CLI                                                                                             | KTD19's crate-by-crate cover                                                                      |
| A test guards something no mutant models                                                                                                           | the keep list (KTD7, KTD19) and triage by reading                                                 |
| A behavior only a doctest checks shows as missed                                                                                                   | KTD17                                                                                             |
| Spec-refresh PRs change `shortcuts.rs` and the `response/types/` files between the rest of `xdk`'s run and its cut                                 | KTD20's refresh reruns only the changed files                                                     |
| A source-reading guard catches a mutant by its text, and the cover cuts the behavioral test of the same code                                       | KTD19's `no-credit` mark on every test that reads `src`                                           |
| A by-name rerun tests nothing, because a name drifted and `-F` matching nothing exits 0                                                            | KTD20's check that the rerun's `outcomes.json` holds every expected name                          |
| `-F` and `-E` pass every struct-field mutant (124 at 492e187), so a rerun pulls in extra mutants and `exclude_re` can't drop one                   | KTD20's per-file `-f` and judging only the named set; KTD22's accepted list                       |
| A batch started as a Claude Code background task is stopped at 2 hours, loses its exit code, and runs on unseen                                    | KTD16 step 5's `setsid -f` launch and `<run>/exit-code`, and step 10's re-armed watcher           |
| An interrupted run reads as exit 1, the same code as a usage error, and a run that hits its bound reads as 124, a code cargo-mutants never returns | KTD16 step 7's table, the `disk-floor` marker, and the `interrupted` line in the log              |
| The `-k` kill reaches cargo-mutants alone, and its cargo, nextest, and test processes run on, each in its own process group                        | KTD16 step 8's scan by working directory and the kill of each group it names                      |
| A stopped batch is started again from the top, or `--iterate` on the same `--output` deletes the first attempt's logs                              | KTD16 step 11's seeded resume into a new run directory, checked first with `--list --iterate`     |
| An unescaped mutant name matches nothing under `-F`, and the run exits 0 having tested nothing                                                     | KTD20's escape, AE2's `--list` check and its `outcomes.json`                                      |
| A mutant's diff is applied with `git apply`, which refuses it                                                                                      | KTD17's `patch -p0`                                                                               |
| A cargo-mutants version other than 27.1.0 changes a behavior KTD10, KTD14, KTD18, or KTD20 rests on                                                | KTD16 step 1 stops on any other version                                                           |

Dependencies: #645, #646, and #647 (`auth`, `store`, `webhooks`), and #648 (`api/media.rs`), stacked on them; R's lever
8 (R's U1) and merged test layout (R's U2) (Phase 1), its source splits (R's U5 to U8, Phase 2, `response/types.rs`
being U8) and the `hints.rs` test move (R's U9), and its `cli_tests.rs` split (R's U10, Phase 6, after M9); F's fix PRs
for `auth` and `store` (F's U5, Phase 3, step 13); the Phase 4 comment sweep.

### System-Wide Impact

- Two config additions: `.cargo/mutants.toml` and a `[profile.mutants]` table in the root `Cargo.toml`. A plain
  `cargo build` or `cargo test` never uses the profile, and CI's cache key doesn't hash the root manifest.
- One script, `scripts/mutants-matrix.py`, which nothing in CI runs.
- The test count falls by whatever M9's cuts remove. The gap PRs add tests and `exclude_re` entries.
- `AGENTS.md` and `crates/xurl-cli/README.md` don't change. Neither crate's public surface changes, and no golden
  fixture moves.
- The suite's wall time falls with the cuts, which R's closing measurement records.

### Sequencing

M1 can land as soon as it's written: it changes no test and no `src`. M2 waits for #645 to #647, R's lever 8 and merged
test layout, and M1. M3 follows M2, from its logs. M4 follows M2 and M3. M5 follows M3. M6, M7, and M8 each wait for
their gates, in that order. Each gap PR follows its run. M9's PRs wait for KTD21's gate, the `xdk` cut PRs follow M8's
run (M9), and the CLI's lands before R's `cli_tests.rs` split. The M7 gap PR, and the safety PR stacked on it, are
pushed as drafts once M7's by-name and `-j1` timeout reruns end. Another job then takes the machine, holding
`perf-measure.lock` until it finishes, M8 runs after it, and the M7 PRs' reviews follow M8's run (Brett, relayed by
xurl-rs-prime).

---

## Implementation Units

### M1. The mutants config and cargo profile

- **Goal:** a plain `cargo mutants` from the root runs the way R1 and R2 say.
- **Requirements:** R1, R2. KTD1, KTD2, KTD9 to KTD15.
- **Dependencies:** none.
- **Files:**
  - create `.cargo/mutants.toml` with the keys in the table below and nothing else. Each key carries a short comment
    naming the trap it closes: the package-only default test scope, the fail-fast default, the missing `.git`, the
    unviable guesses, and the in-tree `mutants.out`.
  - modify the root `Cargo.toml`: a `[profile.mutants]` table with `inherits = "test"` and `debug = "none"`, and a
    comment saying cargo-mutants selects it and that it keeps `.cargo/config.toml`'s dependency opt-levels.

The keys of `.cargo/mutants.toml`:

| Key                          | Value                                             | Why         |
| ---------------------------- | ------------------------------------------------- | ----------- |
| `test_tool`                  | `"nextest"`                                       | KTD1        |
| `test_workspace`             | `true`                                            | KTD1        |
| `additional_cargo_test_args` | `["--no-fail-fast"]`                              | KTD2, KTD12 |
| `profile`                    | `"mutants"`                                       | KTD1, KTD11 |
| `copy_vcs`                   | `true`                                            | KTD9        |
| `exclude_re`                 | `["with Call::", "<impl (std::)?fmt::Debug for"]` | KTD10       |
| `output`                     | `"/tmp/xurl-rs-mutants"`                          | KTD14       |

- **Test scenarios:**
  - `cargo mutants --workspace --list | wc -l` equals the count the base gives with the same `-E` flags on the command
    line (4,473 at 492e187), and `git status --porcelain` prints nothing.
  - `cargo mutants --workspace --list -f 'crates/xdk/src/webhooks/**'` lists 151 at 492e187, or the base's count, which
    the PR body records.
  - AE3's compile-line check, against the committed table.
  - AE2's run, one named mutant with KTD16's fillers: the baseline passes in the copy over all three packages with the
    full test count, which proves KTD9 for every crate's tests, the test timeout comes out at five times the baseline's
    test time, `outcomes.json` holds the baseline and three mutants, and `git status --porcelain` stays empty. A plain
    run of the one mutant writes `/tmp/xurl-rs-mutants/mutants.out`, and its wall time, from a fresh clone to the
    outcome, goes in the PR body as the first measure of what a run costs to start.
  - The same filters through KTD16's step-5 command, which M1 writes: with a 30-minute bound it writes `pid`, `commit`,
    `cargo-mutants-version`, and an `exit-code` of 0 or 2; a second start while it runs writes 75 and starts nothing;
    and with a 60-second bound it writes 124, after which step 8's scan, run until it lists nothing, leaves no process
    and no `<run>/tmp/cargo-mutants-*` directory. The step-10 watcher started beside the 30-minute run exits 0 when
    `exit-code` appears, and its exit test passes against a finished, a quiet, and a busy directory.
  - Step 11's seeding, from the 30-minute run's lists into a new run directory: `--list --iterate` prints the batch's
    count less the seeded names.
  - The commands of steps 5, 8, 10, and 11 are quoted in the PR body, the place the run procedure's commands are read
    from.
  - `nextest_config_guard` and `release_profile_guard` pass.
- **Verification:** the scenarios, quoted in the PR body. No golden fixture or test moves. The table above parses in
  cargo-mutants 27.1.0: given as `--config` to `--list` at 553f06b (whose `crates/`, `Cargo.toml`, and `.cargo/` equal
  492e187's), it lists 4,473 mutants, 151 with `-f 'crates/xdk/src/webhooks/**'`, and creates no output directory.

### M2. The pilot run

- **Goal:** the first matrix, on `crates/xdk/src/webhooks/`, and the costs every later batch is sized by.
- **Requirements:** R3, R6. KTD4, KTD16, KTD24.
- **Dependencies:** #645 to #647 merged; R's lever 8 and merged test layout merged; M1 merged.
- **Files:** none in the repo. Output goes in `~/.cache/xurl-rs-mutants/webhooks-<sha>-<stamp>/`.
- **Approach:**
  1. Record the base commit and `--list -f 'crates/xdk/src/webhooks/**'`'s count.
  2. Run under KTD16 at `-j2`, sized as one batch (about two hours by KTD23's estimate, so a 3-hour bound, past a Claude
     Code background task's 2 hours, which is why step 5 detaches it and step 10 watches it).
  3. Take KTD24's measurements: the fail-fast sample, the `-j1` reruns of timeouts, a build directory's peak size, and
     load and memory. The `-j1` rerun of list-4 mutants waits for M3's script and is M5's first step.
  4. Report the results to the coordinating session: the outcome counts, per-mutant time beside the run's load samples,
     the `-j` and disk numbers, and what the logs' result lines look like.
- **Verification:** `<run>/exit-code` is 0, 2, or 3, or the pilot stopped early and finished through KTD16's step 11,
  and the two run directories are read together. Its `outcomes.json` has a baseline that passed. Step 8's scan prints
  nothing, and no build directory is left.

### M3. The log-to-matrix script

- **Goal:** `scripts/mutants-matrix.py`, written from M2's logs, producing the matrix and the four lists.
- **Requirements:** R5. KTD3, KTD18, KTD19.
- **Dependencies:** M2's output.
- **Files:** create `scripts/mutants-matrix.py`, with a usage block naming its invocation, its input, its output files,
  and its exit codes as KTD18 gives them: 0 when every file is written, 1 when a self-check fails (no list written, one
  `self-check <name>: ...` line per failure), and 2 for a wrong argument or input, named with its path.
- **Test scenarios:**
  - On M2's output, every self-check in KTD18 passes (AE4).
  - Ten mutants chosen across the five files and the outcomes are checked by hand: the killing tests the matrix lists
    equal the failing tests in each log.
  - A copy of M2's output with one test removed from a caught mutant's log fails the "at least one killing test" or
    "test count" check, naming that mutant.
  - A run of a file at an older commit, where that file differs from the newest commit given, is refused, exit 1, with a
    `file-content` line naming the file; with a run of that file at the newest commit beside it, the file's mutants are
    read from the newer run and the check passes. Copies of M2's output with their `commit` files edited serve, a commit
    before #647 being one where the `webhooks` files differ.
  - Runs at commits that no ancestry joins (copies of M2's output with their `commit` files edited) fail `file-content`
    on every file, with no newest commit. With `--tip` naming the commit of one of them they are read together and the
    check passes, and a run at the tip supersedes every other run's records of a file both mutated. `--tip` naming a
    commit no run is at, or a name that is no commit, exits 2 naming it. Over runs in one
    ancestry chain, a call with `--tip` naming their newest commit writes the same files as a call without it.
  - A `<run>` with no `out/mutants.out/outcomes.json` exits 2 naming that path, and `--out` holds no list afterwards.
  - A copy of M2's output with one mutant's entry removed from `outcomes.json`, as an interrupt leaves it, is read with
    that mutant's log skipped and every self-check passing.
  - With a keep list that marks a test `no-credit`, a mutant only that test catches leaves list 4 and shows in list 1's
    guard-only part, and a test whose only catches are shared with that test is not called redundant on its strength.
  - An accepted-list entry shows apart from list 1 while its mutant is missed, and is reported as stale once it matches
    no missed mutant.
  - A copy of M2's output whose baseline log lists `xdk-rs`'s tests alone, as a run without its fillers leaves it, fails
    `test-count`.
  - A filler mutant that ends missed, and one that ends timed out (both edited into a copy of M2's output), fail no
    self-check and appear in no list.
  - A `<run>/commit` holding a short, unknown, or symbolic name exits 2 naming the file, and two copies of M2's output
    at one commit that hold the same mutant exit 2 naming both.
  - Beside a run at a newer commit whose baseline lacks one of the two tests that catch a mutant, that test is in no
    list and no killer set, the other is the mutant's sole catcher, and `stale.txt` names the first as `departed`. A
    newer baseline lacking every test that catches a mutant fails `caught-without-killer`, and one lacking a package
    fails `baseline-partial` alone.
  - A file an older run mutated and the newest commit lacks fails `file-content`, naming that run, and the call passes
    once it is left out with a run at the newest commit given instead.
- **Verification:** the four lists for `webhooks` go in the PR body as counts, with list 1 in full.

### M4. The skill decision

- **Goal:** decide whether a project-local skill should hold the deletion workflow.
- **Requirements:** R7. KTD5.
- **Dependencies:** M2 and M3.
- **Approach:** the pilot's slot reports which steps took judgment that would repeat across the areas: choosing
  deletions from the lists and classes, the rerun and the reading of a newly missed mutant, keeping contract tests out,
  and the guardrails, and recommends yes or no. The coordinating session takes it to Brett. A skill, if wanted, is its
  own task with its own brief, written from those steps. KTD16's commands live in the project skill
  `.claude/skills/run-mutants/`, as scripts, and `.cargo/mutants.toml`'s comments name traps, not steps.
- **Verification:** the decision is recorded in this plan's Review log.

### M5. `webhooks` gap PR

- **Goal:** every missed `webhooks` mutant is caught by a test at the public boundary, or excluded with its reason.
- **Requirements:** R9. KTD17, KTD22.
- **Dependencies:** M3.
- **Approach:**
  1. Rerun each list-4 mutant once at `-j1` under KTD16 (KTD24's spurious-catch check: always for `webhooks`, and for a
     later area only if the pilot found a flake), add to list 1 each one that ends missed, then run KTD17's doctest
     check on list 1.
  2. For each remaining missed mutant, read the function and decide:
     - **a test:** it asserts the behavior the mutant breaks, through `xdk`'s public API (`crates/xdk/tests`, or a unit
       test of a `pub` item where the integration path can't reach it). For a behavior only `xr` shows, the test goes
       through `xr`.
     - **an `exclude_re` entry:** the mutant changes nothing a caller can observe, such as a capacity hint or a check
       the next line repeats, or every difference it makes needs timing or a socket state no deterministic test can set
       up (KTD22).
     - **a `fix` PR:** the mutant shows the code is wrong.
  3. Each new test is seen failing on its mutant's diff (AE6): apply the diff in a scratch clone with `patch -p0`
     (KTD17), run the test, and quote the failure.
  4. Rerun the list-1 mutants on the branch by name, with `-f` for their files, under KTD20's two checks: the rerun's
     `outcomes.json` names every expected mutant, and only the named ones are judged. Each ends caught, excluded, or,
     for a struct-field mutant, in the accepted list (KTD22).
- **Verification:** the rerun's summary line, the quoted failures, and the test count before and after
  (`cargo nextest list --workspace`), in the PR body.

### M6. `store` and `auth`: run and gap PR

- **Requirements:** R4, R8, R9. KTD6, KTD16, KTD23.
- **Dependencies:** F's fix PRs for `auth` and `store` (F's U5, Phase 3, step 13) merged, H2/H4's (#651) included, which
  was on `dev` before both batches; #645 and #646 merged; the Phase 4 sweep landed in `crates/xdk/src/store/` and
  `crates/xdk/src/auth/`; M3.
- **Approach:** run under KTD16, with `-f 'crates/xdk/src/store/**' -f 'crates/xdk/src/auth/**'`, in one or two batches,
  then the gap PR as M5 does.
- **Verification:** as M2 and M5.

### M7. The rest of `xdk`: run and gap PR

- **Requirements:** R4, R8, R9. KTD6, KTD16, KTD23.
- **Dependencies:** #648 merged (`api/media.rs`); R's `response/types.rs` split merged (R's U8, Phase 2, step 4); the
  sweep landed in the area's files; M3.
- **Approach:** run under KTD16 with
  `-f 'crates/xdk/src/**' -e 'crates/xdk/src/store/**' -e 'crates/xdk/src/auth/**' -e 'crates/xdk/src/webhooks/**'`, in
  two or three batches, then the gap PR as M5 does. The gap PR also carries the property test for
  `crates/xdk/src/api/url_authority.rs`, which has none. `split_special_url` is the WHATWG authority split that keeps a
  URL's userinfo out of `value` and the dry-run `url` fields, so a failure here leaks a credential. With proptest,
  already a dev-dependency of both crates:
  - for any input, `head + authority + tail` equals the input after the split's preprocessing: C0 control and space
    trimmed from both ends, every tab and newline removed, and, for a special scheme, `\` read as `/` where the split
    reads it so;
  - for a special scheme, no `@` from a userinfo ends up in `head` or `tail`, so a caller that drops the userinfo from
    `authority` drops every part it could be.

  The test is seen failing on a mutant of `split_special_url` before it's pushed.
- **Verification:** as M2 and M5.

### M8. The CLI: run and gap PR

- **Requirements:** R4, R8, R9. KTD6, KTD16, KTD23.
- **Dependencies:** R's source splits merged (R's U5 to U7, Phase 2, steps 1 to 3, and the `hints.rs` test move, R's
  U9); the sweep landed in `crates/xurl-cli/src/`; M3; #709 merged, so the run's commit holds the `--host` option of
  `broadcasts mutes` and the `invalid-host-id` rule.
- **Approach:** run under KTD16 over `crates/xurl-cli/src/**` as batches on one commit, split by file: each batch names
  its files with `-f`, is sized to KTD16's 6 hours, and takes `--filler crates/xdk/src/testing/webhooks.rs` and
  `--filler crates/xdk-consumer-check/src/main.rs` in place of the default fillers. `--shard k/n` would put a filler in
  one shard only (KTD16), and `seed.sh` can't resume a shard. The gap PR follows, as M5 does, with tests through `xr`
  (the spawned binary or the in-process run).
- **Verification:** as M2 and M5. Every batch's `out` directory has the same commit, and the batches' `--list` outputs,
  fillers aside, share no mutant and together hold every mutant of the area's `--list`.

### M9. Cut PRs, one per area

- **Goal:** delete every test the matrix shows to be redundant or inert, without losing a caught mutant.
- **Requirements:** R4, R10, R11. KTD7, KTD19 to KTD21.
- **Dependencies (the gate, KTD21):** `xdk`'s cut PRs after M7's run, and the CLI's after M8's. The CLI's cut PR lands
  before R's `cli_tests.rs` split.
- **Order and PRs (xurl-rs-prime):** M8's run comes before the `store` and `auth` whole-area rerun and the `xdk` cut
  PRs, which follow it. Batches run one at a time, and the CLI's cut PR waits for M8's run. The `xdk` cuts buy M8 little
  time. In the four webhook test files, deleting every redundant or inert test but the wire-format tests and guards
  removes 1.5 of the 623 test-seconds summed over a baseline. For the rest of `xdk`, a matrix without wire-format seeds
  or `store` and `auth` data lists 486 more tests as redundant, 58 test-seconds, which overcounts. The `webhooks` cuts
  go in the rest-of-`xdk` cut PR, so `webhooks` has no cut PR of its own: Brett's exception (relayed by xurl-rs-prime)
  to KTD6 and R10, which give each area a cut PR.
- **Approach:**
  1. Refresh the matrix for every file changed since its run (KTD20).
  2. Run the script with the keep list. Take list 3 and the deletable part of list 2 as candidates, grouped by home area
     (KTD19), and add discovery classes 1 and 2 by reading: a hand-written test a walk covers, and the same contract at
     several layers. For `webhooks` and the rest of `xdk`, every candidate is deleted unless it is a golden fixture
     test, a wire-format test, or a source-reading guard (R11), so a test that pins a value no kept test checks, or that
     guards something no mutant models, goes too (Brett, relayed by xurl-rs-prime). Brett chose that rule knowing it
     deletes the only tests of the secrets' redaction and several security and auth refusals. In the other areas, read
     each candidate against its covering tests: a test that pins a value no kept test checks, or that guards something
     no mutant models, joins the keep list.
  3. Fill each candidate's retirement card:
     - `detects`: the mutants it catches (count and names) or "none";
     - `stronger_proof`: the kept tests that catch each of them, or, for an inert test, why it catches nothing (it never
       reaches the mutated code, or it asserts nothing about what it runs);
     - `history`: `git log --follow --format='%h %s' -- <file>` for its file, and why it was written;
     - `validation`: the rerun's summary and the suite's summary line.
  4. Delete the tests, and any helper only they used in test code (`crates/*/tests/` or a `#[cfg(test)]` module), in one
     commit per test file. An item of `crates/xdk/src/testing/` stays even when only deleted tests used it:
     `xdk::testing` is a published module behind the `testing` feature (AGENTS.md § "Where a change goes", rule 3), so
     removing one changes the library's public surface, which this plan leaves alone (§ "System-Wide Impact"), and would
     move that file's mutant names under the rerun.
  5. Run KTD20's rerun on the branch. Its `outcomes.json` names every expected mutant, and every named mutant ends
     caught, or timed out for one of the area's timeouts (AE5). On a miss, restore a test that caught it, rerun, and
     record it on the card.
- **Verification:** the cards, the rerun's summary and its name check, the test count before and after,
  `cargo nextest run --workspace` and `cargo test --doc --workspace` green, and no golden fixture, wire-format test, or
  source-reading guard touched.

---

## Verification Contract

| Gate                  | Command                                                                                                         | Applies to                |
| --------------------- | --------------------------------------------------------------------------------------------------------------- | ------------------------- |
| Mutant list           | `cargo mutants --workspace --list` (with `-f` per area), counted, and `git status --porcelain` empty afterwards | M1, every run             |
| Profile               | `cargo build -p anstyle-parse --profile mutants -v`, read for `-C opt-level=3` and `-C strip=debuginfo`         | M1                        |
| Baseline in the copy  | AE2's run, with its fillers                                                                                     | M1                        |
| Run procedure         | KTD16's steps, each logged with its result                                                                      | M2, M6 to M8, every rerun |
| Script self-checks    | `scripts/mutants-matrix.py` over the run's `out` directories exits 0                                            | M3 onwards                |
| Doctests              | KTD17's check on every list-1 mutant                                                                            | M5 to M8                  |
| Red first             | each gap test seen failing on its mutant's diff, the failure quoted                                             | M5 to M8                  |
| No caught mutant lost | KTD20's rerun ends with every rerun mutant caught, and each rerun timeout caught or timed out                   | M9                        |
| Tests                 | `cargo nextest run --workspace`, read from its summary line, and `cargo test --doc --workspace`                 | M1, M3, M5 to M9          |
| Lint and format       | `cargo clippy -- -D warnings`, `cargo fmt --check`                                                              | M5 to M9                  |
| Local CI mirror       | `scripts/hooks/pre-push`                                                                                        | before each push          |
| Test count            | `cargo nextest list --workspace`, before and after                                                              | M5 to M9                  |

No run sends a request to X. Every run happens on the Linux server, never in CI.

---

## Definition of Done

- `.cargo/mutants.toml` and `[profile.mutants]` are on `dev`, and AE1 to AE3 hold on a fresh clone.
- Every area has run, and its `out` directories are kept until its cut PR merges.
- `scripts/mutants-matrix.py` is on `dev`, and its self-checks pass on every run.
- M4's decision is recorded.
- Each area's gap PR has merged. Every missed mutant is caught by a test seen failing on it, caught by a doctest,
  excluded with its reason, or fixed in a `fix` PR.
- The `url_authority.rs` property test is on `dev`.
- Each area's cut PR has merged with complete retirement cards and a rerun that lost no caught mutant, before R's
  `cli_tests.rs` split.
- No golden fixture, wire-format test, or source-reading guard was cut.
- The test count before M5 and after M9 is recorded, with the number of tests each PR removed and added.
- Every run directory's `tmp` is gone, every `out` directory has been trashed once no open PR needs it, and no process
  of any run is left.

---

## Engineering Review

`/plan-eng-review`, one round, run unattended at ae60d46 (the plan's `src` equals 492e187's): no question went to
anyone, and each choice below is the review's recommended option, recorded in the section it changes. Evidence is of
three kinds and labeled as such: a static read of this clone, `cargo mutants --list` probes with cargo-mutants 27.1.0
(nothing built, `git status --porcelain` empty afterwards), and cargo-mutants' `src/` at tag `v27.1.0` read from GitHub.

**Scope.** Scope accepted as-is. The work spans more than eight files across its PRs, so the structure question ran: the
original arrangement, one PR per unit and per area, is kept, since a smaller one would merge PRs the area gates keep
apart. No feature is cut or deferred.

**Findings.**

| ID  | Severity | Section                                              | Finding                                                                                                                                                                                                       | Disposition                                                                                                                                                                           |
| --- | -------- | ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| E1  | P1       | KTD10, KTD20, KTD22, AE2, M5                         | `-F` and `-E` never reach a struct-field mutant (`src/visit.rs:747`), so a by-name rerun pulls extra mutants and fails on any that were missed, `exclude_re` can't drop one, and AE2 would test two mutants   | Fixed: KTD10 records the gap and its probe; KTD20 and M5 rerun with `-f` per file and judge only the named set; KTD22 adds the accepted list; AE2 uses `signing.rs`, which holds none |
| E2  | P1       | KTD20, M9                                            | A `-F` that matches nothing exits 0 having tested nothing, so a rerun whose names drifted passes silently                                                                                                     | Fixed: the rerun's `outcomes.json` must hold every expected name before it counts                                                                                                     |
| E3  | P1       | KTD19, KTD18, M3                                     | A source-reading guard fails on a mutant's text: `dispatch_guard.rs` reads `commands/*.rs`. Kept with credit, it would let the cover cut the behavioral test of the same code, and the rerun would still pass | Fixed: such tests are kept `no-credit`; mutants only they catch are listed as gap candidates; two M3 scenarios cover it                                                               |
| E4  | P2       | KTD17                                                | Four doctests run; the others are `no_run`, `compile_fail`, or `text` and can't catch a viable mutant, so a per-file check over "about 25" spends runs on nothing                                             | Fixed: the check covers running doctests only, recounted at each run                                                                                                                  |
| E5  | P2       | Sources, Assumptions, Risks & Dependencies, M6 to M8 | Plans R and F are on `dev`, and R's layout has two binaries per crate (`all`, `isolated`)                                                                                                                     | Fixed: citations name R's U1, U2, U5 to U10 and F's U5; the assumption names both binaries                                                                                            |
| E6  | P3       | Problem Frame                                        | "142 test files ... assert `next_step`" and "107 tests" don't re-derive: 27 files and 90 functions in `crates/*/tests/*.rs` outside the walks and guards                                                      | Fixed, with the counting command                                                                                                                                                      |
| E7  | P3       | KTD24                                                | `out` directories stay until their cut PRs merge, and their size is never measured                                                                                                                            | Fixed: the pilot measures it                                                                                                                                                          |
| E8  | P3       | KTD14                                                | Plain runs share `/tmp/xurl-rs-mutants`, and a third plain run deletes the first's output                                                                                                                     | Fixed: KTD14 says so and why no run of the plan is affected                                                                                                                           |
| E9  | P3       | KTD10                                                | "`--list` builds nothing (23 s, 83 MB)": a warm `gtime cargo mutants --workspace --list` took 0.72 s and 25 MB here, so 23 s is likely a cold figure                                                          | Left as written; the figure gates nothing                                                                                                                                             |

**Architecture.** No new module, service, or public surface: the plan adds two config tables and a leaf script nothing
calls, so the design-twice check doesn't apply. Boundaries hold: nothing changes either crate's surface, CI, or a golden
fixture. E3 is the one coupling defect: the keep list mixed tests kept for reasons mutants can't model with tests whose
catches prove behavior.

**Code quality.** E1, E2, and E8 are defects in how the plan drives cargo-mutants, all from behavior its book doesn't
state. The script stays one file with one job, and the new lists are inputs it already had the shape for.

**Tests.** The plan's own proof is the self-checks, the hand check of ten logs, the rerun, and red-first gap tests.
Coverage of the plan's paths:

```text
CODE PATHS                                              STATUS
.cargo/mutants.toml + [profile.mutants] (M1)
  ├── list count equals the -E count                    [★★★ TESTED] M1 scenario 1, AE1
  ├── profile keeps dependency opt-levels               [★★★ TESTED] AE3
  └── baseline passes in the copy (copy_vcs)            [★★★ TESTED] AE2, one mutant
run procedure (KTD16)
  ├── exit 0/2/3 results, 4 stop, 1/70 stop             [★★ TESTED] M2 verification
  └── cleanup after a hard kill                         [★★ TESTED] M2 verification
scripts/mutants-matrix.py (M3)
  ├── log parse → killing tests                         [★★★ TESTED] self-checks + 10 by hand
  ├── a dropped kill or a short log                     [★★★ TESTED] corrupted copy scenario
  ├── mixed commits refused                             [★★★ TESTED] M3 scenario
  ├── no-credit keep entries (E3)                       [★★★ TESTED] M3 scenario
  └── accepted list, stale entry (E1)                   [★★★ TESTED] M3 scenario
gap PR (M5 to M8)
  ├── gap test red on its mutant                        [★★★ TESTED] AE6
  ├── doctest catch                                     [★★ TESTED] KTD17 check
  └── rerun: every named mutant caught                  [★★★ TESTED] M5 step 4 + name check (E2)
cut PR (M9)
  ├── rerun of mutants a deleted test caught            [★★★ TESTED] AE5 + name check (E2)
  └── a guard's textual catch hiding a lost test        [★★★ TESTED] no-credit (E3)

COVERAGE: 14/14 paths with a ★★ or ★★★ check after the fixes; 2 were gaps before (E2, E3)
```

The script keeps KTD18's decision to have no test file: its proof is its self-checks over real output and the rerun
downstream, and the two new scenarios run against a copy of M2's output like the existing ones. No test is made obsolete
by this plan's own changes; the cuts are M9's.

**Performance.** One finding, E7. The cost model (46 s per viable mutant, 56.9 h serial) is an estimate the pilot
replaces. A by-name rerun without `-f` would add every struct-field mutant in the workspace, 124 × about 46 s, about 1.6
h; E1's per-file `-f` keeps that to the named files'.

**Failure modes.**

| Path          | Realistic failure                                                   | Covered by                              | Seen or silent                                    |
| ------------- | ------------------------------------------------------------------- | --------------------------------------- | ------------------------------------------------- |
| Rerun by name | Names drift and `-F` tests nothing                                  | E2's name check                         | loud after the fix; silent before                 |
| Set cover     | A guard's text catch covers a mutant, so the behavioral test is cut | E3's `no-credit`                        | loud after the fix (gap candidate); silent before |
| Rerun by name | A struct-field mutant rides along and was missed in the matrix      | E1: judged against its recorded outcome | loud                                              |
| Plain run     | A third plain run deletes the first's output                        | KTD14; no plan run is plain             | loud (missing directory)                          |
| Run           | Disk fills mid-run                                                  | KTD16's watcher and floor               | loud                                              |
| Matrix        | A flaky sole catcher hides a gap                                    | KTD24's `-j1` rerun                     | loud                                              |

Two critical gaps flagged (E2, E3), both closed in the plan.

**What already exists.** cargo-mutants' own outcome files are the script's cross-check, nextest's per-test process
isolation is what makes KTD20's partial rerun sound, and the walks (`dry_run_guard`, `credential_step_walk`,
`rerun_walk`, `validation_value_guard`, `post_id_guard`, `help_claims_guard`) are what discovery class 1 reads against.
The gstack `test-audit` retirement card is the card M9 fills. Nothing here is rebuilt.

**Not in scope.** Reporting the struct-field filter gap to cargo-mutants upstream: it is outward-facing, and the
workaround needs no upstream change. The `#[mutants::skip]` attribute, which would reach struct-field mutants: KTD22
keeps it Brett's call. A test file for the script: KTD18 decides against one.

**Parallelization.** Sequential implementation, no parallelization opportunity: every run needs the idle machine (KTD16
step 2), and each later unit reads the one before it. Gap and cut PRs are written while no run holds the machine.

**Reality rows.**

- REALITY: premise-table pass 31 claims checked, 3 corrected, unverified=2 (the list cost in KTD10 and the per-mutant
  estimate in KTD23) docs/plans/2026-11-27-0033-test-mutation-testing-and-test-cuts-plan.md:72
- REALITY: already-done pass `origin/dev` is three docs-only commits past ae60d46, and #645 to #648 are open
  docs/plans/2026-11-27-0033-test-mutation-testing-and-test-cuts-plan.md:557
- REALITY: surface-check finding every flag and key exists in `cargo mutants --help` and `--emit-schema=config`, and
  `-F`/`-E` skip struct-field mutants docs/plans/2026-11-27-0033-test-mutation-testing-and-test-cuts-plan.md:249
- REALITY: binding-decisions pass KTD1 to KTD8, KTD9, KTD10, KTD21, and KTD22 stand unedited
  docs/plans/2026-11-27-0033-test-mutation-testing-and-test-cuts-plan.md:186
- REALITY: numbers finding the mutant counts re-derive exactly, and the Problem Frame's file and test counts are
  corrected docs/plans/2026-11-27-0033-test-mutation-testing-and-test-cuts-plan.md:481
- REALITY: deferred-asks pass no linked issue docs/plans/2026-11-27-0033-test-mutation-testing-and-test-cuts-plan.md:156
- REALITY: pr-count pass one PR per unit and area as Sequencing states, and this review adds none
  docs/plans/2026-11-27-0033-test-mutation-testing-and-test-cuts-plan.md:583

**Outside voice.** Not run: the run's instructions forbid agents and subagents, and the Codex CLI and the native
fallback are both. No outside findings.

**Decisions for Brett.** KTD21 stays pending as written. This review's view, not a decision: C holds, because KTD19's
crate-by-crate cover, with E3's `no-credit` rule, makes an `xdk` test's cut depend only on `xdk`'s tests and mutants.

---

## Developer Experience Review

`/plan-devex-review`, one round, run unattended at 553f06b, whose `crates/`, `Cargo.toml`, and `.cargo/` equal
492e187's. No question went to anyone: each choice below is the review's recommended option, recorded in the section it
changes. Evidence is of five kinds, labeled as such: a static read of this clone; cargo-mutants' `src/` at tag `v27.1.0`
read from GitHub (`exit_code.rs`, `interrupt.rs`, `output.rs`, `process.rs`, `timeouts.rs`, `copy_tree.rs`,
`manifest.rs`, `mutant.rs`, `main.rs`); `cargo mutants --list` probes with cargo-mutants 27.1.0, with `-E`, `-f`, `-F`,
`--config`, `--iterate`, `--output`, and `--diff`, which build nothing and left `git status --porcelain` empty;
`bash -n` over KTD16's commands, `git apply --check` and `patch --dry-run` over one mutant's diff, and the step-10
watcher's exit test run against three scratch directories under `/tmp`; and the solutions corpus. Nothing was built, no
test suite ran, no web research ran, and no outside voice ran (`codex_reviews` is disabled, and the run allowed no
agent).

### Persona and starting choices

```text
TARGET DEVELOPER PERSONA
========================
Who:       a developer, or an unattended agent in a slot, who runs the committed .cargo/mutants.toml and the
           mutants profile, follows KTD16, and runs scripts/mutants-matrix.py on a run's output
Context:   overnight batches on the 16-CPU server, started from a Claude Code session nobody watches
Tolerance: an agent reads exit codes and files literally, can't ask, and retries what it is told to retry
Expects:   one command per step, an exit code that says what happened, and a next step for every code
```

- **Product type:** a CLI tool's configuration plus a developer script: cargo-mutants driven by a committed config, a
  run procedure, and a Python script over its output.
- **Mode:** DX POLISH. The plan's scope stands; every touchpoint inside it is made exact.
- **Clock and target:** from a fresh clone at M1's merge, with cargo-mutants 27.1.0 installed, to AE2's one-mutant
  outcome read from `outcomes.json`. About 10 minutes, estimated and not measured: a cold build of every test target in
  the copy, the baseline suite (about 40 s), and one mutant (about 46 s, KTD23). The target is that trajectory, since
  the cold build bounds it, and M1's PR body records the measured time.
- **Useful result:** the pilot's four lists (M3), the plan's own vehicle, kept as written.

### Developer perspective

I clone the repo and run AE2. I copy a mutant name from `--list` into `-F`, the run says nothing is wrong, and exits 0.
I find out from an empty `outcomes.json`, if I look, that the name held `("")` and matched nothing. For the pilot, I
paste step 5's command into a background task. Two hours in, the harness stops my task: my shell is gone, I have no exit
code, and `pgrep` shows cargo still building in a directory I didn't make. When the disk watcher fires on another night,
cargo-mutants exits 1, and step 7 tells me 1 is a usage error, so I stop and report a usage error. When the bound fires,
I read 124, a code step 7 doesn't list. After a `-k` kill, step 8 says no process may be left, but not how to find one,
and the kill reached cargo-mutants alone. I have finished 90 of 151 mutants and nothing says whether those results
stand, so I run the whole batch again. When I check a missed mutant against a doctest, `git apply` refuses the diff.
When I run the script over the CLI's shards, I don't know where its lists go, and "non-zero" tells me nothing about
whether to rerun it or stop.

That was the plan before this review. Each of those moments now has a named step: the escape and the one-mutant
`outcomes.json` check, the detached launch with `exit-code`, the exit-code list, the leftover scan, the seeded resume,
`patch -p0`, and the script's `--out` and three exit codes.

### Competitive DX benchmark

Research ran on in-distribution knowledge and this clone only; no peer was timed, so times compare only within this
plan.

| Tool                         | Start to result                                    | Time and evidence      | DX choice                                                                       | Source    |
| ---------------------------- | -------------------------------------------------- | ---------------------- | ------------------------------------------------------------------------------- | --------- |
| cargo-mutants, plain         | `cargo install`, then `cargo mutants` in a package | unknown                | defaults to the package's tests, fail-fast, `mutants.out` in the tree           | its book  |
| This plan, before the review | fresh clone to AE2's outcome                       | about 10 min, estimate | config closes five traps; an unescaped `-F` could end at exit 0, nothing tested | this plan |
| This plan, after the review  | the same                                           | about 10 min, estimate | the same config; every exit and stall has a next step                           | this plan |

### Developer journey map

| Stage       | The persona does                                    | Friction found                                                       | Status |
| ----------- | --------------------------------------------------- | -------------------------------------------------------------------- | ------ |
| Discover    | reads this plan, KTD16, and the config's comments   | the procedure lives only here (M4 decides where it goes)             | noted  |
| Install     | has cargo-mutants 27.1.0 and `uv`                   | no version check, no install line                                    | fixed  |
| Hello world | AE2's one-mutant run                                | unescaped `-F` exits 0 having tested nothing                         | fixed  |
| Real usage  | an overnight batch under KTD16                      | no `<run>/tmp`, a 2-hour harness stop, no resume                     | fixed  |
| Debug       | reads the exit code, a stall, leftovers, the script | exit 1 ambiguous, 124 and 137 unlisted, no leftover scan, no `--out` | fixed  |
| Upgrade     | a later cargo-mutants                               | behaviors the plan rests on are 27.1.0's                             | fixed  |

### First-time confusion report

```text
Persona: an agent in a slot, running the pilot (M2) from this plan
T+0:00  Runs KTD16 step 5 as written. `TMPDIR=<run>/tmp` names a directory nobody made.   [fixed: step 1's mkdir]
T+0:10  The run is a background Bash task with a 3-hour bound.                           [fixed: step 5 detaches]
T+2:00  The harness stops the task; its processes run on, and the exit code is lost.     [fixed: <run>/exit-code]
T+3:00  The bound fires: exit 124, not in step 7's list.                                  [fixed: step 7]
T+3:05  -k kills cargo-mutants; cargo, nextest, and tests run on in their own groups.     [fixed: step 8's scan]
T+3:10  90 of 151 done. Rerun all 151, or --iterate on the same --output?                 [fixed: step 11]
T+3:15  The matrix script over two run directories: where do the lists go?                [fixed: KTD18's --out]
```

### Passes

1. **Getting started, 5 to 7.** AE2 could pass with nothing tested (below), `<run>/tmp` was never made, and the version
   went unchecked. Fixed in AE2, KTD16 step 1, and Assumptions. A 10 would be a measured start time; M1 records it.
2. **The config and the script's interface, 6 to 8.** The committed table parses in 27.1.0 and gives the plan's counts
   (M1's verification). The script had no output location for several runs, no list formats, and no source for each
   run's commit. Fixed in KTD18: `--out`, tab-separated list lines, `<run>/commit`.
3. **Errors and debugging, 4 to 7.** Traced below. The cap came from AE2's exit 0 with nothing tested. The residual is
   that KTD16's commands have only been checked with `bash -n` until M1 runs them.
4. **Documentation, 6 to 7.** Every step now names its command, and M4 now says where they live after this plan.
5. **Upgrade path, 3 to 7.** Step 1 stops on any version but 27.1.0 and names the install line; pinning it in
   `.github/tool-versions` is not in scope.
6. **Environment and tooling, 5 to 7.** The harness's 2-hour stop, `setsid`, the process groups cargo-mutants makes,
   `patch` over `git apply`, and the idle wait's chain of waits are written into KTD16, KTD17, and Assumptions.
7. **Community, 5 to 5.** Reporting the struct-field filter gap upstream stays the pending call it is (§ "Engineering
   Review"). No finding.
8. **Measurement, 6 to 7.** The pilot already measures cost. M1 now records the start time, and each run's per-mutant
   time is reported beside its load.

```text
ERROR PATH MATRIX (agent-ready-v1)
Path                               | Class      | what | fix  | recovery | code | context | trace | redaction | channel | Cap
AE2 with an unescaped -F name      | usage      | fail | fail | N/A      | fail | N/A     | N/A   | pass      | fail    | CAP4: exit 0, nothing tested
Run interrupted (disk floor, stall) | runtime    | fail | fail | fail     | fail | fail    | N/A   | pass      | pass    | CAP6: exit 1 reads as usage
Run reaches its bound or -k        | runtime    | fail | fail | fail     | fail | N/A     | N/A   | pass      | pass    | CAP6: 124/137 unlisted
Script self-check fails            | validation | pass | fail | fail     | fail | pass    | N/A   | pass      | pass    | CAP6: "non-zero" only
Harness stops the task (unexpected) | crash      | fail | fail | fail     | fail | fail    | fail  | pass      | fail    | CAP6: exit code lost
After: every row passes its applicable items in the plan as written; M1 and M3's scenarios are their first execution.
```

No path handles a secret: a run reads the token store nowhere, and no command here prints one. A verbose mode exists in
each tool (cargo-mutants' `log/` and `debug.log`, the script's one line per failed check).

### Findings

| ID  | Severity | Section                        | Finding                                                                                                                                                 | Disposition                                                                                                                          |
| --- | -------- | ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| X1  | P1       | KTD16 step 5, Assumptions      | A Claude Code background task is stopped at 2 hours, and a stopped task's processes run on, so a 3- or 6-hour run loses its exit code                   | Fixed: `setsid -f` launch, `<run>/exit-code` and `<run>/pid`, the disk watcher inside the detached shell, step 10's re-armed watcher |
| X2  | P1       | KTD16 step 7                   | An interrupted cargo-mutants exits 1 (`interrupted` from `main`), the code step 7 called a usage error; 124, 137, and the lock's code were absent       | Fixed: the exit-code list, the `disk-floor` marker, `flock -E 75`                                                                    |
| X3  | P1       | KTD16 step 8                   | cargo-mutants starts each cargo in its own process group, so `-k`'s KILL leaves cargo, nextest, and tests running, and step 8 named no way to find them | Fixed: a scan by working directory under `<run>/tmp`, and a kill of each group it names                                              |
| X4  | P1       | KTD16 step 11                  | A stopped batch had no path but a full rerun, and `--iterate` on the same `--output` would delete the first attempt's logs on a second resume           | Fixed: a seeded resume into a new run directory, its count checked with `--list --iterate` (151 to 148 with three seeded)            |
| X5  | P1       | AE2, KTD20, M1                 | `-F` reads a regex, so an unescaped name such as one ending `Some("")` matches nothing, and the run exits 0 having tested nothing                       | Fixed: the escape, checked over `signing.rs`'s 19 names; AE2 lists first and reads one mutant from `outcomes.json`                   |
| X6  | P2       | KTD16 steps 1 and 5            | Nothing made `<run>/tmp` or `<run>`, which `TMPDIR`, the log redirect, and `--output`'s parent need                                                     | Fixed: step 1's `mkdir -p`                                                                                                           |
| X7  | P2       | KTD17, KTD24, M5               | `git apply` refuses cargo-mutants' diffs, whose `+++` label is the change's description                                                                 | Fixed: `patch -p0`, shown taking the diff `git apply --check` refused                                                                |
| X8  | P2       | KTD18, M3                      | The script's output location was "the run directory" though most calls read several runs; exit codes were "non-zero"; list formats unstated             | Fixed: `--out`, exit 0, 1, and 2 with check names and the next step for each, tab-separated lists, `<run>/commit`, two M3 scenarios  |
| X9  | P2       | KTD16 steps 2 and 10           | A stalled run was seen only at its bound, and the 12-hour idle wait exceeds one background task's life                                                  | Fixed: the 30-minute quiet rule, its exit test run on three directories, waits of at most 110 minutes                                |
| X10 | P2       | KTD16 step 1, Scope Boundaries | Nothing checked the cargo-mutants version the plan's source reads rest on                                                                               | Fixed: step 1 stops on any other version; the `tool-versions` pin goes under Scope Boundaries                                        |
| X11 | P3       | KTD16 step 2, M2               | The idle check passed at load 49 with no cargo process, so pilot timings can be load-skewed                                                             | Fixed in part: load reported beside each per-mutant time; whether to gate on load is KTD8's, under Decisions for Brett               |
| X12 | P3       | M4                             | KTD16's commands live only in this plan                                                                                                                 | Fixed: M4's report says where they are read from                                                                                     |
| X13 | P3       | KTD16 step 1                   | Ignored files are copied into each build directory too                                                                                                  | Measured: 23 MB in the prime, `target/` skipped; noted in step 1                                                                     |

### Not in scope

- A run wrapper script outside the skill: KTD16 stays a list of steps, and the `run-mutants` skill's scripts hold their
  commands (M4).
- Pinning cargo-mutants in `.github/tool-versions` and `scripts/dev-setup.sh`: one server runs it, and step 1 checks the
  version.
- A test file for the script: KTD18 decides against one; the new scenarios run on copies of M2's output.
- JSON output from the script: its readers are the gap and cut PRs' authors, and its self-check lines carry stable
  names.

### What already exists

`timeout -s INT -k` and the scan by working directory come from the solutions corpus ("A Playwright suite's webServer
outlives a run that timeout kills"), the stop-and-orphan behavior from "Stopping a Claude Code background task leaves
the processes it started running", the poll-as-notification watcher from the global wait rules, `trash` after
`cargo clean` from "trash frees no disk space on the Linux server", and the cadence evidence from "A loaded server fails
dotfiles pre-push several ways". cargo-mutants' own `--iterate`, `previously_caught.txt`, per-mutant outcome writes, and
lock are what the resume rests on.

### Implementation tasks

- [ ] **T1 (P1, human: ~1 h / CC: ~15 min):** M1: run AE2 and the three step-5 scenarios, quoting `exit-code`, the scan,
  and the start time in the PR body. Surfaced by X1 to X6.
- [ ] **T2 (P1, human: ~1 h / CC: ~10 min):** M3: the `--out` interface, exit codes 0, 1, and 2, the check names, and
  the two new scenarios. Surfaced by X8.
- [ ] **T3 (P2, human: ~15 min / CC: ~5 min):** M5 to M8 and KTD24: apply mutant diffs with `patch -p0`. Surfaced by X7.

No `TODOS.md` entry was written, since this run edits only this plan.

## DX Review Scorecard

```text
+====================================================================+
|              DX PLAN REVIEW: SCORECARD                              |
+====================================================================+
| Dimension            | Score  | Prior  | Trend                      |
|----------------------|--------|--------|----------------------------|
| Getting Started      |  7/10  |  5/10  | up                         |
| Config / script      |  8/10  |  6/10  | up                         |
| Error Messages       |  7/10  |  4/10  | up (CAP4 cleared)          |
| Documentation        |  7/10  |  6/10  | up                         |
| Upgrade Path         |  7/10  |  3/10  | up                         |
| Dev Environment      |  7/10  |  5/10  | up                         |
| Community            |  5/10  |  5/10  | flat                       |
| DX Measurement       |  7/10  |  6/10  | up                         |
+--------------------------------------------------------------------+
| TTHW                 | ~10 min, estimated, unmeasured              |
| Competitive Rank     | Needs Work (build-bound, by estimate)       |
| Magical Moment       | designed, via M3's four lists on the pilot  |
| Product Type         | CLI config + developer script               |
| Mode                 | POLISH                                      |
| Overall DX           |  7/10  |  4/10  | up                         |
+====================================================================+
| Zero Friction: covered | Learn by Doing: covered (AE2)              |
| Fight Uncertainty: covered | Opinionated + Escape Hatches: covered  |
| Code in Context: covered | Magical Moments: covered                 |
| Agents Are Users: covered (exit codes, watcher, resume)             |
+====================================================================+
```

"Prior" is this plan before this review. The prior `/plan-devex-review` row in the review log is another plan's, so no
trend across reviews applies. No dimension is below 6 but Community, which no finding touches.

**Unresolved decisions (Brett):** KTD21, unchanged; and whether KTD8's idle rule gates on load, under § "GSTACK REVIEW
REPORT".

---

## Review log

- 2026-11-27: plan written. Pending: KTD21 (Brett); `/plan-eng-review`, `/plan-devex-review`,
  `/compound-engineering:ce-doc-review`.
- 2026-11-27: `/plan-eng-review` round 1 started, on Opus, as its own process from a clone of the commit that adds this
  line.
- 2026-11-27: `/plan-eng-review` round 1 ended (`claude-opus-5-5` only, 971 s): 3 P1, 2 P2, 4 P3 (E1 to E9 in §
  Engineering Review), each folded into the plan but E9, which gates nothing. E1's struct-field gap was confirmed
  against cargo-mutants' `src/visit.rs` and by `--list -E 'delete field'`, E4's doctest count by the fence info strings,
  and E5's unit IDs against plans R and F on `dev`. Pending Brett: KTD21, and whether to report the struct-field filter
  gap to cargo-mutants upstream. Next: `/plan-devex-review`.
- 2026-11-27: `/plan-devex-review` round 1 started, on Opus, as its own process from a clone of the commit that adds
  this line, with the persona of a developer or unattended agent who runs the config, the run procedure, and the script.
- 2026-11-27: `/plan-devex-review` round 1 ended (`claude-opus-5-5` only, 1,295 s): 5 P1, 5 P2, 3 P3 in § Developer
  Experience Review, each folded into the plan; DX 4/10 to 7/10. Its claims were checked against cargo-mutants'
  `v27.1.0` source: an interrupted run exits 1 (`src/interrupt.rs:22`, `src/main.rs:495`), each cargo runs in its own
  process group (`src/process_unix.rs:37`), and `--iterate` reads `previously_caught.txt` (`src/output.rs:272`). The
  2-hour limit is the Bash tool's `run_in_background` cap as its description states it. The review wrote KTD16's launch,
  leftover scan, watcher, and resume as four bash blocks; the coordinating session decided they become prose with the
  key commands inline, and M1 writes the commands, proves them in its scenarios, and quotes them in its PR body, so
  KTD16, M1, M4, and Scope Boundaries say so. KTD8's load gating stays as written (idle means no `cargo`, `rustc`, or
  `cargo-nextest` process, with load recorded), settled by the coordinating session as Brett's guardrail "no runs while
  other slots build". Pending Brett: KTD21. Next: `/compound-engineering:ce-doc-review`.
- 2026-11-27: the struct-field filter gap needs no decision and no report: it is reported upstream as #632, closed
  by #634, and #666, open. KTD10 cites them, states that #634's fix reaches #666's path but no release after v27.1.0
  ships it, and names the check that retires the workaround.
- 2026-11-27: `/compound-engineering:ce-doc-review` round 1 started, `mode:non-interactive`, on Opus, as its own process
  from a clone of the commit that adds this line.
- 2026-11-27: `/compound-engineering:ce-doc-review` round 1 ended (`claude-opus-5-5` only, 664 s; coherence,
  feasibility, scope-guardian, and adversarial lenses run inline): 1 P1, 3 P2, 2 P3, five folded into the plan. P1:
  KTD18's `file-content` check refused the old run beside its own per-file refresh, so every cut after a source change
  failed it; each file now reads from the newest run that mutated it, at the newest commit given, and M3's scenario
  tests both outcomes. P2: a rerun timeout may end timed out as its run recorded it (AE5, KTD20, M9, the Verification
  Contract); a helper in `crates/xdk/src/testing/` stays when its tests go, since `xdk::testing` is published (M9 step
  4); and the `-j1` rerun of list-4 mutants waits for M3's script, as M5's first step (KTD24, M2, M5). P3: the diagram
  hangs M5 off M3. The P3 that inline unit-test cuts make the next cut's refresh rerun a whole file stays as a known
  cost, since narrowing the refresh is a mechanism the plan does not commit to. No KTD1 to KTD8 text changed. Pending
  Brett: KTD21; all three reviews recommend C.
- 2026-12-01: Brett decided KTD21: C, so `xdk`'s cut PRs open once all three `xdk` areas have run and the CLI's once the
  CLI has run. He also chose, in plan F's KD4, that M6 does not wait for the H2/H4 fix. The Authority line, KTD21,
  KTD24, the risk table, M6, M9, and § "GSTACK REVIEW REPORT" carry both.
- 2026-12-01: M1's one-mutant run showed cargo-mutants 27.1.0's baseline testing only the mutated crate
  (sourcefrog/cargo-mutants#662, open), so a `webhooks` mutant got a 60 s test timeout against a 51 s test phase.
  xurl-rs-prime's call: every filtered run takes KTD16's filler mutants, chosen over a committed `minimum_test_timeout`
  with a separate baseline, and over `--baseline=skip`. KTD16, KTD18, KTD20, AE2, M1, M3, the Verification Contract, and
  the risk table carry it. The run with both fillers had a baseline over all three crates (3,078 tests, 45 s) and a 226
  s timeout, and its mutants' test phases took 54 to 67 s. The `--shard` gap for M8 is noted in KTD16 and left to M8.
- 2026-12-01: `/compound-engineering:ce-code-review` round 1 of M1's PR #679 started, on Opus, as its own process from a
  clone of the commit that adds this line.
- 2026-12-01: `/compound-engineering:ce-code-review` round 1 of M1's PR #679 ended on Opus at `151a23b`: ready with
  fixes, no P0 or P1, three P2 and three P3, all six fixed in the commits that add this line or in the PR body's
  scripts. No second round.
- 2026-12-01: M2's pilot at `74e456d` exited 3: of `webhooks`' 164 mutants 68 caught, 14 missed, 21 timed out, and 61
  unviable. Each timeout timed out again at `-j1`. § "Pilot measurements" holds the numbers, and M3's script reads the
  run.
- 2026-12-01: `/compound-engineering:ce-code-review` round 1 of M3's PR #687 started, on Opus, as its own process from a
  clone of the commit that adds this line.
- 2026-12-01: `/compound-engineering:ce-code-review` round 1 of M3's PR #687 ended on Opus at `49d523a`: ready with
  fixes, no P0 or P1, one P2 and two P3. All three are fixed: the script's two in `c7851e4`, the plan's disk figure in
  the commit that adds this line. No second round.
- 2026-12-01: at xurl-rs-prime's ask, #687 also fixes the four residual risks that review named, in `c4eb765`: deleted
  tests leave the matrix (`baseline-partial` guards the rule), two runs at one commit holding the same mutant and a
  `commit` file without a full SHA exit 2, and a `file-content` line says what clears it. No second round.
- 2026-12-01: M4, the skill decision: recommended yes, a project-local skill, as its own task before M6, holding KTD16's
  scripts, the exit codes, and the per-mutant decision rules, pointing here for the reasons. What repeats per area and
  takes judgment is reading a run's timeouts and load, deciding each missed mutant, and the guardrails; KTD16's scripts
  exist only as text in #679's body. The decision is Brett's and open: xurl-rs-prime has recorded the recommendation for
  him, and M6 runs from #679's quoted steps unless his answer comes first.
- 2026-12-01: `/compound-engineering:ce-code-review` round 1 of M5's PR #688 started, on Opus, as its own process from a
  clone of the commit that adds this line.
- 2026-12-01: `/compound-engineering:ce-code-review` round 1 of M5's PR #688 ended on Opus at `115ee59`: ready with
  fixes, no P0, P1, or P2, and two P3, both fixed: the exclusion's reason and KTD22 now cover every difference the
  mutant makes, and KTD22's credit takes the form of the others. xurl-rs-prime asked for the former too, and for a test
  of the stop case if one can be deterministic: a paused-clock probe, run with the mutant and without it, found the two
  alike, so the entry stays (PR body). No second round.
- 2026-12-01: at xurl-rs-prime's ask, #688 also fixes the two risks that review named without raising as findings: R9
  now agrees with KTD22, and the within-cap connection test has wider timing margins. R9's clause and KTD22's sentence
  rest on the call of xurl-rs-prime, the coordinating session that took over from xurl-plan-prime. No second round.
- 2026-12-01: M6's `store` batch at `4f966b3` met four mutants whose tests open the real token store
  (`TokenStore::default()` is `TokenStore::new()`): two of them ran, wrote fixture apps into it, and sent requests to X
  under its credentials before the slot stopped the run. xurl-rs-prime restored the store and added KTD22's safety
  entries and KTD16 step 5's `~/.xurl` canary (`6e28b28`). #690 excludes the four and `with_credentials` (no review: its
  `--list` diff is its check). The resumed batch ended with the canary never tripped: of 397 mutants, 290 caught, 31
  missed, 67 unviable, 9 timed out. The four `from_home` backfill mutants need a unit test under `src`, so slot
  xurl-rs/2 writes them as their own PR, #691.
- 2026-12-01: `/compound-engineering:ce-code-review` round 1 of M6's PR #691 started, on Opus, as its own process, at
  `7395c91`.
- 2026-12-01: `/compound-engineering:ce-code-review` round 1 of M6's PR #691 ended on Opus at `7395c91`: ready to merge,
  no findings at any severity. The reviewer applied the four mutant diffs again and saw the same failures. No second
  round. #691 merged as `fb8b1e0`.
- 2026-12-02: M6's `auth` batch at `34a7e0d` ended with the canary never tripped: of 334 mutants, 219 caught, 23 missed,
  35 unviable, 57 timed out. The gap PR closes 43 of list 1's 57 with 25 tests, excludes 9 with 8 entries, and leaves 4
  to #691 and 1 to #690. Its by-name rerun at `90fdb73` ended with the real store unchanged: the 45 live list-1 names
  are caught, and the 66 timeouts time out again at `-j1`, so `-j2` causes none (KTD24).
- 2026-12-02: `/compound-engineering:ce-code-review` round 1 of M6's PR #695 started, on Opus, as its own process from a
  clone of the commit that adds this line.
- 2026-12-02: `/compound-engineering:ce-code-review` round 1 of M6's PR #695 ended on Opus at `d4610dd`: ready with
  fixes, no P0 or P1, one P2 and seven P3 (one advisory), all fixed in this PR. The P2 was an exclusion a test can
  replace: with no store directory yet, `adopt_directory_layout`'s link and rename both fail, so a test of that call
  catches both `carry_pending` mutants, and their two entries are gone. The two and the four callback mutants whose
  tests the P3 fixes changed ran again by name at `2cccac5` with the real store unchanged: all six are caught. No second
  round.
- 2026-12-02: #696's review found two mutants of `xurl-rs` that send every spawned `xr` test to the real store:
  `delete !` in `run`, which drops a set `XURL_TOKEN_STORE`, and `from_process` replaced by `Default::default()`, which
  leaves `token_store` unset. #695 excludes both as safety entries in `38a0997` (no review: its `--list` diff is its
  check, and the workspace's list goes from 4518 to 4516, the two names).
- 2026-12-02: Brett approved M4's recommendation. The project skill `.claude/skills/run-mutants/` holds KTD16's steps as
  scripts, the reading of step 7's exit codes, the per-mutant decision rules, and the scan for `Default` mutants that
  reach the real store (KTD22), and cites this plan for the reasons. Scope Boundaries, M4, and the DX review's "Not in
  scope" say so.
- 2026-12-02: `/compound-engineering:ce-code-review` round 1 of M4's PR #696 started, on Opus, as its own process from a
  clone of the commit that adds this line.
- 2026-12-02: `/compound-engineering:ce-code-review` round 1 of M4's PR #696 ended on Opus at `4f5f6d4`: ready with
  fixes, 0 P0, 2 P1, 4 P2, each confirmed by its validator. A SIGINT from outside the review stopped it twice after its
  reviewers had returned, and a resume of the same session ran the merge, validation, and report. `a674c28` and
  `3428c42` fix the findings and residual risks in the brief's scope, and add the run-directory guard xurl-rs-prime
  asked for. P1 #2's `.cargo/mutants.toml` entries land in #695.
- 2026-12-02: `/compound-engineering:ce-code-review` round 2 of M4's PR #696 started, on Opus, as its own process from a
  clone of the commit that adds this line, over the two P1 fixes and the run-directory guard, from `4f5f6d4`.
- 2026-12-02: `/compound-engineering:ce-code-review` round 2 of M4's PR #696 ended on Opus at `1b42f80`: ready to merge,
  0 P0, 0 P1, no actionable finding. The validator rejected the one merged finding, the canary's window after a 137
  ending, as older than the diff. It names four residual risks: that window, `watch.sh`'s `died:` line read before the
  canary, `seed.sh` resuming a run whose canary tripped, and the endings after a SIGINT.
- 2026-12-02: `80b136a` fixes the four residual risks of #696's round 2, as xurl-rs-prime directed, each red at
  `1b42f80` and green after. The automated check round 2 names as missing is #700, with its own review round.
- 2026-12-02: `/compound-engineering:ce-code-review` round 1 of M4's PR #700, the bats suite over the run-mutants
  scripts' guards stacked on #696, started, on Opus, as its own process from a clone of the commit that adds this line.
- 2026-12-02: `/compound-engineering:ce-code-review` round 1 of M4's PR #700 ended on Opus at `45eee9e`: ready with
  fixes, 0 P0, 0 P1, 2 P2, 1 P3. `597c1c8` fixes all three: the suite stops unless its stubs load, the pre-push step
  skips off Linux, and Scope Boundaries say what the guard suite runs. No second round.
- 2026-12-02: `/compound-engineering:ce-code-review` round 1 of the stack's second PR (`fix/auth-oauth1-base-string`,
  the OAuth1 base string) started, on Opus, as its own process from a clone of `8fd4436`.
- 2026-12-02: `/compound-engineering:ce-code-review` round 1 of the stack's third PR (`fix/auth-pending-read-io-error`,
  the pending read's error on a non-Unix build) started, on Opus, as its own process from a clone of the branch, as the
  commit that removes the non-Unix existence check had it.
- 2026-12-02: round 1 of the stack's second PR ended, on Opus at `8fd4436`: verdict Ready with fixes, no P0, P1, or P2,
  and two P3. The repeated-key test's query was already in value order, so a sort by encoded name alone passed it; the
  query is now `ids=3&ids=20`, and the test passes on the signer and fails on that sort (`9d5dbf3`). The body's Summary
  said the old signer kept the default port, where it dropped every port; the body is corrected. The review's residual
  risks also went into the body: both Changelog bullets name the encoded-name sort, the xdk-rs one names the six
  `oauth_*` names a query or additional parameter can now repeat, and a query escape that is not valid UTF-8, which the
  signer always decoded lossily, is under Not in scope. No second round.
- 2026-12-02: round 1 of the stack's third PR ended, on Opus: verdict Ready with fixes, no P0, P1, or P2, and one P3. The
  removed check answered every metadata failure with `PENDING_NOT_FOUND` (`Path::exists()` is false for any error), where
  the `NotFound` arm of the read covers a missing file only, so on a non-Unix build another failure now ends as the I/O
  error (exit 5) the Unix build already gives, where it ended as exit 77. The code stays, because the new answer is the
  contract the `read` tests state on Unix. The change is a fix, not a refactor: the commit (`28748fd`) and the PR carry
  the type `fix(auth)` and a Fixed bullet in each Changelog block, a wording change that needed no second round.
- 2026-12-02: `/compound-engineering:ce-code-review` round 1 of the stack's fourth PR (#703,
  `fix/auth-oauth1-form-body-and-signature`, the OAuth1 form body and `oauth_signature`) started, on Opus, as its own
  process from a clone of `2e128eb`, against base `8d074e9`.
- 2026-12-02: round 1 of the stack's fourth PR ended, on Opus at `2e128eb`: verdict Ready with fixes, no P0 or P1, one
  P2 and one P3, fixed in the PR. The P2: every form-body test left `auth_type` empty, so `explicit_scheme`, which
  threads the body on its own, was untested; with its body argument replaced by `None` every test still passed. The
  form-body test now runs under auto-detect and under `--auth oauth1`, and its second case fails on that mutation
  (`87fe4ca`). The reviewer's testing gap, a GET read through `get_auth_header_public`, has a test that fails when the
  accessor's gate is `!options.data.is_empty()`. The P3: the closing sentence of the new KNOWN_DIFFERENCES.md section
  said a request with plain query names signs the same in both, which the section's own `oauth_signature` row and the
  encoding table above it contradict; it now names both exceptions (`5089858`). The reviewer's demoted note on splitting
  the 1,067-line `oauth1_tests.rs` is not taken: the new tests share its `assert_signs`, its constants, and its token
  helper, which a sibling file would need moved to `common`, and no rule limits a test file's length. No second round.
- 2026-12-02: `/cso` over the whole unmerged stack (`dev` to `fix/auth-oauth1-form-body-and-signature`: #697, #698, and
  #703) started, on Opus, as its own process from a clone of the branch with this line, at the coordinating session's
  request: the signer reads the request body and the caller's `Content-Type`, so the review asks whether any header or
  body shape makes it sign something other than what goes out, and whether a secret can reach a log, an error, or the
  base string.
- 2026-12-02: `/cso` over the stack (#697, #698, #703) ended, on Opus at `15e3604`: status partial (a static read;
  nothing ran, and the `xurl-cli` callers were not read), no P0, P1, or P2, and one P3. The P3: `signed_body` read only
  the first of two `Content-Type` headers while `with_headers` sends both, so a form type first and JSON second signed a
  body the server could read as JSON. It now signs only when every `Content-Type` the caller supplied names the form
  type, with a test for each order; the case with the form type first fails on the first-header rule (`08172b1`). No
  secret reaches a log, an error, a tracing event, or the base string, and the pending read change reveals less than
  before. The coordinating session then asked for `oauth1_tests.rs` to be split by unit: the request layer's 23 tests
  moved to `oauth1_request_tests.rs`, the check both halves share to `tests/common/oauth1.rs`, as a pure move with the
  same 3,146 test names (`c25683a`).
- 2026-12-02: the `xurl-cli` callers the `/cso` left unread were read at the coordinating session's request, with no
  second `/cso` round: raw mode's one `RequestOptions`, `Call`, the media upload phases, and streaming all reach the
  signer through `RequestOptions`, and nothing signed is added after the header. The built `xr` against an RFC 5849
  verifier was accepted for a form body under an explicit and a default `Content-Type`, a JSON body under both, and a
  raw `-F` media append. One observation, unchanged: the API client keeps reqwest's default redirect policy, which
  re-sends `Authorization` to the same host for every scheme.
- 2026-12-02: `/compound-engineering:ce-code-review` round 2 of the stack's fourth PR (#703), granted by
  `xurl-rs-prime` for one commit, started, on Opus, as its own process from a clone of the branch with this line, with
  `base:` the commit before it (`de466b0`) and no PR number. The commit (`e65ad20`) has `stream_request` decide
  whether `options.data` goes out with `send_carries_body`, as `send_request` does, so a streamed `GET` carries no body
  and `get_auth_header_public` agrees with both paths; it changes behavior after round 1.
- 2026-12-02: round 2 of the stack's fourth PR ended, on Opus over `e65ad20` (`base:` `de466b0`): verdict Ready to
  merge, one P3, fixed in the PR. The P3: `stream_request`'s rustdoc deferred the body rule to `send_request`, whose
  rustdoc names no methods; it now names POST, PUT, PATCH, and DELETE and says a body under any other method is not
  sent and is left out of an `OAuth1` signature (`fb16a79`). The testing reviewer mutated the rule in a scratch
  clone (the old `!options.data.is_empty()` gate, forced true, forced false, and the attach and sign decisions
  split), and each mutation failed one of the two streamed tests. No round 3.
- 2026-12-06: `/compound-engineering:ce-code-review` round 1 of M7's PR #716 started, on Opus, as its own process from a
  clone of the commit that adds this line.
- 2026-12-06: `/compound-engineering:ce-code-review` round 1 of M7's PR #716 ended, on Opus over `b3927f6`: verdict
  Ready to merge, no P0 or P1, one P3, one testing gap, and three residual risks, each fixed in the PR (`89a3d64`). The
  P3: the comment on the `wait_for_media_processing` entry said `>` replaced by `<` runs past the deadline, which holds
  only for the test's numbers. The gap: `the_upload_preflight_reads_the_credential_the_upload_would_use` asserted only
  `is_err()` for the app-only client, so any refusal passed; it asserts `auth-method-mismatch` and fails for a missing
  file. The risks: the exclusions that rest on the vendored spec each have a test that fails when the spec stops
  satisfying them; a paused-clock test places the media check on its deadline, so the `>=` exclusion is gone and its
  rerun catches the mutant; the log-capture figure is re-measured at `89a3d64`, 58 of 58 runs failing without the
  helper's guard and 0 of 58 with it. No round 2.
- 2026-12-06: `/compound-engineering:ce-code-review` round 1 of M8's PR #722 started, on Opus, as its own process from a
  clone of the commit that adds this line.
- 2026-12-07: `/compound-engineering:ce-code-review` round 1 of M8's PR #722 ended, on Opus over `d143851`
  (`claude-opus-5-5` only, 12 turns): verdict Ready with fixes, no P0 or P1, two P2, two P3, four residual risks, and
  one testing gap, each fixed in the PR (`c812a32`, `1f2becc`, `56c3c2c`) or in its body. The P2s: the
  `panic_hook::report` entry said no test reaches the hook, but `panic_hook_tests` runs it in a child, so the entry is
  gone and both tests assert no backtrace is printed unasked, failing under `!=` for `==` on `"backtrace":"disabled
  backtrace"`; the `message.rs` entry named no function and called the arm an exhaustiveness check, so it ends at `in
  render` and lists the six variants. The P3s: the `windows::` entry covered the whole module and names its five
  functions; the body credited `common::pty` with a `PATH` guard that sits in `terminal_tests`. The risks: the pty
  descriptors close on exec, the isolated test's comments say when they hold, two column pins that matched one mutant
  alone are gone, and the body's case count is 16: 14 in 5 new `rstest` functions and 2 added to an existing one. The
  gap: the staging-removal test no longer panics as root. A finding that predates the PR, `listen_watched`'s unbounded
  announcement read, is a test-helper change for its own PR. No round 2.
- 2026-12-07: `/compound-engineering:ce-code-review` round 1 of M8's PR #726 started, on Opus, as its own process from a
  clone of the commit that adds this line.
- 2026-12-07: `/compound-engineering:ce-code-review` round 1 of M8's PR #726 ended, on Opus over `1058b53`, the branch
  before its rebase onto #722's review fixes (`claude-opus-5-5` only, 41 turns): verdict Ready with fixes, no P0, P1, or
  P2, four P3, and two residual risks. The review found no fault in the code, the test, or the `exclude_re` group, and
  each P3 is fixed in the PR body, the changelog bullet, or this plan. The P3s: the body said the output text does not
  change, though a key that holds a colon now prints with no space after its colon; the changelog bullet named `--color
  always` alone and said the rest of the string took a number's colour, when a terminal hit the bug too and a key whose
  value opens an object or an array left the rest of the key uncoloured; the plan and the body cited `1e1b6c2`, a copy
  of the fix that no branch holds, and cite the fix commit `b43bd78`, whose `format.rs` is the measured blob; the body
  checked unit tests beside a summary of none, gave the operators of the mutants in the opposite direction of
  `.cargo/mutants.toml`, and named the lines before the fix. The risks: the reviewer checked the four equivalences by
  reading every line shape `serde_json::to_string_pretty` emits, not by rerunning the 30,017-document differential, and
  ran the two coloured-response tests, not the 191 the body counts, and both hold as the body states. No round 2.
- 2026-12-07: `/compound-engineering:ce-code-review` round 1 of M9's PR #733 (`--tip` for the matrix script) started,
  on Opus, as its own process from a clone of the commit that adds this line.
- 2026-12-07: `/compound-engineering:ce-code-review` round 1 of M9's PR #733 ended, on Opus over `f6bfa9c`
  (`claude-opus-5-5` only, 35 turns): verdict Ready with fixes, no P0 or P1, one P2, one P3, and four residual risks.
  The P2: the body's with-change scenarios ran over by-name runs, and a by-name run at the tip replaces the whole-file
  records of every file it mutated (`--tip 8af4f48 Z T` kept 6 of `media.rs`'s 32 records); the scenarios are redone
  over whole-file runs and the body says what a by-name run at the tip does. The P3: step 6 of the skill and the
  script's docstring named a squashed-away run as an ancestor of nothing and banned every by-name rerun, which step 5's
  resume of a batch by name at its own commit is not; both are narrowed. The risks: an abbreviated SHA that two commits
  share exits 2, now measured; the body names its `dev` lines as `unfixed.py`; a refusal of a by-name run at the tip, a
  remedy in the `no newest commit` line, and how M9 reads the M7 and M8 by-name reruns are under "Not in scope" in the
  body. No round 2.
- 2026-12-08: `/compound-engineering:ce-code-review` round 1 of M9's PR #737 (the cut of the rest of `xdk` and its
  webhooks) started, on Opus, as its own process from a clone of the commit that adds this line.
- 2026-12-09: `/compound-engineering:ce-code-review` round 1 of M9's PR #737 ended on Opus with 0 P0, 4 P1, 6 P2, and 6
  P3 findings, and every one is settled in the PR. The P1s: the cut dropped wire-format tests (R11) and the `Debug`
  redaction tests of `Config`, a stream key, and the webhook signing secrets. Brett's decision is that a test stays when
  it pins bytes that cross the wire, a request to X or a webhook delivery or answer, and is about that exchange, so 81
  tests came back (40 that pin the request or the headers the client builds, 31 that pin a shortcut's request to one
  endpoint, and 10 of the webhook receiver's signatures, headers, and answers), and the three redaction tests with them.
  The two tests of `xdk-consumer-check` came back too, since that crate belongs to no area's cut. The P2s: the
  redirect-URI refusals (6 tests) and the unsigned-event refusal came back, the retirement cards gained `written` and
  `validation`, and three stay cut by Brett's decision and are named in the body's "Known consequences of the rule": the
  header-name matching in `transport.rs`, the percent in a path parameter, and `Error`'s unwind-safety. The P3s: the
  `mutants.toml` reason, the body's file list and its count of test functions, and the module headers are fixed, the
  `get_me` field request came back with the per-endpoint tests, and the codegen streaming guard stays cut and is named.
  The reviewer's residual risks are fixed, or named in the body with the tests they concern. No round 2.
- 2026-12-09: `/compound-engineering:ce-code-review` round 1 of M9's PR #738 (the cut of the CLI's tests) started, on
  Opus, as its own process from a clone of the commit that adds this line.
- 2026-12-09: `/compound-engineering:ce-code-review` round 1 of M9's PR #738 ended on Opus with 0 P0, 7 P1, 4 P2, and 10
  P3 findings, and every one is settled in the PR. The P1s: the cut dropped rstest cases of two AGENTS.md recipe walks
  (`credential_step_walk` ran only `--auth app` and `rerun_walk` one chunk of four), five page-token tests and the
  `lists members remove` and `dm` tests that pin the request a command sends, and the only checks of which credential
  `auth clear` removes (`--bearer`, `--oauth2-username`, and `--all` for the unnamed login). All came back, with the P2
  tests (the `XURL_OUTPUT` refusal message, the `bearer_source` field, the refused-refresh and token-URL text hints, the
  401 steps for OAuth1 and the environment bearer) and the three testing gaps (verbose under JSON, a whitespace-only
  store file, and the double-dash and flag-spelled page-token examples). The reviewer's sample was 64 deleted tests and
  66 of the 78 mock cases, so a scan of all 559 for the same classes put 26 more back: the sign-in and store steps of
  `hints`, the step format of `rerun`, the 401 and refresh messages, and the store file format. 59 tests are back in
  all, and 500 of the 559 stay retired. `.config/nextest.toml` no longer names a retired test and the section headers
  and the empty module are fixed. `.cargo/mutants.toml` sets `minimum_test_timeout = 300`: a kept test runs past 120 s
  under four mutants, which end as timeouts under the 113 s bound the cut leaves although a test catches them.
- 2026-12-09: `/compound-engineering:ce-code-review` round 2 of M9's PR #738 (the cut of the CLI's tests), which reads
  round 1's P1 fixes only, started, on Opus, as its own process from a clone of the commit that adds this line.
- 2026-12-09: `/compound-engineering:ce-code-review` round 2 of M9's PR #738 ended on Opus with 0 P0, 0 P1, 0 P2, and 0
  P3 findings, and all seven of round 1's P1s fixed: each restored test is the text of `107ee1a`, is listed by nextest,
  and passes. One P3 testing gap that the cut did not cause stays out of scope: no test pins the JSON body of the `dm`
  send, and none did before the cut.
- 2026-12-09: `/compound-engineering:ce-code-review` round 1 of M9's PR #739 (the cut of the token store's tests)
  started, on Opus, as its own process from a clone of the commit that adds this line.
- 2026-12-09: `/compound-engineering:ce-code-review` round 1 of M9's PR #739 ended on Opus with 0 P0, 0 P1, 1 P2,
  and 3 P3 findings, all four fixed in the PR. `test_twurlrc_auto_import`, the one test of the first-run `.twurlrc`
  import, and `test_an_unknown_scope_is_rejected_naming_it`, the one test that mixes a known and an unknown scope, are
  back, each the text of `30d10f8`. The body's `mutants caught` column counts distinct mutants per file, and its Files
  Modified section names the net diff.
- 2026-12-09: `/compound-engineering:ce-code-review` round 1 of M9's PR #740 (the cut of auth's tests) started, on
  Opus, as its own process from a clone of the commit that adds this line.
- 2026-12-09: `/compound-engineering:ce-code-review` round 1 of M9's PR #740 ended on Opus with 0 P0, 0 P1, 2 P2,
  and 3 P3 findings, all five fixed in the PR. `test_timestamp_is_recent`, `both_binds_fail_returns_error`, and
  `external_cancellation_returns_quickly_with_typed_error` are back, each the text of `6ace23d`, so `callback_tests.rs`
  has no net change. The body names `path_matches_root_exact` as the kept test of the equality branch that
  `path_matches_exact` ran.

## GSTACK REVIEW REPORT

| Review         | Trigger               | Why                             | Runs | Status      | Findings                                                                                        |
| -------------- | --------------------- | ------------------------------- | ---- | ----------- | ----------------------------------------------------------------------------------------------- |
| CEO Review     | `/plan-ceo-review`    | Scope & strategy                | 0    | —           | —                                                                                               |
| Outside Review | codex (disabled)      | Independent 2nd opinion         | 0    | disabled    | not run: `codex_reviews` is disabled, and the runs allowed no agent                             |
| Eng Review     | `/plan-eng-review`    | Architecture & tests (required) | 1    | ISSUES OPEN | 7 issues, 2 critical gaps; all folded into the plan                                             |
| Design Review  | `/plan-design-review` | UI/UX gaps                      | 0    | —           | no UI                                                                                           |
| DX Review      | `/plan-devex-review`  | Developer experience gaps       | 1    | ISSUES OPEN | score: 4/10 → 7/10, TTHW: unmeasured → about 10 min (estimate); 5 P1, 5 P2, 3 P3, all folded in |

The Eng row counts the four review sections (E1 to E5, E7, E8). E6 and E9 are reality-row findings outside that count.
Both critical gaps, E2 and E3, are closed in the plan. The DX row's findings are X1 to X13 in § "Developer Experience
Review"; its one CAP4 path, AE2's exit 0 with nothing tested, is closed in the plan.

**OUTSIDE COVERAGE:** codex, plan-review phase: skipped in the eng review (the run allowed no agent) and disabled in the
DX review (`codex_reviews` is `disabled`). No outside findings.

**VERDICT:** Eng and DX reviews done, with every finding folded into the plan. Neither is CLEAR by the dashboard's rule,
which clears only a review that found nothing: eng review required.

**UNRESOLVED DECISIONS:**

- KTD21 is decided: C (Brett, Review log).
- KTD8's load gating is settled as written, by the coordinating session (Review log): a run's start waits on build
  processes, and the load is reported beside each timing.
