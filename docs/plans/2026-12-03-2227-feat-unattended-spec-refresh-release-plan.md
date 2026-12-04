---
title: Unattended spec-refresh release - Plan
type: feat
date: 2026-12-03
artifact_contract: ce-unified-plan/v1
product_contract_source: ce-plan-bootstrap
execution: code
---

# Unattended spec-refresh release - Plan

## Goal Capsule

- **Objective:** Every change X makes to its published OpenAPI spec reaches users as a released `xr` and `xdk-rs`
  (crates.io, a GitHub Release, the Homebrew tap) within a few hours, with nobody involved. Any refresh that needs a
  person's judgment stops where Brett can see it.
- **Means:** a Claude cloud scheduled task, started by the drift workflow, reconciles the refresh PR, merges it to
  `dev`, and releases that one refresh by cherry-pick onto `main`. GitHub Actions does the steps a cloud session cannot
  (KTD1, KTD2, KTD3, KTD6).
- **Authority:** the Key Decisions and session-settled KTDs below, then
  `docs/research/2026-12-03-spec-refresh-decision-guide.md` (the decision guide, committed beside this plan) for how
  refreshes have been triaged, then `RELEASES.md` and `AGENTS.md` as this plan amends them, then the implementer's
  judgment.
- **Execution profile:** Deep. One PR to `dev` from a feature branch, squash-merged like any other. The automation runs
  only after a normal release carries that PR to `main`, because scheduled workflows, the release scripts, and the
  agent's skill all run from `main` (KTD13).
- **Stop conditions for the implementer:** stop and ask Brett before changing a ruleset in `.github/rulesets/`, before
  any change that would send a request to X beyond the unauthenticated spec fetch, and when U1's dry run shows the
  changelog generator cannot leave a shipped refresh out of the next normal release without changing how normal releases
  pick their PRs.
- **Who finishes:** `ce-work` builds U1 to U8 in one PR. Brett merges it, carries it to `main` with a normal release,
  does the setup in Operational / Rollout Notes, watches the trial runs, and switches the trial off.

---

## Product Contract

### Summary

Make the spec-refresh path run end to end without a person: hourly drift detection starts a cloud agent, the agent
reconciles and merges the refresh, and each merged refresh ships alone as a patch release (or a minor when it adds a
command). The plan adds release tooling that can ship one refresh out of a `dev` that holds other unreleased work, a
repo skill that carries the agent's procedure and authority, workflows that start the agent and push the tags, and the
cloud environment and task setup. A trial setting keeps the merge to `main` and the tags manual until Brett turns it
off.

### Problem Frame

X publishes OpenAPI changes often and without versioning them. Today the spec-drift workflow vendors each change into a
refresh PR once a day, and Brett then launches a local slot to triage it, merges it, and later cuts a release that
bundles several refreshes with other `dev` work. Of the 25 refreshes from #124 to #692, 16 needed no code at all, yet
each still waited on Brett, and releases have carried refreshes in batches with other `dev` work (4.9.0 carried four).
The result is that `xr` and `xdk-rs` trail X by a day or more, and Brett spends time on mechanical steps.

The record of past refreshes (the decision guide) shows the judgment involved follows stable rules: which drift needs
code, when an endpoint gets a command, how a change is filed in the changelog, and when to stop. That makes unattended
operation possible. Two things block it today: the release tooling only knows how to ship all of `dev` at once, and the
repo's docs reserve every decision for a person.

### Requirements

**Detection and start**

- R1. Drift between the vendored spec and X's published spec is checked at least hourly, and becomes the single refresh
  PR to `dev`.
- R2. Each content change a scheduled drift run makes to the refresh PR starts one agent run within minutes, and a
  schedule retries at least every six hours so a missed start is picked up. A re-vendor the agent dispatches starts no
  run (KTD8).
- R3. While an agent run holds the refresh PR, the drift workflow neither rewrites the PR nor starts another run. A hold
  with no progress for four hours counts as abandoned and the next run takes it over.

**Reconciliation**

- R4. The agent reconciles a refresh against X's current spec, by the guide's two modes: a vendor-only refresh end to
  end, and a refresh that needs code as far as its stop conditions allow.
- R5. The agent sends no request to X other than the unauthenticated spec fetch, so the live smoke and multi-app gates
  never run unattended.
- R6. The agent records an `endpoint-decisions.json` entry itself only under the guide's precedent rule (§4), marked as
  agent-decided.
- R7. The agent may ship an `xdk-rs` break that X forced, as a minor of the library's version, when a replacement API
  exists, and stops when none exists.

**Release**

- R8. Every merged refresh ships alone: its squash commit is cherry-picked onto a release branch cut from `main`, and
  the release carries no other `dev` PR.
- R9. Each refresh release raises `xr` by at least a patch, and raises `xdk-rs` whenever its changelog block has
  entries.
- R10. The changelogs of a refresh release list only that refresh, and the next normal release lists every `dev` PR the
  refresh release left out and none it shipped.
- R11. The merge of the release PR to `main` and the tag push run in GitHub Actions with a token that can bypass
  `main`'s review. The agent never holds that token.
- R12. After the release publishes, its backport to `dev` is opened and merged before the next refresh starts.

**Stops and control**

- R13. A run that meets a stop condition (guide §6, as amended in U5) turns the refresh PR into a draft with the
  question and a recommendation under Open decisions, comments on it, prefixes its title with `[needs Brett]`, opens an
  issue assigned to Brett, and holds all further refresh work until Brett clears it. Once the refresh PR has merged it
  cannot be drafted, so a stop then comments on the merged refresh PR and on the open release PR, if any, prefixes
  their titles the same way, and its issue carries the hold (KTD8). Every
  stop tells Brett how to answer, how to clear the hold, and how to start the next run without waiting for the schedule
  (U5).
- R14. A trial setting, on by default, has the agent prepare the release PR and stop before the merge to `main` and the
  tags. Switching it off enables full release with no code change.

**Documentation**

- R15. `AGENTS.md`, `CONCEPTS.md`, `RELEASES.md`, and the spec-drift workflow's header describe the unattended path and
  the agent's authority, replacing "a human reviews and merges" and "only a person adds it".

### Key Decisions

- **Every refresh ships alone, as a patch at minimum.** Keeps `xr` within hours of X. (session-settled: user-directed —
  chosen over the guide's rule of releasing alone only when an operation moves: Brett wants to keep pace with X and
  welcomes patch releases.) Governs R8, R9.
- **No live X calls in unattended runs.** (session-settled: user-approved — chosen over running smoke and multi-app with
  dedicated keys in the cloud: the X API is pay-per-use.) Governs R5.
- **The agent may decide endpoints that match a precedent.** (session-settled: user-approved — chosen over routing every
  decision to Brett: every past proposal was decided as recommended.) Governs R6.
- **The agent may ship X-forced `xdk-rs` breaks when a replacement exists.** (session-settled: user-approved — chosen
  over stopping on every break: the bump rule already settles the version.) Governs R7.
- **The agent merges refresh-only releases to `main` as a standing delegation.** (session-settled: user-approved —
  chosen over Brett merging `main`: delegated once already for 4.9.1.) Governs R8, R11.
- **A stop drafts the PR, comments, and opens an issue for Brett.** (session-settled: user-approved — "good enough for
  now", chosen over a push notification alone.) Governs R13.
- **A trial period precedes full release.** (session-settled: user-approved — chosen over full release from the first
  run.) Governs R14.

### Success Criteria

- A vendor-only refresh in full mode is a published GitHub Release within four hours of the hourly drift check that
  first saw it.
- Ten consecutive vendor-only refreshes in full mode release with no human action.
- No run where two agent sessions acted on one refresh PR, and no refresh release whose changelog lists a PR other than
  its refresh.

### Scope Boundaries

- No migration of the live smoke and multi-app gates from OAuth1 to OAuth2. They stay manual and never run unattended
  (R5).
- No change to how `xr` picks among stored apps.
- No rewrite of a code refresh for `main` when its cherry-pick does not apply. That refresh waits for Brett's next
  normal release (R13).
- No change to normal overlay releases beyond what keeps them correct after a refresh release (R10).
- Considered and not built: an automatic rollback of a bad unattended release. `RELEASES.md` § Rollback stays a manual
  procedure, since a rollback re-points users and should be a person's call. A bad unattended release would change that.
- Considered and not built: a metrics dashboard for lag. The GitHub Release timestamps and the drift workflow's run
  history already show it. Repeated misses of the four-hour criterion would change that.
- Considered and not built: a refusal in `cut-release-branch.sh` while a refresh release PR is open. `drift.sh`'s gate 0
  already refuses a normal cut until a refresh release's backport merges, and U7 documents the open-PR check. A normal
  release cut beside an open refresh release would change that.
- Considered and not built: a separate push channel for stops, such as email for Brett's own updates or an Actions
  failure per hold. A stop marks the PR's title and comments on it, beside its issue (Key Decisions, R13), which Brett
  chose over both.
- Considered and not built: a release-gate refusal of crate code a refresh changed. A Mode 2 refresh changes crate code
  by design, its one `ce-code-review` round (KTD12) and `dev`'s required checks review it, and the code runs in
  `release.yml` only after the tags exist. U4's gate refuses only the paths that run with the bypass token or set the
  agent's authority (`.github/`, `scripts/`, `.claude/`). A refresh release that ships wrong crate code would change
  that.

#### Deferred to Follow-Up Work

- Move the live smoke and multi-app gates off OAuth1 before X retires it on 2027-01-31.
- Bring `/devex-review` to cloud runs, if Brett wants the second review back.
- Update the solutions doc
  `conventions/a-spec-refresh-changelog-bullet-says-what-the-refresh-changes-not-that-the-spec-moved.md` once U7's
  `AGENTS.md` change lands: it leaves a refresh's `xurl-rs` block empty when nothing a user sees changed, which KTD11
  overrides for refresh releases. The solutions repo is outside this PR.

---

## Planning Contract

### Key Technical Decisions

- KTD1. **A Claude cloud scheduled task runs the agent, and GitHub Actions does the privileged steps.**
  (session-settled: user-directed — chosen over a cron job on Brett's dev server: Brett wants it hosted.) Cloud sessions
  refuse GraphQL and tag pushes, so the agent uses the REST API and the PR routes the proxy names
  (`/pulls/{n}/ccr/ready_for_review`, `/ccr/convert_to_draft`), and Actions pushes the tags.
- KTD2. **The drift workflow starts the task through the task's API trigger, and a six-hourly schedule on the same task
  is the backstop.** (session-settled: user-approved — chosen over a GitHub `pull_request` trigger: the agent's own
  pushes to `spec-refresh` would fire `synchronize` and start a second session.) The workflow fires only after a
  schedule run creates the PR or changes its content, passing the PR number as fire text. The task's prompt tells the
  agent to read that number and confirm it through the API.
- KTD3. **A refresh release cherry-picks the refresh's squash commit from `dev` onto `release/v<version>-spec-refresh`
  cut from `origin/main`.** This uses `RELEASES.md` § "Exception: cherry-pick". The reason it records under Project
  specifics is that `dev` holds unreleased work a refresh release must not ship. Before it cuts the branch, the run
  compares `scripts/normalize-x-openapi.sh` output for the vendored spec on `origin/main` and at the squash commit's
  parent on `dev`. When they differ, a spec change on `dev` that `main` lacks sits under this refresh, such as an
  earlier refresh Brett cleared without releasing, and the run stops with `earlier-refresh-unreleased`, naming the `dev`
  PRs that changed `crates/xdk/vendor/` since `main`'s spec. When they match, the vendored files cannot conflict in the
  pick. This replaces the guide's Mode 1 step 8 rule of taking the refresh's side of conflicting vendored files: that
  rule would ship the earlier refresh's spec without its code and outside its changelog, and the guide's claim that the
  gates catch it is its own inference [I], which no gate covers for a field X stopped sending.
- KTD4. **`generate-changelog.py` gains a PR filter for `--from-dev-prs`, used for both crates and for `--bump`.** The
  filter keeps only the named PRs from the window the generator already computes. For the next normal release, the
  window already drops every PR the changelog lists outside the new section (`listed_before`), and the backport copies
  the refresh release's sections into `dev`. It does not yet reach far enough back: `carried_over_pr_numbers` carries
  only the PRs merged between the previous two backports, so after two refresh releases in a row, a `dev` PR merged
  before the first one would drop out of every changelog. The carried-over window therefore reaches back past
  consecutive refresh-only releases to the backport of the last release that carried all of `dev`, and `listed_before`
  still removes what shipped. Running git-cliff on the cherry-pick branch instead was rejected: the crate changelogs and
  the bump rules are built on `--from-dev-prs`, and a second path would drift.
- KTD5. **Scripts the agent runs call GitHub over REST only.** In a cloud session `gh release view`, `gh pr list`, `gh
  pr create`, and `gh repo view` fail with HTTP 403 ("GitHub GraphQL is not available from Claude Code sessions"), while
  `gh api` and `gh run list` work. `scripts/sync-dev-after-release.sh` and `scripts/release/postflight.sh` move to `gh
  api` equivalents, which behave the same on a laptop.
- KTD6. **A new workflow, `.github/workflows/spec-refresh-release.yml`, merges the release PR and pushes the tags.** It
  holds a fine-grained token that can bypass `main`'s review. (session-settled: user-directed — chosen over reusing
  `CI_RELEASE_TOKEN`.) It runs only on `main`, only for an open PR from `release/v*-spec-refresh` to `main` that carries
  the `spec-refresh-release` label and green required checks, and it refuses an agent-started run while the trial
  setting is on (KTD10). `main`'s ruleset gives its admin bypass `bypass_mode: always` over every rule in the ruleset
  (`.github/rulesets/protect-main.json`), so a token that bypasses the review also skips the required checks and the
  rule that a head be current with `main` (`strict_required_status_checks_policy`). The gate therefore enforces both
  itself: it reads the required checks from the live ruleset (`repos/{o}/{r}/rules/branches/main`), not a copied list,
  and refuses a head that is behind `main` (U4). Conflict call-out: `tag-release.sh` reads the runs of every repository
  Brett owns before it tags, and a fine-grained token grants the same permissions on every repository it covers. One
  token would therefore need write access everywhere. The plan keeps the settled bypass token limited to `xurl-rs`
  (`RELEASE_TAG_TOKEN`) and adds a read-only token for the runner check (`RUNNER_CHECK_TOKEN`: Actions read and Metadata
  read on all of Brett's repositories).
- KTD7. **`tag-release.sh` leaves its own workflow run out of the runner check.** Inside Actions it skips the run named
  by `GITHUB_RUN_ID`. Without that, its own in-progress run would make it refuse every time with `runners-busy`. The
  workflow retries a `runners-busy` refusal a bounded number of times (three, five minutes apart) before failing, since
  an hourly drift run can overlap.
- KTD8. **The hold on a refresh PR is a label plus a claim comment.** The run adds `spec-refresh:agent-running` and
  posts a claim comment with its session URL. Each claim, progress, and stop comment opens with a fixed marker line, the
  way the drift workflow marks its own comment (`<!-- spec-drift-pr-comment -->`): `<!-- spec-refresh:claim -->`,
  `<!-- spec-refresh:progress <phase> -->`, or `<!-- spec-refresh:stop <reason> -->`. The skill lists the phases
  (`claimed`, `reconciled`, `merged`, `release-pr`, `dispatched`, `published`, `backported`, `released`) and the stop
  reasons as closed sets. Only marked comments authored by the account the task acts as count: the repository is public,
  so anyone can post a comment that reads like a claim, and the task acts as Brett's account, so a comment Brett writes
  by hand is never read as a claim. When two claims exist, the earliest one posted since the hold was last abandoned
  wins and the other run exits. The run posts a progress comment at each phase, through the release and backport. A hold
  whose newest claim or progress comment is more than four hours old is abandoned (R3). One script,
  `scripts/release/spec-refresh-hold.sh` (U6), applies these rules for both readers: the agent at run start and the
  drift workflow's stall alarm, so the marker, author, earliest-claim, and four-hour rules have one implementation and
  one bats suite. A stop swaps the label for `spec-refresh:needs-brett`. A stop after the refresh PR has merged puts
  that label on the stop's issue instead, since the closed PR is no longer read. The drift workflow's schedule path
  stands down while the open refresh PR carries either label or any open issue or PR carries `spec-refresh:needs-brett`,
  and every run makes the same check before it takes any work, pending work included (R13, KTD14). Brett clears a hold
  by removing the label from the PR or by closing the stop's issue. An open issue labeled `spec-refresh:needs-brett` is
  also the off switch: it holds every run and the drift workflow's schedule path until it closes. Its
  `workflow_dispatch` path, which the agent uses to re-vendor, ignores the labels and never fires the task.
- KTD9. **The agent's procedure lives in a repo skill, `.claude/skills/spec-refresh/`.** The refresh PR's body shrinks
  to the PR's own data (drift detail, covered operations) and a pointer to the skill. The task's prompt is short and
  names the skill. The procedure is then reviewed in PRs like code, and cloud sessions load repo skills from the clone.
  The guide stays in `docs/research/` on `dev` as evidence, and `guard-main-docs` keeps it off `main`, so the skill
  carries the rules itself.
- KTD10. **The trial setting is a repository Actions variable, `SPEC_REFRESH_RELEASE`, with values `trial` and `full`.**
  An unset variable means `trial`. The agent reads it through the API and, in trial, stops before dispatching the
  release workflow, with an issue telling Brett the release PR is ready. The issue gives the one command that finishes
  the release, with the PR number filled in,
  `gh workflow run spec-refresh-release.yml --ref main -f pr=<n> -f manual=true`, and says the next run backports the
  release once it publishes, so Brett has nothing else to run. The workflow enforces it too: in trial it runs only when
  started with its `manual` input, which Brett sets and the agent's procedure never does.
- KTD11. **Every refresh carries its own changelog bullets.** The `xurl-rs` block always takes a `### Changed` bullet
  that the vendored spec moved, so `--bump` has an entry and `xr` moves (resolves the guide's Q1). The bullet names the
  upstream revision and what the refresh adds or changes for an `xr` user, such as the operations raw mode reaches, and
  says so when nothing else changed, since `AGENTS.md` § Spec-refresh PRs asks each bullet for a change a user can
  observe. The `xdk-rs` block always takes its `### Changed` bullet for the `API_SPEC_*` constants, since each refresh
  ships alone (resolves Q2). Commands, fixes, and breaks add their own entries, which can raise the bump to a minor.
- KTD12. **A refresh that needs code gets one `ce-code-review` round, in a subagent that has not seen the build.**
  (session-settled: user-approved — chosen over also running `/devex-review`, which the cloud environment lacks.)
- KTD13. **The work ships as one PR to `dev`, and nothing runs until a normal release carries it to `main`.** Scheduled
  workflows run from `main`, a release branch cut from `main` uses `main`'s scripts, and a cloud session most likely
  clones the default branch (Deferred to Implementation). Until that release, the drift workflow keeps its daily
  schedule and nothing fires the task, so every intermediate state is safe.
- KTD14. **The agent finishes pending work before it takes a new refresh.** Each run first checks for a
  `spec-refresh:needs-brett` hold (KTD8) and exits while one stands, so a stop after the merge holds the release it
  stopped instead of the next run finishing it. It then checks for an open release PR from `release/v*-spec-refresh`, a
  merged refresh PR that still carries `spec-refresh:agent-running` (auto-merge can land after the session that enabled
  it has ended, and the hold lifts only after the backport), a refresh release PR that merged to `main` while its tags
  were not pushed (the release workflow merged and `tag-release.sh` then failed; the run finishes it by dispatching the
  workflow again, which takes U4's `tag-only` path, or in trial by the command the stop's issue gives), a refresh
  release whose tags are pushed but whose backport has not merged, and a release workflow still running. The run exits
  while the run that merged that refresh still holds it (its newest claim or progress comment on the merged refresh PR
  is under four hours old, KTD8), while a release workflow runs, or while a trial release PR waits for Brett's `manual`
  dispatch. Otherwise it completes the pending work, and only then reads the refresh PR. That covers crashed runs and
  the trial, where Brett finishes the release by hand, and keeps a second refresh release from being cut from the same
  `main`, under the same version, while one is in flight.
- KTD15. **The agent merges every PR it merges through GitHub's auto-merge, never a direct merge.** The cloud session
  acts with Brett's admin role, which the `dev` and `main` rulesets let bypass required checks, so a direct REST merge
  could land a red PR. Auto-merge (the proxy's `/pulls/{n}/ccr/auto_merge` route) waits for the required checks. This
  covers the refresh PR and the backport. The release PR's merge belongs to U4, whose gate checks the same.

### High-Level Technical Design

The path from X publishing a change to the backport merging:

```mermaid
sequenceDiagram
  participant X as api.x.com
  participant D as spec-drift.yml (hourly, on main)
  participant PR as refresh PR (spec-refresh to dev)
  participant T as Cloud task (spec-refresh skill)
  participant R as spec-refresh-release.yml
  participant P as release.yml, release-lib.yml, tap, finalize-release
  D->>X: fetch openapi.json (unauthenticated)
  D->>PR: open or update (signed commit)
  D->>T: POST /fire with PR number
  T->>PR: claim hold, reconcile, push
  T->>PR: squash-merge to dev
  T->>T: cut release/vX-spec-refresh from main, cherry-pick, bump, changelogs, gates
  T->>R: open release PR, dispatch workflow (full mode only)
  R->>R: verify PR, merge to main, tag-release.sh
  R->>P: tag push starts the release chain
  P-->>T: finalize-release flips latest
  T->>T: sync-dev-after-release.sh, merge backport, release hold
```

The labels on the refresh PR, which the drift workflow and every run read:

```mermaid
stateDiagram-v2
  [*] --> Open: drift workflow opens PR
  Open --> Held: run claims (agent-running)
  Held --> Held: progress comments
  Held --> Open: hold older than 4h, next run reclaims
  Held --> NeedsBrett: stop condition (needs-brett, draft, issue)
  NeedsBrett --> Open: Brett resolves and removes label
  Held --> Merged: squash-merge to dev
  Merged --> [*]: release, backport, hold released
```

The decisions one run makes, in order:

```mermaid
flowchart TB
  A[Run starts: fire text or schedule] --> A2{Any open issue or PR with needs-brett?}
  A2 -->|yes| Z
  A2 -->|no| B{Pending merge, release, or backport?}
  B -->|yes| B2{Held by its run, still running, or awaiting Brett?}
  B2 -->|yes| Z
  B2 -->|no| C[Finish it]
  B -->|no| D{Open refresh PR?}
  C --> D
  D -->|no| Z[Exit]
  D -->|yes| E{Earliest claim, or hold abandoned?}
  E -->|no| Z
  E -->|yes| F[Re-fetch upstream; re-vendor through the workflow if it moved]
  F --> G{Classify: vendor-only?}
  G -->|yes| H[Mode 1 checks]
  G -->|no| I[Mode 2: build, review]
  H --> J{Stop condition?}
  I --> J
  J -->|yes| S[Draft, comment, issue, needs-brett]
  J -->|no| K[Merge to dev; cut release branch; cherry-pick]
  K --> L{Main's spec matches the refresh's parent, pick clean, and gates green?}
  L -->|no| S
  L -->|yes| M{SPEC_REFRESH_RELEASE is full?}
  M -->|no| N[Issue: release PR ready; release hold]
  M -->|yes| O[Dispatch release workflow; wait; backport; release hold]
```

### Implementation Constraints

- Commits and PR bodies carry no AI attribution, and PR bodies follow `.github/pull_request_template.md` (`RELEASES.md`
  § PR body).
- Workflow files pin actions by commit SHA and put a literal token first in each concurrency key, as `spec-drift.yml`
  does.
- Tests for release scripts are bats suites under `scripts/release/tests/`, which CI's `Release scripts` job runs with
  `bats scripts/release/tests`.
- The agent never pushes with `--no-verify`, and runs `scripts/hooks/pre-push` by hand before each push, since a fresh
  clone has no `core.hooksPath`.

### Risks & Dependencies

| Risk | Mitigation |
| --- | --- |
| The task's `/fire` endpoint ships under a dated beta header and may change. | A failed fire only warns in the drift workflow. The six-hourly schedule picks the PR up (KTD2). |
| The task stops starting (an expired trigger token, a deleted or paused task, an account limit), and the six-hourly backstop runs inside that same task, so refresh PRs sit with no run and no signal. | The drift workflow's scheduled run fails, which GitHub emails to Brett, once refresh work has stalled for eight hours with nobody told (U6 step 7). |
| The task acts as Brett's account, and GitHub sends no notification for a user's own activity, so a stop's draft, comment, issue, and self-assignment can reach no inbox. | A stop prefixes the PR's title with `[needs Brett]` and comments on it, so the stop shows in Brett's pull request list without a notification (R13), and the Definition of Done's trial stop checks the title. A failed workflow run notifies its actor regardless, which is why the release workflow's refusals (U4) and the stall alarm (U6) use failures and `GITHUB_TOKEN` issues. |
| Auto mode in cloud runs may block an action, such as dispatching the release workflow, and leave the run waiting for approval. | The trial runs show which actions block. A run waiting for approval posts nothing, so its hold goes stale: the next run takes the work over after four hours (R3), and the stall alarm fails the drift workflow after eight (U6 step 7). |
| A code refresh that cannot cherry-pick blocks every later refresh release until Brett's next normal release, since later refreshes need its code. | The stop opens an issue naming the blocker. Brett can cut a normal release to clear it. |
| A cloud session may clone a branch other than `main`, or run before the skill reaches `main`. | The task prompt checks for the skill, and when it is missing, exits with an issue rather than improvising. |
| `RELEASE_TAG_TOKEN` can bypass `main`'s review. | It lives only in Actions secrets and is limited to `xurl-rs`. The workflow merges only a PR that passes the KTD6 checks. |
| Daily patch releases add many versions on crates.io and many tap bumps. | Accepted (Key Decisions). |
| A cloud run may end before the release chain (builds, publishes, the tap's run, `finalize-release`) finishes. | The next start finishes the pending release and backport (KTD14). With no new refresh, that start is the six-hourly schedule. |
| The pre-push hook's Windows cross-clippy step may not run in the cloud image. | Find out during the trial. CI's Windows check covers it, and the skill names the steps the cloud skips. |

### System-Wide Impact

- **Release cadence:** crates.io, GitHub Releases, and the Homebrew tap (`brettdavies/homebrew-tap`'s `update-formula`
  and the `finalize-release` dispatch back) see a release per refresh instead of one per batch.
- **Brett's own releases:** a normal overlay release still works after refresh releases (R10). While a refresh release
  is in flight, Brett's release branch and the agent's both cut from `main`, so the skill waits when a `release/*` PR it
  does not own is open, and Brett should do the same in reverse. Half of that wait is already enforced: `drift.sh`'s
  gate 0 fails a cut while the last release's backport has not reached `dev`, so `cut-release-branch.sh` refuses until a
  refresh release's backport merges. The open release PR half is a check Brett runs, which U7 documents.
- **Account runners:** every refresh release runs the full release matrix on the shared account runners.
  `tag-release.sh`'s runner check (KTD7) keeps it from starting beside other runs.
- **`dev` history:** each refresh adds its squash commit and a backport commit to `dev`, and the changelog windows rely
  on that backport subject (`chore(release): sync dev after <tag>`).

### Deferred to Implementation

- Whether a cloud task session clones `main` or another branch, and so which copy of the skill it loads. The task
  prompt's check (Risks) covers either answer.
- Whether auto mode allows the agent's workflow dispatch, merges to `dev`, and backport merges without a prompt. The
  trial shows it.
- Whether a REST squash-merge with `RELEASE_TAG_TOKEN` passes `main`'s required-review rule through the admin bypass.
  The first `manual` dispatch shows it. If it does not, the workflow needs a ruleset change, which is a stop for the
  implementer (Goal Capsule). The solutions corpus expects it not to: rulesets judge a fine-grained token by its own
  identity, not its owner's admin role
  (`docs/solutions/best-practices/fine-grained-pats-dont-bypass-github-rulesets-2026-04-20.md`).
- Whether a cloud session can read runs in a repository outside the task's list. Postflight's tap gate reads
  `brettdavies/homebrew-tap`'s `update-formula` runs, and the task lists only `xurl-rs`, `agent-skills`, and
  `agentnative-spec`. The first trial release shows it. If the read is refused, `task-setup.md` adds the tap to the
  task's repositories, since a refused read must not pass as a green link.

### Sequencing

U1 to U4 change scripts and workflows that U5's procedure calls, so they come first, and so does U6's hold script, which
U5's run start calls. The rest of U6 depends on U5 for the body's pointer and the label names. U7 records what U1 to U6
built. U8 packages the setup that the rollout uses. All of them ship in the one PR (KTD13).

---

## Implementation Units

### U1. Release one refresh's changelog

- **Goal:** `generate-changelog.py` can build the version section and the bump for a release that carries only named
  PRs, and `RELEASES.md` tells a refresh release to use it.
- **Requirements:** R8, R9, R10.
- **Dependencies:** none.
- **Files:** `scripts/generate-changelog.py`, `scripts/release/preflight.sh`,
  `scripts/release/tests/generate-changelog.bats`
  (new), `scripts/release/tests/preflight.bats`, `RELEASES.md`.
- **Approach:**
  1. Add a repeatable PR-number option that applies with `--from-dev-prs`, `--bump`, and `--audit-sections`, and with
     `--crate`. It narrows the PR list `unreleased_pr_numbers` returns, and refuses a named PR that is not in that list,
     naming it.
  2. Extend the carried-over window back across consecutive refresh-only releases (KTD4). How the generator recognizes
     a refresh-only release, such as a marker in its backport subject or its tag message, is the implementer's choice.
  3. Let preflight's `changelog-sections` gate take the same PR list, so a refresh release's audit reads only its own
     PR and not the other unreleased PRs on `dev`.
  4. In `RELEASES.md` § "Exception: cherry-pick", replace the instruction to run `--from-dev-prs` over every unreleased
     PR with the filtered form for a release that carries a subset. Record the spec-refresh reason under Project
     specifics. Say that the triple-diff's check B (`git diff HEAD..origin/dev`, "no missed picks") lists every
     unreleased `dev` PR on a subset release by design, so a refresh release reads it as the work it leaves for the next
     normal release, not as a missed pick.
- **Patterns to follow:** the existing `--crate` and `--dry-run` option handling in `scripts/generate-changelog.py`. The
  fixture-repository setup and `gh` stub in `scripts/release/tests/tag-release.bats`.
- **Test scenarios:** (the suite builds a scratch repository with `main`, `dev`, tags, and squash commits carrying
  `(#N)`, and a `gh` stub that answers `repos/{o}/{r}/pulls/{n}` from fixture bodies; it catches window and filter
  mistakes but not GitHub's real PR bodies)
  - With dev PRs #10, #11, #12 unreleased and the filter naming #11, the generated `xurl-rs` section lists only #11's
    bullets.
  - `--bump` with the filter naming a PR whose block has only `### Changed` prints a patch; naming one with `### Added`
    prints a minor.
  - `--crate xdk-rs` with the filter lists only that PR's `## Changelog (xdk-rs)` bullets.
  - The filter naming a PR outside the window exits non-zero and names the PR.
  - After a simulated refresh release of #11 (its section in both changelogs and a `chore(release): sync dev after vX`
    commit on `dev`), a normal `--from-dev-prs` run lists #10 and #12 and not #11.
  - With #10 merged first, then refresh releases of #11 and of #13, each with its own backport, a normal
    `--from-dev-prs` run still lists #10, and lists neither #11 nor #13.
  - Preflight's `changelog-sections` gate given #11 passes when #11's body has its sections, even though #10's body has
    none.
  - Without the filter, and with no refresh-only release in the history, output matches the generator's current output
    on the same fixture.
- **Verification:** the bats suite passes, and a dry run against the real repository passes: on a throwaway clone, cut
  `release/v<next>-spec-refresh` from `origin/main`, cherry-pick the newest refresh squash commit on `dev` that `main`
  lacks, and confirm both generated sections name only that PR. If no refresh is unreleased when this runs, rebuild the
  situation from history before any release tag that followed a refresh.

### U2. REST-only GitHub calls in the scripts the agent runs

- **Goal:** `sync-dev-after-release.sh` and `postflight.sh` work in a cloud session (KTD5).
- **Requirements:** R12.
- **Dependencies:** none.
- **Files:** `scripts/sync-dev-after-release.sh`, `scripts/release/postflight.sh`,
  `scripts/release/tests/postflight.bats`, `scripts/release/tests/sync-dev-after-release.bats` (new).
- **Approach:**
  1. In `sync-dev-after-release.sh`, read the release's draft state from `repos/{o}/{r}/releases/tags/{tag}` and open
     the backport PR with a POST to `repos/{o}/{r}/pulls`.
  2. In `postflight.sh`, replace `gh release view` with the same REST read, the backport lookup's `gh pr list --search`
     with a REST search, and lean on the existing `git remote get-url` fallback where `gh repo view` fails.
  3. Keep every output line and exit code the same, so the runbook text that quotes them still holds.
- **Patterns to follow:** the `gh api` calls already in `scripts/release/postflight.sh` and
  `scripts/release/tag-release.sh`.
- **Test scenarios:**
  - The `gh` stub refuses every GraphQL-backed subcommand. The backport script still opens its PR through the REST stub,
    with the title and body it builds today.
  - A draft release read over REST stops the backport with the current error text.
  - Postflight's backport gate finds a merged backport PR through the REST search stub, and fails with the current
    message when none exists.
- **Verification:** the bats suites pass, and in a cloud session `scripts/sync-dev-after-release.sh --dry-run v<last
  tag>` runs to its plan without a 403.

### U3. Runner check that ignores its own run

- **Goal:** `tag-release.sh` can run inside a workflow without blocking on itself (KTD7).
- **Requirements:** R11.
- **Dependencies:** none.
- **Files:** `scripts/release/tag-release.sh`, `scripts/release/tests/tag-release.bats`, `RELEASES.md` (§
  `runners-busy`).
- **Approach:** when `GITHUB_ACTIONS` is set and `GITHUB_RUN_ID` names a run in the listed runs, drop that run from the
  hold list and print it as the calling run. Change nothing else about the check.
- **Patterns to follow:** the existing hold and skip classification in `list_active_runs`, and its printed `skipped run`
  line.
- **Test scenarios:**
  - With only the calling run in progress and `GITHUB_RUN_ID` set to it, the dry run passes and prints the run as the
    caller.
  - With the calling run and another in-progress run, the script refuses with `runners-busy` naming only the other run.
  - Without `GITHUB_ACTIONS`, a run whose id happens to match is still held.
- **Verification:** the bats suite passes.

### U4. The release workflow

- **Goal:** a workflow merges a refresh release PR to `main` and pushes its tags, under the checks in KTD6 and the trial
  gate in KTD10.
- **Requirements:** R11, R14.
- **Dependencies:** U3.
- **Files:** `.github/workflows/spec-refresh-release.yml` (new), `scripts/release/refresh-release-gate.sh` (new),
  `scripts/release/tests/refresh-release-gate.bats` (new), `.github/tool-versions` (a `jaq` pin),
  `scripts/check-workflow-concurrency.sh` if the new workflow needs registering there.
- **Approach:**
  1. `workflow_dispatch` with inputs `pr` (number) and `manual` (boolean, default false).
  2. The gate script takes the PR's JSON, its files, its check runs, the required checks of the live `main` ruleset, how
     far its head is behind `main`, the named refresh PR's JSON and files, the ref, the trial variable, `manual`,
     `main`'s head, and the remote's tags, and answers `merge`, `tag-only`, or a named refusal.
     - `merge` needs the ref to be `refs/heads/main` and the PR to be open, based on `main`, from
       `release/v*-spec-refresh`, labeled `spec-refresh-release`, and not behind `main`, with every required check the
       live ruleset lists green (KTD6).
     - It refuses when `SPEC_REFRESH_RELEASE` is not `full` and `manual` is false (KTD10).
     - The release PR's body opens with `<!-- spec-refresh-release: #<n> -->`, naming its refresh. The gate refuses
       unless #n merged into `dev` from `spec-refresh` with "refresh vendored X API spec" in its title, so the
       agent-written body cannot point the file check at another PR.
     - It refuses, naming the paths, when the PR changes any file outside #n's files and the release carriers
       (`Cargo.toml` and `Cargo.lock` at any depth, the crate changelogs, the completions), so a release PR cannot ship
       code its refresh did not merge (R8).
     - It refuses, naming the paths, when the PR changes any file under `.github/`, `scripts/`, or `.claude/`, even one
       inside #n's files. After the merge the job runs `tag-release.sh` and the `_lib.sh` it sources from the merged
       `main` with both tokens in its environment, and the next run loads its skill from `main`, so a refresh that
       changed them would run code or rules no review saw with the bypass token. None of the 27 refresh squash commits
       on `dev` touched `scripts/` or `.claude/`, and one touched `.github/` (#252, run by hand), so the refusal costs a
       refresh nothing. Such a refresh waits for Brett's normal release, which a person reviews.
     - `tag-only` answers a PR that is already merged when its merge commit is `main`'s head and `v<version>` is not on
       the remote: the merge succeeded and `tag-release.sh` failed, as a `runners-busy` past its retries does, since the
       runner check reads every repository the account owns. A merged PR whose merge commit is not `main`'s head refuses
       with `main-moved`; one whose tag exists refuses with `already-tagged`.

     Keeping the checks in a script lets bats test them.
  3. The workflow reads the PR, its files, its checks, the refresh PR, the live ruleset, and the compare with `main`
     over REST with `RELEASE_TAG_TOKEN`, runs the gate, then, on `merge`, squash-merges with `RELEASE_TAG_TOKEN`. It
     checks out the `main` branch, never the merge commit's bare SHA, since `tag-release.sh` refuses a detached HEAD and
     a `main` that differs from `origin/main` (`main-not-current`), confirms that its head is the merge commit, and runs
     `tag-release.sh` with `GH_TOKEN` set to `RUNNER_CHECK_TOKEN` and git pushing with `RELEASE_TAG_TOKEN`, retrying
     `runners-busy` as KTD7 says. A runner has neither `jaq`, which `tag-release.sh` requires (`require_bin jaq`), nor a
     git identity, which its `git tag -a` needs, so the job installs `jaq` at the version `.github/tool-versions` pins
     and sets `user.name` and `user.email` to `github-actions[bot]` before the script runs. Both would otherwise fail
     after the merge. No workflow verifies a tag's signature, so an unsigned tag from the runner releases as a signed
     one from Brett's machine does.
  4. On any refusal or failure, it comments on the PR and opens an issue assigned to Brett, both naming the step. The
     gate refuses through the shape `tag-release.sh`'s `refuse` prints: an `error[<code>]:` line with the values behind
     it, a `next:` line, and a `see:` line naming a `RELEASES.md` heading per code. The codes form a closed set
     (`wrong-ref`, `pr-not-open`, `wrong-base`, `wrong-head`, `missing-label`, `head-behind-main`, `check-not-green`,
     `trial-needs-manual`, `refresh-not-merged`, `unexpected-files`, `privileged-path`, `main-moved`, `already-tagged`).
     The comment and the issue quote those lines, or `tag-release.sh`'s own, and a token GitHub rejects names the secret
     to rotate. A failure after the merge says the PR merged and the tags are missing, and gives the dispatch that takes
     the `tag-only` path. The job opens the issue and comments with its own `GITHUB_TOKEN` (`issues: write`,
     `pull-requests: write`), since `RELEASE_TAG_TOKEN`'s scopes (Rollout step 2) carry no Issues permission, and an
     issue from `github-actions[bot]` notifies its assignee where one from Brett's own account would not. The issue
     carries `spec-refresh:needs-brett`, so the hold stands whether or not an agent run saw the failure (KTD8).
  5. Concurrency group with a literal leading token and no cancel-in-progress, so two dispatches never race.
- **Patterns to follow:** `.github/workflows/spec-drift.yml` for pinned actions, step summaries, and token use.
  `.github/workflows/release.yml` for dispatching on `main`. `scripts/release/tests/tag-release.bats` for fixtures. CI's
  `Install bats-core` step and `scripts/tool-version.sh` for a pinned install.
- **Test scenarios:** (the suite feeds the gate fixture JSON; it catches guard logic but not GitHub's real merge or
  bypass behavior, which the trial's first dispatch checks)
  - An open PR from `release/v4.9.3-spec-refresh` to `main`, labeled, current with `main`, all required checks green,
    naming a merged refresh PR, ref `main`, variable `full`: `merge`.
  - The same with variable `trial` and `manual` false: refuses, naming the trial setting.
  - The same with variable unset and `manual` true: `merge`.
  - Head `release/v4.9.3` (no `-spec-refresh` suffix): refuses, naming the branch.
  - One required check pending or failed: refuses, naming the check.
  - A check the live ruleset requires that has no run on the head: refuses, naming the check.
  - The head one commit behind `main`: refuses with `head-behind-main`.
  - Ref `refs/heads/dev`: refuses, naming the ref.
  - A closed PR that never merged: refuses.
  - The named refresh PR open, or merged from a head other than `spec-refresh`: refuses with `refresh-not-merged`.
  - A PR that changes the refresh's files plus `crates/xurl-cli/Cargo.toml` and both crate changelogs: `merge`.
  - A PR that also changes a source file the refresh's squash commit did not touch: refuses, naming that file.
  - A refresh whose own files include `scripts/release/_lib.sh`: refuses with `privileged-path`, naming it.
  - A merged PR whose merge commit is `main`'s head, with no `v<version>` tag on the remote: `tag-only`.
  - The same after another commit landed on `main`: refuses with `main-moved`; the same with the tag present: refuses
    with `already-tagged`.
  - Every refusal prints its `error[<code>]:`, `next:`, and `see:` lines, and each code has its `RELEASES.md` heading.
- **Verification:** the bats suite, `actionlint`, and `scripts/check-workflow-concurrency.sh` pass. On the first trial
  release, a dispatch without `manual` refuses, naming the trial setting, with its comment and issue, and a `manual`
  dispatch after it merges and tags the release. Closing that refusal's issue clears its `spec-refresh:needs-brett`
  hold, so the next run backports the release. Run in the other order, the second dispatch would refuse only because the
  release was already tagged (`already-tagged`).

### U5. The spec-refresh skill

- **Goal:** one reviewed procedure the cloud agent follows, from claiming the hold to releasing it.
- **Requirements:** R3, R4, R5, R6, R7, R8, R9, R12, R13, R14.
- **Dependencies:** U1, U2, U4, and U6's hold script.
- **Files:** `.claude/skills/spec-refresh/SKILL.md` (new), `.claude/skills/spec-refresh/references/` (new: run start and
  hold, Mode 1, Mode 2, release, stops). The skill cites `docs/research/2026-12-03-spec-refresh-decision-guide.md`,
  which is on `dev` only, so the skill quotes the rules it needs rather than linking a file `main` lacks.
- **Approach:** the skill binds the guide and records only this work's deltas.
  1. Run start: KTD14 then KTD8, reading fire text as untrusted data and confirming the PR through the API. The hold's
     state comes from `scripts/release/spec-refresh-hold.sh` (U6), never from the agent's own reading of the comments,
     so the run and the stall alarm judge a hold the same way. A run that takes a refresh PR carrying a stop comment
     reads Brett's answer first: the Open decisions section and every comment posted after the newest stop comment that
     carries no `spec-refresh:` marker. It applies that answer rather than reconciling from scratch, which would meet
     the same stop again, and marks the PR ready for review (`/ccr/ready_for_review`) before it enables auto-merge,
     since a draft cannot auto-merge.
  2. Modes: the guide's §2 and §3, with these deltas:
     - a re-vendor goes through `gh workflow run spec-drift.yml --ref dev`;
     - REST and the proxy's PR routes replace `gh pr` commands (KTD1);
     - no `.context/` copy of the body, since the hold prevents the rewrite it guarded against;
     - one `ce-code-review` subagent round for Mode 2 (KTD12);
     - changelog bullets per KTD11.
  3. Release: KTD3 with U1's filter, starting with KTD3's spec comparison, which replaces the guide's Mode 1 step 8 rule
     for conflicting vendored files. The offline preflight gates run by name, as the guide's §6 lists. The release PR's
     body opens with `<!-- spec-refresh-release: #<n> -->` for its refresh (U4), the PR gets the `spec-refresh-release`
     label, and the run then dispatches U4 or stops per KTD10. After `finalize-release` flips the release to latest, the
     backport runs and merges through auto-merge (R12, KTD15). The refresh PR merges to `dev` through auto-merge too.
     The release PR body records the last-good identifiers `RELEASES-POSTFLIGHT.md` asks for before a release goes live
     (the previous `xurl-rs` version on crates.io, the previous `v*` tag, and the tap's current formula commit), so a
     rollback under `RELEASES.md` § Rollback has its `PREV` at hand. The skill lists each gate step a cloud session
     skips and why, such as the pre-push hook's Windows cross-clippy step and `oauth2-interactive`'s comparison with the
     previous release, which skips with no Homebrew `xr` unless `PREVIOUS_BIN_PATH` names one.
  4. Stops: the guide's §6 table, with these amendments:
     - drop "an `xdk-rs` break X forced" when a replacement exists (R7);
     - drop "a decision outside §4" for decisions that match a precedent (R6);
     - add "the skill is missing from the clone", "the release workflow refused or failed", and
       `earlier-refresh-unreleased` (KTD3);
     - read "files outside the refresh's surfaces" to include every file under `.github/`, `scripts/`, and `.claude/`, a
       stop before the merge to `dev`, since U4's gate refuses a release that carries one (`privileged-path`);
     - give each kept stop a kebab-case reason from a closed set, which the stop comment's marker and the issue title
       (`spec-refresh stop: <reason> (#<n>)`) carry;
     - replace the guide's write of the state to `.context/` in the prime checkout, which a cloud session lacks, with
       the issue.

     Every stop's comment and issue state, in this order: the reason and the values behind it; what the run left done
     (merged to `dev` at a commit, release branch pushed, release PR open, tags pushed, release published, backport PR
     open), so Brett knows what not to redo; the question and the recommendation; and the next step, which says how to
     answer (a reply on the refresh PR, or on the issue once that PR has merged), how to clear the hold (remove the
     label, or close the issue), and how to start the next run at once (the task's run-now control, or the `/fire`
     command in `task-setup.md`) rather than wait for the six-hourly schedule. Every stop also prefixes the title of
     each PR it comments on with `[needs Brett]`, keeping the rest of the title, since the drift workflow finds the
     refresh PR by its title phrase. A stop before the merge drafts the refresh PR (R13). A stop after it, such as a
     cherry-pick that does not apply, a failed release gate, a refused or failed release workflow, or a red link in the
     tag chain, comments on the merged refresh PR and on the open release PR, if any, leaves the release branch, the
     release PR, and any pushed tags as they are, and puts `spec-refresh:needs-brett` on its issue (KTD8). The run that
     takes the work after Brett clears it removes the title prefix and finishes the pending release (KTD14).
  5. Endpoint decisions per the guide's §4 rule, with `"by": "agent, on #<N>, per <precedent-id>"` and an
     `### Agent decisions` list in the PR body's Summary.
- **Patterns to follow:** `.claude/skills/run-mutants/SKILL.md` for the shape of a repo skill with references and stop
  rules.
- **Test scenarios:** Test expectation: none — the skill is instructions. The trial runs exercise it, and Definition of
  Done lists the trial outcomes that prove it.
- **Verification:** each guide §6 stop appears in the skill as kept, amended, or dropped, with its reason. A reader can
  follow one vendor-only refresh from fire to backport using only the skill.

### U6. Drift workflow and PR body

- **Goal:** the drift workflow checks hourly, starts the task after a content change, and respects the hold, and the PR
  body points at the skill.
- **Requirements:** R1, R2, R3, R15.
- **Dependencies:** U5 for the body's pointer and the label names. The hold script in step 7 comes before U5, which
  calls it.
- **Files:** `.github/workflows/spec-drift.yml`, `scripts/open-spec-refresh-pr.sh`,
  `scripts/release/spec-refresh-hold.sh` (new), `scripts/release/tests/spec-refresh-hold.bats` (new).
- **Approach:**
  1. Cron becomes hourly at a fixed minute other than 0, beside the daily `0 9 * * *` line, and the endpoint-decision
     trigger report runs only when `github.event.schedule` is the daily line. GitHub delays scheduled runs, so a check
     of the clock's hour could skip the report or run it twice.
  2. The schedule path ends early, with a step-summary line, when the open refresh PR carries
     `spec-refresh:agent-running` or `spec-refresh:needs-brett`, or any open issue or PR carries
     `spec-refresh:needs-brett`. `workflow_dispatch` keeps running (KTD8). The job's permissions gain `issues: read`
     for the issue reads here and in step 7, beside the `contents: read` and `pull-requests: write` it holds.
  3. `open-spec-refresh-pr.sh` writes `changed=true` to `GITHUB_OUTPUT` when it created the PR or changed its content.
  4. A last step, on a schedule run with `changed=true`, POSTs to the task's `/fire` endpoint with the PR number. A
     failure warns and does not fail the job. The warning gives the HTTP status, names the secret and the variable the
     request used (never their values), and says that the six-hourly schedule retries and that the stall alarm (step 7)
     escalates if no run starts. It reads `CLAUDE_SPEC_REFRESH_TOKEN` (secret) and `CLAUDE_SPEC_REFRESH_TRIGGER_ID`
     (variable), and skips with a summary line when either is unset.
  5. The body keeps the marker line, the run link, the files, the drift detail, and the covered operations, and replaces
     the runbook sections with a pointer to `.claude/skills/spec-refresh/SKILL.md`.
  6. The header comment drops "a human reviews and merges the refresh PR" (guide Q10).
  7. A stall alarm runs on every schedule run, whatever the drift result, through
     `scripts/release/spec-refresh-hold.sh --alarm`. The script reads over REST only (KTD5) the open refresh PR, its
     labels, newest commit, and comments, the open issues and PRs labeled `spec-refresh:needs-brett`, the open
     `release/v*-spec-refresh` PRs, and `SPEC_REFRESH_RELEASE`. It counts a comment only when it opens with a KTD8
     marker and its author is the login it is given: the workflow passes `${{ github.repository_owner }}`, the account
     the task acts as, and the skill passes the login `gh api user` returns. It prints the hold's state (`free`,
     `held`, `abandoned`, `needs-brett`, or `stalled`), the winning claim, and the time of the newest marked activity,
     and U5's run start reads the same output. With `--alarm` it fails the job, which GitHub emails to the user who
     last changed the workflow's cron, when all of these hold: `CLAUDE_SPEC_REFRESH_TRIGGER_ID` is set, so setup has
     finished; a refresh PR is open; no open issue or PR carries `spec-refresh:needs-brett`; no
     `release/v*-spec-refresh` PR is open while `SPEC_REFRESH_RELEASE` is not `full`, since a trial release PR waits on
     Brett, who has its issue; and the refresh PR's newest commit and newest marked claim or progress comment from the
     task's account (KTD8) are both more than eight hours old. Eight hours is the six-hourly backstop plus a margin, and
     twice R3's four-hour abandonment. Its `::error title=spec-refresh-stalled::` line names the PR, the time of its
     newest activity, and the next step: check that the task is enabled and its trigger token valid at
     claude.ai/code/routines, start a run with the task's run-now control or the `/fire` command in `task-setup.md`, or
     open an issue labeled `spec-refresh:needs-brett`, which holds the work and silences the alarm. It fails again on
     each hourly run until one of those clears it. The condition sits in a script rather than the workflow because a
     mistake in it is silent in one direction (an alarm that never fires) and hourly noise in the other, and the
     trial cannot produce an eight-hour stall on demand.
- **Patterns to follow:** the existing step-summary and output-variable style in `.github/workflows/spec-drift.yml`.
  `scripts/release/tests/tag-release.bats` for the `gh` stub that answers REST paths from fixtures.
- **Test scenarios:** the workflow and the body script run only in Actions, so `actionlint` and `shellcheck` check
  them and the trial's first refresh exercises the fire and the stand-down. The hold script's bats suite answers `gh
  api` from fixture JSON and a fixed clock; it catches rule mistakes but not GitHub's real comment or label data:
  - newest marked progress comment from the owner three hours old: `held`; five hours old: `abandoned`;
  - a marked claim from another account, and an unmarked comment from the owner, change nothing;
  - two marked claims since the last abandonment: the earlier one wins;
  - an open issue labeled `spec-refresh:needs-brett`: `needs-brett`, and `--alarm` exits 0;
  - newest commit and newest marked activity both nine hours old, trigger variable set: `--alarm` exits non-zero with
    the `::error title=spec-refresh-stalled::` line naming the PR and the time;
  - the same with a newest commit two hours old, or with the trigger variable unset: `--alarm` exits 0;
  - the same with an open `release/v4.9.3-spec-refresh` PR and `SPEC_REFRESH_RELEASE` unset: exits 0; with it `full`:
    exits non-zero;
  - no open refresh PR: `free`, and `--alarm` exits 0.
- **Verification:** `actionlint`, `shellcheck`, and the hold script's bats suite pass. During the trial, a schedule run
  with the hold label present leaves the PR untouched and fires nothing, and a content change fires once.

### U7. Repo docs

- **Goal:** the repo's docs describe the unattended path and the agent's authority (R15).
- **Requirements:** R6, R7, R9, R15.
- **Dependencies:** U1 to U6.
- **Files:** `AGENTS.md`, `CONCEPTS.md`, `RELEASES.md`, `endpoint-decisions.json` (its `$comment` only).
- **Approach:**
  1. `AGENTS.md` § Spec-refresh PRs:
     - the reconciling agent may record a decision that matches a precedent, and only a person changes one or decides
       one without precedent (guide Q5);
     - every refresh takes the bullets KTD11 names (guide Q1);
     - refresh releases ship alone and point to the skill.
  2. `CONCEPTS.md`:
     - Refresh PR, Agent runbook, Reconciling agent, and Endpoint decision lose "for a human to resolve" (guide Q10,
       Q11);
     - Endpoint decision moves its file name and statuses to `AGENTS.md` (Q11);
     - new entries: a refresh release (owned by **Release flow**, related to **Backport**) and the agent hold (related
       to **Refresh PR**).
  3. `RELEASES.md`:
     - § X API changes gains the rule that a field or value X stopped sending is `### Fixed` in `xr` and, when a public
       type changes, a break in `xdk-rs` (guide Q7);
     - a new section, Spec-refresh releases, covers the workflow, the trial variable, and the hold labels, and says a
       normal release waits while a refresh release PR is open or its backport has not merged (System-Wide Impact). It
       gives the check to run before a normal cut, `gh pr list --base main --state open --json number,headRefName`, and
       says that `cut-release-branch.sh` stopping at `drift.sh`'s gate 0 after a refresh release means its backport has
       not merged: wait for the next run to merge it, or run `scripts/sync-dev-after-release.sh <tag>` and merge that
       PR. It names the off switch (KTD8: an open issue labeled `spec-refresh:needs-brett` holds every run and the drift
       workflow), separates it from `SPEC_REFRESH_RELEASE=trial`, which stops only the merge to `main` and the tags, and
       says how to start a run at once;
     - a heading under § Tagging and publishing for each refusal code of `refresh-release-gate.sh` (U4), in the shape of
       § When the cut stops;
     - § Required secrets gains `RELEASE_TAG_TOKEN`, `RUNNER_CHECK_TOKEN`, and `CLAUDE_SPEC_REFRESH_TOKEN`, with scopes
       and rotation.
  4. `endpoint-decisions.json` `$comment` names the `by` format for agent-made entries.
- **Patterns to follow:** the voice and structure of the surrounding sections.
  `crates/xurl-cli/tests/all/recipe_guard.rs` checks the paths `AGENTS.md` names.
- **Test scenarios:**
  - `recipe_guard` passes with the edited § Spec-refresh PRs.
  - `crates/xdk/tests/all/endpoint_decisions.rs` passes with the edited `$comment`.
- **Verification:** markdownlint passes, the guard tests pass, and no doc still says only a person adds a decision or
  that a person merges every refresh.

### U8. Cloud environment and task setup

- **Goal:** the cloud environment and the task can be set up from files in the repo.
- **Requirements:** R2, R4.
- **Dependencies:** U5.
- **Files:** `scripts/cloud/spec-refresh-env.sh` (new), `.claude/skills/spec-refresh/references/task-setup.md` (new).
- **Approach:**
  1. The environment script installs what the skill calls and `scripts/hooks/pre-push` needs, at the versions
     `.github/tool-versions` pins where it lists the tool: the pinned Rust toolchain, `cargo-nextest`,
     `cargo-semver-checks`, `cargo-deny`, `cargo-hack`, `ripgrep`, `jaq`, `yq`, `uv`, `bats`, `shellcheck`,
     `actionlint`, `markdownlint-cli2`, and Vale. It installs no X credentials (R5).
  2. `task-setup.md` holds:
     - the task's prompt;
     - its repositories: `xurl-rs`, `agent-skills` for the canon check and `unslop`, and `agentnative-spec` for the Vale
       rules;
     - the network allowlist: `api.x.com` for the spec fetch, plus the Rust, crates, Python, and npm registries;
     - the two triggers, and the secrets and variables Brett creates;
     - how to start a run at once, after clearing a stop or answering the stall alarm: the task's run-now control, and
       the same `/fire` request the drift workflow sends, written so it reads the token from 1Password rather than from
       the command line.
- **Patterns to follow:** `scripts/dev-setup.sh` for version pins.
- **Test scenarios:** Test expectation: none — setup is checked by running it once in the new environment, below.
- **Verification:** the script runs clean on a fresh cloud environment, and `scripts/hooks/pre-push` then runs to
  completion or names only the steps the skill lists as skipped.

---

## Verification Contract

| Check | Command or evidence | Applies to |
| --- | --- | --- |
| Release script suites | `bats scripts/release/tests` | U1, U2, U3, U4, U6 |
| Real-history changelog dry run | U1's Verification, on a throwaway clone | U1 |
| Workflow lint | `actionlint`, `scripts/check-workflow-concurrency.sh` | U4, U6 |
| Shell lint | `shellcheck` on changed scripts | U2, U3, U6, U8 |
| Docs and guards | `markdownlint-cli2` on changed docs; `cargo nextest run -p xurl-rs --test all recipe_guard::`; `cargo nextest run -p xdk-rs --test all endpoint_decisions::` | U7 |
| Full local mirror | `scripts/hooks/pre-push` | the PR |
| Cloud behavior | U2's dry run of the backport script in a cloud session; U8's environment run | U2, U8 |

## Definition of Done

For the PR (what `ce-work` finishes):

- U1 to U8 are merged to `dev` in one PR, with CI green and the PR body on the repo template.
- Every Verification Contract row passes.
- No abandoned experiments remain in the diff: no unused options, flags, or workflow steps.

For the rollout (what Brett finishes, per Operational / Rollout Notes):

- After Brett's next normal release, `main` carries the skill, the workflows, and the script changes.
- Three trial refreshes each end with a release PR that passes every gate and lists only its refresh, and Brett finishes
  each through the workflow's `manual` dispatch with no edits.
- One trial stop by the agent shows the draft, the `[needs Brett]` title, the comment, the issue, and the drift
  workflow standing down. Labeling a PR `spec-refresh:needs-brett` by hand shows the stand-down alone, since only the
  agent's stop path drafts, retitles, comments, and opens the issue.

---

## Operational / Rollout Notes

1. Merge the PR to `dev`, then cut a normal release so its changes reach `main` (KTD13).
2. Create `RELEASE_TAG_TOKEN`: a fine-grained token on `xurl-rs` only, with Contents read and write, Pull requests read
   and write, and Actions, Checks, and Commit statuses read. Its owner must hold the admin role so it bypasses `main`'s
   review. Save it as a repository secret.
3. Create `RUNNER_CHECK_TOKEN`: a fine-grained token on all of Brett's repositories, with Actions read and Metadata
   read. Save it as a repository secret.
4. Set the repository variable `SPEC_REFRESH_RELEASE` to `trial`: `gh variable set SPEC_REFRESH_RELEASE --body trial`.
   Steps 2, 3, and 6 save each secret with `gh secret set <NAME>`, which reads the value from stdin, so it never appears
   on a command line.
5. Create the cloud environment from `scripts/cloud/spec-refresh-env.sh` and the allowlist in `task-setup.md`.
6. Create the task at claude.ai/code/routines from `task-setup.md`: the prompt, the three repositories, the environment,
   an API trigger, and a schedule every six hours. Save the trigger's token as the secret `CLAUDE_SPEC_REFRESH_TOKEN`
   and its id as the variable `CLAUDE_SPEC_REFRESH_TRIGGER_ID`. Set the variable last: the stall alarm (U6 step 7) stays
   off until it is set.
7. Watch three trial refreshes and finish each release with the `manual` dispatch the trial issue gives (KTD10).
8. Set `SPEC_REFRESH_RELEASE` to `full`: `gh variable set SPEC_REFRESH_RELEASE --body full`.

---

## Review log

- 2026-12-03: plan written, with the decision guide, in 41a0efc. It had one review before it landed, which left no
  record of which skill ran, so this log counts it as none of the three below.
- 2026-12-03: reviews picked, all three, run one after another: `/plan-eng-review` for the release scripts, the gate
  script, the workflow, and their bats suites; `/plan-devex-review` for the skill an agent runs, the setup and rollout
  Brett runs, and the workflow's `manual` dispatch; `/compound-engineering:ce-doc-review` for the process prose and the
  docs U7 rewrites. None skipped.
- 2026-12-03: `/plan-eng-review` round 1 started, on Opus, effort high, as its own process from a clone of the commit
  that adds this line.
- 2026-12-03: `/plan-eng-review` round 1 stopped and discarded at xurl-rs-prime's instruction, before any of its edits
  landed: its process was killed, and its clone and ledger were deleted. Brett's rule runs `/plan-devex-review` before
  `/plan-eng-review`, so the eng round that runs after devex is this plan's one eng round.
- 2026-12-03: order set by Brett, through xurl-rs-prime: `/compound-engineering:ce-doc-review` first, then
  `/plan-devex-review`, then `/plan-eng-review`.
- 2026-12-03: `/compound-engineering:ce-doc-review` round 1 started, `mode:non-interactive`, on Opus, effort high, as
  its own process from a clone of the commit that adds this line.
- 2026-12-03: `/compound-engineering:ce-doc-review` round 1 ended, having reviewed da857b8 (`claude-opus-5-5` only, 645
  s; coherence, feasibility, scope-guardian, security-lens, and adversarial lenses run inline, no cross-model peer):
  review complete, 0 P0, 4 P1, 6 P2, 4 P3. Nine fixes folded in: a stop after the refresh PR merged holds all refresh
  work through `spec-refresh:needs-brett` on its issue (KTD8, U6, the run flowchart); pending work includes an open
  refresh release PR, and a run exits while another run holds it or Brett's `manual` dispatch is awaited (KTD14); only
  the task account's claim and progress comments count, and the earliest claim since the last abandonment wins (KTD8);
  U4 checks out `main` rather than the merge SHA, since `tag-release.sh` refuses a detached HEAD (line 106); the bypass
  item cites the fine-grained-token solution; R2 and KTD2 say only a scheduled drift run fires the task; the trial
  dispatches run without `manual` first, and a hand-applied label shows only the stand-down (U4, Definition of Done);
  and U7's `RELEASES.md` section says a normal release waits on an open refresh release. Its FYI that U8 leaves out
  `cargo-hack` and `ripgrep`, which `scripts/hooks/pre-push` uses (lines 261 and 294), was folded in by the slot.
  Handed to `/plan-devex-review`: the proposed alert for a task that stops starting (U6), and what a stop does once the
  refresh PR has merged (R13). Handed to `/plan-eng-review`: the proposed gate refusal of a release PR that changes
  `scripts/` or `.github/` (U4), and the risk in KTD3's taking the refresh's side of the vendored files. Two P1
  decisions went to Brett through xurl-rs-prime: whether a fine-grained token can merge past `main`'s review (KTD6,
  Rollout step 2), and the agent's admin role being able to merge to `main` directly (R11, KTD15). Decision guide
  unchanged: every fact it checked held.
- 2026-12-03: `/plan-devex-review` round 1 started, on Opus, effort high, as its own process from a clone of the commit
  that adds this line, for three personas: the cloud agent that follows the skill, Brett running the setup and the
  trial, and a developer cutting a normal release after refresh releases.
- 2026-12-03: `/plan-devex-review` round 1 ended, having reviewed 73ead16 (`claude-opus-5-5` only, 776 s; no Outside
  Voice, no cross-model peer): issues open, 0 P0, 4 P1, 8 P2, 5 P3, all folded in; DX 5.4/10 to 7.4/10. P1: every run
  checks for a `spec-refresh:needs-brett` hold before it finishes pending work (KTD14, KTD8, the run flowchart); GitHub
  sends no notification for the account the task acts as, so Rollout step 7 turns on email for Brett's own updates and
  the trial stop checks the email arrived (Risks, Definition of Done); every stop says how Brett answers, clears the
  hold, and starts a run at once, and a resumed run reads his answer first (R13, U5, U8); and claim, progress, and stop
  comments carry fixed marker lines with closed sets of phases and reasons (KTD8). Of the items the doc review handed
  over, the stall alarm was accepted and extended (U6 step 7, Risks) and a stop after the merge was decided (R13, U5
  step 4). The P2 and P3 fixes give the gate `tag-release.sh`'s `error[<code>]`, `next:`, and `see:` shape and open its
  issue with `GITHUB_TOKEN` (U4), make a merged refresh that still holds the label pending work (KTD14), and add exact
  commands to the trial issue, the fire warning, and the Rollout steps. Two items went under Scope Boundaries and one
  solutions-doc update under Deferred to Follow-Up Work. The cited code held: `postflight.sh` reads the tap's runs, the
  `oauth2-interactive` comparison skips without a Homebrew `xr`, `drift.sh` gate 0 waits on the backport, and
  `spec-drift.yml` marks its comment. Handed to `/plan-eng-review`: whether the stall alarm's condition moves into a
  tested script. One question went to Brett through xurl-rs-prime: whether account-wide email for his own updates is
  acceptable noise for the trial. Decision guide unchanged.
- 2026-12-04: `/plan-eng-review` round 1 started, the plan's one eng round, on Opus, effort high, as its own process
  from a clone of the commit that adds this line.
- 2026-12-04: Brett answered the doc review's two decisions, through xurl-rs-prime. Whether the fine-grained token can
  merge the release PR past `main`'s review (KTD6, Rollout step 2): (a), keep the plan as written and learn at the
  first `manual` dispatch, where a refusal is the implementer's ruleset stop (Deferred to Implementation). The cloud
  agent being able to merge to `main` directly (R11, KTD15): nothing, no Risks row, no gate check, and no access
  change. The plan's text on both stays as it is. The devex question on email for his own updates is with him.
- 2026-12-04: `/plan-eng-review` round 1 ended, having reviewed 2cddaba (`claude-opus-5-5` only, 911 s; no Outside
  Voice, no cross-model peer): ready to build once its fixes are in, 0 P0, 1 P1, 6 P2, 3 P3, all folded in. P1: the
  release workflow installs a pinned `jaq` and sets a `github-actions[bot]` git identity, since `tag-release.sh`
  requires `jaq` (line 92) and runs `git tag -a` (line 251), and a runner has neither (U4). P2: the gate reads the
  required checks from the live `main` ruleset and refuses a head behind `main`, since the admin bypass is `always`
  over every rule (KTD6, U4); a `tag-only` path finishes a release whose merge landed and whose tagging failed (U4,
  KTD14); from the doc review, the gate refuses `privileged-path` for `.github/`, `scripts/`, or `.claude/`, and the
  skill stops on such a refresh before it merges (U4, U5); from the doc review, KTD3 compares `main`'s spec with the
  refresh's parent and stops with `earlier-refresh-unreleased`, in place of taking the refresh's side of the vendored
  files (KTD3, U5, the run flowchart); the release PR body names its refresh, and the gate refuses
  `refresh-not-merged` (U4); and from the devex review, the hold rules and the stall alarm live in
  `scripts/release/spec-refresh-hold.sh` with a bats suite (KTD8, U5, U6). P3: the daily report keys on
  `github.event.schedule`, the drift job gains `issues: read`, and U1 says the triple-diff's check B lists the other
  unreleased PRs by design. One item went under Scope Boundaries. The cited facts held: `.github/tool-versions` pins no
  `jaq`, `protect-main.json` sets an `always` bypass and a strict checks policy, the runner check lists every owned
  repository (line 210), no tag ruleset exists live or in the repo, and `generate-changelog.py`'s GraphQL prefetch
  falls back to REST. One question went to Brett through xurl-rs-prime: whether the two stops this round added to the
  skill's table stand. Decision guide unchanged.
- 2026-12-04: Brett answered the devex question, through xurl-rs-prime: "neither. update the PR title and add a
  comment". The plan takes neither email for his own updates nor an Actions failure per hold. Rollout step 7's email
  setting is gone and the later steps renumbered. Every stop prefixes the title of each PR it comments on with
  `[needs Brett]`, and the run that takes the work after he clears the hold removes it (R13, U5 step 4, Risks, Scope
  Boundaries, Definition of Done). The eng question on the two stops that round added is with him.
