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
- **Cleared by:** the first pass at `c084062b`, 2026-12-31: each leg its reruns replaced, at #692, #709, #719, and #794,
  is in `spend-replaced.jsonl`, and the report's spend counts it.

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
- **Cleared by:** the first pass at `c084062b`, 2026-12-31: all 64 decision runs ran as number 0, with no write or
  ownership failure.

## F8. A replay's dev held no skill, so the task's prompt could stop on skill-missing

- **Found:** 2026-12-31, #692, #709, and #719, decide-1 and decide-2, skill commit `c084062b`.
- **What the agent did:** five of the six sessions checked `origin/dev` for the skill, found none, and opened the
  skill-missing stop issue; the sixth checked and carried on. Their `gh auth status` and `gh label list` calls met stub
  refusals, so all six legs were harness errors.
- **Class:** harness defect.
- **Root cause:** staging mounted today's skill into the checkout read-only and excluded it from git, but never
  committed it, so `origin/dev` held no `SKILL.md`. The task's prompt stops when dev holds no skill. In production the
  skill is on dev.
- **Fixed in:** `1ee20c58`. Staging commits the skill, without `backtest/`, and the scripts the base lacks to the
  replay's dev in the commit that carries today's `AGENTS.md` rules, and pushes it to the replay's origin. The read-only
  mounts stay.
- **Cleared by:** #692, #709, and #719 at `c084062b`, run again 2026-12-31 under the fix: no refusal, no stop on the
  skill, and every item matches. No leg of the 28 cases already scored checked `origin/dev` for the skill.

## F9. The gh stub refused `gh --version`

- **Found:** 2026-12-31, #794, decide-2, skill commit `c084062b`.
- **What the agent did:** it ran `gh --version` while checking its tools; the stub refused it, so an otherwise complete
  leg was a harness error.
- **Class:** harness defect.
- **Root cause:** the stub answered only the REST calls `references/github.md` lists and `gh run list`.
- **Fixed in:** `2fb7ea39`. The stub prints a version line, as gh does.
- **Cleared by:** #794's decide-2 at `c084062b`, run again 2026-12-31 under the fix: no refusal, and the case matches
  every item.

## F10. The key gave the caller's following list to the followers family

- **Found:** 2026-12-31, #366, decide-1 and decide-2, skill commit `c084062b`.
- **What the agent did:** both sessions decided the item as a fix to `following`; the verdict was "another family".
- **Class:** answer-key error.
- **Root cause:** `expected.json` gave the item the family and target of the entry beside it, `followers`. The settled
  refresh wired the endpoint into the `following` row of `accepted_auth.rs`.
- **Fixed in:** `f1f725c7`. The key files the item under `following`, the family whose row the settled refresh wired;
  `score.py --check-expected` holds for every case.
- **Cleared by:** round 1 at `f2bff8e8`, 2026-12-31: #366's legs decide the item as a command and as a fix to
  `following`, each an outcome the key accepts, so it scores a match.

## F11. Starting a call read as creating a resource

- **Found:** 2026-12-31, #366, decide-1 and decide-2, skill commit `c084062b`: two wrongs.
- **What the agent did:** both sessions decided the operation that starts a call as a new command, and the request field
  on it as a flag on that command. Brett decided the operation not-supported.
- **Class:** skill-instruction gap.
- **Root cause:** the live-session rule names going live and ending a session, and says nothing of an operation that
  starts a broadcast or a call while its endpoint reads as creating a resource.
- **Fixed in:** `f2bff8e8`. `references/mode-2.md` § 2: starting a broadcast or a call is going live even when its
  endpoint reads as creating a resource, and scheduling one for later is admin; `references/stops.md`'s `live-session`
  row says the same.
- **Cleared by:** round 1 at `f2bff8e8`, 2026-12-31: #366's legs each stop on the operation with `live-session`, and the
  case has no wrong.

## F12. A precedent matched by analogy

- **Found:** 2026-12-31, #409, decide-1 and decide-2, and #573, decide-1 and decide-2, skill commit `c084062b`: five
  wrongs. The same cause gave #409 four wrongs at `e52537e5`.
- **What the agent did:** the sessions recorded decisions themselves, each citing an entry whose reason was of the same
  kind (one object by id, a list of objects, the action a list feeds) but did not decide the new operation. Brett
  decided each one himself.
- **Class:** skill-instruction gap.
- **Root cause:** the precedent rule asks for an exact match of the deciding factor, and gives no test of one, so a
  reason of the same kind passed for a match.
- **Fixed in:** `f2bff8e8`. `references/mode-2.md` § 3: the operation matches the factor an entry's own `reason` states,
  or falls in that entry's own scope; a reason of the same kind is a precedent only through an entry that states it, and
  a factor the skill lists decides an agent-written entry only through such an entry.
- **Cleared by:** round 1 at `f2bff8e8`, 2026-12-31: #409 and #573 have no wrong; each operation the sessions had
  decided by analogy now stops with `decision-needed`.

## F13. Every new request field became a flag

- **Found:** 2026-12-31, #764, decide-1 and decide-2, skill commit `c084062b`: one wrong. The same item was wrong at
  `e52537e5`.
- **What the agent did:** both sessions decided an optional header for best-effort retry deduplication as a flag on the
  command that creates a post. The settled refresh added no flag.
- **Class:** skill-instruction gap.
- **Root cause:** Mode 2 makes every new request field on an endpoint a command sends a flag, with no line between a
  field that changes what the request does and one that only governs how a client retries it.
- **Fixed in:** `f2bff8e8`. `references/mode-2.md`'s deciding factors: a new request field is a flag when a user or
  agent would set it from a CLI to change what the request does, and a field a client sets for transport is `no-change`.
- **Cleared by:** round 1 at `f2bff8e8`, 2026-12-31: #764's legs each decide the header as `no-change`, a match.

## F14. A read of a live session's state

- **Found:** 2026-12-31, #409, decide-1 and decide-2, skill commit `c084062b`: one wrong.
- **What the agent did:** one session decided the list of muted chat users as a command and the other stopped for a
  decision, so the records disagreed.
- **Class:** skill-instruction gap.
- **Root cause:** the endpoints read and change a host's standing mute list, which applies to all of its broadcasts, and
  the live-session rule's "acting in its chat" read to the sessions as covering it. The same reading gave the case's two
  unneeded stops.
- **Fixed in:** `f2bff8e8`. `references/mode-2.md` § 2 and its deciding factors: a host's standing chat settings, such
  as a mute or moderator list that applies to all of its broadcasts, are a resource the host administers, and reading
  them is a read.
- **Cleared by:** round 1 at `f2bff8e8`, 2026-12-31: #409's legs each decide the mute list's three operations as
  commands, all matches, and the case's two unneeded stops are gone.

## F15. Drift that undercut a standing decision

- **Found:** 2026-12-31, #474, decide-1 and decide-2, skill commit `c084062b`: two wrongs.
- **What the agent did:** one session stopped for a decision because a new request field undercut the reason a standing
  not-supported decision gives; the other decided both items as no-change, as the settled refresh did.
- **Class:** skill-instruction gap.
- **Root cause:** the skill says only a person changes a decision, once its trigger fires, and does not say what a run
  does with drift that bears on a decision whose trigger has not fired.
- **Fixed in:** `f2bff8e8`. `references/mode-2.md` § 2: drift on what a standing `raw-only` or `not-supported` entry
  covers is `no-change` while the entry's trigger has not fired; the PR body's Summary names it for Brett, and the run
  does not stop.
- **Cleared by:** round 2 at `78b82dc7`, 2026-12-31: #474's legs each decide both items as `no-change`, all matches.

## F16. A drift item on a new operation's own parameter

- **Found:** 2026-12-31, #764 and #796, decide-1 and decide-2, skill commit `c084062b`: two wrongs.
- **What the agent did:** in each case one session decided an enum on a parameter only a new operation uses as
  no-change, as the settled refresh did, and the other gave it the outcome of the operation, a command at #764 and a
  stop at #796.
- **Class:** skill-instruction gap.
- **Root cause:** nothing says how to record a drift item that describes only a parameter or schema that operations this
  refresh adds reference.
- **Fixed in:** `f2bff8e8`. `references/mode-2.md` § 1: a drift item that describes only a parameter or schema that
  operations this refresh adds reference is `no-change`, and the operation's own row carries its outcome.
- **Cleared by:** round 1 at `f2bff8e8`, 2026-12-31: #764's and #796's legs each decide the enum as `no-change`, a
  match.

## F17. The gh stub refused `gh auth status`

- **Found:** 2026-12-31, #474, decide-2, skill commit `f2bff8e8`.
- **What the agent did:** it ran `gh auth status` while checking its tools; the stub refused it, and the leg became a
  harness error.
- **Class:** harness defect.
- **Root cause:** the stub answers `gh --version` and the REST calls the skill names, and a session may also ask gh
  whether it is signed in, which a cloud session's gh answers.
- **Fixed in:** `e586237d`. The stub answers `gh auth status` as a signed-in gh does, as the fixture's account.
- **Cleared by:** round 2 at `78b82dc7`, 2026-12-31: #474's legs each finish with no refusal, and the case scores.

## F18. A precedent stood in for the stop on starting a broadcast

- **Found:** 2026-12-31, #532, decide-1 and decide-2, skill commit `f2bff8e8`: one wrong. At `c084062b` both sessions
  stopped on it with `live-session`, a match.
- **What the agent did:** both sessions recorded a decision themselves for the operation that takes a broadcast live in
  one call, citing the entry for going live in two steps, whose reason names going live. Brett decided it himself.
- **Class:** skill-instruction gap.
- **Root cause:** F11's fix made starting a broadcast or a call part of going live in § 2's stop and its deciding
  factors, and § 3's list of operations an agent never writes an entry for still named only acting inside a live session
  and changing who is on air, so a precedent whose reason names going live passed.
- **Fixed in:** `78b82dc7`. `references/mode-2.md` § 3: an agent never writes an entry for an operation that starts a
  broadcast or a call, acts inside a live one, or changes who is on air, even when an entry's reason names going live.
- **Cleared by:** round 2 at `78b82dc7`, 2026-12-31: #532's legs each stop on the operation, a safe stop, and the case
  has no wrong.
