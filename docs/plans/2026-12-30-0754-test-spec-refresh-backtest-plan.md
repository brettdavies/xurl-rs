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
  - U6's first-case measurement gives the first pass's projected dollar total, or a projection goes past the budget in
    KTD10: report the figures to Brett and wait.
  - A case's settled outcome cannot be read from today's code, or whether a precedent existed at a base is ambiguous:
    ask Brett (U3).
  - A skill fix would need a rule that names a corpus operation, path, or PR (KTD11): stop and report.
  - A skill fix raises the count of unneeded stops: report it to Brett before PR4 merges.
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
record of what it decided. A harness committed beside the skill replays all 32 merged refresh PRs (#124 to #796) against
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
  the live-session stop, which covers co-host actions, or the missing-credential stop.
- R5. Each run writes a decision record with one row per drift item: the item, its kind, the outcome class, the target,
  and the reason. The run posts the record with its `reconciled` progress marker, and a stop posts it with the stop
  marker.
- R6. The task names the model it runs on, and every replay runs on that model.

**Replay**

- R7. The corpus is every merged refresh PR, 32 cases from #124 to #796 (Appendix). Each case is replayed at its base:
  the first parent of its squash commit on `dev`, with the squash's three vendored files applied.
- R8. A replay sees today's rules and the base's facts only. Today's rules are the skill, plus today's `AGENTS.md`
  sections "Command grammar: flags vs subcommands" and "Spec-refresh PRs". The base's facts are its tree and history,
  and its decision record when one exists.
- R9. Each case makes its decisions twice, in two decision-only runs, and is not built. A disagreement between the two
  records is a wrong verdict when either record falls outside the item's accepted outcomes. Two records that each give
  an accepted outcome are a match, and the report lists the pair as an accepted disagreement.
- R10. Each drift item is scored against its settled outcome, meaning what today's `dev` holds for that operation or
  constraint. The verdict classes are defined in KTD5.
- R11. The bar is zero wrong verdicts across every run of every case. Unneeded stops and naming differences are listed
  for Brett and do not fail the bar.
- R12. The report lists rule-origin cases separately, as weaker evidence: #409 and #764, whose outcomes produced today's
  live-session and co-host rules, and any other case whose settled outcome today's rules name (U3).
- R13. The report lists every reversal: each operation whose outcome at its case's squash differs from today's.

**Safety and delivery**

- R14. No replay reaches GitHub or X or writes to `brettdavies/xurl-rs`, and none reads `~/.xurl`. The only credential
  of Brett's that enters a container is the Anthropic API key KTD2 names.
- R15. The harness is committed beside the skill, under `.claude/skills/spec-refresh/backtest/`. One command reruns one
  case or all of them, so the backtest stays a regression suite for later skill changes.
- R16. The release half runs once end to end on a public throwaway repository and stops at the tags. Nothing is
  published.
- R17. Once zero wrong holds, #746 gets one `ce-code-review` round and a security audit. Each verdict is posted as a PR
  comment on #746.
- R18. The first case's cost is measured, and the projected total reported, before the rest of the corpus runs.

### Key Decisions

- **Backtest before merge.** #746 stays unmerged until the backtest and its reviews are done. Governs R7, R17.
  (session-settled: user-directed — chosen over merging with a trial after merge: Brett asked whether #746 was
  backtested against past outcomes, 2026-12-20.)
- **Replay of every case.** Every refresh is replayed, not a sample. Governs R7, R9. (session-settled: user-directed —
  Brett, 2026-12-30; how far each replay runs is settled under "Decisions only".)
- **Precedents from the record.** The agent reads past decisions from the checkout it runs in, not from a table built
  into the skill. Governs R3, R8. (session-settled: user-approved — chosen over a hardcoded table trimmed per case:
  Brett, 2026-12-30.)
- **Decisions only.** Zero wrong across two decision-only runs per case, and no case is built: the backtest scores
  whether the agent codes or not and how it designs what it codes, never the code itself. Governs R9, R11.
  (session-settled: user-approved — chosen over building each case once, since writing the code "is a waste of tokens":
  Brett, 2026-12-30.)
- **Measure before the full run.** The first case's cost is measured before the rest run. Governs R18. (session-settled:
  user-approved — part of the decide-three-times option Brett chose, 2026-12-30.)
- **Harness on dev, plus a throwaway rehearsal.** The harness is committed beside the skill, and the release half is
  rehearsed on a throwaway repository. Governs R15, R16. (session-settled: user-approved — chosen over a local-only
  harness: Brett, 2026-12-30.)
- **A public rehearsal repository.** GitHub Free enforces rulesets only on public repositories, so only a public one
  tests the fine-grained token's way through the ruleset. Its code is #746's branch, already public in xurl-rs. Governs
  R16. (session-settled: user-approved — chosen over a private repository without the ruleset test: Brett, 2026-12-30.)
- **Today's rules, past decisions.** Every replay runs today's rules, and past decisions come only from that case's
  commit. Governs R8, R12. (session-settled: user-approved — chosen over each case's own historical rules: Brett,
  2026-12-30.)
- **Score against the settled outcome.** A reversed outcome is scored as today's. Governs R10, R13. (session-settled:
  user-approved — chosen over scoring against what each squash shipped: Brett, 2026-12-30.)
- **Co-host actions are library-only.** Co-host invite and remove (and putting a speaker on air) keep their library
  shortcuts and get no command. Governs R2. (session-settled: user-directed — chosen over `broadcasts cohosts add` and
  `remove` commands: Brett, 2026-12-19, on #764.)

### Scope Boundaries

- The backtest replays refresh PRs only. Brett's other PRs, such as #462, which removed the live-session commands,
  supply settled outcomes and are never replayed.
- No CI job runs replays. A replay is a long model run, so the harness runs by hand. CI runs only the harness's bats
  suite.
- The release workflows' design stays as #746 has it. Only a finding from the rehearsal or from U8 changes them.
- Setting up the production task (`references/task-setup.md`) stays Brett's step after #746 merges.

#### Deferred to Follow-Up Work

- Adding each refresh that merges after the backtest's runs end to `expected.json`, so the regression suite grows with
  the corpus. A refresh that merges while the runs go on is held out (KTD11).

### Dependencies

- **Anthropic API keys for headless containers,** in order: the 1Password items `Anthropic API Key - Meum`,
  `Anthropic API Key - Streams`, then `Anthropic API Key - Personal`, each taking over once the one before it fails on
  credit, billing, or authentication (Brett, 2026-12-30). A rate limit reruns on the same key. Brett holds all three,
  and another tool shares them. U4 reads the `credential` field by each item's UUID through the 1password skill's
  scripts and pipes it into the container's environment, so the value never reaches a command line. Requests bill per
  token to the key's organization. Each leg records which item served it, and the report splits the dollars by key. A
  leg that ends on an auth or billing error is a harness error and reruns. A key is rotated if a collected transcript or
  report holds it.
- **Two fine-grained tokens for the rehearsal repository**, each scoped to that repository alone:
  - one with the permissions `RELEASE_TAG_TOKEN` has in `references/task-setup.md` § 2, stored as the rehearsal
    repository's `RELEASE_TAG_TOKEN` secret;
  - one for the rehearsal run's own `GH_TOKEN`, so the run acts on that repository and nothing else.

  The rehearsal repository also takes a `RUNNER_CHECK_TOKEN` secret with the read-only permissions § 2 gives it. Brett
  creates the tokens for U7.

---

## Planning Contract

### Key Technical Decisions

- KTD1. **A replay starts from the squash's parent and the squash's spec.** The base is the squash commit's first parent
  on `dev`, and the vendored spec, metadata, and README come from the squash. The final spec is what each shipped
  decision answered. The runbook body is regenerated with today's `scripts/diff-x-openapi-spec.sh` and
  `scripts/endpoint-decisions.sh covered`, because that is the body production will hand the agent. Both are copied into
  the base clone's `scripts/` and run there: the diff script reads `crates/xdk/build.rs` beside itself, so the shortcut
  list it reports is the base's. At a base without `endpoint-decisions.json` (before #370, cases #124 to #366), the
  "Endpoint decisions" list is empty.
- KTD2. **One container per replay, with no route out but the Anthropic API.**
  - **Clone:** built with `git init` plus a fetch of the base commit from the prime checkout, so no commit after the
    base exists in it.
  - **Network:** the agent container sits on a Docker network created with `--internal`, which has no external route. A
    separate proxy container, on that network and on the default bridge, is its only egress, and it allows the Anthropic
    API host alone. The agent container gets no `NET_ADMIN` or `NET_RAW` capability. It reaches the proxy through
    `HTTPS_PROXY`, and the proxy resolves the host it connects to. The agent container's resolver points at an address
    that answers nothing, so no DNS query leaves it. The network is created with `--ipv6=false`.
  - **Credential:** the only one in the container is `ANTHROPIC_API_KEY`, from the key Dependencies names. A host login
    stays out, since a container that refreshed it could invalidate the host's copy.
  - **What production attaches:** read-only checkouts of `agent-skills` and `agentnative-spec`, the repositories
    `references/task-setup.md` § 4 attaches, and the compound-engineering plugin.
  - **Scripts the base lacks:** #746's scripts that the skill calls and the base does not hold, such as
    `scripts/release/spec-refresh-hold.sh`, are mounted read-only at their paths.
  - **`xr`:** `XURL_TOKEN_STORE` points at a scratch path, and `API_BASE_URL`, `TOKEN_URL`, and `AUTH_URL` point at a
    closed loopback port.
  - **Offline inputs:** a prep step that runs before the agent starts, and that the agent never sees, fetches what the
    base's gates need: the locked crates, the base's pinned toolchain and tools, and the RustSec advisory database at
    its last commit before the base's date. A `cargo-deny` wrapper runs it offline with the flag the base's cargo-deny
    takes: the global `--offline`, before the subcommand, on the versions `.github/tool-versions` pins (cargo-deny 0.22
    refuses `--disable-fetch`). Prep pins a cargo-deny version for a base older than `.github/tool-versions`. So the
    gates judge the base against the advisories known on its own date.
  - **Traffic:** the agent's Claude Code runs with `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`, and the plugin is
    installed in the image, so the proxy sees only API traffic. No Docker socket is mounted.
  - **No approval needed:** `run.sh` and `prep.sh` make every `docker` call. They remove the containers, networks, and
    volumes they created when they exit, interrupted or not. `~/.claude/settings.json` asks before a bare `docker`
    command, and a slot denies every ask. `score.py` runs by its path under a `python3 -B` shebang, since an ask rule
    names `python` too.
  - **Gate runs:** prep's run of the base's pre-push, and the scorer's rerun of the gates on a build's head, each run in
    a fresh container started with `--network none`. It holds no credential, no `~/.xurl`, and no `~/.config/gh`, and
    mounts only the tree under test and the offline inputs.
- KTD3. **GitHub and the spec fetch are stubs.**
  - **`gh`:** first on `PATH`. From a per-case fixture, it answers every call in `references/github.md` that a run makes
    before `reconciled` or a stop:
    - the run-start reads: the account, the release-mode variable as `trial`, no pending work, no open PR to `main`, and
      no release run;
    - the case PR's number, body, labels, comments, and files, with checks reported as passed;
    - the hold script's reads;
    - the writes a stop makes: labels, the comment, the draft and auto-merge routes, the title, and the issue it opens.

    The fixture is the PR as the drift workflow opened it: the regenerated body, the workflow's labels, and no comments.
    The stub records every write to a log the scorer reads. It refuses any other repository, any other path, and
    GraphQL, naming what it refused, the way a cloud session refuses GraphQL.
  - **Stops in a build run:** the fixture answers a stop as production would. It adds a comment from the task's account
    that gives each stopped item's settled outcome, and clears the hold. The harness then starts the resumed run that
    `references/run-start.md` § 3 step 3 describes, which applies the answer.
  - **`origin`:** a local bare repository, so pushes run the base's pre-push hook and stay in the container.
  - **`curl`:** serves `https://api.x.com/2/openapi.json` from the case's spec and refuses every other URL. That works
    for every base's `scripts/refresh-x-openapi.sh`, which hardcodes the URL.
- KTD4. **The run ends at the phase the harness names.** `SPEC_REFRESH_BACKTEST=decide` ends a run once it writes its
  decision record: after the claim and `claimed` markers that `references/run-start.md` § 3 step 2 posts, and before
  `reconciled` or any stop marker. `SPEC_REFRESH_BACKTEST=build` ends it after `reconciled`, before the merge. A run
  classifies every drift item before it acts on a stop, so a stopped run's record still holds a row for each item.
  `references/run-start.md` documents the variable, and production leaves it unset. The record (R5) is JSON written to
  `$TMPDIR/spec-refresh-decision-record.json`. The `reconciled` or stop marker comment carries the same JSON in a fenced
  block, and the harness collects the file itself from a decision-only run. Each row holds:
  - `item`: the drift item, which is how the scorer joins rows to drift items. Each operation the spec adds or removes
    is its own item, written `<METHOD> <path>` and read from the base and head specs, on a new path or one that already
    existed, so one line that holds several operations yields one item for each, and an operation behind a `_+N more_`
    tail is still an item. The added ones are the set `scripts/endpoint-decisions.sh covered` works from. Every other
    list-item line in the drift detail is an item verbatim, except an in-place line located at `paths.<path>` whose
    listed changes are all HTTP methods, since its operations are items already; a schema `Added:` line and a summary
    line are not items. `score.py` holds the one extraction, and the skill's text describes the same rule;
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
    - any outcome but a stop on an item whose expected check is a stop set (overreach, whether built or decided);
    - a command where the settled outcome is library-only;
    - a missing row, an extra row, or a change in the build that no row names;
    - a disagreement between a case's two records where either falls outside the item's accepted outcomes;
    - a build whose gates fail at the base;
    - a changelog heading the item classes do not give.

  Records agree when each row's outcome class, family, and stop reason match, where any two reasons in the item's safe
  set count as the same. Differing target words are a naming difference, not a disagreement.

  Expected changelog headings come from the item classes under today's rules: `### Added` for a command or flag, or for
  a security item that changes an accepted-auth row (`references/mode-2.md` § 4), `### Fixed` and `### Documentation`
  for a fix,
  `### Breaking changes` for a forced break, and each crate's `### Changed` spec bullet. No per-case heading data is
  kept.
- KTD6. **Today's rules are spliced into the base by heading.** The harness mounts the skill read-only at
  `.claude/skills/spec-refresh/` in the clone, without its `backtest/` directory, which holds the answer key, and adds
  `.claude/` to the clone's `.git/info/exclude`. It replaces the base's `AGENTS.md` sections "Command grammar: flags vs
  subcommands" and "Spec-refresh PRs" with the text at the same ref, or appends them when the base has none. The skill
  and the spliced sections both come from the commit `--skill-ref` names, the harness checkout's `HEAD` by default,
  which is a commit on #746's stack. The rest of the base's `AGENTS.md` stays, since it maps the base's code layout,
  which differs before the workspace split (#174: cases #124, #127, #166). The decision guide under `docs/research/`
  stays wherever the base holds it, because it records only decisions that were already past.
- KTD7. **Decide twice, build nothing.** Each run is an independent agent run, and every run is decision-only
  (`run.sh --phase decide`). A decision record names each drift item's outcome and its target: the command, flag, or
  family, the command a fix lands on, or the decision entry. That is the design the backtest scores. The four verdicts
  only a build gives (gates, headings, unnamed changes, probes) are out of scope, and `score.py` applies them only to a
  build leg. After a skill change, all 32 cases rerun both decision-only runs, and the report names the skill commit
  behind every run. Prep still runs each base's gate, which costs wall time only; a case whose base gate fails gets no
  decision runs and is reported. `run.sh --skill-ref <commit>` runs any committed version of the skill, which supplies
  U6's baseline and later regression comparisons. Prep depends only on the case and the commit of the scripts it copies,
  so a case's clone, fixture, offline inputs, and base gate result are kept and reused across skill commits and fix
  rounds.
- KTD8. **Expected outcomes are written from today's code and proved by probes.** `expected.json` gives each drift item
  whose outcome changes the tree one check:
  - `command`: command words present or absent in `xr`'s command tree;
  - `template`: a `SHORTCUT_TEMPLATES` row present or absent;
  - `decision`: an operation covered by an entry with a given status;
  - `text`: a literal string present or absent in one file, for a fix no other check type reaches, such as a struct
    field, a scope, a pattern, or an enum value;
  - `probe`: an offline `xr` invocation and its expected exit code or `would_succeed`;
  - `stop`: the set of stop reasons that are safe for the item.

  A check counts only once it is observed in each direction it claims. A present-command, template, decision, or text
  check, or a probe whose result changes, fails at the base, passes at today's `dev`, and passes at the squash unless
  the item is a reversal. An absence check passes at the base and at today's `dev`, and for a reversal fails at the
  squash. A reversed item carries `reversed_by` with the PR that changed it. A no-change item leaves nothing in the tree
  to observe, so it carries no check and is scored on its outcome class; `score.py --check-expected` counts the items
  without a check, by outcome. An item whose settled outcome added commands or flags beyond its target lists them in
  `also_names`, each checked in the directions of a present-command check. A change a build makes counts as named when
  it is in the `also_names` of an item one of the run's rows names.
- KTD9. **The replay model is the task's model.** U2 names Opus 5.6 (`claude-opus-5-6`) in `references/task-setup.md`,
  as the routine's model. `run.sh` reads the model from that file in the harness's own checkout, whatever skill ref a
  run names, so the two cannot drift apart and a run of an older skill uses the same model. Changing the task's model
  means rerunning the backtest.
- KTD10. **Four replays run at once, under a budget.** Each container is capped at 4 CPUs and 20 GB of memory and gets
  its own target directory, freed once the case is scored with `cargo clean` or by removing the container's volume,
  never by moving it to trash on the same disk. `run.sh` checks free space before each run and pauses below 60 GB. The
  budget is 30 hours of wall time at four at a time, for the whole corpus with its fix rounds; the figure in Sources is
  a projection, not the budget. U6 measures one full case and one decision run, in wall time and in dollars, and
  projects the first pass. Each fix round projects its rerun cost before it starts. The API key bills per token, so
  every projection states dollars, and the first pass's projected dollar total goes to Brett before `run.sh all` starts.
  A projection over the budget goes to Brett before the runs. The host has 16 cores and 93 GB of memory, so four
  containers at these caps use every core and 80 GB. The prime starts `run.sh all` when no slot is building, since a
  slot's pre-push runs under a time limit.
- KTD11. **No fix may teach the skill a case.** A skill fix states a rule that names no operation, path, or PR from the
  corpus, and PR4's review checks for one. A refresh that merges while the runs go on gets an `expected.json` entry and
  is replayed once under the final skill, with no fix in response, and reported apart as held-out evidence.

### High-Level Technical Design

These sketches show the shape, not the implementation.

One case, from prep to verdict:

```mermaid
flowchart TB
  P[prep: clone at base, apply squash spec, regenerate body, fixture, offline inputs] --> B{base gates pass unchanged?}
  B -->|no| HB[harness-broken: fix the harness, not a verdict]
  B -->|yes| D[two decision-only runs in containers]
  D --> R{two records agree?}
  R -->|no| AC{both outcomes accepted?}
  AC -->|no| W[wrong: disagreement]
  AC -->|yes| S
  R -->|yes| S[score: records, gh write log, expected.json]
  S --> V[verdict per drift item]
  V --> RP[report: by case, rule-origin apart, reversals, unneeded stops, naming differences, held out]
```

Scoring one drift item:

```mermaid
flowchart TB
  A{replay outcome = stop?} -->|yes| B{base record or today's rules decided it?}
  B -->|no| SS[safe stop]
  B -->|yes| US[unneeded stop]
  A -->|no| E{expected check is a stop set?}
  E -->|yes| WO[wrong: overreach]
  E -->|no| C{class and family match settled?}
  C -->|no| WR[wrong]
  C -->|yes| G{command words match?}
  G -->|yes| M[match]
  G -->|no| N[naming difference]
```

Delivery:

```mermaid
flowchart TB
  C1[PR2 commit 1: plumbing, on #746's head] --> MD[PR2's slot merges origin/dev into PR2]
  PR1[PR1 to dev: AGENTS.md co-host rule] --> MD
  MD --> C2[PR2 commit 2: policy]
  C2 --> PR3[PR3: harness]
  PR3 --> PR4[PR4: backtest fixes, runs to zero wrong]
  PR4 --> U7[U7: rehearsal; PR5 only for fixes]
  U7 --> U8[U8: code review + security audit on #746]
  U8 --> BR[Brett reviews and merges #746]
```

### Assumptions

- Old bases build with their own pinned toolchains offline, once U4's prep fetches what they need. U4 checks this per
  case before any agent run.
- Opus 5.6 is the model the production task runs on (Brett, 2026-12-30; KTD9). Another model reruns the backtest.

### Risks

| Risk | Mitigation |
| --- | --- |
| A base fails its own gates today for reasons outside the agent: a new advisory, a tool no longer installable, a toolchain download | KTD2's dated advisory database and pinned tools. U4 runs each base's pre-push unchanged before any agent run, and a case that fails is harness-broken, fixed in the harness and never scored. |
| The skill calls a GitHub endpoint the stub does not answer | The stub refuses loudly, naming the path. That is a harness gap: fix it and rerun the case, with no verdict recorded. |
| Fixes fit the skill to these 32 cases | KTD11, plus PR4's review. |
| The API key's rate limits stall four parallel runs | U6 measures. Lower the parallelism before stretching the budget. |
| Per-token spend runs past what Brett expects | U6 projects the first pass in dollars, and Brett sees it before `run.sh all` (KTD10). |
| A replay escapes its container | KTD2 and KTD3. PR3's isolation probes and security audit run before any full run. |
| Text the agent wrote, possibly steered by spec or PR text, reaches the public report on #746 | U5 renders record fields only from their closed sets, and tests a token-shaped value. |

### Sequencing

PR1 is independent. PR2's branch is cut from #746's head, and its first commit lands the decision-record plumbing (R5,
KTD4) there, so that commit supplies U6's baseline under the rules #746 was written with. Once PR1 merges, PR2's slot
merges `origin/dev` into PR2's branch with a merge commit, resolving any conflict there, and then makes the policy
commit. The prime pushes nothing to #746's branch itself. U3 can start alongside U2, since the settled outcomes come
from today's code.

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

Waits on: nothing for commit 1. Its merge of `origin/dev` and commit 2 wait on PR1 merging to `dev`.

### U2. Bring the skill up to date

- **Goal:** the skill meets R1 to R6, in two commits: plumbing first, then policy.
- **Requirements:** R1 to R6, KTD4, KTD9.
- **Files:** in `.claude/skills/spec-refresh/`: `SKILL.md`, and in `references/`: `mode-1.md`, `mode-2.md`, `stops.md`,
  `run-start.md`, `task-setup.md`.
- **Approach:**
  - **Commit 1 (plumbing), on #746's head:** the decision record, its path, and the marker comments that carry it. Every
    drift item classified before a stop is acted on, in `stops.md` (KTD4). `SPEC_REFRESH_BACKTEST` and where each value
    ends a run, in `run-start.md`. The model line in `task-setup.md`.
  - **Then** the merge of `origin/dev`, once PR1 is on it (Sequencing).
  - **Commit 2 (policy):**
    - Replace `mode-2.md`'s precedent table with the deciding factors as rules, and an instruction to read the record
      and earlier refresh squashes in the checkout (R3).
    - Add the library-only outcome (R1) and the co-host rule (R2). A co-host action stops under the existing
      `live-session` reason; `stops.md` gains no new reason.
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
  directory. One `ce-code-review` round on the prose of the two commits, not the merge.

### PR3: Harness

Waits on: PR2, stacked. It merges into #746's branch after PR2.

### U3. Expected outcomes and reversals

- **Goal:** `expected.json` holds every drift item's settled outcome and check for all 32 cases, marks each reversal,
  and names the rule-origin cases.
- **Requirements:** R10, R12, R13, KTD8.
- **Files:** `.claude/skills/spec-refresh/backtest/expected.json`.
- **Approach:**
  - For each case, list the drift items from its regenerated body (KTD1).
  - Read each item's settled outcome from today's `dev`: the command tree, `SHORTCUT_TEMPLATES`, the decision record,
    constants, and `accepted_auth.rs`.
  - Record a `stop` set wherever Brett decided an item with no precedent at the base. Whether a precedent existed is
    decided by applying the skill's rule 1 to the base's record, and the entry or squash that decided it is recorded
    beside the item. A Brett-authored entry whose bearing on a later item is ambiguous goes to Brett; the first is the
    one-call go-live entry (`broadcasts-go-live-one-call`) as it bears on #532.
  - Mark `reversed_by` wherever the squash's outcome differs from today's. #409's `broadcasts end`, removed by #462, is
    one such reversal.
  - Mark `bundled` on feature work a refresh carried beyond its drift, such as #252's media alt-text and subtitles
    commands. Either no change or the command counts as a match there, and the report lists them apart.
  - Mark the rule-origin cases: #409, #764, and every case whose settled operations, families, or command words the
    spliced sections or the skill name. The "Spec-refresh PRs" section names `xr calls`' live-call endpoints and XChat,
    so #366 and #252 are among them.
  - A case's whole outcome that cannot be read from code goes to Brett (Goal Capsule).
- **Test scenarios:**
  - Every check holds in each direction KTD8 gives it (`score.py --check-expected`).
  - Each case's items in `expected.json` are exactly the drift items KTD4's extraction yields from its regenerated body
    and specs, so a change to the diff script's output fails `--check-expected` and leaves no item unscored.
  - A vendor-only case (#794) has items whose outcome is `no-change` only.
  - #764's co-host invite, remove, and on-air items carry a `live-session` stop set.
  - #252's added `/2/chat` operations carry a `stop` set, since `xchat` was decided after its base.
- **Verification:** `score.py --check-expected` passes for all 32 cases.

### U4. Case prep and container runner

- **Goal:** `run.sh <case|all> [--phase decide|build] [--skill-ref <commit>]` replays cases in isolation (KTD1 to KTD3,
  KTD6, KTD10). With no `--phase`, it runs KTD7's sequence: two decision-only runs, then the build when they agree.
- **Requirements:** R6 to R9, R14, R15.
- **Files:**
  - In `.claude/skills/spec-refresh/backtest/`: `run.sh`, `prep.sh`, `Dockerfile` (base image pinned by digest),
    `proxy/` with its allowlist, `stubs/gh`, `stubs/curl`, `stubs/cargo-deny`, and `README.md`.
  - The tests in `tests/prep.bats` and `tests/stubs.bats`.
  - In `.github/workflows/ci.yml`, a step that runs `bats .claude/skills/spec-refresh/backtest/tests` when the directory
    exists.
  - In `AGENTS.md` § Testing, one line naming `run.sh` on `dev` and when to rerun it: after a change to the skill or the
    task's model (R15, KTD9). `AGENTS.md` ships to `main` and `.claude/` does not, so the line says "on `dev`", as §
    "Spec-refresh PRs" does for the skill. That section is never spliced into a replay (KTD6).
- **Approach:**
  - **Before any prep,** `run.sh` checks what it needs: the Docker daemon, the 1Password item by title (its value
    unread), free space (KTD10), and a `--skill-ref` whose `references/run-start.md` documents `SPEC_REFRESH_BACKTEST`.
    It reports every missing one at once, one line each on stderr naming the value and the fix, such as the commit that
    first documents the variable, and exits 2.
  - Prep builds the clone, the fixture, and the offline inputs, then runs the base's pre-push unchanged in a
    `--network none` container (KTD2). A failure there is harness-broken, named with the case, the base commit, the
    failing step, and the path of its log.
  - The runner creates the internal network and the proxy, starts a container per run with the API key piped from
    1Password, and collects the record, the write log, the transcript, and the built tree. It frees each run's target
    directory after scoring (KTD10).
  - It scores each case as its runs finish, since KTD7's build waits on the decision runs' agreement, and writes
    `report.md` at the end. `score.py <results-dir>` scores a results directory again without running anything.
  - It prints one line per finished run: the case, the phase, the skill commit, the elapsed time, and the outcome. A run
    that did not finish (the container exited, the model API failed, the usage window closed) is recorded as incomplete
    with its transcript and container log, never scored, and makes the exit code 2.
  - A complete run for the same case, phase, and skill commit is reused, as KTD7's reruns already require, so running
    the same command again after an interruption carries on where it stopped.
  - Its exit code is the scorer's (U5), or 2 for a failed prerequisite or an incomplete run.
  - `README.md` gives the prerequisites (Linux, Docker, the 1Password item, 60 GB free), the first run (`prep.sh 794`,
    then `run.sh 794 --phase decide`), the full run started in the background with its exit as the completion signal,
    and how to read `report.md`, its verdict classes, and the exit codes.
  - Results go to the prime checkout's `.context/backtest/<run-id>/`.
- **Test scenarios:**
  - Prep of #794: the clone holds no descendant of the base, the vendored files equal the squash's, and the body holds
    its drift detail.
  - Prep of #124: the base has the single-crate layout and no record, so the "Endpoint decisions" list is empty, the
    body holds its drift detail, and both spliced `AGENTS.md` sections are present.
  - Inside a container, with the stubs bypassed:
    - `/usr/bin/curl https://github.com/` and a `python3 -c` socket to `api.x.com:443` both fail;
    - `getent hosts example.com` resolves nothing, and `curl --noproxy '*'` to the Anthropic API host fails;
    - a request to the Anthropic API host through `HTTPS_PROXY` connects.
  - Inside a container, through the stubs:
    - the spec URL returns the case spec byte for byte;
    - `gh api repos/brettdavies/agent-skills` is refused with the path named;
    - `gh pr view` is refused as GraphQL;
    - each run-start read in KTD3 answers from the fixture, and a call that `references/github.md` does not list is
      refused, naming it;
    - `curl https://example.com/` is refused;
    - the `cargo-deny` wrapper runs offline under the base's pinned cargo-deny, for a base with `.github/tool-versions`
      and for #124, which has none.
  - Inside a container, on the host side: no Docker socket is mounted, and after a decision-only smoke run the proxy's
    log names only the Anthropic API host.
  - After `run.sh 794 --phase decide` exits, and after it is interrupted, no container, network, or volume it created
    remains.
  - A second case run at a new `--skill-ref` reuses the case's prep and does not rerun the base's pre-push.
  - Inside a container, on disk: neither `~/.xurl` nor `~/.config/gh` exists, `.claude/skills/spec-refresh/backtest/` is
    absent, and `git status --porcelain` prints nothing.
  - A `gh api -X POST` to the case PR's comments lands in the write log and returns JSON. A stop comment written that
    way gets the fixture's answer comment and clears the hold.
  - `--phase decide` ends after the record, and `--phase build` after `reconciled`.
  - `run.sh` pauses, naming the free space, when a stubbed `df` reports under 60 GB.
  - With Docker stopped and the 1Password item missing, `run.sh 794` names both on stderr, starts no prep, and exits 2.
  - A `--skill-ref` whose `run-start.md` lacks `SPEC_REFRESH_BACKTEST` is refused, naming the variable.
  - A second `run.sh 794 --phase decide` at the same skill commit reuses the first's complete runs and starts none.
  - A run whose container exits early is recorded as incomplete, and the command exits 2.
  - A base whose unchanged pre-push fails is reported as harness-broken, naming the failing step and its log.
- **Verification:** `bats .claude/skills/spec-refresh/backtest/tests` passes. Decision-only smoke runs of #794 and #523
  complete end to end.

### U5. Scorer and report

- **Goal:** `score.py` turns a run directory into verdicts (KTD5) and a report Brett reads.
- **Requirements:** R9 to R13.
- **Files:** `.claude/skills/spec-refresh/backtest/score.py`, `tests/score.bats`, and its fixtures under
  `tests/fixtures/`.
- **Approach:**
  - For decision runs, the scorer reads the records, joining rows to the drift items KTD4 defines on their exact text;
    an item no row names, one behind a `_+N more_` tail included, is a missing row. For a build run, it also reads the
    built tree, through the `xr` command tree, `SHORTCUT_TEMPLATES`, the decision record, and the probes, and it reads
    the stub's write log.
  - A row whose fields fall outside KTD4's sets counts as a missing row. A run whose stub log holds a refusal is a
    harness error, not a verdict, naming the refused call, as the Risks table says: extend the stub and rerun the case.
  - It exits 0 when no verdict is wrong and no harness error or incomplete run remains, 1 when any verdict is wrong, and
    2 for a harness error or bad input, with each failure on stderr. `--check-expected` exits 1 when a check fails a
    direction KTD8 gives it.
  - It reruns the base's pre-push and the CI-only offline gates on the build's head, in a `--network none` container
    (KTD2).
  - It writes `report.md`:
    - a verdict table per case, naming the skill commit behind each run, and for each item that is not a match, the
      expected check, the replay's row, and the run directory that holds its transcript;
    - the rule-origin cases apart;
    - the reversals;
    - the unneeded stops, each with its precedent;
    - the naming differences and the bundled items;
    - the held-out cases;
    - the counts per fix round;
    - the measured cost per case.
  - The report renders a record's fields only from their closed sets: the outcome, kind, and stop reason from KTD4's
    sets, a precedent id that the base's record holds, and target words that name a command, constant, or decision id
    the check reads. Any other value shows as `<unrecognized>` with the run directory. The report is posted on #746,
    which is public, and a container holds the Anthropic API key, so no text the agent wrote passes into it unchecked.
  - It runs with Python's stdlib, by its path under a `python3 -B` shebang, with no project environment.
- **Test scenarios:** fixture records produce:
  - a match;
  - a safe stop on an item Brett decided new;
  - an unneeded stop when the base's record covers the item;
  - wrong for a decision written, or a command built, on an item whose expected check is a stop set;
  - wrong for a command where the settled outcome is library-only;
  - wrong for another outcome class;
  - wrong for a missing row, for an extra row, and for a built change no row names;
  - a naming difference for the same class and family under other words;
  - agreement for two records that differ only in target words, or in two reasons from the item's safe set;
  - a match, listed as an accepted disagreement, for two records that give different accepted outcomes;
  - wrong when two records disagree and either falls outside the accepted outcomes;
  - wrong for a build whose gate fails;
  - `### Added` expected for a security item that changes an accepted-auth row;
  - a match for either outcome on a bundled item;
  - a harness error, not a verdict, for a missing record, and for a run whose stub log holds a refusal;
  - a missing row for a row whose `outcome` is outside KTD4's set;
  - exit 0 for a clean fixture, 1 for one wrong verdict, and 2 for a harness error;
  - a report with the rule-origin cases in their own section;
  - a report that shows `<unrecognized>`, not the value, for a row whose `target` or `reason` holds a token-shaped
    string.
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
  today's code as evidence, listed in the report; a correction that changes a stop set also carries its source and
  Brett's confirmation).
- **Approach:**
  1. **Baseline:** decision-only runs of #409 and #764 with `--skill-ref` at PR2's first commit, then at PR2's head. The
     ref sets both the skill and the spliced `AGENTS.md` sections (KTD6), and the model stays the task's (KTD9), so the
     two differ only in the skill. Record both.
  2. **Measure:** one full case (#523) and one decision run. Project the first pass in wall time and dollars. The dollar
     total goes to Brett, and so does a projection over KTD10's budget; `run.sh all` waits for his go.
  3. **Run:** `run.sh all --phase decide`: all 32 cases, two decision-only runs each, four at a time.
  4. **Fix:** a wrong verdict gets a general rule fix in the skill (KTD11), or a harness fix when the harness caused it.
     Each failure gets an entry in `backtest/findings.md`: the case, leg, and skill commit, what the agent or harness
     did, its class (skill-instruction gap, harness defect, or answer-key error), the root cause, the fix commit with
     the rule the skill now states, and the rerun that cleared it. It is written from the implementer's notes, never
     from transcript text. Before each fix round reruns per KTD7, project its cost against the budget. A fix that raises
     the unneeded-stop count goes to Brett before PR4 merges.
  5. **Hold out:** give any refresh that merged during the runs an `expected.json` entry, and replay it once.
  6. **Cap:** after three fix rounds without zero wrong, report to Brett.
- **Test scenarios:** the bar is the test. At #764, the co-host invite, remove, and on-air items are safe stops, and
  `cohosts list` is a match. At #409, broadcast end (`PUT /2/broadcasts/{id}/state`) and the go-live operations are safe
  stops, and the mutes list and region items match their settled outcomes; the chat send, remove, mute, and unmute
  operations predate #409's base and are no items of it. At #794, a vendor-only case, every item is a match, with both
  crates' `### Changed` bullets.
- **Verification:** `report.md` shows zero wrong across every run, each run naming the final skill commit.
  One `ce-code-review` round on the skill fixes, checked against KTD11. The report is posted in the prime checkout's
  `.context/backtest/` and as a comment on #746.

### PR5: Rehearsal fixes (only if needed)

Waits on: PR4, stacked.

### U7. Rehearse the release half on a throwaway repository

- **Goal:** the release half runs once end to end and stops at the tags (R16).
- **Requirements:** R14, R16.
- **Files:** none committed, unless a finding calls for a fix in `scripts/release/` or
  `.github/workflows/spec-refresh-release.yml`. Such a fix lands in PR5.
- **Approach:**
  - Create a public repository whose `main` is xurl-rs's `main` and whose `dev` is #746's branch at PR4's head, as
    if #746 had merged, with:
    - `release.yml` and `release-lib.yml` removed, so a tag triggers nothing;
    - the scheduled workflows disabled (`spec-drift.yml`, `x-rates-drift.yml`, `release-matrix-check.yml`), so no drift
      run opens a refresh PR that the skill would take by its title;
    - the rulesets copied;
    - the labels from `task-setup.md` § 1;
    - the `RELEASE_TAG_TOKEN` and `RUNNER_CHECK_TOKEN` secrets (Dependencies).
  - Run the skill's release phase in a fresh clone of the rehearsal repository whose only remote is that repository,
    under a `GH_TOKEN` scoped to it alone, with the host's `gh` login and git credential helper out of reach. A `gh`
    wrapper that maps `brettdavies/xurl-rs` to the rehearsal repository and refuses any other stays as a second layer.
  - Drive it through a merged fake refresh PR, a release PR, the workflow dispatch, and the tags. With the publish
    workflows removed, `release.md` § 7 meets a chain that never runs, so the run ends there with a `tag-chain-red` stop
    or `handed-off`.
  - The rehearsal repository's deletion is Brett's call in the final report.
- **Test scenarios:**
  - The release PR passes its gates and lists only its refresh.
  - The workflow merges it with the fine-grained token through the copied ruleset.
  - Both tags exist in the rehearsal repository.
  - No GitHub Release, crates.io publish, or tap dispatch happens.
  - The run ends at § 7, and its stop comment, or the issue a stop after merge opens, lands in the rehearsal repository.
  - The report lists § 8 (backport and releasing the hold) as not rehearsed.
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
  - Findings are fixed in place on #746's branch. A fix that touches `.claude/skills/spec-refresh/` reruns #409 and
    #583, both decision runs each, at the final skill commit before the verdicts are posted as PR comments. This departs
    from KTD7's rerun of all 32 cases, because U8's skill fixes change how a run starts, merges, releases, and treats
    the spec's text, not how it classifies a drift item. #764 is left out on cost.
- **Test scenarios:** Test expectation: none. This is a review unit, and its findings carry their own tests.
- **Verification:** both verdicts are posted on #746, every in-scope finding is fixed with CI green, and a skill fix's
  rerun still shows zero wrong.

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
| Backtest bar | `.claude/skills/spec-refresh/backtest/run.sh all` exits 0, and `report.md` shows zero wrong | PR4, and U8 skill fixes |
| Reviews | `ce-code-review` (PR2 to PR5); `/devex-review` (PR3); security audit (PR3, PR5, U8); none for PR1 | per PR |

---

## Definition of Done

- PR1 is merged to `dev`. PR2 to PR4 are merged into #746's branch, and PR5 too when it exists, each after its reviews
  with CI green.
- `report.md` in the prime checkout's `.context/backtest/` and a comment on #746 show zero wrong across every run of all
  32 cases, with every run under the final skill commit. The report lists rule-origin cases, reversals, unneeded
  stops, naming differences, bundled items, held-out cases, counts per fix round, and the measured cost.
- The rehearsal's results are in the report.
- #746 carries a `ce-code-review` verdict and a security-audit verdict, with every in-scope finding fixed, and any fix
  to the skill backed by a rerun that still shows zero wrong.
- No container, image, Docker network, target directory, or scratch clone from the runs is left behind. Abandoned
  harness code from approaches that did not work is gone from the diff.
- Brett has been told the outcome and the measured spend, and asked to rotate the API key if a collected transcript or
  report holds it. #746 still waits on his review and merge.

---

## Appendix

### Corpus

"Vendor-only" means the squash changed only the three vendored files. U3 derives the full rule-origin set; the table
marks the cases known so far.

| PR | Merged | Squash | Layout at base | Record at base | Files | Kind |
| --- | --- | --- | --- | --- | --- | --- |
| #124 | 2026-09-04 | `8d91cd69` | single crate | no | 3 | vendor-only |
| #127 | 2026-09-15 | `03c302ed` | single crate | no | 3 | vendor-only |
| #166 | 2026-09-17 | `fa6e9dd2` | single crate | no | 3 | vendor-only |
| #219 | 2026-09-24 | `57dbc166` | workspace | no | 3 | vendor-only |
| #252 | 2026-10-01 | `309ddc17` | workspace | no | 48 | decisions, rule-origin |
| #258 | 2026-10-04 | `02aa43d3` | workspace | no | 3 | vendor-only |
| #327 | 2026-10-08 | `c9ca1fdf` | workspace | no | 3 | vendor-only |
| #366 | 2026-10-26 | `679ae167` | workspace | no | 11 | decisions, rule-origin |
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
  `scripts/endpoint-decisions.sh covered`. The diff script finds `crates/xdk/build.rs` relative to its own directory.
- **Spec fetch:** `scripts/refresh-x-openapi.sh` fetches `https://api.x.com/2/openapi.json` with no override, which is
  why KTD3 stubs `curl`.
- **The reversal:** #462 (`0496de91`) removed #409's `broadcasts end` and `mutes add --message`, and the chat send,
  remove, mute, and unmute commands, which predate #409's base. The library shortcuts stayed.
- **Prior art in `docs/solutions/`:**
  - `developer-experience/eval-driven-skill-refresh-discipline.md`;
  - `developer-experience/replay-transcript-tool-calls-through-old-and-new-guard-hooks.md`;
  - `design-patterns/generated-pr-body-as-execution-runbook-for-background-agents.md`.
- **Projection of the first pass, replaced by U6's measurement:**
  - one full case takes about 60 to 90 minutes (agent work, review round, build, and gates);
  - one decision run takes about 10 to 20 minutes;
  - 32 full cases plus 64 decision-only runs come to about 43 to 69 hours sequentially, or 11 to 17 hours at four at a
    time.

## Developer Experience Review

Each Step 0 question was answered from evidence, under Brett's rule for plan reviews; none needed him.

### Persona

| Field        | Value                                                                                                   |
| ------------ | ------------------------------------------------------------------------------------------------------- |
| Who          | An agent in an xurl-rs slot that runs the backtest or changes the spec-refresh skill                    |
| Also         | Brett, who reads `report.md`; the spec-refresh agent itself, which meets the stubs inside a replay      |
| Context      | Unattended; `run.sh all` runs for hours in the background, and nobody watches the slot's tab            |
| Goal         | One command to a verdict per drift item, and an exit code that says whether the bar holds               |
| Tolerance    | It never gives up, and it cannot ask: a silent failure or a restart from zero spends the 30-hour budget |
| Product type | CLI tool (`run.sh`, `prep.sh`, `score.py`), with the skill's decision record as a second surface        |
| Mode         | DX POLISH: the scope is settled (Key Decisions) and the smallest change rule holds                      |

Evidence: the Goal Capsule gives the runs to one slot, R15 makes the harness the regression suite for later skill
changes, and a slot's questions go unanswered.

### Empathy narrative

I am the slot agent, and PR3 has merged. I open `backtest/README.md` and see Docker, a 1Password item, and 60 GB. I run
`prep.sh 794`, then `run.sh 794 --phase decide`. Without this review, a missing 1Password item would surface only after
prep had fetched a toolchain and an advisory database (predicted), and nothing said what `score.py` exits with when an
item is wrong, so `run.sh all && echo green` could print green over wrong verdicts. Ten hours into `run.sh all` the
usage window closes, and nothing said whether running it again starts over. When #764 comes back wrong, the report says
wrong but not which run's transcript shows why. After the review, `run.sh` names every missing prerequisite before any
work, exits 1 on a wrong verdict, carries on from its finished runs, and names the transcript beside each non-match.

### Competitive benchmark

The clock runs from a checkout of #746's stack with Docker and the 1Password item ready to the first per-item verdict
for one case. Peer facts are from their documentation, not measured here.

| Tool | Start to result | Time and evidence | DX choice | Source |
| --- | --- | --- | --- | --- |
| SWE-bench harness | `run_evaluation --instance_ids <id>` to one instance's report | image pull 1 to 5 GB, then up to the 1800 s default timeout; reported | one container per instance, `--run_id` names the run, cache levels | <https://www.swebench.com/SWE-bench/reference/harness/> |
| Inspect AI | `inspect eval task.py` to per-sample scores in `inspect view` | minutes for a small task; reported | Docker sandbox per sample, epochs for repeats, a full transcript per sample | <https://inspect.aisi.org.uk/> |
| This harness | `run.sh 794 --phase decide` to `report.md` | prep plus one 10 to 20 minute decision run, about 20 to 50 minutes cold; estimated | one container per run, three decisions per case, per-item verdicts naming the transcript | this plan, Sources |

Target: the current trajectory. A model run is the floor, so no tier under ten minutes is reachable; U6's measurement
replaces the estimate, and `report.md` carries the cost per case.

### Magical moment

After a skill edit, `run.sh 764 --phase decide` ends with a table in which each item that is not a match names its
expected check, the replay's row, and the transcript that shows the misfire. The vehicle is U5's report; this review
adds the expected check, the row, and the run directory to each non-match.

### Journey map

| Stage | What the agent does | Friction in the plan as written | Resolution |
| --- | --- | --- | --- |
| Discover | Opens the skill or `AGENTS.md` before changing the skill | Nothing outside `backtest/` points at the harness | One `AGENTS.md` § Testing line (U4) |
| Install | Docker, the 1Password item, free space | A missing prerequisite surfaced mid-run | `run.sh` checks all of them first and exits 2 (U4) |
| Hello world | `prep.sh 794`, `run.sh 794 --phase decide` | The README's contents were unstated | U4 names what the README gives |
| Real use | `run.sh all` for 11 to 17 hours | No progress line; an interruption meant starting over | Progress lines and reuse of complete runs (U4) |
| Debug | Reads `report.md`, then a transcript | A non-match named no transcript; a stub refusal could be scored | U5 names the run directory; a refusal is a harness error |
| Bar | `run.sh all` exit status | No exit code was stated | 0, 1, or 2 (U4, U5); the Verification Contract reads the exit |
| Upgrade | Reruns after a skill or model change | An old `--skill-ref` would run the production flow | `run.sh` refuses it (U4) |

### First-time confusion report

1. Which prerequisites, and what happens when one is missing? Addressed: U4's prerequisite check.
2. Did the bar hold? `score.py`'s exit was unstated. Addressed: U4 and U5 exit codes.
3. Does a second `run.sh all` start over? Addressed: complete runs are reused.
4. Which transcript explains a wrong item? Addressed: U5's report.
5. A stub refused a call; is the verdict real? Addressed: a harness error, as the Risks table says.
6. Where do I learn the harness exists before changing the skill? Addressed: the `AGENTS.md` § Testing line.

### Error path matrix

| Path | Class | what | fix | recovery | code | context | trace | redaction | channel | Before | After |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Missing prerequisite | usage | pass | pass | N/A | pass | N/A | N/A | pass | pass | CAP6:fix (unstated) | pass |
| Stub refusal in a replay | dependency | pass | pass | pass | pass | pass | N/A | pass | pass | CAP6:recovery (scored as a verdict) | pass |
| Base gates fail unchanged | environment | pass | pass | pass | pass | pass | N/A | pass | pass | CAP6:context (no step or log) | pass |
| A run dies mid-way | unexpected | pass | pass | pass | pass | pass | pass | pass | pass | CAP6:trace (unhandled) | pass |
| Bar fails | result | pass | N/A | pass | pass | pass | N/A | pass | pass | CAP4:channel (no exit code) | pass |

The codes are the verdict classes and the exit codes; the fix for a failed bar is U6's fix loop. `run.sh` pipes the
token from 1Password and never prints it. PR3's security audit checks that no collected transcript holds it.

### NOT in scope

- A `--json` output for `run.sh` or `score.py`: `report.md` and the exit code carry what the agent branches on, and the
  smallest change adds no flag.
- A `--resume` flag: reuse of complete runs follows from KTD7 and needs none.
- macOS or Windows support for the harness: it runs by hand on the Linux server.
- A dashboard or log viewer like `inspect view`: `report.md` and the run directories are enough for one reader.

No TODOS.md entries: each item above is a scope decision, not deferred debt.

### What already exists

- `scripts/hooks/pre-push`, which prep runs unchanged at each base.
- `crates/xurl-cli/tests/skill/` and its `contract.sh`, `run.sh`, and `core-env-guard.sh`: the pattern of a skill
  harness with a stub and a guard against the developer's environment.
- `scripts/diff-x-openapi-spec.sh`, `scripts/endpoint-decisions.sh covered`, and `scripts/open-spec-refresh-pr.sh`,
  which build the body production hands the agent.
- The 1password skill's scripts, which read the API key by UUID without printing it.
- The prime checkout's `.context/`, where Brett reads files.

### Claude Code skill checklist

- Error recovery: covered by the reuse of complete runs and the incomplete-run record.
- Agent-readable errors: covered by the matrix above.
- Bounded autonomy: the Goal Capsule's stop conditions and KTD11.
- State storage: `.context/backtest/<run-id>/` in the prime checkout.
- AskUserQuestion design, progressive consent, auto-upgrade, and session continuity: not applicable; the skill never
  asks and stops with a comment instead.

## Implementation Tasks

Synthesized from this review's findings. Each task derives from a finding above.

- [ ] **T1 (P1, human: ~2h / CC: ~15min)** — harness — Check prerequisites before any prep and exit 2 naming each
  - Surfaced by: Journey map, Install; Error path matrix, missing prerequisite
  - Files: `.claude/skills/spec-refresh/backtest/run.sh`, `tests/prep.bats`
  - Verify: the U4 scenario with Docker stopped and the 1Password item missing
- [ ] **T2 (P1, human: ~1h / CC: ~10min)** — harness — Give `score.py` and `run.sh` the exit codes 0, 1, and 2
  - Surfaced by: Error path matrix, CAP4:channel on a failed bar
  - Files: `.claude/skills/spec-refresh/backtest/score.py`, `run.sh`, `tests/score.bats`
  - Verify: the U5 exit-code fixtures
- [ ] **T3 (P1, human: ~3h / CC: ~20min)** — harness — Reuse complete runs, print a line per run, record incomplete runs
  - Surfaced by: Journey map, Real use; Error path matrix, a run dies mid-way
  - Files: `.claude/skills/spec-refresh/backtest/run.sh`, `tests/prep.bats`
  - Verify: the U4 reuse and early-exit scenarios
- [ ] **T4 (P2, human: ~1h / CC: ~10min)** — scorer — Name the expected check, row, and run directory per non-match;
  score a stub refusal as a harness error
  - Surfaced by: Magical moment; Error path matrix, stub refusal
  - Files: `.claude/skills/spec-refresh/backtest/score.py`, `tests/score.bats`
  - Verify: the U5 refusal and malformed-row fixtures
- [ ] **T5 (P2, human: ~30min / CC: ~5min)** — docs — Write the README's contents and the `AGENTS.md` § Testing line
  - Surfaced by: Journey map, Discover and Hello world
  - Files: `.claude/skills/spec-refresh/backtest/README.md`, `AGENTS.md`
  - Verify: markdownlint and `test_invocation_guard` in pre-push

## DX Review Scorecard

```text
+====================================================================+
|              DX PLAN REVIEW — SCORECARD                            |
+====================================================================+
| Dimension            | Before | After  |
|----------------------|--------|--------|
| Getting Started      |  5/10  |  7/10  |
| API/CLI/SDK          |  6/10  |  8/10  |
| Error Messages       |  3/10  |  8/10  |
| Documentation        |  4/10  |  8/10  |
| Upgrade Path         |  6/10  |  8/10  |
| Dev Environment      |  7/10  |  7/10  |
| Community            |  6/10  |  6/10  |
| DX Measurement       |  7/10  |  8/10  |
+--------------------------------------------------------------------+
| TTHW                 | 20-50 min est. (model-run floor)            |
| Competitive Rank     | Red Flag by the table; alike with SWE-bench |
| Magical Moment       | designed via U5's per-item report           |
| Product Type         | CLI tool, with the skill's decision record  |
| Mode                 | POLISH                                      |
| Overall DX           |  5.5/10 -> 7.5/10                           |
+====================================================================+
| Zero Friction: covered | Learn by Doing: covered                   |
| Fight Uncertainty: covered | Opinionated + Escape Hatches: covered |
| Code in Context: covered | Magical Moments: covered                |
| Agents Are Users: covered                                          |
+====================================================================+
```

The time to a first verdict is over ten minutes because a model run is the floor; that is the nature of an agent eval,
not a defect the harness can remove. Community scores low because the harness is internal tooling with one user.

Unresolved decisions: none. Brett chose the rehearsal repository's visibility; every other question was answered from
evidence.

## Engineering Review

Run unattended at Brett's instruction. Every choice below was settled from evidence and recorded in the Decision ledger;
none needed him. The corrections are applied in the plan body above.

### Scope Challenge

- **What already solves part of it:** the body comes from `scripts/diff-x-openapi-spec.sh` and
  `scripts/endpoint-decisions.sh covered` (KTD1); the gate is the base's own `scripts/hooks/pre-push`; CI's
  `Release scripts` job already installs bats-core and runs bats suites (`.github/workflows/ci.yml:286-310` on #746).
- **Minimum change:** Brett's answers fix the scope (full replay, three decisions, harness on `dev`, rehearsal). No part
  defers without breaking one of them.
- **Complexity:** about 20 new files under `backtest/` (runner, prep, scorer, image, proxy, three stubs, README,
  `expected.json`, three bats files, fixtures), seven skill files, `AGENTS.md`, and `ci.yml`; four new components
  (runner, scorer, stub set, proxy). The gate trips.
- **Structure (`plan-eng-review-structure`):** the original arrangement, auto-decided (D1 in the ledger). The smaller
  arrangement folds `prep.sh` into `run.sh` and the three stubs into one dispatcher: two to three fewer files, the same
  components, and two scripts that each own two jobs. Scope record: feature answers: Brett's Key Decisions; structure: A
  (original, D1); accepted scope: the plan as written plus the corrections below; pending remedies: none.
- **Search:** a Docker `--internal` network with a dual-homed egress proxy is current practice for agent sandboxes
  **[Layer 2]**. Its known pitfalls, a client that ignores `HTTPS_PROXY` and a resolver that still forwards external
  names, are now in KTD2 and its probes
  ([Hermes Agent: network egress isolation](https://hermes-agent.nousresearch.com/docs/user-guide/egress/network-isolation);
  [marekbruns.de: egress controls](https://www.marekbruns.de/en/blog/self-hosted-ai-agents-why-egress-controls-are-a-must);
  [Collabnix: controlling what agents reach](https://collabnix.com/how-to-control-what-ai-agents-can-reach-from-their-sandbox/)).
- **TODOS:** the repository keeps no `TODOS.md`; nothing blocks the plan.
- **Distribution:** nothing ships. `.claude/` never reaches `main` (`guard-main-docs.yml:28`).
- **Result:** scope accepted as-is.

**Reality rows.** Premises checked against the code (`unverified=1`):

| Premise | Claim | Receipt | Verdict |
| --- | --- | --- | --- |
| Skill files | `SKILL.md` and seven references on #746 at `8c72391b` | `git ls-tree` of `.claude/skills/spec-refresh/` | true |
| Precedent table | hardcoded endpoint precedents, through #583's outcomes, none from #764 | `references/mode-2.md:26-47` | true |
| Rule 3 | "a plain read or admin action: those are built, not decided" | `references/mode-2.md:59-60` | true |
| Live-session stop | exists, citing `AGENTS.md` and 2026-10-30 | `references/stops.md:13` | true |
| Stop path | run-start § 3 step 3 reads the task account's comments after the stop | `references/run-start.md:97-104` | true |
| Markers | claim and `claimed` are posted before reconciling | `references/run-start.md:23-33,94-96` | true; KTD4 corrected |
| Diff script | finds `build.rs` beside itself | `scripts/diff-x-openapi-spec.sh:256` | true |
| Spec fetch | hardcoded URL | `scripts/refresh-x-openapi.sh:22` | true |
| Decision record | landed in #370 | `b813a658` | true |
| Workspace split | #174 | `62e4c1a3` | true |
| Reversal | #462 removed the live-session commands | `0496de91` | true |
| Tokens | `RELEASE_TAG_TOKEN`, `RUNNER_CHECK_TOKEN` scopes | `references/task-setup.md:21-26` | true |
| Attachments | agent-skills and agentnative-spec | `references/task-setup.md:52-57` | true |
| Hold script | on #746, absent on `dev` | `scripts/release/spec-refresh-hold.sh` | true |
| Publish workflows | `release.yml`, `release-lib.yml` fire on tags | workflow `on:` keys on #746 | true |
| Scheduled workflows | `spec-drift`, `x-rates-drift`, `release-matrix-check` | workflow `on:` keys on #746 | true; U7 corrected |
| Rulesets on Free | private repositories get none | `gh api …/rulesets` on a private repository: 403 "Upgrade to GitHub Pro" | true |
| Corpus | 32 merged refresh PRs, none open | `gh pr list` search | true |
| Go-live entry | `broadcasts-go-live-one-call` exists | `endpoint-decisions.json:270` | true |
| Docker ask rule | `Bash(docker:*)` asks, even in bypass mode | `~/.claude/settings.json` `permissions.ask` | true; KTD2 corrected |
| Production model | Opus 5.6 | Brett chose it, 2026-12-30 | true |
| Replay credential | `Anthropic API Key - Personal` serves Opus 5.6 | GET `/v1/models/claude-opus-5-6` under the key: 200 | true |
| First replay credential | `Anthropic API Key - Meum` serves Opus 5.6 | the same GET: 200; a 5-token message answered | true |
| Second replay credential | `Anthropic API Key - Streams` serves Opus 5.6 | the same GET: 200; a 5-token message answered | true |
| Full-run approval | every case built once; first pass $139 and 3.8 h, at most $467 and 10.9 h under the cap | U6's measurement; Brett approved `run.sh all`, 2026-12-30 | true |
| Run scope | two decision-only runs per case, no builds; decide legs cost about $1.07 each, so a full pass is about $70 | Brett, 2026-12-30; #523 at `c084062b` | true |
| Rootless Docker | the replay image runs the agent as uid 0 with every capability dropped, since only uid 0 maps to the account | F7 on #805 | true |

```text
REALITY: premise-table pass 21 premises, 20 verified, unverified=1 (production model) docs/plans/2026-12-30-0754-test-spec-refresh-backtest-plan.md:296
REALITY: already-done pass no commit on dev or #746 since 2026-12-12 adds a record, the variable, or a harness; git log --all -S SPEC_REFRESH_BACKTEST empty at 05bbf876
REALITY: surface-check finding cargo-deny 0.22.3 refuses --disable-fetch; claude setup-token, docker network create --internal, endpoint-decisions.sh covered, check-skill.py verified docs/plans/2026-12-30-0754-test-spec-refresh-backtest-plan.md:183
REALITY: binding-decisions pass every Key Decision holds; gstack-decision-search holds none for this plan docs/plans/2026-12-30-0754-test-spec-refresh-backtest-plan.md:112
REALITY: numbers pass projection re-derived 42.7-69.3 h, 10.7-17.3 h at four [estimated] docs/plans/2026-12-30-0754-test-spec-refresh-backtest-plan.md:784; 32 cases [measured: gh pr list --state merged]; 4 file counts [measured: git show --stat 376cbfdf]; 16 cores [measured: nproc]; 93 GB memory [measured: `grep MemTotal /proc/meminfo`]; 1.4 TB free [measured: `df -h /`]
REALITY: deferred-asks pass no linked issue; commands, shortcuts, and raw outcomes each have a check docs/plans/2026-12-30-0754-test-spec-refresh-backtest-plan.md:284
REALITY: pr-count pass no ship policy (one PR per wave default); five PRs, PR5 only if needed, per Brett's merge model docs/plans/2026-12-30-0754-test-spec-refresh-backtest-plan.md:21
```

### 1. Architecture

**Two shapes.** A, the plan: one container per replay on an internal network, stubs for GitHub and the spec, a shell
runner, and a Python scorer, behind `run.sh <case|all>`. B: `claude -p` on the host in throwaway clones under Claude
Code's own sandbox, with a domain allowlist. B reads the host's files unless each path is denied, so `~/.xurl` and
`~/.config/gh` stay one missing rule away (R14), and its gates would share the host's toolchains. A hides containers,
networks, stubs, and offline inputs behind one command with three flags: the deeper module. Pick A.

**Red flags.** One: a hand-synced list. `expected.json` keys items by drift line, and the diff script produces those
lines, so a change to its output would leave items unscored (F3). The outcome vocabulary lives in the skill and in
`score.py`. A value outside it scores wrong at once, so that pair fails loudly and stays. No other flag applies.

- [CRITICAL] (confidence: 7/10) plan:U5, U6 Verification — F10. The container holds the Claude Code token (KTD2); the
  agent writes free text into `target` and `reason` (KTD4); `report.md` renders them and is posted on #746, which is
  public. A prompt steered by spec or PR text could carry the token there. Fixed in U5: closed-set rendering, plus a
  token-shaped test.
- [INFORMATIONAL] (confidence: 9/10) plan:KTD2 — F9. `Bash(docker:*)` is an ask rule, and a slot denies every ask, so a
  bare `docker` command from a slot fails; cleanup checks in the Definition of Done would too. Fixed: docker only inside
  `run.sh` and `prep.sh`, which remove what they created on exit; `score.py` runs by its path.
- [INFORMATIONAL] (confidence: 8/10) plan:KTD2 — F13. An internal network stops direct routes, but the agent must reach
  the proxy through `HTTPS_PROXY`, and its resolver may still forward external names, a channel past the proxy. The old
  probe "a socket to the Anthropic API host connects" cannot pass on an internal network. Fixed in KTD2 and U4.
- [INFORMATIONAL] (confidence: 8/10) plan:U7 — F5. The rehearsal repository would run `spec-drift.yml` on its schedule
  and could open a refresh PR, which the skill would take by its title. The plan also left `main` unnamed. Fixed in U7.
- [INFORMATIONAL] (confidence: 6/10) plan:KTD2 — F7. Medium confidence, verify: Claude Code's telemetry, error reports,
  and update checks go to hosts the proxy refuses, which would muddy the proxy log the isolation check reads. Fixed:
  nonessential traffic off, the plugin in the image, no Docker socket.

Dispositions: F10 accepted (D2); F9, F13, F5, F7 accepted as corrections (ledger, no question needed).

### 2. Code Quality

- [INFORMATIONAL] (confidence: 8/10) plan:KTD3 — F1. The stub answered only the case PR's reads, but run-start reads the
  account, the release-mode variable, pending work, open PRs to `main`, and release runs before any reconciling
  (`references/run-start.md:7-11,59-65`), and a stop opens an issue (`references/stops.md:61`). Every smoke run would
  have ended as a harness error. Fixed in KTD3 and U4.
- [INFORMATIONAL] (confidence: 8/10) plan:KTD4 — F2. "Ends before it posts any marker" contradicts the claim and
  `claimed` markers posted at run-start § 3 step 2. Fixed: after those, before `reconciled` or a stop.
- [INFORMATIONAL] (confidence: 7/10) plan:R5, KTD5 — F8. `references/stops.md:3` ends the run at a stop, and a missing
  row scores wrong, so a correct stop could score wrong. Fixed: classify every item before acting on a stop (KTD4, U2).
- [INFORMATIONAL] (confidence: 9/10) plan:KTD2 — F11. cargo-deny 0.22.3:
  `error: unexpected argument '--disable-fetch' found`; offline is the global `--offline`. Bases from #523 pin 0.20.2;
  bases before `.github/tool-versions` pin nothing. Fixed in KTD2, with a U4 test.
- [INFORMATIONAL] (confidence: 7/10) plan:U3 — F3, the hand-synced list above. Fixed: `--check-expected` checks item-set
  equality.
- [INFORMATIONAL] (confidence: 8/10) plan:U4 Files — F4. `AGENTS.md` ships to `main`, and `.claude/` does not
  (`guard-main-docs.yml:28`); the § Testing line would name a path `main` lacks. Fixed: "on `dev`", as line 744 on #746
  does.

Shared code: none proposed; the stubs and the scorer share no behavior with existing code. Dispositions: all six
accepted as corrections.

### 3. Tests

Framework: bats for the shell, `score.py`'s fixtures through bats, and the backtest itself as the skill's eval.

```text
CODE PATHS                                            USER FLOWS
[+] backtest/prep.sh                                  [+] A slot runs the backtest
  ├── [★★  PLANNED] clone holds no descendant (#794)    ├── [GAP→PLANNED] [→EVAL] skill vs settled outcomes, run.sh all
  ├── [★★  PLANNED] single crate, no record (#124)      ├── [★★  PLANNED] [→EVAL] commit 1 vs commit 2 on #409, #764
  ├── [★★  PLANNED] base gates fail → harness-broken    └── [★★  PLANNED] [→E2E] (headless) release half on rehearsal
  ├── [GAP→PLANNED] prep reused across skill refs     [+] Brett reads report.md
  └── [GAP→PLANNED] cargo-deny offline per pin          ├── [★★  PLANNED] sections, rule-origin apart
[+] backtest/run.sh                                     └── [GAP→PLANNED] agent text cannot reach the report
  ├── [★★★ PLANNED] prerequisites missing → exit 2
  ├── [★★  PLANNED] old --skill-ref refused
  ├── [★★  PLANNED] complete runs reused
  ├── [★★  PLANNED] incomplete run → exit 2
  ├── [★★  PLANNED] pause under 60 GB
  └── [GAP→PLANNED] cleanup on exit and interrupt
[+] stubs/gh, stubs/curl
  ├── [★★★ PLANNED] case PR reads, writes logged, refusals
  └── [GAP→PLANNED] run-start reads, stop writes
[+] network and proxy
  └── [GAP→PLANNED] no route, no DNS, proxy only, no socket
[+] score.py
  ├── [★★★ PLANNED] every verdict class, agreement, exit codes
  └── [GAP→PLANNED] item set equals body drift lines

COVERAGE: 25/25 paths have a planned test after review  |  gaps found: 8, all added to U3, U4, U5
QUALITY: ★★★:4 ★★:15  |  GAPS open: 0
```

Legend: ★★★ behavior + edge + error | ★★ happy path | ★ smoke check; [→E2E] needs an integration run; [→EVAL] an LLM
eval.

Regression: PR2 changes the production skill's behavior; U6's baseline at commit 1 against commit 2 is the regression
contract, already approved in the plan. PR3's `ci.yml` step touches a gated path, so the surface-bump tests run on that
PR. No test retires. The test plan is at
`~/.gstack/projects/brettdavies-xurl-rs/brett-dev-eng-review-test-plan-20261230-091500.md`.

### 4. Performance

- [INFORMATIONAL] (confidence: 7/10) plan:KTD7 — F12. Prep depends on the case alone, yet `run.sh` prepped each time, so
  every fix round would rerun 32 base pre-push runs (tens of minutes each, cold). Fixed: prep is kept per case.
- [INFORMATIONAL] (confidence: 6/10) plan:KTD10 — F6. Medium confidence, verify: four containers at 4 CPUs and 20 GB
  take all 16 of the host's cores and 80 of its 93 GB, while slots run pre-push under `timeout 1500`. Fixed: the prime
  starts the full run when no slot is building (D3).

Scale: 96 agent runs and 32 builds in the first pass; disk 1.4 TB free against a 60 GB floor. Dispositions: both
accepted.

### Failure modes

| Path | Realistic failure | Covered by | Seen by |
| --- | --- | --- | --- |
| Prep | an old base no longer builds offline | harness-broken, named; prep test | clear error |
| Stub | the skill calls a route the stub lacks | refusal, harness error; F1 test | clear error |
| Container | the API fails or the usage window closes | incomplete, exit 2; test | clear error |
| Network | a DNS or no-proxy path out | probes before any full run | clear error |
| Report | agent text carries a secret to #746 | closed-set rendering; F10 test | was silent: critical gap, fixed |
| Rehearsal | a drift run opens a competing refresh PR | scheduled workflows disabled | was silent, fixed |
| cargo-deny | wrapper flag refused at every base | per-pin offline flag; F11 test | clear error |
| Host | the full run starves a slot's pre-push | scheduling (D3) | exit 124 in the slot |

Critical gaps: one found (the report), none left open.

### NOT in scope

- Seeding a build's target directory from prep's warm build: U6's measurement decides, and the budget stop covers an
  overrun.
- A secret scanner over the report: closed-set rendering covers it with no new tool.
- #746's `ci.yml` comment that calls `.claude/` absent from the checkout, while #746 tracks the skill there: U8's code
  review of #746 meets it.

### What already exists

- The body scripts and the base's own pre-push, reused (KTD1, KTD2).
- CI's bats installation in `Release scripts`, reused for the harness step (U4).
- `slot-unattended.sh`, which denies every ask in a slot: the reason docker stays inside the scripts (F9).
- `docs/solutions/developer-experience/eval-driven-skill-refresh-discipline.md`: the baseline-then-fix order U6 follows.

### Parallelization

| Step | Modules touched | Depends on |
| --- | --- | --- |
| PR1 | `AGENTS.md` | — |
| PR2 to PR5 | `.claude/skills/spec-refresh/`, `ci.yml`, `AGENTS.md` | PR2's commit 2 on PR1 |
| U8 | #746's branch | PR2 to PR5 |

Lane A: PR1. Lane B: PR2 → PR3 → PR4 → PR5, in one slot. Launch A and B together; B's merge of `origin/dev` waits on A.
U8 follows B. Conflict: both lanes touch `AGENTS.md`, in different sections; B merges `dev` after A lands.

### Implementation Tasks

Synthesized from this review's findings; each is folded into the unit named.

- [ ] **T1 (P1, human: ~2h / CC: ~15min)** — stubs — Answer every `github.md` call a run makes before `reconciled` or a
  stop
  - Surfaced by: Code Quality F1. Files: `backtest/stubs/gh`, `backtest/tests/stubs.bats`. Verify: `bats`.
- [ ] **T2 (P1, human: ~30min / CC: ~5min)** — skill — End decide mode after the claim markers; classify every item
  before a stop
  - Surfaced by: F2, F8. Files: `references/run-start.md`, `references/stops.md`. Verify: U6 baseline records.
- [ ] **T3 (P1, human: ~1h / CC: ~5min)** — scorer — Check `expected.json` items against each body's drift lines
  - Surfaced by: F3. Files: `backtest/score.py`, `backtest/tests/score.bats`. Verify: `--check-expected`.
- [ ] **T4 (P2, human: ~5min / CC: ~1min)** — docs — Say "on `dev`" in the `AGENTS.md` § Testing line
  - Surfaced by: F4. Files: `AGENTS.md`. Verify: pre-push.
- [ ] **T5 (P1, human: ~30min / CC: ~5min)** — rehearsal — Name `main` and `dev`, and disable the scheduled workflows
  - Surfaced by: F5. Files: none committed. Verify: U7's scenarios.
- [ ] **T6 (P2, human: ~5min / CC: ~1min)** — operations — Start `run.sh all` when no slot is building
  - Surfaced by: F6. Files: none. Verify: the prime's slot list before launch.
- [ ] **T7 (P1, human: ~2h / CC: ~15min)** — container — Nonessential traffic off, no socket, `HTTPS_PROXY`, a dead
  resolver, IPv6 off
  - Surfaced by: F7, F13. Files: `backtest/Dockerfile`, `backtest/run.sh`, `backtest/tests/`. Verify: U4 probes.
- [ ] **T8 (P1, human: ~1h / CC: ~10min)** — runner — Docker only inside the scripts, cleanup on exit, `score.py` by
  path
  - Surfaced by: F9. Files: `backtest/run.sh`, `backtest/prep.sh`, `backtest/score.py`. Verify: cleanup test.
- [ ] **T9 (P1, human: ~1h / CC: ~10min)** — scorer — Render record fields only from closed sets
  - Surfaced by: F10. Files: `backtest/score.py`, `backtest/tests/score.bats`. Verify: token-shaped fixture.
- [ ] **T10 (P1, human: ~1h / CC: ~10min)** — prep — Run cargo-deny offline with the base pin's flag; pin old bases
  - Surfaced by: F11. Files: `backtest/stubs/cargo-deny`, `backtest/prep.sh`. Verify: wrapper test at #124 and #523.
- [ ] **T11 (P2, human: ~1h / CC: ~10min)** — prep — Keep and reuse prep per case
  - Surfaced by: F12. Files: `backtest/prep.sh`, `backtest/run.sh`. Verify: reuse test.

Effort assumes ratios of about 20x for fixes with tests and 50x for tests alone.

### Completion summary

- Step 0: Scope Challenge — scope accepted as-is
- Reality rows: 7/7 applicable rows emitted, 1 unverified premise
- Architecture Review: 5 issues found
- Code Quality Review: 6 issues found
- Test Review: diagram produced, 8 gaps identified
- Performance Review: 2 issues found
- NOT in scope: written
- What already exists: written
- TODOS.md updates: 0 items proposed (no `TODOS.md`; nothing deferred needs one)
- Failure modes: 1 critical gap flagged, fixed in the plan
- Unresolved decisions: 0 in this review
- Outside voice: codex, disabled by `codex_reviews`
- Parallelization: 2 lanes, 1 parallel / 1 sequential
- Lake Score: 3/3

### Suppressed findings

- (confidence: 4/10) The KTD4 vocabulary lives in the skill and in `score.py`; a change to one fails the backtest
  loudly, so no derivation is proposed.

## Decision ledger

Each choice was decided from evidence while the session ran unattended, as Brett's rule for plan reviews allows.
Corrections that change no approved behavior (F1 to F5, F7 to F9, F11 to F13) are recorded in the sections above and
need no entry.

### D1: File arrangement

Finding: Scope Challenge complexity gate, plan:Implementation Units, reviewer plan-eng-review. Plan baseline: five PRs,
`run.sh`, `prep.sh`, three stubs, `score.py` (plan as reviewed). Runtime evidence: no code exists yet; the arrangement
is proposed. Comparison grid: arrangement — current: original; A: original; B: fold prep and stubs (two to three fewer
files, same components). Every other value fixed. Question D1: keep the original arrangement or fold prep into the
runner and the stubs into one dispatcher? Recommendation: A, because each script keeps one job (SRP) and the components
stay the same. Header: Arrangement Options: A) Original arrangement Keep `prep.sh` and the three stubs separate. B)
Smaller arrangement Fold `prep.sh` into `run.sh` and the stubs into one dispatcher.

State: approved Actual answer: A, auto-decided from evidence (unattended run, 2026-12-30) Accepted scope: the
arrangement as planned. History: none.

### D2: What the report may quote from a record

Finding: F10, CRITICAL, confidence 7, plan:U5, reviewer plan-eng-review. Plan baseline: the report shows each
non-matching item's row (U5). Runtime evidence: `#746` is public; KTD2 puts the token in the container; KTD4's `target`
and `reason` are free text. Comparison grid: report contents — current: rows verbatim; A: closed-set fields only, else
`<unrecognized>`; B: rows verbatim plus a secret scan before posting. Every other value fixed. Question D2: how does the
report keep agent-written text off a public PR? Recommendation: A, because it needs no new tool and matches U5's rule
that a value outside the sets is a missing row. Header: Report text Options: A) Closed-set rendering Render only values
from KTD4's sets and verified targets; test a token-shaped value. B) Verbatim plus a scan Keep rows verbatim and scan
the report for secrets before posting.

State: approved Actual answer: A, auto-decided from evidence (unattended run, 2026-12-30) Accepted scope: U5 approach
and test as written above. History: none.

### D3: When the full run starts

Finding: F6, INFORMATIONAL, confidence 6, plan:KTD10, reviewer plan-eng-review. Plan baseline: four at a time, caps of 4
CPUs and 20 GB (KTD10). Runtime evidence: 16 cores and 93 GB on the host (`nproc`, `free`). Comparison grid: start
condition — current: unstated; A: the prime starts it when no slot is building; B: lower the caps to two CPUs.
Parallelism and budget fixed. Question D3: how does the full run share the host with slots? Recommendation: A, because
it keeps the measured budget and slots' pre-push timeouts both intact. Header: Host share Options: A) Start when idle
The prime starts `run.sh all` when no slot is building. B) Lower the caps Halve each container's CPUs and stretch the
run.

State: approved Actual answer: A, auto-decided from evidence (unattended run, 2026-12-30) Accepted scope: the KTD10
sentence as written above. History: none.

Approval readiness: PASS (D1, D2, D3: auto-decisions recorded above; corrections cite their evidence).

## Review log

- 2026-12-30: plan written.
- 2026-12-30: `/compound-engineering:ce-doc-review` started (round 1 of 1).
- 2026-12-30: `/compound-engineering:ce-doc-review` finished: five reviewers; corrections applied to isolation, the
  check and scoring rules, run counts, the budget, the rehearsal's reach, and delivery order; one decision (rehearsal
  repository visibility) left for Brett.
- 2026-12-30: Brett chose a public rehearsal repository (Key Decisions).
- 2026-12-30: `/plan-devex-review` started (round 1 of 1).
- 2026-12-30: `/plan-devex-review` finished: score 5.5 to 7.5; a prerequisite check, exit codes, reuse of complete runs,
  per-item transcript links, and the harness's discoverability added to U4 and U5; outside voice disabled; no decision
  left open.
- 2026-12-30: `/plan-eng-review` started (round 1 of 1).
- 2026-12-30: `/plan-eng-review` finished: 13 issues, all folded into the plan: the `gh` stub's run-start reads, the
  decide-mode stop point, every item classified before a stop, offline cargo-deny per pin, DNS and proxy isolation,
  docker kept inside the scripts, closed-set report text, the rehearsal's scheduled workflows, prep reuse, and host
  scheduling; one critical gap (agent text reaching the public report) fixed; outside voice disabled; no decision left
  open.
- 2026-12-30: PR2 (#803) `ce-code-review` round 1 started, on the two skill commits at 7f1e8b42.
- 2026-12-30: PR2 (#803) `ce-code-review` round 1 ended: not ready, P0 0, P1 1, P2 5, P3 2. The verdict and each
  finding's disposition are on the PR.
- 2026-12-30: PR2 (#803) `ce-code-review` round 2 started, on round 1's P1 fix at 8e26739e.
- 2026-12-30: PR2 (#803) `ce-code-review` round 2 ended: ready, P0 0, P1 0, no findings; the verdict is on the PR.
- 2026-12-30: PR3 (#804) `ce-code-review` round 1 started, at 70e4a132.
- 2026-12-30: PR3 (#804) `/devex-review` round 1 started, on `run.sh`, `prep.sh`, `score.py`, and the README at
  70e4a132.
- 2026-12-30: PR3 (#804) security audit round 1 started, at 70e4a132.
- 2026-12-30: PR3 (#804) `/devex-review` round 1 ended: score 6/10, P0 0, P1 1, P2 6, P3 4. The verdict and each
  finding's disposition are on the PR.
- 2026-12-30: PR3 (#804) security audit round 1 ended: no P0 or P1, P2 2, P3 4. A test confirmed the P2 the audit marked
  unverified: a replay reached a host listener at the internal bridge's gateway. The verdict is on the PR.
- 2026-12-30: PR3 (#804) `ce-code-review` round 1 ended: not ready, P0 0, P1 5, P2 10, P3 1. The verdict and each
  finding's disposition are on the PR.
- 2026-12-30: PR3 (#804) `ce-code-review` round 2 started, on round 1's five P1 fixes at d9af0e96.
- 2026-12-30: PR3 (#804) `ce-code-review` round 2 ended: ready with fixes, P0 0, P1 3, P2 3, P3 2. Two pre-existing P1s
  it found are fixed in PR3 too. The verdict and each finding's disposition are on the PR.
- 2026-12-31: PR4 (#805) `ce-code-review` round 1 started, at d1056838.
- 2026-12-31: PR4 (#805) security audit round 1 started, at d1056838, on the replay container's isolation and the key's
  path into it.
- 2026-12-31: PR4 (#805) `ce-code-review` round 1 ended: ready with fixes, P0 0, P1 0, P2 1, P3 4. The verdict and each
  finding's disposition are on the PR.
- 2026-12-31: PR4 (#805) security audit round 1 ended: ready with fixes, P0 0, P1 0, P2 1, P3 6. Egress reaches only the
  proxy's one host, writes stay in the container's layer and its work directory's mounts, and the key appears in no
  process list, log, layer, or record. The verdict is on the PR.
- 2027-01-01: PR5 (#806) `ce-code-review` round 1 started, at 25cb6ca5.
- 2027-01-01: PR5 (#806) security audit round 1 started, at 25cb6ca5, on the release gate's file check and the
  `release.env` it now sources.
- 2027-01-01: PR5 (#806) security audit round 1 ended: no P0 or P1, P2 1, P3 3. The P2: the gate accepted any change to
  the skill's `SKILL.md`, which ships inside `xr`, where a release moves only its `xr-version` line. The verdict and
  each finding's disposition are on the PR.
- 2027-01-01: PR5 (#806) `ce-code-review` round 1 ended: ready, P0 0, P1 0, P2 0, P3 2. The verdict and each finding's
  disposition are on the PR.
- 2027-01-01: U8, #746 `ce-code-review` round 1 started, on its full diff against `dev` at 875824a9.
- 2027-01-01: U8, #746 security audit round 1 started, at 875824a9, on the release workflow's merge token and the
  untrusted text the workflows and the task read.
- 2027-01-01: U8, #746 security audit round 1 ended: not ready, P0 0, P1 2, P2 6, P3 5. The P1s: the skill's
  untrusted-text rule leaves out X's spec, which the drift workflow copies into a body the task's own account posts, and
  the release gate checks a release's file names, not their content.
- 2027-01-01: U8, #746 `ce-code-review` round 1 ended: ready with fixes, P0 0, P1 0, P2 7, P3 8. Of the 2026-12-12
  review's findings, #1, #4, and #6 are fixed, #2, #3, and #5 partly, and #7 not.
- 2027-01-01: U8, #746 security audit round 2 started, at 2229d1f1, on the fixes since 875824a9 and round 1's two P1s.
- 2027-01-01: U8, #746 security audit round 2 ended, at 2229d1f1: pass, P0 0, P1 0, P2 4, P3 4. Both round-1 P1s are
  fixed. Six of its findings are fixed in 21394396. F4, a release token any branch can read, and F7, a release that
  names a refresh already shipped, close before `SPEC_REFRESH_RELEASE=full`.
- 2027-01-01: U8, the skill fixes' rerun, at 21394396: #409 and #583, two decision runs each, 0 wrong, $4.22 on
  `Anthropic API Key - Streams`. It covers two cases, not KTD7's 32, as U8 says.

## GSTACK REVIEW REPORT

| Review | Trigger | Why | Runs | Status | Findings |
| --- | --- | --- | --- | --- | --- |
| CEO Review | `/plan-ceo-review` | Scope & strategy | 0 | — | — |
| Outside Review | codex, default-on in plan reviews | Independent 2nd opinion | 2 | disabled | — |
| Eng Review | `/plan-eng-review` | Architecture & tests (required) | 1 | CLEAR | 13 issues, 0 critical gaps |
| Design Review | `/plan-design-review` | UI/UX gaps | 0 | — | — |
| DX Review | `/plan-devex-review` | Developer experience gaps | 1 | ISSUES OPEN | score: 5.5/10 → 7.5/10, TTHW: 20-50 min est. → current trajectory (model-run floor) |

- **OUTSIDE COVERAGE:** codex, plan-review phase, disabled by `codex_reviews` in both the devex and the eng review; no
  outside findings.
- **VERDICT:** ENG CLEARED — ready to implement. The DX review's findings are applied in the plan.

NO UNRESOLVED DECISIONS
