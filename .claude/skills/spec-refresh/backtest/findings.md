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
- **Cleared by:** open.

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
- **Cleared by:** open.
