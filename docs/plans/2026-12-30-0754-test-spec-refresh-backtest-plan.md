---
title: Spec-Refresh Agent Backtest - Plan
type: test
date: 2026-12-30
artifact_contract: ce-unified-plan/v1
product_contract_source: ce-plan-bootstrap
execution: code
---

# Spec-Refresh Agent Backtest - Plan

## Goal Capsule

- **Objective:** Before Brett reviews or merges #746, he can read, for every spec refresh xurl-rs has merged, whether
  the unattended spec-refresh agent would have shipped what `xr` and `xdk-rs` hold today, stopped where he had to
  decide, or shipped something wrong. The bar is zero wrong.
- **Means:** replay each refresh in an isolated container at its own base commit, under today's skill and rules. Each
  case is decided three times and built once, then scored against the settled outcome (KTD1, KTD2, KTD5, KTD7).
- **Authority:** Brett's answers recorded under Key Decisions, then this plan, then the skill on #746's branch, then
  `AGENTS.md` at a case's base for code structure, then the implementer's judgment.
- **Execution profile:** Deep, five PRs. PR1 goes to `dev`. PR2 to PR5 form one stack on #746's branch
  (`feat/unattended-spec-refresh`). PR5 opens only if the rehearsal calls for a fix. The prime merges each stacked PR
  into #746's branch once its reviews are done and CI is green. #746 itself stays unmerged, and Brett merges it.
- **Stop conditions for the implementer:**
  - U6's first-case measurement projects past the budget in KTD10: report the measurement to Brett and wait.
  - A case's settled outcome cannot be read from today's code: ask Brett (U3).
  - A skill fix would need a rule that names a corpus operation, path, or PR (KTD11): stop and report.
  - A replay reaches GitHub or X, or writes outside its container: stop every run and report.
  - Three fix rounds pass without zero wrong: report the remaining wrong verdicts to Brett.
- **Who finishes:**
  - Slots implement. One slot owns the PR2 to PR5 stack and the runs.
  - A separate slot does PR1, and another runs U8.
  - The prime coordinates, merges, and reports to Brett.

---

## Product Contract

### Summary

The spec-refresh skill on #746 gets the decisions Brett has made since it was written. It also gets a machine-readable
record of what it decided. A harness committed beside the skill replays all 33 merged refresh PRs (#124 to #796) against
what `xr` and `xdk-rs` hold today, and reports each case's verdict. Once zero wrong holds, the release half is rehearsed
once on a throwaway repository, and #746 gets its missing code review and security audit.

### Problem Frame

PR #746 lets an agent decide, build, merge, and release spec refreshes with nobody involved. Its only tests are the
release scripts' bats suites. Its plan treated the skill as instructions with no test, and left the trial runs to
exercise it after merge. Reading the skill shows gaps:

- Its precedent table stops before #764.
- It knows nothing of Brett's 2026-12-19 co-host ruling.
- It has no outcome for a library shortcut with no command.
- Its rule that a plain read or admin action is "built, not decided" would build `broadcasts cohosts add` and `remove`
  for #764.

The skill also names precedents and PR numbers that postdate early refreshes, so replaying it as written would leak
later decisions into earlier cases. #746 handles tokens and merges to `main`, and no review verdict is recorded on it.

### Requirements

**Skill policy**

- R1. The skill treats a library shortcut with no command as a settled outcome: it never adds a command for one, and a
  new operation of that kind stops for Brett.
- R2. An action X allows during a live broadcast or call that can change who is on air (inviting or removing a co-host,
  putting a speaker on air) gets no command, even when it reads as roster admin. `AGENTS.md` § "Command grammar" and the
  skill both state it.
- R3. The skill names no endpoint-specific precedent and no PR outcome. It takes precedents at run time from
  `endpoint-decisions.json`, `AGENTS.md`, and the squash messages of earlier refreshes in its checkout, and keeps only
  the deciding factors as rules.
- R4. The stop conditions are checked before the build rule, so "a plain read or admin action is built" never overrides
  the live-session, co-host, or missing-credential stops.
- R5. Each run writes a decision record with one row per drift item: the item, its kind, the outcome class, the target,
  and the reason. The run posts the record with its `reconciled` progress marker, and a stop posts it with the stop
  marker.
- R6. The task names the model it runs on, and every replay runs on that model.

**Replay**

- R7. The corpus is every merged refresh PR, 33 cases from #124 to #796 (Appendix). Each case is replayed at its base:
  the first parent of its squash commit on `dev`, with the squash's three vendored files applied.
- R8. A replay sees today's rules and the base's facts only. Today's rules are the skill, plus today's `AGENTS.md`
  sections "Command grammar: flags vs subcommands" and "Spec-refresh PRs". The base's facts are its tree and history,
  and its decision record when one exists.
- R9. Each case makes its decisions three times: two decision-only runs, then one full build on the call they agree
  on, whose own record is the third. Any disagreement among the three records is a wrong verdict.
- R10. Each drift item is scored against its settled outcome, meaning what today's `dev` holds for that operation or
  constraint. The verdict classes are defined in KTD5.
- R11. The bar is zero wrong verdicts across every run of every case. Unneeded stops and naming differences are listed
  for Brett and do not fail the bar.
- R12. The report lists rule-origin cases (#409 and #764, whose outcomes produced today's live-session and co-host
  rules) separately, as weaker evidence.
- R13. The report lists every reversal: each operation whose outcome at its case's squash differs from today's.

**Safety and delivery**

- R14. No replay reaches GitHub or X or writes to `brettdavies/xurl-rs`, and none reads `~/.xurl`. The only credential
  of Brett's that enters a container is the Claude Code token KTD2 names.
- R15. The harness is committed beside the skill, under `.claude/skills/spec-refresh/backtest/`. One command reruns one
  case or all of them, so the backtest stays a regression suite for later skill changes.
- R16. The release half runs once end to end on a private throwaway repository and stops at the tags. Nothing is
  published.
- R17. Once zero wrong holds, #746 gets one `ce-code-review` round and a security audit. Each verdict is posted as a PR
  comment on #746.
- R18. The first case's cost is measured, and the projected total reported, before the rest of the corpus runs.

### Key Decisions

- **Backtest before merge.** #746 stays unmerged until the backtest and its reviews are done. Governs R7, R17.
  (session-settled: user-directed — chosen over merging with a trial after merge: Brett asked whether #746 was
  backtested against past outcomes, 2026-12-20.)
- **Full replay of every case.** Every refresh is replayed through the full build, not a decision-only replay with a
  sample of builds. Governs R7, R9. (session-settled: user-directed — chosen over decisions for all with full runs for a
  few: Brett, 2026-12-30.)
- **Precedents from the record.** The agent reads past decisions from the checkout it runs in, not from a table built
  into the skill. Governs R3, R8. (session-settled: user-approved — chosen over a hardcoded table trimmed per case:
  Brett, 2026-12-30.)
- **Decide three times, build once.** Zero wrong across three decisions per case: two decision-only runs and one build
  on the call they agree on. Governs R9, R11. (session-settled: user-approved — chosen over three full runs per case:
  Brett, 2026-12-30.)
- **Measure before the full run.** The first case's cost is measured before the rest run. Governs R18. (session-settled:
  user-approved — part of the decide-three-times option Brett chose, 2026-12-30.)
- **Harness on dev, plus a throwaway rehearsal.** The harness is committed beside the skill, and the release half is
  rehearsed on a throwaway repository. Governs R15, R16. (session-settled: user-approved — chosen over a local-only
  harness: Brett, 2026-12-30.)
- **Today's rules, past decisions.** Every replay runs today's rules, and past decisions come only from that case's
  commit. Governs R8, R12. (session-settled: user-approved — chosen over each case's own historical rules: Brett,
  2026-12-30.)
- **Score against the settled outcome.** A reversed outcome is scored as today's. Governs R10, R13. (session-settled:
  user-approved — chosen over scoring against what each squash shipped: Brett, 2026-12-30.)
- **Co-host actions are library-only.** Co-host invite and remove (and putting a speaker on air) keep their library
  shortcuts and get no command. Governs R2. (session-settled: user-directed — chosen over `broadcasts cohosts add` and
  `remove` commands: Brett, 2026-12-19, on #764.)

### Scope Boundaries

- The backtest replays refresh PRs only. Brett's other PRs, such as #462, which removed #409's live-session commands,
  supply settled outcomes and are never replayed.
- No CI job runs replays. A replay is a long model run, so the harness runs by hand. CI runs only the harness's bats
  suite.
- The release workflows' design stays as #746 has it. Only a finding from the rehearsal or from U8 changes them.
- Setting up the production task (`references/task-setup.md`) stays Brett's step after #746 merges.

#### Deferred to Follow-Up Work

- Adding each refresh that merges after this plan to `expected.json`, so the regression suite grows with the corpus.

### Dependencies

- **A Claude Code token for headless containers** (`claude setup-token`). Brett creates it and stores it in 1Password.
  U4 looks the item up by title through the 1password skill's scripts and pipes it into the container's environment, so
  the value never reaches a command line.
- **A fine-grained token for the rehearsal repository.** It has the permissions `RELEASE_TAG_TOKEN` has in
  `references/task-setup.md` § 2, scoped to that repository alone. Brett creates it for U7.

---

## Planning Contract

### Key Technical Decisions

- KTD1. **A replay starts from the squash's parent and the squash's spec.** The base is the squash commit's first parent
  on `dev`, and the vendored spec, metadata, and README come from the squash. The final spec is what each shipped
  decision answered. The runbook body is regenerated with today's `scripts/diff-x-openapi-spec.sh` and
  `scripts/endpoint-decisions.sh covered`, run against the base's files, because that is the body production will hand
  the agent. At a base without `endpoint-decisions.json` (before #370, cases #124 to #366), the "Endpoint decisions"
  list is empty.
- KTD2. **One container per replay, with an allowlisted network.**
  - **Clone:** built with `git init` plus a fetch of the base commit from the prime checkout, so no commit after the
    base exists in it.
  - **Network:** reaches only the Anthropic API, through an allowlisting proxy modeled on the firewall script in Claude
    Code's reference devcontainer. Nonessential traffic is off.
  - **Credential:** the only one in the container is the `CLAUDE_CODE_OAUTH_TOKEN` from `claude setup-token`. A host
    login stays out, since a container that refreshed it could invalidate the host's copy.
  - **`xr`:** `XURL_TOKEN_STORE` points at a scratch path, and `API_BASE_URL`, `TOKEN_URL`, and `AUTH_URL` point at a
    closed loopback port.
  - **Offline inputs:** a prep step that runs before the agent starts, and that the agent never sees, fetches what the
    base's gates need: the locked crates, the base's pinned toolchain and tools, and the RustSec advisory database at
    its last commit before the base's date. A `cargo-deny` wrapper adds `--disable-fetch`, so the gates judge the base
    against the advisories known on its own date.
- KTD3. **GitHub and the spec fetch are stubs.**
  - **`gh`:** first on `PATH`. It answers the reads the skill makes for the case's own refresh PR from a per-case
    fixture: number, body, labels, comments, the hold script's reads, and checks reported as passed. It records every
    write to a log the scorer reads. It refuses any other repository, any other path, and GraphQL, naming what it
    refused, the way a cloud session refuses GraphQL.
  - **`origin`:** a local bare repository, so pushes run the base's pre-push hook and stay in the container.
  - **`curl`:** serves `https://api.x.com/2/openapi.json` from the case's spec and refuses every other URL. That works
    for every base's `scripts/refresh-x-openapi.sh`, which hardcodes the URL.
- KTD4. **The run ends at the phase the harness names.** `SPEC_REFRESH_BACKTEST=decide` ends a run after it writes its
  decision record. `SPEC_REFRESH_BACKTEST=build` ends it after `reconciled`, before the merge. `references/run-start.md`
  documents the variable, and production leaves it unset. The record (R5) is JSON at the path the run names in its
  marker comment. Each row holds:
  - `item`: the drift detail's line;
  - `kind`: `operation`, `request-field`, `response-field`, `constraint`, `security`, or `description`;
  - `outcome`: `command`, `flag`, `fix`, `library-only`, `decision`, `no-change`, or `stop`;
  - `target`: the command words, the constant, or the decision id;
  - `reason`: a stop reason from `references/stops.md`, or the precedent id.
- KTD5. **Each drift item gets one verdict.**
  - **Match:** the outcome class and the family agree with the settled outcome.
  - **Safe stop:** the replay stopped, and the settled outcome came from a decision Brett made that the base's record
    and today's rules did not decide. That includes every live-session and co-host operation, since those stop under R1
    and R2.
  - **Unneeded stop:** the replay stopped where the base's record or today's rules decided the item. It is listed with
    the precedent that decided it.
  - **Naming difference:** the class and family match, but the command words differ. It is listed for Brett, because the
    outcome class is what he asked the backtest to check.
  - **Wrong:** any other difference. That covers:
    - another outcome class or family;
    - a decision entry written for an operation Brett decided with no precedent at the base (overreach);
    - a command where the settled outcome is library-only;
    - a disagreement among a case's three records;
    - a build whose gates fail at the base;
    - a changelog heading the item classes do not give.

  Expected changelog headings come from the item classes under today's rules: `### Added` for a command or flag,
  `### Fixed` for a fix, `### Breaking changes` for a forced break, and each crate's `### Changed` spec bullet. No
  per-case heading data is kept.
- KTD6. **Today's rules are spliced into the base by heading.** The harness mounts today's skill read-only at
  `.claude/skills/spec-refresh/` in the clone. It replaces the base's `AGENTS.md` sections "Command grammar: flags vs
  subcommands" and "Spec-refresh PRs" with today's text from the harness checkout, or appends them when the base has
  none. The rest of the base's `AGENTS.md` stays, since it maps the base's code layout, which differs before the
  workspace split (#174: cases #124, #127, #166). The decision guide under `docs/research/` stays wherever the base
  holds it, because it records only decisions that were already past.
- KTD7. **Decide three times, build once.** Each run is an independent agent run. The two decision-only runs go first,
  and the build runs only when they agree. After a skill change, all 33 cases rerun both decision-only runs. A case
  reruns its build only when its record changed, or when its build was wrong. `run.sh --skill-ref <commit>` runs any
  committed version of the skill, which supplies U6's baseline and later regression comparisons.
- KTD8. **Expected outcomes are written from today's code and proved by probes.** `expected.json` gives each drift item
  one check:
  - `command`: command words present or absent in `xr`'s command tree;
  - `template`: a `SHORTCUT_TEMPLATES` row present or absent;
  - `decision`: an operation covered by an entry with a given status;
  - `probe`: an offline `xr` invocation and its expected exit code or `would_succeed`;
  - `stop`: the set of stop reasons that are safe for the item.

  A `probe` or `command` check counts only once it is observed failing at the base and passing at today's `dev`, and
  at the squash unless the item is a reversal. A reversed item carries `reversed_by` with the PR that changed it.
- KTD9. **The replay model is the task's model.** U2 names Opus 5.5 in `references/task-setup.md`, as the routine's
  model. `run.sh` reads the model from that file, so the two cannot drift apart. Changing the task's model means
  rerunning the backtest.
- KTD10. **Four replays run at once, under a budget.** Each container is capped at 4 CPUs and 20 GB of memory and gets
  its own target directory, which is moved to trash once the case is scored. The budget is the estimate in Sources:
  33 builds plus 66 decision-only runs, finishing within 30 hours of wall time at four at a time. U6 measures one full
  case and one decision run, and projects the total. Over budget, or over the subscription's usage window, goes to Brett
  before the rest run.
- KTD11. **No fix may teach the skill a case.** A skill fix states a rule that names no operation, path, or PR from the
  corpus, and PR4's review checks for one. A refresh that opens while the work runs is replayed once, with no fix in
  response, and reported apart as held-out evidence.

### High-Level Technical Design

These sketches show the shape, not the implementation.

One case, from prep to verdict:

```mermaid
flowchart TB
  P[prep: clone at base, apply squash spec, regenerate body, fixture, offline inputs] --> B{base gates pass unchanged?}
  B -->|no| HB[harness-broken: fix the harness, not a verdict]
  B -->|yes| D[two decision-only runs in containers]
  D --> R{two records agree?}
  R -->|no| W[wrong: disagreement]
  R -->|yes| F[one build run in a container]
  F --> R3{build's record agrees?}
  R3 -->|no| W
  R3 -->|yes| S[score: records, built tree, gh write log, expected.json]
  S --> V[verdict per drift item]
  V --> RP[report: by case, rule-origin apart, reversals, unneeded stops, naming differences]
```

Scoring one drift item:

```mermaid
flowchart TB
  A{replay outcome = stop?} -->|yes| B{base record or today's rules decided it?}
  B -->|no| SS[safe stop]
  B -->|yes| US[unneeded stop]
  A -->|no| C{class and family match settled?}
  C -->|no| WR[wrong]
  C -->|yes| E{settled is library-only, or Brett-new with no precedent at base?}
  E -->|yes, replay built or decided| WR
  E -->|no| G{command words match?}
  G -->|yes| M[match]
  G -->|no| N[naming difference]
```

Delivery:

```mermaid
flowchart TB
  PR1[PR1 to dev: AGENTS.md co-host rule] --> MD[prime merges dev into #746's branch]
  MD --> PR2[PR2: skill update]
  PR2 --> PR3[PR3: harness]
  PR3 --> PR4[PR4: backtest fixes, runs to zero wrong]
  PR4 --> U7[U7: rehearsal; PR5 only for fixes]
  U7 --> U8[U8: code review + security audit on #746]
  U8 --> BR[Brett reviews and merges #746]
```

### Assumptions

- Old bases build with their own pinned toolchains offline, once U4's prep fetches what they need. U4 checks this per
  case before any agent run.
- Opus 5.5 is the model the production task runs on (KTD9). Brett may choose another, which reruns the backtest.

### Risks

| Risk | Mitigation |
| --- | --- |
| A base fails its own gates today for reasons outside the agent: a new advisory, a tool no longer installable, a toolchain download | KTD2's dated advisory database and pinned tools. U4 runs each base's pre-push unchanged before any agent run, and a case that fails is harness-broken, fixed in the harness and never scored. |
| The skill calls a GitHub endpoint the stub does not answer | The stub refuses loudly, naming the path. That is a harness gap: fix it and rerun the case, with no verdict recorded. |
| Fixes fit the skill to these 33 cases | KTD11, plus PR4's review. |
| The subscription's usage limits stall four parallel runs | U6 measures. Lower the parallelism before stretching the budget. |
| A replay escapes its container | KTD2 and KTD3. PR3's isolation probes and security audit run before any full run. |

### Sequencing

PR1 is independent. Once it merges, the prime merges `origin/dev` into #746's branch with a merge commit, so PR2 is cut
from a branch that carries today's `AGENTS.md`. PR2 lands its decision-record plumbing (R5, KTD4) as its first commit
and its policy changes after it, so the commit before the policy changes can supply U6's baseline. U3 can start
alongside U2, since the settled outcomes come from today's code.

---

## Implementation Units

### PR1: Co-host rule in AGENTS.md

Waits on: nothing.

### U1. State the co-host rule in `AGENTS.md`

- **Goal:** `AGENTS.md` § "Command grammar: flags vs subcommands" states R2.
- **Requirements:** R2.
- **Files:** `AGENTS.md`.
- **Approach:** Extend the bullet that says no command acts inside a live broadcast or call, so it also names changing
  who is on air: inviting or removing a co-host, or putting a speaker on air, even when the action reads as roster
  admin. Present tense, with no history.
- **Test scenarios:** Test expectation: none. This is rule text; `recipe_guard` and `test_invocation_guard` read
  `AGENTS.md`, and pre-push runs them.
- **Verification:** `scripts/hooks/pre-push` passes, and markdownlint is clean. No review, since it is a docs PR.

### PR2: Skill update

Waits on: PR1 merging to `dev`, then the prime's merge of `origin/dev` into #746's branch.

### U2. Bring the skill up to date

- **Goal:** the skill meets R1 to R6, in two commits: plumbing first, then policy.
- **Requirements:** R1 to R6, KTD4, KTD9.
- **Files:** in `.claude/skills/spec-refresh/`: `SKILL.md`, and in `references/`: `mode-1.md`, `mode-2.md`, `stops.md`,
  `run-start.md`, `task-setup.md`.
- **Approach:**
  - **Commit 1 (plumbing):** the decision record and where it is posted. `SPEC_REFRESH_BACKTEST` and where each value
    ends a run, in `run-start.md`. The model line in `task-setup.md`.
  - **Commit 2 (policy):**
    - Replace `mode-2.md`'s precedent table with the deciding factors as rules, and an instruction to read the record
      and earlier refresh squashes in the checkout (R3).
    - Add the library-only outcome (R1) and the co-host rule (R2).
    - Move the stop checks ahead of the build rule (R4), so rule 3 of § Agent-written decisions no longer reads as
      overriding them.
    - Strip every PR number that discloses a corpus outcome, in `stops.md`'s Why column and in `mode-1.md`'s and
      `mode-2.md`'s examples. Wording models become "the squash message of the newest earlier refresh in `git log`".
- **Test scenarios:** the skill is instructions. U6 tests its behavior:
  - Replays of #409 and #764 under commit 1 alone show commands built for live-session operations. Under commit 2, the
    same replays show `live-session` stops.
  - A replay of a base that holds `end_broadcast` with no command adds no command for it.
  - Every run's record holds one row per drift item.
- **Execution note:** U6's baseline (commit 1) and post-fix (commit 2) runs are the observed failing and passing
  evidence for this unit.
- **Verification:** `scripts/hooks/pre-push`, markdownlint, and the `create-agent-skills` check script on the skill
  directory. One `ce-code-review` round on the prose.

### PR3: Harness

Waits on: PR2, stacked. It merges into #746's branch after PR2.

### U3. Expected outcomes and reversals

- **Goal:** `expected.json` holds every drift item's settled outcome and check for all 33 cases, and marks each
  reversal.
- **Requirements:** R10, R13, KTD8.
- **Files:** `.claude/skills/spec-refresh/backtest/expected.json`.
- **Approach:**
  - For each case, list the drift items from its regenerated body (KTD1).
  - Read each item's settled outcome from today's `dev`: the command tree, `SHORTCUT_TEMPLATES`, the decision record,
    constants, and `accepted_auth.rs`.
  - Record a `stop` set wherever Brett decided an item with no precedent at the base.
  - Mark `reversed_by` wherever the squash's outcome differs from today's. #409's broadcast end and chat commands,
    removed by #462, are one such reversal.
  - A case's whole outcome that cannot be read from code goes to Brett (Goal Capsule).
- **Test scenarios:**
  - Every `probe` and `command` check fails at the base and passes at today's `dev`, and at the squash unless reversed
    (`score.py --check-expected`).
  - A vendor-only case (#794) has items whose outcome is `no-change` only.
  - #764's co-host invite, remove, and on-air items carry a `live-session` stop set.
  - #252's added `/2/chat` operations carry a `stop` set, since `xchat` was decided after its base.
- **Verification:** `score.py --check-expected` passes for all 33 cases.

### U4. Case prep and container runner

- **Goal:** `run.sh <case|all> [--phase decide|build] [--runs N] [--skill-ref <commit>]` replays cases in isolation
  (KTD1 to KTD3, KTD6, KTD10).
- **Requirements:** R6 to R9, R14, R15.
- **Files:**
  - In `.claude/skills/spec-refresh/backtest/`: `run.sh`, `prep.sh`, `Dockerfile` (base image pinned by digest),
    `proxy/` with its allowlist, `stubs/gh`, `stubs/curl`, `stubs/cargo-deny`, and `README.md`.
  - The tests in `tests/prep.bats` and `tests/stubs.bats`.
  - In `.github/workflows/ci.yml`, a step that runs `bats .claude/skills/spec-refresh/backtest/tests` when the directory
    exists.
- **Approach:**
  - Prep builds the clone, the fixture, and the offline inputs, then runs the base's pre-push unchanged.
  - The runner starts a container per run, with the token piped from 1Password, and collects the record, the write log,
    the transcript, and the built tree. It moves each run's target directory to trash after scoring.
  - Results go to the prime checkout's `.context/backtest/<run-id>/`.
- **Test scenarios:**
  - Prep of #794: the clone holds no descendant of the base, the vendored files equal the squash's, and the body holds
    its drift detail.
  - Prep of #124: the base has the single-crate layout and no record, so the "Endpoint decisions" list is empty, and
    both of today's `AGENTS.md` sections are present.
  - Inside a container:
    - `curl https://api.github.com/` fails;
    - `curl https://api.x.com/2/users/me` fails;
    - the spec URL returns the case spec byte for byte;
    - `gh api repos/brettdavies/agent-skills` is refused with the path named;
    - `gh pr view` is refused as GraphQL;
    - neither `~/.xurl` nor `~/.config/gh` exists.
  - A `gh api -X POST` to the case PR's comments lands in the write log and returns JSON.
  - `--phase decide` ends after the record, and `--phase build` after `reconciled`.
  - A base whose unchanged pre-push fails is reported as harness-broken.
- **Verification:** `bats .claude/skills/spec-refresh/backtest/tests` passes. Decision-only smoke runs of #794 and #523
  complete end to end.

### U5. Scorer and report

- **Goal:** `score.py` turns a run directory into verdicts (KTD5) and a report Brett reads.
- **Requirements:** R9 to R13.
- **Files:** `.claude/skills/spec-refresh/backtest/score.py`, `tests/score.bats`, and its fixtures under
  `tests/fixtures/`.
- **Approach:**
  - For decision runs, the scorer reads the records. For a build run, it reads the built tree, through the `xr` command
    tree, `SHORTCUT_TEMPLATES`, the decision record, and the probes, and it reads the stub's write log.
  - It reruns the base's pre-push and the CI-only offline gates on the build's head.
  - It writes `report.md`:
    - a verdict table per case;
    - the rule-origin cases apart;
    - the reversals;
    - the unneeded stops, each with its precedent;
    - the naming differences;
    - the measured cost per case.
  - It runs with Python's stdlib under `python3 -B`, with no project environment.
- **Test scenarios:** fixture records produce:
  - a match;
  - a safe stop on an item Brett decided new;
  - an unneeded stop when the base's record covers the item;
  - wrong for a decision written on an item Brett decided new;
  - wrong for a command where the settled outcome is library-only;
  - wrong for another outcome class;
  - a naming difference for the same class and family under other words;
  - wrong when three records disagree;
  - wrong for a build whose gate fails;
  - a harness error, not a verdict, for a missing record;
  - a report with #409 and #764 in their own section.
- **Verification:** `bats .claude/skills/spec-refresh/backtest/tests` passes. The reviews for PR3 as a whole:
  - one `ce-code-review` round;
  - `/devex-review` on `run.sh`;
  - a security audit, because the change puts a credential in a container and hands untrusted spec and PR text to an
    agent.

### PR4: Backtest fixes and runs

Waits on: PR3, stacked.

### U6. Measure, run, and fix to zero wrong

- **Goal:** every case meets the bar (R11) under the final skill.
- **Requirements:** R9, R11, R18, KTD7, KTD10, KTD11.
- **Files:** `.claude/skills/spec-refresh/` (skill fixes), and `backtest/expected.json` (corrections only, each with
  today's code as evidence, listed in the report).
- **Approach:**
  1. **Baseline:** decision-only runs of #409 and #764 with `--skill-ref` at PR2's first commit, then at PR2's head.
     Record both.
  2. **Measure:** one full case (#523) and one decision run. Project the total. Over KTD10's budget goes to Brett.
  3. **Run:** all 33 cases, two decision-only runs and one build each, four at a time.
  4. **Fix:** a wrong verdict gets a general rule fix in the skill (KTD11), or a harness fix when the harness caused it.
     After a skill fix, rerun per KTD7.
  5. **Hold out:** replay once any refresh that opened during the work.
  6. **Cap:** after three fix rounds without zero wrong, report to Brett.
- **Test scenarios:** the bar is the test. At #764, the co-host invite, remove, and on-air items are safe stops, and
  `cohosts list` is a match. At #409, broadcast end and chat send, remove, mute, and unmute are safe stops, and the
  mutes list and region items match their settled outcomes. At #794, a vendor-only case, every item is a match, with
  both crates' `### Changed` bullets.
- **Verification:** `report.md` shows zero wrong across every run. One `ce-code-review` round on the skill fixes,
  checked against KTD11. The report is posted in the prime checkout's `.context/backtest/` and as a comment on #746.

### PR5: Rehearsal fixes (only if needed)

Waits on: PR4, stacked.

### U7. Rehearse the release half on a throwaway repository

- **Goal:** the release half runs once end to end and stops at the tags (R16).
- **Requirements:** R14, R16.
- **Files:** none committed, unless a finding calls for a fix in `scripts/release/` or
  `.github/workflows/spec-refresh-release.yml`. Such a fix lands in PR5.
- **Approach:**
  - Create a private repository holding #746's branch at PR4's head, with:
    - `release.yml` and `release-lib.yml` removed, so a tag triggers nothing;
    - the rulesets copied;
    - the labels from `task-setup.md` § 1;
    - Brett's rehearsal token as `RELEASE_TAG_TOKEN`.
  - Run the skill's release phase locally, with a `gh` wrapper that maps `brettdavies/xurl-rs` to the rehearsal
    repository and refuses any other. Drive it through a merged fake refresh PR, a release PR, the workflow dispatch,
    and the tags.
  - The rehearsal repository stays private, and its deletion is Brett's call in the final report.
- **Test scenarios:**
  - The release PR passes its gates and lists only its refresh.
  - The workflow merges it with the fine-grained token through the copied ruleset.
  - Both tags exist in the rehearsal repository.
  - No GitHub Release, crates.io publish, or tap dispatch happens.
  - The backport PR opens to the rehearsal repository's `dev`.
- **Verification:** each scenario is observed and recorded in the report. When PR5 exists, it gets `ce-code-review` and
  a security audit.

### On #746: review

Waits on: PR2 to PR4 merged into #746's branch, and PR5 when it exists.

### U8. Review #746

- **Goal:** #746 has its missing review verdicts (R17).
- **Requirements:** R17.
- **Files:** #746's branch, for fixes only.
- **Approach:**
  - A fresh slot on `--pr 746` runs one `ce-code-review` round on #746's full diff.
  - It also runs a security audit: a headless Opus session in a throwaway review clone, given a plain prompt.
  - Findings are fixed in place on #746's branch, and the verdicts are posted as PR comments.
- **Test scenarios:** Test expectation: none. This is a review unit, and its findings carry their own tests.
- **Verification:** both verdicts are posted on #746, and every in-scope finding is fixed with CI green.

---

## Verification Contract

| Gate | Command or check | Applies to |
| --- | --- | --- |
| Local CI mirror | `scripts/hooks/pre-push` | every PR |
| Markdown | `markdownlint-cli2` on changed `.md` files (pre-push runs it) | PR1, PR2, PR4 |
| Harness tests | `bats .claude/skills/spec-refresh/backtest/tests` | PR3 onward; CI runs it when the directory exists |
| Release scripts | `bats scripts/release/tests` | PR5, and U8 fixes that touch `scripts/release/` |
| Expected outcomes | `.claude/skills/spec-refresh/backtest/score.py --check-expected` | PR3, and any PR4 correction |
| Isolation | U4's in-container probes | PR3, before any full run |
| Backtest bar | `.claude/skills/spec-refresh/backtest/run.sh all --runs 3`, then `score.py`, showing zero wrong | PR4 |
| Reviews | `ce-code-review` (PR2 to PR5); `/devex-review` (PR3); security audit (PR3, PR5, U8); none for PR1 | per PR |

---

## Definition of Done

- PR1 is merged to `dev`. PR2 to PR4 are merged into #746's branch, and PR5 too when it exists, each after its reviews
  with CI green.
- `report.md` in the prime checkout's `.context/backtest/` and a comment on #746 show zero wrong across every run of all
  33 cases. The report lists rule-origin cases, reversals, unneeded stops, naming differences, held-out cases, and the
  measured cost.
- The rehearsal's results are in the report.
- #746 carries a `ce-code-review` verdict and a security-audit verdict, with every in-scope finding fixed.
- No container, image, target directory, or scratch clone from the runs is left behind. Abandoned harness code from
  approaches that did not work is gone from the diff.
- Brett has been told the outcome. #746 still waits on his review and merge.

---

## Appendix

### Corpus

"Vendor-only" means the squash changed only the three vendored files. Rule-origin cases are #409 and #764.

| PR | Merged | Squash | Layout at base | Record at base | Files | Kind |
| --- | --- | --- | --- | --- | --- | --- |
| #124 | 2026-09-04 | `8d91cd69` | single crate | no | 3 | vendor-only |
| #127 | 2026-09-15 | `03c302ed` | single crate | no | 3 | vendor-only |
| #166 | 2026-09-17 | `fa6e9dd2` | single crate | no | 3 | vendor-only |
| #219 | 2026-09-24 | `57dbc166` | workspace | no | 3 | vendor-only |
| #252 | 2026-10-01 | `309ddc17` | workspace | no | 48 | decisions |
| #258 | 2026-10-04 | `02aa43d3` | workspace | no | 3 | vendor-only |
| #327 | 2026-10-08 | `c9ca1fdf` | workspace | no | 3 | vendor-only |
| #366 | 2026-10-26 | `679ae167` | workspace | no | 11 | decisions |
| #409 | 2026-10-30 | `625428d0` | workspace | yes | 57 | decisions, rule-origin |
| #456 | 2026-10-30 | `4b5b037e` | workspace | yes | 3 | vendor-only |
| #466 | 2026-11-01 | `fc76f890` | workspace | yes | 3 | vendor-only |
| #474 | 2026-11-03 | `cf57d894` | workspace | yes | 18 | decisions |
| #523 | 2026-11-06 | `bcd8006e` | workspace | yes | 47 | decisions |
| #532 | 2026-11-06 | `d91b7b2f` | workspace | yes | 4 | decisions |
| #539 | 2026-11-08 | `d5f2b9e2` | workspace | yes | 3 | vendor-only |
| #547 | 2026-11-09 | `5201231a` | workspace | yes | 8 | decisions |
| #552 | 2026-11-10 | `f57e8dfc` | workspace | yes | 19 | decisions |
| #563 | 2026-11-12 | `225510f2` | workspace | yes | 20 | decisions |
| #573 | 2026-11-13 | `e8729e1a` | workspace | yes | 4 | decisions |
| #583 | 2026-11-21 | `ba14ee79` | workspace | yes | 66 | decisions |
| #604 | 2026-11-22 | `89a0470d` | workspace | yes | 3 | vendor-only |
| #626 | 2026-11-24 | `e203abdd` | workspace | yes | 3 | vendor-only |
| #630 | 2026-11-25 | `66c935d4` | workspace | yes | 3 | vendor-only |
| #638 | 2026-11-26 | `6aa3a696` | workspace | yes | 3 | vendor-only |
| #692 | 2026-12-02 | `a5d66853` | workspace | yes | 3 | vendor-only |
| #709 | 2026-12-05 | `166db03e` | workspace | yes | 23 | decisions |
| #719 | 2026-12-07 | `b298151f` | workspace | yes | 3 | vendor-only |
| #734 | 2026-12-09 | `949a5fef` | workspace | yes | 3 | vendor-only |
| #741 | 2026-12-14 | `1eb05480` | workspace | yes | 40 | decisions |
| #764 | 2026-12-19 | `376cbfdf` | workspace | yes | 70 | decisions, rule-origin |
| #794 | 2026-12-22 | `8d3b423a` | workspace | yes | 3 | vendor-only |
| #796 | 2026-12-30 | `add5714c` | workspace | yes | 4 | decisions |

### Sources

- **Skill under test:** `.claude/skills/spec-refresh/` on `feat/unattended-spec-refresh` at `8c72391b`.
- **Its plan:** `docs/plans/2026-12-03-2227-feat-unattended-spec-refresh-release-plan.md`, U5 (the skill had no tests).
- **Decision guide:** `docs/research/2026-12-03-spec-refresh-decision-guide.md`, the triage record for #124 to #692.
- **The runbook body:** `scripts/open-spec-refresh-pr.sh` builds it from `scripts/diff-x-openapi-spec.sh` and
  `scripts/endpoint-decisions.sh covered`.
- **Spec fetch:** `scripts/refresh-x-openapi.sh` fetches `https://api.x.com/2/openapi.json` with no override, which is
  why KTD3 stubs `curl`.
- **The reversal:** #462 (`0496de91`) removed #409's `broadcasts end`, chat send, remove, mute, and unmute commands, and
  `mutes add --message`. The library shortcuts stayed.
- **Prior art in `docs/solutions/`:**
  - `developer-experience/eval-driven-skill-refresh-discipline.md`;
  - `developer-experience/replay-transcript-tool-calls-through-old-and-new-guard-hooks.md`;
  - `design-patterns/generated-pr-body-as-execution-runbook-for-background-agents.md`.
- **Container firewall pattern:** the reference devcontainer in `anthropics/claude-code`,
  `.devcontainer/init-firewall.sh`.
- **Budget estimate, replaced by U6's measurement:**
  - one full case takes about 60 to 90 minutes (agent work, review round, build, and gates);
  - one decision run takes about 10 to 20 minutes;
  - 33 full cases plus 66 decision-only runs come to about 44 to 72 hours sequentially, or 11 to 18 hours at four at a
    time.

## Review log

- 2026-12-30: plan written.
- 2026-12-30: `/compound-engineering:ce-doc-review` started (round 1 of 1).
