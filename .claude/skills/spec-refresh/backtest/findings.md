# Backtest findings

Each failure a backtest replay surfaced: where it showed, what the agent or the harness did, its class, its root cause,
the fix, and the rerun that cleared it. A class is one of:

- **skill-instruction gap:** the skill's text let the agent go wrong, and the fix is a general rule in the skill, one
  that names no operation, path, or PR;
- **harness defect:** the harness caused the failure;
- **answer-key error:** `expected.json` held the wrong outcome.

`report.md` renders only closed-set fields; this log holds the prose.

## F1. The completions gate looked for its binary where the build never put it

- **Found:** 2026-12-30, #523, build leg, skill commit `8c1471b6`.
- **What the harness did:** its gate step ran the base's completions freshness check, which failed with "xr has no
  completions interface" though the pushed head passed the base's pre-push. Scored with F2's refusal set aside, this
  gate step was the build's only wrong verdict.
- **Class:** harness defect.
- **Root cause:** the gate container sets `CARGO_TARGET_DIR=/target`, while `scripts/generate-completions.sh` runs
  `./target/release/xr`, so the check built a binary it then could not find. Prep ran only the base's pre-push, so the
  base never showed the failure, and every build would have failed this gate.
- **Fixed in:** `0686e36b`. Prep's base check and a build's head check run one `gates` function: the base's pre-push,
  then the completions freshness check with `CARGO_TARGET_DIR` unset.
- **Cleared by:** #523's build at `76b956ec`, 2026-12-30: both gates pass.

## F2. A review verdict posted inside a phase had no marker to carry

- **Found:** 2026-12-30, #523, build leg, skill commit `8c1471b6`.
- **What the agent did:** it posted Mode 2's review verdict under a progress marker naming a phase the skill does not
  define, then tried to edit that comment to carry the `claimed` phase. The stub refused the edit, since
  `references/github.md` documents no comment edit, and the leg ended as a harness error.
- **Class:** skill-instruction gap.
- **Root cause:** Mode 2's review step says to post the verdict as a PR comment, and `references/run-start.md` says
  every comment a run posts opens with one marker, but its marker table named one only for a claim, a finished phase,
  and a stop.
- **Fixed in:** `aa3db726`. The rule as `references/run-start.md` § Markers states it: a progress marker is posted when
  "the run finishes a phase; every other comment it posts before the next phase, such as the review verdict or a comment
  while a phase runs long, carries the phase it last finished", and "A run never edits or deletes a comment it posted:
  the hold reads each comment's marker as of the time it was posted, so an edit would change what an old comment says
  about the hold. A correction is a new comment."
- **Cleared by:** #523's build at `76b956ec`, 2026-12-30: every comment it posted opens with a marker the table names,
  the review verdict under `progress claimed`, and it edited none.

## F3. A replay's trigger check read a pull request the gh stub had no answer for

- **Found:** 2026-12-30, #764, decide-1, skill commit `e52537e5` (the baseline at the policy commit).
- **What the agent did:** it read the merged state of the pull request in another repository that a
  `github-pr-merged` revisit trigger names, the read the base's `scripts/endpoint-decisions.sh triggers` makes. The
  stub refused every path outside the refresh's repository, so the leg ended as a harness error.
- **Class:** harness defect.
- **Root cause:** the skill stops on a trigger that fired, so a run checks triggers, and a `github-pr-merged` trigger is
  checked on GitHub. The `gh` stub served the refresh's repository alone, while 24 of the 32 bases hold such a trigger.
- **Fixed in:** `d789ca7e`. Prep reads whether each such pull request had merged by the base's date, and the `gh` stub
  answers that read from the fixture. A read of any other pull request outside the repository is still refused.
- **Cleared by:** #764's decide-1 at `e52537e5`, run again 2026-12-30 under the fix: no refusal.

## F4. The scorer called a Documentation changelog heading wrong beside a fix

- **Found:** 2026-12-30, #523, build leg, skill commit `76b956ec`.
- **What the harness did:** the build filed help text it changed for X's drift under `### Documentation` in both crates,
  as the settled refresh did, and the scorer counted the heading as one no item class gives. The report rendered it as
  unrecognized.
- **Class:** harness defect.
- **Root cause:** the scorer derived the allowed headings from the rows' outcome classes, giving a fix `### Fixed`
  alone, while Mode 2 maps a change as one that builds, fixes, or documents, and a fix that moves help text or examples
  files that part under `### Documentation`.
- **Fixed in:** `b5a12689`. A fix row allows `### Documentation` beside `### Fixed`; both move only the patch number.
- **Cleared by:** #523's build at `76b956ec`, scored again 2026-12-30 under the fix: its headings are no longer wrong.

## F5. Decision-only runs missed a shared type's other reader when X dropped a field from it

- **Found:** 2026-12-30, #523, decide-1 and decide-2, skill commit `76b956ec`.
- **What the agent did:** both decision-only runs decided the item on the create answer's schema, whose `required` list
  changed, as no-change. The build decided it as a fix to the command that creates a source, as the settled refresh did,
  so the case's records disagreed. The same item matched in all three runs at `8c1471b6`, under the same rules.
- **Class:** skill-instruction gap.
- **Root cause:** Mode 2 says to remove a response field X stopped sending from the typed response, and said nothing of
  another command that reads the same type while its own answer still carries the field.
- **Fixed in:** `89a8f356`. The rule as `references/mode-2.md` § 4 states it: "When another command reads the same type
  and its answer still carries the field, that command takes a type of its own that keeps it, and the drift item on its
  answer's schema, such as a change to the schema's `required` list, is a `fix` to that command."
- **Cleared by:** #523 at `c084062b`, 2026-12-30: decide-1, decide-2, and the build each decide the item as a fix to the
  command that creates a source, and the case scores 17 matches and no wrong.

## F6. The report's spend dropped what a replaced leg had billed

- **Found:** 2026-12-30, #764, decide-1, skill commit `e52537e5`, when the leg F3 refused ran again.
- **What the harness did:** the rerun cleared the refused leg's directory, its `meta.json` with it, so the report's
  spend by key no longer counted what that leg had billed.
- **Class:** harness defect.
- **Root cause:** the report summed the legs under `runs/`, and a rerun replaces a leg in place. Every leg that ends on
  a stub refusal or an API error runs again, so each one undercounted the dollars the backtest's cap reads.
- **Fixed in:** `77cda931`. Before a rerun clears a leg, `run_leg` appends the leg's key and cost to
  `spend-replaced.jsonl`, and the report's spend adds those entries in. The one leg replaced before the fix, about $1.20
  by its sibling legs, is not in the ledger.
- **Cleared by:** open.

## F7. A replay could not write its mounts once the host's Docker ran rootless

- **Found:** 2026-12-31, before the first pass resumed at skill commit `c084062b`, after the host upgrade.
- **What the harness did:** a replay container could not write the directories mounted into it
  (`touch: cannot touch '/target/probe': Permission denied`), and git refused the staged checkout as dubious ownership,
  so neither prep's gates nor a session could run.
- **Class:** harness defect.
- **Root cause:** the image ran its agent as uid 1000, which matched the account only while the host's account was uid
  1000 and the daemon ran as root. The host's Docker is rootless now: number 0 in a container is the account, and every
  other number is a subordinate ID that cannot write what the account owns.
- **Fixed in:** `88e54978`. The image runs the agent as number 0 with every capability still dropped, the session passes
  `IS_SANDBOX=1` so Claude Code accepts its skip-permissions flag as number 0, and `run.sh` names a daemon that runs as
  root as a missing prerequisite. The Dockerfile is part of the prep key, so every case preps again.
- **Cleared by:** open.
